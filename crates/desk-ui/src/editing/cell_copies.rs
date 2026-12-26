// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Cells copied and pasted with their formulas and their look, in a table of
//! any document of the app or as a table of their own, and cells marked to
//! move (T079, NCEL-10, NFOR-13).

use std::cell::RefCell;
use std::sync::Arc;

use desk_model::table::{Area, Axis, Paste, now};
use desk_model::{Anchor, CellCopy, Length, NodeId, Object, ObjectKind, Table};
use gtk::gdk;
use gtk::prelude::*;

use super::copies::CopiedObjects;
use super::tables::{CellSelection, cells_rect};
use super::{TextEditor, WeakEditor};

thread_local! {
    /// The cells last copied, the editor they are from, and what the clipboard
    /// holds while it still has them.
    static COPIED_CELLS: RefCell<Option<(gdk::ContentProvider, WeakEditor, CellCopy)>> =
        const { RefCell::new(None) };
}

/// Cells marked to move: their table, which they are of as long as it is as
/// it was.
#[derive(Clone, Debug)]
pub(super) struct MarkedCells {
    id: NodeId,
    table: Arc<Table>,
    area: Area,
}

/// How copied cells go in a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Put {
    /// Over the cells there: Paste and the like.
    Over(Paste),
    /// In rows or columns of their own.
    Between(Axis),
    /// Over the cells there, by a drag with Alt.
    Drag,
}

/// The selection of the cells of an area.
pub(super) fn selection_of(id: NodeId, area: Area) -> CellSelection {
    CellSelection {
        id,
        anchor: (area.row, area.col),
        focus: (area.row_end() - 1, area.col_end() - 1),
    }
}

impl TextEditor {
    /// Copies the selected cells: with all they have for Desk, and as lines
    /// of values between tabs for the other programs, as spreadsheets read
    /// them (IOP-19). False with no cell selected.
    pub(super) fn copy_cells(&self) -> bool {
        let Some(text) = self.cells_text() else {
            return false;
        };
        let copy = self.selected_cells().and_then(|cells| {
            let (_, areas) = self.table_areas(false)?;
            let document = self.document();
            document.copy_cells(cells.id, &areas, now(), &self.locale())
        });
        super::forget_copied_text();
        super::copies::forget_copied_objects();
        let held = gdk::ContentProvider::for_value(&text.to_value());
        let clipboard = self.view.area().clipboard();
        if let Err(error) = clipboard.set_content(Some(&held)) {
            gtk::glib::g_warning!("desk", "cannot copy the cells: {error}");
        }
        COPIED_CELLS.with(|c| *c.borrow_mut() = copy.map(|copy| (held, self.downgrade(), copy)));
        true
    }

    /// The cells last copied, while the clipboard has them.
    fn copied_cells(&self) -> Option<CellCopy> {
        let held = self.view.area().clipboard().content()?;
        COPIED_CELLS.with(|c| {
            let copied = c.borrow();
            let (_, editor, copy) = copied.as_ref().filter(|(from, ..)| *from == held)?;
            let here = editor.is(self);
            Some(CellCopy {
                here,
                ..copy.clone()
            })
        })
    }

    /// Whether a formula is among the cells copied, when some were.
    pub fn copied_cells_have_formulas(&self) -> Option<bool> {
        self.copied_cells().map(|copy| copy.cells.has_formulas)
    }

    /// Pastes the cells copied, or the table copied alone, over the selected
    /// cells. False when the clipboard has none, or no cell is selected.
    pub(super) fn paste_copied_cells(&self, how: Paste) -> bool {
        let Some(cells) = self.selected_cells() else {
            return false;
        };
        let whole = || {
            let (document, id) = super::copies::copied_table(self)?;
            let ObjectKind::Table(table) = &document.objects().get(id)?.kind else {
                return None;
            };
            let copy = document.copy_cells(id, &[table.whole()], now(), &document.locale());
            // The document may be another one.
            copy.map(|copy| CellCopy {
                here: false,
                ..copy
            })
        };
        let Some(copy) = self.copied_cells().or_else(whole) else {
            return false;
        };
        let to = self.areas_to_change();
        self.lay_cells(cells.id, &to, &copy, Put::Over(how));
        true
    }

    /// Pastes the cells copied as a table of their own, where a copied table
    /// goes. False when the clipboard has none, or in the text of an object,
    /// which takes what they show.
    pub(super) fn paste_cells_as_table(&self, how: Paste) -> bool {
        let Some(copy) = self
            .copied_cells()
            .filter(|_| !self.types_in_cell() && self.story().is_none())
        else {
            return false;
        };
        let mut table = copy.cells.table(how == Paste::Results);
        table.name = self.next_table_name();
        let (width, height) = self.table_size(&table);
        let Some(source) = copy.document.objects().get(copy.from) else {
            return false;
        };
        let mut frame = source.frame;
        frame.width = Length::from_pt(width);
        frame.height = Length::from_pt(height);
        let mut object = Object::new(source.id, ObjectKind::Table(Arc::new(table)), frame);
        object.anchor = Anchor::InText;
        object.wrap = source.wrap;
        let copied = CopiedObjects {
            page: self.view.current_page().unwrap_or(0),
            moving: vec![object.id],
            objects: vec![object],
            nested: copy.objects.clone(),
            document: copy.document.clone(),
            from: std::rc::Weak::new(),
        };
        self.paste_copied(&copied, how != Paste::MatchStyle);
        true
    }

    /// Adds rows above those selected, or columns before them, with the cells
    /// copied, which go over none (NS-0105, NS-0106).
    pub fn insert_copied_cells(&self, axis: Axis) {
        if self.refuse_if_locked() || self.selection_locked() {
            return;
        }
        let Some((cells, copy)) = self.selected_cells().zip(self.copied_cells()) else {
            return;
        };
        let to = self.areas_to_change();
        self.lay_cells(cells.id, &to, &copy, Put::Between(axis));
    }

    /// Puts copied cells in a table and selects them, as one step of the
    /// history.
    pub(super) fn lay_cells(&self, id: NodeId, to: &[Area], copy: &CellCopy, put: Put) {
        let (name, how, insert) = match put {
            Put::Over(how) => ("Paste", how, None),
            Put::Between(Axis::Rows) => ("Insert Copied Rows", Paste::Whole, Some(Axis::Rows)),
            Put::Between(axis) => ("Insert Copied Columns", Paste::Whole, Some(axis)),
            Put::Drag => ("Copy Cells", Paste::Whole, None),
        };
        let locale = self.locale();
        let aside = crate::preferences::get().move_objects_aside;
        let mut landed = Vec::new();
        self.arrange_objects(name, |edit, _| {
            let pasted = edit.cells_pasted(id, to, copy, how, insert, &locale)?;
            // The table has no room for the rows or the columns.
            if pasted.landed.is_empty() {
                return Ok(None);
            }
            let Some(mut object) = edit.document().objects().get(id).cloned() else {
                return Ok(None);
            };
            let old = object.frame;
            let (width, height) = crate::with_text_system(|system| {
                desk_layout::table_size(edit.document(), &pasted.table, system)
            });
            if !matches!(&object.kind, ObjectKind::Table(was) if **was == pasted.grown) {
                let mut object = object.clone();
                object.kind = ObjectKind::Table(Arc::new(pasted.grown));
                edit.untracked(|edit| edit.replace_object(object))?;
            }
            object.kind = ObjectKind::Table(Arc::new(pasted.table));
            object.frame.width = Length::from_pt(f64::from(width));
            object.frame.height = Length::from_pt(f64::from(height));
            // Cells dragged are no tracked change of their content (REV-05).
            match put {
                Put::Drag => edit.untracked(|edit| edit.replace_object(object))?,
                _ => edit.replace_object(object)?,
            }
            if aside {
                edit.move_aside(id, old)?;
            }
            landed = pasted.landed;
            Ok(Some(vec![id]))
        });
        // One cell pasted in many leaves these selected.
        if let [area] = landed[..] {
            self.mark_cells(selection_of(id, area));
        }
        self.show_cells();
        self.selection_changed();
    }

    /// Marks the selected cells to move them later, with
    /// [`TextEditor::move_marked_cells`]: Mark for Move of iWork '09.
    pub fn mark_for_move(&self) {
        self.leave_cell_for_change();
        let cells = self.selected_cells().zip(self.table_areas(false));
        let marked = cells.and_then(|(cells, (table, areas))| {
            let [area] = areas[..] else { return None };
            let id = cells.id;
            Some(MarkedCells { id, table, area })
        });
        self.state.borrow_mut().marked_cells = marked;
        self.show_cells();
        self.selection_changed();
    }

    /// The cells marked to move, while their table is as it was.
    fn marked_cells(&self) -> Option<MarkedCells> {
        let marked = self.state.borrow().marked_cells.clone()?;
        let table = self.table_of(marked.id)?;
        let stays = Arc::ptr_eq(&table, &marked.table);
        (stays && !self.object_by_id(marked.id).locked).then_some(marked)
    }

    /// Whether cells are marked to move.
    pub fn has_marked_cells(&self) -> bool {
        self.marked_cells().is_some()
    }

    /// Where the cells marked to move are, on their page.
    pub(super) fn marked_rect(&self) -> Option<crate::text_nav::SpanRect> {
        let marked = self.marked_cells()?;
        let state = self.state.borrow();
        cells_rect(&state.layout, selection_of(marked.id, marked.area))
    }

    /// Moves the cells marked to the selected cell, as a drag does: Move of
    /// iWork '09.
    pub fn move_marked_cells(&self) {
        if self.refuse_if_locked() || self.selection_locked() {
            return;
        }
        self.leave_cell_for_change();
        let Some((marked, to)) = self.marked_cells().zip(self.selected_cells()) else {
            return;
        };
        self.state.borrow_mut().marked_cells = None;
        let first = self.table_of(to.id).map(|table| to.area(&table));
        if let Some(first) = first {
            self.move_cells_to(marked.id, marked.area, to.id, (first.row, first.col));
        }
    }
}
