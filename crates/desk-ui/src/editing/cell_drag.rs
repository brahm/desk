// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Selected cells dragged, as in Pages 15 (TAB-26, PXV-17): a drag from
//! inside the selected cells moves them to where it ends in the same
//! table, or with Alt copies them; ending on another table puts them
//! there, and ending on the page makes them a new table of their own,
//! with the title setting of the source; without Alt the cells left
//! behind are emptied, as Pages 15.4 does. A press that does not move selects the
//! cell under it, as a click does.

use std::sync::Arc;

use desk_model::table::Area;
use desk_model::{NodeId, ObjectKind};
use gtk::gdk;
use gtk::prelude::*;

use super::TextEditor;
use super::cell_copies::{Put, selection_of};
use super::objects::{REACH, Selectable, find, hit};
use super::tables::CellSelection;

/// How far, in pixels, the pointer goes before a press becomes a drag.
pub(super) const SLOP: f64 = 4.0;

/// Selected cells being dragged.
#[derive(Clone, Copy, Debug)]
pub(super) struct CellDrag {
    /// The table.
    id: NodeId,
    /// The cells dragged.
    area: Area,
    /// The cell the press landed on.
    grabbed: (u32, u32),
    /// Whether the pointer went far enough to be a drag.
    moved: bool,
}

impl TextEditor {
    /// Starts dragging the selected cells of a table from the cell
    /// `grabbed`.
    pub(super) fn start_cell_drag(&self, id: NodeId, area: Area, grabbed: (u32, u32)) {
        self.state.borrow_mut().cell_drag = Some(CellDrag {
            id,
            area,
            grabbed,
            moved: false,
        });
    }

    /// Follows the pointer while cells are dragged, `dx` and `dy` pixels
    /// from the press. Whether cells are being dragged.
    pub(super) fn drag_cells(&self, dx: f64, dy: f64, copying: bool) -> bool {
        let mut state = self.state.borrow_mut();
        let Some(drag) = state.cell_drag.as_mut() else {
            return false;
        };
        if !drag.moved && dx.hypot(dy) >= SLOP {
            drag.moved = true;
        }
        let moved = drag.moved;
        drop(state);
        if moved {
            let cursor = if copying { "copy" } else { "grabbing" };
            self.view.area().set_cursor_from_name(Some(cursor));
        }
        true
    }

    /// Drops the dragged cells where the pointer is, at `x` and `y` of the
    /// view: see the module. Whether cells were being dragged.
    pub(super) fn end_cell_drag(&self, x: f64, y: f64, copying: bool) -> bool {
        let Some(drag) = self.state.borrow_mut().cell_drag.take() else {
            return false;
        };
        self.view.area().set_cursor_from_name(None);
        if !drag.moved {
            self.select_cell(drag.id, drag.grabbed);
            return true;
        }
        let Some((page, px, py)) = self.view.page_at(x, y) else {
            return true;
        };
        let (fx, fy) = (px as f32, py as f32);
        let reach = (REACH / self.view.scale()) as f32;
        let target = {
            let state = self.state.borrow();
            let any = Selectable {
                background: true,
                masters: false,
            };
            hit(&state.layout, page, fx, fy, reach, any).and_then(|id| {
                let (p, placed) = find(&state.layout, id)?;
                let table = placed.table.as_ref()?;
                let (x, y) = placed.to_frame(fx, fy);
                (p == page)
                    .then(|| (id, table.cell_at(x, y)))
                    .filter(|_| matches!(placed.object.kind, ObjectKind::Table(_)))
                    .map(|(id, cell)| (id, cell, placed.object.locked))
            })
        };
        let Some(source) = self.table_of(drag.id) else {
            return true;
        };
        // The first cell goes where the grabbed cell would land.
        let first = |(r, c): (u32, u32)| {
            (
                r.saturating_sub(drag.grabbed.0 - drag.area.row),
                c.saturating_sub(drag.grabbed.1 - drag.area.col),
            )
        };
        let copy = |id, to| {
            let copy = self.document().copy_cells(
                drag.id,
                &[drag.area],
                desk_model::table::now(),
                &self.locale(),
            );
            if let Some(copy) = copy {
                self.lay_cells(id, &[to], &copy, Put::Drag);
            }
        };
        match target {
            Some((_, _, true)) => {}
            Some((id, Some(cell), false)) if copying => {
                let (row, col) = first(cell);
                copy(id, Area::cell(row, col));
            }
            Some((id, Some(cell), false)) if id == drag.id => {
                let to = first(cell);
                if to != (drag.area.row, drag.area.col) {
                    self.move_cells_to(id, drag.area, id, to);
                } else {
                    self.select_cell(drag.id, drag.grabbed);
                }
            }
            Some((id, Some(cell), false)) => {
                self.move_cells_to(drag.id, drag.area, id, first(cell));
            }
            // Between the cells of a table, nothing changes.
            Some((_, None, false)) => self.select_cell(drag.id, drag.grabbed),
            // The new table keeps the title setting of the source, whose
            // cells are emptied unless copying, as in Pages 15.4.
            None => {
                let table = source.sub_table(drag.area);
                let from = drag.id;
                let mut left = (*source).clone();
                left.clear_cells(drag.area);
                let name = if copying { "Copy Cells" } else { "Move Cells" };
                self.add_table(table, Some((page, px, py)), (0, 0), name, move |edit| {
                    if copying {
                        return Ok(());
                    }
                    let Some(mut out) = edit.document().objects().get(from).cloned() else {
                        return Ok(());
                    };
                    out.kind = ObjectKind::Table(Arc::new(left));
                    edit.replace_object(out)
                });
            }
        }
        true
    }

    /// Moves cells of a table to those of a table, its own or another, from
    /// `to` on, as one step of the history, and selects them.
    pub(super) fn move_cells_to(&self, from: NodeId, area: Area, id: NodeId, to: (u32, u32)) {
        if from == id {
            self.rearrange_table("Move Cells", |table, cells| {
                *cells = selection_of(id, table.move_cells(area, to));
            });
            return;
        }
        let (Some(source), Some(table)) = (self.table_of(from), self.table_of(id)) else {
            return;
        };
        let mut table = (*table).clone();
        let landed = table.put_cells(to, &source, area);
        // Those that found no place are nowhere.
        let went = Area {
            rows: landed.rows,
            cols: landed.cols,
            ..area
        };
        let (w, h) = self.table_size(&table);
        let mut left = (*source).clone();
        left.clear_cells(area);
        let aside = crate::preferences::get().move_objects_aside;
        self.arrange_objects("Move Cells", move |edit, _| {
            let objects = edit.document().objects();
            let (Some(mut into), Some(mut out)) =
                (objects.get(id).cloned(), objects.get(from).cloned())
            else {
                return Ok(None);
            };
            let old = into.frame;
            into.kind = ObjectKind::Table(Arc::new(table));
            into.frame.width = desk_model::Length::from_pt(w);
            into.frame.height = desk_model::Length::from_pt(h);
            // Cells moved are no tracked change of their content (REV-05).
            edit.untracked(|edit| edit.replace_object(into))?;
            if aside {
                edit.move_aside(id, old)?;
            }
            out.kind = ObjectKind::Table(Arc::new(left));
            edit.untracked(|edit| edit.replace_object(out))?;
            edit.carry_formulas(from, went, id, (landed.row, landed.col));
            Ok(Some(vec![id]))
        });
        self.state.borrow_mut().cells = Some(selection_of(id, landed));
        self.show_objects();
        self.show_cells();
        self.selection_changed();
    }

    /// The table of an object.
    pub(crate) fn table_of(&self, id: NodeId) -> Option<Arc<desk_model::Table>> {
        let state = self.state.borrow();
        match &Self::main_document(&state).objects().get(id)?.kind {
            ObjectKind::Table(table) => Some(table.clone()),
            _ => None,
        }
    }

    /// Selects one cell of a table, as a click on it does.
    pub fn select_cell(&self, id: NodeId, cell: (u32, u32)) {
        {
            let mut state = self.state.borrow_mut();
            state.objects = vec![id];
            state.cells = Some(CellSelection {
                id,
                anchor: cell,
                focus: cell,
            });
        }
        self.show_objects();
        self.show_cells();
        self.selection_changed();
    }
}

/// Whether Alt is held, which makes a drag copy.
pub(super) fn copying(state: gdk::ModifierType) -> bool {
    state.contains(gdk::ModifierType::ALT_MASK)
}
