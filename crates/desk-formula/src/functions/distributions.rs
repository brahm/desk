// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The distributions of probability of the statistical functions, by the
//! gamma, beta and error functions (B-042).

use std::f64::consts::{PI, SQRT_2};

use super::*;

/// How many terms a series or a fraction may take.
const MOST_TERMS: u32 = 20_000;

/// The smallest number that a step of a continued fraction may be.
const TINY: f64 = 1e-300;

/// What each value of a distribution takes from the limit of work.
const WORK: u64 = 200;

fn spend(e: &Eval<'_>, times: u64) -> Result<()> {
    if e.context.spend(WORK * times) {
        Ok(())
    } else {
        Err(ErrorKind::Value)
    }
}

/// A value, with the terms it took taken from the limit of work.
fn took<T>(e: &Eval<'_>, terms: u32, value: T) -> Result<T> {
    if e.context.spend(u64::from(terms)) {
        Ok(value)
    } else {
        Err(ErrorKind::Value)
    }
}

/// The value of a continued fraction, from the terms `a` and `b` of each
/// step after the first (the method of Lentz).
fn fraction(e: &Eval<'_>, first: f64, terms: impl Fn(f64) -> (f64, f64)) -> Result<f64> {
    let not_zero = |n: f64| if n.abs() < TINY { TINY } else { n };
    let mut value = not_zero(first);
    let (mut c, mut d) = (value, 0.0);
    for i in 1..=MOST_TERMS {
        let (a, b) = terms(f64::from(i));
        d = 1.0 / not_zero(b + a * d);
        c = not_zero(b + a / c);
        let by = c * d;
        value *= by;
        if (by - 1.0).abs() < 1e-16 {
            return took(e, i, value);
        }
    }
    // It goes on around the last digits, or never came near.
    took(e, MOST_TERMS, 0.0).and(Err(ErrorKind::Number))
}

/// The part of the gamma function of `a` below `x` and the part above it,
/// each accurate when it is small.
pub(super) fn gamma_parts(e: &Eval<'_>, a: f64, x: f64) -> Result<(f64, f64)> {
    if x <= 0.0 {
        return Ok((0.0, 1.0));
    }
    let scale = (a * x.ln() - x - libm::lgamma(a)).exp();
    if x < a + 1.0 {
        let mut term = 1.0 / a;
        let mut sum = term;
        for i in 1..=MOST_TERMS {
            term *= x / (a + f64::from(i));
            sum += term;
            if term < sum * 1e-17 {
                let below = sum * scale;
                return took(e, i, (below, 1.0 - below));
            }
        }
        return took(e, MOST_TERMS, (0.0, 0.0)).and(Err(ErrorKind::Number));
    }
    let b = x + 1.0 - a;
    let above = scale / fraction(e, b, |i| (-i * (i - a), b + 2.0 * i))?;
    Ok((1.0 - above, above))
}

/// The part of the beta function of `a` and `b` below `x`, from 0 to 1.
/// `rest` is 1 - x, which keeps its digits when x is near 1.
fn beta_part(e: &Eval<'_>, a: f64, b: f64, x: f64, rest: f64) -> Result<f64> {
    if x <= 0.0 {
        return Ok(0.0);
    }
    if rest <= 0.0 {
        return Ok(1.0);
    }
    // The fraction ends soon only below this, and gives the other part
    // above it.
    if x > (a + 1.0) / (a + b + 2.0) {
        Ok(1.0 - beta_below(e, b, a, rest, x)?)
    } else {
        beta_below(e, a, b, x, rest)
    }
}

/// [`beta_part`] by its continued fraction.
fn beta_below(e: &Eval<'_>, a: f64, b: f64, x: f64, rest: f64) -> Result<f64> {
    let scale = libm::lgamma(a + b) - libm::lgamma(a) - libm::lgamma(b);
    let scale = (scale + a * x.ln() + b * rest.ln()).exp();
    let value = fraction(e, 1.0, |i| {
        let m = (i / 2.0).floor();
        let of = a + 2.0 * m;
        let term = if i % 2.0 == 0.0 {
            m * (b - m) * x / ((of - 1.0) * of)
        } else {
            -(a + m) * (a + b + m) * x / (of * (of + 1.0))
        };
        (term, 1.0)
    })?;
    Ok(scale / a / value)
}

/// The probability below a value in the normal distribution of mean 0 and
/// deviation 1.
pub(super) fn normal(z: f64) -> f64 {
    libm::erfc(-z / SQRT_2) / 2.0
}

/// How dense that distribution is at a value.
pub(super) fn normal_density(z: f64) -> f64 {
    (-z * z / 2.0).exp() / (2.0 * PI).sqrt()
}

/// The place between two others where `of`, which only grows or only gets
/// smaller, comes to a value.
fn place(low: f64, high: f64, value: f64, of: impl Fn(f64) -> Result<f64>) -> Result<f64> {
    let (mut low, mut high) = (low, high);
    let grows = of(low)? < of(high)?;
    for _ in 0..1_100 {
        let middle = low + (high - low) / 2.0;
        if middle == low || middle == high {
            break;
        }
        if (of(middle)? < value) == grows {
            low = middle;
        } else {
            high = middle;
        }
    }
    Ok(high)
}

/// The value below which there is a probability in the normal
/// distribution.
pub(super) fn normal_inverse(p: f64) -> Result<f64> {
    if p <= 0.0 || p >= 1.0 {
        return Err(ErrorKind::Number);
    }
    // The side below 0 keeps the digits of a small probability.
    let below = place(-40.0, 0.0, p.min(1.0 - p), |z| Ok(normal(z)))?;
    Ok(if p > 0.5 { -below } else { below })
}

/// The value above 0 where `of` comes to a probability.
fn inverse(e: &Eval<'_>, p: f64, of: impl Fn(f64) -> Result<f64>) -> Result<f64> {
    if p <= 0.0 || p >= 1.0 {
        return Err(ErrorKind::Number);
    }
    // About as many steps as a number has bits, and some to reach it.
    spend(e, 100)?;
    let grows = of(0.0)? < 0.5;
    let mut high = 1.0;
    while (of(high)? < p) == grows {
        high *= 2.0;
        if high > 1e300 {
            return Err(ErrorKind::Number);
        }
    }
    place(0.0, high, p, of)
}

/// A number that has to be more than 0.
fn positive(e: &Eval<'_>, a: &[Expr], i: usize) -> Result<f64> {
    let n = num(e, at(a, i)?)?;
    if n > 0.0 && n.is_finite() {
        Ok(n)
    } else {
        Err(ErrorKind::Number)
    }
}

/// A number that has to be 0 or more.
fn from_0(e: &Eval<'_>, a: &[Expr], i: usize) -> Result<f64> {
    let n = num(e, at(a, i)?)?;
    if n >= 0.0 {
        Ok(n)
    } else {
        Err(ErrorKind::Number)
    }
}

/// How many degrees of freedom there are, without decimals.
fn freedom(e: &Eval<'_>, a: &[Expr], i: usize) -> Result<f64> {
    let n = num(e, at(a, i)?)?.trunc();
    if n >= 1.0 {
        Ok(n)
    } else {
        Err(ErrorKind::Number)
    }
}

/// A probability from 0 to 1.
fn chance(e: &Eval<'_>, a: &[Expr], i: usize) -> Result<f64> {
    let p = num(e, at(a, i)?)?;
    if (0.0..=1.0).contains(&p) {
        Ok(p)
    } else {
        Err(ErrorKind::Number)
    }
}

fn result(e: &Eval<'_>, n: f64) -> Result<Value> {
    spend(e, 1)?;
    if n.is_finite() {
        Ok(Value::Number(n))
    } else {
        Err(ErrorKind::Number)
    }
}

/// The logarithm of how many groups of some items there are.
fn ln_combinations(items: f64, group: f64) -> f64 {
    libm::lgamma(items + 1.0) - libm::lgamma(group + 1.0) - libm::lgamma(items - group + 1.0)
}

/// `n` times the logarithm of `p`, which is 0 for none.
fn times_ln(n: f64, p: f64) -> f64 {
    if n == 0.0 { 0.0 } else { n * p.ln() }
}

/// The probability of at most some successes in some trials.
fn binomial(e: &Eval<'_>, successes: f64, trials: f64, p: f64) -> Result<f64> {
    if successes >= trials {
        return Ok(1.0);
    }
    beta_part(e, trials - successes, successes + 1.0, 1.0 - p, p)
}

/// The place of a value between the limits of a beta distribution, and
/// the limits, which start at the argument `i`.
fn limits(e: &Eval<'_>, a: &[Expr], i: usize) -> Result<(f64, f64)> {
    let (low, high) = (optional(e, a, i, 0.0)?, optional(e, a, i + 1, 1.0)?);
    if low < high {
        Ok((low, high))
    } else {
        Err(ErrorKind::Number)
    }
}

pub(super) fn chi_above(e: &Eval<'_>, x: f64, freedom: f64) -> Result<f64> {
    Ok(gamma_parts(e, freedom / 2.0, x / 2.0)?.1)
}

fn f_above(e: &Eval<'_>, x: f64, above: f64, below: f64) -> Result<f64> {
    let all = below + above * x;
    beta_part(e, below / 2.0, above / 2.0, below / all, above * x / all)
}

/// The probability of a value farther from 0 than one, on both sides, in
/// the distribution of Student.
pub(super) fn t_beyond(e: &Eval<'_>, x: f64, freedom: f64) -> Result<f64> {
    let all = freedom + x * x;
    beta_part(e, freedom / 2.0, 0.5, freedom / all, x * x / all)
}

/// The functions.
pub(super) static DISTRIBUTIONS: &[FunctionInfo] = &[
    f!(
        "BETADIST",
        "statistical",
        "BETADIST(x-value, alpha, beta, [x-lower], [x-upper])",
        "The probability up to a value in the beta distribution.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 5)?;
            let (low, high) = limits(e, a, 3)?;
            let x = num(e, at(a, 0)?)?;
            if x < low || x > high {
                return Err(ErrorKind::Number);
            }
            let (alpha, beta) = (positive(e, a, 1)?, positive(e, a, 2)?);
            let all = high - low;
            result(
                e,
                beta_part(e, alpha, beta, (x - low) / all, (high - x) / all)?,
            )
        }
    ),
    f!(
        "BETAINV",
        "statistical",
        "BETAINV(probability, alpha, beta, [x-lower], [x-upper])",
        "The value of a probability in the beta distribution.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 5)?;
            let (low, high) = limits(e, a, 3)?;
            let p = chance(e, a, 0)?;
            let (alpha, beta) = (positive(e, a, 1)?, positive(e, a, 2)?);
            if p == 0.0 || p == 1.0 {
                return Err(ErrorKind::Number);
            }
            spend(e, 100)?;
            let x = place(0.0, 1.0, p, |x| beta_part(e, alpha, beta, x, 1.0 - x))?;
            result(e, low + x * (high - low))
        }
    ),
    f!(
        "BINOMDIST",
        "statistical",
        "BINOMDIST(success-num, trials, prob-success, function-type)",
        "The probability of some successes, or of up to them, in some trials.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 4, 4)?;
            let (k, n) = (from_0(e, a, 0)?.trunc(), from_0(e, a, 1)?.trunc());
            let p = chance(e, a, 2)?;
            if k > n {
                return Err(ErrorKind::Number);
            }
            if boolean(e, at(a, 3)?)? {
                return result(e, binomial(e, k, n, p)?);
            }
            let of = times_ln(k, p) + times_ln(n - k, 1.0 - p);
            result(e, (ln_combinations(n, k) + of).exp())
        }
    ),
    f!(
        "CHIDIST",
        "statistical",
        "CHIDIST(x-value, degrees-freedom)",
        "The probability above a value in the chi-square distribution.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            result(e, chi_above(e, from_0(e, a, 0)?, freedom(e, a, 1)?)?)
        }
    ),
    f!(
        "CHIINV",
        "statistical",
        "CHIINV(probability, degrees-freedom)",
        "The value above which there is a probability in the chi-square distribution.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let freedom = freedom(e, a, 1)?;
            result(
                e,
                inverse(e, chance(e, a, 0)?, |x| chi_above(e, x, freedom))?,
            )
        }
    ),
    f!(
        "CONFIDENCE",
        "statistical",
        "CONFIDENCE(alpha, stdev, sample-size)",
        "How far from the mean of a sample that of all may be.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let z = normal_inverse(chance(e, a, 0)? / 2.0)?;
            let size = positive(e, a, 2)?.trunc();
            result(e, -z * positive(e, a, 1)? / size.sqrt())
        }
    ),
    f!(
        "CRITBINOM",
        "statistical",
        "CRITBINOM(trials, prob-success, alpha)",
        "The fewest successes with at least a probability of up to them.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let trials = from_0(e, a, 0)?.trunc();
            let (p, alpha) = (chance(e, a, 1)?, chance(e, a, 2)?);
            spend(e, 100)?;
            let (mut low, mut high) = (0.0, trials);
            while low < high {
                let middle = (low + (high - low) / 2.0).floor();
                // Two numbers past 2^53 may have no other between them.
                if middle == high || (middle == low && low + 1.0 == low) {
                    break;
                }
                if binomial(e, middle, trials, p)? >= alpha {
                    high = middle;
                } else {
                    low = middle + 1.0;
                }
            }
            result(e, high)
        }
    ),
    f!(
        "EXPONDIST",
        "statistical",
        "EXPONDIST(x-value, lambda, function-type)",
        "The probability up to a value, or how dense it is, in the exponential distribution.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let (x, lambda) = (from_0(e, a, 0)?, positive(e, a, 1)?);
            result(
                e,
                if boolean(e, at(a, 2)?)? {
                    -(-lambda * x).exp_m1()
                } else {
                    lambda * (-lambda * x).exp()
                },
            )
        }
    ),
    f!(
        "FDIST",
        "statistical",
        "FDIST(non-neg-x-value, d-f-numerator, d-f-denominator)",
        "The probability above a value in the F distribution.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let (above, below) = (freedom(e, a, 1)?, freedom(e, a, 2)?);
            result(e, f_above(e, from_0(e, a, 0)?, above, below)?)
        }
    ),
    f!(
        "FINV",
        "statistical",
        "FINV(prob, d-f-numerator, d-f-denominator)",
        "The value above which there is a probability in the F distribution.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let (above, below) = (freedom(e, a, 1)?, freedom(e, a, 2)?);
            result(
                e,
                inverse(e, chance(e, a, 0)?, |x| f_above(e, x, above, below))?,
            )
        }
    ),
    f!(
        "GAMMA",
        "statistical",
        "GAMMA(x-value)",
        "The gamma function of a number.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let x = num(e, at(a, 0)?)?;
            if x <= 0.0 && x.fract() == 0.0 {
                return Err(ErrorKind::Number);
            }
            result(e, libm::tgamma(x))
        }
    ),
    f!(
        "GAMMADIST",
        "statistical",
        "GAMMADIST(non-neg-x-value, alpha, beta, function-type)",
        "The probability up to a value, or how dense it is, in the gamma distribution.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 4, 4)?;
            let x = from_0(e, a, 0)?;
            let (alpha, beta) = (positive(e, a, 1)?, positive(e, a, 2)?);
            if boolean(e, at(a, 3)?)? {
                return result(e, gamma_parts(e, alpha, x / beta)?.0);
            }
            let ln = times_ln(alpha - 1.0, x / beta) - x / beta - libm::lgamma(alpha);
            result(e, ln.exp() / beta)
        }
    ),
    f!(
        "GAMMAINV",
        "statistical",
        "GAMMAINV(probability, alpha, beta)",
        "The value of a probability in the gamma distribution.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let (alpha, beta) = (positive(e, a, 1)?, positive(e, a, 2)?);
            let x = inverse(e, chance(e, a, 0)?, |x| Ok(gamma_parts(e, alpha, x)?.0))?;
            result(e, x * beta)
        }
    ),
    f!(
        "GAMMALN",
        "statistical",
        "GAMMALN(pos-x-value)",
        "The natural logarithm of the gamma function of a number.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            result(e, libm::lgamma(positive(e, a, 0)?))
        }
    ),
    f!(
        "LOGINV",
        "statistical",
        "LOGINV(probability, mean, stdev)",
        "The value of a probability in the distribution whose logarithm is normal.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let z = normal_inverse(chance(e, a, 0)?)?;
            result(e, (num(e, at(a, 1)?)? + z * positive(e, a, 2)?).exp())
        }
    ),
    f!(
        "LOGNORMDIST",
        "statistical",
        "LOGNORMDIST(pos-x-value, mean, stdev)",
        "The probability up to a value in the distribution whose logarithm is normal.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let x = positive(e, a, 0)?.ln();
            result(e, normal((x - num(e, at(a, 1)?)?) / positive(e, a, 2)?))
        }
    ),
    f!(
        "NEGBINOMDIST",
        "statistical",
        "NEGBINOMDIST(f-num, s-num, prob-success)",
        "The probability of some failures before some successes.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let (failures, successes) = (from_0(e, a, 0)?.trunc(), freedom(e, a, 1)?);
            let p = chance(e, a, 2)?;
            let ln = ln_combinations(failures + successes - 1.0, failures);
            result(
                e,
                (ln + times_ln(successes, p) + times_ln(failures, 1.0 - p)).exp(),
            )
        }
    ),
    f!(
        "NORMDIST",
        "statistical",
        "NORMDIST(num, average, stdev, function-type)",
        "The probability up to a value, or how dense it is, in the normal distribution.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 4, 4)?;
            let deviation = positive(e, a, 2)?;
            let z = (num(e, at(a, 0)?)? - num(e, at(a, 1)?)?) / deviation;
            result(
                e,
                if boolean(e, at(a, 3)?)? {
                    normal(z)
                } else {
                    normal_density(z) / deviation
                },
            )
        }
    ),
    f!(
        "NORMINV",
        "statistical",
        "NORMINV(probability, average, stdev)",
        "The value of a probability in the normal distribution.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let z = normal_inverse(chance(e, a, 0)?)?;
            result(e, num(e, at(a, 1)?)? + z * positive(e, a, 2)?)
        }
    ),
    f!(
        "NORMSDIST",
        "statistical",
        "NORMSDIST(num)",
        "The probability up to a value in the normal distribution of mean 0 and deviation 1.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            result(e, normal(num(e, at(a, 0)?)?))
        }
    ),
    f!(
        "NORMSINV",
        "statistical",
        "NORMSINV(probability)",
        "The value of a probability in the normal distribution of mean 0 and deviation 1.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            result(e, normal_inverse(chance(e, a, 0)?)?)
        }
    ),
    f!(
        "PHI",
        "statistical",
        "PHI(x-value)",
        "How dense the normal distribution of mean 0 and deviation 1 is at a value.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            result(e, normal_density(num(e, at(a, 0)?)?))
        }
    ),
    f!(
        "POISSON",
        "statistical",
        "POISSON(events, average, function-type)",
        "The probability of some events, or of up to them, by how many there are on average.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let (events, average) = (from_0(e, a, 0)?.trunc(), from_0(e, a, 1)?);
            result(
                e,
                if boolean(e, at(a, 2)?)? {
                    gamma_parts(e, events + 1.0, average)?.1
                } else {
                    (times_ln(events, average) - average - libm::lgamma(events + 1.0)).exp()
                },
            )
        }
    ),
    f!(
        "TDIST",
        "statistical",
        "TDIST(non-neg-x-value, degrees-freedom, tails)",
        "The probability beyond a value in the distribution of Student.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let beyond = t_beyond(e, from_0(e, a, 0)?, freedom(e, a, 1)?)?;
            result(
                e,
                match num(e, at(a, 2)?)?.trunc() as i64 {
                    1 => beyond / 2.0,
                    2 => beyond,
                    _ => return Err(ErrorKind::Number),
                },
            )
        }
    ),
    f!(
        "TINV",
        "statistical",
        "TINV(probability, degrees-freedom)",
        "The value beyond which there is a probability, on both sides, in the distribution of Student.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let freedom = freedom(e, a, 1)?;
            result(
                e,
                inverse(e, chance(e, a, 0)?, |x| t_beyond(e, x, freedom))?,
            )
        }
    ),
    f!(
        "WEIBULL",
        "statistical",
        "WEIBULL(non-neg-x-value, alpha, beta, function-type)",
        "The probability up to a value, or how dense it is, in the distribution of Weibull.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 4, 4)?;
            let (alpha, beta) = (positive(e, a, 1)?, positive(e, a, 2)?);
            let x = from_0(e, a, 0)? / beta;
            result(
                e,
                if boolean(e, at(a, 3)?)? {
                    -(-x.powf(alpha)).exp_m1()
                } else {
                    alpha / beta * x.powf(alpha - 1.0) * (-x.powf(alpha)).exp()
                },
            )
        }
    ),
];
