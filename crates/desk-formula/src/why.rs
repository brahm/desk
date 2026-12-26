// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Why a formula gives an error.

use crate::eval::{Arg, Context, Eval};
use crate::functions::function;
use crate::parse::{CellRef, Expr, Formula, UnaryOp};
use crate::value::{ErrorKind, Value};

/// The part of a formula that gives its error.
#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    /// A cell that it reads, which has the error.
    Cell(CellRef),
    /// A function, by its name.
    Function(String),
    /// A name that is of no function.
    Unknown(String),
    /// A name that stands for nothing.
    Name(String),
    /// An operator, as it is written.
    Operator(&'static str),
    /// The error stands in the formula itself.
    Itself,
}

/// The part of a formula that first gives an error of a kind that the whole
/// gives too; none when no part gives it. The formula is as [`crate::evaluate`]
/// takes it.
pub fn explain(formula: &Formula, context: &dyn Context, error: ErrorKind) -> Option<Fault> {
    let eval = Eval::explaining(context);
    eval.arg(&formula.expr);
    let faults = eval.faults.unwrap_or_default().into_inner();
    let is = |(kind, _): &(ErrorKind, Fault)| *kind == error;
    faults.into_iter().find(is).map(|(_, fault)| fault)
}

/// The first error of what a part gives. Those of the cells of a range are of
/// the cells.
fn error_in(arg: &Arg<'_>) -> Option<ErrorKind> {
    let of = |value: &Value| match value {
        Value::Error(e) => Some(*e),
        Value::Number(n) if !n.is_finite() => Some(ErrorKind::Number),
        _ => None,
    };
    match arg {
        Arg::Scalar(value) => of(value),
        Arg::Range { values, .. } => match values[..] {
            [value] => of(value),
            _ => None,
        },
        Arg::Array { values, .. } => values.iter().find_map(of),
    }
}

/// An operator as it is written.
fn unary_sign(op: UnaryOp) -> &'static str {
    match op {
        UnaryOp::Negate => "-",
        UnaryOp::Plus => "+",
        UnaryOp::Percent => "%",
        UnaryOp::Single => "@",
    }
}

impl Eval<'_> {
    /// Keeps which part gave the error of `arg`, which `expr` gives, among the
    /// `before` parts found and those found since: an error that a function
    /// took in, as IFERROR does, is of no part.
    pub(crate) fn blame(&self, expr: &Expr, arg: &Arg<'_>, before: usize) {
        let Some(faults) = &self.faults else {
            return;
        };
        let found = faults.borrow_mut().split_off(before);
        let Some(error) = error_in(arg) else {
            return;
        };
        let inner = found.into_iter().find(|(kind, _)| *kind == error);
        let fault = inner.unwrap_or_else(|| (error, self.fault_of(expr, error)));
        faults.borrow_mut().push(fault);
    }

    /// The part at fault when no part inside `expr` gave the error.
    fn fault_of(&self, expr: &Expr, error: ErrorKind) -> Fault {
        let cell = |parts: &[&Expr]| {
            let mut areas = parts.iter().filter_map(|part| self.area(part)?.ok());
            let has = |at: &CellRef| *self.context.cell(*at) == Value::Error(error);
            areas.find_map(|area| {
                let fits = self.context.spend(area.len());
                fits.then(|| area.cells().find(has)).flatten()
            })
        };
        let (parts, own) = match expr {
            Expr::Call(name, _) if function(name).is_none() => {
                return Fault::Unknown(name.clone());
            }
            Expr::Call(name, args) => (args.iter().collect(), Fault::Function(name.clone())),
            Expr::Unary(op, a) => (vec![&**a], Fault::Operator(unary_sign(*op))),
            Expr::Binary(op, a, b) => (vec![&**a, &**b], Fault::Operator(op.symbol())),
            Expr::Header(name) | Expr::Name(name) => return Fault::Name(name.clone()),
            expr => (vec![expr], Fault::Itself),
        };
        cell(&parts).map_or(own, Fault::Cell)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::evaluate;
    use crate::eval::tests::Sheet;

    #[test]
    fn t109_the_part_that_fails_first_is_named() {
        let mut sheet = Sheet::default();
        for (name, value) in [
            ("A1", Value::Number(4.0)),
            ("A2", Value::Number(0.0)),
            ("A3", Value::Text("apple".into())),
            ("A4", Value::Error(ErrorKind::DivisionByZero)),
        ] {
            sheet.set(name, value);
        }
        let at = |name: &str| Fault::Cell(CellRef::parse(name).unwrap());
        let function = |name: &str| Fault::Function(name.into());
        let cases = [
            ("1+A1/A2*3", ErrorKind::DivisionByZero, Fault::Operator("/")),
            (
                "SUM(1,A1/0)",
                ErrorKind::DivisionByZero,
                Fault::Operator("/"),
            ),
            ("A1+A3", ErrorKind::Value, Fault::Operator("+")),
            ("-A3", ErrorKind::Value, Fault::Operator("-")),
            ("A1+A4+A2", ErrorKind::DivisionByZero, at("A4")),
            ("2*SUM(A1:A4)", ErrorKind::DivisionByZero, at("A4")),
            ("ABS(A4)", ErrorKind::DivisionByZero, at("A4")),
            ("A4", ErrorKind::DivisionByZero, at("A4")),
            (
                "AVERAGE(B1:B3)",
                ErrorKind::DivisionByZero,
                function("AVERAGE"),
            ),
            ("1+SQRT(-1)", ErrorKind::Number, function("SQRT")),
            (
                "MATCH(9,A1:A2,0)",
                ErrorKind::NotAvailable,
                function("MATCH"),
            ),
            (
                "NOTHING(1)",
                ErrorKind::Name,
                Fault::Unknown("NOTHING".into()),
            ),
            ("1/A1:A2", ErrorKind::DivisionByZero, Fault::Operator("/")),
            // The error that IFERROR took in is not that of the whole.
            ("IFERROR(1/0,A3)+1", ErrorKind::Value, Fault::Operator("+")),
        ];
        for (text, error, fault) in cases {
            let formula = sheet.bound(&Formula::parse(text).unwrap());
            let gives = evaluate(&formula, &sheet).values;
            assert!(gives.contains(&Value::Error(error)), "{text}: {gives:?}");
            assert_eq!(explain(&formula, &sheet, error), Some(fault), "{text}");
        }
        let fine = Formula::parse("IFERROR(1/0,2)").unwrap();
        assert_eq!(explain(&fine, &sheet, ErrorKind::DivisionByZero), None);
    }
}
