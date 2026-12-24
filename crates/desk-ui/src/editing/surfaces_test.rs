// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tests of what an object takes, run on a page, on a sheet and on a
//! slide: each command changes the object, shows on its surface and is one
//! step to undo.

use std::rc::Rc;

use desk_model::{
    AlphaSeed, Anchor, Combine, Document, Fill, Frame, FrameStyle, ImageFill, Length, Media,
    NodeId, Object, ObjectKind, ObjectShadow, Picture, PictureFrame, Rgba, Shape, Story, Stroke,
};
use gtk::gdk;

use super::TextEditor;
use super::objects::{NewShape, find};
use crate::view::DocumentView;

/// An editor of each kind of document, with the words for a test that
/// fails.
fn on_every_surface(test: impl Fn(&TextEditor, &str)) {
    for (surface, document) in [
        ("page", Document::new_page_layout()),
        ("sheet", Document::new_spreadsheet("Sheet", "Table")),
        ("slide", Document::new_presentation()),
    ] {
        test(&TextEditor::new(&DocumentView::new(), document), surface);
    }
}

/// The surface in sight, as it is drawn.
fn drawn(editor: &TextEditor) -> Vec<u8> {
    let page = editor.view.current_page().unwrap_or(0);
    let pages = editor.view.drawn_pages();
    let png = |painter: &mut desk_render::Painter| painter.thumbnail_png(&pages[page], 600);
    editor.view.with_painter(png).unwrap().unwrap()
}

/// Runs a command that changes the document and what its surface shows,
/// in one step to undo.
fn changes(editor: &TextEditor, what: &str, command: impl FnOnce()) {
    let (before, looked) = (editor.document(), drawn(editor));
    command();
    let after = editor.document();
    assert!(after.objects() != before.objects(), "{what}: no change");
    assert!(drawn(editor) != looked, "{what}: it does not show");
    editor.undo();
    assert!(
        editor.document().objects() == before.objects(),
        "{what}: undo"
    );
    assert!(drawn(editor) == looked, "{what}: undo does not show");
    editor.redo();
    assert!(
        editor.document().objects() == after.objects(),
        "{what}: redo"
    );
}

/// Adds a shape on the surface in sight, with its frame in points.
fn shape(editor: &TextEditor, shape: NewShape, at: (f64, f64, f64, f64)) -> NodeId {
    editor.insert_shape(shape);
    // A new text box is ready to type in.
    editor.leave_story(None);
    editor.select_objects(vec![last(editor)]);
    editor.set_object("Move", |object| {
        object.frame = Frame::from_pt(at.0, at.1, at.2, at.3);
    });
    editor.selected_objects()[0]
}

fn selected(editor: &TextEditor) -> Object {
    let id = editor.selected_objects()[0];
    editor.document().objects().get(id).unwrap().clone()
}

/// A picture of two colors, one on each side.
fn two_colors() -> Picture {
    let bytes = [[230, 30, 30], [30, 30, 230]].map(|color| color.repeat(20));
    let rows = bytes.concat().repeat(30);
    let pixels = gtk::gdk_pixbuf::Pixbuf::from_bytes(
        &gtk::glib::Bytes::from_owned(rows),
        gtk::gdk_pixbuf::Colorspace::Rgb,
        false,
        8,
        40,
        30,
        120,
    );
    Picture::from_png(pixels.save_to_bufferv("png", &[]).unwrap()).unwrap()
}

/// S106, S107, T166, T167.
#[test]
fn s106_s107_t166_t167_the_fill_the_border_and_the_effects() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            shape(editor, NewShape::Rectangle, (60.0, 60.0, 160.0, 120.0));
            let styles = |name: &str, change: &dyn Fn(&mut desk_model::GraphicStyle)| {
                changes(editor, &format!("{name} on a {surface}"), || {
                    editor.style_objects(name, |style, _| change(style));
                });
            };
            let (red, blue) = (Rgba::rgb(200, 30, 30), Rgba::rgb(30, 30, 200));
            let gradient = Fill::Gradient {
                from: red,
                to: blue,
                angle: 0,
            };
            let picture = Fill::Image {
                picture: two_colors(),
                mode: ImageFill::Stretch,
                tint: None,
            };
            styles("Fill", &|s| s.fill = Some(Fill::Color(red)));
            styles("Gradient", &|s| s.fill = Some(gradient.clone()));
            styles("Image Fill", &|s| s.fill = Some(picture.clone()));
            styles("Border", &|s| {
                s.stroke = Some(Stroke::new(blue, Length::from_pt(6.0)))
            });
            styles("Shadow", &|s| s.shadow = Some(ObjectShadow::default()));
            styles("Reflection", &|s| s.reflection = Some(50));
            styles("Opacity", &|s| s.opacity = 40);
            styles("Picture Frame", &|s| {
                s.stroke = None;
                s.frame = Some(PictureFrame::new(FrameStyle::Classic));
            });
            styles("No Fill", &|s| s.fill = None);
        });
    });
}

/// S108, T168.
#[test]
fn w122_s108_t168_the_title_and_the_caption_of_an_object() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            shape(editor, NewShape::Star, (60.0, 90.0, 160.0, 120.0));
            let id = editor.selected_objects()[0];
            for (what, title) in [("title", true), ("caption", false)] {
                changes(editor, &format!("the {what} on a {surface}"), || {
                    editor.show_captions(title, true);
                });
                assert!(selected(editor).captions.unwrap().get(title).shown);
            }
            changes(editor, &format!("the title below on a {surface}"), || {
                editor.set_titles_below(true);
            });
            // Its words are edited where they are.
            editor.enter_story(
                Story::Caption {
                    object: id,
                    title: false,
                },
                0,
                None,
            );
            changes(editor, &format!("the words on a {surface}"), || {
                editor.replace_selection("Typing", "Harvest");
            });
            editor.leave_story(None);
            editor.select_objects(vec![id]);
            changes(editor, &format!("no caption on a {surface}"), || {
                editor.show_captions(false, false);
            });
        });
    });
}

/// S109, T170.
#[test]
fn w106_s109_t170_a_picture_goes_inside_the_text_of_a_shape() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            for new in [NewShape::TextBox, NewShape::Rectangle] {
                let id = shape(editor, new, (60.0, 60.0, 200.0, 160.0));
                changes(
                    editor,
                    &format!("a picture in a {new:?} on a {surface}"),
                    || {
                        editor.enter_story(Story::TextBox(id), 0, None);
                        editor.insert_picture_in_line(two_colors());
                        editor.leave_story(None);
                    },
                );
                // It is of the text, and moves and goes with it.
                let picture = editor
                    .document()
                    .objects()
                    .get(last(editor))
                    .unwrap()
                    .clone();
                assert_eq!(picture.anchor, Anchor::InText);
                editor.select_objects(vec![id]);
                changes(editor, &format!("the {new:?} with its picture"), || {
                    editor.delete_objects();
                });
            }
        });
    });
}

/// S086, T169.
#[test]
fn s086_t169_the_styles_of_objects_tables_and_charts() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let say = |what: &str| format!("{what} on a {surface}");
            let shapes =
                [60.0, 260.0].map(|x| shape(editor, NewShape::Rectangle, (x, 60.0, 120.0, 120.0)));
            let green = Fill::Color(Rgba::rgb(30, 160, 60));
            editor.style_objects("Fill", |style, _| style.fill = Some(green.clone()));
            editor.new_object_style();
            let style = selected(editor).object_style.unwrap();
            editor.select_objects(vec![shapes[0]]);
            changes(editor, &say("a style applied"), || {
                editor.apply_object_style(style);
            });
            assert_eq!(selected(editor).style.fill, Some(green));
            // Updated from one shape, the other follows it.
            editor.style_objects("Opacity", |style, _| style.opacity = 50);
            changes(editor, &say("the style updated"), || {
                editor.update_object_style();
            });
            let other = editor.document().objects().get(shapes[1]).unwrap().clone();
            assert_eq!(other.style.opacity, 50);
            // The menu of a style acts on one that the object did not
            // take (PXV-48).
            let one = editor.object_info().unwrap().styles.styles[1].id;
            editor.style_objects("Opacity", |style, _| style.opacity = 30);
            editor.redefine_object_style(one);
            assert_eq!(selected(editor).object_style, Some(one));
            let kept = |id| editor.document().object_styles().get(id).cloned();
            assert_eq!(kept(one).unwrap().graphic.opacity, 30);
            assert_eq!(kept(style).unwrap().graphic.opacity, 50);
            editor.rename_object_style(style, "Meadow").unwrap();
            assert_eq!(&*kept(style).unwrap().name, "Meadow");
            editor.delete_object_style(style);
            assert_eq!(kept(style), None);

            editor.insert_table();
            let styles = editor.table_styles();
            let now = editor.current_table_style();
            let next = styles.iter().find(|s| Some(s.id) != now).unwrap().id;
            changes(editor, &say("a table style"), || {
                editor.apply_table_style(next)
            });
            assert_eq!(editor.current_table_style(), Some(next));
            editor.create_table_style();
            assert_eq!(editor.table_styles().len(), styles.len() + 1);

            editor.insert_chart(desk_model::chart::ChartKind::Column);
            let styles = editor.chart_styles().len();
            let now = editor.current_chart_style();
            let next = (0..styles).find(|i| Some(*i) != now).unwrap();
            changes(editor, &say("a chart style"), || {
                editor.apply_chart_style(next)
            });
            assert_eq!(editor.current_chart_style(), Some(next));
            editor.create_chart_style();
            assert_eq!(editor.chart_styles().len(), styles + 1);
        });
    });
}

/// S095, T155.
#[test]
fn w108_s095_t155_pictures_of_each_format_are_masked_and_replaced() {
    crate::with_gtk(|| {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="60">
            <circle cx="40" cy="30" r="25" fill="#c02020"/></svg>"##;
        let heic = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/fixtures/images/gradient-64x48.heic"
        ))
        .unwrap();
        let pictures = [
            ("PNG", two_colors()),
            ("SVG", Picture::from_svg(svg.to_vec(), 80.0, 60.0).unwrap()),
            ("HEIC", Picture::from_heic(heic, 64, 48).unwrap()),
        ];
        on_every_surface(|editor, surface| {
            for (format, picture) in &pictures {
                let say = |what: &str| format!("{what} {format} on a {surface}");
                changes(editor, &say("insert"), || {
                    editor.insert_picture_at(picture.clone(), None);
                });
                editor.select_objects(vec![last(editor)]);
                editor.set_object("Resize", |object| {
                    object.frame = Frame::from_pt(200.0, 120.0, 160.0, 120.0);
                });
                assert!(matches!(selected(editor).kind, ObjectKind::Image(_)));
                changes(editor, &say("mask"), || editor.mask_picture(NewShape::Star));
                editor.stop_editing_mask();
                changes(editor, &say("replace"), || {
                    let other = pictures.iter().find(|(name, _)| name != format).unwrap();
                    editor.replace_picture(other.1.clone());
                });
                editor.delete_objects();
            }
        });
    });
}

/// The object in front of the others.
fn last(editor: &TextEditor) -> NodeId {
    editor.document().objects().iter().last().unwrap().id
}

/// Where a point of an object is on the view, given in parts of its width
/// and height.
fn spot(editor: &TextEditor, id: NodeId, u: f64, v: f64) -> (f64, f64) {
    let state = editor.state.borrow();
    let (page, placed) = find(&state.layout, id).unwrap();
    let x = f64::from(placed.x) + u * f64::from(placed.width);
    let y = f64::from(placed.y) + v * f64::from(placed.height);
    editor.view.to_area(page, x, y).unwrap()
}

/// S096, T156.
#[test]
fn s096_t156_instant_alpha_takes_a_color_out() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            editor.insert_picture_at(two_colors(), None);
            editor.set_object("Resize", |object| {
                object.frame = Frame::from_pt(200.0, 120.0, 160.0, 120.0);
            });
            let id = editor.selected_objects()[0];
            assert!(editor.start_instant_alpha());
            let (x, y) = spot(editor, id, 0.25, 0.5);
            changes(editor, &format!("Instant Alpha on a {surface}"), || {
                assert!(editor.press_alpha(x, y));
                assert!(editor.drag_alpha(20.0, 0.0));
                editor.end_alpha_drag();
            });
            let alpha = selected(editor).picture.alpha;
            let tolerance = AlphaSeed::TOLERANCE + 10;
            assert!(matches!(alpha[..], [seed] if seed.tolerance == tolerance));
            editor.stop_instant_alpha();
            changes(editor, &format!("Restore Colors on a {surface}"), || {
                editor.restore_colors();
            });
        });
    });
}

/// S101, T160.
#[test]
fn w113_s101_t160_shapes_are_combined_broken_apart_and_kept() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let two = || {
                let ids = [60.0, 120.0]
                    .map(|x| shape(editor, NewShape::Ellipse, (x, 60.0, 100.0, 100.0)));
                editor.select_objects(ids.to_vec());
            };
            for how in [
                Combine::Unite,
                Combine::Intersect,
                Combine::Subtract,
                Combine::Exclude,
            ] {
                two();
                changes(editor, &format!("{how:?} on a {surface}"), || {
                    editor.combine_shapes(how);
                    assert_eq!(editor.selected_objects().len(), 1);
                });
                editor.select_objects(vec![last(editor)]);
                editor.delete_objects();
            }
            // Two that do not touch are one shape of two parts.
            let ids =
                [60.0, 260.0].map(|x| shape(editor, NewShape::Ellipse, (x, 60.0, 100.0, 100.0)));
            editor.select_objects(ids.to_vec());
            editor.combine_shapes(Combine::Unite);
            assert_eq!(editor.selected_objects().len(), 1);
            editor.break_apart_shapes();
            assert_eq!(editor.selected_objects().len(), 2);
            // A shape of the library, and what it gives to My Shapes.
            let made = crate::shape_library::entry("heart")
                .unwrap()
                .made()
                .unwrap();
            changes(editor, &format!("the library on a {surface}"), || {
                editor.insert_library_shape(made);
            });
            editor.select_objects(vec![last(editor)]);
            assert_eq!(editor.shapes_to_save().len(), 1);
        });
    });
}

/// S102, T161.
#[test]
fn obj_09_s102_t161_the_points_of_a_shape_and_the_pen() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let id = shape(editor, NewShape::Rectangle, (60.0, 60.0, 160.0, 120.0));
            assert!(editor.make_editable());
            let none = gdk::ModifierType::empty();
            assert!(editor.points_key(gdk::Key::Tab, none));
            changes(editor, &format!("a point moved on a {surface}"), || {
                assert!(editor.points_key(gdk::Key::Right, gdk::ModifierType::SHIFT_MASK));
            });
            editor.select_objects(Vec::new());
            assert!(!editor.editing_points());
            // The pen draws a triangle, closed on its first point.
            changes(editor, &format!("the pen on a {surface}"), || {
                editor.start_pen();
                for (u, v) in [(0.2, 0.3), (0.8, 0.3), (0.5, 0.9), (0.2, 0.3)] {
                    let (x, y) = spot(editor, id, u, v);
                    assert!(editor.press_pen(1, x, y));
                    editor.end_pen_drag();
                }
                assert!(!editor.pen_on());
            });
            let object = editor
                .document()
                .objects()
                .get(last(editor))
                .unwrap()
                .clone();
            let ObjectKind::Shape(Shape::Path { points, closed }) = object.kind else {
                panic!("a shape drawn through points on a {surface}");
            };
            assert!(closed && points.len() == 3);
        });
    });
}

/// T168, S108.
#[test]
fn nxvi_14_nxvi_76_pxv_24_t168_s108_a_table_and_a_chart_have_a_caption() {
    use crate::{chart_pane::ChartGroups, table_pane::TableGroups};
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let of = editor.clone();
            let editor_of: crate::formatting::EditorOf = Rc::new(move || Some(of.clone()));
            editor.insert_table();
            let table = TableGroups::new(editor_of.clone());
            table.show(editor);
            assert!(!table.caption.is_active());
            changes(
                editor,
                &format!("the caption of a table on a {surface}"),
                || {
                    table.caption.set_active(true);
                },
            );
            assert!(editor.caption_shown());
            editor.insert_chart(desk_model::chart::ChartKind::Column);
            let chart = ChartGroups::new(editor_of);
            chart.show(editor);
            assert!(!chart.caption.is_active());
            changes(
                editor,
                &format!("the caption of a chart on a {surface}"),
                || {
                    chart.caption.set_active(true);
                },
            );
            // Its words are edited where they are.
            let id = editor.selected_objects()[0];
            let story = Story::Caption {
                object: id,
                title: false,
            };
            changes(
                editor,
                &format!("the words of a chart on a {surface}"),
                || {
                    editor.enter_story(story, 0, None);
                    editor.replace_selection("Typing", "Orders of March");
                    editor.leave_story(None);
                },
            );
            editor.select_objects(vec![id]);
            chart.show(editor);
            assert!(chart.caption.is_active());
            chart.caption.set_active(false);
            assert!(!editor.caption_shown());
        });
    });
}

/// S095.
#[test]
fn kobj_02_s095_an_image_larger_than_the_slide_is_made_smaller_or_kept() {
    let large = Picture::from_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="4000" height="1000"/>"#.to_vec(),
        4000.0,
        1000.0,
    )
    .unwrap();
    crate::with_gtk(move || {
        let placed = |document: Document| {
            let editor = TextEditor::new(&DocumentView::new(), document);
            editor.insert_picture_at(large.clone(), None);
            let frame = selected(&editor).frame;
            [frame.x, frame.y, frame.width, frame.height].map(|l| l.to_pt().round())
        };
        let slide = placed(Document::new_presentation());
        assert!(slide[2] < 4000.0 && slide[0] >= 0.0, "{slide:?}");
        crate::preferences::with_changed(
            |p| p.scale_placed_images = false,
            || {
                let [x, _, width, height] = placed(Document::new_presentation());
                assert_eq!((width, height), (4000.0, 1000.0));
                // In the middle of the slide, past both its sides.
                assert!(x < 0.0 && x + width > 2000.0, "{x}");
                // It is of the slides alone.
                assert!(placed(Document::new_page_layout())[2] < 1000.0);
            },
        );
    });
}

/// S121, T165.
#[test]
fn w119_s121_t165_a_sound_is_made_smaller_as_it_is_inserted() {
    use crate::optimize::tests::{made, wait};
    crate::with_gtk(|| {
        let wave = made(
            "audiotestsrc num-buffers=50 samplesperbuffer=4410 \
             ! audio/x-raw,format=S16LE,rate=44100,channels=2 ! wavenc",
            "wav",
        );
        let sound = Media::from_bytes(wave).unwrap();
        on_every_surface(|editor, surface| {
            let kept = || editor.selected_media().unwrap().1.data().len();
            editor.insert_media(sound.clone(), None);
            assert_eq!(kept(), sound.data().len());
            crate::preferences::with_changed(
                |p| p.optimize_media = true,
                || {
                    editor.insert_media(sound.clone(), None);
                    wait(|| kept() < sound.data().len());
                },
            );
            assert!(kept() < sound.data().len() / 4, "on a {surface}");
        });
    });
}
