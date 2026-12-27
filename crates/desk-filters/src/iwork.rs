// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the documents of the three iWork apps hold alike, from `desk-iwork`
//! to the model: the text and its styles, the objects and the tables. The
//! filter of each app adds what is its own.

use desk_model::Rgba;

use crate::log::{Content, Warning};

mod charts;
pub(crate) mod objects;
mod tables;
pub(crate) mod text;

/// The warning that a skipped element of `desk-iwork` stands for.
pub(crate) fn warning(element: &str) -> Warning {
    let content = match element {
        "headers" => Content::Headers,
        "footers" => Content::Footers,
        "drawables" => Content::FloatingObjects,
        "footnote" => Content::Footnotes,
        // An archive of a document of the current Pages that could not be
        // read (W169).
        "archive" => Content::UnreadObjects,
        "attachment" | "attachment-ref" => Content::InlineObjects,
        "annotation" | "annotation-field" => Content::Comments,
        "page-number" | "page-count" | "date-time" | "filename" | "merge-field" => Content::Fields,
        "change-ref" | "changed-ref" | "changes-ref" => Content::TrackedChanges,
        other => Content::Other(other.to_owned()),
    };
    Warning::Content(content)
}

pub(crate) fn rgba(color: desk_iwork::sf::Color) -> Rgba {
    let byte = |v: f64| (v * 255.0).round() as u8;
    Rgba {
        r: byte(color.r),
        g: byte(color.g),
        b: byte(color.b),
        a: byte(color.a),
    }
}
