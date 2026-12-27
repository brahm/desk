// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The formatted text of the cells of a table in the files of the three apps
//! and in those of other programs (B-317-text-of-cells AC-3, AC-6, AC-7).

use std::sync::Arc;

use desk_filters::docx::{DocxExtras, write_docx};
use desk_filters::docx_read::read_docx;
use desk_filters::epub::{EpubExtras, EpubOptions, write_epub};
use desk_filters::files::{self, Format};
use desk_model::table::{CellText, Content};
use desk_model::{
    Alignment, Anchor, CELL_STYLE, CharAttrs, Document, Editor, FontWeight, Frame, LineStyle,
    NodeId, Object, ObjectKind, ParaAttrs, Paragraph, Rgba, RichText, Run, StyleFamily, Table,
};

fn bold() -> CharAttrs {
    CharAttrs {
        weight: Some(FontWeight::BOLD),
        ..CharAttrs::default()
    }
}

fn paragraph(style: NodeId, attrs: ParaAttrs, runs: &[(&str, CharAttrs)]) -> Paragraph {
    let runs = runs
        .iter()
        .map(|(text, attrs)| Run::with_attrs(text, None, attrs.clone()));
    Paragraph::from_runs(NodeId::new(1).unwrap(), style, attrs, runs).unwrap()
}

/// A text with a word in bold and one that links, a centered paragraph, and
/// one with a paragraph style.
fn rich(document: &Document) -> RichText {
    let plain = ParaAttrs::default;
    let link = CharAttrs {
        link: Some(Some("https://example.org/".into())),
        ..CharAttrs::default()
    };
    let red = CharAttrs {
        color: Some(Rgba::rgb(200, 0, 0)),
        underline: Some(LineStyle::Single),
        ..CharAttrs::default()
    };
    let center = ParaAttrs {
        alignment: Some(Alignment::Center),
        ..ParaAttrs::default()
    };
    let title = document.styles().default_paragraph();
    let none = CharAttrs::default;
    RichText::from_paragraphs([
        paragraph(CELL_STYLE, plain(), &[("Brown ", bold()), ("rice", none())]),
        paragraph(CELL_STYLE, center, &[("See ", none()), ("this", link)]),
        paragraph(title, plain(), &[("With a style", red)]),
    ])
}

/// A document with a table whose cells have that text, plain text and a
/// number.
fn with_table(document: Document) -> Document {
    let anchor = match document.sheets() {
        Some(sheets) => Anchor::Sheet(sheets[0].id),
        None => Anchor::Page(0),
    };
    let mut table = Table::new(3, 2);
    table.set_content(1, 0, Content::Text(rich(&document)));
    table.set_content(1, 1, Content::Text("Plain\ntext".into()));
    table.cell_mut(1, 0).style.text.italic = true;
    table.type_text(2, 0, "12", &document.locale());
    let mut editor = Editor::new(document);
    editor
        .edit("Table", |edit| {
            let frame = Frame::from_pt(10.0, 10.0, 300.0, 100.0);
            let mut object = Object::new(edit.new_id(), ObjectKind::Table(Arc::new(table)), frame);
            object.anchor = anchor;
            edit.add_object(object)
        })
        .unwrap();
    editor.document().clone()
}

/// The last table of a document.
fn table(document: &Document) -> &Table {
    let tables = document.objects().iter().filter_map(|o| match &o.kind {
        ObjectKind::Table(table) => Some(&**table),
        _ => None,
    });
    tables.last().expect("a table")
}

fn text(table: &Table, row: u32, col: u32) -> RichText {
    match &table.cell(row, col).content {
        Content::Text(text) => text.clone(),
        other => panic!("{other:?}"),
    }
}

/// B-317, T082, T083. The files of the three apps keep the paragraphs of a
/// cell, and plain text stays plain.
#[test]
fn b317_ac6_a_file_keeps_the_text_of_a_cell() {
    for (format, document) in [
        (Format::Odt, Document::new_word_processing()),
        (Format::Ods, Document::new_spreadsheet("Sheet", "Table")),
        (Format::Odp, Document::new_presentation()),
    ] {
        let document = with_table(document);
        let bytes = files::write(&document, format, None, None).unwrap();
        let path =
            std::env::temp_dir().join(format!("desk-cells-{}.{format:?}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let read = files::read(&path, format, None, ("Sheet", "Table"));
        std::fs::remove_file(&path).unwrap();
        let read = read.unwrap().document;
        let (before, after) = (table(&document), table(&read));
        let (was, is) = (text(before, 1, 0), text(after, 1, 0));
        assert_eq!(
            is.plain(),
            "Brown rice\nSee this\nWith a style",
            "{format:?}"
        );
        let (was, is) = (was.paragraphs(), is.paragraphs());
        assert_eq!(is[..2], was[..2], "{format:?}");
        // Styles have identifiers of their own in each document.
        let name = |document: &Document, p: &Paragraph| {
            let style = document.styles().get(p.style()).expect("a style");
            assert_eq!(style.family(), StyleFamily::Paragraph);
            style.name().to_owned()
        };
        assert_eq!(name(&read, &is[2]), name(&document, &was[2]), "{format:?}");
        assert!(is[2].runs().eq(was[2].runs()), "{format:?}");
        assert!(after.cell(1, 0).link.is_none());
        assert_eq!(text(after, 1, 1), "Plain\ntext".into(), "{format:?}");
        assert_eq!(after.cell(2, 0).content, before.cell(2, 0).content);
    }
}

/// B-317. LibreOffice shows a table that floats on a page only in a frame
/// with the style of frames, and one of a slide only right in its frame, with
/// no group of header rows. It takes the letters of a cell from the style of
/// the cell, and fills by itself a cell of a slide that names no fill.
#[test]
fn b317_libreoffice_shows_the_tables_of_the_three_apps() {
    let content = |document: Document, format| {
        let mut document = Editor::new(with_table(document));
        document
            .edit("Header", |edit| {
                let mut object = (edit.document().objects().iter())
                    .filter(|o| matches!(o.kind, ObjectKind::Table(_)))
                    .last()
                    .cloned()
                    .unwrap();
                let ObjectKind::Table(table) = &mut object.kind else {
                    unreachable!()
                };
                let table = Arc::make_mut(table);
                table.set_header_rows(1).unwrap();
                table.style.font = "Lato".into();
                table.style.font_size = 13_000;
                table.style.body_fill = None;
                edit.replace_object(object)
            })
            .unwrap();
        let bytes = files::write(document.document(), format, None, None).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        std::io::read_to_string(zip.by_name("content.xml").unwrap()).unwrap()
    };
    let page = content(Document::new_word_processing(), Format::Odt);
    assert!(
        page.contains(r#"style:parent-style-name="Frame""#),
        "{page}"
    );
    assert!(page.contains("</table:table><text:p"), "{page}");
    assert!(page.contains("<table:table-header-rows>"), "{page}");
    let slide = content(Document::new_presentation(), Format::Odp);
    assert!(!slide.contains("Frame\""), "{slide}");
    assert!(slide.contains("</table:table></draw:frame>"), "{slide}");
    assert!(!slide.contains("<table:table-header"), "{slide}");
    for xml in [page, slide] {
        assert!(
            xml.contains(r#"fo:background-color="transparent""#),
            "{xml}"
        );
        let cells = xml.split(r#"style:family="table-cell""#).skip(1);
        for style in cells.map(|rest| rest.split("</style:style>").next().unwrap()) {
            assert!(style.contains("Lato"), "{style}");
            assert!(style.contains(r#"fo:font-size="13pt""#), "{style}");
        }
    }
}

/// B-317. A Word file keeps the paragraphs of a cell with the look of the
/// cell on them.
#[test]
fn b317_ac7_a_word_file_keeps_the_text_of_a_cell() {
    let mut document = with_table(Document::new_word_processing());
    // On a line of the text, where Word has its tables.
    let mut editor = Editor::new(document);
    editor
        .edit("In Text", |edit| {
            let mut object = edit.document().objects().iter().last().cloned().unwrap();
            let first = edit.document().body().get(0).unwrap().id();
            object.anchor = Anchor::Paragraph(first, desk_model::Pin::START);
            edit.replace_object(object)
        })
        .unwrap();
    document = editor.document().clone();
    let bytes = write_docx(&document, &DocxExtras::default()).unwrap();
    let read = read_docx(&bytes).unwrap();
    let table = table(&read);
    let cell = text(table, 1, 0);
    assert_eq!(cell.plain(), "Brown rice\nSee this\nWith a style");
    let paragraphs = cell.paragraphs();
    let look = |p: &Paragraph, run: &Run| {
        let styles = read
            .styles()
            .with_cell_look(ParaAttrs::default(), CharAttrs::default());
        styles.resolve_character(p.style(), run.style, &run.attrs)
    };
    let words: Vec<_> = (paragraphs[0].runs())
        .map(|run| (run.text(), look(&paragraphs[0], run)))
        .collect();
    assert_eq!(words.len(), 2);
    assert_eq!(words[0].0, "Brown ");
    assert!(words[0].1.weight == FontWeight::BOLD && words[0].1.italic);
    assert!(words[1].1.weight == FontWeight::NORMAL && words[1].1.italic);
    let links: Vec<_> = (paragraphs[1].runs())
        .filter_map(|run| run.attrs.link.clone().flatten())
        .collect();
    assert_eq!(links, ["https://example.org/".into()]);
    assert_eq!(paragraphs[1].attrs().alignment, Some(Alignment::Center));
    assert_eq!(text(table, 1, 1).plain(), "Plain\ntext");
    assert!(text(table, 1, 1).is_plain());
}

/// B-317. A book keeps the looks of the letters of a cell.
#[test]
fn b317_ac7_a_book_keeps_the_text_of_a_cell() {
    let document = with_table(Document::new_word_processing());
    let bytes = write_epub(&document, &EpubOptions::default(), &EpubExtras::default()).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut chapter = String::new();
    std::io::Read::read_to_string(
        &mut zip.by_name("OEBPS/text/chapter1.xhtml").unwrap(),
        &mut chapter,
    )
    .unwrap();
    let cell = &chapter[chapter.find("<table>").expect("a table")..];
    for part in [
        "font-weight:700;\">Brown </span>rice",
        "text-align:center;",
        "See <a href=\"https://example.org/\">this</a>",
        "With a style",
        "Plain<br/>text",
    ] {
        assert!(cell.contains(part), "{part} in {cell}");
    }
}
