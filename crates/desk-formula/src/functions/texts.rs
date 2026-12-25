// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The functions of text that Numbers 16.0 has beside those of the first
//! documents (B-042).

use super::matching::{Search, expression, nth, replacement};
use super::*;

/// The values of the arguments put together, with a text between each two.
fn joined(e: &Eval<'_>, a: &[Expr], between: &str, skip_empty: bool) -> Result<Value> {
    let mut out = String::new();
    let mut first = true;
    all_values(e, a, |v| {
        if skip_empty && matches!(v, Value::Empty) {
            return Ok(());
        }
        let text = e.text_of(v)?;
        if !first {
            out.push_str(between);
        }
        first = false;
        out.push_str(&text);
        if out.len() > MAX_TEXT || !e.context.spend((between.len() + text.len()) as u64) {
            return Err(ErrorKind::Value);
        }
        Ok(())
    })?;
    Ok(Value::Text(out))
}

/// A text with what a regular expression finds replaced: all, or one of
/// them.
pub(super) fn substituted(
    e: &Eval<'_>,
    text: &str,
    search: &Expr,
    with: &str,
    occurrence: Option<i64>,
) -> Option<Result<Value>> {
    let regex = expression(e, search)?;
    Some((|| {
        let found = regex?.captures(e, text)?;
        let one = occurrence.map(|n| nth(&found, n).and_then(|c| c.get(0)).map(|m| m.start()));
        let mut out = String::new();
        let mut from = 0;
        for captures in &found {
            let Some(whole) = captures.get(0) else {
                continue;
            };
            if one.is_some_and(|one| one != Some(whole.start())) {
                continue;
            }
            out.push_str(text.get(from..whole.start()).unwrap_or_default());
            out.push_str(&replacement(with, captures));
            from = whole.end();
            if out.len() > MAX_TEXT {
                return Err(ErrorKind::Value);
            }
        }
        out.push_str(text.get(from..).unwrap_or_default());
        Ok(Value::Text(out))
    })())
}

/// An array as it is written in a formula: columns parted by commas and
/// rows by semicolons.
fn written(e: &Eval<'_>, x: &Expr) -> Result<String> {
    let arg = e.arg(x);
    let (_, cols) = arg.shape();
    let mut out = String::from("{");
    for (i, v) in arg.values().into_iter().enumerate() {
        if i > 0 {
            out.push(if i % cols.max(1) == 0 { ';' } else { ',' });
        }
        out.push_str(&match v {
            Value::Error(err) => err.code().to_owned(),
            Value::Number(_) | Value::Bool(_) | Value::Empty => v.to_text()?,
            v => format!("\"{}\"", e.text_of(v)?.replace('"', "\"\"")),
        });
        if out.len() >= MAX_TEXT {
            return Err(ErrorKind::Value);
        }
    }
    out.push('}');
    Ok(out)
}

/// The functions.
pub(super) static TEXTS: &[FunctionInfo] = &[
    f!(
        "ARRAYTOTEXT",
        "text",
        "ARRAYTOTEXT(array, [format])",
        "The values of a range in one text, to read (0) or as a formula writes them (1).",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            match optional(e, a, 1, 0.0)? {
                0.0 => joined(e, a.get(..1).unwrap_or_default(), ", ", false),
                1.0 => Ok(Value::Text(written(e, at(a, 0)?)?)),
                _ => Err(ErrorKind::Value),
            }
        }
    ),
    f!(
        "CONCAT",
        "text",
        "CONCAT(string, ...)",
        "The values and ranges put together in one text.",
        |e: &Eval<'_>, a: &[Expr]| {
            at(a, 0)?;
            joined(e, a, "", true)
        }
    ),
    f!(
        "TEXTJOIN",
        "text",
        "TEXTJOIN(delimiter, ignore-empty, string, ...)",
        "The values and ranges put together in one text, with another between them.",
        |e: &Eval<'_>, a: &[Expr]| {
            at(a, 2)?;
            let between = text(e, at(a, 0)?)?;
            let skip = boolean(e, at(a, 1)?)?;
            joined(e, a.get(2..).unwrap_or_default(), &between, skip)
        }
    ),
    f!(
        "COUNTMATCHES",
        "text",
        "COUNTMATCHES(source-string, search-string)",
        "How many times a text is in another.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let source = text(e, at(a, 0)?)?;
            let places = Search::of(e, at(a, 1)?)?.places(e, &source)?;
            Ok(Value::Number(places.len() as f64))
        }
    ),
    f!(
        "DOLLAR",
        "text",
        "DOLLAR(num, [places])",
        "A number as text, in the money of the document.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            let places = optional(e, a, 1, 2.0)?.trunc() as i64;
            let n = round_to(num(e, at(a, 0)?)?, places, f64::round);
            Ok(Value::Text(e.context.money(n, places.clamp(0, 15) as u8)))
        }
    ),
    f!(
        "PLAINTEXT",
        "text",
        "PLAINTEXT(source-string)",
        "A value as text, with no formatting.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Text(text(e, at(a, 0)?)?))
        }
    ),
    f!(
        "REGEX",
        "text",
        "REGEX(regular-expression-string, [case-sensitive])",
        "A regular expression, for the functions that look for a text or take a condition.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            Ok(Value::Text(text(e, at(a, 0)?)?))
        }
    ),
    f!(
        "REGEX.EXTRACT",
        "text",
        "REGEX.EXTRACT(source-string, regular-expression-string, [match-occurrence], [capture-group-occurrence])",
        "What a regular expression finds in a text, or one of its groups.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 4)?;
            let source = text(e, at(a, 0)?)?;
            let regex = match expression(e, at(a, 1)?) {
                Some(regex) => regex?,
                None => matching::Expression::new(e, &text(e, at(a, 1)?)?, false)?,
            };
            let found = regex.captures(e, &source)?;
            let one = nth(&found, optional(e, a, 2, 1.0)?.trunc() as i64);
            let group = usize::try_from(optional(e, a, 3, 0.0)?.trunc() as i64);
            let group = group.map_err(|_| ErrorKind::Value)?;
            let part = one.and_then(|c| c.get(group)).ok_or(ErrorKind::Value)?;
            Ok(Value::Text(part.as_str().to_owned()))
        }
    ),
    f!(
        "REPLACE",
        "text",
        "REPLACE(source-string, start-pos, replace-length, new-string)",
        "A text with some of its characters replaced.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 4, 4)?;
            let source = text(e, at(a, 0)?)?;
            let (start, length) = (int(e, at(a, 1)?)?, int(e, at(a, 2)?)?);
            if start < 1 || length < 0 {
                return Err(ErrorKind::Value);
            }
            let (start, length) = (start as usize - 1, length as usize);
            let mut out: String = source.graphemes(true).take(start).collect();
            out.push_str(&text(e, at(a, 3)?)?);
            out.extend(source.graphemes(true).skip(start).skip(length));
            if out.len() > MAX_TEXT {
                return Err(ErrorKind::Value);
            }
            Ok(Value::Text(out))
        }
    ),
    f!(
        "T",
        "text",
        "T(cell)",
        "The text of a cell, or nothing when it holds another kind of value.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(match e.scalar(at(a, 0)?) {
                v @ (Value::Text(_) | Value::Error(_)) => v,
                _ => Value::Text(String::new()),
            })
        }
    ),
    f!(
        "TEXTAFTER",
        "text",
        "TEXTAFTER(source-string, search-string, [occurrence])",
        "The part of a text after another, which may be there more than once.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 3)?;
            let source = text(e, at(a, 0)?)?;
            let nth = optional(e, a, 2, 1.0)?.trunc() as i64;
            let place = Search::of(e, at(a, 1)?)?.place(e, &source, nth)?;
            let part = source.get(place.end..).unwrap_or_default();
            Ok(Value::Text(part.to_owned()))
        }
    ),
    f!(
        "TEXTBEFORE",
        "text",
        "TEXTBEFORE(source-string, search-string, [occurrence])",
        "The part of a text before another, which may be there more than once.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 3)?;
            let source = text(e, at(a, 0)?)?;
            let nth = optional(e, a, 2, 1.0)?.trunc() as i64;
            let place = Search::of(e, at(a, 1)?)?.place(e, &source, nth)?;
            let part = source.get(..place.start).unwrap_or_default();
            Ok(Value::Text(part.to_owned()))
        }
    ),
    f!(
        "TEXTBETWEEN",
        "text",
        "TEXTBETWEEN(source-string, first-search-string, second-search-string, [first-occurrence], [second-occurrence])",
        "The part of a text between two others.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 5)?;
            let source = text(e, at(a, 0)?)?;
            let nth = |i| Ok::<_, ErrorKind>(optional(e, a, i, 1.0)?.trunc() as i64);
            let first = Search::of(e, at(a, 1)?)?.place(e, &source, nth(3)?)?;
            let rest = source.get(first.end..).unwrap_or_default();
            let second = Search::of(e, at(a, 2)?)?.place(e, rest, nth(4)?)?;
            let part = rest.get(..second.start).unwrap_or_default();
            Ok(Value::Text(part.to_owned()))
        }
    ),
];
