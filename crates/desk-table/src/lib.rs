// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Table model shared by the three apps.
//!
//! Cells, cell formats, conditional formatting, the header, footer and
//! body areas, sorting, filling, merging and splitting cells. A table is
//! the same object in a document, on a sheet or on a slide. Formulas are
//! evaluated by `desk-formula`.
//!
//! The text of a cell is a type of the app: plain text in Desk Tables and
//! formatted paragraphs in Desk Writer and Desk Slides, through the
//! [`CellText`] trait, so that this crate does not depend on the document
//! model, which holds tables.

mod book;
mod cell;
mod clock;
mod conditional;
mod control;
mod copy;
mod currency;
mod drag;
mod eval;
mod fill;
mod format;
mod lines;
mod look;
mod merges;
mod nav;
mod ops;
mod paste;
mod pattern;
mod picture;
mod quick;
mod results;
mod shadow;
mod stored;
mod table;
mod units;
mod words;

pub use book::{Book, BookTable, Names};
pub use cell::{Cell, CellStyle, CellText, Content, HAlign, Num, Rgba, Tracked, VAlign};
pub use clock::now;
pub use conditional::{
    Condition, DateUnit, FromToday, MOST_UNITS, Operand, Rule, RuleKind, RuleStyle,
    map_rule_references, moved_rules,
};
pub use control::{Choice, Choices, Dial, MOST_CHOICES, MOST_STARS};
pub use currency::{CURRENCIES, Currency, currency};
pub use eval::{Reason, Values, WorkScope, share_work, spend_on_charts};
pub use fill::{Fill as CellFill, Gradient, GradientStop, ImageFill};
pub use format::{
    Continent, CustomFormat, DateStyle, DurationStyle, DurationUnit, Format, FractionPrecision,
    Locale, Negative, Place, REGIONS, Shown, TimeStyle, parse_date, parse_duration, parse_input,
    parse_number,
};
pub use lines::{Border, BorderSet, DEFAULT_BORDER, Line, LineEnd, LineStyle, Lines};
pub use look::{PartText, PartTexts, most};
pub use nav::{Landing, Step};
pub use ops::{FillDirection, Split, TableKind};
pub use paste::{CopiedCells, Paste};
pub use pattern::{Fill, Pattern, PatternKind, Piece, Scale, Section, Space, Test};
pub use picture::{Picture, PictureFormat, file_name, is_heif, is_svg};
pub use quick::{CALCULATIONS, QUICK_FUNCTIONS, QuickPlaces, calculation, cells_text};
pub use shadow::Shadow;
pub use table::{
    Area, LastCellTab, LineChange, MAX_CELLS, MAX_HEADERS, MAX_INSET, Region, Table, TableError,
    TableOptions, TableStyle,
};
pub use units::Length;
pub use words::{WORDS, Words, of_tag, words_of};

pub use desk_formula::{
    Axis, Blank, CellRef, ErrorKind, Expr, FUNCTIONS, Fault, Formula, FunctionInfo,
    Piece as FormulaPiece, PieceKind, TableName, Value, Writing, after_comma, before_close, blanks,
    call, filled, function, function_at, functions_of, masked, pieces, typed_name,
};
