// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Why a cell has an error or a warning, and what a formula gives while it is
//! typed (T109-formula-errors).

use desk_formula::{Fault, evaluate, explain};

use super::*;
use crate::table::Area;

/// The most values of a list that show.
const MOST_SHOWN: usize = 50;

/// Why a formula has an error, or what it warns of.
#[derive(Clone, Debug, PartialEq)]
pub enum Reason {
    /// A part of it gives an error of a kind.
    Part(ErrorKind, Fault),
    /// It reads a cell with an error, in the table named when it is another.
    Cell(CellRef, Option<TableName>),
    /// Its values have no room while these cells hold something.
    Taken(Area),
    /// Its values need so many rows and columns after those of the table.
    Short {
        /// The rows.
        rows: u32,
        /// The columns.
        cols: u32,
    },
    /// A warning: it added a number to a duration, which lost its units.
    UnitsLost,
}

/// A cell of a table of a book, by the place of the table, its row and its
/// column.
type Place = (usize, u32, u32);

impl Values {
    /// The cell whose formula fills a cell with its values, or the cell itself.
    pub fn source(&self, row: u32, col: u32) -> (u32, u32) {
        let fills = |((r, c), (rows, cols)): &(&(u32, u32), &(u32, u32))| {
            (*r..r + rows).contains(&row) && (*c..c + cols).contains(&col)
        };
        let found = self.arrays.iter().find(fills);
        found.map_or((row, col), |(at, _)| *at)
    }

    /// Whether the formula of a cell gives a warning with its value.
    pub fn warns(&self, row: u32, col: u32) -> bool {
        self.warned.contains(&(row, col)) && !matches!(self.get(row, col), Value::Error(_))
    }
}

impl<T: CellText + 'static> Book<'_, T> {
    /// Computes a formula in the place of a cell again, with the values that
    /// the tables have. None for a text that is no formula.
    fn again<R>(
        &self,
        (at, row, col): Place,
        text: &str,
        now: f64,
        locale: &Locale,
        with: impl FnOnce(&Evaluator<'_, T>, &Formula) -> R,
    ) -> Option<R> {
        let formula = Formula::parse(text).ok()?;
        Some(self.with_values((at, row, col), now, locale, |eval| {
            with(eval, &eval.bind(0, &formula))
        }))
    }

    /// Computes in the place of a cell, with the values that the tables have.
    fn with_values<R>(
        &self,
        (at, row, col): Place,
        now: f64,
        locale: &Locale,
        with: impl FnOnce(&Evaluator<'_, T>) -> R,
    ) -> R {
        let tables = self.read_from(at);
        let places = tables.iter().copied().zip(0..).collect();
        let part = |place: &usize| {
            let of = self.places().get(*place)?;
            Some(Part::of(of, *place, Some(self.values(*place, now, locale))))
        };
        let parts: Vec<_> = tables.iter().filter_map(part).collect();
        let spills = Spills::default();
        let eval = Evaluator::new(self, (&parts, &places), &spills, (now, locale), MAX_WORK);
        eval.here.set(Some(CellRef::new(col, row)));
        with(&eval)
    }

    /// What some formulas give in a table, as text; none for one with an error
    /// (T105-quick-formulas AC-8).
    pub fn calculations(
        &self,
        at: usize,
        formulas: &[String],
        now: f64,
        locale: &Locale,
    ) -> Vec<Option<String>> {
        let _scope = share_work();
        self.with_values((at, 0, 0), now, locale, |eval| {
            let of = |text: &String| {
                let formula = eval.bind(0, &Formula::parse(text).ok()?);
                let computed = evaluate(&formula, eval);
                let error = |value: &Value| matches!(value, Value::Error(_));
                let format = format_of(&formula.expr, eval).unwrap_or_default();
                let fails = computed.values.iter().any(error);
                (!fails).then(|| list(&computed, &format, locale))
            };
            formulas.iter().map(of).collect()
        })
    }

    /// Why a cell of a table has an error, or what it warns of; none for one
    /// with neither.
    pub fn reason(&self, (at, row, col): Place, now: f64, locale: &Locale) -> Option<Reason> {
        let _scope = share_work();
        let values = self.values(at, now, locale);
        let Value::Error(error) = *values.get(row, col) else {
            return values.warns(row, col).then_some(Reason::UnitsLost);
        };
        let (row, col) = values.source(row, col);
        let table = self.places().get(at)?.table;
        let text = table.cell(row, col).content.formula()?;
        if values.circular.contains(&(row, col)) {
            return Some(Reason::Part(ErrorKind::Circular, Fault::Itself));
        }
        let place = (at, row, col);
        let reason = self.again(place, text, now, locale, |eval, formula| {
            let found = eval.reason(formula, error);
            found.or_else(|| eval.no_room(formula, error))
        });
        let itself = Reason::Part(error, Fault::Itself);
        let reason = reason.flatten().unwrap_or(itself.clone());
        // A name that nothing has is an error in what was computed.
        let lost = (reason == itself).then(|| self.lost_name(place, text));
        Some(
            lost.flatten()
                .map_or(reason, |name| Reason::Part(error, Fault::Name(name))),
        )
    }

    /// The first name in a formula that no table has, or no header.
    fn lost_name(&self, (at, ..): Place, text: &str) -> Option<String> {
        let formula = Formula::parse(text).ok()?;
        let mut lost = None;
        formula.map_references(&mut |table, part| {
            let of = table.map_or(Some(at), |name| self.find(at, name));
            let missing = match (of.and_then(|at| self.places().get(at)), part) {
                (None, _) => table.map(|name| name.table.clone()),
                (Some(place), Expr::Header(name)) => {
                    let cells = place.table.cells_named(&Names::of(place.table), part);
                    matches!(cells, Expr::Error(_)).then(|| name.clone())
                }
                _ => None,
            };
            lost = lost.take().or(missing);
            None
        });
        lost
    }

    /// What the formula of a cell gives, or a `part` of it: its value as the
    /// cell shows it, or its values in a list (NS-0733, NS-0734).
    pub fn result(
        &self,
        (at, row, col): Place,
        part: Option<&str>,
        now: f64,
        locale: &Locale,
    ) -> Result<String, Reason> {
        let _scope = share_work();
        let syntax = || Reason::Part(ErrorKind::Syntax, Fault::Itself);
        let table = self.places().get(at).ok_or_else(syntax)?.table;
        let values = self.values(at, now, locale);
        let error = matches!(values.get(row, col), Value::Error(_));
        if part.is_none() && error {
            return Err(self
                .reason((at, row, col), now, locale)
                .unwrap_or_else(syntax));
        }
        let one = values.array(row, col).is_none_or(|shape| shape == (1, 1));
        if part.is_none() && one {
            return Ok(table.shown(&values, row, col, locale).text);
        }
        let text = part.or(table.cell(row, col).content.formula());
        let text = text.ok_or_else(syntax)?;
        let list = self.again((at, row, col), text, now, locale, |eval, formula| {
            let computed = evaluate(formula, eval);
            if let [Value::Error(error)] = computed.values[..] {
                let itself = Reason::Part(error, Fault::Itself);
                return Err(eval.reason(formula, error).unwrap_or(itself));
            }
            let format = format_of(&formula.expr, eval).unwrap_or_default();
            Ok(list(&computed, &format, locale))
        });
        list.unwrap_or_else(|| Err(syntax()))
    }
}

impl<T: CellText> Evaluator<'_, T> {
    /// The part of a formula that gives an error, or the cell that it reads.
    fn reason(&self, formula: &Formula, error: ErrorKind) -> Option<Reason> {
        Some(match explain(formula, self, error)? {
            Fault::Cell(cell) => {
                let other = table_start(cell.col) != 0;
                let at = CellRef::new(cell.col % TABLE_COLUMNS, cell.row);
                Reason::Cell(at, other.then(|| self.named(cell.col)))
            }
            fault => Reason::Part(error, fault),
        })
    }

    /// The name of the table that a column is of, with its sheet when it is not
    /// that of the formula.
    fn named(&self, col: u32) -> TableName {
        let name = self.table_name(col);
        let own = self.table_name(0).sheet;
        TableName {
            sheet: name.sheet.filter(|sheet| own.as_ref() != Some(sheet)),
            ..name
        }
    }

    /// What the values of a formula lack to fill their cells.
    fn no_room(&self, formula: &Formula, error: ErrorKind) -> Option<Reason> {
        let here = self.here.get().filter(|_| error == ErrorKind::Spill)?;
        let (part, _) = self.part(here.col)?;
        let (rows, cols) = evaluate(formula, self).shape();
        let (rows, cols) = (rows as u32, cols as u32);
        let short =
            |first: u32, count: u32, all: u32| (first.saturating_add(count)).saturating_sub(all);
        let (more_rows, more_cols) = (
            short(here.row, rows, part.table.rows()),
            short(here.col, cols, part.table.cols()),
        );
        if (more_rows, more_cols) != (0, 0) {
            return Some(Reason::Short {
                rows: more_rows,
                cols: more_cols,
            });
        }
        // Those after the cell of the formula, when they are in one line.
        let (down, across) = (u32::from(cols == 1), u32::from(rows == 1 && cols > 1));
        Some(Reason::Taken(Area {
            row: here.row + down,
            col: here.col + across,
            rows: rows - down,
            cols: cols - across,
        }))
    }
}

/// The values of an array as it is typed: a comma between columns and a
/// semicolon between rows.
fn list(computed: &Computed, format: &Format, locale: &Locale) -> String {
    let show = |value: &Value| match value {
        Value::Text(text) => format!("\"{text}\""),
        value => format.written_for(value).show(value, locale).text,
    };
    if let [value] = &computed.values[..] {
        return show(value);
    }
    let mut out = String::from("{");
    for (at, value) in computed.values.iter().enumerate() {
        if at == MOST_SHOWN {
            out.push('…');
            break;
        }
        out += &show(value);
        if at + 1 < computed.values.len() {
            let ends_row = (at + 1) % computed.cols.max(1) == 0;
            out.push(if ends_row { ';' } else { ',' });
        }
    }
    out.push('}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table with formulas in its cells, and one named Prices beside it.
    fn tables(cells: &[(u32, u32, &str)]) -> (Table<String>, Table<String>) {
        let en = Locale::en_us();
        let mut table: Table<String> = Table::new(6, 4);
        for (row, col, text) in cells {
            table.type_text(*row, *col, text, &en);
        }
        let mut prices: Table<String> = Table::new(3, 3);
        prices.name = "Prices".into();
        prices.type_text(1, 1, "=1/0", &en);
        (table, prices)
    }

    fn with<R>(cells: &[(u32, u32, &str)], test: impl Fn(&Book<'_, String>) -> R) -> R {
        let (table, prices) = tables(cells);
        let place = |table, sheet| BookTable {
            on: 0,
            sheet: Some(sheet),
            table,
            kept: None,
        };
        let book = Book::new([place(&table, "One"), place(&prices, "Two")]);
        test(&book)
    }

    fn reason(cells: &[(u32, u32, &str)], (row, col): (u32, u32)) -> Option<Reason> {
        let en = Locale::en_us();
        with(cells, |book| book.reason((0, row, col), 0.0, &en))
    }

    fn at(name: &str) -> CellRef {
        CellRef::parse(name).unwrap()
    }

    // T109 AC-3.
    #[test]
    fn t109_a_cell_says_why_its_formula_fails() {
        let part = |error, fault| Some(Reason::Part(error, fault));
        let of = |text: &str| reason(&[(1, 1, "4"), (2, 1, "=B2/0"), (3, 1, text)], (3, 1));
        assert_eq!(of("=B2*2"), None);
        assert_eq!(
            of("=B2/0"),
            part(ErrorKind::DivisionByZero, Fault::Operator("/"))
        );
        assert_eq!(of("=1+B3"), Some(Reason::Cell(at("B3"), None)));
        let prices = TableName {
            sheet: Some("Two".into()),
            table: "Prices".into(),
        };
        assert_eq!(
            of("=Prices::B2+1"),
            Some(Reason::Cell(at("B2"), Some(prices)))
        );
        assert_eq!(of("=1+"), part(ErrorKind::Syntax, Fault::Itself));
        let named = |error, name: &str| part(error, Fault::Name(name.into()));
        assert_eq!(of("=SUM(Costs)"), named(ErrorKind::Name, "Costs"));
        assert_eq!(of("=Lost::B2"), named(ErrorKind::Reference, "Lost"));
        assert_eq!(
            of("=TOTAL(1)"),
            part(ErrorKind::Name, Fault::Unknown("TOTAL".into()))
        );
    }

    // T109 AC-5.
    #[test]
    fn t109_a_cycle_is_told_from_a_cell_that_reads_it() {
        let cells = [(1, 1, "=C2"), (1, 2, "=B2"), (2, 1, "=B2+1")];
        let own = Reason::Part(ErrorKind::Circular, Fault::Itself);
        assert_eq!(reason(&cells, (1, 1)), Some(own.clone()));
        assert_eq!(reason(&cells, (1, 2)), Some(own));
        assert_eq!(reason(&cells, (2, 1)), Some(Reason::Cell(at("B2"), None)));
    }

    // T109 AC-4.
    #[test]
    fn t109_an_array_says_what_room_it_needs() {
        let of = |text: &str, other: &str| reason(&[(1, 1, text), (2, 1, other)], (1, 1));
        let area = |row, col, rows, cols| {
            Some(Reason::Taken(Area {
                row,
                col,
                rows,
                cols,
            }))
        };
        assert_eq!(of("=SEQUENCE(3)", ""), None);
        assert_eq!(of("=SEQUENCE(3)", "7"), area(2, 1, 2, 1));
        assert_eq!(of("=SEQUENCE(2,2)", "7"), area(1, 1, 2, 2));
        assert_eq!(
            of("=SEQUENCE(8,4)", ""),
            Some(Reason::Short { rows: 3, cols: 1 })
        );
        // A place with no value has the reason of the formula that fills it.
        let cells = [(1, 1, "0"), (1, 2, "=1/B2:B3"), (2, 1, "0")];
        let zero = Reason::Part(ErrorKind::DivisionByZero, Fault::Operator("/"));
        assert_eq!(reason(&cells, (2, 2)), Some(zero));
        let en = Locale::en_us();
        let (table, _) = tables(&cells);
        // T109 AC-7: the text of the cells has the code.
        let text = table.to_text(&table.values(0.0, &en), &en);
        assert!(text.contains("#DIV/0!"), "{text}");
        assert_eq!(table.values(0.0, &en).source(2, 2), (1, 2));
    }

    // T109 AC-8.
    #[test]
    fn t109_a_duration_that_loses_its_units_warns() {
        let cells = [(1, 1, "=DURATION(0,1)+1"), (2, 1, "=DURATION(0,1)*2")];
        assert_eq!(reason(&cells, (1, 1)), Some(Reason::UnitsLost));
        assert_eq!(reason(&cells, (2, 1)), None);
        let en = Locale::en_us();
        let values = tables(&cells).0.values(0.0, &en);
        assert!(values.warns(1, 1) && !values.warns(2, 1));
        // A row that warns now is not as it was.
        assert!(!values.same_row(1, &tables(&[]).0.values(0.0, &en), 1));
    }

    // T109 AC-9, T109 AC-10.
    #[test]
    fn t103_the_result_of_a_formula_and_of_a_part_of_it() {
        let en = Locale::en_us();
        let cells = [
            (1, 1, "80"),
            (2, 1, "45"),
            (3, 1, "$95"),
            (4, 1, "=12*3"),
            (5, 1, "=SEQUENCE(2,2)"),
        ];
        with(&cells, |book| {
            let of = |row, part| book.result((0, row, 1), part, 0.0, &en);
            assert_eq!(of(4, None), Ok("36".into()));
            assert_eq!(of(4, Some("B2:B3")), Ok("{80;45}".into()));
            let (table, _) = tables(&cells);
            let shown = table.shown(&table.values(0.0, &en), 3, 1, &en).text;
            assert_eq!(of(4, Some("B4")), Ok(shown));
            assert_eq!(of(4, Some("\"a\"")), Ok("\"a\"".into()));
            let zero = Reason::Part(ErrorKind::DivisionByZero, Fault::Operator("/"));
            assert_eq!(of(4, Some("1/0")), Err(zero));
            let short = Reason::Short { rows: 1, cols: 0 };
            assert_eq!(of(5, None), Err(short));
        });
        with(&[(1, 1, "=SEQUENCE(2,2)")], |book| {
            assert_eq!(
                book.result((0, 1, 1), None, 0.0, &en),
                Ok("{1,2;3,4}".into())
            );
        });
    }
}
