// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The statistical functions of a set of values that Numbers 16.0 has
//! beside those of the first documents (B-042).

use super::distributions::{chi_above, normal, t_beyond};
use super::numeric::{numbers_where, pairs, places_of_all};
use super::*;

/// The numbers of the arguments as STDEVA takes them: text and FALSE are
/// 0, TRUE is 1, and a date or a duration is an error.
fn mixed(e: &Eval<'_>, a: &[Expr]) -> Result<Vec<f64>> {
    match kinded_a(e, a)? {
        (v, Kind::None | Kind::Number) => Ok(v),
        _ => Err(ErrorKind::Value),
    }
}

/// The numbers of a set, from the smallest.
fn sorted(mut numbers: Vec<f64>) -> Result<Vec<f64>> {
    if numbers.is_empty() {
        return Err(ErrorKind::Number);
    }
    numbers.sort_by(f64::total_cmp);
    Ok(numbers)
}

/// The number at a part of the way from the first of a sorted set to the
/// last.
fn part_of(sorted: &[f64], part: f64) -> Result<f64> {
    if !(0.0..=1.0).contains(&part) {
        return Err(ErrorKind::Number);
    }
    let place = significant(part * (sorted.len() as f64 - 1.0));
    let low = sorted.get(place.floor() as usize);
    let high = sorted.get(place.ceil() as usize);
    let (low, high) = low.zip(high).ok_or(ErrorKind::Number)?;
    Ok(low + (high - low) * place.fract())
}

/// What two sets of numbers of the same size have together.
struct Together {
    count: f64,
    mean_x: f64,
    mean_y: f64,
    /// The sums of the squares of how far each is from its mean, and of
    /// their products.
    xx: f64,
    yy: f64,
    xy: f64,
}

impl Together {
    fn of(e: &Eval<'_>, a: &[Expr]) -> Result<Self> {
        let pairs = pairs(e, a)?;
        if pairs.is_empty() {
            return Err(ErrorKind::DivisionByZero);
        }
        let count = pairs.len() as f64;
        let mean_x = pairs.iter().map(|p| p.0).sum::<f64>() / count;
        let mean_y = pairs.iter().map(|p| p.1).sum::<f64>() / count;
        let sum = |of: fn(f64, f64) -> f64| {
            let each = pairs.iter().map(|(x, y)| of(x - mean_x, y - mean_y));
            each.sum::<f64>()
        };
        Ok(Self {
            count,
            mean_x,
            mean_y,
            xx: sum(|x, _| x * x),
            yy: sum(|_, y| y * y),
            xy: sum(|x, y| x * y),
        })
    }

    /// How closely one goes with the other, from -1 to 1.
    fn correlation(&self) -> Result<f64> {
        divided(self.xy, (self.xx * self.yy).sqrt())
    }

    /// The slope of the line that goes nearest to them, with the second as
    /// the numbers along it.
    fn slope(&self) -> Result<f64> {
        divided(self.xy, self.yy)
    }

    /// Where that line is at a number.
    fn line_at(&self, at: f64) -> Result<f64> {
        Ok(self.mean_x + self.slope()? * (at - self.mean_y))
    }
}

fn divided(a: f64, b: f64) -> Result<f64> {
    if b == 0.0 {
        Err(ErrorKind::DivisionByZero)
    } else {
        Ok(a / b)
    }
}

/// The probability that two samples come from sets of the same mean.
fn t_test(e: &Eval<'_>, a: &[Expr]) -> Result<f64> {
    let two = a.get(..2).ok_or(ErrorKind::Value)?;
    let (t, freedom) = match num(e, at(a, 3)?)?.trunc() as i64 {
        1 => {
            let far: Vec<f64> = pairs(e, two)?.iter().map(|(x, y)| x - y).collect();
            let n = far.len() as f64;
            let deviation = (variance(&far, true)? / n).sqrt();
            (divided(mean(&far)?, deviation)?, n - 1.0)
        }
        kind @ (2 | 3) => {
            let x = numbers(e, two.get(..1).unwrap_or_default())?;
            let y = numbers(e, two.get(1..).unwrap_or_default())?;
            let (n, m) = (x.len() as f64, y.len() as f64);
            let (vx, vy) = (variance(&x, true)?, variance(&y, true)?);
            let apart = mean(&x)? - mean(&y)?;
            let (each_x, each_y) = (vx / n, vy / m);
            if kind == 2 {
                let freedom = n + m - 2.0;
                let both = ((n - 1.0) * vx + (m - 1.0) * vy) / freedom;
                let deviation = (both * (1.0 / n + 1.0 / m)).sqrt();
                (divided(apart, deviation)?, freedom)
            } else {
                let both = each_x + each_y;
                let freedom =
                    both * both / (each_x * each_x / (n - 1.0) + each_y * each_y / (m - 1.0));
                (divided(apart, both.sqrt())?, freedom)
            }
        }
        _ => return Err(ErrorKind::Number),
    };
    let both = t_beyond(e, t.abs(), freedom)?;
    match num(e, at(a, 2)?)?.trunc() as i64 {
        1 => Ok(both / 2.0),
        2 => Ok(both),
        _ => Err(ErrorKind::Number),
    }
}

/// The functions.
pub(super) static STATISTICS: &[FunctionInfo] = &[
    f!(
        "AVEDEV",
        "statistical",
        "AVEDEV(value, ...)",
        "How far the values are from their mean, on average.",
        |e: &Eval<'_>, a: &[Expr]| {
            let (v, kind) = kinded(e, a)?;
            let middle = mean(&v)?;
            let far: Vec<f64> = v.iter().map(|x| (x - middle).abs()).collect();
            Ok(kind.length(significant(mean(&far)?)))
        }
    ),
    f!(
        "AVERAGEIFS",
        "statistical",
        "AVERAGEIFS(avg-values, test-values, condition, ...)",
        "The mean of the numbers whose rows meet every condition.",
        |e: &Eval<'_>, a: &[Expr]| {
            let (v, kind) = numbers_where(e, a)?;
            Ok(kind.value(mean(&v)?))
        }
    ),
    f!(
        "CHITEST",
        "statistical",
        "CHITEST(actual-values, expected-values)",
        "The probability of the values found, by those expected.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let (rows, cols) = e.arg(at(a, 0)?).shape();
            if e.arg(at(a, 1)?).shape() != (rows, cols) {
                return Err(ErrorKind::NotAvailable);
            }
            let mut sum = 0.0;
            for (actual, expected) in pairs(e, a)? {
                sum += divided((actual - expected).powi(2), expected)?;
            }
            let freedom = match (rows, cols) {
                (1, 1) => return Err(ErrorKind::NotAvailable),
                (1, n) | (n, 1) => n - 1,
                (n, m) => (n - 1) * (m - 1),
            };
            Ok(Value::Number(chi_above(e, sum, freedom as f64)?))
        }
    ),
    f!(
        "CORREL",
        "statistical",
        "CORREL(x-values, y-values)",
        "How closely one set of values goes with another, from -1 to 1.",
        |e: &Eval<'_>, a: &[Expr]| Ok(Value::Number(Together::of(e, a)?.correlation()?))
    ),
    f!(
        "COUNTIFS",
        "statistical",
        "COUNTIFS(test-values, condition, ...)",
        "How many rows meet every condition.",
        |e: &Eval<'_>, a: &[Expr]| { Ok(Value::Number(places_of_all(e, a, None)?.len() as f64)) }
    ),
    f!(
        "COVAR",
        "statistical",
        "COVAR(dataset-1, dataset-2)",
        "How much two sets of numbers change together.",
        |e: &Eval<'_>, a: &[Expr]| {
            let both = Together::of(e, a)?;
            Ok(Value::Number(significant(both.xy / both.count)))
        }
    ),
    f!(
        "DEVSQ",
        "statistical",
        "DEVSQ(number, ...)",
        "The sum of the squares of how far the numbers are from their mean.",
        |e: &Eval<'_>, a: &[Expr]| {
            let v = numbers(e, a)?;
            Ok(Value::Number(variance(&v, false)? * v.len() as f64))
        }
    ),
    f!(
        "FISHER",
        "statistical",
        "FISHER(x-value)",
        "The transformation of Fisher of a correlation.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let x = num(e, at(a, 0)?)?;
            if x.abs() >= 1.0 {
                return Err(ErrorKind::Number);
            }
            Ok(Value::Number(x.atanh()))
        }
    ),
    f!(
        "FISHERINV",
        "statistical",
        "FISHERINV(y-value)",
        "The correlation that a transformation of Fisher comes from.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Number(num(e, at(a, 0)?)?.tanh()))
        }
    ),
    f!(
        "FORECAST",
        "statistical",
        "FORECAST(x-value, y-values, x-values)",
        "The y-value of a number on the line that goes nearest to others.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let line = Together::of(e, a.get(1..).unwrap_or_default())?;
            Ok(Value::Number(line.line_at(num(e, at(a, 0)?)?)?))
        }
    ),
    f!(
        "GEOMEAN",
        "statistical",
        "GEOMEAN(pos-num, ...)",
        "The geometric mean of the numbers.",
        |e: &Eval<'_>, a: &[Expr]| {
            let v = numbers(e, a)?;
            if v.is_empty() || v.iter().any(|x| *x <= 0.0) {
                return Err(ErrorKind::Number);
            }
            let logarithms: Vec<f64> = v.iter().map(|x| x.ln()).collect();
            Ok(Value::Number(significant(mean(&logarithms)?.exp())))
        }
    ),
    f!(
        "HARMEAN",
        "statistical",
        "HARMEAN(pos-num, ...)",
        "The harmonic mean of the numbers.",
        |e: &Eval<'_>, a: &[Expr]| {
            let v = numbers(e, a)?;
            if v.is_empty() || v.iter().any(|x| *x <= 0.0) {
                return Err(ErrorKind::Number);
            }
            let parts: Vec<f64> = v.iter().map(|x| 1.0 / x).collect();
            Ok(Value::Number(significant(1.0 / mean(&parts)?)))
        }
    ),
    f!(
        "INTERCEPT",
        "statistical",
        "INTERCEPT(y-values, x-values)",
        "Where the line that goes nearest to the values is at 0.",
        |e: &Eval<'_>, a: &[Expr]| Ok(Value::Number(Together::of(e, a)?.line_at(0.0)?))
    ),
    f!(
        "MAXIFS",
        "statistical",
        "MAXIFS(range, criteria-range, criteria, ...)",
        "The largest number whose row meets every condition.",
        |e: &Eval<'_>, a: &[Expr]| {
            let (v, kind) = numbers_where(e, a)?;
            let most = v.into_iter().reduce(f64::max);
            Ok(kind.value(most.unwrap_or_default()))
        }
    ),
    f!(
        "MINIFS",
        "statistical",
        "MINIFS(range, criteria-range, criteria, ...)",
        "The smallest number whose row meets every condition.",
        |e: &Eval<'_>, a: &[Expr]| {
            let (v, kind) = numbers_where(e, a)?;
            let least = v.into_iter().reduce(f64::min);
            Ok(kind.value(least.unwrap_or_default()))
        }
    ),
    f!(
        "PEARSON",
        "statistical",
        "PEARSON(x-values, y-values)",
        "How closely one set of values goes with another, from -1 to 1.",
        |e: &Eval<'_>, a: &[Expr]| Ok(Value::Number(Together::of(e, a)?.correlation()?))
    ),
    f!(
        "PERCENTILE",
        "statistical",
        "PERCENTILE(value-set, percentile-value)",
        "The value at a part of the way through a set.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let (v, kind) = kinded(e, a.get(..1).unwrap_or_default())?;
            Ok(kind.value(part_of(&sorted(v)?, num(e, at(a, 1)?)?)?))
        }
    ),
    f!(
        "PERCENTRANK",
        "statistical",
        "PERCENTRANK(value-set, value, [significance])",
        "How far through a set a value is.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 3)?;
            let v = sorted(kinded(e, a.get(..1).unwrap_or_default())?.0)?;
            let value = num(e, at(a, 1)?)?;
            let digits = optional(e, a, 2, 3.0)?.trunc() as i64;
            if digits < 1 {
                return Err(ErrorKind::Number);
            }
            let after = v.partition_point(|x| *x < value);
            let next = v.get(after).copied().ok_or(ErrorKind::NotAvailable)?;
            let mut place = after as f64;
            if next != value {
                let before = after.checked_sub(1).and_then(|i| v.get(i));
                let before = before.ok_or(ErrorKind::NotAvailable)?;
                place += (value - before) / (next - before) - 1.0;
            }
            let part = place / (v.len() as f64 - 1.0).max(1.0);
            Ok(Value::Number(round_to(part, digits, f64::round)))
        }
    ),
    f!(
        "PERMUT",
        "statistical",
        "PERMUT(num-objects, num-elements)",
        "How many groups of some items there are, by their order too.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let (items, group) = (num(e, at(a, 0)?)?.trunc(), num(e, at(a, 1)?)?.trunc());
            if group < 0.0 || group > items {
                return Err(ErrorKind::Number);
            }
            let (mut out, mut i) = (1.0, 0.0);
            // It goes past the largest number after some hundred steps.
            while i < group {
                out *= items - i;
                if !out.is_finite() {
                    return Err(ErrorKind::Number);
                }
                i += 1.0;
            }
            Ok(Value::Number(out))
        }
    ),
    f!(
        "PERMUTATIONA",
        "statistical",
        "PERMUTATIONA(num-objects, num-elements)",
        "How many groups of some items there are, by their order too, when each may come again.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let (items, group) = (num(e, at(a, 0)?)?.trunc(), num(e, at(a, 1)?)?.trunc());
            let out = items.powf(group);
            if items < 0.0 || group < 0.0 || !out.is_finite() {
                return Err(ErrorKind::Number);
            }
            Ok(Value::Number(out))
        }
    ),
    f!(
        "PROB",
        "statistical",
        "PROB(num-set, probability-values, lower, [upper])",
        "The probability of the numbers from one to another, by that of each.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 4)?;
            let pairs = pairs(e, a.get(..2).unwrap_or_default())?;
            let all: f64 = pairs.iter().map(|p| p.1).sum();
            if significant(all) != 1.0 || pairs.iter().any(|p| p.1 < 0.0) {
                return Err(ErrorKind::Number);
            }
            let lower = num(e, at(a, 2)?)?;
            let upper = optional(e, a, 3, lower)?;
            let within = pairs.iter().filter(|p| p.0 >= lower && p.0 <= upper);
            Ok(Value::Number(significant(within.map(|p| p.1).sum())))
        }
    ),
    f!(
        "QUARTILE",
        "statistical",
        "QUARTILE(num-set, quartile-num)",
        "The value at a quarter, or at more of them, of the way through a set.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let (v, kind) = kinded(e, a.get(..1).unwrap_or_default())?;
            let part = num(e, at(a, 1)?)?.trunc() / 4.0;
            Ok(kind.value(part_of(&sorted(v)?, part)?))
        }
    ),
    f!(
        "RSQ",
        "statistical",
        "RSQ(y-values, x-values)",
        "The square of how closely one set of values goes with another.",
        |e: &Eval<'_>, a: &[Expr]| {
            Ok(Value::Number(Together::of(e, a)?.correlation()?.powi(2)))
        }
    ),
    f!(
        "SLOPE",
        "statistical",
        "SLOPE(y-values, x-values)",
        "The slope of the line that goes nearest to the values.",
        |e: &Eval<'_>, a: &[Expr]| Ok(Value::Number(Together::of(e, a)?.slope()?))
    ),
    f!(
        "STANDARDIZE",
        "statistical",
        "STANDARDIZE(num, average, stdev)",
        "How many deviations a number is from a mean.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let deviation = num(e, at(a, 2)?)?;
            if deviation <= 0.0 {
                return Err(ErrorKind::Number);
            }
            let far = num(e, at(a, 0)?)? - num(e, at(a, 1)?)?;
            Ok(Value::Number(far / deviation))
        }
    ),
    f!(
        "STDEVA",
        "statistical",
        "STDEVA(value, ...)",
        "The standard deviation of a sample, with text as 0.",
        |e: &Eval<'_>, a: &[Expr]| Ok(Value::Number(variance(&mixed(e, a)?, true)?.sqrt()))
    ),
    f!(
        "STDEVPA",
        "statistical",
        "STDEVPA(value, ...)",
        "The standard deviation of all the values, with text as 0.",
        |e: &Eval<'_>, a: &[Expr]| Ok(Value::Number(variance(&mixed(e, a)?, false)?.sqrt()))
    ),
    f!(
        "TTEST",
        "statistical",
        "TTEST(sample-1-values, sample-2-values, tails, test-type)",
        "The probability that two samples come from sets of the same mean.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 4, 4)?;
            Ok(Value::Number(t_test(e, a)?))
        }
    ),
    f!(
        "VARA",
        "statistical",
        "VARA(value, ...)",
        "The variance of a sample, with text as 0.",
        |e: &Eval<'_>, a: &[Expr]| Ok(Value::Number(variance(&mixed(e, a)?, true)?))
    ),
    f!(
        "VARPA",
        "statistical",
        "VARPA(value, ...)",
        "The variance of all the values, with text as 0.",
        |e: &Eval<'_>, a: &[Expr]| Ok(Value::Number(variance(&mixed(e, a)?, false)?))
    ),
    f!(
        "ZTEST",
        "statistical",
        "ZTEST(value-set, value, [stdev])",
        "The probability of a mean above that of the values, by a mean to test.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 3)?;
            let v = kinded(e, a.get(..1).unwrap_or_default())?.0;
            let deviation = match a.get(2) {
                None | Some(Expr::Omitted) => variance(&v, true)?.sqrt(),
                Some(x) => num(e, x)?,
            };
            if deviation <= 0.0 {
                return Err(ErrorKind::Number);
            }
            let far = mean(&v)? - num(e, at(a, 1)?)?;
            Ok(Value::Number(normal(
                -far / (deviation / (v.len() as f64).sqrt()),
            )))
        }
    ),
];
