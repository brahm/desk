// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tests of Copy as PDF of a chart, by the ids of the criteria of
//! C5-chart-commands.

use std::time::{Duration, Instant};

use desk_model::chart::ChartKind;
use desk_model::{Anchor, Document, Object, ObjectKind, Story};
use gtk::glib;
use gtk::prelude::*;

use super::TextEditor;
use super::object_inserts::NewShape;
use super::surfaces_test::{changes, last, on_every_surface};
use crate::view::DocumentView;

/// Pastes, and waits for the picture that the clipboard gives.
fn paste(editor: &TextEditor) -> Object {
    let count = || editor.document().objects().iter().count();
    let (before, end) = (count(), Instant::now() + Duration::from_secs(20));
    editor.paste();
    while count() == before && Instant::now() < end {
        glib::MainContext::default().iteration(false);
    }
    assert_eq!(count(), before + 1, "nothing came");
    editor
        .document()
        .objects()
        .get(last(editor))
        .unwrap()
        .clone()
}

fn is_pdf(object: &Object) -> bool {
    match &object.kind {
        ObjectKind::Image(picture) => picture.data().starts_with(b"%PDF-"),
        _ => false,
    }
}

/// AC-7 to AC-9.
#[test]
fn b304_a_chart_copied_as_pdf_is_pasted_as_a_picture_as_large() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            editor.insert_chart(ChartKind::Column);
            let chart = editor.object_by_id(last(editor));
            // What was copied before does not come back.
            editor.copy();
            // It changes nothing, and a locked chart is copied too.
            editor.lock_objects(true);
            let before = editor.undo_name();
            editor.copy_chart_as_pdf();
            assert_eq!(editor.undo_name(), before);
            let formats = editor.view.area().clipboard().formats();
            for media_type in ["application/pdf", "image/png"] {
                assert!(formats.contain_mime_type(media_type), "{media_type}");
            }
            editor.lock_objects(false);
            editor.select_objects(Vec::new());
            changes(editor, &format!("the picture on a {surface}"), || {
                let picture = paste(editor);
                assert!(is_pdf(&picture), "{surface}");
                let (got, wanted) = (picture.frame, chart.frame);
                let near = |a: f64, b: f64| (a - b).abs() <= 1.0;
                assert!(near(got.width.to_pt(), wanted.width.to_pt()), "{surface}");
                assert!(near(got.height.to_pt(), wanted.height.to_pt()), "{surface}");
                assert_eq!(editor.selected_objects(), [picture.id], "{surface}");
            });
            // In the text of a box it goes in its line.
            editor.insert_shape(NewShape::TextBox);
            let id = last(editor);
            editor.enter_story(Story::TextBox(id), 0, None);
            assert_eq!(paste(editor).anchor, Anchor::InText, "{surface}");
        });

        // In a letter it goes in the text, at the cursor.
        let editor = TextEditor::new(&DocumentView::new(), Document::new_word_processing());
        editor.insert_chart(ChartKind::Pie);
        editor.copy_chart_as_pdf();
        editor.select_objects(Vec::new());
        let picture = paste(&editor);
        assert!(is_pdf(&picture));
        assert_eq!(picture.anchor, Anchor::InText);
    });
}
