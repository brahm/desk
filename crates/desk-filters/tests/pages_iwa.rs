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
use desk_model::table::CellText;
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

#[test]
fn w169_lists_are_read_with_their_labels() {
    // A numbered list of two items, a paragraph out of it, and a bulleted
    // item at the second level.
    // 1. at the first level.
    let formats = [0u8];
    let numbered = Writer::new()
        .message(1, &Writer::new().string(2, "Numbered"))
        .bytes(11, &[3, 2])
        .bytes(15, &formats)
        .string(16, "")
        .string(16, "–")
        .bytes(
            12,
            &[18.0f32, 18.0]
                .iter()
                .flat_map(|f| f.to_le_bytes())
                .collect::<Vec<u8>>(),
        );
    let body_style = Writer::new().message(1, &Writer::new().string(2, "Body"));
    let text = "one\ntwo\nout\nsub";
    let body = Writer::new()
        .string(3, text)
        .message(5, &table(&[entry(0, 20)]))
        .message(
            6,
            &table(&[
                Writer::new().uint(1, 0),
                Writer::new().uint(1, 12).uint(2, 1),
            ]),
        )
        .message(
            7,
            &table(&[entry(0, 30), Writer::new().uint(1, 8), entry(12, 30)]),
        );
    let bytes = write_archive(&[
        (1, kind::DOCUMENT, Writer::new().reference(4, 10)),
        (10, kind::TEXT, body),
        (20, kind::PARAGRAPH_STYLE, body_style),
        (30, 2023, numbered),
    ]);
    let document = read_pages(&flat_file(&[("Index/Document.iwa", bytes)])).unwrap();
    let labels: Vec<String> = document
        .styles()
        .list_items(document.body().iter())
        .into_iter()
        .map(|item| item.map_or("-".into(), |i| i.label))
        .collect();
    assert_eq!(labels, ["1.", "2.", "-", "–"]);
    // The paragraphs keep the style they had.
    let styles = document.styles();
    assert!(
        document
            .body()
            .iter()
            .all(|p| p.style() == styles.default_paragraph())
    );
    assert!(styles.by_name(StyleFamily::List, "Numbered").is_some());
}

#[test]
fn w169_sections_with_their_headers_and_footers_are_read() {
    use desk_model::{MarginKind, MarginPages, MarginPlace, Section, Start};
    // Two sections, the second with headers and footers of its own, after
    // a section break.
    let text_of = |s: &str| Writer::new().string(3, s);
    let parts = |header: u64, footer: u64| {
        Writer::new()
            .message(1, &Writer::new().uint(1, header))
            .message(2, &Writer::new().uint(1, footer))
    };
    let body = Writer::new()
        .string(3, "First\u{4}Second")
        .message(5, &table(&[entry(0, 20)]))
        .message(17, &table(&[entry(0, 60), entry(6, 61)]));
    let bytes = write_archive(&[
        (1, kind::DOCUMENT, Writer::new().reference(4, 10)),
        (10, kind::TEXT, body),
        (
            20,
            kind::PARAGRAPH_STYLE,
            Writer::new().message(1, &Writer::new().string(2, "Body")),
        ),
        (60, kind::PAGE_MASTER, Writer::new().reference(25, 70)),
        (
            61,
            kind::PAGE_MASTER,
            Writer::new()
                .bool(17, false)
                .reference(25, 71)
                .reference(23, 72),
        ),
        (70, kind::HEADERS_AND_FOOTERS, parts(80, 81)),
        (71, kind::HEADERS_AND_FOOTERS, parts(82, 83)),
        (
            72,
            kind::HEADERS_AND_FOOTERS,
            Writer::new().message(1, &Writer::new().uint(1, 84)),
        ),
        (80, kind::TEXT, text_of("Header one")),
        (81, kind::TEXT, text_of("Footer one")),
        (82, kind::TEXT, text_of("Header two")),
        (83, kind::TEXT, text_of("Footer two")),
        (84, kind::TEXT, text_of("First page two")),
    ]);
    let document = read_pages(&flat_file(&[("Index/Document.iwa", bytes)])).unwrap();
    let texts: Vec<String> = document.body().iter().map(|p| p.text()).collect();
    assert_eq!(texts, ["First", "Second"]);
    let sections: Vec<(desk_model::NodeId, Section)> = document
        .body()
        .iter()
        .filter_map(|p| match p.attrs().start.clone().flatten().as_deref() {
            Some(Start::Section(section, _)) => Some((p.id(), *section)),
            _ => None,
        })
        .collect();
    assert_eq!(sections.len(), 1);
    assert!(sections[0].1.own_margins);
    assert!(sections[0].1.first_page_different);
    let part = |section, kind, pages| {
        document
            .section_headers_footers(section)
            .get(MarginPlace::new(kind, pages))
            .iter()
            .map(|p| p.text())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        part(None, MarginKind::Header, MarginPages::Default),
        ["Header one"]
    );
    assert_eq!(
        part(None, MarginKind::Footer, MarginPages::Default),
        ["Footer one"]
    );
    let second = Some(sections[0].0);
    assert_eq!(
        part(second, MarginKind::Header, MarginPages::Default),
        ["Header two"]
    );
    assert_eq!(
        part(second, MarginKind::Header, MarginPages::First),
        ["First page two"]
    );
    assert!(document.page_setup().headers);
}

#[test]
fn w169_columns_are_read() {
    let two = Writer::new().message(
        11,
        &Writer::new().message(
            7,
            &Writer::new().message(1, &Writer::new().uint(1, 2).float(2, 0.1)),
        ),
    );
    let body = Writer::new()
        .string(3, "Text")
        .message(5, &table(&[entry(0, 20)]))
        .message(12, &table(&[entry(0, 90)]));
    let bytes = write_archive(&[
        (1, kind::DOCUMENT, Writer::new().reference(4, 10)),
        (10, kind::TEXT, body),
        (
            20,
            kind::PARAGRAPH_STYLE,
            Writer::new().message(1, &Writer::new().string(2, "Body")),
        ),
        (90, kind::SECTION_STYLE, two),
    ]);
    let document = read_pages(&flat_file(&[("Index/Document.iwa", bytes)])).unwrap();
    let columns = document.page_setup().layout.columns;
    assert_eq!(columns.count, 2);
}

#[test]
fn w169_each_section_of_a_page_master_has_its_headers() {
    use desk_model::{MarginKind, MarginPages, MarginPlace, Start};
    // Two sections of the same page master, the second at the end after
    // a section break; a header with a blank line and an empty header of
    // first pages, as a title page without one.
    let body = Writer::new()
        .string(3, "A\u{4}B\u{4}")
        .message(5, &table(&[entry(0, 20)]))
        .message(17, &table(&[entry(0, 60), entry(2, 61), entry(4, 61)]));
    let bytes = write_archive(&[
        (1, kind::DOCUMENT, Writer::new().reference(4, 10)),
        (10, kind::TEXT, body),
        (
            20,
            kind::PARAGRAPH_STYLE,
            Writer::new().message(1, &Writer::new().string(2, "Body")),
        ),
        (60, kind::PAGE_MASTER, Writer::new()),
        (
            61,
            kind::PAGE_MASTER,
            Writer::new()
                .bool(17, false)
                .reference(23, 72)
                .reference(25, 71),
        ),
        (
            71,
            kind::HEADERS_AND_FOOTERS,
            Writer::new().message(1, &Writer::new().uint(1, 80)),
        ),
        (
            72,
            kind::HEADERS_AND_FOOTERS,
            Writer::new().message(1, &Writer::new().uint(1, 81)),
        ),
        (80, kind::TEXT, Writer::new().string(3, "Line\n\nEnd")),
        (81, kind::TEXT, Writer::new().string(3, "")),
    ]);
    let document = read_pages(&flat_file(&[("Index/Document.iwa", bytes)])).unwrap();
    let texts: Vec<String> = document.body().iter().map(|p| p.text()).collect();
    assert_eq!(texts, ["A", "B", ""]);
    let sections: Vec<_> = document
        .body()
        .iter()
        .filter_map(|p| match p.attrs().start.clone().flatten().as_deref() {
            Some(Start::Section(section, _)) => Some((p.id(), *section)),
            _ => None,
        })
        .collect();
    assert_eq!(sections.len(), 2);
    for (id, section) in sections {
        assert!(section.first_page_different);
        let header: Vec<String> = document
            .section_headers_footers(Some(id))
            .get(MarginPlace::new(MarginKind::Header, MarginPages::Default))
            .iter()
            .map(|p| p.text())
            .collect();
        assert_eq!(header, ["Line", "", "End"]);
    }
}

#[test]
fn b097_direction_ruby_and_vertical_text_are_read_from_pages_15() {
    // As Pages 15.4 saved them on the Mac: the direction of each
    // paragraph in field 24 of the text (1 from right to left), the
    // readings of runs in field 18, each an object of type 2042 with its
    // text in field 2, and Vertical Text in field 39 of the document.
    let body = Writer::new()
        .string(3, "One\nTwo kanji\n")
        .message(5, &table(&[entry(0, 20)]))
        .message(
            18,
            &table(&[
                Writer::new().uint(1, 0),
                entry(8, 30),
                Writer::new().uint(1, 13),
            ]),
        )
        .message(
            24,
            &table(&[
                Writer::new().uint(1, 0).uint(2, 1).uint(3, 0),
                Writer::new().uint(1, 4).uint(2, 0).uint(3, 0),
            ]),
        );
    let bytes = write_archive(&[
        (
            1,
            kind::DOCUMENT,
            Writer::new().reference(4, 10).uint(39, 1),
        ),
        (10, kind::TEXT, body),
        (
            20,
            kind::PARAGRAPH_STYLE,
            Writer::new().message(1, &Writer::new().string(2, "Body")),
        ),
        (30, kind::RUBY, Writer::new().string(2, "desu")),
    ]);
    let document = read_pages(&flat_file(&[("Index/Document.iwa", bytes)])).unwrap();
    let body: Vec<_> = document.body().iter().collect();
    assert_eq!(
        body[0].attrs().direction,
        Some(desk_model::Direction::RightToLeft)
    );
    // Natural alignment, the default of Pages, is on the right from right
    // to left, as Pages lights Align Right.
    assert_eq!(body[0].attrs().alignment, Some(Alignment::Right));
    assert_eq!(body[1].attrs().direction, None);
    assert_eq!(body[1].attrs().alignment, None);
    let runs: Vec<_> = body[1]
        .runs()
        .map(|r| (r.text().to_string(), r.attrs.ruby.clone().flatten()))
        .collect();
    assert_eq!(
        runs,
        [
            ("Two ".to_string(), None),
            ("kanji".to_string(), Some("desu".into())),
        ]
    );
    assert!(document.page_setup().vertical);
}

#[test]
fn b097_the_fields_of_pages_15_say_which_pages_have_headers_of_their_own() {
    use desk_model::Start;
    // Pages 15.4 keeps the headers of first, left and right pages in
    // every master: field 28 says whether the first page hides them and
    // field 19 whether left and right pages differ.
    let body = Writer::new()
        .string(3, "A\u{4}B\u{4}")
        .message(5, &table(&[entry(0, 20)]))
        .message(17, &table(&[entry(0, 60), entry(2, 61), entry(4, 62)]));
    let master = |hide: u64, sides: u64| {
        Writer::new()
            .bool(17, false)
            .uint(19, sides)
            .uint(28, hide)
            .reference(23, 70)
            .reference(24, 70)
            .reference(25, 70)
    };
    let bytes = write_archive(&[
        (1, kind::DOCUMENT, Writer::new().reference(4, 10)),
        (10, kind::TEXT, body),
        (
            20,
            kind::PARAGRAPH_STYLE,
            Writer::new().message(1, &Writer::new().string(2, "Body")),
        ),
        (60, kind::PAGE_MASTER, master(0, 0)),
        (61, kind::PAGE_MASTER, master(1, 0)),
        (62, kind::PAGE_MASTER, master(1, 1)),
        (
            70,
            kind::HEADERS_AND_FOOTERS,
            Writer::new().message(1, &Writer::new().uint(1, 80)),
        ),
        (80, kind::TEXT, Writer::new().string(3, "")),
    ]);
    let document = read_pages(&flat_file(&[("Index/Document.iwa", bytes)])).unwrap();
    let sections: Vec<_> = document
        .body()
        .iter()
        .filter_map(|p| match p.attrs().start.clone().flatten().as_deref() {
            Some(Start::Section(section, _)) => Some((
                section.first_page_different,
                section.hide_first,
                section.left_right_different,
            )),
            _ => None,
        })
        .collect();
    assert_eq!(sections, [(false, true, false), (false, true, true)]);
    let first = document.page_setup().section;
    assert!(!first.first_page_different && !first.hide_first && !first.left_right_different);
}

fn pixel_png() -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[10, 20, 30, 255]).unwrap();
    }
    bytes
}

/// The placement of an object at a position, of a size.
fn placement(x: f32, y: f32, w: f32, h: f32) -> Writer {
    Writer::new().message(
        1,
        &Writer::new()
            .message(1, &Writer::new().float(1, x).float(2, y))
            .message(2, &Writer::new().float(1, w).float(2, h)),
    )
}

#[test]
fn w169_objects_on_the_pages_and_in_the_text_are_read() {
    use desk_iwork::iwa::pages::object;
    use desk_model::{Anchor, ObjectKind};
    // A picture on the first page and a group of a shape on the second,
    // a text box in the line of the text, and a table, which is left out.
    let body = Writer::new()
        .string(3, "A\u{fffc}B")
        .message(5, &table(&[entry(0, 20)]))
        .message(9, &table(&[entry(1, 40)]));
    let page = |number: u64, objects: &[u64]| {
        objects.iter().fold(Writer::new().uint(1, number), |p, id| {
            p.message(4, &Writer::new().reference(1, *id))
        })
    };
    let pages = Writer::new()
        .message(1, &page(0, &[50, 70]))
        .message(1, &page(1, &[60]));
    let metadata = Writer::new().message(
        4,
        &Writer::new()
            .uint(1, 900)
            .string(3, "photo.png")
            .string(4, "photo-900.png"),
    );
    let bytes = write_archive(&[
        (
            1,
            kind::DOCUMENT,
            Writer::new().reference(4, 10).reference(3, 30),
        ),
        (2, 11006, metadata),
        (10, kind::TEXT, body),
        (
            20,
            kind::PARAGRAPH_STYLE,
            Writer::new().message(1, &Writer::new().string(2, "Body")),
        ),
        (30, kind::PAGE_GROUP, pages),
        (40, object::ATTACHMENT, Writer::new().reference(1, 41)),
        (
            41,
            object::SHAPE,
            Writer::new()
                .message(
                    1,
                    &Writer::new().message(1, &placement(0.0, 0.0, 100.0, 40.0)),
                )
                .reference(2, 42),
        ),
        (42, kind::TEXT, Writer::new().string(3, "Inside")),
        (
            50,
            object::IMAGE,
            Writer::new()
                // With its Description (B-093).
                .message(
                    1,
                    &placement(72.0, 144.0, 200.0, 100.0).string(8, "A gray square"),
                )
                .reference(15, 900),
        ),
        (
            60,
            object::GROUP,
            Writer::new()
                .message(1, &placement(10.0, 20.0, 50.0, 50.0))
                .message(2, &Writer::new().uint(1, 61))
                .message(2, &Writer::new().uint(1, 60)),
        ),
        (
            61,
            object::SHAPE,
            Writer::new().message(
                1,
                &Writer::new()
                    .message(1, &placement(0.0, 0.0, 50.0, 50.0))
                    .message(
                        3,
                        &Writer::new().message(4, &Writer::new().uint(1, 1).float(2, 6.0)),
                    ),
            ),
        ),
        (70, object::TABLE, Writer::new()),
    ]);
    let file = flat_file(&[
        ("Index/Document.iwa", bytes),
        ("Data/photo-900.png", pixel_png()),
    ]);
    let (document, log) = read_pages_logged(&file).unwrap();
    let objects = document.objects();
    assert_eq!(objects.len(), 3, "{objects:?}");
    let picture = objects
        .iter()
        .find(|o| matches!(o.kind, ObjectKind::Image(_)))
        .unwrap();
    assert_eq!(picture.frame.x, Length::from_pt(72.0));
    assert_eq!(picture.frame.y, Length::from_pt(144.0));
    assert_eq!(picture.frame.width, Length::from_pt(200.0));
    assert_eq!(
        picture.picture.description.as_deref(),
        Some("A gray square")
    );
    let group = objects
        .iter()
        .find(|o| matches!(o.kind, ObjectKind::Group(_)))
        .unwrap();
    let ObjectKind::Group(children) = &group.kind else {
        unreachable!()
    };
    assert_eq!(children.len(), 1);
    assert!(matches!(children[0].kind, ObjectKind::Shape(_)));
    let inline = objects
        .iter()
        .find(|o| matches!(o.kind, ObjectKind::TextBox(_)))
        .unwrap();
    assert_eq!(inline.anchor, Anchor::InText);
    // The table, and the group inside itself, are left out and logged.
    assert!(
        log.entries()
            .iter()
            .any(|e| e.warning == Warning::Content(Content::FloatingObjects))
    );
}

#[test]
fn w169_the_text_of_objects_is_read_as_their_own() {
    use desk_iwork::iwa::pages::object;
    use desk_model::{MarginKind, MarginPages, MarginPlace, ObjectKind};
    // A text box on the page with a note in its text, which is not a
    // note of the body, and a text box in the line of a header.
    let text_box = |text: u64| {
        Writer::new()
            .message(
                1,
                &Writer::new().message(1, &placement(0.0, 0.0, 100.0, 40.0)),
            )
            .reference(2, text)
    };
    let body = Writer::new()
        .string(3, "Body")
        .message(5, &table(&[entry(0, 20)]))
        .message(17, &table(&[entry(0, 60)]));
    let boxed = Writer::new()
        .string(3, "Boxed\u{fffc}")
        .message(16, &table(&[entry(5, 46)]));
    let header = Writer::new()
        .string(3, "H\u{fffc}")
        .message(9, &table(&[entry(1, 51)]));
    let bytes = write_archive(&[
        (
            1,
            kind::DOCUMENT,
            Writer::new().reference(4, 10).reference(3, 30),
        ),
        (10, kind::TEXT, body),
        (
            20,
            kind::PARAGRAPH_STYLE,
            Writer::new().message(1, &Writer::new().string(2, "Body")),
        ),
        (
            30,
            kind::PAGE_GROUP,
            Writer::new().message(
                1,
                &Writer::new()
                    .uint(1, 0)
                    .message(4, &Writer::new().reference(1, 40)),
            ),
        ),
        (40, object::SHAPE, text_box(45)),
        (45, kind::TEXT, boxed),
        (46, kind::NOTE, Writer::new().reference(2, 47)),
        (47, kind::TEXT, Writer::new().string(3, "Note")),
        (51, object::ATTACHMENT, Writer::new().reference(1, 52)),
        (52, object::SHAPE, text_box(53)),
        (53, kind::TEXT, Writer::new().string(3, "Confidential")),
        (60, kind::PAGE_MASTER, Writer::new().reference(25, 70)),
        (
            70,
            kind::HEADERS_AND_FOOTERS,
            Writer::new().message(1, &Writer::new().uint(1, 80)),
        ),
        (80, kind::TEXT, header),
    ]);
    let document = read_pages(&flat_file(&[("Index/Document.iwa", bytes)])).unwrap();
    assert!(document.notes().iter().next().is_none());
    let texts: Vec<String> = document
        .objects()
        .iter()
        .filter_map(|o| match &o.kind {
            ObjectKind::TextBox(t) => Some(t.paragraphs.iter().map(|p| p.text()).collect()),
            _ => None,
        })
        .collect();
    assert!(texts.contains(&"Confidential".to_owned()), "{texts:?}");
    assert!(texts.iter().any(|t| t.starts_with("Boxed")), "{texts:?}");
    let header: Vec<String> = document
        .section_headers_footers(None)
        .get(MarginPlace::new(MarginKind::Header, MarginPages::Default))
        .iter()
        .map(|p| p.text())
        .collect();
    assert_eq!(header.len(), 1);
}

#[test]
fn w169_groups_that_name_the_same_objects_again_stop() {
    use desk_iwork::iwa::pages::object;
    // Eight levels of groups, each naming the next a hundred times.
    let mut objects = vec![
        (
            1,
            kind::DOCUMENT,
            Writer::new().reference(4, 10).reference(3, 30),
        ),
        (10, kind::TEXT, Writer::new().string(3, "Body")),
        (
            30,
            kind::PAGE_GROUP,
            Writer::new().message(
                1,
                &Writer::new()
                    .uint(1, 0)
                    .message(4, &Writer::new().reference(1, 100)),
            ),
        ),
    ];
    for level in 0..8u64 {
        let group = (0..100).fold(
            Writer::new().message(1, &placement(0.0, 0.0, 10.0, 10.0)),
            |g, _| g.message(2, &Writer::new().uint(1, 101 + level)),
        );
        objects.push((100 + level, object::GROUP, group));
    }
    objects.push((
        108,
        object::SHAPE,
        Writer::new().message(1, &Writer::new().message(1, &placement(0.0, 0.0, 1.0, 1.0))),
    ));
    let bytes = write_archive(&objects);
    let started = std::time::Instant::now();
    let _ = read_pages(&flat_file(&[("Index/Document.iwa", bytes)]));
    assert!(started.elapsed() < std::time::Duration::from_secs(30));
}

#[test]
fn w169_tables_are_read_with_what_their_cells_hold() {
    use desk_iwork::iwa::pages::{object, table};
    use desk_model::ObjectKind;
    use desk_model::table::{Content, Num};
    // A table of two rows and three columns, on the page: a text, a
    // number as a decimal and a text with its paragraphs in the first
    // row, a date in the second.
    let record = |flags: u32, payload: &[u8]| {
        let mut bytes = vec![5, 0, 0, 0, 0, 0, 0, 0];
        bytes.extend(flags.to_le_bytes());
        bytes.extend(payload);
        bytes
    };
    let mut decimal = [0u8; 16];
    decimal[0] = 42;
    decimal[14..16].copy_from_slice(&12_352u16.to_le_bytes());
    let row = |cells: &[Vec<u8>]| {
        let mut data = Vec::new();
        let mut places = Vec::new();
        for cell in cells {
            places.extend(u16::try_from(data.len()).unwrap().to_le_bytes());
            data.extend(cell);
        }
        (data, places)
    };
    let (first, first_places) = row(&[
        record(8, &3u32.to_le_bytes()),
        record(1, &decimal),
        record(0x10, &1u32.to_le_bytes()),
    ]);
    let (second, second_places) = row(&[record(4, &(86_400.0f64).to_le_bytes())]);
    let tile = Writer::new()
        .message(
            5,
            &Writer::new()
                .uint(1, 0)
                .bytes(6, &first)
                .bytes(7, &first_places),
        )
        .message(
            5,
            &Writer::new()
                .uint(1, 1)
                .bytes(6, &second)
                .bytes(7, &second_places),
        );
    let grid = Writer::new()
        .message(1, &Writer::new().reference(2, 230))
        .reference(2, 231)
        .message(
            3,
            &Writer::new().message(1, &Writer::new().uint(1, 0).reference(2, 220)),
        )
        .reference(4, 240)
        .reference(17, 241);
    let model = Writer::new()
        .uint(6, 2)
        .uint(7, 3)
        .string(8, "Prices")
        .uint(9, 1)
        .message(4, &grid);
    let bytes = write_archive(&[
        (
            1,
            kind::DOCUMENT,
            Writer::new().reference(4, 10).reference(3, 30),
        ),
        (10, kind::TEXT, Writer::new().string(3, "Body")),
        (
            30,
            kind::PAGE_GROUP,
            Writer::new().message(
                1,
                &Writer::new()
                    .uint(1, 0)
                    .message(4, &Writer::new().reference(1, 200)),
            ),
        ),
        (
            200,
            object::TABLE,
            Writer::new()
                .message(1, &placement(72.0, 72.0, 300.0, 40.0))
                .reference(2, 210),
        ),
        (210, table::MODEL, model),
        (220, table::TILE, tile),
        (
            230,
            table::LINES,
            Writer::new().message(2, &Writer::new().uint(1, 1).float(2, 30.0)),
        ),
        (
            231,
            table::LINES,
            Writer::new().message(2, &Writer::new().uint(1, 0).float(2, 120.0)),
        ),
        (
            240,
            table::LIST,
            Writer::new()
                .uint(1, 1)
                .message(3, &Writer::new().uint(1, 3).string(3, "Apple")),
        ),
        (
            241,
            table::LIST,
            Writer::new()
                .uint(1, 8)
                .message(3, &Writer::new().uint(1, 1).reference(9, 250)),
        ),
        (250, kind::TEXT, Writer::new().string(3, "Two\nlines")),
    ]);
    let document = read_pages(&flat_file(&[("Index/Document.iwa", bytes)])).unwrap();
    let objects = document.objects();
    let ObjectKind::Table(table) = &objects.iter().next().unwrap().kind else {
        panic!("{objects:?}")
    };
    assert_eq!(table.cell(0, 0).content, Content::Text("Apple".into()));
    assert_eq!(table.cell(0, 1).content, Content::Number(Num(42.0)));
    assert!(matches!(
        &table.cell(0, 2).content,
        Content::Text(t) if t.plain().contains("lines")
    ));
    assert_eq!(table.cell(1, 0).content, Content::Date(Num(36_893.0)));
}

#[test]
fn w169_objects_have_the_look_of_their_styles() {
    use desk_iwork::iwa::pages::{object, style};
    use desk_model::Fill;
    let rgb = |r: f32, g: f32, b: f32| Writer::new().float(3, r).float(4, g).float(5, b);
    // A shape whose style fills it red, with an opacity of a half, and
    // takes its line and shadow from its parent.
    let parent = Writer::new().message(
        1,
        &Writer::new().message(
            11,
            &Writer::new()
                .message(
                    2,
                    &Writer::new().message(1, &rgb(0.0, 0.0, 1.0)).float(2, 2.0),
                )
                .message(4, &Writer::new().float(3, 5.0).float(5, 0.5)),
        ),
    );
    let own = Writer::new().message(
        1,
        &Writer::new()
            .message(1, &Writer::new().reference(3, 301))
            .message(
                11,
                &Writer::new()
                    .message(1, &Writer::new().message(1, &rgb(1.0, 0.0, 0.0)))
                    .float(3, 0.5)
                    // An open arrow at its head.
                    .message(
                        6,
                        &Writer::new()
                            .message(1, &Writer::new())
                            .string(5, "Open Arrow"),
                    ),
            ),
    );
    let bytes = write_archive(&[
        (
            1,
            kind::DOCUMENT,
            Writer::new().reference(4, 10).reference(3, 30),
        ),
        (10, kind::TEXT, Writer::new().string(3, "Body")),
        (
            30,
            kind::PAGE_GROUP,
            Writer::new().message(
                1,
                &Writer::new()
                    .uint(1, 0)
                    .message(4, &Writer::new().reference(1, 40)),
            ),
        ),
        (
            40,
            object::SHAPE,
            Writer::new().message(
                1,
                &Writer::new()
                    .message(1, &placement(0.0, 0.0, 50.0, 50.0))
                    .reference(2, 300)
                    .message(
                        3,
                        &Writer::new().message(4, &Writer::new().uint(1, 1).float(2, 5.0)),
                    ),
            ),
        ),
        (300, style::GRAPHIC, own),
        (301, style::GRAPHIC, parent),
    ]);
    let document = read_pages(&flat_file(&[("Index/Document.iwa", bytes)])).unwrap();
    let shape = document.objects().iter().next().unwrap().clone();
    let Some(Fill::Color(fill)) = shape.style.fill else {
        panic!("{:?}", shape.style)
    };
    assert_eq!((fill.r, fill.g, fill.b), (255, 0, 0));
    assert_eq!(shape.style.opacity, 50);
    let stroke = shape.style.stroke.unwrap();
    assert_eq!(stroke.width, Length::from_pt(2.0));
    assert_eq!(stroke.color.b, 255);
    assert_eq!(stroke.end, desk_model::LineEnd::OpenArrow);
    assert_eq!(stroke.start, desk_model::LineEnd::None);
    assert_eq!(shape.style.shadow.unwrap().offset, Length::from_pt(5.0));
}

#[test]
fn b098_contact_and_curved_shadows_are_read() {
    use desk_iwork::iwa::pages::{object, style};
    use desk_model::ShadowKind;
    // The shadow of the style of a shape, as Pages 15.4 saves its kinds:
    // 7 is the kind, 9 → 2 the sine of the angle a contact shadow is seen
    // from, 10 → 1 how far a curved one bends.
    let read = |shadow: Writer| {
        let own = Writer::new().message(
            1,
            &Writer::new().message(11, &Writer::new().message(4, &shadow)),
        );
        let bytes = write_archive(&[
            (
                1,
                kind::DOCUMENT,
                Writer::new().reference(4, 10).reference(3, 30),
            ),
            (10, kind::TEXT, Writer::new().string(3, "Body")),
            (
                30,
                kind::PAGE_GROUP,
                Writer::new().message(
                    1,
                    &Writer::new()
                        .uint(1, 0)
                        .message(4, &Writer::new().reference(1, 40)),
                ),
            ),
            (
                40,
                object::SHAPE,
                Writer::new().message(
                    1,
                    &Writer::new()
                        .message(1, &placement(0.0, 0.0, 50.0, 50.0))
                        .reference(2, 300),
                ),
            ),
            (300, style::GRAPHIC, own),
        ]);
        let document = read_pages(&flat_file(&[("Index/Document.iwa", bytes)])).unwrap();
        let shape = document.objects().iter().next().unwrap().clone();
        shape.style.shadow
    };
    let shadow = |kind: u64| {
        Writer::new()
            .float(3, 0.0)
            .uint(4, 28)
            .float(5, 0.75)
            .uint(6, 1)
            .uint(7, kind)
    };
    let contact = read(shadow(1).message(9, &Writer::new().float(2, 0.5))).unwrap();
    assert_eq!(contact.kind, ShadowKind::Contact { perspective: 3000 });
    assert_eq!((contact.blur, contact.opacity), (Length::from_pt(28.0), 75));
    let curved = read(shadow(2).message(10, &Writer::new().float(1, -0.123))).unwrap();
    assert_eq!(curved.kind, ShadowKind::Curved { curvature: -12 });
    // Bent outward as far as it goes, and a kind that is not known.
    let outward = read(shadow(2).message(10, &Writer::new().float(1, 4.0))).unwrap();
    assert_eq!(outward.kind, ShadowKind::Curved { curvature: 100 });
    assert_eq!(read(shadow(9)).unwrap().kind, ShadowKind::Drop);
    // A contact shadow that says no angle is seen from 10 degrees.
    assert_eq!(read(shadow(1)).unwrap().kind, ShadowKind::CONTACT);
}

#[test]
fn w169_tables_have_the_look_of_their_styles() {
    use desk_iwork::iwa::pages::{object, table};
    use desk_model::ObjectKind;
    use desk_model::table::{CellFill, Rgba, VAlign};
    let rgb = |r: f32, g: f32, b: f32| Writer::new().float(3, r).float(4, g).float(5, b);
    let fill = |r, g, b| Writer::new().message(1, &rgb(r, g, b));
    // A table of three rows and two columns with a header row. Its body
    // is green, its header row blue and bold, its rows alternate yellow,
    // the last cell is red with its text in the middle, and a thick
    // line runs above the second row.
    let record = |flags: u32, payload: &[u8]| {
        let mut bytes = vec![5, 0, 0, 0, 0, 0, 0, 0];
        bytes.extend(flags.to_le_bytes());
        bytes.extend(payload);
        bytes
    };
    // The first cell of the last row names a style that only puts its
    // text at the bottom, and keeps the fill of the body.
    let mut cells = record(0x20, &2u32.to_le_bytes());
    cells.extend(record(0x20, &1u32.to_le_bytes()));
    let tile = Writer::new().message(
        5,
        &Writer::new()
            .uint(1, 2)
            .bytes(6, &cells)
            .bytes(7, &[0, 0, 16, 0]),
    );
    let grid = Writer::new()
        .message(
            3,
            &Writer::new().message(1, &Writer::new().uint(1, 0).reference(2, 220)),
        )
        .reference(5, 240);
    let model = Writer::new()
        .uint(6, 3)
        .uint(7, 2)
        .uint(9, 1)
        .reference(3, 280)
        .message(4, &grid)
        .reference(18, 260)
        .reference(19, 261)
        .reference(25, 270)
        .reference(49, 290);
    let cell_style = |props: Writer| Writer::new().message(11, &props);
    // The room around the text of the last cell.
    let sides = (1..=4).fold(Writer::new(), |sides, side| sides.float(side, 12.0));
    let bytes = write_archive(&[
        (
            1,
            kind::DOCUMENT,
            Writer::new().reference(4, 10).reference(3, 30),
        ),
        (10, kind::TEXT, Writer::new().string(3, "Body")),
        (
            30,
            kind::PAGE_GROUP,
            Writer::new().message(
                1,
                &Writer::new()
                    .uint(1, 0)
                    .message(4, &Writer::new().reference(1, 200)),
            ),
        ),
        (
            200,
            object::TABLE,
            Writer::new()
                .message(1, &placement(72.0, 72.0, 200.0, 60.0))
                .reference(2, 210),
        ),
        (210, table::MODEL, model),
        (220, table::TILE, tile),
        (
            240,
            table::LIST,
            Writer::new()
                .uint(1, 4)
                .message(3, &Writer::new().uint(1, 1).reference(4, 262))
                .message(3, &Writer::new().uint(1, 2).reference(4, 263)),
        ),
        (263, table::CELL_STYLE, cell_style(Writer::new().uint(8, 2))),
        (
            260,
            table::CELL_STYLE,
            cell_style(Writer::new().message(1, &fill(0.0, 1.0, 0.0))),
        ),
        (
            261,
            table::CELL_STYLE,
            cell_style(Writer::new().message(1, &fill(0.0, 0.0, 1.0))),
        ),
        (
            262,
            table::CELL_STYLE,
            cell_style(
                Writer::new()
                    .message(1, &fill(1.0, 0.0, 0.0))
                    .uint(8, 1)
                    .message(9, &sides),
            ),
        ),
        (
            270,
            kind::PARAGRAPH_STYLE,
            Writer::new().message(11, &Writer::new().bool(1, true)),
        ),
        (
            280,
            table::TABLE_STYLE,
            // Reverse Table Direction is field 45 (B-097).
            Writer::new().message(
                11,
                &Writer::new()
                    .bool(1, true)
                    .message(2, &fill(1.0, 1.0, 0.0))
                    .uint(45, 1),
            ),
        ),
        (
            290,
            table::GRID_LINES,
            Writer::new()
                .message(6, &Writer::new().reference(1, 291))
                // No line left of the second column, and a line right of
                // the first.
                .message(4, &Writer::new().reference(1, 292))
                .message(5, &Writer::new().reference(1, 293)),
        ),
        (
            292,
            table::GRID_LINE,
            Writer::new().uint(1, 1).message(
                2,
                &Writer::new()
                    .uint(1, 0)
                    .uint(2, 3)
                    .message(3, &Writer::new().float(2, 0.0)),
            ),
        ),
        (
            293,
            table::GRID_LINE,
            Writer::new().uint(1, 0).message(
                2,
                &Writer::new()
                    .uint(1, 0)
                    .uint(2, 3)
                    .message(3, &Writer::new().float(2, 2.0)),
            ),
        ),
        (
            291,
            table::GRID_LINE,
            Writer::new().uint(1, 1).message(
                2,
                &Writer::new()
                    .uint(1, 0)
                    .uint(2, 2)
                    .message(3, &Writer::new().float(2, 3.0)),
            ),
        ),
    ]);
    let document = read_pages(&flat_file(&[("Index/Document.iwa", bytes)])).unwrap();
    let objects = document.objects();
    let ObjectKind::Table(table) = &objects.iter().next().unwrap().kind else {
        panic!("{objects:?}")
    };
    assert_eq!(table.style.body_fill, Some(Rgba::rgb(0, 255, 0)));
    assert_eq!(table.style.header_row_fill, Some(Rgba::rgb(0, 0, 255)));
    assert_eq!(table.style.alternating, Some(Rgba::rgb(255, 255, 0)));
    assert!(table.options.right_to_left);
    let weight = |row| table.cell(row, 0).style.text.letters().weight;
    assert_eq!(weight(0), Some(desk_model::FontWeight::BOLD));
    assert_eq!(weight(1), None);
    let last = &table.cell(2, 1).style;
    assert_eq!(last.fill, Some(CellFill::Color(Rgba::rgb(255, 0, 0))));
    assert_eq!(last.v_align, VAlign::Middle);
    assert_eq!(last.inset, Some(12_000));
    assert_eq!(table.h_border(1, 1).map(|b| b.width), Some(3000));
    assert_eq!(table.h_border(2, 0), None);
    assert_eq!(table.v_border(0, 1).map(|b| b.width), Some(2000));
    let first = &table.cell(2, 0).style;
    assert_eq!(first.fill, None);
    assert_eq!((first.v_align, first.inset), (VAlign::Bottom, None));
}

#[test]
fn b092_merged_cells_and_text_that_does_not_wrap_are_read() {
    use desk_iwork::iwa::pages::{object, table};
    use desk_model::ObjectKind;
    use desk_model::table::Area;
    // A table of four rows and three columns, as Pages 15.4 saves its
    // merged cells: A2:B2 and C3:C4, each a formula of one range (type
    // 67) whose columns (40 → 3) and rows (40 → 4) say their first and
    // last, the last the first when it says none. A4 does not wrap its
    // text: its cell style says 0 in field 3.
    let range = |cols: Writer, rows: Writer| {
        let token = Writer::new().uint(1, 67).message(
            40,
            &Writer::new().message(3, &cols).message(4, &rows).uint(5, 1),
        );
        let tokens = Writer::new()
            .message(1, &token)
            .message(1, &Writer::new().uint(1, 16).uint(2, 168));
        Writer::new().message(1, &tokens)
    };
    let merges = Writer::new().message(
        2,
        &Writer::new()
            .uint(2, 3)
            .message(
                3,
                &Writer::new().uint(1, 0).message(
                    2,
                    &range(
                        Writer::new().uint(1, 0).uint(2, 1),
                        Writer::new().uint(1, 1),
                    ),
                ),
            )
            .message(
                3,
                &Writer::new().uint(1, 1).message(
                    2,
                    &range(
                        Writer::new().uint(1, 2),
                        Writer::new().uint(1, 2).uint(2, 3),
                    ),
                ),
            )
            // One cell, and a range beyond the last row, are left out.
            .message(
                3,
                &Writer::new()
                    .uint(1, 2)
                    .message(2, &range(Writer::new(), Writer::new().uint(1, 3))),
            )
            .message(
                3,
                &Writer::new().uint(1, 3).message(
                    2,
                    &range(Writer::new(), Writer::new().uint(1, 3).uint(2, 9)),
                ),
            ),
    );
    let mut cell = vec![5, 0, 0, 0, 0, 0, 0, 0];
    cell.extend(0x20u32.to_le_bytes());
    cell.extend(1u32.to_le_bytes());
    let tile = Writer::new().message(
        5,
        &Writer::new()
            .uint(1, 3)
            .bytes(6, &cell)
            .bytes(7, &[0, 0, 0xff, 0xff, 0xff, 0xff]),
    );
    let grid = Writer::new()
        .message(
            3,
            &Writer::new().message(1, &Writer::new().uint(1, 0).reference(2, 220)),
        )
        .reference(5, 240);
    let model = Writer::new()
        .uint(6, 4)
        .uint(7, 3)
        .uint(9, 1)
        .message(4, &grid)
        .message(47, &merges);
    let bytes = write_archive(&[
        (
            1,
            kind::DOCUMENT,
            Writer::new().reference(4, 10).reference(3, 30),
        ),
        (10, kind::TEXT, Writer::new().string(3, "Body")),
        (
            30,
            kind::PAGE_GROUP,
            Writer::new().message(
                1,
                &Writer::new()
                    .uint(1, 0)
                    .message(4, &Writer::new().reference(1, 200)),
            ),
        ),
        (
            200,
            object::TABLE,
            Writer::new()
                .message(1, &placement(72.0, 72.0, 200.0, 80.0))
                .reference(2, 210),
        ),
        (210, table::MODEL, model),
        (220, table::TILE, tile),
        (
            240,
            table::LIST,
            Writer::new()
                .uint(1, 4)
                .message(3, &Writer::new().uint(1, 1).reference(4, 250)),
        ),
        (
            250,
            table::CELL_STYLE,
            Writer::new().message(11, &Writer::new().uint(3, 0)),
        ),
    ]);
    let document = read_pages(&flat_file(&[("Index/Document.iwa", bytes)])).unwrap();
    let objects = document.objects();
    let ObjectKind::Table(table) = &objects.iter().next().unwrap().kind else {
        panic!("{objects:?}")
    };
    let area = |row, col, rows, cols| Area {
        row,
        col,
        rows,
        cols,
    };
    assert_eq!(table.merges(), &[area(1, 0, 1, 2), area(2, 2, 2, 1)]);
    assert!(!table.cell(3, 0).style.wrap);
    assert!(table.cell(3, 1).style.wrap);
}

#[test]
fn w169_3d_objects_are_read_with_their_file() {
    use desk_model::ObjectKind;
    // An object of a kind the reader does not know, placed on the page,
    // that keeps a USDZ file of the package (B-088).
    let usdz = std::fs::read(format!(
        "{}/../desk-3d/tests/data/cube-usdc.usdz",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let metadata = Writer::new()
        .message(
            4,
            &Writer::new()
                .uint(1, 77)
                .string(3, "cube.usdz")
                .string(4, "cube-77.usdz"),
        )
        .message(4, &Writer::new().uint(1, 7).string(3, "other.usdz"));
    let bytes = write_archive(&[
        (
            1,
            kind::DOCUMENT,
            Writer::new().reference(4, 10).reference(3, 30),
        ),
        (2, 11006, metadata),
        (10, kind::TEXT, Writer::new().string(3, "Body")),
        (
            30,
            kind::PAGE_GROUP,
            Writer::new().message(
                1,
                &Writer::new()
                    .uint(1, 0)
                    .message(4, &Writer::new().reference(1, 50))
                    .message(4, &Writer::new().reference(1, 51)),
            ),
        ),
        // An object that names another object of the same number as a
        // file is not a 3D object.
        (
            51,
            9_998,
            Writer::new()
                .message(1, &placement(0.0, 0.0, 10.0, 10.0))
                .message(3, &Writer::new().reference(1, 7)),
        ),
        (7, kind::TEXT, Writer::new().string(3, "Seven")),
        (
            50,
            9_999,
            Writer::new()
                .message(
                    1,
                    &placement(100.0, 120.0, 200.0, 150.0).string(8, " A red cube "),
                )
                .message(3, &Writer::new().message(5, &Writer::new().uint(1, 77)))
                // Turned 45 degrees about its Y axis, 30 about its X axis
                // and 300 about its Z axis, in radians (B-093).
                .message(
                    200,
                    &Writer::new().message(
                        3,
                        &Writer::new()
                            .float(1, 45f32.to_radians())
                            .float(2, 30f32.to_radians())
                            .float(3, 300f32.to_radians()),
                    ),
                ),
        ),
    ]);
    let document = read_pages(&flat_file(&[
        ("Index/Document.iwa", bytes),
        ("Data/other.usdz", usdz.clone()),
        ("Data/cube-77.usdz", usdz),
    ]))
    .unwrap();
    let objects = document.objects();
    assert_eq!(objects.iter().count(), 1);
    let object = objects.iter().next().unwrap();
    let ObjectKind::Model(model) = &object.kind else {
        panic!("{:?}", object.kind)
    };
    // Pages turns the right of the model away from the viewer, the yaw
    // of Desk toward it (B-097).
    assert_eq!((model.yaw, model.pitch, model.roll), (-4500, 3000, -6000));
    assert_eq!(model.description.as_deref(), Some("A red cube"));
    assert_eq!(object.frame.width, Length::from_pt(200.0));
}
