// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the screen reader is told as the cursor moves: the comment and
//! the tracked changes it comes into, as VoiceOver finds them with its
//! rotor in Pages (W163).

use desk_model::{ChangeKind, Document, NodeId};
use gtk::prelude::*;

use super::TextEditor;
use crate::i18n::tr;

/// The comment and the changes at the cursor, which were told last.
pub(super) type Spoken = (Option<NodeId>, Vec<NodeId>);

/// What a screen reader says of a comment and of tracked changes that the
/// cursor comes into.
pub(crate) fn review_speech(
    document: &Document,
    comment: Option<NodeId>,
    changes: &[NodeId],
) -> String {
    let mut parts = Vec::new();
    if let Some(comment) = comment.and_then(|id| document.comments().get(id)) {
        let mut said = tr("Comment by %s").replace("%s", &comment.author);
        if !comment.text.trim().is_empty() {
            said.push_str(": ");
            said.push_str(comment.text.trim());
        }
        if !comment.replies.is_empty() {
            said.push_str(", ");
            said.push_str(&tr("%d replies").replace("%d", &comment.replies.len().to_string()));
        }
        parts.push(said);
    }
    for change in changes.iter().filter_map(|id| document.changes().get(*id)) {
        let kind = match change.kind {
            ChangeKind::Insertion => tr("Inserted by %s"),
            ChangeKind::Deletion => tr("Deleted by %s"),
            ChangeKind::Format => tr("Formatted by %s"),
            ChangeKind::Placement => tr("Moved by %s"),
            ChangeKind::Cell => tr("Cell changed by %s"),
        };
        parts.push(kind.replace("%s", &change.author));
    }
    parts.join(". ")
}

impl TextEditor {
    /// Tells the screen reader of the comment and the tracked changes the
    /// cursor has come into, once each time it comes into them (W163).
    pub(super) fn speak_review_marks(&self) {
        if self.has_selected_objects() {
            return;
        }
        let comment = self.comment_at_cursor();
        let changes = self.changes_at_selection();
        let spoken: Spoken = (comment, changes);
        if self.state.borrow().spoken == spoken {
            return;
        }
        let said = {
            let state = self.state.borrow();
            review_speech(Self::main_document(&state), spoken.0, &spoken.1)
        };
        self.state.borrow_mut().spoken = spoken;
        if !said.is_empty() {
            self.view
                .area()
                .announce(&said, gtk::AccessibleAnnouncementPriority::Medium);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::{Editor, Position};

    #[test]
    fn w163_a_comment_and_a_change_are_said_with_their_authors() {
        let mut editor = Editor::new(Document::new_word_processing());
        let start = editor.document().start();
        editor
            .edit("Typing", |edit| {
                edit.insert_text(start, "one two").map(|_| ())
            })
            .unwrap();
        let at = |offset| Position::new(start.paragraph, offset);
        editor
            .edit("Comment", |edit| {
                edit.add_comment(
                    at(0),
                    at(3),
                    desk_model::Comment {
                        id: NodeId::new(1).unwrap(),
                        author: "Ana".into(),
                        date: None,
                        text: "Check this".into(),
                        replies: std::sync::Arc::new([]),
                    },
                )
                .map(|_| ())
            })
            .unwrap();
        let document = editor.document().clone();
        let comment = document.comments().iter().next().map(|c| c.id);
        let said = review_speech(&document, comment, &[]);
        assert_eq!(said, "Comment by Ana: Check this");
        assert_eq!(review_speech(&document, None, &[]), "");
    }
}
