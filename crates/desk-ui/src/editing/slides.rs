// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the editor does to the slides of a presentation of Desk Slides:
//! a new slide, the presenter notes (KSLD-15) and skipping slides
//! (KSLD-06), each as one action of the history.

use super::TextEditor;

impl TextEditor {
    /// Whether the document is a presentation.
    pub fn is_presentation(&self) -> bool {
        Self::main_document(&self.state.borrow()).is_presentation()
    }

    /// The number of slides, or of pages.
    pub fn slide_count(&self) -> usize {
        Self::main_document(&self.state.borrow())
            .page_setup()
            .layout_pages
            .map_or(0, |n| n as usize)
    }

    /// The slide shown, or of the object selected.
    pub fn current_slide(&self) -> usize {
        self.cursor_page()
            .unwrap_or(0)
            .min(self.slide_count().saturating_sub(1))
    }

    /// Whether nothing is selected: no object, and no text being edited,
    /// so that what is chosen is the slide itself (KINT-13).
    pub fn nothing_selected(&self) -> bool {
        self.is_page_layout() && !self.has_selected_objects() && self.story().is_none()
    }

    /// The presenter notes of a slide.
    pub fn slide_notes(&self, slide: usize) -> String {
        let state = self.state.borrow();
        Self::main_document(&state)
            .slide(u32::try_from(slide).unwrap_or(u32::MAX))
            .map(|s| s.notes.clone())
            .unwrap_or_default()
    }

    /// Whether the presentation skips a slide when it plays.
    pub fn slide_skipped(&self, slide: usize) -> bool {
        let state = self.state.borrow();
        Self::main_document(&state)
            .slide(u32::try_from(slide).unwrap_or(u32::MAX))
            .is_some_and(|s| s.skipped)
    }

    /// Sets the presenter notes of a slide, as one action (KSLD-15).
    pub fn set_slide_notes(&self, slide: usize, notes: &str) {
        if self.slide_notes(slide) == notes {
            return;
        }
        let slide = u32::try_from(slide).unwrap_or(u32::MAX);
        self.keeping_selection("Edit Presenter Notes", |edit| {
            edit.set_slide_notes(slide, notes)
        });
    }

    /// Skips slides when the presentation plays, or stops skipping them
    /// (KSLD-06).
    pub fn set_slides_skipped(&self, slides: &[usize], skipped: bool) {
        let slides: Vec<u32> = slides
            .iter()
            .filter_map(|&s| u32::try_from(s).ok())
            .collect();
        let name = if skipped {
            "Skip Slide"
        } else {
            "Stop Skipping Slide"
        };
        self.keeping_selection(name, |edit| edit.set_slides_skipped(&slides, skipped));
    }

    /// Adds a blank slide after the one shown and shows it (KSLD-01).
    pub fn new_slide(&self) {
        self.add_layout_page();
    }

    /// Changes the slides as one action, keeping what is selected.
    pub(super) fn keeping_selection(
        &self,
        name: &str,
        change: impl FnOnce(&mut desk_model::Edit) -> Result<(), desk_model::ModelError>,
    ) {
        let selection = self.selection();
        let depth = self.state.borrow().editor.recorded();
        let result = self.state.borrow_mut().editor.edit(name, change);
        self.state.borrow_mut().typing = false;
        match result {
            Ok(()) if self.state.borrow().editor.recorded() > depth => {
                self.state.borrow_mut().record(selection, selection);
                self.after_change(selection);
            }
            Ok(()) => {}
            Err(error) => gtk::glib::g_warning!("desk", "cannot change the slides: {error}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::DocumentView;
    use desk_model::Document;
    use gtk::prelude::*;

    fn three_slides() -> (DocumentView, TextEditor) {
        let view = DocumentView::new();
        let editor = TextEditor::new(&view, Document::new_presentation());
        editor.new_slide();
        editor.new_slide();
        (view, editor)
    }

    /// AC-1, AC-4, AC-6 and AC-9 of docs/specs/B-170-one-surface.md.
    #[test]
    fn s001_one_slide_shows_at_a_time() {
        crate::with_gtk(|| {
            let (view, editor) = three_slides();
            assert_eq!(view.page_count(), 3);
            // A new slide shows, and it alone has a place on the canvas.
            assert_eq!(view.current_page(), Some(2));
            assert!(view.to_area(2, 0.0, 0.0).is_some());
            assert!(view.to_area(0, 0.0, 0.0).is_none());
            assert_eq!(view.page_at(10.0, 5000.0).map(|p| p.0), Some(2));
            // The area is as tall as one slide of 768 points.
            let one = view.area().content_height();
            assert_eq!(one, 1024 + 2 * crate::geometry::PAGE_GAP as i32);
            editor.go_to_page(0);
            assert_eq!(editor.current_slide(), 0);
            assert!(view.to_area(2, 0.0, 0.0).is_none());
            assert_eq!(view.area().content_height(), one);
            // The last slide deleted leaves the one before it.
            editor.go_to_page(2);
            editor.delete_page(2);
            assert_eq!(view.current_page(), Some(1));

            // A document of pages shows them all.
            let view = DocumentView::new();
            let editor = TextEditor::new(&view, Document::new_page_layout());
            editor.add_layout_page();
            assert!(view.to_area(0, 0.0, 0.0).is_some());
            assert!(view.to_area(1, 0.0, 0.0).is_some());
        });
    }

    /// AC-6 of docs/specs/B-170-one-surface.md.
    #[test]
    fn s048_a_slide_copied_or_moved_shows() {
        crate::with_gtk(|| {
            let (view, editor) = three_slides();
            editor.set_slide_notes(0, "first");
            editor.go_to_page(0);
            editor.duplicate_sections(&[0]);
            assert_eq!(view.current_page(), Some(1));
            assert_eq!(editor.slide_notes(1), "first");
            // To the end, and back to the start.
            editor.move_sections(&[1], 4, false);
            assert_eq!(view.current_page(), Some(3));
            assert_eq!(editor.slide_notes(3), "first");
            editor.move_sections(&[3], 0, false);
            assert_eq!(view.current_page(), Some(0));
        });
    }

    /// AC-28 of docs/specs/B-170-one-surface.md.
    #[test]
    fn s001_select_all_takes_the_objects_of_the_slide_shown() {
        crate::with_gtk(|| {
            let (view, editor) = three_slides();
            editor.go_to_page(2);
            editor.insert_shape(crate::editing::NewShape::Rectangle);
            let other = editor.selected_objects()[0];
            editor.go_to_page(1);
            editor.insert_shape(crate::editing::NewShape::Rectangle);
            let shape = editor.selected_objects()[0];
            editor.select_all();
            assert_eq!(view.current_page(), Some(1));
            assert!(editor.selected_objects().contains(&shape));
            assert!(!editor.selected_objects().contains(&other));
        });
    }

    /// AC-7 and AC-8 of docs/specs/B-170-one-surface.md.
    #[test]
    fn s001_undo_and_a_selection_show_their_slide() {
        crate::with_gtk(|| {
            let (view, editor) = three_slides();
            editor.set_slide_notes(2, "third");
            editor.insert_shape(crate::editing::NewShape::Rectangle);
            let shape = editor.selected_objects()[0];
            editor.go_to_page(0);
            editor.undo();
            assert_eq!(
                view.current_page(),
                Some(2),
                "the shape goes from the third"
            );
            editor.go_to_page(1);
            editor.undo();
            assert_eq!(view.current_page(), Some(2), "its notes go");
            editor.go_to_page(0);
            editor.undo();
            assert_eq!(view.current_page(), Some(1), "the slide itself goes");
            editor.redo();
            assert_eq!(view.current_page(), Some(2));
            editor.redo();
            editor.redo();
            editor.go_to_page(0);
            editor.select_objects(vec![shape]);
            assert_eq!(view.current_page(), Some(2), "the shape selected");
        });
    }

    /// AC-3 of docs/specs/B-170-one-surface.md.
    #[test]
    fn s048_a_copy_goes_on_the_slide_shown() {
        crate::with_gtk(|| {
            let (view, editor) = three_slides();
            editor.go_to_page(0);
            editor.insert_shape(crate::editing::NewShape::Rectangle);
            editor.copy_objects();
            editor.go_to_page(2);
            assert!(editor.paste_objects(true));
            assert_eq!(view.current_page(), Some(2));
            let on = |slide: u32| {
                let objects = editor.document();
                let anchor = desk_model::Anchor::Page(slide);
                objects
                    .objects()
                    .iter()
                    .filter(|o| o.anchor == anchor)
                    .count()
            };
            assert_eq!((on(0), on(1), on(2)), (1, 0, 1));
        });
    }
}
