// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Cells copied and pasted with all they have (T079, NCEL-10, NFOR-13): the
//! content, the formula, the format, the look, the lines, the rules and the
//! comment. The place where they stood goes along, as the references of a
//! formula are told from it.

use desk_formula::{Axis, Expr, Formula, Value};

use crate::cell::{Cell, CellText, Content, Num};
use crate::table::{Area, Table};
use crate::{Locale, Values};

/// What a paste takes of the cells copied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paste {
    /// All they have.
    Whole,
    /// Their content and its format, in the look of the cells where they go
    /// (NEST-04).
    MatchStyle,
    /// All they have, with the results of their formulas in place of these
    /// (NFOR-13).
    Results,
}

/// Cells copied.
#[derive(Clone, Debug, PartialEq)]
pub struct CopiedCells<T: CellText> {
    /// The cells, with their formulas as they are in the table they come from.
    pub cells: Table<T>,
    /// The same cells, with the results of their formulas.
    pub results: Table<T>,
    /// The row and the column where the first one stood.
    pub at: (u32, u32),
    /// Those of `cells` that were copied, for cells selected here and there.
    pub areas: Vec<Area>,
    /// Whether some of them have a formula, whose results can be pasted.
    pub has_formulas: bool,
}

/// The content of a cell that holds a value.
fn constant<T: CellText>(value: &Value) -> Content<T> {
    match value {
        Value::Empty => Content::Empty,
        Value::Number(n) => Content::Number(Num(*n)),
        Value::Bool(b) => Content::Bool(*b),
        Value::Date(d) => Content::Date(Num(*d)),
        Value::Duration(d) => Content::Duration(Num(*d)),
        Value::Text(text) => Content::Text(T::from_plain(text)),
        Value::Error(error) => Content::Text(T::from_plain(error.code())),
    }
}

impl<T: CellText> Table<T> {
    /// Copies the cells of some areas, with what their formulas give.
    pub fn copy_cells(&self, areas: &[Area], values: &Values) -> Option<CopiedCells<T>> {
        let areas = areas.iter().map(|area| self.clamped(*area));
        let around = areas.clone().reduce(|a, b| a.union(&b))?;
        let at = (around.row, around.col);
        let areas: Vec<Area> = areas
            .map(|area| Area {
                row: area.row - around.row,
                col: area.col - around.col,
                ..area
            })
            .collect();
        let mut cells = self.part(around, false);
        for merge in self.merges() {
            let whole = around.union(merge) == around;
            if whole {
                cells.merges_mut().add(Area {
                    row: merge.row - around.row,
                    col: merge.col - around.col,
                    ..*merge
                });
            }
        }
        let mut results = cells.clone();
        let mut has_formulas = false;
        for (r, c) in around.cells() {
            let (to_row, to_col) = (r - around.row, c - around.col);
            if !areas.iter().any(|area| area.contains(to_row, to_col)) {
                *cells.cell_mut(to_row, to_col) = Cell::default();
                *results.cell_mut(to_row, to_col) = Cell::default();
            } else if self.gives(r, c, values) {
                has_formulas = true;
                let format = self.format(values, r, c).clone();
                let cell = results.cell_mut(to_row, to_col);
                cell.content = constant(values.get(r, c));
                cell.format = format;
                cell.link = values.link(r, c).map(Into::into);
            }
        }
        Some(CopiedCells {
            cells,
            results,
            at,
            areas,
            has_formulas,
        })
    }

    /// Whether what a cell shows comes from a formula, its own or that of an
    /// array.
    fn gives(&self, row: u32, col: u32, values: &Values) -> bool {
        self.cell(row, col).content.formula().is_some() || values.array(row, col).is_some()
    }

    /// Adds the rows and the columns that copied cells need from the first of
    /// some areas, and gives the copy to paste, whose references that stay
    /// where they are follow the rows added when it is `own`, of this table.
    pub fn grow_for_cells(
        &mut self,
        to: &[Area],
        copied: &CopiedCells<T>,
        own: bool,
    ) -> CopiedCells<T> {
        let mut copied = copied.clone();
        let Some(first) = to.first() else {
            return copied;
        };
        if copied.is_one() || self.fills(to) {
            return copied;
        }
        let reach = first.row.saturating_add(copied.cells.rows());
        let (row_at, add) = self.rows_to_reach(first.row, reach);
        if add > 0 && self.insert_rows(row_at, add).is_ok() && own {
            copied = copied.after_lines(Axis::Rows, row_at, add);
        }
        let columns = first.col.saturating_add(copied.cells.cols());
        if columns > self.cols() {
            let _ = self.insert_cols(self.cols(), columns - self.cols());
        }
        copied
    }

    /// Pastes copied cells over those of some areas: one cell goes in each of
    /// them, and more than one from the first cell of the first area on, as
    /// far as the table reaches (see [`Table::grow_for_cells`]). One area of
    /// several cells is filled and no more: they repeat in it, and what is
    /// left over is cut (NS-0044). The cells where they landed.
    pub fn paste_cells(
        &mut self,
        to: &[Area],
        copied: &CopiedCells<T>,
        how: Paste,
        locale: &Locale,
    ) -> Vec<Area> {
        if copied.is_one() {
            for area in to {
                for at in self.clamped(*area).cells() {
                    if !self.is_covered(at.0, at.1) {
                        self.paste_at(Area::cell(at.0, at.1), copied, how, locale);
                    }
                }
            }
            return to.to_vec();
        }
        let Some(first) = to.first().map(|area| self.clamped(*area)) else {
            return Vec::new();
        };
        let (rows, cols) = (copied.cells.rows(), copied.cells.cols());
        if !self.fills(to) {
            let last_row = self.last_row_for(first.row).max(first.row + 1);
            let there = Area {
                rows: rows.min(last_row - first.row),
                cols: cols.min(self.cols() - first.col),
                ..first
            };
            self.paste_at(there, copied, how, locale);
            return vec![there];
        }
        for row in (first.row..first.row_end()).step_by(rows as usize) {
            for col in (first.col..first.col_end()).step_by(cols as usize) {
                let part = Area {
                    row,
                    col,
                    rows: rows.min(first.row_end() - row),
                    cols: cols.min(first.col_end() - col),
                };
                self.paste_at(part, copied, how, locale);
            }
        }
        vec![first]
    }

    /// Whether what is pasted fills the areas selected, in place of going from
    /// their first cell on: one area of more than a cell.
    fn fills(&self, to: &[Area]) -> bool {
        matches!(to, [area] if *area != self.span(area.row, area.col))
    }

    /// Pastes copied cells in an area no larger than they are.
    fn paste_at(&mut self, landed: Area, copied: &CopiedCells<T>, how: Paste, locale: &Locale) {
        let from = match how {
            Paste::Results => &copied.results,
            _ => &copied.cells,
        };
        let (row, col) = (landed.row, landed.col);
        // The cells pasted take the place of the merged ones they fall on.
        if !copied.is_one() {
            let merges = self.merges_mut();
            for merge in merges.over(&landed) {
                merges.remove(merge);
            }
        }
        let rows = i64::from(row) - i64::from(copied.at.0);
        let cols = i64::from(col) - i64::from(copied.at.1);
        for area in &copied.areas {
            let there = |(r, c): (u32, u32)| (r < landed.rows && c < landed.cols).then_some((r, c));
            for (r, c) in area.cells().filter_map(there) {
                let mut cell = from.cell(r, c).clone();
                cell.move_references(cols, rows);
                let own = self.cell_mut(row + r, col + c);
                cell.tracked = own.tracked.clone();
                if how == Paste::MatchStyle {
                    if let Content::Text(text) = &cell.content {
                        cell.content = Content::Text(T::from_plain(&text.plain()));
                    }
                    cell.style = own.style.clone();
                    cell.rules = own.rules.clone();
                    cell.link = None;
                }
                *own = cell;
            }
            let lines = Area {
                rows: area.rows.min(landed.rows.saturating_sub(area.row)),
                cols: area.cols.min(landed.cols.saturating_sub(area.col)),
                ..*area
            };
            if how != Paste::MatchStyle && lines.rows > 0 && lines.cols > 0 {
                self.put_own_lines((row + area.row, col + area.col), from, lines);
            }
        }
        let inside = |m: &&Area| m.row_end() <= landed.rows && m.col_end() <= landed.cols;
        for merge in from.merges().iter().filter(inside) {
            // One that would join a header to the body stays apart.
            let _ = self.merge(
                Area {
                    row: row + merge.row,
                    col: col + merge.col,
                    ..*merge
                },
                locale,
            );
        }
    }
}

impl<T: CellText> CopiedCells<T> {
    /// Whether one cell alone was copied, which fills each cell selected.
    pub fn is_one(&self) -> bool {
        (self.cells.rows(), self.cells.cols()) == (1, 1)
    }

    /// A table of its own with the cells, or with their results.
    pub fn table(&self, results: bool) -> Table<T> {
        let mut table = if results { &self.results } else { &self.cells }.clone();
        for (r, c) in table.whole().cells() {
            let cell = table.cell(r, c);
            if cell.content.formula().is_some() || !cell.rules.is_empty() {
                let (row, col) = (i64::from(self.at.0), i64::from(self.at.1));
                table.cell_mut(r, c).move_references(-col, -row);
            }
        }
        table
    }

    /// The cells once `count` lines were added before line `at` of the table
    /// they are from: the references that stay where they are go along with
    /// the cells they name.
    pub fn after_lines(mut self, axis: Axis, at: u32, count: u32) -> Self {
        for (r, c) in self.cells.whole().cells() {
            let Content::Formula(text) = &self.cells.cell(r, c).content else {
                continue;
            };
            let Ok(formula) = Formula::parse(text) else {
                continue;
            };
            let formula = formula.map_references(&mut |table, part| {
                // Only what a sign keeps in its line follows it.
                let fixed = |cell: &desk_formula::CellRef| match axis {
                    Axis::Rows => cell.row_abs,
                    Axis::Columns => cell.col_abs,
                };
                let follows = table.is_none()
                    && match part {
                        Expr::Cell(cell) | Expr::Spilled(cell) => fixed(cell),
                        Expr::Range(a, b) => fixed(a) && fixed(b),
                        Expr::Lines(of, a, b) => *of == axis && fixed(a) && fixed(b),
                        _ => false,
                    };
                follows.then(|| {
                    let part = Formula { expr: part.clone() };
                    part.shifted(axis, at, i64::from(count)).expr
                })
            });
            self.cells.cell_mut(r, c).content = Content::Formula(formula.to_string());
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Border, CellFill as Fill, Rgba, parse_input};

    const RED: Fill = Fill::Color(Rgba::rgb(200, 0, 0));
    const BLUE: Fill = Fill::Color(Rgba::rgb(0, 0, 200));

    /// Prices in B2:B4, twice each in C2:C4, with their sum in B5.
    fn prices() -> Table<String> {
        let en = Locale::en_us();
        let mut table = Table::new(6, 5);
        for (row, price) in ["$10", "$20", "$30"].into_iter().enumerate() {
            let row = row as u32 + 1;
            table.type_text(row, 1, price, &en);
            table.type_text(row, 2, &format!("=B{}*2", row + 1), &en);
        }
        table.type_text(4, 1, "=SUM(B2:B4)", &en);
        table
    }

    fn copied(table: &Table<String>, areas: &[Area]) -> CopiedCells<String> {
        let values = table.values(0.0, &Locale::en_us());
        table.copy_cells(areas, &values).unwrap()
    }

    fn one(row: u32, col: u32) -> Area {
        Area::between((row, col), (row, col))
    }

    fn shown(table: &Table<String>, row: u32, col: u32) -> String {
        let en = Locale::en_us();
        table.shown(&table.values(0.0, &en), row, col, &en).text
    }

    /// T079 AC-1, T079 AC-2 and T079 AC-4: cells go with all they have, and
    /// the references of their formulas move along.
    #[test]
    fn t079_cells_are_pasted_with_all_they_have() {
        let en = Locale::en_us();
        let mut table = prices();
        table.set_cell_fill(1, 2, Some(RED));
        let thick = Some(Border::solid(3000, Rgba::BLACK));
        table.set_h_border(1, 2, thick);
        let copy = copied(&table, &[Area::between((1, 1), (3, 2))]);
        assert!(copy.has_formulas);

        let mut other: Table<String> = Table::new(3, 3);
        let to = [one(1, 2)];
        let copy = other.grow_for_cells(&to, &copy, false);
        assert_eq!((other.rows(), other.cols()), (4, 4));
        let landed = other.paste_cells(&to, &copy, Paste::Whole, &en);
        assert_eq!(landed, [Area::between((1, 2), (3, 3))]);
        assert_eq!(other.cell(1, 3).content.formula(), Some("=C2*2"));
        assert_eq!(shown(&other, 3, 3), "$60.00");
        assert_eq!(other.cell_fill(1, 3), Some(RED));
        assert_eq!(other.h_border(1, 3), thick);
        assert_eq!(other.h_border(2, 3), other.h_border(2, 1));
    }

    /// T079 AC-4: cells copied over others of their table, as a drag with Alt
    /// does.
    #[test]
    fn t079_tab_26_a_copy_in_the_same_table_moves_its_references() {
        let mut table = prices();
        let copy = copied(&table, &[Area::between((1, 1), (4, 1))]);
        table.paste_cells(&[one(1, 3)], &copy, Paste::Whole, &Locale::en_us());
        assert_eq!(table.cell(1, 1).content, table.cell(1, 3).content);
        assert_eq!(table.cell(4, 3).content.formula(), Some("=SUM(D2:D4)"));
    }

    /// T079 AC-3: one cell goes in each cell selected.
    #[test]
    fn t079_one_cell_fills_those_selected() {
        let mut table = prices();
        let copy = copied(&table, &[one(1, 2)]);
        let to = [one(4, 2), Area::between((1, 3), (2, 4))];
        table.paste_cells(&to, &copy, Paste::Whole, &Locale::en_us());
        assert_eq!(table.cell(4, 2).content.formula(), Some("=B5*2"));
        assert_eq!(table.cell(2, 3).content.formula(), Some("=C3*2"));
        assert_eq!(table.cell(1, 4).content.formula(), Some("=D2*2"));
        assert!(table.cell(3, 3).content.is_empty());
    }

    /// T079 AC-3: cells copied here and there leave alone those between them.
    #[test]
    fn t079_cells_between_those_copied_stay() {
        let en = Locale::en_us();
        let mut table = prices();
        let copy = copied(&table, &[one(1, 1), one(3, 1)]);
        table.type_text(2, 4, "stays", &en);
        table.paste_cells(&[one(1, 4)], &copy, Paste::Whole, &en);
        let texts = [1, 2, 3].map(|row| shown(&table, row, 4));
        assert_eq!(texts, ["$10.00", "stays", "$30.00"]);
    }

    /// T079 AC-5: merged cells come merged, over the merged ones that were
    /// there.
    #[test]
    fn t079_merged_cells_come_merged() {
        let en = Locale::en_us();
        let mut table: Table<String> = Table::new(6, 5);
        table.type_text(1, 1, "wide", &en);
        table.merge(Area::between((1, 1), (1, 2)), &en).unwrap();
        table.merge(Area::between((4, 2), (5, 2)), &en).unwrap();
        let copy = copied(&table, &[Area::between((1, 1), (2, 2))]);
        table.paste_cells(&[one(4, 1)], &copy, Paste::Whole, &en);
        assert_eq!(table.span(4, 1), Area::between((4, 1), (4, 2)));
        assert_eq!(shown(&table, 4, 1), "wide");
        assert_eq!(table.merges().len(), 2);
    }

    /// T079 AC-6: Paste and Match Style brings the content and its format.
    #[test]
    fn t079_the_look_of_the_cells_stays_when_the_style_is_matched() {
        let en = Locale::en_us();
        let mut table = prices();
        table.set_cell_fill(1, 1, Some(RED));
        table.set_cell_fill(4, 4, Some(BLUE));
        let (_, percent) = parse_input::<String>("5%", &Default::default(), &en);
        table.cell_mut(4, 4).format = percent.unwrap();
        let copy = copied(&table, &[one(1, 1)]);
        table.paste_cells(&[one(4, 4)], &copy, Paste::MatchStyle, &en);
        assert_eq!(shown(&table, 4, 4), "$10.00");
        assert_eq!(table.cell_fill(4, 4), Some(BLUE));
    }

    /// T079 AC-7: Paste Formula Results brings what the formulas gave, as it
    /// shows, with the look of the cells.
    #[test]
    fn t079_the_results_take_the_place_of_the_formulas() {
        let en = Locale::en_us();
        let mut table = prices();
        table.set_cell_fill(4, 1, Some(RED));
        let copy = copied(&table, &[one(4, 1)]);
        table.type_text(1, 1, "$100", &en);
        table.paste_cells(&[one(4, 4)], &copy, Paste::Results, &en);
        assert_eq!(table.cell(4, 4).content, Content::Number(Num(60.0)));
        assert_eq!(shown(&table, 4, 4), "$60.00");
        assert_eq!(table.cell_fill(4, 4), Some(RED));
        assert!(!copied(&table, &[one(1, 1)]).has_formulas);
    }

    /// T079 AC-8: a table of its own with the cells, whose formulas read them.
    #[test]
    fn t079_cells_make_a_table_of_their_own() {
        let table = prices();
        let copy = copied(&table, &[Area::between((1, 1), (3, 2))]);
        let own = copy.table(false);
        assert_eq!((own.rows(), own.cols()), (3, 2));
        assert_eq!(own.cell(2, 1).content.formula(), Some("=A3*2"));
        assert!(copy.table(true).cell(2, 1).content.formula().is_none());
    }

    /// T079 AC-9: a reference kept in its row follows the rows added before
    /// it, and one that moves does not.
    #[test]
    fn t079_a_kept_reference_follows_the_lines_added() {
        let en = Locale::en_us();
        let mut table = prices();
        table.type_text(3, 3, "=B$5+B3", &en);
        let copy = copied(&table, &[one(3, 3)]).after_lines(Axis::Rows, 2, 1);
        table.insert_rows(2, 1).unwrap();
        table.paste_cells(&[one(2, 3)], &copy, Paste::Whole, &en);
        assert_eq!(table.cell(2, 3).content.formula(), Some("=B$6+B2"));
    }
}
