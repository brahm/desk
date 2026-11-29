// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Documents of the current Pages to the model (W169), from archives
//! written by the tests in the form that the import filter of LibreOffice
//! reads (D-011). The documents saved on the Mac stay outside the
//! repository.

use std::io::Write;

use desk_filters::log::{Content, Warning};
use desk_filters::{read_pages, read_pages_at, read_pages_logged};
use desk_iwork::iwa::pages::kind;
use desk_iwork::iwa::{Writer, write_archive};
use desk_model::{Alignment, Field, Length, LineSpacing, StyleFamily};

fn entry(at: u64, id: u64) -> Writer {
    Writer::new().uint(1, at).reference(2, id)
}

fn table(entries: &[Writer]) -> Writer {
    entries.iter().fold(Writer::new(), |t, e| t.message(1, e))
}

/// The archive of a document: Body and Title, a bold character style,
/// and a body of two paragraphs, the second with a footnote and the
/// number of its page.
fn archive() -> Vec<u8> {
    let body_style = Writer::new()
        .message(1, &Writer::new().string(2, "Body"))
        .message(11, &Writer::new().float(3, 11.0).string(5, "Helvetica"))
        .message(
            12,
            &Writer::new()
                .uint(1, 3)
                .float(20, 6.0)
                .message(13, &Writer::new().float(2, 1.5)),
        );
    let title = Writer::new()
        .message(1, &Writer::new().string(2, "Title").reference(3, 20))
        .message(11, &Writer::new().float(3, 24.0))
        .message(12, &Writer::new().uint(1, 2));
    let strong = Writer::new()
        .message(1, &Writer::new().string(2, "Strong"))
        .message(11, &Writer::new().bool(1, true));
    let text = "A title\nSome strong text\u{fffc} on page \u{fffc}.";
    let units: Vec<u16> = text.encode_utf16().collect();
    let objects: Vec<u64> = units
        .iter()
        .enumerate()
        .filter(|(_, u)| **u == 0xfffc)
        .map(|(i, _)| i as u64)
        .collect();
    let body = Writer::new()
        .string(3, text)
        .message(5, &table(&[entry(0, 21), entry(8, 20)]))
        .message(8, &table(&[entry(13, 22), Writer::new().uint(1, 19)]))
        .message(9, &table(&[entry(objects[1], 50)]))
        .message(16, &table(&[entry(objects[0], 40)]));
    let note = Writer::new()
        .string(3, "\u{fffc}A note.")
        .message(5, &table(&[entry(0, 20)]))
        .message(9, &table(&[entry(0, 42)]));
    write_archive(&[
        (
            1,
            kind::DOCUMENT,
            Writer::new()
                .reference(4, 10)
                .float(30, 595.0)
                .float(31, 842.0)
                .float(32, 36.0)
                .float(33, 36.0),
        ),
        (10, kind::TEXT, body),
        (20, kind::PARAGRAPH_STYLE, body_style),
        (21, kind::PARAGRAPH_STYLE, title),
        (22, kind::CHARACTER_STYLE, strong),
        (40, kind::NOTE, Writer::new().reference(2, 41)),
        (41, kind::TEXT, note),
        (42, kind::NOTE_START, Writer::new()),
        (
            50,
            kind::PAGE_FIELD,
            Writer::new().message(1, &Writer::new().uint(2, 0)),
        ),
    ])
}

/// A flat file of Pages: a zip of the package, with the archives in
/// `Index`.
fn flat_file(index: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for (name, bytes) in index {
        zip.start_file(*name, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn check(document: &desk_model::Document) {
    let styles = document.styles();
    let body = styles.paragraph(styles.default_paragraph()).unwrap();
    assert_eq!(&*body.name, "Body");
    let title = styles.by_name(StyleFamily::Paragraph, "Title").unwrap();
    assert_eq!(title.parent(), Some(styles.default_paragraph()));
    assert!(styles.by_name(StyleFamily::Character, "Strong").is_some());
    let first = document.body().get(0).unwrap();
    assert_eq!(first.style(), title.id());
    assert_eq!(first.text(), "A title");
    let format = styles.resolve_paragraph(first.style(), first.attrs());
    assert_eq!(format.alignment, Alignment::Center);
    let second = document.body().get(1).unwrap();
    assert_eq!(second.style(), styles.default_paragraph());
    let format = styles.resolve_paragraph(second.style(), second.attrs());
    assert_eq!(format.alignment, Alignment::Justify);
    assert_eq!(format.space_after, Length::from_points(6));
    assert_eq!(format.line_spacing, LineSpacing::Multiple { percent: 150 });
    let runs: Vec<_> = second.runs().collect();
    let strong = runs.iter().find(|r| r.text() == "strong").unwrap();
    let character = styles.resolve_character(second.style(), strong.style, &strong.attrs);
    assert!(character.weight.is_bold());
    assert_eq!(&*character.font_family, "Helvetica");
    assert_eq!(character.font_size, Length::from_points(11));
    assert!(
        runs.iter()
            .any(|r| matches!(r.attrs.field, Some(Some(Field::PageNumber { .. }))))
    );
    let note = document.notes().iter().next().expect("the note is read");
    assert!(note.paragraphs[0].text().ends_with("A note."));
    let setup = document.page_setup();
    assert_eq!(setup.width, Length::from_points(595));
    assert_eq!(setup.margin_left, Length::from_points(36));
}

#[test]
fn w169_a_flat_file_of_the_current_pages_is_read() {
    let bytes = flat_file(&[
        ("Index/Document.iwa", archive()),
        ("Metadata/DocumentIdentifier", b"x".to_vec()),
    ]);
    check(&read_pages(&bytes).unwrap());
}

#[test]
fn w169_a_package_of_the_current_pages_is_read() {
    // A package folder, with its archives in Index.zip.
    let dir = std::env::temp_dir().join(format!("desk-iwa-{}", std::process::id()));
    let package = dir.join("doc.pages");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::write(
        package.join("Index.zip"),
        flat_file(&[("Index/Document.iwa", archive())]),
    )
    .unwrap();
    let document = read_pages_at(&package);
    std::fs::remove_dir_all(&dir).unwrap();
    check(&document.unwrap());
}

#[test]
fn w169_a_damaged_archive_is_refused() {
    let bytes = flat_file(&[("Index/Document.iwa", vec![0, 200, 0, 0, 1, 2])]);
    assert!(read_pages(&bytes).is_err());
    // Other archives without the document.
    let other = write_archive(&[(5, kind::TEXT, Writer::new())]);
    assert!(read_pages(&flat_file(&[("Index/Other.iwa", other)])).is_err());
}

#[test]
fn w169_a_package_with_its_index_as_a_folder_is_read() {
    let dir = std::env::temp_dir().join(format!("desk-iwa-folder-{}", std::process::id()));
    let package = dir.join("doc.pages");
    std::fs::create_dir_all(package.join("Index/Tables")).unwrap();
    std::fs::write(package.join("Index/Document.iwa"), archive()).unwrap();
    std::fs::write(package.join("Index/Tables/Broken.iwa"), [0, 9, 0, 0]).unwrap();
    let document = read_pages_at(&package);
    std::fs::remove_dir_all(&dir).unwrap();
    check(&document.unwrap());
}

#[test]
fn w169_a_damaged_archive_beside_the_document_is_left_out_and_logged() {
    let bytes = flat_file(&[
        ("Index/Document.iwa", archive()),
        ("Index/Tables/DataList-1.iwa", vec![0, 200, 0, 0, 1]),
    ]);
    let (document, log) = read_pages_logged(&bytes).unwrap();
    check(&document);
    assert!(
        log.entries()
            .iter()
            .any(|e| e.warning == Warning::Content(Content::UnreadObjects))
    );
}

#[test]
fn w169_an_index_zip_is_looked_into_once() {
    // An Index.zip inside an Index.zip inside the flat file.
    let inner = flat_file(&[("Index.zip", flat_file(&[("Index/Document.iwa", archive())]))]);
    let bytes = flat_file(&[("Index.zip", inner)]);
    assert!(read_pages(&bytes).is_err());
    // One level is read.
    let bytes = flat_file(&[("Index.zip", flat_file(&[("Index/Document.iwa", archive())]))]);
    check(&read_pages(&bytes).unwrap());
}
