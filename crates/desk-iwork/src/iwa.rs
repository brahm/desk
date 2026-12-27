// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The files of the current iWork apps (Pages 5 and later, up to the
//! Pages 15 that Desk is compatible with): archives of objects written as
//! Protocol Buffers and compressed with Snappy, in place of the XML of
//! iWork '09 (W169).
//!
//! Written under D-011, from public third-party documentation: the
//! encoding of Protocol Buffers and the format of Snappy, as their
//! projects document them, and the field numbers that the import filter
//! of LibreOffice (libetonyek, MPL 2.0) reads; and from documents made by
//! the project. Nothing is taken from the apps themselves.
//!
//! [`archive`] reads the objects; [`pages`] makes of them the same
//! [`PagesDocument`](crate::PagesDocument) as the reader of iWork '09, so
//! the import of Desk reads both.

pub mod archive;
mod formulas;
mod looks;
mod objects;
pub mod pages;
pub mod proto;
pub mod snappy;
mod tables;
mod text;

pub use archive::{Archive, write_archive};
pub use looks::style;
pub use objects::object;
pub use proto::{Message, Writer};
pub use tables::table;
pub use text::style_ident;

/// The types of the objects that the reader knows.
pub mod kind {
    /// The document of Pages.
    pub const DOCUMENT: u32 = 10000;
    /// A text: the body, a note, a cell.
    pub const TEXT: u32 = 2001;
    /// An object that stands for a text.
    pub const TEXT_REF: u32 = 6218;
    /// The start of the text of a note, where its mark is.
    pub const NOTE_START: u32 = 2004;
    /// A note.
    pub const NOTE: u32 = 2008;
    /// A character style.
    pub const CHARACTER_STYLE: u32 = 2021;
    /// A paragraph style.
    pub const PARAGRAPH_STYLE: u32 = 2022;
    /// A list style.
    pub const LIST_STYLE: u32 = 2023;
    /// The columns of a part of the body.
    pub const SECTION_STYLE: u32 = 2024;
    /// A link.
    pub const LINK: u32 = 2032;
    /// The reading of a run, its phonetic guide.
    pub const RUBY: u32 = 2042;
    /// The number of the page, or the number of pages.
    pub const PAGE_FIELD: u32 = 2043;
    /// The objects placed on the pages.
    pub const PAGE_GROUP: u32 = 10010;
    /// A page master: the headers and footers of a section.
    pub const PAGE_MASTER: u32 = 10011;
    /// The headers and footers of a page master.
    pub const HEADERS_AND_FOOTERS: u32 = 10143;
}
