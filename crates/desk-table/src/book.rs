// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tables of a document, which the formulas of one read in another
//! (T108).

use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use desk_formula::{Axis, CellRef, ErrorKind, Expr, Formula, TABLE_COLUMNS, TableName, Value};

use crate::cell::{CellText, Content};
use crate::conditional::{Operand, name_cells};
use crate::table::{LineChange, Table};

/// A table of a document and where it is.
#[derive(Debug)]
pub struct BookTable<'a, T: CellText> {
    /// The sheet, the slide or the page that it is on: a name is looked for
    /// on the one of the formula first.
    pub on: u32,
    /// The name of its sheet.
    pub sheet: Option<&'a str>,
    /// The table.
    pub table: &'a Table<T>,
    /// The same table where the document has it; none for another state of
    /// it, as one that is being resized.
    pub kept: Option<&'a Arc<Table<T>>>,
}

/// The tables of a document, in its order.
#[derive(Debug)]
pub struct Book<'a, T: CellText> {
    places: Vec<BookTable<'a, T>>,
    /// The first table of each name, in lower case: of the document, of each
    /// place, and of each name of a sheet.
    names: HashMap<String, usize>,
    names_on: HashMap<(u32, String), usize>,
    names_of_sheets: HashMap<(String, String), usize>,
}

impl<'a, T: CellText> Book<'a, T> {
    /// The book of some tables. What goes past the tables that a formula can
    /// tell apart stands in none.
    pub fn new(places: impl IntoIterator<Item = BookTable<'a, T>>) -> Self {
        let most = (u32::MAX / TABLE_COLUMNS) as usize;
        let places: Vec<_> = places.into_iter().take(most).collect();
        let mut names = HashMap::new();
        let mut names_on = HashMap::new();
        let mut names_of_sheets = HashMap::new();
        for (at, place) in places.iter().enumerate() {
            let name = folded(&place.table.name);
            if let Some(sheet) = place.sheet {
                let named = (folded(sheet), name.clone());
                names_of_sheets.entry(named).or_insert(at);
            }
            names_on.entry((place.on, name.clone())).or_insert(at);
            names.entry(name).or_insert(at);
        }
        Self {
            places,
            names,
            names_on,
            names_of_sheets,
        }
    }

    /// The tables, in the order of the document.
    pub fn places(&self) -> &[BookTable<'a, T>] {
        &self.places
    }

    /// The table that a formula of another names: on its sheet, slide or page
    /// first when it names no sheet, and the first of the document then.
    pub fn find(&self, from: usize, name: &TableName) -> Option<usize> {
        self.find_on(self.places.get(from).map(|place| place.on), name)
    }

    /// The same for what is on a sheet, a slide or a page and is no table.
    pub fn find_on(&self, on: Option<u32>, name: &TableName) -> Option<usize> {
        let table = folded(&name.table);
        if let Some(sheet) = &name.sheet {
            return self.names_of_sheets.get(&(folded(sheet), table)).copied();
        }
        let beside = on.and_then(|on| self.names_on.get(&(on, table.clone())));
        beside.or_else(|| self.names.get(&table)).copied()
    }

    /// The tables that the formulas of one read, and that theirs read, with
    /// itself first.
    pub(crate) fn read_from(&self, from: usize) -> Vec<usize> {
        let mut found = vec![from];
        let mut seen = BTreeSet::from([from]);
        let mut next = 0;
        while let Some(&at) = found.get(next) {
            next += 1;
            let mut add = |at: usize| {
                if seen.insert(at) {
                    found.push(at);
                }
            };
            let rules = self.places.get(at).map(|p| p.table.read_by_rules());
            let names: HashSet<&TableName> =
                rules.into_iter().flatten().map(|(name, _)| name).collect();
            for name in names {
                self.find(at, name).into_iter().for_each(&mut add);
            }
            for text in self
                .places
                .get(at)
                .into_iter()
                .flat_map(|p| p.table.links())
            {
                // What a text names is known only when it is computed.
                if by_text(text) {
                    (0..self.places.len()).for_each(&mut add);
                }
                let Ok(formula) = Formula::parse(text) else {
                    continue;
                };
                for name in formula.tables() {
                    self.find(at, &name).into_iter().for_each(&mut add);
                }
            }
        }
        found
    }
}

impl<T: CellText> Table<T> {
    /// The formulas that may read another table.
    pub(crate) fn links(&self) -> impl Iterator<Item = &str> {
        self.formulas()
            .filter_map(|(r, c)| match &self.cell(r, c).content {
                Content::Formula(text) if text.contains("::") || by_text(text) => {
                    Some(text.as_str())
                }
                _ => None,
            })
    }

    /// The cells of other tables that the rules of this one compare with.
    /// Cells that share their rules give theirs once.
    pub(crate) fn read_by_rules(&self) -> impl Iterator<Item = (&TableName, CellRef)> {
        let mut last = None;
        let cells = self.rows.iter().flat_map(|row| &row.cells);
        let rules = cells.map(|cell| &cell.rules).filter(move |rules| {
            let new = !rules.is_empty() && !last.is_some_and(|last| Arc::ptr_eq(last, rules));
            if new {
                last = Some(rules);
            }
            new
        });
        let operands = rules.flat_map(|rules| rules.iter().flat_map(|r| r.condition.operands()));
        operands.filter_map(|operand| match operand {
            Operand::Of(table, cell) => Some((table, *cell)),
            _ => None,
        })
    }

    /// The cells whose rules compare with cells.
    pub fn cells_with_references(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        let cells = (0..self.rows()).flat_map(|r| (0..self.cols()).map(move |c| (r, c)));
        cells.filter(|(r, c)| name_cells(&self.cell(*r, *c).rules))
    }

    /// The cells with a formula.
    pub fn formulas(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        let cells = (0..self.rows()).flat_map(|r| (0..self.cols()).map(move |c| (r, c)));
        cells.filter(|(r, c)| matches!(self.cell(*r, *c).content, Content::Formula(_)))
    }

    /// The names of the headers of `old`, which became this table, and those of
    /// this one, when one that named something names nothing now.
    pub fn names_lost(&self, old: &Self) -> Option<(Names, Names)> {
        let sizes = |table: &Self| {
            let headers = (table.header_rows(), table.header_cols());
            (table.rows(), table.cols(), headers, table.footer_rows())
        };
        let same = |r: u32, c: u32| old.cell(r, c).content == self.cell(r, c).content;
        let mut rows = 0..self.header_rows();
        let mut body = self.header_rows()..self.rows();
        let as_before = sizes(old) == sizes(self)
            && rows.all(|r| (0..self.cols()).all(|c| same(r, c)))
            && body.all(|r| (0..self.header_cols()).all(|c| same(r, c)));
        if as_before {
            return None;
        }
        let (old, new) = (Names::of(old), Names::of(self));
        let lost = |name: &String| !new.has(name);
        let any = old.columns.keys().chain(old.rows.keys()).any(lost);
        any.then_some((old, new))
    }

    /// Whether a formula or a rule of the table may read another table.
    pub fn has_links(&self) -> bool {
        self.links().next().is_some() || self.read_by_rules().next().is_some()
    }

    /// The cells that a part of a formula names in this table: the body cells
    /// of whole rows and columns and of those that a header names, and the
    /// cell where a column and a row cross (TAB-12). `names` are those of
    /// [`Names::of`]. The part itself, for one that says its cells.
    pub fn cells_named(&self, names: &Names, part: &Expr) -> Expr {
        let found = match part {
            Expr::Header(name) => match names.find(name) {
                Some(Expr::Lines(axis, a, b)) => self.cells_of(axis, &a, &b),
                Some(cells) => Ok(cells),
                None => Err(ErrorKind::Name),
            },
            Expr::Lines(axis, a, b) => {
                // The text of a header may be the letters of a column.
                let named = |r: &CellRef| {
                    let letters = *axis == Axis::Columns && !r.col_abs;
                    let name = letters.then(|| CellRef::column_name(r.col))?;
                    match names.find(&name)? {
                        Expr::Lines(Axis::Columns, a, b) => Some((a, b)),
                        _ => None,
                    }
                };
                match named(a).zip(named(b)) {
                    Some(((from, _), (_, to))) => self.cells_of(*axis, &from, &to),
                    None => self.cells_of(*axis, a, b),
                }
            }
            part => return part.clone(),
        };
        found.unwrap_or_else(Expr::Error)
    }

    /// The body cells of whole rows or columns.
    fn cells_of(&self, axis: Axis, a: &CellRef, b: &CellRef) -> Result<Expr, ErrorKind> {
        let (first, last) = if (a.row, a.col) <= (b.row, b.col) {
            (*a, *b)
        } else {
            (*b, *a)
        };
        let (start, end) = match axis {
            Axis::Columns => (self.body_start(), self.body_end()),
            Axis::Rows => (self.header_cols(), self.cols()),
        };
        let inside = match axis {
            Axis::Columns => last.col < self.cols(),
            Axis::Rows => last.row < self.rows(),
        };
        if !inside || start >= end {
            return Err(ErrorKind::Reference);
        }
        let at = |line: CellRef, across: u32| match axis {
            Axis::Columns => CellRef {
                row: across,
                ..line
            },
            Axis::Rows => CellRef {
                col: across,
                ..line
            },
        };
        Ok(Expr::Range(at(first, start), at(last, end - 1)))
    }
}

/// Whether a formula reads a reference from a text.
fn by_text(formula: &str) -> bool {
    let name = "INDIRECT".as_bytes();
    let mut parts = formula.as_bytes().windows(name.len());
    parts.any(|part| part.eq_ignore_ascii_case(name))
}

/// A name as names are compared.
fn folded(name: &str) -> String {
    name.trim().to_lowercase()
}

/// The most that finding a name may cost, by [`Names::cost`]: hundreds of
/// words. A longer one, which only a file made for it has, names no crossing.
const MAX_NAME_COST: u64 = 1 << 20;

/// Some rows or columns that a header names, the first and the last, and its
/// text.
type Named = (u32, u32, String);

/// What the headers of a table name, by their texts in lower case.
#[derive(Debug, Default)]
pub struct Names {
    columns: HashMap<String, Named>,
    rows: HashMap<String, Named>,
}

/// The first and the last of some whole rows or columns, as a formula has
/// them.
fn lines(axis: Axis, first: u32, last: u32) -> Expr {
    let line = |index| match axis {
        Axis::Columns => CellRef {
            row_abs: true,
            ..CellRef::new(index, 0)
        },
        Axis::Rows => CellRef {
            col_abs: true,
            ..CellRef::new(0, index)
        },
    };
    Expr::Lines(axis, line(first), line(last))
}

impl Names {
    /// The names of the headers of a table. The headers nearest to the body
    /// come first, and those more to the left or higher up in their row or
    /// column; one merged over several names them all.
    pub fn of<T: CellText>(table: &Table<T>) -> Self {
        let mut out = Self::default();
        let keep = |names: &mut HashMap<String, Named>, r: u32, c: u32, axis: Axis| {
            if let Some(name) = header_text(table, r, c).filter(|name| !name.is_empty())
                && let Entry::Vacant(place) = names.entry(name.to_lowercase())
            {
                let span = table.span(r, c);
                place.insert(match axis {
                    Axis::Columns => (c, span.col_end() - 1, name),
                    Axis::Rows => (r, span.row_end() - 1, name),
                });
            }
        };
        for r in (0..table.header_rows()).rev() {
            for c in 0..table.cols() {
                keep(&mut out.columns, r, c, Axis::Columns);
            }
        }
        for c in (0..table.header_cols()).rev() {
            for r in table.body_start()..table.body_end() {
                keep(&mut out.rows, r, c, Axis::Rows);
            }
        }
        out
    }

    /// What a name stands for: whole columns, whole rows, or the cells where
    /// a column and a row cross, named in any order with a space between.
    fn find(&self, name: &str) -> Option<Expr> {
        let name = folded(name);
        if let Some((first, last, _)) = self.columns.get(&name) {
            return Some(lines(Axis::Columns, *first, *last));
        }
        if let Some((first, last, _)) = self.rows.get(&name) {
            return Some(lines(Axis::Rows, *first, *last));
        }
        if Self::cost(&name) > MAX_NAME_COST {
            return None;
        }
        name.match_indices(' ').find_map(|(at, _)| {
            let (a, b) = (name[..at].trim_end(), name[at..].trim_start());
            let crossing = |column: &str, row: &str| {
                let (left, right, _) = self.columns.get(column)?;
                let (top, bottom, _) = self.rows.get(row)?;
                let (first, last) = (CellRef::new(*left, *top), CellRef::new(*right, *bottom));
                Some(if first == last {
                    Expr::Cell(first)
                } else {
                    Expr::Range(first, last)
                })
            };
            crossing(a, b).or_else(|| crossing(b, a))
        })
    }

    /// What the text of a header becomes in a formula when a table with these
    /// names became one with others: it is kept while it names something, and
    /// then it is the text that the same rows or columns have now, or their
    /// letters and numbers when they have none (T108-references AC-14).
    pub fn renamed(&self, now: &Self, changes: &[LineChange], part: &Expr) -> Option<Expr> {
        let Expr::Header(name) = part else {
            return None;
        };
        if now.has(name) {
            return None;
        }
        let was = Formula {
            expr: self.find(name)?,
        };
        let is = changes
            .iter()
            .fold(was, |was, change| change.follow(&was))
            .expr;
        let text = |axis: Axis, first: u32, last: u32| {
            let names = match axis {
                Axis::Columns => &now.columns,
                Axis::Rows => &now.rows,
            };
            let named = names.values().filter(|(a, b, _)| (*a, *b) == (first, last));
            named.map(|(.., text)| text.as_str()).min()
        };
        let name = match &is {
            Expr::Lines(Axis::Columns, a, b) => {
                text(Axis::Columns, a.col, b.col).map(str::to_owned)
            }
            Expr::Lines(Axis::Rows, a, b) => text(Axis::Rows, a.row, b.row).map(str::to_owned),
            Expr::Cell(a) => crossing(&text, *a, *a),
            Expr::Range(a, b) => crossing(&text, *a, *b),
            _ => None,
        };
        // The name of another first, as when two headers have one text.
        let name = name.filter(|name| now.find(name).as_ref() == Some(&is));
        Some(name.map_or(is, Expr::Header))
    }

    /// A part of a typed formula that these headers name, as it is written:
    /// `Abr` is the header and not the column.
    pub fn spelled(&self, part: &Expr) -> Option<Expr> {
        let text = |name: &str| {
            let name = folded(name);
            let named = self.columns.get(&name).or_else(|| self.rows.get(&name));
            named.map(|(.., text)| Expr::Header(text.clone()))
        };
        match part {
            Expr::Header(name) => text(name).or_else(|| self.has(name).then(|| part.clone())),
            Expr::Lines(Axis::Columns, a, b) if a == b && !a.col_abs => {
                text(&CellRef::column_name(a.col))
            }
            _ => None,
        }
    }

    /// The cell, the rows or the columns that a header of a typed formula
    /// names, by their letters and numbers, so that they move along when the
    /// formula is copied (T103-formula-editor AC-13). None for another part,
    /// for a text that names nothing, and for a column whose letters are the
    /// text of another one.
    pub fn located(&self, part: &Expr) -> Option<Expr> {
        let Some(Expr::Header(name)) = self.spelled(part) else {
            return None;
        };
        self.find(&name).filter(|found| match found {
            Expr::Lines(Axis::Columns, a, b) => self.is_letter(a.col) && self.is_letter(b.col),
            _ => true,
        })
    }

    /// Whether the letters of a column are not the text of another one.
    fn is_letter(&self, col: u32) -> bool {
        let named = self.columns.get(&folded(&CellRef::column_name(col)));
        named.is_none_or(|(first, last, _)| (*first, *last) == (col, col))
    }

    /// Whole columns that a formula names by their letters: as they stay when
    /// it is copied if these are the text of another header.
    pub fn letters(&self, first: u32, last: u32) -> Expr {
        match lines(Axis::Columns, first, last) {
            Expr::Lines(axis, a, b) if !(self.is_letter(first) && self.is_letter(last)) => {
                let kept = |line: CellRef| CellRef {
                    col_abs: true,
                    ..line
                };
                Expr::Lines(axis, kept(a), kept(b))
            }
            lines => lines,
        }
    }

    /// The text of the headers of a cell, or of whole rows or columns, which
    /// names them in a formula, as `2006 Revenue`. None for a part that has a
    /// `$`, for a range, and for cells whose headers have no text or name
    /// others too.
    pub fn label(&self, part: &Expr) -> Option<String> {
        let text = |axis: Axis, first: u32, last: u32| {
            let names = match axis {
                Axis::Columns => &self.columns,
                Axis::Rows => &self.rows,
            };
            let named = names.values().filter(|(a, b, _)| (*a, *b) == (first, last));
            named.map(|(.., text)| text.as_str()).min()
        };
        let label = match part {
            Expr::Cell(a) => {
                let row = text(Axis::Rows, a.row, a.row)?;
                format!("{row} {}", text(Axis::Columns, a.col, a.col)?)
            }
            Expr::Lines(Axis::Columns, a, b) => text(Axis::Columns, a.col, b.col)?.to_owned(),
            Expr::Lines(Axis::Rows, a, b) => text(Axis::Rows, a.row, b.row)?.to_owned(),
            _ => return None,
        };
        (self.find(&label).as_ref() == Some(part)).then_some(label)
    }

    /// What finding the cells of a name costs: one with many words is looked
    /// for split at each of them.
    pub(crate) fn cost(name: &str) -> u64 {
        name.len() as u64 * (1 + name.matches(' ').count() as u64)
    }

    /// Whether a header has this text, or two of them cross in it.
    pub fn has(&self, name: &str) -> bool {
        self.find(name).is_some()
    }
}

/// The texts of the headers of the cells where some columns and rows cross.
fn crossing<'a>(
    text: &dyn Fn(Axis, u32, u32) -> Option<&'a str>,
    from: CellRef,
    to: CellRef,
) -> Option<String> {
    let column = text(Axis::Columns, from.col, to.col)?;
    Some(format!("{column} {}", text(Axis::Rows, from.row, to.row)?))
}

/// The name that a header cell gives.
pub(crate) fn header_text<T: CellText>(table: &Table<T>, row: u32, col: u32) -> Option<String> {
    match &table.cell(row, col).content {
        Content::Text(t) => Some(t.plain().trim().to_owned()),
        Content::Number(n) => Value::Number(n.0).to_text().ok(),
        _ => None,
    }
}
