// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The direction of paragraphs (W071).

use desk_model::{Alignment, Direction, Document, Editor, ParaAttrs, Position};

fn resolved(editor: &Editor, index: usize) -> desk_model::ParaFormat {
    let doc = editor.document();
    let p = doc.body().get(index).unwrap();
    doc.styles().resolve_paragraph(p.style(), p.attrs())
}

#[test]
fn w071_reversing_the_direction_mirrors_each_alignment() {
    let mut editor = Editor::new(Document::new_word_processing());
    let start = editor.document().start();
    editor
        .edit("Setup", |edit| edit.insert_text(start, "one\ntwo\nthree"))
        .unwrap();
    let id = |i: usize| editor.document().body().get(i).unwrap().id();
    let (first, second, third) = (id(0), id(1), id(2));
    editor
        .edit("Align", |edit| {
            for (p, alignment) in [(second, Alignment::Center), (third, Alignment::Right)] {
                let at = Position::new(p, 0);
                edit.set_paragraph_attrs(
                    at,
                    at,
                    &ParaAttrs {
                        alignment: Some(alignment),
                        ..ParaAttrs::default()
                    },
                )?;
            }
            Ok(())
        })
        .unwrap();
    // Each paragraph keeps its own alignment, on the other side.
    let (a, b) = (Position::new(first, 0), Position::new(third, 0));
    editor
        .edit("Text Direction", |edit| {
            edit.set_paragraph_direction(a, b, Direction::RightToLeft)
        })
        .unwrap();
    let alignments: Vec<_> = (0..3).map(|i| resolved(&editor, i).alignment).collect();
    assert_eq!(
        alignments,
        [Alignment::Right, Alignment::Center, Alignment::Left]
    );
    assert!((0..3).all(|i| resolved(&editor, i).direction.is_rtl()));
    // A paragraph already in the direction is left as it is.
    editor
        .edit("Text Direction", |edit| {
            edit.set_paragraph_direction(a, a, Direction::RightToLeft)
        })
        .unwrap();
    assert_eq!(resolved(&editor, 0).alignment, Alignment::Right);
    // And back.
    editor
        .edit("Text Direction", |edit| {
            edit.set_paragraph_direction(a, b, Direction::LeftToRight)
        })
        .unwrap();
    let alignments: Vec<_> = (0..3).map(|i| resolved(&editor, i).alignment).collect();
    assert_eq!(
        alignments,
        [Alignment::Left, Alignment::Center, Alignment::Right]
    );
}
