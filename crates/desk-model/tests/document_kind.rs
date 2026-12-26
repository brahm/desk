// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! W017: a word processing document converted to a page layout document,
//! and back.

use desk_model::{
    Anchor, Document, Editor, Frame, Length, Object, ObjectKind, Op, PlacedOnPage, Shape,
    TextSettings, Tracking,
};

fn shape(document: &mut Document, anchor: Anchor) -> Object {
    let mut object = Object::new(
        document.new_id(),
        ObjectKind::Shape(Shape::Rectangle),
        Frame::from_pt(10.0, 20.0, 100.0, 50.0),
    );
    object.anchor = anchor;
    object
}

#[test]
fn w017_a_document_converts_to_page_layout_and_back() {
    let mut document = Document::new_word_processing();
    let first = document.body().get(0).unwrap().id();
    let moving = shape(
        &mut document,
        Anchor::Paragraph(first, desk_model::Pin::START),
    );
    let fixed = shape(&mut document, Anchor::Page(1));
    let lost = shape(
        &mut document,
        Anchor::Paragraph(first, desk_model::Pin::START),
    );
    let (moving_id, fixed_id, lost_id) = (moving.id, fixed.id, lost.id);
    for (index, object) in [moving, fixed, lost].into_iter().enumerate() {
        document.apply(Op::InsertObject { index, object }).unwrap();
    }
    let mut editor = Editor::new(document);
    editor
        .edit("Type", |edit| {
            let at = edit.document().start();
            edit.insert_text(at, "Body text\nmore").map(|_| ())
        })
        .unwrap();
    editor.set_author("Ana");
    let settings = TextSettings {
        tracking: Tracking::On,
        ..editor.document().text_settings().clone()
    };
    editor
        .edit("Track Changes", |edit| edit.set_text_settings(settings))
        .unwrap();
    editor
        .edit("Convert to Page Layout", |edit| {
            edit.convert_to_page_layout(
                2,
                &[PlacedOnPage {
                    object: moving_id,
                    page: 0,
                    x: 72.0,
                    y: 300.0,
                }],
            )
        })
        .unwrap();
    let document = editor.document();
    assert!(document.page_setup().is_page_layout());
    assert_eq!(document.page_setup().layout_pages, Some(2));
    // The body is gone, even with changes tracked.
    assert_eq!(document.body().len(), 1);
    assert_eq!(document.body().get(0).unwrap().text(), "");
    let moved = document.objects().get(moving_id).unwrap();
    assert_eq!(moved.anchor, Anchor::Page(0));
    assert_eq!(moved.frame.y, Length::from_pt(300.0));
    assert_eq!(
        document.objects().get(fixed_id).unwrap().anchor,
        Anchor::Page(1)
    );
    assert!(document.objects().get(lost_id).is_none());

    // And back, with Document Body: the objects stay on their pages.
    editor
        .edit("Document Body", |edit| edit.convert_to_word_processing())
        .unwrap();
    let document = editor.document();
    assert!(!document.page_setup().is_page_layout());
    assert_eq!(
        document.objects().get(fixed_id).unwrap().anchor,
        Anchor::Page(1)
    );
    // One undo each.
    editor.undo().unwrap();
    assert!(editor.document().page_setup().is_page_layout());
    editor.undo().unwrap();
    assert_eq!(editor.document().body().get(0).unwrap().text(), "Body text");
}
