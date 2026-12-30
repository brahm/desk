// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The functions of formulas, as the Function Browser lists them
//! (TAB-32).

use std::cmp::Ordering;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::LazyLock;

use unicode_segmentation::UnicodeSegmentation;

use crate::eval::{Area, Arg, Cells, Eval, Index, Key, MAX_TEXT, TABLE_COLUMNS, Totals, compare};
use crate::parse::{BinaryOp, Expr};
use crate::value::{ErrorKind, Kind, Value, date_from_days, days_from_date, number, read_duration};

/// A function of the list. One that gives an array starts with `array`, and
/// one that gives cells, when its arguments do, with what gives them.
macro_rules! f {
    (array $name:literal, $cat:literal, $syntax:literal, $summary:literal, |$e:pat_param, $a:pat_param| $run:expr) => {
        FunctionInfo {
            name: $name,
            category: $cat,
            syntax: $syntax,
            summary: $summary,
            run: {
                fn run<'a>($e: &Eval<'a>, $a: &[Expr]) -> Result<Arg<'a>> {
                    $run
                }
                Run::Array(|e, a| run(e, a).unwrap_or_else(|e| Arg::Scalar(Value::Error(e))))
            },
            cells: None,
        }
    };
    (cells $cells:path, $name:literal, $cat:literal, $syntax:literal, $summary:literal, |$e:pat_param, $a:pat_param| $run:expr) => {
        FunctionInfo {
            cells: Some($cells),
            ..f!(array $name, $cat, $syntax, $summary, |$e, $a| $run)
        }
    };
    ($name:literal, $cat:literal, $syntax:literal, $summary:literal, $run:expr) => {
        FunctionInfo {
            name: $name,
            category: $cat,
            syntax: $syntax,
            summary: $summary,
            run: Run::Value(|e, a| wrap(($run)(e, a))),
            cells: None,
        }
    };
}

mod arrays;
mod dates;
mod distributions;
mod engineering;
mod financial;
mod logic;
mod matching;
mod numeric;
mod references;
mod statistics;
mod texts;
mod trigonometry;

pub(crate) use matching::{Expression, expression};

type Result<T> = std::result::Result<T, ErrorKind>;

/// What computes a function.
#[derive(Clone, Copy)]
pub(crate) enum Run {
    /// One that gives a value.
    Value(fn(&Eval<'_>, &[Expr]) -> Value),
    /// One that gives an array, or a value of its arguments as it is.
    Array(for<'a> fn(&Eval<'a>, &[Expr]) -> Arg<'a>),
}

/// A function of formulas.
pub struct FunctionInfo {
    /// The name, in capitals.
    pub name: &'static str,
    /// The category in the list of functions: `date`, `duration`,
    /// `engineering`, `financial`, `logical`, `lookup`, `numeric`,
    /// `statistical`, `text` or `trigonometric`.
    pub category: &'static str,
    /// How it is written, with its arguments.
    pub syntax: &'static str,
    /// What it gives, in one sentence.
    pub summary: &'static str,
    pub(crate) run: Run,
    /// The cells that it gives, for one that gives a reference.
    pub(crate) cells: Option<fn(&Eval<'_>, &[Expr]) -> Cells>,
}

impl std::fmt::Debug for FunctionInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FunctionInfo")
            .field("name", &self.name)
            .finish()
    }
}

/// The function with a name, in any case.
pub fn function(name: &str) -> Option<&'static FunctionInfo> {
    let upper = name.to_ascii_uppercase();
    let i = FUNCTIONS.binary_search_by(|f| f.name.cmp(&upper)).ok()?;
    FUNCTIONS.get(i).copied()
}

fn wrap(r: Result<Value>) -> Value {
    match r {
        Ok(Value::Number(n)) if !n.is_finite() => Value::Error(ErrorKind::Number),
        Ok(v) => v,
        Err(e) => Value::Error(e),
    }
}

fn count(args: &[Expr], min: usize, max: usize) -> Result<()> {
    if args.len() < min || args.len() > max {
        Err(ErrorKind::Value)
    } else {
        Ok(())
    }
}

fn num(e: &Eval<'_>, x: &Expr) -> Result<f64> {
    e.number_of(&e.scalar(x))
}

fn text(e: &Eval<'_>, x: &Expr) -> Result<String> {
    e.text_of(&e.scalar(x))
}

/// The date of an argument: a date, a number of days or the text of a
/// date, as the document writes them.
fn date(e: &Eval<'_>, x: &Expr) -> Result<f64> {
    match e.scalar(x) {
        Value::Text(t) => e.context.read_date(&t).ok_or(ErrorKind::Value),
        v => in_reach(v.to_number()?),
    }
}

/// A day that a date names: none is some millions of years from now.
fn in_reach(day: f64) -> Result<f64> {
    if day.abs() < 1e9 {
        Ok(day)
    } else {
        Err(ErrorKind::Number)
    }
}

/// An argument that may be left out, at the end or between commas.
fn optional(e: &Eval<'_>, a: &[Expr], i: usize, or: f64) -> Result<f64> {
    match a.get(i) {
        None | Some(Expr::Omitted) => Ok(or),
        Some(x) => num(e, x),
    }
}

/// The value that a function chooses among its arguments: 0 for one left
/// out between commas.
fn chosen(e: &Eval<'_>, x: &Expr) -> Value {
    match x {
        Expr::Omitted => Value::Number(0.0),
        x => e.scalar(x),
    }
}

fn boolean(e: &Eval<'_>, x: &Expr) -> Result<bool> {
    e.scalar(x).to_bool()
}

/// What an argument that is no range counts as: a number, a date or a
/// duration, or the text of one.
fn quantity(e: &Eval<'_>, value: &Value) -> Result<Value> {
    match value {
        Value::Text(t) => match (read_duration(t), e.context.read_date(t)) {
            (Some(d), _) if number(t).is_none() => Ok(Value::Duration(d)),
            (_, Some(d)) => Ok(Value::Date(d)),
            _ => Ok(Value::Number(e.number_of(value)?)),
        },
        Value::Number(_) | Value::Date(_) | Value::Duration(_) => Ok(value.clone()),
        v => Ok(Value::Number(v.to_number()?)),
    }
}

/// The numbers of the arguments with what they are, as MAX takes them: in
/// ranges only the numbers count, and other arguments must read as
/// numbers.
fn kinded(e: &Eval<'_>, args: &[Expr]) -> Result<(Vec<f64>, Kind)> {
    kinded_with(e, args, |_| None)
}

/// The numbers of the arguments as [`kinded`] takes them, with the number
/// that the text and the true and false of a range count as.
fn kinded_with(
    e: &Eval<'_>,
    args: &[Expr],
    other: fn(&Value) -> Option<f64>,
) -> Result<(Vec<f64>, Kind)> {
    let mut out = Vec::new();
    let mut kind = Kind::default();
    let mut add = |v: &Value| {
        if let Some(of) = Kind::of(v) {
            kind = kind.with(of);
            out.push(v.to_number()?);
        }
        Ok(())
    };
    for a in args {
        let arg = e.arg(a);
        if !arg.is_range() {
            add(&quantity(e, arg.at(0, 0))?)?;
            continue;
        }
        for v in arg.values() {
            match (v, other(v)) {
                (Value::Error(err), _) => return Err(*err),
                (_, Some(n)) => add(&Value::Number(n))?,
                _ => add(v)?,
            }
        }
    }
    Ok((out, kind))
}

/// The numbers of the arguments, whatever they are.
fn numbers(e: &Eval<'_>, args: &[Expr]) -> Result<Vec<f64>> {
    Ok(kinded(e, args)?.0)
}

/// The numbers of the arguments with text as 0 and true as 1, as AVERAGEA
/// takes them.
fn kinded_a(e: &Eval<'_>, args: &[Expr]) -> Result<(Vec<f64>, Kind)> {
    kinded_with(e, args, |v| match v {
        Value::Text(_) => Some(0.0),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        _ => None,
    })
}

/// The totals of [`kinded`], without a list of the numbers.
fn totals(e: &Eval<'_>, args: &[Expr]) -> Result<Totals> {
    let mut out = Totals::default();
    for a in args {
        if let Some(range) = e.totals(a) {
            out = out.with(range?);
        } else {
            match e.arg(a) {
                Arg::Scalar(v) => out.add(&quantity(e, &v)?),
                many => many.values().into_iter().for_each(|v| out.add(v)),
            }
        }
        if let Some(err) = out.error {
            return Err(err);
        }
    }
    Ok(out)
}

/// The totals of the values of the arguments, as COUNT and COUNTA take
/// them: a text that reads as a number is no number, and an error counts
/// as a value.
fn value_totals(e: &Eval<'_>, args: &[Expr]) -> Totals {
    args.iter().fold(Totals::default(), |out, a| {
        let one = |v: &Value| {
            let mut one = Totals::default();
            one.add(v);
            one
        };
        out.with(match e.totals(a) {
            Some(Ok(range)) => range,
            Some(Err(err)) => one(&Value::Error(err)),
            None => {
                let mut all = Totals::default();
                e.arg(a).values().into_iter().for_each(|v| all.add(v));
                all
            }
        })
    })
}

/// The values of the arguments, as AND takes them.
fn all_values(
    e: &Eval<'_>,
    args: &[Expr],
    mut each: impl FnMut(&Value) -> Result<()>,
) -> Result<()> {
    for a in args {
        for v in e.arg(a).values() {
            each(v)?;
        }
    }
    Ok(())
}

/// An argument; a missing one is an error of value, though the count of
/// arguments was checked before.
fn at(a: &[Expr], i: usize) -> Result<&Expr> {
    a.get(i).ok_or(ErrorKind::Value)
}

fn int(e: &Eval<'_>, x: &Expr) -> Result<i64> {
    whole(num(e, x)?)
}

/// The whole part of a number, up to where a number has one.
fn whole(n: f64) -> Result<i64> {
    if n.abs() < 9e15 {
        Ok(n as i64)
    } else {
        Err(ErrorKind::Number)
    }
}

/// A number cut to 15 significant digits, as many as spreadsheets keep:
/// the decimal digits a binary number misses come back, as 2.675 is
/// stored a little under it, and 0.1 + 0.2 a little over 0.3.
pub(crate) fn significant(n: f64) -> f64 {
    // A whole number has no error of binary fractions to take away, and
    // 15 significant digits would cut 1234567890123456.
    if !n.is_finite() || n.fract() == 0.0 {
        return n;
    }
    format!("{n:.14e}").parse().unwrap_or(n)
}

fn round_to(n: f64, digits: i64, mode: fn(f64) -> f64) -> f64 {
    let factor = 10f64.powi(digits.clamp(-15, 15) as i32);
    let scaled = n * factor;
    // A number so large has no such digits to round.
    if !scaled.is_finite() {
        return n;
    }
    // Relative to the number, not to its digits: rounding to a fixed
    // number of decimals first pushed 1.9999999999 up to 2 before TRUNC.
    mode(significant(scaled)) / factor
}

fn mean(v: &[f64]) -> Result<f64> {
    if v.is_empty() {
        return Err(ErrorKind::DivisionByZero);
    }
    Ok(v.iter().sum::<f64>() / v.len() as f64)
}

fn variance(v: &[f64], sample: bool) -> Result<f64> {
    let n = v.len();
    if n < 2 {
        return Err(ErrorKind::DivisionByZero);
    }
    let m = mean(v)?;
    let ss: f64 = v.iter().map(|x| (x - m).powi(2)).sum();
    Ok(ss / if sample { (n - 1) as f64 } else { n as f64 })
}

/// A condition of COUNTIF and SUMIF, such as `">5"`, `"<>x"`, `"ab*"` or
/// a value, made once for all the values it is put to.
struct Criterion {
    op: &'static str,
    /// What the values are compared with: a number when it reads as one.
    operand: Value,
    /// The text of the operand as a pattern, for `=` and `<>`.
    pattern: Option<Pattern>,
    /// The regular expression that REGEX gives in place of a condition.
    expression: Option<Rc<Expression>>,
}

impl Criterion {
    /// The condition that an argument is.
    fn of(e: &Eval<'_>, x: &Expr) -> Result<(Self, Value)> {
        // The operators, as they are typed and as they are read.
        const OPS: [(&str, &str); 9] = [
            (">=", ">="),
            ("<=", "<="),
            ("<>", "<>"),
            ("≥", ">="),
            ("≤", "<="),
            ("≠", "<>"),
            ("=", "="),
            (">", ">"),
            ("<", "<"),
        ];
        let expression = match matching::expression(e, x) {
            Some(expression) => Some(expression?),
            None => None,
        };
        let criterion = e.scalar(x);
        let (op, operand) = match &criterion {
            Value::Text(t) => match OPS
                .iter()
                .find_map(|(op, is)| Some((*is, t.strip_prefix(op)?)))
            {
                Some((op, rest)) => (op, Value::Text(rest.to_owned())),
                None => ("=", criterion.clone()),
            },
            _ => ("=", criterion.clone()),
        };
        let operand = match operand {
            Value::Text(t) => match (number(&t), e.context.read_date(&t)) {
                (Some(n), _) => Value::Number(n),
                (_, Some(d)) => Value::Date(d),
                _ => Value::Text(t),
            },
            other => other,
        };
        let pattern = match (&operand, op) {
            (Value::Text(t), "=" | "<>") => Some(Pattern::new(t)),
            _ => None,
        };
        let out = Self {
            op,
            operand,
            pattern,
            expression,
        };
        Ok((out, criterion))
    }

    /// The value looked for, when the condition is to be equal to one, and
    /// not to be like a pattern.
    fn key(&self) -> Option<Key> {
        match &self.pattern {
            _ if self.op != "=" || self.expression.is_some() => None,
            Some(p) if p.is_empty() || p.has_wildcards() => None,
            _ => Key::of(&self.operand),
        }
    }

    fn matches(&self, value: &Value) -> bool {
        let op = self.op;
        if let Some(pattern) = &self.pattern {
            let hit = match value {
                Value::Text(t) => pattern.matches(t),
                Value::Empty => pattern.is_empty(),
                _ => false,
            };
            return hit == (op == "=");
        }
        if matches!(value, Value::Empty) && op != "<>" {
            return false;
        }
        if self.operand.is_numeric() != value.is_numeric() {
            return op == "<>";
        }
        let ord = compare(value, &self.operand);
        match op {
            "=" => ord == Ordering::Equal,
            "<>" => ord != Ordering::Equal,
            ">" => ord == Ordering::Greater,
            "<" => ord == Ordering::Less,
            ">=" => ord != Ordering::Less,
            _ => ord != Ordering::Greater,
        }
    }
}

/// Any text, in a pattern: the character is one that no text holds.
const ANY: char = '\u{fdd0}';
/// Any character, in a pattern.
const ONE: char = '\u{fdd1}';

/// A text with `*` for any text and `?` for one character, in lower case.
/// The character after `~` stands for itself.
struct Pattern(Vec<char>);

impl Pattern {
    fn new(text: &str) -> Self {
        let text = text.to_lowercase();
        let mut chars = text.chars().peekable();
        let mut out = Vec::with_capacity(text.len());
        while let Some(c) = chars.next() {
            out.push(match c {
                '*' => ANY,
                '?' => ONE,
                '~' if matches!(chars.peek(), Some('*' | '?' | '~')) => chars.next().unwrap_or(c),
                c => c,
            });
        }
        Self(out)
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn has_wildcards(&self) -> bool {
        self.0.iter().any(|c| matches!(*c, ANY | ONE))
    }

    /// Whether a text matches, in any case.
    fn matches(&self, text: &str) -> bool {
        let text: Vec<char> = text.to_lowercase().chars().collect();
        wildcard_chars(&self.0, &text)
    }
}

/// Whether `part`, with [`ONE`] for any character, matches `text` at `at`.
fn part_at(part: &[char], text: &[char], at: usize) -> bool {
    text.get(at..at + part.len())
        .is_some_and(|t| part.iter().zip(t).all(|(p, c)| *p == ONE || p == c))
}

/// Where `part` first matches `text` from `from`.
fn find_part(part: &[char], text: &[char], from: usize) -> Option<usize> {
    (from..=text.len().saturating_sub(part.len())).find(|&i| part_at(part, text, i))
}

/// Where the parts of a pattern between its `*` match, one after the
/// other, in `text` from `from`, each at the first place it can: the end
/// of the last, or None. Taking each part as early as it comes leaves the
/// most text to those after it, so no other choice matches when this one
/// does not, and the work is at most the pattern by the text.
fn parts_in_order(parts: &[&[char]], text: &[char], from: usize) -> Option<usize> {
    let mut at = from;
    for part in parts {
        at = find_part(part, text, at)? + part.len();
    }
    Some(at)
}

/// Whether text matches a pattern, in time of the pattern by the text at most.
fn wildcard_chars(p: &[char], t: &[char]) -> bool {
    let parts: Vec<&[char]> = p.split(|c| *c == ANY).collect();
    let (Some(first), Some(last)) = (parts.first(), parts.last()) else {
        return t.is_empty();
    };
    if parts.len() == 1 {
        return first.len() == t.len() && part_at(first, t, 0);
    }
    // The first part starts the text and the last ends it, apart.
    if first.len() + last.len() > t.len()
        || !part_at(first, t, 0)
        || !part_at(last, t, t.len() - last.len())
    {
        return false;
    }
    let middle = parts.get(1..parts.len() - 1).unwrap_or_default();
    let inner = t.get(..t.len() - last.len()).unwrap_or_default();
    parts_in_order(middle, inner, first.len()).is_some()
}

/// Takes from the work of the table what matching or comparing a pattern
/// with texts costs at most. Each text is put in lower case and the
/// pattern prepared for it: the pattern and the text, for each. When the
/// pattern holds one of `wild`, matching tries it from many places: the
/// pattern by each text.
fn spend_matching(e: &Eval<'_>, pattern: &Value, texts: &[&Value], wild: &[char]) -> Result<()> {
    let Value::Text(p) = pattern else {
        return Ok(());
    };
    let p = p.len() as u64 + 1;
    let total: u64 = texts
        .iter()
        .map(|v| match v {
            Value::Text(t) => t.len() as u64 + 1,
            _ => 1,
        })
        .sum();
    let work = if p > 1 && pattern_has(pattern, wild) {
        p.saturating_mul(total)
    } else {
        p.saturating_mul(texts.len() as u64).saturating_add(total)
    };
    if e.context.spend(work) {
        Ok(())
    } else {
        Err(ErrorKind::Value)
    }
}

/// Where the values of a range that meet a condition are, by rows from 0.
fn places(e: &Eval<'_>, range: &Expr, criterion: &Expr) -> Result<Vec<usize>> {
    let (condition, criterion) = Criterion::of(e, criterion)?;
    if let (Some(key), Some(area)) = (condition.key(), e.area(range))
        && let Some(index) = e.index(area?)?
    {
        let found = index.get(&key).map_or(&[][..], Vec::as_slice);
        return if e.context.spend(found.len() as u64 + 1) {
            Ok(found.to_vec())
        } else {
            Err(ErrorKind::Value)
        };
    }
    let test = e.arg(range);
    let test = test.values();
    if let Some(expression) = &condition.expression {
        let mut met = Vec::new();
        for (i, v) in test.iter().enumerate() {
            // An error is no text to look in.
            if let Ok(t) = e.text_of(v)
                && expression.is_in(e, &t)?
            {
                met.push(i);
            }
        }
        return Ok(met);
    }
    spend_matching(e, &criterion, &test, ANCHORED)?;
    let met = test
        .iter()
        .enumerate()
        .filter(|(_, v)| condition.matches(v));
    Ok(met.map(|(i, _)| i).collect())
}

/// The numbers of a range at some places of it, with what they are.
fn numbers_at(e: &Eval<'_>, range: &Expr, places: &[usize]) -> Result<(Vec<f64>, Kind)> {
    let mut kind = Kind::default();
    let mut number = |v: &Value| match v {
        Value::Number(n) | Value::Date(n) | Value::Duration(n) => {
            kind = kind.with(Kind::of(v)?);
            Some(*n)
        }
        _ => None,
    };
    let area = match e.area(range) {
        Some(area) => area?,
        None => {
            let values = e.arg(range);
            let values = values.values();
            let met = places.iter().filter_map(|i| number(values.get(*i)?));
            return Ok((met.collect(), kind));
        }
    };
    let cells = places.iter().filter_map(|i| area.nth(*i));
    let numbers = cells.filter_map(|c| number(e.context.cell(c))).collect();
    Ok((numbers, kind))
}

fn pattern_has(pattern: &Value, wild: &[char]) -> bool {
    matches!(pattern, Value::Text(t) if t.contains(wild))
}

/// The characters with which matching a whole text tries a pattern from
/// many places.
const ANCHORED: &[char] = &['*'];

fn date_parts(e: &Eval<'_>, x: &Expr) -> Result<(i32, u32, u32, f64)> {
    let n = date(e, x)?;
    let (y, m, d) = date_from_days(n.floor() as i64);
    Ok((y, m, d, n - n.floor()))
}

/// The place of a value looked up exactly in a range that other formulas
/// looked values up in: none when it is gone through instead.
fn indexed_position(e: &Eval<'_>, needle: &Value, area: Area) -> Result<Option<Option<usize>>> {
    let wild = matches!(needle, Value::Text(t) if t.is_empty() || Pattern::new(t).has_wildcards());
    let Some(key) = Key::of(needle).filter(|_| !wild) else {
        return Ok(None);
    };
    let first = |index: &Index| index.get(&key).and_then(|places| places.first().copied());
    Ok(e.index(area)?.map(|index| first(&index)))
}

/// What a value looked up may be next to when it is not in a list.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Match {
    /// Nothing.
    Exact,
    /// The largest value that is not above it.
    Below,
    /// The smallest value that is not below it.
    Above,
}

/// How VLOOKUP and HLOOKUP look a value up: closely unless told not to.
fn closeness(e: &Eval<'_>, a: &[Expr]) -> Result<Match> {
    Ok(match a.get(3) {
        Some(x) if !matches!(x, Expr::Omitted) && !boolean(e, x)? => Match::Exact,
        _ => Match::Below,
    })
}

/// The place of a value, or of what a regular expression finds, in a list.
fn looked_up(
    e: &Eval<'_>,
    argument: &Expr,
    needle: &Value,
    hay: &[&Value],
    to: Match,
) -> Result<Option<usize>> {
    if to == Match::Exact
        && let Some(expression) = matching::expression(e, argument)
    {
        let expression = expression?;
        for (i, v) in hay.iter().enumerate() {
            if let Ok(t) = e.text_of(v)
                && expression.is_in(e, &t)?
            {
                return Ok(Some(i));
            }
        }
        return Ok(None);
    }
    if let Value::Error(err) = needle {
        return Err(*err);
    }
    let wild = if to == Match::Exact { ANCHORED } else { &[] };
    spend_matching(e, needle, hay, wild)?;
    Ok(lookup_position(needle, hay, to))
}

/// Whether two values are of one kind: text is not next to a number.
fn alike(value: &Value, needle: &Value) -> bool {
    match (value, needle) {
        (Value::Empty | Value::Error(_), _) => false,
        (Value::Text(_), Value::Text(_)) | (Value::Bool(_), Value::Bool(_)) => true,
        (Value::Text(_) | Value::Bool(_), _) | (_, Value::Text(_) | Value::Bool(_)) => false,
        _ => true,
    }
}

fn lookup_position(needle: &Value, hay: &[&Value], to: Match) -> Option<usize> {
    if to == Match::Exact {
        let pattern = match needle {
            Value::Text(t) => Some(Pattern::new(t)),
            _ => None,
        };
        return hay.iter().position(|v| match (&pattern, v) {
            (Some(p), Value::Text(t)) => p.matches(t),
            _ => compare(v, needle) == Ordering::Equal && !matches!(v, Value::Empty),
        });
    }
    let (beyond, nearer) = match to {
        Match::Above => (Ordering::Less, Ordering::Less),
        _ => (Ordering::Greater, Ordering::Greater),
    };
    let mut found: Option<(usize, &Value)> = None;
    for (i, v) in hay.iter().enumerate() {
        if !alike(v, needle) || compare(v, needle) == beyond {
            continue;
        }
        // Of some that are the same, the last of a list that goes up.
        let better = found.is_none_or(|(_, best)| {
            let order = compare(v, best);
            order == nearer || (order == Ordering::Equal && to == Match::Below)
        });
        if better {
            found = Some((i, v));
        }
    }
    found.map(|(i, _)| i)
}

/// The numbers of CEILING and FLOOR: one to round, and one of the same
/// sign that it becomes a multiple of.
fn multiple(e: &Eval<'_>, a: &[Expr]) -> Result<(f64, f64)> {
    count(a, 1, 2)?;
    let n = num(e, at(a, 0)?)?;
    let m = optional(e, a, 1, 1.0)?;
    if n * m < 0.0 {
        return Err(ErrorKind::Number);
    }
    Ok((n, m))
}

/// The number at a rank of a set in an order, for LARGE and SMALL.
fn ranked(e: &Eval<'_>, a: &[Expr], order: fn(&f64, &f64) -> Ordering) -> Result<Value> {
    count(a, 2, 2)?;
    let (mut v, kind) = kinded(e, a.get(..1).unwrap_or_default())?;
    v.sort_by(order);
    let rank = usize::try_from(int(e, at(a, 1)?)? - 1).map_err(|_| ErrorKind::Number)?;
    Ok(kind.value(*v.get(rank).ok_or(ErrorKind::Number)?))
}

/// The second of the day of a time, from 0.
fn second_of_day(e: &Eval<'_>, x: &Expr) -> Result<f64> {
    let time = date(e, x)?;
    // A second is no exact fraction of a day.
    let second = ((time - time.floor()) * 86_400.0 + 1e-3).floor();
    Ok(if second < 86_400.0 { second } else { 0.0 })
}

/// How many characters an argument asks for.
fn length_of(e: &Eval<'_>, a: &[Expr], i: usize, or: f64) -> Result<usize> {
    let n = optional(e, a, i, or)? as i64;
    usize::try_from(n).map_err(|_| ErrorKind::Value)
}

/// The functions, by name.
pub static FUNCTIONS: LazyLock<Vec<&FunctionInfo>> = LazyLock::new(|| {
    let mut all: Vec<&FunctionInfo> = [
        BASICS,
        arrays::ARRAYS,
        dates::DATES,
        distributions::DISTRIBUTIONS,
        engineering::ENGINEERING,
        financial::FINANCIAL,
        logic::LOGIC,
        numeric::NUMERIC,
        references::REFERENCES,
        statistics::STATISTICS,
        texts::TEXTS,
        trigonometry::TRIGONOMETRY,
    ]
    .into_iter()
    .flatten()
    .collect();
    all.sort_by_key(|f| f.name);
    all
});

/// The functions that the first documents asked for, by category.
static BASICS: &[FunctionInfo] = &[
    // Date and time.
    f!(
        "DATE",
        "date",
        "DATE(year, month, day)",
        "A date from its year, month and day.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            Ok(Value::Date(days_from_date(
                int(e, at(a, 0)?)? as i32,
                int(e, at(a, 1)?)? as i32,
                int(e, at(a, 2)?)? as i32,
            ) as f64))
        }
    ),
    f!(
        "TIME",
        "date",
        "TIME(hour, minute, second)",
        "A time of day.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            // Any fraction of an argument is ignored.
            let part = |i| Ok(num(e, at(a, i)?)?.trunc());
            let s = part(0)? * 3600.0 + part(1)? * 60.0 + part(2)?;
            Ok(Value::Date((s / 86_400.0).rem_euclid(1.0)))
        }
    ),
    f!(
        "TODAY",
        "date",
        "TODAY()",
        "Today's date.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 0, 0)?;
            Ok(Value::Date(e.context.now().floor()))
        }
    ),
    f!(
        "NOW",
        "date",
        "NOW()",
        "The date and time now.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 0, 0)?;
            Ok(Value::Date(e.context.now()))
        }
    ),
    f!(
        "YEAR",
        "date",
        "YEAR(date)",
        "The year of a date.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Number(f64::from(date_parts(e, at(a, 0)?)?.0)))
        }
    ),
    f!(
        "MONTH",
        "date",
        "MONTH(date)",
        "The month of a date, from 1 to 12.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Number(f64::from(date_parts(e, at(a, 0)?)?.1)))
        }
    ),
    f!(
        "DAY",
        "date",
        "DAY(date)",
        "The day of the month of a date.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Number(f64::from(date_parts(e, at(a, 0)?)?.2)))
        }
    ),
    f!(
        "HOUR",
        "date",
        "HOUR(hour)",
        "The hour of a time, from 0 to 23.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Number(
                (second_of_day(e, at(a, 0)?)? / 3600.0).floor(),
            ))
        }
    ),
    f!(
        "MINUTE",
        "date",
        "MINUTE(hour)",
        "The minutes of a time.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Number(
                (second_of_day(e, at(a, 0)?)? / 60.0).floor() % 60.0,
            ))
        }
    ),
    f!(
        "SECOND",
        "date",
        "SECOND(hour)",
        "The seconds of a time.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Number(second_of_day(e, at(a, 0)?)? % 60.0))
        }
    ),
    f!(
        "WEEKDAY",
        "date",
        "WEEKDAY(date, [first-day])",
        "The day of the week, from 1 for Sunday.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            let d = date(e, at(a, 0)?)?.floor() as i64;
            Ok(Value::Number(match optional(e, a, 1, 1.0)?.trunc() {
                1.0 => (d + 6).rem_euclid(7) + 1,
                2.0 => (d + 5).rem_euclid(7) + 1,
                3.0 => (d + 5).rem_euclid(7),
                _ => return Err(ErrorKind::Number),
            } as f64))
        }
    ),
    f!(
        "DAYS360",
        "date",
        "DAYS360(start-date, end-date, [use-euro-method])",
        "The days between two dates in a year of 360 days.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 3)?;
            let (from, to) = (dates::day(e, at(a, 0)?)?, dates::day(e, at(a, 1)?)?);
            let european = optional(e, a, 2, 0.0)? != 0.0;
            Ok(Value::Duration(dates::days_360(from, to, european) as f64))
        }
    ),
    f!(
        "DATEDIF",
        "date",
        "DATEDIF(start, end, unit)",
        "The years, months or days between two dates.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let s = date(e, at(a, 0)?)?.floor();
            let t = date(e, at(a, 1)?)?.floor();
            if t < s {
                return Err(ErrorKind::Number);
            }
            let (y1, m1, d1) = date_from_days(s as i64);
            let (y2, m2, d2) = date_from_days(t as i64);
            let months = (y2 - y1) * 12 + m2 as i32 - m1 as i32 - i32::from(d2 < d1);
            Ok(Value::Number(
                match text(e, at(a, 2)?)?.to_uppercase().as_str() {
                    "D" => t - s,
                    "M" => f64::from(months),
                    "Y" => f64::from(months / 12),
                    "YM" => f64::from(months % 12),
                    "MD" => {
                        let base =
                            days_from_date(y2, m2 as i32 - i32::from(d2 < d1), d1 as i32) as f64;
                        t - base
                    }
                    "YD" => {
                        // From the last one of the day it starts in.
                        let passed = (m1, d1) <= (m2, d2);
                        let year = if passed { y2 } else { y2 - 1 };
                        t - days_from_date(year, m1 as i32, d1 as i32) as f64
                    }
                    _ => return Err(ErrorKind::Number),
                },
            ))
        }
    ),
    f!(
        "EDATE",
        "date",
        "EDATE(date, months)",
        "The date some months before or after.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let day = dates::months_after(dates::day(e, at(a, 0)?)?, int(e, at(a, 1)?)?)?;
            Ok(Value::Date(day as f64))
        }
    ),
    // Logical.
    f!(
        "IF",
        "logical",
        "IF(condition, if-true, [if-false])",
        "One value or another, as a condition is true.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 3)?;
            if boolean(e, at(a, 0)?)? {
                Ok(chosen(e, at(a, 1)?))
            } else if a.len() > 2 {
                Ok(chosen(e, at(a, 2)?))
            } else {
                Ok(Value::Bool(false))
            }
        }
    ),
    f!(
        "IFERROR",
        "logical",
        "IFERROR(value, if-error)",
        "A value, or another when it is an error.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            match e.scalar(at(a, 0)?) {
                Value::Error(_) => Ok(chosen(e, at(a, 1)?)),
                v => Ok(v),
            }
        }
    ),
    f!(
        "AND",
        "logical",
        "AND(expression, ...)",
        "Whether all the conditions are true.",
        |e: &Eval<'_>, a: &[Expr]| {
            let mut out = true;
            all_values(e, a, |v| {
                if !matches!(v, Value::Empty | Value::Text(_)) {
                    out &= v.to_bool()?;
                }
                Ok(())
            })?;
            Ok(Value::Bool(out))
        }
    ),
    f!(
        "OR",
        "logical",
        "OR(expression, ...)",
        "Whether any of the conditions is true.",
        |e: &Eval<'_>, a: &[Expr]| {
            let mut out = false;
            all_values(e, a, |v| {
                if !matches!(v, Value::Empty | Value::Text(_)) {
                    out |= v.to_bool()?;
                }
                Ok(())
            })?;
            Ok(Value::Bool(out))
        }
    ),
    f!(
        "NOT",
        "logical",
        "NOT(expression)",
        "The opposite of a condition.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Bool(!boolean(e, at(a, 0)?)?))
        }
    ),
    f!(
        "TRUE",
        "logical",
        "TRUE()",
        "True.",
        |_e: &Eval<'_>, a: &[Expr]| {
            count(a, 0, 0)?;
            Ok(Value::Bool(true))
        }
    ),
    f!(
        "FALSE",
        "logical",
        "FALSE()",
        "False.",
        |_e: &Eval<'_>, a: &[Expr]| {
            count(a, 0, 0)?;
            Ok(Value::Bool(false))
        }
    ),
    f!(
        "ISBLANK",
        "logical",
        "ISBLANK(cell)",
        "Whether a cell is empty.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            // Of several cells it is false, even with nothing in them.
            let cell = e.arg(at(a, 0)?);
            Ok(Value::Bool(cell.is_one() && *cell.at(0, 0) == Value::Empty))
        }
    ),
    f!(
        "ISERROR",
        "logical",
        "ISERROR(value)",
        "Whether a value is an error.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Bool(matches!(e.scalar(at(a, 0)?), Value::Error(_))))
        }
    ),
    f!(
        "ISNUMBER",
        "logical",
        "ISNUMBER(value)",
        "Whether a value is a number.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Bool(e.scalar(at(a, 0)?).is_numeric()))
        }
    ),
    f!(
        "ISTEXT",
        "logical",
        "ISTEXT(value)",
        "Whether a value is text.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Bool(matches!(e.scalar(at(a, 0)?), Value::Text(_))))
        }
    ),
    f!(
        "ISEVEN",
        "logical",
        "ISEVEN(number)",
        "Whether a number is even.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Bool(int(e, at(a, 0)?)? % 2 == 0))
        }
    ),
    f!(
        "ISODD",
        "logical",
        "ISODD(number)",
        "Whether a number is odd.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Bool(int(e, at(a, 0)?)? % 2 != 0))
        }
    ),
    // Numeric.
    f!(
        "ABS",
        "numeric",
        "ABS(number)",
        "The number without its sign.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(match quantity(e, &e.scalar(at(a, 0)?))? {
                Value::Duration(d) => Value::Duration(d.abs()),
                v => Value::Number(v.to_number()?.abs()),
            })
        }
    ),
    f!(
        "CEILING",
        "numeric",
        "CEILING(number, factor)",
        "The number rounded away from 0 to a multiple.",
        |e: &Eval<'_>, a: &[Expr]| {
            let (n, m) = multiple(e, a)?;
            Ok(Value::Number(if m == 0.0 {
                0.0
            } else {
                (n / m - 1e-12).ceil() * m + 0.0
            }))
        }
    ),
    f!(
        "FLOOR",
        "numeric",
        "FLOOR(number, factor)",
        "The number rounded toward 0 to a multiple.",
        |e: &Eval<'_>, a: &[Expr]| {
            let (n, m) = multiple(e, a)?;
            if m == 0.0 {
                return Err(ErrorKind::DivisionByZero);
            }
            Ok(Value::Number((n / m + 1e-12).floor() * m + 0.0))
        }
    ),
    f!(
        "EVEN",
        "numeric",
        "EVEN(number)",
        "The number rounded away from 0 to an even number.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let n = num(e, at(a, 0)?)?;
            let r = (n.abs() / 2.0).ceil() * 2.0;
            Ok(Value::Number(r.copysign(n)))
        }
    ),
    f!(
        "ODD",
        "numeric",
        "ODD(number)",
        "The number rounded away from 0 to an odd number.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let n = num(e, at(a, 0)?)?;
            let r = ((n.abs() - 1.0) / 2.0).ceil().max(0.0) * 2.0 + 1.0;
            Ok(Value::Number(r.copysign(n)))
        }
    ),
    f!(
        "EXP",
        "numeric",
        "EXP(number)",
        "e raised to a number.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Number(num(e, at(a, 0)?)?.exp()))
        }
    ),
    f!(
        "FACT",
        "numeric",
        "FACT(number)",
        "The factorial of a number.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let n = int(e, at(a, 0)?)?;
            if !(0..=170).contains(&n) {
                return Err(ErrorKind::Number);
            }
            Ok(Value::Number((1..=n).map(|i| i as f64).product()))
        }
    ),
    f!(
        "INT",
        "numeric",
        "INT(number)",
        "The number rounded down to a whole number.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Number(num(e, at(a, 0)?)?.floor()))
        }
    ),
    f!(
        "LN",
        "numeric",
        "LN(number)",
        "The natural logarithm.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let n = num(e, at(a, 0)?)?;
            if n <= 0.0 {
                return Err(ErrorKind::Number);
            }
            Ok(Value::Number(n.ln()))
        }
    ),
    f!(
        "LOG",
        "numeric",
        "LOG(number, [base])",
        "The logarithm in a base, 10 when none is given.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            let n = num(e, at(a, 0)?)?;
            let b = optional(e, a, 1, 10.0)?;
            if n <= 0.0 || b <= 0.0 {
                return Err(ErrorKind::Number);
            }
            // By the logarithms that give whole numbers for whole powers.
            Ok(Value::Number(match b {
                1.0 => return Err(ErrorKind::DivisionByZero),
                2.0 => n.log2(),
                10.0 => n.log10(),
                b => n.ln() / b.ln(),
            }))
        }
    ),
    f!(
        "LOG10",
        "numeric",
        "LOG10(number)",
        "The logarithm in base 10.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let n = num(e, at(a, 0)?)?;
            if n <= 0.0 {
                return Err(ErrorKind::Number);
            }
            Ok(Value::Number(n.log10()))
        }
    ),
    f!(
        "MOD",
        "numeric",
        "MOD(dividend, divisor)",
        "The remainder of a division, with the sign of the divisor.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let n = num(e, at(a, 0)?)?;
            let d = num(e, at(a, 1)?)?;
            if d == 0.0 {
                return Err(ErrorKind::DivisionByZero);
            }
            Ok(Value::Number(n - d * (n / d).floor()))
        }
    ),
    f!(
        "PI",
        "numeric",
        "PI()",
        "The number π.",
        |_e: &Eval<'_>, a: &[Expr]| {
            count(a, 0, 0)?;
            Ok(Value::Number(std::f64::consts::PI))
        }
    ),
    f!(
        "POWER",
        "numeric",
        "POWER(number, exponent)",
        "A number raised to a power.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            Ok(Value::Number(num(e, at(a, 0)?)?.powf(num(e, at(a, 1)?)?)))
        }
    ),
    f!(
        "PRODUCT",
        "numeric",
        "PRODUCT(number, ...)",
        "The product of the numbers.",
        |e: &Eval<'_>, a: &[Expr]| { Ok(Value::Number(numbers(e, a)?.iter().product())) }
    ),
    f!(
        "QUOTIENT",
        "numeric",
        "QUOTIENT(dividend, divisor)",
        "The whole part of a division.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let d = num(e, at(a, 1)?)?;
            if d == 0.0 {
                return Err(ErrorKind::DivisionByZero);
            }
            Ok(Value::Number((num(e, at(a, 0)?)? / d).trunc()))
        }
    ),
    f!(
        "ROUND",
        "numeric",
        "ROUND(number, decimals)",
        "The number rounded to some decimal places.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            let d = optional(e, a, 1, 0.0)? as i64;
            Ok(Value::Number(round_to(num(e, at(a, 0)?)?, d, f64::round)))
        }
    ),
    f!(
        "ROUNDDOWN",
        "numeric",
        "ROUNDDOWN(number, decimals)",
        "The number rounded toward 0.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            let d = optional(e, a, 1, 0.0)? as i64;
            Ok(Value::Number(round_to(num(e, at(a, 0)?)?, d, f64::trunc)))
        }
    ),
    f!(
        "ROUNDUP",
        "numeric",
        "ROUNDUP(number, decimals)",
        "The number rounded away from 0.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            let d = optional(e, a, 1, 0.0)? as i64;
            Ok(Value::Number(round_to(num(e, at(a, 0)?)?, d, |x| {
                x.abs().ceil().copysign(x)
            })))
        }
    ),
    f!(
        "SIGN",
        "numeric",
        "SIGN(number)",
        "1, 0 or -1, by the sign of the number.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let n = num(e, at(a, 0)?)?;
            Ok(Value::Number(if n > 0.0 {
                1.0
            } else if n < 0.0 {
                -1.0
            } else {
                0.0
            }))
        }
    ),
    f!(
        "SQRT",
        "numeric",
        "SQRT(number)",
        "The square root.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let n = num(e, at(a, 0)?)?;
            if n < 0.0 {
                return Err(ErrorKind::Number);
            }
            Ok(Value::Number(n.sqrt()))
        }
    ),
    f!(
        "SUM",
        "numeric",
        "SUM(value, ...)",
        "The sum of the numbers.",
        |e: &Eval<'_>, a: &[Expr]| totals(e, a)?.added()
    ),
    f!(
        "SUMIF",
        "numeric",
        "SUMIF(test-values, condition, [sum-values])",
        "The sum of the cells that meet a condition.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 3)?;
            let places = places(e, at(a, 0)?, at(a, 1)?)?;
            let (added, kind) = numbers_at(e, at(a, if a.len() > 2 { 2 } else { 0 })?, &places)?;
            Ok(kind.value(added.iter().fold(0.0, |s, n| s + n)))
        }
    ),
    f!(
        "SUMPRODUCT",
        "numeric",
        "SUMPRODUCT(range, range, ...)",
        "The sum of the products of the matching cells.",
        |e: &Eval<'_>, a: &[Expr]| {
            if a.is_empty() {
                return Err(ErrorKind::Value);
            }
            let ranges: Vec<_> = a.iter().map(|x| e.arg(x)).collect();
            let ranges: Vec<_> = ranges.iter().map(Arg::values).collect();
            let n = ranges.first().map_or(0, Vec::len);
            if ranges.iter().any(|r| r.len() != n) {
                return Err(ErrorKind::Value);
            }
            let mut s = 0.0;
            let (mut numbers, mut durations) = (false, false);
            for i in 0..n {
                let mut p = 1.0;
                for r in &ranges {
                    p *= match r.get(i).ok_or(ErrorKind::Value)? {
                        Value::Number(x) => {
                            numbers = true;
                            *x
                        }
                        Value::Duration(x) => {
                            durations = true;
                            *x
                        }
                        Value::Date(_) => return Err(ErrorKind::Value),
                        Value::Error(err) => return Err(*err),
                        _ => 0.0,
                    };
                }
                s += p;
            }
            // Durations by numbers are durations, and by durations none.
            Ok(if numbers && durations {
                Value::Duration(s)
            } else {
                Value::Number(s)
            })
        }
    ),
    f!(
        "SUMSQ",
        "numeric",
        "SUMSQ(number, ...)",
        "The sum of the squares of the numbers.",
        |e: &Eval<'_>, a: &[Expr]| {
            Ok(Value::Number(numbers(e, a)?.iter().map(|x| x * x).sum()))
        }
    ),
    f!(
        "TRUNC",
        "numeric",
        "TRUNC(number, [decimals])",
        "The number cut to some decimal places.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            let d = optional(e, a, 1, 0.0)? as i64;
            Ok(Value::Number(round_to(num(e, at(a, 0)?)?, d, f64::trunc)))
        }
    ),
    // Statistical.
    f!(
        "AVERAGE",
        "statistical",
        "AVERAGE(value, ...)",
        "The mean of the numbers.",
        |e: &Eval<'_>, a: &[Expr]| {
            let t = totals(e, a)?;
            if t.numbers == 0 {
                return Err(ErrorKind::DivisionByZero);
            }
            Ok(t.kind.value(t.sum() / t.numbers as f64))
        }
    ),
    f!(
        "AVERAGEA",
        "statistical",
        "AVERAGEA(value, ...)",
        "The mean of the values, with text as 0.",
        |e: &Eval<'_>, a: &[Expr]| {
            let (v, kind) = kinded_a(e, a)?;
            Ok(kind.value(mean(&v)?))
        }
    ),
    f!(
        "AVERAGEIF",
        "statistical",
        "AVERAGEIF(test-values, condition, [average-values])",
        "The mean of the cells that meet a condition.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 3)?;
            let places = places(e, at(a, 0)?, at(a, 1)?)?;
            let (picked, kind) = numbers_at(e, at(a, if a.len() > 2 { 2 } else { 0 })?, &places)?;
            Ok(kind.value(mean(&picked)?))
        }
    ),
    f!(
        "COUNT",
        "statistical",
        "COUNT(value, ...)",
        "How many of the values are numbers.",
        |e: &Eval<'_>, a: &[Expr]| { Ok(Value::Number(value_totals(e, a).numbers as f64,)) }
    ),
    f!(
        "COUNTA",
        "statistical",
        "COUNTA(value, ...)",
        "How many of the values are not empty.",
        |e: &Eval<'_>, a: &[Expr]| { Ok(Value::Number(value_totals(e, a).filled as f64,)) }
    ),
    f!(
        "COUNTBLANK",
        "statistical",
        "COUNTBLANK(range)",
        "How many cells are empty.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let mut empty = 0.0;
            all_values(e, a, |v| {
                if matches!(v, Value::Empty) {
                    empty += 1.0;
                }
                Ok(())
            })?;
            Ok(Value::Number(empty))
        }
    ),
    f!(
        "COUNTIF",
        "statistical",
        "COUNTIF(test-values, condition)",
        "How many cells meet a condition.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let places = places(e, at(a, 0)?, at(a, 1)?)?;
            Ok(Value::Number(places.len() as f64))
        }
    ),
    f!(
        "LARGE",
        "statistical",
        "LARGE(range, ranking)",
        "The nth largest number.",
        |e: &Eval<'_>, a: &[Expr]| ranked(e, a, |x, y| y.total_cmp(x))
    ),
    f!(
        "SMALL",
        "statistical",
        "SMALL(range, ranking)",
        "The nth smallest number.",
        |e: &Eval<'_>, a: &[Expr]| ranked(e, a, |x, y| x.total_cmp(y))
    ),
    f!(
        "MAX",
        "statistical",
        "MAX(value, ...)",
        "The largest number.",
        |e: &Eval<'_>, a: &[Expr]| {
            let t = totals(e, a)?;
            Ok(t.kind.value(if t.numbers == 0 { 0.0 } else { t.max }))
        }
    ),
    f!(
        "MAXA",
        "statistical",
        "MAXA(value, ...)",
        "The largest value, with text as 0.",
        |e: &Eval<'_>, a: &[Expr]| {
            let (v, kind) = kinded_a(e, a)?;
            Ok(kind.value(if v.is_empty() {
                0.0
            } else {
                v.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            }))
        }
    ),
    f!(
        "MIN",
        "statistical",
        "MIN(value, ...)",
        "The smallest number.",
        |e: &Eval<'_>, a: &[Expr]| {
            let t = totals(e, a)?;
            Ok(t.kind.value(if t.numbers == 0 { 0.0 } else { t.min }))
        }
    ),
    f!(
        "MINA",
        "statistical",
        "MINA(value, ...)",
        "The smallest value, with text as 0.",
        |e: &Eval<'_>, a: &[Expr]| {
            let (v, kind) = kinded_a(e, a)?;
            Ok(kind.value(if v.is_empty() {
                0.0
            } else {
                v.iter().copied().fold(f64::INFINITY, f64::min)
            }))
        }
    ),
    f!(
        "MEDIAN",
        "statistical",
        "MEDIAN(value, ...)",
        "The middle number.",
        |e: &Eval<'_>, a: &[Expr]| {
            let (mut v, kind) = kinded(e, a)?;
            v.sort_by(f64::total_cmp);
            let (low, high) = v.split_at(v.len() / 2);
            let middle = high.first().copied().ok_or(ErrorKind::Number)?;
            Ok(kind.value(match low.last() {
                Some(below) if v.len() % 2 == 0 => (below + middle) / 2.0,
                _ => middle,
            }))
        }
    ),
    f!(
        "MODE",
        "statistical",
        "MODE(number, ...)",
        "The number that comes most often.",
        |e: &Eval<'_>, a: &[Expr]| {
            let (v, kind) = kinded(e, a)?;
            // -0 and 0 are one number.
            let key = |x: f64| (x + 0.0).to_bits();
            let mut times: HashMap<u64, usize> = HashMap::new();
            for x in &v {
                *times.entry(key(*x)).or_default() += 1;
            }
            // The first of those that come most often.
            let most = times.values().copied().max().filter(|n| *n > 1);
            v.iter()
                .find(|x| times.get(&key(**x)).copied() == most)
                .filter(|_| most.is_some())
                .map(|x| kind.value(*x))
                .ok_or(ErrorKind::NotAvailable)
        }
    ),
    f!(
        "RANK",
        "statistical",
        "RANK(number, range, [order])",
        "The position of a number in a list.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 3)?;
            let (one, kind) = kinded(e, a.get(..1).unwrap_or_default())?;
            let n = one.first().copied().ok_or(ErrorKind::Value)?;
            let (v, of) = kinded(e, a.get(1..2).unwrap_or_default())?;
            if kind.with(of) == Kind::Mixed {
                return Err(ErrorKind::Value);
            }
            let ascending = optional(e, a, 2, 0.0)? != 0.0;
            if !v.contains(&n) {
                return Err(ErrorKind::NotAvailable);
            }
            let above = v
                .iter()
                .filter(|x| if ascending { **x < n } else { **x > n })
                .count();
            Ok(Value::Number((above + 1) as f64))
        }
    ),
    f!(
        "STDEV",
        "statistical",
        "STDEV(value, ...)",
        "The standard deviation of a sample.",
        |e: &Eval<'_>, a: &[Expr]| {
            let (v, kind) = kinded(e, a)?;
            Ok(kind.length(variance(&v, true)?.sqrt()))
        }
    ),
    f!(
        "STDEVP",
        "statistical",
        "STDEVP(value, ...)",
        "The standard deviation of a population.",
        |e: &Eval<'_>, a: &[Expr]| {
            let (v, kind) = kinded(e, a)?;
            Ok(kind.length(variance(&v, false)?.sqrt()))
        }
    ),
    f!(
        "VAR",
        "statistical",
        "VAR(number, ...)",
        "The variance of a sample.",
        |e: &Eval<'_>, a: &[Expr]| { Ok(Value::Number(variance(&numbers(e, a)?, true)?)) }
    ),
    f!(
        "VARP",
        "statistical",
        "VARP(number, ...)",
        "The variance of a population.",
        |e: &Eval<'_>, a: &[Expr]| { Ok(Value::Number(variance(&numbers(e, a)?, false)?)) }
    ),
    // Lookup.
    f!(
        "CHOOSE",
        "lookup",
        "CHOOSE(index, value, ...)",
        "The value at a position in a list.",
        |e: &Eval<'_>, a: &[Expr]| {
            if a.len() < 2 {
                return Err(ErrorKind::Value);
            }
            let i = int(e, at(a, 0)?)?;
            usize::try_from(i)
                .ok()
                .filter(|i| *i >= 1)
                .and_then(|i| a.get(i))
                .map(|x| chosen(e, x))
                .ok_or(ErrorKind::Value)
        }
    ),
    f!(
        "MATCH",
        "lookup",
        "MATCH(value, range, [kind])",
        "The position of a value in a range.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 3)?;
            let needle = e.scalar(at(a, 0)?);
            let kind = optional(e, a, 2, 1.0)? as i64;
            let found = |i| Value::Number((i + 1) as f64);
            if kind == 0
                && matching::expression(e, at(a, 0)?).is_none()
                && let Some(area) = e.area(at(a, 1)?)
                && let Some(place) = indexed_position(e, &needle, area?)?
            {
                return place.map(found).ok_or(ErrorKind::NotAvailable);
            }
            let hay = e.arg(at(a, 1)?);
            let (rows, cols) = hay.shape();
            if rows > 1 && cols > 1 {
                return Err(ErrorKind::Value);
            }
            let to = match kind {
                0 => Match::Exact,
                -1 => Match::Above,
                _ => Match::Below,
            };
            let place = looked_up(e, at(a, 0)?, &needle, &hay.values(), to)?;
            place.map(found).ok_or(ErrorKind::NotAvailable)
        }
    ),
    f!(
        "VLOOKUP",
        "lookup",
        "VLOOKUP(value, range, column, [close-match])",
        "A value from a column, in the row where the first column has a value.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 4)?;
            let needle = e.scalar(at(a, 0)?);
            let col = int(e, at(a, 2)?)?;
            let to = closeness(e, a)?;
            if to == Match::Exact
                && matching::expression(e, at(a, 0)?).is_none()
                && let Some(area) = e.area(at(a, 1)?)
            {
                let area = area?;
                let (_, cols) = area.shape();
                if col < 1 || col as usize > cols {
                    return Err(ErrorKind::Reference);
                }
                if let Some(place) = indexed_position(e, &needle, area.first_col())? {
                    let place = place.ok_or(ErrorKind::NotAvailable)?;
                    let cell = area
                        .nth(place * cols + col as usize - 1)
                        .ok_or(ErrorKind::Reference)?;
                    return Ok(e.context.cell(cell).clone());
                }
            }
            let r = e.arg(at(a, 1)?);
            let (rows, cols) = r.shape();
            if col < 1 || col as usize > cols {
                return Err(ErrorKind::Reference);
            }
            let first: Vec<&Value> = (0..rows).map(|i| r.at(i, 0)).collect();
            let row =
                looked_up(e, at(a, 0)?, &needle, &first, to)?.ok_or(ErrorKind::NotAvailable)?;
            Ok(r.at(row, col as usize - 1).clone())
        }
    ),
    f!(
        "HLOOKUP",
        "lookup",
        "HLOOKUP(value, range, row, [close-match])",
        "A value from a row, in the column where the first row has a value.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 4)?;
            let needle = e.scalar(at(a, 0)?);
            let row = int(e, at(a, 2)?)?;
            let to = closeness(e, a)?;
            if to == Match::Exact
                && matching::expression(e, at(a, 0)?).is_none()
                && let Some(area) = e.area(at(a, 1)?)
            {
                let area = area?;
                let (rows, cols) = area.shape();
                if row < 1 || row as usize > rows {
                    return Err(ErrorKind::Reference);
                }
                if let Some(place) = indexed_position(e, &needle, area.first_row())? {
                    let place = place.ok_or(ErrorKind::NotAvailable)?;
                    let cell = area
                        .nth((row as usize - 1) * cols + place)
                        .ok_or(ErrorKind::Reference)?;
                    return Ok(e.context.cell(cell).clone());
                }
            }
            let r = e.arg(at(a, 1)?);
            let (rows, cols) = r.shape();
            if row < 1 || row as usize > rows {
                return Err(ErrorKind::Reference);
            }
            let first: Vec<&Value> = (0..cols).map(|i| r.at(0, i)).collect();
            let col =
                looked_up(e, at(a, 0)?, &needle, &first, to)?.ok_or(ErrorKind::NotAvailable)?;
            Ok(r.at(row as usize - 1, col).clone())
        }
    ),
    f!(
        "ROWS",
        "lookup",
        "ROWS(range, [headers])",
        "How many rows a range has.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            // The size of a range is in its reference: its cells are
            // not read.
            let (from, to) = match e.area(at(a, 0)?) {
                Some(area) => (area?.start().0, area?.end().0),
                None => return Ok(Value::Number(e.arg(at(a, 0)?).shape().0 as f64)),
            };
            if optional(e, a, 1, 0.0)? == 0.0 {
                return Ok(Value::Number(f64::from(to - from + 1)));
            }
            let col = e
                .area(at(a, 0)?)
                .and_then(Result::ok)
                .map_or(0, |a| a.start().1);
            let body = e.context.body_rows(col);
            let (from, to) = (from.max(body.start), (to + 1).min(body.end));
            Ok(Value::Number(f64::from(to.saturating_sub(from))))
        }
    ),
    f!(
        "COLUMNS",
        "lookup",
        "COLUMNS(range, [headers])",
        "How many columns a range has.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            // The size of a range is in its reference: its cells are
            // not read.
            let (from, to) = match e.area(at(a, 0)?) {
                Some(area) => (area?.start().1, area?.end().1),
                None => return Ok(Value::Number(e.arg(at(a, 0)?).shape().1 as f64)),
            };
            if optional(e, a, 1, 0.0)? == 0.0 {
                return Ok(Value::Number(f64::from(to - from + 1)));
            }
            let body = e.context.body_cols(from);
            let (from, to) = (from.max(body.start), (to + 1).min(body.end));
            Ok(Value::Number(f64::from(to.saturating_sub(from))))
        }
    ),
    f!(
        "ROW",
        "lookup",
        "ROW([cell])",
        "The number of the row of a cell.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 0, 1)?;
            let row = match a.first() {
                None | Some(Expr::Omitted) => e.context.here().ok_or(ErrorKind::Reference)?.row,
                Some(x) => e.area(x).ok_or(ErrorKind::Value)??.start().0,
            };
            Ok(Value::Number(f64::from(row + 1)))
        }
    ),
    f!(
        "COLUMN",
        "lookup",
        "COLUMN([cell])",
        "The number of the column of a cell.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 0, 1)?;
            let col = match a.first() {
                None | Some(Expr::Omitted) => e.context.here().ok_or(ErrorKind::Reference)?.col,
                Some(x) => e.area(x).ok_or(ErrorKind::Value)??.start().1,
            };
            Ok(Value::Number(f64::from(col % TABLE_COLUMNS + 1)))
        }
    ),
    // Text.
    f!(
        "CHAR",
        "text",
        "CHAR(code)",
        "The character of a code.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            // Of the control characters, those that part lines and columns
            // of text, which files of other spreadsheets use.
            let c = u32::try_from(int(e, at(a, 0)?)?)
                .ok()
                .filter(|c| *c <= 0xffff)
                .and_then(char::from_u32)
                .filter(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
                .ok_or(ErrorKind::Value)?;
            Ok(Value::Text(c.to_string()))
        }
    ),
    f!(
        "CODE",
        "text",
        "CODE(text)",
        "The code of the first character.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let c = text(e, at(a, 0)?)?.chars().next().ok_or(ErrorKind::Value)?;
            Ok(Value::Number(f64::from(u32::from(c))))
        }
    ),
    f!(
        "CLEAN",
        "text",
        "CLEAN(text)",
        "The text without the characters that do not print.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Text(
                text(e, at(a, 0)?)?.chars().filter(|c| *c >= ' ').collect(),
            ))
        }
    ),
    f!(
        "CONCATENATE",
        "text",
        "CONCATENATE(text, ...)",
        "The texts joined.",
        |e: &Eval<'_>, a: &[Expr]| {
            let mut s = String::new();
            for x in a {
                s += &text(e, x)?;
                if s.len() > MAX_TEXT {
                    return Err(ErrorKind::Value);
                }
            }
            Ok(Value::Text(s))
        }
    ),
    f!(
        "EXACT",
        "text",
        "EXACT(text, text)",
        "Whether two texts are the same, in the same case.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            Ok(Value::Bool(text(e, at(a, 0)?)? == text(e, at(a, 1)?)?))
        }
    ),
    f!(
        "FIND",
        "text",
        "FIND(search, text, [start])",
        "Where a text starts in another, in the same case.",
        |e: &Eval<'_>, a: &[Expr]| find(e, a, false)
    ),
    f!(
        "SEARCH",
        "text",
        "SEARCH(search, text, [start])",
        "Where a text starts in another, in any case.",
        |e: &Eval<'_>, a: &[Expr]| find(e, a, true)
    ),
    f!(
        "FIXED",
        "text",
        "FIXED(number, [places], [no-separators])",
        "The number as text with some decimal places.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 3)?;
            let places = optional(e, a, 1, 2.0)?.clamp(-15.0, 15.0) as i64;
            let n = round_to(num(e, at(a, 0)?)?, places, f64::round) + 0.0;
            let s = format!("{:.*}", places.max(0) as usize, n);
            let (decimal, group) = e.context.marks();
            let plain = optional(e, a, 2, 0.0)? != 0.0;
            Ok(Value::Text(with_marks(
                &s,
                decimal,
                (!plain).then_some(group),
            )))
        }
    ),
    f!(
        "LEFT",
        "text",
        "LEFT(text, [length])",
        "The first characters of a text.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            let n = length_of(e, a, 1, 1.0)?;
            Ok(Value::Text(
                text(e, at(a, 0)?)?.graphemes(true).take(n).collect(),
            ))
        }
    ),
    f!(
        "RIGHT",
        "text",
        "RIGHT(text, [length])",
        "The last characters of a text.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            let n = length_of(e, a, 1, 1.0)?;
            let t = text(e, at(a, 0)?)?;
            let from = t.graphemes(true).count().saturating_sub(n);
            Ok(Value::Text(t.graphemes(true).skip(from).collect()))
        }
    ),
    f!(
        "MID",
        "text",
        "MID(text, start, length)",
        "Some characters from the middle of a text.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let start = usize::try_from(int(e, at(a, 1)?)? - 1).map_err(|_| ErrorKind::Value)?;
            let n = length_of(e, a, 2, 0.0)?;
            let t = text(e, at(a, 0)?)?;
            Ok(Value::Text(t.graphemes(true).skip(start).take(n).collect()))
        }
    ),
    f!(
        "LEN",
        "text",
        "LEN(text)",
        "How many characters a text has.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let t = text(e, at(a, 0)?)?;
            Ok(Value::Number(t.graphemes(true).count() as f64))
        }
    ),
    f!(
        "LOWER",
        "text",
        "LOWER(text)",
        "The text in lower case.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Text(text(e, at(a, 0)?)?.to_lowercase()))
        }
    ),
    f!(
        "UPPER",
        "text",
        "UPPER(text)",
        "The text in capitals.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Text(text(e, at(a, 0)?)?.to_uppercase()))
        }
    ),
    f!(
        "PROPER",
        "text",
        "PROPER(text)",
        "The text with the first letter of each word in capitals.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let mut out = String::new();
            let mut start = true;
            for c in text(e, at(a, 0)?)?.chars() {
                if c.is_alphabetic() {
                    if start {
                        out.extend(c.to_uppercase());
                    } else {
                        out.extend(c.to_lowercase());
                    }
                    start = false;
                } else {
                    out.push(c);
                    start = !matches!(c, '’' | '\'');
                }
            }
            Ok(Value::Text(out))
        }
    ),
    f!(
        "REPT",
        "text",
        "REPT(text, times)",
        "The text repeated.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let n = usize::try_from(int(e, at(a, 1)?)?).map_err(|_| ErrorKind::Value)?;
            let t = text(e, at(a, 0)?)?;
            if t.len().saturating_mul(n) > MAX_TEXT {
                return Err(ErrorKind::Value);
            }
            Ok(Value::Text(t.repeat(n)))
        }
    ),
    f!(
        "SUBSTITUTE",
        "text",
        "SUBSTITUTE(text, search, replacement, [occurrence])",
        "The text with a part replaced.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 4)?;
            let t = text(e, at(a, 0)?)?;
            let old = text(e, at(a, 1)?)?;
            let new = text(e, at(a, 2)?)?;
            let nth = match a.get(3) {
                Some(x) => Some(int(e, x)?),
                None => None,
            };
            if let Some(out) = texts::substituted(e, &t, at(a, 1)?, &new, nth) {
                return out;
            }
            if old.is_empty() {
                return Ok(Value::Text(t));
            }
            // A long text with a long replacement for each character
            // would be gigabytes: its length is known first.
            if new.len() > old.len() {
                let times = if a.len() > 3 {
                    1
                } else {
                    t.matches(&old).count()
                };
                let len = t.len() + times.saturating_mul(new.len() - old.len());
                if len > MAX_TEXT {
                    return Err(ErrorKind::Value);
                }
            }
            if a.len() > 3 {
                let k = usize::try_from(int(e, at(a, 3)?)?).map_err(|_| ErrorKind::Value)?;
                if let Some((i, _)) = t.match_indices(&old).nth(k.saturating_sub(1)) {
                    return Ok(Value::Text(format!(
                        "{}{}{}",
                        &t[..i],
                        new,
                        &t[i + old.len()..]
                    )));
                }
                return Ok(Value::Text(t));
            }
            Ok(Value::Text(t.replace(&old, &new)))
        }
    ),
    f!(
        "TRIM",
        "text",
        "TRIM(text)",
        "The text without extra spaces.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Text(
                text(e, at(a, 0)?)?
                    .split(' ')
                    .filter(|word| !word.is_empty())
                    .collect::<Vec<_>>()
                    .join(" "),
            ))
        }
    ),
    f!(
        "VALUE",
        "text",
        "VALUE(text)",
        "The number that a text writes.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Number(num(e, at(a, 0)?)?))
        }
    ),
    // Trigonometric.
    f!(
        "SIN",
        "trigonometric",
        "SIN(angle)",
        "The sine of an angle in radians.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Number(num(e, at(a, 0)?)?.sin()))
        }
    ),
    f!(
        "COS",
        "trigonometric",
        "COS(angle)",
        "The cosine of an angle in radians.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Number(num(e, at(a, 0)?)?.cos()))
        }
    ),
    f!(
        "TAN",
        "trigonometric",
        "TAN(angle)",
        "The tangent of an angle in radians.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Number(num(e, at(a, 0)?)?.tan()))
        }
    ),
    f!(
        "ATAN",
        "trigonometric",
        "ATAN(number)",
        "The angle of a tangent, in radians.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Number(num(e, at(a, 0)?)?.atan()))
        }
    ),
    f!(
        "DEGREES",
        "trigonometric",
        "DEGREES(radians)",
        "An angle in degrees.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Number(num(e, at(a, 0)?)?.to_degrees()))
        }
    ),
    f!(
        "RADIANS",
        "trigonometric",
        "RADIANS(degrees)",
        "An angle in radians.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Number(num(e, at(a, 0)?)?.to_radians()))
        }
    ),
];

/// Where a text, or what a regular expression finds, is in another from a
/// place on, by characters from 1.
fn find(e: &Eval<'_>, a: &[Expr], any_case: bool) -> Result<Value> {
    count(a, 2, 3)?;
    let hay = text(e, at(a, 1)?)?;
    let start =
        usize::try_from(whole(optional(e, a, 2, 1.0)?)? - 1).map_err(|_| ErrorKind::Value)?;
    let starts = || hay.grapheme_indices(true).map(|(i, _)| i);
    let from = match starts().nth(start) {
        Some(i) => i,
        None if start == starts().count() => hay.len(),
        None => return Err(ErrorKind::Value),
    };
    let place = match matching::expression(e, at(a, 0)?) {
        Some(expression) => {
            let found = expression?.captures(e, &hay)?;
            let mut places = found.iter().filter_map(|c| Some(c.get(0)?.start()));
            places.find(|i| *i >= from)
        }
        None => {
            let needle = text(e, at(a, 0)?)?;
            let wild = any_case && needle.contains(['*', '?', '~']);
            let (n, h) = (needle.len() as u64 + 1, hay.len() as u64 + 1);
            if !e.context.spend(if wild { n * h } else { n + h }) {
                return Err(ErrorKind::Value);
            }
            match (any_case, wild) {
                (false, _) => hay
                    .get(from..)
                    .and_then(|h| h.find(&needle))
                    .map(|i| i + from),
                (_, false) => found_in_any_case(&needle, &hay, from),
                _ => found_like(&needle, &hay, from),
            }
        }
    };
    let place = place.ok_or(ErrorKind::Value)?;
    Ok(Value::Number(
        starts().filter(|i| *i <= place).count().max(1) as f64,
    ))
}

/// Where a text is in another from a byte on, in any case.
fn found_in_any_case(needle: &str, hay: &str, from: usize) -> Option<usize> {
    let needle: String = needle.chars().map(matching::folded).collect();
    let rest = hay.get(from..)?;
    let folded: String = rest.chars().map(matching::folded).collect();
    // Each character is one here too, though perhaps of another length.
    let before = folded.get(..folded.find(&needle)?)?.chars().count();
    let place = rest
        .char_indices()
        .nth(before)
        .map_or(rest.len(), |(i, _)| i);
    Some(from + place)
}

/// Where a pattern matches in a text from a byte on.
fn found_like(pattern: &str, hay: &str, from: usize) -> Option<usize> {
    let rest = hay.get(from..)?;
    let chars: Vec<(usize, char)> = rest.char_indices().collect();
    let text: Vec<char> = chars.iter().map(|(_, c)| matching::folded(*c)).collect();
    // The text matches from where the first part of the pattern first
    // does, if the other parts follow it; from no later place otherwise,
    // which leaves them less text.
    let pattern = Pattern::new(pattern);
    let mut parts = pattern.0.split(|c| *c == ANY);
    let first = parts.next()?;
    let rest: Vec<&[char]> = parts.collect();
    let i = find_part(first, &text, 0)?;
    parts_in_order(&rest, &text, i + first.len())?;
    chars.get(i).map(|(place, _)| from + place)
}

/// A number written with a point, with the marks of the document, and
/// with none between the thousands when no mark is given.
fn with_marks(s: &str, decimal: char, group: Option<char>) -> String {
    let (sign, rest) = s.strip_prefix('-').map_or(("", s), |r| ("-", r));
    let (whole, fraction) = rest.split_once('.').unwrap_or((rest, ""));
    let mut out = sign.to_owned();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.extend(group);
        }
        out.push(c);
    }
    if !fraction.is_empty() {
        out.push(decimal);
        out.push_str(fraction);
    }
    out
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use crate::eval::tests::{Limited, Sheet, run};
    use crate::parse::CellRef;
    use crate::value::{ErrorKind, Value};

    fn sheet() -> Sheet {
        let mut s = Sheet::default();
        for (i, v) in [3.0, 1.0, 4.0, 1.0, 5.0].iter().enumerate() {
            s.set(&format!("A{}", i + 1), Value::Number(*v));
        }
        s.set("B1", Value::Text("maçã".into()));
        s.set("B2", Value::Text("banana".into()));
        s.set("B3", Value::Text("Maçã".into()));
        s
    }

    /// Each list of up to three numbers at the ends of what a function
    /// takes: one that never ends holds this test.
    #[test]
    fn t106_every_function_ends_with_any_three_numbers() {
        let numbers = ["0", "1", "-1", "0.5", "3", "1E+16", "1E+300", "1.7E+308"];
        for f in crate::FUNCTIONS.iter() {
            for list in 0..numbers.len().pow(3) {
                let digits = [list / 64, list / 8 % 8, list % 8];
                let list = digits.map(|i| numbers[i]);
                for size in 1..=3 {
                    let text = format!("={}({})", f.name, list[..size].join(","));
                    let formula = crate::Formula::parse(&text).unwrap();
                    crate::evaluate(&formula, &Limited(Cell::new(1 << 20)));
                }
            }
        }
    }

    #[test]
    fn t106_a_binomial_of_too_many_trials_ends() {
        // Past 2^53 the numbers are more than 1 apart: a search that
        // steps by 1 stood still, and a file could stop the app.
        let s = sheet();
        for trials in ["1E+16", "1E+300", "1.7E+308"] {
            let formula = format!("=CRITBINOM({trials},1,0.5)");
            assert_eq!(run(&s, &formula), Value::Number(trials.parse().unwrap()));
        }
    }

    #[test]
    fn tab_32_statistics() {
        let s = sheet();
        assert_eq!(run(&s, "=SUM(A1:A5)"), Value::Number(14.0));
        assert_eq!(run(&s, "=AVERAGE(A1:A5)"), Value::Number(2.8));
        assert_eq!(run(&s, "=MAX(A1:A5)"), Value::Number(5.0));
        assert_eq!(run(&s, "=MIN(A1:A5)"), Value::Number(1.0));
        assert_eq!(run(&s, "=MEDIAN(A1:A5)"), Value::Number(3.0));
        assert_eq!(run(&s, "=COUNT(A1:B5)"), Value::Number(5.0));
        assert_eq!(run(&s, "=COUNTA(A1:B5)"), Value::Number(8.0));
        assert_eq!(run(&s, "=COUNTIF(A1:A5,\">2\")"), Value::Number(3.0));
        assert_eq!(run(&s, "=COUNTIF(B1:B5,\"maçã\")"), Value::Number(2.0));
        assert_eq!(run(&s, "=COUNTIF(B1:B5,\"b*\")"), Value::Number(1.0));
        assert_eq!(run(&s, "=SUMIF(A1:A5,1)"), Value::Number(2.0));
        assert_eq!(run(&s, "=MODE(A1:A5)"), Value::Number(1.0));
        assert_eq!(run(&s, "=LARGE(A1:A5,2)"), Value::Number(4.0));
        assert_eq!(run(&s, "=RANK(4,A1:A5)"), Value::Number(2.0));
        assert_eq!(run(&s, "=SUM(0.1,0.2)"), Value::Number(0.3));
        assert_eq!(
            run(&s, "=AVERAGE(B1:B2)"),
            Value::Error(ErrorKind::DivisionByZero)
        );
    }

    #[test]
    fn tab_32_text_logic_and_lookup() {
        let s = sheet();
        assert_eq!(
            run(&s, "=IF(A1>2,\"sim\",\"não\")"),
            Value::Text("sim".into())
        );
        assert_eq!(run(&s, "=IFERROR(1/0,7)"), Value::Number(7.0));
        assert_eq!(run(&s, "=AND(TRUE,A1>1)"), Value::Bool(true));
        assert_eq!(
            run(&s, "=CONCATENATE(\"a\",1,\"b\")"),
            Value::Text("a1b".into())
        );
        assert_eq!(run(&s, "=LEFT(\"maçã\",3)"), Value::Text("maç".into()));
        assert_eq!(run(&s, "=MID(\"abcdef\",2,3)"), Value::Text("bcd".into()));
        assert_eq!(run(&s, "=FIND(\"c\",\"abcabc\",4)"), Value::Number(6.0));
        assert_eq!(run(&s, "=SEARCH(\"B\",\"abc\")"), Value::Number(2.0));
        assert_eq!(
            run(&s, "=PROPER(\"olá mundo\")"),
            Value::Text("Olá Mundo".into())
        );
        assert_eq!(run(&s, "=TRIM(\"  a   b \")"), Value::Text("a b".into()));
        assert_eq!(run(&s, "=FIXED(1234.567,1)"), Value::Text("1,234.6".into()));
        assert_eq!(run(&s, "=INDEX(A1:A5,3)"), Value::Number(4.0));
        assert_eq!(run(&s, "=MATCH(4,A1:A5,0)"), Value::Number(3.0));
        assert_eq!(
            run(&s, "=VLOOKUP(\"banana\",B1:B3,1,FALSE)"),
            Value::Text("banana".into())
        );
        assert_eq!(run(&s, "=ROUND(2.675,2)"), Value::Number(2.68));
        assert_eq!(run(&s, "=ROUND(-2.5,0)"), Value::Number(-3.0));
        assert_eq!(run(&s, "=MOD(-3,2)"), Value::Number(1.0));
        assert_eq!(run(&s, "=CEILING(2.1,0.5)"), Value::Number(2.5));
    }

    #[test]
    fn search_with_wildcards_finds_the_first_match_quickly() {
        let s = sheet();
        assert_eq!(run(&s, "=SEARCH(\"b?d\",\"abcdbxd\")"), Value::Number(2.0));
        assert_eq!(run(&s, "=SEARCH(\"c*x\",\"abcdbxd\")"), Value::Number(3.0));
        assert_eq!(run(&s, "=SEARCH(\"*\",\"abc\",2)"), Value::Number(2.0));
        assert_eq!(
            run(&s, "=SEARCH(\"z*\",\"abc\")"),
            Value::Error(ErrorKind::Value)
        );
        // Text of a few thousand characters took minutes when every start
        // tried every length.
        let long = "a".repeat(4000);
        let formula = format!("=SEARCH(\"*b\",\"{long}\")");
        assert_eq!(run(&s, &formula), Value::Error(ErrorKind::Value));
    }

    #[test]
    fn patterns_match_by_their_parts() {
        for (pattern, text, hit) in [
            ("a*b", "ab", true),
            ("a*b", "axxb", true),
            ("a*b", "axxbc", false),
            ("a?c", "abc", true),
            ("*", "", true),
            ("", "", true),
            ("", "a", false),
            ("a*a", "a", false),
            ("*ab*ab*", "xabyab", true),
            ("*ab*ab*", "xaby", false),
            ("??", "çã", true),
            ("a**b", "ab", true),
        ] {
            assert_eq!(
                super::Pattern::new(pattern).matches(text),
                hit,
                "{pattern} {text}"
            );
        }
        let s = sheet();
        assert_eq!(run(&s, "=COUNTIF(B1:B3,\"b*\")"), Value::Number(1.0));
        // A pattern that once took steps of the pattern by the text from
        // every start (review of the pull request of RV batch 2).
        let slow = "=SEARCH(\"*\"&REPT(\"a\",1000)&\"b\",REPT(\"a\",30000))";
        assert_eq!(run(&s, slow), Value::Error(ErrorKind::Value));
    }

    #[test]
    fn words_that_name_no_number_are_words() {
        let mut s = Sheet::default();
        for (row, text) in ["Nan", "Ann", "inf"].iter().enumerate() {
            let at = CellRef::new(0, row as u32);
            s.cells.insert(at, Value::Text((*text).to_owned()));
        }
        assert_eq!(run(&s, "=COUNTIF(A1:A3,\"nan\")"), Value::Number(1.0));
        assert_eq!(run(&s, "=A3+1"), Value::Error(ErrorKind::Value));
    }

    #[test]
    fn mode_is_the_first_of_the_numbers_that_come_most() {
        let s = sheet();
        assert_eq!(run(&s, "=MODE(3,1,2,1,3)"), Value::Number(3.0));
        assert_eq!(run(&s, "=MODE(3,0,-0,2)"), Value::Number(0.0));
        assert_eq!(run(&s, "=MODE(1,2)"), Value::Error(ErrorKind::NotAvailable));
        // Each number was counted by going through all of them.
        let mut s = Sheet::default();
        for row in 0..100_000 {
            s.cells
                .insert(CellRef::new(0, row), Value::Number(f64::from(row / 2)));
        }
        let start = std::time::Instant::now();
        assert_eq!(run(&s, "=MODE(A1:A100000)"), Value::Number(0.0));
        assert!(start.elapsed().as_secs() < 5);
    }

    #[test]
    fn median_and_right_take_the_middle_and_the_end() {
        let s = sheet();
        assert_eq!(run(&s, "=MEDIAN(3,1,2)"), Value::Number(2.0));
        assert_eq!(run(&s, "=MEDIAN(4,1,2,3)"), Value::Number(2.5));
        assert_eq!(run(&s, "=MEDIAN(7)"), Value::Number(7.0));
        assert_eq!(run(&s, "=RIGHT(\"maçã\",2)"), Value::Text("çã".into()));
        assert_eq!(run(&s, "=RIGHT(\"ab\",5)"), Value::Text("ab".into()));
        assert_eq!(run(&s, "=SUMPRODUCT(A1:A2,A1:A2)"), run(&s, "=A1*A1+A2*A2"));
        assert_eq!(run(&s, "=CHOOSE(2,\"a\",\"b\")"), Value::Text("b".into()));
        assert_eq!(
            run(&s, "=CHOOSE(3,\"a\",\"b\")"),
            Value::Error(ErrorKind::Value)
        );
    }

    #[test]
    fn tab_32_dates_and_money() {
        let s = sheet();
        assert_eq!(run(&s, "=DATE(2009,1,6)"), Value::Date(39_819.0));
        assert_eq!(run(&s, "=YEAR(DATE(2009,1,6))"), Value::Number(2009.0));
        assert_eq!(run(&s, "=WEEKDAY(DATE(2009,1,6))"), Value::Number(3.0));
        assert_eq!(
            run(&s, "=DATE(2009,1,6)-DATE(2009,1,1)"),
            Value::Duration(5.0)
        );
        assert_eq!(run(&s, "=DATE(2009,1,6)+1"), Value::Date(39_820.0));
        assert_eq!(
            run(&s, "=DATEDIF(DATE(2000,3,15),DATE(2009,1,6),\"Y\")"),
            Value::Number(8.0)
        );
        assert_eq!(run(&s, "=EDATE(DATE(2009,1,31),1)"), Value::Date(39_872.0));
        assert_eq!(run(&s, "=HOUR(TIME(13,30,0))"), Value::Number(13.0));
        let Value::Number(p) = run(&s, "=PMT(0.01,12,1000)") else {
            panic!()
        };
        assert!((p + 88.848_788_6).abs() < 1e-6);
    }

    #[test]
    fn rounding_keeps_the_digits_of_the_number() {
        let s0 = sheet();
        // A whole number keeps all its digits (review of the pull
        // request of RV batch 2).
        assert_eq!(
            run(&s0, "=SUM(1234567890123456)"),
            Value::Number(1_234_567_890_123_456.0)
        );
        assert_eq!(
            run(&s0, "=ROUND(1234567890123456,0)"),
            Value::Number(1_234_567_890_123_456.0)
        );
        assert_eq!(run(&s0, "=SUM(0.1,0.2)"), Value::Number(0.3));
        // Rounding to nine decimals first carried numbers close to an
        // integer over it, the product overflowed for large numbers, and
        // SUM lost totals under 1E-12 (review RV, batch 2).
        let s = Sheet::default();
        assert_eq!(run(&s, "=TRUNC(1.9999999999)"), Value::Number(1.0));
        assert_eq!(run(&s, "=ROUNDUP(2.0000000001,0)"), Value::Number(3.0));
        assert_eq!(run(&s, "=ROUNDDOWN(-1.9999999999,0)"), Value::Number(-1.0));
        assert_eq!(run(&s, "=ROUND(1E300,0)"), Value::Number(1e300));
        assert_eq!(run(&s, "=ROUND(1E300,2)"), Value::Number(1e300));
        assert_eq!(run(&s, "=SUM(1E-13)"), Value::Number(1e-13));
        assert_eq!(run(&s, "=ROUND(2.675,2)"), Value::Number(2.68));
        assert_eq!(run(&s, "=ROUND(-2.5,0)"), Value::Number(-3.0));
        assert_eq!(run(&s, "=ROUNDUP(0.1*3,1)"), Value::Number(0.3));
    }
}
