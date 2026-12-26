// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Objects pasted in cells on a page, a sheet and a slide
//! (T082-objects-in-cells).

use desk_model::table::{CellFill, CellText, Content};
use desk_model::{ImageFill, NodeId, Picture, Rgba};

use super::TextEditor;
use super::cell_typing::tests::{cell, with_table, write};
use super::object_inserts::NewShape;
use super::surfaces_test::{changes, last, select_cells};

fn text(editor: &TextEditor, id: NodeId, at: (u32, u32)) -> String {
    match cell(editor, id, at.0, at.1).content {
        Content::Text(text) => text.plain(),
        _ => String::new(),
    }
}

/// The picture that fills a cell, all of it in sight.
fn picture(editor: &TextEditor, id: NodeId, at: (u32, u32)) -> Option<Picture> {
    match editor.table_of(id).unwrap().cell_fill(at.0, at.1) {
        Some(CellFill::Image {
            picture,
            mode: ImageFill::ScaleToFit,
            tint: None,
        }) => Some(picture),
        _ => None,
    }
}

fn held(editor: &TextEditor, id: NodeId) -> usize {
    let table = editor.object_by_id(id);
    editor.document().objects_in_texts_of(&[table]).len()
}

/// The pixels of a picture: the width, the height, and the color in the
/// middle, each part times its opacity.
fn middle(picture: &Picture) -> (i32, i32, [u8; 4]) {
    let mut surface = desk_render::picture_surface(picture).unwrap();
    let (width, height, stride) = (surface.width(), surface.height(), surface.stride());
    let at = (height / 2 * stride + width / 2 * 4) as usize;
    let data = surface.data().unwrap();
    (width, height, data[at..at + 4].try_into().unwrap())
}

fn a_picture() -> Picture {
    let pixels = gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 40, 20);
    let pixels = pixels.unwrap();
    pixels.fill(0x2060_a0ff);
    Picture::from_png(pixels.save_to_bufferv("png", &[]).unwrap()).unwrap()
}

/// T082 AC-1, T082 AC-2, T082 AC-3, T082 AC-6 and T082 AC-8: an object fills the cells
/// on a sheet and on a slide, behind their text, and goes in the cell on a page.
#[test]
fn t082_nxvi_27_an_object_pasted_fills_the_cells() {
    with_table(|editor, id| {
        let surface = if editor.is_spreadsheet() {
            "sheet"
        } else {
            "other"
        };
        write(editor, "Behind");
        editor.insert_shape(NewShape::Rectangle);
        editor.set_object("Fill", |object| {
            object.style.fill = Some(desk_model::Fill::Color(Rgba::rgb(200, 30, 40)));
        });
        editor.copy();
        editor.select_cell(id, (1, 1));
        changes(editor, surface, || editor.paste());
        assert_eq!(text(editor, id, (1, 1)), "Behind");
        if editor.cells_hold_objects() {
            assert_eq!(held(editor, id), 1);
            assert!(picture(editor, id, (1, 1)).is_none());
            return;
        }
        assert_eq!(held(editor, id), 0);
        let (width, height, color) = middle(&picture(editor, id, (1, 1)).unwrap());
        assert_eq!(color, [40, 30, 200, 255], "{surface}");
        assert!(width.max(height) >= 800, "{width} x {height}");
        // Every cell selected takes it.
        select_cells(editor, id, (2, 1), (3, 2));
        editor.paste();
        for at in [(2, 1), (2, 2), (3, 1), (3, 2)] {
            assert!(picture(editor, id, at).is_some(), "{surface}");
        }
        // From the text of a cell too, which keeps it.
        editor.select_cell(id, (4, 1));
        write(editor, "Typed");
        editor.paste();
        assert!(!editor.types_in_cell());
        assert_eq!(text(editor, id, (4, 1)), "Typed");
        assert!(picture(editor, id, (4, 1)).is_some(), "{surface}");
        // No Fill takes the picture away, and the text stays.
        editor.set_cell_fill(Some(desk_model::Fill::NOTHING));
        assert!(picture(editor, id, (4, 1)).is_none(), "{surface}");
        assert_eq!(text(editor, id, (4, 1)), "Typed");
    });
}

/// T082 AC-4: a shape with text leaves its text alone in the cell.
#[test]
fn t082_nxvi_27_a_shape_with_text_pastes_its_text_alone() {
    with_table(|editor, id| {
        editor.insert_shape(NewShape::Rectangle);
        let shape = last(editor);
        editor.edit_text_box(shape, 0, None);
        editor.replace_selection("Typing", "Two\nlines");
        editor.leave_story(None);
        editor.select_objects(vec![shape]);
        editor.copy();
        editor.select_cell(id, (1, 1));
        write(editor, "Before");
        editor.leave_story(None);
        editor.select_cell(id, (1, 1));
        editor.paste();
        editor.leave_story(None);
        assert_eq!(text(editor, id, (1, 1)), "Two\nlines");
        assert_eq!(text(editor, id, (2, 1)), "");
        assert!(picture(editor, id, (1, 1)).is_none());
        assert_eq!(held(editor, id), 0);
        // At the cursor of a cell, a page takes the shape with its text.
        editor.select_cell(id, (2, 1));
        write(editor, "At ");
        editor.paste();
        editor.leave_story(None);
        let (kept, objects) = match editor.cells_hold_objects() {
            true => ("At ", 1),
            false => ("At Two\nlines", 0),
        };
        assert_eq!(text(editor, id, (2, 1)), kept);
        assert_eq!(held(editor, id), objects);
    });
}

/// T082 AC-2 and T082 AC-5: an image goes as it is, and one turned, a chart
/// and several objects go as they are drawn.
#[test]
fn t082_nxvi_27_the_picture_is_what_the_objects_show() {
    with_table(|editor, id| {
        if editor.cells_hold_objects() {
            return;
        }
        let paste = |at| {
            editor.copy();
            editor.select_cell(id, at);
            editor.paste();
            picture(editor, id, at).unwrap()
        };
        editor.insert_picture_at(a_picture(), None);
        editor.set_object("Style", |object| object.style = Default::default());
        let image = last(editor);
        assert_eq!(paste((1, 1)), a_picture());
        editor.select_objects(vec![image]);
        editor.set_object("Rotate", |object| object.rotation = 9_000);
        let (width, height, color) = middle(&paste((1, 2)));
        assert!(height > width * 19 / 10 && height < width * 21 / 10);
        assert_eq!(color, [0xa0, 0x60, 0x20, 255]);
        // A line has no height of its own, and shows as thick as it is.
        editor.insert_shape(NewShape::Line);
        let line = last(editor);
        let (width, height, _) = middle(&paste((2, 1)));
        assert!(width > 1 && height >= 1);
        editor.insert_chart(desk_model::chart::ChartKind::Column);
        let (width, height, _) = middle(&paste((2, 2)));
        assert!(width.min(height) > 100);
        editor.select_objects(vec![image, line]);
        let both = middle(&paste((3, 1)));
        assert!(both.0 > 1 && both.1 > 1);
    });
}

/// T082 AC-7: a picture of another program goes in the cells too.
#[test]
fn t082_a_picture_of_another_program_goes_in_the_cells() {
    with_table(|editor, id| {
        editor.select_cell(id, (1, 1));
        editor.paste_picture_in_cells(a_picture());
        match editor.cells_hold_objects() {
            true => assert_eq!(held(editor, id), 1),
            false => assert_eq!(picture(editor, id, (1, 1)), Some(a_picture())),
        }
    });
}
