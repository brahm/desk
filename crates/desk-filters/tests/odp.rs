// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Presentations saved as ODP and read back (SF-13).

use desk_filters::{read_odp, read_ods, read_odt, write_odp_with_thumbnail, write_odt};
use desk_model::{Anchor, Document, Editor, Frame, Object, ObjectKind, Shape};
use desk_odf as odf;

/// Keeps a written file for ci/validate-odf.sh, which validates it against
/// the ODF schemas, when `DESK_ODF_OUT` names a directory.
fn keep(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("DESK_ODF_OUT") {
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
    }
}

/// Three slides: notes on two, the second skipped, and a shape on each of
/// the last two.
fn presentation() -> Document {
    let mut editor = Editor::new(Document::new_presentation());
    editor
        .edit("Fill", |edit| {
            edit.add_layout_page(0)?;
            edit.add_layout_page(1)?;
            edit.set_slide_notes(0, "Welcome\nand thanks")?;
            edit.set_slide_notes(2, "The end")?;
            edit.set_slides_skipped(&[1], true)?;
            for (page, x) in [(1, 100.0), (2, 300.0)] {
                let mut shape = Object::new(
                    edit.new_id(),
                    ObjectKind::Shape(Shape::Rectangle),
                    Frame::from_pt(x, 200.0, 150.0, 80.0),
                );
                shape.anchor = Anchor::Page(page);
                edit.add_object(shape)?;
            }
            Ok(())
        })
        .unwrap();
    editor.document().clone()
}

/// What a presentation holds that saving keeps: the size of its slides,
/// and each slide with its notes, whether it is skipped, and the place
/// of its objects.
type Kept = ((f64, f64), Vec<(String, bool, Vec<Frame>)>);

fn content(document: &Document) -> Kept {
    let setup = document.page_setup();
    let slides = document
        .slides()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(page, slide)| {
            let frames = document
                .objects()
                .iter()
                .filter(|o| o.anchor == Anchor::Page(page as u32))
                .map(|o| o.frame)
                .collect();
            (slide.notes.clone(), slide.skipped, frames)
        })
        .collect();
    ((setup.width.to_pt(), setup.height.to_pt()), slides)
}

#[test]
fn sf13_ac4_a_presentation_comes_back_as_it_was_saved() {
    let document = presentation();
    let bytes = write_odp_with_thumbnail(&document, None).unwrap();
    keep("presentation.odp", &bytes);
    let read = read_odp(&bytes).unwrap();
    assert!(read.is_presentation());
    assert_eq!(read.page_setup().layout_pages, Some(3));
    assert_eq!(content(&read), content(&document));
}

#[test]
fn sf13_ac5_other_programs_read_pages_with_their_notes() {
    let bytes = write_odp_with_thumbnail(&presentation(), None).unwrap();
    let source = odf::read_odp_document(&bytes).unwrap();
    let slides = source.slides.as_ref().unwrap();
    assert_eq!(slides.len(), 3);
    assert!(slides.iter().all(|s| s.master == "Standard"));
    let hidden: Vec<bool> = slides.iter().map(|s| s.hidden).collect();
    assert_eq!(hidden, [false, true, false]);
    let shapes: Vec<usize> = slides.iter().map(|s| s.shapes.len()).collect();
    assert_eq!(shapes, [0, 1, 1]);
    assert!(slides[1].shapes[0].anchor.is_none());
    let notes: Vec<String> = slides[0].notes.iter().map(odf::Paragraph::text).collect();
    assert_eq!(notes, ["Welcome", "and thanks"]);
}

#[test]
fn sf13_ac5_a_presentation_of_another_program_opens_page_by_page() {
    let content = r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0">
<office:automatic-styles><style:style style:name="dp2" style:family="drawing-page"><style:drawing-page-properties presentation:visibility="hidden"/></style:style></office:automatic-styles>
<office:body><office:presentation>
<draw:page draw:name="page1" draw:master-page-name="Default"/>
<draw:page draw:name="page2" draw:style-name="dp2" draw:master-page-name="Default"><draw:frame svg:x="2cm" svg:y="3cm" svg:width="10cm" svg:height="2cm"><draw:text-box><text:p>Hello</text:p></draw:text-box></draw:frame>
<presentation:notes><draw:frame presentation:class="notes"><draw:text-box><text:p>Say hello</text:p></draw:text-box></draw:frame></presentation:notes></draw:page>
</office:presentation></office:body></office:document-content>"#;
    let source = odf::read_streams(content, None, None).unwrap();
    let document = desk_filters::odt::import_presentation(&source).unwrap();
    let slides = document.slides().unwrap();
    let found: Vec<(String, bool)> = slides
        .iter()
        .map(|s| (s.notes.clone(), s.skipped))
        .collect();
    assert_eq!(
        found,
        [(String::new(), false), ("Say hello".to_owned(), true)]
    );
    let objects: Vec<Anchor> = document.objects().iter().map(|o| o.anchor).collect();
    assert_eq!(objects, [Anchor::Page(1)]);
}

#[test]
fn sf13_ac4_no_object_of_a_presentation_is_lost_on_saving() {
    // An object that is on no slide, as one anchored past the last slide
    // or to a paragraph, is written on the slide nearest to it.
    let mut editor = Editor::new(presentation());
    editor
        .edit("Stray", |edit| {
            let paragraph = edit.document().body().get(0).map(|p| p.id());
            let anchors = [
                Some(Anchor::Page(9)),
                paragraph.map(|p| Anchor::Paragraph(p, desk_model::Pin::START)),
            ];
            for anchor in anchors.into_iter().flatten() {
                let mut shape = Object::new(
                    edit.new_id(),
                    ObjectKind::Shape(Shape::Rectangle),
                    Frame::from_pt(10.0, 10.0, 50.0, 50.0),
                );
                shape.anchor = anchor;
                edit.add_object(shape)?;
            }
            Ok(())
        })
        .unwrap();
    let document = editor.document().clone();
    let bytes = write_odp_with_thumbnail(&document, None).unwrap();
    let read = read_odp(&bytes).unwrap();
    assert_eq!(read.objects().len(), document.objects().len());
}

#[test]
fn sf13_ac8_slides_past_the_most_read_are_counted_as_left_out() {
    let pages = "<draw:page draw:master-page-name=\"Default\"/>".repeat(odf::MAX_SLIDES + 1);
    let content = format!(
        r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"><office:body><office:presentation>{pages}</office:presentation></office:body></office:document-content>"#
    );
    let source = odf::read_streams(&content, None, None).unwrap();
    assert_eq!(source.slides.as_ref().map(Vec::len), Some(odf::MAX_SLIDES));
    assert!(source.skipped.contains(&("page".to_owned(), 1)));
}

#[test]
fn sf13_ac5_notes_in_a_list_are_read() {
    // LibreOffice Impress writes the bullets of the notes as a list.
    let content = r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">
<office:body><office:presentation>
<draw:page draw:name="page1" draw:master-page-name="Default">
<presentation:notes><draw:frame presentation:class="notes"><draw:text-box><text:p>Points</text:p><text:list><text:list-item><text:p>One</text:p></text:list-item><text:list-item><text:list><text:list-item><text:p>Two</text:p></text:list-item></text:list></text:list-item></text:list></draw:text-box></draw:frame></presentation:notes></draw:page>
</office:presentation></office:body></office:document-content>"#;
    let source = odf::read_streams(content, None, None).unwrap();
    let document = desk_filters::odt::import_presentation(&source).unwrap();
    assert_eq!(document.slides().unwrap()[0].notes, "Points\nOne\nTwo");
}

#[test]
fn sf13_ac6_the_three_kinds_of_document_are_not_mixed() {
    let slides = write_odp_with_thumbnail(&presentation(), None).unwrap();
    assert!(read_odt(&slides).is_err());
    assert!(read_ods(&slides, "Sheet", "Table").is_err());
    let text = write_odt(&Document::new_word_processing()).unwrap();
    assert!(read_odp(&text).is_err());
}

#[test]
fn sf13_ac8_what_desk_writes_imports_and_writes_the_same() {
    let cycle = |document: &Document| {
        let written = odf::write_streams(&desk_filters::odt::export(document));
        let read = odf::read_streams(&written.content, Some(&written.styles), Some(&written.meta))
            .unwrap();
        let again = desk_filters::odt::import_presentation(&read).unwrap();
        (written, again)
    };
    let (_, imported) = cycle(&presentation());
    let (written, again) = cycle(&imported);
    let (rewritten, _) = cycle(&again);
    assert!(rewritten.content == written.content, "content.xml changed");
    assert!(rewritten.styles == written.styles, "styles.xml changed");
}

/// A document with a table, a chart and a shape on its first page,
/// sheet or slide, at the same places.
fn with_objects(document: Document) -> Document {
    let anchor = match document.sheets() {
        Some(sheets) => Anchor::Sheet(sheets[0].id),
        None => Anchor::Page(0),
    };
    let mut table = desk_model::Table::new(3, 2);
    table.name = "Prices".to_owned();
    // A new spreadsheet has a table of its own, which would share the grid.
    let first: Vec<_> = document.objects().iter().map(|o| o.id).collect();
    let mut editor = Editor::new(document);
    editor
        .edit("Objects", |edit| {
            for id in first {
                edit.remove_object(id)?;
            }
            let kinds = [
                ObjectKind::Table(std::sync::Arc::new(table)),
                ObjectKind::Chart(std::sync::Arc::new(desk_chart::Chart::new(
                    desk_chart::ChartKind::Bar,
                ))),
                ObjectKind::Shape(Shape::Rectangle),
            ];
            for (n, kind) in kinds.into_iter().enumerate() {
                let x = 40.0 + 200.0 * n as f64;
                let mut object =
                    Object::new(edit.new_id(), kind, Frame::from_pt(x, 300.0, 150.0, 90.0));
                object.anchor = anchor;
                edit.add_object(object)?;
            }
            Ok(())
        })
        .unwrap();
    editor.document().clone()
}

/// The table, the chart and the shape as written, without what places
/// them in their document: the anchor, the stacking and the name of the
/// stream of a chart. A table is its columns and its rows: in a
/// spreadsheet, its name, its place, its headers and what Desk keeps of
/// it are in its named range, and the style of the grid is that of the
/// sheet.
fn written(out: &odf::TextDocument) -> (Vec<odf::DrawObject>, Vec<odf::ChartDocument>) {
    let mut objects: Vec<odf::DrawObject> = match (&out.sheets, &out.slides) {
        (Some(sheets), _) => {
            let table = odf::DrawObject::new(odf::DrawKind::Table(sheets[0].grid.clone()));
            std::iter::once(table)
                .chain(sheets[0].shapes.clone())
                .collect()
        }
        (_, Some(slides)) => slides[0].shapes.clone(),
        _ => out.page_objects.clone(),
    };
    for object in &mut objects {
        object.anchor = None;
        object.anchor_page = None;
        object.z_index = None;
        // The frame of a table has a style on a page alone, so the names
        // of the others differ.
        object.style = object.style.take().map(|name| {
            let style = out.style(odf::Family::Graphic, &name).unwrap();
            format!("{:?}", style.properties)
        });
        match &mut object.kind {
            odf::DrawKind::Table(table) => {
                *object = odf::DrawObject::new(odf::DrawKind::Table(odf::Table {
                    columns: std::mem::take(&mut table.columns),
                    rows: std::mem::take(&mut table.rows),
                    ..odf::Table::default()
                }));
            }
            odf::DrawKind::Object { href, .. } => href.clear(),
            _ => {}
        }
    }
    (
        objects,
        out.charts.iter().map(|(_, chart)| chart.clone()).collect(),
    )
}

#[test]
fn sf13_ac6_a_table_a_chart_and_a_shape_are_written_alike_in_the_three_formats() {
    let text = written(&desk_filters::odt::export(&with_objects(
        Document::new_word_processing(),
    )));
    let sheet = written(&desk_filters::odt::export(&with_objects(
        Document::new_spreadsheet("Sheet", "Table"),
    )));
    let slides = written(&desk_filters::odt::export(&with_objects(
        Document::new_presentation(),
    )));
    assert_eq!(text.1.len(), 1);
    assert_eq!(sheet, text);
    assert_eq!(slides, text);
}

/// S202 (B-169 AC-10): the link of an object is an action of a click, and
/// that of a text an address with the name of the slide, as other programs
/// have them. Both go on pointing to the slide after it moves.
#[test]
fn s202_the_links_to_slides_come_back() {
    let links = [
        ("desk:page/3", "show", Some("#page3")),
        ("desk:slide/next", "next-page", None),
        ("desk:slide/previous", "previous-page", None),
        ("desk:slide/first", "first-page", None),
        ("desk:slide/last", "last-page", None),
        ("desk:slide/last-viewed", "last-visited-page", None),
        ("desk:slide/exit", "stop", None),
    ];
    let mut editor = Editor::new(presentation());
    editor
        .edit("Links", |edit| {
            let mut png = Vec::new();
            let mut encoder = png::Encoder::new(&mut png, 1, 1);
            encoder.set_color(png::ColorType::Rgba);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[10, 20, 30, 255]).unwrap();
            writer.finish().unwrap();
            let image = desk_model::Picture::from_png(png).unwrap();
            for (index, (link, ..)) in links.iter().enumerate() {
                // A frame, a custom shape and the others write it in places
                // of their own.
                let kind = match index % 4 {
                    0 => ObjectKind::Shape(Shape::Rectangle),
                    1 => ObjectKind::Shape(Shape::Ellipse),
                    2 => ObjectKind::Shape(Shape::Star {
                        points: 5,
                        inner: 400,
                    }),
                    _ => ObjectKind::Image(image.clone()),
                };
                let mut shape =
                    Object::new(edit.new_id(), kind, Frame::from_pt(50.0, 60.0, 90.0, 90.0));
                shape.anchor = Anchor::Page(0);
                shape.link = Some((*link).into());
                edit.add_object(shape)?;
            }
            let style = edit.document().styles().default_paragraph();
            let mut run = desk_model::Run::new("The end");
            run.attrs.link = Some(Some("desk:page/3".into()));
            let paragraph = desk_model::Paragraph::from_runs(
                edit.new_id(),
                style,
                desk_model::ParaAttrs::default(),
                [run],
            )?;
            let text = desk_model::TextBox::new([paragraph].into(), desk_model::Length::ZERO);
            let mut words = Object::new(
                edit.new_id(),
                ObjectKind::TextBox(text),
                Frame::from_pt(9.0, 9.0, 90.0, 40.0),
            );
            words.anchor = Anchor::Page(0);
            edit.add_object(words)
        })
        .unwrap();
    let document = editor.document().clone();
    let bytes = write_odp_with_thumbnail(&document, None).unwrap();
    keep("links.odp", &bytes);
    let source = odf::read_odp_document(&bytes).unwrap();
    let shapes = &source.slides.as_ref().unwrap()[0].shapes;
    for (shape, (link, action, address)) in shapes.iter().zip(links) {
        let written = (shape.action.as_deref(), shape.link.as_deref());
        assert_eq!(written, (Some(action), address), "{link}");
    }
    let read = read_odp(&bytes).unwrap();
    let found = |document: &Document| -> Vec<String> {
        let objects = document
            .objects()
            .iter()
            .filter(|o| o.anchor == Anchor::Page(0));
        let of_text = |o: &Object| {
            let paragraphs = o.text_box()?.paragraphs.clone();
            let run = paragraphs.first()?.runs().next()?.attrs.link.clone();
            run.flatten()
        };
        objects
            .filter_map(|o| o.link.clone().or_else(|| of_text(o)))
            .map(|link| link.to_string())
            .collect()
    };
    assert_eq!(found(&read), found(&document));
    assert_eq!(found(&read).len(), links.len() + 1);
    // Moved to the second place, the slide keeps its links.
    let mut editor = Editor::new(read);
    editor
        .edit("Move", |edit| edit.move_layout_pages(&[2], 1).map(|_| ()))
        .unwrap();
    let after = found(editor.document());
    assert_eq!(
        (&*after[0], &**after.last().unwrap()),
        ("desk:page/2", "desk:page/2")
    );
}

/// T132: a box of another program whose style grows with its text does so
/// in Desk, and opens with the height that the file gives it.
#[test]
fn t132_a_box_that_grows_says_so_in_its_style() {
    let content = r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0">
<office:automatic-styles>
<style:style style:name="tall" style:family="graphic"><style:graphic-properties draw:auto-grow-height="true"/></style:style>
<style:style style:name="wide" style:family="graphic"><style:graphic-properties draw:auto-grow-height="true" draw:auto-grow-width="true"/></style:style>
<style:style style:name="kept" style:family="graphic"><style:graphic-properties draw:auto-grow-height="false"/></style:style>
</office:automatic-styles>
<office:body><office:presentation><draw:page draw:name="Start">
<draw:frame draw:style-name="tall" svg:width="100pt" svg:height="200pt"><draw:text-box><text:p>One</text:p></draw:text-box></draw:frame>
<draw:frame draw:style-name="kept" svg:width="100pt" svg:height="200pt"><draw:text-box><text:p>One</text:p></draw:text-box></draw:frame>
<draw:frame draw:style-name="wide" svg:width="100pt" svg:height="200pt"><draw:text-box><text:p>One</text:p></draw:text-box></draw:frame>
<draw:frame draw:style-name="tall" svg:width="100pt" svg:height="200pt"><draw:text-box draw:chain-next-name="next"><text:p>One</text:p></draw:text-box></draw:frame>
<draw:frame draw:name="next" draw:style-name="tall" svg:width="100pt" svg:height="200pt"><draw:text-box><text:p/></draw:text-box></draw:frame>
</draw:page></office:presentation></office:body></office:document-content>"#;
    let source = odf::read_streams(content, None, None).unwrap();
    let read = desk_filters::odt::import_presentation(&source).unwrap();
    let boxes: Vec<_> = read
        .objects()
        .iter()
        .map(|o| {
            let (tall, wide) = (read.grows(o), read.widest(o).is_some());
            (tall, wide, o.frame.height.to_pt())
        })
        .collect();
    // The last two are linked, and the text goes from one to the other: each
    // keeps its height, or the first would never fill.
    assert_eq!(
        boxes,
        [
            (true, false, 200.0),
            (false, false, 200.0),
            (true, true, 200.0),
            (false, false, 200.0),
            (false, false, 200.0)
        ]
    );
}

/// S202: a listener of another program that plays a sound or runs a
/// program gives the object no link.
#[test]
fn s202_an_action_that_runs_a_program_is_not_a_link() {
    let content = r##"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0" xmlns:script="urn:oasis:names:tc:opendocument:xmlns:script:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0">
<office:body><office:presentation>
<draw:page draw:name="Start"><draw:rect svg:x="1cm" svg:y="1cm" svg:width="2cm" svg:height="2cm"><office:event-listeners><presentation:event-listener script:event-name="dom:click" presentation:action="execute" xlink:href="file:///bin/true"/></office:event-listeners></draw:rect>
<draw:rect svg:x="4cm" svg:y="1cm" svg:width="2cm" svg:height="2cm"><office:event-listeners><presentation:event-listener script:event-name="dom:click" presentation:action="show" xlink:href="#The%20end"/></office:event-listeners></draw:rect></draw:page>
<draw:page draw:name="The end"/>
</office:presentation></office:body></office:document-content>"##;
    let source = odf::read_streams(content, None, None).unwrap();
    let read = desk_filters::odt::import_presentation(&source).unwrap();
    let links: Vec<_> = read.objects().iter().map(|o| o.link.as_deref()).collect();
    assert_eq!(links, [None, Some("desk:page/2")]);
}
