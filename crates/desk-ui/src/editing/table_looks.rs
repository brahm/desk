// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The table styles of the selected table (PXV-14, TAB-04): giving it a
//! style, and Create Table Style. Copy and Paste Table Style are in
//! `copied_looks.rs`.

use desk_model::{StyleId, TableLook, TableStyleEntry};

use super::TextEditor;

impl TextEditor {
    /// The table styles of the document, in order.
    pub fn table_styles(&self) -> Vec<TableStyleEntry> {
        self.document().table_styles().iter().cloned().collect()
    }

    /// The table style that the selected table looks like, if any.
    pub fn current_table_style(&self) -> Option<StyleId> {
        let (table, _) = self.table_shown(true)?;
        let look = TableLook::of(&table);
        self.document().table_styles().matching(&look).map(|s| s.id)
    }

    /// Gives the selected table the look of a table style.
    pub fn apply_table_style(&self, style: StyleId) {
        let Some(entry) = self.document().table_styles().get(style).cloned() else {
            return;
        };
        self.rearrange_table("Table Style", |table, _| entry.look.apply_to(table));
    }

    /// Adds a table style with the look of the selected table, after the
    /// others, as Create Table Style does.
    pub fn create_table_style(&self) {
        self.leave_cell_for_change();
        if self.table_selection().is_none() {
            return;
        }
        let name = crate::i18n::tr("Table Style {number}");
        self.arrange_objects("Create Table Style", |edit, ids| {
            edit.create_table_style(ids[0], &name)?;
            Ok(None)
        });
    }
}
