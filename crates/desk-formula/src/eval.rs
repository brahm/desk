// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Evaluating formulas.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use crate::functions;
use crate::parse::{
    Axis, BinaryOp, CellRef, Expr, Formula, NESTING_COST, OPERATOR_COST, TableName, UnaryOp,
};
use crate::value::{ErrorKind, Kind, Value};
use crate::why::Fault;

/// How many columns each table takes in what a [`Context`] gives: the cells
/// of one table stand in the first ones, and those of each other table in as
/// many after, so that a cell of any table is a [`CellRef`].
pub const TABLE_COLUMNS: u32 = 1 << 16;

/// Where the columns start of the table that a column is of.
pub const fn table_start(col: u32) -> u32 {
    col - col % TABLE_COLUMNS
}

/// What a formula reads: the values of the cells of its table, and of the
/// others that it names.
pub trait Context {
    /// The value of a cell; [`Value::Empty`] outside the table. A formula
    /// cell gives its result, and a cell whose formula depends on itself
    /// gives [`ErrorKind::Circular`].
    fn cell(&self, at: CellRef) -> &Value;

    /// A formula with the cells that its headers, its whole rows and columns
    /// and the names of other tables stand for, where [`Context::cell`] has
    /// them; [`evaluate`] takes one that is so already.
    fn bound(&self, formula: &Formula) -> Formula {
        formula.clone()
    }

    /// The date and time now, in days from 30 December 1899, for TODAY
    /// and NOW.
    fn now(&self) -> f64 {
        0.0
    }

    /// Takes `work` from what the evaluation of the table may still do:
    /// one for each cell of a range read and for each byte of text made.
    /// False when too little is left, and the formula gives `#VALUE!`, so
    /// that formulas a file repeats cannot hold the app for minutes or
    /// fill its memory. No limit by default.
    fn spend(&self, work: u64) -> bool {
        let _ = work;
        true
    }

    /// Takes `work` already done, as a text copied, from what is left:
    /// all of it when too little is left, so that the formulas after it
    /// are not computed to be refused in turn. False then, as
    /// [`Context::spend`].
    fn spend_done(&self, work: u64) -> bool {
        self.spend(work)
    }

    /// The name of a day of the week, from 0 for Sunday, in the language
    /// of the document.
    fn day_name(&self, weekday: usize) -> &str {
        const DAYS: [&str; 7] = [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ];
        DAYS.get(weekday % 7).copied().unwrap_or_default()
    }

    /// The name of a month, from 0 for January, in the language of the
    /// document.
    fn month_name(&self, month: usize) -> &str {
        const MONTHS: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        MONTHS.get(month % 12).copied().unwrap_or_default()
    }

    /// The date or the time that a text reads as in the document; by
    /// default none does.
    fn read_date(&self, _text: &str) -> Option<f64> {
        None
    }

    /// A date as the document writes it.
    fn write_date(&self, date: f64) -> String {
        Value::Date(date).to_text().unwrap_or_default()
    }

    /// The number that a text reads as in the document, as `1.234,50` or
    /// `$100.50`; by default, as formulas write numbers.
    fn read_number(&self, text: &str) -> Option<f64> {
        Value::Text(text.to_owned()).to_number().ok()
    }

    /// The marks of the decimals and between the thousands of a number.
    fn marks(&self) -> (char, char) {
        ('.', ',')
    }

    /// The cell whose formula is computed.
    fn here(&self) -> Option<CellRef> {
        None
    }

    /// The rows that are neither headers nor footers in the table that a
    /// column is of.
    fn body_rows(&self, _col: u32) -> Range<u32> {
        0..u32::MAX
    }

    /// The columns that are no headers in the table that a column is of.
    fn body_cols(&self, _col: u32) -> Range<u32> {
        0..u32::MAX
    }

    /// An amount in the money of the document, one below 0 between
    /// parentheses.
    fn money(&self, amount: f64, decimals: u8) -> String {
        let n = format!("${:.*}", usize::from(decimals), amount.abs());
        if amount < 0.0 { format!("({n})") } else { n }
    }

    /// A number from 0 to 1 by chance, which stays until a cell changes.
    fn random(&self) -> f64;

    /// Whether a cell counts in a subtotal: another subtotal does not, nor
    /// one in a hidden row when only the `visible` ones do.
    fn in_subtotal(&self, _at: CellRef, _visible: bool) -> bool {
        true
    }

    /// The rows and columns that the formula of a cell fills with its
    /// values; none for a cell with no formula.
    fn filled(&self, _at: CellRef) -> Option<(u32, u32)> {
        None
    }

    /// The formula of a cell, as it is typed.
    fn formula(&self, _at: CellRef) -> Option<String> {
        None
    }

    /// The names of the headers over the column of a cell or beside its row,
    /// from the nearest to it.
    fn header_names(&self, _axis: Axis, _at: CellRef) -> Vec<String> {
        Vec::new()
    }

    /// The name of the table that a column is of, and of its sheet.
    fn table_name(&self, _col: u32) -> TableName {
        TableName {
            sheet: None,
            table: String::new(),
        }
    }

    /// Makes the cell whose formula is computed a link to an address.
    fn link(&self, _address: &str) {}

    /// Notes that the formula computed added a number to a duration, which
    /// lost its units.
    fn units_lost(&self) {}

    /// What the formulas of the table keep for each other; none by
    /// default.
    fn memo(&self) -> Option<&Memo> {
        None
    }
}

/// The first and the last column of a range, and its first row.
type Columns = (u32, u32, u32);

/// A regular expression, none for one that could not be read.
type Expression = Option<Rc<functions::Expression>>;

/// What the formulas of a table keep for each other while it is computed.
#[derive(Debug, Default)]
pub struct Memo {
    /// The totals of the ranges read, by their first column, their last
    /// column and their first row, down to the last row read. Each formula
    /// of a running total, `=SUM(B$2:B3)` under `=SUM(B$2:B2)`, reads one
    /// row more than the one above it, and not the whole column again.
    totals: RefCell<HashMap<Columns, (u32, Totals)>>,
    /// The totals of each [`BLOCK`] of rows read whole, by the first and the
    /// last column and the first row. Totals that end in one row and start
    /// each in its own, `=SUM(B2:B$900)` over `=SUM(B3:B$900)`, add them.
    blocks: RefCell<HashMap<Columns, Totals>>,
    /// Where each value is in the ranges looked up more than once: none for
    /// a range looked up once, which was gone through. A column where each
    /// row counts or looks up its own value among the others is read twice,
    /// and not once for each row.
    indexes: RefCell<HashMap<Area, Option<Rc<Index>>>>,
    /// The cells that the indexes hold.
    indexed: Cell<u64>,
    /// The regular expressions read, by their text and whether they go by
    /// any case: none for one that could not be read.
    pub(crate) expressions: RefCell<HashMap<(String, bool), Expression>>,
}

/// How many rows the totals of a block are of.
const BLOCK: u32 = 128;

/// The most cells that the indexes of a table hold, some 200 MB of them.
const MAX_INDEXED: u64 = 4_000_000;

/// Where each value is in a range, by rows from 0.
pub(crate) type Index = HashMap<Key, Vec<usize>>;

/// A value as looked up exactly: text in any case, and a number whether it
/// is a date, a duration or neither.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    Number(u64),
    Text(String),
    Bool(bool),
}

impl Key {
    pub(crate) fn of(value: &Value) -> Option<Self> {
        match value {
            // 0 and -0 are one number.
            Value::Number(n) | Value::Date(n) | Value::Duration(n) => {
                Some(Self::Number((n + 0.0).to_bits()))
            }
            Value::Text(t) => Some(Self::Text(t.to_lowercase())),
            Value::Bool(b) => Some(Self::Bool(*b)),
            Value::Empty | Value::Error(_) => None,
        }
    }
}

/// The cells of a range, from the first to the last of its rows and
/// columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Area {
    first: (u32, u32),
    last: (u32, u32),
}

impl Area {
    pub(crate) fn between(a: CellRef, b: CellRef) -> Self {
        Self {
            first: (a.row.min(b.row), a.col.min(b.col)),
            last: (a.row.max(b.row), a.col.max(b.col)),
        }
    }

    /// The smallest range with this one and another.
    fn with(self, other: Self) -> Self {
        Self {
            first: (
                self.first.0.min(other.first.0),
                self.first.1.min(other.first.1),
            ),
            last: (self.last.0.max(other.last.0), self.last.1.max(other.last.1)),
        }
    }

    /// The cells that are in this range and in another.
    pub(crate) fn common(self, other: Self) -> Option<Self> {
        let first = (
            self.first.0.max(other.first.0),
            self.first.1.max(other.first.1),
        );
        let last = (self.last.0.min(other.last.0), self.last.1.min(other.last.1));
        (first.0 <= last.0 && first.1 <= last.1).then_some(Self { first, last })
    }

    /// The first row and column.
    pub(crate) fn start(&self) -> (u32, u32) {
        self.first
    }

    /// The last row and column.
    pub(crate) fn end(&self) -> (u32, u32) {
        self.last
    }

    /// A part of it, by its first row and column from 0 and how many there
    /// are of each; none when it is not all inside.
    pub(crate) fn part(&self, at: (usize, usize), size: (usize, usize)) -> Option<Self> {
        let (rows, cols) = self.shape();
        let inside = size.0 > 0 && size.1 > 0 && at.0 + size.0 <= rows && at.1 + size.1 <= cols;
        let first = (self.first.0 + at.0 as u32, self.first.1 + at.1 as u32);
        inside.then(|| Self {
            first,
            last: (first.0 + size.0 as u32 - 1, first.1 + size.1 as u32 - 1),
        })
    }

    /// The one cell of it in the row and the column of another cell, or in
    /// one of them when the range is of one column or of one row.
    fn beside(&self, cell: CellRef) -> Option<CellRef> {
        let one = |first: u32, last: u32, at: u32| match first == last {
            true => Some(first),
            false => (first..=last).contains(&at).then_some(at),
        };
        // The formula may be in another table.
        let col = table_start(self.first.1) + cell.col % TABLE_COLUMNS;
        let row = one(self.first.0, self.last.0, cell.row)?;
        let col = one(self.first.1, self.last.1, col)?;
        Some(CellRef::new(col, row))
    }

    /// The rows and columns.
    pub(crate) fn shape(&self) -> (usize, usize) {
        (
            (self.last.0 - self.first.0) as usize + 1,
            (self.last.1 - self.first.1) as usize + 1,
        )
    }

    /// Whether all of its cells are of one table.
    fn is_of_one_table(&self) -> bool {
        table_start(self.first.1) == table_start(self.last.1)
    }

    pub(crate) fn len(&self) -> u64 {
        let (rows, cols) = self.shape();
        rows as u64 * cols as u64
    }

    /// The cell at a place, by rows from 0.
    pub(crate) fn nth(&self, i: usize) -> Option<CellRef> {
        let (rows, cols) = self.shape();
        (i / cols < rows).then(|| {
            CellRef::new(
                self.first.1 + (i % cols) as u32,
                self.first.0 + (i / cols) as u32,
            )
        })
    }

    /// The first column alone.
    pub(crate) fn first_col(self) -> Self {
        Self {
            last: (self.last.0, self.first.1),
            ..self
        }
    }

    /// The first row alone.
    pub(crate) fn first_row(self) -> Self {
        Self {
            last: (self.first.0, self.last.1),
            ..self
        }
    }

    pub(crate) fn cells(self) -> impl Iterator<Item = CellRef> {
        (self.first.0..=self.last.0)
            .flat_map(move |r| (self.first.1..=self.last.1).map(move |c| CellRef::new(c, r)))
    }
}

/// What SUM, AVERAGE, COUNT, COUNTA, MIN and MAX take from the values of
/// a range.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Totals {
    /// How many are numbers, dates or durations.
    pub(crate) numbers: usize,
    /// How many are not empty.
    pub(crate) filled: usize,
    sum: f64,
    /// What the sum lost to rounding: without it, twenty thousand times 0.1
    /// is 1,999.99999999999.
    lost: f64,
    pub(crate) min: f64,
    pub(crate) max: f64,
    /// What they are.
    pub(crate) kind: Kind,
    /// How many are dates.
    dates: usize,
    /// The first error among them.
    pub(crate) error: Option<ErrorKind>,
}

impl Default for Totals {
    fn default() -> Self {
        Self {
            numbers: 0,
            filled: 0,
            sum: 0.0,
            lost: 0.0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
            kind: Kind::None,
            dates: 0,
            error: None,
        }
    }
}

impl Totals {
    /// Takes one more value.
    pub(crate) fn add(&mut self, value: &Value) {
        match value {
            Value::Empty => return,
            Value::Number(n) | Value::Date(n) | Value::Duration(n) => {
                self.numbers += 1;
                self.add_to_sum(*n);
                self.min = self.min.min(*n);
                self.max = self.max.max(*n);
                self.kind = self.kind.with(Kind::of(value).unwrap_or_default());
                self.dates += usize::from(matches!(value, Value::Date(_)));
            }
            Value::Error(e) => self.error = self.error.or(Some(*e)),
            Value::Text(_) | Value::Bool(_) => {}
        }
        self.filled += 1;
    }

    fn add_to_sum(&mut self, n: f64) {
        let sum = self.sum + n;
        self.lost += if self.sum.abs() < n.abs() {
            (n - sum) + self.sum
        } else {
            (self.sum - sum) + n
        };
        self.sum = sum;
    }

    /// The sum of the numbers.
    pub(crate) fn sum(&self) -> f64 {
        // Past the largest number, nothing is known of what was lost.
        if self.sum.is_finite() {
            self.sum + self.lost
        } else {
            self.sum
        }
    }

    /// The sum as a value: numbers count as days when they are added to
    /// one date, and dates do not add to each other.
    pub(crate) fn added(&self) -> Result<Value, ErrorKind> {
        let sum = functions::significant(self.sum());
        match (self.dates, self.kind) {
            (0, Kind::Mixed) | (2.., _) => Err(ErrorKind::Value),
            (0, kind) => Ok(kind.value(sum)),
            _ => Ok(Value::Date(self.sum())),
        }
    }

    /// The two together.
    pub(crate) fn with(mut self, other: Self) -> Self {
        self.add_to_sum(other.sum);
        Self {
            numbers: self.numbers + other.numbers,
            filled: self.filled + other.filled,
            lost: self.lost + other.lost,
            min: self.min.min(other.min),
            max: self.max.max(other.max),
            kind: self.kind.with(other.kind),
            dates: self.dates + other.dates,
            error: self.error.or(other.error),
            ..self
        }
    }
}

/// The longest text a formula makes, in bytes, as the 32,767 characters
/// of a cell in other spreadsheets.
pub const MAX_TEXT: usize = 32_767;

/// What a formula gives: a value, or the values of the cells that it fills
/// from its own on, by rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Computed {
    /// The values, at least one.
    pub values: Vec<Value>,
    /// How many of them are in a row.
    pub cols: usize,
    /// Whether an array was computed on the way, so that an application
    /// that computes one value for each cell needs to know it.
    pub arrays: bool,
}

impl Computed {
    /// One value.
    pub fn one(value: Value) -> Self {
        Self {
            values: vec![value],
            cols: 1,
            arrays: false,
        }
    }

    /// The first value.
    pub fn first(&self) -> &Value {
        self.values.first().unwrap_or(&Value::Empty)
    }

    /// The rows and columns.
    pub fn shape(&self) -> (usize, usize) {
        let cols = self.cols.max(1);
        (self.values.len() / cols, cols)
    }
}

/// Computes a formula.
pub fn evaluate(formula: &Formula, context: &dyn Context) -> Computed {
    let eval = Eval::new(context);
    let out = eval.arg(&formula.expr);
    let finite = |value: Value| match value {
        Value::Number(n) if !n.is_finite() => Value::Error(ErrorKind::Number),
        v => v,
    };
    let (_, cols) = out.shape();
    let values = match out {
        Arg::Scalar(v) => vec![finite(v)],
        out if out.is_one() => vec![finite(eval.copied(out.at(0, 0)))],
        // An empty cell gives 0 in an array. The values of cells are copied
        // here, and those that a function gives were paid for.
        out => {
            let (rows, cols) = out.shape();
            if matches!(out, Arg::Range { .. })
                && let Err(e) = eval.room(rows, cols)
            {
                return Computed::one(Value::Error(e));
            }
            eval.arrays.set(true);
            let filled = out.values().into_iter().map(|v| match v {
                Value::Empty => Value::Number(0.0),
                v => finite(eval.copied(v)),
            });
            filled.collect()
        }
    };
    Computed {
        values,
        cols,
        arrays: eval.arrays.get(),
    }
}

/// An argument of a function: one value, the values of a range by rows,
/// which stay in their cells, or those that another function gives.
#[derive(Clone, Debug)]
pub(crate) enum Arg<'a> {
    Scalar(Value),
    Range { values: Vec<&'a Value>, cols: usize },
    Array { values: Rc<Vec<Value>>, cols: usize },
}

/// What a function gives in place of a value of a list that is shorter
/// than another.
const MISSING: &Value = &Value::Error(ErrorKind::NotAvailable);

impl Arg<'_> {
    /// The values, one for a scalar.
    pub(crate) fn values(&self) -> Vec<&Value> {
        match self {
            Self::Scalar(v) => vec![v],
            Self::Range { values, .. } => values.clone(),
            Self::Array { values, .. } => values.iter().collect(),
        }
    }

    /// Whether it is a range or an array, whose text is no number.
    pub(crate) fn is_range(&self) -> bool {
        !matches!(self, Self::Scalar(_))
    }

    /// Whether it is one value or one cell.
    pub(crate) fn is_one(&self) -> bool {
        self.shape() == (1, 1)
    }

    /// The value for a row and a column of a result: a list of one row
    /// goes for all of them, and so does one of one column.
    pub(crate) fn beside(&self, row: usize, col: usize) -> &Value {
        let (rows, cols) = self.shape();
        let row = if rows == 1 { 0 } else { row };
        let col = if cols == 1 { 0 } else { col };
        if row < rows && col < cols {
            self.at(row, col)
        } else {
            MISSING
        }
    }

    /// The rows and columns.
    pub(crate) fn shape(&self) -> (usize, usize) {
        match self {
            Self::Scalar(_) => (1, 1),
            Self::Range { values, cols } => (values.len() / (*cols).max(1), *cols),
            Self::Array { values, cols } => (values.len() / (*cols).max(1), *cols),
        }
    }

    /// The value at a row and a column, from 0.
    pub(crate) fn at(&self, row: usize, col: usize) -> &Value {
        const OUTSIDE: &Value = &Value::Error(ErrorKind::Reference);
        match self {
            Self::Scalar(v) => v,
            Self::Range { cols, .. } | Self::Array { cols, .. } if col >= *cols => OUTSIDE,
            Self::Range { values, cols } => {
                values.get(row * cols + col).copied().unwrap_or(OUTSIDE)
            }
            Self::Array { values, cols } => values.get(row * cols + col).unwrap_or(OUTSIDE),
        }
    }
}

/// How deep a formula is computed: as deep as one is read.
const MAX_NESTING: usize = crate::parse::MAX_NESTING + 2 * NESTING_COST;

/// The most cells a range has: a larger one is a mistake.
pub(crate) const MAX_RANGE: u64 = 1_000_000;

/// What a call of a function costs beside what it reads.
const CALL_COST: u64 = 5;

/// What a value of an array costs: it takes memory while the formula, or
/// the name that LET gives it, needs it.
const VALUE_COST: u64 = 16;

/// The cells that an argument names: none for one that is a value.
pub(crate) type Cells = Option<Result<Area, ErrorKind>>;

/// A function being computed. One that takes a value and is given a list is
/// computed for each value of it, as Numbers does: `ABS(A1:A3)` gives three
/// values.
#[derive(Default)]
struct Frame<'a> {
    /// The value of the lists that it is computed for now.
    at: (usize, usize),
    /// The rows and columns of the lists found where it takes a value;
    /// none while it was given none.
    shape: Option<(usize, usize)>,
    /// The arguments computed, by where they are in the formula.
    args: HashMap<*const Expr, Arg<'a>>,
}

/// What a name of LET or LAMBDA stands for.
#[derive(Clone, Debug)]
pub(crate) enum Bound<'a> {
    Cells(Area),
    Value(Arg<'a>),
    /// A parameter that LAMBDA.APPLY was given nothing for.
    Omitted,
    Function(Lambda),
}

/// A function that a formula makes with LAMBDA.
#[derive(Clone, Debug)]
pub(crate) struct Lambda {
    /// The names of its parameters, and what it computes.
    parts: Rc<[Expr]>,
    /// The names known where it was made.
    known: usize,
}

/// A name of LET or LAMBDA.
struct Binding<'a> {
    /// In lower case.
    name: String,
    bound: Bound<'a>,
    /// The names known before it, as [`Eval::known`].
    before: usize,
}

pub(crate) struct Eval<'a> {
    pub(crate) context: &'a dyn Context,
    /// The functions being computed, each an argument of the one before.
    frames: RefCell<Vec<Frame<'a>>>,
    /// The names given by the parts of the formula being computed.
    names: RefCell<Vec<Binding<'a>>>,
    /// The last name known here, by its place from 1 in the list, which
    /// leads to those before it; 0 when none is.
    known: Cell<usize>,
    /// Whether what a function of LAMBDA computes is being computed.
    in_lambda: Cell<bool>,
    /// How deep the part being computed is, as the parser counts it: a
    /// function of LAMBDA adds its own depth to that of its call.
    depth: Cell<usize>,
    /// Whether an array was computed.
    arrays: Cell<bool>,
    /// The parts that gave the errors found, each with its error, while a
    /// formula is computed to explain it.
    pub(crate) faults: Option<RefCell<Vec<(ErrorKind, Fault)>>>,
}

impl<'a> Eval<'a> {
    /// One that finds which parts give the errors.
    pub(crate) fn explaining(context: &'a dyn Context) -> Self {
        Self {
            faults: Some(RefCell::default()),
            ..Self::new(context)
        }
    }

    /// How many parts with an error were found.
    fn found(&self) -> usize {
        self.faults
            .as_ref()
            .map_or(0, |faults| faults.borrow().len())
    }

    pub(crate) fn new(context: &'a dyn Context) -> Self {
        Self {
            context,
            frames: RefCell::default(),
            names: RefCell::default(),
            known: Cell::new(0),
            in_lambda: Cell::new(false),
            depth: Cell::new(0),
            arrays: Cell::new(false),
            faults: None,
        }
    }

    /// A value as text, with a date and the decimals of a number as the
    /// document writes them.
    pub(crate) fn text_of(&self, value: &Value) -> Result<String, ErrorKind> {
        match (value, self.context.marks()) {
            (Value::Date(d), _) => Ok(self.context.write_date(*d)),
            (Value::Number(_) | Value::Duration(_), (decimal, _)) if decimal != '.' => {
                Ok(value.to_text()?.replace('.', &decimal.to_string()))
            }
            (v, _) => v.to_text(),
        }
    }

    /// A value as a number, with a text read as the document writes it.
    pub(crate) fn number_of(&self, value: &Value) -> Result<f64, ErrorKind> {
        match value {
            Value::Text(t) if !t.trim().is_empty() => {
                self.context.read_number(t).ok_or(ErrorKind::Value)
            }
            v => v.to_number(),
        }
    }

    /// The value of a cell, whose text is copied: a million cells that
    /// each repeat a long text would fill the memory.
    fn cell(&self, at: CellRef) -> Value {
        self.copied(self.context.cell(at))
    }

    /// A value copied.
    pub(crate) fn copied(&self, value: &Value) -> Value {
        match value {
            Value::Text(t) if !self.context.spend_done(t.len() as u64) => {
                Value::Error(ErrorKind::Value)
            }
            v => v.clone(),
        }
    }

    /// Takes the cost of an array before it is made.
    pub(crate) fn room(&self, rows: usize, cols: usize) -> Result<(), ErrorKind> {
        let values = (rows as u64).saturating_mul(cols as u64);
        if values == 0 {
            return Err(ErrorKind::Value);
        }
        if values > MAX_RANGE || !self.context.spend(values * VALUE_COST) {
            return Err(ErrorKind::Number);
        }
        Ok(())
    }

    /// An array of values by rows, for which there was [`Eval::room`].
    pub(crate) fn array(&self, mut values: Vec<Value>, cols: usize) -> Arg<'a> {
        self.arrays.set(true);
        match values.len() {
            1 => Arg::Scalar(values.pop().unwrap_or_default()),
            _ => Arg::Array {
                values: Rc::new(values),
                cols,
            },
        }
    }

    /// The cells that a range, a cell, a header or a function that gives
    /// a reference names; none for an argument that is a value.
    pub(crate) fn area(&self, expr: &Expr) -> Cells {
        let area = match expr {
            Expr::Range(a, b) => Area::between(*a, *b),
            Expr::Cell(c) => Area::between(*c, *c),
            // What [`Context::bound`] found no cells for.
            Expr::Header(_) => return Some(Err(ErrorKind::Name)),
            Expr::Lines(..) | Expr::Of(..) => return Some(Err(ErrorKind::Reference)),
            Expr::Spilled(c) => {
                let Some((rows, cols)) = self.context.filled(*c) else {
                    return Some(Err(ErrorKind::Reference));
                };
                let to = |from: u32, by: u32| from.saturating_add(by.saturating_sub(1));
                Area::between(*c, CellRef::new(to(c.col, cols), to(c.row, rows)))
            }
            Expr::Between(a, b) => match (self.area(a)?, self.area(b)?) {
                (Ok(a), Ok(b)) => a.with(b),
                (Err(e), _) | (_, Err(e)) => return Some(Err(e)),
            },
            Expr::Name(name) => match self.bound(name) {
                Some(Bound::Cells(area)) => area,
                _ => return None,
            },
            Expr::Call(name, args) => {
                let cells = functions::function(name)?.cells?;
                match self.cells_of(cells, args)? {
                    Ok(area) => area,
                    Err(e) => return Some(Err(e)),
                }
            }
            _ => return None,
        };
        // A range larger than any table is a mistake; keep it bounded.
        Some(if area.len() > MAX_RANGE || !area.is_of_one_table() {
            Err(ErrorKind::Reference)
        } else {
            Ok(area)
        })
    }

    /// The cells that a function names; none when it takes a list for a
    /// value, and gives one value for each.
    fn cells_of(&self, cells: fn(&Eval<'_>, &[Expr]) -> Cells, args: &[Expr]) -> Cells {
        if !self.context.spend(CALL_COST) {
            return Some(Err(ErrorKind::Value));
        }
        let found = self.deeper(NESTING_COST, || {
            self.frames.borrow_mut().push(Frame::default());
            let found = cells(self, args);
            let frame = self.frames.borrow_mut().pop();
            found.filter(|_| frame.is_some_and(|f| f.shape.is_none()))
        });
        found.unwrap_or(Some(Err(ErrorKind::Value)))
    }

    /// Computes a part that is deeper by `cost`; none past the depth that
    /// the stack is sure to hold.
    fn deeper<T>(&self, cost: usize, part: impl FnOnce() -> T) -> Option<T> {
        let depth = self.depth.get();
        if depth + cost > MAX_NESTING {
            return None;
        }
        self.depth.set(depth + cost);
        let out = part();
        self.depth.set(depth);
        Some(out)
    }

    pub(crate) fn range(&self, area: Area) -> Result<Arg<'a>, ErrorKind> {
        if !self.context.spend(area.len()) {
            return Err(ErrorKind::Value);
        }
        Ok(Arg::Range {
            values: area.cells().map(|c| self.context.cell(c)).collect(),
            cols: area.shape().1,
        })
    }

    /// The totals of the cells that a range, a cell or a header names;
    /// none for an argument that is a value.
    pub(crate) fn totals(&self, expr: &Expr) -> Option<Result<Totals, ErrorKind>> {
        Some(self.area(expr)?.and_then(|area| self.area_totals(area)))
    }

    fn area_totals(&self, area: Area) -> Result<Totals, ErrorKind> {
        let key = (area.first.1, area.last.1, area.first.0);
        let memo = self.context.memo().map(|m| &m.totals);
        let read = memo.and_then(|m| m.borrow().get(&key).copied());
        // What is read already, when it is a part of this range.
        let (from, mut totals) = match read {
            Some((last, totals)) if last <= area.last.0 => (last + 1, totals),
            _ => (area.first.0, Totals::default()),
        };
        let mut row = from;
        while row <= area.last.0 {
            // To the end of the block that the row is in.
            let last = (row / BLOCK * BLOCK + (BLOCK - 1)).min(area.last.0);
            let part = Area {
                first: (row, area.first.1),
                last: (last, area.last.1),
            };
            let block = (area.first.1, area.last.1, row);
            let blocks = self.context.memo().map(|m| &m.blocks);
            let blocks = blocks.filter(|_| last - row == BLOCK - 1);
            let known = blocks.and_then(|b| b.borrow().get(&block).copied());
            if !self.context.spend(known.map_or(part.len(), |_| 1)) {
                return Err(ErrorKind::Value);
            }
            let read = known.unwrap_or_else(|| {
                let mut read = Totals::default();
                part.cells().for_each(|c| read.add(self.context.cell(c)));
                read
            });
            if let Some(blocks) = blocks {
                blocks.borrow_mut().insert(block, read);
            }
            totals = totals.with(read);
            row = last + 1;
        }
        if let Some(memo) = memo {
            memo.borrow_mut().insert(key, (area.last.0, totals));
        }
        Ok(totals)
    }

    /// Where each value of a range is, when other formulas looked values up
    /// in it before: the first one goes through it.
    pub(crate) fn index(&self, area: Area) -> Result<Option<Rc<Index>>, ErrorKind> {
        let Some(memo) = self.context.memo() else {
            return Ok(None);
        };
        let known = memo.indexes.borrow().get(&area).cloned();
        match known {
            Some(Some(index)) => return Ok(Some(index)),
            Some(None) if memo.indexed.get() + area.len() <= MAX_INDEXED => {}
            Some(None) => return Ok(None),
            None => {
                memo.indexes.borrow_mut().insert(area, None);
                return Ok(None);
            }
        }
        // To keep a value costs some four times what it costs to read it.
        if !self.context.spend(area.len() * 4) {
            return Err(ErrorKind::Value);
        }
        let mut index = Index::new();
        for (i, cell) in area.cells().enumerate() {
            let value = self.context.cell(cell);
            if let Value::Text(t) = value
                && !self.context.spend_done(t.len() as u64)
            {
                return Err(ErrorKind::Value);
            }
            if let Some(key) = Key::of(value) {
                index.entry(key).or_default().push(i);
            }
        }
        let index = Rc::new(index);
        memo.indexed.set(memo.indexed.get() + area.len());
        memo.indexes.borrow_mut().insert(area, Some(index.clone()));
        Ok(Some(index))
    }

    /// An argument, keeping ranges and arrays whole.
    pub(crate) fn arg(&self, expr: &Expr) -> Arg<'a> {
        let before = self.found();
        let out = self.computed(expr);
        self.blame(expr, &out, before);
        out
    }

    fn computed(&self, expr: &Expr) -> Arg<'a> {
        let error = |e: ErrorKind| Arg::Scalar(Value::Error(e));
        match expr {
            Expr::Unary(op, a) => self
                .deeper(OPERATOR_COST, || self.unary(*op, a))
                .unwrap_or(error(ErrorKind::Value)),
            Expr::Binary(..) => self
                .deeper(OPERATOR_COST, || self.operations(expr))
                .unwrap_or(error(ErrorKind::Value)),
            Expr::Name(name) => match self.bound(name) {
                Some(Bound::Cells(area)) => self.range(area).unwrap_or_else(error),
                Some(Bound::Value(value)) => value,
                Some(Bound::Omitted) => Arg::Scalar(Value::Empty),
                Some(Bound::Function(_)) => error(ErrorKind::Value),
                None => error(ErrorKind::Name),
            },
            Expr::Array(values, cols) => match self.room(values.len(), 1) {
                Ok(()) => self.array(values.iter().map(|v| self.copied(v)).collect(), *cols),
                Err(e) => error(e),
            },
            Expr::Call(name, args) => match functions::function(name) {
                None => error(ErrorKind::Name),
                Some(f) => match f.cells.and_then(|cells| self.cells_of(cells, args)) {
                    Some(area) => area.and_then(|area| self.range(area)).unwrap_or_else(error),
                    None => self
                        .deeper(NESTING_COST, || self.call(f, args))
                        .unwrap_or(error(ErrorKind::Value)),
                },
            },
            Expr::Range(..)
            | Expr::Header(_)
            | Expr::Lines(..)
            | Expr::Of(..)
            | Expr::Spilled(_)
            | Expr::Between(..)
            | Expr::Cell(_) => match self.area(expr) {
                Some(area) => area.and_then(|area| self.range(area)).unwrap_or_else(error),
                None => error(ErrorKind::Value),
            },
            // Several references are an argument only of the functions
            // that say so.
            Expr::List(_) => error(ErrorKind::Value),
            Expr::Omitted | Expr::Number(_) | Expr::Text(_) | Expr::Bool(_) | Expr::Error(_) => {
                Arg::Scalar(self.scalar(expr))
            }
        }
    }

    /// One value. A function that asks for the value of a list is computed
    /// again for each of its values.
    pub(crate) fn scalar(&self, expr: &Expr) -> Value {
        match expr {
            Expr::Number(n) => return Value::Number(*n),
            Expr::Text(t) => return Value::Text(t.clone()),
            Expr::Bool(b) => return Value::Bool(*b),
            Expr::Error(e) => return Value::Error(*e),
            Expr::Omitted => return Value::Empty,
            Expr::Cell(c) => return self.cell(*c),
            _ => {}
        }
        if !self.context.spend(1) {
            return Value::Error(ErrorKind::Value);
        }
        let known = self.frames.borrow().last().and_then(|frame| {
            let arg = frame.args.get(&std::ptr::from_ref(expr))?;
            Some(self.copied(arg.beside(frame.at.0, frame.at.1)))
        });
        if let Some(value) = known {
            return value;
        }
        let arg = self.arg(expr);
        let one = arg.is_one();
        let mut frames = self.frames.borrow_mut();
        let Some(frame) = frames.last_mut() else {
            return if one {
                self.copied(arg.at(0, 0))
            } else {
                Value::Error(ErrorKind::Value)
            };
        };
        if !one {
            let (rows, cols) = arg.shape();
            let (r, c) = frame.shape.unwrap_or((1, 1));
            frame.shape = Some((rows.max(r), cols.max(c)));
        }
        let value = self.copied(arg.beside(frame.at.0, frame.at.1));
        if frame.shape.is_some() {
            frame.args.insert(std::ptr::from_ref(expr), arg);
        }
        value
    }

    /// Computes a function, once or for each value of the lists that it is
    /// given in place of values.
    fn call(&self, f: &functions::FunctionInfo, args: &[Expr]) -> Arg<'a> {
        if !self.context.spend(CALL_COST) {
            return Arg::Scalar(Value::Error(ErrorKind::Value));
        }
        self.frames.borrow_mut().push(Frame::default());
        let mut out = self.run(f, args);
        let shape = || self.frames.borrow().last().and_then(|frame| frame.shape);
        let mut done = None;
        // An argument asked for only by one of the values may be a longer
        // list than the others.
        while let Some((rows, cols)) = shape().filter(|s| Some(*s) != done) {
            if let Err(e) = self.room(rows, cols) {
                out = Arg::Scalar(Value::Error(e));
                break;
            }
            let mut values = Vec::with_capacity(rows * cols);
            for i in 0..rows * cols {
                if let Some(frame) = self.frames.borrow_mut().last_mut() {
                    frame.at = (i / cols, i % cols);
                }
                values.push(match self.run(f, args) {
                    Arg::Scalar(v) => v,
                    many => self.copied(many.at(0, 0)),
                });
            }
            out = self.array(values, cols);
            done = Some((rows, cols));
        }
        self.frames.borrow_mut().pop();
        out
    }

    fn run(&self, f: &functions::FunctionInfo, args: &[Expr]) -> Arg<'a> {
        if !self.context.spend(CALL_COST) {
            return Arg::Scalar(Value::Error(ErrorKind::Value));
        }
        match f.run {
            functions::Run::Value(run) => Arg::Scalar(match run(self, args) {
                Value::Text(t) if !self.context.spend_done(t.len() as u64) => {
                    Value::Error(ErrorKind::Value)
                }
                v => v,
            }),
            functions::Run::Array(run) => run(self, args),
        }
    }

    /// What an operator is put to: a cell is one value.
    fn operand(&self, expr: &Expr) -> Arg<'a> {
        match expr {
            Expr::Cell(c) => Arg::Scalar(self.cell(*c)),
            _ => self.arg(expr),
        }
    }

    /// An operator put to each pair of values of two lists.
    pub(crate) fn each(
        &self,
        a: &Arg<'a>,
        b: &Arg<'a>,
        f: impl Fn(&Value, &Value) -> Value,
    ) -> Arg<'a> {
        if a.is_one() && b.is_one() {
            return Arg::Scalar(f(a.at(0, 0), b.at(0, 0)));
        }
        let (x, y) = (a.shape(), b.shape());
        let (rows, cols) = (x.0.max(y.0), x.1.max(y.1));
        if let Err(e) = self.room(rows, cols) {
            return Arg::Scalar(Value::Error(e));
        }
        let places = (0..rows * cols).map(|i| (i / cols, i % cols));
        let values = places.map(|(r, c)| f(a.beside(r, c), b.beside(r, c)));
        self.array(values.collect(), cols)
    }

    fn unary(&self, op: UnaryOp, a: &Expr) -> Arg<'a> {
        if op == UnaryOp::Single {
            return Arg::Scalar(self.single(a));
        }
        let of = |v: &Value| {
            let n = match self.number_of(v) {
                Ok(n) => n,
                Err(e) => return Value::Error(e),
            };
            match (op, v) {
                (UnaryOp::Negate, Value::Duration(_)) => Value::Duration(-n),
                (UnaryOp::Negate, _) => Value::Number(-n),
                (UnaryOp::Percent, _) => Value::Number(n / 100.0),
                _ => self.copied(v),
            }
        };
        self.each(&self.operand(a), &Arg::Scalar(Value::Empty), |v, _| of(v))
    }

    /// The value of `@x`: that of the cell of a range in the row or in the
    /// column of the formula, or the first one of an array.
    fn single(&self, x: &Expr) -> Value {
        match self.area(x) {
            None => self.copied(self.arg(x).at(0, 0)),
            Some(Err(e)) => Value::Error(e),
            Some(Ok(area)) => {
                let cell = self.context.here().and_then(|here| area.beside(here));
                cell.map_or(Value::Error(ErrorKind::Value), |c| self.cell(c))
            }
        }
    }

    /// A chain of operators, as `A1+A2+A3`, from its first one on: each is
    /// put to what those before it give, and not from inside them.
    fn operations(&self, expr: &Expr) -> Arg<'a> {
        let mut chain = Vec::new();
        let mut first = expr;
        while let Expr::Binary(op, a, b) = first {
            chain.push((first, *op, a, b));
            first = a;
        }
        let before = self.found();
        let mut out = None;
        while let Some((part, op, a, b)) = chain.pop() {
            let value = self.operation(op, a, out, b);
            self.blame(part, &value, before);
            out = Some(value);
        }
        out.unwrap_or(Arg::Scalar(Value::Empty))
    }

    /// An operator put to two parts, the first one computed before when it
    /// is a chain of operators.
    fn operation(&self, op: BinaryOp, a: &Expr, before: Option<Arg<'a>>, b: &Expr) -> Arg<'a> {
        if matches!(op, BinaryOp::Equal | BinaryOp::NotEqual) {
            // What a regular expression of REGEX, on one side, finds in the
            // values on the other.
            let found = match functions::expression(self, b) {
                Some(expression) => Some((expression, Some(a))),
                None if before.is_none() => functions::expression(self, a).map(|x| (x, None)),
                None => None,
            };
            if let Some((expression, first)) = found {
                let values = match first {
                    Some(a) => before.unwrap_or_else(|| self.operand(a)),
                    None => self.operand(b),
                };
                return match expression {
                    Err(e) => Arg::Scalar(Value::Error(e)),
                    Ok(expression) => self.each(&values, &Arg::Scalar(Value::Empty), |v, _| {
                        let is = self.text_of(v).and_then(|t| expression.is_in(self, &t));
                        let met = |is| Value::Bool(is == (op == BinaryOp::Equal));
                        is.map_or_else(Value::Error, met)
                    }),
                };
            }
        }
        let (a, b) = (before.unwrap_or_else(|| self.operand(a)), self.operand(b));
        self.each(&a, &b, |a, b| self.binary(op, a, b))
    }

    /// What a name stands for here.
    pub(crate) fn bound(&self, name: &str) -> Option<Bound<'a>> {
        let name = name.to_lowercase();
        let names = self.names.borrow();
        let mut known = self.known.get();
        let mut steps = 0;
        while let Some(binding) = known.checked_sub(1).and_then(|i| names.get(i)) {
            steps += 1;
            if binding.name == name {
                let len = match &binding.bound {
                    Bound::Value(Arg::Scalar(Value::Text(t))) => t.len() as u64,
                    _ => 0,
                };
                if !self.context.spend_done(1 + steps / 16 + len) {
                    return Some(Bound::Value(Arg::Scalar(Value::Error(ErrorKind::Value))));
                }
                return Some(binding.bound.clone());
            }
            known = binding.before;
        }
        None
    }

    /// Gives a name to a value, up to the end of the [`Eval::within`]
    /// around it.
    pub(crate) fn bind(&self, name: &Expr, bound: Bound<'a>) -> Result<(), ErrorKind> {
        let Expr::Name(name) = name else {
            return Err(ErrorKind::Name);
        };
        let mut names = self.names.borrow_mut();
        names.push(Binding {
            name: name.to_lowercase(),
            bound,
            before: self.known.get(),
        });
        self.known.set(names.len());
        Ok(())
    }

    /// Computes a part whose names are of no use after it.
    pub(crate) fn within<T>(&self, part: impl FnOnce() -> T) -> T {
        let known = self.known.get();
        let len = self.names.borrow().len();
        let out = part();
        self.names.borrow_mut().truncate(len);
        self.known.set(known);
        out
    }

    /// What a name that LET gives stands for: the cells of a reference, a
    /// function of LAMBDA or a value.
    pub(crate) fn meaning(&self, expr: &Expr) -> Result<Bound<'a>, ErrorKind> {
        if let Some(lambda) = self.lambda(expr) {
            return Ok(Bound::Function(lambda?));
        }
        Ok(match self.area(expr) {
            Some(area) => Bound::Cells(area?),
            None => Bound::Value(self.arg(expr)),
        })
    }

    /// The function that an argument is; none for any other argument.
    pub(crate) fn lambda(&self, expr: &Expr) -> Option<Result<Lambda, ErrorKind>> {
        match expr {
            // As in Numbers, one is not made inside another.
            Expr::Call(name, parts) if name == "LAMBDA" => {
                let refused = self.in_lambda.get() || parts.is_empty();
                Some(if refused {
                    Err(ErrorKind::Value)
                } else {
                    Ok(Lambda {
                        parts: parts.as_slice().into(),
                        known: self.known.get(),
                    })
                })
            }
            Expr::Name(name) => match self.bound(name) {
                Some(Bound::Function(lambda)) => Some(Ok(lambda)),
                _ => None,
            },
            _ => None,
        }
    }

    /// Computes a function of LAMBDA with values for its parameters; one
    /// that is left out is [`Bound::Omitted`].
    pub(crate) fn apply(&self, lambda: &Lambda, values: Vec<Bound<'a>>) -> Arg<'a> {
        let error = |e: ErrorKind| Arg::Scalar(Value::Error(e));
        let Some((body, names)) = lambda.parts.split_last() else {
            return error(ErrorKind::Value);
        };
        if values.len() > names.len() || !self.context.spend(CALL_COST * 6) {
            return error(ErrorKind::Value);
        }
        let known = self.known.get();
        let len = self.names.borrow().len();
        self.known.set(lambda.known);
        let mut values = values.into_iter();
        let bound: Result<(), ErrorKind> = names
            .iter()
            .try_for_each(|name| self.bind(name, values.next().unwrap_or(Bound::Omitted)));
        let in_lambda = self.in_lambda.replace(true);
        let out = match bound {
            Ok(()) => self.deeper(NESTING_COST, || self.arg(body)),
            Err(e) => Some(error(e)),
        };
        self.in_lambda.set(in_lambda);
        self.names.borrow_mut().truncate(len);
        self.known.set(known);
        out.unwrap_or(error(ErrorKind::Value))
    }

    fn binary(&self, op: BinaryOp, a: &Value, b: &Value) -> Value {
        if let Value::Error(e) = a {
            return Value::Error(*e);
        }
        if let Value::Error(e) = b {
            return Value::Error(*e);
        }
        match op {
            BinaryOp::Concat => match (self.text_of(a), self.text_of(b)) {
                (Ok(x), Ok(y)) => {
                    let len = x.len() + y.len();
                    if len > MAX_TEXT || !self.context.spend(len as u64) {
                        return Value::Error(ErrorKind::Value);
                    }
                    Value::Text(x + &y)
                }
                (Err(e), _) | (_, Err(e)) => Value::Error(e),
            },
            BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessOrEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterOrEqual => {
                let ord = compare(a, b);
                Value::Bool(match op {
                    BinaryOp::Equal => ord == Ordering::Equal,
                    BinaryOp::NotEqual => ord != Ordering::Equal,
                    BinaryOp::Less => ord == Ordering::Less,
                    BinaryOp::LessOrEqual => ord != Ordering::Greater,
                    BinaryOp::Greater => ord == Ordering::Greater,
                    _ => ord != Ordering::Less,
                })
            }
            _ => {
                let (x, y) = match (self.number_of(a), self.number_of(b)) {
                    (Ok(x), Ok(y)) => (x, y),
                    (Err(e), _) | (_, Err(e)) => return Value::Error(e),
                };
                let n = match op {
                    BinaryOp::Add => x + y,
                    BinaryOp::Subtract => x - y,
                    BinaryOp::Multiply => x * y,
                    BinaryOp::Divide => {
                        if y == 0.0 {
                            return Value::Error(ErrorKind::DivisionByZero);
                        }
                        x / y
                    }
                    _ => {
                        let p = x.powf(y);
                        if !p.is_finite() {
                            return Value::Error(ErrorKind::Number);
                        }
                        p
                    }
                };
                // A date plus or minus a number of days is a date, and the
                // difference of two dates is a duration.
                match (op, a, b) {
                    (BinaryOp::Add | BinaryOp::Subtract, Value::Date(_), Value::Date(_)) => {
                        if op == BinaryOp::Subtract {
                            Value::Duration(n)
                        } else {
                            Value::Number(n)
                        }
                    }
                    (BinaryOp::Add | BinaryOp::Subtract, Value::Date(_), _)
                    | (BinaryOp::Add, _, Value::Date(_)) => Value::Date(n),
                    (
                        BinaryOp::Add | BinaryOp::Subtract,
                        Value::Duration(_),
                        Value::Duration(_),
                    ) => Value::Duration(n),
                    // A length of time some times over is one too, and of
                    // two the parts have no unit (D-206).
                    (
                        BinaryOp::Multiply | BinaryOp::Divide,
                        Value::Duration(_),
                        Value::Duration(_),
                    ) => Value::Number(n),
                    (BinaryOp::Multiply | BinaryOp::Divide, Value::Duration(_), _)
                    | (BinaryOp::Multiply, _, Value::Duration(_)) => Value::Duration(n),
                    (BinaryOp::Add | BinaryOp::Subtract, Value::Duration(_), Value::Number(_))
                    | (BinaryOp::Add | BinaryOp::Subtract, Value::Number(_), Value::Duration(_)) => {
                        self.context.units_lost();
                        Value::Number(n)
                    }
                    _ => Value::Number(n),
                }
            }
        }
    }
}

/// What a text is ordered by, whatever the case of its letters: the letters
/// alone first, so that "Água" comes with the words of A, and then with their
/// accents.
// shortcut: one order for every language, when Swedish or Spanish users ask for
// the letters that their alphabet puts at other places.
pub fn text_key(text: &str) -> (String, String) {
    let text = text.to_lowercase();
    if text.is_ascii() {
        return (text, String::new());
    }
    let split = icu_normalizer::DecomposingNormalizerBorrowed::new_nfd();
    let text = split.normalize(&text).into_owned();
    let accent = |c: &char| ('\u{300}'..'\u{370}').contains(c);
    let letters: String = text.chars().filter(|c| !accent(c)).collect();
    let with = if letters == text { String::new() } else { text };
    (letters, with)
}

/// The order of two values: numbers before text, text before true and
/// false, and empty as 0 or as empty text.
pub(crate) fn compare(a: &Value, b: &Value) -> Ordering {
    fn rank(v: &Value) -> u8 {
        match v {
            Value::Number(_) | Value::Date(_) | Value::Duration(_) | Value::Empty => 0,
            Value::Text(_) => 1,
            Value::Bool(_) => 2,
            Value::Error(_) => 3,
        }
    }
    match (a, b) {
        (Value::Empty, Value::Text(t)) => "".cmp(t.to_lowercase().as_str()),
        (Value::Text(t), Value::Empty) => t.to_lowercase().as_str().cmp(""),
        (Value::Text(x), Value::Text(y)) => text_key(x).cmp(&text_key(y)),
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        _ if rank(a) == 0 && rank(b) == 0 => {
            let x = a.to_number().unwrap_or(0.0);
            let y = b.to_number().unwrap_or(0.0);
            x.partial_cmp(&y).unwrap_or(Ordering::Equal)
        }
        _ => rank(a).cmp(&rank(b)),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::HashMap;

    /// A table with no cells, and a limit of work.
    pub(crate) struct Limited(pub(crate) Cell<u64>);

    impl Context for Limited {
        fn cell(&self, _: CellRef) -> &Value {
            &Value::Empty
        }
        fn random(&self) -> f64 {
            0.5
        }
        fn spend(&self, work: u64) -> bool {
            let left = self.0.get().checked_sub(work);
            self.0.set(left.unwrap_or(self.0.get()));
            left.is_some()
        }
        fn spend_done(&self, work: u64) -> bool {
            let fits = self.spend(work);
            if !fits {
                self.0.set(0);
            }
            fits
        }
    }

    /// A table for the tests: cells by name, with values or formulas.
    #[derive(Default)]
    pub(crate) struct Sheet {
        pub(crate) cells: HashMap<CellRef, Value>,
        pub(crate) headers: HashMap<String, (CellRef, CellRef)>,
    }

    impl Sheet {
        pub(crate) fn set(&mut self, name: &str, v: Value) {
            self.cells.insert(CellRef::parse(name).unwrap(), v);
        }
    }

    impl Context for Sheet {
        fn cell(&self, at: CellRef) -> &Value {
            self.cells
                .get(&CellRef::new(at.col, at.row))
                .unwrap_or(&Value::Empty)
        }
        fn random(&self) -> f64 {
            0.5
        }
        fn bound(&self, formula: &Formula) -> Formula {
            formula.map_references(&mut |_, part| match part {
                Expr::Header(name) => self.headers.get(name).map(|(a, b)| Expr::Range(*a, *b)),
                _ => None,
            })
        }
        fn now(&self) -> f64 {
            45_000.5
        }
    }

    pub(crate) fn run(sheet: &Sheet, text: &str) -> Value {
        evaluate(&sheet.bound(&Formula::parse(text).unwrap()), sheet)
            .first()
            .clone()
    }

    #[test]
    fn tab_32_arithmetic_and_comparisons() {
        let mut s = Sheet::default();
        s.set("A1", Value::Number(2.0));
        s.set("A2", Value::Text("3".into()));
        assert_eq!(run(&s, "=A1*A2+1"), Value::Number(7.0));
        assert_eq!(run(&s, "=A1/0"), Value::Error(ErrorKind::DivisionByZero));
        assert_eq!(run(&s, "=2^10"), Value::Number(1024.0));
        assert_eq!(run(&s, "=50%*A1"), Value::Number(1.0));
        assert_eq!(run(&s, "=A1&\"x\""), Value::Text("2x".into()));
        assert_eq!(run(&s, "=A1<A2"), Value::Bool(true));
        assert_eq!(run(&s, "=\"abc\"=\"ABC\""), Value::Bool(true));
        assert_eq!(run(&s, "=A9+1"), Value::Number(1.0));
        assert_eq!(run(&s, "=NOPE(1)"), Value::Error(ErrorKind::Name));
    }

    #[test]
    fn tab_12_headers_name_ranges() {
        let mut s = Sheet::default();
        s.set("B2", Value::Number(10.0));
        s.set("B3", Value::Number(5.0));
        s.headers
            .insert("2006".into(), (CellRef::new(1, 1), CellRef::new(1, 2)));
        assert_eq!(run(&s, "=SUM('2006')"), Value::Number(15.0));
        assert_eq!(run(&s, "=SUM(Nada)"), Value::Error(ErrorKind::Name));
    }
}
