// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the files of Microsoft Office have in common (SF-68, B-171).
//!
//! Word, PowerPoint and Excel draw their shapes and pictures with
//! DrawingML. This module turns those into ODF, as the readers do, and
//! the objects of the model into those. What each format has of its own,
//! as the text and the place of a drawing, is in the module of the
//! format: [`crate::docx`] and [`crate::docx_read`] for Word.

pub(crate) mod charts;
pub(crate) mod fills;
pub(crate) mod formats;
pub(crate) mod pictures;
pub(crate) mod shapes;
pub(crate) mod units;
