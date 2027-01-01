// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tagged PDF (SF-15 AC-10, PS-1966), read back with the tools of
//! Poppler, which CI installs, and with lopdf.

use std::process::Command;
use std::sync::Arc;

use desk_model::table::{Area, Format, Locale};
use desk_model::{
    Anchor, Document, Edit, Editor, Frame, Language, ListStyle, MarginKind, MarginPages,
    MarginPlace, ModelError, NodeId, Object, ObjectKind, PageSetup, ParaAttrs, Paragraph, Picture,
    Position, Shape, StyleId, Table, TextBox,
};
use desk_render::{
    LinkTarget, Painter, PrintOptions, Printed, PrintedComment, PrintedLink, PrintedPlace, Tagging,
    cairo,
};
use desk_text::TextSystem;

/// The PDF of a document, tagged.
fn tagged(document: &Document, printed: &Printed, every_cell: bool) -> Vec<u8> {
    export(document, printed, every_cell, None)
}

fn export(
    document: &Document,
    printed: &Printed,
    every_cell: bool,
    password: Option<&str>,
) -> Vec<u8> {
    let mut system = TextSystem::new();
    let layout = desk_layout::paginate(document, &mut system);
    let tagging = Tagging::new(document, "en-US", every_cell);
    let options = PrintOptions {
        comments: true,
        ..PrintOptions::default()
    };
    let sheets: Vec<_> =
        desk_render::paged_sheets(&layout, printed, options, Some(&tagging), None, &mut system)
            .into_iter()
            .map(|(_, sheet)| sheet)
            .collect();
    Painter::new()
        .unwrap()
        .export_pdf(&sheets, document.metadata(), &[], Some(&tagging), password)
        .unwrap()
}

/// The elements of a PDF with their text, as `pdfinfo` prints them, each
/// line without the spaces at its end.
fn structure(pdf: &[u8]) -> String {
    let file = std::env::temp_dir().join(format!(
        "desk-tagged-{}-{:?}.pdf",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::write(&file, pdf).unwrap();
    let output = Command::new("pdfinfo")
        .args(["-upw", "open", "-struct-text"])
        .arg(&file)
        .output()
        .expect("pdfinfo is needed for this test (poppler-utils)");
    std::fs::remove_file(&file).unwrap();
    assert!(output.status.success());
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.is_empty(), "{errors}");
    let text = String::from_utf8(output.stdout).unwrap();
    text.lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn typed(text: &str, change: impl FnOnce(&mut Edit) -> Result<(), ModelError>) -> Document {
    let mut editor = Editor::new(Document::new_word_processing());
    editor
        .edit("Typing", |edit| {
            edit.set_page_setup(PageSetup::a4())?;
            let start = edit.document().start();
            edit.insert_text(start, text)?;
            change(edit)
        })
        .unwrap();
    editor.document().clone()
}

/// The start of a paragraph of the body.
fn start(edit: &Edit, index: usize) -> Position {
    Position::new(edit.document().body().get(index).unwrap().id(), 0)
}

fn placed(edit: &mut Edit, kind: ObjectKind, (x, y): (f64, f64)) -> Object {
    let mut object = Object::new(edit.new_id(), kind, Frame::from_pt(x, y, 120.0, 60.0));
    object.anchor = Anchor::Page(0);
    object.wrap = desk_model::Wrap::Through;
    object
}

fn paragraph(id: NodeId, style: StyleId, text: &str) -> Paragraph {
    let runs = [desk_model::Run::new(text)];
    Paragraph::from_runs(id, style, ParaAttrs::default(), runs).unwrap()
}

fn text_box(edit: &mut Edit, texts: &[&str], at: (f64, f64)) -> Object {
    let style = edit.document().styles().default_paragraph();
    let paragraphs: Vec<_> = texts
        .iter()
        .map(|text| paragraph(edit.new_id(), style, text))
        .collect();
    let text = TextBox::new(paragraphs.into(), desk_model::Length::from_points(4));
    placed(edit, ObjectKind::TextBox(text), at)
}

#[test]
fn ps_1966_the_text_is_tagged_by_what_it_is() {
    let document = typed(
        "Harbour\nBoats\nSails\nRopes\nOars\nThe end\nLast",
        |edit| {
            edit.set_outline_level(0, Some(1))?;
            let bullet = edit.list_style_or_add("Bullet", ListStyle::bullet)?;
            let (first, last) = (start(edit, 1), start(edit, 4));
            edit.set_list_style(first, last, Some(bullet))?;
            let ropes = start(edit, 3);
            edit.change_list_level(ropes, ropes, 1, false)?;
            // A paragraph over two pages is one element.
            let end = start(edit, 5);
            edit.insert_text(end, &"The sea is wide and blue. ".repeat(220))?;
            let style = edit.document().styles().default_paragraph();
            let head = paragraph(edit.new_id(), style, "Page head");
            let place = MarginPlace::new(MarginKind::Header, MarginPages::Default);
            edit.set_header_footer(place, vec![head])?;
            edit.set_document_language(Language::new("pt-BR"))
        },
    );
    let pdf = tagged(&document, &Printed::default(), false);
    let shown = structure(&pdf);
    // With a password too.
    let closed = export(&document, &Printed::default(), false, Some("open"));
    assert_eq!(structure(&closed), shown);
    let lines: Vec<&str> = shown.lines().collect();
    assert_eq!(
        lines[..18],
        [
            "Document",
            "  H1 (block)",
            "    \"Harbour\"",
            "  L (block)",
            "    LI (block)",
            "      LBody (block)",
            "        \"•Boats\"",
            "    LI (block)",
            "      LBody (block)",
            "        \"•Sails\"",
            "      L (block)",
            "        LI (block)",
            "          LBody (block)",
            "            \"•Ropes\"",
            "    LI (block)",
            "      LBody (block)",
            "        \"•Oars\"",
            "  P (block)",
        ],
        "{shown}"
    );
    assert_eq!(shown.matches("  P (block)").count(), 2, "{shown}");
    assert!(shown.trim_end().ends_with("\"Last\""), "{shown}");
    // The header repeats on every page, and is no part of the text.
    assert!(!shown.contains("Page head"), "{shown}");
    let file = lopdf::Document::load_mem(&pdf).unwrap();
    let language = file.catalog().unwrap().get(b"Lang").unwrap();
    assert_eq!(language.as_str().unwrap(), b"pt-BR");
}

#[test]
fn ps_1966_objects_are_read_after_the_text_from_top_to_bottom() {
    let mut png = Vec::new();
    cairo::ImageSurface::create(cairo::Format::Rgb24, 4, 4)
        .unwrap()
        .write_to_png(&mut png)
        .unwrap();
    let picture = Picture::from_png(png).unwrap();
    let document = typed("Text\n\nMore\nEnd", |edit| {
        // Added first and lower, so read last; half seen through, so
        // that it is painted as one, in which Poppler finds no text.
        let mut low = text_box(edit, &["Low", "Lower"], (72.0, 500.0));
        low.style.opacity = 50;
        edit.add_object(low)?;
        let high = text_box(edit, &["High", "Higher"], (72.0, 300.0));
        edit.add_object(high)?;
        let mut boat = placed(edit, ObjectKind::Image(picture.clone()), (72.0, 400.0));
        boat.picture.description = Some("Um barco à vela".into());
        edit.add_object(boat)?;
        // A shape alone only decorates.
        let square = placed(edit, ObjectKind::Shape(Shape::Rectangle), (300.0, 300.0));
        edit.add_object(square)?;
        // A picture in a line of the text is in its paragraph.
        let mark = start(edit, 0);
        let mut inline = placed(edit, ObjectKind::Image(picture), (0.0, 0.0));
        inline.picture.description = Some("Âncora".into());
        edit.insert_object_in_text(mark, inline.clone())?;
        // Alone in its paragraph, it is read where the paragraph is.
        inline.id = edit.new_id();
        let mark = start(edit, 1);
        edit.insert_object_in_text(mark, inline)?;
        // A text box comes after its paragraph.
        let boxed = text_box(edit, &["Boxed"], (0.0, 0.0));
        let mark = start(edit, 2);
        edit.insert_object_in_text(mark, boxed).map(|_| ())
    });
    let pdf = tagged(&document, &Printed::default(), false);
    assert_eq!(
        structure(&pdf),
        "Document\n  P (block)\n    \"Text\"\n    Figure [\"Âncora\"]\n  P (block)\n    \
         Figure [\"Âncora\"]\n  P (block)\n    \"More\"\n  \
         Div\n    P (block)\n      \"Boxed\"\n  P (block)\n    \"End\"\n  \
         Div\n    P (block)\n      \"High\"\n    P (block)\n      \"Higher\"\n  \
         Figure [\"Um barco à vela\"]\n  Div\n    P (block)"
    );
}

#[test]
fn ps_1966_a_table_has_its_rows_headers_and_spans() {
    let locale = Locale::pt_br();
    let mut table = Table::new(3, 2);
    for (row, col, text) in [(0, 0, "Port"), (1, 0, "Santos"), (1, 1, "12"), (2, 1, "7")] {
        table.type_text(row, col, text, &locale);
    }
    table.merge(Area::between((0, 0), (0, 1)), &locale).unwrap();
    let document = typed("Text", |edit| {
        let object = placed(
            edit,
            ObjectKind::Table(Arc::new(table.clone())),
            (72.0, 200.0),
        );
        edit.add_object(object)
    });
    let pdf = tagged(&document, &Printed::default(), false);
    let shown = structure(&pdf);
    assert!(
        shown.ends_with(
            "  Table (block)\n    TR\n      TH:\n         /Scope /Column\n         /ColSpan 2\n        \
             \"Port\"\n    TR\n      TH:\n         /Scope /Row\n        \"Santos\"\n      TD\n        \
             \"12\"\n    TR\n      TH:\n         /Scope /Row\n      TD\n        \"7\""
        ),
        "{shown}"
    );
}

#[test]
fn ps_1966_the_cells_of_a_large_table_are_tagged_only_when_asked() {
    let mut table = Table::new(1000, 10);
    table.type_text(0, 0, "First", &Locale::pt_br());
    table.type_text(1, 0, "Second", &Locale::pt_br());
    let document = typed("Text", |edit| {
        let object = placed(
            edit,
            ObjectKind::Table(Arc::new(table.clone())),
            (72.0, 100.0),
        );
        edit.add_object(object)
    });
    let shown = structure(&tagged(&document, &Printed::default(), false));
    assert!(
        shown.ends_with("  Table (block)\n    \"FirstSecond\""),
        "{shown}"
    );
    let shown = structure(&tagged(&document, &Printed::default(), true));
    assert!(shown.contains("/Column\n        \"First\""), "{shown}");
    assert!(shown.contains("/Row\n        \"Second\""), "{shown}");
}

#[test]
fn ps_1966_links_are_in_their_paragraphs_and_comments_after_the_page() {
    let document = typed("Text\nMore", |_| Ok(()));
    let rect = (72.0, 72.0, 100.0, 86.0);
    let printed = Printed {
        links: vec![PrintedLink {
            page: 0,
            paragraph: 1,
            rect,
            target: LinkTarget::Uri("https://example.org".into()),
        }],
        comments: vec![PrintedComment {
            page: 0,
            places: vec![PrintedPlace {
                page: 0,
                rect,
                turn: None,
            }],
            color: desk_model::Rgba::BLACK,
            highlight: desk_model::Rgba::BLACK,
            heading: "Ana".into(),
            date: String::new(),
            text: "Check this".into(),
            replies: Vec::new(),
        }],
        ..Printed::default()
    };
    assert_eq!(
        structure(&tagged(&document, &printed, false)),
        "Document\n  P (block)\n    \"Text\"\n  P (block)\n    \"More\"\n    \
         Link (inline)\n  Sect\n    P (block)\n      \"1.Ana\"\n    \
         P (block)\n      \"Check this\""
    );
}

#[test]
fn ps_1966_linked_boxes_groups_and_notes_have_their_elements() {
    let document = typed("Text\nMore", |edit| {
        // The text of the first of two linked boxes goes on in the
        // second, and both are one element.
        let mut first = text_box(edit, &["One", "Two", "Three", "Four"], (72.0, 200.0));
        let mut next = text_box(edit, &[""], (300.0, 200.0));
        next.frame.height = desk_model::Length::from_points(200);
        first.frame.height = desk_model::Length::from_points(40);
        if let ObjectKind::TextBox(text) = &mut first.kind {
            text.next = Some(next.id);
        }
        edit.add_object(first)?;
        edit.add_object(next)?;
        let inner = text_box(edit, &["Grouped"], (0.0, 0.0));
        let group = placed(edit, ObjectKind::Group([inner].into()), (72.0, 500.0));
        edit.add_object(group)?;
        let mark = start(edit, 0);
        let id = edit.new_id();
        let after = edit.insert_text(mark, &desk_model::FIELD_CHARACTER.to_string())?;
        let attrs = desk_model::CharAttrs {
            field: Some(Some(desk_model::Field::NoteMark { note: id })),
            ..desk_model::CharAttrs::default()
        };
        edit.set_character_attrs(mark, after, &attrs)?;
        let style = edit.document().styles().default_paragraph();
        let note = desk_model::Note {
            id,
            mark: None,
            paragraphs: vec![paragraph(edit.new_id(), style, "A note")].into(),
        };
        edit.set_note(id, Some(note))
    });
    let shown = structure(&tagged(&document, &Printed::default(), false));
    assert_eq!(
        shown,
        "Document\n  P (block)\n    \"1Text\"\n  P (block)\n    \"More\"\n  \
         Note (inline)\n    P (block)\n      \"A note\"\n  \
         Div\n    P (block)\n      \"One\"\n    P (block)\n      \"Two\"\n    \
         P (block)\n      \"Three\"\n    P (block)\n      \"Four\"\n  \
         Div\n    P (block)\n      \"Grouped\""
    );
}

#[test]
fn a_picture_of_a_pdf_is_a_figure_of_a_tagged_one() {
    let inside = typed("Inside", |_| Ok(()));
    let picture =
        Picture::from_pdf(tagged(&inside, &Printed::default(), false), 595.0, 842.0).unwrap();
    let document = typed("Text", |edit| {
        let mut figure = placed(edit, ObjectKind::Image(picture.clone()), (72.0, 200.0));
        figure.style.reflection = Some(50);
        figure.style.shadow = Some(desk_model::ObjectShadow::default());
        edit.add_object(figure)
    });
    let shown = structure(&tagged(&document, &Printed::default(), false));
    assert_eq!(
        shown,
        "Document\n  P (block)\n    \"Text\"\n  Figure\n    \"Inside\""
    );
}

/// T088 (AC-19 of docs/specs/B-122-cell-formats.md): a checkbox and the
/// stars of a rating are figures that say their value.
#[test]
fn b122_ac19_t088_the_controls_of_cells_say_their_value() {
    let mut table = Table::new(1, 4);
    for (col, format, text) in [
        (0, Format::Checkbox, "true"),
        (1, Format::Checkbox, "false"),
        (2, Format::Rating, "3.5"),
        // So does an error (T109 AC-6).
        (3, Format::Automatic, "=1/0"),
    ] {
        table.cell_mut(0, col).format = format;
        table.type_text(0, col, text, &Locale::en_us());
    }
    let document = typed("Text", |edit| {
        let object = placed(
            edit,
            ObjectKind::Table(Arc::new(table.clone())),
            (72.0, 200.0),
        );
        edit.add_object(object)
    });
    let pdf = tagged(&document, &Printed::default(), false);
    let file = lopdf::Document::load_mem(&pdf).unwrap();
    let said: Vec<String> = file
        .objects
        .values()
        .filter_map(|object| object.as_dict().ok()?.get(b"Alt").ok())
        .map(|alt| lopdf::decode_text_string(alt).unwrap())
        .collect();
    assert_eq!(said, ["☑", "☐", "3.5 ★", "#DIV/0!"]);
}

/// A color or a shape that covers the page does not take the tags begun before it away,
/// and the elements take no page of their own.
#[test]
fn sf_15_a_page_covered_by_a_color_is_tagged() {
    let red = Some(desk_model::Fill::Color(desk_model::Rgba::rgb(255, 0, 0)));
    let background = typed("Under the color", |edit| {
        edit.set_section_background(None, red.clone())
    });
    let shape = typed("Under the shape", |edit| {
        let mut object = placed(edit, ObjectKind::Shape(Shape::Rectangle), (0.0, 0.0));
        let page = PageSetup::a4();
        object.frame = Frame::from_pt(0.0, 0.0, page.width.to_pt(), page.height.to_pt());
        object.style.fill = red.clone();
        edit.add_object(object)
    });
    for (document, text) in [(background, "Under the color"), (shape, "Under the shape")] {
        let pdf = export(&document, &Printed::default(), false, None);
        assert!(structure(&pdf).contains(text), "{text}");
        let file = lopdf::Document::load_mem(&pdf).unwrap();
        assert_eq!(file.get_pages().len(), 1, "{text}");
        let marks = file.catalog().unwrap().get(b"MarkInfo").unwrap();
        assert!(marks.as_dict().unwrap().has(b"Marked"), "{text}");
    }
}
