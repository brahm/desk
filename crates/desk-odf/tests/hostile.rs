// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Files made to make Desk do far more work than their size, found by
//! the security audit of phase SA.

use desk_odf::{DrawKind, Field, MAX_DOCUMENT_CELLS, read_streams};

const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" office:version="1.3"><office:body><office:text>"#;
const TAIL: &str = "</office:text></office:body></office:document-content>";

/// S-008: header columns that no row fills still make cells of the
/// table, so they are counted against the budget of the document.
#[test]
fn s008_header_columns_count_against_the_cell_budget() {
    let table = r#"<table:table><table:table-header-columns><table:table-column table:number-columns-repeated="1024"/></table:table-header-columns><table:table-row table:number-rows-repeated="10000"><table:table-cell><text:p>x</text:p></table:table-cell></table:table-row></table:table>"#;
    let content = format!("{HEAD}{}{TAIL}", table.repeat(50));
    let document = read_streams(&content, None, None).unwrap();
    let cells: usize = document
        .body
        .iter()
        .flat_map(|p| &p.spans)
        .filter_map(|s| match &s.field {
            Some(Field::Object(o)) => match &o.kind {
                DrawKind::Table(t) => Some(t.rows.len().max(1) * t.columns.len().max(1)),
                _ => None,
            },
            _ => None,
        })
        .sum();
    assert!(cells <= MAX_DOCUMENT_CELLS, "{cells} cells");
}
