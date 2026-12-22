// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The surfaces that the view shows one at a time: the slides of a
//! presentation and the sheets of a spreadsheet (S001, T172). Undo and
//! Redo show the one that they changed.

use std::rc::Rc;

use desk_model::{NodeId, Slide};
use desk_render::DisplayList;

use super::TextEditor;

/// The surfaces as they are kept and as they are drawn, to tell which one
/// an undo changed.
#[derive(Default)]
pub(super) struct DrawnSurfaces {
    kept: Vec<Kept>,
    drawn: Rc<Vec<DisplayList>>,
}

/// What the document keeps of a surface besides its objects.
#[derive(PartialEq)]
enum Kept {
    Slide(Slide),
    Sheet(NodeId, String),
}

impl TextEditor {
    /// Whether the document is a spreadsheet.
    pub fn is_spreadsheet(&self) -> bool {
        Self::main_document(&self.state.borrow()).is_spreadsheet()
    }

    /// The slides or the sheets, to compare with what an undo leaves, or
    /// none in a document of pages. The view has them drawn already.
    pub(super) fn surfaces_drawn(&self) -> DrawnSurfaces {
        let state = self.state.borrow();
        let document = Self::main_document(&state);
        let kept: Vec<Kept> = match (document.slides(), document.sheets()) {
            (Some(slides), _) => slides.iter().cloned().map(Kept::Slide).collect(),
            (_, Some(sheets)) => sheets
                .iter()
                .map(|s| Kept::Sheet(s.id, s.name.clone()))
                .collect(),
            _ => return DrawnSurfaces::default(),
        };
        DrawnSurfaces {
            kept,
            drawn: self.view.drawn_pages(),
        }
    }

    /// Shows the first slide or sheet that is not as it was in `before`.
    /// The one shown stays when it is one of those that changed in their
    /// places (S001).
    pub(super) fn show_changed_surface(&self, before: &DrawnSurfaces) {
        if before.kept.is_empty() {
            return;
        }
        let after = self.surfaces_drawn();
        let changed = |index: usize| {
            before.kept.get(index) != after.kept.get(index)
                || before.drawn.get(index) != after.drawn.get(index)
        };
        let (was, is) = (before.kept.len(), after.kept.len());
        let shown = self.view.current_page().unwrap_or(0);
        if was == is && changed(shown) {
            return;
        }
        // The last one taken away leaves the one before it.
        if let Some(index) = (0..was.max(is)).find(|&index| changed(index)) {
            self.view.turn_to(index.min(is.saturating_sub(1)));
        }
    }
}

#[cfg(test)]
mod tests {
    use desk_model::{Anchor, Document};
    use gtk::prelude::*;

    use super::*;
    use crate::editing::NewShape;
    use crate::view::DocumentView;

    /// A spreadsheet of three sheets, each with a table, on its first.
    fn three_sheets() -> (DocumentView, TextEditor, Vec<NodeId>) {
        let mut editor = desk_model::Editor::new(Document::new_spreadsheet("Sheet", "Table"));
        for _ in 0..2 {
            editor
                .edit("Add Sheet", |edit| edit.add_sheet(None, "Sheet", "Table"))
                .unwrap();
        }
        let document = editor.snapshot();
        let ids = document.sheets().unwrap().iter().map(|s| s.id).collect();
        let view = DocumentView::new();
        let editor = TextEditor::new(&view, document);
        (view, editor, ids)
    }

    /// AC-12 and AC-13 of docs/specs/B-170-one-surface.md.
    #[test]
    fn t172_one_sheet_shows_at_a_time() {
        crate::with_gtk(|| {
            let (view, editor, _) = three_sheets();
            assert_eq!(view.page_count(), 3);
            assert_eq!(view.current_page(), Some(0));
            assert!(view.to_area(1, 0.0, 0.0).is_none());
            // The sheet starts at the top left, with the room of its tabs.
            let margin = (crate::geometry::SHEET_MARGIN * view.scale()).floor();
            assert_eq!(view.to_area(0, 0.0, 0.0), Some((margin, margin)));
            // It is as wide as its table, of 13 columns of an inch at half
            // an inch from the corner, and grows with what is put on it.
            let width = view.area().content_width();
            assert_eq!(
                width,
                ((36.0 + 13.0 * 72.0) * view.scale() + 2.0 * margin) as i32
            );
            editor.insert_shape(NewShape::Rectangle);
            editor.set_object("Move", |o| {
                o.frame.x = desk_model::Length::from_points(2000)
            });
            assert!(view.area().content_width() > width + 1000);
            assert!(editor.is_page_layout() && !editor.can_convert_to_word_processing());
        });
    }

    /// AC-14 of docs/specs/B-170-one-surface.md.
    #[test]
    fn t172_a_new_object_goes_on_the_sheet_shown() {
        crate::with_gtk(|| {
            let (view, editor, sheets) = three_sheets();
            view.turn_to(1);
            let on = |sheet: usize| {
                let document = editor.document();
                document.sheet_objects(sheets[sheet]).len()
            };
            editor.insert_shape(NewShape::Rectangle);
            editor.copy_objects();
            editor.insert_table();
            editor.insert_chart(desk_model::chart::ChartKind::Column);
            assert_eq!((on(0), on(1), on(2)), (1, 4, 1));
            editor.select_objects(Vec::new());
            view.turn_to(2);
            assert_eq!(editor.cursor_page(), Some(2));
            assert!(editor.paste_objects());
            assert_eq!((on(0), on(1), on(2)), (1, 4, 2));
            // An object selected on another sheet shows its sheet.
            let table = editor.document().sheet_objects(sheets[0])[0].id;
            editor.select_objects(vec![table]);
            assert_eq!(view.current_page(), Some(0));
            assert!(
                editor
                    .document()
                    .objects()
                    .iter()
                    .all(|o| matches!(o.anchor, Anchor::Sheet(_)))
            );
        });
    }

    /// AC-15 of docs/specs/B-170-one-surface.md.
    #[test]
    fn t172_undo_shows_the_sheet_it_changed() {
        crate::with_gtk(|| {
            let (view, editor, _) = three_sheets();
            view.turn_to(2);
            editor.insert_shape(NewShape::Rectangle);
            view.turn_to(0);
            editor.undo();
            assert_eq!(view.current_page(), Some(2));
            view.turn_to(1);
            editor.redo();
            assert_eq!(view.current_page(), Some(2));
        });
    }
}
