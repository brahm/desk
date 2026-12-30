// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The functions that take or give references: the cells themselves, and
//! not only their values (T107).

use super::*;
use crate::eval::Cells;
use crate::eval::{TABLE_COLUMNS, table_start};
use crate::parse::{Axis, CellRef, Formula};

/// The rows and the columns that INDEX names in a range: where they start
/// and how many there are.
type Part = ((usize, usize), (usize, usize));

/// The part of a range of a shape that the arguments of INDEX name. With
/// no column, a list of one row goes by its columns, and a range gives the
/// whole row.
fn indexed(e: &Eval<'_>, a: &[Expr], (rows, cols): (usize, usize)) -> Result<Part> {
    let given = |i: usize| match a.get(i) {
        None | Some(Expr::Omitted) => Ok(None),
        Some(x) => {
            let n = usize::try_from(int(e, x)?).map_err(|_| ErrorKind::Reference)?;
            Ok(Some(n))
        }
    };
    let (row, col) = match (given(1)?, given(2)?) {
        (None, None) => return Err(ErrorKind::Value),
        (Some(i), None) if rows == 1 => (1, i),
        (row, col) => (row.unwrap_or(0), col.unwrap_or(0)),
    };
    let line = |i: usize, len: usize| match i {
        0 => Ok((0, len)),
        i if i <= len => Ok((i - 1, 1)),
        _ => Err(ErrorKind::Reference),
    };
    let ((row, height), (col, width)) = (line(row, rows)?, line(col, cols)?);
    Ok(((row, col), (height, width)))
}

/// The range of INDEX, by its number when there is more than one.
fn index_range<'x>(e: &Eval<'_>, a: &'x [Expr]) -> Result<&'x Expr> {
    count(a, 2, 4)?;
    let number = usize::try_from(optional(e, a, 3, 1.0)? as i64).unwrap_or(0);
    let i = number.checked_sub(1).ok_or(ErrorKind::Reference)?;
    let range = match at(a, 0)? {
        Expr::List(ranges) => ranges.get(i),
        one => (i == 0).then_some(one),
    };
    range.ok_or(ErrorKind::Reference)
}

fn index_cells(e: &Eval<'_>, a: &[Expr]) -> Cells {
    let area = match index_range(e, a) {
        Ok(range) => e.area(range)?,
        Err(err) => return Some(Err(err)),
    };
    Some(area.and_then(|area| {
        let (at, size) = indexed(e, a, area.shape())?;
        area.part(at, size).ok_or(ErrorKind::Reference)
    }))
}

/// A row or a column so far from another; none before the first one.
fn moved(from: u32, by: i64) -> Result<u32> {
    let to = i64::from(from)
        .checked_add(by)
        .ok_or(ErrorKind::Reference)?;
    u32::try_from(to)
        .ok()
        .filter(|to| *to < 1 << 30)
        .ok_or(ErrorKind::Reference)
}

fn offset_cells(e: &Eval<'_>, a: &[Expr]) -> Cells {
    let base = match a.first().map(|x| e.area(x)) {
        Some(Some(area)) => area,
        _ => Err(ErrorKind::Value),
    };
    Some((|| {
        count(a, 3, 5)?;
        let base = base?;
        let (rows, cols) = base.shape();
        let (row, col) = base.start();
        let start = CellRef::new(
            moved(col, int(e, at(a, 2)?)?)?,
            moved(row, int(e, at(a, 1)?)?)?,
        );
        let last = |from: u32, i: usize, len: usize| {
            let len = whole(optional(e, a, i, len as f64)?)?;
            if len < 1 {
                return Err(ErrorKind::Reference);
            }
            moved(from, len - 1)
        };
        let end = CellRef::new(last(start.col, 4, cols)?, last(start.row, 3, rows)?);
        // Past the edge of its table is no cell of another.
        if table_start(start.col) != table_start(col) {
            return Err(ErrorKind::Reference);
        }
        Ok(Area::between(start, end))
    })())
}

/// A cell written as R1C1, or as R[1]C[-1] for one so far from the formula.
fn row_and_column(e: &Eval<'_>, text: &str) -> Option<CellRef> {
    let text = text.trim().to_ascii_uppercase();
    let (row, col) = text.strip_prefix('R')?.split_once('C')?;
    let place = |part: &str, here: fn(CellRef) -> u32| {
        let near = part.strip_prefix('[').and_then(|p| p.strip_suffix(']'));
        match (near, part.is_empty()) {
            (None, false) => moved(0, part.parse::<i64>().ok()?.checked_sub(1)?).ok(),
            (by, _) => {
                let by = by.map_or(Some(0), |by| by.parse().ok())?;
                moved(here(e.context.here()?), by).ok()
            }
        }
    };
    let here = |c: CellRef| c.col % TABLE_COLUMNS;
    let col = place(col, here).filter(|col| *col < TABLE_COLUMNS)?;
    // In the table of the formula.
    let table = e.context.here().map_or(0, |c| table_start(c.col));
    Some(CellRef::new(table + col, place(row, |c| c.row)?))
}

fn indirect_cells(e: &Eval<'_>, a: &[Expr]) -> Cells {
    Some((|| {
        count(a, 1, 2)?;
        let address = text(e, at(a, 0)?)?;
        let letters = match a.get(1) {
            None | Some(Expr::Omitted) => true,
            Some(x) => boolean(e, x)?,
        };
        if !e.context.spend(address.len() as u64 * 4) {
            return Err(ErrorKind::Value);
        }
        if !letters {
            let (first, last) = address.split_once(':').unwrap_or((&address, &address));
            let cell = |t| row_and_column(e, t).ok_or(ErrorKind::Reference);
            return Ok(Area::between(cell(first)?, cell(last)?));
        }
        // Only a reference, and none that a function gives.
        let read = Formula::parse(&address).map_err(|_| ErrorKind::Reference)?;
        let is_reference = matches!(
            read.expr,
            Expr::Cell(_)
                | Expr::Range(..)
                | Expr::Header(_)
                | Expr::Spilled(_)
                | Expr::Lines(..)
                | Expr::Of(..)
        );
        let bound = is_reference.then(|| e.context.bound(&read));
        let area = bound.and_then(|cells| e.area(&cells.expr));
        area.unwrap_or(Err(ErrorKind::Reference))
            .map_err(|_| ErrorKind::Reference)
    })())
}

/// The cells of a range that are in another too, and in all the others.
fn common_cells(e: &Eval<'_>, a: &[Expr]) -> Cells {
    Some((|| {
        let mut areas = a.iter().map(|x| e.area(x).unwrap_or(Err(ErrorKind::Value)));
        let first = areas.next().ok_or(ErrorKind::Value)??;
        areas.try_fold(first, |all, area| {
            all.common(area?).ok_or(ErrorKind::Reference)
        })
    })())
}

/// The value of XLOOKUP and XMATCH looked for, and how.
struct Sought {
    value: Value,
    expression: Option<Rc<Expression>>,
    /// -1 for the next smallest, 0 for the same, 1 for the next largest and
    /// 2 for a pattern.
    kind: i8,
    /// From the last to the first.
    backwards: bool,
    /// Whether the list must go up or down: 1 or -1, and 0 for any list.
    sorted: i8,
}

impl Sought {
    /// The arguments: the value, and the kinds of match and of search from
    /// a place on.
    fn of(e: &Eval<'_>, a: &[Expr], from: usize) -> Result<Self> {
        let kind = match optional(e, a, from, 0.0)? {
            -1.0 => -1,
            0.0 => 0,
            1.0 => 1,
            2.0 => 2,
            _ => return Err(ErrorKind::Value),
        };
        let (backwards, sorted) = match optional(e, a, from + 1, 1.0)? {
            1.0 => (false, 0),
            -1.0 => (true, 0),
            2.0 => (false, 1),
            -2.0 => (false, -1),
            _ => return Err(ErrorKind::Value),
        };
        let expression = matching::expression(e, at(a, 0)?);
        if expression.is_some() && kind != 2 {
            return Err(ErrorKind::Value);
        }
        let value = match &expression {
            Some(_) => Value::Empty,
            None => e.scalar(at(a, 0)?),
        };
        if let Value::Error(err) = value {
            return Err(err);
        }
        Ok(Self {
            value,
            expression: expression.transpose()?,
            kind,
            backwards,
            sorted,
        })
    }

    /// Where the value is in a list of one row or one column.
    fn place(&self, e: &Eval<'_>, x: &Expr) -> Result<Option<usize>> {
        // By the index of the column when other formulas looked in it.
        if self.kind == 0
            && self.sorted == 0
            && let (Some(key), Some(area)) = (Key::of(&self.value), e.area(x))
            && let Some(index) = e.index(area?)?
        {
            let places = index.get(&key).map_or(&[][..], Vec::as_slice);
            let place = if self.backwards {
                places.last()
            } else {
                places.first()
            };
            return Ok(place.copied());
        }
        let hay = e.arg(x);
        let hay = hay.values();
        spend_matching(
            e,
            &self.value,
            &hay,
            if self.kind == 2 { ANCHORED } else { &[] },
        )?;
        if self.sorted != 0 {
            let wrong = if self.sorted > 0 {
                Ordering::Greater
            } else {
                Ordering::Less
            };
            let filled: Vec<&&Value> = hay.iter().filter(|v| !matches!(v, Value::Empty)).collect();
            let pairs = filled.iter().zip(filled.iter().skip(1));
            if pairs.into_iter().any(|(a, b)| compare(a, b) == wrong) {
                return Err(ErrorKind::Value);
            }
        }
        let pattern = match &self.value {
            Value::Text(t) if self.kind == 2 => Some(Pattern::new(t)),
            _ => None,
        };
        let mut nearest: Option<(usize, &Value)> = None;
        for i in 0..hay.len() {
            let i = if self.backwards { hay.len() - 1 - i } else { i };
            let Some(v) = hay.get(i) else { break };
            let same = match (&self.expression, &pattern, v) {
                (Some(expression), _, Value::Error(_)) => {
                    let _ = expression;
                    false
                }
                (Some(expression), _, v) => expression.is_in(e, &e.text_of(v)?)?,
                (_, Some(pattern), Value::Text(t)) => pattern.matches(t),
                (_, _, Value::Empty) => matches!(self.value, Value::Empty),
                (_, _, v) => alike(v, &self.value) && compare(v, &self.value).is_eq(),
            };
            if same {
                return Ok(Some(i));
            }
            let side = match self.kind {
                -1 => Ordering::Less,
                1 => Ordering::Greater,
                _ => continue,
            };
            if alike(v, &self.value)
                && compare(v, &self.value) == side
                && nearest.is_none_or(|(_, best)| compare(v, best) == side.reverse())
            {
                nearest = Some((i, v));
            }
        }
        Ok(nearest.map(|(i, _)| i))
    }
}

/// The part of the range of XLOOKUP that is in the row, or in the column,
/// where the value is: the place in its list, and the shape of both.
fn found_part(
    place: usize,
    searched: (usize, usize),
    (rows, cols): (usize, usize),
) -> Result<Part> {
    match searched {
        (n, 1) if n == rows => Ok(((place, 0), (1, cols))),
        (1, n) if n == cols => Ok(((0, place), (rows, 1))),
        _ => Err(ErrorKind::Value),
    }
}

/// The rows and columns of an argument, without the values of a range.
fn shape_of(e: &Eval<'_>, x: &Expr) -> Result<(usize, usize)> {
    match e.area(x) {
        Some(area) => Ok(area?.shape()),
        None => Ok(e.arg(x).shape()),
    }
}

fn xlookup_cells(e: &Eval<'_>, a: &[Expr]) -> Cells {
    let area = match e.area(a.get(2)?)? {
        Ok(area) => area,
        Err(err) => return Some(Err(err)),
    };
    let found = (|| {
        count(a, 3, 6)?;
        let place = Sought::of(e, a, 4)?.place(e, at(a, 1)?)?;
        let Some(place) = place else { return Ok(None) };
        let (at, size) = found_part(place, shape_of(e, at(a, 1)?)?, area.shape())?;
        area.part(at, size).ok_or(ErrorKind::Reference).map(Some)
    })();
    // What to give when it is not found is no reference.
    found.transpose()
}

/// The name of a cell or of a range, as REFERENCE.NAME gives it.
fn name_of(e: &Eval<'_>, area: Area, by_headers: bool) -> String {
    let cell = |(row, col): (u32, u32)| CellRef::new(col, row);
    let (first, last) = (cell(area.start()), cell(area.end()));
    let (rows, cols) = (
        e.context.body_rows(first.col),
        e.context.body_cols(first.col),
    );
    let header = |axis: Axis, at: CellRef| e.context.header_names(axis, at).into_iter().next();
    let of = |c: CellRef| {
        let named = by_headers && rows.contains(&c.row) && cols.contains(&c.col);
        match (header(Axis::Columns, c), header(Axis::Rows, c)) {
            (Some(column), Some(row)) if named => format!("{column} {row}"),
            _ => CellRef::new(c.col % TABLE_COLUMNS, c.row).to_string(),
        }
    };
    if first == last {
        return of(first);
    }
    // The whole body under a header, or beside one.
    let whole =
        |from: u32, to: u32, body: &std::ops::Range<u32>| from == body.start && to + 1 == body.end;
    if by_headers
        && first.col == last.col
        && whole(first.row, last.row, &rows)
        && let Some(name) = header(Axis::Columns, first)
    {
        return name;
    }
    if by_headers
        && first.row == last.row
        && whole(first.col, last.col, &cols)
        && let Some(name) = header(Axis::Rows, first)
    {
        return name;
    }
    format!("{}:{}", of(first), of(last))
}

/// The functions.
pub(super) static REFERENCES: &[FunctionInfo] = &[
    f!(
        "ADDRESS",
        "lookup",
        "ADDRESS(row, column, [addr-type], [addr-style], [table])",
        "The address of a cell as text.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 5)?;
            let within = |n: i64, most: i64| match u32::try_from(n) {
                Ok(i) if n >= 1 && n <= most => Ok(i),
                _ => Err(ErrorKind::Value),
            };
            let row = within(int(e, at(a, 0)?)?, 1_000_000)?;
            let col = within(int(e, at(a, 1)?)?, 1_000)?;
            let (row_abs, col_abs) = match optional(e, a, 2, 1.0)? {
                1.0 => (true, true),
                2.0 => (true, false),
                3.0 => (false, true),
                4.0 => (false, false),
                _ => return Err(ErrorKind::Value),
            };
            let letters = match a.get(3) {
                None | Some(Expr::Omitted) => true,
                Some(x) => boolean(e, x)?,
            };
            let address = if letters {
                let cell = CellRef {
                    col: col - 1,
                    row: row - 1,
                    col_abs,
                    row_abs,
                };
                cell.to_string()
            } else {
                let part = |n: u32, stays: bool| match stays {
                    true => n.to_string(),
                    false => format!("[{n}]"),
                };
                format!("R{}C{}", part(row, row_abs), part(col, col_abs))
            };
            Ok(Value::Text(match a.get(4) {
                None | Some(Expr::Omitted) => address,
                Some(table) => format!("{}::{address}", text(e, table)?),
            }))
        }
    ),
    f!(
        "AREAS",
        "lookup",
        "AREAS(areas)",
        "How many ranges an argument has.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let ranges = match at(a, 0)? {
                Expr::List(ranges) => ranges.as_slice(),
                one => std::slice::from_ref(one),
            };
            for range in ranges {
                e.area(range).ok_or(ErrorKind::Value)??;
            }
            Ok(Value::Number(ranges.len() as f64))
        }
    ),
    f!(
        array "FORMULATEXT",
        "lookup",
        "FORMULATEXT(reference)",
        "The formula of a cell as text.",
        |e, a| {
            count(a, 1, 1)?;
            let area = e.area(at(a, 0)?).ok_or(ErrorKind::Value)??;
            let (rows, cols) = area.shape();
            e.room(rows, cols)?;
            let formula = |c| match e.context.formula(c) {
                Some(t) if t.len() <= MAX_TEXT && e.context.spend_done(t.len() as u64) => {
                    Value::Text(t)
                }
                Some(_) => Value::Error(ErrorKind::Value),
                None => Value::Error(ErrorKind::NotAvailable),
            };
            let values: Vec<Value> = area.cells().map(formula).collect();
            Ok(match <[Value; 1]>::try_from(values) {
                Ok([one]) => Arg::Scalar(one),
                Err(many) => e.array(many, cols),
            })
        }
    ),
    f!(
        "HYPERLINK",
        "lookup",
        "HYPERLINK(url, [link-text])",
        "A link that opens a web page or a new message.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            let address = text(e, at(a, 0)?)?;
            let shown = match a.get(1) {
                None | Some(Expr::Omitted) => Value::Text(address.clone()),
                Some(x) => e.scalar(x),
            };
            e.context.link(&address);
            Ok(shown)
        }
    ),
    f!(
        cells index_cells, "INDEX",
        "lookup",
        "INDEX(range, row, [column], [area])",
        "The value at a row and a column of a range, or a whole row or column.",
        |e, a| {
            let range = index_range(e, a)?;
            if let Some(area) = e.area(range) {
                let area = area?;
                let (at, size) = indexed(e, a, area.shape())?;
                return e.range(area.part(at, size).ok_or(ErrorKind::Reference)?);
            }
            let from = e.arg(range);
            if let Arg::Scalar(Value::Error(err)) = from {
                return Err(err);
            }
            let ((row, col), (rows, cols)) = indexed(e, a, from.shape())?;
            if (rows, cols) == (1, 1) {
                return Ok(Arg::Scalar(e.copied(from.at(row, col))));
            }
            e.room(rows, cols)?;
            let places = (0..rows * cols).map(|i| from.at(row + i / cols, col + i % cols));
            Ok(e.array(places.map(|v| e.copied(v)).collect(), cols))
        }
    ),
    f!(
        cells indirect_cells, "INDIRECT",
        "lookup",
        "INDIRECT(address, [addr-style])",
        "The cells whose address is in a text.",
        |_, _| Err(ErrorKind::Reference)
    ),
    f!(
        cells common_cells, "INTERSECT.RANGES",
        "lookup",
        "INTERSECT.RANGES(range, ...)",
        "The cells that all of some ranges have.",
        |_, _| Err(ErrorKind::Reference)
    ),
    f!(
        "LOOKUP",
        "lookup",
        "LOOKUP(search-for, search-where, [result-values])",
        "The value in the same place of another range as a value has in one.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 3)?;
            let needle = e.scalar(at(a, 0)?);
            let r = e.arg(at(a, 1)?);
            let (rows, cols) = r.shape();
            // The longer side of a range of rows and columns is searched.
            let across = cols > rows;
            let first: Vec<&Value> = if across {
                (0..cols).map(|i| r.at(0, i)).collect()
            } else {
                (0..rows).map(|i| r.at(i, 0)).collect()
            };
            let to = match matching::expression(e, at(a, 0)?) {
                Some(_) => Match::Exact,
                None => Match::Below,
            };
            let place = looked_up(e, at(a, 0)?, &needle, &first, to)?;
            let place = place.ok_or(ErrorKind::NotAvailable)?;
            match a.get(2) {
                None | Some(Expr::Omitted) => Ok(e.copied(if across {
                    r.at(rows - 1, place)
                } else {
                    r.at(place, cols - 1)
                })),
                Some(x) => {
                    let results = e.arg(x);
                    match results.shape() {
                        (1, _) => Ok(e.copied(results.at(0, place))),
                        (_, 1) => Ok(e.copied(results.at(place, 0))),
                        _ => Err(ErrorKind::Value),
                    }
                }
            }
        }
    ),
    f!(
        cells offset_cells, "OFFSET",
        "lookup",
        "OFFSET(base, row-offset, column-offset, [rows], [columns])",
        "The cells so many rows and columns away from others.",
        |_, _| Err(ErrorKind::Reference)
    ),
    f!(
        "REFERENCE.NAME",
        "lookup",
        "REFERENCE.NAME([reference], [reference-specificity], [reference-style])",
        "The name of a reference as text, by its headers or its address.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 0, 3)?;
            let area = match a.first() {
                None | Some(Expr::Omitted) => {
                    let here = e.context.here().ok_or(ErrorKind::Reference)?;
                    Area::between(here, here)
                }
                Some(x) => e.area(x).ok_or(ErrorKind::Value)??,
            };
            let by_headers = match optional(e, a, 2, 0.0)? {
                0.0 => true,
                1.0 => false,
                _ => return Err(ErrorKind::Value),
            };
            let name = name_of(e, area, by_headers);
            let mut table = e.context.table_name(area.start().1);
            Ok(Value::Text(match optional(e, a, 1, 0.0)? {
                0.0 => name,
                1.0 => {
                    table.sheet = None;
                    format!("{table}{name}")
                }
                2.0 => format!("{table}{name}"),
                _ => return Err(ErrorKind::Value),
            }))
        }
    ),
    f!(
        array "UNION.RANGES",
        "lookup",
        "UNION.RANGES(compact-mode, range, ...)",
        "An array of the cells that some ranges have, without the gaps between them.",
        |e, a| {
            let (mode, ranges) = a.split_first().ok_or(ErrorKind::Value)?;
            let up = boolean(e, mode)?;
            if ranges.is_empty() {
                return Err(ErrorKind::Value);
            }
            let mut cells = Vec::new();
            for x in ranges {
                let area = e.area(x).ok_or(ErrorKind::Reference)??;
                let (rows, cols) = area.shape();
                e.room(rows, cols)?;
                cells.extend(area.cells().map(|c| (c.row, c.col)));
            }
            cells.sort_unstable();
            cells.dedup();
            // The lines that close up: the rows to the left, or the columns
            // up, each with its place in the line and its cell.
            let mut lines: HashMap<u32, usize> = HashMap::new();
            let mut placed: Vec<((usize, u32), (u32, u32))> = Vec::with_capacity(cells.len());
            for (row, col) in cells {
                let line = if up { col } else { row };
                let next = lines.entry(line).or_default();
                placed.push(((*next, line), (row, col)));
                *next += 1;
            }
            let count = lines.len();
            let mut lengths = lines.into_values();
            let length = lengths.next().unwrap_or(0);
            let even = lengths.all(|n| n == length);
            // By the rows of the result.
            if up {
                placed.sort_unstable_by_key(|(place, _)| *place);
            }
            let cols = match (even, up) {
                (true, true) => count,
                (true, false) => length,
                _ => placed.len(),
            };
            let value = |(row, col): (u32, u32)| match e.context.cell(CellRef::new(col, row)) {
                Value::Empty => Value::Number(0.0),
                v => e.copied(v),
            };
            Ok(e.array(placed.into_iter().map(|(_, cell)| value(cell)).collect(), cols))
        }
    ),
    f!(
        cells xlookup_cells, "XLOOKUP",
        "lookup",
        "XLOOKUP(search-value, search-range, return-range, [if-not-found], [match-type], [search-type])",
        "The value in the same row or column of another range as a value has in one.",
        |e, a| {
            count(a, 3, 6)?;
            let place = Sought::of(e, a, 4)?.place(e, at(a, 1)?)?;
            let Some(place) = place else {
                return match a.get(3) {
                    None | Some(Expr::Omitted) => Err(ErrorKind::NotAvailable),
                    Some(x) => Ok(e.arg(x)),
                };
            };
            let looked = shape_of(e, at(a, 1)?)?;
            // Of a range, only the part found is read.
            if let Some(area) = e.area(at(a, 2)?) {
                let area = area?;
                let (at, size) = found_part(place, looked, area.shape())?;
                return e.range(area.part(at, size).ok_or(ErrorKind::Reference)?);
            }
            let from = e.arg(at(a, 2)?);
            if let Arg::Scalar(Value::Error(err)) = from {
                return Err(err);
            }
            let ((row, col), (rows, cols)) =
                found_part(place, looked, from.shape())?;
            if (rows, cols) == (1, 1) {
                return Ok(Arg::Scalar(e.copied(from.at(row, col))));
            }
            e.room(rows, cols)?;
            let places = (0..rows * cols).map(|i| from.at(row + i / cols, col + i % cols));
            Ok(e.array(places.map(|v| e.copied(v)).collect(), cols))
        }
    ),
    f!(
        "XMATCH",
        "lookup",
        "XMATCH(search-value, search-range, [match-type], [search-type])",
        "The position of a value in a range.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 4)?;
            let (rows, cols) = shape_of(e, at(a, 1)?)?;
            if rows > 1 && cols > 1 {
                return Err(ErrorKind::Value);
            }
            let place = Sought::of(e, a, 2)?.place(e, at(a, 1)?)?;
            let place = place.ok_or(ErrorKind::NotAvailable)?;
            Ok(Value::Number((place + 1) as f64))
        }
    ),
];
