// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Vertical text of pages (W071), kept in ODF, Word and EPUB, and that of
//! boxes and shapes (PXV-41), kept in ODF and Word.

use std::io::{Cursor, Read};

use desk_filters::{
    DocxExtras, EpubExtras, EpubOptions, read_docx, read_odp, read_ods, read_odt, write_docx,
    write_epub, write_odp_with_thumbnail, write_ods_with_thumbnail, write_odt,
};
use desk_model::{
    Anchor, Columns, Document, Editor, Frame, Length, Object, ObjectKind, ParaAttrs, Paragraph,
    Run, Shape, TextBox,
};

/// Keeps a written file for ci/validate-odf.sh, which validates it against
/// the ODF schemas, when `DESK_ODF_OUT` names a directory.
fn keep(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("DESK_ODF_OUT") {
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
    }
}

/// A document of vertical text: Japanese with a word and a number in it.
fn document() -> Document {
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Typing", |edit| {
            edit.insert_text(start, "縦書きの文章。Desk 2026 で「縦」に書く。")
                .map(|_| ())
        })
        .unwrap();
    editor
        .edit("Page Setup", |edit| {
            let setup = desk_model::PageSetup {
                vertical: true,
                ..*edit.document().page_setup()
            };
            edit.set_page_setup(setup)
        })
        .unwrap();
    editor.document().clone()
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut out = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut out).unwrap();
    out
}

#[test]
fn w071_vertical_text_survives_odt() {
    let original = document();
    let bytes = write_odt(&original).unwrap();
    keep("w071-vertical.odt", &bytes);
    let styles = part(&bytes, "styles.xml");
    assert!(styles.contains("style:writing-mode=\"tb-rl\""), "{styles}");
    let read = read_odt(&bytes).unwrap();
    assert!(read.page_setup().vertical);
    assert_eq!(read.page_setup().width, original.page_setup().width);
    // Text across stays across.
    let across = write_odt(&Document::new_word_processing()).unwrap();
    assert!(!part(&across, "styles.xml").contains("writing-mode"));
    assert!(!read_odt(&across).unwrap().page_setup().vertical);
}

#[test]
fn w071_vertical_text_survives_word() {
    let bytes = write_docx(&document(), &DocxExtras::default()).unwrap();
    let body = part(&bytes, "word/document.xml");
    assert!(
        body.contains("<w:textDirection w:val=\"tbRl\"/></w:sectPr>"),
        "{body}"
    );
    assert!(read_docx(&bytes).unwrap().page_setup().vertical);
}

#[test]
fn w071_a_book_of_vertical_text_runs_from_the_right() {
    let bytes = write_epub(&document(), &EpubOptions::default(), &EpubExtras::default()).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let mut css = String::new();
    let mut opf = String::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        let mut text = String::new();
        let name = file.name().unwrap().into_owned();
        if name.ends_with(".css") {
            file.read_to_string(&mut text).unwrap();
            css.push_str(&text);
        } else if name.ends_with(".opf") {
            file.read_to_string(&mut text).unwrap();
            opf.push_str(&text);
        }
    }
    assert!(css.contains("writing-mode: vertical-rl"), "{css}");
    assert!(opf.contains("page-progression-direction=\"rtl\""), "{opf}");
}

/// Puts a box and a shape with vertical text on a document, the box as wide
/// as its text, and a box of text across.
fn with_objects(document: Document, anchor: Anchor, columns: Columns) -> Document {
    let mut editor = Editor::new(document);
    editor
        .edit("Objects", |edit| {
            let style = edit.document().styles().default_paragraph();
            for index in 0..3 {
                let runs = [Run::new("縦書き Desk")];
                let paragraph =
                    Paragraph::from_runs(edit.new_id(), style, ParaAttrs::default(), runs)?;
                let mut text = TextBox::new([paragraph].into(), Length::from_points(5));
                text.top_to_bottom = index < 2;
                text.grows = index != 1;
                text.columns = columns;
                let frame = Frame::from_pt(20.0, 20.0 + 160.0 * f64::from(index), 90.0, 150.0);
                let id = edit.new_id();
                let mut object = if index == 1 {
                    let mut shape = Object::new(id, ObjectKind::Shape(Shape::Ellipse), frame);
                    shape.text = Some(text);
                    shape
                } else {
                    Object::new(id, ObjectKind::TextBox(text), frame)
                };
                object.anchor = anchor;
                edit.add_object(object)?;
            }
            Ok(())
        })
        .unwrap();
    editor.document().clone()
}

/// The same, moving with the first paragraph of a text document.
fn with_text_and_objects(columns: Columns) -> Document {
    let document = Document::new_word_processing();
    let on = Anchor::Paragraph(document.start().paragraph, desk_model::Pin::START);
    with_objects(document, on, columns)
}

/// Whether each text of the objects of a document is vertical and as deep
/// as its box, and the widths of its columns.
fn texts(document: &Document) -> Vec<(bool, bool, u8, i64)> {
    let objects = document.objects().iter().filter_map(|object| {
        let text = object.text_box()?;
        let width = object.text_width().round() as i64;
        Some((text.top_to_bottom, text.grows, text.columns.count, width))
    });
    objects.collect()
}

/// PXV-41, NXVI-63: the vertical text of a box and of a shape is kept in the
/// three formats of ODF, with the side that follows it.
#[test]
fn pxv_41_vertical_text_of_a_box_survives_odf() {
    let columns = Columns::equal(2, 50_000);
    let text = with_text_and_objects(columns);
    let expected = texts(&text);
    assert_eq!(
        expected.iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(),
        [(true, true), (true, false), (false, true)]
    );
    // The columns share the side along the lines.
    assert_eq!((expected[0].3, expected[2].3), (140, 80));
    let bytes = write_odt(&text).unwrap();
    keep("pxv41-vertical.odt", &bytes);
    let content = part(&bytes, "content.xml");
    // For the object and for its paragraphs, where LibreOffice looks.
    assert_eq!(content.matches("style:writing-mode=\"tb-rl\"").count(), 4);
    assert_eq!(content.matches("draw:auto-grow-width=\"true\"").count(), 1);
    assert_eq!(content.matches("draw:auto-grow-height=\"true\"").count(), 1);
    assert_eq!(texts(&read_odt(&bytes).unwrap()), expected);

    let sheet = Document::new_spreadsheet("Sheet 1", "Table 1");
    let on = Anchor::Sheet(sheet.sheets().unwrap()[0].id);
    let sheet = with_objects(sheet, on, columns);
    let bytes = write_ods_with_thumbnail(&sheet, None).unwrap();
    keep("pxv41-vertical.ods", &bytes);
    assert_eq!(
        texts(&read_ods(&bytes, "Sheet 1", "Table 1").unwrap()),
        expected
    );
    let slides = with_objects(Document::new_presentation(), Anchor::Page(0), columns);
    let bytes = write_odp_with_thumbnail(&slides, None).unwrap();
    keep("pxv41-vertical.odp", &bytes);
    let read = texts(&read_odp(&bytes).unwrap());
    assert_eq!(read, texts(&slides));
    assert!(read.ends_with(&expected));
}

/// PXV-60: the order of the columns of the pages, of a layout in them and of
/// a box is kept in ODF, and that of the text in Word.
#[test]
fn pxv_60_the_order_of_the_columns_survives() {
    let columns = Columns {
        reversed: true,
        ..Columns::equal(2, 50_000)
    };
    let mut document = with_text_and_objects(columns);
    let first = document.start();
    document
        .transact("Text", |edit| {
            edit.insert_text(first, "a\nb\nc")?;
            let mut setup = *edit.document().page_setup();
            setup.layout.columns = columns;
            edit.set_page_setup(setup)?;
            edit.set_columns_between(1, 1, columns)
        })
        .unwrap();
    let orders = |document: &Document| {
        let body = (0..document.body().len()).map(|index| document.layout_at(index).1.columns);
        let boxes = document.objects().iter().filter_map(|o| o.text_box());
        let boxes = boxes.map(|text| text.placed_columns());
        (
            body.map(|c| (c.count, c.reversed)).collect::<Vec<_>>(),
            boxes.map(|c| (c.count, c.reversed)).collect::<Vec<_>>(),
        )
    };
    let expected = orders(&document);
    assert_eq!(expected.0, [(2, true), (2, true), (2, true)]);
    assert_eq!(expected.1, [(2, false), (2, false), (2, true)]);
    let bytes = write_odt(&document).unwrap();
    keep("pxv60-columns.odt", &bytes);
    let read = read_odt(&bytes).unwrap();
    assert_eq!(orders(&read), expected);
    let body = |document: &Document| {
        let style = document
            .styles()
            .paragraph(document.styles().default_paragraph());
        style.map(|style| style.paragraph.clone())
    };
    assert_eq!(body(&read), body(&document));
    // LibreOffice would give the letters the way of the columns.
    let styles = part(&bytes, "styles.xml");
    let start = styles.find("<style:default-style").unwrap();
    let end = styles.find("</style:default-style>").unwrap();
    let default = &styles[start..end];
    assert!(
        default.contains("style:writing-mode=\"lr-tb\""),
        "{default}"
    );

    let bytes = write_docx(&document, &DocxExtras::default()).unwrap();
    let body = part(&bytes, "word/document.xml");
    assert!(body.contains("<w:bidi/></w:sectPr>"), "{body}");
    assert_eq!(orders(&read_docx(&bytes).unwrap()).0, expected.0);

    // One column has no order: Word would turn the page round for it.
    let mut one = Document::new_word_processing();
    one.transact("Columns", |edit| {
        let mut setup = *edit.document().page_setup();
        setup.layout.columns = Columns {
            reversed: true,
            ..Columns::equal(1, 0)
        };
        edit.set_page_setup(setup)
    })
    .unwrap();
    let bytes = write_docx(&one, &DocxExtras::default()).unwrap();
    let body = part(&bytes, "word/document.xml");
    assert!(!body.contains("<w:bidi"), "{body}");
}

/// PXV-41: Word keeps it too, and reads the other vertical text of Word,
/// with every letter on its side, as the same.
#[test]
fn pxv_41_vertical_text_of_a_box_survives_word() {
    let document = with_text_and_objects(Columns::equal(1, 0));
    let bytes = write_docx(&document, &DocxExtras::default()).unwrap();
    keep("pxv41-vertical.docx", &bytes);
    let body = part(&bytes, "word/document.xml");
    assert_eq!(body.matches("vert=\"eaVert\"").count(), 2, "{body}");
    let vertical: Vec<bool> = texts(&read_docx(&bytes).unwrap())
        .iter()
        .map(|text| text.0)
        .collect();
    assert_eq!(vertical, [true, true, false]);
}
