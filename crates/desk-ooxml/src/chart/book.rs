// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The workbook inside a file that has the data of a chart: Office opens it to
//! change them. One sheet, with a name over each column.

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::error::OoxmlError;
use crate::xml::Xml;

/// The name of its sheet.
pub(super) const SHEET: &str = "Sheet1";

/// The main namespace of a workbook.
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

/// What is under the name of a column.
pub(super) enum Cells<'a> {
    Texts(&'a [String]),
    Numbers(&'a [Option<f64>]),
}

impl Cells<'_> {
    pub(super) fn len(&self) -> usize {
        match self {
            Self::Texts(texts) => texts.len(),
            Self::Numbers(numbers) => numbers.len(),
        }
    }
}

/// A column of the sheet.
pub(super) struct Column<'a> {
    pub(super) name: &'a str,
    pub(super) cells: Cells<'a>,
}

/// The letters of a column, from 0: `A`, and `AA` after `Z`.
pub(super) fn letters(mut column: usize) -> String {
    let mut out = Vec::new();
    loop {
        out.push(char::from(b'A' + (column % 26) as u8));
        if column < 26 {
            break;
        }
        column = column / 26 - 1;
    }
    out.iter().rev().collect()
}

fn text_cell(x: &mut Xml, at: &str, text: &str) {
    if text.is_empty() {
        return;
    }
    x.open("c", &[("r", at), ("t", "inlineStr")]);
    x.open("is", &[]);
    let room: &[_] = match text.trim() == text {
        true => &[],
        false => &[("xml:space", "preserve")],
    };
    x.element("t", room, text);
    x.close("is");
    x.close("c");
}

fn sheet(columns: &[Column<'_>]) -> String {
    let mut x = Xml::new();
    x.open("worksheet", &[("xmlns", MAIN)]);
    x.open("sheetData", &[]);
    let rows = columns.iter().map(|column| column.cells.len()).max();
    let mut columns: Vec<_> = (0..).map(letters).zip(columns).collect();
    x.open("row", &[("r", "1")]);
    for (letters, column) in &columns {
        text_cell(&mut x, &format!("{letters}1"), column.name);
    }
    x.close("row");
    for row in 0..rows.unwrap_or(0) {
        // A long column does not go through the many that ended before it.
        columns.retain(|(_, column)| column.cells.len() > row);
        let number = (row + 2).to_string();
        x.open("row", &[("r", &number)]);
        for (letters, column) in &columns {
            let at = format!("{letters}{number}");
            match &column.cells {
                Cells::Texts(texts) => {
                    text_cell(&mut x, &at, texts.get(row).map_or("", String::as_str));
                }
                Cells::Numbers(numbers) => {
                    if let Some(value) = numbers.get(row).copied().flatten() {
                        x.open("c", &[("r", &at)]);
                        x.element("v", &[], &value.to_string());
                        x.close("c");
                    }
                }
            }
        }
        x.close("row");
    }
    x.close("sheetData");
    x.close("worksheet");
    x.finish()
}

/// The workbook with these columns.
pub(super) fn write(columns: &[Column<'_>]) -> Result<Vec<u8>, OoxmlError> {
    let mut types = Xml::new();
    types.open(
        "Types",
        &[(
            "xmlns",
            "http://schemas.openxmlformats.org/package/2006/content-types",
        )],
    );
    for (extension, kind) in [
        (
            "rels",
            "application/vnd.openxmlformats-package.relationships+xml",
        ),
        ("xml", "application/xml"),
    ] {
        types.empty(
            "Default",
            &[("Extension", extension), ("ContentType", kind)],
        );
    }
    let main = "application/vnd.openxmlformats-officedocument.spreadsheetml";
    for (part, kind) in [
        ("/xl/workbook.xml", "sheet.main+xml"),
        ("/xl/worksheets/sheet1.xml", "worksheet+xml"),
    ] {
        types.empty(
            "Override",
            &[
                ("PartName", part),
                ("ContentType", &format!("{main}.{kind}")),
            ],
        );
    }
    types.close("Types");
    let rels = |kind: &str, target: &str| {
        let mut x = Xml::new();
        x.open("Relationships", &[("xmlns", PACKAGE)]);
        let kind = format!("{REL}/{kind}");
        x.empty(
            "Relationship",
            &[("Id", "rId1"), ("Type", &kind), ("Target", target)],
        );
        x.close("Relationships");
        x.finish()
    };
    let mut book = Xml::new();
    book.open("workbook", &[("xmlns", MAIN), ("xmlns:r", REL)]);
    book.open("sheets", &[]);
    book.empty(
        "sheet",
        &[("name", SHEET), ("sheetId", "1"), ("r:id", "rId1")],
    );
    book.close("sheets");
    book.close("workbook");
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, xml) in [
        ("[Content_Types].xml", types.finish()),
        ("_rels/.rels", rels("officeDocument", "xl/workbook.xml")),
        ("xl/workbook.xml", book.finish()),
        (
            "xl/_rels/workbook.xml.rels",
            rels("worksheet", "worksheets/sheet1.xml"),
        ),
        ("xl/worksheets/sheet1.xml", sheet(columns)),
    ] {
        zip.start_file(name, options)?;
        zip.write_all(xml.as_bytes())?;
    }
    Ok(zip.finish()?.into_inner())
}

#[cfg(test)]
mod tests {
    #[test]
    fn b_366_the_letters_of_columns() {
        for (column, letters) in [(0, "A"), (25, "Z"), (26, "AA"), (701, "ZZ"), (702, "AAA")] {
            assert_eq!(super::letters(column), letters);
        }
    }
}
