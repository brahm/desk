// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Vertical text, of pages (W071) and of boxes and shapes (PXV-41): laid out
//! turned and drawn turned back.

use std::sync::Arc;

use desk_layout::DocumentLayout;
use desk_model::{
    Anchor, CharAttrs, Columns, Document, Editor, Field, Frame, Length, Object, ObjectKind,
    PageSetup, ParaAttrs, Paragraph, Picture, Run, Shape, TextBox,
};
use desk_render::{DisplayList, Item};
use desk_text::TextSystem;

fn document(vertical: bool) -> Document {
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Typing", |edit| {
            edit.insert_text(start, "縦書き。Desk").map(|_| ())
        })
        .unwrap();
    editor
        .edit("Page Setup", |edit| {
            let setup = PageSetup {
                vertical,
                ..*edit.document().page_setup()
            };
            edit.set_page_setup(setup)
        })
        .unwrap();
    editor.document().clone()
}

/// The glyphs of the items, with whether each stands upright: inside a
/// group of its own in the group of the page.
fn glyphs(items: &[Item], upright: bool, out: &mut Vec<(u32, bool, f32, f32)>) {
    for item in items {
        match item {
            Item::Glyphs { glyphs, .. } => {
                out.extend(glyphs.iter().map(|g| (g.id, upright, g.x, g.y)));
            }
            Item::Group {
                items, transform, ..
            } => {
                glyphs(items, transform[1] < 0.0, out);
            }
            _ => {}
        }
    }
}

/// Where a point of the page laid out falls on the paper of vertical
/// text: the page turned a quarter turn clockwise.
fn on_paper(list: &DisplayList, (x, y): (f32, f32)) -> (f32, f32) {
    (list.width - y, x)
}

#[test]
fn w071_a_page_of_vertical_text_turns_onto_its_paper() {
    let mut system = TextSystem::new();
    let across = desk_layout::paginate(&document(false), &mut system);
    let across = DisplayList::from_page(&across, &across.pages[0]);
    let layout = desk_layout::paginate(&document(true), &mut system);
    // Laid out on the paper turned: the lines as long as the paper is
    // tall.
    assert_eq!(layout.setup.width, PageSetup::a4().height);
    let list = DisplayList::from_page(&layout, &layout.pages[0]);
    assert!(list.vertical && !across.vertical);
    assert_eq!((list.width, list.height), (across.width, across.height));
    let [
        Item::Group {
            transform, items, ..
        },
    ] = list.items.as_slice()
    else {
        panic!("{:?}", list.items);
    };
    assert_eq!(*transform, [0.0, 1.0, -1.0, 0.0, list.width, 0.0]);

    let mut turned = Vec::new();
    glyphs(items, false, &mut turned);
    let mut flat = Vec::new();
    glyphs(&across.items, false, &mut flat);
    assert_eq!(turned.len(), flat.len());
    // The kana and kanji stand, "Desk" turns with the line.
    let standing: Vec<bool> = turned.iter().map(|g| g.1).collect();
    assert_eq!(
        standing,
        [true, true, true, true, false, false, false, false]
    );
    // The full stop takes its vertical form, at the top right of its
    // cell; the kanji keep theirs. Only a font of Japanese has them: the
    // fonts of the CI have none, and draw the kana as boxes.
    assert_eq!(turned[0].0, flat[0].0);
    if flat[0].0 != 0 {
        assert_ne!(turned[3].0, flat[3].0);
    }
    // The first line runs down the right of the paper, inside its
    // margin: "Desk", turned, from where the laid out line puts it.
    let (x, y) = on_paper(&list, (turned[4].2, turned[4].3));
    assert!(x > list.width - 72.0 - 20.0 && x < list.width - 72.0, "{x}");
    // Along it, as far down as the line across has it from the left
    // (the kana are as wide as the font that draws them makes them).
    assert!((y - flat[4].2).abs() < 0.01, "{y} {}", flat[4].2);
    // An upright glyph, turned back by its own group, has the middle of
    // its em box where the turned line has it.
    let (gx, gy) = (turned[0].2, turned[0].3);
    let size = 12.0;
    let middle = (gy - 0.38 * size, -gx - 0.5 * size);
    assert!((middle.0 - (72.0 + 0.5 * size)).abs() < 0.01, "{middle:?}");
}

#[test]
fn w071_the_links_of_a_printed_page_of_vertical_text_turn_with_it() {
    let mut system = TextSystem::new();
    let layout = desk_layout::paginate(&document(true), &mut system);
    // A link over the first four letters of the line laid out, and a
    // place a link goes to at its start.
    let printed = desk_render::Printed {
        links: vec![desk_render::PrintedLink {
            page: 0,
            paragraph: 0,
            rect: (72.0, 72.0, 120.0, 90.0),
            target: desk_render::LinkTarget::Uri("https://example.com".into()),
        }],
        destinations: vec![desk_render::PrintedDestination {
            page: 0,
            name: "start".into(),
            at: (72.0, 72.0),
        }],
        ..desk_render::Printed::default()
    };
    let sheets = desk_render::sheets(
        &layout,
        &printed,
        desk_render::PrintOptions::default(),
        &mut system,
    );
    let sheet = &sheets[0];
    assert!(sheet.vertical);
    let paper = sheet.width;
    // On the paper, the link runs down the right margin: as wide as the
    // line is tall, as tall as the four letters are wide.
    assert_eq!(sheet.links[0].rect, (paper - 90.0, 72.0, 18.0, 48.0));
    assert_eq!(sheet.destinations[0].1, (paper - 72.0, 72.0));
}

/// A page layout document with some objects on its page.
fn page_with(objects: impl FnOnce(&mut desk_model::Edit) -> Vec<Object>) -> DocumentLayout {
    let mut editor = Editor::new(Document::new_page_layout());
    editor
        .edit("Objects", |edit| {
            for object in objects(edit) {
                edit.add_object(object)?;
            }
            Ok(())
        })
        .unwrap();
    desk_layout::paginate(editor.document(), &mut TextSystem::new())
}

/// A box with vertical text, 60 points wide and 100 high.
fn vertical_box(edit: &mut desk_model::Edit, kind: Option<Shape>, text: &str) -> Object {
    let style = edit.document().styles().default_paragraph();
    let runs = [Run::new(text)];
    let paragraph = Paragraph::from_runs(edit.new_id(), style, ParaAttrs::default(), runs).unwrap();
    let mut inside = TextBox::new(Arc::from([paragraph]), Length::from_points(4));
    inside.top_to_bottom = true;
    let frame = Frame::from_pt(200.0, 100.0, 60.0, 100.0);
    match kind {
        None => Object::new(edit.new_id(), ObjectKind::TextBox(inside), frame),
        Some(shape) => {
            let mut object = Object::new(edit.new_id(), ObjectKind::Shape(shape), frame);
            object.text = Some(inside);
            object
        }
    }
}

/// PXV-41: the text of a box and of a shape runs from top to bottom, its
/// lines from the right to the left, with the Latin letters on their side.
#[test]
fn pxv_41_the_text_of_a_box_runs_from_top_to_bottom() {
    let text = "縦書き Desk 縦書きの文章 縦書き";
    for shape in [None, Some(Shape::Rectangle), Some(Shape::Ellipse)] {
        let layout = page_with(|edit| vec![vertical_box(edit, shape.clone(), text)]);
        let placed = &layout.pages[0].objects[0];
        assert!(placed.lines.len() > 1 && placed.is_turned(), "{shape:?}");
        let frames: Vec<_> = placed
            .lines
            .iter()
            .map(|line| {
                let (left, width) = (line.origin.0 + line.line.x, line.line.width);
                line.on_page((left, line.top(), left + width, line.bottom()))
            })
            .collect();
        for (left, top, right, bottom) in &frames {
            assert!(*left >= 199.5 && *right <= 260.5, "{shape:?} {frames:?}");
            assert!(*top >= 99.5 && *bottom <= 200.5, "{shape:?} {frames:?}");
        }
        assert!(frames.windows(2).all(|w| w[1].2 <= w[0].0 + 0.5));
        // A point of the page goes to the lines and comes back.
        let turn = placed.lines[0].turn.unwrap();
        let (x, y) = turn.laid_out(230.0, 150.0);
        assert_eq!(turn.on_page(x, y), (230.0, 150.0));

        let list = DisplayList::from_page(&layout, &layout.pages[0]);
        assert!(!list.vertical);
        let mut found = Vec::new();
        glyphs(&list.items, false, &mut found);
        // The Japanese letters stand and the Latin ones do not.
        assert!(found.iter().any(|g| g.1) && found.iter().any(|g| !g.1));
    }
}

/// PXV-41: linked boxes go on from one to the other with the text of the
/// first, and an object in vertical text stays upright in its line.
#[test]
fn pxv_41_linked_boxes_and_objects_in_the_lines_of_vertical_text() {
    let text = "縦書きの文章。".repeat(12);
    let layout = page_with(|edit| {
        let mut first = vertical_box(edit, None, &text);
        let mut second = vertical_box(edit, None, "");
        second.frame.x = Length::from_points(300);
        let ObjectKind::TextBox(inside) = &mut second.kind else {
            unreachable!()
        };
        inside.top_to_bottom = false;
        let ObjectKind::TextBox(inside) = &mut first.kind else {
            unreachable!()
        };
        inside.next = Some(second.id);
        vec![second, first]
    });
    let boxes = &layout.pages[0].objects;
    assert!(boxes.iter().all(|placed| placed.is_turned()), "{boxes:?}");

    let image = Picture::from_svg(b"<svg/>".to_vec(), 20.0, 10.0).unwrap();
    let layout = page_with(|edit| {
        let mut holder = vertical_box(edit, None, "縦\u{fffc}書");
        let mut picture = Object::new(
            edit.new_id(),
            ObjectKind::Image(image),
            Frame::from_pt(0.0, 0.0, 20.0, 10.0),
        );
        picture.anchor = Anchor::InText;
        let ObjectKind::TextBox(inside) = &mut holder.kind else {
            unreachable!()
        };
        let style = edit.document().styles().default_paragraph();
        let runs = [
            Run::new("縦"),
            Run::with_attrs(
                "\u{fffc}",
                None,
                CharAttrs {
                    field: Some(Some(Field::ObjectMark { object: picture.id })),
                    ..CharAttrs::default()
                },
            ),
            Run::new("書"),
        ];
        let paragraph = Paragraph::from_runs(edit.new_id(), style, ParaAttrs::default(), runs);
        inside.paragraphs = Arc::from([paragraph.unwrap()]);
        vec![picture, holder]
    });
    let placed = (layout.pages[0].objects.iter())
        .find(|placed| !placed.lines.is_empty())
        .unwrap();
    let [inner] = placed.inline.as_slice() else {
        panic!("{:?}", placed.inline);
    };
    assert_eq!((inner.width, inner.height), (20.0, 10.0));
    assert!(inner.x >= 200.0 && inner.x + 20.0 <= 260.0, "{}", inner.x);
    // Below the letter before it, and the next one is below the picture.
    assert!(inner.y > 110.0 && placed.shows_inline(inner), "{}", inner.y);
    let line = &placed.lines[0];
    let at = |offset| line.turn.unwrap().on_page(line.line.caret_x(offset), 0.0).1;
    assert!((at(6) - at(3) - 10.0).abs() < 0.1);
}

/// PXV-41: the columns of vertical text share the height of its box, one
/// under the other.
#[test]
fn pxv_41_columns_of_vertical_text_are_one_under_the_other() {
    let layout = page_with(|edit| {
        let mut holder = vertical_box(edit, None, &"縦書き".repeat(12));
        assert_eq!(holder.text_width(), 92.0);
        let ObjectKind::TextBox(inside) = &mut holder.kind else {
            unreachable!()
        };
        inside.columns = Columns::equal(2, 0);
        vec![holder]
    });
    let lines = &layout.pages[0].objects[0].lines;
    assert!(lines.iter().all(|line| line.line.width <= 46.5));
    let start = |line: &desk_layout::PlacedLine| {
        line.on_page((line.origin.0, line.top(), line.origin.0, line.bottom()))
    };
    // The first starts at the top right corner, and the second below it.
    let (first, last) = (start(&lines[0]), start(lines.last().unwrap()));
    assert!((first.1 - 104.0).abs() < 0.1, "{first:?}");
    assert!((last.1 - 150.0).abs() < 0.1, "{last:?}");
}
