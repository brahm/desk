// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The financial functions: loans, cash flows, the wear of assets and
//! bonds (B-042).

use super::dates::{Basis, day, months_after};
use super::*;

/// A number that has to be more than 0.
fn positive(e: &Eval<'_>, a: &[Expr], i: usize) -> Result<f64> {
    let n = num(e, at(a, i)?)?;
    if n > 0.0 {
        Ok(n)
    } else {
        Err(ErrorKind::Number)
    }
}

/// Whether a loan is paid at the start of each period.
fn at_start(e: &Eval<'_>, a: &[Expr], i: usize) -> Result<bool> {
    Ok(optional(e, a, i, 0.0)? != 0.0)
}

/// A number, or an error for one that no number is.
fn finite(n: f64) -> Result<Value> {
    if n.is_finite() {
        Ok(Value::Number(n))
    } else {
        Err(ErrorKind::Number)
    }
}

/// A loan or an annuity paid by equal amounts at one rate for each period.
/// What comes in is above 0 and what goes out below.
#[derive(Clone, Copy)]
struct Loan {
    rate: f64,
    /// Whether it is paid at the start of each period.
    at_start: bool,
}

impl Loan {
    /// How much 1 grows in some periods.
    fn growth(self, periods: f64) -> f64 {
        (periods * self.rate.ln_1p()).exp()
    }

    /// What payments of 1 for some periods amount to after them.
    fn payments(self, periods: f64) -> f64 {
        if self.rate == 0.0 {
            return periods;
        }
        let sum = (periods * self.rate.ln_1p()).exp_m1() / self.rate;
        if self.at_start {
            sum * (1.0 + self.rate)
        } else {
            sum
        }
    }

    fn payment(self, periods: f64, present: f64, future: f64) -> f64 {
        -(present * self.growth(periods) + future) / self.payments(periods)
    }

    fn future(self, periods: f64, payment: f64, present: f64) -> f64 {
        -(present * self.growth(periods) + payment * self.payments(periods))
    }

    fn present(self, periods: f64, payment: f64, future: f64) -> f64 {
        -(future + payment * self.payments(periods)) / self.growth(periods)
    }

    /// The part of the payments from one period to another that pays the
    /// loan back; the rest of them is interest.
    fn principal(self, payment: f64, present: f64, first: f64, last: f64) -> f64 {
        self.owed(payment, present, last) - self.owed(payment, present, first - 1.0)
    }

    /// What is still owed after the payments of some periods. Right after
    /// a payment at the start of a period, its interest is still to come.
    fn owed(self, payment: f64, present: f64, periods: f64) -> f64 {
        let owed = -self.future(periods, payment, present);
        if self.at_start && periods > 0.0 {
            owed / (1.0 + self.rate)
        } else {
            owed
        }
    }
}

/// The payment of one period of IPMT and PPMT, and its part that is
/// interest.
fn parts_of_payment(e: &Eval<'_>, a: &[Expr]) -> Result<(f64, f64)> {
    count(a, 4, 6)?;
    let loan = Loan {
        rate: num(e, at(a, 0)?)?,
        at_start: at_start(e, a, 5)?,
    };
    let period = num(e, at(a, 1)?)?.trunc();
    let periods = num(e, at(a, 2)?)?;
    let present = num(e, at(a, 3)?)?;
    if period < 1.0 || period > periods.ceil() {
        return Err(ErrorKind::Number);
    }
    let payment = loan.payment(periods, present, optional(e, a, 4, 0.0)?);
    // A payment at the start of the first period comes before any interest.
    let interest = if loan.at_start && period == 1.0 {
        0.0
    } else {
        -loan.owed(payment, present, period - 1.0) * loan.rate
    };
    Ok((payment, interest))
}

/// The payments of some periods of CUMIPMT and CUMPRINC, and their part
/// that pays the loan back.
fn parts_of_payments(e: &Eval<'_>, a: &[Expr]) -> Result<(f64, f64)> {
    count(a, 5, 6)?;
    let loan = Loan {
        rate: positive(e, a, 0)?,
        at_start: at_start(e, a, 5)?,
    };
    let periods = positive(e, a, 1)?;
    let present = num(e, at(a, 2)?)?;
    let first = num(e, at(a, 3)?)?.trunc();
    let last = num(e, at(a, 4)?)?.trunc();
    if first < 1.0 || last < first || last > periods.ceil() {
        return Err(ErrorKind::Number);
    }
    let payment = loan.payment(periods, present, 0.0);
    let principal = loan.principal(payment, present, first, last);
    Ok((payment * (last - first + 1.0), principal))
}

/// The rate above -100% nearest to a guess where `of` goes through 0.
fn rate_of(e: &Eval<'_>, guess: f64, cost: usize, of: impl Fn(f64) -> f64) -> Result<f64> {
    /// How much the next rate tried is larger or smaller.
    const STEP: f64 = 1.05;
    if guess <= -1.0 || !guess.is_finite() {
        return Err(ErrorKind::Number);
    }
    let tried = |rate: f64| {
        if e.context.spend(cost as u64 + 1) {
            Ok(of(rate))
        } else {
            Err(ErrorKind::Value)
        }
    };
    let start = tried(guess)?;
    if start == 0.0 {
        return Ok(guess);
    }
    let (mut up, mut down) = ((guess, start), (guess, start));
    let mut found = None;
    // From a rate of 10%, it goes past a thousand million percent.
    for _ in 0..350 {
        for (last, by) in [(&mut up, STEP), (&mut down, 1.0 / STEP)] {
            let rate = (1.0 + last.0) * by - 1.0;
            let next = (rate, tried(rate)?);
            if next.1.is_finite() && last.1.is_finite() && (next.1 > 0.0) != (last.1 > 0.0) {
                found = Some((*last, next));
                break;
            }
            *last = next;
        }
        if found.is_some() {
            break;
        }
    }
    let (mut low, mut high) = found.ok_or(ErrorKind::Number)?;
    // Half of the way each time, as far as two numbers have one between
    // them.
    for _ in 0..200 {
        let middle = low.0 + (high.0 - low.0) / 2.0;
        if middle == low.0 || middle == high.0 {
            break;
        }
        let value = tried(middle)?;
        if value == 0.0 {
            (low, high) = ((middle, value), (middle, value));
            break;
        }
        if (value > 0.0) == (low.1 > 0.0) {
            low = (middle, value);
        } else {
            high = (middle, value);
        }
    }
    let rate = if low.1.abs() < high.1.abs() {
        low.0
    } else {
        high.0
    };
    // What is left of a rate of 0 is the last digit of 1.
    Ok(if rate.abs() < f64::EPSILON { 0.0 } else { rate })
}

/// The cash flows of IRR and MIRR: some come in and some go out.
fn flows(e: &Eval<'_>, a: &[Expr]) -> Result<Vec<f64>> {
    let flows = numbers(e, a.get(..1).ok_or(ErrorKind::Value)?)?;
    if flows.iter().any(|v| *v > 0.0) && flows.iter().any(|v| *v < 0.0) {
        Ok(flows)
    } else {
        Err(ErrorKind::Number)
    }
}

/// What cash flows are worth at the first of them.
fn worth(flows: &[f64], rate: f64) -> f64 {
    let by = 1.0 / (1.0 + rate);
    flows.iter().rev().fold(0.0, |sum, v| sum * by + v)
}

/// The cash flows of XIRR and XNPV with the years from the first to each.
fn dated_flows(e: &Eval<'_>, flows: &Expr, dates: &Expr) -> Result<Vec<(f64, f64)>> {
    let (flows, dates) = (e.arg(flows), e.arg(dates));
    let (flows, dates) = (flows.values(), dates.values());
    if flows.len() != dates.len() {
        return Err(ErrorKind::Number);
    }
    let mut out = Vec::new();
    let mut first = None;
    for (flow, on) in flows.into_iter().zip(dates) {
        let on = match on {
            Value::Text(t) => e.context.read_date(t).ok_or(ErrorKind::Value)?,
            Value::Empty | Value::Bool(_) => return Err(ErrorKind::Value),
            v => v.to_number()?,
        }
        .floor();
        let days = on - *first.get_or_insert(on);
        if days < 0.0 {
            return Err(ErrorKind::Number);
        }
        match flow {
            Value::Empty | Value::Text(_) => return Err(ErrorKind::Value),
            v => out.push((v.to_number()?, days / 365.0)),
        }
    }
    Ok(out)
}

fn worth_by_date(flows: &[(f64, f64)], rate: f64) -> f64 {
    flows
        .iter()
        .map(|(flow, years)| flow / (1.0 + rate).powf(*years))
        .sum()
}

/// An asset that loses its value over its life.
struct Asset {
    cost: f64,
    salvage: f64,
    life: f64,
}

impl Asset {
    fn of(e: &Eval<'_>, a: &[Expr]) -> Result<Self> {
        let out = Self {
            cost: num(e, at(a, 0)?)?,
            salvage: num(e, at(a, 1)?)?,
            life: positive(e, a, 2)?,
        };
        if out.cost < 0.0 || out.salvage < 0.0 {
            return Err(ErrorKind::Number);
        }
        Ok(out)
    }

    /// A period of its life, from 1.
    fn period(&self, e: &Eval<'_>, a: &[Expr], last: f64) -> Result<f64> {
        let period = num(e, at(a, 3)?)?.trunc();
        if period < 1.0 || period > last {
            return Err(ErrorKind::Number);
        }
        Ok(period)
    }

    /// What it is worth after some periods that each take the same part of
    /// its value.
    fn after(&self, periods: f64, part: f64) -> f64 {
        (self.cost * (1.0 - part).powf(periods)).max(self.salvage.min(self.cost))
    }

    /// The part of its value that a period takes.
    fn part(&self, e: &Eval<'_>, a: &[Expr], i: usize) -> Result<f64> {
        let factor = optional(e, a, i, 2.0)?;
        if factor > 0.0 {
            Ok((factor / self.life).min(1.0))
        } else {
            Err(ErrorKind::Number)
        }
    }
}

/// How many payments of interest a bond has in a year.
fn frequency(e: &Eval<'_>, a: &[Expr], i: usize) -> Result<f64> {
    let n = num(e, at(a, i)?)?.trunc();
    if [1.0, 2.0, 4.0].contains(&n) {
        Ok(n)
    } else {
        Err(ErrorKind::Number)
    }
}

/// Two dates, the first before the other.
fn span(e: &Eval<'_>, a: &[Expr], from: usize, to: usize) -> Result<(i64, i64)> {
    let (from, to) = (day(e, at(a, from)?)?, day(e, at(a, to)?)?);
    if from < to {
        Ok((from, to))
    } else {
        Err(ErrorKind::Number)
    }
}

/// The years between two dates, the first before the other, by the basis
/// that an argument names.
fn years(e: &Eval<'_>, a: &[Expr], from: usize, to: usize, basis: usize) -> Result<f64> {
    let (from, to) = span(e, a, from, to)?;
    Ok(Basis::of(e, a, basis)?.years(from, to))
}

/// Where the day that a bond is paid for stands between two payments of
/// its interest.
struct Coupons {
    /// The payments in a year.
    frequency: f64,
    /// The payments still to come.
    left: f64,
    /// The days from the payment before.
    since: f64,
    /// The days to the next one.
    until: f64,
    /// The days between the two.
    days: f64,
}

impl Coupons {
    /// Those of a bond, with the dates in the first two arguments.
    fn of(e: &Eval<'_>, a: &[Expr], frequency_at: usize) -> Result<Self> {
        let (settle, maturity) = span(e, a, 0, 1)?;
        let frequency = frequency(e, a, frequency_at)?;
        let basis = Basis::of(e, a, frequency_at + 1)?;
        let months = 12 / frequency as i64;
        // A bond that ends with a month pays at the end of the others too.
        let (_, _, next_day) = date_from_days(maturity + 1);
        let paid = |before: i64| {
            if next_day == 1 {
                months_after(maturity + 1, -before * months).map(|d| d - 1)
            } else {
                months_after(maturity, -before * months)
            }
        };
        let mut left = ((maturity - settle) * i64::from(frequency as i32) / 366).max(1);
        while paid(left)? > settle {
            left += 1;
        }
        let (previous, next) = (paid(left)?, paid(left - 1)?);
        let since = basis.days(previous, settle);
        let days = match basis {
            Basis::Actual => (next - previous) as f64,
            Basis::Actual365 => 365.0 / frequency,
            _ => 360.0 / frequency,
        };
        let until = match basis {
            Basis::Thirty | Basis::ThirtyEurope => days - since,
            _ => (next - settle) as f64,
        };
        Ok(Self {
            frequency,
            left: left as f64,
            since,
            until,
            days,
        })
    }

    /// The price of 100 at a yield, with the interest since the payment
    /// before.
    fn full_price(&self, rate: f64, wanted: f64, redemption: f64) -> f64 {
        let interest = 100.0 * rate / self.frequency;
        let part = self.until / self.days;
        let each = wanted / self.frequency;
        if self.left <= 1.0 {
            return (redemption + interest) / (1.0 + part * each);
        }
        // The payments all put at the next one, and from it to today.
        let after = self.left - 1.0;
        let by_then = (1.0 + each).powf(-after);
        let payments = if each == 0.0 {
            self.left
        } else {
            1.0 + (1.0 - by_then) / each
        };
        (redemption * by_then + interest * payments) * (1.0 + each).powf(-part)
    }

    /// The price of 100 at a yield.
    fn price(&self, rate: f64, wanted: f64, redemption: f64) -> f64 {
        self.full_price(rate, wanted, redemption)
            - 100.0 * rate / self.frequency * self.since / self.days
    }
}

/// A function that gives something of the coupons of a bond.
fn of_coupons(e: &Eval<'_>, a: &[Expr], of: fn(&Coupons) -> f64) -> Result<Value> {
    count(a, 3, 4)?;
    Ok(Value::Number(of(&Coupons::of(e, a, 2)?)))
}

/// The mean time in years to the payments of a bond, and what a payment
/// grows until the next at its yield.
fn mean_time(e: &Eval<'_>, a: &[Expr]) -> Result<(f64, f64)> {
    count(a, 5, 6)?;
    let coupons = Coupons::of(e, a, 4)?;
    let interest = positive(e, a, 2)? * 100.0 / coupons.frequency;
    let each = 1.0 + positive(e, a, 3)? / coupons.frequency;
    if !e.context.spend(coupons.left as u64) {
        return Err(ErrorKind::Value);
    }
    let (mut all, mut by_time) = (0.0, 0.0);
    for i in 0..coupons.left as i32 {
        let time = f64::from(i) + coupons.until / coupons.days;
        let last = f64::from(i) + 1.0 == coupons.left;
        let paid = interest + if last { 100.0 } else { 0.0 };
        let worth = paid / each.powf(time);
        all += worth;
        by_time += worth * time;
    }
    Ok((by_time / all / coupons.frequency, each))
}

/// The functions.
pub(super) static FINANCIAL: &[FunctionInfo] = &[
    f!(
        "ACCRINT",
        "financial",
        "ACCRINT(issue, first, settle, annual-rate, par, frequency, [days-basis])",
        "The interest of a security that pays it at each period, from its issue.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 6, 7)?;
            span(e, a, 0, 1)?;
            frequency(e, a, 5)?;
            let years = years(e, a, 0, 2, 6)?;
            let par = optional(e, a, 4, 1_000.0)?;
            finite(par * positive(e, a, 3)? * years)
        }
    ),
    f!(
        "ACCRINTM",
        "financial",
        "ACCRINTM(issue, settle, annual-rate, par, [days-basis])",
        "The interest of a security that pays it at the end, from its issue.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 4, 5)?;
            let years = years(e, a, 0, 1, 4)?;
            finite(optional(e, a, 3, 1_000.0)? * positive(e, a, 2)? * years)
        }
    ),
    f!(
        "BONDDURATION",
        "financial",
        "BONDDURATION(settle, maturity, annual-rate, annual-yield, frequency, [days-basis])",
        "The mean time to the payments of a bond, by what each is worth.",
        |e: &Eval<'_>, a: &[Expr]| finite(mean_time(e, a)?.0)
    ),
    f!(
        "BONDMDURATION",
        "financial",
        "BONDMDURATION(settle, maturity, annual-rate, annual-yield, frequency, [days-basis])",
        "How much the price of a bond changes when its yield changes by 1%.",
        |e: &Eval<'_>, a: &[Expr]| {
            let (time, each) = mean_time(e, a)?;
            finite(time / each)
        }
    ),
    f!(
        "COUPDAYBS",
        "financial",
        "COUPDAYBS(settle, maturity, frequency, [days-basis])",
        "The days from the last payment of interest to the settlement.",
        |e: &Eval<'_>, a: &[Expr]| of_coupons(e, a, |c| c.since)
    ),
    f!(
        "COUPDAYS",
        "financial",
        "COUPDAYS(settle, maturity, frequency, [days-basis])",
        "The days between the payments of interest around the settlement.",
        |e: &Eval<'_>, a: &[Expr]| of_coupons(e, a, |c| c.days)
    ),
    f!(
        "COUPDAYSNC",
        "financial",
        "COUPDAYSNC(settle, maturity, frequency, [days-basis])",
        "The days from the settlement to the next payment of interest.",
        |e: &Eval<'_>, a: &[Expr]| of_coupons(e, a, |c| c.until)
    ),
    f!(
        "COUPNUM",
        "financial",
        "COUPNUM(settle, maturity, frequency, [days-basis])",
        "How many payments of interest there are until the maturity.",
        |e: &Eval<'_>, a: &[Expr]| of_coupons(e, a, |c| c.left)
    ),
    f!(
        "CUMIPMT",
        "financial",
        "CUMIPMT(periodic-rate, num-periods, present-value, starting-per, ending-per, [when-due])",
        "The interest in the payments of a loan from one period to another.",
        |e: &Eval<'_>, a: &[Expr]| {
            let (paid, principal) = parts_of_payments(e, a)?;
            finite(paid - principal)
        }
    ),
    f!(
        "CUMPRINC",
        "financial",
        "CUMPRINC(periodic-rate, num-periods, present-value, starting-per, ending-per, [when-due])",
        "What the payments from one period to another pay back of a loan.",
        |e: &Eval<'_>, a: &[Expr]| finite(parts_of_payments(e, a)?.1)
    ),
    f!(
        "DB",
        "financial",
        "DB(cost, salvage, life, depr-period, [first-year-months])",
        "The depreciation of a period, a fixed part of what the asset is worth.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 4, 5)?;
            let asset = Asset::of(e, a)?;
            let months = optional(e, a, 4, 12.0)?.trunc();
            if !(1.0..=12.0).contains(&months) {
                return Err(ErrorKind::Number);
            }
            // A first year with fewer months leaves the others for one more.
            let last = asset.life.ceil() + if months < 12.0 { 1.0 } else { 0.0 };
            let period = asset.period(e, a, last)?;
            if asset.cost == 0.0 {
                return Ok(Value::Number(0.0));
            }
            let part = 1.0 - (asset.salvage / asset.cost).powf(1.0 / asset.life);
            let part = round_to(part, 3, f64::round);
            let first = part * months / 12.0;
            let lost = if period == 1.0 {
                asset.cost * first
            } else {
                asset.cost * (1.0 - first) * (1.0 - part).powf(period - 2.0) * part
            };
            let late = period > asset.life.ceil();
            finite(if late {
                lost * (12.0 - months) / 12.0
            } else {
                lost
            })
        }
    ),
    f!(
        "DDB",
        "financial",
        "DDB(cost, salvage, life, depr-period, [depr-factor])",
        "The depreciation of a period, by default at twice the even rate.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 4, 5)?;
            let asset = Asset::of(e, a)?;
            let period = asset.period(e, a, asset.life.ceil())?;
            let part = asset.part(e, a, 4)?;
            finite(asset.after(period - 1.0, part) - asset.after(period, part))
        }
    ),
    f!(
        "DISC",
        "financial",
        "DISC(settle, maturity, price, redemption, [days-basis])",
        "The rate of the discount of a security that pays no interest.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 4, 5)?;
            let (price, redemption) = (positive(e, a, 2)?, positive(e, a, 3)?);
            finite((redemption - price) / redemption / years(e, a, 0, 1, 4)?)
        }
    ),
    f!(
        "EFFECT",
        "financial",
        "EFFECT(nominal-rate, num-periods-year)",
        "The rate of a year that a nominal rate comes to.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let periods = positive(e, a, 1)?;
            finite((periods * (num(e, at(a, 0)?)? / periods).ln_1p()).exp_m1())
        }
    ),
    f!(
        "FV",
        "financial",
        "FV(rate, periods, payment, [present-value], [when-due])",
        "The future value of an investment.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 5)?;
            let loan = Loan {
                rate: num(e, at(a, 0)?)?,
                at_start: at_start(e, a, 4)?,
            };
            let (periods, payment) = (num(e, at(a, 1)?)?, num(e, at(a, 2)?)?);
            finite(loan.future(periods, payment, optional(e, a, 3, 0.0)?))
        }
    ),
    f!(
        "INTRATE",
        "financial",
        "INTRATE(settle, maturity, invest-amount, maturity-amt, [days-basis])",
        "The rate of a security that pays its interest at the end.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 4, 5)?;
            let (paid, back) = (positive(e, a, 2)?, positive(e, a, 3)?);
            finite((back - paid) / paid / years(e, a, 0, 1, 4)?)
        }
    ),
    f!(
        "IPMT",
        "financial",
        "IPMT(periodic-rate, period, num-periods, present-value, [future-value], [when-due])",
        "The interest in one payment of a loan.",
        |e: &Eval<'_>, a: &[Expr]| { finite(parts_of_payment(e, a)?.1) }
    ),
    f!(
        "IRR",
        "financial",
        "IRR(flows-range, [estimate])",
        "The rate that cash flows at even times come to.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            let flows = flows(e, a)?;
            let guess = optional(e, a, 1, 0.1)?;
            let rate = rate_of(e, guess, flows.len(), |rate| worth(&flows, rate))?;
            finite(rate)
        }
    ),
    f!(
        "ISPMT",
        "financial",
        "ISPMT(periodic-rate, period, num-periods, present-value)",
        "The interest of a period in a loan paid back by even parts.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 4, 4)?;
            let part = num(e, at(a, 1)?)? / positive(e, a, 2)?;
            finite(num(e, at(a, 3)?)? * num(e, at(a, 0)?)? * (part - 1.0))
        }
    ),
    f!(
        "MIRR",
        "financial",
        "MIRR(flows-range, finance-rate, reinvest-rate)",
        "The rate of cash flows, with one for what is owed and another for what is saved.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let flows = flows(e, a)?;
            let part = |of: fn(f64, f64) -> f64| -> Vec<f64> {
                flows.iter().map(|v| of(*v, 0.0)).collect()
            };
            let owed = worth(&part(f64::min), num(e, at(a, 1)?)?);
            let saved = num(e, at(a, 2)?)?;
            let periods = flows.len() as f64 - 1.0;
            let saved = worth(&part(f64::max), saved) * (1.0 + saved).powf(periods);
            finite((saved / -owed).powf(1.0 / periods) - 1.0)
        }
    ),
    f!(
        "NOMINAL",
        "financial",
        "NOMINAL(effective-int-rate, num-periods-year)",
        "The nominal rate that comes to a rate of a year.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let periods = positive(e, a, 1)?;
            finite(periods * (num(e, at(a, 0)?)?.ln_1p() / periods).exp_m1())
        }
    ),
    f!(
        "NPER",
        "financial",
        "NPER(periodic-rate, payment, present-value, [future-value], [when-due])",
        "How many payments a loan or an investment takes.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 5)?;
            let rate = num(e, at(a, 0)?)?;
            let payment = num(e, at(a, 1)?)?;
            let present = num(e, at(a, 2)?)?;
            let future = optional(e, a, 3, 0.0)?;
            if rate == 0.0 {
                return finite(-(present + future) / payment);
            }
            let start = if at_start(e, a, 4)? { rate } else { 0.0 };
            let paid = payment * (1.0 + start);
            let growth = (paid - future * rate) / (paid + present * rate);
            finite(growth.ln() / rate.ln_1p())
        }
    ),
    f!(
        "NPV",
        "financial",
        "NPV(rate, cash-flow, ...)",
        "The net present value of cash flows.",
        |e: &Eval<'_>, a: &[Expr]| {
            at(a, 1)?;
            let rate = num(e, at(a, 0)?)?;
            let flows = numbers(e, a.get(1..).unwrap_or_default())?;
            finite(worth(&flows, rate) / (1.0 + rate))
        }
    ),
    f!(
        "PMT",
        "financial",
        "PMT(rate, periods, present-value, [future-value], [when-due])",
        "The payment of a loan for each period.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 5)?;
            let loan = Loan {
                rate: num(e, at(a, 0)?)?,
                at_start: at_start(e, a, 4)?,
            };
            let (periods, present) = (num(e, at(a, 1)?)?, num(e, at(a, 2)?)?);
            finite(loan.payment(periods, present, optional(e, a, 3, 0.0)?))
        }
    ),
    f!(
        "PPMT",
        "financial",
        "PPMT(periodic-rate, period, num-periods, present-value, [future-value], [when-due])",
        "What one payment pays back of a loan.",
        |e: &Eval<'_>, a: &[Expr]| {
            let (payment, interest) = parts_of_payment(e, a)?;
            finite(payment - interest)
        }
    ),
    f!(
        "PRICE",
        "financial",
        "PRICE(settle, maturity, annual-rate, annual-yield, redemption, frequency, [days-basis])",
        "The price of 100 of a security that pays interest at each period.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 6, 7)?;
            let coupons = Coupons::of(e, a, 5)?;
            let (rate, wanted) = (positive(e, a, 2)?, positive(e, a, 3)?);
            finite(coupons.price(rate, wanted, positive(e, a, 4)?))
        }
    ),
    f!(
        "PRICEDISC",
        "financial",
        "PRICEDISC(settle, maturity, annual-yield, redemption, [days-basis])",
        "The price of 100 of a security sold at a discount, with no interest.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 4, 5)?;
            let years = years(e, a, 0, 1, 4)?;
            finite(positive(e, a, 3)? * (1.0 - positive(e, a, 2)? * years))
        }
    ),
    f!(
        "PRICEMAT",
        "financial",
        "PRICEMAT(settle, maturity, issue, annual-rate, annual-yield, [days-basis])",
        "The price of 100 of a security that pays its interest at the end.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 5, 6)?;
            let (rate, wanted) = (positive(e, a, 3)?, positive(e, a, 4)?);
            let years = |from, to| years(e, a, from, to, 5);
            let paid = 1.0 + years(2, 1)? * rate;
            let price = paid / (1.0 + years(0, 1)? * wanted) - years(2, 0)? * rate;
            finite(100.0 * price)
        }
    ),
    f!(
        "PV",
        "financial",
        "PV(rate, periods, payment, [future-value], [when-due])",
        "The present value of an investment.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 5)?;
            let loan = Loan {
                rate: num(e, at(a, 0)?)?,
                at_start: at_start(e, a, 4)?,
            };
            let (periods, payment) = (num(e, at(a, 1)?)?, num(e, at(a, 2)?)?);
            finite(loan.present(periods, payment, optional(e, a, 3, 0.0)?))
        }
    ),
    f!(
        "RATE",
        "financial",
        "RATE(num-periods, payment, present-value, [future-value], [when-due], [estimate])",
        "The rate of each period of a loan or an investment.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 6)?;
            let periods = positive(e, a, 0)?;
            let (payment, present) = (num(e, at(a, 1)?)?, num(e, at(a, 2)?)?);
            let future = optional(e, a, 3, 0.0)?;
            let at_start = at_start(e, a, 4)?;
            let rate = rate_of(e, optional(e, a, 5, 0.1)?, 1, |rate| {
                Loan { rate, at_start }.future(periods, payment, present) - future
            })?;
            finite(rate)
        }
    ),
    f!(
        "RECEIVED",
        "financial",
        "RECEIVED(settle, maturity, invest-amount, annual-rate, [days-basis])",
        "What a security that pays its interest at the end gives back.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 4, 5)?;
            let years = years(e, a, 0, 1, 4)?;
            let kept = 1.0 - positive(e, a, 3)? * years;
            if kept <= 0.0 {
                return Err(ErrorKind::Number);
            }
            finite(num(e, at(a, 2)?)? / kept)
        }
    ),
    f!(
        "SLN",
        "financial",
        "SLN(cost, salvage, life)",
        "The depreciation of a period, the same in each.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let asset = Asset::of(e, a)?;
            finite((asset.cost - asset.salvage) / asset.life)
        }
    ),
    f!(
        "SYD",
        "financial",
        "SYD(cost, salvage, life, depr-period)",
        "The depreciation of a period, by the sum of the digits of the years.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 4, 4)?;
            let asset = Asset::of(e, a)?;
            let left = asset.life - asset.period(e, a, asset.life.ceil())? + 1.0;
            let years = asset.life * (asset.life + 1.0) / 2.0;
            finite((asset.cost - asset.salvage) * left / years)
        }
    ),
    f!(
        "VDB",
        "financial",
        "VDB(cost, salvage, life, starting-per, ending-per, [depr-factor], [no-switch])",
        "The depreciation from one time to another, even once that is more.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 5, 7)?;
            let asset = Asset::of(e, a)?;
            let (start, end) = (num(e, at(a, 3)?)?, num(e, at(a, 4)?)?);
            let part = asset.part(e, a, 5)?;
            let even = optional(e, a, 6, 0.0)? == 0.0;
            if start < 0.0 || end < start || end > asset.life {
                return Err(ErrorKind::Number);
            }
            if !e.context.spend(end.ceil() as u64) {
                return Err(ErrorKind::Value);
            }
            let floor = asset.salvage.min(asset.cost);
            let (mut worth, mut lost) = (asset.cost, 0.0);
            let mut period = 0.0;
            while period < end {
                let left = asset.life - period;
                let mut loss = worth * part;
                if even {
                    loss = loss.max((worth - floor) / left.max(1.0));
                }
                loss = loss.min(worth - floor);
                let share = end.min(period + 1.0) - start.max(period);
                lost += loss * share.max(0.0);
                worth -= loss;
                period += 1.0;
            }
            finite(lost)
        }
    ),
    f!(
        "XIRR",
        "financial",
        "XIRR(payments, dates, [guess])",
        "The rate of a year that cash flows at their dates come to.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 3)?;
            let flows = dated_flows(e, at(a, 0)?, at(a, 1)?)?;
            if !(flows.iter().any(|v| v.0 > 0.0) && flows.iter().any(|v| v.0 < 0.0)) {
                return Err(ErrorKind::Number);
            }
            let guess = optional(e, a, 2, 0.1)?;
            let cost = flows.len() * 4;
            finite(rate_of(e, guess, cost, |rate| worth_by_date(&flows, rate))?)
        }
    ),
    f!(
        "XNPV",
        "financial",
        "XNPV(discount, payments, dates)",
        "What cash flows at their dates are worth at the first.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let rate = num(e, at(a, 0)?)?;
            if rate <= -1.0 {
                return Err(ErrorKind::Number);
            }
            finite(worth_by_date(&dated_flows(e, at(a, 1)?, at(a, 2)?)?, rate))
        }
    ),
    f!(
        "YIELD",
        "financial",
        "YIELD(settle, maturity, annual-rate, price, redemption, frequency, [days-basis])",
        "The rate of a year of a security that pays interest at each period.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 6, 7)?;
            let coupons = Coupons::of(e, a, 5)?;
            let (rate, price) = (positive(e, a, 2)?, positive(e, a, 3)?);
            let redemption = positive(e, a, 4)?;
            finite(rate_of(e, rate, 4, |wanted| {
                coupons.price(rate, wanted, redemption) - price
            })?)
        }
    ),
    f!(
        "YIELDDISC",
        "financial",
        "YIELDDISC(settle, maturity, price, redemption, [days-basis])",
        "The rate of a year of a security sold at a discount, with no interest.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 4, 5)?;
            let (price, redemption) = (positive(e, a, 2)?, positive(e, a, 3)?);
            finite((redemption / price - 1.0) / years(e, a, 0, 1, 4)?)
        }
    ),
    f!(
        "YIELDMAT",
        "financial",
        "YIELDMAT(settle, maturity, issue, annual-rate, price, [days-basis])",
        "The rate of a year of a security that pays its interest at the end.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 5, 6)?;
            let (rate, price) = (positive(e, a, 3)?, positive(e, a, 4)?);
            let years = |from, to| years(e, a, from, to, 5);
            let paid = price / 100.0 + years(2, 0)? * rate;
            let back = 1.0 + years(2, 1)? * rate;
            finite((back / paid - 1.0) / years(0, 1)?)
        }
    ),
];
