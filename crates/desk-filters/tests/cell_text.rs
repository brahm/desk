// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The formatted text of the cells of a table in the files of the three apps
//! and in those of other programs (B-317-text-of-cells AC-3, AC-6, AC-7).

use std::sync::Arc;

use desk_filters::docx::{DocxExtras, write_docx};
use desk_filters::docx_read::read_docx;
use desk_filters::epub::{EpubExtras, EpubOptions, write_epub};
use desk_filters::files::{self, Format};
use desk_model::table::{Area, CellText, Content};
use desk_model::{
    Alignment, Anchor, CELL_STYLE, CharAttrs, Direction, Document, Editor, Equation, Fill,
    FontWeight, Frame, LineStyle, NodeId, Object, ObjectKind, ParaAttrs, Paragraph, Picture, Rgba,
    RichText, Run, StyleFamily, Table,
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

/// Keeps a written file for ci/validate-odf.sh, which validates it against
/// the ODF schemas, when `DESK_ODF_OUT` names a directory.
fn keep(name: &str, format: Format, bytes: &[u8]) {
    let extension = match format {
        Format::Odt => "odt",
        Format::Ods => "ods",
        Format::Odp => "odp",
        _ => return,
    };
    if let Some(dir) = std::env::var_os("DESK_ODF_OUT") {
        let file = format!("b-317-{name}.{extension}");
        std::fs::write(std::path::Path::new(&dir).join(file), bytes).unwrap();
    }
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
    let look = &mut table.cell_mut(1, 0).style.text;
    look.change_letters(|letters| letters.italic = Some(true));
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
        keep("looks", format, &bytes);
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

/// W106 (T082 AC-6): the picture and the equation in a cell come back also
/// when nothing else in the file shows them.
#[test]
fn w106_a_file_keeps_the_objects_in_a_cell() {
    let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='20' height='20'/>";
    let picture = Picture::from_svg(svg.as_bytes().to_vec(), 20.0, 20.0).unwrap();
    let equation = Equation {
        mathml: "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><mi>x</mi></math>".into(),
        latex: Some("x".into()),
    };
    let kinds = [
        ObjectKind::Image(picture),
        ObjectKind::Equation(Arc::new(equation)),
    ];
    // A sheet has one when a table comes from a text.
    for (format, document) in [
        (Format::Odt, Document::new_word_processing()),
        (Format::Ods, Document::new_spreadsheet("Sheet", "Table")),
        (Format::Odp, Document::new_presentation()),
    ] {
        let mut editor = Editor::new(with_table(document));
        let tables = editor.document().objects().iter();
        let tables = tables.filter(|o| matches!(o.kind, ObjectKind::Table(_)));
        let holder = tables.last().expect("a table");
        let (holder, anchor) = (holder.id, holder.anchor);
        editor
            .edit("Paste", |edit| {
                for kind in &kinds {
                    let frame = Frame::from_pt(0.0, 0.0, 20.0, 20.0);
                    let mut object = Object::new(edit.new_id(), kind.clone(), frame);
                    object.anchor = anchor;
                    let id = object.id;
                    edit.add_object(object)?;
                    edit.put_object_in_cell(id, holder, (1, 0))?;
                }
                Ok(())
            })
            .unwrap();
        let bytes = files::write(editor.document(), format, None, None).unwrap();
        let path =
            std::env::temp_dir().join(format!("desk-held-{}.{format:?}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let read = files::read(&path, format, None, ("Sheet", "Table"));
        std::fs::remove_file(&path).unwrap();
        let read = read.unwrap().document;
        let held = table(&read).cell(1, 0).objects.clone();
        let held = held.iter().map(|&id| {
            let object = read.objects().get(NodeId::from_nonzero(id));
            object.expect("the object of a cell").kind.clone()
        });
        assert_eq!(held.collect::<Vec<_>>(), kinds, "{format:?}");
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

/// TAB-22. A cell with nothing in it over a table with fills has no color in
/// a book, where it was black; the others have theirs.
#[test]
fn tab_22_a_cell_without_fill_has_no_color_in_a_book() {
    let mut table = Table::new(3, 2);
    table.set_cell_fill(0, 0, None);
    table.set_cell_fill(1, 0, None);
    table.set_cell_fill(1, 1, Some(Fill::Color(Rgba::rgb(1, 2, 3))));
    let mut editor = Editor::new(Document::new_word_processing());
    editor
        .edit("Table", |edit| {
            let frame = Frame::from_pt(10.0, 10.0, 300.0, 100.0);
            let mut object = Object::new(edit.new_id(), ObjectKind::Table(Arc::new(table)), frame);
            object.anchor = Anchor::Page(0);
            edit.add_object(object)
        })
        .unwrap();
    let options = EpubOptions::default();
    let bytes = write_epub(editor.document(), &options, &EpubExtras::default()).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut chapter = String::new();
    std::io::Read::read_to_string(
        &mut zip.by_name("OEBPS/text/chapter1.xhtml").unwrap(),
        &mut chapter,
    )
    .unwrap();
    assert!(!chapter.contains("background-color:#000000"), "{chapter}");
    assert!(chapter.contains("background-color:#010203"), "{chapter}");
}

/// The document with looks on whole cells: a paragraph style with a color
/// over it, a cell from right to left with room above, and one whose letters
/// have a character style; the number of the last row takes the first too.
fn with_looks(document: Document) -> Document {
    let mut editor = Editor::new(with_table(document));
    let id = (editor.document().objects().iter().last()).unwrap().id;
    let styles = editor.document().styles();
    let style = styles.default_paragraph();
    let one = |row, col| Area::cell(row, col);
    editor
        .edit("Looks", |edit| {
            let red = CharAttrs {
                color: Some(Rgba::rgb(200, 0, 0)),
                ..CharAttrs::default()
            };
            let turned = ParaAttrs {
                direction: Some(Direction::RightToLeft),
                space_before: Some(desk_model::Length::from_points(6)),
                ..ParaAttrs::default()
            };
            for cell in [one(1, 0), one(2, 0)] {
                let styling = desk_model::TextStyling::Paragraph { style, clean: true };
                edit.style_cells(id, cell, styling)?;
                edit.format_cells(id, cell, |edit, from, to| {
                    edit.set_character_attrs(from, to, &red)
                })?;
            }
            edit.format_cells(id, one(1, 1), |edit, from, to| {
                edit.set_paragraph_attrs(from, to, &turned)?;
                edit.new_character_style("Loud", bold(), from, to, true)
            })
        })
        .unwrap();
    editor.document().clone()
}

/// How the text of a cell with nothing of its own looks.
fn look(
    document: &Document,
    row: u32,
    col: u32,
) -> (desk_model::ParaFormat, desk_model::CharFormat) {
    let table = table(document);
    let (lines, letters) = desk_model::table_look(&table.style, table.options.right_to_left);
    let styles = document.styles().with_cell_look(lines, letters);
    let sample = desk_model::cell_sample(&table.cell(row, col).style);
    let run = sample.runs().next().unwrap();
    (
        styles.resolve_paragraph(sample.style(), sample.attrs()),
        styles.resolve_character(sample.style(), run.style, &run.attrs),
    )
}

/// B-317 (AC-2, AC-6), T139, T140. A file keeps the look of a whole cell: its
/// paragraph style, what is set over it, and the style of its letters.
#[test]
fn b317_ac6_a_file_keeps_the_look_of_a_cell() {
    for (format, document) in [
        (Format::Odt, Document::new_word_processing()),
        (Format::Ods, Document::new_spreadsheet("Sheet", "Table")),
        (Format::Odp, Document::new_presentation()),
    ] {
        let document = with_looks(document);
        let bytes = files::write(&document, format, None, None).unwrap();
        keep("whole-looks", format, &bytes);
        let path =
            std::env::temp_dir().join(format!("desk-looks-{}.{format:?}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let read = files::read(&path, format, None, ("Sheet", "Table"));
        std::fs::remove_file(&path).unwrap();
        let read = read.unwrap().document;
        for (row, col) in [(0, 0), (1, 0), (1, 1), (2, 0)] {
            let say = format!("{row}, {col} of {format:?}");
            assert_eq!(look(&read, row, col), look(&document, row, col), "{say}");
            let names = |document: &Document| {
                let sample = desk_model::cell_sample(&table(document).cell(row, col).style);
                let name = |id| Some(document.styles().get(id)?.name().to_owned());
                let letters = sample.runs().next().and_then(|run| run.style);
                (name(sample.style()), letters.and_then(name))
            };
            assert_eq!(names(&read), names(&document), "{say}");
        }
        assert_eq!(text(table(&read), 1, 1), "Plain\ntext".into(), "{format:?}");
        assert_eq!(
            table(&read).cell(2, 0).content,
            table(&document).cell(2, 0).content
        );
    }
}

/// B-317 (AC-7), T139, T140. A Word file and a book show the look of a whole
/// cell on its paragraphs.
#[test]
fn b317_ac7_word_and_a_book_show_the_look_of_a_cell() {
    let document = with_looks(Document::new_word_processing());
    let bytes = write_epub(&document, &EpubOptions::default(), &EpubExtras::default()).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut chapter = String::new();
    std::io::Read::read_to_string(
        &mut zip.by_name("OEBPS/text/chapter1.xhtml").unwrap(),
        &mut chapter,
    )
    .unwrap();
    let cell = &chapter[chapter.find("<table>").expect("a table")..];
    let lines = cell[cell.find("direction:rtl;").expect("a cell")..].to_owned();
    assert!(lines.contains("Plain"), "{lines}");
    assert!(
        !lines[..lines.find("Plain").unwrap()].contains("text-align"),
        "{lines}"
    );

    let mut editor = Editor::new(document);
    editor
        .edit("In Text", |edit| {
            let mut object = edit.document().objects().iter().last().cloned().unwrap();
            let first = edit.document().body().get(0).unwrap().id();
            object.anchor = Anchor::Paragraph(first, desk_model::Pin::START);
            edit.replace_object(object)
        })
        .unwrap();
    let bytes = write_docx(editor.document(), &DocxExtras::default()).unwrap();
    let read = read_docx(&bytes).unwrap();
    let (paragraph, letters) = look(&read, 1, 1);
    // One look of all the text of a cell is the look of the cell.
    assert_eq!(paragraph.direction, Direction::RightToLeft);
    assert_eq!(paragraph.space_before.to_pt(), 6.0);
    assert_eq!(letters.weight, FontWeight::BOLD);
    assert_eq!(look(&read, 2, 0).1.color, Rgba::rgb(200, 0, 0));
}

/// B-317 (AC-17, AC-19), T139, T148. The files keep the lists of the text of a
/// cell and the readings over its letters, and a book shows them.
#[test]
fn b317_ac17_ac19_the_files_keep_the_lists_and_the_readings_of_a_cell() {
    let with_items = |mut document: Document, in_text: bool| {
        document.add_list_styles(None);
        let list = document.styles().by_name(StyleFamily::List, "Numbered");
        let list = list.unwrap().id();
        let item = |level| ParaAttrs {
            list_style: Some(Some(list)),
            list_level: Some(level),
            ..ParaAttrs::default()
        };
        let read = CharAttrs {
            ruby: Some(Some("かんじ".into())),
            ..CharAttrs::default()
        };
        let none = CharAttrs::default;
        let text = RichText::from_paragraphs([
            paragraph(CELL_STYLE, item(0), &[("Rice", none())]),
            paragraph(CELL_STYLE, item(1), &[("漢字", read), (" too", none())]),
            paragraph(CELL_STYLE, item(0), &[("Beans", none())]),
        ]);
        let mut editor = Editor::new(with_table(document));
        editor
            .edit("Items", |edit| {
                let mut object = edit.document().objects().iter().last().cloned().unwrap();
                if in_text {
                    let first = edit.document().body().get(0).unwrap().id();
                    object.anchor = Anchor::Paragraph(first, desk_model::Pin::START);
                }
                let ObjectKind::Table(table) = &mut object.kind else {
                    unreachable!()
                };
                Arc::make_mut(table).set_content(1, 0, Content::Text(text));
                edit.replace_object(object)
            })
            .unwrap();
        editor.document().clone()
    };
    // The labels of the lines of the cell, and the reading.
    let shown = |document: &Document| {
        let paragraphs = text(table(document), 1, 0).paragraphs().to_vec();
        let items = document.styles().list_items(&paragraphs);
        let labels: Vec<_> = (items.into_iter())
            .map(|item| item.map(|item| (item.label, item.level)))
            .collect();
        let first = paragraphs[1].runs().next().unwrap().clone();
        (labels, first.text().to_owned(), first.attrs.ruby)
    };
    let word = with_items(Document::new_word_processing(), true);
    let expected = shown(&word);
    let labels = ["1.", "1.", "2."].map(str::to_owned);
    let found: Vec<_> = (expected.0.iter())
        .map(|item| item.as_ref().unwrap().0.clone())
        .collect();
    assert_eq!(found, labels);
    let bytes = write_docx(&word, &DocxExtras::default()).unwrap();
    assert_eq!(shown(&read_docx(&bytes).unwrap()), expected);

    for (format, document) in [
        (Format::Odt, Document::new_word_processing()),
        (Format::Ods, Document::new_spreadsheet("Sheet", "Table")),
        (Format::Odp, Document::new_presentation()),
    ] {
        let bytes = files::write(&with_items(document, false), format, None, None).unwrap();
        keep("lists", format, &bytes);
        let path =
            std::env::temp_dir().join(format!("desk-items-{}.{format:?}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let read = files::read(&path, format, None, ("Sheet", "Table"));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(shown(&read.unwrap().document), expected, "{format:?}");
    }

    let bytes = write_epub(&word, &EpubOptions::default(), &EpubExtras::default()).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let chapter = zip.by_name("OEBPS/text/chapter1.xhtml").unwrap();
    let chapter = std::io::read_to_string(chapter).unwrap();
    let cell = &chapter[chapter.find("<table>").expect("a table")..];
    for part in [
        "<span class=\"label\">1.</span>Rice",
        "<ruby>漢字<rt>かんじ</rt></ruby>",
        "<span class=\"label\">2.</span>Beans",
    ] {
        assert!(cell.contains(part), "{part} in {cell}");
    }
}
