// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The numeric functions that Numbers 16.0 has beside those of the first
//! documents (B-042).

use super::*;

/// How many groups of some items there are, whatever their order.
pub(super) fn combinations(items: f64, group: f64) -> Result<f64> {
    if items < 0.0 || group < 0.0 || group > items {
        return Err(ErrorKind::Number);
    }
    let group = group.min(items - group);
    let mut out = 1.0;
    let mut i = 1.0;
    // Each step at least doubles the number up to the middle, so it goes
    // past the largest one after some thousand.
    while i <= group {
        out = out * (items - group + i) / i;
        if !out.is_finite() {
            return Err(ErrorKind::Number);
        }
        i += 1.0;
    }
    Ok(out.round())
}

/// The numbers of the arguments without their decimals, none below 0.
fn naturals(e: &Eval<'_>, a: &[Expr]) -> Result<Vec<f64>> {
    let numbers = numbers(e, a)?;
    if a.is_empty() || numbers.iter().any(|n| *n <= -1.0) {
        return Err(ErrorKind::Number);
    }
    Ok(numbers.into_iter().map(f64::trunc).collect())
}

fn common_divisor(a: f64, b: f64) -> f64 {
    let (mut a, mut b) = (a, b);
    while b > 0.0 {
        (a, b) = (b, a % b);
    }
    a
}

/// The numbers that two arguments hold in the same places. The places
/// where one is no number are left out.
pub(super) fn pairs(e: &Eval<'_>, a: &[Expr]) -> Result<Vec<(f64, f64)>> {
    count(a, 2, 2)?;
    let (x, y) = (e.arg(at(a, 0)?), e.arg(at(a, 1)?));
    let (x, y) = (x.values(), y.values());
    if x.len() != y.len() {
        return Err(ErrorKind::NotAvailable);
    }
    let mut out = Vec::new();
    for pair in x.into_iter().zip(y) {
        match pair {
            (Value::Error(err), _) | (_, Value::Error(err)) => return Err(*err),
            (x, y) if x.is_numeric() && y.is_numeric() => {
                out.push((x.to_number()?, y.to_number()?));
            }
            _ => {}
        }
    }
    Ok(out)
}

fn sum_of_pairs(e: &Eval<'_>, a: &[Expr], of: fn(f64, f64) -> f64) -> Result<Value> {
    let pairs = pairs(e, a)?;
    Ok(Value::Number(significant(
        pairs.into_iter().map(|(x, y)| of(x, y)).sum(),
    )))
}

/// The places of the values that meet every condition, given as pairs of a
/// range and its condition, which are all as large as `size`.
pub(super) fn places_of_all(e: &Eval<'_>, a: &[Expr], size: Option<u64>) -> Result<Vec<usize>> {
    if a.is_empty() || !a.len().is_multiple_of(2) {
        return Err(ErrorKind::Value);
    }
    let mut size = size;
    let mut met: Option<Vec<usize>> = None;
    for pair in a.chunks(2) {
        let range = at(pair, 0)?;
        let len = match e.area(range) {
            Some(area) => area?.len(),
            None => 1,
        };
        if *size.get_or_insert(len) != len {
            return Err(ErrorKind::Value);
        }
        let these = places(e, range, at(pair, 1)?)?;
        met = Some(match met {
            Some(mut met) => {
                met.retain(|i| these.binary_search(i).is_ok());
                met
            }
            None => these,
        });
    }
    Ok(met.unwrap_or_default())
}

/// The numbers of a range where the values of other ranges meet their
/// conditions, as SUMIFS takes them.
pub(super) fn numbers_where(e: &Eval<'_>, a: &[Expr]) -> Result<(Vec<f64>, Kind)> {
    let range = at(a, 0)?;
    let size = match e.area(range) {
        Some(area) => area?.len(),
        None => 1,
    };
    let places = places_of_all(e, a.get(1..).unwrap_or_default(), Some(size))?;
    numbers_at(e, range, &places)
}

/// A number up to 3,999 in Roman numerals. Each degree of `relaxed` lets
/// one numeral more be skipped between a numeral and the smaller one that
/// stands before it.
fn roman(n: u32, relaxed: usize) -> String {
    const NUMERALS: [(char, u32); 7] = [
        ('M', 1_000),
        ('D', 500),
        ('C', 100),
        ('L', 50),
        ('X', 10),
        ('V', 5),
        ('I', 1),
    ];
    let numeral = |i: usize| NUMERALS.get(i).copied().unwrap_or(('I', 1));
    let mut out = String::new();
    let mut n = n;
    // The thousands, the hundreds, the tens and the ones.
    for i in [0, 2, 4, 6] {
        let (name, value) = numeral(i);
        let digit = n / value;
        if digit % 5 == 4 {
            let (over, whole) = numeral(if digit == 4 { i - 1 } else { i - 2 });
            let mut less = i;
            while less < i + relaxed && less < 6 && whole - numeral(less + 1).1 <= n {
                less += 1;
            }
            let (less, by) = numeral(less);
            out.extend([less, over]);
            n = n + by - whole;
        } else {
            if digit > 4 {
                out.push(numeral(i - 1).0);
            }
            out.extend((0..digit % 5).map(|_| name));
            n %= value;
        }
    }
    out
}

/// The matrix of numbers that an argument is, by rows.
pub(super) fn matrix(e: &Eval<'_>, x: &Expr) -> Result<Vec<Vec<f64>>> {
    let arg = e.arg(x);
    let (_, cols) = arg.shape();
    let numbers: Result<Vec<f64>> = arg
        .values()
        .into_iter()
        .map(|v| match v {
            Value::Number(n) => Ok(*n),
            Value::Error(err) => Err(*err),
            _ => Err(ErrorKind::Value),
        })
        .collect();
    Ok(numbers?.chunks(cols.max(1)).map(<[f64]>::to_vec).collect())
}

/// The determinant of the square at the left of a matrix, and the matrix
/// with that square turned into ones on its diagonal and zeros, by
/// elimination: what stood beside it is the answer of its equations. A
/// determinant of 0 leaves no answer.
pub(super) fn reduced(e: &Eval<'_>, rows: Vec<Vec<f64>>) -> Result<(f64, Vec<Vec<f64>>)> {
    let mut rows = rows;
    let n = rows.len();
    let width = rows.first().map_or(0, Vec::len);
    if width < n || rows.iter().any(|r| r.len() != width) {
        return Err(ErrorKind::Value);
    }
    if !e.context.spend((n * n * width) as u64) {
        return Err(ErrorKind::Value);
    }
    let mut determinant = 1.0;
    for i in 0..n {
        let of = |r: &Vec<f64>| r.get(i).copied().unwrap_or_default();
        // The row with the largest number of the column goes first.
        let largest = rows.iter().enumerate().skip(i);
        let largest = largest.max_by(|a, b| of(a.1).abs().total_cmp(&of(b.1).abs()));
        let largest = largest.map_or(i, |(r, _)| r);
        if largest != i {
            rows.swap(i, largest);
            determinant = -determinant;
        }
        let mut row = rows.get(i).cloned().unwrap_or_default();
        let by = of(&row);
        determinant *= by;
        if by == 0.0 {
            return Ok((0.0, rows));
        }
        row.iter_mut().for_each(|x| *x /= by);
        for (r, other) in rows.iter_mut().enumerate() {
            let times = of(other);
            if r == i {
                other.clone_from(&row);
            } else if times != 0.0 {
                other
                    .iter_mut()
                    .zip(&row)
                    .for_each(|(x, y)| *x -= times * y);
            }
        }
    }
    Ok((determinant, rows))
}

/// The functions.
pub(super) static NUMERIC: &[FunctionInfo] = &[
    f!(
        "COMBIN",
        "numeric",
        "COMBIN(total-items, group-size)",
        "How many groups of a size some items make, whatever their order.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let (items, group) = (num(e, at(a, 0)?)?.trunc(), num(e, at(a, 1)?)?.trunc());
            Ok(Value::Number(combinations(items, group)?))
        }
    ),
    f!(
        "COMBINA",
        "numeric",
        "COMBINA(total-items, group-size)",
        "How many groups of a size some items make when an item may come more than once.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let (items, group) = (num(e, at(a, 0)?)?.trunc(), num(e, at(a, 1)?)?.trunc());
            if (items, group) == (0.0, 0.0) {
                return Ok(Value::Number(1.0));
            }
            if items < 0.0 || group < 0.0 {
                return Err(ErrorKind::Number);
            }
            Ok(Value::Number(combinations(items + group - 1.0, group)?))
        }
    ),
    f!(
        "FACTDOUBLE",
        "numeric",
        "FACTDOUBLE(fact-num)",
        "The product of the numbers up to one, each two below the next.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let mut n = num(e, at(a, 0)?)?.trunc();
            // 301!! is past the largest number.
            if !(-1.0..=300.0).contains(&n) {
                return Err(ErrorKind::Number);
            }
            let mut out = 1.0;
            while n > 1.0 {
                out *= n;
                n -= 2.0;
            }
            Ok(Value::Number(out))
        }
    ),
    f!(
        "GCD",
        "numeric",
        "GCD(num-value, ...)",
        "The largest whole number that divides all the numbers.",
        |e: &Eval<'_>, a: &[Expr]| {
            let numbers = naturals(e, a)?;
            Ok(Value::Number(numbers.into_iter().fold(0.0, common_divisor)))
        }
    ),
    f!(
        "LCM",
        "numeric",
        "LCM(num-value, ...)",
        "The smallest whole number that all the numbers divide.",
        |e: &Eval<'_>, a: &[Expr]| {
            let numbers = naturals(e, a)?;
            let multiple = |a: f64, b: f64| {
                if a == 0.0 || b == 0.0 {
                    0.0
                } else {
                    a / common_divisor(a, b) * b
                }
            };
            Ok(Value::Number(numbers.into_iter().fold(1.0, multiple)))
        }
    ),
    f!(
        "MDETERM",
        "numeric",
        "MDETERM(matrix)",
        "The determinant of a square matrix.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let rows = matrix(e, at(a, 0)?)?;
            if rows.iter().any(|r| r.len() != rows.len()) {
                return Err(ErrorKind::Value);
            }
            Ok(Value::Number(significant(reduced(e, rows)?.0)))
        }
    ),
    f!(
        "MROUND",
        "numeric",
        "MROUND(num-to-round, factor)",
        "The multiple of a number nearest to another, away from 0 when two are as near.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let (n, factor) = (num(e, at(a, 0)?)?, num(e, at(a, 1)?)?);
            if n == 0.0 || factor == 0.0 {
                return Ok(Value::Number(0.0));
            }
            if (n < 0.0) != (factor < 0.0) {
                return Err(ErrorKind::Number);
            }
            let times = significant(n / factor).round();
            Ok(Value::Number(significant(times * factor)))
        }
    ),
    f!(
        "MULTINOMIAL",
        "numeric",
        "MULTINOMIAL(non-neg-num, ...)",
        "The factorial of the sum of the numbers over the product of their factorials.",
        |e: &Eval<'_>, a: &[Expr]| {
            let (mut sum, mut out) = (0.0, 1.0);
            for n in naturals(e, a)? {
                sum += n;
                out *= combinations(sum, n)?;
            }
            Ok(Value::Number(out))
        }
    ),
    f!(
        "POLYNOMIAL",
        "numeric",
        "POLYNOMIAL(x-value, coefficients)",
        "A polynomial at a point, from the coefficient of its highest power down.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let x = num(e, at(a, 0)?)?;
            let coefficients = numbers(e, a.get(1..).unwrap_or_default())?;
            let n = coefficients.iter().fold(0.0, |out, c| out * x + c);
            Ok(Value::Number(n))
        }
    ),
    f!(
        "SERIESSUM",
        "numeric",
        "SERIESSUM(x-value, power, step-value, coefficients)",
        "The sum of a power series: each coefficient times a power, which grows by a step.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 4, 4)?;
            let x = num(e, at(a, 0)?)?;
            let (power, step) = (num(e, at(a, 1)?)?, num(e, at(a, 2)?)?);
            let coefficients = numbers(e, a.get(3..).unwrap_or_default())?;
            let terms = coefficients
                .iter()
                .enumerate()
                .map(|(i, c)| c * x.powf(power + step * i as f64));
            let sum: f64 = terms.sum();
            if sum.is_nan() {
                return Err(ErrorKind::Number);
            }
            Ok(Value::Number(sum))
        }
    ),
    f!(
        "RAND",
        "numeric",
        "RAND()",
        "A number from 0 to 1, by chance.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 0, 0)?;
            Ok(Value::Number(e.context.random()))
        }
    ),
    f!(
        "RANDBETWEEN",
        "numeric",
        "RANDBETWEEN(lower, upper)",
        "A whole number between two others, by chance.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let (lower, upper) = (num(e, at(a, 0)?)?.ceil(), num(e, at(a, 1)?)?.floor());
            if lower > upper {
                return Err(ErrorKind::Number);
            }
            let n = lower + (e.context.random() * (upper - lower + 1.0)).floor();
            Ok(Value::Number(n.min(upper)))
        }
    ),
    f!(
        "ROMAN",
        "numeric",
        "ROMAN(arabic-num, [roman-style])",
        "A number in Roman numerals, by the strict rules (0) or by looser ones (1 to 4).",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            let n = num(e, at(a, 0)?)?.trunc();
            let style = match a.get(1).map(|x| e.scalar(x)) {
                None | Some(Value::Empty | Value::Bool(true)) => 0.0,
                Some(Value::Bool(false)) => 4.0,
                Some(v) => v.to_number()?.trunc(),
            };
            if !(0.0..=3_999.0).contains(&n) || !(0.0..=4.0).contains(&style) {
                return Err(ErrorKind::Number);
            }
            Ok(Value::Text(roman(n as u32, style as usize)))
        }
    ),
    f!(
        "SQRTPI",
        "numeric",
        "SQRTPI(non-neg-number)",
        "The square root of a number times pi.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let n = num(e, at(a, 0)?)?;
            if n < 0.0 {
                return Err(ErrorKind::Number);
            }
            Ok(Value::Number((n * std::f64::consts::PI).sqrt()))
        }
    ),
    f!(
        "SUBTOTAL",
        "numeric",
        "SUBTOTAL(function-num, range, ...)",
        "The subtotal of ranges by a function from AVERAGE (1) to VARP (11), without other subtotals. 100 more leaves the hidden rows out.",
        |e: &Eval<'_>, a: &[Expr]| {
            let function = int(e, at(a, 0)?)?;
            let visible = function > 100;
            let ranges = a.get(1..).filter(|r| !r.is_empty());
            let mut values: Vec<&Value> = Vec::new();
            for range in ranges.ok_or(ErrorKind::Value)? {
                let area = e.area(range).ok_or(ErrorKind::Value)??;
                if !e.context.spend(area.len()) {
                    return Err(ErrorKind::Value);
                }
                let cells = area.cells().filter(|c| e.context.in_subtotal(*c, visible));
                values.extend(cells.map(|c| e.context.cell(c)));
            }
            let mut totals = Totals::default();
            values.iter().for_each(|v| totals.add(v));
            let function = if visible { function - 100 } else { function };
            match (function, totals.error) {
                (2, _) => return Ok(Value::Number(totals.numbers as f64)),
                (3, _) => return Ok(Value::Number(totals.filled as f64)),
                (_, Some(err)) => return Err(err),
                _ => {}
            }
            let numbers = values.iter().filter(|v| v.is_numeric());
            let numbers: Result<Vec<f64>> = numbers.map(|v| v.to_number()).collect();
            let numbers = numbers?;
            let kind = totals.kind;
            Ok(match function {
                1 => kind.value(mean(&numbers)?),
                4 | 5 if numbers.is_empty() => Value::Number(0.0),
                4 => kind.value(totals.max),
                5 => kind.value(totals.min),
                6 => Value::Number(numbers.iter().product()),
                7 => kind.length(variance(&numbers, true)?.sqrt()),
                8 => kind.length(variance(&numbers, false)?.sqrt()),
                9 => totals.added()?,
                10 => Value::Number(variance(&numbers, true)?),
                11 => Value::Number(variance(&numbers, false)?),
                _ => return Err(ErrorKind::Value),
            })
        }
    ),
    f!(
        "SUMIFS",
        "numeric",
        "SUMIFS(sum-values, test-values, condition, ...)",
        "The sum of the numbers in the places where other values meet their conditions.",
        |e: &Eval<'_>, a: &[Expr]| {
            let (numbers, kind) = numbers_where(e, a)?;
            Ok(kind.value(significant(numbers.iter().sum())))
        }
    ),
    f!(
        "SUMX2MY2",
        "numeric",
        "SUMX2MY2(set-1-values, set-2-values)",
        "The sum of the differences of the squares of two sets.",
        |e: &Eval<'_>, a: &[Expr]| sum_of_pairs(e, a, |x, y| x * x - y * y)
    ),
    f!(
        "SUMX2PY2",
        "numeric",
        "SUMX2PY2(set-1-values, set-2-values)",
        "The sum of the squares of two sets.",
        |e: &Eval<'_>, a: &[Expr]| sum_of_pairs(e, a, |x, y| x * x + y * y)
    ),
    f!(
        "SUMXMY2",
        "numeric",
        "SUMXMY2(set-1-values, set-2-values)",
        "The sum of the squares of the differences of two sets.",
        |e: &Eval<'_>, a: &[Expr]| sum_of_pairs(e, a, |x, y| (x - y) * (x - y))
    ),
];
