// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The quick formulas of the selected cells, and the instant calculations of
//! Desk Tables, which a drag writes in a cell (T105, T008,
//! T105-quick-formulas).

use desk_model::NodeId;
use desk_model::table::{Area, Content, QUICK_FUNCTIONS, calculation};
use gtk::glib;
use gtk::prelude::*;

use super::TextEditor;
use super::formula::table_at;
use super::tables::CellSelection;

/// The name of the changes in the history.
const NAME: &str = "Insert Formula";

/// An instant calculation on its way to a cell.
#[derive(Clone, Debug, glib::Boxed)]
#[boxed_type(name = "DeskDraggedCalculation")]
pub struct DraggedCalculation {
    /// Its name, one of [`desk_model::table::CALCULATIONS`].
    pub name: String,
    /// The table and the cells that it reads.
    pub cells: (NodeId, Vec<Area>),
}

impl TextEditor {
    /// Puts the formula of a function for the selected cells in the cells
    /// beside them, with a row or a column more when there is no room.
    pub fn quick_formula(&self, function: &str) {
        let function = QUICK_FUNCTIONS.iter().find(|known| **known == function);
        let areas = self.areas_to_change();
        let (Some(function), [area], Some(cells)) = (function, &areas[..], self.selected_cells())
        else {
            return;
        };
        if self.refuse_if_locked() {
            return;
        }
        let Some(table) = self.table_of(cells.id) else {
            return;
        };
        let mut made = (*table).clone();
        let places = match made.make_quick_places(*area) {
            Ok(Some(places)) => places,
            // The table has no room for one row or column more.
            Err(_) => return self.view.area().error_bell(),
            Ok(None) => {
                // Nothing to read: the function waits for its cells.
                self.edit_cell(Some("="));
                self.insert_function(function);
                return;
            }
        };
        self.edit_table(NAME, Some(|table: &mut _| *table = made), |table, cells| {
            for ((row, col), read) in &places.formulas {
                let formula = format!("={function}({read})");
                table.cell_mut(*row, *col).content = Content::Formula(formula);
            }
            *cells = CellSelection {
                anchor: (places.area.row, places.area.col),
                focus: (places.area.row_end() - 1, places.area.col_end() - 1),
                ..*cells
            };
        });
    }

    /// Opens the editor of formulas in the selected cell.
    pub fn new_formula(&self) {
        self.edit_cell(Some("="));
    }

    /// Edits the formula of the selected cell, or starts one in the place of
    /// what it holds.
    pub fn open_formula(&self) {
        let source = self.cell_source().filter(|source| source.starts_with('='));
        match source {
            Some(_) => self.edit_cell(None),
            None => self.new_formula(),
        }
    }

    /// The cells that the instant calculations read: two or more of a table.
    pub fn calculated_cells(&self) -> Option<(NodeId, Vec<Area>)> {
        let cells = self.shown_cells()?;
        let (table, areas) = self.table_areas(true)?;
        let one = matches!(areas[..], [area] if area == table.span(area.row, area.col));
        (!one).then_some((cells.id, areas))
    }

    /// What the instant calculations named give for these cells; none for one
    /// that cannot compute them.
    pub fn calculations(
        &self,
        (id, areas): &(NodeId, Vec<Area>),
        names: &[String],
    ) -> Vec<Option<String>> {
        self.document().calculations(*id, areas, names)
    }

    /// Takes an instant calculation dragged from the bar at the foot, whose
    /// formula goes in the cell where it is dropped (NS-0617).
    pub(super) fn connect_calculation_drop(&self) {
        let actions = gtk::gdk::DragAction::COPY;
        let drop = gtk::DropTarget::new(DraggedCalculation::static_type(), actions);
        let weak = self.downgrade();
        drop.connect_motion(move |_, x, y| {
            let cell = weak.upgrade().and_then(|this| this.cell_under(x, y));
            cell.map_or(gtk::gdk::DragAction::empty(), |_| actions)
        });
        let weak = self.downgrade();
        drop.connect_drop(move |_, value, x, y| {
            let dragged = value.get::<DraggedCalculation>().ok();
            let Some((this, dragged)) = weak.upgrade().zip(dragged) else {
                return false;
            };
            let cell = this.cell_under(x, y);
            cell.is_some_and(|(id, cell)| this.drop_calculation(&dragged, id, cell))
        });
        self.attach(drop);
    }

    /// The cell of a table under a point of the canvas.
    fn cell_under(&self, x: f64, y: f64) -> Option<(NodeId, (u32, u32))> {
        let (page, x, y) = self.view.page_at(x, y)?;
        let state = self.state.borrow();
        let (x, y) = (x as f32, y as f32);
        let placed = table_at(&state.layout.pages.get(page)?.objects, x, y)?;
        let (x, y) = placed.to_frame(x, y);
        Some((placed.object.id, placed.table.as_ref()?.cell_at(x, y)?))
    }

    /// Puts the formula of an instant calculation in a cell. Whether it did.
    pub(super) fn drop_calculation(
        &self,
        dragged: &DraggedCalculation,
        id: NodeId,
        cell: (u32, u32),
    ) -> bool {
        if self.refuse_if_locked() {
            return false;
        }
        let (from, areas) = &dragged.cells;
        let read: Option<Vec<String>> = {
            let document = self.document();
            let Some(mut names) = document.formula_names(id) else {
                return false;
            };
            let mut named = |area: &Area| names.naming(*from, *area, None);
            areas
                .iter()
                .map(|area| named(area).map(super::formula::written))
                .collect()
        };
        let Some(read) = read else {
            return false;
        };
        self.leave_cell_for_change();
        self.select_cell(id, cell);
        let formula = calculation(&dragged.name, &read);
        self.change_table(NAME, |table, _| {
            table.cell_mut(cell.0, cell.1).content = Content::Formula(formula);
        });
        self.focus();
        true
    }
}
