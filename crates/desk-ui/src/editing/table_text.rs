// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Convert Text to Table and Convert Table to Text of Pages '09 (W129,
//! TAB-05).

use std::sync::Arc;

use desk_model::{ModelError, Object, ObjectKind, Table, TextCells, Wrap};
use gtk::glib;
use gtk::prelude::*;

use super::tables::{new_table, size_in};
use super::{Spot, TextEditor, at_spot};

impl TextEditor {
    /// Makes a table, in the line, of the paragraphs that the selection of
    /// the body goes over: a row for each and a column for each tab.
    pub fn text_to_table(&self) {
        let before = self.selection();
        let (start, end) = before.ordered();
        if self.story().is_some() || start == end || self.toc_refuses(start, end) {
            return;
        }
        let cells = {
            let document = self.document();
            let ends = at_spot(&document, start).and_then(|a| Ok((a, at_spot(&document, end)?)));
            ends.ok()
                .and_then(|(start, end)| document.text_cells(start, end))
        };
        // A note or a movie, which no cell holds.
        let Some(cells) = cells else {
            self.view.area().error_bell();
            return;
        };
        let mut table = new_table(self.room_for_table(), cells.size(), 0);
        self.document().table_styles().dress(&mut table, None);
        // What is text has no headers, whatever the style of new tables.
        let _ = (table.set_header_rows(0), table.set_header_cols(0));
        table.name = self.next_table_name();
        let (_, frame) = self.placed_frame(|_| self.table_size(&table), None);
        let result = self
            .state
            .borrow_mut()
            .editor
            .edit("Convert Text to Table", |edit| {
                let kind = ObjectKind::Table(Arc::new(table));
                let mut object = Object::new(edit.new_id(), kind, frame);
                object.wrap = Wrap::AboveAndBelow;
                let id = edit.text_to_table(&cells, object)?;
                let object = edit.document().objects().get(id);
                let mut object = object.cloned().ok_or(ModelError::UnknownObject(id))?;
                if let ObjectKind::Table(table) = &object.kind {
                    let (width, height) = size_in(edit.document(), table);
                    object.frame.width = desk_model::Length::from_pt(width);
                    object.frame.height = desk_model::Length::from_pt(height);
                }
                edit.untracked(|edit| edit.replace_object(object))?;
                Ok(id)
            });
        match result {
            Ok(id) => {
                self.select_new_object(before, id);
                self.select_cell(id, (0, 0));
            }
            Err(error) => glib::g_warning!("desk", "cannot convert the text: {error}"),
        }
    }

    /// Puts the text of the selected table in its place, with a tab between
    /// the cells and a paragraph for each row.
    pub fn table_to_text(&self) {
        self.close_cell_editor(true);
        let Some(id) = self.shown_cells().map(|cells| cells.id) else {
            return;
        };
        let cells = |table: &Table| u64::from(table.rows()) * u64::from(table.cols());
        if self
            .table_of(id)
            .is_none_or(|table| cells(&table) > TextCells::MOST)
        {
            self.view.area().error_bell();
            return;
        }
        let before = self.selection();
        let result = self
            .state
            .borrow_mut()
            .editor
            .edit("Convert Table to Text", |edit| {
                let made = edit.table_to_text(id)?;
                Ok(made.map(|at| Spot::of(edit.document(), at)))
            });
        match result {
            Ok(Err(text_box)) => self.select_new_object(before, text_box),
            Ok(Ok(spot)) => {
                self.select_objects(Vec::new());
                self.finish_edit(before, Ok(spot));
            }
            Err(error) => glib::g_warning!("desk", "cannot convert the table: {error}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use desk_model::{Document, Paragraph};

    use super::super::Selection;
    use super::*;

    /// W129 AC-1, W129 AC-6, W129 AC-9 and W129 AC-10: the two commands on a
    /// page, each one step to undo.
    #[test]
    fn w129_text_and_table_by_their_commands() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                Document::new_word_processing(),
            );
            editor.replace_selection("Typing", "Pear\t2\nFig\t30\nEnd");
            let lines = || {
                let document = editor.document();
                document
                    .body()
                    .iter()
                    .map(Paragraph::text)
                    .collect::<Vec<_>>()
            };
            // With nothing selected there is no text to convert.
            editor.text_to_table();
            assert!(editor.document().objects().is_empty());
            editor.select(Selection {
                anchor: Spot::new(0, 1),
                focus: Spot::new(1, 2),
            });
            editor.text_to_table();
            assert_eq!(lines(), ["\u{fffc}", "End"]);
            let cells = editor.selected_cells().unwrap();
            let table = editor.table_of(cells.id).unwrap();
            assert_eq!((table.rows(), table.cols(), table.header_rows()), (2, 2, 0));
            // As wide as the text, and as tall as its rows.
            let frame = editor.document().objects().get(cells.id).unwrap().frame;
            assert!((frame.width.to_pt() - editor.room_for_table()).abs() < 0.1);
            assert!(frame.height.to_pt() > 40.0);
            editor.undo();
            assert_eq!(lines(), ["Pear\t2", "Fig\t30", "End"]);
            editor.redo();
            editor.select_cell(cells.id, (1, 0));
            editor.table_to_text();
            assert_eq!(lines(), ["Pear\t2", "Fig\t30", "End"]);
            assert!(editor.selected_cells().is_none());
            assert_eq!(editor.selection(), Selection::cursor(Spot::new(1, 6)));
            editor.undo();
            assert_eq!(lines(), ["\u{fffc}", "End"]);
        });
    }

    /// W129 AC-9: a table of a page layout document becomes a text box.
    #[test]
    fn w129_a_table_of_a_page_becomes_a_text_box() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                Document::new_page_layout(),
            );
            editor.insert_table();
            let table = editor.selected_cells().unwrap().id;
            let frame = editor.document().objects().get(table).unwrap().frame;
            editor.table_to_text();
            let document = editor.document();
            let boxes: Vec<&Object> = document.objects().iter().collect();
            assert_eq!(boxes.len(), 1);
            assert!(matches!(boxes[0].kind, ObjectKind::TextBox(_)));
            assert_eq!((boxes[0].frame, boxes[0].paragraphs().count()), (frame, 5));
            assert_eq!(editor.selected_objects(), [boxes[0].id]);
        });
    }
}
