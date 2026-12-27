// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tests of what an object takes, run on a page, on a sheet and on a
//! slide: each command changes the object, shows on its surface and is one
//! step to undo.

use std::cell::Cell;
use std::rc::Rc;

use desk_model::{
    AlphaSeed, Anchor, AuthorColor, CharAttrs, Combine, Document, Fill, FontWeight, Frame,
    FrameStyle, ImageFill, Length, Media, NodeId, Object, ObjectKind, ObjectShadow, ParaAttrs,
    Picture, PictureFrame, Rgba, Shape, Story, Stroke,
};
use gtk::{gdk, glib};

use super::LooksOf;
use super::object_inserts::NewShape;
use super::objects::find;
use super::{CommentTarget, FieldKind, Hit, LetterMark, LetterStep, Match, TextEditor};
use crate::surface_comments::Said;
use crate::text_nav::{Selection, Spot};
use crate::view::DocumentView;

/// An editor of each kind of document, with the words for a test that
/// fails.
pub(crate) fn on_every_surface(test: impl Fn(&TextEditor, &str)) {
    for (surface, document) in [
        ("page", Document::new_page_layout()),
        ("sheet", Document::new_spreadsheet("Sheet", "Table")),
        ("slide", Document::new_presentation()),
    ] {
        let document = crate::with_ready_styles(document);
        test(&TextEditor::new(&DocumentView::new(), document), surface);
    }
}

/// The same, with the words of a text box selected, and the box.
pub(crate) fn with_words(text: &str, test: impl Fn(&TextEditor, &str, NodeId)) {
    on_every_surface(|editor, surface| {
        editor.insert_shape(NewShape::TextBox);
        let id = last(editor);
        editor.leave_story(None);
        editor.select_objects(vec![id]);
        // The width stays, and what is done to the text shows in it.
        editor.set_object("Width", |o| {
            if o.text_box().is_some_and(|text| text.widens) {
                o.frame.width = Length::from_points(432);
            }
        });
        editor.edit_text_box(id, 0, None);
        editor.select_all();
        editor.replace_selection("Typing", text);
        editor.select_all();
        test(editor, surface, id);
    });
}

/// Selects the text between two places, each a paragraph and an offset.
pub(crate) fn pick(editor: &TextEditor, from: (usize, usize), to: (usize, usize)) {
    editor.select(Selection {
        anchor: Spot::new(from.0, from.1),
        focus: Spot::new(to.0, to.1),
    });
}

/// The surface in sight, as it is drawn.
pub(crate) fn drawn(editor: &TextEditor) -> Vec<u8> {
    let page = editor.view.current_page().unwrap_or(0);
    let pages = editor.view.drawn_pages();
    let png = |painter: &mut desk_render::Painter| painter.thumbnail_png(&pages[page], 600);
    editor.view.with_painter(png).unwrap().unwrap()
}

/// Runs a command that changes the document and what its surface shows,
/// in one step to undo.
pub(crate) fn changes(editor: &TextEditor, what: &str, command: impl FnOnce()) {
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

            // A movie has styles too, and a sound has none (B-126).
            let mut mov = vec![0, 0, 0, 20];
            mov.extend(b"ftypqt  \0\0\0\0qt  moov");
            editor.insert_media(Media::from_bytes(mov).unwrap(), None);
            let styles = editor.object_info().unwrap().styles;
            assert_eq!(styles.styles.len(), 6, "{}", say("the styles of a movie"));
            assert_eq!(styles.current, styles.default);
            let framed = styles.styles.iter().find(|s| s.graphic.stroke.is_some());
            let framed = framed.unwrap().id;
            changes(editor, &say("a movie style"), || {
                editor.apply_object_style(framed)
            });
            assert!(selected(editor).style.stroke.is_some());
            editor.new_object_style();
            assert_eq!(editor.object_info().unwrap().styles.styles.len(), 7);
            editor.delete_object_style(selected(editor).object_style.unwrap());
            assert_eq!(editor.object_info().unwrap().styles.styles.len(), 6);

            editor.insert_table();
            let styles = editor.table_styles();
            let current = || editor.table_styles_info().current;
            let now = current();
            assert_eq!(now, Some(styles[0].id));
            let next = styles.iter().find(|s| Some(s.id) != now).unwrap().id;
            changes(editor, &say("a table style"), || {
                editor.apply_table_style(next, false)
            });
            assert_eq!(current(), Some(next));
            editor.create_table_style();
            assert_eq!(editor.table_styles().len(), styles.len() + 1);

            editor.insert_chart(desk_model::chart::ChartKind::Column);
            let styles = editor.chart_styles();
            let has = |n: usize| Some((styles[n].clone(), false));
            assert_eq!(editor.current_chart_style(), has(0));
            changes(editor, &say("a chart style"), || {
                editor.apply_chart_style(&styles[1].name)
            });
            assert_eq!(editor.current_chart_style(), has(1));
            editor.create_chart_style(LooksOf::All);
            assert_eq!(editor.chart_styles().len(), styles.len() + 1);
        });
    });
}

/// T051: the frame of a new table is as wide as its columns, and of a
/// checklist too, whose first column is narrow.
#[test]
fn t051_a_new_table_has_the_width_of_its_columns() {
    use desk_model::table::TableKind;
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            for kind in [TableKind::Headers, TableKind::Checklist] {
                editor.insert_table_of(None, Some(kind));
                let object = selected(editor);
                let columns = editor.table_of(object.id).unwrap().total_width();
                let wide = object.frame.width.to_pt() - f64::from(columns) / 1000.0;
                assert!(wide.abs() < 0.01, "{kind:?} on a {surface}: {wide}");
            }
        });
    });
}

/// NEST-01 to NEST-06, T068, S127, T007 (B-122-look-of-tables AC-26 to AC-31):
/// the commands on the table styles.
#[test]
fn b122_t068_s127_t007_tables_follow_their_styles() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let say = |what: &str| format!("{what} on a {surface}");
            editor.insert_table();
            let first = selected(editor).id;
            editor.insert_table();
            let second = selected(editor).id;
            let table = |id| editor.table_of(id).unwrap();
            let info = || editor.table_styles_info();
            let basic = info().styles[0].id;
            assert!(info().selected);
            assert_eq!((info().current, info().modified), (Some(basic), false));
            assert_eq!(info().default, Some(basic));

            // What a cell has of its own is said, and one command of the table
            // or of the cells takes it off.
            let red = desk_model::Rgba::rgb(200, 0, 0);
            select_cells(editor, second, (1, 0), (2, 1));
            editor.set_cell_fill(Some(desk_model::table::CellFill::Color(red)));
            assert!(info().modified, "{}", say("a fill"));
            select_cells(editor, second, (1, 0), (1, 1));
            changes(editor, &say("reapply"), || editor.reapply_table_style());
            let own = |row, col| table(second).cell(row, col).style.fill.clone();
            assert_eq!((own(1, 0), own(1, 1)), (None, None));
            assert!(own(2, 0).is_some() && own(2, 1).is_some());
            editor.select_objects(vec![second]);
            let kept = info().styles[2].id;
            editor.apply_table_style(kept, false);
            assert!(own(2, 0).is_some());
            assert!(info().modified);
            changes(editor, &say("clear"), || {
                editor.apply_table_style(basic, true)
            });
            assert!(!table(second).has_own_looks());
            assert_eq!((info().current, info().modified), (Some(basic), false));

            // The other table of the style takes what the style takes.
            select_cells(editor, second, (0, 0), (0, table(second).cols() - 1));
            editor.set_cell_fill(Some(desk_model::table::CellFill::Color(red)));
            let before = table(second).cell_fill(0, 2);
            editor.redefine_table_style(basic);
            assert_eq!(table(second).cell_fill(0, 2), before);
            assert_eq!(table(second).cell(0, 2).style.fill, None);
            assert_eq!(table(first).style.header_row_fill, Some(red));
            assert!(!info().modified, "{}", say("redefined"));

            // Two tables at once take a style, and a copied one.
            editor.select_objects(vec![first, second]);
            editor.apply_table_style(kept, false);
            assert_eq!(info().current, Some(kept));
            editor.select_objects(vec![first]);
            editor.apply_table_style(basic, false);
            editor.copy_table_style();
            editor.select_objects(vec![first, second]);
            assert_eq!(info().current, None);
            editor.paste_table_style();
            assert_eq!((info().current, info().modified), (Some(basic), false));

            // New tables take the default.
            editor.set_default_table_style(kept);
            editor.insert_table();
            assert_eq!(info().current, Some(kept));
            let third = selected(editor).id;
            // So does a table pasted to match, with nothing of its own.
            select_cells(editor, second, (1, 0), (1, 1));
            editor.set_cell_fill(Some(desk_model::table::CellFill::Color(red)));
            editor.select_objects(vec![second]);
            assert!(editor.copy_objects());
            assert!(editor.paste_objects(true));
            assert_eq!((info().current, info().modified), (Some(basic), true));
            assert!(editor.paste_objects(false));
            assert_eq!((info().current, info().modified), (Some(kept), false));
            editor.delete_objects();

            // A style of an image has its color, and the others of its look.
            let image = desk_model::Picture::from_svg(
                br##"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><rect width="9" height="9" fill="#208020"/></svg>"##
                    .as_slice(),
                9.0,
                9.0,
            );
            assert!(editor.table_style_from_image(kept, &image.unwrap()));
            let styles = info().styles;
            assert_eq!(styles.len(), 13);
            let green = desk_model::Rgba::rgb(0x20, 0x80, 0x20);
            assert_eq!(styles[12].look.header_row_fill, Some(green));
            assert_eq!(styles[12].look.font, styles[2].look.font);
            editor.move_table_style(styles[12].id, 0);
            assert_eq!(info().styles[0].id, styles[12].id);
            assert!(editor.rename_table_style(kept, "Mine").is_ok());
            assert!(editor.rename_table_style(kept, "Green").is_err());
            let look = table(third).style.clone();
            editor.delete_table_style(kept);
            assert_eq!(table(third).style, look);
            assert_eq!(info().styles.len(), 12);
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
pub(crate) fn last(editor: &TextEditor) -> NodeId {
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

/// T092, T174, S158: the marks of the comments on the surface in sight are
/// drawn, on the text of a box, on an object and on a cell, and Next
/// Comment goes through them.
#[test]
fn w149_t092_t174_s158_comments_on_a_text_an_object_and_a_cell() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let boxed = shape(editor, NewShape::TextBox, (60.0, 90.0, 160.0, 60.0));
            editor.select_objects(Vec::new());
            editor.enter_story(Story::TextBox(boxed), 0, None);
            editor.replace_selection("Typing", "Sales rose");
            let word = editor.comment_target().unwrap();
            assert!(matches!(word, CommentTarget::Text(..)), "{surface}");
            let on_text = editor.add_comment_on(word, "Ana", "How much?").unwrap();
            assert_eq!(editor.comment_marks().len(), 1, "{surface}");
            assert_eq!(editor.comment_flags().len(), 1, "{surface}");
            editor.leave_story(None);
            let star = shape(editor, NewShape::Star, (300.0, 140.0, 80.0, 80.0));
            let target = editor.comment_target().unwrap();
            assert_eq!(target, CommentTarget::Object(star), "{surface}");
            let on_star = editor.add_comment_on(target, "Bo", "Red").unwrap();
            editor.insert_table();
            let table = last(editor);
            editor.select_objects(vec![table]);
            editor.set_object("Move", |o| {
                (o.frame.x, o.frame.y) = (Length::from_pt(60.0), Length::from_pt(260.0));
            });
            editor.select_cell(table, (1, 1));
            let target = editor.comment_target().unwrap();
            assert_eq!(target, CommentTarget::Cell(table, 1, 1), "{surface}");
            let on_cell = editor.add_comment_on(target, "Ana", "Check").unwrap();
            // A mark each, that of the cell at its corner.
            let flags = editor.comment_flags();
            let corners: Vec<_> = flags.iter().filter(|f| f.corner).map(|f| f.id).collect();
            assert_eq!(
                (flags.len(), &corners[..]),
                (3, &[on_cell][..]),
                "{surface}"
            );
            assert_eq!(editor.view.comment_mark_colors().len(), 1 + 3, "{surface}");
            // Hidden, no mark is there to press.
            let star_flag = flags.iter().find(|f| f.id == on_star).unwrap().at;
            let (x, y, ..) = editor
                .view
                .to_area_rect(
                    star_flag.page,
                    (star_flag.x0 + 1.0, star_flag.y0 + 1.0),
                    (star_flag.x1, star_flag.y1),
                )
                .unwrap();
            editor.set_show_comments(false);
            assert!(editor.view.comment_mark_colors().is_empty(), "{surface}");
            assert!(!editor.press_comment_mark(x, y), "{surface}");
            editor.set_show_comments(true);
            // T175, S159: the marks are in the color the author chose.
            let own = crate::comments_page::author();
            let on_box = CommentTarget::Object(boxed);
            let mine = editor.add_comment_on(on_box, &own, "Mine").unwrap();
            let shown = editor.view.comment_mark_colors();
            // One on the text, and a square or a corner of each comment.
            assert_eq!(shown.len(), 1 + 4, "{surface}");
            for color in [AuthorColor::Teal, AuthorColor::Pink] {
                editor.set_local_author_color(color);
                let now = editor.view.comment_mark_colors();
                assert!(now.contains(&color), "{surface}");
            }
            editor.delete_comment(mine);
            assert!(editor.press_comment_mark(x, y), "{surface}");
            assert_eq!(editor.selected_objects(), [star], "{surface}");
            // Next Comment and the list go from the top.
            editor.select_objects(Vec::new());
            assert!(editor.select_comment(on_text), "{surface}");
            assert_eq!(editor.go_to_comment(true), Some(on_star), "{surface}");
            assert_eq!(editor.go_to_comment(true), Some(on_cell), "{surface}");
            assert_eq!(editor.go_to_comment(true), None, "{surface}");
            // Back on the text, the text alone is selected.
            assert_eq!(editor.go_to_comment(false), Some(on_star), "{surface}");
            assert_eq!(editor.go_to_comment(false), Some(on_text), "{surface}");
            assert_eq!(editor.story(), Some(Story::TextBox(boxed)), "{surface}");
            assert!(!editor.has_selected_objects(), "{surface}");
            let listed: Vec<_> = editor
                .comments_in_order()
                .into_iter()
                .map(|c| (c.id, c.page))
                .collect();
            assert_eq!(
                listed,
                [on_text, on_star, on_cell].map(|id| (id, Some(0))),
                "{surface}"
            );
            let name = ["Page 1", "Sheet 1", "Slide 1"];
            assert!(name.contains(&&*editor.page_name(0)), "{surface}");
            editor.delete_comment(on_text);
            assert!(editor.comment_marks().is_empty(), "{surface}");
        });
    });
}

/// KXVI-14, NXVI-62: S160 and T143, a highlight is on the text of a box,
/// and not on a cell.
#[test]
fn w059_s160_t143_a_highlight_on_the_text_of_a_box() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let boxed = shape(editor, NewShape::TextBox, (60.0, 90.0, 400.0, 60.0));
            editor.select_objects(Vec::new());
            editor.enter_story(Story::TextBox(boxed), 0, None);
            editor.replace_selection("Typing", "Sales rose");
            assert_eq!(editor.add_highlight("Ana"), None, "{surface}");
            editor.select_all();
            let id = editor.add_highlight("Ana").expect(surface);
            assert!(editor.is_highlight(id), "{surface}");
            assert_eq!(editor.comment_marks().len(), 1, "{surface}");
            assert!(editor.comment_flags().is_empty(), "{surface}");
            editor.select_all();
            assert_eq!(editor.remove_comments_in_selection(), 1, "{surface}");
            assert!(editor.document().comments().is_empty(), "{surface}");
            editor.leave_story(None);
            editor.insert_table();
            editor.select_cell(last(editor), (1, 1));
            assert_eq!(editor.add_highlight("Ana"), None, "{surface}");
        });
    });
}

/// S158: Next Comment shows the slide of the comment, and the cards are
/// under the names of the slides.
#[test]
fn s158_the_comments_go_through_the_slides() {
    crate::with_gtk(|| {
        let editor = TextEditor::new(&DocumentView::new(), Document::new_presentation());
        let comment = |text| {
            let shape = shape(&editor, NewShape::Star, (60.0, 90.0, 80.0, 80.0));
            editor
                .add_comment_on(CommentTarget::Object(shape), "Ana", text)
                .unwrap()
        };
        let first = comment("one");
        editor.new_slide();
        let second = comment("two");
        assert_eq!(editor.current_slide(), 1);
        assert_eq!(editor.go_to_comment(false), Some(first));
        assert_eq!(editor.current_slide(), 0);
        assert_eq!(editor.go_to_comment(true), Some(second));
        assert_eq!(editor.current_slide(), 1);
        let places: Vec<_> = editor
            .comments_in_order()
            .into_iter()
            .map(|c| editor.page_name(c.page.unwrap()))
            .collect();
        assert_eq!(places, ["Slide 1", "Slide 2"]);
    });
}

/// T174 and S158, AC-11 and AC-12 of docs/specs/B-169-comments.md: a
/// comment with nothing selected is on the sheet or the slide itself, in a
/// box that is written in, moved and resized, and has no mark.
#[test]
fn t174_s158_a_comment_on_the_sheet_or_the_slide_itself() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            editor.select_objects(Vec::new());
            let boxes = editor.state.borrow().surface_comments.clone();
            let Some(target) = editor.comment_target() else {
                // Pages has none on a page.
                assert_eq!(surface, "page");
                return;
            };
            let CommentTarget::Surface(on) = target else {
                panic!("on a {surface}: {target:?}");
            };
            let id = editor.comment_on_surface(on).unwrap();
            let comment = || editor.document().comments().get(id).cloned().unwrap();
            let frame = || comment().surface.unwrap().frame;
            assert_eq!(comment().author.as_ref(), crate::comments_page::author());
            // As large as in Numbers and Keynote 16.0, in the middle of the
            // slide or of what is in sight of the sheet.
            let (width, height) = desk_model::NEW_COMMENT_SIZE;
            let middle = match editor.view.in_sight() {
                Some(sight) if surface == "sheet" => sight,
                _ => {
                    let (width, height) = editor.view.page_size(0).unwrap();
                    (0.0, 0.0, width, height)
                }
            };
            let start = |from: f64, to: f64, size: f64| {
                (f64::midpoint(from, to) - size / 2.0).max(from).max(0.0)
            };
            let expected = Frame::from_pt(
                start(middle.0, middle.2, width),
                start(middle.1, middle.3, height),
                width,
                height,
            );
            assert_eq!(frame(), expected, "{surface}");
            // Its box shows, over the canvas, where the document has it.
            let [(shown, place, text)] = &boxes.shown()[..] else {
                panic!("no box on a {surface}");
            };
            assert_eq!((*shown, &**text), (id, ""), "{surface}");
            let scale = editor.view.scale();
            assert!(
                (place.2 - frame().width.to_pt() * scale).abs() < 1.5,
                "{surface}"
            );
            // It is the comment in use, without a mark or a highlight.
            assert_eq!(editor.comment_at_cursor(), Some(id), "{surface}");
            assert!(editor.comment_flags().is_empty(), "{surface}");
            assert!(editor.comment_marks().is_empty(), "{surface}");
            assert!(!editor.is_highlight(id), "{surface}");
            // What is written in one visit is one step.
            boxes.write(id, "Ask");
            boxes.write(id, " Bo ");
            assert_eq!(comment().text.as_ref(), "Ask Bo ", "{surface}");
            editor.undo();
            assert_eq!(comment().text.as_ref(), "", "{surface}");
            assert_eq!(boxes.shown()[0].2, "", "{surface}");
            editor.redo();
            assert_eq!(boxes.shown()[0].2, "Ask Bo ", "{surface}");
            // Moved by its heading, and resized by its corner.
            let before = frame();
            let (left, top, width, height) = boxes.shown()[0].1;
            boxes.say(
                id,
                Said::Placed {
                    place: (left + 30.0 * scale, top + 60.0 * scale, width, height),
                    resized: false,
                    joins: false,
                },
            );
            let near = |a: Length, b: f64| (a.to_pt() - b).abs() < 0.1;
            assert!(near(frame().x, before.x.to_pt() + 30.0), "{surface}");
            assert!(near(frame().y, before.y.to_pt() + 60.0), "{surface}");
            assert_eq!(
                (frame().width, frame().height),
                (before.width, before.height)
            );
            let moved = frame();
            let (left, top, width, height) = boxes.shown()[0].1;
            boxes.say(
                id,
                Said::Placed {
                    place: (left, top, width + 40.0 * scale, height),
                    resized: true,
                    joins: false,
                },
            );
            assert!(
                near(frame().width, before.width.to_pt() + 40.0),
                "{surface}"
            );
            assert_eq!((frame().x, frame().y), (moved.x, moved.y), "{surface}");
            editor.undo();
            editor.undo();
            assert_eq!(frame(), before, "{surface}");
            // Some of it stays on its sheet or slide.
            boxes.say(
                id,
                Said::Placed {
                    place: (-9000.0, -9000.0, width, height),
                    resized: false,
                    joins: false,
                },
            );
            assert_eq!(frame().x.to_pt(), 0.0, "{surface}");
            // It takes the color of its author, and goes with the marks.
            editor.set_local_author_color(AuthorColor::Teal);
            assert_eq!(boxes.shown().len(), 1, "{surface}");
            editor.set_show_comments(false);
            assert!(boxes.shown().is_empty(), "{surface}");
            editor.set_show_comments(true);
            assert_eq!(boxes.shown().len(), 1, "{surface}");
            // A second one is clear of the first, and its text can be
            // emptied without deleting it.
            editor.undo();
            editor.undo();
            let second = editor.comment_on_surface(on).unwrap();
            let shown = boxes.shown();
            assert_eq!(shown.len(), 2, "{surface}");
            assert_ne!(shown[0].1, shown[1].1, "{surface}");
            editor.set_comment_text(second, "Red");
            editor.set_comment_text(second, "");
            assert!(editor.document().comments().get(second).is_some());
            // The card quotes the sheet or the slide.
            let listed = editor.comments_in_order();
            assert_eq!(listed.len(), 2, "{surface}");
            assert_eq!(
                (&*listed[0].on, listed[0].page),
                (&*editor.page_name(0), Some(0))
            );
            // Delete takes the box away.
            boxes.say(second, Said::Deleted);
            assert_eq!(boxes.shown().len(), 1, "{surface}");
        });
    });
}

/// S158: the box of a comment shows with its slide, and Next Comment goes
/// from one to the other, past the comments on objects.
#[test]
fn s158_the_comments_of_the_slides_themselves_go_with_them() {
    crate::with_gtk(|| {
        let editor = TextEditor::new(&DocumentView::new(), Document::new_presentation());
        let boxes = editor.state.borrow().surface_comments.clone();
        let comment = |slide| {
            let on = editor.document().surface_at(slide).unwrap();
            editor.go_to_page(slide);
            editor.comment_on_surface(on).unwrap()
        };
        let shown = || {
            // The boxes follow the pages once these are laid out.
            while glib::MainContext::default().iteration(false) {}
            boxes.shown().iter().map(|b| b.0).collect::<Vec<_>>()
        };
        let first = comment(0);
        let star = shape(&editor, NewShape::Star, (60.0, 400.0, 80.0, 80.0));
        let on_star = editor
            .add_comment_on(CommentTarget::Object(star), "Ana", "Red")
            .unwrap();
        editor.new_slide();
        let second = comment(1);
        assert_eq!(shown(), [second]);
        assert_eq!(editor.go_to_comment(false), Some(on_star));
        assert_eq!(editor.go_to_comment(false), Some(first));
        assert_eq!((editor.current_slide(), shown()), (0, vec![first]));
        assert_eq!(editor.go_to_comment(false), None);
        assert_eq!(editor.go_to_comment(true), Some(on_star));
        assert_eq!(editor.go_to_comment(true), Some(second));
        assert_eq!((editor.current_slide(), shown()), (1, vec![second]));
        // With nothing selected, from the slide in sight.
        let third = {
            editor.new_slide();
            comment(2)
        };
        editor.state.borrow_mut().reviewed = None;
        editor.go_to_page(1);
        assert_eq!(editor.go_to_comment(true), Some(second));
        assert_eq!(editor.go_to_comment(true), Some(third));
    });
}

/// T174: a sheet scrolls as far as the comments on it go.
#[test]
fn t174_the_view_goes_as_far_as_the_comments_of_the_sheet() {
    crate::with_gtk(|| {
        let document = Document::new_spreadsheet("Sheet", "Table");
        let editor = TextEditor::new(&DocumentView::new(), document);
        let on = editor.document().surface_at(0).unwrap();
        let id = editor.comment_on_surface(on).unwrap();
        let far = (4000.0, 3000.0, 200.0, 100.0);
        let boxes = editor.state.borrow().surface_comments.clone();
        let place = Said::Placed {
            place: far,
            resized: false,
            joins: false,
        };
        let before = editor.view.page_size(0).unwrap();
        boxes.say(id, place);
        let after = editor.view.page_size(0).unwrap();
        assert!(after.0 > before.0 && after.0 * editor.view.scale() >= 4000.0);
        editor.set_show_comments(false);
        assert!(editor.view.page_size(0).unwrap().0 < after.0);
    });
}

/// Two shapes with text, in a group.
fn grouped(editor: &TextEditor) -> (NodeId, NodeId) {
    let ids = [NewShape::TextBox, NewShape::Rectangle]
        .into_iter()
        .zip([60.0, 260.0])
        .map(|(new, x)| {
            let id = shape(editor, new, (x, 300.0, 160.0, 80.0));
            editor.edit_text_box(id, 0, None);
            editor.replace_selection("Typing", "Words");
            editor.leave_story(None);
            id
        })
        .collect::<Vec<_>>();
    editor.select_objects(ids.clone());
    editor.group_objects();
    (ids[0], ids[1])
}

/// T132, S063 (B-169 AC-1 to AC-5).
#[test]
fn b277_the_text_of_an_object_inside_a_group_is_typed_in_place() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let (text, rectangle) = grouped(editor);
            let group = editor.selected_objects()[0];
            let words = |id| {
                let document = editor.document();
                let paragraphs = document.story_paragraphs(Story::TextBox(id));
                paragraphs.iter().map(|p| p.text()).collect::<String>()
            };
            let press = |presses, id| {
                let (page, x, y) = {
                    let state = editor.state.borrow();
                    let (page, placed) = find(TextEditor::main_layout(&state), id).unwrap();
                    let (x, y) = placed.center();
                    (page, f64::from(x), f64::from(y))
                };
                let (x, y) = editor.view.to_area(page, x, y).unwrap();
                editor.press_object(presses, x, y, gdk::ModifierType::empty());
                editor.end_object_drag();
            };
            for (turn, id) in [(0, text), (0, rectangle), (3_000, text), (3_000, rectangle)] {
                let typed = if turn == 0 { "Rice" } else { "Corn" };
                let say = |what: &str| format!("{what} of {id:?} turned {turn} on a {surface}");
                editor.leave_story(None);
                editor.select_objects(vec![group]);
                editor.arrange_objects("Rotate", |edit, ids| {
                    edit.rotate_objects(ids, turn).map(|()| None)
                });
                // The first double click selects the object, and the next
                // puts the cursor in its text.
                press(2, id);
                assert_eq!(editor.selected_objects(), [id], "{}", say("selecting"));
                press(2, id);
                assert_eq!(editor.story(), Some(Story::TextBox(id)), "{}", say("text"));
                editor.select_all();
                changes(editor, &say("typing"), || {
                    editor.replace_selection("Typing", typed);
                });
                assert_eq!(words(id), typed);
                // The cursor is over the object, which stays turned.
                {
                    let caret = editor.view.caret().unwrap();
                    let state = editor.state.borrow();
                    let main = TextEditor::main_layout(&state);
                    let (_, placed) = find(main, id).unwrap();
                    assert_eq!(placed.object.rotation, turn, "{}", say("turned"));
                    let (x, y) = (caret.x + caret.width / 2.0, caret.top + caret.bottom);
                    let (x, y) = (x as f32, y as f32 / 2.0);
                    assert!(placed.contains(x, y, 1.0), "{}", say("the cursor"));
                }
                // Out of its text the object is selected, and turned.
                editor.leave_story(None);
                editor.select_objects(vec![id]);
                {
                    let state = editor.state.borrow();
                    let (_, placed) = find(&state.layout, id).unwrap();
                    assert_eq!(placed.object.rotation, turn, "{}", say("back"));
                }
            }
            // A press on another of the group, from the text, selects it.
            press(2, text);
            press(2, text);
            assert_eq!(editor.story(), Some(Story::TextBox(text)));
            press(1, rectangle);
            assert_eq!(editor.selected_objects(), [rectangle], "on a {surface}");
        });
    });
}

/// B-339 (D-243): a box turned by itself stays turned too, with the cursor, the
/// selection and the marks of its text.
#[test]
fn b169_ac4_a_turned_box_stays_turned_while_its_text_is_typed_in() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            for turn in [9_000, 3_000] {
                let say = |what: &str| format!("{what}, turned {turn} on a {surface}");
                let id = shape(editor, NewShape::TextBox, (100.0, 300.0, 200.0, 60.0));
                editor.arrange_objects("Rotate", |edit, ids| {
                    edit.rotate_objects(ids, turn).map(|()| None)
                });
                let placed = || {
                    let state = editor.state.borrow();
                    let found = find(TextEditor::main_layout(&state), id);
                    found.unwrap().1.into_owned()
                };
                let turned = drawn(editor);
                editor.edit_text_box(id, 0, None);
                assert_eq!(placed().object.rotation, turn, "{}", say("typing"));
                assert!(drawn(editor) == turned, "{}", say("drawn"));
                editor.replace_selection("Typing", "Wordz here\nTwo");
                assert!(drawn(editor) != turned, "{}", say("drawn"));
                // The cursor is where the letters show, and a click there
                // finds it.
                let width = |at: Spot| {
                    let lines = placed().lines;
                    let line = lines.iter().find(|line| line.paragraph == at.paragraph);
                    let line = line.unwrap();
                    let x = line.origin.0 + line.line.caret_x(at.offset);
                    (x, (line.top() + line.bottom()) / 2.0)
                };
                let near = |a: f64, b: f32| (a - f64::from(b)).abs() < 0.1;
                for at in [Spot::new(0, 0), Spot::new(0, 4), Spot::new(1, 2)] {
                    editor.select(Selection::cursor(at));
                    let caret = editor.view.caret().unwrap();
                    let placed = placed();
                    let (x, y) = width(at);
                    let (x, y) = placed.to_page(x - placed.x, y - placed.y);
                    let middle = (
                        caret.x + caret.width / 2.0,
                        (caret.top + caret.bottom) / 2.0,
                    );
                    let there = near(middle.0, x) && near(middle.1, y);
                    assert!(there, "{}: {caret:?} {x} {y}", say("the cursor"));
                    let (x, y) = editor.view.to_area(0, middle.0, middle.1).unwrap();
                    assert_eq!(editor.spot_at(x, y), Some(at), "{}", say("a click"));
                }
                // The arrows go as the text reads.
                assert!(editor.handle_key(gdk::Key::Up, gdk::ModifierType::empty()));
                assert_eq!(editor.selection().focus.paragraph, 0, "{}", say("Up"));
                editor.select(Selection::cursor(Spot::new(0, 1)));
                assert!(editor.handle_key(gdk::Key::Right, gdk::ModifierType::empty()));
                assert_eq!(
                    editor.selection().focus,
                    Spot::new(0, 2),
                    "{}",
                    say("Right")
                );
                // The selection is a rectangle turned as much.
                editor.select(Selection {
                    anchor: Spot::new(0, 0),
                    focus: Spot::new(0, 5),
                });
                let spans = editor.view.shown_selection(0);
                let angle = spans[0].laid_out.unwrap().turn.angle();
                assert!(near(f64::from(-angle.to_degrees()) * 100.0, turn as f32));
                // The tint under a comment is turned on paper too.
                let of = (Spot::new(0, 0), Spot::new(0, 5));
                editor.add_comment(of, "Ana", "Check this").unwrap();
                editor.leave_story(None);
                let printed = editor.printed("Ana", |author, _| (author.to_owned(), String::new()));
                let turned = |place: &desk_render::PrintedPlace| {
                    place
                        .turn
                        .is_some_and(|turn| near(turn.angle().into(), angle))
                };
                let mut places = printed.comments.iter().flat_map(|comment| &comment.places);
                let tint = places.find(|place| turned(place));
                assert!(tint.is_some(), "{}", say("tint"));
                let sheets = crate::with_text_system(|system| {
                    let options = desk_render::PrintOptions::default();
                    desk_render::sheets(&editor.printed_layout(), &printed, options, system)
                });
                let matrix = tint.and_then(|at| at.turn).map(desk_layout::Turn::matrix);
                let tinted = sheets.iter().flat_map(|sheet| &sheet.items).any(|item| {
                    matches!(item, desk_render::Item::Group { transform, items, .. }
                        if Some(*transform) == matrix
                            && matches!(items[..], [desk_render::Item::Rect { .. }]))
                });
                assert!(tinted, "{}", say("tint on paper"));
                assert_eq!(placed().object.rotation, turn, "{}", say("after"));
                let marks = {
                    let state = editor.state.borrow();
                    crate::text_nav::invisibles(state.editor.document(), &state.layout)
                };
                let angles = marks.iter().filter_map(|mark| Some(mark.turn?.angle()));
                assert!(
                    angles
                        .into_iter()
                        .any(|a| near(f64::from(-a.to_degrees()) * 100.0, turn as f32))
                );
                // A double click puts the cursor where it was over the text.
                let (x, y) = {
                    let placed = placed();
                    let (x, y) = width(Spot::new(0, 0));
                    placed.to_page(x - placed.x + 1.0, y - placed.y)
                };
                let (x, y) = editor.view.to_area(0, x.into(), y.into()).unwrap();
                editor.press_object(2, x, y, gdk::ModifierType::empty());
                assert_eq!(editor.story(), Some(Story::TextBox(id)), "{}", say("press"));
                assert_eq!(
                    editor.selection().focus,
                    Spot::new(0, 0),
                    "{}",
                    say("press")
                );
                editor.leave_story(None);
            }
        });
    });
}

/// B-169 AC-6: Tab on an object of a group.
#[test]
fn b277_tab_goes_into_the_text_of_an_object_inside_a_group() {
    crate::with_gtk(|| {
        let none = gdk::ModifierType::empty();
        let editor = TextEditor::new(&DocumentView::new(), Document::new_word_processing());
        let (text, rectangle) = grouped(&editor);
        editor.select_objects(vec![text]);
        assert!(editor.object_key(gdk::Key::Tab, none));
        assert_eq!(editor.story(), Some(Story::TextBox(text)));
        editor.leave_story(None);
        // Shift+Tab goes to the one before.
        editor.select_objects(vec![rectangle]);
        assert!(editor.object_key(gdk::Key::ISO_Left_Tab, gdk::ModifierType::SHIFT_MASK));
        assert_eq!(editor.selected_objects(), [text]);
        on_every_surface(|editor, surface| {
            let (text, rectangle) = grouped(editor);
            editor.select_objects(vec![text]);
            assert!(editor.object_key(gdk::Key::Tab, none));
            assert_eq!(editor.selected_objects(), [rectangle], "on a {surface}");
        });
    });
}

/// T058, T132 (B-169 AC-7).
#[test]
fn b277_the_cells_of_a_table_inside_a_group_are_edited() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let say = |what: &str| format!("{what} on a {surface}");
            editor.insert_table();
            let table = editor.selected_objects()[0];
            let other = shape(editor, NewShape::Rectangle, (20.0, 500.0, 60.0, 40.0));
            editor.select_objects(vec![table, other]);
            editor.group_objects();
            editor.select_objects(vec![table]);
            let (page, x, y) = {
                let state = editor.state.borrow();
                let (page, placed) = find(&state.layout, table).unwrap();
                let (cx, cy, w, h) = placed.table.as_ref().unwrap().cell_rect(1, 1).unwrap();
                (page, placed.x + cx + w / 2.0, placed.y + cy + h / 2.0)
            };
            let (ax, ay) = editor.view.to_area(page, x.into(), y.into()).unwrap();
            assert!(editor.press_object(1, ax, ay, gdk::ModifierType::empty()));
            editor.end_object_drag();
            let cells = editor.selected_cells().unwrap();
            assert_eq!((cells.id, cells.focus), (table, (1, 1)), "{}", say("cell"));
            changes(editor, &say("a cell filled"), || {
                editor.change_table("Fill", |table, _| {
                    table.set_content(1, 1, desk_model::table::Content::Text("Harvest".into()));
                });
            });
        });
    });
}

/// TAB-03, T061 (NS-1109, NS-1619): a table takes the size it is given, its
/// columns in proportion, and one inside a group grows and shrinks with the
/// group.
#[test]
fn tab_03_a_table_takes_the_size_of_its_frame_or_its_group() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let sizes = |id: NodeId| {
                let object = editor.object_by_id(id);
                let ObjectKind::Table(table) = &object.kind else {
                    unreachable!("a table");
                };
                let frame = (object.frame.width.to_pt(), object.frame.height.to_pt());
                (frame, editor.table_size(table))
            };
            let fits = |id, what: &str| {
                let (frame, table) = sizes(id);
                let near = |a: f64, b: f64| (a - b).abs() < 0.5;
                assert!(
                    near(frame.0, table.0) && near(frame.1, table.1),
                    "{what} on a {surface}: {frame:?} for {table:?}"
                );
            };
            let double = || {
                editor.set_each_object("Resize", |object, (.., w, h)| {
                    object.frame.width = Length::from_pt(w * 2.0);
                    object.frame.height = Length::from_pt(h * 2.0);
                });
            };
            editor.insert_table();
            let table = editor.selected_objects()[0];
            editor.change_table("Test", |table, _| table.set_width(1, 40_000));
            let widths = || {
                let table = editor.table_selection().unwrap().0;
                [0, 1, 2].map(|col| i64::from(table.width(col)))
            };
            let before = widths();
            let start = sizes(table).1;
            double();
            fits(table, "a table");
            for (width, before) in widths().into_iter().zip(before) {
                assert!((width - before * 2).abs() < 100, "{surface}");
            }
            assert!((sizes(table).1.0 - start.0 * 2.0).abs() < 1.0, "{surface}");
            let other = shape(editor, NewShape::Rectangle, (20.0, 500.0, 60.0, 40.0));
            editor.select_objects(vec![table, other]);
            editor.group_objects();
            double();
            fits(table, "a table in a group");
            assert!((sizes(table).1.0 - start.0 * 4.0).abs() < 1.0, "{surface}");
            editor.flip_objects(true);
            editor.ungroup_objects();
            fits(table, "a table out of its group");
        });
    });
}

/// OBJ-01, OBJ-06: an object inside a group stays in it, and leaves no mark
/// in the text.
#[test]
fn obj_01_an_object_of_a_group_does_not_go_in_the_line_of_the_text() {
    crate::with_gtk(|| {
        let view = crate::DocumentView::new();
        let editor = TextEditor::new(&view, Document::new_word_processing());
        let (inner, _) = grouped(&editor);
        editor.select_objects(vec![inner]);
        let before = editor.document();
        editor.set_objects_inline(true);
        let after = editor.document();
        assert_eq!(after.body(), before.body());
        assert_eq!(
            after.objects().group_of(inner),
            before.objects().group_of(inner)
        );
    });
}

/// B-169 AC-5: a search looks inside the groups.
#[test]
fn b277_a_search_finds_and_replaces_the_text_inside_a_group() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let (text, rectangle) = grouped(editor);
            editor.select_objects(Vec::new());
            let query = desk_model::Query {
                text: "Words".into(),
                ..Default::default()
            };
            let found = editor.find(&query);
            let story = |hit: &Hit| match &hit.what {
                Match::Text(found) => found.story,
                _ => None,
            };
            let stories: Vec<_> = found.iter().map(story).collect();
            let expected = [text, rectangle].map(|id| Some(Story::TextBox(id)));
            assert_eq!(stories, expected, "on a {surface}");
            editor.select_found(&found[1]);
            assert_eq!(editor.story(), expected[1], "on a {surface}");
            assert_eq!(editor.selected_text(), "Words", "on a {surface}");
            changes(editor, &format!("Replace All on a {surface}"), || {
                assert_eq!(editor.replace_all(&query, "Rice"), 2);
            });
        });
    });
}

/// T173, S163 (B-318, B-169 AC-37): a search goes through the titles that a
/// chart shows, and replaces them.
#[test]
fn t173_s163_a_search_goes_through_the_titles_of_a_chart() {
    use desk_model::chart::{ChartKind, ChartTitle};
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            editor.insert_chart(ChartKind::TwoAxis);
            let chart = last(editor);
            editor.change_chart("Titles", |chart| {
                chart.set_title(ChartTitle::Chart, "Cost, fixed cost");
                chart.set_title(ChartTitle::CategoryAxis, "Months of cost");
                chart.set_title(ChartTitle::SecondAxis, "Cost");
            });
            editor.select_objects(Vec::new());
            let query = desk_model::Query::new("cost");
            let found = |title, range| Match::Chart {
                chart,
                title,
                range,
            };
            let expected = [
                found(ChartTitle::Chart, 0..4),
                found(ChartTitle::Chart, 12..16),
                found(ChartTitle::CategoryAxis, 10..14),
                found(ChartTitle::SecondAxis, 0..4),
            ];
            let hits = editor.find(&query);
            let whats: Vec<_> = hits.iter().map(|hit| hit.what.clone()).collect();
            assert_eq!(whats, expected, "on a {surface}");
            let name = editor.holder_name(&expected[0]);
            assert_eq!(name.as_deref(), Some("Chart, title"));
            let name = editor.holder_name(&expected[3]);
            assert_eq!(name.as_deref(), Some("Chart, axis title"));
            assert_eq!(editor.text_of(&expected[2]), "Months of cost");
            // Each match selects its chart, and Find Next goes on after it.
            let search = crate::find::Search::default();
            *search.query.borrow_mut() = query.clone();
            editor.select_found(&hits[0]);
            assert_eq!(editor.selected_objects(), [chart], "on a {surface}");
            assert!(crate::find::find_next(editor, &search, false));
            assert_eq!(editor.search_place().0, hits[1].start, "on a {surface}");
            let title = |title| {
                let chart = editor.selected_chart().unwrap();
                chart.title_of(title).map(str::to_owned)
            };
            changes(editor, &format!("Replace on a {surface}"), || {
                editor.replace_found(&hits[1], "price");
            });
            editor.select_objects(vec![chart]);
            assert_eq!(
                title(ChartTitle::Chart).as_deref(),
                Some("Cost, fixed price")
            );
            // A title with nothing left in it is off.
            assert_eq!(editor.replace_all(&query, ""), 3, "on a {surface}");
            editor.select_objects(vec![chart]);
            assert_eq!(title(ChartTitle::Chart).as_deref(), Some(", fixed price"));
            assert_eq!(title(ChartTitle::SecondAxis), None);
            editor.undo();
            assert_eq!(editor.find(&query).len(), 3, "one step on a {surface}");
            // A chart without axes does not show their titles.
            editor.select_objects(vec![chart]);
            editor.change_chart("Chart Type", |chart| chart.kind = ChartKind::Pie);
            assert_eq!(editor.find(&query).len(), 1, "on a {surface}");
            // A locked one is found and not replaced.
            editor.lock_objects(true);
            assert_eq!(editor.find(&query).len(), 1, "on a {surface}");
            assert_eq!(editor.replace_all(&query, "price"), 0, "on a {surface}");
        });
    });
}

/// T173, S163 (B-169 AC-19 to AC-21): a search goes through the cells by
/// what they show, the comments and the notes, and replaces what can be
/// typed in.
#[test]
fn t173_s163_a_search_goes_through_all_that_a_surface_shows() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            editor.insert_table();
            let table = last(editor);
            editor.select_cell(table, (0, 0));
            editor.change_table("Typing", |table, _| {
                let locale = desk_model::table::Locale::en_us();
                let cells = [
                    ((1, 1), "rice and rice"),
                    ((1, 2), "2"),
                    ((2, 1), "=C2&\" of rice\""),
                    ((2, 2), "1.5"),
                ];
                for (cell, text) in cells {
                    table.type_text(cell.0, cell.1, text, &locale);
                }
                table.cell_mut(1, 1).link = Some("https://a.org".into());
            });
            let comment = editor
                .add_comment_on(CommentTarget::Object(table), "Ana", "Which rice?")
                .unwrap();
            editor.add_reply(comment, "Bo", "Brown rice");
            let slides = editor.document().is_presentation();
            if slides {
                editor.set_slide_notes(0, "Say:\nRice, rice.");
            }
            editor.select_objects(Vec::new());
            let query = desk_model::Query::new("rice");
            let search = crate::find::Search::default();
            *search.query.borrow_mut() = query.clone();
            let cell = |cell, range| Match::Cell { table, cell, range };
            let part = |part, range| Match::Comment {
                id: comment,
                part,
                range,
            };
            let notes = |range| Match::Notes { slide: 0, range };
            let mut expected = vec![cell((1, 1), 0..4), cell((1, 1), 9..13)];
            expected.push(cell((2, 1), 5..9));
            if slides {
                expected.extend([notes(5..9), notes(11..15)]);
            }
            expected.extend([part(0, 6..10), part(1, 6..10)]);
            let all = || editor.find(&query).into_iter().map(|hit| hit.what);
            let found: Vec<_> = all().collect();
            assert_eq!(found, expected, "on a {surface}");
            // Find Next goes through them in turn, and round.
            let shown = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            editor.connect_found({
                let shown = shown.clone();
                move |found| shown.borrow_mut().push(found.clone())
            });
            for _ in 0..=expected.len() {
                assert!(crate::find::find_next(editor, &search, false));
            }
            let mut round = expected.clone();
            round.push(expected[0].clone());
            assert_eq!(*shown.borrow(), round, "on a {surface}");
            assert_eq!(editor.selected_cells().map(|c| c.focus), Some((1, 1)));
            assert!(crate::find::find_next(editor, &search, true));
            assert_eq!(shown.borrow().last(), expected.last());
            // From a cell that the user selects, the first match is its own.
            editor.select_cell(table, (2, 1));
            assert!(crate::find::find_next(editor, &search, false));
            assert_eq!(shown.borrow().last(), Some(&expected[2]));
            assert_eq!(editor.text_to_find().as_deref(), Some("2 of rice"));
            // Jump to Selection leaves the cell selected.
            editor.jump_to_selection();
            assert_eq!(editor.selected_cells().map(|c| c.focus), Some((2, 1)));
            // One is replaced, with the link of the cell kept.
            let text = |cell: (u32, u32)| {
                let table = editor.table_of(table).unwrap();
                table.source_text(cell.0, cell.1, &editor.locale())
            };
            let hit = |at: usize| editor.find(&query)[at].clone();
            changes(editor, &format!("Replace on a {surface}"), || {
                editor.replace_found(&hit(1), "beans");
            });
            assert_eq!(text((1, 1)), "rice and beans", "on a {surface}");
            let cells = editor.table_of(table).unwrap();
            assert_eq!(
                cells.cell(1, 1).linked().map(|l| &**l),
                Some("https://a.org")
            );
            // The next one is after what was put there.
            editor.undo();
            editor.select_found(&hit(0));
            editor.replace_found(&hit(0), "rice, white");
            assert!(crate::find::find_next(editor, &search, false));
            assert_eq!(shown.borrow().last(), Some(&cell((1, 1), 16..20)));
            editor.undo();
            // A formula and a comment are found, and not replaced.
            let before = editor.document();
            editor.replace_found(&hit(2), "beans");
            editor.replace_found(editor.find(&query).last().unwrap(), "beans");
            assert!(editor.document() == before, "on a {surface}");
            assert_eq!(
                editor.replace_all(&query, "beans"),
                if slides { 4 } else { 2 },
                "on a {surface}"
            );
            assert_eq!(text((1, 1)), "beans and beans");
            assert_eq!(text((2, 1)), "=C2&\" of rice\"");
            assert_eq!(all().count(), 3);
            if slides {
                assert_eq!(editor.slide_notes(0), "Say:\nbeans, beans.");
            }
            editor.undo();
            assert_eq!(all().count(), expected.len(), "one step on a {surface}");
            // What replaces a number is typed as one.
            let number = desk_model::Query::new("1.5");
            assert_eq!(editor.replace_all(&number, "12"), 1);
            let cells = editor.table_of(table).unwrap();
            let content = &cells.cell(2, 2).content;
            assert!(matches!(content, desk_model::table::Content::Number(_)));
            // A number that shows fewer decimals than it has keeps them.
            editor.select_cell(table, (2, 2));
            editor.change_table("Typing", |table, _| {
                let locale = desk_model::table::Locale::en_us();
                table.type_text(2, 2, "3.14159", &locale);
                table.cell_mut(2, 2).format = desk_model::table::Format::Number {
                    decimals: Some(2),
                    thousands: false,
                    negative: Default::default(),
                };
            });
            let number = desk_model::Query::new("3.1");
            let before = editor.document();
            assert_eq!(editor.find(&number).len(), 1);
            assert_eq!(editor.replace_all(&number, "4.1"), 0, "on a {surface}");
            assert!(editor.document() == before);
            // A locked table keeps its cells.
            editor.select_objects(vec![table]);
            editor.lock_objects(true);
            let kept = if slides { 2 } else { 0 };
            assert_eq!(editor.replace_all(&query, "beans"), kept);
        });
    });
}

/// T173, S163 (B-169 AC-24, AC-25): the bar says which match is selected,
/// and the sidebar lists them under their page, sheet or slide.
#[test]
fn t173_s163_the_bar_counts_and_the_sidebar_lists_the_matches() {
    crate::with_gtk(|| {
        let _ = adw::init();
        on_every_surface(|editor, surface| {
            let (text, _) = grouped(editor);
            editor.edit_text_box(text, 0, None);
            editor.select_all();
            editor.replace_selection("Typing", "Brown rice");
            editor.leave_story(None);
            editor.insert_table();
            let table = last(editor);
            editor.select_cell(table, (0, 0));
            editor.change_table("Typing", |table, _| {
                table.type_text(1, 1, "rice", &desk_model::table::Locale::en_us());
                table.name = "Food".into();
                table.options.show_name = true;
            });
            editor.add_comment_on(CommentTarget::Object(table), "Ana", "Which rice?");
            if editor.document().is_presentation() {
                editor.set_slide_notes(0, "Rice.");
            }
            editor.select_objects(Vec::new());
            let search = std::rc::Rc::new(crate::find::Search::default());
            *search.query.borrow_mut() = desk_model::Query::new("rice");
            let of = || {
                let editor = editor.clone();
                let of: crate::formatting::EditorOf =
                    std::rc::Rc::new(move || Some(editor.clone()));
                of
            };
            let bar = crate::find::FindWindow::new(of(), search.clone());
            bar.present();
            let slides = usize::from(editor.document().is_presentation());
            let all = 3 + slides;
            assert_eq!(bar.said(), format!("{all} found"), "on a {surface}");
            assert!(crate::find::find_next(editor, &search, false));
            assert!(crate::find::find_next(editor, &search, false));
            bar.show_place();
            assert_eq!(bar.said(), format!("2 of {all}"), "on a {surface}");
            editor.select_objects(Vec::new());
            bar.show_place();
            assert_eq!(bar.said(), format!("{all} found"), "on a {surface}");
            // The sidebar opens with the search of the bar.
            let sidebar = crate::find::SearchSidebar::new(of(), search);
            sidebar.set_shown(true);
            let mut expected = vec![
                vec![editor.page_name(0), "Brown rice".into()],
                vec!["rice".into(), "Table “Food”, cell B2".into()],
            ];
            if slides > 0 {
                expected.push(vec!["Rice.".into(), "Presenter Notes".into()]);
            }
            expected.push(vec!["Which rice?".into(), "Comment by Ana".into()]);
            assert_eq!(sidebar.listed(), expected, "on a {surface}");
            sidebar.choose(1);
            assert_eq!(editor.selected_cells().map(|c| c.focus), Some((1, 1)));
        });
    });
}

/// T132, S063 (B-169 AC-27): the keys of GNOME move the cursor, select and
/// delete in the text of a box, on every surface.
#[test]
fn t132_s063_the_keys_move_select_and_delete_in_a_text_box() {
    use gdk::{Key, ModifierType as Held};
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            editor.insert_shape(NewShape::TextBox);
            let id = last(editor);
            editor.edit_text_box(id, 0, None);
            let words = |text: &str| {
                editor.select_all();
                for (index, line) in text.split('\n').enumerate() {
                    if index > 0 {
                        editor.split();
                    }
                    editor.replace_selection("Typing", line);
                }
            };
            words("One two\u{2028}One two\nOne two");
            let none = Held::empty();
            let control = Held::CONTROL_MASK;
            let alt = Held::ALT_MASK;
            // Each key from a spot, to where it goes; with Shift, it selects
            // up to there.
            for (from, key, held, to) in [
                ((0, 4), Key::Left, none, (0, 3)),
                ((0, 4), Key::Right, none, (0, 5)),
                ((0, 5), Key::Left, control, (0, 4)),
                ((0, 4), Key::Right, control, (0, 7)),
                ((0, 12), Key::Up, none, (0, 2)),
                ((0, 1), Key::Down, none, (0, 11)),
                ((0, 12), Key::Home, none, (0, 10)),
                ((0, 12), Key::End, none, (0, 17)),
                ((0, 12), Key::Up, control, (0, 0)),
                ((0, 12), Key::Down, control, (0, 17)),
                ((0, 12), Key::Up, alt, (0, 0)),
                ((1, 5), Key::Home, control, (0, 0)),
                ((0, 3), Key::End, control, (1, 7)),
                // A screenful, which is one line in a view with no window.
                ((0, 3), Key::Page_Down, none, (0, 13)),
                ((1, 3), Key::Page_Up, none, (0, 13)),
            ] {
                let spot = |at: (usize, usize)| Spot::new(at.0, at.1);
                let what = format!("{key:?} {held:?} on a {surface}");
                editor.select(Selection::cursor(spot(from)));
                assert!(editor.handle_key(key, held), "{what}");
                assert_eq!(editor.selection(), Selection::cursor(spot(to)), "{what}");
                editor.select(Selection::cursor(spot(from)));
                assert!(editor.handle_key(key, held | Held::SHIFT_MASK), "{what}");
                let selected = Selection {
                    anchor: spot(from),
                    focus: spot(to),
                };
                assert_eq!(editor.selection(), selected, "Shift+{what}");
            }
            // What each key leaves of "One two" from the start of "two".
            for (key, held, left) in [
                (Key::BackSpace, none, "Onetwo"),
                (Key::Delete, none, "One wo"),
                (Key::BackSpace, control, "two"),
                (Key::Delete, control, "One "),
                (Key::Return, none, "One \ntwo"),
                (Key::Return, Held::SHIFT_MASK, "One \u{2028}two"),
                (Key::Tab, none, "One \ttwo"),
            ] {
                words("One two");
                editor.select(Selection::cursor(Spot::new(0, 4)));
                assert!(editor.handle_key(key, held));
                let paragraphs = editor.document().story_paragraphs(Story::TextBox(id));
                let text: Vec<_> = paragraphs.iter().map(|p| p.text()).collect();
                assert_eq!(text.join("\n"), left, "{key:?} {held:?} on a {surface}");
            }
        });
    });
}

/// S076 (B-169 AC-28): a special character goes in the text with the
/// cursor or in the cell selected, and nowhere else.
#[test]
fn s076_a_special_character_goes_where_the_keyboard_is() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            editor.select_objects(Vec::new());
            let before = editor.document();
            editor.type_text("🌍");
            assert!(
                editor.document() == before,
                "nothing selected on a {surface}"
            );
            let id = shape(editor, NewShape::Ellipse, (10.0, 10.0, 90.0, 40.0));
            let before = editor.document();
            editor.type_text("🌍");
            assert!(editor.document() == before, "an object on a {surface}");
            editor.edit_text_box(id, 0, None);
            editor.type_text("🌍");
            let text = editor.document().story_paragraphs(Story::TextBox(id))[0].text();
            assert_eq!(text, "🌍", "on a {surface}");
        });
    });
}

/// S063 (B-169 AC-27): Ctrl and a drag add a piece of text to the
/// selection, and a format goes to all the pieces.
#[test]
fn s063_a_format_goes_to_all_the_pieces_selected() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            editor.insert_shape(NewShape::TextBox);
            let id = last(editor);
            editor.edit_text_box(id, 0, None);
            editor.select_all();
            editor.replace_selection("Typing", "One two three");
            let piece = |from, to| Selection {
                anchor: Spot::new(0, from),
                focus: Spot::new(0, to),
            };
            editor.select(piece(0, 3));
            editor.state.borrow_mut().others = vec![piece(8, 13)];
            editor.set_character_attrs(
                "Bold",
                &CharAttrs {
                    weight: Some(FontWeight::BOLD),
                    ..CharAttrs::default()
                },
            );
            let paragraphs = editor.document().story_paragraphs(Story::TextBox(id));
            let bold: Vec<_> = paragraphs[0]
                .runs()
                .filter(|run| run.attrs.weight == Some(FontWeight::BOLD))
                .map(|run| run.text().to_owned())
                .collect();
            assert_eq!(bold, ["One", "three"], "on a {surface}");
        });
    });
}

/// S063, PXV-43: a transformation that leaves the text longer goes to all
/// the pieces selected, which stay selected, there and back.
#[test]
fn s063_pxv_43_the_same_text_stays_selected_when_it_gets_longer() {
    use desk_model::CaseChange;
    crate::with_gtk(|| {
        with_words("one two three", |editor, surface, id| {
            let piece = |from, to| Selection {
                anchor: Spot::new(0, from),
                focus: Spot::new(0, to),
            };
            // The commands of the width look at every piece, not at the
            // first alone (T146).
            editor.select(piece(0, 3));
            editor.change_case(CaseChange::FullWidth);
            let wide = "ｏｎｅ".len();
            editor.select(piece(wide + 1, wide + 4));
            assert!(!editor.case_changes(CaseChange::HalfWidth));
            editor.state.borrow_mut().others = vec![piece(0, wide)];
            assert!(editor.case_changes(CaseChange::HalfWidth), "on a {surface}");
            editor.state.borrow_mut().others.clear();
            editor.undo();
            editor.select(piece(8, 13));
            editor.state.borrow_mut().others = vec![piece(0, 3)];
            for (case, text) in [
                (CaseChange::FullWidth, "ｏｎｅ two ｔｈｒｅｅ"),
                (CaseChange::HalfWidth, "one two three"),
                (CaseChange::Upper, "ONE two THREE"),
            ] {
                editor.change_case(case);
                let paragraphs = editor.document().story_paragraphs(Story::TextBox(id));
                assert_eq!(paragraphs[0].text(), text, "on a {surface}");
            }
            editor.undo();
            editor.undo();
            assert_eq!(editor.selection(), piece(14, 29), "on a {surface}");
        });
    });
}

/// T147 (B-169 AC-29): the fields go in the text of a box, and each shows
/// what it says of its surface.
#[test]
fn t147_the_fields_show_in_the_text_of_a_box() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            editor.set_file_name("Plan.ods");
            // On the first of two pages, sheets or slides.
            if editor.is_spreadsheet() {
                editor.keeping_selection("Add Sheet", |edit| {
                    edit.add_sheet(None, "Second", "Table").map(|_| ())
                });
            } else {
                editor.add_layout_page();
            }
            editor.go_to_page(0);
            editor.insert_shape(NewShape::TextBox);
            let id = last(editor);
            editor.edit_text_box(id, 0, None);
            editor.select_all();
            for kind in [
                FieldKind::PageNumber,
                FieldKind::PageCount,
                FieldKind::FileName,
                FieldKind::Date,
            ] {
                editor.insert_field(editor.new_field(kind));
                editor.replace_selection("Typing", "/");
            }
            // The screen reader reads them so while the text is edited.
            let values = editor.state.borrow().layout.field_values.clone();
            assert_eq!(values[0].pages, 2, "on a {surface}");
            editor.leave_story(None);
            let state = editor.state.borrow();
            let (_, placed) = find(&state.layout, id).unwrap();
            let runs = placed.lines.iter().flat_map(|line| &line.line.runs);
            let shown: String = runs.map(|run| &run.text[..]).collect();
            assert!(shown.starts_with("1/2/Plan.ods/"), "{shown} on a {surface}");
        });
    });
}

/// B-169 AC-26: a new object takes the keyboard, so that what is typed next
/// goes in it and not in the field that had it, such as the presenter notes.
#[test]
fn b169_a_new_object_takes_the_keyboard() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            use gtk::prelude::*;
            let field = gtk::Entry::new();
            let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
            content.append(&field);
            content.append(editor.view.widget());
            let window = gtk::Window::builder().child(&content).build();
            window.present();
            field.grab_focus();
            editor.insert_shape(NewShape::TextBox);
            let focus = GtkWindowExt::focus(&window);
            assert!(
                focus.is_some_and(|w| w == *editor.view.area().upcast_ref::<gtk::Widget>()),
                "on a {surface}"
            );
            content.remove(editor.view.widget());
            window.destroy();
        });
    });
}

/// B-169 AC-5: a guess of the spelling takes the place of the word in the
/// text of an object, and not in the body.
#[test]
fn b169_a_word_of_a_text_box_is_corrected_in_its_place() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let (text, _) = grouped(editor);
            editor.edit_text_box(text, 0, None);
            editor.select_all();
            editor.replace_selection("Typing", "Brown rcie");
            let words = |from, to| Selection {
                anchor: Spot::new(0, from),
                focus: Spot::new(0, to),
            };
            editor.select(words(6, 10));
            editor.correct("rice");
            let story = Story::TextBox(text);
            assert_eq!(editor.story(), Some(story), "on a {surface}");
            let paragraphs = editor.document().story_paragraphs(story);
            assert_eq!(paragraphs[0].text(), "Brown rice", "on a {surface}");
        });
    });
}

/// T154, S202 (B-169 AC-13): the text of a link, and where its popover
/// opens.
#[test]
fn t154_s202_the_text_of_a_link_changes_on_every_surface() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let (text, _) = grouped(editor);
            editor.edit_text_box(text, 0, None);
            editor.select_all();
            editor.replace_selection("Typing", "See the notes here");
            let words = |from, to| Selection {
                anchor: Spot::new(0, from),
                focus: Spot::new(0, to),
            };
            let whole = || {
                let document = editor.document();
                document.story_paragraphs(Story::TextBox(text))[0].text()
            };
            editor.select(words(8, 13));
            assert!(!editor.has_link());
            editor.insert_link();
            editor.set_link("https://a.org");
            let place = editor.selection_in_area().unwrap();
            assert!(place.width() > 1 && place.height() > 1, "on a {surface}");
            // The cursor on the link is enough.
            editor.select(words(10, 10));
            assert_eq!(editor.link_text().as_deref(), Some("notes"));
            for changed in ["summary", "s", "long\nsummary"] {
                editor.set_link_text(changed);
                let changed = changed.replace('\n', " ");
                assert_eq!(whole(), format!("See the {changed} here"), "on a {surface}");
                assert_eq!(editor.selected_text(), changed);
                assert_eq!(editor.format().link.as_deref(), Some("https://a.org"));
                let document = editor.document();
                let paragraphs = document.story_paragraphs(Story::TextBox(text));
                let mut runs = paragraphs[0].runs();
                let look = runs.find(|run| run.attrs.link.is_some()).unwrap().style;
                let look = document.styles().get(look.unwrap()).unwrap().name();
                assert_eq!(look, "Link", "{changed} on a {surface}");
            }
            editor.undo();
            assert_eq!(whole(), "See the s here");
            // A link keeps some text.
            editor.set_link_text("");
            assert_eq!(whole(), "See the s here");
            editor.set_link("");
            assert!(!editor.has_link() && editor.link_text().is_none());
            assert_eq!(whole(), "See the s here");
        });
    });
}

/// T154, S202, NS-1734 (B-316): a round arrow inside the lower right corner
/// of an object with a link opens the popover of the link.
#[test]
fn b316_the_badge_of_a_link_opens_its_popover() {
    use gtk::prelude::{ActionMapExtManual, WidgetExt};
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let opened = std::rc::Rc::new(std::cell::Cell::new(0));
            let actions = gtk::gio::SimpleActionGroup::new();
            let count = opened.clone();
            actions.add_action_entries([gtk::gio::ActionEntry::builder("edit-link")
                .activate(move |_, _, _| count.set(count.get() + 1))
                .build()]);
            editor
                .view
                .area()
                .insert_action_group("win", Some(&actions));
            let plain = shape(editor, NewShape::Star, (60.0, 60.0, 90.0, 90.0));
            let id = shape(editor, NewShape::Rectangle, (200.0, 60.0, 160.0, 80.0));
            let corner = spot(editor, id, 1.0, 1.0);
            let badge = (corner.0 - 14.0, corner.1 - 14.0);
            assert!(!editor.press_link_badge(badge.0, badge.1), "{surface}");
            editor.set_link("https://a.org");
            editor.select_objects(vec![plain]);
            assert_eq!(
                editor.object_pointer(badge.0, badge.1, false),
                Some("pointer")
            );
            // Only on the circle: the corner beside it is the object's.
            for (dx, dy) in [(12.0, 0.0), (0.0, -12.0), (9.0, 9.0)] {
                let at = (badge.0 + dx, badge.1 + dy);
                assert!(!editor.press_link_badge(at.0, at.1), "{surface}");
            }
            assert_eq!((opened.get(), editor.selected_objects()), (0, vec![plain]));
            assert!(editor.press_link_badge(badge.0 + 6.0, badge.1), "{surface}");
            assert_eq!((opened.get(), editor.selected_objects()), (1, vec![id]));
            assert!(editor.has_link(), "{surface}");
            // Also while a text is typed in, whose object it leaves.
            let boxed = shape(editor, NewShape::TextBox, (60.0, 200.0, 160.0, 80.0));
            editor.edit_text_box(boxed, 0, None);
            editor.replace_selection("Typing", "Words");
            assert!(editor.press_link_badge(badge.0, badge.1), "{surface}");
            assert!(editor.story().is_none(), "{surface}");
            assert_eq!((opened.get(), editor.selected_objects()), (2, vec![id]));
            // It turns with its object, here to the lower left corner.
            editor.set_object("Rotate", |object| object.rotation = 18_000);
            assert!(!editor.press_link_badge(badge.0, badge.1), "{surface}");
            let upper = spot(editor, id, 0.0, 0.0);
            assert!(editor.press_link_badge(upper.0 + 14.0, upper.1 + 14.0));
            editor.set_object("Rotate", |object| object.rotation = 0);
            // Inside a group it is there, and selects its object alone.
            editor.select_objects(vec![plain, id]);
            editor.group_objects();
            assert!(editor.press_link_badge(badge.0, badge.1), "{surface}");
            assert_eq!(editor.selected_objects(), [id], "{surface}");
            editor.set_link("");
            assert!(!editor.press_link_badge(badge.0, badge.1), "{surface}");
        });
    });
}

/// Selects the cells of a table between two.
pub(crate) fn select_cells(editor: &TextEditor, id: NodeId, from: (u32, u32), to: (u32, u32)) {
    editor.select_cell(id, from);
    if let Some(cells) = editor.state.borrow_mut().cells.as_mut() {
        cells.focus = to;
    }
}

/// A table on each surface, at the top left of a wide one, with its cells
/// filled by their row and column.
fn with_filled_table(test: impl Fn(&TextEditor, &str, NodeId)) {
    on_every_surface(|editor, surface| {
        editor.insert_table_of(None, Some(desk_model::table::TableKind::Headers));
        let id = last(editor);
        editor.select_cell(id, (0, 0));
        editor.change_table("Test", |table, _| {
            for (row, col) in [(0, 1), (1, 0), (1, 1), (2, 1), (2, 2)] {
                let text = format!("{row}{col}");
                table.type_text(row, col, &text, &desk_model::table::Locale::en_us());
            }
        });
        test(editor, surface, id);
    });
}

/// T053: cells dragged out of a table make a new one with what they hold, and
/// leave the others.
#[test]
fn t053_cells_dragged_out_make_a_table() {
    use desk_model::table::Area;
    crate::with_gtk(|| {
        with_filled_table(|editor, surface, id| {
            let text = |id, row, col| {
                let table = editor.table_of(id).unwrap();
                table.source_text(row, col, &desk_model::table::Locale::en_us())
            };
            let page = editor.view.current_page().unwrap();
            let count = editor.document().objects().iter().count();
            // Under the last object, where nothing is.
            let clear = {
                let document = editor.document();
                let bottoms = document.objects().iter().map(|o| {
                    let frame = &o.frame;
                    (frame.y + frame.height).to_pt()
                });
                bottoms.fold(0.0, f64::max) + 60.0
            };
            for copying in [true, false] {
                editor.start_cell_drag(id, Area::between((1, 1), (2, 2)), (1, 1));
                assert!(editor.drag_cells(20.0, 20.0, copying));
                let (x, y) = editor.view.to_area(page, 200.0, clear).unwrap();
                changes(editor, surface, || {
                    assert!(editor.end_cell_drag(x, y, copying));
                });
                let new = last(editor);
                assert_eq!(editor.document().objects().iter().count(), count + 1);
                let table = editor.table_of(new).unwrap();
                assert_eq!((table.rows(), table.cols()), (2, 2), "on a {surface}");
                assert_eq!(
                    (text(new, 0, 0), text(new, 1, 1)),
                    ("11".into(), "22".into())
                );
                let left = if copying { "11" } else { "" };
                assert_eq!(
                    (text(id, 1, 1).as_str(), text(id, 1, 0).as_str()),
                    (left, "10")
                );
                editor.undo();
            }
        });
    });
}

/// T053: cells dropped on a turned table land in the cell under the pointer.
#[test]
fn t053_cells_drop_on_the_cell_under_the_pointer_of_a_turned_table() {
    use desk_model::table::Area;
    crate::with_gtk(|| {
        with_filled_table(|editor, surface, id| {
            editor.select_objects(vec![id]);
            editor.set_object("Rotate", |object| object.rotation = 9_000);
            let page = editor.view.current_page().unwrap();
            let (x, y) = {
                let state = editor.state.borrow();
                let (_, placed) = find(&state.layout, id).unwrap();
                let table = placed.table.as_ref().unwrap();
                let (x, y, w, h) = table.cell_rect(3, 1).unwrap();
                placed.to_page(x + w / 2.0, y + h / 2.0)
            };
            let (x, y) = editor.view.to_area(page, x.into(), y.into()).unwrap();
            editor.start_cell_drag(id, Area::cell(1, 1), (1, 1));
            assert!(editor.drag_cells(20.0, 20.0, true));
            assert!(editor.end_cell_drag(x, y, true));
            let table = editor.table_of(id).unwrap();
            let en = desk_model::table::Locale::en_us();
            assert_eq!(table.source_text(3, 1, &en), "11", "on a {surface}");
        });
    });
}

/// T072 (NTAB-15): what is beside a table moves as it grows, unless the
/// preference is off or it is locked.
#[test]
fn t072_a_table_that_grows_pushes_what_is_beside_it() {
    crate::with_gtk(|| {
        with_filled_table(|editor, surface, id| {
            let frame = |id| editor.document().objects().get(id).unwrap().frame;
            let table = frame(id);
            let (right, below) = (
                (table.x + table.width).to_pt() + 10.0,
                (table.y + table.height).to_pt() + 10.0,
            );
            let (left, top) = (table.x.to_pt(), table.y.to_pt());
            let beside = shape(editor, NewShape::Rectangle, (right, top, 30.0, 30.0));
            let under = shape(editor, NewShape::Rectangle, (left, below, 30.0, 30.0));
            for on in [true, false] {
                let grow = || {
                    editor.select_cell(id, (1, 1));
                    editor.add_rows(true);
                    editor.add_cols(true);
                    let grown = frame(id);
                    // It moves what it would cover, 10 points away.
                    let by = |now: Length, was: Length| {
                        let covers = on && (now - was).to_pt() > 10.0;
                        if covers { now - was } else { Length::ZERO }
                    };
                    let (dx, dy) = (by(grown.width, table.width), by(grown.height, table.height));
                    assert!(grown.width > table.width);
                    // Its rows share the height that it had on a slide.
                    assert!(
                        grown.height > table.height || surface == "slide",
                        "{surface}"
                    );
                    let near = |a: Length, b: f64| (a.to_pt() - b).abs() < 0.01;
                    let (moved, kept) = (frame(beside), frame(under));
                    assert!(
                        near(moved.x, right + dx.to_pt()) && near(moved.y, top),
                        "{surface}"
                    );
                    assert!(
                        near(kept.y, below + dy.to_pt()) && near(kept.x, left),
                        "{surface}"
                    );
                    editor.undo();
                    editor.undo();
                };
                crate::preferences::with_changed(|p| p.move_objects_aside = on, grow);
            }
        });
    });
}

/// T070 and S128: a table shows its name, runs from the right to the left and
/// takes no change while it is locked.
#[test]
fn t070_s128_a_table_is_named_reversed_and_locked() {
    crate::with_gtk(|| {
        with_filled_table(|editor, surface, id| {
            let table = || editor.table_of(id).unwrap();
            editor.select_objects(vec![id]);
            changes(editor, surface, || editor.show_table_title(true));
            assert!(table().options.show_name);
            editor.select_objects(vec![id]);
            changes(editor, surface, || editor.rename_table("Rent"));
            assert_eq!(table().name, "Rent");
            editor.select_cell(id, (1, 1));
            changes(editor, surface, || editor.reverse_table());
            assert!(table().options.right_to_left);
            editor.select_objects(vec![id]);
            editor.lock_objects(true);
            let locked = table();
            editor.select_cell(id, (1, 1));
            assert!(editor.selected_cells().is_none());
            editor.add_rows(true);
            editor.clear_cells(false);
            editor.delete_rows();
            editor.show_table_title(false);
            assert!(table() == locked, "on a {surface}");
            editor.select_objects(vec![id]);
            editor.lock_objects(false);
            editor.select_cell(id, (1, 1));
            editor.add_rows(true);
            assert_eq!(table().rows(), locked.rows() + 1);
        });
    });
}

#[test]
fn t140_t133_the_keys_of_the_text_change_the_selected_cells() {
    use desk_model::table::HAlign;
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            editor.insert_table();
            let id = last(editor);
            let style = |row, col| editor.table_of(id).unwrap().cell(row, col).style.clone();
            let on = |mark| editor.has_mark(mark, &editor.format());
            let alignment = || editor.alignment(&editor.format());
            editor.change_table("Typing", |table, _| {
                table.type_text(1, 1, "notes", &desk_model::table::Locale::en_us());
            });
            select_cells(editor, id, (1, 1), (1, 1));
            for mark in LetterMark::ALL {
                assert!(!on(mark), "{mark:?} on a {surface}");
                let name = format!("{mark:?} on a {surface}");
                changes(editor, &name, || editor.set_mark(mark, true));
                assert!(on(mark), "{name}");
            }
            let text = style(1, 1).text.letters().clone();
            assert_eq!(text.weight, Some(FontWeight::BOLD));
            assert_eq!(text.italic, Some(true));
            let line = Some(desk_model::LineStyle::Single);
            assert_eq!((text.underline, text.strikethrough), (line, line));
            assert_eq!(style(1, 2).text, Default::default(), "a cell not selected");
            // On when all have it, and one step gives it to all.
            select_cells(editor, id, (1, 1), (2, 2));
            assert!(!on(LetterMark::Bold), "on a {surface}");
            assert_eq!(editor.shared_by_cells(|s| s.text.clone()), None);
            editor.set_mark(LetterMark::Bold, true);
            let weight = |row, col| style(row, col).text.letters().weight;
            assert!(on(LetterMark::Bold) && weight(2, 2) == Some(FontWeight::BOLD));
            editor.undo();
            assert_eq!((weight(1, 1), weight(2, 2)), (Some(FontWeight::BOLD), None));
            // The table selected with no cell of it is all its cells.
            editor.select_objects(vec![id]);
            assert!(editor.selected_cells().is_none() && !on(LetterMark::Bold));
            editor.set_mark(LetterMark::Bold, true);
            assert!(on(LetterMark::Bold), "on a {surface}");
            assert_eq!(weight(3, 2), Some(FontWeight::BOLD), "on a {surface}");
            editor.undo();
            editor.select_objects(vec![id]);
            editor.align("center");
            assert_eq!(alignment(), "center", "on a {surface}");
            assert_eq!(style(3, 2).h_align, HAlign::Center, "on a {surface}");
            editor.undo();
            select_cells(editor, id, (1, 1), (2, 2));

            // NS-0184, NS-0185: the five alignments of a cell.
            assert_eq!(alignment(), "auto", "on a {surface}");
            for (target, align) in [
                ("left", HAlign::Left),
                ("center", HAlign::Center),
                ("right", HAlign::Right),
                ("justify", HAlign::Justify),
                ("auto", HAlign::Auto),
            ] {
                editor.align(target);
                assert_eq!(style(1, 1).h_align, align, "on a {surface}");
                assert_eq!(style(2, 2).h_align, align, "on a {surface}");
                assert_eq!(alignment(), target);
            }
            select_cells(editor, id, (2, 2), (2, 2));
            editor.align("right");
            select_cells(editor, id, (1, 1), (2, 2));
            assert_eq!(alignment(), "", "on a {surface}");
            // A cell hidden under merged ones does not count.
            editor.merge_cells();
            assert_eq!(alignment(), "auto", "on a {surface}");
        });
    });
}

#[test]
fn b311_bold_changes_each_part_from_the_weight_it_has() {
    crate::with_gtk(|| {
        with_words("one two", |editor, surface, _| {
            let weight = |weight| CharAttrs {
                weight: Some(weight),
                ..CharAttrs::default()
            };
            pick(editor, (0, 0), (0, 3));
            editor.set_character_attrs("Weight", &weight(FontWeight::BLACK));
            pick(editor, (0, 0), (0, 7));
            assert!(!editor.has_mark(LetterMark::Bold, &editor.format()));
            editor.set_mark(LetterMark::Bold, true);
            assert!(editor.has_mark(LetterMark::Bold, &editor.format()));
            pick(editor, (0, 0), (0, 3));
            assert_eq!(
                editor.format().character.weight,
                FontWeight::BLACK,
                "on a {surface}"
            );
            pick(editor, (0, 4), (0, 7));
            assert_eq!(editor.format().character.weight, FontWeight::BOLD);
            // The alignment that only cells have changes no text.
            let before = editor.format().paragraph.alignment;
            editor.align("auto");
            assert_eq!(editor.format().paragraph.alignment, before);
        });
    });
}

/// T107: the address of a formula is the link of its cell.
#[test]
fn t107_a_formula_makes_a_link_on_every_surface() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            editor.insert_table();
            let id = last(editor);
            editor.change_table("Typing", |table, _| {
                let locale = desk_model::table::Locale::en_us();
                let formula = "=HYPERLINK(\"https://a.org\",\"The site\")";
                table.type_text(1, 1, formula, &locale);
                table.type_text(2, 1, "=SEQUENCE(1,2)", &locale);
            });
            let state = editor.state.borrow();
            let (page, placed) = super::objects::find(&state.layout, id).unwrap();
            let layout = placed.table.as_ref().unwrap();
            let cell = |at| layout.cells.iter().find(|c| (c.row, c.col) == at).unwrap();
            // The cell beside an array shows what the array fills it with.
            assert_eq!(cell((2, 2)).lines.len(), 1, "on a {surface}");
            let line = &cell((1, 1)).lines[0];
            let x = placed.x + line.origin.0 + line.line.x + 2.0;
            let y = placed.y + (line.top() + line.bottom()) / 2.0;
            drop(state);
            let (x, y) = editor.view.to_area(page, x.into(), y.into()).unwrap();
            let link = editor.active_cell_link(x, y);
            assert_eq!(link.as_deref(), Some("https://a.org"), "on a {surface}");
        });
    });
}

/// T108 (T108-references AC-5, AC-13, AC-14): a formula reads another table,
/// shows what changes there, and follows the names of both.
#[test]
fn t108_a_formula_reads_another_table_on_every_surface() {
    use gtk::prelude::GtkWindowExt;
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            // The field of a formula opens only in a window.
            let window = gtk::Window::builder().child(editor.view.widget()).build();
            window.present();
            editor.insert_table();
            let prices = last(editor);
            editor.insert_table();
            let total = last(editor);
            let named = |id| editor.table_of(id).unwrap().name.clone();
            assert_ne!(named(prices), named(total), "on a {surface}");
            let write = |id, cells: &[(u32, u32, &str)]| {
                select_cells(editor, id, (1, 1), (1, 1));
                editor.change_table("Typing", |table, _| {
                    let locale = desk_model::table::Locale::en_us();
                    for (row, col, text) in cells {
                        table.type_text(*row, *col, text, &locale);
                    }
                });
            };
            write(prices, &[(0, 2, "Price"), (1, 2, "4"), (2, 2, "5")]);
            select_cells(editor, total, (1, 1), (1, 1));
            editor.edit_cell(Some("="));
            let kept = format!("=SUM({}::C)", named(prices));
            // Only the other table has the header.
            assert!(editor.type_in_formula("sum(price)"), "on a {surface}");
            editor.close_cell_editor(true);
            let formula = || {
                let table = editor.table_of(total).unwrap();
                assert_eq!(table.source_text(1, 1, &editor.locale()), kept);
                select_cells(editor, total, (1, 1), (1, 1));
                editor.cell_source().unwrap()
            };
            let shown = || {
                let state = editor.state.borrow();
                let (_, placed) = super::objects::find(&state.layout, total).unwrap();
                let layout = placed.table.as_ref().unwrap();
                let at = |c: &&std::sync::Arc<desk_layout::CellLayout>| (c.row, c.col) == (1, 1);
                let drawn = layout.cells.iter().find(at).unwrap().lines[0]
                    .line
                    .range
                    .len();
                drop(state);
                let table = editor.table_of(total).unwrap();
                let values = editor.table_values(&table);
                (table.shown(&values, 1, 1, &editor.locale()).text, drawn)
            };
            assert_eq!(formula(), "=SUM(Price)", "on a {surface}");
            assert_eq!(shown(), ("9".to_owned(), 1), "on a {surface}");
            write(prices, &[(1, 2, "4000"), (0, 2, "Cost")]);
            assert_eq!(shown(), ("4005".to_owned(), 4), "on a {surface}");
            assert_eq!(formula(), "=SUM(Cost)", "on a {surface}");
            editor.undo();
            assert_eq!(formula(), "=SUM(Price)", "on a {surface}");
            assert_eq!(shown(), ("9".to_owned(), 1), "on a {surface}");
            window.destroy();
        });
    });
}

/// T093 (B-169 AC-15 to AC-17): the links of the cells of a table.
#[test]
fn t093_cells_link_on_every_surface() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            editor.insert_table();
            let id = last(editor);
            let table = || editor.table_of(id).unwrap();
            let link = |cell: (u32, u32)| {
                let table = table();
                table.cell(cell.0, cell.1).linked().map(|l| l.to_string())
            };
            let select = |from, to| select_cells(editor, id, from, to);
            let on = || {
                let mut state = crate::commands::State::default();
                editor.selected_object_state(&mut state);
                editor.selected_cell_state(&mut state);
                state.link = editor.has_link();
                crate::commands::When::Link.holds(&state)
            };
            editor.change_table("Typing", |table, _| {
                let locale = desk_model::table::Locale::en_us();
                for (cell, text) in [((1, 1), "notes"), ((1, 2), "a.org"), ((2, 1), "12")] {
                    table.type_text(cell.0, cell.1, text, &locale);
                }
            });
            // Whole cells do not link, but for one whose text all links, as
            // in an older document (B-317-text-of-cells AC-16).
            select((1, 1), (2, 2));
            assert!(!on(), "on a {surface}");
            editor.insert_link();
            assert!(!editor.has_link());
            editor.change_table("Link", |table, _| {
                for (cell, to) in [((1, 1), "https://a.org"), ((1, 2), "https://a.org")] {
                    table.cell_mut(cell.0, cell.1).link = Some(to.into());
                }
            });
            assert!(on() && editor.has_link());
            editor.set_link("b.org");
            assert_eq!(link((1, 1)).as_deref(), Some("https://b.org"));
            assert_eq!(link((1, 2)).as_deref(), Some("https://b.org"));
            editor.undo();
            assert_eq!(link((1, 2)).as_deref(), Some("https://a.org"));
            // The popover opens at the cell, and changes its text.
            assert_eq!(editor.link_text(), None, "of several cells");
            let place = editor.selection_in_area().unwrap();
            assert!(place.width() > 10 && place.height() > 5, "on a {surface}");
            select((1, 2), (1, 2));
            assert_eq!(editor.link_text().as_deref(), Some("a.org"));
            editor.set_link_text("The site");
            assert_eq!(editor.link_text().as_deref(), Some("The site"));
            assert_eq!(link((1, 2)).as_deref(), Some("https://a.org"));
            // A click on the text follows it, and one beside it does not.
            let (page, at, beside) = {
                let state = editor.state.borrow();
                let (page, placed) = super::objects::find(&state.layout, id).unwrap();
                let layout = placed.table.as_ref().unwrap();
                let cell = layout.cells.iter().find(|c| (c.row, c.col) == (1, 2));
                let cell = cell.unwrap();
                let line = &cell.lines[0];
                let y = placed.y + (line.top() + line.bottom()) / 2.0;
                let left = placed.x + line.origin.0 + line.line.x;
                (page, (left + 2.0, y), (left + line.line.width + 4.0, y))
            };
            let under = |(x, y): (f32, f32)| {
                let (x, y) = editor.view.to_area(page, x.into(), y.into()).unwrap();
                editor.active_cell_link(x, y).map(|l| l.to_string())
            };
            assert_eq!(
                under(at).as_deref(),
                Some("https://a.org"),
                "on a {surface}"
            );
            assert_eq!(under(beside), None);
            // Remove Link, and typing over a link, take it away.
            editor.set_link("");
            assert!(!editor.has_link() && !on());
            assert_eq!(table().source_text(1, 2, &editor.locale()), "The site");
        });
    });
}

/// T132, S087. A text box is as tall as its text on a sheet and on a
/// slide, and keeps its height on a page (D-178).
#[test]
fn t132_s087_a_text_box_is_as_tall_as_its_text() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let grows = surface != "page";
            editor.insert_shape(NewShape::TextBox);
            let id = last(editor);
            let held = || editor.document().objects().get(id).unwrap().frame;
            let shown = || {
                let state = editor.state.borrow();
                let (_, placed) = find(&state.layout, id).unwrap();
                (placed.depth_of_text(), placed.height)
            };
            let fits = |what: &str| {
                let (text, height) = shown();
                match text {
                    Some(text) => assert!((text - height).abs() < 0.1, "{what} on a {surface}"),
                    None => assert!(!grows, "{what} on a {surface}"),
                }
            };
            fits("new");
            editor.replace_selection("Typing", "Narrow");
            let one = held();
            editor.split();
            editor.replace_selection("Typing", "Two");
            fits("two paragraphs");
            let two = held();
            assert_eq!(two.height > one.height, grows, "{surface}");
            assert_eq!((two.x, two.width), (one.x, one.width));
            // On a slide it grows up and down (D-208).
            assert_eq!(two.y < one.y, surface == "slide", "{surface}");
            // The height is part of what changed the text.
            editor.undo();
            editor.undo();
            assert_eq!(held(), one, "undo on a {surface}");
            editor.redo();
            editor.redo();
            assert_eq!(held(), two, "redo on a {surface}");
            editor.leave_story(None);
            assert_eq!(held(), two);

            // A narrower box has more lines, and a bigger font taller ones.
            editor.select_objects(vec![id]);
            changes(editor, "width", || {
                editor.set_object("Resize", |o| o.frame.width = Length::from_points(30));
            });
            fits("narrow");
            assert_eq!(held().height > two.height, grows, "{surface}");
            let narrow = held();
            changes(editor, "size", || {
                let attrs = CharAttrs {
                    font_size: Some(Length::from_points(60)),
                    ..CharAttrs::default()
                };
                editor.set_character_attrs("Size", &attrs);
            });
            fits("big");
            assert_eq!(held().height > narrow.height, grows, "{surface}");

            // It has a handle on each side, and its height is not typed.
            let state = editor.state.borrow();
            let (_, placed) = find(&state.layout, id).unwrap();
            let count = super::handles::handles(&placed).len();
            drop(state);
            assert_eq!(count, if grows { 2 } else { 8 }, "{surface}");
            assert_eq!(editor.object_info().unwrap().grows, grows, "{surface}");

            // With columns it keeps the height that it is given.
            editor.set_object("Columns", |o| {
                if let ObjectKind::TextBox(text) = &mut o.kind {
                    text.columns = desk_model::Columns::equal(2, 0);
                }
                o.frame.height = Length::from_points(333);
            });
            assert_eq!(held().height, Length::from_points(333), "{surface}");

            // Nor does a file open with other heights than it has, until
            // the text of the box takes another.
            let mut saved = desk_model::Editor::new(editor.document());
            saved
                .edit("Taller", |edit| {
                    let mut object = edit.document().objects().get(id).unwrap().clone();
                    if let ObjectKind::TextBox(text) = &mut object.kind {
                        text.columns = desk_model::Columns::ONE;
                    }
                    edit.replace_object(object)
                })
                .unwrap();
            let opened = TextEditor::new(&DocumentView::new(), saved.into_document());
            let height = || opened.document().objects().get(id).unwrap().frame.height;
            opened.select_objects(vec![id]);
            opened.set_object("Move", |o| o.frame.x = Length::from_pt(77.7));
            assert_eq!(height(), Length::from_points(333), "{surface}");
            opened.edit_text_box(id, 0, None);
            opened.select_all();
            opened.replace_selection("Typing", "Short");
            assert_eq!(height() < Length::from_points(333), grows, "{surface}");
        });
    });
}

/// T132. A new box of a sheet and of a slide is as wide as its text, up to
/// the width that Numbers and Keynote 16.0 give it, until its width is set
/// (D-208).
#[test]
fn t132_a_new_text_box_is_as_wide_as_its_text() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            editor.insert_shape(NewShape::TextBox);
            let id = last(editor);
            let held = || {
                let frame = editor.document().objects().get(id).unwrap().frame;
                [frame.x, frame.width, frame.y, frame.height].map(Length::to_pt)
            };
            let lines = || {
                find(&editor.state.borrow().layout, id)
                    .unwrap()
                    .1
                    .lines
                    .len()
            };
            let near = |a: f64, b: f64| (a - b).abs() < 0.1;
            let new = held();
            editor.replace_selection("Typing", "Some words side by side");
            let wide = held();
            assert!(near(wide[0], new[0]), "the left stays on a {surface}");
            if surface == "page" {
                assert_eq!(wide, new, "a page");
                return;
            }
            assert!(wide[1] > new[1] * 2.0, "{new:?} {wide:?} on a {surface}");
            assert_eq!(lines(), 1, "on a {surface}");

            // An indent widens it too (AC-6 of B-125-text-panes).
            editor.indent(false);
            assert!(near(held()[1], wide[1] + 36.0), "on a {surface}");
            assert_eq!(lines(), 1, "on a {surface}");
            editor.undo();
            editor.edit_text_box(id, 0, None);
            editor.select_all();

            // Past the widest, its lines break and it gets taller.
            let slide = editor.document().page_setup().width.to_pt();
            let widest = if surface == "slide" { slide } else { 500.0 };
            editor.replace_selection("Typing", &" and more".repeat(80));
            let full = held();
            assert!(full[1] <= widest && full[1] > widest * 0.8, "{full:?}");
            assert!(lines() > 1 && full[3] > wide[3] * 1.9, "{full:?}");
            assert!(near(full[0], new[0]), "{full:?} on a {surface}");
            let middle = |f: [f64; 4]| f[2] + f[3] / 2.0;
            assert_eq!(near(full[2], wide[2]), surface == "sheet", "{surface}");
            assert_eq!(near(middle(full), middle(wide)), surface == "slide");
            editor.undo();
            assert_eq!(held(), wide, "undo on a {surface}");

            // The side of the alignment stays.
            editor.edit_text_box(id, 0, None);
            for (alignment, part) in [
                (desk_model::Alignment::Center, 0.5),
                (desk_model::Alignment::Right, 1.0),
            ] {
                editor.select_all();
                editor.set_paragraph_attrs(
                    "Align",
                    &desk_model::ParaAttrs {
                        alignment: Some(alignment),
                        ..desk_model::ParaAttrs::default()
                    },
                );
                let stays = |f: [f64; 4]| f[0] + f[1] * part;
                let before = held();
                editor.replace_selection("Typing", if part < 1.0 { "Few" } else { "Many words" });
                assert!(near(stays(before), stays(held())), "{part} on a {surface}");
                assert!(!near(before[1], held()[1]), "{part} on a {surface}");
            }

            // A width that is set stays.
            editor.leave_story(None);
            editor.select_objects(vec![id]);
            editor.set_object("Width", |o| o.frame.width = Length::from_points(300));
            assert_eq!(held()[1], 300.0, "on a {surface}");
            editor.edit_text_box(id, 0, None);
            editor.select_all();
            editor.replace_selection("Typing", "I");
            assert_eq!(held()[1], 300.0, "on a {surface}");
        });
    });
}

/// T132. A turned box that grows keeps its top left corner, or its middle on
/// a slide, and one in a group grows too.
#[test]
fn t132_a_turned_box_and_one_in_a_group_grow_with_their_text() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            if surface == "page" {
                return;
            }
            let id = shape(editor, NewShape::TextBox, (200.0, 200.0, 120.0, 50.0));
            editor.set_object("Rotate", |o| o.rotation = 3000);
            let corner = || {
                let state = editor.state.borrow();
                let (_, placed) = find(&state.layout, id).unwrap();
                let v = if surface == "slide" {
                    placed.height / 2.0
                } else {
                    0.0
                };
                (placed.to_page(0.0, v), placed.height)
            };
            let write = |id: NodeId, text: &str| {
                editor.edit_text_box(id, 0, None);
                editor.select_all();
                editor.replace_selection("Typing", text);
                editor.leave_story(None);
            };
            let (before, height) = corner();
            write(id, "One\u{2028}Two\u{2028}Three");
            let (after, taller) = corner();
            assert!(taller > height * 2.0, "{surface}");
            assert!((before.0 - after.0).abs() < 0.1, "{surface}");
            assert!((before.1 - after.1).abs() < 0.1, "{surface}");

            let (text, _) = grouped(editor);
            let height = |id: NodeId| editor.document().objects().shown(id).unwrap().frame.height;
            let one = height(text);
            write(
                text,
                "One\u{2028}Two\u{2028}Three\u{2028}Four\u{2028}Five\u{2028}Six",
            );
            assert!(height(text) > one, "{surface}");
        });
    });
}

/// W173, T154, S202 (B-315): the PDF has the links of the text of a box, of
/// a title, of a cell and of what is in a group, and those of the objects,
/// each over what it is on.
#[test]
fn b315_the_links_of_the_objects_go_in_the_pdf() {
    use desk_model::{
        Edit, FIELD_CHARACTER, Field, MarginField, MarginKind, MarginPages, MarginPlace, Note,
        ParaAttrs, Paragraph, Run,
    };
    use desk_render::LinkTarget;
    crate::with_gtk(|| {
        let to = |link: &str| CharAttrs {
            link: Some(Some(link.into())),
            ..CharAttrs::default()
        };
        on_every_surface(|editor, surface| {
            let write = |id: NodeId, text: &str, link: &str| {
                editor.edit_text_box(id, 0, None);
                editor.select_all();
                editor.replace_selection("Typing", text);
                editor.select(Selection {
                    anchor: Spot::new(0, 4),
                    focus: Spot::new(0, 12),
                });
                editor.set_character_attrs("Link", &to(link));
                editor.leave_story(None);
            };
            let text = shape(editor, NewShape::TextBox, (40.0, 40.0, 200.0, 60.0));
            write(text, "See the site", "https://box.example");
            let turned = shape(editor, NewShape::Rectangle, (300.0, 40.0, 200.0, 60.0));
            write(turned, "See the site", "https://shape.example");
            editor.select_objects(vec![turned]);
            editor.set_object("Link", |o| {
                o.link = Some("desk:page/1".into());
                o.rotation = 9_000;
            });
            editor.show_captions(true, true);
            let caption = Story::Caption {
                object: turned,
                title: true,
            };
            editor.keeping_selection("Link", |edit| {
                edit.edit_story(caption, |edit| {
                    let start = edit.document().start();
                    let end = edit.insert_text(start, "Title")?;
                    edit.set_link(start, end, Some("https://title.example".into()))
                })
            });
            let (inside, _) = grouped(editor);
            write(inside, "See the site", "https://group.example");
            editor.insert_table();
            let table = last(editor);
            editor.set_object("Move", |o| {
                o.frame.x = Length::from_points(40);
                o.frame.y = Length::from_points(420);
            });
            editor.select_cell(table, (1, 1));
            editor.change_table("Link", |table, _| {
                table.set_content(1, 1, desk_model::table::Content::Text("Rice".into()));
                table.cell_mut(1, 1).link = Some("https://cell.example".into());
            });

            let (sheets, _) = crate::export::sheets_and_outline(
                editor,
                desk_render::PrintOptions::default(),
                Some(&editor.tagging(true)),
            );
            let links = &sheets[0].1.links;
            let state = editor.state.borrow();
            let layout = TextEditor::main_layout(&state);
            let frame = |id| {
                let (_, placed) = find(layout, id).unwrap();
                placed.bounds()
            };
            let (x0, y0, x1, _) = frame(turned);
            let above = (x0 - 80.0, y0 - 60.0, x1 + 80.0, y0 + 80.0);
            for (link, (x0, y0, x1, y1)) in [
                ("https://box.example", frame(text)),
                ("https://shape.example", frame(turned)),
                ("https://title.example", above),
                ("https://group.example", frame(inside)),
                ("https://cell.example", frame(table)),
            ] {
                let target = LinkTarget::Uri(link.into());
                let over: Vec<_> = links.iter().filter(|l| l.target == target).collect();
                assert!(!over.is_empty(), "{link} on a {surface}: {links:?}");
                // One for each line that the link is on.
                for over in over {
                    let (x, y, w, h) = over.rect;
                    let inside =
                        x0 - 1.0 <= x && y0 - 1.0 <= y && x + w <= x1 + 1.0 && y + h <= y1 + 1.0;
                    assert!(w > 1.0 && h > 1.0 && inside, "{link} on a {surface}");
                    assert!(over.path.is_some(), "{link} on a {surface}");
                    // The text of the shape turned a quarter stands on its
                    // side.
                    let stands = link == "https://shape.example";
                    assert_eq!(h > w, stands, "{link} on a {surface}");
                }
            }
            // The object itself, under the link of its text.
            let object = LinkTarget::Destination("p:1".into());
            let at = |target: &LinkTarget| links.iter().position(|l| &l.target == target);
            let (x0, y0, x1, y1) = frame(turned);
            let over = &links[at(&object).unwrap()];
            assert!((over.rect.0 - x0).abs() < 0.1 && (over.rect.1 - y0).abs() < 0.1);
            assert!((over.rect.2 - (x1 - x0)).abs() < 0.1);
            assert!((over.rect.3 - (y1 - y0)).abs() < 0.1);
            assert!(at(&object) < at(&LinkTarget::Uri("https://shape.example".into())));
            assert!(
                sheets[0]
                    .1
                    .destinations
                    .iter()
                    .any(|(name, _)| name == "p:1")
            );
        });

        // Those of a header and of a note, beside those of the body.
        let mut document = Document::new_word_processing();
        document
            .transact("Links", |edit| {
                let linked = |edit: &mut Edit, name: &str| {
                    let style = edit.document().styles().default_paragraph();
                    let run = Run::with_attrs("Site", None, to(&format!("https://{name}.example")));
                    Paragraph::from_runs(edit.new_id(), style, ParaAttrs::default(), [run])
                };
                let start = edit.document().start();
                let at = edit.insert_text(start, "Body")?;
                edit.set_character_attrs(start, at, &to("https://body.example"))?;
                let id = edit.new_id();
                let mark = CharAttrs {
                    field: Some(Some(Field::NoteMark { note: id })),
                    ..CharAttrs::default()
                };
                let after = edit.insert_text(at, &FIELD_CHARACTER.to_string())?;
                edit.set_character_attrs(at, after, &mark)?;
                let note = Note {
                    id,
                    mark: None,
                    paragraphs: [linked(edit, "note")?].into(),
                };
                edit.set_note(id, Some(note))?;
                let place = MarginPlace {
                    kind: MarginKind::Header,
                    pages: MarginPages::Default,
                    field: MarginField::Left,
                };
                let header = linked(edit, "header")?;
                edit.set_header_footer(place, vec![header])
            })
            .unwrap();
        let editor = TextEditor::new(&DocumentView::new(), document);
        let options = desk_render::PrintOptions::default();
        let (sheets, _) = crate::export::sheets_and_outline(&editor, options, None);
        let mut links: Vec<_> = sheets[0].1.links.iter().map(|l| &l.target).collect();
        links.sort_by_key(|l| format!("{l:?}"));
        let expected = ["body", "header", "note"]
            .map(|name| LinkTarget::Uri(format!("https://{name}.example")));
        assert_eq!(links, expected.iter().collect::<Vec<_>>());
    });
}

/// Whether a color shows on the surface in sight, with no selection over it.
fn shows(editor: &TextEditor, color: Rgba) -> bool {
    use gtk::prelude::{TextureExt, TextureExtManual};
    let page = editor.view.current_page().unwrap_or(0);
    let pages = editor.view.drawn_pages();
    let png = editor
        .view
        .with_painter(|painter| painter.thumbnail_png(&pages[page], 1200))
        .unwrap()
        .unwrap();
    let picture = gtk::gdk::Texture::from_bytes(&gtk::glib::Bytes::from_owned(png)).unwrap();
    let (width, height) = (picture.width() as usize, picture.height() as usize);
    let mut pixels = vec![0; width * height * 4];
    picture.download(&mut pixels, width * 4);
    let close = |p: &&[u8]| {
        // Blue comes first in memory.
        p[2].abs_diff(color.r) < 40 && p[1].abs_diff(color.g) < 40 && p[0].abs_diff(color.b) < 40
    };
    pixels.chunks(4).filter(close).count() > 20
}

/// S067 and T133 (B-125-text-panes AC-7): the line of an outline shows
/// around the letters, which keep their fill or have none, and a shadow
/// shows beside them.
#[test]
fn s067_t133_the_outline_and_the_shadow_of_the_letters_show() {
    crate::with_gtk(|| {
        with_words("Outline", |editor, surface, _| {
            let (red, blue) = (Rgba::rgb(255, 0, 0), Rgba::rgb(0, 0, 255));
            let set = |outline, shadow| {
                editor.set_character_attrs(
                    "Outline",
                    &CharAttrs {
                        font_size: Some(Length::from_points(48)),
                        color: Some(blue),
                        outline: Some(outline),
                        shadow: Some(shadow),
                        ..CharAttrs::default()
                    },
                );
                (shows(editor, red), shows(editor, blue))
            };
            let line = desk_model::TextOutline {
                color: desk_model::LineColor::Custom(red),
                width: Some(Length::from_points(3)),
                ..desk_model::TextOutline::default()
            };
            let hollow = desk_model::TextOutline {
                filled: false,
                ..line
            };
            assert_eq!(set(None, None), (false, true), "on a {surface}");
            assert_eq!(set(Some(line), None), (true, true), "on a {surface}");
            assert_eq!(set(Some(hollow), None), (true, false), "on a {surface}");
            let shadow = desk_model::Shadow {
                angle: 315,
                offset: Length::from_points(6),
                blur: Length::ZERO,
                opacity: 100,
                color: red,
            };
            assert_eq!(set(None, Some(shadow)), (true, true), "on a {surface}");
        });
    });
}

/// T140 and S088 (B-125-text-panes AC-5): Increase and Decrease Indent, on
/// the text being edited and on that of a selected box.
#[test]
fn t140_s088_the_indents_move_the_text_of_a_box() {
    crate::with_gtk(|| {
        with_words("One\nTwo", |editor, surface, id| {
            let indents = || {
                let document = editor.document();
                let paragraphs = document.story_paragraphs(Story::TextBox(id)).to_vec();
                let left = |p: &desk_model::Paragraph| {
                    let format = document.styles().resolve_paragraph(p.style(), p.attrs());
                    format.left_indent.to_pt()
                };
                paragraphs.iter().map(left).collect::<Vec<_>>()
            };
            assert!(!editor.can_outdent(), "on a {surface}");
            changes(editor, surface, || editor.indent(false));
            assert_eq!(indents(), [36.0, 36.0], "on a {surface}");
            editor.leave_story(None);
            editor.select_objects(vec![id]);
            assert!(editor.can_outdent(), "on a {surface}");
            editor.indent(false);
            assert_eq!(indents(), [72.0, 72.0], "on a {surface}");
            editor.indent(true);
            editor.indent(true);
            assert_eq!(indents(), [0.0, 0.0], "on a {surface}");
            assert!(!editor.can_outdent(), "on a {surface}");
            // An indent leaves 18 points of the box, not of the page
            // (AC-6), with the box selected and with its text edited.
            for edited in [false, true] {
                if edited {
                    editor.edit_text_box(id, 0, None);
                    editor.select_all();
                }
                (0..30).for_each(|_| editor.indent(false));
                let state = editor.state.borrow();
                let placed = super::objects::find(TextEditor::main_layout(&state), id);
                let (_, width) = desk_layout::text_columns(&placed.unwrap().1)[0];
                drop(state);
                assert_eq!(
                    indents()[0].round(),
                    f64::from(width - 18.0).round(),
                    "on a {surface}, {edited}"
                );
                (0..30).for_each(|_| editor.indent(true));
            }
        });
    });
}

/// FMT-05, FMT-06 and FMT-10 for T133, T136, T137, S064, S069 and S070
/// (B-125-text-panes AC-76 and AC-77): each part of the text goes a step
/// from what it has, the letters of a cell change their size, and
/// superscript of superscript text puts it back on the line.
#[test]
fn t133_t136_t137_s064_s069_s070_the_letters_change_by_steps() {
    use desk_model::Baseline;
    crate::with_gtk(|| {
        with_words("small and large letters", |editor, surface, id| {
            pick(editor, (0, 10), (0, 15));
            let large = Length::from_points(30);
            editor.set_character_attrs(
                "Size",
                &CharAttrs {
                    font_size: Some(large),
                    ..CharAttrs::default()
                },
            );
            editor.select_all();
            let looks = || {
                let document = editor.document();
                let paragraph = &document.story_paragraphs(Story::TextBox(id))[0];
                [2, 12].map(|at| {
                    let (style, attrs) = paragraph.format_at(at);
                    let styles = document.styles();
                    let look = styles.resolve_character(paragraph.style(), style, &attrs);
                    let points = |length: Length| length.to_pt().round() as i32;
                    let (size, shift) = (points(look.font_size), points(look.baseline_shift));
                    (size, look.tracking, look.baseline, shift)
                })
            };
            let start = looks();
            let size = start[0].0;
            assert_eq!(start[1].0, 30, "on a {surface}");
            let line = Baseline::Normal;
            let (up, down) = (Baseline::Superscript, Baseline::Subscript);
            // One step, and what both parts have after it, but the size.
            for (step, by, look) in [
                (LetterStep::Bigger, 1, (0, line, 0)),
                (LetterStep::Smaller, 0, (0, line, 0)),
                (LetterStep::Loosen, 0, (10, line, 0)),
                (LetterStep::Loosen, 0, (20, line, 0)),
                (LetterStep::Tighten, 0, (10, line, 0)),
                (LetterStep::NoSpacing, 0, (0, line, 0)),
                (LetterStep::Tighten, 0, (-10, line, 0)),
                (LetterStep::NoSpacing, 0, (0, line, 0)),
                (LetterStep::Superscript, 0, (0, up, 0)),
                (LetterStep::Subscript, 0, (0, down, 0)),
                (LetterStep::Subscript, 0, (0, line, 0)),
                (LetterStep::Superscript, 0, (0, up, 0)),
                (LetterStep::Superscript, 0, (0, line, 0)),
                (LetterStep::Superscript, 0, (0, up, 0)),
                (LetterStep::Raise, 0, (0, up, 1)),
                (LetterStep::Lower, 0, (0, up, 0)),
                (LetterStep::Lower, 0, (0, up, -1)),
                (LetterStep::OnTheLine, 0, (0, line, 0)),
            ] {
                let what = format!("{step:?} on a {surface}");
                // A line whose letters all go up is as much taller.
                match step {
                    LetterStep::Raise | LetterStep::Lower => editor.step_letters(step),
                    _ => changes(editor, &what, || editor.step_letters(step)),
                }
                let of = |size: i32| (size + by, look.0, look.1, look.2);
                assert_eq!(looks(), [of(size), of(30)], "{what}");
            }
            // Superscript of text of both kinds makes it all superscript.
            pick(editor, (0, 10), (0, 15));
            for step in [LetterStep::Raise, LetterStep::OnTheLine] {
                changes(editor, surface, || editor.step_letters(step));
            }
            editor.step_letters(LetterStep::Superscript);
            editor.select_all();
            editor.step_letters(LetterStep::Superscript);
            assert_eq!(looks().map(|look| look.2), [up, up], "on a {surface}");
            // With the text box selected, all its text takes the step.
            editor.leave_story(None);
            editor.select_objects(vec![id]);
            editor.step_letters(LetterStep::Bigger);
            assert_eq!(looks().map(|look| look.0), [size + 1, 31], "on a {surface}");

            // NS-0177, NS-0178: cells, from the size of the table on.
            editor.insert_table();
            let table = last(editor);
            editor.change_table("Typing", |table, _| {
                table.type_text(1, 1, "Words", &desk_model::table::Locale::en_us());
            });
            let sizes = || {
                let table = editor.table_of(table).unwrap();
                [(1, 1), (1, 2)]
                    .map(|(row, col)| table.cell(row, col).style.text.letters().font_size)
            };
            select_cells(editor, table, (1, 1), (1, 1));
            editor.step_letters(LetterStep::Smaller);
            let pt = |size| Some(Length::from_pt(size));
            assert_eq!(sizes(), [pt(9.0), None], "on a {surface}");
            select_cells(editor, table, (1, 1), (1, 2));
            editor.step_letters(LetterStep::Bigger);
            assert_eq!(sizes(), [pt(10.0), pt(11.0)], "on a {surface}");
            let held = editor.document();
            editor.step_letters(LetterStep::Raise);
            assert!(editor.document().objects() != held.objects());
        });
    });
}

/// FMT-18 and TXT-08 for T140, S088, T146 and S075 (B-125-text-panes AC-78):
/// while text is written, Ctrl+[ and Ctrl+] change its indent and
/// Ctrl+Shift+Space types a nonbreaking space; with the box selected the
/// brackets are left to Send Backward and Bring Forward.
#[test]
fn t140_t146_s075_s088_the_keys_of_the_indent_and_of_the_nonbreaking_space() {
    use gtk::gdk::{Key, ModifierType as Held};
    crate::with_gtk(|| {
        with_words("One", |editor, surface, id| {
            let indent = || {
                let document = editor.document();
                let paragraph = &document.story_paragraphs(Story::TextBox(id))[0];
                let styles = document.styles();
                let look = styles.resolve_paragraph(paragraph.style(), paragraph.attrs());
                look.left_indent.to_pt()
            };
            let held = Held::CONTROL_MASK;
            for (key, to) in [
                (Key::bracketright, 36.0),
                (Key::bracketright, 72.0),
                (Key::bracketleft, 36.0),
                (Key::bracketleft, 0.0),
                (Key::bracketleft, 0.0),
            ] {
                assert!(editor.handle_key(key, held), "{key:?} on a {surface}");
                assert_eq!(indent(), to, "{key:?} on a {surface}");
            }
            let end = Spot::new(0, 3);
            editor.select(Selection::cursor(end));
            assert!(editor.handle_key(Key::space, held | Held::SHIFT_MASK));
            let text = |id| editor.document().story_paragraphs(Story::TextBox(id))[0].text();
            assert_eq!(text(id), "One\u{a0}", "on a {surface}");
            editor.leave_story(None);
            editor.select_objects(vec![id]);
            for key in [Key::bracketleft, Key::bracketright] {
                assert!(!editor.handle_key(key, held), "{key:?} on a {surface}");
            }
            assert_eq!(indent(), 0.0, "on a {surface}");
        });
    });
}

/// S090 and T140 (B-125-text-panes AC-14 and AC-15): the background of a
/// paragraph and the lines on its sides show, with square corners and with
/// round ones.
#[test]
fn s090_t140_the_background_and_the_lines_of_a_paragraph_show() {
    use desk_model::{BorderSides, ParaAttrs, ParaBorder};
    crate::with_gtk(|| {
        with_words("Lines", |editor, surface, _| {
            let (red, yellow) = (Rgba::rgb(255, 0, 0), Rgba::rgb(255, 255, 0));
            let set = |sides, rounded, background| {
                editor.set_paragraph_attrs(
                    "Borders",
                    &ParaAttrs {
                        border: Some(ParaBorder {
                            sides,
                            width: Length::from_points(3),
                            color: red,
                            // In sight at the edge of a sheet.
                            offset: Length::ZERO,
                            rounded,
                            ..ParaBorder::default()
                        }),
                        background: Some(background),
                        ..ParaAttrs::default()
                    },
                );
                (shows(editor, red), shows(editor, yellow))
            };
            let left = BorderSides {
                left: true,
                ..BorderSides::NONE
            };
            let around = BorderSides::AROUND;
            assert_eq!(set(BorderSides::NONE, false, None), (false, false));
            assert_eq!(set(left, false, None), (true, false), "on a {surface}");
            assert_eq!(set(around, true, None), (true, false), "on a {surface}");
            let both = set(around, true, Some(yellow));
            assert_eq!(both, (true, true), "on a {surface}");
        });
    });
}

/// S089 and T140 (B-125-text-panes AC-10): each indent and a tab stop move
/// the text.
#[test]
fn s089_t140_the_indents_and_a_tab_stop_move_the_text() {
    use desk_model::{Alignment, ParaAttrs, TabStop, TabStops};
    crate::with_gtk(|| {
        with_words("I\tl", |editor, surface, _| {
            let set = |attrs| {
                changes(editor, surface, || {
                    editor.set_paragraph_attrs("Set", &attrs)
                })
            };
            let ten = Some(Length::from_points(10));
            set(ParaAttrs {
                first_line_indent: ten,
                ..ParaAttrs::default()
            });
            set(ParaAttrs {
                left_indent: ten,
                ..ParaAttrs::default()
            });
            let stop = TabStop::left(Length::from_points(90));
            set(ParaAttrs {
                tab_stops: Some(TabStops::new([stop])),
                ..ParaAttrs::default()
            });
            set(ParaAttrs {
                alignment: Some(Alignment::Right),
                ..ParaAttrs::default()
            });
            set(ParaAttrs {
                right_indent: ten,
                ..ParaAttrs::default()
            });
        });
    });
}

/// Where the lines of an object start across the page, each once, from the
/// left, and how wide each of its columns is.
fn columns_of(editor: &TextEditor, id: NodeId) -> (Vec<i32>, Vec<i32>) {
    let state = editor.state.borrow();
    let layout = match &state.story {
        Some(mode) => &mode.main_layout,
        None => &state.layout,
    };
    let (_, placed) = find(layout, id).unwrap();
    let lefts = placed.lines.iter().map(|l| l.origin.0.round() as i32);
    let columns = desk_layout::text_columns(&placed);
    let widths = columns.iter().map(|&(_, width)| width.round() as i32);
    let lefts: std::collections::BTreeSet<i32> = lefts.collect();
    (lefts.into_iter().collect(), widths.collect())
}

/// PXV-60 for S094 and T142 (B-125-text-panes AC-81): the text of a box starts
/// in the column at the right, while it is edited and with the box selected,
/// and keeps the order when the number of columns changes.
#[test]
fn pxv_60_s094_t142_the_columns_of_a_box_go_the_other_way() {
    crate::with_gtk(|| {
        // Words that differ, so that no two columns look the same.
        let text: Vec<_> = (0..60).map(|n| n.to_string()).collect();
        with_words(&text.join(" "), |editor, surface, id| {
            let state = || {
                let document = TextEditor::main_document(&editor.state.borrow()).clone();
                let object = document.objects().get(id).unwrap().clone();
                let columns = object.text_box().unwrap().columns;
                (columns.count, columns.reversed)
            };
            assert!(!editor.can_reverse_columns(), "{surface}");
            editor.set_column_count(2);
            for reversed in [true, false, true] {
                // Undo and Redo leave the text.
                editor.edit_text_box(id, 0, None);
                assert!(editor.can_reverse_columns(), "{surface}");
                changes(editor, surface, || editor.reverse_columns());
                assert_eq!(state(), (2, reversed), "{surface}");
            }
            editor.edit_text_box(id, 0, None);
            editor.set_column_count(3);
            assert_eq!(state(), (3, true), "{surface}");
            editor.leave_story(None);
            editor.select_objects(vec![id]);
            changes(editor, surface, || editor.reverse_columns());
            assert_eq!(state(), (3, false), "{surface}");
            // Vertical text has its columns one below the other.
            editor.select_objects(vec![id]);
            assert!(editor.can_reverse_columns(), "{surface}");
            editor.set_vertical_text(true);
            assert!(!editor.can_reverse_columns(), "{surface}");
        });
    });
}

/// S094 and T142 (B-125-text-panes AC-20 and AC-21): the text of a box and
/// of a shape goes through its columns, as wide as each other or not.
#[test]
fn s094_t142_the_text_of_a_box_and_of_a_shape_goes_through_columns() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            for kind in [NewShape::TextBox, NewShape::Rectangle] {
                // A page has no room for a shape at a negative place, and
                // the borders of a shape take room from its text.
                let id = shape(editor, kind, (0.0, 0.0, 208.0, 90.0));
                editor.set_object("Plain", |o| {
                    o.style.stroke = None;
                    if let Some(text) = crate::editing::text_of(o) {
                        text.inset = Length::from_points(4);
                    }
                });
                editor.edit_text_box(id, 0, None);
                editor.replace_selection("Typing", &"some words ".repeat(18));
                let (one, widths) = columns_of(editor, id);
                assert_eq!(widths, [200], "{surface} {kind:?}");
                assert!(kind != NewShape::TextBox || one == [4], "{one:?}");

                // While its text is edited, as with the box selected, and
                // the cursor stays where it was.
                let cursor = editor.selection();
                editor.set_column_count(2);
                let format = editor.format();
                assert_eq!(format.layout.columns.count, 2, "{surface} {kind:?}");
                assert_eq!(format.columns_width, Some(200.0));
                assert_eq!(editor.selection(), cursor);
                let (_, two) = columns_of(editor, id);
                assert_eq!((two.len(), two[0] == two[1]), (2, true), "{two:?}");
                editor.undo();
                assert_eq!(columns_of(editor, id).1, [200]);
                editor.redo();
                assert_eq!(columns_of(editor, id).1, two);

                // Undo and Redo leave the text.
                editor.edit_text_box(id, 0, None);
                // Each column has its own width, a part of that of the
                // text: a wider box has wider columns.
                let layout = editor.format().layout;
                let columns =
                    crate::layout_pane::set_column(&layout.columns, 200.0, 0, false, 60.0);
                editor.set_layout("Layout", desk_model::Layout { columns, ..layout });
                let uneven = columns_of(editor, id).1;
                assert_eq!(uneven[0], 60, "{surface} {kind:?}: {uneven:?}");
                assert!(uneven[1] > 100, "{uneven:?}");
                editor.leave_story(None);
                editor.select_objects(vec![id]);
                changes(editor, surface, || {
                    editor.set_object("Resize", |o| o.frame.width = Length::from_points(408));
                });
                assert_eq!(columns_of(editor, id).1[0], 120, "{surface} {kind:?}");
                // More columns, with the box selected.
                changes(editor, surface, || editor.set_column_count(4));
                assert_eq!(columns_of(editor, id).1.len(), 4, "{surface}");
            }
        });
    });
}

/// S094 and T142 (B-125-text-panes AC-22): a column break in the text of a
/// box goes on in its next column.
#[test]
fn s094_t142_a_column_break_goes_to_the_next_column_of_a_box() {
    crate::with_gtk(|| {
        with_words("OneTwo", |editor, surface, id| {
            editor.set_column_count(2);
            let start = editor.selection().anchor;
            let middle = Spot { offset: 3, ..start };
            editor.select(Selection::cursor(middle));
            assert_eq!(columns_of(editor, id).0.len(), 1, "{surface}");
            editor.insert_break(super::BreakKind::Column);
            assert_eq!(columns_of(editor, id).0.len(), 2, "{surface}");
            editor.undo();
            assert_eq!(columns_of(editor, id).0.len(), 1, "{surface}");
        });
    });
}

/// S094 and T142 (B-125-text-panes AC-23): the Layout tab sets the room
/// around the text of a box while it is edited.
#[test]
fn s094_t142_the_inside_margin_changes_while_the_text_is_edited() {
    crate::with_gtk(|| {
        with_words("Margin", |editor, surface, id| {
            let left = columns_of(editor, id).0[0];
            let before = editor.format().inset.unwrap();
            let (seen, out) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(false)));
            let (watched, seen_too, out_too) = (editor.clone(), seen.clone(), out.clone());
            editor.connect_selection_changed(move || {
                seen_too.set(seen_too.get() + 1);
                out_too.set(out_too.get() || watched.story().is_none());
            });
            editor.set_box_inset(before + Length::from_points(12));
            assert_eq!(columns_of(editor, id).0, [left + 12], "{surface}");
            assert_eq!(
                editor.format().inset,
                Some(before + Length::from_points(12))
            );
            // The text keeps the cursor, and the window sees it at each step.
            assert!(editor.story().is_some(), "{surface}");
            assert!(!editor.has_selected_objects(), "{surface}");
            assert!(seen.get() > 0 && !out.get(), "{surface}");
            editor.undo();
            assert_eq!(columns_of(editor, id).0, [left], "{surface}");
        });
    });
}

/// B-125-text-panes AC-24: with an object selected, the styles and the list
/// commands act on its text, and not on the text of the page.
#[test]
fn t133_t142_the_commands_of_the_text_reach_that_of_a_selected_object() {
    use desk_model::{CharAttrs, FontWeight};
    crate::with_gtk(|| {
        with_words("Words", |editor, surface, id| {
            editor.leave_story(None);
            editor.select_objects(vec![id]);
            assert!(!editor.overrides().text, "{surface}");
            let bold = CharAttrs {
                weight: Some(FontWeight::BOLD),
                ..CharAttrs::default()
            };
            editor.set_character_attrs("Bold", &bold);
            assert!(editor.format().character.weight.is_bold(), "{surface}");
            assert!(editor.overrides().text, "{surface}");
            let body = editor.document().body().clone();
            let paragraphs = |editor: &TextEditor| {
                let document = editor.document();
                document.story_paragraphs(desk_model::Story::TextBox(id))
            };
            let plain = paragraphs(editor);
            crate::lists_pane::set_list(editor, "numbers");
            assert_ne!(paragraphs(editor), plain, "{surface}");
            editor.undo();
            assert_eq!(paragraphs(editor), plain, "{surface}");
            // Update of the style takes the look of the text, and Undo
            // gives the style its own back.
            let style = editor.format().style.unwrap();
            let look = |editor: &TextEditor| {
                let document = editor.document();
                document.styles().paragraph(style).unwrap().character.weight
            };
            let own = look(editor);
            let update = editor.text_edit("Redefine Style", |edit, from, to| {
                edit.redefine_style(style, from, to)
            });
            assert!(update.is_ok(), "{surface}");
            assert_eq!(look(editor), Some(FontWeight::BOLD), "{surface}");
            assert!(!editor.overrides().text, "{surface}");
            editor.undo();
            assert_eq!(look(editor), own, "{surface}");
            let now = editor.document().body().clone();
            assert_eq!(now, body, "{surface}");
        });
    });
}

/// T133 and S064: the font of a text, its size and each look of its letters
/// show, and each is one action to undo.
#[test]
fn t133_s064_the_looks_of_the_letters_show() {
    use desk_model::{CharAttrs, FontWeight, LineStyle, Shadow, TextOutline};
    crate::with_gtk(|| {
        with_words("Letters", |editor, surface, _| {
            let plain = CharAttrs::default;
            let looks: [(&str, CharAttrs); 8] = [
                (
                    "font",
                    CharAttrs {
                        font_family: Some("Liberation Mono".into()),
                        ..plain()
                    },
                ),
                (
                    "size",
                    CharAttrs {
                        font_size: Some(Length::from_points(21)),
                        ..plain()
                    },
                ),
                (
                    "bold",
                    CharAttrs {
                        weight: Some(FontWeight::BOLD),
                        ..plain()
                    },
                ),
                (
                    "italic",
                    CharAttrs {
                        italic: Some(true),
                        ..plain()
                    },
                ),
                (
                    "underline",
                    CharAttrs {
                        underline: Some(LineStyle::Single),
                        ..plain()
                    },
                ),
                (
                    "strikethrough",
                    CharAttrs {
                        strikethrough: Some(LineStyle::Single),
                        ..plain()
                    },
                ),
                (
                    "outline",
                    CharAttrs {
                        outline: Some(Some(TextOutline::default())),
                        ..plain()
                    },
                ),
                (
                    "shadow",
                    CharAttrs {
                        shadow: Some(Some(Shadow::default())),
                        ..plain()
                    },
                ),
            ];
            for (look, attrs) in looks {
                changes(editor, &format!("{look} on a {surface}"), || {
                    editor.set_character_attrs("Look", &attrs)
                });
            }
        });
    });
}

/// S066, S068, S069 and S070 (T134, T135, T136 and T137): the color and the
/// fills of the letters, their capitals, their baseline, their spacing and
/// their ligatures show, and each is one action to undo.
#[test]
fn t134_t135_t136_t137_s066_s068_s069_s070_the_other_looks_of_the_letters_show() {
    use desk_model::{Baseline, Capitalization, CaseChange, Ligatures};
    crate::with_gtk(|| {
        with_words("an office of letters", |editor, surface, id| {
            let set = |look: String, change: &dyn Fn(&mut CharAttrs)| {
                let mut attrs = CharAttrs::default();
                change(&mut attrs);
                changes(editor, &format!("{look} on a {surface}"), || {
                    editor.set_character_attrs("Look", &attrs)
                });
            };
            // "office", in the middle of its line.
            pick(editor, (0, 3), (0, 9));
            let (red, blue) = (Rgba::rgb(200, 0, 0), Rgba::rgb(0, 0, 200));
            set("a color".into(), &|a| a.color = Some(red));
            set("a background".into(), &|a| a.background = Some(Some(blue)));
            let image = Fill::Image {
                picture: two_colors(),
                mode: ImageFill::Stretch,
                tint: None,
            };
            let gradient = Fill::Gradient {
                from: red,
                to: blue,
                angle: 0,
            };
            for fill in [gradient, image] {
                set(format!("{fill:?}"), &|a| a.fill = Some(Some(fill.clone())));
            }
            set("no fill".into(), &|a| a.fill = Some(None));
            for capitals in [
                Capitalization::AllCaps,
                Capitalization::SmallCaps,
                Capitalization::Title,
                Capitalization::None,
            ] {
                set(format!("{capitals:?}"), &|a| {
                    a.capitalization = Some(capitals)
                });
            }
            for baseline in [Baseline::Superscript, Baseline::Subscript, Baseline::Normal] {
                set(format!("{baseline:?}"), &|a| a.baseline = Some(baseline));
            }
            let shift = Length::from_points(3);
            set("a shift".into(), &|a| a.baseline_shift = Some(shift));
            set("a spacing".into(), &|a| a.tracking = Some(200));
            set("no spacing".into(), &|a| a.tracking = Some(0));
            // Transformations change the text itself (PXV-43, NXVI-63).
            for (case, text) in [
                (CaseChange::Upper, "an OFFICE of letters"),
                (CaseChange::Lower, "an office of letters"),
                (CaseChange::Capitalize, "an Office of letters"),
                (CaseChange::FullWidth, "an Ｏｆｆｉｃｅ of letters"),
                (CaseChange::HalfWidth, "an Office of letters"),
            ] {
                let what = format!("{case:?} on a {surface}");
                changes(editor, &what, || editor.change_case(case));
                let paragraphs = editor.document().story_paragraphs(Story::TextBox(id));
                assert_eq!(paragraphs[0].text(), text);
            }
            // The fonts of the tests draw joined letters as they draw the two,
            // so the layout tests them (FMT-09), and this the command.
            let ligatures = || editor.format().character.ligatures;
            editor.set_character_attrs(
                "Look",
                &CharAttrs {
                    ligatures: Some(Ligatures::None),
                    ..CharAttrs::default()
                },
            );
            assert_eq!(ligatures(), Ligatures::None, "on a {surface}");
            editor.undo();
            assert_eq!(ligatures(), Ligatures::Default, "on a {surface}");
        });
    });
}

/// S072 (T143): a drop cap of the text of a box shows, with each of its
/// ready styles and without one, and each is one action to undo.
#[test]
fn s072_t143_a_drop_cap_of_a_text_box_shows() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let id = shape(editor, NewShape::Rectangle, (0.0, 0.0, 260.0, 200.0));
            editor.edit_text_box(id, 0, None);
            let words = "Words that go on for more than three lines of the shape, so \
                         that they stand beside the first letter and under it";
            editor.replace_selection("Typing", words);
            let styles = editor.drop_cap_styles();
            assert!(styles.len() >= 6, "on a {surface}");
            for style in styles {
                changes(editor, &format!("{style:?} on a {surface}"), || {
                    editor.apply_drop_cap_style(style)
                });
                assert_eq!(editor.drop_cap_style(), Some(style));
            }
            changes(editor, &format!("no drop cap on a {surface}"), || {
                editor.set_paragraph_attrs(
                    "Drop Cap",
                    &ParaAttrs {
                        drop_cap: Some(None),
                        ..ParaAttrs::default()
                    },
                )
            });
        });
    });
}

/// T132, S063: text typed over other text has the look of the first letter it
/// replaces, and not that of the letter before it.
#[test]
fn t132_s063_text_typed_over_other_text_takes_its_look() {
    crate::with_gtk(|| {
        with_words("plain bold plain", |editor, surface, _| {
            pick(editor, (0, 6), (0, 10));
            editor.set_mark(LetterMark::Bold, true);
            let bold = || editor.has_mark(LetterMark::Bold, &editor.format());
            pick(editor, (0, 6), (0, 10));
            for letter in ["t", "h"] {
                editor.replace_selection("Typing", letter);
            }
            pick(editor, (0, 6), (0, 8));
            assert!(bold(), "on a {surface}");
            // The word after it is plain, and stays so beside it.
            pick(editor, (0, 8), (0, 14));
            editor.replace_selection("Paste", "in");
            pick(editor, (0, 8), (0, 10));
            assert!(!bold(), "on a {surface}");
            // Over all the text, with a line more.
            editor.select_all();
            editor.set_mark(LetterMark::Bold, true);
            editor.replace_selection("Paste", "one\ntwo");
            editor.select_all();
            assert!(bold(), "on a {surface}");
            // A link that is replaced goes with its text.
            editor.set_link("https://a.org");
            editor.select_all();
            editor.replace_selection("Typing", "a");
            editor.select_all();
            assert!(!editor.has_link() && bold(), "on a {surface}");
        });
    });
}

/// The text of each paragraph of the body.
fn texts(editor: &TextEditor) -> Vec<String> {
    editor
        .document()
        .body()
        .iter()
        .map(|p| p.text().to_string())
        .collect()
}

/// A new note takes the cursor, and undoing it gives the cursor back to
/// the body (PS-2083).
#[test]
fn b127_w099_a_new_note_takes_the_cursor() {
    crate::with_gtk(|| {
        let editor = TextEditor::new(&DocumentView::new(), Document::new_word_processing());
        editor.replace_selection("Typing", "Word");
        editor.insert_note();
        let Some(Story::Note(note)) = editor.story() else {
            panic!("the cursor is not in the note");
        };
        editor.replace_selection("Typing", "Seen");
        editor.leave_story(None);
        let document = editor.document();
        let paragraph = &document.notes().get(note).expect("the note").paragraphs[0];
        assert_eq!(paragraph.text(), "\u{fffc} Seen");
        assert_eq!(texts(&editor), ["Word\u{fffc}"]);
        assert_eq!(editor.selection().focus.offset, "Word\u{fffc}".len());
        editor.undo();
        assert_eq!(editor.undo_name().as_deref(), Some("Insert Note"));
        editor.undo();
        assert_eq!(
            (editor.story(), texts(&editor)),
            (None, vec!["Word".to_owned()])
        );
    });
}

/// Add Page puts an empty page after the one of the cursor, and the text
/// that went on to the next page goes on after it (PS-2566).
#[test]
fn b127_w090_add_page_puts_an_empty_page_after_the_one_of_the_cursor() {
    crate::with_gtk(|| {
        let editor = TextEditor::new(&DocumentView::new(), Document::new_word_processing());
        editor.replace_selection("Typing", "One");
        pick(&editor, (0, 0), (0, 0));
        editor.add_page();
        assert_eq!(editor.undo_name().as_deref(), Some("Add Page"));
        assert_eq!(
            (texts(&editor), editor.page_count()),
            (vec!["One".to_owned(), String::new()], 2)
        );
        assert_eq!(editor.cursor_page(), Some(1));
        // Between two pages, each page stays as it was.
        editor.replace_selection("Typing", "Three");
        pick(&editor, (0, 1), (0, 1));
        editor.add_page();
        assert_eq!(
            (texts(&editor), editor.page_count()),
            (vec!["One".to_owned(), String::new(), "Three".to_owned()], 3)
        );
        assert_eq!(editor.cursor_page(), Some(1));

        // A paragraph over two pages.
        let editor = TextEditor::new(&DocumentView::new(), Document::new_word_processing());
        let long = "word ".repeat(1500);
        editor.replace_selection("Typing", &long);
        let pages = editor.page_count();
        assert!(pages > 1);
        pick(&editor, (0, 0), (0, 0));
        editor.add_page();
        assert_eq!(editor.page_count(), pages + 1);
        assert_eq!(editor.cursor_page(), Some(1));
        let parts = texts(&editor);
        assert_eq!((parts.len(), parts[1].as_str()), (3, ""));
        assert_eq!(parts.concat(), long);
        editor.undo();
        assert_eq!(texts(&editor), [long]);
    });
}

/// Text typed after the mark of a note, or over it, stands on the line.
#[test]
fn est_13_text_typed_beside_the_mark_of_a_note_is_not_raised() {
    crate::with_gtk(|| {
        let editor = TextEditor::new(&DocumentView::new(), Document::new_word_processing());
        editor.replace_selection("Typing", "Word");
        editor.insert_note();
        editor.leave_story(None);
        let end = (0, 4 + "\u{fffc}".len());
        pick(&editor, end, end);
        editor.replace_selection("Typing", "s");
        pick(&editor, end, (0, end.1 + 1));
        let look = editor.format().character.baseline;
        assert_eq!(look, desk_model::Baseline::Normal);
        pick(&editor, (0, 4), (0, end.1 + 1));
        editor.replace_selection("Typing", "s");
        pick(&editor, (0, 4), (0, 5));
        let look = editor.format().character.baseline;
        assert_eq!(look, desk_model::Baseline::Normal);
    });
}

/// S087: Set as Default Text Box Appearance gives the look of a box, and that
/// of its text, to the new ones of the document.
#[test]
fn s087_a_new_text_box_takes_the_default_appearance() {
    crate::with_gtk(|| {
        with_words("Words", |editor, surface, id| {
            let red = Rgba::rgb(200, 0, 0);
            let attrs = CharAttrs {
                color: Some(red),
                font_size: Some(Length::from_points(31)),
                ..CharAttrs::default()
            };
            editor.set_character_attrs("Look", &attrs);
            editor.leave_story(None);
            editor.select_objects(vec![id]);
            let fill = Some(Fill::Color(Rgba::rgb(0, 200, 0)));
            editor.set_object("Fill", |object| object.style.fill = fill.clone());
            editor.set_default_text_box();
            let new = || {
                editor.insert_shape(NewShape::TextBox);
                editor.replace_selection("Typing", "More");
                let look = editor.format().character;
                editor.leave_story(None);
                editor.select_objects(vec![last(editor)]);
                (look.color, look.font_size, selected(editor).style.fill)
            };
            assert_eq!(
                new(),
                (red, Length::from_points(31), fill),
                "on a {surface}"
            );
        });
    });
}

/// S086, T169 (B-125-text-panes AC-48 to AC-51): a style made from a shape or
/// a text box sets the text too, unless the look alone is asked for.
#[test]
fn s086_t169_b300_a_style_of_a_shape_sets_its_text() {
    use desk_model::{Alignment, FontWeight, ObjectText, ParaAttrs, VerticalAlignment};
    crate::with_gtk(|| {
        with_words("One\nTwo", |editor, surface, id| {
            let say = |what: &str| format!("{what} on a {surface}");
            let bold = CharAttrs {
                weight: Some(FontWeight::BOLD),
                font_size: Some(Length::from_points(23)),
                ..CharAttrs::default()
            };
            let right = ParaAttrs {
                alignment: Some(Alignment::Right),
                ..ParaAttrs::default()
            };
            let text = |id: NodeId| -> ObjectText {
                let document = editor.document();
                let object = document.objects().get(id).unwrap();
                document.object_text(object).unwrap()
            };
            let boxed = |x: f64, words: &str| {
                let id = shape(editor, NewShape::TextBox, (x, 200.0, 120.0, 60.0));
                editor.edit_text_box(id, 0, None);
                editor.select_all();
                editor.replace_selection("Typing", words);
                editor.leave_story(None);
                id
            };
            editor.set_character_attrs("Look", &bold);
            editor.set_paragraph_attrs("Look", &right);
            editor.leave_story(None);
            editor.select_objects(vec![id]);
            editor.set_object("Inset", |object| {
                let text = object.text_box_mut().unwrap();
                text.inset = Length::from_points(13);
                text.vertical = VerticalAlignment::Bottom;
                object.style.fill = Some(Fill::Color(Rgba::rgb(250, 220, 90)));
            });
            editor.new_object_style();
            let style = selected(editor).object_style.unwrap();
            let set = text(id);
            assert_eq!(set.character, bold, "{}", say("the text of the style"));
            assert!(!editor.object_info().unwrap().styles.modified);

            // The whole text of another box takes it, and its list stays.
            let other = boxed(60.0, "Three\nFour");
            editor.select_objects(vec![other]);
            let plain = text(other);
            changes(editor, &say("the look alone"), || {
                editor.apply_object_look(style);
            });
            assert_eq!(text(other), plain, "{}", say("the text left as it is"));
            assert!(editor.object_info().unwrap().styles.modified);
            changes(editor, &say("the style with its text"), || {
                editor.apply_object_style(style);
            });
            assert_eq!(text(other), set);
            let story = editor.document().story_paragraphs(Story::TextBox(other));
            let last_run = story[1].runs().next().unwrap().attrs.clone();
            assert_eq!((story[1].text(), last_run), ("Four".into(), bold.clone()));

            // A ready style sets the text plain, as in Pages 16.0 (D-207).
            let blue = editor.object_info().unwrap().styles.styles[4].id;
            changes(editor, &say("a ready style"), || {
                editor.apply_object_style(blue);
            });
            let ready = ObjectText {
                paragraph_style: Some(editor.document().styles().default_paragraph()),
                ..ObjectText::plain(desk_model::ObjectStyleKind::TextBox)
            };
            assert_eq!(text(other), ready, "{}", say("a ready style"));
            changes(editor, &say("the style again"), || {
                editor.apply_object_style(style);
            });

            // Updated, the boxes whose text was as it said follow it, and one
            // with a word of its own keeps its text.
            let own = boxed(200.0, "Five and six");
            editor.select_objects(vec![own]);
            editor.apply_object_style(style);
            editor.edit_text_box(own, 0, None);
            pick(editor, (0, 5), (0, 8));
            let red = CharAttrs {
                color: Some(Rgba::rgb(200, 0, 0)),
                ..CharAttrs::default()
            };
            editor.set_character_attrs("Look", &red);
            editor.leave_story(None);
            editor.select_objects(vec![id]);
            editor.set_object("Inset", |object| {
                object.text_box_mut().unwrap().inset = Length::from_points(5);
            });
            changes(editor, &say("the style updated"), || {
                editor.update_object_style();
            });
            let five = Length::from_points(5);
            assert_eq!(
                [id, other, own].map(|id| text(id).inset == five),
                [true, true, false]
            );

            // The first text of a new shape takes that of the default style.
            let made = shape(editor, NewShape::Rectangle, (60.0, 300.0, 120.0, 60.0));
            editor.edit_text_box(made, 0, None);
            editor.replace_selection("Typing", "Seven");
            assert_eq!(editor.format().paragraph.alignment, Alignment::Center);
            editor.select_all();
            editor.set_character_attrs("Look", &bold);
            editor.set_paragraph_attrs("Look", &right);
            editor.leave_story(None);
            editor.select_objects(vec![made]);
            editor.set_default_object_style();
            let next = shape(editor, NewShape::Rectangle, (200.0, 300.0, 120.0, 60.0));
            editor.edit_text_box(next, 0, None);
            editor.replace_selection("Typing", "Eight");
            editor.leave_story(None);
            assert_eq!(text(next), text(made), "{}", say("the first text"));
        });
    });
}

/// S086, T169 (B-125-text-panes AC-52 and AC-53): a sample moves among those of
/// its kind, and an image gives its main color to a new style.
#[test]
fn s086_t169_b300_samples_move_and_an_image_makes_a_style() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let say = |what: &str| format!("{what} on a {surface}");
            shape(editor, NewShape::Rectangle, (60.0, 60.0, 120.0, 120.0));
            let samples = || editor.object_info().unwrap().styles.styles;
            let names = || {
                samples()
                    .iter()
                    .map(|s| s.name.to_string())
                    .collect::<Vec<_>>()
            };
            let before = names();
            let third = samples()[2].id;
            editor.move_object_style(third, 0);
            let first = &before[2];
            assert_eq!(names()[..2], [first.clone(), before[0].clone()]);
            editor.undo();
            assert_eq!(names(), before, "{}", say("the order undone"));

            // Blue over yellow, like a style with a fill and one of a line.
            let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='90' height='90'>\
                <rect width='90' height='90' fill='#1e50dc'/>\
                <rect width='90' height='30' fill='#f0dc14'/></svg>";
            let image = desk_model::Picture::from_svg(svg.as_bytes().to_vec(), 90.0, 90.0).unwrap();
            let blue = Rgba::rgb(0x1e, 0x50, 0xdc);
            let object = selected(editor);
            let like = samples()[0].clone();
            assert!(editor.new_style_from_image(like.id, &image));
            let made = samples().pop().unwrap().graphic;
            assert_eq!(made.fill, Some(Fill::Color(blue)), "{}", say("the fill"));
            assert_eq!(made.stroke, like.graphic.stroke, "{}", say("the line"));
            let outline = samples()[4].clone();
            assert_eq!(&*outline.name, "Red Outline");
            assert!(editor.new_style_from_image(outline.id, &image));
            let made = samples().pop().unwrap().graphic;
            assert_eq!((made.fill, made.stroke.unwrap().color), (None, blue));
            // The object selected keeps its style.
            assert_eq!(selected(editor), object);
        });
    });
}

/// S087 (NS-0320): Set as Default Text Box Appearance while the text of a box
/// or of a shape is edited, which goes on where it was.
#[test]
fn s087_the_default_appearance_is_set_from_the_text_being_edited() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let id = shape(editor, NewShape::Rectangle, (60.0, 60.0, 200.0, 160.0));
            editor.edit_text_box(id, 0, None);
            editor.replace_selection("Typing", "Words");
            editor.select_all();
            let attrs = CharAttrs {
                font_size: Some(Length::from_points(31)),
                ..CharAttrs::default()
            };
            editor.set_character_attrs("Look", &attrs);
            pick(editor, (0, 2), (0, 4));
            let fill = editor
                .document()
                .objects()
                .get(id)
                .unwrap()
                .style
                .fill
                .clone();
            editor.set_default_text_box();
            assert_eq!(editor.story(), Some(Story::TextBox(id)));
            assert_eq!(editor.selection().focus, Spot::new(0, 4));
            editor.leave_story(None);
            editor.insert_shape(NewShape::TextBox);
            let look = editor.format().character;
            assert_eq!(look.font_size, Length::from_points(31), "on a {surface}");
            editor.leave_story(None);
            editor.select_objects(vec![last(editor)]);
            assert_eq!(selected(editor).style.fill, fill, "on a {surface}");
        });
    });
}

/// S088 (T140): each alignment of a text across and down its shape, and its
/// spacing, show, and each is one action to undo.
#[test]
fn s088_t140_the_alignment_and_the_spacing_of_a_text_show() {
    use desk_model::{Alignment, LineSpacing, ParaAttrs, VerticalAlignment};
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let id = shape(editor, NewShape::Rectangle, (0.0, 0.0, 200.0, 160.0));
            editor.edit_text_box(id, 0, None);
            let words = "words that go on for more than one line of the shape";
            editor.replace_selection("Typing", words);
            editor.leave_story(None);
            editor.select_objects(vec![id]);
            let what = |name: &str| format!("{name} on a {surface}");
            for alignment in [
                Alignment::Left,
                Alignment::Right,
                Alignment::Justify,
                Alignment::Center,
            ] {
                changes(editor, &what("alignment"), || {
                    editor.set_paragraph_attrs(
                        "Alignment",
                        &ParaAttrs {
                            alignment: Some(alignment),
                            ..ParaAttrs::default()
                        },
                    )
                });
            }
            changes(editor, &what("line spacing"), || {
                editor.set_paragraph_attrs(
                    "Spacing",
                    &ParaAttrs {
                        line_spacing: Some(LineSpacing::Multiple { percent: 150 }),
                        ..ParaAttrs::default()
                    },
                )
            });
            let set = |name: &str, change: &dyn Fn(&mut desk_model::TextBox)| {
                changes(editor, &what(name), || {
                    editor.set_object(name, |o| change(o.text_box_mut().unwrap()))
                });
            };
            for place in [
                VerticalAlignment::Top,
                VerticalAlignment::Bottom,
                VerticalAlignment::Middle,
            ] {
                set("vertical alignment", &|text| text.vertical = place);
            }
            set("inside margin", &|text| {
                text.inset = Length::from_points(30)
            });
        });
    });
}

/// B-125-text-panes AC-25: what the selected text does not share, of each
/// selected part of a paragraph and no other.
#[test]
fn w125_a_selection_says_what_its_text_does_not_share() {
    crate::with_gtk(|| {
        with_words("One two\n\nThree", |editor, surface, id| {
            let differ = || {
                let format = editor.format();
                let bold = format.characters_differ(|c| c.weight.is_bold());
                let after = format.paragraphs_differ(|t| t.paragraph.space_after);
                (format.texts.len(), bold, after)
            };
            assert_eq!(differ(), (2, false, false), "on a {surface}");
            pick(editor, (0, 0), (0, 3));
            let bold = CharAttrs {
                weight: Some(FontWeight::BOLD),
                ..CharAttrs::default()
            };
            editor.set_character_attrs("Bold", &bold);
            assert_eq!(differ(), (1, false, false), "on a {surface}");
            pick(editor, (0, 3), (0, 7));
            assert_eq!(differ(), (1, false, false), "on a {surface}");
            // Backwards too, and with a part added to the selection.
            pick(editor, (0, 5), (0, 2));
            assert_eq!(differ(), (2, true, false), "on a {surface}");
            pick(editor, (0, 0), (0, 2));
            editor.state.borrow_mut().others = vec![Selection {
                anchor: Spot::new(2, 1),
                focus: Spot::new(2, 3),
            }];
            assert_eq!(differ(), (2, true, false), "on a {surface}");
            pick(editor, (2, 0), (2, 0));
            assert_eq!(differ(), (0, false, false), "on a {surface}");
            let after = ParaAttrs {
                space_after: Some(Length::from_points(9)),
                ..ParaAttrs::default()
            };
            editor.set_paragraph_attrs("Spacing", &after);
            pick(editor, (0, 4), (1, 0));
            assert!(!differ().2, "on a {surface}");
            pick(editor, (0, 4), (2, 1));
            assert!(differ().2, "on a {surface}");

            // A change that says no for a part leaves it, and nothing is
            // set where it says no for all.
            editor.select_all();
            changes(editor, "the size of the bold text", || {
                editor.change_characters("Size", |c| {
                    c.weight.is_bold().then(|| CharAttrs {
                        font_size: Some(Length::from_points(30)),
                        ..CharAttrs::default()
                    })
                });
            });
            let before = editor.document();
            editor.change_characters("Size", |_| None);
            assert!(editor.document() == before, "on a {surface}");

            // Each part of the text of a selected object, too.
            editor.leave_story(None);
            editor.select_objects(vec![id]);
            editor.change_characters("Italic", |c| {
                c.weight.is_bold().then(|| CharAttrs {
                    italic: Some(true),
                    ..CharAttrs::default()
                })
            });
            editor.change_paragraphs("Spacing", |p| {
                (p.space_after > Length::ZERO).then(|| ParaAttrs {
                    space_before: Some(Length::from_points(5)),
                    ..ParaAttrs::default()
                })
            });
            let paragraphs = editor.document().story_paragraphs(Story::TextBox(id));
            let runs = paragraphs[0].runs().map(|run| run.attrs.italic);
            assert_eq!(runs.collect::<Vec<_>>(), [Some(true), None]);
            let before = paragraphs.iter().map(|p| p.attrs().space_before);
            let five = Some(Length::from_points(5));
            assert_eq!(before.collect::<Vec<_>>(), [None, None, five]);

            // The next text typed takes the change at a cursor.
            editor.edit_text_box(id, 0, None);
            pick(editor, (1, 0), (1, 0));
            editor.change_characters("Italic", |c| {
                (!c.italic).then(|| CharAttrs {
                    italic: Some(true),
                    ..CharAttrs::default()
                })
            });
            editor.replace_selection("Typing", "x");
            let paragraphs = editor.document().story_paragraphs(Story::TextBox(id));
            let typed = paragraphs[1].runs().map(|run| run.attrs.italic);
            assert_eq!(typed.collect::<Vec<_>>(), [Some(true)], "on a {surface}");
        });
    });
}

/// The labels and the levels of the items of the text being edited, with
/// their texts.
fn items(editor: &TextEditor) -> Vec<(String, u8, String)> {
    let state = editor.state.borrow();
    let document = state.editor.document();
    let items = document.styles().list_items(document.body().iter());
    let body = document.body().iter().zip(items);
    body.map(|(paragraph, item)| {
        let (label, level) = item.map_or_else(Default::default, |i| (i.label, i.level));
        (label, level, paragraph.text())
    })
    .collect()
}

fn item(label: &str, level: u8, text: &str) -> (String, u8, String) {
    (label.to_owned(), level, text.to_owned())
}

/// S091, T141: a list that is typed starts by itself, goes on with Return,
/// ends with a second Return, and Tab and the indent buttons change the
/// level of an item, on a page, a sheet and a slide.
#[test]
fn t141_s091_lists_are_typed_in_a_text_box() {
    use gdk::{Key, ModifierType as Held};
    crate::with_gtk(|| {
        with_words("1. one", |editor, surface, id| {
            let end = |editor: &TextEditor| {
                let last = items(editor).len() - 1;
                let length = items(editor)[last].2.len();
                editor.select(Selection::cursor(Spot::new(last, length)));
            };
            let key = |key: Key, held: Held| assert!(editor.handle_key(key, held), "{surface}");
            let none = Held::empty();
            end(editor);
            key(Key::Return, none);
            editor.replace_selection("Typing", "two");
            assert_eq!(
                items(editor),
                [item("1.", 0, "one"), item("2.", 0, "two")],
                "{surface}"
            );
            key(Key::Tab, none);
            assert_eq!(items(editor)[1], item("1.", 1, "two"), "{surface}");
            key(Key::Tab, Held::SHIFT_MASK);
            assert_eq!(items(editor)[1], item("2.", 0, "two"), "{surface}");
            editor.indent(false);
            assert_eq!(items(editor)[1], item("1.", 1, "two"), "{surface}");
            editor.indent(true);
            assert_eq!(items(editor)[1], item("2.", 0, "two"), "{surface}");
            key(Key::Return, none);
            key(Key::Return, none);
            assert_eq!(items(editor)[2], item("", 0, ""), "{surface}");
            // The box keeps the list when it is left.
            editor.leave_story(None);
            let paragraphs = editor.document().story_paragraphs(Story::TextBox(id));
            let styles = editor.styles();
            let labels: Vec<_> = styles
                .list_items(paragraphs.iter())
                .into_iter()
                .map(|item| item.map(|i| i.label))
                .collect();
            let label = |text: &str| Some(text.to_owned());
            assert_eq!(labels, [label("1."), label("2."), None], "{surface}");
        });
    });
}

/// T139, S081 and S082: the popovers of the paragraph and of the character
/// styles list those of the document, mark the one in use, and give one to
/// the words selected or to all the text of the object selected.
#[test]
fn t139_s081_s082_the_popovers_of_the_styles_give_one() {
    use desk_model::StyleFamily;
    crate::with_gtk(|| {
        with_words("Styled", |editor, surface, id| {
            let held = editor.clone();
            let pane = crate::format_pane::TextFormat::new(Rc::new(move || Some(held.clone())));
            let [paragraphs, characters] = pane.popovers();
            let ready = [
                "Title",
                "Subtitle",
                "Heading",
                "Heading 2",
                "Heading 3",
                "Body",
                "Caption",
                "Header & Footer",
                "Footnote",
            ];
            let count = match surface {
                "page" => 9,
                "sheet" => 8,
                _ => 7,
            };
            assert_eq!(paragraphs.names(), ready[..count], "{surface}");
            assert_eq!(paragraphs.selected().as_deref(), Some("Body"), "{surface}");
            let character_names = [
                "None",
                "Emphasis",
                "Italic",
                "Link",
                "Red Bold",
                "Strikethrough",
                "Underline",
                "White",
            ];
            assert_eq!(characters.names(), character_names, "{surface}");
            let named = |family, name: &str| {
                let styles = editor.styles();
                styles.by_name(family, name).map(|s| s.id())
            };
            // Over the words selected: each shows, and one undo takes it.
            changes(editor, &format!("Heading 2, {surface}"), || {
                paragraphs.choose("Heading 2");
            });
            let heading = named(StyleFamily::Paragraph, "Heading 2");
            assert_eq!(editor.format().style, heading, "{surface}");
            changes(editor, &format!("Red Bold, {surface}"), || {
                characters.choose("Red Bold");
            });
            let bold = named(StyleFamily::Character, "Red Bold");
            assert_eq!(editor.character_style(), bold, "{surface}");
            // What is set over a style gives its name an asterisk.
            editor.set_character_attrs(
                "Italic",
                &CharAttrs {
                    italic: Some(true),
                    ..CharAttrs::default()
                },
            );
            assert_eq!(characters.names()[4], "Red Bold*", "{surface}");
            assert_eq!(
                paragraphs.names()[3],
                "Heading 2",
                "{surface}: a character style has it"
            );
            characters.choose("None");
            assert_eq!(editor.character_style(), None, "{surface}");
            // Over an object selected, on all its text.
            editor.leave_story(None);
            editor.select_objects(vec![id]);
            changes(editor, &format!("Title of an object, {surface}"), || {
                paragraphs.choose("Title");
            });
            changes(editor, &format!("Link of an object, {surface}"), || {
                characters.choose("Link");
            });
            assert_eq!(paragraphs.selected().as_deref(), Some("Title"), "{surface}");
        });
    });
}

/// S092, T141 and T139: each kind of list shows, on a page, a sheet and a
/// slide, and so does the text that keeps its place with no label.
#[test]
fn t141_s092_t139_each_kind_of_list_shows() {
    use crate::bullet_pictures;
    use desk_model::{ListLabel, ListStyle, Position};
    crate::with_gtk(|| {
        with_words("one", |editor, surface, id| {
            editor.leave_story(None);
            editor.select_objects(vec![id]);
            let list = |name: &'static str, make: fn(NodeId, &str) -> ListStyle| {
                editor.format_object_texts("List Style", |edit, from, to| {
                    let style = edit.list_style_or_add(name, make)?;
                    edit.set_list_style(from, to, Some(style))
                });
            };
            let change = |label: ListLabel| {
                editor.format_object_texts("Bullet", |edit, from: Position, to| {
                    edit.change_list_items(from, to, |level| level.label = label.clone())
                });
            };
            changes(editor, &format!("bullets, {surface}"), || {
                list("Bullet", ListStyle::bullet);
            });
            for (name, make) in [
                ("Big Bullet", ListStyle::big_bullet as fn(NodeId, &str) -> _),
                ("Dash", ListStyle::dash),
                ("Lettered", ListStyle::lettered),
                ("Harvard", ListStyle::harvard),
                ("Note Taking", ListStyle::note_taking),
                ("Numbered", ListStyle::numbered),
            ] {
                changes(editor, &format!("{name}, {surface}"), || list(name, make));
            }
            let picture = bullet_pictures::ready(16).unwrap();
            changes(editor, &format!("image, {surface}"), || {
                change(ListLabel::Image(picture));
            });
            changes(editor, &format!("no label, {surface}"), || {
                change(ListLabel::None);
            });
            changes(editor, &format!("no list, {surface}"), || {
                editor.set_list_style(None);
            });
        });
    });
}

/// S093, T141: the label of an item selects it, and moves it with the items
/// under it, to where a drag of it ends.
#[test]
fn t141_s093_an_item_is_dragged_by_its_label() {
    crate::with_gtk(|| {
        with_words("one\ntwo\nthree\nfour", |editor, surface, _| {
            crate::lists_pane::set_list(editor, "numbers");
            editor.select(Selection::cursor(Spot::new(2, 0)));
            assert!(editor.change_list_level(1, false), "{surface}");
            // The middle of the label of an item, on the view.
            let label = |index: usize| {
                let state = editor.state.borrow();
                let mut pages = state.layout.pages.iter().enumerate();
                let found = pages.find_map(|(page, p)| {
                    let line = p.lines.iter().find(|l| l.paragraph == index)?;
                    let label = line.line.label.as_ref()?;
                    let x = f64::from(line.origin.0 + (label.start + label.end) / 2.0);
                    let y = f64::from(line.top() + line.bottom()) / 2.0;
                    Some((page, x, y))
                });
                let (page, x, y) = found.expect("the item has a label");
                editor.view.to_area(page, x, y).unwrap()
            };
            let (x, y) = label(1);
            assert!(editor.press_list_label(x, y), "{surface}");
            let whole = Selection {
                anchor: Spot::new(1, 0),
                focus: Spot::new(1, 3),
            };
            assert_eq!(editor.selection(), whole, "{surface}");
            // Up over the first item: "three", under "two", goes along.
            let drag = editor.state.borrow().item_drag.unwrap();
            let (_, top) = label(0);
            editor.drag_list_item(drag, x, top - 10.0);
            editor.end_item_drag();
            let moved = [
                item("1.", 0, "two"),
                item("1.", 1, "three"),
                item("2.", 0, "one"),
                item("3.", 0, "four"),
            ];
            assert_eq!(items(editor), moved, "{surface}");
            editor.undo();
            assert_eq!(items(editor)[0], item("1.", 0, "one"), "{surface}");
            // A press beside the labels is for the text.
            assert!(!editor.press_list_label(x + 200.0, y), "{surface}");
        });
    });
}

/// S085, T069, STY-08 and B-126 (B-125-text-panes AC-43 to AC-46): one Copy
/// Style and one Paste Style act on the text, on an object and on cells.
#[test]
fn s085_t069_b126_the_style_of_a_text_goes_to_text_and_to_objects() {
    crate::with_gtk(|| {
        with_words("one two", |editor, surface, id| {
            let say = |what: &str| format!("{what} on a {surface}");
            let weights = || {
                let paragraphs = editor.document().story_paragraphs(Story::TextBox(id));
                [1, 5].map(|at| {
                    let (style, attrs) = paragraphs[0].format_at(at);
                    let document = editor.document();
                    let styles = document.styles();
                    let look = styles.resolve_character(paragraphs[0].style(), style, &attrs);
                    look.weight.is_bold()
                })
            };
            pick(editor, (0, 0), (0, 3));
            editor.set_mark(LetterMark::Bold, true);
            editor.copy_style();
            pick(editor, (0, 4), (0, 7));
            assert!(editor.can_paste_style(), "{}", say("text"));
            changes(editor, &say("to text"), || editor.paste_style());
            assert_eq!(weights(), [true, true], "{}", say("to text"));
            // To the text of a shape selected.
            let shape = shape(editor, NewShape::Rectangle, (60.0, 60.0, 160.0, 120.0));
            editor.edit_text_box(shape, 0, None);
            editor.replace_selection("Typing", "three");
            editor.leave_story(None);
            editor.select_objects(vec![shape]);
            assert!(editor.can_paste_style(), "{}", say("shape"));
            changes(editor, &say("to a shape"), || editor.paste_style());
            let text = editor.document().story_paragraphs(Story::TextBox(shape));
            assert_eq!(text[0].format_at(1).1.weight, Some(FontWeight::BOLD));
            // A line has no text to take it.
            editor.insert_shape(NewShape::Line);
            assert!(!editor.can_paste_style(), "{}", say("line"));
        });
    });
}

#[test]
fn s085_t069_b126_the_style_of_an_object_goes_to_others() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let say = |what: &str| format!("{what} on a {surface}");
            let red = Fill::Color(Rgba::rgb(200, 0, 0));
            let from = shape(editor, NewShape::Rectangle, (40.0, 40.0, 100.0, 60.0));
            editor.style_objects("Look", |style, _| {
                style.fill = Some(red.clone());
                style.stroke = Some(Stroke::new(Rgba::rgb(0, 0, 200), Length::from_points(3)));
                style.opacity = 60;
            });
            editor.edit_text_box(from, 0, None);
            editor.replace_selection("Typing", "Word");
            editor.select_all();
            editor.set_mark(LetterMark::Italic, true);
            editor.leave_story(None);
            editor.select_objects(vec![from]);
            let look = selected(editor).style;
            editor.copy_style();
            let star = shape(editor, NewShape::Star, (180.0, 40.0, 80.0, 80.0));
            editor.edit_text_box(star, 0, None);
            editor.replace_selection("Typing", "Star");
            let line = shape(editor, NewShape::Line, (40.0, 140.0, 90.0, 20.0));
            editor.style_objects("Ends", |style, _| {
                style.stroke.as_mut().unwrap().end = desk_model::LineEnd::Arrow;
            });
            let ends = selected(editor).style.stroke.unwrap().end;
            editor.insert_picture_at(two_colors(), None);
            let picture = last(editor);
            // Several objects, each of its kind, in one step.
            editor.select_objects(vec![star, line, picture]);
            assert!(editor.can_paste_style(), "{}", say("objects"));
            changes(editor, &say("to objects"), || editor.paste_style());
            let document = editor.document();
            let of = |id| document.objects().get(id).unwrap().style.clone();
            assert_eq!(of(star), look, "{}", say("star"));
            assert_eq!(of(line).stroke.unwrap().end, ends, "{}", say("line"));
            assert_eq!((of(line).fill, of(line).opacity), (None, 60));
            assert_eq!((of(picture).fill, of(picture).opacity), (None, 60));
            assert_eq!(of(picture).stroke, look.stroke);
            let text = document.story_paragraphs(Story::TextBox(star));
            assert_eq!(text[0].format_at(1).1.italic, Some(true));
            // The text being edited takes that of its text (D-207).
            let note = shape(editor, NewShape::TextBox, (40.0, 220.0, 120.0, 40.0));
            editor.edit_text_box(note, 0, None);
            editor.select_all();
            assert!(editor.can_paste_style(), "{}", say("text"));
            changes(editor, &say("to text"), || editor.paste_style());
            let text = editor.document().story_paragraphs(Story::TextBox(note));
            assert_eq!(text[0].format_at(1).1.italic, Some(true));
            editor.leave_story(None);
            // One of a group, or of two objects, is not taken: what was
            // copied stays (NS-0312, NS-0316).
            editor.select_objects(vec![star, line]);
            editor.copy_style();
            editor.group_objects();
            editor.copy_style();
            assert!(!editor.can_paste_style(), "{}", say("group"));
            editor.select_objects(vec![picture]);
            assert!(editor.can_paste_style(), "{}", say("picture"));
            editor.lock_objects(true);
            assert!(!editor.can_paste_style(), "{}", say("locked"));
        });
    });
}

#[test]
fn s085_t069_b126_the_style_of_a_cell_goes_to_cells() {
    use desk_model::table::{Area, Border, BorderSet, CellFill};
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let say = |what: &str| format!("{what} on a {surface}");
            editor.insert_table();
            let id = last(editor);
            let line = Some(Border::solid(2000, Rgba::rgb(200, 0, 0)));
            let one = |row, col| Area {
                row,
                col,
                rows: 1,
                cols: 1,
            };
            select_cells(editor, id, (1, 1), (1, 1));
            editor.change_table("Look", |table, _| {
                table.cell_mut(1, 1).style.fill = Some(CellFill::Color(Rgba::rgb(0, 120, 0)));
                let text = &mut table.cell_mut(1, 1).style.text;
                text.change_letters(|letters| letters.weight = Some(FontWeight::BOLD));
                table.set_borders(one(1, 1), BorderSet::All, None);
                table.set_borders(one(1, 1), BorderSet::Bottom, line);
            });
            let look = editor.table_of(id).unwrap().cell(1, 1).style.clone();
            editor.copy_style();
            select_cells(editor, id, (2, 2), (3, 3));
            assert!(editor.can_paste_style(), "{}", say("cells"));
            changes(editor, &say("to cells"), || editor.paste_style());
            let table = editor.table_of(id).unwrap();
            for (row, col) in [(2, 2), (2, 3), (3, 2), (3, 3)] {
                assert_eq!(table.cell(row, col).style, look, "{}", say("cell"));
            }
            assert_eq!((table.h_border(4, 2), table.v_border(3, 2)), (line, None));
            // Not to the whole table, which takes the look of a table.
            editor.select_objects(vec![id]);
            assert!(!editor.can_paste_style(), "{}", say("table"));
            editor.copy_style();
            assert!(!editor.can_paste_table_style(), "{}", say("table"));
            editor.copy_table_style();
            assert!(editor.can_paste_style(), "{}", say("table"));
            // A chart gives its look to a chart.
            editor.insert_chart(desk_model::chart::ChartKind::Column);
            assert!(!editor.can_paste_style(), "{}", say("chart"));
            editor.copy_style();
            assert!(editor.can_paste_chart_style(), "{}", say("chart"));
            let now = editor.current_chart_style();
            editor.apply_chart_style("Orange");
            assert_ne!(editor.current_chart_style(), now);
            changes(editor, &say("to a chart"), || editor.paste_style());
            assert_eq!(editor.current_chart_style(), now);
        });
    });
}

/// S085 and TXT-04: Paste and Match Style gives the text copied the look of
/// the text it goes to, and Paste keeps its own.
#[test]
fn s085_text_is_pasted_with_its_look_or_with_that_of_its_place() {
    crate::with_gtk(|| {
        with_words("one two", |editor, surface, id| {
            let bold_at_the_end = || {
                let text = editor.document().story_paragraphs(Story::TextBox(id));
                let end = text[0].len();
                (
                    end,
                    text[0].format_at(end).1.weight == Some(FontWeight::BOLD),
                )
            };
            pick(editor, (0, 0), (0, 3));
            editor.set_mark(LetterMark::Bold, true);
            editor.copy();
            for (keeps, paste) in [
                (true, TextEditor::paste as fn(&TextEditor)),
                (false, TextEditor::paste_matching_style),
            ] {
                let (end, _) = bold_at_the_end();
                pick(editor, (0, end), (0, end));
                editor.replace_selection("Typing", " ");
                paste(editor);
                crate::optimize::tests::wait(|| bold_at_the_end().0 == end + 4);
                assert_eq!(bold_at_the_end().1, keeps, "{keeps} on a {surface}");
                editor.undo();
                assert_eq!(bold_at_the_end().0, end + 1, "undo on a {surface}");
            }
        });
    });
}

/// What the text typed in a box of each surface is, with whether each part
/// links and wears the style Link.
fn typed_parts(
    editor: &TextEditor,
    id: NodeId,
    text: &str,
) -> Vec<(String, Option<String>, Option<String>)> {
    editor.edit_text_box(id, 0, None);
    editor.select_all();
    editor.replace_selection("Paste", "");
    for c in text.chars() {
        editor.replace_selection("Typing", &c.to_string());
    }
    let document = editor.document();
    let paragraph = document.story_paragraphs(Story::TextBox(id)).remove(0);
    let part = |run: &desk_model::Run| {
        let style = run.style.and_then(|style| document.styles().get(style));
        (
            run.text().to_owned(),
            run.attrs
                .link
                .clone()
                .flatten()
                .map(|link| link.to_string()),
            style.map(|style| style.name().to_owned()),
        )
    };
    paragraph.runs().map(part).collect()
}

/// PS-0077, PS-0078 and NS-0071: each of the two switches alone. NS-0668:
/// the quotes chosen in the lists.
#[test]
fn t144_smart_quotes_and_dashes_are_apart_on_every_surface() {
    crate::with_gtk(|| {
        with_words("a", |editor, surface, id| {
            let typed = |quotes: bool, dashes: bool| {
                let change = |p: &mut crate::preferences::Preferences| {
                    p.smart_quotes = quotes;
                    p.smart_dashes = dashes;
                    p.quotes.double = desk_model::Quotes::DOUBLE[6];
                };
                crate::preferences::with_changed(change, || {
                    typed_parts(editor, id, "\"a\" --").remove(0).0
                })
            };
            assert_eq!(typed(true, false), "»a« --", "on a {surface}");
            assert_eq!(typed(false, true), "\"a\" —", "on a {surface}");
        });
    });
}

/// NS-0663, NS-0664, PS-0080 and PS-2049.
#[test]
fn t154_typed_links_take_their_look_on_every_surface() {
    crate::with_gtk(|| {
        with_words("a", |editor, surface, id| {
            let typed = |phones: bool, look: bool, text: &str| {
                let change = |p: &mut crate::preferences::Preferences| {
                    p.detect_phones = phones;
                    p.link_style = look;
                };
                crate::preferences::with_changed(change, || typed_parts(editor, id, text))
            };
            let part = |text: &str, link: Option<&str>, style: Option<&str>| {
                let owned = |s: Option<&str>| s.map(str::to_owned);
                (text.to_owned(), owned(link), owned(style))
            };
            let web = "https://www.gnome.org";
            assert_eq!(
                typed(false, true, "www.gnome.org or 555-0100 b"),
                [
                    part("www.gnome.org", Some(web), Some("Link")),
                    part(" or 555-0100 b", None, None),
                ],
                "on a {surface}"
            );
            assert_eq!(
                typed(false, false, "www.gnome.org b"),
                [
                    part("www.gnome.org", Some(web), None),
                    part(" b", None, None)
                ],
                "on a {surface}"
            );
            // The number links once it reads as one, and whole at its end.
            assert_eq!(
                typed(true, true, "+1 408 996 1010 b"),
                [
                    part("+1 408 996 1010", Some("tel:+14089961010"), Some("Link")),
                    part(" b", None, None),
                ],
                "on a {surface}"
            );
            // A link of the user takes the look, and loses it with the link.
            typed(false, true, "notes");
            let style = || editor.character_style().is_some();
            editor.select_all();
            changes(editor, "Link", || editor.set_link("https://a.org"));
            assert!(style(), "on a {surface}");
            // Past the end of the link, the text is not of it.
            pick(editor, (0, 5), (0, 5));
            assert!(!style() && editor.has_link(), "on a {surface}");
            changes(editor, "Remove Link", || editor.set_link(""));
            editor.select_all();
            assert!(!style(), "on a {surface}");
        });
    });
}

/// S073, S074, S075, S162, T143, T144 and T145: each correction of the
/// Auto-Correction settings that a typed word takes, and the word as typed
/// with the switches off.
#[test]
fn s162_typed_words_are_corrected_on_every_surface() {
    crate::with_gtk(|| {
        with_words("a", |editor, surface, id| {
            let typed = |on: bool, text: &str| {
                let change = |p: &mut crate::preferences::Preferences| {
                    p.smart_quotes = on;
                    p.smart_dashes = on;
                    p.autocorrect.capitalization = on;
                    p.autocorrect.fractions = on;
                    p.autocorrect.ordinals = on;
                    p.autocorrect.replace = on;
                };
                let parts =
                    crate::preferences::with_changed(change, || typed_parts(editor, id, text));
                parts.into_iter().map(|part| part.0).collect::<String>()
            };
            // Correct Spelling Automatically, with the one suggestion that
            // the dictionary has.
            if desk_lang::speller("en-US").is_some() {
                let change = |p: &mut crate::preferences::Preferences| {
                    p.accept_single_suggestion = true;
                    p.spelling_language = Some("en-US".into());
                };
                let parts = crate::preferences::with_changed(change, || {
                    typed_parts(editor, id, "We acheive ")
                });
                assert_eq!(parts[0].0, "We achieve ", "on a {surface}");
                // Change Back leaves that spelling as it is from then on, still
                // a mistake, until its correction is chosen (D-207).
                pick(editor, (0, 5), (0, 5));
                assert_eq!(editor.correction_here().as_deref(), Some("acheive"));
                editor.change_back("acheive", false);
                let again = || {
                    let typed = || typed_parts(editor, id, "We acheive ").remove(0).0;
                    crate::preferences::with_changed(change, typed)
                };
                assert_eq!(again(), "We acheive ", "on a {surface}");
                assert!(!crate::spelling::is_learned("acheive"));
                pick(editor, (0, 3), (0, 10));
                editor.correct("achieve");
                assert_eq!(again(), "We achieve ", "on a {surface}");
            }
            for (text, corrected) in [
                ("\"A\" 'b' ", "“A” ‘b’ "),
                ("One--two ", "One—two "),
                ("one. two ", "One. Two "),
                ("Add 1/2 cup ", "Add ½ cup "),
                ("The 1st ", "The 1st "),
                ("(c) Desk ", "© Desk "),
            ] {
                assert_eq!(typed(true, text), corrected, "on a {surface}");
                assert_eq!(typed(false, text), text, "on a {surface}");
            }
        });
    });
}

/// PS-1066: the word that Desk corrected offers what was typed, and Never
/// Correct leaves the word from then on.
#[test]
fn s162_a_correction_goes_back_to_what_was_typed_on_every_surface() {
    crate::with_gtk(|| {
        with_words("a", |editor, surface, id| {
            let typed = |text: &str| {
                let change = |p: &mut crate::preferences::Preferences| {
                    p.autocorrect.capitalization = true;
                    p.autocorrect.replace = true;
                };
                crate::preferences::with_changed(change, || typed_parts(editor, id, text));
            };
            let words = || {
                let paragraphs = editor.document().story_paragraphs(Story::TextBox(id));
                paragraphs[0].text()
            };
            typed("Desk (c) one ");
            assert_eq!(words(), "Desk © one ", "on a {surface}");
            pick(editor, (0, 1), (0, 1));
            assert_eq!(editor.correction_here(), None, "on a {surface}");
            // What is selected around the word stays selected.
            pick(editor, (0, 5), (0, 11));
            assert_eq!(editor.correction_here(), None, "on a {surface}");
            pick(editor, (0, 6), (0, 6));
            assert_eq!(editor.correction_here().as_deref(), Some("(c)"));
            editor.change_back("(c)", false);
            assert_eq!(words(), "Desk (c) one ", "on a {surface}");
            pick(editor, (0, 6), (0, 6));
            assert_eq!(editor.correction_here(), None, "on a {surface}");
            editor.undo();
            assert_eq!(words(), "Desk © one ", "on a {surface}");

            typed("one. two (c) ");
            assert_eq!(words(), "One. Two © ", "on a {surface}");
            pick(editor, (0, 7), (0, 7));
            assert_eq!(editor.correction_here().as_deref(), Some("two"));
            editor.change_back("two", true);
            assert_eq!(words(), "One. two © ", "on a {surface}");
            typed("one. two ");
            assert_eq!(words(), "One. two ", "on a {surface}");
            crate::spelling::forget("two");
        });
    });
}

/// S161 and PS-2025: the page finds the mistakes of the words of an object,
/// changes them, and checks them by the language chosen.
#[test]
fn s161_the_spelling_page_corrects_the_words_of_every_surface() {
    let installed = |tag: &str| desk_lang::speller(tag).is_some();
    if !installed("en-US") || !installed("pt-BR") {
        return;
    }
    crate::with_gtk(|| {
        with_words("a", |editor, surface, id| {
            let words = || {
                let paragraphs = editor.document().story_paragraphs(Story::TextBox(id));
                paragraphs[0].text()
            };
            let english = |p: &mut crate::preferences::Preferences| {
                p.spelling_language = Some("en-US".into());
            };
            crate::preferences::with_changed(english, || {
                editor.replace_selection("Paste", "We acheive a janela");
                let own = editor.clone();
                let page =
                    crate::spelling_page::SpellingPage::new(Rc::new(move || Some(own.clone())));
                page.present();
                assert_eq!(page.word(), "achieve", "on a {surface}");
                page.press("Change");
                assert_eq!(words(), "We achieve a janela", "on a {surface}");
                assert!(page.says("janela"), "on a {surface}");
            });
            let portuguese = |p: &mut crate::preferences::Preferences| {
                p.spelling_language = Some("pt-BR".into());
            };
            crate::preferences::with_changed(portuguese, || {
                editor.select_all();
                let (mistake, text) = editor.next_mistake(true, false).unwrap();
                assert_eq!(&text[mistake.range], "We", "on a {surface}");
            });
        });
    });
}

/// PXV-41, NXVI-63, KXVI-26, S080, T148: Vertical Text sets the text of a box and of a
/// shape from top to bottom, on a page, a sheet and a slide, and the cursor,
/// the selection and the keys follow it.
#[test]
fn pxv_41_the_text_of_a_box_is_vertical_on_every_surface() {
    use gdk::{Key, ModifierType as Held};
    crate::with_gtk(|| {
        with_words("One two", |editor, surface, id| {
            let grows = surface != "page";
            let frame = |id| {
                let shown = editor.document().objects().shown(id).unwrap().frame;
                [shown.x, shown.y, shown.width, shown.height].map(Length::to_pt)
            };
            let near = |a: f64, b: f64| (a - b).abs() < 0.1;
            editor.select(Selection::cursor(Spot::new(0, 7)));
            editor.split();
            editor.replace_selection("Typing", "Four");
            editor.leave_story(None);
            editor.select_objects(vec![id]);
            let across = frame(id);
            let of_editor = editor.clone();
            let pane = crate::objects_pane::ObjectGroups::new(
                Rc::new(move || Some(of_editor.clone())),
                crate::preferences::Units::Points,
            );
            let show = || pane.show(editor.object_info().as_ref());
            show();
            assert!(!pane.vertical_text().is_active());
            changes(editor, &format!("Vertical Text on a {surface}"), || {
                pane.vertical_text().set_active(true);
            });
            show();
            assert!(pane.vertical_text().is_active());
            let down = frame(id);
            if grows {
                // A box as tall as its text stands on its side.
                assert!(near(down[3], across[2]), "{down:?} {across:?}");
                assert!(near(down[1], across[1]), "{down:?} {across:?}");
            } else {
                assert_eq!(down, across);
            }

            // The cursor lies across its line, the first at the right.
            editor.edit_text_box(id, 0, None);
            let caret = |at: Spot| {
                editor.select(Selection::cursor(at));
                editor.view.caret().unwrap()
            };
            let (first, second) = (caret(Spot::new(0, 0)), caret(Spot::new(1, 0)));
            assert!(first.width > 0.0 && near(first.top, first.bottom));
            assert!(near(first.top, second.top) && second.x < first.x - 1.0);
            let right = down[0] + down[2];
            assert!(
                (1.0..10.0).contains(&(right - first.x - first.width)),
                "on a {surface}: {first:?} {down:?}"
            );
            // A click finds the spot that the cursor shows.
            for at in [Spot::new(0, 0), Spot::new(0, 5), Spot::new(1, 2)] {
                let caret = caret(at);
                let state = editor.state.borrow();
                let (x, y) = (caret.x + caret.width / 2.0, caret.top);
                let found = crate::text_nav::hit(&state.layout, caret.page, x, y);
                assert_eq!(found, Some(at), "on a {surface}");
            }
            // Down and Up go along the line, and Left to the next one.
            for (from, key, held, to) in [
                ((0, 1), Key::Down, Held::empty(), (0, 2)),
                ((0, 1), Key::Up, Held::empty(), (0, 0)),
                ((0, 0), Key::Left, Held::empty(), (1, 0)),
                ((1, 0), Key::Right, Held::empty(), (0, 0)),
                ((0, 0), Key::Down, Held::CONTROL_MASK, (0, 3)),
                ((1, 2), Key::Home, Held::empty(), (1, 0)),
                ((1, 2), Key::End, Held::empty(), (1, 4)),
            ] {
                editor.select(Selection::cursor(Spot::new(from.0, from.1)));
                assert!(editor.handle_key(key, held));
                let reached = Selection::cursor(Spot::new(to.0, to.1));
                assert_eq!(editor.selection(), reached, "{key:?} on a {surface}");
            }
            // The selection of a word is a stretch down its line.
            pick(editor, (0, 0), (0, 3));
            {
                let state = editor.state.borrow();
                let rects = crate::text_nav::selection_rects(&state.layout, &state.selection);
                let [rect] = rects.as_slice() else {
                    panic!("{rects:?}")
                };
                assert!(
                    rect.laid_out.is_some() && near(rect.x0, first.x) && near(rect.y0, first.top)
                );
                assert!(near(rect.x1, first.x + first.width) && rect.y1 > rect.y0 + 5.0);
                let marks = crate::text_nav::invisibles(state.editor.document(), &state.layout);
                assert!(marks.iter().any(|mark| mark.turn.is_some()));
                // A list item goes between the lines, as they are laid out.
                let turn =
                    crate::text_nav::turn_at(&state.layout, first.page, second.x, second.top);
                let (_, y) = turn.unwrap().laid_out(second.x as f32, second.top as f32);
                let drop = crate::text_nav::list_drop_at(&state.layout, first.page, turn, y.into());
                assert_eq!(drop.unwrap().before, 2);
            }
            // More lines go to the left, and the right side stays.
            editor.select(Selection::cursor(Spot::new(1, 4)));
            editor.split();
            editor.replace_selection("Typing", "Five");
            let wide = frame(id);
            assert_eq!(wide[2] > down[2] + 1.0, grows, "on a {surface}");
            assert!(near(wide[0] + wide[2], right) && near(wide[1], down[1]));
            pick(editor, (1, 0), (1, 4));
            let link = CharAttrs {
                link: Some(Some("https://box.example".into())),
                ..CharAttrs::default()
            };
            editor.set_character_attrs("Link", &link);
            // In a PDF the link stands as its letters do.
            let options = desk_render::PrintOptions::default();
            let (sheets, _) = crate::export::sheets_and_outline(editor, options, None);
            let [link] = sheets[0].1.links.as_slice() else {
                panic!("on a {surface}: {:?}", sheets[0].1.links)
            };
            let (x, y, across, down) = link.rect;
            let [x, y, across, down] = [x, y, across, down].map(f64::from);
            assert!(down > across && x > wide[0] && x + across < wide[0] + wide[2]);
            assert!(y >= wide[1] && y + down <= wide[1] + wide[3]);
            editor.leave_story(None);
            editor.select_objects(vec![id]);
            // Its height is the width of the lines: a lower box has more of
            // them.
            changes(editor, &format!("height on a {surface}"), || {
                editor.set_object("Resize", |o| o.frame.height = Length::from_points(24));
            });
            assert_eq!(frame(id)[2] > wide[2] + 1.0, grows, "on a {surface}");
            assert!(near(frame(id)[0] + frame(id)[2], right));
            editor.undo();
            show();
            changes(editor, &format!("horizontal text on a {surface}"), || {
                pane.vertical_text().set_active(false);
            });
            assert!(near(frame(id)[2], wide[3]) || !grows);

            // A shape keeps its frame, and one with no text takes it later.
            editor.insert_shape(NewShape::Ellipse);
            let oval = last(editor);
            let before = frame(oval);
            editor.set_vertical_text(true);
            assert_eq!(frame(oval), before);
            editor.edit_text_box(oval, 0, None);
            editor.replace_selection("Typing", "Six");
            assert!(editor.view.caret().unwrap().width > 0.0, "on a {surface}");
            editor.leave_story(None);
        });
    });
}

/// B-261, the survey of Pages (PS-0854): Ctrl+Return in the body puts a
/// page break, and in the text of a box it leaves the text.
#[test]
fn b261_ctrl_return_breaks_the_page_of_the_body() {
    use gdk::{Key, ModifierType as Held};
    crate::with_gtk(|| {
        let mut document = Document::new_word_processing();
        document
            .transact("Text", |edit| {
                let start = edit.document().start();
                edit.insert_text(start, "One two").map(|_| ())
            })
            .unwrap();
        let editor = TextEditor::new(&crate::DocumentView::new(), document);
        for key in [Key::Return, Key::KP_Enter] {
            editor.select(Selection::cursor(Spot::new(0, 4)));
            assert!(editor.handle_key(key, Held::CONTROL_MASK));
            let document = editor.document();
            let texts: Vec<_> = document.body().iter().map(|p| p.text()).collect();
            assert_eq!(texts, ["One ", "two"]);
            let broken = |at: usize| {
                let paragraph = document.body().get(at).unwrap();
                paragraph.attrs().page_break_before == Some(true)
            };
            assert_eq!((broken(0), broken(1)), (false, true));
            editor.undo();
            assert_eq!(editor.document().body().len(), 1);
        }
    });
}

/// B-261, the survey of Pages (PS-0057, PS-0217, PS-0385, PS-2028): the
/// commands of the Edit and Format menus over the text of the page and of
/// a box on each surface.
#[test]
fn b261_the_text_is_let_go_turned_and_its_quotes_converted() {
    crate::with_gtk(|| {
        let check = |editor: &TextEditor, surface: &str, text: &dyn Fn() -> String| {
            // Deselect All leaves the cursor where the selection ended.
            editor.select_all();
            editor.deselect_all();
            let end = Selection::cursor(Spot::new(0, text().len()));
            assert_eq!(editor.selection(), end, "on a {surface}");
            // Right to Left, and back.
            editor.select_all();
            for direction in [
                desk_model::Direction::RightToLeft,
                desk_model::Direction::LeftToRight,
            ] {
                editor.set_paragraph_direction(direction);
                let now = editor.format().paragraph.direction;
                assert_eq!(now, direction, "on a {surface}");
            }
            // The quotes of the selection, then of all the text.
            pick(editor, (0, 0), (0, 3));
            editor.convert_quotes();
            assert_eq!(text(), "\u{201c}a\u{201d} \"b\"", "on a {surface}");
        };
        let quoted = "\"a\" \"b\"";
        let document = Document::new_word_processing();
        let editor = TextEditor::new(&DocumentView::new(), document);
        editor.replace_selection("Typing", quoted);
        let body = || editor.document().body().get(0).unwrap().text();
        check(&editor, "page of text", &body);
        editor.deselect_all();
        editor.convert_quotes();
        assert_eq!(body(), "\u{201c}a\u{201d} \u{201c}b\u{201d}");
        with_words(quoted, |editor, surface, id| {
            let text = || {
                let document = editor.document();
                let paragraphs = document.story_paragraphs(Story::TextBox(id));
                paragraphs[0].text()
            };
            check(editor, surface, &text);
        });
    });
}
