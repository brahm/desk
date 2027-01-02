// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Formula engine of the Desk tables.
//!
//! This crate parses formulas, tracks the dependencies between cells and
//! evaluates functions. It reads cell values through a trait that
//! `desk-table` implements, so it does not need the table model.
//!
//! A formula is written as in iWork: `=SUM(B2:B5)*2`, with cells named by
//! column letters and row numbers from 1, ranges with a colon, `$` before
//! a column or a row that does not move when the formula is copied, and
//! the text of a header cell in place of a range, as `=SUM(2006)` adds the
//! column under the header 2006 (TAB-32). Arguments are separated by
//! commas or semicolons.
//!
//! Like the other format libraries, this crate is licensed under the
//! MPL-2.0 so that other programs can reuse it. For the same reason it must
//! not depend on the other Desk crates, which are GPL-3.0-or-later. The CI
//! checks this rule.

#![forbid(unsafe_code)]
// A formula comes from a file Desk did not write: no index or unwrap may
// panic on it (D-028).
#![deny(clippy::indexing_slicing, clippy::unwrap_used)]
#![cfg_attr(test, allow(clippy::indexing_slicing, clippy::unwrap_used))]

mod blanks;
mod eval;
mod functions;
mod help;
mod odf;
mod parse;
mod pieces;
mod value;
mod why;
mod writing;

pub use blanks::{
    Blank, after_comma, before_close, blanks, call, filled, function_at, functions_of, masked,
    typed_name,
};
pub use eval::{Computed, Context, MAX_TEXT, Memo, TABLE_COLUMNS, evaluate, table_start, text_key};
pub use functions::{FUNCTIONS, FunctionInfo, function};
pub use help::Choice;
pub use parse::{
    Axis, BinaryOp, CellRef, Expr, Formula, MAX_NESTING, ParseError, Reorder, TableName, UnaryOp,
};
pub use pieces::{Piece, PieceKind, pieces};
pub use value::{ErrorKind, Value, date_from_days, days_from_date};
pub use why::{Fault, explain};
pub use writing::Writing;
