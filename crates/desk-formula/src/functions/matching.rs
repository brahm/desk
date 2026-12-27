// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! What the functions look for in a text: another text, or a regular
//! expression given with REGEX.

use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use fancy_regex::{Regex, RegexBuilder};

use super::*;

/// How many steps back a regular expression may take in one text: a few
/// characters may ask for more than would ever end.
const MAX_STEPS: usize = 20_000;

/// What a regular expression may take in memory once it is read.
const MAX_SIZE: usize = 1 << 20;

/// The time that one unit of the limit of work stands for, in nanoseconds.
const UNIT: u128 = 20;

/// Runs a part of the work of a regular expression, which only the time
/// it takes tells: a few characters may ask for a step for each pair of
/// letters of a text. So a file whose expressions take seconds may give
/// `#VALUE!` in a slow computer and a value in a fast one (D-202).
fn timed<T>(e: &Eval<'_>, run: impl FnOnce() -> T) -> Result<T> {
    let start = Instant::now();
    let out = run();
    charge(e, start.elapsed())?;
    Ok(out)
}

/// Takes the time that an expression took from the limit of work. With
/// too little left, the expressions after it do not run.
fn charge(e: &Eval<'_>, time: Duration) -> Result<()> {
    if e.context.spend_done((time.as_nanos() / UNIT) as u64) {
        Ok(())
    } else {
        Err(ErrorKind::Value)
    }
}

/// A match of a regular expression in a text, with its groups.
pub(super) type Captures<'t> = fancy_regex::Captures<'t, str>;

/// What a function looks for.
#[derive(Clone, Debug)]
pub(super) enum Search {
    /// A text, in any case.
    Text(String),
    /// A regular expression.
    Regex(Rc<Expression>),
}

/// A regular expression, read once for all the formulas that have it.
#[derive(Debug)]
pub(crate) struct Expression {
    regex: Regex,
    /// Whether it looks around or back, which goes step by step.
    steps: bool,
}

impl Expression {
    pub(super) fn new(e: &Eval<'_>, pattern: &str, any_case: bool) -> Result<Rc<Self>> {
        let known = e.context.memo().map(|m| &m.expressions);
        let key = (pattern.to_owned(), any_case);
        if let Some(found) = known.and_then(|k| k.borrow().get(&key).cloned()) {
            return found.ok_or(ErrorKind::Value);
        }
        // To read one costs as much as to go through a long text.
        if !e.context.spend(20_000 + pattern.len() as u64 * 100) {
            return Err(ErrorKind::Value);
        }
        let regex = timed(e, || {
            RegexBuilder::new(pattern)
                .case_insensitive(any_case)
                .backtrack_limit(MAX_STEPS)
                .delegate_size_limit(MAX_SIZE)
                .delegate_dfa_size_limit(MAX_SIZE)
                .build()
        })?;
        let by_steps = [
            "(?=", "(?!", "(?<", "(?>", "(?(", "(?~", "(*", "*+", "++", "?+", "}+", "\\k", "\\G",
            "\\K", "\\R", "\\X", "\\Z",
        ];
        let steps = by_steps.iter().any(|s| pattern.contains(s))
            || (b'1'..=b'9').any(|d| pattern.contains(&format!("\\{}", char::from(d))));
        let made = regex.ok().map(|regex| Rc::new(Self { regex, steps }));
        if let Some(known) = known {
            known.borrow_mut().insert(key, made.clone());
        }
        made.ok_or(ErrorKind::Value)
    }

    /// Takes what a text costs at least before it is looked in.
    fn spend(&self, e: &Eval<'_>, text: &str) -> Result<()> {
        let len = text.len() as u64;
        // One match may go step by step from each letter to the end.
        let work = len * 4
            + if self.steps {
                5_000 + len * len / 4
            } else {
                50
            };
        if e.context.spend(work) {
            Ok(())
        } else {
            Err(ErrorKind::Value)
        }
    }

    /// Each match in a text, with its groups.
    pub(super) fn captures<'t>(&self, e: &Eval<'_>, text: &'t str) -> Result<Vec<Captures<'t>>> {
        self.spend(e, text)?;
        let mut out = Vec::new();
        let mut all = self.regex.captures_iter(text);
        while let Some(found) = timed(e, || all.next())? {
            out.push(found.map_err(|_| ErrorKind::Value)?);
        }
        Ok(out)
    }

    /// Whether a text has a match.
    pub(super) fn is_in(&self, e: &Eval<'_>, text: &str) -> Result<bool> {
        self.spend(e, text)?;
        timed(e, || self.regex.is_match(text))?.map_err(|_| ErrorKind::Value)
    }
}

/// The regular expression that an argument gives: REGEX, or several put
/// together with `&`. None for any other argument.
pub(super) fn expression(e: &Eval<'_>, x: &Expr) -> Option<Result<Rc<Expression>>> {
    /// The text of one, and whether it goes by any case.
    fn parts(e: &Eval<'_>, x: &Expr) -> Option<Result<(String, bool)>> {
        match x {
            Expr::Call(name, a) if name == "REGEX" => Some((|| {
                count(a, 1, 2)?;
                let cased = match a.get(1) {
                    Some(x) if !matches!(x, Expr::Omitted) => boolean(e, x)?,
                    _ => true,
                };
                Ok((text(e, at(a, 0)?)?, !cased))
            })()),
            Expr::Binary(BinaryOp::Concat, x, y) => {
                let (x, y) = (parts(e, x)?, parts(e, y)?);
                Some(x.and_then(|(x, any_case)| Ok((x + &y?.0, any_case))))
            }
            _ => None,
        }
    }
    Some(parts(e, x)?.and_then(|(pattern, any_case)| Expression::new(e, &pattern, any_case)))
}

/// A character without its case, one for one.
pub(super) fn folded(c: char) -> char {
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(one), None) => one,
        _ => c,
    }
}

impl Search {
    /// What an argument asks to look for.
    pub(super) fn of(e: &Eval<'_>, x: &Expr) -> Result<Self> {
        Ok(match expression(e, x) {
            Some(regex) => Self::Regex(regex?),
            None => Self::Text(text(e, x)?),
        })
    }

    /// Where it is in a text, in bytes. A text may be found over the end
    /// of the one before.
    pub(super) fn places(&self, e: &Eval<'_>, hay: &str) -> Result<Vec<Range<usize>>> {
        let needle = match self {
            Self::Regex(regex) => {
                let found = regex.captures(e, hay)?;
                let whole = found.iter().filter_map(|c| c.get(0));
                return Ok(whole.map(|m| m.range()).collect());
            }
            Self::Text(needle) => needle,
        };
        if needle.is_empty() {
            return Ok(Vec::new());
        }
        if !e.context.spend(needle.len() as u64 * hay.len() as u64 + 1) {
            return Err(ErrorKind::Value);
        }
        let needle: Vec<char> = needle.chars().map(folded).collect();
        let chars: Vec<(usize, char)> = hay.char_indices().map(|(i, c)| (i, folded(c))).collect();
        let found = chars.windows(needle.len()).enumerate();
        let found = found.filter(|(_, w)| w.iter().zip(&needle).all(|((_, c), n)| c == n));
        let end = |i: usize| chars.get(i + needle.len()).map_or(hay.len(), |c| c.0);
        Ok(found
            .filter_map(|(i, w)| Some(w.first()?.0..end(i)))
            .collect())
    }

    /// The place of one occurrence: from 1 from the start, or from -1 from
    /// the end.
    pub(super) fn place(&self, e: &Eval<'_>, hay: &str, occurrence: i64) -> Result<Range<usize>> {
        let places = self.places(e, hay)?;
        nth(&places, occurrence).cloned().ok_or(ErrorKind::Value)
    }
}

/// One of a list: from 1 from the start, or from -1 from the end.
pub(super) fn nth<T>(list: &[T], occurrence: i64) -> Option<&T> {
    let i = usize::try_from(occurrence.unsigned_abs()).ok()?;
    let i = i.checked_sub(1)?;
    if occurrence > 0 {
        list.get(i)
    } else {
        list.iter().rev().nth(i)
    }
}

/// A replacement with `$1` for the text of a group, and `\` before a
/// character that stands for itself. It stops where a text is too long.
pub(super) fn replacement(with: &str, found: &Captures<'_>) -> String {
    let mut out = String::new();
    let mut chars = with.chars().peekable();
    while let Some(c) = chars.next().filter(|_| out.len() <= MAX_TEXT) {
        match c {
            '\\' => out.extend(chars.next()),
            '$' if chars.peek().is_some_and(char::is_ascii_digit) => {
                let mut group = 0;
                // As many digits as name a group that there is.
                while let Some(digit) = chars.peek().and_then(|c| c.to_digit(10)) {
                    let next = group * 10 + digit as usize;
                    if group > 0 && next >= found.len() {
                        break;
                    }
                    group = next;
                    chars.next();
                }
                out.push_str(found.get(group).map_or("", |m| m.as_str()));
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::eval::tests::Limited;

    #[test]
    fn t106_the_time_of_an_expression_counts_as_work() {
        let context = Limited(Cell::new(1_000_000));
        let e = Eval { context: &context };
        assert!(charge(&e, Duration::from_millis(5)).is_ok());
        assert_eq!(context.0.get(), 750_000);
        // Past what is left, nothing else runs.
        let past = charge(&e, Duration::from_millis(16));
        assert_eq!(past, Err(ErrorKind::Value));
        assert_eq!(context.0.get(), 0);
    }
}
