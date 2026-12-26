// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Documents made to make Desk do far more work than their size, found by
//! the security audit of phase C3.

use std::time::{Duration, Instant};

use desk_layout::paginate;
use desk_model::{
    Anchor, Document, Edit, Frame, Length, ModelError, Object, ObjectKind, ParaAttrs, Paragraph,
    Pin, Run, Shape, TextBox, Wrap,
};
use desk_text::TextSystem;

/// How long the layout of a document made by `make` takes.
fn laying_out(make: impl FnOnce(&mut Edit) -> Result<(), ModelError>) -> Duration {
    let mut document = Document::new_word_processing();
    document.transact("Make", make).unwrap();
    let started = Instant::now();
    paginate(&document, &mut TextSystem::new());
    started.elapsed()
}

fn assert_in_step(few: Duration, many: Duration, times: u32) {
    assert!(
        many < few * times + Duration::from_secs(1),
        "{many:?} against {few:?}"
    );
}

/// S-036: the text goes around the objects pinned in one paragraph without
/// being laid out again for each of thousands.
#[test]
fn s036_many_objects_pinned_in_one_paragraph_lay_out_in_time() {
    let laid = |n: usize| {
        laying_out(|edit| {
            let start = edit.document().start();
            edit.insert_text(start, &"some words to go around. ".repeat(400))?;
            for i in 0..n {
                let frame = Frame::from_pt((i % 40) as f64 * 10.0, 0.0, 8.0, 8.0);
                let shape = ObjectKind::Shape(Shape::Rectangle);
                let mut object = Object::new(edit.new_id(), shape, frame);
                object.wrap = Wrap::Both;
                let pin = Pin {
                    at: 1 + (i * 7 % 9000) as u32,
                    down: Length::ZERO,
                };
                object.anchor = Anchor::Paragraph(start.paragraph, pin);
                edit.add_object(object)?;
            }
            Ok(())
        })
    };
    assert_in_step(laid(100), laid(1000), 10);
}

/// S-034: the text of each box finds the room that the boxes over it leave
/// without asking all of them again at each point down the page.
#[test]
fn s034_many_boxes_over_each_other_lay_out_in_time() {
    let laid = |n: usize| {
        laying_out(|edit| {
            let start = edit.document().start();
            let body = edit.document().paragraph(start.paragraph)?.style();
            for i in 0..n {
                let words = (0..20).map(|_| {
                    let run = Run::new("a b c d e f");
                    Paragraph::from_runs(edit.new_id(), body, ParaAttrs::default(), [run])
                });
                let words: Result<Vec<Paragraph>, ModelError> = words.collect();
                let text = TextBox::new(words?.into(), Length::ZERO);
                let frame = Frame::from_pt(28.3, i as f64, 425.2, 141.7);
                let mut object = Object::new(edit.new_id(), ObjectKind::TextBox(text), frame);
                object.wrap = Wrap::Both;
                edit.add_object(object)?;
            }
            Ok(())
        })
    };
    assert_in_step(laid(20), laid(200), 30);
}
