// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The logical functions that Numbers 16.0 has beside those of the first
//! documents (B-042).

use super::*;

/// The functions.
pub(super) static LOGIC: &[FunctionInfo] = &[
    f!(
        "IFS",
        "logical",
        "IFS(ifs-expression, ifs-true, ...)",
        "The value beside the first condition that is true.",
        |e: &Eval<'_>, a: &[Expr]| {
            if a.is_empty() || !a.len().is_multiple_of(2) {
                return Err(ErrorKind::Value);
            }
            for pair in a.chunks(2) {
                if boolean(e, at(pair, 0)?)? {
                    return Ok(chosen(e, at(pair, 1)?));
                }
            }
            Err(ErrorKind::NotAvailable)
        }
    ),
    f!(
        "SWITCH",
        "logical",
        "SWITCH(expression, switch-value, if-match, ..., [default])",
        "The value beside the first one that an expression is equal to, or the last when none is.",
        |e: &Eval<'_>, a: &[Expr]| {
            let value = match e.scalar(at(a, 0)?) {
                Value::Error(err) => return Err(err),
                v => v,
            };
            let cases = a.get(1..).filter(|c| c.len() > 1).ok_or(ErrorKind::Value)?;
            let cost = match &value {
                Value::Text(t) => t.len() as u64,
                _ => 0,
            };
            for case in cases.chunks(2) {
                match case {
                    [key, result] => {
                        if !e.context.spend(cost) {
                            return Err(ErrorKind::Value);
                        }
                        let met = match matching::expression(e, key) {
                            Some(expression) => expression?.is_in(e, &e.text_of(&value)?)?,
                            None => compare(&value, &e.scalar(key)) == Ordering::Equal,
                        };
                        if met {
                            return Ok(chosen(e, result));
                        }
                    }
                    [default] => return Ok(chosen(e, default)),
                    _ => {}
                }
            }
            Err(ErrorKind::NotAvailable)
        }
    ),
    f!(
        "XOR",
        "logical",
        "XOR(expression, ...)",
        "Whether an odd number of the conditions is true.",
        |e: &Eval<'_>, a: &[Expr]| {
            let mut out = false;
            all_values(e, a, |v| {
                if !matches!(v, Value::Empty | Value::Text(_)) {
                    out ^= v.to_bool()?;
                }
                Ok(())
            })?;
            Ok(Value::Bool(out))
        }
    ),
    f!(
        "ISDATE",
        "logical",
        "ISDATE(cell)",
        "Whether a value is a date.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Bool(matches!(e.scalar(at(a, 0)?), Value::Date(_))))
        }
    ),
    f!(
        "ISNUMBERORDATE",
        "logical",
        "ISNUMBERORDATE(cell)",
        "Whether a value is a number or a date.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            let v = e.scalar(at(a, 0)?);
            Ok(Value::Bool(matches!(v, Value::Number(_) | Value::Date(_))))
        }
    ),
];
