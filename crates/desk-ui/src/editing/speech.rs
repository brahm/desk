// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the screen reader is told as the cursor moves: the comment and
//! the tracked changes it comes into, as VoiceOver finds them with its
//! rotor in Pages (W163).

use desk_model::{ChangeKind, Document, NodeId};
use gtk::prelude::*;

use super::TextEditor;
use crate::i18n::{n_, tr, trn};

/// Has the screen reader say something. With no accessibility bus, as in a
/// session without D-Bus, GTK 4.24 gives its widgets a context made for tests,
/// and crashes when it is told to speak (B-307).
pub(crate) fn say(widget: &impl IsA<gtk::Accessible>, text: &str) {
    // The widgets have no context at all then, which gtk-rs does not expect.
    if std::env::var_os("GTK_A11Y").is_some_and(|kind| kind == "none") {
        return;
    }
    if widget.at_context().type_().name() != "GtkTestATContext" {
        #[expect(clippy::disallowed_methods, reason = "the one place that asks first")]
        widget.announce(text, gtk::AccessibleAnnouncementPriority::Medium);
    }
}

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
        let mut said = by(&comment.author, n_("Comment"), n_("Comment by %s"));
        if !comment.text.trim().is_empty() {
            said.push_str(": ");
            said.push_str(comment.text.trim());
        }
        if !comment.replies.is_empty() {
            said.push_str(", ");
            let replies = comment.replies.len();
            said.push_str(
                &trn("%d reply", "%d replies", replies as u64).replace("%d", &replies.to_string()),
            );
        }
        parts.push(said);
    }
    for change in changes.iter().filter_map(|id| document.changes().get(*id)) {
        let (alone, with_author) = match change.kind {
            ChangeKind::Insertion => (n_("Inserted"), n_("Inserted by %s")),
            ChangeKind::Deletion => (n_("Deleted"), n_("Deleted by %s")),
            ChangeKind::Format => (n_("Formatted"), n_("Formatted by %s")),
            ChangeKind::Placement => (n_("Moved"), n_("Moved by %s")),
            ChangeKind::Cell => (n_("Cell changed"), n_("Cell changed by %s")),
        };
        parts.push(by(&change.author, alone, with_author));
    }
    parts.join(". ")
}

/// A mark said with its author, or without one when it has none, as in a
/// file whose author was left out.
fn by(author: &str, alone: &str, with_author: &str) -> String {
    let author = author.trim();
    if author.is_empty() {
        tr(alone)
    } else {
        tr(with_author).replace("%s", author)
    }
}

impl TextEditor {
    /// Tells the screen reader of the comment and the tracked changes the
    /// cursor has come into, once each time it comes into them (W163).
    pub(super) fn speak_review_marks(&self) {
        if self.has_selected_objects() {
            // Coming back into the same comment after an object is said
            // again.
            self.state.borrow_mut().spoken = Spoken::default();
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
            say(self.view.area(), &said);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::{Editor, Position};

    /// B-307: the tests of the CI have no accessibility bus.
    #[test]
    fn b307_a_shown_widget_speaks_with_no_accessibility_bus() {
        crate::with_gtk(|| {
            let label = gtk::Label::new(Some("Text"));
            let window = gtk::Window::builder().child(&label).build();
            window.present();
            while gtk::glib::MainContext::default().iteration(false) {}
            say(&label, "Text");
            window.close();
        });
    }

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
                        surface: None,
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

    #[test]
    fn w163_one_reply_and_no_author_are_said_as_they_are() {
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
                        author: "".into(),
                        date: None,
                        text: "Check this".into(),
                        replies: std::sync::Arc::new([desk_model::Reply {
                            author: "Bo".into(),
                            date: None,
                            text: "Done".into(),
                        }]),
                        surface: None,
                    },
                )
                .map(|_| ())
            })
            .unwrap();
        let document = editor.document().clone();
        let comment = document.comments().iter().next().map(|c| c.id);
        assert_eq!(
            review_speech(&document, comment, &[]),
            "Comment: Check this, 1 reply"
        );
    }
}
