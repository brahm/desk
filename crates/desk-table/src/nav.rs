// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Selecting cells and moving among them with the keyboard (matrix rows
//! TAB-07 and TAB-08).
//!
//! The rules are those of the table on page 183 of the Pages '09 guide,
//! which the current Pages keeps: the arrows move one cell, Tab and
//! Shift-Tab go through the cells in reading order, and Tab in the last
//! cell does what the option of the table says ([`LastCellTab`]). A merged
//! cell counts as one cell: a move leaves it from its edge, and a
//! selection that touches it takes it whole.
//!
//! These are pure functions of the table, so that the three apps answer
//! the keys the same way and the rules can be tested without a window; the
//! apps only turn keys into [`Step`]s and act on the [`Landing`].

use crate::{Area, CellText, LastCellTab, Table, Value, Values};

/// A move of the cell in focus, as a key asks for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Up arrow, or Shift-Return.
    Up,
    /// Down arrow.
    Down,
    /// Return when it moves to the next cell.
    Below,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Tab: the next cell in reading order.
    Next,
    /// Shift-Tab: the previous cell in reading order.
    Previous,
}

/// Where a [`Step`] lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    /// On this cell, by row and column: the first cell of a merged cell.
    Cell(u32, u32),
    /// Return in the last row, or Tab in the last cell when the table adds
    /// a row: the app adds one at the end and goes to a cell of it.
    AddRow,
    /// Tab in the last column, when the table adds a column: the app adds
    /// one at the end and goes to its cell in the same row.
    AddColumn,
}

impl<T: CellText> Table<T> {
    /// The cells selected from `anchor` to `focus`, grown until no merged
    /// cell is cut by the edge of the selection (TAB-07).
    ///
    /// Growing once is not enough: taking in one merged cell can reach
    /// another, so it repeats until nothing changes.
    pub fn selection_area(&self, anchor: (u32, u32), focus: (u32, u32)) -> Area {
        let mut area = Area::between(anchor, focus);
        loop {
            let mut grown = area;
            for (r, c) in area.cells() {
                if let Some(merge) = self.merge_at(r, c) {
                    grown = grown.union(&merge);
                }
            }
            if grown == area {
                return area;
            }
            area = grown;
        }
    }

    /// Where `step` takes the cell in focus at `from` (TAB-08).
    ///
    /// The arrows stop at the edges of the table. Return in the last row
    /// lands on [`Landing::AddRow`]. Tab goes right and then to the first
    /// cell of the next row; Shift-Tab the other way, and stops at the first
    /// cell. Tab in the last cell lands on [`Landing::AddRow`] or wraps to
    /// the first cell, and in the last column on [`Landing::AddColumn`], as
    /// [`Self::last_cell_tab`] says for a table that is `on_sheet` or not.
    pub fn step(&self, from: (u32, u32), step: Step, on_sheet: bool) -> Landing {
        let (rows, cols) = (self.rows(), self.cols());
        let (mut r, mut c) = from;
        // Out of a merged cell, from its edge.
        let span = self.span(r, c);
        match step {
            Step::Up => r = span.row.saturating_sub(1),
            Step::Down => r = span.row_end().min(rows - 1),
            Step::Below if span.row_end() >= rows => return Landing::AddRow,
            Step::Below => r = span.row_end(),
            Step::Left => c = span.col.saturating_sub(1),
            Step::Right => c = span.col_end().min(cols - 1),
            Step::Next => {
                let last = self.last_cell_tab(on_sheet);
                if span.col_end() < cols {
                    c = span.col_end();
                } else if last == LastCellTab::AddColumn {
                    return Landing::AddColumn;
                } else if r + 1 < rows {
                    (r, c) = (r + 1, 0);
                } else if last == LastCellTab::AddRow {
                    return Landing::AddRow;
                } else {
                    (r, c) = (0, 0);
                }
            }
            Step::Previous => {
                if span.col > 0 {
                    c = span.col - 1;
                } else if r > 0 {
                    (r, c) = (r - 1, cols - 1);
                }
            }
        }
        // Onto a merged cell, at its first cell.
        let span = self.span(r, c);
        Landing::Cell(span.row, span.col)
    }

    /// What Tab does at the end of the table: what its option says, or what
    /// it does in Numbers on a sheet and in Pages and Keynote elsewhere.
    pub fn last_cell_tab(&self, on_sheet: bool) -> LastCellTab {
        let usual = match on_sheet {
            true => LastCellTab::AddColumn,
            false => LastCellTab::AddRow,
        };
        self.options.last_cell_tab.unwrap_or(usual)
    }

    /// Whether Return goes to the next cell: what the option of the table
    /// says, or what it does in Numbers, Pages and Keynote.
    pub fn return_moves(&self, on_sheet: bool) -> bool {
        self.options.return_moves.unwrap_or(on_sheet)
    }

    /// The first or the last cell that holds something in the row or the
    /// column of the cell at `from`: the first of the row for
    /// [`Step::Left`], the last of the column for [`Step::Down`]. None when
    /// they are all empty.
    pub fn end_value(&self, from: (u32, u32), step: Step, values: &Values) -> Option<(u32, u32)> {
        let holds = |&(row, col): &(u32, u32)| {
            !self.is_covered(row, col)
                && (!self.cell(row, col).content.is_empty()
                    || *values.get(row, col) != Value::Empty)
        };
        let (row, col) = from;
        match step {
            Step::Left | Step::Previous => (0..self.cols()).map(|c| (row, c)).find(holds),
            Step::Right | Step::Next => (0..self.cols()).rev().map(|c| (row, c)).find(holds),
            Step::Up => (0..self.rows()).map(|r| (r, col)).find(holds),
            Step::Down | Step::Below => (0..self.rows()).rev().map(|r| (r, col)).find(holds),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rows: u32, cols: u32) -> Table<String> {
        Table::new(rows, cols)
    }

    #[test]
    fn tab_07_a_selection_takes_in_whole_merged_cells() {
        let mut t = table(5, 5);
        // B2:C3 merged, and C4:D4, which a selection that takes in C3
        // must then reach.
        t.merge(Area::between((1, 1), (2, 2)), &crate::Locale::en_us())
            .unwrap();
        t.merge(Area::between((3, 2), (3, 3)), &crate::Locale::en_us())
            .unwrap();
        assert_eq!(
            t.selection_area((0, 0), (0, 3)),
            Area::between((0, 0), (0, 3))
        );
        assert_eq!(
            t.selection_area((0, 0), (1, 1)),
            Area::between((0, 0), (2, 2))
        );
        // From A4 to C3: the first merge reaches row 2 and column 2, then
        // the second takes in column 3.
        assert_eq!(
            t.selection_area((3, 0), (2, 2)),
            Area::between((1, 0), (3, 3))
        );
        // The anchor and the focus can be in any order.
        assert_eq!(
            t.selection_area((2, 2), (3, 0)),
            t.selection_area((3, 0), (2, 2))
        );
    }

    #[test]
    fn tab_08_arrows_stop_at_the_edges() {
        let t = table(3, 3);
        assert_eq!(t.step((0, 0), Step::Up, false), Landing::Cell(0, 0));
        assert_eq!(t.step((0, 0), Step::Left, false), Landing::Cell(0, 0));
        assert_eq!(t.step((2, 2), Step::Down, false), Landing::Cell(2, 2));
        assert_eq!(t.step((2, 2), Step::Right, false), Landing::Cell(2, 2));
        assert_eq!(t.step((1, 1), Step::Down, false), Landing::Cell(2, 1));
        assert_eq!(t.step((1, 1), Step::Right, false), Landing::Cell(1, 2));
    }

    #[test]
    fn tab_08_tab_goes_in_reading_order() {
        let t = table(2, 3);
        assert_eq!(t.step((0, 1), Step::Next, false), Landing::Cell(0, 2));
        assert_eq!(t.step((0, 2), Step::Next, false), Landing::Cell(1, 0));
        assert_eq!(t.step((1, 0), Step::Previous, false), Landing::Cell(0, 2));
        // Shift-Tab stops at the first cell.
        assert_eq!(t.step((0, 0), Step::Previous, false), Landing::Cell(0, 0));
    }

    #[test]
    fn tab_08_ntab_14_tab_at_the_end_follows_the_option_of_the_table() {
        let mut t = table(2, 2);
        let ends = |t: &Table<String>, on_sheet: bool| {
            [(0, 1), (1, 1)].map(|from| t.step(from, Step::Next, on_sheet))
        };
        // Pages and Keynote go on in the next row, and add one at the end.
        // Numbers adds a column to the row (NS-1586).
        assert_eq!(ends(&t, false), [Landing::Cell(1, 0), Landing::AddRow]);
        assert_eq!(ends(&t, true), [Landing::AddColumn; 2]);
        for on_sheet in [true, false] {
            t.options.last_cell_tab = Some(LastCellTab::AddRow);
            assert_eq!(ends(&t, on_sheet), [Landing::Cell(1, 0), Landing::AddRow]);
            t.options.last_cell_tab = Some(LastCellTab::AddColumn);
            assert_eq!(ends(&t, on_sheet), [Landing::AddColumn; 2]);
            t.options.last_cell_tab = Some(LastCellTab::Wrap);
            let (next, first) = (Landing::Cell(1, 0), Landing::Cell(0, 0));
            assert_eq!(ends(&t, on_sheet), [next, first]);
        }
    }

    #[test]
    fn ntab_14_return_in_the_last_row_adds_one() {
        let mut t = table(4, 3);
        assert_eq!(t.step((1, 2), Step::Below, true), Landing::Cell(2, 2));
        assert_eq!(t.step((3, 1), Step::Below, true), Landing::AddRow);
        t.merge(Area::between((2, 1), (3, 1)), &crate::Locale::en_us())
            .unwrap();
        assert_eq!(t.step((2, 1), Step::Below, true), Landing::AddRow);
    }

    #[test]
    fn tab_08_moves_leave_and_enter_merged_cells_by_their_edges() {
        let mut t = table(4, 4);
        t.merge(Area::between((1, 1), (2, 2)), &crate::Locale::en_us())
            .unwrap();
        // Into the merged cell: at its first cell, from any side.
        assert_eq!(t.step((0, 2), Step::Down, false), Landing::Cell(1, 1));
        assert_eq!(t.step((2, 0), Step::Right, false), Landing::Cell(1, 1));
        // Out of it: from its far edge, not from the cell in focus.
        assert_eq!(t.step((1, 1), Step::Down, false), Landing::Cell(3, 1));
        assert_eq!(t.step((1, 1), Step::Right, false), Landing::Cell(1, 3));
        assert_eq!(t.step((1, 1), Step::Next, false), Landing::Cell(1, 3));
        assert_eq!(t.step((1, 3), Step::Previous, false), Landing::Cell(1, 1));
    }
}
