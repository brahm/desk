// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! W027 and DOC-17: a locked document takes no edits until it is
//! unlocked.

use desk_model::{Document, Editor, ModelError};

#[test]
fn doc_17_a_locked_document_takes_no_edit_undo_or_redo() {
    let mut editor = Editor::new(Document::new_word_processing());
    editor
        .edit("Typing", |edit| {
            let start = edit.document().start();
            edit.insert_text(start, "One").map(|_| ())
        })
        .unwrap();
    editor.set_locked(true);
    assert!(editor.document().is_locked());
    let typed = editor.edit("Typing", |edit| {
        let start = edit.document().start();
        edit.insert_text(start, "Two").map(|_| ())
    });
    assert!(matches!(typed, Err(ModelError::Locked)));
    assert!(matches!(
        editor.edit_continuing("Typing", |_| Ok(())),
        Err(ModelError::Locked)
    ));
    assert!(matches!(editor.undo(), Err(ModelError::Locked)));
    assert!(matches!(editor.redo(), Err(ModelError::Locked)));
    assert_eq!(editor.document().body().get(0).unwrap().text(), "One");
    // Locking is not an edit: Undo has only the typing to take back.
    editor.set_locked(false);
    assert!(editor.undo().unwrap());
    assert_eq!(editor.document().body().get(0).unwrap().text(), "");
    assert!(!editor.undo().unwrap());
}
