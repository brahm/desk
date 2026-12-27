// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Evaluating formulas.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use crate::functions;
use crate::parse::{BinaryOp, CellRef, Expr, Formula, UnaryOp};
use crate::value::{ErrorKind, Kind, Value};

/// What a formula reads: the values of the cells of its table.
pub trait Context {
    /// The value of a cell; [`Value::Empty`] outside the table. A formula
    /// cell gives its result, and a cell whose formula depends on itself
    /// gives [`ErrorKind::Circular`].
    fn cell(&self, at: CellRef) -> &Value;

    /// The cells that a header names: the body cells of the column under
    /// a header of a header row, or of the row beside a header of a
    /// header column; none when no header has that text (TAB-12).
    fn header(&self, name: &str) -> Option<(CellRef, CellRef)>;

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

    /// The rows that are neither headers nor footers.
    fn body_rows(&self) -> Range<u32> {
        0..u32::MAX
    }

    /// The columns that are no headers.
    fn body_cols(&self) -> Range<u32> {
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

    /// The rows and columns.
    pub(crate) fn shape(&self) -> (usize, usize) {
        (
            (self.last.0 - self.first.0) as usize + 1,
            (self.last.1 - self.first.1) as usize + 1,
        )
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

/// Computes a formula.
pub fn evaluate(formula: &Formula, context: &dyn Context) -> Value {
    let eval = Eval { context };
    match eval.scalar(&formula.expr) {
        Value::Number(n) if !n.is_finite() => Value::Error(ErrorKind::Number),
        v => v,
    }
}

/// An argument of a function: one value, or the values of a range by
/// rows, which stay in their cells.
#[derive(Clone, Debug)]
pub(crate) enum Arg<'a> {
    Scalar(Value),
    Range { values: Vec<&'a Value>, cols: usize },
}

impl Arg<'_> {
    /// The values, one for a scalar.
    pub(crate) fn values(&self) -> Vec<&Value> {
        match self {
            Self::Scalar(v) => vec![v],
            Self::Range { values, .. } => values.clone(),
        }
    }

    pub(crate) fn is_range(&self) -> bool {
        matches!(self, Self::Range { .. })
    }

    /// The rows and columns.
    pub(crate) fn shape(&self) -> (usize, usize) {
        match self {
            Self::Scalar(_) => (1, 1),
            Self::Range { values, cols } => (values.len() / (*cols).max(1), *cols),
        }
    }

    /// The value at a row and a column, from 0.
    pub(crate) fn at(&self, row: usize, col: usize) -> &Value {
        const OUTSIDE: &Value = &Value::Error(ErrorKind::Reference);
        match self {
            Self::Scalar(v) => v,
            Self::Range { cols, .. } if col >= *cols => OUTSIDE,
            Self::Range { values, cols } => {
                values.get(row * cols + col).copied().unwrap_or(OUTSIDE)
            }
        }
    }
}

/// The most cells a range has: a larger one is a mistake.
const MAX_RANGE: u64 = 1_000_000;

pub(crate) struct Eval<'a> {
    pub(crate) context: &'a dyn Context,
}

impl<'a> Eval<'a> {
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
        match self.context.cell(at) {
            Value::Text(t) if !self.context.spend_done(t.len() as u64) => {
                Value::Error(ErrorKind::Value)
            }
            v => v.clone(),
        }
    }

    /// The cells that a range, a cell or a header names; none for an
    /// argument that is a value.
    pub(crate) fn area(&self, expr: &Expr) -> Option<Result<Area, ErrorKind>> {
        let area = match expr {
            Expr::Range(a, b) => Area::between(*a, *b),
            Expr::Cell(c) => Area::between(*c, *c),
            Expr::Header(name) => match self.context.header(name) {
                Some((a, b)) => Area::between(a, b),
                None => return Some(Err(ErrorKind::Name)),
            },
            _ => return None,
        };
        // A range larger than any table is a mistake; keep it bounded.
        Some(if area.len() > MAX_RANGE {
            Err(ErrorKind::Reference)
        } else {
            Ok(area)
        })
    }

    fn range(&self, area: Area) -> Result<Arg<'a>, ErrorKind> {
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

    /// An argument, keeping ranges whole.
    pub(crate) fn arg(&self, expr: &Expr) -> Arg<'a> {
        match self.area(expr) {
            None => Arg::Scalar(self.scalar(expr)),
            Some(area) => area
                .and_then(|area| self.range(area))
                .unwrap_or_else(|e| Arg::Scalar(Value::Error(e))),
        }
    }

    /// One value: a range of one cell gives that cell.
    pub(crate) fn scalar(&self, expr: &Expr) -> Value {
        match expr {
            Expr::Number(n) => Value::Number(*n),
            Expr::Text(t) => Value::Text(t.clone()),
            Expr::Bool(b) => Value::Bool(*b),
            Expr::Error(e) => Value::Error(*e),
            Expr::Omitted => Value::Empty,
            Expr::Cell(c) => self.cell(*c),
            Expr::Range(..) | Expr::Header(_) => match self.arg(expr) {
                Arg::Scalar(v) => v,
                Arg::Range { values, .. } => match values.as_slice() {
                    [one] => (*one).clone(),
                    _ => Value::Error(ErrorKind::Value),
                },
            },
            Expr::Unary(op, a) => {
                let v = self.scalar(a);
                let n = match self.number_of(&v) {
                    Ok(n) => n,
                    Err(e) => return Value::Error(e),
                };
                match op {
                    UnaryOp::Negate => match v {
                        Value::Duration(_) => Value::Duration(-n),
                        _ => Value::Number(-n),
                    },
                    UnaryOp::Plus => v,
                    UnaryOp::Percent => Value::Number(n / 100.0),
                }
            }
            Expr::Binary(op @ (BinaryOp::Equal | BinaryOp::NotEqual), a, b)
                if let Some(is) = functions::compared_by_expression(self, a, b) =>
            {
                match is {
                    Ok(is) => Value::Bool(is == (*op == BinaryOp::Equal)),
                    Err(e) => Value::Error(e),
                }
            }
            Expr::Binary(op, a, b) => self.binary(*op, &self.scalar(a), &self.scalar(b)),
            Expr::Call(name, args) => match functions::function(name) {
                Some(f) => match (f.run)(self, args) {
                    Value::Text(t) if !self.context.spend_done(t.len() as u64) => {
                        Value::Error(ErrorKind::Value)
                    }
                    v => v,
                },
                None => Value::Error(ErrorKind::Name),
            },
        }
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
                    _ => Value::Number(n),
                }
            }
        }
    }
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
        (Value::Text(x), Value::Text(y)) => x.to_lowercase().cmp(&y.to_lowercase()),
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
        fn header(&self, _: &str) -> Option<(CellRef, CellRef)> {
            None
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
        fn header(&self, name: &str) -> Option<(CellRef, CellRef)> {
            self.headers.get(name).copied()
        }
        fn now(&self) -> f64 {
            45_000.5
        }
    }

    pub(crate) fn run(sheet: &Sheet, text: &str) -> Value {
        evaluate(&Formula::parse(text).unwrap(), sheet)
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
