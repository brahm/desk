// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Files made to make Desk do far more work than their size, found by
//! the security audit of phase SA.

use std::io::{Cursor, Write};

use desk_odf::{
    DrawKind, Field, MAX_DOCUMENT_CELLS, Unread, most_files, read_odt_within, read_streams,
};

const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" office:version="1.3"><office:body><office:text>"#;
const TAIL: &str = "</office:text></office:body></office:document-content>";

/// S-011: header columns that no row fills still make cells of the
/// table, so they are counted against the budget of the document.
#[test]
fn s011_header_columns_count_against_the_cell_budget() {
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

/// S-010: each picture was bounded alone, so a small package of many
/// pictures that grow took all the memory.
#[test]
fn s010_the_pictures_of_a_package_share_what_they_may_take() {
    let image = |n| {
        format!(
            r#"<text:p><draw:frame svg:width="1cm" svg:height="1cm"><draw:image xlink:href="Pictures/{n}.png"/></draw:frame></text:p>"#
        )
    };
    let head = HEAD.replace(
        "<office:document-content",
        r#"<office:document-content xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink""#,
    );
    let content = format!("{head}{}{}{}{TAIL}", image(1), image(2), image(3));
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut put = |name: &str, bytes: &[u8]| {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(bytes).unwrap();
    };
    put("content.xml", content.as_bytes());
    for n in 1..=3 {
        put(&format!("Pictures/{n}.png"), &[0; 1000]);
    }
    let bytes = zip.finish().unwrap().into_inner();
    let read = |mut left| read_odt_within(&bytes, &mut left).unwrap();
    let document = read(2500);
    assert_eq!(document.pictures.len(), 2);
    let third = "Pictures/3.png".to_owned();
    assert_eq!(document.unread, [(third, Unread::TooLarge)]);
    let document = read(most_files(bytes.len()));
    assert_eq!(document.pictures.len(), 3);
    // A large package may hold more.
    assert_eq!(most_files(1 << 30), 4 << 30);
}
