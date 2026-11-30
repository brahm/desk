// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Pages of vertical text (W071): laid out turned and drawn turned back.

use desk_model::{Document, Editor, PageSetup};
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
    let ((x, y, w, h), _) = &sheet.links[0];
    assert_eq!((*x, *y, *w, *h), (paper - 90.0, 72.0, 18.0, 48.0));
    assert_eq!(sheet.destinations[0].1, (paper - 72.0, 72.0));
}
