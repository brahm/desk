// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The trigonometric functions that Numbers 16.0 has beside those of the
//! first documents (B-042).

use super::*;

/// A number, when what it was made of is in its bounds.
fn inside(is_in: bool, n: f64) -> Result<f64> {
    if is_in { Ok(n) } else { Err(ErrorKind::Number) }
}

/// A number over another.
fn over(n: f64, by: f64) -> Result<f64> {
    if by == 0.0 {
        Err(ErrorKind::DivisionByZero)
    } else {
        Ok(n / by)
    }
}

macro_rules! of_number {
    ($name:literal, $syntax:literal, $summary:literal, $of:expr) => {
        f!(
            $name,
            "trigonometric",
            $syntax,
            $summary,
            |e: &Eval<'_>, a: &[Expr]| {
                count(a, 1, 1)?;
                let of: fn(f64) -> Result<f64> = $of;
                Ok(Value::Number(of(num(e, at(a, 0)?)?)?))
            }
        )
    };
}

/// The functions.
pub(super) static TRIGONOMETRY: &[FunctionInfo] = &[
    f!(
        "ATAN2",
        "trigonometric",
        "ATAN2(x-point, y-point)",
        "The angle, in radians, of a point from the horizontal axis.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let (x, y) = (num(e, at(a, 0)?)?, num(e, at(a, 1)?)?);
            if (x, y) == (0.0, 0.0) {
                return Err(ErrorKind::DivisionByZero);
            }
            Ok(Value::Number(y.atan2(x)))
        }
    ),
    of_number!(
        "ACOS",
        "ACOS(num)",
        "The angle, in radians, whose cosine is a number.",
        |n| inside(n.abs() <= 1.0, n.acos())
    ),
    of_number!(
        "ACOSH",
        "ACOSH(num)",
        "The number whose hyperbolic cosine is a number.",
        |n| inside(n >= 1.0, n.acosh())
    ),
    of_number!(
        "ACOT",
        "ACOT(num)",
        "The angle, in radians, whose cotangent is a number.",
        |n| Ok(std::f64::consts::FRAC_PI_2 - n.atan())
    ),
    of_number!(
        "ACOTH",
        "ACOTH(num)",
        "The number whose hyperbolic cotangent is a number.",
        |n| inside(n.abs() > 1.0, (1.0 / n).atanh())
    ),
    of_number!(
        "ASIN",
        "ASIN(num)",
        "The angle, in radians, whose sine is a number.",
        |n| inside(n.abs() <= 1.0, n.asin())
    ),
    of_number!(
        "ASINH",
        "ASINH(num)",
        "The number whose hyperbolic sine is a number.",
        |n| Ok(n.asinh())
    ),
    of_number!(
        "ATANH",
        "ATANH(num)",
        "The number whose hyperbolic tangent is a number.",
        |n| inside(n.abs() < 1.0, n.atanh())
    ),
    of_number!(
        "COSH",
        "COSH(num)",
        "The hyperbolic cosine of a number.",
        |n| Ok(n.cosh())
    ),
    of_number!(
        "COT",
        "COT(radian-angle)",
        "The cotangent of an angle, in radians.",
        |n| over(1.0, n.tan())
    ),
    of_number!(
        "COTH",
        "COTH(num)",
        "The hyperbolic cotangent of a number.",
        |n| over(1.0, n.tanh())
    ),
    of_number!(
        "CSC",
        "CSC(radian-angle)",
        "The cosecant of an angle, in radians.",
        |n| over(1.0, n.sin())
    ),
    of_number!(
        "CSCH",
        "CSCH(num)",
        "The hyperbolic cosecant of a number.",
        |n| over(1.0, n.sinh())
    ),
    of_number!(
        "SEC",
        "SEC(radian-angle)",
        "The secant of an angle, in radians.",
        |n| over(1.0, n.cos())
    ),
    of_number!(
        "SECH",
        "SECH(num)",
        "The hyperbolic secant of a number.",
        |n| Ok(1.0 / n.cosh())
    ),
    of_number!(
        "SINH",
        "SINH(num)",
        "The hyperbolic sine of a number.",
        |n| Ok(n.sinh())
    ),
    of_number!(
        "TANH",
        "TANH(num)",
        "The hyperbolic tangent of a number.",
        |n| Ok(n.tanh())
    ),
];
