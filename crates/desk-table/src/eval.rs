// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The values of the cells, with the formulas computed (TAB-32).

use std::any::Any;
use std::cell::{OnceCell, RefCell};
use std::collections::hash_map::RandomState;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::sync::{Arc, OnceLock};

use desk_formula::{
    Axis, CellRef, Computed, Context, ErrorKind, Expr, Formula, Memo, TABLE_COLUMNS, TableName,
    Value, table_start,
};

use crate::book::{Book, BookTable, Names, header_text};
use crate::cell::{CellText, Content};
use crate::conditional::{self, Operand, RuleStyle};
use crate::format::{DateStyle, Format, Locale, Negative, Shown, TimeStyle};
use crate::results::{Formats, format_of, rank};
use crate::table::Table;

mod reasons;

pub use reasons::Reason;

/// The values of the cells of a table, computed once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values {
    cols: u32,
    values: Vec<Value>,
    now: f64,
    /// The day that starts a week, from 0 for Sunday.
    week_starts: u8,
    /// The rows and columns that each formula fills when it computes an
    /// array: one of each for a formula that gives one value of it.
    arrays: BTreeMap<(u32, u32), (u32, u32)>,
    /// The addresses that HYPERLINK gives to the cells.
    links: BTreeMap<(u32, u32), String>,
    /// How the results of the formulas in Automatic cells show, when they
    /// are of money or the like.
    formats: BTreeMap<(u32, u32), Format>,
    /// The cells whose formulas depend on themselves.
    circular: BTreeSet<(u32, u32)>,
    /// The cells whose formulas took the units off a duration.
    warned: BTreeSet<(u32, u32)>,
    /// The cells of other tables that the rules of this one compare with, by
    /// the names that they give the tables.
    of_others: HashMap<TableName, HashMap<(u32, u32), Value>>,
}

impl Values {
    /// The value of a cell; empty outside the table.
    pub fn get(&self, row: u32, col: u32) -> &Value {
        static EMPTY: Value = Value::Empty;
        if col >= self.cols {
            return &EMPTY;
        }
        self.values
            .get(row as usize * self.cols as usize + col as usize)
            .unwrap_or(&EMPTY)
    }

    /// The value that a rule compares with, of a cell of its table or of
    /// another one: `#REF!` for a table that is not there.
    fn compared(&self, operand: &Operand) -> Value {
        match operand {
            Operand::Cell(at) => self.get(at.row, at.col).clone(),
            Operand::Of(table, at) => {
                let found = self
                    .of_others
                    .get(table)
                    .and_then(|t| t.get(&(at.row, at.col)));
                found.cloned().unwrap_or(Value::Error(ErrorKind::Reference))
            }
            _ => Value::Empty,
        }
    }

    /// Whether the cells of a row have the values, and link to the places,
    /// of those of a row of other values.
    pub fn same_row(&self, row: u32, other: &Self, other_row: u32) -> bool {
        fn of(values: &Values, row: u32) -> Option<&[Value]> {
            let cols = values.cols as usize;
            let start = row as usize * cols;
            values.values.get(start..start + cols)
        }
        fn kept<T: Clone>(all: &BTreeMap<(u32, u32), T>, row: u32) -> Vec<(u32, T)> {
            let own = all.range((row, 0)..=(row, u32::MAX));
            own.map(|((_, col), one)| (*col, one.clone())).collect()
        }
        fn warned(values: &Values, row: u32) -> impl Iterator<Item = u32> + '_ {
            let own = values.warned.range((row, 0)..=(row, u32::MAX));
            own.map(|(_, col)| *col)
        }
        of(self, row) == of(other, other_row)
            && kept(&self.links, row) == kept(&other.links, other_row)
            && kept(&self.formats, row) == kept(&other.formats, other_row)
            && warned(self, row).eq(warned(other, other_row))
    }

    /// Whether a cell has the value, and links to the place, of one of other
    /// values, in the same column.
    pub fn same_cell(&self, (row, col): (u32, u32), other: &Self, other_row: u32) -> bool {
        let (own, at) = ((row, col), (other_row, col));
        self.get(row, col) == other.get(other_row, col)
            && self.links.get(&own) == other.links.get(&at)
            && self.formats.get(&own) == other.formats.get(&at)
            && self.warned.contains(&own) == other.warned.contains(&at)
    }

    /// The rows and columns of the cells that the formula of a cell fills;
    /// none for a formula that computes no array.
    pub fn array(&self, row: u32, col: u32) -> Option<(u32, u32)> {
        self.arrays.get(&(row, col)).copied()
    }

    /// The address that the formula of a cell makes a link to.
    pub fn link(&self, row: u32, col: u32) -> Option<&str> {
        self.links.get(&(row, col)).map(String::as_str)
    }
}

/// What the formulas of a table may do in one evaluation: cells of
/// ranges read and bytes of text made, a few seconds of work. A table
/// that a file fills with formulas over large ranges or long texts gives
/// `#VALUE!` past it rather than holding the app or filling its memory.
const MAX_WORK: u64 = 1 << 27;

/// What the formulas of all the tables of a document may do while it is
/// laid out or saved, under [`share_work`]: a document of thousands of
/// tables, each within [`MAX_WORK`], holds the app no longer than two.
const MAX_DOCUMENT_WORK: u64 = 1 << 28;

/// What the conditional rules of the cells of a document may compare
/// while it is laid out, apart from the work of its formulas.
const MAX_RULE_WORK: u64 = 1 << 27;

/// How many cells the charts of a scope read, so that a file with many of
/// them, each of many cells, holds the app no longer than one does.
const MAX_CHART_CELLS: u64 = 1 << 22;

/// The work left and the tables evaluated while a [`WorkScope`] lives.
struct SharedWork {
    left: u64,
    /// What is left of [`MAX_CHART_CELLS`].
    chart_cells_left: u64,
    /// What is left of [`MAX_RULE_WORK`].
    rules_left: u64,
    /// The time of every table of the scope: the first asked for, so that
    /// a table laid out again a second later is the same.
    now: Option<f64>,
    /// The values of the tables evaluated, by what they depend on: a
    /// layout lays a table out more than once, and its work is taken once.
    done: HashMap<u64, Values>,
    /// The values of the tables that read others, and of those that they
    /// read, by where they are in memory, each with the table that they are
    /// of: kept here, it is not changed there.
    linked: HashMap<usize, (Arc<dyn Any>, Arc<Values>)>,
    /// The keys of [`SharedWork::done`], random so that a file cannot
    /// make two tables hash the same.
    keys: std::collections::hash_map::RandomState,
}

thread_local! {
    static SHARED_WORK: RefCell<Option<SharedWork>> = const { RefCell::new(None) };
}

/// While it lives, the tables evaluated on this thread share one budget
/// of work, as those of a document laid out or saved do, and a table
/// evaluated again gives the values it gave. Scopes opened inside it
/// share the same budget.
#[must_use = "the budget is shared only while the scope lives"]
pub struct WorkScope {
    outermost: bool,
}

/// Opens a [`WorkScope`].
pub fn share_work() -> WorkScope {
    let outermost = SHARED_WORK.with(|w| {
        let mut w = w.borrow_mut();
        let none = w.is_none();
        if none {
            *w = Some(SharedWork {
                left: MAX_DOCUMENT_WORK,
                chart_cells_left: MAX_CHART_CELLS,
                rules_left: MAX_RULE_WORK,
                now: None,
                done: HashMap::new(),
                linked: HashMap::new(),
                keys: std::collections::hash_map::RandomState::new(),
            });
        }
        none
    });
    WorkScope { outermost }
}

/// Takes the cells that a chart is about to read from what those of the scope
/// may read, if one lives. Whether there were so many left.
pub fn spend_on_charts(cells: u64) -> bool {
    SHARED_WORK.with(|w| {
        let mut w = w.borrow_mut();
        let Some(w) = w.as_mut() else { return true };
        let left = w.chart_cells_left.checked_sub(cells);
        w.chart_cells_left = left.unwrap_or(w.chart_cells_left);
        left.is_some()
    })
}

/// Takes `work` from what the rules of the scope may compare, if one
/// lives: all that is left when too little is.
fn spend_on_rules(work: u64) -> bool {
    SHARED_WORK.with(|w| match w.borrow_mut().as_mut() {
        None => true,
        Some(w) if w.rules_left >= work => {
            w.rules_left -= work;
            true
        }
        Some(w) => {
            w.rules_left = 0;
            false
        }
    })
}

impl Drop for WorkScope {
    fn drop(&mut self) {
        if self.outermost {
            SHARED_WORK.with(|w| *w.borrow_mut() = None);
        }
    }
}

/// The largest range a formula reads, as `desk-formula` bounds it.
const MAX_RANGE_CELLS: u64 = 1_000_000;

/// The functions that read where their cell or range is, not its values.
const POSITION_FUNCTIONS: [&str; 8] = [
    "AREAS",
    "COLUMN",
    "COLUMNS",
    "FORMULATEXT",
    "OFFSET",
    "REFERENCE.NAME",
    "ROW",
    "ROWS",
];

/// How many times a table is computed to find the cells that its formulas
/// fill before those that still change are refused.
const MAX_PASSES: usize = 8;

/// The formula cells of a table not computed yet, by column. A formula
/// asks for those in the ranges it reads, and a running total reads the
/// same rows again and again.
struct Pending {
    /// For each column, the first row from each row on that may hold one,
    /// and the number of rows when none does.
    next: Vec<Vec<u32>>,
}

impl Pending {
    /// Those of a table whose columns start at one, by what the formulas fill.
    fn new<T: CellText>(table: &Table<T>, start: u32, spills: &Spills) -> Self {
        let is_formula = |r, c| {
            matches!(table.cell(r, c).content, Content::Formula(_))
                || spills.filled.contains_key(&(r, start + c))
        };
        let column = |c| {
            (0..table.rows())
                .map(|r| if is_formula(r, c) { r } else { r + 1 })
                .chain([table.rows()])
                .collect()
        };
        Self {
            next: (0..table.cols()).map(column).collect(),
        }
    }

    /// The first row from `row` on with one; the number of rows when none
    /// has. The rows gone through point at it from then on.
    fn from(&mut self, row: u32, col: u32) -> u32 {
        let next = &mut self.next[col as usize];
        let mut row = row;
        while next[row as usize] != row {
            let after = next[row as usize];
            next[row as usize] = next[after as usize];
            row = after;
        }
        row
    }

    fn holds(&self, row: u32, col: u32) -> bool {
        self.next[col as usize][row as usize] == row
    }

    /// The formula of a cell is computed.
    fn done(&mut self, row: u32, col: u32) {
        self.next[col as usize][row as usize] = row + 1;
    }
}

/// The cells that the formulas of some tables fill with their arrays, as found
/// when they were computed before: what reads one waits for its formula. The
/// columns of each table start where the [`Evaluator`] has them.
#[derive(Clone, Debug, Default, PartialEq)]
struct Spills {
    /// The rows and columns that each formula fills, its own cell among
    /// them.
    granted: HashMap<(u32, u32), (u32, u32)>,
    /// The formula that fills each cell.
    filled: HashMap<(u32, u32), (u32, u32)>,
    /// The formulas with no room: a cell on their way has something, or
    /// the table ends.
    refused: HashSet<(u32, u32)>,
    /// The formulas that depend on the cells that they fill.
    circular: HashSet<(u32, u32)>,
}

impl Spills {
    /// Gives the cells that the formulas ask for: to the first of them
    /// when two ask for one.
    fn of<T: CellText>(
        parts: &[Part<'_, T>],
        wanted: &BTreeMap<(u32, u32), (u32, u32)>,
        circular: HashSet<(u32, u32)>,
    ) -> Self {
        let mut out = Self {
            circular,
            ..Self::default()
        };
        for (&(row, col), &(rows, cols)) in wanted {
            if (rows, cols) == (1, 1) || out.circular.contains(&(row, col)) {
                continue;
            }
            let start = table_start(col);
            let Some(table) = parts.get((start / TABLE_COLUMNS) as usize) else {
                continue;
            };
            let table = table.table;
            let fits = rows <= table.rows() - row && cols <= table.cols() - (col - start);
            let cells = || {
                let rows = row..row.saturating_add(rows);
                rows.flat_map(move |r| (col..col.saturating_add(cols)).map(move |c| (r, c)))
            };
            let free = |(r, c): (u32, u32)| {
                let own = (r, c) == (row, col);
                let at = c - start;
                let span = table.span(r, at);
                let alone = (span.rows, span.cols) == (1, 1) && !table.is_covered(r, at);
                let empty = matches!(table.cell(r, at).content, Content::Empty);
                alone && (own || empty) && !out.filled.contains_key(&(r, c))
            };
            if fits && cells().all(free) {
                out.granted.insert((row, col), (rows, cols));
                let filled = cells().filter(|at| *at != (row, col));
                out.filled.extend(filled.map(|at| (at, (row, col))));
            } else {
                out.refused.insert((row, col));
            }
        }
        out
    }
}

/// One of the tables that an [`Evaluator`] computes, or that they read.
struct Part<'a, T: CellText> {
    /// Where the [`Book`] has it.
    place: usize,
    sheet: Option<&'a str>,
    table: &'a Table<T>,
    /// Its values, when they were computed before.
    done: Option<Arc<Values>>,
    /// The values computed, by rows.
    values: Vec<OnceCell<Value>>,
    pending: RefCell<Pending>,
    /// What its headers name, once a formula names one; none when no work
    /// was left to read them.
    names: OnceCell<Option<Names>>,
    /// The cells whose formula has a subtotal, once one was asked for.
    subtotals: OnceCell<HashSet<(u32, u32)>>,
    /// What the numbers by chance start from, once one was asked for.
    random: OnceCell<u64>,
}

impl<'a, T: CellText> Part<'a, T> {
    /// A table of a book, at a place of it, with its values when they are
    /// known. What formulas fill in one that is not is given after.
    fn of(of: &BookTable<'a, T>, place: usize, done: Option<Arc<Values>>) -> Self {
        let cells = of.table.rows() as usize * of.table.cols() as usize;
        let values = if done.is_some() { 0 } else { cells };
        Self {
            place,
            sheet: of.sheet,
            table: of.table,
            done,
            values: vec![OnceCell::new(); values],
            pending: RefCell::new(Pending { next: Vec::new() }),
            names: OnceCell::new(),
            subtotals: OnceCell::new(),
            random: OnceCell::new(),
        }
    }

    fn index(&self, row: u32, col: u32) -> usize {
        row as usize * self.table.cols() as usize + col as usize
    }

    /// The value of a cell that was computed.
    fn known(&self, row: u32, col: u32) -> Option<&Value> {
        match &self.done {
            Some(done) => Some(done.get(row, col)),
            None => self.values.get(self.index(row, col))?.get(),
        }
    }

    /// The header cells that finding what they name looks at.
    fn header_cost(&self) -> u64 {
        let t = self.table;
        u64::from(t.header_rows()) * u64::from(t.cols())
            + u64::from(t.body_end().saturating_sub(t.body_start())) * u64::from(t.header_cols())
    }
}

/// Computes some tables that read one another. A cell is named by its row
/// and its column, and the columns of each table start [`TABLE_COLUMNS`]
/// after those of the one before.
struct Evaluator<'a, T: CellText> {
    book: &'a Book<'a, T>,
    parts: &'a [Part<'a, T>],
    /// Which part each table of the book is.
    places: &'a HashMap<usize, u32>,
    spills: &'a Spills,
    /// The rows and columns that the formulas ask for.
    wanted: RefCell<BTreeMap<(u32, u32), (u32, u32)>>,
    links: RefCell<BTreeMap<(u32, u32), String>>,
    formats: RefCell<BTreeMap<(u32, u32), Format>>,
    circular: RefCell<BTreeSet<(u32, u32)>>,
    warned: RefCell<BTreeSet<(u32, u32)>>,
    /// The formula cells that the one being computed read and that are not
    /// computed: functions such as OFFSET say only then what they read.
    needed: RefCell<Vec<(u32, u32)>>,
    /// The formula cell being computed.
    here: std::cell::Cell<Option<CellRef>>,
    memo: Memo,
    now: f64,
    locale: &'a Locale,
    /// How many numbers by chance the formula being computed took.
    randoms: std::cell::Cell<u64>,
    /// What is left of [`MAX_WORK`].
    work_left: std::cell::Cell<u64>,
}

/// A step of [`Evaluator::prepare`].
enum Step {
    /// Look at a cell and what it depends on.
    Enter(u32, u32),
    /// Compute a cell, once what it depends on is computed.
    Leave(u32, u32, Option<Formula>),
}

impl<'a, T: CellText> Evaluator<'a, T> {
    fn new(
        book: &'a Book<'a, T>,
        (parts, places): (&'a [Part<'a, T>], &'a HashMap<usize, u32>),
        spills: &'a Spills,
        (now, locale): (f64, &'a Locale),
        work: u64,
    ) -> Self {
        Self {
            book,
            parts,
            places,
            spills,
            wanted: RefCell::default(),
            links: RefCell::default(),
            formats: RefCell::default(),
            circular: RefCell::default(),
            warned: RefCell::default(),
            needed: RefCell::default(),
            here: std::cell::Cell::new(None),
            memo: Memo::default(),
            now,
            locale,
            randoms: std::cell::Cell::new(0),
            work_left: std::cell::Cell::new(work),
        }
    }

    /// The part that a column is of, and the column in its table.
    fn part(&self, col: u32) -> Option<(&Part<'_, T>, u32)> {
        let part = self.parts.get((col / TABLE_COLUMNS) as usize)?;
        Some((part, col % TABLE_COLUMNS))
    }

    /// The same, for a cell inside its table.
    fn inside(&self, row: u32, col: u32) -> Option<(&Part<'_, T>, u32)> {
        let (part, col) = self.part(col)?;
        (row < part.table.rows() && col < part.table.cols()).then_some((part, col))
    }

    /// Whether a cell waits for its formula, or for the one that fills it.
    fn waits(&self, row: u32, col: u32) -> bool {
        let part = self
            .inside(row, col)
            .filter(|(part, _)| part.done.is_none());
        part.is_some_and(|(part, col)| part.pending.borrow().holds(row, col))
    }

    /// A formula of the table whose columns start at one, with the cells that
    /// it names in the columns of their tables.
    fn bind(&self, start: u32, formula: &Formula) -> Formula {
        formula.map_references(&mut |table, part| {
            let start = match table {
                None => start,
                Some(name) => {
                    let from = self.part(start).map_or(0, |(part, _)| part.place);
                    let found = self.book.find(from, name);
                    let Some(at) = found.and_then(|place| self.places.get(&place)) else {
                        return Some(Expr::Error(ErrorKind::Reference));
                    };
                    at * TABLE_COLUMNS
                }
            };
            Some(self.bind_cells(start, part))
        })
    }

    /// The cells of a table that a part of a formula names in it.
    fn bind_cells(&self, start: u32, part: &Expr) -> Expr {
        let named;
        let part = if let Expr::Header(_) | Expr::Lines(..) = part {
            let Some((of, _)) = self.part(start) else {
                return Expr::Error(ErrorKind::Reference);
            };
            let read = || self.spend(of.header_cost()).then(|| Names::of(of.table));
            let names = of.names.get_or_init(read).as_ref();
            let cost = match part {
                Expr::Header(name) => Names::cost(name),
                _ => 1,
            };
            let Some(names) = names.filter(|_| self.spend(cost)) else {
                return Expr::Error(ErrorKind::Value);
            };
            named = of.table.cells_named(names, part);
            &named
        } else {
            part
        };
        let at = |cell: &CellRef| {
            let col = start + cell.col;
            (cell.col < TABLE_COLUMNS).then_some(CellRef { col, ..*cell })
        };
        let bound = match part {
            Expr::Cell(cell) => at(cell).map(Expr::Cell),
            Expr::Spilled(cell) => at(cell).map(Expr::Spilled),
            Expr::Range(a, b) => at(a).zip(at(b)).map(|(a, b)| Expr::Range(a, b)),
            part => Some(part.clone()),
        };
        bound.unwrap_or(Expr::Error(ErrorKind::Reference))
    }

    /// The formula cells not yet computed that a formula refers to. Those
    /// found are work: once it is spent, the formulas left give `#VALUE!`
    /// when they are computed, without looking further.
    fn dependencies(&self, expr: &Expr, out: &mut Vec<(u32, u32)>) {
        let mut rect = |a: CellRef, b: CellRef| {
            let (rows, cols) = (
                u64::from(a.row.abs_diff(b.row)) + 1,
                u64::from(a.col.abs_diff(b.col)) + 1,
            );
            // A range the formula refuses to read has nothing to prepare.
            if rows * cols > MAX_RANGE_CELLS {
                return;
            }
            let start = table_start(a.col);
            let part = self.part(start).filter(|(part, _)| part.done.is_none());
            let Some((part, _)) = part.filter(|_| start == table_start(b.col)) else {
                return;
            };
            // Only the part inside the table is looked at.
            let last_row = a.row.max(b.row).min(part.table.rows().saturating_sub(1));
            let last_col = (a.col.max(b.col) - start).min(part.table.cols().saturating_sub(1));
            let (first_row, first_col) = (a.row.min(b.row), a.col.min(b.col) - start);
            if first_row > last_row {
                return;
            }
            let mut pending = part.pending.borrow_mut();
            for c in first_col..=last_col {
                let mut r = pending.from(first_row, c);
                while r <= last_row && self.spend(1) {
                    out.push((r, start + c));
                    r = pending.from(r + 1, c);
                }
            }
        };
        match expr {
            Expr::Cell(a) | Expr::Spilled(a) => rect(*a, *a),
            Expr::Range(a, b) => rect(*a, *b),
            Expr::Unary(_, e) => self.dependencies(e, out),
            Expr::Binary(_, a, b) | Expr::Between(a, b) => {
                self.dependencies(a, out);
                self.dependencies(b, out);
            }
            // The place of a cell or a range is not its value: =ROW(A2)
            // in A2 is not circular.
            Expr::Call(name, args) => {
                let by_place = POSITION_FUNCTIONS.contains(&name.as_str());
                let read = |a: &&Expr| !by_place || !matches!(a, Expr::Cell(_) | Expr::Range(..));
                for a in args.iter().filter(read) {
                    self.dependencies(a, out);
                }
            }
            Expr::List(parts) => {
                for part in parts {
                    self.dependencies(part, out);
                }
            }
            Expr::Omitted
            | Expr::Number(_)
            | Expr::Text(_)
            | Expr::Bool(_)
            | Expr::Error(_)
            | Expr::Array(..)
            | Expr::Header(_)
            | Expr::Lines(..)
            | Expr::Of(..)
            | Expr::Name(_) => {}
        }
    }

    /// Computes a formula cell and those it depends on, the deepest first,
    /// with a stack of its own: computed by recursion, a chain of formulas
    /// that each refer to the next, as a running balance from the bottom
    /// up, overflowed the stack. The cells of a cycle are circular.
    fn prepare(&self, row: u32, col: u32) {
        let mut steps = vec![Step::Enter(row, col)];
        let mut path: Vec<(u32, u32)> = Vec::new();
        let mut on_path: HashSet<(u32, u32)> = HashSet::new();
        while let Some(step) = steps.pop() {
            match step {
                Step::Enter(r, c) => {
                    if !self.waits(r, c) {
                        continue;
                    }
                    if on_path.contains(&(r, c)) {
                        // Every cell from this one up the path is in the
                        // cycle.
                        let start = path.iter().rposition(|&p| p == (r, c)).unwrap_or(0);
                        for &(r, c) in path.get(start..).unwrap_or_default() {
                            self.failed(r, c, ErrorKind::Circular);
                        }
                        continue;
                    }
                    // The value of a cell that a formula fills is computed
                    // with it.
                    if let Some(&(row, col)) = self.spills.filled.get(&(r, c)) {
                        steps.push(Step::Enter(row, col));
                        continue;
                    }
                    if self.spills.circular.contains(&(r, c)) {
                        self.failed(r, c, ErrorKind::Circular);
                        continue;
                    }
                    let formula = self.formula_at(r, c).and_then(|f| Formula::parse(f).ok());
                    let formula = formula.map(|f| self.bind(table_start(c), &f));
                    let mut deps = Vec::new();
                    if let Some(f) = &formula {
                        self.dependencies(&f.expr, &mut deps);
                    }
                    path.push((r, c));
                    on_path.insert((r, c));
                    steps.push(Step::Leave(r, c, formula));
                    steps.extend(deps.into_iter().map(|(r, c)| Step::Enter(r, c)));
                }
                Step::Leave(r, c, formula) => {
                    path.pop();
                    on_path.remove(&(r, c));
                    if !self.waits(r, c) {
                        continue;
                    }
                    let Some(formula) = formula else {
                        self.failed(r, c, ErrorKind::Syntax);
                        continue;
                    };
                    // With the work spent, a formula is not computed: what
                    // it refers to may not have been either.
                    if self.work_left.get() == 0 {
                        self.failed(r, c, ErrorKind::Value);
                        continue;
                    }
                    self.here.set(Some(CellRef::new(c, r)));
                    self.randoms.set(0);
                    let computed = desk_formula::evaluate(&formula, self);
                    let needed = self.needed.take();
                    if needed.is_empty() || self.work_left.get() == 0 {
                        self.computed(r, c, computed);
                        self.keep_format(r, c, &formula.expr);
                        continue;
                    }
                    // Again, once what it read is computed.
                    path.push((r, c));
                    on_path.insert((r, c));
                    steps.push(Step::Leave(r, c, Some(formula)));
                    steps.extend(needed.into_iter().map(|(r, c)| Step::Enter(r, c)));
                }
            }
        }
    }

    /// The formula of a cell, as its table has it.
    fn formula_at(&self, row: u32, col: u32) -> Option<&str> {
        let (part, col) = self.inside(row, col)?;
        match &part.table.cell(row, col).content {
            Content::Formula(formula) => Some(formula),
            _ => None,
        }
    }

    /// Keeps how the result of a formula shows, in the cells that it fills.
    fn keep_format(&self, row: u32, col: u32, expr: &Expr) {
        let Some(format) = format_of(expr, self) else {
            return;
        };
        let shape = self.spills.granted.get(&(row, col));
        let (rows, cols) = shape.copied().unwrap_or((1, 1));
        let mut formats = self.formats.borrow_mut();
        for r in row..row + rows {
            for c in col..col + cols {
                let cell = self.inside(r, c).map(|(part, c)| part.table.cell(r, c));
                if cell.is_some_and(|cell| cell.format.is_automatic()) {
                    formats.insert((r, c), format.clone());
                }
            }
        }
    }

    /// Keeps an error as what the formula of a cell gives.
    fn failed(&self, row: u32, col: u32, error: ErrorKind) {
        if error == ErrorKind::Circular {
            self.circular.borrow_mut().insert((row, col));
        }
        self.computed(row, col, Computed::one(Value::Error(error)));
    }

    /// Keeps what the formula of a cell gives, in the cells that it fills.
    fn computed(&self, row: u32, col: u32, computed: Computed) {
        let shape = computed.shape();
        let (rows, cols) = (shape.0 as u32, shape.1 as u32);
        if computed.arrays {
            self.wanted.borrow_mut().insert((row, col), (rows, cols));
        }
        let start = table_start(col);
        let Some((part, _)) = self.part(col) else {
            return;
        };
        let mut pending = part.pending.borrow_mut();
        let mut keep = |r: u32, c: u32, value: Value| {
            let c = c - start;
            let _ = part.values[part.index(r, c)].set(value);
            pending.done(r, c);
        };
        let refused = self.spills.refused.contains(&(row, col)) && (rows, cols) != (1, 1);
        // The cells found before, that others wait for: when the array has
        // another shape now, the table is computed again.
        if let Some(&(height, width)) = self.spills.granted.get(&(row, col)) {
            for r in 0..height {
                for c in (0..width).filter(|c| (r, *c) != (0, 0)) {
                    let i = r as usize * shape.1 + c as usize;
                    let inside = c < cols && !refused;
                    let value = computed.values.get(i).filter(|_| inside);
                    keep(row + r, col + c, value.cloned().unwrap_or_default());
                }
            }
        }
        keep(
            row,
            col,
            if refused {
                Value::Error(ErrorKind::Spill)
            } else {
                computed.values.into_iter().next().unwrap_or_default()
            },
        );
    }

    fn value(&self, row: u32, col: u32) -> &Value {
        let Some((part, c)) = self.inside(row, col) else {
            return &Value::Empty;
        };
        if let Some(v) = part.known(row, c) {
            return v;
        }
        // One that waits for its formula, or for the formula that fills it.
        if part.pending.borrow().holds(row, c) {
            self.needed.borrow_mut().push((row, col));
            return &Value::Empty;
        }
        let v = match &part.table.cell(row, c).content {
            Content::Empty | Content::Formula(_) => Value::Empty,
            Content::Text(t) => Value::Text(t.plain()),
            Content::Number(n) => Value::Number(n.0),
            Content::Bool(b) => Value::Bool(*b),
            Content::Date(d) => Value::Date(d.0),
            Content::Duration(d) => Value::Duration(d.0),
        };
        part.values[part.index(row, c)].get_or_init(|| v)
    }
}

impl<T: CellText> Formats for Evaluator<'_, T> {
    fn at(&self, at: CellRef) -> Option<Option<Format>> {
        let (part, col) = self.inside(at.row, at.col)?;
        let cell = part.table.cell(at.row, col);
        let number = match &cell.content {
            Content::Number(_) | Content::Date(_) | Content::Duration(_) => true,
            Content::Text(_) | Content::Bool(_) => false,
            Content::Formula(_) | Content::Empty => matches!(
                part.known(at.row, col),
                Some(Value::Number(_) | Value::Date(_) | Value::Duration(_))
            ),
        };
        number.then(|| {
            let formats = self.formats.borrow();
            let own = match &part.done {
                Some(done) => done.formats.get(&(at.row, col)),
                None => formats.get(&(at.row, at.col)),
            };
            let own = own.unwrap_or_else(|| {
                let value = cell.content.constant();
                cell.format.written_for(&value.unwrap_or(Value::Empty))
            });
            rank(own).map(|_| own.clone())
        })
    }
}

impl<T: CellText> Context for Evaluator<'_, T> {
    fn cell(&self, at: CellRef) -> &Value {
        self.value(at.row, at.col)
    }

    fn day_name(&self, weekday: usize) -> &str {
        self.locale.words.weekdays[weekday % 7]
    }

    fn month_name(&self, month: usize) -> &str {
        self.locale.words.months[month % 12]
    }

    fn read_date(&self, text: &str) -> Option<f64> {
        crate::format::parse_date(text.trim(), self.locale)
    }

    fn read_number(&self, text: &str) -> Option<f64> {
        crate::format::parse_number(text, self.locale).map(|(n, _)| n)
    }

    fn marks(&self) -> (char, char) {
        (self.locale.decimal, self.locale.group)
    }

    fn here(&self) -> Option<CellRef> {
        self.here.get()
    }

    fn bound(&self, formula: &Formula) -> Formula {
        let start = self.here.get().map_or(0, |at| table_start(at.col));
        self.bind(start, formula)
    }

    fn body_rows(&self, col: u32) -> Range<u32> {
        let part = self.part(col);
        part.map_or(0..0, |(part, _)| {
            part.table.body_start()..part.table.body_end()
        })
    }

    fn body_cols(&self, col: u32) -> Range<u32> {
        let start = table_start(col);
        let cols = |part: &Part<'_, T>| start + part.table.header_cols()..start + part.table.cols();
        self.part(col).map_or(0..0, |(part, _)| cols(part))
    }

    fn write_date(&self, date: f64) -> String {
        let format = Format::DateTime {
            date: DateStyle::Short,
            time: if date.fract() == 0.0 {
                TimeStyle::None
            } else {
                TimeStyle::Short
            },
        };
        format.show(&Value::Date(date), self.locale).text
    }

    fn random(&self) -> f64 {
        // By the cells of the table and a key of this run: the same until
        // a cell changes, whatever draws or saves the table.
        static KEYS: OnceLock<RandomState> = OnceLock::new();
        let at = self.here.get().unwrap_or(CellRef::new(0, 0));
        let table = self.part(at.col).map_or(0, |(part, _)| {
            let of = || part.table.fingerprint(KEYS.get_or_init(RandomState::new));
            *part.random.get_or_init(of)
        });
        // By the cell too, so that they do not go by the order in which the
        // cells are computed.
        let here = u64::from(at.row) << 32 | u64::from(at.col % TABLE_COLUMNS);
        let here = here.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
        let taken = self.randoms.get();
        self.randoms.set(taken + 1);
        // The SplitMix64 generator, and the 53 bits that a number holds.
        let mut n = (table ^ here).wrapping_add(taken.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        n = (n ^ (n >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        n = (n ^ (n >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((n ^ (n >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn in_subtotal(&self, at: CellRef, _visible: bool) -> bool {
        // TODO(B-351): leave the hidden rows out once rows hide.
        let Some((part, col)) = self.part(at.col) else {
            return true;
        };
        let subtotals = part.subtotals.get_or_init(|| {
            let has_one = |at: &(u32, u32)| {
                let content = &part.table.cell(at.0, at.1).content;
                matches!(content, Content::Formula(f) if f.to_uppercase().contains("SUBTOTAL("))
            };
            let rows = 0..part.table.rows();
            let cells = rows.flat_map(|r| (0..part.table.cols()).map(move |c| (r, c)));
            cells.filter(has_one).collect()
        });
        !subtotals.contains(&(at.row, col))
    }

    fn money(&self, amount: f64, decimals: u8) -> String {
        let format = Format::Currency {
            symbol: self.locale.currency.clone(),
            decimals: Some(decimals),
            thousands: true,
            negative: Negative::Parentheses,
            accounting: false,
        };
        format.show(&Value::Number(amount), self.locale).text
    }

    fn filled(&self, at: CellRef) -> Option<(u32, u32)> {
        self.formula_at(at.row, at.col)?;
        let (part, col) = self.inside(at.row, at.col)?;
        let granted = match &part.done {
            Some(done) => done.array(at.row, col),
            None => self.spills.granted.get(&(at.row, at.col)).copied(),
        };
        Some(granted.unwrap_or((1, 1)))
    }

    fn formula(&self, at: CellRef) -> Option<String> {
        self.formula_at(at.row, at.col).map(str::to_owned)
    }

    fn header_names(&self, axis: Axis, at: CellRef) -> Vec<String> {
        let Some((part, col)) = self.inside(at.row, at.col) else {
            return Vec::new();
        };
        let t = part.table;
        let name = |r: u32, c: u32| header_text(t, r, c).filter(|n| !n.is_empty());
        match axis {
            Axis::Columns => {
                let rows = (0..t.header_rows()).rev();
                rows.filter_map(|r| name(r, col)).collect()
            }
            Axis::Rows => {
                let cols = (0..t.header_cols()).rev();
                cols.filter_map(|c| name(at.row, c)).collect()
            }
        }
    }

    fn table_name(&self, col: u32) -> TableName {
        let part = self.part(col).map(|(part, _)| part);
        TableName {
            sheet: part.and_then(|part| part.sheet).map(str::to_owned),
            table: part.map_or_else(String::new, |part| part.table.name.clone()),
        }
    }

    fn link(&self, address: &str) {
        if let Some(here) = self.here.get() {
            let at = (here.row, here.col);
            self.links.borrow_mut().insert(at, address.to_owned());
        }
    }

    fn units_lost(&self) {
        if let Some(here) = self.here.get() {
            self.warned.borrow_mut().insert((here.row, here.col));
        }
    }

    fn memo(&self) -> Option<&Memo> {
        Some(&self.memo)
    }

    fn now(&self) -> f64 {
        self.now
    }

    /// A charge refused leaves the work as it was, for the formulas
    /// that ask for less.
    fn spend(&self, work: u64) -> bool {
        match self.work_left.get().checked_sub(work) {
            Some(left) => {
                self.work_left.set(left);
                true
            }
            None => false,
        }
    }

    fn spend_done(&self, work: u64) -> bool {
        let fits = self.spend(work);
        if !fits {
            self.work_left.set(0);
        }
        fits
    }
}

impl<T: CellText> Table<T> {
    /// The values of all the cells, with the formulas computed; `now` is
    /// the date and time for TODAY and NOW, in days from 30 December 1899,
    /// and `locale` how formulas read and write dates and money.
    pub fn values(&self, now: f64, locale: &Locale) -> Values {
        let shared = SHARED_WORK.with(|w| {
            w.borrow_mut().as_mut().map(|w| {
                let now = *w.now.get_or_insert(now);
                (w.left, now, self.fingerprint(&w.keys))
            })
        });
        let Some((left, now, key)) = shared else {
            return self.values_within(now, locale, MAX_WORK);
        };
        let done =
            SHARED_WORK.with(|w| w.borrow().as_ref().and_then(|w| w.done.get(&key).cloned()));
        if let Some(values) = done {
            return values;
        }
        let (values, spent) = self.values_spent(now, locale, MAX_WORK.min(left));
        SHARED_WORK.with(|w| {
            if let Some(w) = w.borrow_mut().as_mut() {
                w.left = w.left.saturating_sub(spent);
                w.done.insert(key, values.clone());
            }
        });
        values
    }

    /// What the values of the table depend on, apart from the time,
    /// which is the same for the whole scope: its cells with their formats,
    /// headers and footers.
    fn fingerprint(&self, keys: &std::collections::hash_map::RandomState) -> u64 {
        use std::hash::{BuildHasher, Hash, Hasher};
        let mut h = keys.build_hasher();
        (self.rows(), self.cols()).hash(&mut h);
        (self.header_rows(), self.header_cols(), self.footer_rows()).hash(&mut h);
        for r in 0..self.rows() {
            for c in 0..self.cols() {
                let cell = self.cell(r, c);
                (&cell.content, &cell.format).hash(&mut h);
            }
        }
        h.finish()
    }

    /// [`Table::values`] with `work` for the formulas to do.
    fn values_within(&self, now: f64, locale: &Locale, work: u64) -> Values {
        self.values_spent(now, locale, work).0
    }

    /// [`Table::values_within`], with the work spent.
    fn values_spent(&self, now: f64, locale: &Locale, work: u64) -> (Values, u64) {
        let alone = Book::new([BookTable {
            on: 0,
            sheet: None,
            table: self,
            kept: None,
        }]);
        let (mut values, spent) = alone.compute(&[(0, None)], now, locale, work);
        (values.pop().unwrap_or_default(), spent)
    }
    /// A cell as it shows: its value in its format.
    pub fn shown(&self, values: &Values, row: u32, col: u32, locale: &Locale) -> Shown {
        self.format(values, row, col)
            .show(values.get(row, col), locale)
    }

    /// The format that writes the value of a cell: its own, or that of the
    /// money or the like that the formula of an Automatic cell computes.
    pub fn format<'a>(&'a self, values: &'a Values, row: u32, col: u32) -> &'a Format {
        let result = values.formats.get(&(row, col));
        result.unwrap_or_else(|| {
            let value = values.get(row, col);
            self.cell(row, col).format.written_for(value)
        })
    }

    /// Where the text of a cell links to: to the place that it was given,
    /// or to the one that its formula names with HYPERLINK.
    pub fn link<'a>(&'a self, values: &'a Values, row: u32, col: u32) -> Option<&'a str> {
        let own = self.cell(row, col).linked();
        own.map(|link| &**link).or_else(|| values.link(row, col))
    }

    /// What the rules of conditional formatting of a cell change in it
    /// (TAB-21).
    pub fn rule_style(&self, values: &Values, row: u32, col: u32) -> RuleStyle {
        let cell = self.cell(row, col);
        if cell.rules.is_empty() {
            return RuleStyle::default();
        }
        // The texts that rules compare, put in lower case for each, are
        // taken from what the rules of the document laid out may do, apart
        // from its formulas: a file can give a million cells many rules
        // that each compare long texts.
        let value = values.get(row, col);
        if !spend_on_rules(conditional::text_work(&cell.rules, value)) {
            return RuleStyle::default();
        }
        let refused = std::cell::Cell::new(false);
        let style = conditional::apply(
            &cell.rules,
            &conditional::Tested {
                value,
                checkbox: cell.format == Format::Checkbox,
                now: values.now,
                week_starts: values.week_starts,
            },
            &|operand| match values.compared(operand) {
                Value::Text(t) if !spend_on_rules(t.len() as u64) => {
                    refused.set(true);
                    Value::Empty
                }
                value => value,
            },
        );
        if refused.get() {
            return RuleStyle::default();
        }
        style
    }
}

impl<T: CellText + 'static> Book<'_, T> {
    /// The values of a table of the book, as [`Table::values`] gives them,
    /// with what its formulas read in the others. While a [`WorkScope`]
    /// lives, a table and those that it reads are computed once, and the
    /// document does not change.
    pub fn values(&self, at: usize, now: f64, locale: &Locale) -> Arc<Values> {
        let Some(place) = self.places().get(at) else {
            return Arc::default();
        };
        if !place.table.has_links() {
            return Arc::new(place.table.values(now, locale));
        }
        let _scope = share_work();
        let known = |place: &BookTable<'_, T>| {
            let at = Arc::as_ptr(place.kept?) as usize;
            let of = |w: &SharedWork| w.linked.get(&at).map(|(_, values)| values.clone());
            SHARED_WORK.with(|w| w.borrow().as_ref().and_then(of))
        };
        let keep = |place: &BookTable<'_, T>, values: &Arc<Values>| {
            if let Some(table) = place.kept {
                let at = Arc::as_ptr(table) as usize;
                let table: Arc<dyn Any> = table.clone();
                SHARED_WORK.with(|w| {
                    if let Some(w) = w.borrow_mut().as_mut() {
                        w.linked.insert(at, (table, values.clone()));
                    }
                });
            }
        };
        if let Some(values) = known(place) {
            return values;
        }
        let tables: Vec<(usize, Option<Arc<Values>>)> = (self.read_from(at).into_iter())
            .filter_map(|at| {
                let place = self.places().get(at)?;
                let values = known(place).or_else(|| {
                    let alone = || {
                        let values = Arc::new(place.table.values(now, locale));
                        keep(place, &values);
                        values
                    };
                    (!place.table.has_links()).then(alone)
                });
                Some((at, values))
            })
            .collect();
        let (left, now) = SHARED_WORK.with(|w| {
            let mut w = w.borrow_mut();
            let w = w.as_mut();
            w.map_or((MAX_WORK, now), |w| (w.left, *w.now.get_or_insert(now)))
        });
        let new = tables.iter().filter(|(_, values)| values.is_none()).count();
        let work = left.min(MAX_WORK.saturating_mul(new as u64));
        let (values, spent) = self.compute(&tables, now, locale, work);
        SHARED_WORK.with(|w| {
            if let Some(w) = w.borrow_mut().as_mut() {
                w.left = w.left.saturating_sub(spent);
            }
        });
        let mut out = Arc::default();
        for ((of, known), values) in tables.into_iter().zip(values) {
            if known.is_none()
                && let Some(place) = self.places().get(of)
            {
                let values = Arc::new(values);
                keep(place, &values);
                if of == at {
                    out = values;
                }
            }
        }
        out
    }
}

impl<T: CellText> Book<'_, T> {
    /// The values of the cells of other tables that the rules of one compare
    /// with, among `parts`, once they are computed. Past the work left they
    /// have none, and those rules do not apply.
    fn read_by_rules(
        &self,
        of: &Part<'_, T>,
        parts: &[Part<'_, T>],
        places: &HashMap<usize, u32>,
        work_left: &mut u64,
    ) -> HashMap<TableName, HashMap<(u32, u32), Value>> {
        let mut out: HashMap<TableName, HashMap<(u32, u32), Value>> = HashMap::new();
        if of.done.is_some() {
            return out;
        }
        for (name, at) in of.table.read_by_rules() {
            let part = self.find(of.place, name).and_then(|at| places.get(&at));
            let Some(part) = part.and_then(|part| parts.get(*part as usize)) else {
                continue;
            };
            let inside = at.row < part.table.rows() && at.col < part.table.cols();
            let value = inside.then(|| part.known(at.row, at.col)).flatten();
            let value = value.unwrap_or(&Value::Empty);
            let text = match value {
                Value::Text(text) => text.len() as u64,
                _ => 0,
            };
            let Some(left) = work_left.checked_sub(1 + name.table.len() as u64 + text) else {
                break;
            };
            *work_left = left;
            if !out.contains_key(name) {
                out.insert(name.clone(), HashMap::new());
            }
            if let Some(cells) = out.get_mut(name) {
                cells.insert((at.row, at.col), value.clone());
            }
        }
        out
    }

    /// The values of some tables that read no others but these, at the places
    /// given, and the work spent. Those known are not computed again, and the
    /// values given for them are empty.
    fn compute(
        &self,
        tables: &[(usize, Option<Arc<Values>>)],
        now: f64,
        locale: &Locale,
        work: u64,
    ) -> (Vec<Values>, u64) {
        let place = |(at, (place, _)): (usize, &(usize, _))| (*place, at as u32);
        let places: HashMap<usize, u32> = tables.iter().enumerate().map(place).collect();
        let mut spills = Spills::default();
        let mut work_left = work;
        // The tables are computed again while the cells that their formulas
        // fill change, as others may read them. Those with no arrays are
        // computed once.
        let mut pass = 0;
        loop {
            let part = |(at, (place, done)): (u32, &(usize, Option<Arc<Values>>))| {
                let part = Part::of(self.places().get(*place)?, *place, done.clone());
                if done.is_none() {
                    let pending = Pending::new(part.table, at * TABLE_COLUMNS, &spills);
                    part.pending.replace(pending);
                }
                Some(part)
            };
            let parts: Vec<Part<'_, T>> = (0..).zip(tables).filter_map(part).collect();
            let eval = Evaluator::new(self, (&parts, &places), &spills, (now, locale), work_left);
            for (at, part) in (0..).zip(&parts).filter(|(_, part)| part.done.is_none()) {
                let start = at * TABLE_COLUMNS;
                for r in 0..part.table.rows() {
                    for c in start..start + part.table.cols() {
                        if eval.waits(r, c) {
                            eval.prepare(r, c);
                        }
                        eval.value(r, c);
                    }
                }
            }
            work_left = eval.work_left.get();
            let mut circular = spills.circular.clone();
            let is_circular =
                |at: &&(u32, u32)| *eval.value(at.0, at.1) == Value::Error(ErrorKind::Circular);
            circular.extend(spills.granted.keys().filter(is_circular));
            let wanted = eval.wanted.into_inner();
            let (links, formats) = (eval.links.into_inner(), eval.formats.into_inner());
            let (cycles, warned) = (eval.circular.into_inner(), eval.warned.into_inner());
            // What does not settle depends on the cells that it fills.
            if pass >= MAX_PASSES {
                let changed = |at: &(u32, u32), shape: &(u32, u32)| {
                    pass >= 2 * MAX_PASSES || spills.granted.get(at) != Some(shape)
                };
                let many = wanted.iter().filter(|(_, shape)| **shape != (1, 1));
                circular.extend(
                    many.filter(|(at, shape)| changed(at, shape))
                        .map(|(at, _)| *at),
                );
            }
            let next = Spills::of(&parts, &wanted, circular);
            if next != spills {
                spills = next;
                pass += 1;
                continue;
            }
            let of_others: Vec<_> = parts
                .iter()
                .map(|part| self.read_by_rules(part, &parts, &places, &mut work_left))
                .collect();
            let mut out: Vec<Values> = parts
                .into_iter()
                .zip(of_others)
                .map(|(part, of_others)| Values {
                    of_others,
                    cols: part.table.cols(),
                    values: (part.values.into_iter())
                        .map(|v| v.into_inner().unwrap_or_default())
                        .collect(),
                    now,
                    week_starts: locale.week.0,
                    ..Values::default()
                })
                .collect();
            // Each table takes what is of its cells.
            let mut of = |(row, col): (u32, u32), keep: &mut dyn FnMut(&mut Values, (u32, u32))| {
                if let Some(values) = out.get_mut((col / TABLE_COLUMNS) as usize) {
                    keep(values, (row, col % TABLE_COLUMNS));
                }
            };
            for (at, shape) in wanted {
                let shape = if spills.granted.contains_key(&at) {
                    shape
                } else {
                    (1, 1)
                };
                of(at, &mut |values, at| {
                    values.arrays.insert(at, shape);
                });
            }
            for (at, address) in links {
                of(at, &mut |values, at| {
                    values.links.insert(at, address.clone());
                });
            }
            for (at, format) in formats {
                of(at, &mut |values, at| {
                    values.formats.insert(at, format.clone());
                });
            }
            for at in cycles {
                of(at, &mut |values, at| {
                    values.circular.insert(at);
                });
            }
            for at in warned {
                of(at, &mut |values, at| {
                    values.warned.insert(at);
                });
            }
            return (out, work - work_left);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Locale;

    #[test]
    fn tab_32_formulas_compute_and_cycles_are_errors() {
        let en = Locale::en_us();
        let mut t: Table<String> = Table::new(4, 3);
        t.type_text(0, 1, "2006", &en);
        t.type_text(1, 1, "10", &en);
        t.type_text(2, 1, "5", &en);
        t.type_text(3, 1, "=SUM('2006')", &en);
        t.type_text(3, 2, "=C4+1", &en);
        t.set_footer_rows(1).unwrap();
        t.type_text(1, 2, "=B2*TODAY()", &en);
        let v = t.values(2.0, &Locale::en_us());
        assert_eq!(v.get(3, 1), &Value::Number(15.0));
        assert_eq!(v.get(3, 2), &Value::Error(ErrorKind::Circular));
        assert_eq!(v.get(1, 2), &Value::Number(20.0));
        assert_eq!(t.shown(&v, 3, 1, &en).text, "15");
    }

    #[test]
    fn formulas_stop_when_their_work_is_spent() {
        let en = Locale::en_us();
        let mut t: Table<String> = Table::new(40, 2);
        for r in 0..40 {
            t.type_text(r, 0, "1", &en);
            // Each reads 65,535 cells, most of them past the table: SUM
            // would read them once for all.
            t.type_text(r, 1, "=SUMSQ(A1:A65535)", &en);
        }
        let v = t.values_within(0.0, &Locale::en_us(), 1 << 20);
        assert_eq!(v.get(0, 1), &Value::Number(40.0));
        assert_eq!(v.get(39, 1), &Value::Error(ErrorKind::Value));
        // A table of the size people make is far from the limit.
        let v = t.values(0.0, &Locale::en_us());
        assert_eq!(v.get(39, 1), &Value::Number(40.0));
    }

    #[test]
    fn b_206_a_running_total_of_many_rows_is_computed() {
        // Each row read the whole column above it, and past some
        // sixteen thousand rows the work was spent.
        let en = Locale::en_us();
        let rows = 20_000;
        let mut t: Table<String> = Table::new(rows, 3);
        t.set_header_rows(0).unwrap();
        for r in 0..rows {
            let row = r + 1;
            t.type_text(r, 0, "2", &en);
            t.type_text(r, 1, &format!("=SUM(A$1:A{row})"), &en);
            // A total of formulas too, and the other ways to read a range.
            t.type_text(
                r,
                2,
                &format!("=MAX(B$1:B{row})-MIN(B$1:B{row})+COUNT(A$1:A{row})"),
                &en,
            );
        }
        // An error is in the totals from its row on.
        t.type_text(rows - 2, 0, "=1/0", &en);
        let v = t.values_within(0.0, &Locale::en_us(), 1 << 20);
        assert_eq!(v.get(0, 1), &Value::Number(2.0));
        assert_eq!(v.get(9_999, 1), &Value::Number(20_000.0));
        assert_eq!(v.get(9_999, 2), &Value::Number(19_998.0 + 10_000.0));
        assert_eq!(v.get(rows - 3, 1), &Value::Number(39_996.0));
        for row in [rows - 2, rows - 1] {
            for col in [1, 2] {
                assert_eq!(v.get(row, col), &Value::Error(ErrorKind::DivisionByZero));
            }
        }
    }

    #[test]
    fn b_206_totals_of_the_rows_that_are_left_are_computed() {
        // Each starts in its own row and ends in the last one.
        let en = Locale::en_us();
        let rows = 20_000;
        let mut t: Table<String> = Table::new(rows, 2);
        t.set_header_rows(0).unwrap();
        for r in 0..rows {
            t.type_text(r, 0, "0.1", &en);
            t.type_text(r, 1, &format!("=SUM(A{}:A$20000)", r + 1), &en);
        }
        let v = t.values(0.0, &Locale::en_us());
        for (r, total) in [
            (0, 2_000.0),
            (1, 1_999.9),
            (9_999, 1_000.1),
            (rows - 1, 0.1),
        ] {
            assert_eq!(v.get(r, 1), &Value::Number(total), "row {r}");
        }
    }

    #[test]
    fn b_206_rows_that_look_their_own_value_up_are_computed() {
        // Each row went through the whole column: past some hundreds of
        // rows of text the work was spent.
        let en = Locale::en_us();
        let rows = 5_000;
        let mut t: Table<String> = Table::new(rows, 7);
        t.set_header_rows(0).unwrap();
        for r in 0..rows {
            let n = r + 1;
            // Each name twice, in one case and the other.
            let name = format!("{} {}", if r % 2 == 0 { "Name" } else { "NAME" }, r / 2);
            t.type_text(r, 0, &name, &en);
            t.type_text(r, 1, &n.to_string(), &en);
            for (c, formula) in [
                format!("=COUNTIF(A$1:A$5000,A{n})"),
                format!("=SUMIF(A$1:A$5000,A{n},B$1:B$5000)"),
                format!("=MATCH(A{n},A$1:A$5000,0)"),
                format!("=VLOOKUP(A{n},A$1:B$5000,2,FALSE)"),
                format!("=AVERAGEIF(B$1:B$5000,B{n})"),
            ]
            .iter()
            .enumerate()
            {
                t.type_text(r, c as u32 + 2, formula, &en);
            }
        }
        let v = t.values_within(0.0, &Locale::en_us(), 1 << 22);
        for r in [0, 1, 2_500, rows - 1] {
            let first = f64::from(r / 2 * 2 + 1);
            let row: Vec<_> = (2..7).map(|c| v.get(r, c).clone()).collect();
            let expected = [2.0, 2.0 * first + 1.0, first, first, f64::from(r + 1)];
            assert_eq!(row, expected.map(Value::Number), "row {r}");
        }
    }

    #[test]
    fn b_206_values_are_looked_up_the_same_with_an_index_and_without() {
        // The first formula goes through the range, and the next two look
        // in what they keep of it.
        let en = Locale::en_us();
        let mut t: Table<String> = Table::new(9, 6);
        t.set_header_rows(0).unwrap();
        for (r, text) in ["b", "", "=1/0", "0", "TRUE", "5/3/2026", "B", "a*", "7"]
            .iter()
            .enumerate()
        {
            t.type_text(r as u32, 0, text, &en);
            t.type_text(r as u32, 1, &(r * r).to_string(), &en);
        }
        let look = |formula: &str| {
            let mut t = t.clone();
            for r in 0..3 {
                t.type_text(r, 4, formula, &en);
            }
            let v = t.values(0.0, &Locale::en_us());
            assert_eq!(v.get(0, 4), v.get(1, 4), "{formula}");
            assert_eq!(v.get(0, 4), v.get(2, 4), "{formula}");
            v.get(0, 4).clone()
        };
        let number = |n: f64| Value::Number(n);
        assert_eq!(look("=COUNTIF(A$1:A$9,\"b\")"), number(2.0));
        assert_eq!(look("=COUNTIF(A$1:A$9,\"?\")"), number(2.0));
        assert_eq!(look("=COUNTIF(A$1:A$9,\"<>b\")"), number(7.0));
        assert_eq!(look("=COUNTIF(A$1:A$9,\"=7\")"), number(1.0));
        assert_eq!(look("=COUNTIF(A$1:A$9,-0)"), number(1.0));
        assert_eq!(look("=COUNTIF(A$1:A$9,TRUE)"), number(1.0));
        assert_eq!(look("=COUNTIF(A$1:A$9,A$6)"), number(1.0));
        assert_eq!(look("=SUMIF(A$1:B$4,0)"), number(0.0));
        assert_eq!(look("=SUMIF(A$1:A$9,\"b\",B$1:B$3)"), number(0.0));
        assert_eq!(look("=SUMIF(A$1:A$9,\"b\",B$1:C$9)"), number(9.0));
        assert_eq!(look("=MATCH(\"B\",A$1:A$9,0)"), number(1.0));
        assert_eq!(look("=MATCH(\"a*\",A$1:A$9,0)"), number(8.0));
        assert_eq!(look("=VLOOKUP(7,A$1:B$9,2,FALSE)"), number(64.0));
        assert_eq!(look("=HLOOKUP(0,A$4:B$9,6,FALSE)"), number(7.0));
        assert_eq!(
            look("=VLOOKUP(8,A$1:B$9,2,FALSE)"),
            Value::Error(ErrorKind::NotAvailable)
        );
        assert_eq!(
            look("=VLOOKUP(7,A$1:B$9,3,FALSE)"),
            Value::Error(ErrorKind::Reference)
        );
    }

    #[test]
    fn b_206_a_range_shorter_than_one_read_before_is_read_again() {
        let en = Locale::en_us();
        let mut t: Table<String> = Table::new(4, 2);
        for r in 0..4 {
            t.type_text(r, 0, &(r + 1).to_string(), &en);
            // From the longest to the shortest.
            t.type_text(r, 1, &format!("=SUM(A$1:A{})", 4 - r), &en);
        }
        let v = t.values(0.0, &Locale::en_us());
        let totals: Vec<_> = (0..4).map(|r| v.get(r, 1).clone()).collect();
        assert_eq!(totals, [10.0, 6.0, 3.0, 1.0].map(Value::Number));
    }

    #[test]
    fn the_tables_of_a_document_share_their_work() {
        let en = Locale::en_us();
        let table = |n: &str| {
            let mut t: Table<String> = Table::new(12, 2);
            for r in 0..12 {
                t.type_text(r, 0, n, &en);
                t.type_text(r, 1, "=SUMSQ(A1:A65535)", &en);
            }
            t
        };
        let (one, two) = (table("1"), table("2"));
        {
            let _scope = share_work();
            SHARED_WORK.with(|w| {
                if let Some(w) = w.borrow_mut().as_mut() {
                    w.left = 1 << 20;
                }
            });
            // A scope opened inside shares the same budget.
            let _inner = share_work();
            let first = one.values(0.0, &Locale::en_us());
            assert_eq!(first.get(11, 1), &Value::Number(12.0));
            // The same table again, as a layout does, takes no more work.
            assert_eq!(one.values(0.0, &Locale::en_us()), first);
            assert_eq!(one.clone().values(0.0, &Locale::en_us()), first);
            // A second later, as a layout asks again, too.
            assert_eq!(one.values(1.0 / 86_400.0, &Locale::en_us()), first);
            let second = two.values(0.0, &Locale::en_us());
            assert_eq!(second.get(11, 1), &Value::Error(ErrorKind::Value));
        }
        // Out of the scope, each table has its own work again.
        assert!(SHARED_WORK.with(|w| w.borrow().is_none()));
        assert_eq!(
            two.values(0.0, &Locale::en_us()).get(11, 1),
            &Value::Number(48.0)
        );
    }

    #[test]
    fn matching_without_stars_spends_little() {
        // A thousand rows that each count their name among the others
        // (review of the pull request of RV batch 2).
        let en = Locale::en_us();
        let mut t: Table<String> = Table::new(1000, 3);
        for r in 0..1000 {
            let row = r + 1;
            t.type_text(r, 0, &format!("{:a>20}", r), &en);
            t.type_text(r, 1, &format!("=COUNTIF($A$1:$A$1000,A{row})"), &en);
            t.type_text(r, 2, &format!("=MATCH(A{row},$A$1:$A$1000,0)"), &en);
        }
        let v = t.values(0.0, &Locale::en_us());
        assert_eq!(v.get(999, 1), &Value::Number(1.0));
        assert_eq!(v.get(999, 2), &Value::Number(1000.0));
        // Approximate lookups compare each long text, and spend it.
        let mut t: Table<String> = Table::new(100, 2);
        for r in 0..100 {
            t.type_text(r, 0, &format!("x{r:0>2999}"), &en);
            t.type_text(r, 1, "=MATCH($A$100,$A$1:$A$100,1)", &en);
        }
        let v = t.values_within(0.0, &Locale::en_us(), 1 << 22);
        assert_eq!(v.get(0, 1), &Value::Number(100.0));
        // Reading the range alone would leave work for all of them.
        assert_eq!(v.get(7, 1), &Value::Error(ErrorKind::Value));
    }

    #[test]
    fn rules_compare_long_texts_within_the_work_of_the_document() {
        use crate::conditional::{Condition, Operand, Rule};
        let en = Locale::en_us();
        let mut t: Table<String> = Table::new(1, 2);
        t.type_text(0, 0, &"a".repeat(30_000), &en);
        t.type_text(0, 1, &"a".repeat(30_000), &en);
        let rule = Rule {
            kind: Default::default(),
            condition: Condition::Equal(Operand::Cell(CellRef::new(0, 0))),
            style: RuleStyle {
                bold: Some(true),
                ..RuleStyle::default()
            },
        };
        t.cell_mut(0, 1).rules = std::sync::Arc::from(vec![rule; 10]);
        let v = t.values(0.0, &Locale::en_us());
        assert_eq!(t.rule_style(&v, 0, 1).bold, Some(true));
        let _scope = share_work();
        assert_eq!(t.rule_style(&v, 0, 1).bold, Some(true));
        SHARED_WORK.with(|w| {
            if let Some(w) = w.borrow_mut().as_mut() {
                w.rules_left = 700_000;
            }
        });
        // The first time fits, the second does not.
        assert_eq!(t.rule_style(&v, 0, 1).bold, Some(true));
        assert_eq!(t.rule_style(&v, 0, 1).bold, None);
        // The formulas keep their own work.
        let left = SHARED_WORK.with(|w| w.borrow().as_ref().map(|w| w.left));
        assert_eq!(left, Some(MAX_DOCUMENT_WORK));
    }

    #[test]
    fn copies_of_a_long_text_spend_the_work() {
        // A long text and many cells that each repeat it (review of the
        // pull request of RV batch 2).
        let en = Locale::en_us();
        let mut t: Table<String> = Table::new(200, 2);
        t.type_text(0, 0, &"a".repeat(30_000), &en);
        for r in 1..200 {
            t.type_text(r, 0, "=$A$1", &en);
        }
        t.type_text(199, 1, "=1+1", &en);
        let v = t.values_within(0.0, &Locale::en_us(), 1 << 20);
        assert!(matches!(v.get(1, 0), Value::Text(_)));
        assert_eq!(v.get(199, 0), &Value::Error(ErrorKind::Value));
        // A text copied and refused spends the rest, so the formulas after
        // it do not each copy it to be refused.
        assert_eq!(v.get(199, 1), &Value::Error(ErrorKind::Value));
    }

    #[test]
    fn a_range_refused_leaves_the_work_to_the_other_formulas() {
        let en = Locale::en_us();
        let mut t: Table<String> = Table::new(3, 2);
        t.type_text(0, 0, "2", &en);
        // Larger than any range a formula reads.
        t.type_text(0, 1, "=SUM(A1:ZZZ60000)", &en);
        t.type_text(1, 1, "=A1*3", &en);
        // Larger than the work left, but not than the limit of a range.
        t.type_text(2, 1, "=SUM(A1:A60000)", &en);
        let v = t.values_within(0.0, &Locale::en_us(), 1_000);
        assert_eq!(v.get(0, 1), &Value::Error(ErrorKind::Reference));
        assert_eq!(v.get(2, 1), &Value::Error(ErrorKind::Value));
        assert_eq!(v.get(1, 1), &Value::Number(6.0));
    }

    #[test]
    fn the_place_of_its_own_cell_is_not_circular() {
        let en = Locale::en_us();
        let mut t: Table<String> = Table::new(3, 1);
        t.type_text(1, 0, "=ROW(A2)-1", &en);
        t.type_text(2, 0, "=ROWS(A1:A3)+COLUMN(A3)", &en);
        let v = t.values(0.0, &Locale::en_us());
        assert_eq!(v.get(1, 0), &Value::Number(1.0));
        assert_eq!(v.get(2, 0), &Value::Number(4.0));
    }

    #[test]
    fn long_texts_made_by_formulas_are_bounded() {
        let en = Locale::en_us();
        let mut t: Table<String> = Table::new(30, 2);
        t.type_text(0, 0, "=REPT(\"ab\",10000)", &en);
        // Each doubles the text before it.
        for r in 1..30 {
            t.type_text(r, 0, &format!("=A{r}&A{r}"), &en);
        }
        t.type_text(0, 1, "=SUBSTITUTE(A1,\"a\",A1)", &en);
        t.type_text(1, 1, "=CONCATENATE(A1,A1)", &en);
        let v = t.values(0.0, &Locale::en_us());
        assert!(matches!(v.get(0, 0), Value::Text(s) if s.len() == 20_000));
        assert_eq!(v.get(1, 0), &Value::Error(ErrorKind::Value));
        assert_eq!(v.get(29, 0), &Value::Error(ErrorKind::Value));
        assert_eq!(v.get(0, 1), &Value::Error(ErrorKind::Value));
        assert_eq!(v.get(1, 1), &Value::Error(ErrorKind::Value));
        // Texts within the limit, many times over, spend the work.
        let mut t: Table<String> = Table::new(100, 1);
        for r in 0..100 {
            t.type_text(r, 0, "=REPT(\"a\",30000)", &en);
        }
        let v = t.values_within(0.0, &Locale::en_us(), 1 << 20);
        assert!(matches!(v.get(0, 0), Value::Text(_)));
        assert_eq!(v.get(99, 0), &Value::Error(ErrorKind::Value));
    }

    #[test]
    fn the_longest_sum_a_formula_holds_is_computed_and_moved() {
        // In a thread with the small stack of the tests, without
        // optimization.
        let en = Locale::en_us();
        let mut t: Table<String> = Table::new(3, 1);
        t.type_text(0, 0, "1", &en);
        let sum = format!("=A1{}", "+A1".repeat(1_020));
        t.type_text(1, 0, &sum, &en);
        assert_eq!(
            t.values(0.0, &Locale::en_us()).get(1, 0),
            &Value::Number(1_021.0)
        );
        t.insert_rows(0, 1).unwrap();
        assert!(t.source_text(2, 0, &en).starts_with("=A2+A2"));
    }

    #[test]
    fn a_long_chain_of_formulas_is_computed_without_recursion() {
        // A1 = A2 + 1, A2 = A3 + 1 and so on, a running balance from the
        // bottom up, overflowed the stack (review RV, batch 2).
        let en = Locale::en_us();
        let n = 20_000;
        let mut t: Table<String> = Table::new(n, 1);
        for r in 0..n - 1 {
            t.type_text(r, 0, &format!("=A{}+1", r + 2), &en);
        }
        t.type_text(n - 1, 0, "1", &en);
        let v = t.values(0.0, &Locale::en_us());
        assert_eq!(v.get(0, 0), &Value::Number(f64::from(n)));
        // A chain that closes on itself is circular in every cell.
        t.type_text(n - 1, 0, "=A1", &en);
        let v = t.values(0.0, &Locale::en_us());
        assert_eq!(v.get(0, 0), &Value::Error(ErrorKind::Circular));
        assert_eq!(v.get(n - 1, 0), &Value::Error(ErrorKind::Circular));
    }
}
