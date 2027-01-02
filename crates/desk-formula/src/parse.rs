// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Reading and writing formulas.

use std::fmt;

use crate::value::{ErrorKind, Value, formula_number};

/// A cell that a formula names, by its column and row from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CellRef {
    /// The column, from 0 for A.
    pub col: u32,
    /// The row, from 0 for row 1.
    pub row: u32,
    /// Whether the column stays when the formula is copied: `$A1`.
    pub col_abs: bool,
    /// Whether the row stays when the formula is copied: `A$1`.
    pub row_abs: bool,
}

impl CellRef {
    /// A relative reference to a cell.
    pub const fn new(col: u32, row: u32) -> Self {
        Self {
            col,
            row,
            col_abs: false,
            row_abs: false,
        }
    }

    /// The reference from its name, such as `B12` or `$C$3`.
    pub fn parse(name: &str) -> Option<Self> {
        let bytes = name.as_bytes();
        let mut i = 0;
        let col_abs = bytes.first() == Some(&b'$');
        if col_abs {
            i += 1;
        }
        let letters_start = i;
        while bytes.get(i).is_some_and(u8::is_ascii_alphabetic) {
            i += 1;
        }
        let letters = &name[letters_start..i];
        if letters.is_empty() || letters.len() > 3 {
            return None;
        }
        let row_abs = bytes.get(i) == Some(&b'$');
        if row_abs {
            i += 1;
        }
        let digits = &name[i..];
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let row: u32 = digits.parse().ok()?;
        if row == 0 {
            return None;
        }
        let mut col: u32 = 0;
        for b in letters.bytes() {
            col = col * 26 + u32::from(b.to_ascii_uppercase() - b'A') + 1;
        }
        Some(Self {
            col: col - 1,
            row: row - 1,
            col_abs,
            row_abs,
        })
    }

    /// The letters of a column, from 0 for A.
    pub fn column_name(col: u32) -> String {
        let mut n = col + 1;
        let mut letters = Vec::new();
        while n > 0 {
            let rem = (n - 1) % 26;
            letters.push(b'A' + rem as u8);
            n = (n - 1) / 26;
        }
        letters.reverse();
        String::from_utf8(letters).unwrap_or_default()
    }

    /// The reference moved by columns and rows, as when the formula is
    /// copied; the parts with `$` stay. None when it would leave the
    /// table on the top or the left.
    pub fn moved(self, cols: i64, rows: i64) -> Option<Self> {
        let col = if self.col_abs {
            i64::from(self.col)
        } else {
            i64::from(self.col) + cols
        };
        let row = if self.row_abs {
            i64::from(self.row)
        } else {
            i64::from(self.row) + rows
        };
        Some(Self {
            col: u32::try_from(col).ok()?,
            row: u32::try_from(row).ok()?,
            ..self
        })
    }
}

impl fmt::Display for CellRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.col_abs {
            f.write_str("$")?;
        }
        f.write_str(&Self::column_name(self.col))?;
        if self.row_abs {
            f.write_str("$")?;
        }
        write!(f, "{}", self.row + 1)
    }
}

/// An operator with one operand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    /// `-x`.
    Negate,
    /// `+x`.
    Plus,
    /// `x%`, a hundredth of x.
    Percent,
    /// `@x`, the one value of a range in the row or the column of the
    /// formula, or the first value of an array.
    Single,
}

/// An operator with two operands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    /// `+`.
    Add,
    /// `-`.
    Subtract,
    /// `*`.
    Multiply,
    /// `/`.
    Divide,
    /// `^`.
    Power,
    /// `&`, which joins text.
    Concat,
    /// `=`.
    Equal,
    /// `<>`.
    NotEqual,
    /// `<`.
    Less,
    /// `<=`.
    LessOrEqual,
    /// `>`.
    Greater,
    /// `>=`.
    GreaterOrEqual,
}

impl BinaryOp {
    pub(crate) fn symbol(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::Power => "^",
            Self::Concat => "&",
            Self::Equal => "=",
            Self::NotEqual => "<>",
            Self::Less => "<",
            Self::LessOrEqual => "<=",
            Self::Greater => ">",
            Self::GreaterOrEqual => ">=",
        }
    }

    fn precedence(self) -> u8 {
        match self {
            Self::Equal
            | Self::NotEqual
            | Self::Less
            | Self::LessOrEqual
            | Self::Greater
            | Self::GreaterOrEqual => 1,
            Self::Concat => 2,
            Self::Add | Self::Subtract => 3,
            Self::Multiply | Self::Divide => 4,
            Self::Power => 5,
        }
    }
}

/// A table that a formula names, as `Sheet 2::Table 2` before the cells of it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TableName {
    /// The sheet that it is on, when the formula names it too.
    pub sheet: Option<String>,
    /// Its own name.
    pub table: String,
}

impl fmt::Display for TableName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for name in self.sheet.iter().chain([&self.table]) {
            if words_end(name) == name.len() && !name.is_empty() && name.trim() == name {
                write!(f, "{name}::")?;
            } else {
                write!(f, "'{}'::", name.replace('\'', "''"))?;
            }
        }
        Ok(())
    }
}

/// Where the letters, digits and spaces that a name of a table has without
/// quotes end in a text.
fn words_end(text: &str) -> usize {
    text.find(|c: char| !(c.is_alphanumeric() || matches!(c, ' ' | '_' | '.')))
        .unwrap_or(text.len())
}

/// The columns that a table may have, as those that a letter alone names:
/// `JAN` is a word.
const MAX_COLUMNS: u32 = 1_000;

/// The rows that a table may have, as those that a number names.
const MAX_ROWS: u32 = 1_000_000;

/// A part of a formula.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    /// An argument left out between commas, as in `DURATION(,,12)`.
    Omitted,
    /// A number.
    Number(f64),
    /// Text, written between double quotes.
    Text(String),
    /// TRUE or FALSE.
    Bool(bool),
    /// An error written in the formula, or a reference that was deleted.
    Error(ErrorKind),
    /// A cell.
    Cell(CellRef),
    /// The cells of a rectangle, from one corner to the other.
    Range(CellRef, CellRef),
    /// The text of a header cell, which names the cells of its column or
    /// row, or those of a column and of a row, which name the cell where
    /// they cross (TAB-12, TAB-32).
    Header(String),
    /// Whole rows or columns, from the first to the last, `2:6` or `B:C`:
    /// the row of the ends says nothing in columns, and is 0 and absolute,
    /// and so is their column in rows.
    Lines(Axis, CellRef, CellRef),
    /// The cells of another table that a cell, a range, a header or the like
    /// names in it, `Table 2::B5`.
    Of(Box<TableName>, Box<Expr>),
    /// The cells that the formula of a cell fills, `A1#`.
    Spilled(CellRef),
    /// The cells from one reference to another that functions give, as in
    /// `A1:INDEX(A2:A9,3)`.
    Between(Box<Expr>, Box<Expr>),
    /// Several references as one argument, `(A1:A3,C1:C3)`.
    List(Vec<Expr>),
    /// Values written in the formula by rows, `{1,2;3,4}`, with the number
    /// of columns.
    Array(Vec<Value>, usize),
    /// A name that LET or LAMBDA gives to a value, in the part of the
    /// formula that knows it.
    Name(String),
    /// An operator with one operand.
    Unary(UnaryOp, Box<Expr>),
    /// An operator with two operands.
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    /// A function, by its name in capitals, with its arguments.
    Call(String, Vec<Expr>),
}

/// Some rows or columns, one after the other, taken to another place of
/// their table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reorder {
    /// Whether they are rows or columns.
    pub axis: Axis,
    /// The first of them.
    pub from: u32,
    /// How many.
    pub count: u32,
    /// Where the first of them lands, counted with them in their new place.
    pub to: u32,
}

impl Reorder {
    /// Where the row or the column at an index goes.
    pub fn place(&self, index: u32) -> u32 {
        let end = self.from.saturating_add(self.count);
        if (self.from..end).contains(&index) {
            return self.to + (index - self.from);
        }
        let without = if index >= end {
            index - self.count
        } else {
            index
        };
        if without >= self.to {
            without.saturating_add(self.count)
        } else {
            without
        }
    }

    /// Where the range between two indexes goes. One that moves whole goes
    /// along. One that rows leave gets shorter, and one that rows enter gets
    /// longer.
    fn range(&self, lo: u32, hi: u32) -> (u32, u32) {
        let Self {
            from, count, to, ..
        } = *self;
        let end = from.saturating_add(count);
        if lo >= from && hi < end {
            return (self.place(lo), self.place(hi));
        }
        // Without the rows moved.
        let first = if lo >= end { lo - count } else { lo.min(from) };
        let after = if hi >= end {
            hi - count + 1
        } else {
            (hi + 1).min(from)
        };
        // Those of the range stay in it at its edges too.
        let own = lo <= from && end <= hi.saturating_add(1);
        if own && (first..=after).contains(&to) || first < to && to < after {
            (first, after + count - 1)
        } else if to <= first {
            (first + count, after + count - 1)
        } else {
            (first, after - 1)
        }
    }
}

/// Which way rows or columns are added or deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Rows.
    Rows,
    /// Columns.
    Columns,
}

/// Why a formula could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// Where, in bytes from the start of the text.
    pub at: usize,
    /// What was wrong.
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (at {})", self.message, self.at)
    }
}

impl std::error::Error for ParseError {}

/// A formula of a cell.
#[derive(Clone, Debug, PartialEq)]
pub struct Formula {
    /// What it computes.
    pub expr: Expr,
}

impl Formula {
    /// Reads a formula, with or without the `=` it starts with.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let (formula, deepest) = Self::read(text)?;
        // A form may nest deeper written than typed, up to three times:
        // `@A1` is a function in a file. What would not read again there is
        // refused now, and not when the document opens.
        if deepest > MAX_NESTING / 4 {
            for written in [formula.to_string(), formula.with_functions().to_string()] {
                Self::read(&written).map_err(|e| ParseError { at: 0, ..e })?;
            }
        }
        Ok(formula)
    }

    /// The formula of a text, and how deep it nests as the text writes it.
    fn read(text: &str) -> Result<(Self, usize), ParseError> {
        let body = text.trim_start();
        let offset = text.len() - body.len();
        let body = body.strip_prefix('=').unwrap_or(body);
        let offset = offset + usize::from(text.trim_start().starts_with('='));
        let tokens = tokenize(body).map_err(|mut e| {
            e.at += offset;
            e
        })?;
        let mut parser = Parser {
            text: body,
            tokens: &tokens,
            pos: 0,
            depth: 0,
            deepest: 0,
            names: Vec::new(),
        };
        let expr = parser.expr(0).map_err(|mut e| {
            e.at += offset;
            e
        })?;
        if let Some((at, token)) = tokens.get(parser.pos) {
            return Err(ParseError {
                at: at + offset,
                message: format!("unexpected {token:?}"),
            });
        }
        Ok((Self { expr }, parser.deepest))
    }

    /// The ranges that the formula reads in its own table, single cells as
    /// ranges of one cell; headers, whole rows and whole columns are left
    /// out, as only the table knows them.
    pub fn references(&self) -> Vec<(CellRef, CellRef)> {
        let mut out = Vec::new();
        visit(&self.expr, &mut |e| match e {
            Expr::Cell(c) | Expr::Spilled(c) => out.push((*c, *c)),
            Expr::Range(a, b) => out.push((*a, *b)),
            _ => {}
        });
        out
    }

    /// The other tables that the formula names.
    pub fn tables(&self) -> Vec<TableName> {
        let mut out = Vec::new();
        visit(&self.expr, &mut |e| {
            if let Expr::Of(table, _) = e {
                out.push((**table).clone());
            }
        });
        out
    }

    /// The header names the formula uses.
    pub fn headers(&self) -> Vec<String> {
        let mut out = Vec::new();
        visit(&self.expr, &mut |e| {
            if let Expr::Header(h) = e {
                out.push(h.clone());
            }
        });
        out
    }

    /// The formula copied to a cell `cols` columns and `rows` rows away:
    /// relative references move along, absolute ones stay (TAB-19).
    pub fn moved(&self, cols: i64, rows: i64) -> Self {
        let mut change = |r: CellRef| r.moved(cols, rows);
        let expr = map(&self.expr, &mut |part| match part {
            Expr::Of(table, part) => Some(match map_refs(part, &mut change) {
                Expr::Error(e) => Expr::Error(e),
                part => Expr::Of(table.clone(), Box::new(part)),
            }),
            _ => moved_ref(part, &mut change),
        });
        Self { expr }
    }

    /// The formula with what names cells changed: `change` gives what stands
    /// for a cell, a range, a header, or whole rows or columns, in the table
    /// that the formula names before it or in its own; none keeps it.
    pub fn map_references(
        &self,
        change: &mut dyn FnMut(Option<&TableName>, &Expr) -> Option<Expr>,
    ) -> Self {
        let expr = map(&self.expr, &mut |part| match part {
            Expr::Of(table, part) => change(Some(table), part),
            Expr::Cell(_)
            | Expr::Range(..)
            | Expr::Spilled(_)
            | Expr::Header(_)
            | Expr::Lines(..) => change(None, part),
            _ => None,
        });
        Self { expr }
    }

    /// The formula with a change of the cells of some of the other tables
    /// that it names, as [`Formula::shifted`] is one of those of its own.
    pub fn changed_in(
        &self,
        is: &dyn Fn(&TableName) -> bool,
        change: &dyn Fn(&Self) -> Self,
    ) -> Self {
        self.map_references(&mut |table, part| {
            let table = table.filter(|table| is(table))?;
            let part = change(&Self { expr: part.clone() }).expr;
            Some(match part {
                Expr::Error(e) => Expr::Error(e),
                part => Expr::Of(Box::new(table.clone()), Box::new(part)),
            })
        })
    }

    /// The formula with every reference `cols` columns and `rows` rows
    /// away, those with `$` too, as when all the cells it reads are put in
    /// another place of a larger grid. Those of another table stay.
    pub fn placed(&self, cols: i64, rows: i64) -> Self {
        let place = |n: u32, by: i64| u32::try_from(i64::from(n) + by).ok();
        self.map_references(&mut |table, part| {
            let mut placed = |r: CellRef| {
                Some(CellRef {
                    col: place(r.col, cols)?,
                    row: place(r.row, rows)?,
                    ..r
                })
            };
            table.is_none().then(|| moved_ref(part, &mut placed))?
        })
    }

    /// The formula after `count` rows or columns were added before index
    /// `at` (`count` > 0) or deleted from `at` on (`count` < 0): the
    /// references that follow move, ranges grow or shrink, and a cell
    /// that was deleted becomes `#REF!` (TAB-10, TAB-11).
    pub fn shifted(&self, axis: Axis, at: u32, count: i64) -> Self {
        Self {
            expr: shift_expr(&self.expr, axis, at, count),
        }
    }

    /// The formula after so many rows and columns of cells from `from` on went
    /// to `to`: a reference to one of them goes along, and so does a range that
    /// they have whole (NFOR-12).
    pub fn carried(&self, from: CellRef, (rows, cols): (u32, u32), to: CellRef) -> Self {
        let one = |r: &CellRef| {
            let row = r.row.checked_sub(from.row).filter(|row| *row < rows)?;
            let col = r.col.checked_sub(from.col).filter(|col| *col < cols)?;
            Some(CellRef {
                row: to.row + row,
                col: to.col + col,
                ..*r
            })
        };
        let expr = map(&self.expr, &mut |part| match part {
            Expr::Cell(c) => one(c).map(Expr::Cell),
            Expr::Spilled(c) => one(c).map(Expr::Spilled),
            Expr::Range(a, b) => one(a).zip(one(b)).map(|(a, b)| Expr::Range(a, b)),
            _ => None,
        });
        Self { expr }
    }

    /// The formula after rows or columns took another place: a reference goes
    /// with its cell, and a range keeps the rows that it had (TAB-13).
    pub fn reordered(&self, order: Reorder) -> Self {
        let index = |r: &CellRef| match order.axis {
            Axis::Rows => r.row,
            Axis::Columns => r.col,
        };
        let set = |r: &CellRef, at: u32| match order.axis {
            Axis::Rows => CellRef { row: at, ..*r },
            Axis::Columns => CellRef { col: at, ..*r },
        };
        let expr = map(&self.expr, &mut |part| {
            Some(match part {
                Expr::Cell(c) => Expr::Cell(set(c, order.place(index(c)))),
                Expr::Spilled(c) => Expr::Spilled(set(c, order.place(index(c)))),
                Expr::Range(a, b) => {
                    let (first, last) = if index(a) <= index(b) { (a, b) } else { (b, a) };
                    let (lo, hi) = order.range(index(first), index(last));
                    Expr::Range(set(first, lo), set(last, hi))
                }
                Expr::Lines(axis, a, b) if *axis == order.axis => {
                    let (first, last) = if index(a) <= index(b) { (a, b) } else { (b, a) };
                    let (lo, hi) = order.range(index(first), index(last));
                    Expr::Lines(*axis, set(first, lo), set(last, hi))
                }
                _ => return None,
            })
        });
        Self { expr }
    }
}

impl fmt::Display for Formula {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "={}", ExprDisplay(&self.expr, 0))
    }
}

fn visit(expr: &Expr, f: &mut impl FnMut(&Expr)) {
    f(expr);
    match expr {
        Expr::Unary(_, a) => visit(a, f),
        Expr::Binary(_, a, b) | Expr::Between(a, b) => {
            visit(a, f);
            visit(b, f);
        }
        Expr::Call(_, args) | Expr::List(args) => args.iter().for_each(|a| visit(a, f)),
        Expr::Omitted
        | Expr::Number(_)
        | Expr::Text(_)
        | Expr::Bool(_)
        | Expr::Error(_)
        | Expr::Cell(_)
        | Expr::Range(..)
        | Expr::Header(_)
        | Expr::Lines(..)
        | Expr::Of(..)
        | Expr::Spilled(_)
        | Expr::Array(..)
        | Expr::Name(_) => {}
    }
}

/// An expression with some of its parts changed: `change` gives what stands
/// for a part, or none to look inside it.
pub(crate) fn map(expr: &Expr, change: &mut dyn FnMut(&Expr) -> Option<Expr>) -> Expr {
    map_operands(expr, false, &mut |part, _| change(part))
}

/// [`map`] that also tells whether a part is what an operator takes.
pub(crate) fn map_operands(
    expr: &Expr,
    mut operand: bool,
    change: &mut dyn FnMut(&Expr, bool) -> Option<Expr>,
) -> Expr {
    // A chain of operators is as long as a formula: it is gone through from
    // its first one on, and not one inside the other.
    let mut chain = Vec::new();
    let mut first = expr;
    let mut out = loop {
        if let Some(changed) = change(first, operand) {
            break changed;
        }
        if let Expr::Binary(op, a, b) = first {
            chain.push((*op, b));
            first = a;
            operand = true;
            continue;
        }
        let mut all = |parts: &[Expr]| {
            let parts = parts.iter();
            parts.map(|p| map_operands(p, false, change)).collect()
        };
        break match first {
            Expr::Unary(op, a) => {
                let operand = *op != UnaryOp::Single;
                Expr::Unary(*op, Box::new(map_operands(a, operand, change)))
            }
            Expr::Between(a, b) => {
                let [a, b] = [a, b].map(|end| Box::new(map_operands(end, false, change)));
                Expr::Between(a, b)
            }
            Expr::List(parts) => Expr::List(all(parts)),
            Expr::Call(name, args) => Expr::Call(name.clone(), all(args)),
            other => other.clone(),
        };
    };
    while let Some((op, b)) = chain.pop() {
        let b = map_operands(b, true, change);
        out = Expr::Binary(op, Box::new(out), Box::new(b));
    }
    out
}

/// An expression with its references moved: `#REF!` for one that is gone.
fn map_refs(expr: &Expr, f: &mut dyn FnMut(CellRef) -> Option<CellRef>) -> Expr {
    map(expr, &mut |part| moved_ref(part, f))
}

/// What stands for a part of a formula that names cells of its own table;
/// none for another part.
fn moved_ref(part: &Expr, f: &mut dyn FnMut(CellRef) -> Option<CellRef>) -> Option<Expr> {
    let moved = match part {
        Expr::Cell(c) => f(*c).map(Expr::Cell),
        Expr::Spilled(c) => f(*c).map(Expr::Spilled),
        Expr::Range(a, b) => f(*a).zip(f(*b)).map(|(a, b)| Expr::Range(a, b)),
        Expr::Lines(axis, a, b) => {
            let line = |r: CellRef| match axis {
                Axis::Rows => CellRef { col: 0, ..r },
                Axis::Columns => CellRef { row: 0, ..r },
            };
            let ends = f(*a).zip(f(*b));
            ends.map(|(a, b)| Expr::Lines(*axis, line(a), line(b)))
        }
        _ => return None,
    };
    Some(moved.unwrap_or(Expr::Error(ErrorKind::Reference)))
}

/// An index after `count` rows or columns are added at `at` or deleted
/// from it; none when the index itself is deleted.
fn shift_index(i: u32, at: u32, count: i64) -> Option<u32> {
    if i < at {
        return Some(i);
    }
    if count >= 0 {
        return u32::try_from(i64::from(i) + count).ok();
    }
    let deleted_end = i64::from(at) - count;
    if i64::from(i) < deleted_end {
        None
    } else {
        u32::try_from(i64::from(i) + count).ok()
    }
}

fn shift_ref(r: CellRef, axis: Axis, at: u32, count: i64) -> Option<CellRef> {
    match axis {
        Axis::Rows => shift_index(r.row, at, count).map(|row| CellRef { row, ..r }),
        Axis::Columns => shift_index(r.col, at, count).map(|col| CellRef { col, ..r }),
    }
}

fn shift_expr(expr: &Expr, axis: Axis, at: u32, count: i64) -> Expr {
    map(expr, &mut |part| {
        Some(match part {
            Expr::Cell(c) => {
                shift_ref(*c, axis, at, count).map_or(Expr::Error(ErrorKind::Reference), Expr::Cell)
            }
            Expr::Spilled(c) => shift_ref(*c, axis, at, count)
                .map_or(Expr::Error(ErrorKind::Reference), Expr::Spilled),
            Expr::Lines(of, ..) if *of != axis => return None,
            Expr::Range(a, b) | Expr::Lines(_, a, b) => {
                // The ends of a range move apart or together; a range all of
                // whose cells are deleted becomes #REF!.
                let index = |r: &CellRef| match axis {
                    Axis::Rows => r.row,
                    Axis::Columns => r.col,
                };
                let (lo, hi) = (index(a).min(index(b)), index(a).max(index(b)));
                let new_lo = if count < 0 {
                    let end = i64::from(at) - count;
                    if i64::from(lo) >= i64::from(at) && i64::from(lo) < end {
                        u32::try_from(i64::from(at)).ok()
                    } else {
                        shift_index(lo, at, count)
                    }
                } else {
                    shift_index(lo, at, count)
                };
                let new_hi = if count < 0 {
                    let end = i64::from(at) - count;
                    if i64::from(hi) >= i64::from(at) && i64::from(hi) < end {
                        at.checked_sub(1)
                    } else {
                        shift_index(hi, at, count)
                    }
                } else {
                    shift_index(hi, at, count)
                };
                match (new_lo, new_hi) {
                    (Some(lo2), Some(hi2)) if lo2 <= hi2 => {
                        let set = |r: CellRef, v: u32| match axis {
                            Axis::Rows => CellRef { row: v, ..r },
                            Axis::Columns => CellRef { col: v, ..r },
                        };
                        let (first, last) = if index(a) <= index(b) { (a, b) } else { (b, a) };
                        let (first, last) = (set(*first, lo2), set(*last, hi2));
                        match part {
                            Expr::Lines(..) => Expr::Lines(axis, first, last),
                            _ => Expr::Range(first, last),
                        }
                    }
                    _ => Expr::Error(ErrorKind::Reference),
                }
            }
            _ => return None,
        })
    })
}

/// A list of parts with a comma between them.
fn write_list(f: &mut fmt::Formatter<'_>, parts: &[Expr]) -> fmt::Result {
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            f.write_str(",")?;
        }
        write!(f, "{}", ExprDisplay(part, 0))?;
    }
    Ok(())
}

/// Whether a name of LET or LAMBDA reads back without quotes.
fn is_plain_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_alphabetic() || c == '_')
        && name.chars().all(|c| is_name_char(c) && c != '$')
        && CellRef::parse(name).is_none()
        && truth(name).is_none()
}

/// Whether the text of a header reads back without quotes: it is no cell, no
/// column, no number and no sign of a formula.
fn is_plain_header(text: &str) -> bool {
    let read = |text: &str| Formula::parse(&format!("={text}"));
    // `11E` before `+0.1` would be the number 11E+0.
    let last = text.rsplit(' ').next().unwrap_or_default();
    let power = last.strip_suffix(['e', 'E']).is_some_and(|number| {
        !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    });
    !power
        && words_end(text) == text.len()
        && matches!(read(text), Ok(Formula { expr: Expr::Header(read) }) if read == text)
}

/// The value of a word that is true or false.
fn truth(word: &str) -> Option<bool> {
    match word.to_uppercase().as_str() {
        "TRUE" | "VERDADEIRO" => Some(true),
        "FALSE" | "FALSO" => Some(false),
        _ => None,
    }
}

/// Whether a reference is written with a : of its own, now or in a file.
pub(crate) fn is_several(expr: &Expr) -> bool {
    match expr {
        Expr::Range(..) | Expr::Lines(..) => true,
        Expr::Of(_, part) => is_several(part),
        _ => false,
    }
}

/// What stands before a `:`, where the cells of another table take
/// parentheses: `T::A1:B2` is a range of that table.
const BEFORE_COLON: u8 = 9;

struct ExprDisplay<'a>(&'a Expr, u8);

impl fmt::Display for ExprDisplay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let parent = self.1;
        match self.0 {
            Expr::Number(n) => f.write_str(&formula_number(*n)),
            Expr::Text(t) => write!(f, "\"{}\"", t.replace('"', "\"\"")),
            Expr::Omitted => Ok(()),
            Expr::Bool(b) => f.write_str(if *b { "TRUE" } else { "FALSE" }),
            Expr::Error(e) => f.write_str(e.code()),
            Expr::Cell(c) => write!(f, "{c}"),
            Expr::Range(a, b) => write!(f, "{a}:{b}"),
            Expr::Lines(axis, a, b) => {
                let line = |r: &CellRef| match axis {
                    Axis::Rows => format!("{}{}", if r.row_abs { "$" } else { "" }, r.row + 1),
                    Axis::Columns => {
                        let name = CellRef::column_name(r.col);
                        format!("{}{name}", if r.col_abs { "$" } else { "" })
                    }
                };
                // A row alone would be a number.
                if a == b && *axis == Axis::Columns {
                    f.write_str(&line(a))
                } else {
                    write!(f, "{}:{}", line(a), line(b))
                }
            }
            Expr::Of(..) if parent == BEFORE_COLON => write!(f, "({})", ExprDisplay(self.0, 0)),
            Expr::Of(table, part) => write!(f, "{table}{}", ExprDisplay(part, 8)),
            Expr::Header(h) if is_plain_header(h) => f.write_str(h),
            Expr::Header(h) => write!(f, "'{}'", h.replace('\'', "''")),
            Expr::Name(name) if is_plain_name(name) => f.write_str(name),
            Expr::Name(name) => write!(f, "'{}'", name.replace('\'', "''")),
            Expr::Spilled(c) => write!(f, "{c}#"),
            Expr::Between(a, b) if is_several(b) => {
                let a = ExprDisplay(a, BEFORE_COLON);
                write!(f, "{a}:({b})", b = ExprDisplay(b, 0))
            }
            Expr::Between(a, b) => {
                let a = ExprDisplay(a, BEFORE_COLON);
                write!(f, "{a}:{}", ExprDisplay(b, 8))
            }
            Expr::List(parts) => {
                f.write_str("(")?;
                write_list(f, parts)?;
                f.write_str(")")
            }
            Expr::Array(values, cols) => {
                f.write_str("{")?;
                for (i, value) in values.iter().enumerate() {
                    if i > 0 {
                        f.write_str(if i.is_multiple_of(*cols) { ";" } else { "," })?;
                    }
                    let part = match value {
                        Value::Number(n) => Expr::Number(*n),
                        Value::Text(t) => Expr::Text(t.clone()),
                        Value::Bool(b) => Expr::Bool(*b),
                        Value::Error(e) => Expr::Error(*e),
                        Value::Empty | Value::Date(_) | Value::Duration(_) => Expr::Omitted,
                    };
                    write!(f, "{}", ExprDisplay(&part, 0))?;
                }
                f.write_str("}")
            }
            // What stands beside : is one reference.
            Expr::Unary(..) if parent > 7 => write!(f, "({})", ExprDisplay(self.0, 0)),
            Expr::Unary(UnaryOp::Single, a) => {
                let another = matches!(**a, Expr::Unary(UnaryOp::Single, _));
                write!(f, "@{}", ExprDisplay(a, if another { 7 } else { 8 }))
            }
            Expr::Unary(UnaryOp::Percent, a) => write!(f, "{}%", ExprDisplay(a, 7)),
            Expr::Unary(op, a) => {
                let sign = if *op == UnaryOp::Negate { "-" } else { "+" };
                // A sign under a percent takes parentheses: -(1)% reads
                // as the sign of the percent.
                if parent > 6 {
                    write!(f, "({sign}{})", ExprDisplay(a, 6))
                } else {
                    write!(f, "{sign}{}", ExprDisplay(a, 6))
                }
            }
            // From the first of a chain on, and not from inside each.
            Expr::Binary(..) => {
                let mut chain = Vec::new();
                let (mut first, mut around) = (self.0, parent);
                while let Expr::Binary(op, a, b) = first {
                    let p = op.precedence();
                    let open = p < around;
                    if open {
                        f.write_str("(")?;
                    }
                    chain.push((*op, b, open));
                    (first, around) = (a, p);
                }
                write!(f, "{}", ExprDisplay(first, around))?;
                while let Some((op, b, open)) = chain.pop() {
                    let b = ExprDisplay(b, op.precedence() + 1);
                    write!(f, "{}{b}{}", op.symbol(), if open { ")" } else { "" })?;
                }
                Ok(())
            }
            Expr::Call(name, args) => {
                write!(f, "{name}(")?;
                write_list(f, args)?;
                f.write_str(")")
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Token {
    Number(f64),
    Text(String),
    Name(String),
    Quoted(String),
    /// The name of a table and the two colons after it.
    Table(TableName),
    Error(ErrorKind),
    Op(&'static str),
    Open,
    Close,
    /// `{` and `}`.
    OpenArray,
    CloseArray,
    Comma,
    /// Between arguments the same as a comma, and between the rows of an
    /// array.
    Semicolon,
    Colon,
}

pub(crate) fn tokenize(text: &str) -> Result<Vec<(usize, Token)>, ParseError> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let err = |at: usize, message: &str| ParseError {
        at,
        message: message.to_owned(),
    };
    // The character at an index, or none past the end.
    let ch = |i: usize| chars.get(i).map_or('\0', |c| c.1);
    // Up to where no name of a table starts.
    let mut looked = if text.contains("::") { 0 } else { chars.len() };
    while let Some(&(at, c)) = chars.get(i) {
        if i >= looked && !c.is_whitespace() {
            let (table, end) = table_name(&chars, i);
            if let Some(table) = table {
                out.push((at, Token::Table(table)));
                i = end;
                continue;
            }
            looked = end;
        }
        match c {
            c if c.is_whitespace() => i += 1,
            '0'..='9' | '.' => {
                while ch(i).is_ascii_digit() || ch(i) == '.' {
                    i += 1;
                }
                if matches!(ch(i), 'e' | 'E') {
                    let mut j = i + 1;
                    if matches!(ch(j), '+' | '-') {
                        j += 1;
                    }
                    if ch(j).is_ascii_digit() {
                        i = j;
                        while ch(i).is_ascii_digit() {
                            i += 1;
                        }
                    }
                }
                // A name that starts with digits, as 2006Q1, is a header.
                if ch(i).is_alphabetic() || ch(i) == '_' {
                    while is_name_char(ch(i)) {
                        i += 1;
                    }
                    let end = chars.get(i).map_or(text.len(), |c| c.0);
                    out.push((at, Token::Name(text[at..end].to_owned())));
                    continue;
                }
                let end = chars.get(i).map_or(text.len(), |c| c.0);
                let n: f64 = text[at..end].parse().map_err(|_| err(at, "bad number"))?;
                // 1E999 is past the largest number, and could not be
                // written back.
                if !n.is_finite() {
                    return Err(err(at, "number too large"));
                }
                out.push((at, Token::Number(n)));
            }
            '"' | '\'' => {
                let quote = c;
                i += 1;
                let mut s = String::new();
                loop {
                    let Some(&(_, ch)) = chars.get(i) else {
                        return Err(err(at, "unterminated text"));
                    };
                    i += 1;
                    if ch == quote {
                        if chars.get(i).map(|c| c.1) == Some(quote) {
                            s.push(quote);
                            i += 1;
                            continue;
                        }
                        break;
                    }
                    s.push(ch);
                }
                out.push((
                    at,
                    if quote == '"' {
                        Token::Text(s)
                    } else {
                        Token::Quoted(s)
                    },
                ));
            }
            // The longest code the text starts with: read up to the last
            // character a code may hold, #REF!/0 was one unknown code.
            '#' => {
                let rest = text.get(at..).unwrap_or_default();
                let known = ErrorKind::ALL
                    .iter()
                    .map(|k| (*k, k.code()))
                    .filter(|(_, code)| {
                        rest.get(..code.len())
                            .is_some_and(|p| p.eq_ignore_ascii_case(code))
                    })
                    .map(|(k, code)| (k, code.len()))
                    .max_by_key(|(_, len)| *len);
                // Right after a cell, the cells that it fills.
                let after_name = i.checked_sub(1).is_some_and(|i| is_name_char(ch(i)));
                if known.is_none() && after_name {
                    out.push((at, Token::Op("#")));
                    i += 1;
                    continue;
                }
                let (kind, len) = known.ok_or_else(|| err(at, "unknown error"))?;
                // Codes are ASCII: as many characters as bytes.
                i += len;
                out.push((at, Token::Error(kind)));
            }
            '(' => {
                out.push((at, Token::Open));
                i += 1;
            }
            ')' => {
                out.push((at, Token::Close));
                i += 1;
            }
            '{' | '}' | ',' | ';' => {
                out.push((
                    at,
                    match c {
                        '{' => Token::OpenArray,
                        '}' => Token::CloseArray,
                        ',' => Token::Comma,
                        _ => Token::Semicolon,
                    },
                ));
                i += 1;
            }
            ':' => {
                out.push((at, Token::Colon));
                i += 1;
            }
            '<' | '>' => {
                let next = chars.get(i + 1).map(|c| c.1);
                let op = match (c, next) {
                    ('<', Some('=')) => "<=",
                    ('<', Some('>')) => "<>",
                    ('>', Some('=')) => ">=",
                    ('<', _) => "<",
                    _ => ">",
                };
                i += op.len();
                out.push((at, Token::Op(op)));
            }
            '≤' | '≥' | '≠' => {
                out.push((
                    at,
                    Token::Op(match c {
                        '≤' => "<=",
                        '≥' => ">=",
                        _ => "<>",
                    }),
                ));
                i += 1;
            }
            '+' | '-' | '*' | '/' | '^' | '&' | '=' | '%' | '@' | '×' | '÷' | '−' => {
                out.push((
                    at,
                    Token::Op(match c {
                        '+' => "+",
                        '-' | '−' => "-",
                        '*' | '×' => "*",
                        '/' | '÷' => "/",
                        '^' => "^",
                        '&' => "&",
                        '=' => "=",
                        '@' => "@",
                        _ => "%",
                    }),
                ));
                i += 1;
            }
            c if is_name_char(c) => {
                while is_name_char(ch(i)) {
                    i += 1;
                }
                let end = chars.get(i).map_or(text.len(), |c| c.0);
                out.push((at, Token::Name(text[at..end].to_owned())));
            }
            _ => return Err(err(at, "unexpected character")),
        }
    }
    Ok(out)
}

/// The name of a table that a text has at a character, with the two colons
/// after it, and the character after them; without one, where to look for
/// the next.
fn table_name(chars: &[(usize, char)], start: usize) -> (Option<TableName>, usize) {
    let ch = |i: usize| chars.get(i).map(|c| c.1);
    // A name between quotes or not, and the character after it.
    let name = |start: usize| -> (String, usize) {
        let mut name = String::new();
        let mut i = start;
        if ch(i) != Some('\'') {
            while let Some(c) = ch(i).filter(|c| c.is_alphanumeric() || " _.".contains(*c)) {
                name.push(c);
                i += 1;
            }
            return (name.trim_end().to_owned(), i);
        }
        i += 1;
        while let Some(c) = ch(i) {
            i += 1;
            if c == '\'' {
                if ch(i) != Some('\'') {
                    break;
                }
                i += 1;
            }
            name.push(c);
        }
        while ch(i) == Some(' ') {
            i += 1;
        }
        (name, i)
    };
    let colons = |i: usize| ch(i) == Some(':') && ch(i + 1) == Some(':');
    let (first, end) = name(start);
    if first.is_empty() || !colons(end) {
        return (None, end.max(start + 1));
    }
    let mut after = end + 2;
    while ch(after) == Some(' ') {
        after += 1;
    }
    let (second, end) = name(after);
    if second.is_empty() || !colons(end) {
        let table = TableName {
            sheet: None,
            table: first,
        };
        return (Some(table), after);
    }
    let table = TableName {
        sheet: Some(first),
        table: second,
    };
    (Some(table), end + 2)
}

pub(crate) fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$' || c == '.'
}

/// How deep a formula may nest before it is refused: deeper, the parser
/// and then the evaluator and the writer, which recurse, would overflow
/// the stack. A file can hold any formula. An operator after another, as
/// in =A1+A2+...+A1000, costs `OPERATOR_COST`; a parenthesis, a sign, a
/// percent or a function, which the parser recurses for too, cost
/// `NESTING_COST`.
pub const MAX_NESTING: usize = 2048;

/// What an operator of a chain costs of [`MAX_NESTING`].
pub const OPERATOR_COST: usize = 2;

/// What a parenthesis, a sign, a percent or a function costs of
/// [`MAX_NESTING`].
pub const NESTING_COST: usize = 8;

/// The function that gives values to a function of the formula itself, as
/// Numbers writes it.
const APPLY: &str = "LAMBDA.APPLY";

/// The most names of LET and LAMBDA that a part of a formula knows: Numbers
/// takes 126 in one and 253 in the other.
const MAX_NAMES: usize = 1_000;

/// Whether an expression may give the cells of a reference.
fn gives_cells(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Cell(_)
            | Expr::Range(..)
            | Expr::Spilled(_)
            | Expr::Header(_)
            | Expr::Lines(..)
            | Expr::Of(..)
            | Expr::Name(_)
            | Expr::Call(..)
            | Expr::Error(_)
    )
}

/// The whole column that a word names, as `C` or `$C`.
fn column(name: &str) -> Option<CellRef> {
    let cell = CellRef::parse(&format!("{name}$1"))?;
    let letters = name.strip_prefix('$').unwrap_or(name);
    let is = letters.bytes().all(|b| b.is_ascii_alphabetic()) && cell.col < MAX_COLUMNS;
    is.then_some(cell)
}

/// The whole row that a number names, or `$2`.
fn row(index: u32, row_abs: bool) -> Option<CellRef> {
    (1..=MAX_ROWS).contains(&index).then(|| CellRef {
        col_abs: true,
        row_abs,
        ..CellRef::new(0, index - 1)
    })
}

/// The row that a part beside `:` names: a number, or `$2`.
fn row_of(expr: &Expr) -> Option<CellRef> {
    match expr {
        Expr::Number(n) if n.fract() == 0.0 && *n >= 1.0 && *n <= f64::from(MAX_ROWS) => {
            row(*n as u32, false)
        }
        Expr::Lines(Axis::Rows, a, b) if a == b => Some(*a),
        _ => None,
    }
}

pub(crate) struct Parser<'a> {
    pub(crate) text: &'a str,
    pub(crate) tokens: &'a [(usize, Token)],
    pub(crate) pos: usize,
    /// How deep the expression being read now is.
    pub(crate) depth: usize,
    /// The deepest that it went.
    pub(crate) deepest: usize,
    /// The names that LET and LAMBDA gave around it, in lower case.
    pub(crate) names: Vec<String>,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos).map(|t| &t.1)
    }

    fn at(&self) -> usize {
        self.tokens
            .get(self.pos)
            .map_or_else(|| self.tokens.last().map_or(0, |t| t.0 + 1), |t| t.0)
    }

    /// The words that follow one, with a space between them, as in the name of
    /// a header with no quotes: `Net price`, or `2006 Revenue`. Some cells
    /// one after the other name nothing.
    fn words(&mut self, first: &str) -> Option<String> {
        let mut name = first.to_owned();
        let mut end = self.pos;
        let mut is_name = CellRef::parse(first).is_none() && first.parse::<f64>().is_err();
        loop {
            let next = self.tokens.get(end + 1).map(|t| &t.1);
            let word = match self.tokens.get(end).map(|t| &t.1) {
                Some(Token::Name(word)) if next != Some(&Token::Open) => word.clone(),
                Some(Token::Quoted(word)) => word.clone(),
                Some(Token::Number(_)) => {
                    let from = self.tokens.get(end)?.0;
                    let to = self.tokens.get(end + 1).map_or(self.text.len(), |t| t.0);
                    self.text.get(from..to)?.trim_end().to_owned()
                }
                _ => break,
            };
            is_name |= CellRef::parse(&word).is_none() && word.parse::<f64>().is_err();
            name.push(' ');
            name.push_str(&word);
            end += 1;
        }
        let found = is_name && end > self.pos;
        if found {
            self.pos = end;
        }
        found.then_some(name)
    }

    /// The cells of another table, after its name.
    fn cells_of(&mut self, table: TableName) -> Result<Expr, ParseError> {
        self.enter(NESTING_COST)?;
        let part = match self.reference()? {
            Expr::Number(n) => Expr::Header(formula_number(n)),
            part => part,
        };
        self.depth -= NESTING_COST;
        match part {
            Expr::Cell(_)
            | Expr::Range(..)
            | Expr::Spilled(_)
            | Expr::Header(_)
            | Expr::Lines(..) => Ok(Expr::Of(Box::new(table), Box::new(part))),
            Expr::Error(e) => Ok(Expr::Error(e)),
            _ => Err(self.error("a cell must follow ::")),
        }
    }

    fn error(&self, message: &str) -> ParseError {
        ParseError {
            at: self.at(),
            message: message.to_owned(),
        }
    }

    fn binary_op(&self) -> Option<BinaryOp> {
        Some(match self.peek()? {
            Token::Op(op) => match *op {
                "+" => BinaryOp::Add,
                "-" => BinaryOp::Subtract,
                "*" => BinaryOp::Multiply,
                "/" => BinaryOp::Divide,
                "^" => BinaryOp::Power,
                "&" => BinaryOp::Concat,
                "=" => BinaryOp::Equal,
                "<>" => BinaryOp::NotEqual,
                "<" => BinaryOp::Less,
                "<=" => BinaryOp::LessOrEqual,
                ">" => BinaryOp::Greater,
                ">=" => BinaryOp::GreaterOrEqual,
                _ => return None,
            },
            _ => return None,
        })
    }

    /// Goes one level deeper, or refuses a formula that nests too deep.
    fn enter(&mut self, cost: usize) -> Result<(), ParseError> {
        self.depth += cost;
        self.deepest = self.deepest.max(self.depth);
        if self.depth > MAX_NESTING {
            return Err(self.error("the formula nests too deep"));
        }
        Ok(())
    }

    fn expr(&mut self, min: u8) -> Result<Expr, ParseError> {
        let depth = self.depth;
        let mut left = self.unary()?;
        while let Some(op) = self.binary_op() {
            let p = op.precedence();
            if p < min.max(1) {
                break;
            }
            // Each operator puts what came before one level deeper.
            self.enter(OPERATOR_COST)?;
            self.pos += 1;
            let right = self.expr(p + 1)?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        self.depth = depth;
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expr, ParseError> {
        self.enter(NESTING_COST)?;
        let e = self.unary_inner();
        self.depth -= NESTING_COST;
        e
    }

    fn unary_inner(&mut self) -> Result<Expr, ParseError> {
        match self.peek() {
            Some(Token::Op("-")) => {
                self.pos += 1;
                Ok(Expr::Unary(UnaryOp::Negate, Box::new(self.unary()?)))
            }
            Some(Token::Op("+")) => {
                self.pos += 1;
                Ok(Expr::Unary(UnaryOp::Plus, Box::new(self.unary()?)))
            }
            _ => self.postfix(),
        }
    }

    fn postfix(&mut self) -> Result<Expr, ParseError> {
        let depth = self.depth;
        let mut e = self.reference()?;
        while self.peek() == Some(&Token::Op("%")) {
            self.enter(NESTING_COST)?;
            self.pos += 1;
            e = Expr::Unary(UnaryOp::Percent, Box::new(e));
        }
        self.depth = depth;
        Ok(e)
    }

    /// Moves past a token when it is the next one.
    fn takes(&mut self, token: &Token) -> bool {
        let is = self.peek() == Some(token);
        self.pos += usize::from(is);
        is
    }

    /// One value, or the cells from a reference to another.
    pub(crate) fn reference(&mut self) -> Result<Expr, ParseError> {
        if self.takes(&Token::Op("@")) {
            self.enter(NESTING_COST)?;
            let e = self.reference()?;
            self.depth -= NESTING_COST;
            return Ok(Expr::Unary(UnaryOp::Single, Box::new(e)));
        }
        let mut e = self.primary()?;
        // Excel gives the values of a function of its own after it.
        while matches!(&e, Expr::Call(name, _) if name == "LAMBDA") && self.takes(&Token::Open) {
            let mut args = self.arguments()?;
            args.push(e);
            e = Expr::Call(APPLY.to_owned(), args);
        }
        let depth = self.depth;
        while self.takes(&Token::Colon) {
            self.enter(NESTING_COST)?;
            let other = self.primary()?;
            e = match (e, other) {
                (Expr::Cell(a), Expr::Cell(b)) => Expr::Range(a, b),
                (Expr::Lines(Axis::Columns, a, _), Expr::Lines(Axis::Columns, b, _)) => {
                    Expr::Lines(Axis::Columns, a, b)
                }
                (a, b) if let (Some(a), Some(b)) = (row_of(&a), row_of(&b)) => {
                    Expr::Lines(Axis::Rows, a, b)
                }
                (a, b) if gives_cells(&a) && gives_cells(&b) => {
                    Expr::Between(Box::new(a), Box::new(b))
                }
                _ => return Err(self.error("a cell must be beside :")),
            };
        }
        // A file has a column alone as a range, `[.C:.C]`.
        if matches!(&e, Expr::Lines(..)) && self.depth == depth {
            self.enter(NESTING_COST)?;
        }
        self.depth = depth;
        Ok(e)
    }

    /// The arguments of a function up to its last parenthesis.
    fn arguments(&mut self) -> Result<Vec<Expr>, ParseError> {
        let mut args = Vec::new();
        if self.takes(&Token::Close) {
            return Ok(args);
        }
        loop {
            args.push(self.argument()?);
            if self.takes(&Token::Close) {
                return Ok(args);
            }
            if !self.takes(&Token::Comma) && !self.takes(&Token::Semicolon) {
                return Err(self.error("missing ) or ,"));
            }
        }
    }

    fn argument(&mut self) -> Result<Expr, ParseError> {
        match self.peek() {
            Some(Token::Comma | Token::Semicolon | Token::Close) => Ok(Expr::Omitted),
            _ => self.expr(0),
        }
    }

    /// The name at the place of an argument that is followed by another
    /// one: a new name of LET or LAMBDA.
    fn new_name(&mut self) -> Option<String> {
        let next = self.tokens.get(self.pos + 1).map(|t| &t.1);
        if !matches!(next, Some(Token::Comma | Token::Semicolon)) {
            return None;
        }
        let name = match self.peek()? {
            Token::Name(name) if is_plain_name(name) => name.clone(),
            Token::Quoted(name) => name.clone(),
            _ => return None,
        };
        self.pos += 1;
        Some(name)
    }

    /// The arguments of LET, `name, value, ..., calculation`, or of LAMBDA,
    /// `name, ..., calculation`. Each name is known in what follows it.
    fn named_arguments(&mut self, with_values: bool) -> Result<Vec<Expr>, ParseError> {
        let known = self.names.len();
        let mut args = Vec::new();
        while let Some(name) = self.new_name() {
            self.pos += 1;
            args.push(Expr::Name(name.clone()));
            if with_values {
                args.push(self.argument()?);
                if !self.takes(&Token::Comma) && !self.takes(&Token::Semicolon) {
                    return Err(self.error("missing ,"));
                }
            }
            if self.names.len() >= MAX_NAMES {
                return Err(self.error("too many names"));
            }
            self.names.push(name.to_lowercase());
        }
        let mut calculation = self.arguments()?;
        // A header or a column before another argument would read back as a
        // name.
        if let [Expr::Header(_) | Expr::Name(_) | Expr::Lines(..), _, ..] = calculation.as_slice() {
            return Err(self.error("one calculation stands after the names"));
        }
        if calculation.is_empty() && !args.is_empty() {
            calculation.push(Expr::Omitted);
        }
        args.extend(calculation);
        self.names.truncate(known);
        Ok(args)
    }

    /// Whether LET or LAMBDA gave a name.
    fn knows(&self, name: &str) -> bool {
        !self.names.is_empty() && self.names.contains(&name.to_lowercase())
    }

    /// The values of an array written in the formula, up to its `}`.
    fn array(&mut self) -> Result<Expr, ParseError> {
        let mut values = Vec::new();
        let mut cols = None;
        let mut row = 0;
        loop {
            let negative = self.takes(&Token::Op("-"));
            let value = match self.peek() {
                Some(Token::Number(n)) => Value::Number(if negative { -n } else { *n }),
                _ if negative => return Err(self.error("a number is missing")),
                Some(Token::Text(t)) => Value::Text(t.clone()),
                Some(Token::Error(e)) => Value::Error(*e),
                Some(Token::Name(n)) => match truth(n) {
                    Some(b) => Value::Bool(b),
                    None => return Err(self.error("an array holds no names")),
                },
                _ => return Err(self.error("a value is missing")),
            };
            values.push(value);
            self.pos += 1;
            if self.takes(&Token::Comma) {
                continue;
            }
            // Each row is as long as the first one.
            let width = *cols.get_or_insert(values.len());
            if values.len() - row != width {
                return Err(self.error("a row of another length"));
            }
            row = values.len();
            if self.takes(&Token::CloseArray) {
                return Ok(Expr::Array(values, width));
            }
            if !self.takes(&Token::Semicolon) {
                return Err(self.error("missing }"));
            }
        }
    }

    pub(crate) fn primary(&mut self) -> Result<Expr, ParseError> {
        let Some(token) = self.peek().cloned() else {
            return Err(self.error("formula ends too soon"));
        };
        self.pos += 1;
        match token {
            Token::Number(n) => {
                let (from, to) = (self.tokens.get(self.pos - 1), self.tokens.get(self.pos));
                let to = to.map_or(self.text.len(), |t| t.0);
                let text = from.and_then(|t| self.text.get(t.0..to));
                let words = text.and_then(|text| self.words(text.trim_end()));
                Ok(words.map_or(Expr::Number(n), Expr::Header))
            }
            Token::Text(t) => Ok(Expr::Text(t)),
            Token::Quoted(q) if self.knows(&q) => Ok(Expr::Name(q)),
            Token::Quoted(q) => Ok(Expr::Header(self.words(&q).unwrap_or(q))),
            Token::Table(table) => self.cells_of(table),
            Token::OpenArray => self.array(),
            Token::Error(e) => Ok(Expr::Error(e)),
            Token::Open => {
                // With the sign or the operand around it, a parenthesis
                // costs twice.
                self.enter(NESTING_COST)?;
                let mut parts = vec![self.expr(0)?];
                while self.takes(&Token::Comma) || self.takes(&Token::Semicolon) {
                    parts.push(self.expr(0)?);
                }
                self.depth -= NESTING_COST;
                if !self.takes(&Token::Close) {
                    return Err(self.error("missing )"));
                }
                match parts.pop() {
                    Some(one) if parts.is_empty() => Ok(one),
                    last => {
                        parts.extend(last);
                        Ok(Expr::List(parts))
                    }
                }
            }
            Token::Name(name) => {
                if self.takes(&Token::Open) {
                    self.enter(NESTING_COST)?;
                    let mut args = match name.to_ascii_uppercase().as_str() {
                        "LET" => self.named_arguments(true)?,
                        "LAMBDA" => self.named_arguments(false)?,
                        _ => self.arguments()?,
                    };
                    self.depth -= NESTING_COST;
                    // A function of the formula itself, by its name.
                    if self.knows(&name) {
                        args.push(Expr::Name(name));
                        return Ok(Expr::Call(APPLY.to_owned(), args));
                    }
                    // The names of functions are ASCII: the capital of
                    // another letter, such as ǰ, may be two characters
                    // that no name holds.
                    return Ok(Expr::Call(name.to_ascii_uppercase(), args));
                }
                if self.knows(&name) {
                    return Ok(Expr::Name(name));
                }
                if let Some(words) = self.words(&name) {
                    return Ok(Expr::Header(words));
                }
                if let Some(cell) = CellRef::parse(&name) {
                    return Ok(if self.takes(&Token::Op("#")) {
                        Expr::Spilled(cell)
                    } else {
                        Expr::Cell(cell)
                    });
                }
                if let Some(cell) = column(&name) {
                    return Ok(Expr::Lines(Axis::Columns, cell, cell));
                }
                let index = name.strip_prefix('$').and_then(|n| n.parse().ok());
                if let Some(cell) = index.and_then(|index| row(index, true)) {
                    return Ok(Expr::Lines(Axis::Rows, cell, cell));
                }
                Ok(truth(&name).map_or(Expr::Header(name), Expr::Bool))
            }
            _ => {
                self.pos -= 1;
                Err(self.error("unexpected token"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(text: &str) -> String {
        Formula::parse(text).unwrap().to_string()
    }

    #[test]
    fn tab_32_formulas_read_and_write() {
        assert_eq!(round_trip("=1+2*3"), "=1+2*3");
        assert_eq!(round_trip("=(1+2)*3"), "=(1+2)*3");
        assert_eq!(round_trip("= sum( b2 : $C$5 ; 3 )"), "=SUM(B2:$C$5,3)");
        assert_eq!(round_trip("=A1&\"x\"\"y\""), "=A1&\"x\"\"y\"");
        assert_eq!(round_trip("=-A1^2"), "=-A1^2");
        assert_eq!(round_trip("=50%"), "=50%");
        assert_eq!(round_trip("=SUM('Total 2006')"), "=SUM(Total 2006)");
        assert_eq!(round_trip("=SUM('Net/Gross')"), "=SUM('Net/Gross')");
        assert_eq!(round_trip("=SUM(Vendas)"), "=SUM(Vendas)");
        assert_eq!(round_trip("=A1<>B1"), "=A1<>B1");
        assert_eq!(round_trip("=1-(2-3)"), "=1-(2-3)");
        assert!(Formula::parse("=SUM(1,").is_err());
        assert!(Formula::parse("=(1").is_err());
    }

    #[test]
    fn tab_19_copies_move_relative_references() {
        let f = Formula::parse("=A1+$B$1+C$2+$D3").unwrap();
        assert_eq!(f.moved(1, 2).to_string(), "=B3+$B$1+D$2+$D5");
    }

    #[test]
    fn tab_13_rows_and_columns_moved_take_their_references() {
        let after = |text: &str, (from, count, to): (u32, u32, u32), axis| {
            let order = Reorder {
                axis,
                from,
                count,
                to,
            };
            Formula::parse(text).unwrap().reordered(order).to_string()
        };
        let rows = |text: &str, order| after(text, order, Axis::Rows);
        // Rows 2 and 3 go after row 5.
        assert_eq!(
            rows("=A2+A3+A4+A5+A6+$A$1", (1, 2, 3)),
            "=A4+A5+A2+A3+A6+$A$1"
        );
        // Row 5 goes before row 2.
        assert_eq!(rows("=A2+A5+A4", (4, 1, 1)), "=A3+A2+A5");
        // A range keeps the rows that change places in it, at its edges too.
        for order in [(1, 1, 3), (4, 1, 1), (2, 1, 1), (2, 2, 3)] {
            assert_eq!(rows("=SUM(A2:A5)", order), "=SUM(A2:A5)", "{order:?}");
        }
        // One that leaves it, one that enters it and one that passes it.
        assert_eq!(rows("=SUM(A2:A5)", (4, 1, 6)), "=SUM(A2:A4)");
        assert_eq!(rows("=SUM(A2:A5)", (1, 1, 6)), "=SUM(A2:A4)");
        assert_eq!(rows("=SUM(A2:A5)", (6, 1, 2)), "=SUM(A2:A6)");
        assert_eq!(rows("=SUM(A2:A5)", (6, 1, 0)), "=SUM(A3:A6)");
        assert_eq!(rows("=SUM(A2:A5)", (6, 1, 1)), "=SUM(A3:A6)");
        assert_eq!(rows("=SUM(A2:A5)", (0, 1, 4)), "=SUM(A1:A4)");
        // A range that moves whole goes along.
        assert_eq!(rows("=SUM(A2:A3)", (1, 3, 4)), "=SUM(A5:A6)");
        assert_eq!(
            after("=SUM(B1:C1)+D1", (3, 1, 0), Axis::Columns),
            "=SUM(C1:D1)+A1"
        );
    }

    #[test]
    fn tab_10_tab_11_rows_added_and_deleted_move_references() {
        let f = Formula::parse("=SUM(A2:A5)+A7").unwrap();
        assert_eq!(f.shifted(Axis::Rows, 3, 2).to_string(), "=SUM(A2:A7)+A9");
        assert_eq!(f.shifted(Axis::Rows, 2, -2).to_string(), "=SUM(A2:A3)+A5");
        assert_eq!(
            f.shifted(Axis::Rows, 6, -1).to_string(),
            "=SUM(A2:A5)+#REF!"
        );
        assert_eq!(f.shifted(Axis::Rows, 1, -4).to_string(), "=SUM(#REF!)+A3");
        let c = Formula::parse("=B1").unwrap();
        assert_eq!(c.shifted(Axis::Columns, 0, 1).to_string(), "=C1");
    }

    #[test]
    fn column_names() {
        assert_eq!(CellRef::column_name(0), "A");
        assert_eq!(CellRef::column_name(25), "Z");
        assert_eq!(CellRef::column_name(26), "AA");
        assert_eq!(CellRef::parse("AA10"), Some(CellRef::new(26, 9)));
        assert_eq!(CellRef::parse("A0"), None);
    }

    #[test]
    fn a_call_of_a_name_that_is_not_ascii_is_written_back_as_read() {
        // Found by fuzzing formula_parse: ǰ became J and a combining caron.
        let f = Formula::parse("=ǰ$TE()").unwrap();
        assert_eq!(Formula::parse(&f.to_string()).unwrap(), f);
        assert_eq!(Formula::parse("=sum(1)").unwrap().to_string(), "=SUM(1)");
    }

    #[test]
    fn an_error_followed_by_an_operator_is_written_back_as_read() {
        // Found by fuzzing formula_parse: #REF! /0 was written #REF!/0,
        // read as one unknown code.
        for text in ["=#REF! /0", "=#N/A /2", "=#div/0!+1"] {
            let f = Formula::parse(text).unwrap();
            assert_eq!(Formula::parse(&f.to_string()).unwrap(), f, "{text}");
        }
        assert!(Formula::parse("=#NOPE!").is_err());
    }

    #[test]
    fn a_number_past_the_largest_is_refused() {
        // Found by fuzzing formula_parse: 1E999 was read as infinity,
        // written as inf and read back as a header.
        assert!(Formula::parse("=1E999+1").is_err());
        assert!(Formula::parse("=1E308").is_ok());
    }

    #[test]
    fn a_sign_under_a_percent_keeps_its_parentheses() {
        // Found by fuzzing formula_parse: written as =--(1+2)%, it read
        // back as the sign of the percent.
        for text in ["=-(-(1+2))%", "=(-A1)%", "=-A1%"] {
            let f = Formula::parse(text).unwrap();
            assert_eq!(Formula::parse(&f.to_string()).unwrap(), f, "{text}");
        }
        assert_eq!(Formula::parse("=(-A1)%").unwrap().to_string(), "=(-A1)%");
    }

    #[test]
    fn cells_of_a_table_before_a_colon_keep_their_parentheses() {
        // Found by fuzzing formula_parse: written as =Az::YL:(B), it read
        // back as the columns YL to B of the table.
        for text in [
            "=(Az::YL):B",
            "=(T::A1):B2",
            "=(T::A1:B2):C3",
            "=(T::A1):(U::B2)",
            "=SUM((T::A1):INDEX(A1:B2,1,2))",
            "=(S::T::A1):B2",
        ] {
            let f = Formula::parse(text).unwrap();
            assert_eq!(Formula::parse(&f.to_string()).unwrap(), f, "{text} as {f}");
            let odf = f.to_odf();
            assert_eq!(Formula::parse_odf(&odf).unwrap(), f, "{text} as {odf}");
        }
        let written = |text: &str| Formula::parse(text).unwrap().to_string();
        assert_eq!(written("=(T::A1):B2"), "=(T::A1):B2");
        assert_eq!(written("=C3:T::A1"), "=C3:T::A1");
        assert_eq!(written("=T::A1:B2"), "=T::A1:B2");
    }

    #[test]
    fn small_and_large_constants_are_written_in_full() {
        // A formula written back after a row was inserted lost its small
        // constants: =A1*1E-16 became =A2*0 (review RV, batch 2).
        assert_eq!(
            Formula::parse("=A1*1E-16").unwrap().moved(0, 1).to_string(),
            "=A2*1E-16"
        );
        for text in [
            "=1.2345E-14",
            "=0.1",
            "=123.456",
            "=1E300",
            "=0.00001",
            "=3",
        ] {
            let once = round_trip(text);
            let n = |t: &str| match Formula::parse(t).unwrap().expr {
                Expr::Number(n) => n,
                other => panic!("{other:?}"),
            };
            assert_eq!(n(&once).to_bits(), n(text).to_bits(), "{text} -> {once}");
        }
    }

    #[test]
    fn formulas_that_nest_too_deep_are_refused() {
        // 200,000 parentheses, signs or operators overflowed the stack of
        // the parser, and then of the evaluator (review RV, batch 2).
        let deep = format!("={}1{}", "(".repeat(200_000), ")".repeat(200_000));
        assert!(Formula::parse(&deep).is_err());
        assert!(Formula::parse(&format!("={}1", "-".repeat(200_000))).is_err());
        assert!(Formula::parse(&format!("=1{}", "%".repeat(200_000))).is_err());
        assert!(Formula::parse(&format!("=1{}", "+1".repeat(200_000))).is_err());
        assert!(
            Formula::parse_odf(&format!(
                "of:={}1{}",
                "(".repeat(200_000),
                ")".repeat(200_000)
            ))
            .is_err()
        );
        let within = format!("={}1{}", "(".repeat(100), ")".repeat(100));
        assert!(Formula::parse(&within).is_ok());
        // A long sum of cells, as people write, stays within.
        let sum = format!("=A1{}", "+A1".repeat(400));
        assert!(Formula::parse(&sum).is_ok());
    }

    #[test]
    fn the_deepest_formula_allowed_is_evaluated_and_written() {
        // In a thread with a small stack, as the tests have, in a build
        // without optimization.
        struct Cells;
        impl crate::Context for Cells {
            fn cell(&self, _: CellRef) -> &crate::Value {
                &crate::Value::Number(1.0)
            }
            fn random(&self) -> f64 {
                0.5
            }
        }
        // The largest of each form that is read.
        let largest = |form: &dyn Fn(usize) -> String| {
            let (mut low, mut high) = (1_usize, 5_000);
            while low < high {
                let mid = (low + high).div_ceil(2);
                if Formula::parse(&form(mid)).is_ok() {
                    low = mid;
                } else {
                    high = mid - 1;
                }
            }
            form(low)
        };
        let forms: [&dyn Fn(usize) -> String; 6] = [
            &|n| format!("={}A1{}", "(-".repeat(n), ")".repeat(n)),
            &|n| format!("={}A1{}", "ABS(".repeat(n), ")".repeat(n)),
            &|n| format!("={}A1{}", "(".repeat(n), ")".repeat(n)),
            &|n| format!("=A1{}", "^A1".repeat(n)),
            &|n| format!("=A1{}", "-A1".repeat(n)),
            &|n| format!("=A1{}", "%".repeat(n)),
        ];
        for text in forms.iter().map(|form| largest(*form)) {
            let formula = Formula::parse(&text).unwrap();
            assert!(!formula.to_string().is_empty());
            let _ = crate::evaluate(&formula, &Cells);
            let _ = formula.moved(0, 1).to_odf();
        }
        // A chain of a thousand cells added, as other spreadsheets write
        // them, is read (review of the pull request of RV batch 2).
        let sum = format!("=A1{}", "+A1".repeat(999));
        assert!(Formula::parse(&sum).is_ok());
    }

    /// T108 (T108-references AC-1, AC-4, AC-6): how a formula names whole
    /// rows and columns, crossings, and the cells of other tables.
    #[test]
    fn t108_formulas_name_lines_crossings_and_other_tables() {
        for (text, read) in [
            ("=SUM(C)", "=SUM(C)"),
            ("=SUM(b:$c)", "=SUM(B:$C)"),
            ("=SUM(1:1)", "=SUM(1:1)"),
            ("=SUM($2:6)", "=SUM($2:6)"),
            ("=2006 Revenue*2", "=2006 Revenue*2"),
            ("=SUM(Net price)", "=SUM(Net price)"),
            ("='2006' 'Class Enrollment'", "=2006 Class Enrollment"),
            ("=Table 2::B5", "=Table 2::B5"),
            ("=table 2 :: $B$5:C6+1", "=table 2::$B$5:C6+1"),
            ("=SUM(Sheet 2::Table 2::C)", "=SUM(Sheet 2::Table 2::C)"),
            ("=Table 2::2:6", "=Table 2::2:6"),
            (
                "=Sheet 2::Table 2::2006 Class Enrollment",
                "=Sheet 2::Table 2::2006 Class Enrollment",
            ),
            (
                "='R&D ''26'::'Total: all'::A1",
                "='R&D ''26'::'Total: all'::A1",
            ),
            ("=1+'Table 2'::A1#", "=1+Table 2::A1#"),
            ("=Plan 1::A1&\"x::y\"", "=Plan 1::A1&\"x::y\""),
            (
                "=IF(A1,Table 1::A1,Table 2::2006)",
                "=IF(A1,Table 1::A1,Table 2::'2006')",
            ),
            // A header that a sign and a digit would make a number (found by
            // the fuzz test).
            ("=D(Net price:11E+.1;1)", "=D(Net price:'11E'+0.1,1)"),
        ] {
            let formula = Formula::parse(text).unwrap_or_else(|e| panic!("{text}: {e:?}"));
            assert_eq!(formula.to_string(), read, "{text}");
            assert_eq!(Formula::parse(read).as_ref(), Ok(&formula), "{read}");
        }
        for text in [
            "=Table 2::",
            "=Table 2::SUM(A1)",
            "=::A1",
            "=A::B::C::D1",
            "=A1 B2",
            "=1 2",
        ] {
            assert!(Formula::parse(text).is_err(), "{text}");
        }
    }

    /// T108 (T108-references AC-1, AC-13): they move with their table, and
    /// those of another table with the other one.
    #[test]
    fn t108_lines_and_other_tables_move() {
        let of = |text: &str| Formula::parse(text).unwrap();
        let formula = of("=SUM(B:$C)+SUM(2:$3)+Table 2::B2+B2");
        assert_eq!(
            formula.moved(1, 1).to_string(),
            "=SUM(C:$C)+SUM(3:$3)+Table 2::C3+C3"
        );
        assert_eq!(
            formula.moved(0, -2).to_string(),
            "=SUM(B:$C)+SUM(#REF!)+#REF!+#REF!"
        );
        assert_eq!(
            formula.shifted(Axis::Columns, 1, 2).to_string(),
            "=SUM(D:$E)+SUM(2:$3)+Table 2::B2+D2"
        );
        assert_eq!(
            formula.shifted(Axis::Rows, 1, -1).to_string(),
            "=SUM(B:$C)+SUM(2:$2)+Table 2::B2+#REF!"
        );
        let other = |name: &TableName| name.table == "Table 2";
        let changed = |formula: &Formula| formula.shifted(Axis::Rows, 1, -1);
        assert_eq!(
            formula.changed_in(&other, &changed).to_string(),
            "=SUM(B:$C)+SUM(2:$3)+#REF!+B2"
        );
        let changed = |formula: &Formula| formula.shifted(Axis::Rows, 0, 1);
        assert_eq!(
            formula.changed_in(&other, &changed).to_string(),
            "=SUM(B:$C)+SUM(2:$3)+Table 2::B3+B2"
        );
    }
}
