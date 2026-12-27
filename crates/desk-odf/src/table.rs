// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Tables (`table:table`): those in the text of a document, and those in
//! a frame, as Desk writes the tables that float on a page.

use crate::budget::{self, Cost};
use crate::ns::{DESK, OFFICE, STYLE, TABLE, TEXT};
use crate::text::{Border, Break, Paragraph};
use crate::units::{Color, Length};
use crate::xml::{Element, Writer};

/// The most columns read, so that a hostile file cannot take all the
/// memory with repeated columns.
pub const MAX_COLUMNS: usize = 1024;

/// The most rows read.
pub const MAX_ROWS: usize = 10_000;

/// A table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    /// `table:name`.
    pub name: Option<String>,
    /// `table:style-name`.
    pub style: Option<String>,
    /// `table:template-name`: the table template whose look it follows.
    pub template: Option<String>,
    /// The columns, with their repetitions written out.
    pub columns: Vec<TableColumn>,
    /// How many of the first columns are in `table:table-header-columns`.
    pub header_columns: usize,
    /// How many of the first rows are in `table:table-header-rows`.
    pub header_rows: usize,
    /// The rows, with their repetitions written out.
    pub rows: Vec<TableRow>,
    /// `desk:table`: all that Desk keeps of the table, which the rest
    /// shows to other programs.
    pub desk: Option<String>,
}

impl Table {
    /// The drawing objects in the text of its cells.
    pub(crate) fn objects(&self) -> impl Iterator<Item = &crate::draw::DrawObject> {
        let cells = self.rows.iter().flat_map(|row| &row.cells);
        cells
            .flat_map(|c| &c.paragraphs)
            .flat_map(Paragraph::objects)
    }
}

/// A column of a table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableColumn {
    /// `table:style-name`, of the family `table-column`.
    pub style: Option<String>,
    /// `table:default-cell-style-name`.
    pub default_cell_style: Option<String>,
}

/// A row of a table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableRow {
    /// `table:style-name`, of the family `table-row`.
    pub style: Option<String>,
    /// The cells, with their repetitions written out.
    pub cells: Vec<TableCell>,
}

/// A cell of a table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableCell {
    /// Whether it is a `table:covered-table-cell`: one that a merged cell
    /// covers.
    pub covered: bool,
    /// `table:style-name`, of the family `table-cell`.
    pub style: Option<String>,
    /// `table:content-validation-name`: what the cell can take.
    pub validation: Option<String>,
    /// The look of the text of the whole cell, when `desk:table` has no
    /// place for it: the paragraph style and the text style in
    /// `desk:paragraph-style-name` and `desk:text-style-name`
    /// (odf-extensions.md).
    pub look: Option<(Option<String>, Option<String>)>,
    /// `office:value-type`: `float`, `percentage`, `currency`, `date`,
    /// `time`, `boolean` or `string`.
    pub value_type: Option<String>,
    /// The value of the attribute that the type names: `office:value`,
    /// `office:date-value`, `office:time-value`, `office:boolean-value`
    /// or `office:string-value`.
    pub value: Option<String>,
    /// `office:currency`, as `BRL`.
    pub currency: Option<String>,
    /// `table:formula`, as written, as `of:=SUM([.A1:.A3])`.
    pub formula: Option<String>,
    /// The columns and rows that the formula fills, of an array:
    /// `table:number-matrix-columns-spanned` and `-rows-spanned`. None for
    /// a formula that gives one value from one value of each range.
    pub matrix: Option<(u32, u32)>,
    /// `table:number-columns-spanned`.
    pub columns_spanned: u32,
    /// `table:number-rows-spanned`.
    pub rows_spanned: u32,
    /// The text.
    pub paragraphs: Vec<Paragraph>,
    /// Its comment, its `office:annotation`, and the replies to it, each a
    /// `desk:annotation` of the cell that names the comment in
    /// `desk:parent-name`, since a cell has one `office:annotation`
    /// (odf-extensions.md).
    pub annotations: Vec<crate::Annotation>,
}

impl TableCell {
    /// The plain text of the cell, its paragraphs joined by line breaks.
    pub fn text(&self) -> String {
        self.paragraphs
            .iter()
            .map(Paragraph::text)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// The table properties of a style, of the families `table`,
/// `table-column`, `table-row` and `table-cell`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableProperties {
    /// `style:width` of a table.
    pub width: Option<Length>,
    /// `style:writing-mode` of a table: `rl-tb` orders its columns from
    /// the right.
    pub writing_mode: Option<crate::WritingMode>,
    /// `fo:break-before` of a table that is a line of the text by itself.
    pub break_before: Option<Break>,
    /// `style:page-number` of such a table: the number that its page starts
    /// at, or none for the one after the page before.
    pub page_number: Option<Option<u32>>,
    /// `style:column-width` of a column.
    pub column_width: Option<Length>,
    /// `style:row-height` of a row.
    pub row_height: Option<Length>,
    /// `style:min-row-height` of a row.
    pub min_row_height: Option<Length>,
    /// `fo:background-color` of a cell.
    pub background: Option<Color>,
    /// `style:background-image` of a cell.
    pub background_image: Option<BackgroundImage>,
    /// `fo:border-top` of a cell.
    pub border_top: Option<Border>,
    /// `fo:border-bottom` of a cell.
    pub border_bottom: Option<Border>,
    /// `fo:border-left` of a cell.
    pub border_left: Option<Border>,
    /// `fo:border-right` of a cell.
    pub border_right: Option<Border>,
    /// `fo:padding` of a cell.
    pub padding: Option<Length>,
    /// `style:vertical-align` of a cell: `top`, `middle` or `bottom`.
    pub vertical_align: Option<String>,
    /// `fo:wrap-option` of a cell: `wrap` or `no-wrap` (B-092).
    pub wrap_option: Option<String>,
    /// `style:data-style-name` of the style of a cell: the data style that
    /// writes its value.
    pub data_style: Option<String>,
    /// The `style:map`s of the style of a cell: the styles that take its
    /// place under some conditions.
    pub maps: Vec<CellMap>,
}

/// `style:background-image`: the picture that fills a cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackgroundImage {
    /// `xlink:href`: the path of the picture in the package.
    pub href: String,
    /// `style:repeat`: `no-repeat`, `repeat` or `stretch`.
    pub repeat: String,
}

/// `style:map` of the style of a cell: the style that takes its place while
/// the cell meets a condition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellMap {
    /// `style:condition`, as `cell-content()>5`.
    pub condition: String,
    /// `style:apply-style-name`, a common style.
    pub style: String,
    /// `style:base-cell-address`: the sheet, the row and the column of the
    /// cell that the addresses of the condition are told from.
    pub base: Option<(String, u32, u32)>,
}

/// Reads the `style:map`s of the style of a cell.
pub(crate) fn read_maps(e: &Element) -> Vec<CellMap> {
    let maps = e.children_named(STYLE, "map").filter_map(|map| {
        let attr = |name| map.attr(STYLE, name);
        Some(CellMap {
            condition: attr("condition")?.to_owned(),
            style: attr("apply-style-name")?.to_owned(),
            base: attr("base-cell-address").and_then(|at| crate::sheet::cell_address(at, "")),
        })
    });
    maps.collect()
}

pub(crate) fn write_maps(w: &mut Writer, maps: &[CellMap]) {
    for map in maps {
        w.start("style:map")
            .attr("style:condition", &map.condition)
            .attr("style:apply-style-name", &map.style);
        if let Some((sheet, row, column)) = &map.base {
            let base = crate::sheet::address(sheet, *row, *column);
            w.attr("style:base-cell-address", &base);
        }
        w.end();
    }
}

fn count(e: &Element, name: &str) -> usize {
    e.attr(TABLE, name)
        .and_then(|n| n.trim().parse::<usize>().ok())
        .unwrap_or(1)
        .max(1)
}

/// Reads a `table:table`. `flow` reads the paragraphs of a cell.
pub(crate) fn read_table(e: &Element, flow: &dyn Fn(&Element) -> Vec<Paragraph>) -> Table {
    let mut table = Table {
        name: e.attr(TABLE, "name").map(str::to_owned),
        style: e.attr(TABLE, "style-name").map(str::to_owned),
        template: e.attr(TABLE, "template-name").map(str::to_owned),
        desk: e.attr(DESK, "table").map(str::to_owned),
        ..Table::default()
    };
    // Where the last row that holds anything is, among all the rows of
    // the table, in whatever group: the empty rows repeated after it are
    // filler, those before it keep their place.
    let mut rows = Vec::new();
    all_rows(e, &mut rows);
    let mut cursor = Rows {
        next: 0,
        last_content: rows.iter().rposition(|r| row_has_content(r)),
    };
    read_parts(e, &mut table, flow, false, false, &mut cursor);
    // Repeated cells and columns past the last that holds anything, as
    // spreadsheets write to fill the sheet, are left out.
    let used = table
        .rows
        .iter()
        .map(|r| r.cells.len())
        .max()
        .unwrap_or(0)
        .max(1)
        // Header columns are cells of every row even when no row fills
        // them, so the budget below pays for them too.
        .max(table.header_columns);
    table.columns.truncate(used);
    while table.columns.len() < used {
        table.columns.push(TableColumn::default());
    }
    // Every row is filled to the widest, which the document pays for:
    // a wide row and a narrow one repeated many times would otherwise be
    // many cells that no budget counted.
    let mut kept = table.rows.len();
    for (i, row) in table.rows.iter_mut().enumerate() {
        let missing = used.saturating_sub(row.cells.len());
        let cost = Cost {
            cells: missing,
            bytes: 0,
        };
        if missing > 0 && budget::take_table(1, cost) == 0 {
            kept = i;
            break;
        }
        row.cells.resize_with(used, TableCell::default);
    }
    table.rows.truncate(kept);
    table.header_rows = table.header_rows.min(kept);
    // A table the budget left without rows keeps no width either: the
    // model still makes one row of it.
    if kept == 0 {
        table.columns.truncate(1);
    }
    table.header_columns = table.header_columns.min(table.columns.len());
    table
}

/// Which row of the table comes next, and where the last that holds
/// anything is.
struct Rows {
    next: usize,
    last_content: Option<usize>,
}

/// The rows of a table in order, in whatever group they are.
fn all_rows<'a>(e: &'a Element, out: &mut Vec<&'a Element>) {
    for child in e.elements() {
        if child.name.ns != TABLE {
            continue;
        }
        match child.name.local.as_str() {
            "table-row" => out.push(child),
            "table-rows" | "table-row-group" | "table-header-rows" => all_rows(child, out),
            _ => {}
        }
    }
}

fn read_parts(
    e: &Element,
    table: &mut Table,
    flow: &dyn Fn(&Element) -> Vec<Paragraph>,
    header_columns: bool,
    header_rows: bool,
    rows: &mut Rows,
) {
    for child in e.elements() {
        if child.name.ns != TABLE {
            continue;
        }
        match child.name.local.as_str() {
            "table-column" => {
                let column = TableColumn {
                    style: child.attr(TABLE, "style-name").map(str::to_owned),
                    default_cell_style: child
                        .attr(TABLE, "default-cell-style-name")
                        .map(str::to_owned),
                };
                let n = count(child, "number-columns-repeated")
                    .min(MAX_COLUMNS - table.columns.len().min(MAX_COLUMNS));
                for _ in 0..n {
                    table.columns.push(column.clone());
                }
                if header_columns {
                    table.header_columns = table.columns.len();
                }
            }
            "table-columns" | "table-column-group" => {
                read_parts(child, table, flow, false, header_rows, rows)
            }
            "table-header-columns" => read_parts(child, table, flow, true, header_rows, rows),
            "table-rows" | "table-row-group" => {
                read_parts(child, table, flow, header_columns, false, rows)
            }
            "table-header-rows" => read_parts(child, table, flow, header_columns, true, rows),
            "table-row" => {
                let before = budget::table_left();
                let (row, bytes) = read_row(child, flow);
                // Each copy of the row costs again the cells it read, and
                // the bytes of what they hold.
                let cost = Cost {
                    cells: budget::spent(before, budget::table_left()).cells.max(1),
                    bytes,
                };
                let index = rows.next;
                rows.next += 1;
                let empty = row
                    .cells
                    .iter()
                    .all(|c| c.paragraphs.is_empty() && c.value.is_none());
                let mut n = count(child, "number-rows-repeated");
                // Spreadsheets fill the sheet with a row repeated a
                // million times, after the last row that holds anything;
                // empty rows before it are kept, or the rows after move.
                if empty && n > 1 && rows.last_content.is_none_or(|last| index > last) {
                    n = n.min(2);
                }
                let n = n.min(MAX_ROWS - table.rows.len().min(MAX_ROWS));
                let n = if n == 0 {
                    0
                } else {
                    1 + budget::take_table(n - 1, cost)
                };
                for _ in 0..n {
                    table.rows.push(row.clone());
                }
                if header_rows {
                    table.header_rows = table.rows.len();
                }
            }
            _ => {}
        }
    }
}

/// Whether a cell as written holds text, a value or a comment.
fn holds_data(c: &Element) -> bool {
    c.elements().any(|p| {
        p.name.is(TEXT, "p")
            || p.name.is(TEXT, "h")
            || p.name.is(OFFICE, "annotation")
            || p.name.is(DESK, "annotation")
    }) || c
        .attrs
        .iter()
        .any(|(name, _)| name.ns == OFFICE && name.local.ends_with("value"))
}

/// Whether a cell as written holds anything that must keep its place in
/// its row: data or a style, as the end of a row keeps them.
fn cell_has_content(c: &Element) -> bool {
    c.attr(TABLE, "style-name").is_some() || holds_data(c)
}

/// How many rows the rows of a table as written hold that have data, each
/// as often as it repeats, in its groups and headers too.
pub(crate) fn rows_with_data(e: &Element) -> usize {
    e.elements()
        .map(|child| match child.name.local.as_str() {
            _ if child.name.ns != TABLE => 0,
            "table-row" if row_has_content(child) => count(child, "number-rows-repeated"),
            "table-rows" | "table-row-group" | "table-header-rows" => rows_with_data(child),
            _ => 0,
        })
        .fold(0, usize::saturating_add)
}

/// Whether a row as written holds data. A style alone does not count:
/// spreadsheets fill the sheet with rows of styled empty cells when a
/// whole column is formatted, and such a row would keep every filler row
/// before it.
fn row_has_content(r: &Element) -> bool {
    r.elements().any(holds_data)
}

/// Reads a row, and what the bytes of one copy of it weigh. A cell that
/// the budget of the document refuses ends the row: the cells after it
/// would otherwise move into its place.
fn read_row(e: &Element, flow: &dyn Fn(&Element) -> Vec<Paragraph>) -> (TableRow, usize) {
    let mut row = TableRow {
        style: e.attr(TABLE, "style-name").map(str::to_owned),
        cells: Vec::new(),
    };
    let mut bytes = 0usize;
    let cells: Vec<&Element> = e
        .elements()
        .filter(|c| c.name.is(TABLE, "covered-table-cell") || c.name.is(TABLE, "table-cell"))
        .collect();
    let last_content = cells.iter().rposition(|c| cell_has_content(c));
    for (i, &c) in cells.iter().enumerate() {
        let covered = c.name.is(TABLE, "covered-table-cell");
        let before = budget::table_left();
        let value_type = c
            .attr(OFFICE, "value-type")
            .or_else(|| c.attr(crate::ns::CALCEXT, "value-type"))
            .map(str::to_owned);
        let value = match value_type.as_deref() {
            Some("date") => c.attr(OFFICE, "date-value"),
            Some("time") => c.attr(OFFICE, "time-value"),
            Some("boolean") => c.attr(OFFICE, "boolean-value"),
            Some("string") => c.attr(OFFICE, "string-value"),
            Some(_) => c.attr(OFFICE, "value"),
            None => None,
        }
        .map(str::to_owned);
        let cell = TableCell {
            covered,
            style: c.attr(TABLE, "style-name").map(str::to_owned),
            validation: c.attr(TABLE, "content-validation-name").map(str::to_owned),
            look: {
                let name = |name| c.attr(DESK, name).map(str::to_owned);
                let (paragraph, text) = (name("paragraph-style-name"), name("text-style-name"));
                (paragraph.is_some() || text.is_some()).then_some((paragraph, text))
            },
            value_type,
            value,
            currency: c.attr(OFFICE, "currency").map(str::to_owned),
            formula: c.attr(TABLE, "formula").map(str::to_owned),
            matrix: {
                let side = |name| {
                    let side = c.attr(TABLE, name)?.trim().parse::<u32>().ok();
                    side.filter(|n| *n > 0)
                };
                side("number-matrix-columns-spanned").zip(side("number-matrix-rows-spanned"))
            },
            columns_spanned: c
                .attr(TABLE, "number-columns-spanned")
                .and_then(|n| n.trim().parse().ok())
                .unwrap_or(1),
            rows_spanned: c
                .attr(TABLE, "number-rows-spanned")
                .and_then(|n| n.trim().parse().ok())
                .unwrap_or(1),
            paragraphs: flow(c),
            annotations: c
                .elements()
                .filter(|a| a.name.is(OFFICE, "annotation") || a.name.is(DESK, "annotation"))
                .map(crate::read::read_annotation)
                .collect(),
        };
        let empty = cell.paragraphs.is_empty() && cell.value.is_none();
        let mut n = count(c, "number-columns-repeated");
        // Empty cells repeated to the edge of the sheet; those before a
        // cell that holds something are kept, or it would move.
        if empty && n > 1 && last_content.is_none_or(|last| i > last) {
            n = n.min(2);
        }
        let wanted = n.min(MAX_COLUMNS - row.cells.len().min(MAX_COLUMNS));
        // The first copy costs a cell: its content was in the file. Each
        // other copy costs that content again, and what reading it cost,
        // such as the copies a table inside made.
        let nested = budget::spent(before, budget::table_left());
        let copy = Cost {
            cells: 1 + nested.cells,
            bytes: budget::weight(c) + nested.bytes,
        };
        let first = Cost { cells: 1, bytes: 0 };
        let n = match budget::take_table(wanted.min(1), first) {
            0 => 0,
            _ => 1 + budget::take_table(wanted - 1, copy),
        };
        for _ in 0..n {
            row.cells.push(cell.clone());
        }
        bytes = bytes.saturating_add(copy.bytes.saturating_mul(n));
        if n < wanted {
            break;
        }
    }
    // Empty cells at the end of a row stand for nothing.
    while row
        .cells
        .last()
        .is_some_and(|c| c.paragraphs.is_empty() && c.value.is_none() && c.style.is_none())
        && row.cells.len() > 1
    {
        row.cells.pop();
    }
    (row, bytes)
}

/// Writes a `table:table`. `flow` writes the paragraphs of a cell.
pub(crate) fn write_table(w: &mut Writer, table: &Table, flow: &dyn Fn(&mut Writer, &[Paragraph])) {
    write_table_with(w, table, flow, &|_| {});
}

/// Writes a `table:table` with what `first` writes before its columns,
/// as the `table:shapes` of a sheet.
pub(crate) fn write_table_with(
    w: &mut Writer,
    table: &Table,
    flow: &dyn Fn(&mut Writer, &[Paragraph]),
    first: &dyn Fn(&mut Writer),
) {
    w.start("table:table");
    w.attr_opt("table:name", table.name.as_deref());
    w.attr_opt("table:style-name", table.style.as_deref());
    w.attr_opt("table:template-name", table.template.as_deref());
    w.attr_opt("desk:table", table.desk.as_deref());
    first(w);
    let header_columns = table.header_columns.min(table.columns.len());
    for (i, column) in table.columns.iter().enumerate() {
        if i == 0 && header_columns > 0 {
            w.start("table:table-header-columns");
        }
        w.start("table:table-column");
        w.attr_opt("table:style-name", column.style.as_deref());
        w.attr_opt(
            "table:default-cell-style-name",
            column.default_cell_style.as_deref(),
        );
        w.end();
        if i + 1 == header_columns {
            w.end();
        }
    }
    let header_rows = table.header_rows.min(table.rows.len());
    for (i, row) in table.rows.iter().enumerate() {
        if i == 0 && header_rows > 0 {
            w.start("table:table-header-rows");
        }
        w.start("table:table-row");
        w.attr_opt("table:style-name", row.style.as_deref());
        for cell in &row.cells {
            write_cell(w, cell, flow);
        }
        w.end();
        if i + 1 == header_rows {
            w.end();
        }
    }
    w.end();
}

fn write_cell(w: &mut Writer, cell: &TableCell, flow: &dyn Fn(&mut Writer, &[Paragraph])) {
    w.start(if cell.covered {
        "table:covered-table-cell"
    } else {
        "table:table-cell"
    });
    w.attr_opt("table:style-name", cell.style.as_deref());
    w.attr_opt("table:content-validation-name", cell.validation.as_deref());
    if let Some((paragraph, text)) = &cell.look {
        w.attr_opt("desk:paragraph-style-name", paragraph.as_deref());
        w.attr_opt("desk:text-style-name", text.as_deref());
    }
    if !cell.covered {
        if cell.columns_spanned > 1 {
            w.attr(
                "table:number-columns-spanned",
                &cell.columns_spanned.to_string(),
            );
        }
        if cell.rows_spanned > 1 {
            w.attr("table:number-rows-spanned", &cell.rows_spanned.to_string());
        }
    }
    w.attr_opt("table:formula", cell.formula.as_deref());
    if let Some((columns, rows)) = cell.matrix.filter(|_| !cell.covered) {
        w.attr("table:number-matrix-columns-spanned", &columns.to_string());
        w.attr("table:number-matrix-rows-spanned", &rows.to_string());
    }
    if let Some(kind) = &cell.value_type {
        w.attr("office:value-type", kind);
        w.attr_opt("office:currency", cell.currency.as_deref());
        if let Some(value) = &cell.value {
            let name = match kind.as_str() {
                "date" => "office:date-value",
                "time" => "office:time-value",
                "boolean" => "office:boolean-value",
                "string" => "office:string-value",
                _ => "office:value",
            };
            w.attr(name, value);
        }
    }
    for (n, annotation) in cell.annotations.iter().enumerate() {
        crate::write::write_annotation(w, n > 0, annotation);
    }
    flow(w, &cell.paragraphs);
    w.end();
}

/// Reads the table properties of a style.
pub(crate) fn table_properties(
    style: &Element,
    border: &dyn Fn(&str) -> Option<Border>,
) -> TableProperties {
    let length =
        |e: Option<&Element>, ns, name| e.and_then(|e| e.attr(ns, name)).and_then(Length::parse);
    let table = style.child(STYLE, "table-properties");
    let column = style.child(STYLE, "table-column-properties");
    let row = style.child(STYLE, "table-row-properties");
    let cell = style.child(STYLE, "table-cell-properties");
    let fo = crate::ns::FO;
    let side = |name: &str| {
        let e = cell?;
        e.attr(fo, &format!("border-{name}"))
            .or_else(|| e.attr(fo, "border"))
            .and_then(border)
    };
    TableProperties {
        width: length(table, STYLE, "width"),
        writing_mode: table
            .and_then(|t| t.attr(STYLE, "writing-mode"))
            .and_then(crate::WritingMode::parse),
        break_before: table.and_then(crate::read::break_before),
        page_number: table.and_then(crate::read::page_number),
        column_width: length(column, STYLE, "column-width"),
        row_height: length(row, STYLE, "row-height"),
        min_row_height: length(row, STYLE, "min-row-height"),
        background: cell
            .and_then(|c| c.attr(fo, "background-color"))
            .and_then(Color::parse),
        background_image: cell
            .and_then(|c| c.child(STYLE, "background-image"))
            .and_then(|image| {
                Some(BackgroundImage {
                    href: image.attr(crate::ns::XLINK, "href")?.to_owned(),
                    repeat: image.attr(STYLE, "repeat").unwrap_or("repeat").to_owned(),
                })
            }),
        border_top: side("top"),
        border_bottom: side("bottom"),
        border_left: side("left"),
        border_right: side("right"),
        padding: length(cell, fo, "padding").or_else(|| length(cell, fo, "padding-left")),
        vertical_align: cell
            .and_then(|c| c.attr(STYLE, "vertical-align"))
            .map(str::to_owned),
        wrap_option: cell
            .and_then(|c| c.attr(fo, "wrap-option"))
            .map(str::to_owned),
        // An attribute of the style itself, which its reader takes.
        data_style: None,
        maps: Vec::new(),
    }
}

/// Writes the table properties of a style, before its paragraph and text
/// properties.
pub(crate) fn write_table_properties(
    w: &mut Writer,
    t: &TableProperties,
    border: &dyn Fn(Border) -> String,
) {
    if t.width.is_some()
        || t.writing_mode.is_some()
        || t.break_before.is_some()
        || t.page_number.is_some()
    {
        w.start("style:table-properties");
        if let Some(width) = t.width {
            w.attr("style:width", &width.to_string());
        }
        if let Some(mode) = t.writing_mode {
            w.attr("style:writing-mode", mode.name());
        }
        crate::write::write_break(w, t.break_before, t.page_number);
        w.end();
    }
    if let Some(width) = t.column_width {
        w.start("style:table-column-properties")
            .attr("style:column-width", &width.to_string())
            .end();
    }
    if t.row_height.is_some() || t.min_row_height.is_some() {
        w.start("style:table-row-properties");
        if let Some(height) = t.row_height {
            w.attr("style:row-height", &height.to_string());
        }
        if let Some(height) = t.min_row_height {
            w.attr("style:min-row-height", &height.to_string());
        }
        w.end();
    }
    let sides = [
        ("fo:border-top", t.border_top),
        ("fo:border-bottom", t.border_bottom),
        ("fo:border-left", t.border_left),
        ("fo:border-right", t.border_right),
    ];
    if t.background.is_some()
        || t.background_image.is_some()
        || t.padding.is_some()
        || t.vertical_align.is_some()
        || t.wrap_option.is_some()
        || sides.iter().any(|(_, b)| b.is_some())
    {
        w.start("style:table-cell-properties");
        // LibreOffice fills a cell of a slide that says nothing.
        let background = t.background.map(|color| color.to_string());
        w.attr(
            "fo:background-color",
            background.as_deref().unwrap_or("transparent"),
        );
        for (name, side) in sides {
            if let Some(side) = side {
                w.attr(name, &border(side));
            }
        }
        if let Some(padding) = t.padding {
            w.attr("fo:padding", &padding.to_string());
        }
        w.attr_opt("style:vertical-align", t.vertical_align.as_deref());
        w.attr_opt("fo:wrap-option", t.wrap_option.as_deref());
        if let Some(image) = &t.background_image {
            w.start("style:background-image")
                .attr("xlink:href", &image.href)
                .attr("xlink:type", "simple")
                .attr("xlink:show", "embed")
                .attr("xlink:actuate", "onLoad")
                .attr("style:repeat", &image.repeat)
                .end();
        }
        w.end();
    }
}

/// A table template of `office:styles` (`table:table-template`): a named
/// look of tables, as the table styles of Desk keep it, by the cell styles
/// of its parts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableTemplate {
    /// `table:name`.
    pub name: String,
    /// The cell style of the first row (`table:first-row`).
    pub first_row: Option<String>,
    /// The cell style of the last row (`table:last-row`).
    pub last_row: Option<String>,
    /// The cell style of the first column (`table:first-column`).
    pub first_column: Option<String>,
    /// The cell style of the body (`table:body`).
    pub body: Option<String>,
    /// The cell style of every other row (`table:even-rows`).
    pub even_rows: Option<String>,
    /// `desk:default-table-style`: whether new tables take it.
    pub default: bool,
}

/// The parts of a table template, by element, with how to reach them.
type TemplatePart = (&'static str, fn(&TableTemplate) -> &Option<String>);

/// The parts of a table template that Desk reads and writes, in the
/// order of the schema.
const TEMPLATE_PARTS: [TemplatePart; 5] = [
    ("table:first-row", |t| &t.first_row),
    ("table:last-row", |t| &t.last_row),
    ("table:first-column", |t| &t.first_column),
    ("table:body", |t| &t.body),
    ("table:even-rows", |t| &t.even_rows),
];

/// Reads a `table:table-template`, or none for another element.
pub(crate) fn table_template(e: &Element) -> Option<TableTemplate> {
    if !e.name.is(TABLE, "table-template") {
        return None;
    }
    // ODF 1.2 named the template with text:style-name.
    let name = e
        .attr(TABLE, "name")
        .or_else(|| e.attr(TEXT, "style-name"))?;
    let part = |local: &str| {
        e.child(TABLE, local)
            .and_then(|p| p.attr(TABLE, "style-name"))
            .map(str::to_owned)
    };
    Some(TableTemplate {
        name: name.to_owned(),
        first_row: part("first-row"),
        last_row: part("last-row"),
        first_column: part("first-column"),
        body: part("body"),
        even_rows: part("even-rows"),
        default: e.attr(DESK, "default-table-style") == Some("true"),
    })
}

/// Writes a `table:table-template`.
pub(crate) fn write_table_template(w: &mut Writer, template: &TableTemplate) {
    // The corners belong to the header and footer rows, as Desk draws
    // them; ODF 1.3 asks to say so.
    w.start("table:table-template")
        .attr("table:name", &template.name)
        .attr("table:first-row-start-column", "row")
        .attr("table:first-row-end-column", "row")
        .attr("table:last-row-start-column", "row")
        .attr("table:last-row-end-column", "row");
    if template.default {
        w.attr("desk:default-table-style", "true");
    }
    for (name, part) in TEMPLATE_PARTS {
        if let Some(style) = part(template) {
            w.start(name).attr("table:style-name", style);
            w.end();
        }
    }
    w.end();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(xml: &str) -> Table {
        let xml = format!(
            r#"<table:table xmlns:table="{TABLE}" xmlns:text="{TEXT}" xmlns:office="{OFFICE}">{xml}</table:table>"#
        );
        let e = crate::xml::parse(&xml).unwrap();
        read_table(&e, &crate::read::flow)
    }

    #[test]
    fn what_is_written_once_costs_no_bytes() {
        // Every cell paid for its bytes, so a document with much text in
        // its tables, none of it repeated, lost cells without a word
        // (review of batch 1).
        budget::start_document();
        budget::take_table(
            1,
            Cost {
                cells: 0,
                bytes: budget::MAX_DOCUMENT_BYTES - 10,
            },
        );
        let text = "x".repeat(4096);
        let table = read(&format!(
            r#"<table:table-row><table:table-cell><text:p>{text}</text:p></table:table-cell><table:table-cell><text:p>{text}</text:p></table:table-cell></table:table-row>"#
        ));
        assert_eq!(table.rows.len(), 1);
        assert_eq!(table.rows[0].cells.len(), 2);
        assert!(table.rows[0].cells.iter().all(|c| c.paragraphs.len() == 1));
    }

    #[test]
    fn empty_cells_and_rows_before_others_keep_their_place() {
        // Empty cells or rows repeated were cut to two wherever they
        // were, and what followed them moved (review of batch 1).
        budget::start_document();
        let table = read(
            r#"<table:table-row><table:table-cell><text:p>a</text:p></table:table-cell><table:table-cell table:number-columns-repeated="5"/><table:table-cell><text:p>b</text:p></table:table-cell><table:table-cell table:number-columns-repeated="1000"/></table:table-row><table:table-row table:number-rows-repeated="4"><table:table-cell/></table:table-row><table:table-row><table:table-cell><text:p>c</text:p></table:table-cell></table:table-row><table:table-row table:number-rows-repeated="100000"><table:table-cell/></table:table-row>"#,
        );
        let full = |r: usize, c: usize| !table.rows[r].cells[c].paragraphs.is_empty();
        assert!(full(0, 0) && full(0, 6) && !full(0, 5));
        assert!(full(5, 0));
        assert!(table.rows.len() <= 8, "{}", table.rows.len());
        assert!(table.columns.len() <= 9);
        // Across groups, and with a cell that holds only a style.
        budget::start_document();
        let table = read(
            r#"<table:table-header-rows><table:table-row table:number-rows-repeated="3"><table:table-cell/></table:table-row></table:table-header-rows><table:table-row><table:table-cell table:number-columns-repeated="4"/><table:table-cell table:style-name="ce1"/></table:table-row><table:table-row table:number-rows-repeated="5"><table:table-cell office:value-type="float" office:value="1"/></table:table-row>"#,
        );
        assert_eq!(table.header_rows, 3);
        assert_eq!(table.rows.len(), 9);
        assert_eq!(table.rows[3].cells[4].style.as_deref(), Some("ce1"));
        // A row of values repeated at the end is kept whole.
        assert!(table.rows[8].cells[0].value.is_some());
        // Styled empty rows that fill the sheet after the last value are
        // cut, as other filler rows are.
        budget::start_document();
        let table = read(
            r#"<table:table-row><table:table-cell><text:p>a</text:p></table:table-cell></table:table-row><table:table-row table:number-rows-repeated="1048000"><table:table-cell table:style-name="ce1"/></table:table-row>"#,
        );
        assert!(table.rows.len() <= 3, "{}", table.rows.len());
    }

    #[test]
    fn a_cell_refused_ends_its_row() {
        // The copies of the first cell cannot be paid for: the cell after
        // them took their place (review of batch 1).
        budget::start_document();
        budget::take_table(
            1,
            Cost {
                cells: 0,
                bytes: budget::MAX_DOCUMENT_BYTES - 5,
            },
        );
        let table = read(
            r#"<table:table-row><table:table-cell table:number-columns-repeated="3"><text:p>aaaaaaaaaa</text:p></table:table-cell><table:table-cell><text:p>b</text:p></table:table-cell></table:table-row>"#,
        );
        assert_eq!(table.rows.first().map(|r| r.cells.len()), Some(1));
    }
}
