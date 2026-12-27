// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a document of each of the three apps keeps in its file besides its
//! content: its password, its lock, its information and its language
//! (part 11 of phase C1).

use std::sync::Arc;

use desk_filters::files::{self, Format};
use desk_model::{
    AlphaSeed, Anchor, Document, Editor, Fill, Frame, FrameStyle, GraphicStyle, Language, Length,
    Metadata, Object, ObjectKind, ObjectShadow, ObjectStyleKind, Paragraph, Picture, PictureFrame,
    Rgba, Shape, Story, Stroke, TextBox,
};

#[test]
fn the_three_kinds_keep_the_information_the_language_and_the_lock() {
    // T149: the language with its region, and with its script.
    for (format, document, language) in [
        (Format::Odt, Document::new_word_processing(), "pt-BR"),
        (
            Format::Ods,
            Document::new_spreadsheet("Sheet", "Table"),
            "zh-Hant-TW",
        ),
        (Format::Odp, Document::new_presentation(), "ar-EG"),
    ] {
        let mut editor = Editor::new(document);
        let metadata = Metadata {
            title: "Trip".into(),
            author: "Ana".into(),
            comments: "Draft".into(),
            keywords: vec!["sea".into(), "summer".into()],
        };
        editor
            .edit("Information", |edit| {
                edit.set_metadata(metadata.clone())?;
                edit.set_document_language(Language::new(language))
            })
            .unwrap();
        editor.set_locked(true);
        let bytes = files::write(editor.document(), format, None, None).unwrap();
        let path =
            std::env::temp_dir().join(format!("desk-kept-{}.{format:?}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let read = files::read(&path, format, None, ("Sheet", "Table"));
        std::fs::remove_file(&path).unwrap();
        let document = read.unwrap().document;
        assert_eq!(document.metadata(), &metadata, "{format:?}");
        assert_eq!(document.language(), Language::new(language), "{format:?}");
        assert!(document.is_locked(), "{format:?}");
    }
}

/// Objects with all that the Style, Image and Text tabs give them: the
/// fill, the border and the effects, the title and the caption, a mask and
/// Instant Alpha, a picture in the text of a box, and a table and a chart
/// with a caption.
fn styled_objects(document: Document) -> Document {
    let anchor = match document.sheets() {
        Some(sheets) => Anchor::Sheet(sheets[0].id),
        None => Anchor::Page(0),
    };
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="30"/>"#;
    let picture = Picture::from_svg(svg.to_vec(), 40.0, 30.0).unwrap();
    let graphic = GraphicStyle {
        fill: Some(Fill::Gradient {
            // B-125 AC-87: the file keeps how clear each color is.
            from: Rgba {
                a: 51,
                ..Rgba::rgb(200, 30, 30)
            },
            to: Rgba {
                a: 128,
                ..Rgba::rgb(30, 30, 200)
            },
            angle: 9_000,
        }),
        stroke: Some(Stroke::new(Rgba::rgb(0, 90, 0), Length::from_pt(3.0))),
        opacity: 60,
        shadow: Some(ObjectShadow::default()),
        reflection: Some(40),
        frame: None,
    };
    let mut table = desk_model::Table::new(3, 2);
    table.name = "Prices".to_owned();
    let chart = desk_chart::Chart::new(desk_chart::ChartKind::Bar);
    let mut editor = Editor::new(document);
    let ids = editor
        .edit("Objects", |edit| {
            let style = edit.add_object_style(ObjectStyleKind::Shape, "Sunset", graphic, None)?;
            let normal = edit.document().styles().default_paragraph();
            let words = Arc::from([Paragraph::new(edit.new_id(), normal)]);
            let mut words = TextBox::new(words, Length::from_pt(4.0));
            words.grows = true;
            words.widens = true;
            let kinds = [
                ObjectKind::Shape(Shape::Ellipse),
                ObjectKind::Image(picture.clone()),
                ObjectKind::TextBox(words),
                ObjectKind::Table(Arc::new(table)),
                ObjectKind::Chart(Arc::new(chart)),
            ];
            let mut ids = Vec::new();
            for (n, kind) in kinds.into_iter().enumerate() {
                let id = edit.new_id();
                // A table is as tall as its three rows.
                let high = match kind {
                    ObjectKind::Table(_) => 60.0,
                    _ => 90.0,
                };
                let frame = Frame::from_pt(20.0 + 160.0 * n as f64, 300.0, 144.0, high);
                let mut object = Object::new(id, kind, frame);
                object.anchor = anchor;
                if let ObjectKind::Image(_) = object.kind {
                    object.picture.mask = Some(Frame::from_pt(-18.0, -9.0, 180.0, 135.0));
                    object.picture.mask_shape = Some(Shape::Ellipse);
                    object.picture.alpha = Arc::from([AlphaSeed {
                        x: 2_500,
                        y: 5_000,
                        tolerance: 20,
                    }]);
                    object.style.frame = Some(PictureFrame::new(FrameStyle::Classic));
                }
                edit.add_object(object)?;
                ids.push(id);
                edit.show_caption(id, true, true)?;
                edit.show_caption(id, false, true)?;
                let story = Story::Caption {
                    object: id,
                    title: false,
                };
                edit.edit_story(story, |edit| {
                    let start = edit.document().start();
                    edit.insert_text(start, "Harvest").map(|_| ())
                })?;
            }
            edit.create_table_style(ids[3], "Prices {number}")?;
            {
                use desk_model::chart::{Chart, ChartKind, ChartLook};
                let look = ChartLook::of(&Chart::new(ChartKind::Column));
                edit.create_chart_style(ids[4], "Harvest", look)?;
            }
            edit.set_title_below(ids[0], true)?;
            edit.apply_object_style(&ids[..1], style)?;
            edit.edit_story(Story::TextBox(ids[2]), |edit| {
                let start = edit.document().start();
                let frame = Frame::from_pt(0.0, 0.0, 40.0, 30.0);
                let object = Object::new(edit.new_id(), ObjectKind::Image(picture), frame);
                edit.insert_object_in_text(start, object).map(|_| ())
            })?;
            Ok(ids)
        })
        .unwrap();
    assert_eq!(ids.len(), 5);
    editor.document().clone()
}

/// What an object keeps, without its identifier.
fn look_of(document: &Document, object: &Object) -> String {
    let captions = object.captions.as_deref().map(|captions| {
        let words = [&captions.title, &captions.caption].map(|caption| {
            let words: String = caption.paragraphs.iter().map(|p| p.text()).collect();
            (caption.shown, words)
        });
        (words, captions.title_below)
    });
    let style = document.object_style_of(object);
    let named = style.map(|(style, same)| (style.name.clone(), same));
    let kind = match &object.kind {
        ObjectKind::Image(picture) => (picture.width(), picture.height()),
        _ => (0, 0),
    };
    format!(
        "{:?} {:?} {:?} {captions:?} {named:?} {kind:?} {:?}",
        object.style,
        object.picture,
        object.frame,
        object.anchor == Anchor::InText,
    )
}

/// S095, S096, S106, S107, S108, S109, T155, T156, T166, T167, T168, T170.
#[test]
fn s095_s096_s106_s107_s108_s109_t155_t156_t166_t167_t168_t170_the_look_of_objects_comes_back() {
    for (format, document) in [
        (Format::Odt, Document::new_page_layout()),
        (Format::Ods, Document::new_spreadsheet("Sheet", "Table")),
        (Format::Odp, Document::new_presentation()),
    ] {
        let document = styled_objects(document);
        let bytes = files::write(&document, format, None, None).unwrap();
        let path =
            std::env::temp_dir().join(format!("desk-look-{}.{format:?}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let read = files::read(&path, format, None, ("Sheet", "Table"));
        std::fs::remove_file(&path).unwrap();
        let read = read.unwrap().document;
        let looks = |document: &Document| -> Vec<String> {
            let objects = document.objects().iter();
            let mut looks: Vec<String> = objects.map(|o| look_of(document, o)).collect();
            // An object of a text may come before that of its box or after.
            looks.sort();
            looks
        };
        // The styles that the user made are in the file too (S086, T169).
        let styles = |document: &Document| -> (Vec<String>, usize) {
            let tables = document.table_styles().iter().map(|s| s.name.to_string());
            (tables.collect(), document.chart_styles().len())
        };
        assert_eq!(styles(&read), styles(&document), "{format:?}");
        let (before, after) = (looks(&document), looks(&read));
        assert_eq!(after.len(), before.len(), "{format:?}");
        for (after, before) in after.iter().zip(&before) {
            assert_eq!(after, before, "{format:?}");
        }
    }
}

/// T131 (B-123-drawing-of-charts AC-11). The background of a chart and the
/// fills of its series, with their pictures, on a page, a sheet and a slide.
#[test]
fn t131_the_fills_and_the_pictures_of_a_chart_come_back() {
    use desk_chart::{Chart, ChartKind, SeriesFill};
    let picture = |side: u8| {
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{side}" height="9"/>"#);
        Fill::Image {
            picture: Picture::from_svg(svg.into_bytes(), f64::from(side), 9.0).unwrap(),
            mode: desk_model::ImageFill::ScaleToFill,
            tint: None,
        }
    };
    let mut chart = Chart::new(ChartKind::Column);
    chart.background = Some(picture(10));
    chart.border = Some(desk_model::table::Border::solid(1_000, Rgba::BLACK));
    chart.series[0].fill = SeriesFill::Fill(Fill::Gradient {
        from: Rgba::WHITE,
        to: Rgba::BLACK,
        angle: 4_500,
    });
    chart.series[1].fill = SeriesFill::Fill(picture(20));
    // Those behind the text of its parts too (T121, C5-chart-panes AC-54).
    chart.text.background = Some(picture(30));
    chart.change_text(desk_chart::ChartPart::Title, |text| {
        text.background = Some(picture(40));
        text.shadow = Some(desk_chart::DEFAULT_SHADOW);
        (text.underline, text.strikethrough) = (true, true);
        text.set_face(300);
    });
    // Those of the axes (AC-61).
    chart.value_axis.title = Some("Money".into());
    chart.value_axis.reference_lines = vec![desk_chart::ReferenceLine {
        kind: desk_chart::ReferenceKind::Average,
        name: "Middle".into(),
        show_name: true,
        show_value: true,
        line: desk_chart::ChartLine::REFERENCE,
        text: None,
    }];
    let axis = desk_chart::AxisId::Value;
    for (i, part) in [
        desk_chart::ChartPart::Axis(axis),
        desk_chart::ChartPart::AxisName(axis),
        desk_chart::ChartPart::Reference(axis, 0),
    ]
    .into_iter()
    .enumerate()
    {
        chart.change_text(part, |text| text.background = Some(picture(50 + i as u8)));
    }
    for (format, document) in [
        (Format::Odt, Document::new_word_processing()),
        (Format::Ods, Document::new_spreadsheet("Sheet", "Table")),
        (Format::Odp, Document::new_presentation()),
    ] {
        let anchor = match document.sheets() {
            Some(sheets) => Anchor::Sheet(sheets[0].id),
            None => Anchor::Page(0),
        };
        let mut editor = Editor::new(document);
        editor
            .edit("Chart", |edit| {
                let kind = ObjectKind::Chart(Arc::new(chart.clone()));
                let frame = Frame::from_pt(20.0, 20.0, 300.0, 200.0);
                let mut object = Object::new(edit.new_id(), kind, frame);
                object.anchor = anchor;
                edit.add_object(object)
            })
            .unwrap();
        let bytes = files::write(editor.document(), format, None, None).unwrap();
        let path =
            std::env::temp_dir().join(format!("desk-chart-{}.{format:?}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let read = files::read(&path, format, None, ("Sheet", "Table"));
        std::fs::remove_file(&path).unwrap();
        let document = read.unwrap().document;
        let back = document.objects().iter().find_map(|o| match &o.kind {
            ObjectKind::Chart(chart) => Some(chart.clone()),
            _ => None,
        });
        assert_eq!(back.as_deref(), Some(&chart), "{format:?}");
    }
}
