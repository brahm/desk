// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The functions of dates and durations that Numbers 16.0 has beside
//! those of the first documents (B-042).

use super::*;

/// The day of an argument, from 30 December 1899: a date or its text.
pub(super) fn day(e: &Eval<'_>, x: &Expr) -> Result<i64> {
    Ok(date(e, x)?.floor() as i64)
}

/// The length in days of an argument: a duration, its text or a number of
/// days.
fn duration(e: &Eval<'_>, x: &Expr) -> Result<f64> {
    match e.scalar(x) {
        Value::Text(t) => read_duration(&t).ok_or(ErrorKind::Value),
        v => v.to_number(),
    }
}

/// How many units of a duration there are in an argument.
fn in_units(e: &Eval<'_>, a: &[Expr], in_a_day: f64) -> Result<Value> {
    count(a, 1, 1)?;
    let n = duration(e, at(a, 0)?)? * in_a_day;
    Ok(Value::Number(significant(n)))
}

/// The day of the week, from 0 for Monday.
fn from_monday(day: i64) -> i64 {
    (day + 5).rem_euclid(7)
}

/// The week of a day by ISO 8601: that of the Thursday of its week.
pub(super) fn iso_week(day: i64) -> i64 {
    let thursday = day - from_monday(day) + 3;
    let (y, ..) = date_from_days(thursday);
    (thursday - days_from_date(y, 1, 1)) / 7 + 1
}

/// The days off that an argument names, those of the weekend left out.
fn days_off(e: &Eval<'_>, a: &[Expr], i: usize) -> Result<Vec<i64>> {
    let mut out = Vec::new();
    if let Some(x) = a.get(i) {
        for v in e.arg(x).values() {
            match v {
                Value::Empty => continue,
                Value::Text(t) => out.push(e.context.read_date(t).ok_or(ErrorKind::Value)?),
                v => out.push(in_reach(v.to_number()?)?),
            }
        }
    }
    let mut out: Vec<i64> = out.into_iter().map(|d| d.floor() as i64).collect();
    out.retain(|d| from_monday(*d) < 5);
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

/// How many days from Monday to Friday there are from one day to another,
/// both counted.
fn weekdays(from: i64, to: i64) -> i64 {
    let days = to - from + 1;
    let rest = (0..days % 7).filter(|i| from_monday(from + i) < 5).count();
    days / 7 * 5 + rest as i64
}

/// How the days of a year are counted in YEARFRAC and in the functions of
/// bonds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Basis {
    /// Months of 30 days, by the rules of the United States.
    Thirty,
    /// The days there are, in years as long as they are.
    Actual,
    /// The days there are, in years of 360 days.
    Actual360,
    /// The days there are, in years of 365 days.
    Actual365,
    /// Months of 30 days, by the rules of Europe.
    ThirtyEurope,
}

impl Basis {
    /// The argument that names it, 30/360 when it is left out.
    pub(super) fn of(e: &Eval<'_>, a: &[Expr], i: usize) -> Result<Self> {
        Ok(match optional(e, a, i, 0.0)?.trunc() as i64 {
            0 => Self::Thirty,
            1 => Self::Actual,
            2 => Self::Actual360,
            3 => Self::Actual365,
            4 => Self::ThirtyEurope,
            _ => return Err(ErrorKind::Number),
        })
    }

    /// The days from one day to a later one.
    pub(super) fn days(self, from: i64, to: i64) -> f64 {
        let european = match self {
            Self::Thirty => false,
            Self::ThirtyEurope => true,
            _ => return (to - from) as f64,
        };
        days_360(from, to, european) as f64
    }

    /// The part of a year from one day to a later one.
    pub(super) fn years(self, from: i64, to: i64) -> f64 {
        let year = match self {
            Self::Actual => mean_year(from, to),
            Self::Actual365 => 365.0,
            _ => 360.0,
        };
        self.days(from, to) / year
    }
}

fn is_leap(y: i32) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

/// Whether a day is the last of February.
fn ends_february(day: i64) -> bool {
    let (_, m, d) = date_from_days(day + 1);
    (m, d) == (3, 1)
}

/// The days between two days in a year of 12 months of 30 days.
pub(super) fn days_360(from: i64, to: i64, european: bool) -> i64 {
    let (y1, m1, d1) = date_from_days(from);
    let (y2, m2, d2) = date_from_days(to);
    let (mut d1, mut d2) = (i64::from(d1), i64::from(d2));
    if european {
        d2 = d2.min(30);
    } else {
        if ends_february(from) {
            if ends_february(to) {
                d2 = 30;
            }
            d1 = 30;
        }
        if d2 == 31 && d1 >= 30 {
            d2 = 30;
        }
    }
    d1 = d1.min(30);
    i64::from(y2 - y1) * 360 + (i64::from(m2) - i64::from(m1)) * 30 + d2 - d1
}

/// The mean length of the years from one day to a later one, as the
/// actual/actual basis counts it.
fn mean_year(from: i64, to: i64) -> f64 {
    let (y1, m1, d1) = date_from_days(from);
    let (y2, m2, d2) = date_from_days(to);
    let within_a_year = y1 == y2 || (y2 == y1 + 1 && (m1, d1) >= (m2, d2));
    if !within_a_year {
        let days = days_from_date(y2 + 1, 1, 1) - days_from_date(y1, 1, 1);
        return days as f64 / f64::from(y2 - y1 + 1);
    }
    let has_leap_day = if y1 == y2 {
        is_leap(y1)
    } else {
        (is_leap(y1) && (m1, d1) <= (2, 29)) || (is_leap(y2) && (m2, d2) >= (2, 29))
    };
    if has_leap_day { 366.0 } else { 365.0 }
}

/// The day some months after another, or the last day of its month.
pub(super) fn months_after(day: i64, months: i64) -> Result<i64> {
    let (y, m, d) = date_from_days(day);
    let months = i32::try_from(months).ok().filter(|m| m.abs() < 200_000);
    let month = months.ok_or(ErrorKind::Number)? + m as i32;
    let last = days_from_date(y, month + 1, 1) - 1;
    Ok(days_from_date(y, month, d as i32).min(last))
}

/// The functions.
pub(super) static DATES: &[FunctionInfo] = &[
    f!(
        "DATEVALUE",
        "date",
        "DATEVALUE(date-text)",
        "The date that a text reads as.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Date(day(e, at(a, 0)?)? as f64))
        }
    ),
    f!(
        "TIMEVALUE",
        "date",
        "TIMEVALUE(time)",
        "The time of day as a part of 24 hours.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let time = date(e, at(a, 0)?)?;
            Ok(Value::Number(time - time.floor()))
        }
    ),
    f!(
        "DAYNAME",
        "date",
        "DAYNAME(day-num)",
        "The name of the day of the week of a date, or of a number from 1 for Sunday.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let weekday = match e.scalar(at(a, 0)?) {
                Value::Number(n) if (1.0..8.0).contains(&n) => n as i64 - 1,
                Value::Number(_) => return Err(ErrorKind::Number),
                Value::Date(d) => (from_monday(d.floor() as i64) + 1) % 7,
                Value::Text(t) => {
                    let d = e.context.read_date(&t).ok_or(ErrorKind::Value)?;
                    (from_monday(d.floor() as i64) + 1) % 7
                }
                Value::Error(err) => return Err(err),
                _ => return Err(ErrorKind::Value),
            };
            Ok(Value::Text(e.context.day_name(weekday as usize).to_owned()))
        }
    ),
    f!(
        "MONTHNAME",
        "date",
        "MONTHNAME(month-num)",
        "The name of a month, from 1 for January.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let n = num(e, at(a, 0)?)?;
            if !(1.0..13.0).contains(&n) {
                return Err(ErrorKind::Number);
            }
            Ok(Value::Text(e.context.month_name(n as usize - 1).to_owned()))
        }
    ),
    f!(
        "DAYS",
        "date",
        "DAYS(end-date, start-date)",
        "How many days there are from one date to another.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let days = day(e, at(a, 0)?)? - day(e, at(a, 1)?)?;
            Ok(Value::Number(days as f64))
        }
    ),
    f!(
        "EOMONTH",
        "date",
        "EOMONTH(start-date, month-offset)",
        "The last day of the month some months before or after a date.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let start = day(e, at(a, 0)?)?;
            let (_, _, d) = date_from_days(start);
            // From the first day, the month after next less one day.
            let first = months_after(start - i64::from(d) + 1, int(e, at(a, 1)?)?)?;
            Ok(Value::Date((months_after(first, 1)? - 1) as f64))
        }
    ),
    f!(
        "ISOWEEKNUM",
        "date",
        "ISOWEEKNUM(date)",
        "The week of the year of a date, by ISO 8601.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Number(iso_week(day(e, at(a, 0)?)?) as f64))
        }
    ),
    f!(
        "WEEKNUM",
        "date",
        "WEEKNUM(date, [first-day])",
        "The week of the year of a date, with weeks from Sunday (1) or Monday (2).",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            let day = day(e, at(a, 0)?)?;
            let from_first = match optional(e, a, 1, 1.0)?.trunc() as i64 {
                1 => |d| (from_monday(d) + 1) % 7,
                2 => from_monday,
                _ => return Err(ErrorKind::Number),
            };
            let first = days_from_date(date_from_days(day).0, 1, 1);
            Ok(Value::Number(
                ((day - first + from_first(first)) / 7 + 1) as f64,
            ))
        }
    ),
    f!(
        "NETWORKDAYS",
        "date",
        "NETWORKDAYS(start-date, end-date, [exclude-dates])",
        "How many days of work there are from one date to another, without weekends and the dates left out.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 3)?;
            let (start, end) = (day(e, at(a, 0)?)?, day(e, at(a, 1)?)?);
            let (from, to) = (start.min(end), start.max(end));
            let off = days_off(e, a, 2)?;
            let off = off.iter().filter(|d| (from..=to).contains(*d)).count();
            let days = (weekdays(from, to) - off as i64) as f64;
            Ok(Value::Duration(if end < start { -days } else { days }))
        }
    ),
    f!(
        "WORKDAY",
        "date",
        "WORKDAY(date, work-days, [exclude-dates])",
        "The date some days of work before or after another, without weekends and the dates left out.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 3)?;
            let mut day = day(e, at(a, 0)?)?;
            let work = duration(e, at(a, 1)?)?.trunc();
            // Past any date that can be written.
            if work.abs() > 3_000_000.0 {
                return Err(ErrorKind::Number);
            }
            let off = days_off(e, a, 2)?;
            let mut left = work.abs() as i64;
            let step = if work < 0.0 { -1 } else { 1 };
            // Whole weeks first, and then the days off that they hold.
            while left > 0 {
                let weeks = left / 5;
                let to = day + step * weeks * 7;
                let (from, until) = if step > 0 {
                    (day + 1, to)
                } else {
                    (to, day - 1)
                };
                if weeks > 0 {
                    left -= weekdays(from, until);
                    let before = |day: i64| off.partition_point(|d| *d < day);
                    left += (before(until + 1) - before(from)) as i64;
                    day = to;
                    continue;
                }
                day += step;
                if from_monday(day) < 5 && off.binary_search(&day).is_err() {
                    left -= 1;
                }
            }
            Ok(Value::Date(day as f64))
        }
    ),
    f!(
        "YEARFRAC",
        "date",
        "YEARFRAC(start-date, end-date, [days-basis])",
        "The part of a year between two dates, by how the days are counted.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 3)?;
            let (start, end) = (day(e, at(a, 0)?)?, day(e, at(a, 1)?)?);
            let basis = Basis::of(e, a, 2)?;
            Ok(Value::Number(basis.years(start.min(end), start.max(end))))
        }
    ),
    // Durations.
    f!(
        "DURATION",
        "duration",
        "DURATION(weeks, [days], [hours], [minutes], [seconds], [milliseconds])",
        "A length of time from its weeks, days, hours, minutes, seconds and milliseconds.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 6)?;
            let mut days = 0.0;
            for (i, in_a_day) in [1.0 / 7.0, 1.0, 24.0, 1_440.0, 86_400.0, 86_400_000.0]
                .iter()
                .enumerate()
            {
                days += optional(e, a, i, 0.0)? / in_a_day;
            }
            Ok(Value::Duration(days))
        }
    ),
    f!(
        "STRIPDURATION",
        "duration",
        "STRIPDURATION(any-value)",
        "The number of days of a length of time, or the value as it is.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(match e.scalar(at(a, 0)?) {
                Value::Duration(d) => Value::Number(significant(d)),
                v => v,
            })
        }
    ),
    f!(
        "DUR2WEEKS",
        "duration",
        "DUR2WEEKS(duration)",
        "How many weeks a length of time is.",
        |e: &Eval<'_>, a: &[Expr]| in_units(e, a, 1.0 / 7.0)
    ),
    f!(
        "DUR2DAYS",
        "duration",
        "DUR2DAYS(duration)",
        "How many days a length of time is.",
        |e: &Eval<'_>, a: &[Expr]| in_units(e, a, 1.0)
    ),
    f!(
        "DUR2HOURS",
        "duration",
        "DUR2HOURS(duration)",
        "How many hours a length of time is.",
        |e: &Eval<'_>, a: &[Expr]| in_units(e, a, 24.0)
    ),
    f!(
        "DUR2MINUTES",
        "duration",
        "DUR2MINUTES(duration)",
        "How many minutes a length of time is.",
        |e: &Eval<'_>, a: &[Expr]| in_units(e, a, 1_440.0)
    ),
    f!(
        "DUR2SECONDS",
        "duration",
        "DUR2SECONDS(duration)",
        "How many seconds a length of time is.",
        |e: &Eval<'_>, a: &[Expr]| in_units(e, a, 86_400.0)
    ),
    f!(
        "DUR2MILLISECONDS",
        "duration",
        "DUR2MILLISECONDS(duration)",
        "How many milliseconds a length of time is.",
        |e: &Eval<'_>, a: &[Expr]| in_units(e, a, 86_400_000.0)
    ),
];
