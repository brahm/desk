// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A selection of cells in several places of a table: Ctrl and a click add a
//! cell, a row or a column to it, or take it away (NS-1613, KS-1236). The
//! place clicked last is the one that the keyboard, the dots and the commands
//! of one range work on; the others go along with what changes each cell.

use std::sync::Arc;

use desk_model::table::Area;
use desk_model::{NodeId, Object, ObjectKind, Table};

use super::TextEditor;
use super::cell_drag::SLOP;
use super::tables::CellSelection;

/// The parts of an area that another leaves, with the merged cells whole.
fn rest(table: &Table, area: Area, taken: Area) -> Vec<Area> {
    let mut left = Vec::new();
    for part in area.without(&taken) {
        let last = (part.row_end() - 1, part.col_end() - 1);
        if table.selection_area((part.row, part.col), last) == part {
            left.push(part);
        } else {
            // A merged cell stands across two of them: cell by cell.
            let cells = part.cells().filter(|(r, c)| !table.is_covered(*r, *c));
            left.extend(cells.map(|(r, c)| table.span(r, c)));
        }
    }
    left
}

impl super::State {
    /// The places selected in an object that is a table, that of the keyboard
    /// first and none over another, or all its cells when none is selected.
    pub(super) fn areas_of(&self, object: &Object) -> Option<Vec<Area>> {
        let first = self.cells_of(object)?;
        let mut areas = vec![first];
        if let Some((cells, more)) = &self.more_cells
            && Some(*cells) == self.cells
            && cells.id == object.id
            && let ObjectKind::Table(table) = &object.kind
        {
            // Those that a change of the table left in it.
            let inside = |a: &&Area| a.row_end() <= table.rows() && a.col_end() <= table.cols();
            areas.extend(more.iter().filter(inside).flat_map(|a| a.without(&first)));
        }
        Some(areas)
    }
}

impl TextEditor {
    /// The selected table and the places selected in it, or all of it when
    /// none is; with `typed`, the cell whose text is being edited.
    pub fn table_areas(&self, typed: bool) -> Option<(Arc<Table>, Vec<Area>)> {
        let (table, area) = self.table_shown(typed)?;
        if typed && self.types_in_cell() {
            return Some((table, vec![area]));
        }
        let state = self.state.borrow();
        let id = *state.objects.first()?;
        let areas = state.areas_of(state.editor.document().objects().get(id)?)?;
        Some((table, areas))
    }

    /// The same places alone, for a change of the table, once the cell being
    /// edited has what was typed.
    pub(super) fn areas_to_change(&self) -> Vec<Area> {
        self.leave_cell_for_change();
        self.table_areas(false).map_or_else(Vec::new, |(_, a)| a)
    }

    /// Whether cells are selected in more than one place.
    pub(super) fn cells_scattered(&self) -> bool {
        self.table_areas(false).is_some_and(|(_, a)| a.len() > 1)
    }

    /// Selects cells in place of those that the keyboard is on, and keeps the
    /// others selected.
    pub(super) fn extend_cells(&self, cells: CellSelection) {
        {
            let mut state = self.state.borrow_mut();
            let was = state.cells;
            if let Some((key, _)) = &mut state.more_cells
                && Some(*key) == was
            {
                *key = cells;
            }
            state.cells = Some(cells);
        }
        self.show_cells();
        self.selection_changed();
    }

    /// Selects the cells from the one pressed to the one under the pointer,
    /// `by` pixels from the press at `from`. Whether the press was on a cell to
    /// select (TAB-07, B-362).
    pub(super) fn sweep_cells(&self, from: (f64, f64), by: (f64, f64)) -> bool {
        let Some(id) = self.state.borrow().cell_sweep else {
            return false;
        };
        let Some(mut cells) = self.selected_cells().filter(|cells| cells.id == id) else {
            return false;
        };
        if by.0.hypot(by.1) < SLOP && cells.focus == cells.anchor {
            return true;
        }
        let under = self.cell_of_table_under(id, from.0 + by.0, from.1 + by.1);
        if let Some(focus) = under.filter(|focus| *focus != cells.focus) {
            cells.focus = focus;
            self.extend_cells(cells);
            self.show_in_sight(id, Some(focus));
        }
        true
    }

    /// Adds cells to those selected in a table, or takes them away when all
    /// of them are selected. The last ones stay.
    pub(super) fn toggle_cells(&self, id: NodeId, these: Area) {
        let Some((table, areas)) = self.table_areas(false) else {
            return;
        };
        let holds = |a: &Area| {
            a.contains(these.row, these.col) && a.contains(these.row_end() - 1, these.col_end() - 1)
        };
        let mut areas = if areas.iter().any(holds) {
            let left = areas.iter().flat_map(|a| rest(&table, *a, these));
            left.collect::<Vec<_>>()
        } else {
            std::iter::once(these).chain(areas).collect()
        };
        if areas.is_empty() {
            return;
        }
        let first = areas.remove(0);
        let cells = CellSelection {
            id,
            anchor: (first.row, first.col),
            focus: (first.row_end() - 1, first.col_end() - 1),
        };
        self.mark_places(cells, areas);
    }

    /// Selects cells, those that the keyboard is on, and other places with
    /// them.
    pub(super) fn mark_places(&self, cells: CellSelection, others: Vec<Area>) {
        {
            let mut state = self.state.borrow_mut();
            state.cells = Some(cells);
            state.more_cells = (!others.is_empty()).then_some((cells, others));
        }
        self.show_cells();
        self.selection_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::super::surfaces_test::{changes, last, on_every_surface};
    use super::*;
    use desk_model::table::{Locale, TableKind};

    /// Presses a cell, with Shift or Ctrl held.
    fn press(editor: &TextEditor, id: NodeId, cell: (u32, u32), held: (bool, bool)) {
        let (page, x, y) = {
            let state = editor.state.borrow();
            let (page, placed) = super::super::objects::find(&state.layout, id).unwrap();
            let laid = placed.table.as_ref().unwrap();
            let (x, y, w, h) = laid.cell_rect(cell.0, cell.1).unwrap();
            let (x, y) = placed.to_page(x + w / 2.0, y + h / 2.0);
            (page, x, y)
        };
        assert!(editor.press_table(id, page, x, y, 1, held));
    }

    fn areas(editor: &TextEditor) -> Vec<(u32, u32, u32, u32)> {
        let (_, areas) = editor.table_areas(false).unwrap();
        let of = |a: Area| (a.row, a.col, a.rows, a.cols);
        areas.into_iter().map(of).collect()
    }

    const CONTROL: (bool, bool) = (false, true);
    const SHIFT: (bool, bool) = (true, false);

    /// AC-23 of docs/specs/B-122-rows-columns-bars.md (T074, S123).
    #[test]
    fn b122_ac23_t074_s123_ctrl_and_a_click_add_cells_and_take_them_away() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table_of(None, Some(TableKind::Plain));
                let id = last(editor);
                editor.select_cell(id, (0, 0));
                editor.change_table("Test", |table, _| {
                    for (row, col) in (Area {
                        row: 0,
                        col: 0,
                        rows: 4,
                        cols: 3,
                    })
                    .cells()
                    {
                        table.type_text(row, col, &format!("c{row}{col}"), &Locale::en_us());
                    }
                });
                let state = || {
                    let mut state = crate::commands::State::default();
                    editor.selected_cell_state(&mut state);
                    state
                };
                press(editor, id, (0, 0), (false, false));
                press(editor, id, (2, 1), CONTROL);
                assert_eq!(
                    areas(editor),
                    [(2, 1, 1, 1), (0, 0, 1, 1)],
                    "on a {surface}"
                );
                // The keyboard is where the last click was, and Shift takes
                // that place further.
                assert_eq!(editor.selected_cells().unwrap().focus, (2, 1));
                press(editor, id, (2, 2), SHIFT);
                assert_eq!(areas(editor), [(2, 1, 1, 2), (0, 0, 1, 1)]);
                // The commands of one range are off, and the others stay.
                use crate::commands::When;
                let on = |rule: When| rule.holds(&state());
                assert!(on(When::Filled) && on(When::Rows) && on(When::ManyRows));
                assert!(
                    ![When::FillRight, When::Merge, When::Autofill]
                        .into_iter()
                        .any(on)
                );
                assert_eq!(editor.cells_text().unwrap(), "c00\t\t\n\t\t\n\tc21\tc22\n");

                // What changes each cell changes all of them.
                let bold = || {
                    let table = editor.table_of(id).unwrap();
                    let bold = |(r, c)| {
                        let sample = desk_model::cell_sample(&table.cell(r, c).style);
                        let weight = sample.runs().next().unwrap().attrs.weight;
                        weight == Some(desk_model::FontWeight::BOLD)
                    };
                    ((0..4).flat_map(|r| (0..3).map(move |c| (r, c))))
                        .filter(|cell| bold(*cell))
                        .collect::<Vec<_>>()
                };
                changes(editor, surface, || {
                    editor.set_mark(super::super::LetterMark::Bold, true)
                });
                assert_eq!(bold(), [(0, 0), (2, 1), (2, 2)], "on a {surface}");
                press(editor, id, (2, 1), (false, false));
                assert_eq!(areas(editor), [(2, 1, 1, 1)]);
                press(editor, id, (0, 0), CONTROL);
                changes(editor, surface, || editor.clear_cells(false));
                let text = |row, col| {
                    let table = editor.table_of(id).unwrap();
                    table.source_text(row, col, &Locale::en_us())
                };
                let left = [text(0, 0), text(2, 1), text(2, 2), text(0, 1)];
                assert_eq!(left, ["", "", "c22", "c01"]);

                // Ctrl on one that is selected takes it away, but for the last.
                press(editor, id, (2, 1), (false, false));
                press(editor, id, (0, 0), CONTROL);
                press(editor, id, (0, 0), CONTROL);
                assert_eq!(areas(editor), [(2, 1, 1, 1)]);
                press(editor, id, (2, 1), CONTROL);
                assert_eq!(areas(editor), [(2, 1, 1, 1)]);

                // Rows here and there are deleted together.
                press(editor, id, (0, 0), CONTROL);
                editor.delete_rows();
                assert_eq!((text(0, 0), text(1, 0)), ("c10".into(), "c30".into()));
                assert_eq!(areas(editor).len(), 1);
            });
        });
    }

    /// AC-23: a click with nothing held leaves one place, and those selected
    /// before never come back, nor move onto other cells.
    #[test]
    fn b122_ac23_a_click_leaves_one_place() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table_of(None, Some(TableKind::Plain));
                let id = last(editor);
                let plain = (false, false);
                let two = || {
                    press(editor, id, (0, 0), plain);
                    press(editor, id, (2, 1), CONTROL);
                    assert_eq!(areas(editor).len(), 2, "on a {surface}");
                };
                // On the place clicked last, and there again from elsewhere.
                two();
                press(editor, id, (2, 1), plain);
                assert_eq!(areas(editor), [(2, 1, 1, 1)], "on a {surface}");
                two();
                press(editor, id, (3, 2), plain);
                press(editor, id, (2, 1), plain);
                assert_eq!(areas(editor), [(2, 1, 1, 1)], "on a {surface}");
                two();
                editor.select_cell(id, (3, 2));
                editor.select_cell(id, (2, 1));
                assert_eq!(areas(editor), [(2, 1, 1, 1)], "on a {surface}");
                // The table alone, and its cell again.
                two();
                editor.select_objects(vec![id]);
                editor.select_cell(id, (2, 1));
                assert_eq!(areas(editor), [(2, 1, 1, 1)], "on a {surface}");
                // A new row between the two moves one of them.
                press(editor, id, (2, 1), plain);
                press(editor, id, (0, 0), CONTROL);
                editor.add_rows(true);
                assert_eq!(areas(editor).len(), 1, "on a {surface}");
            });
        });
    }

    /// AC-23: a range loses a cell of its middle, and merged cells stay whole.
    #[test]
    fn b122_ac23_a_range_loses_a_cell() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table_of(None, Some(TableKind::Plain));
                let id = last(editor);
                let covered = || {
                    let (_, areas) = editor.table_areas(false).unwrap();
                    let mut cells: Vec<_> = areas.iter().flat_map(Area::cells).collect();
                    cells.sort_unstable();
                    let count = cells.len();
                    cells.dedup();
                    assert_eq!(cells.len(), count, "none twice, on a {surface}");
                    cells
                };
                press(editor, id, (0, 0), (false, false));
                press(editor, id, (2, 2), SHIFT);
                press(editor, id, (1, 1), CONTROL);
                assert_eq!(covered().len(), 8);
                assert!(!covered().contains(&(1, 1)));
                press(editor, id, (1, 1), CONTROL);
                assert_eq!(covered().len(), 9);

                // The rest of the range would cut the merged cell in two.
                editor.change_table("Test", |table, _| {
                    let two = Area {
                        row: 0,
                        col: 2,
                        rows: 2,
                        cols: 1,
                    };
                    table.merge(two, &Locale::en_us()).unwrap();
                });
                press(editor, id, (0, 0), (false, false));
                press(editor, id, (2, 2), SHIFT);
                press(editor, id, (1, 0), CONTROL);
                assert_eq!(covered().len(), 8);
                let (table, areas) = editor.table_areas(false).unwrap();
                let merged = areas.iter().find(|area| area.contains(1, 2)).unwrap();
                assert_eq!(*merged, table.span(0, 2));
            });
        });
    }

    /// AC-26 of docs/specs/B-122-rows-columns-bars.md (T074, S123).
    #[test]
    fn b362_tab_07_t074_s123_a_drag_over_cells_selects_them() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table_of(None, Some(TableKind::Plain));
                let id = last(editor);
                editor.select_cell(id, (0, 0));
                let at = |cell| {
                    let (page, x, y) = super::super::formula_test::middle(editor, id, cell);
                    editor.view.to_area(page, x.into(), y.into()).unwrap()
                };
                let sweep = |from, to| {
                    let ((x0, y0), (x1, y1)) = (at(from), at(to));
                    let taken = editor.sweep_cells((x0, y0), (x1 - x0, y1 - y0));
                    editor.state.borrow_mut().cell_sweep = None;
                    taken
                };
                press(editor, id, (1, 1), (false, false));
                assert!(sweep((1, 1), (3, 2)), "on a {surface}");
                assert_eq!(areas(editor), [(1, 1, 3, 2)]);
                // A hand that trembles selects the cell alone.
                press(editor, id, (0, 0), (false, false));
                let (x, y) = at((0, 0));
                assert!(editor.sweep_cells((x, y), (2.0, 2.0)));
                assert_eq!(areas(editor), [(0, 0, 1, 1)]);
                // So does one that comes back to where it was pressed.
                let (x1, y1) = at((1, 1));
                assert!(editor.sweep_cells((x, y), (x1 - x, y1 - y)));
                assert_eq!(areas(editor), [(0, 0, 2, 2)]);
                assert!(editor.sweep_cells((x, y), (2.0, 2.0)));
                assert_eq!(areas(editor), [(0, 0, 1, 1)]);
                // With Ctrl, the cells join those selected.
                press(editor, id, (2, 1), CONTROL);
                assert!(sweep((2, 1), (3, 1)));
                assert_eq!(areas(editor), [(2, 1, 2, 1), (0, 0, 1, 1)]);
                // A cell taken away, and one selected already, start none.
                press(editor, id, (3, 1), CONTROL);
                assert!(!sweep((3, 1), (3, 2)));
                press(editor, id, (1, 1), (false, false));
                editor.state.borrow_mut().cell_sweep = None;
                press(editor, id, (1, 1), (false, false));
                assert!(!sweep((1, 1), (3, 2)));
                assert_eq!(areas(editor), [(1, 1, 1, 1)]);
            });
        });
    }
}
