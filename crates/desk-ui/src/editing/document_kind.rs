// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Converting the kind of the document in the window (W017): Convert to
//! Page Layout, and Document Body of the Document tab, as in Pages 15.4.

use desk_model::{Anchor, PlacedOnPage};

use super::TextEditor;

impl TextEditor {
    /// Whether the document can become a page layout document: a word
    /// processing document, not locked, outside Edit Page Templates.
    pub fn can_convert_to_page_layout(&self) -> bool {
        !self.is_page_layout() && self.can_convert()
    }

    /// Whether the document can become a word processing document.
    pub fn can_convert_to_word_processing(&self) -> bool {
        self.is_page_layout() && self.can_convert()
    }

    fn can_convert(&self) -> bool {
        !self.is_presentation()
            && !self.is_spreadsheet()
            && !self.is_locked()
            && !self.editing_page_templates()
    }

    /// Convert to Page Layout (W017): the text of the body goes, with the
    /// objects in its lines, as many pages as the document has now stay,
    /// and the objects that moved with the text stay where they show.
    pub fn convert_to_page_layout(&self) {
        if !self.can_convert_to_page_layout() {
            return;
        }
        self.leave_story(None);
        let (pages, placed) = {
            // Where the objects are on the pages, not in Screen View or
            // the preview of a mail merge.
            let state = self.state.borrow();
            let layout = super::lay_out_in(None, state.editor.document());
            let placed: Vec<PlacedOnPage> = layout
                .pages
                .iter()
                .enumerate()
                .flat_map(|(page, laid)| {
                    laid.objects
                        .iter()
                        .filter(|o| matches!(o.object.anchor, Anchor::Paragraph(..)))
                        .map(move |o| PlacedOnPage {
                            object: o.object.id,
                            page: u32::try_from(page).unwrap_or(u32::MAX),
                            x: f64::from(o.x),
                            y: f64::from(o.y),
                        })
                })
                .collect();
            (u32::try_from(layout.pages.len()).unwrap_or(1), placed)
        };
        self.layout_page_edit("Convert to Page Layout", |edit| {
            edit.convert_to_page_layout(pages, &placed)
        });
        self.after_kind_changed();
    }

    /// Document Body turned on (W017): the document becomes a word
    /// processing document, its objects staying on their pages.
    pub fn convert_to_word_processing(&self) {
        if !self.can_convert_to_word_processing() {
            return;
        }
        self.leave_story(None);
        self.layout_page_edit("Document Body", |edit| edit.convert_to_word_processing());
        self.after_kind_changed();
    }

    /// The cursor in the body, which the kind changed.
    fn after_kind_changed(&self) {
        self.select(super::Selection::cursor(super::Spot::new(0, 0)));
        self.changed();
    }
}

#[cfg(test)]
mod tests {
    use desk_model::{Anchor, Document, Frame, Object, ObjectKind, Op, Shape};

    use super::TextEditor;

    /// B-261, the survey of Pages (PS-2537): the comments of the body, the
    /// objects in its text and the tracking of its changes go with it.
    #[test]
    fn b261_what_goes_with_the_body_of_a_page_layout_document() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                Document::new_word_processing(),
            );
            editor.set_tracking(desk_model::Tracking::On);
            editor.replace_selection("Typing", "Some text");
            let picture = crate::bullet_pictures::default_picture().unwrap();
            editor.insert_picture_in_line(picture);
            let id = editor.document().objects().iter().last().unwrap().id;
            let spot = |at| crate::text_nav::Spot::new(0, at);
            let comment = editor.add_comment((spot(0), spot(4)), "Ana", "Why?");
            assert!(comment.is_some());
            editor.convert_to_page_layout();
            let document = editor.document();
            assert!(document.objects().get(id).is_none());
            assert!(document.comments().get(comment.unwrap()).is_none());
            assert_eq!(editor.tracking(), desk_model::Tracking::Off);
            assert!(!editor.has_changes());
            editor.undo();
            assert_eq!(editor.tracking(), desk_model::Tracking::On);
            assert!(editor.has_changes());
        });
    }

    #[test]
    fn w017_the_window_converts_to_page_layout_and_back() {
        crate::with_gtk(|| {
            let mut document = Document::new_word_processing();
            let first = document.body().get(0).unwrap().id();
            let mut shape = Object::new(
                document.new_id(),
                ObjectKind::Shape(Shape::Rectangle),
                Frame::from_pt(10.0, 20.0, 100.0, 50.0),
            );
            shape.anchor = Anchor::Paragraph(first, desk_model::Pin::START);
            let id = shape.id;
            document
                .apply(Op::InsertObject {
                    index: 0,
                    object: shape,
                })
                .unwrap();
            let view = crate::view::DocumentView::new();
            let editor = TextEditor::new(&view, document);
            editor.replace_selection("Typing", "Some text");
            assert!(editor.can_convert_to_page_layout());
            editor.convert_to_page_layout();
            let document = editor.document();
            assert!(editor.is_page_layout());
            assert_eq!(document.body().get(0).unwrap().text(), "");
            let moved = document.objects().get(id).unwrap();
            assert_eq!(moved.anchor, Anchor::Page(0));
            assert!(!editor.can_convert_to_page_layout());
            editor.convert_to_word_processing();
            assert!(!editor.is_page_layout());
            editor.undo();
            editor.undo();
            assert_eq!(editor.document().body().get(0).unwrap().text(), "Some text");
        });
    }
}
