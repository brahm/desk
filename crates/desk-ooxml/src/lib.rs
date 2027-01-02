// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Office Open XML (ECMA-376) packages: the reader and the writer of Word
//! documents (`.docx`).
//!
//! A [`WordDocument`] holds what WordprocessingML names: paragraphs and
//! runs, tables, styles, lists, sections with their headers and footers,
//! notes, comments, tracked changes, pictures, shapes, text boxes and
//! charts.
//! [`read_docx`] reads it
//! from a package of Word, LibreOffice or Pages, in the Transitional or
//! the Strict form, and [`write_docx`] writes it as a package that they
//! open. It knows nothing about the Desk document model; the mapping
//! lives in `desk-filters`.
//!
//! Like the other format libraries, this crate is licensed under the
//! MPL-2.0 so that other programs can reuse it. For the same reason it must
//! not depend on the other Desk crates, which are GPL-3.0-or-later. The CI
//! checks this rule.
//!
//! ```
//! use desk_ooxml::{Block, Inline, Paragraph, Run, RunProps, WordDocument, write_docx};
//!
//! let mut document = WordDocument::default();
//! document.body.push(Block::Paragraph(Paragraph {
//!     content: vec![Inline::Run(Run::text(RunProps::default(), "Olá"))],
//!     ..Paragraph::default()
//! }));
//! let bytes = write_docx(&document)?;
//! assert!(bytes.starts_with(b"PK"));
//! # Ok::<(), desk_ooxml::OoxmlError>(())
//! ```

#![forbid(unsafe_code)]
// What is written comes from documents of anywhere, so the library
// neither indexes without a check nor unwraps (D-028). Tests may, where a
// panic is the failure they report.
#![deny(clippy::indexing_slicing, clippy::unwrap_used)]
#![cfg_attr(test, allow(clippy::indexing_slicing, clippy::unwrap_used))]

pub mod chart;
mod crypt;
mod dml;
mod error;
mod read;
mod tree;
mod wml;
mod write;
mod xml;

pub use crypt::encrypt_docx;
pub use error::OoxmlError;
pub use read::{MAX_PART, arguments, read_docx};
pub use wml::*;
pub use write::{MEDIA_TYPE, W, write_docx};
