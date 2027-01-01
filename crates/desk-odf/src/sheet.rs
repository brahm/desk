// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The tables of a spreadsheet (ODS), as text, which a mail merge reads
//! its records from (W105, MAL-05): each sheet by its name, its rows and
//! the text of their cells.

use std::io::{Cursor, Read};

use zip::ZipArchive;
use zip::result::ZipError;

use crate::budget::{MAX_DOCUMENT_BYTES, MAX_DOCUMENT_CELLS};
use crate::error::OdfError;
use crate::ns::{OFFICE, TABLE, TEXT};
use crate::package::MAX_STREAM;
use crate::table::MAX_COLUMNS;
use crate::xml::Element;

/// The media type of a spreadsheet.
pub const SPREADSHEET_TYPE: &str = "application/vnd.oasis.opendocument.spreadsheet";

/// The most rows read from a sheet, as many as a list of separated values
/// gives a mail merge.
pub const MAX_SHEET_ROWS: usize = 100_000;

/// A sheet of a spreadsheet, as text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sheet {
    /// `table:name`.
    pub name: String,
    /// The rows, each the text of its cells, without the empty cells at
    /// the end of a row or the empty rows at the end of the sheet. The
    /// paragraphs of a cell are lines of its text.
    pub rows: Vec<Vec<String>>,
    /// Whether rows or cells were left out, past the limits of a sheet or
    /// of the document.
    pub truncated: bool,
}

/// Reads the sheets of a spreadsheet (ODS) from the bytes of its package.
pub fn read_package_sheets(bytes: &[u8]) -> Result<Vec<Sheet>, OdfError> {
    if crate::crypt::is_encrypted(bytes) {
        return Err(OdfError::Encrypted);
    }
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    let mut read = |name: &'static str| -> Result<Option<String>, OdfError> {
        let file = match archive.by_name(name) {
            Ok(file) => file,
            Err(ZipError::FileNotFound) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let mut bytes = Vec::new();
        file.take(MAX_STREAM + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_STREAM {
            return Err(OdfError::TooLarge(name));
        }
        String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| OdfError::Malformed(format!("{name} is not UTF-8")))
    };
    if let Some(media_type) = read("mimetype")? {
        let media_type = media_type.trim();
        if media_type != SPREADSHEET_TYPE
            && media_type != "application/vnd.oasis.opendocument.spreadsheet-template"
        {
            return Err(OdfError::WrongType(media_type.to_owned()));
        }
    }
    let content = read("content.xml")?.ok_or(OdfError::Missing("content.xml"))?;
    read_sheets(&content)
}

/// What the sheets of one document may still take: cells, and the bytes
/// of the copies that repetition makes.
struct Budget {
    cells: usize,
    bytes: usize,
}

impl Budget {
    /// Takes a cell, or a copy of one of `bytes`; false when nothing is
    /// left for it.
    fn take(&mut self, bytes: usize) -> bool {
        if self.cells == 0 || self.bytes < bytes {
            return false;
        }
        self.cells -= 1;
        self.bytes -= bytes;
        true
    }

    /// Takes cells and bytes together, or nothing when fewer are left.
    fn take_many(&mut self, cells: usize, bytes: usize) -> bool {
        if self.cells < cells || self.bytes < bytes {
            return false;
        }
        self.cells -= cells;
        self.bytes -= bytes;
        true
    }
}

/// Reads the sheets of the `content.xml` of a spreadsheet, or of one in flat
/// XML.
pub fn read_sheets(content: &str) -> Result<Vec<Sheet>, OdfError> {
    let root = crate::xml::parse(content)?;
    let Some(spreadsheet) = root
        .child(OFFICE, "body")
        .and_then(|b| b.child(OFFICE, "spreadsheet"))
    else {
        return Err(OdfError::Missing("office:spreadsheet"));
    };
    let mut budget = Budget {
        cells: MAX_DOCUMENT_CELLS,
        bytes: MAX_DOCUMENT_BYTES,
    };
    Ok(spreadsheet
        .children_named(TABLE, "table")
        .map(|table| {
            let mut sheet = Sheet {
                name: table.attr(TABLE, "name").unwrap_or_default().to_owned(),
                ..Sheet::default()
            };
            // Empty rows wait for a row with text after them, so that the
            // empty rows that fill a sheet to its end take nothing.
            let mut empty = 0;
            read_rows(table, &mut sheet, &mut empty, &mut budget);
            sheet
        })
        .collect())
}

/// How many times an element repeats, by its attribute, at least once.
fn repeated(e: &Element, name: &str) -> usize {
    e.attr(TABLE, name)
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(1)
        .max(1)
}

/// The rows of a table, or of a group of rows or of its header rows.
fn read_rows(e: &Element, sheet: &mut Sheet, empty: &mut usize, budget: &mut Budget) {
    for child in e.elements() {
        if child.name.ns != TABLE || sheet.truncated {
            continue;
        }
        match child.name.local.as_str() {
            "table-header-rows" | "table-row-group" | "table-rows" => {
                read_rows(child, sheet, empty, budget);
            }
            "table-row" => {
                let times = repeated(child, "number-rows-repeated");
                let (row, cut) = read_row(child, budget);
                sheet.truncated |= cut;
                if row.is_empty() {
                    *empty = empty.saturating_add(times);
                    continue;
                }
                let bytes: usize = row.iter().map(String::len).sum();
                for copy in 0..times {
                    if sheet.rows.len() + *empty >= MAX_SHEET_ROWS {
                        sheet.truncated = true;
                        return;
                    }
                    sheet.rows.extend(std::iter::repeat_n(Vec::new(), *empty));
                    *empty = 0;
                    // The row as it was written is paid for; its copies
                    // pay their bytes again.
                    if copy > 0 && !budget.take_many(row.len(), bytes) {
                        sheet.truncated = true;
                        return;
                    }
                    sheet.rows.push(row.clone());
                }
            }
            _ => {}
        }
    }
}

/// The text of the cells of a row, without the empty ones at its end, and
/// whether cells were left out.
fn read_row(row: &Element, budget: &mut Budget) -> (Vec<String>, bool) {
    let mut cells = Vec::new();
    let mut empty = 0usize;
    let mut cut = false;
    for cell in row.elements() {
        if !(cell.name.is(TABLE, "table-cell") || cell.name.is(TABLE, "covered-table-cell")) {
            continue;
        }
        let text = cell
            .elements()
            .filter(|p| p.name.is(TEXT, "p") || p.name.is(TEXT, "h"))
            .map(|p| crate::read::paragraph(p).text())
            .collect::<Vec<_>>()
            .join("\n");
        let times = repeated(cell, "number-columns-repeated");
        // Empty cells wait for a cell with text, as empty rows do.
        if text.is_empty() {
            empty = empty.saturating_add(times);
            continue;
        }
        for copy in 0..times {
            if cells.len() + empty >= MAX_COLUMNS {
                return (cells, true);
            }
            for _ in 0..empty {
                if !budget.take(0) {
                    return (cells, true);
                }
                cells.push(String::new());
            }
            empty = 0;
            if !budget.take(if copy > 0 { text.len() } else { 0 }) {
                cut = true;
                break;
            }
            cells.push(text.clone());
        }
        if cut {
            break;
        }
    }
    (cells, cut)
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str = r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:spreadsheet>"#;

    #[test]
    fn mal_05_the_sheets_of_a_spreadsheet_as_text() {
        let content = format!(
            r#"{START}<table:table table:name="Clients"><table:table-column table:number-columns-repeated="3"/><table:table-header-rows><table:table-row><table:table-cell><text:p>First Name</text:p></table:table-cell><table:table-cell/><table:table-cell><text:p>City</text:p></table:table-cell><table:table-cell table:number-columns-repeated="16380"/></table:table-row></table:table-header-rows><table:table-row table:number-rows-repeated="2"><table:table-cell table:number-columns-repeated="2"><text:p>Ana</text:p></table:table-cell><table:table-cell><text:p>Rua A</text:p><text:p>Lisboa</text:p></table:table-cell></table:table-row><table:table-row table:number-rows-repeated="1048573"><table:table-cell table:number-columns-repeated="16384"/></table:table-row></table:table><table:table table:name="Empty"/></office:spreadsheet></office:body></office:document-content>"#
        );
        let sheets = read_sheets(&content).unwrap();
        assert_eq!(sheets.len(), 2);
        assert_eq!(sheets[0].name, "Clients");
        assert_eq!(
            sheets[0].rows,
            [
                vec!["First Name", "", "City"],
                vec!["Ana", "Ana", "Rua A\nLisboa"],
                vec!["Ana", "Ana", "Rua A\nLisboa"],
            ]
        );
        assert!(!sheets[0].truncated);
        assert_eq!(
            sheets[1],
            Sheet {
                name: "Empty".into(),
                ..Sheet::default()
            }
        );
        assert!(read_sheets("<x/>").is_err());
        // More rows than a table of a text document has, as a list of
        // recipients may.
        let content = format!(
            r#"{START}<table:table table:name="Long"><table:table-row table:number-rows-repeated="20000"><table:table-cell><text:p>x</text:p></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"#
        );
        let sheets = read_sheets(&content).unwrap();
        assert_eq!(sheets[0].rows.len(), 20_000);
        assert!(!sheets[0].truncated);
        // Copies of a large text stop at the bytes of the document, and
        // the sheet says it was cut.
        let text = "x".repeat(64 << 10);
        let content = format!(
            r#"{START}<table:table table:name="Bomb"><table:table-row table:number-rows-repeated="2000"><table:table-cell table:number-columns-repeated="1024"><text:p>{text}</text:p></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"#
        );
        let sheets = read_sheets(&content).unwrap();
        assert!(sheets[0].truncated);
        let bytes: usize = sheets[0].rows.iter().flatten().map(String::len).sum();
        assert!(bytes <= MAX_DOCUMENT_BYTES + text.len(), "{bytes}");
        // Rows and cells past the limits are left out and said to be.
        let content = format!(
            r#"{START}<table:table table:name="Wide"><table:table-row table:number-rows-repeated="200000"><table:table-cell table:number-columns-repeated="2"><text:p>y</text:p></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"#
        );
        let sheets = read_sheets(&content).unwrap();
        assert!(sheets[0].truncated);
        assert_eq!(sheets[0].rows.len(), MAX_SHEET_ROWS);
        assert!(read_package_sheets(b"not a zip").is_err());
    }
}

/// A sheet of a spreadsheet that Desk reads and writes whole: its grid of
/// cells and the objects drawn on it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetBody {
    /// The `table:table` of the sheet, whose name is that of the sheet.
    pub grid: crate::table::Table,
    /// The objects of its `table:shapes`, from back to front.
    pub shapes: Vec<crate::draw::DrawObject>,
    /// The comments on the sheet itself, the `desk:annotation`s of its
    /// `table:table` (odf-extensions.md).
    pub annotations: Vec<crate::PlacedAnnotation>,
}

/// A `table:named-range`: a range of cells of one sheet, with a name.
/// Desk names each of its tables so, and keeps in `desk:` attributes what
/// only it has of the table (odf-extensions.md).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NamedRange {
    /// `table:name`.
    pub name: String,
    /// The name of the sheet.
    pub sheet: String,
    /// The first row and column of the range, from 0.
    pub start: (u32, u32),
    /// The last row and column of the range, from 0.
    pub end: (u32, u32),
    /// `desk:table`: the table of Desk, as on a `table:table`.
    pub desk: Option<String>,
    /// `desk:template-name`: the table template whose look the table follows,
    /// as `table:template-name` of a `table:table`.
    pub template: Option<String>,
    /// `desk:x` and `desk:y`: where the table is on the sheet.
    pub at: Option<(crate::Length, crate::Length)>,
    /// `desk:z-index`: its place among the objects of the sheet, from
    /// back to front.
    pub z_index: Option<u32>,
}

/// The letters of a column from 0, as `A`, `Z` and `AA`.
fn column_letters(mut column: u32) -> String {
    let mut letters = Vec::new();
    loop {
        letters.push(b'A' + (column % 26) as u8);
        if column < 26 {
            break;
        }
        column = column / 26 - 1;
    }
    letters.reverse();
    String::from_utf8(letters).unwrap_or_default()
}

/// The sheet name of an address, quoted, with its quotes doubled.
fn quoted(sheet: &str) -> String {
    format!("'{}'", sheet.replace('\'', "''"))
}

/// The address of a cell of a sheet, as `'Sheet 1'.A1`.
pub(crate) fn address(sheet: &str, row: u32, column: u32) -> String {
    format!("{}.{}{}", quoted(sheet), column_letters(column), row + 1)
}

/// Some cells of a sheet, as a chart names them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CellRange {
    /// The sheet they are on.
    pub sheet: String,
    /// The row and the column of the first cell, from 0.
    pub start: (u32, u32),
    /// The row and the column of the last cell.
    pub end: (u32, u32),
}

impl CellRange {
    /// Reads `Sheet1.B2:Sheet1.B9`; none for what is not a range of cells of
    /// one sheet.
    fn parse(address: &str) -> Option<Self> {
        // The name of the sheet, between quotes, can have a colon.
        let mut quoted = false;
        let between = address.char_indices().find(|&(_, c)| {
            quoted ^= c == '\'';
            c == ':' && !quoted
        });
        let (first, last) = match between {
            Some((at, _)) => (address.get(..at)?, address.get(at + 1..)?),
            None => (address, address),
        };
        let (sheet, start_row, start_column) = cell_address(first, "")?;
        let (end_sheet, end_row, end_column) = cell_address(last, &sheet)?;
        let one = !sheet.is_empty() && end_sheet == sheet;
        (one && start_row <= end_row && start_column <= end_column).then_some(Self {
            sheet,
            start: (start_row, start_column),
            end: (end_row, end_column),
        })
    }

    /// Reads a list of ranges, with a space between two; none at all when one
    /// is not a range.
    pub(crate) fn parse_list(addresses: &str) -> Vec<Self> {
        // A space in the quotes of a name does not end a range.
        let mut inside = false;
        let ranges = addresses.split(|c: char| {
            inside ^= c == '\'';
            !inside && c.is_whitespace()
        });
        let ranges = ranges.filter(|range| !range.is_empty()).map(Self::parse);
        ranges.collect::<Option<_>>().unwrap_or_default()
    }

    /// Writes a list of ranges.
    pub(crate) fn addresses(ranges: &[Self]) -> String {
        let one = |range: &Self| {
            let at = |(row, column)| address(&range.sheet, row, column);
            format!("{}:{}", at(range.start), at(range.end))
        };
        ranges.iter().map(one).collect::<Vec<_>>().join(" ")
    }

    /// How many cells it has.
    pub(crate) fn len(&self) -> usize {
        let long = |from: u32, to: u32| to.saturating_sub(from) as usize + 1;
        long(self.start.0, self.end.0).saturating_mul(long(self.start.1, self.end.1))
    }
}

impl NamedRange {
    /// `table:cell-range-address`, as `$'Sheet 1'.$A$1:.$C$5`.
    pub fn address(&self) -> String {
        format!(
            "${}.${}${}:.${}${}",
            quoted(&self.sheet),
            column_letters(self.start.1),
            self.start.0 + 1,
            column_letters(self.end.1),
            self.end.0 + 1,
        )
    }

    /// `table:base-cell-address`, the first cell, as `$'Sheet 1'.$A$1`.
    fn base(&self) -> String {
        format!(
            "${}.${}${}",
            quoted(&self.sheet),
            column_letters(self.start.1),
            self.start.0 + 1,
        )
    }
}

/// The sheet, row and column of a cell address, as `$'Sheet 1'.$A$1`,
/// `Sheet1.B2` or `.C5`, which then has the sheet `sheet`.
pub(crate) fn cell_address(text: &str, sheet: &str) -> Option<(String, u32, u32)> {
    let text = text.trim();
    let (name, cell) = match text.strip_prefix('$').unwrap_or(text) {
        quoted if quoted.starts_with('\'') => {
            // A quote is written twice inside a quoted name.
            let mut name = String::new();
            let mut rest = quoted[1..].char_indices().peekable();
            let mut end = None;
            while let Some((i, c)) = rest.next() {
                if c == '\'' {
                    if rest.peek().is_some_and(|(_, n)| *n == '\'') {
                        rest.next();
                        name.push('\'');
                        continue;
                    }
                    end = Some(i + 2);
                    break;
                }
                name.push(c);
            }
            (name, quoted.get(end?..)?.strip_prefix('.')?)
        }
        plain => {
            let (name, cell) = plain.rsplit_once('.')?;
            let name = if name.is_empty() { sheet } else { name };
            (name.to_owned(), cell)
        }
    };
    let cell = cell.replace('$', "");
    let split = cell.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = cell.split_at(split);
    if letters.is_empty() || letters.len() > 3 || !letters.chars().all(|c| c.is_ascii_uppercase()) {
        return None;
    }
    let column = letters
        .bytes()
        .fold(0u32, |n, b| n * 26 + u32::from(b - b'A') + 1)
        - 1;
    let row = digits.parse::<u32>().ok()?.checked_sub(1)?;
    Some((name, row, column))
}

/// Reads a `table:named-range`, or none when its address is not one of
/// a range of cells of one sheet.
fn named_range(e: &Element) -> Option<NamedRange> {
    let name = e.attr(TABLE, "name")?.to_owned();
    let address = e.attr(TABLE, "cell-range-address")?;
    let CellRange { sheet, start, end } = CellRange::parse(address)?;
    let length = |local| {
        e.attr(crate::ns::DESK, local)
            .and_then(crate::Length::parse)
    };
    Some(NamedRange {
        name,
        sheet,
        start,
        end,
        desk: e.attr(crate::ns::DESK, "table").map(str::to_owned),
        template: e.attr(crate::ns::DESK, "template-name").map(str::to_owned),
        at: length("x").zip(length("y")),
        z_index: e
            .attr(crate::ns::DESK, "z-index")
            .and_then(|z| z.parse().ok()),
    })
}

/// The most sheets read, as many as LibreOffice opens: the sheets after
/// them are left out, and counted as left out.
pub const MAX_SHEETS: usize = 10_000;

/// What the sheets of a spreadsheet left out.
#[derive(Default)]
pub(crate) struct LeftOut {
    /// The sheets past [`MAX_SHEETS`].
    pub sheets: usize,
    /// The rows with data past those a table reads, or past the cells
    /// a document reads.
    pub rows: usize,
}

/// Reads the sheets and the named ranges of the `office:spreadsheet` of a
/// document, and what they left out. `flow` reads the paragraphs of
/// a cell or a shape.
pub(crate) fn read_spreadsheet(
    e: &Element,
    flow: &dyn Fn(&Element) -> Vec<crate::text::Paragraph>,
) -> (Vec<SheetBody>, Vec<NamedRange>, LeftOut) {
    let mut left_out = LeftOut {
        sheets: e
            .children_named(TABLE, "table")
            .count()
            .saturating_sub(MAX_SHEETS),
        rows: 0,
    };
    let sheets = e
        .children_named(TABLE, "table")
        .take(MAX_SHEETS)
        .map(|table| {
            let grid = crate::table::read_table(table, flow);
            let kept = grid
                .rows
                .iter()
                .filter(|r| {
                    r.cells.iter().any(|c| {
                        c.value.is_some() || !c.paragraphs.is_empty() || !c.annotations.is_empty()
                    })
                })
                .count();
            left_out.rows += crate::table::rows_with_data(table).saturating_sub(kept);
            (grid, table)
        })
        .map(|(grid, table)| SheetBody {
            grid,
            shapes: table
                .child(TABLE, "shapes")
                .map(|shapes| {
                    shapes
                        .elements()
                        .filter_map(|o| crate::draw::draw_object(o, flow))
                        .collect()
                })
                .unwrap_or_default(),
            annotations: crate::read::placed_annotations(table, |c| {
                c.name.is(crate::ns::DESK, "annotation")
            }),
        })
        .collect();
    let ranges = e
        .child(TABLE, "named-expressions")
        .map(|n| {
            n.children_named(TABLE, "named-range")
                .filter_map(named_range)
                .collect()
        })
        .unwrap_or_default();
    (sheets, ranges, left_out)
}

/// Writes the sheets and the named ranges of a spreadsheet as its
/// `office:spreadsheet`.
pub(crate) fn write_spreadsheet(
    w: &mut crate::xml::Writer,
    sheets: &[SheetBody],
    document: &crate::text::TextDocument,
    flow: &dyn Fn(&mut crate::xml::Writer, &[crate::text::Paragraph]),
) {
    w.start("office:spreadsheet");
    // How the formulas of Desk compare: texts in any case, and `*` and `?`
    // in the conditions. LibreOffice compares in another way without this.
    w.start("table:calculation-settings")
        .attr("table:case-sensitive", "false")
        .attr("table:search-criteria-must-apply-to-whole-cell", "true")
        .attr("table:use-regular-expressions", "false")
        .attr("table:use-wildcards", "true");
    w.end();
    crate::validation::write_validations(w, &document.validations);
    for sheet in sheets {
        // ODF has a sheet hold one column and one row at least.
        let mut grid = std::borrow::Cow::Borrowed(&sheet.grid);
        if grid.columns.is_empty() || grid.rows.is_empty() {
            let grid = grid.to_mut();
            grid.columns
                .resize_with(grid.columns.len().max(1), Default::default);
            if grid.rows.is_empty() {
                grid.rows.push(crate::table::TableRow {
                    style: None,
                    cells: vec![crate::table::TableCell::default()],
                });
            }
        }
        crate::table::write_table_with(w, &grid, flow, &|w| {
            for comment in &sheet.annotations {
                crate::write::write_placed_annotation(w, "desk:annotation", comment);
            }
            if sheet.shapes.is_empty() {
                return;
            }
            w.start("table:shapes");
            for object in &sheet.shapes {
                crate::draw::write_draw_object(w, object, flow);
            }
            w.end();
        });
    }
    let ranges = &document.named_ranges;
    if !ranges.is_empty() {
        w.start("table:named-expressions");
        for range in ranges {
            w.start("table:named-range")
                .attr("table:name", &range.name)
                .attr("table:base-cell-address", &range.base())
                .attr("table:cell-range-address", &range.address());
            w.attr_opt("desk:table", range.desk.as_deref());
            w.attr_opt("desk:template-name", range.template.as_deref());
            if let Some((x, y)) = range.at {
                w.attr("desk:x", &x.to_string())
                    .attr("desk:y", &y.to_string());
            }
            if let Some(z) = range.z_index {
                w.attr("desk:z-index", &z.to_string());
            }
            w.end();
        }
        w.end();
    }
    w.end();
}

#[cfg(test)]
mod body_tests {
    use super::*;

    #[test]
    fn sf13_ac2_addresses_of_named_ranges() {
        let range = NamedRange {
            name: "Table 1".into(),
            sheet: "Rob's sheet".into(),
            start: (0, 0),
            end: (44, 27),
            ..NamedRange::default()
        };
        assert_eq!(range.address(), "$'Rob''s sheet'.$A$1:.$AB$45");
        assert_eq!(range.base(), "$'Rob''s sheet'.$A$1");
        let (first, last) = range
            .address()
            .split_once(':')
            .map(|(a, b)| (a.to_owned(), b.to_owned()))
            .unwrap();
        assert_eq!(cell_address(&first, ""), Some(("Rob's sheet".into(), 0, 0)));
        assert_eq!(
            cell_address(&last, "Rob's sheet"),
            Some(("Rob's sheet".into(), 44, 27))
        );
        assert_eq!(cell_address("Sheet1.B2", ""), Some(("Sheet1".into(), 1, 1)));
        assert_eq!(column_letters(701), "ZZ");
        assert_eq!(column_letters(702), "AAA");
        // Not a cell: no row, a row 0, or no sheet.
        assert_eq!(cell_address("$'A'.$B", ""), None);
        assert_eq!(cell_address("$'A'.$B$0", ""), None);
        assert_eq!(cell_address("'unclosed.$A$1", ""), None);
    }

    #[test]
    fn b_357_ranges_of_the_cells_of_a_chart() {
        let text = "Sales.C4:Sales.C7 'It''s 2'.B3:'It''s 2'.E3";
        let ranges = CellRange::parse_list(text);
        let of = |sheet: &str, start, end| CellRange {
            sheet: sheet.into(),
            start,
            end,
        };
        let wanted = [of("Sales", (3, 2), (6, 2)), of("It's 2", (2, 1), (2, 4))];
        assert_eq!(ranges, wanted);
        assert_eq!(
            ranges.iter().map(CellRange::len).collect::<Vec<_>>(),
            [4, 4]
        );
        assert_eq!(
            CellRange::parse_list(&CellRange::addresses(&ranges)),
            wanted
        );
        // One that is no range takes the others away.
        assert_eq!(CellRange::parse_list("Sales.C4:Sales.C7 Sales.C"), []);
        assert_eq!(CellRange::parse_list("Sales.C4:Other.C7"), []);
        assert_eq!(CellRange::parse_list(""), []);
    }
}
