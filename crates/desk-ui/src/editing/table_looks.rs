// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The table styles of the selected tables (PXV-14, TAB-04, NEST-01 to
//! NEST-06): giving them a style, and the commands on the styles. Copy and
//! Paste Table Style are in `copied_looks.rs`.

use std::sync::{Arc, Weak};

use desk_model::table::{Border, Rgba};
use desk_model::{ModelError, NodeId, StyleId, Table, TableStyleEntry, look_of_color};

use super::TextEditor;

/// The table styles of the document, as the Inspector shows them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableStylesInfo {
    /// The styles, in order.
    pub styles: Vec<TableStyleEntry>,
    /// The style of new tables.
    pub default: Option<StyleId>,
    /// Whether a table is selected.
    pub selected: bool,
    /// The style of the selected tables, when they have one.
    pub current: Option<StyleId>,
    /// Whether a selected table, or a cell of it, looks otherwise.
    pub modified: bool,
}

/// Whether each table read has looks of its own. A table that changes is
/// another one, so an answer holds as long as its table is there.
#[derive(Default)]
pub(super) struct OwnLooks(Vec<(Weak<Table>, bool)>);

impl OwnLooks {
    /// The answer for a table, whose cells are read the first time alone.
    fn of(&mut self, table: &Arc<Table>) -> bool {
        let known = |(of, _): &&(Weak<Table>, bool)| of.as_ptr() == Arc::as_ptr(table);
        if let Some((_, own)) = self.0.iter().find(known) {
            return *own;
        }
        self.0.retain(|(of, _)| of.strong_count() > 0);
        let own = table.has_own_looks();
        self.0.push((Arc::downgrade(table), own));
        own
    }
}

impl TextEditor {
    /// The table styles of the document, in order.
    pub fn table_styles(&self) -> Vec<TableStyleEntry> {
        self.document().table_styles().iter().cloned().collect()
    }

    /// The tables selected, or the one whose cells are.
    fn tables_selected(&self) -> Vec<(NodeId, Arc<Table>)> {
        let ids = match self.shown_cells() {
            Some(cells) => vec![cells.id],
            None => self.selected_objects(),
        };
        let table = |id: NodeId| self.table_of(id).map(|table| (id, table));
        ids.into_iter().filter_map(table).collect()
    }

    /// The table styles, with that of the selected tables.
    pub fn table_styles_info(&self) -> TableStylesInfo {
        let document = self.document();
        let styles = document.table_styles();
        let tables = self.tables_selected();
        let style_of = |(_, table): &(NodeId, Arc<Table>)| styles.of_table(table);
        let current = (tables.first().and_then(style_of)).filter(|style| {
            tables
                .iter()
                .all(|t| style_of(t).map(|s| s.id) == Some(style.id))
        });
        let state = self.state.borrow();
        let differs = |style: &TableStyleEntry, table: &Arc<Table>| {
            !style.look.looks_like(&table.style) || state.own_looks.borrow_mut().of(table)
        };
        TableStylesInfo {
            styles: styles.iter().cloned().collect(),
            default: styles.of_new_tables().map(|style| style.id),
            selected: !tables.is_empty(),
            current: current.map(|style| style.id),
            modified: current.is_some_and(|style| tables.iter().any(|(_, t)| differs(style, t))),
        }
    }

    /// Gives the selected tables the look of a table style, which they follow.
    /// What was changed in their cells stays, unless `clear` takes it off
    /// (NEST-02).
    pub fn apply_table_style(&self, style: StyleId, clear: bool) {
        self.leave_cell_for_change();
        self.arrange_objects("Table Style", |edit, ids| {
            edit.apply_table_style(ids, style, clear)?;
            Ok(None)
        });
    }

    /// Takes off what the selected cells have over the look of their table,
    /// or all of the table when no cell is selected: Reapply Table Style to
    /// Selection of Numbers '09 (NS-1692).
    pub fn reapply_table_style(&self) {
        let current = self.table_styles_info().current;
        if let (false, Some(style)) = (self.in_cells(), current) {
            return self.apply_table_style(style, true);
        }
        let Some((_, areas)) = self.table_areas(true) else {
            return;
        };
        self.rearrange_table("Reapply Table Style to Selection", |table, _| {
            for area in areas {
                table.clear_looks(area);
            }
        });
    }

    /// Adds a table style with the look of the selected table, after the
    /// others, which the table follows, as Create Style does.
    pub fn create_table_style(&self) {
        self.leave_cell_for_change();
        let Some(&(table, _)) = self.tables_selected().first() else {
            return;
        };
        let name = crate::i18n::tr("Table Style {number}");
        self.arrange_objects("Create Table Style", |edit, _| {
            edit.create_table_style(table, &name)?;
            Ok(None)
        });
    }

    /// Gives a table style the look of the selected table, which the others
    /// that follow it take: Redefine Style from Selection (NEST-03).
    pub fn redefine_table_style(&self, style: StyleId) {
        self.leave_cell_for_change();
        let Some(&(table, _)) = self.tables_selected().first() else {
            return;
        };
        self.arrange_objects("Update Style", |edit, _| {
            edit.redefine_table_style(style, table)?;
            Ok(None)
        });
    }

    /// Makes a table style like another in the main color of an image, as
    /// Create Style from Image of Numbers 16.0 (NS-1182). False when the image
    /// has no color.
    pub fn table_style_from_image(&self, like: StyleId, picture: &desk_model::Picture) -> bool {
        let Some(main) = crate::bullet_pictures::main_color(picture) else {
            return false;
        };
        let document = self.document();
        let Some(like) = document.table_styles().get(like) else {
            return false;
        };
        let light = like.look.texts.header_row.color != Rgba::WHITE;
        let colors = look_of_color(main, light);
        let mut look = like.look.clone();
        for (own, new) in [
            (&mut look.header_row_fill, colors.header_row_fill),
            (&mut look.header_column_fill, colors.header_column_fill),
            (&mut look.footer_fill, colors.footer_fill),
        ] {
            *own = own.and(new);
        }
        look.alternating = look.alternating.and(colors.header_column_fill);
        look.texts = colors.texts;
        for (own, new) in look.lines.each_mut().into_iter().zip(colors.lines.each()) {
            own.border = Border {
                color: new.border.color,
                ..own.border
            };
        }
        let name = crate::i18n::tr("Table Style {number}");
        self.change_document("New Style", |edit| edit.add_table_style(&name, look))
            .is_some()
    }

    /// Moves the sample of a table style to a place among the others.
    pub fn move_table_style(&self, style: StyleId, to: usize) {
        self.change_document("Move", |edit| edit.move_table_style(style, to));
    }

    /// Makes a table style the one of new tables (NEST-05).
    pub fn set_default_table_style(&self, style: StyleId) {
        self.change_document("Define Default Style", |edit| {
            edit.set_default_table_style(style)
        });
    }

    /// Renames a table style; two cannot have one name.
    pub fn rename_table_style(&self, style: StyleId, name: &str) -> Result<(), ModelError> {
        let mut result = Ok(());
        self.change_document("Rename Style", |edit| {
            result = edit.rename_table_style(style, name);
            result.clone()
        });
        result
    }

    /// Deletes a table style; the tables keep their look. The last one stays.
    pub fn delete_table_style(&self, style: StyleId) {
        self.change_document("Delete Style", |edit| edit.delete_table_style(style));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// NEST-01: the cells of a table are read once for its looks, and again
    /// when the table changes, even one that changes in its place.
    #[test]
    fn nest_01_the_looks_of_a_table_are_read_once() {
        let mut looks = OwnLooks::default();
        let mut table = Arc::new(Table::new(2, 2));
        assert!(!looks.of(&table) && !looks.of(&table));
        assert_eq!(looks.0.len(), 1);
        let red = desk_model::table::CellFill::Color(Rgba::rgb(200, 0, 0));
        Arc::make_mut(&mut table).cell_mut(0, 0).style.fill = Some(red);
        assert!(looks.of(&table));
        assert_eq!(looks.0.len(), 1);
    }
}
