// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The rules that highlight the selected cells (T090,
//! B-122-look-of-tables AC-1 to AC-9). The cells that a rule compares with
//! are seen from the first cell selected: in the others they are moved along.

use std::rc::Rc;
use std::sync::Arc;

use desk_model::table::{Area, CellRef, Rule, moved_rules};
use desk_model::{ObjectKind, Table};

use super::TextEditor;
use super::tables::CellSelection;

/// The rules of a cell.
type Rules = Arc<[Rule]>;

/// The name of the changes of the rules in the history.
const NAME: &str = "Conditional Highlighting";

/// What takes the address of the cell clicked next.
pub(super) type Pick = Rc<dyn Fn(CellRef)>;

/// The rules of a cell as the cell at `from` sees them.
fn seen_from(table: &Table, cell: (u32, u32), from: (u32, u32)) -> Arc<[Rule]> {
    let away = |a: u32, b: u32| i64::from(a) - i64::from(b);
    let (cols, rows) = (away(from.1, cell.1), away(from.0, cell.0));
    moved_rules(&table.cell(cell.0, cell.1).rules, cols, rows)
}

/// The new rules of a cell, with each of those it had as it was: one that names
/// a cell which the first cell cannot see lost it on the way there and `back`.
fn kept_rules(new: Rules, back: &Rules, had: &Rules) -> Rules {
    if same(back, had) {
        return new;
    }
    let mut left: Vec<_> = back.iter().zip(had.iter()).collect();
    let kept = new.iter().map(|rule| {
        let at = left.iter().position(|(back, _)| *back == rule);
        at.map_or(rule, |at| left.remove(at).1).clone()
    });
    kept.collect()
}

fn same(a: &Arc<[Rule]>, b: &Arc<[Rule]>) -> bool {
    Arc::ptr_eq(a, b) || a == b
}

/// The first cell of the places selected.
fn first_of(areas: &[Area]) -> Option<(u32, u32)> {
    areas.first().map(|area| (area.row, area.col))
}

/// The cells for which `wanted` holds, in few areas: those one over another
/// in a column, and the equal ones beside them.
fn areas_where(table: &Table, wanted: impl Fn(u32, u32) -> bool) -> Vec<Area> {
    let mut all: Vec<Area> = Vec::new();
    // Where the areas that end at the column before start in `all`.
    let mut before = 0;
    for col in 0..table.cols() {
        let mut runs: Vec<Area> = Vec::new();
        for row in 0..table.rows() {
            if table.is_covered(row, col) || !wanted(row, col) {
                continue;
            }
            let span = table.span(row, col);
            if (span.rows, span.cols) != (1, 1) {
                all.insert(before, span);
                before += 1;
                continue;
            }
            match runs.last_mut().filter(|run| run.row_end() == row) {
                Some(run) => run.rows += 1,
                None => runs.push(Area::cell(row, col)),
            }
        }
        let mut open: Vec<Area> = all.split_off(before);
        let mut new = Vec::new();
        for run in runs {
            let beside = |a: &Area| (a.row, a.rows, a.col_end()) == (run.row, run.rows, col);
            match open.iter().position(beside) {
                Some(at) => {
                    let mut wider = open.remove(at);
                    wider.cols += 1;
                    new.push(wider);
                }
                None => new.push(run),
            }
        }
        all.append(&mut open);
        before = all.len();
        all.append(&mut new);
    }
    all
}

impl TextEditor {
    /// The rules of the selected cells, or none when they differ.
    pub fn cell_rules(&self) -> Option<Arc<[Rule]>> {
        let (table, areas) = self.table_areas(true)?;
        let from = first_of(&areas)?;
        let rules = &table.cell(from.0, from.1).rules;
        areas
            .iter()
            .flat_map(Area::cells)
            .all(|cell| same(&seen_from(&table, cell, from), rules))
            .then(|| rules.clone())
    }

    /// Changes the rules of each of the selected cells; as part of the last
    /// change of them when `continuing`.
    pub fn change_cell_rules(&self, change: impl Fn(&mut Vec<Rule>), continuing: bool) {
        let areas = self.areas_to_change();
        let Some(from) = first_of(&areas) else {
            return;
        };
        let change = |table: &mut Table| {
            // Most cells have the rules of the one before.
            let mut last: Option<(Rules, Rules)> = None;
            for (row, col) in areas.iter().flat_map(Area::cells) {
                let was = seen_from(table, (row, col), from);
                let now = match last.take().filter(|(own, _)| same(own, &was)) {
                    Some((_, now)) => now,
                    None => {
                        let mut rules = was.to_vec();
                        change(&mut rules);
                        rules.into()
                    }
                };
                let away = |a: u32, b: u32| i64::from(a) - i64::from(b);
                let back = |rules| moved_rules(rules, away(col, from.1), away(row, from.0));
                let own = kept_rules(back(&now), &back(&was), &table.cell(row, col).rules);
                if own != table.cell(row, col).rules {
                    table.cell_mut(row, col).rules = own;
                }
                last = Some((was, now));
            }
        };
        if !continuing {
            self.change_table(NAME, |table, _| change(table));
            return;
        }
        let Some((table, _)) = self.table_selection() else {
            return;
        };
        let mut object = self.object_by_id(self.selected_objects()[0]);
        let mut changed = (*table).clone();
        change(&mut changed);
        if object.locked || changed == *table {
            return;
        }
        let (width, height) = self.table_size(&changed);
        object.kind = ObjectKind::Table(Arc::new(changed));
        object.frame.width = desk_model::Length::from_pt(width);
        object.frame.height = desk_model::Length::from_pt(height);
        self.edit_objects(NAME, vec![object], true);
        self.show_cells();
    }

    /// Gives all the selected cells the rules of each of them, once.
    pub fn combine_cell_rules(&self) {
        let Some((table, areas)) = self.table_areas(false) else {
            return;
        };
        let Some(from) = first_of(&areas) else {
            return;
        };
        let mut all: Vec<Rule> = Vec::new();
        let mut last: Option<Arc<[Rule]>> = None;
        for cell in areas.iter().flat_map(Area::cells) {
            let rules = seen_from(&table, cell, from);
            if last.as_ref().is_some_and(|last| same(last, &rules)) {
                continue;
            }
            for (index, rule) in rules.iter().enumerate() {
                let copies = |of: &[Rule]| of.iter().filter(|other| *other == rule).count();
                // Two rules of a cell whose cells the first one cannot see
                // look the same from there.
                if copies(&all) < copies(&rules[..=index]) {
                    all.push(rule.clone());
                }
            }
            last = Some(rules);
        }
        self.change_cell_rules(|rules| rules.clone_from(&all), false);
    }

    /// Selects the cells of the table that have the rules of the first one
    /// selected.
    pub fn select_matching_rules(&self) {
        self.leave_cell_for_change();
        let (Some((table, areas)), Some(&id)) =
            (self.table_areas(false), self.selected_objects().first())
        else {
            return;
        };
        let Some(from) = first_of(&areas) else {
            return;
        };
        let rules = &table.cell(from.0, from.1).rules;
        if rules.is_empty() {
            return;
        }
        let mut found = areas_where(&table, |row, col| {
            same(&seen_from(&table, (row, col), from), rules)
        });
        // The place of the keyboard is that of the cell asked about.
        let own = found.iter().position(|a| a.contains(from.0, from.1));
        let first = found.remove(own.unwrap_or(0));
        let cells = CellSelection {
            id,
            anchor: (first.row, first.col),
            focus: (first.row_end() - 1, first.col_end() - 1),
        };
        self.mark_places(cells, found);
    }

    /// Gives the address of the cell of the selected table that is clicked
    /// next to `pick`, in place of selecting the cell; none stops waiting.
    pub fn pick_cell(&self, pick: Option<Rc<dyn Fn(CellRef)>>) {
        self.state.borrow_mut().pick = pick;
    }

    /// Whether a value of a rule waits for a click on a cell.
    pub fn waits_for_cell(&self) -> bool {
        self.state.borrow().pick.is_some()
    }

    /// Answers a click on a cell that a value of a rule waits for.
    pub(crate) fn picks_cell(&self, cell: (u32, u32)) -> bool {
        let pick = self.state.borrow_mut().pick.take();
        let picked = pick.is_some();
        if let Some(pick) = pick {
            pick(CellRef::new(cell.1, cell.0));
        }
        picked
    }
}

#[cfg(test)]
mod tests {
    use super::super::surfaces_test::{changes, last, on_every_surface, select_cells};
    use super::*;
    use desk_model::NodeId;
    use desk_model::table::{Condition, Locale, Num, Operand, Rgba, RuleKind, RuleStyle};

    fn greater(than: Operand) -> Rule {
        Rule {
            kind: RuleKind::Number,
            condition: Condition::Greater(than),
            style: RuleStyle {
                fill: Some(Rgba::rgb(255, 0, 0)),
                ..RuleStyle::default()
            },
        }
    }

    fn cell(name: &str) -> Operand {
        Operand::Cell(CellRef::parse(name).unwrap())
    }

    fn of(editor: &TextEditor, id: NodeId, row: u32, col: u32) -> Vec<Rule> {
        editor.table_of(id).unwrap().cell(row, col).rules.to_vec()
    }

    /// T090, S127 (AC-1, AC-7, AC-11): the cell that a rule names moves
    /// along with each cell, and a change is a step of Undo.
    #[test]
    fn b122_t090_s127_the_rules_of_cells_change_together() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table();
                let id = last(editor);
                editor.change_table("Test", |table, _| {
                    for row in 1..4 {
                        table.type_text(row, 1, &row.to_string(), &Locale::en_us());
                    }
                });
                select_cells(editor, id, (1, 1), (3, 1));
                changes(editor, "a rule", || {
                    let rule = greater(Operand::Number(Num(1.5)));
                    editor.change_cell_rules(|rules| rules.push(rule.clone()), false);
                });
                select_cells(editor, id, (1, 1), (3, 1));
                let set = |than: Operand, continuing| {
                    editor.change_cell_rules(
                        |rules| *rules = vec![greater(than.clone())],
                        continuing,
                    );
                };
                set(cell("A1"), false);
                assert_eq!(of(editor, id, 1, 1), [greater(cell("A1"))], "{surface}");
                assert_eq!(of(editor, id, 3, 1), [greater(cell("A3"))], "{surface}");
                assert_eq!(editor.cell_rules().unwrap()[..], [greater(cell("A1"))]);
                // What follows a field that is typed in joins its change.
                set(cell("$A$1"), true);
                set(cell("$A$2"), true);
                assert_eq!(of(editor, id, 3, 1), [greater(cell("$A$2"))]);
                editor.undo();
                assert!(of(editor, id, 3, 1).len() == 1);
                assert_ne!(of(editor, id, 3, 1), [greater(cell("$A$2"))]);
            });
        });
    }

    /// T090 (AC-1, AC-8): a cell keeps a rule that names a cell which the first
    /// one selected cannot see, because it is out of the table from there.
    #[test]
    fn b122_t090_a_change_keeps_the_rules_that_cells_had() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table();
                let id = last(editor);
                let n = greater(Operand::Number(Num(5.0)));
                let own = [
                    greater(cell("B2")),
                    greater(cell("A1")),
                    greater(cell("B3")),
                ];
                editor.change_table("Test", |table, _| {
                    table.cell_mut(3, 1).rules = own.clone().into();
                });
                select_cells(editor, id, (1, 1), (3, 1));
                editor.change_cell_rules(|rules| rules.push(n.clone()), false);
                let new = std::slice::from_ref(&n);
                assert_eq!(of(editor, id, 1, 1), new, "{surface}");
                let with_new = [&own[..], new].concat();
                assert_eq!(of(editor, id, 3, 1), with_new, "{surface}");
                editor.combine_cell_rules();
                let kept = of(editor, id, 3, 1);
                assert!(own.iter().all(|rule| kept.contains(rule)), "{surface}");
            });
        });
    }

    /// T090 (AC-8, AC-9; NS-0412): the rules of several cells are put
    /// together, and the cells that have them are found.
    #[test]
    fn b122_t090_rules_are_combined_and_found() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table();
                let id = last(editor);
                let n = |n: f64| greater(Operand::Number(Num(n)));
                editor.change_table("Test", |table, _| {
                    table.cell_mut(1, 1).rules = [greater(cell("A1"))].into();
                    table.cell_mut(2, 1).rules = [greater(cell("A2")), n(5.0)].into();
                    table.cell_mut(4, 0).rules = [n(5.0)].into();
                });
                select_cells(editor, id, (1, 1), (3, 1));
                assert!(editor.cell_rules().is_none(), "{surface}");
                editor.combine_cell_rules();
                let all = [greater(cell("A1")), n(5.0)];
                assert_eq!(editor.cell_rules().unwrap()[..], all, "{surface}");
                assert_eq!(of(editor, id, 3, 1), [greater(cell("A3")), n(5.0)]);
                editor.change_table("Test", |table, _| {
                    table.cell_mut(1, 2).rules = [greater(cell("B1")), n(5.0)].into();
                });
                select_cells(editor, id, (2, 1), (2, 1));
                editor.select_matching_rules();
                let (_, mut areas) = editor.table_areas(false).unwrap();
                areas.sort_by_key(|a| a.col);
                assert_eq!(areas.len(), 2);
                assert_eq!((areas[0].row, areas[0].rows, areas[0].col), (1, 3, 1));
                assert_eq!(areas[1], Area::cell(1, 2));
                editor.change_cell_rules(Vec::clear, false);
                assert!(of(editor, id, 3, 1).is_empty() && of(editor, id, 1, 2).is_empty());
                assert_eq!(of(editor, id, 4, 0), [n(5.0)]);
            });
        });
    }

    #[test]
    fn b122_t090_cells_found_make_few_areas() {
        let table = Table::new(4, 4);
        let of = |cells: &[(u32, u32)]| areas_where(&table, |r, c| cells.contains(&(r, c)));
        let area = |row, col, rows, cols| Area {
            row,
            col,
            rows,
            cols,
        };
        assert_eq!(of(&[]), []);
        assert_eq!(of(&[(0, 0), (0, 1), (1, 0), (1, 1)]), [area(0, 0, 2, 2)]);
        assert_eq!(
            of(&[(0, 0), (1, 0), (1, 1), (3, 1), (3, 2), (3, 3)]),
            [area(0, 0, 2, 1), area(1, 1, 1, 1), area(3, 1, 1, 3)]
        );
        let mut table = Table::new(3, 3);
        table.set_header_rows(0).unwrap();
        table.set_header_cols(0).unwrap();
        table.merge(area(0, 0, 2, 2), &Locale::en_us()).unwrap();
        let all = areas_where(&table, |_, _| true);
        assert_eq!(all, [area(0, 0, 2, 2), area(2, 0, 1, 2), area(0, 2, 3, 1)]);
    }
}
