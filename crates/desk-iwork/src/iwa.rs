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
pub mod pages;
pub mod proto;
pub mod snappy;

pub use archive::{Archive, write_archive};
pub use proto::{Message, Writer};
