// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The functions that take or give arrays, and those that a formula makes
//! with LET and LAMBDA (T107).

use super::*;
use crate::eval::{Bound, Lambda, MAX_RANGE};

/// What a function that gives an array gives.
type Array<'a> = Result<Arg<'a>>;

/// An argument as the values it has; an error in place of them is that of
/// the function.
fn list<'a>(e: &Eval<'a>, x: &Expr) -> Array<'a> {
    match e.arg(x) {
        Arg::Scalar(Value::Error(err)) => Err(err),
        arg => Ok(arg),
    }
}

/// A value of an array made from another: an empty cell gives 0.
fn kept(e: &Eval<'_>, value: &Value) -> Value {
    match value {
        Value::Empty => Value::Number(0.0),
        v => e.copied(v),
    }
}

/// An array of a size, with the value of each place.
fn built<'a>(
    e: &Eval<'a>,
    (rows, cols): (usize, usize),
    mut value: impl FnMut(usize, usize) -> Value,
) -> Array<'a> {
    e.room(rows, cols)?;
    let mut values = Vec::with_capacity(rows * cols);
    for r in 0..rows {
        for c in 0..cols {
            values.push(value(r, c));
        }
    }
    Ok(e.array(values, cols))
}

/// The rows and the columns of an array that go in another, by their
/// places.
fn picked<'a>(e: &Eval<'a>, from: &Arg<'a>, rows: &[usize], cols: &[usize]) -> Array<'a> {
    let at = |list: &[usize], i: usize| list.get(i).copied().unwrap_or(usize::MAX);
    built(e, (rows.len(), cols.len()), |r, c| {
        kept(e, from.at(at(rows, r), at(cols, c)))
    })
}

/// An argument that is true or false, and false when it is left out.
fn flag(e: &Eval<'_>, a: &[Expr], i: usize) -> Result<bool> {
    match a.get(i) {
        None | Some(Expr::Omitted) => Ok(false),
        Some(x) => boolean(e, x),
    }
}

/// How many rows or columns an argument asks for, at least one.
fn size(e: &Eval<'_>, a: &[Expr], i: usize, or: usize) -> Result<usize> {
    let n = whole(optional(e, a, i, or as f64)?)?;
    usize::try_from(n)
        .ok()
        .filter(|n| *n > 0)
        .ok_or(ErrorKind::Value)
}

/// Which way SORT goes: up, or down with -1.
fn goes_down(e: &Eval<'_>, x: Option<&Expr>) -> Result<bool> {
    let order = match x {
        None | Some(Expr::Omitted) => 1.0,
        Some(x) => num(e, x)?,
    };
    match order {
        1.0 => Ok(false),
        -1.0 => Ok(true),
        _ => Err(ErrorKind::Value),
    }
}

/// A value to sort by: numbers before text, text before true and false,
/// errors after them and what is empty at the end.
struct SortKey {
    rank: u8,
    number: f64,
    text: (String, String),
}

impl SortKey {
    fn of(value: &Value) -> Self {
        let (rank, number, text) = match value {
            Value::Number(n) | Value::Date(n) | Value::Duration(n) => (0, *n, Default::default()),
            Value::Text(t) => (1, 0.0, crate::text_key(t)),
            Value::Bool(b) => (2, f64::from(u8::from(*b)), Default::default()),
            Value::Error(_) => (3, 0.0, Default::default()),
            Value::Empty => (4, 0.0, Default::default()),
        };
        Self { rank, number, text }
    }

    fn compare(&self, other: &Self, down: bool) -> Ordering {
        // What is empty stays at the end either way.
        if (self.rank == 4) != (other.rank == 4) {
            return self.rank.cmp(&other.rank);
        }
        let order = self
            .rank
            .cmp(&other.rank)
            .then(self.number.total_cmp(&other.number))
            .then_with(|| self.text.cmp(&other.text));
        if down { order.reverse() } else { order }
    }
}

/// The places of some lines in the order of their values: each list has a
/// value for each line, and goes up, or down.
fn in_order(e: &Eval<'_>, len: usize, by: &[(Vec<&Value>, bool)]) -> Result<Vec<usize>> {
    let text = |v: &&Value| match v {
        Value::Text(t) => t.len() as u64,
        _ => 0,
    };
    let texts: u64 = by.iter().flat_map(|(v, _)| v.iter().map(text)).sum();
    let steps = u64::from(usize::BITS - len.leading_zeros());
    if !e.context.spend((texts + (len * by.len()) as u64) * steps) {
        return Err(ErrorKind::Value);
    }
    let keys: Vec<(Vec<SortKey>, bool)> = by
        .iter()
        .map(|(values, down)| (values.iter().map(|v| SortKey::of(v)).collect(), *down))
        .collect();
    let mut places: Vec<usize> = (0..len).collect();
    places.sort_by(|a, b| {
        let mut orders = keys
            .iter()
            .filter_map(|(keys, down)| Some(keys.get(*a)?.compare(keys.get(*b)?, *down)));
        orders.find(|o| o.is_ne()).unwrap_or(Ordering::Equal)
    });
    Ok(places)
}

/// What the arguments of TAKE and DROP leave of so many rows or columns,
/// from the start or, below 0, from the end.
fn ends(e: &Eval<'_>, x: Option<&Expr>, len: usize, take: bool) -> Result<Vec<usize>> {
    let n = match x {
        None | Some(Expr::Omitted) => return Ok((0..len).collect()),
        Some(x) => int(e, x)?,
    };
    let count = usize::try_from(n.unsigned_abs())
        .unwrap_or(usize::MAX)
        .min(len);
    let from_start = n > 0;
    let range = match (take, from_start) {
        (true, true) => 0..count,
        (true, false) => len - count..len,
        (false, true) => count..len,
        (false, false) => 0..len - count,
    };
    if range.is_empty() {
        return Err(ErrorKind::Value);
    }
    Ok(range.collect())
}

fn taken<'a>(e: &Eval<'a>, a: &[Expr], take: bool) -> Array<'a> {
    count(a, 2, 3)?;
    let from = list(e, at(a, 0)?)?;
    let (rows, cols) = from.shape();
    let rows = ends(e, a.get(1), rows, take)?;
    let cols = ends(e, a.get(2), cols, take)?;
    picked(e, &from, &rows, &cols)
}

/// The places that the arguments of CHOOSEROWS and CHOOSECOLS name, from 1
/// or, from the end, from -1.
fn chosen_places(e: &Eval<'_>, a: &[Expr], len: usize) -> Result<Vec<usize>> {
    let mut out = Vec::new();
    if a.len() < 2 {
        return Err(ErrorKind::Value);
    }
    for x in a.get(1..).unwrap_or_default() {
        for v in list(e, x)?.values() {
            let n = whole(e.number_of(v)?)?;
            let i = usize::try_from(n.unsigned_abs()).unwrap_or(usize::MAX);
            if i == 0 || i > len {
                return Err(ErrorKind::Value);
            }
            out.push(if n > 0 { i - 1 } else { len - i });
        }
    }
    Ok(out)
}

/// Arrays beside each other, or one under the other.
fn stacked<'a>(e: &Eval<'a>, a: &[Expr], across: bool) -> Array<'a> {
    let mut parts: Vec<Arg<'a>> = Vec::with_capacity(a.len());
    let mut values = 0;
    for x in a {
        let part = e.arg(x);
        values += part.shape().0 * part.shape().1;
        if values as u64 > MAX_RANGE {
            return Err(ErrorKind::Number);
        }
        parts.push(part);
    }
    // As the lines of an array go: columns across, and rows down.
    let shape = |part: &Arg<'a>| match (part.shape(), across) {
        ((rows, cols), true) => (cols, rows),
        (shape, false) => shape,
    };
    let lines: usize = parts.iter().map(|p| shape(p).0).sum();
    let length = parts.iter().map(|p| shape(p).1).max().unwrap_or(0);
    // The part that each line is of, and its place there.
    let of: Vec<(&Arg<'a>, usize)> = parts
        .iter()
        .flat_map(|p| (0..shape(p).0).map(move |i| (p, i)))
        .collect();
    let value = |line: usize, i: usize| match of.get(line) {
        Some((part, at)) if i < shape(part).1 => {
            let (r, c) = if across { (i, *at) } else { (*at, i) };
            kept(e, part.at(r, c))
        }
        _ => Value::Error(ErrorKind::NotAvailable),
    };
    if across {
        built(e, (length, lines), |r, c| value(c, r))
    } else {
        built(e, (lines, length), value)
    }
}

/// The values of an array in one line, by rows or by columns, without
/// those that TOCOL is told to leave out.
fn in_line<'a>(e: &Eval<'a>, a: &[Expr], as_row: bool) -> Array<'a> {
    count(a, 1, 3)?;
    let from = list(e, at(a, 0)?)?;
    let ignored = optional(e, a, 1, 0.0)?;
    if ![0.0, 1.0, 2.0, 3.0].contains(&ignored) {
        return Err(ErrorKind::Value);
    }
    let (blanks, errors) = (ignored == 1.0 || ignored == 3.0, ignored >= 2.0);
    let (rows, cols) = from.shape();
    let by_cols = flag(e, a, 2)?;
    let place = |i: usize| match by_cols {
        true => (i % rows, i / rows),
        false => (i / cols, i % cols),
    };
    let places: Vec<(usize, usize)> = (0..rows * cols)
        .map(place)
        .filter(|(r, c)| match from.at(*r, *c) {
            Value::Empty => !blanks,
            Value::Error(_) => !errors,
            _ => true,
        })
        .collect();
    let shape = if as_row {
        (1, places.len())
    } else {
        (places.len(), 1)
    };
    built(e, shape, |r, c| {
        let (r, c) = places.get(r.max(c)).copied().unwrap_or_default();
        kept(e, from.at(r, c))
    })
}

/// What fills the places that an array has no value for: an error when it
/// is not given.
fn padding(e: &Eval<'_>, x: Option<&Expr>) -> Value {
    match x {
        None | Some(Expr::Omitted) => Value::Error(ErrorKind::NotAvailable),
        Some(x) => e.scalar(x),
    }
}

/// The values of one line in lines of a length.
fn wrapped<'a>(e: &Eval<'a>, a: &[Expr], in_rows: bool) -> Array<'a> {
    count(a, 2, 3)?;
    let from = list(e, at(a, 0)?)?;
    let length = size(e, a, 1, 1)?;
    let pad = padding(e, a.get(2));
    let (rows, cols) = from.shape();
    if rows > 1 && cols > 1 {
        return Err(ErrorKind::Value);
    }
    let values = from.values();
    let length = length.min(values.len());
    let lines = values.len().div_ceil(length);
    let shape = if in_rows {
        (lines, length)
    } else {
        (length, lines)
    };
    built(e, shape, |r, c| {
        let i = if in_rows {
            r * length + c
        } else {
            c * length + r
        };
        values.get(i).map_or_else(|| e.copied(&pad), |v| kept(e, v))
    })
}

/// What makes two values of UNIQUE the same: a text in any case.
type Same = (Option<Key>, Option<ErrorKind>);

/// What a function of LAMBDA is given a part of at a time.
struct Source<'a>(Bound<'a>);

impl<'a> Source<'a> {
    fn of(e: &Eval<'a>, x: &Expr) -> Result<Self> {
        match e.meaning(x)? {
            Bound::Value(Arg::Scalar(Value::Error(err))) => Err(err),
            bound @ (Bound::Cells(_) | Bound::Value(_)) => Ok(Self(bound)),
            Bound::Omitted | Bound::Function(_) => Err(ErrorKind::Value),
        }
    }

    fn shape(&self) -> (usize, usize) {
        match &self.0 {
            Bound::Cells(area) => area.shape(),
            Bound::Value(arg) => arg.shape(),
            _ => (0, 0),
        }
    }

    /// A part of it: of cells, it is their reference.
    fn part(&self, e: &Eval<'a>, at: (usize, usize), size: (usize, usize)) -> Result<Bound<'a>> {
        Ok(match &self.0 {
            Bound::Cells(area) => match area.part(at, size) {
                Some(part) => Bound::Cells(part),
                None => Bound::Value(Arg::Scalar(Value::Error(ErrorKind::NotAvailable))),
            },
            Bound::Value(arg) if size == (1, 1) => {
                let (rows, cols) = arg.shape();
                let inside = at.0 < rows && at.1 < cols;
                Bound::Value(Arg::Scalar(match inside {
                    true => e.copied(arg.at(at.0, at.1)),
                    false => Value::Error(ErrorKind::NotAvailable),
                }))
            }
            Bound::Value(arg) => {
                Bound::Value(built(e, size, |r, c| e.copied(arg.at(at.0 + r, at.1 + c)))?)
            }
            _ => return Err(ErrorKind::Value),
        })
    }
}

/// The function that the last argument is.
fn last_lambda<'x>(e: &Eval<'_>, a: &'x [Expr], min: usize) -> Result<(Lambda, &'x [Expr])> {
    let (last, first) = a.split_last().ok_or(ErrorKind::Value)?;
    if first.len() < min {
        return Err(ErrorKind::Value);
    }
    Ok((e.lambda(last).ok_or(ErrorKind::Value)??, first))
}

/// The one value that a function of LAMBDA gives for a place of an array.
fn one(e: &Eval<'_>, given: Arg<'_>) -> Value {
    if given.is_one() {
        kept(e, given.at(0, 0))
    } else {
        Value::Error(ErrorKind::Value)
    }
}

/// An array of what a function gives for each row, or for each column.
fn by_line<'a>(e: &Eval<'a>, a: &[Expr], rows: bool) -> Array<'a> {
    count(a, 2, 2)?;
    let (lambda, _) = last_lambda(e, a, 1)?;
    let source = Source::of(e, at(a, 0)?)?;
    let (height, width) = source.shape();
    let mut values = Vec::new();
    let lines = if rows { height } else { width };
    e.room(lines, 1)?;
    for i in 0..lines {
        let part = match rows {
            true => source.part(e, (i, 0), (1, width))?,
            false => source.part(e, (0, i), (height, 1))?,
        };
        values.push(one(e, e.apply(&lambda, vec![part])));
    }
    Ok(e.array(values, if rows { 1 } else { lines }))
}

/// What REDUCE gives, with what SCAN gives on the way.
fn accumulated<'a>(e: &Eval<'a>, a: &[Expr], each: &mut Vec<Value>) -> Result<(Arg<'a>, usize)> {
    count(a, 3, 3)?;
    let (lambda, _) = last_lambda(e, a, 2)?;
    let mut so_far = match at(a, 0)? {
        Expr::Omitted => Bound::Omitted,
        x => e.meaning(x)?,
    };
    let source = Source::of(e, at(a, 1)?)?;
    let (rows, cols) = source.shape();
    let mut out = Arg::Scalar(Value::Empty);
    for i in 0..rows * cols {
        let value = source.part(e, (i / cols, i % cols), (1, 1))?;
        out = e.apply(&lambda, vec![so_far, value]);
        each.push(if out.is_one() {
            kept(e, out.at(0, 0))
        } else {
            Value::Error(ErrorKind::Value)
        });
        // The values of cells are taken from them once.
        so_far = Bound::Value(match out.is_one() {
            true => Arg::Scalar(e.copied(out.at(0, 0))),
            false => match &out {
                Arg::Array { .. } => out.clone(),
                many => {
                    let (rows, cols) = many.shape();
                    built(e, (rows, cols), |r, c| e.copied(many.at(r, c)))?
                }
            },
        });
    }
    Ok((out, cols))
}

/// The straight line, or the plane of more sets of x, nearest to some
/// points: what LINEST gives, by rows.
///
/// The columns of x, after one of ones for the constant, are made
/// perpendicular to each other one by one, and y is taken apart by them.
fn best_fit(
    e: &Eval<'_>,
    y: &[f64],
    sets: &[Vec<f64>],
    constant: bool,
    more: bool,
) -> Result<Vec<Vec<Value>>> {
    let n = y.len();
    let terms = sets.len() + usize::from(constant);
    if n == 0 || terms > n {
        return Err(ErrorKind::Value);
    }
    if !e
        .context
        .spend((n as u64).saturating_mul((terms * terms + 1) as u64))
    {
        return Err(ErrorKind::Value);
    }
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let mut columns: Vec<Vec<f64>> = constant.then(|| vec![1.0; n]).into_iter().collect();
    columns.extend(sets.iter().cloned());
    // The square matrix that gives the columns back from those that are
    // perpendicular and of length 1, by columns.
    let mut upper: Vec<Vec<f64>> = Vec::new();
    let mut across: Vec<Vec<f64>> = Vec::new();
    for column in &columns {
        let length = dot(column, column).sqrt();
        let mut left = column.clone();
        let mut parts = vec![0.0; across.len()];
        // Twice, as the first time leaves what rounding lost.
        for _ in 0..2 {
            for (unit, part) in across.iter().zip(&mut parts) {
                let along = dot(unit, &left);
                *part += along;
                left.iter_mut().zip(unit).for_each(|(l, u)| *l -= along * u);
            }
        }
        let rest = dot(&left, &left).sqrt();
        // A set made of others adds nothing.
        let adds = rest > length * 1e-12;
        if adds {
            left.iter_mut().for_each(|l| *l /= rest);
        } else {
            left.iter_mut().for_each(|l| *l = 0.0);
        }
        parts.push(if adds { rest } else { 0.0 });
        upper.push(parts);
        across.push(left);
    }
    let mut residual = y.to_vec();
    let mut along: Vec<f64> = Vec::new();
    for unit in &across {
        let part = dot(unit, &residual);
        residual
            .iter_mut()
            .zip(unit)
            .for_each(|(r, u)| *r -= part * u);
        along.push(part);
    }
    // From the last one back: x of upper * x = b.
    let element = |row: usize, col: usize| {
        let column = upper.get(col);
        column.and_then(|c| c.get(row)).copied().unwrap_or(0.0)
    };
    let solved = |b: &[f64]| {
        let mut x = vec![0.0; terms];
        for row in (0..terms).rev() {
            let known: f64 = (row + 1..terms)
                .map(|col| element(row, col) * x.get(col).copied().unwrap_or(0.0))
                .sum();
            let own = element(row, row);
            if own != 0.0
                && let (Some(x), Some(b)) = (x.get_mut(row), b.get(row))
            {
                *x = (b - known) / own;
            }
        }
        x
    };
    let factors = solved(&along);
    let used = (0..terms).filter(|i| element(*i, *i) != 0.0).count();
    let number = |n: f64| match n.is_finite() {
        true => Value::Number(significant(n)),
        false => Value::Error(ErrorKind::Number),
    };
    // The last set first, and the constant at the end.
    let ordered = |of: &[f64], without: Value| {
        let from = usize::from(constant);
        let sets = of.get(from..).unwrap_or_default().iter().rev();
        let mut row: Vec<Value> = sets.map(|n| number(*n)).collect();
        row.push(match of.first().filter(|_| constant) {
            Some(n) => number(*n),
            None => without,
        });
        row
    };
    let mut rows = vec![ordered(&factors, Value::Number(0.0))];
    if !more {
        return Ok(rows);
    }
    let left = dot(&residual, &residual);
    let middle = if constant {
        y.iter().sum::<f64>() / n as f64
    } else {
        0.0
    };
    let total: f64 = y.iter().map(|y| (y - middle).powi(2)).sum();
    let explained = (total - left).max(0.0);
    let freedom = (n - used) as f64;
    let error = (left / freedom).sqrt();
    // The rows of the inverse of the matrix, squared and added.
    let mut spreads = vec![0.0; terms];
    for col in 0..terms {
        let unit: Vec<f64> = (0..terms).map(|i| f64::from(u8::from(i == col))).collect();
        if element(col, col) != 0.0 {
            let part = solved(&unit);
            spreads.iter_mut().zip(part).for_each(|(s, p)| *s += p * p);
        }
    }
    let errors: Vec<f64> = spreads.iter().map(|s| error * s.sqrt()).collect();
    rows.push(ordered(&errors, Value::Error(ErrorKind::NotAvailable)));
    let of_sets = (used as f64 - f64::from(u8::from(constant))).max(0.0);
    let pairs = [
        (number(explained / total), number(error)),
        (
            number((explained / of_sets) / (left / freedom)),
            Value::Number(freedom),
        ),
        (number(explained), number(left)),
    ];
    for (a, b) in pairs {
        let mut row = vec![a, b];
        // Numbers 16.0 shows an error in the places that are left (D-206).
        row.resize(sets.len() + 1, Value::Error(ErrorKind::NotAvailable));
        row.truncate(sets.len() + 1);
        rows.push(row);
    }
    Ok(rows)
}

/// The numbers of an argument of LINEST, all of them.
fn all_numbers(arg: &Arg<'_>) -> Result<Vec<f64>> {
    let number = |v: &Value| match v {
        Value::Number(n) | Value::Date(n) | Value::Duration(n) => Ok(*n),
        Value::Error(err) => Err(*err),
        _ => Err(ErrorKind::Value),
    };
    arg.values().into_iter().map(number).collect()
}

/// The matrix that undoes another.
fn inverse(e: &Eval<'_>, matrix: &[Vec<f64>]) -> Result<Vec<Vec<f64>>> {
    let n = matrix.len();
    if matrix.iter().any(|row| row.len() != n) {
        return Err(ErrorKind::Value);
    }
    if !e.context.spend((n as u64).saturating_pow(3)) {
        return Err(ErrorKind::Value);
    }
    // The matrix with that of ones beside it: what makes ones of the first
    // makes the inverse of the second.
    let ones = |i: usize| (0..n).map(move |j| f64::from(u8::from(i == j)));
    let mut rows: Vec<Vec<f64>> = matrix
        .iter()
        .enumerate()
        .map(|(i, row)| row.iter().copied().chain(ones(i)).collect())
        .collect();
    let largest = matrix.iter().flatten().fold(0.0_f64, |m, x| m.max(x.abs()));
    for col in 0..n {
        let of = |row: &[f64]| row.get(col).copied().unwrap_or(0.0);
        let pivot = (col..n)
            .max_by(|a, b| {
                let size = |i: &usize| rows.get(*i).map_or(0.0, |r| of(r).abs());
                size(a).total_cmp(&size(b))
            })
            .ok_or(ErrorKind::Number)?;
        rows.swap(col, pivot);
        let mut own = rows.get(col).cloned().ok_or(ErrorKind::Number)?;
        let by = of(&own);
        if by.abs() <= largest * 1e-14 {
            return Err(ErrorKind::Number);
        }
        own.iter_mut().for_each(|x| *x /= by);
        for (i, row) in rows.iter_mut().enumerate() {
            let times = of(row);
            if i != col && times != 0.0 {
                row.iter_mut().zip(&own).for_each(|(x, o)| *x -= times * o);
            }
        }
        if let Some(row) = rows.get_mut(col) {
            *row = own;
        }
    }
    let right = |row: Vec<f64>| row.into_iter().skip(n).collect();
    Ok(rows.into_iter().map(right).collect())
}

/// An array of a matrix.
fn of_matrix<'a>(e: &Eval<'a>, rows: &[Vec<f64>]) -> Array<'a> {
    let cols = rows.first().map_or(0, Vec::len);
    built(e, (rows.len(), cols), |r, c| {
        let n = rows.get(r).and_then(|row| row.get(c)).copied();
        match n.filter(|n| n.is_finite()) {
            Some(n) => Value::Number(significant(n)),
            None => Value::Error(ErrorKind::Number),
        }
    })
}

/// The parts of a text between delimiters.
fn split<'t>(text: &'t str, delimiters: &[String], any_case: bool) -> Vec<&'t str> {
    let mut out = Vec::new();
    let mut from = 0;
    let mut at = 0;
    while let Some(rest) = text.get(at..).filter(|r| !r.is_empty()) {
        // The longest one that starts here.
        let met = delimiters.iter().filter_map(|d| starts(rest, d, any_case));
        if let Some(len) = met.max() {
            out.extend(text.get(from..at));
            at += len;
            from = at;
        } else {
            at += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    out.extend(text.get(from..));
    out
}

/// How many bytes of a text a delimiter takes at its start.
fn starts(text: &str, delimiter: &str, any_case: bool) -> Option<usize> {
    if !any_case {
        return text.starts_with(delimiter).then_some(delimiter.len());
    }
    let mut len = 0;
    let mut chars = text.chars();
    for wanted in delimiter.chars() {
        let c = chars.next()?;
        if matching::folded(c) != matching::folded(wanted) {
            return None;
        }
        len += c.len_utf8();
    }
    Some(len)
}

/// The delimiters that an argument of TEXTSPLIT gives.
fn delimiters(e: &Eval<'_>, x: Option<&Expr>) -> Result<Vec<String>> {
    let Some(x) = x.filter(|x| !matches!(x, Expr::Omitted)) else {
        return Ok(Vec::new());
    };
    let texts: Result<Vec<String>> = list(e, x)?.values().iter().map(|v| e.text_of(v)).collect();
    Ok(texts?.into_iter().filter(|t| !t.is_empty()).collect())
}

/// The functions.
pub(super) static ARRAYS: &[FunctionInfo] = &[
    f!(
        array "BYCOL",
        "logical",
        "BYCOL(array, LAMBDA(column, calculation))",
        "What a function gives for each column of an array.",
        |e, a| by_line(e, a, false)
    ),
    f!(
        array "BYROW",
        "logical",
        "BYROW(array, LAMBDA(row, calculation))",
        "What a function gives for each row of an array.",
        |e, a| by_line(e, a, true)
    ),
    f!(
        array "CHOOSECOLS",
        "lookup",
        "CHOOSECOLS(array, column, ...)",
        "Some columns of an array, from -1 for the last one back.",
        |e, a| {
            let from = list(e, at(a, 0)?)?;
            let (rows, cols) = from.shape();
            let cols = chosen_places(e, a, cols)?;
            picked(e, &from, &(0..rows).collect::<Vec<_>>(), &cols)
        }
    ),
    f!(
        array "CHOOSEROWS",
        "lookup",
        "CHOOSEROWS(array, row, ...)",
        "Some rows of an array, from -1 for the last one back.",
        |e, a| {
            let from = list(e, at(a, 0)?)?;
            let (rows, cols) = from.shape();
            let rows = chosen_places(e, a, rows)?;
            picked(e, &from, &rows, &(0..cols).collect::<Vec<_>>())
        }
    ),
    f!(
        array "DROP",
        "lookup",
        "DROP(array, rows, [columns])",
        "An array without its first rows or columns, or without the last ones with a number below 0.",
        |e, a| taken(e, a, false)
    ),
    f!(
        array "EXPAND",
        "lookup",
        "EXPAND(array, rows, [columns], [pad-with])",
        "An array with more rows or columns, filled with a value.",
        |e, a| {
            count(a, 2, 4)?;
            let from = list(e, at(a, 0)?)?;
            let (rows, cols) = from.shape();
            let to = (size(e, a, 1, rows)?, size(e, a, 2, cols)?);
            if to.0 < rows || to.1 < cols {
                return Err(ErrorKind::Value);
            }
            let pad = padding(e, a.get(3));
            built(e, to, |r, c| {
                if r < rows && c < cols {
                    kept(e, from.at(r, c))
                } else {
                    e.copied(&pad)
                }
            })
        }
    ),
    f!(
        array "FILTER",
        "lookup",
        "FILTER(array, test-array, [if-empty])",
        "The rows or columns of an array that meet a condition.",
        |e, a| {
            count(a, 2, 3)?;
            let from = list(e, at(a, 0)?)?;
            let test = list(e, at(a, 1)?)?;
            let (rows, cols) = from.shape();
            let by_rows = match test.shape() {
                (n, 1) if n == rows => true,
                (1, n) if n == cols => false,
                _ => return Err(ErrorKind::Value),
            };
            let mut met = Vec::new();
            for (i, v) in test.values().into_iter().enumerate() {
                if v.to_bool()? {
                    met.push(i);
                }
            }
            match (met.is_empty(), a.get(2)) {
                (true, None | Some(Expr::Omitted)) => Err(ErrorKind::NotAvailable),
                (true, Some(x)) => Ok(e.arg(x)),
                _ if by_rows => picked(e, &from, &met, &(0..cols).collect::<Vec<_>>()),
                _ => picked(e, &from, &(0..rows).collect::<Vec<_>>(), &met),
            }
        }
    ),
    f!(
        array "FREQUENCY",
        "statistical",
        "FREQUENCY(data-values, interval-values)",
        "How many values are in each interval, and how many are above the last.",
        |e, a| {
            count(a, 2, 2)?;
            let data = numbers(e, a.get(..1).unwrap_or_default())?;
            let limits = numbers(e, a.get(1..).unwrap_or_default())?;
            let mut order: Vec<(f64, usize)> =
                limits.iter().copied().enumerate().map(|(i, n)| (n, i)).collect();
            order.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut found = vec![0_u32; limits.len() + 1];
            for n in data {
                let i = order.partition_point(|(limit, _)| *limit < n);
                let place = order.get(i).map_or(limits.len(), |(_, place)| *place);
                if let Some(count) = found.get_mut(place) {
                    *count += 1;
                }
            }
            built(e, (found.len(), 1), |r, _| {
                Value::Number(f64::from(found.get(r).copied().unwrap_or(0)))
            })
        }
    ),
    f!(
        array "HSTACK",
        "lookup",
        "HSTACK(array, ...)",
        "Arrays beside each other.",
        |e, a| stacked(e, a, true)
    ),
    f!(
        "ISOMITTED",
        "logical",
        "ISOMITTED(parameter)",
        "Whether a parameter of a LAMBDA function was given no value.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            match at(a, 0)? {
                Expr::Name(name) => Ok(Value::Bool(matches!(e.bound(name), Some(Bound::Omitted)))),
                _ => Err(ErrorKind::Value),
            }
        }
    ),
    f!(
        "LAMBDA",
        "logical",
        "LAMBDA(parameter, ..., calculation)",
        "A function made in the formula, for functions such as MAP and LAMBDA.APPLY.",
        // By itself in a cell it gives no value.
        |_: &Eval<'_>, _: &[Expr]| Err(ErrorKind::Value)
    ),
    f!(
        array "LAMBDA.APPLY",
        "logical",
        "LAMBDA.APPLY(value, ..., LAMBDA(parameter, ..., calculation))",
        "What a function made in the formula gives for some values.",
        |e, a| {
            let (lambda, given) = last_lambda(e, a, 0)?;
            let values: Result<Vec<Bound<'_>>> = given
                .iter()
                .map(|x| match x {
                    Expr::Omitted => Ok(Bound::Omitted),
                    x => e.meaning(x),
                })
                .collect();
            Ok(e.apply(&lambda, values?))
        }
    ),
    f!(
        array "LET",
        "logical",
        "LET(name, value, ..., calculation)",
        "What a calculation gives with names for some values.",
        |e, a| {
            // Up to 126 names.
            count(a, 3, 253)?;
            let (calculation, names) = a.split_last().ok_or(ErrorKind::Value)?;
            if !names.len().is_multiple_of(2) {
                return Err(ErrorKind::Value);
            }
            e.within(|| {
                for pair in names.chunks(2) {
                    let value = e.meaning(at(pair, 1)?)?;
                    e.bind(at(pair, 0)?, value)?;
                }
                Ok(e.arg(calculation))
            })
        }
    ),
    f!(
        array "LINEST",
        "statistical",
        "LINEST(known-y-values, [known-x-values], [nonzero-y-intercept], [more-stats])",
        "The slope and the constant of the line nearest to some points, with its statistics.",
        |e, a| {
            count(a, 1, 4)?;
            let y = list(e, at(a, 0)?)?;
            let constant = match a.get(2) {
                None | Some(Expr::Omitted) => true,
                Some(x) => boolean(e, x)?,
            };
            let more = flag(e, a, 3)?;
            let values = all_numbers(&y)?;
            let sets = match a.get(1) {
                None | Some(Expr::Omitted) => {
                    vec![(1..=values.len()).map(|i| i as f64).collect()]
                }
                Some(x) => {
                    let x = list(e, x)?;
                    let all = all_numbers(&x)?;
                    let (rows, cols) = x.shape();
                    let set = |i: usize, by_cols: bool| match by_cols {
                        true => all.iter().copied().skip(i).step_by(cols).collect(),
                        false => all.iter().copied().skip(i * cols).take(cols).collect(),
                    };
                    match y.shape() {
                        shape if shape == (rows, cols) => vec![all],
                        (n, 1) if n == rows => (0..cols).map(|i| set(i, true)).collect(),
                        (1, n) if n == cols => (0..rows).map(|i| set(i, false)).collect(),
                        _ => return Err(ErrorKind::Reference),
                    }
                }
            };
            let rows = best_fit(e, &values, &sets, constant, more)?;
            built(e, (rows.len(), sets.len() + 1), |r, c| {
                rows.get(r).and_then(|row| row.get(c)).cloned().unwrap_or_default()
            })
        }
    ),
    f!(
        array "MAKEARRAY",
        "logical",
        "MAKEARRAY(rows, columns, LAMBDA(row, column, calculation))",
        "An array of what a function gives for each row and column.",
        |e, a| {
            count(a, 3, 3)?;
            let (lambda, _) = last_lambda(e, a, 2)?;
            let shape = (size(e, a, 0, 1)?, size(e, a, 1, 1)?);
            let place = |n: usize| Bound::Value(Arg::Scalar(Value::Number((n + 1) as f64)));
            built(e, shape, |r, c| one(e, e.apply(&lambda, vec![place(r), place(c)])))
        }
    ),
    f!(
        array "MAP",
        "logical",
        "MAP(array, ..., LAMBDA(value, ..., calculation))",
        "What a function gives for each value of an array, or of several at the same places.",
        |e, a| {
            let (lambda, arrays) = last_lambda(e, a, 1)?;
            let sources: Result<Vec<Source<'_>>> =
                arrays.iter().map(|x| Source::of(e, x)).collect();
            let sources = sources?;
            let rows = sources.iter().map(|s| s.shape().0).max().unwrap_or(0);
            let cols = sources.iter().map(|s| s.shape().1).max().unwrap_or(0);
            built(e, (rows, cols), |r, c| {
                let parts: Result<Vec<Bound<'_>>> =
                    sources.iter().map(|s| s.part(e, (r, c), (1, 1))).collect();
                match parts {
                    Ok(parts) => one(e, e.apply(&lambda, parts)),
                    Err(err) => Value::Error(err),
                }
            })
        }
    ),
    f!(
        array "MINVERSE",
        "numeric",
        "MINVERSE(matrix)",
        "The inverse of a square matrix.",
        |e, a| {
            count(a, 1, 1)?;
            of_matrix(e, &inverse(e, &numeric::matrix(e, at(a, 0)?)?)?)
        }
    ),
    f!(
        array "MMULT",
        "numeric",
        "MMULT(matrix-1, matrix-2)",
        "The product of two matrices.",
        |e, a| {
            count(a, 2, 2)?;
            let first = numeric::matrix(e, at(a, 0)?)?;
            let second = numeric::matrix(e, at(a, 1)?)?;
            let (n, cols) = (second.len(), second.first().map_or(0, Vec::len));
            if first.first().map_or(0, Vec::len) != n {
                return Err(ErrorKind::Value);
            }
            let work = (first.len() * n) as u64 * cols as u64;
            if !e.context.spend(work) {
                return Err(ErrorKind::Value);
            }
            let product: Vec<Vec<f64>> = first
                .iter()
                .map(|row| {
                    let mut out = vec![0.0; cols];
                    for (x, other) in row.iter().zip(&second) {
                        out.iter_mut().zip(other).for_each(|(o, y)| *o += x * y);
                    }
                    out
                })
                .collect();
            of_matrix(e, &product)
        }
    ),
    f!(
        array "MUNIT",
        "numeric",
        "MUNIT(size)",
        "The unit matrix of a size: ones from corner to corner among zeros.",
        |e, a| {
            count(a, 1, 1)?;
            let n = size(e, a, 0, 1)?;
            built(e, (n, n), |r, c| Value::Number(f64::from(u8::from(r == c))))
        }
    ),
    f!(
        array "RANDARRAY",
        "numeric",
        "RANDARRAY([rows], [columns], [min], [max], [whole])",
        "An array of numbers by chance.",
        |e, a| {
            count(a, 0, 5)?;
            let shape = (size(e, a, 0, 1)?, size(e, a, 1, 1)?);
            let (min, max) = (optional(e, a, 2, 0.0)?, optional(e, a, 3, 1.0)?);
            let is_whole = flag(e, a, 4)?;
            let (min, max) = match is_whole {
                true => (whole(min.ceil())? as f64, whole(max.floor())? as f64),
                false => (min, max),
            };
            if min > max {
                return Err(ErrorKind::Value);
            }
            built(e, shape, |_, _| {
                let by = e.context.random();
                Value::Number(match is_whole {
                    true => (min + (by * (max - min + 1.0)).floor()).min(max),
                    false => min + by * (max - min),
                })
            })
        }
    ),
    f!(
        array "REDUCE",
        "logical",
        "REDUCE(initial-value, array, LAMBDA(accumulator, value, calculation))",
        "What a function gives for the values of an array, each with what it gave before.",
        |e, a| Ok(accumulated(e, a, &mut Vec::new())?.0)
    ),
    f!(
        array "SCAN",
        "logical",
        "SCAN(initial-value, array, LAMBDA(accumulator, value, calculation))",
        "An array of what REDUCE has after each value.",
        |e, a| {
            let mut each = Vec::new();
            let (_, cols) = accumulated(e, a, &mut each)?;
            e.room(each.len(), 1)?;
            Ok(e.array(each, cols))
        }
    ),
    f!(
        array "SEQUENCE",
        "numeric",
        "SEQUENCE(rows, [columns], [start], [step])",
        "An array of numbers, each one step after the one before.",
        |e, a| {
            count(a, 1, 4)?;
            let shape = (size(e, a, 0, 1)?, size(e, a, 1, 1)?);
            let start = match a.get(2) {
                None | Some(Expr::Omitted) => Value::Number(1.0),
                Some(x) => quantity(e, &e.scalar(x))?,
            };
            let step = optional(e, a, 3, 1.0)?;
            let (from, kind) = (start.to_number()?, Kind::of(&start).unwrap_or_default());
            built(e, shape, |r, c| {
                kind.value(significant(from + (r * shape.1 + c) as f64 * step))
            })
        }
    ),
    f!(
        array "SORT",
        "lookup",
        "SORT(array, [sort-index], [sort-order], [by-columns])",
        "The rows of an array in the order of one of its columns.",
        |e, a| {
            count(a, 1, 4)?;
            let from = list(e, at(a, 0)?)?;
            let index = size(e, a, 1, 1)? - 1;
            let down = goes_down(e, a.get(2))?;
            let (rows, cols) = from.shape();
            let by_columns = flag(e, a, 3)?;
            let (lines, length) = if by_columns { (cols, rows) } else { (rows, cols) };
            if index >= length {
                return Err(ErrorKind::Value);
            }
            let by = (0..lines).map(|i| match by_columns {
                true => from.at(index, i),
                false => from.at(i, index),
            });
            let order = in_order(e, lines, &[(by.collect(), down)])?;
            let all: Vec<usize> = (0..length).collect();
            match by_columns {
                true => picked(e, &from, &all, &order),
                false => picked(e, &from, &order, &all),
            }
        }
    ),
    f!(
        array "SORTBY",
        "lookup",
        "SORTBY(array, sort-by-array, [sort-order], ...)",
        "The rows of an array in the order of the values of others.",
        |e, a| {
            count(a, 2, 253)?;
            let from = list(e, at(a, 0)?)?;
            let (rows, cols) = from.shape();
            let mut lists = Vec::new();
            for pair in a.get(1..).unwrap_or_default().chunks(2) {
                lists.push((list(e, at(pair, 0)?)?, goes_down(e, pair.get(1))?));
            }
            let shape = lists.first().map_or((0, 0), |(l, _)| l.shape());
            let by_rows = match shape {
                (n, 1) if n == rows => true,
                (1, n) if n == cols => false,
                _ => return Err(ErrorKind::Value),
            };
            if lists.iter().any(|(l, _)| l.shape() != shape) {
                return Err(ErrorKind::Value);
            }
            let by: Vec<_> = lists.iter().map(|(l, down)| (l.values(), *down)).collect();
            let order = in_order(e, shape.0.max(shape.1), &by)?;
            match by_rows {
                true => picked(e, &from, &order, &(0..cols).collect::<Vec<_>>()),
                false => picked(e, &from, &(0..rows).collect::<Vec<_>>(), &order),
            }
        }
    ),
    f!(
        array "TAKE",
        "lookup",
        "TAKE(array, rows, [columns])",
        "The first rows or columns of an array, or the last ones with a number below 0.",
        |e, a| taken(e, a, true)
    ),
    f!(
        array "TEXTSPLIT",
        "text",
        "TEXTSPLIT(string, column-delimiter, [row-delimiter], [ignore-empty], [case-sensitive], [pad-with])",
        "The parts of a text between delimiters, in columns and rows.",
        |e, a| {
            count(a, 2, 6)?;
            let from = text(e, at(a, 0)?)?;
            let by_cols = delimiters(e, a.get(1))?;
            let by_rows = delimiters(e, a.get(2))?;
            if by_cols.is_empty() && by_rows.is_empty() {
                return Err(ErrorKind::Value);
            }
            let ignore = flag(e, a, 3)?;
            // 1 is for any case, whatever the name of the argument says.
            let any_case = flag(e, a, 4)?;
            let tried: usize = by_cols.iter().chain(&by_rows).map(|d| d.len() + 4).sum();
            if !e.context.spend(from.len() as u64 * tried as u64) {
                return Err(ErrorKind::Value);
            }
            let parts = |text, by: &[String]| {
                let mut parts = split(text, by, any_case);
                parts.retain(|p| !ignore || !p.is_empty());
                parts
            };
            let mut rows: Vec<Vec<&str>> =
                parts(from.as_str(), &by_rows).into_iter().map(|row| parts(row, &by_cols)).collect();
            rows.retain(|row| !row.is_empty());
            let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
            let pad = match a.get(5) {
                // An error in Numbers 16.0 too (D-206).
                None | Some(Expr::Omitted) => Value::Error(ErrorKind::NotAvailable),
                Some(x) => e.scalar(x),
            };
            built(e, (rows.len(), cols), |r, c| {
                let part = rows.get(r).and_then(|row| row.get(c));
                part.map_or_else(|| e.copied(&pad), |p| Value::Text((*p).to_owned()))
            })
        }
    ),
    f!(
        array "TOCOL",
        "lookup",
        "TOCOL(array, [ignore], [by-columns])",
        "The values of an array in one column.",
        |e, a| in_line(e, a, false)
    ),
    f!(
        array "TOROW",
        "lookup",
        "TOROW(array, [ignore], [by-columns])",
        "The values of an array in one row.",
        |e, a| in_line(e, a, true)
    ),
    f!(
        array "TRANSPOSE",
        "lookup",
        "TRANSPOSE(array)",
        "An array with its rows as columns.",
        |e, a| {
            count(a, 1, 1)?;
            let from = list(e, at(a, 0)?)?;
            let (rows, cols) = from.shape();
            built(e, (cols, rows), |r, c| kept(e, from.at(c, r)))
        }
    ),
    f!(
        array "UNIQUE",
        "lookup",
        "UNIQUE(array, [by-columns], [exactly-once])",
        "The rows of an array without those that repeat.",
        |e, a| {
            count(a, 1, 3)?;
            let from = list(e, at(a, 0)?)?;
            let (rows, cols) = from.shape();
            let by_columns = flag(e, a, 1)?;
            let once = flag(e, a, 2)?;
            let (lines, length) = if by_columns { (cols, rows) } else { (rows, cols) };
            let mut found: HashMap<Vec<Same>, (usize, usize)> = HashMap::new();
            for line in 0..lines {
                let mut key = Vec::with_capacity(length);
                for i in 0..length {
                    let v = if by_columns { from.at(i, line) } else { from.at(line, i) };
                    let cost = if let Value::Text(t) = v { t.len() } else { 0 };
                    if !e.context.spend(cost as u64 + 4) {
                        return Err(ErrorKind::Value);
                    }
                    let error = if let Value::Error(err) = v { Some(*err) } else { None };
                    key.push((Key::of(v), error));
                }
                found.entry(key).or_insert((line, 0)).1 += 1;
            }
            let mut lines: Vec<usize> = found
                .into_values()
                .filter(|(_, times)| !once || *times == 1)
                .map(|(line, _)| line)
                .collect();
            if lines.is_empty() {
                return Err(ErrorKind::NotAvailable);
            }
            lines.sort_unstable();
            let all: Vec<usize> = (0..length).collect();
            match by_columns {
                true => picked(e, &from, &all, &lines),
                false => picked(e, &from, &lines, &all),
            }
        }
    ),
    f!(
        array "VSTACK",
        "lookup",
        "VSTACK(array, ...)",
        "Arrays one under the other.",
        |e, a| stacked(e, a, false)
    ),
    f!(
        array "WRAPCOLS",
        "lookup",
        "WRAPCOLS(array, count, [pad-with])",
        "The values of a row or a column in columns of a length.",
        |e, a| wrapped(e, a, false)
    ),
    f!(
        array "WRAPROWS",
        "lookup",
        "WRAPROWS(array, count, [pad-with])",
        "The values of a row or a column in rows of a length.",
        |e, a| wrapped(e, a, true)
    ),
];
