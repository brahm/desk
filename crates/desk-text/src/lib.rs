// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Text shaping and paragraph layout.
//!
//! Shaping, line breaking, bidirectional text, hyphenation and the layout
//! of a single paragraph. Pages, table cells and slides all lay out their
//! text through this crate.
//!
//! It builds on [Parley](https://github.com/linebender/parley), which
//! shapes the text with HarfRust, picks fonts through fontconfig, places
//! the glyphs and aligns the lines. Desk decides where each line ends,
//! which keeps hyphens and the space around wrapped objects under its
//! control. The proof of concept of pull request 5 has the comparison
//! behind this choice; `docs/project-log.md` summarizes it.
//!
//! A family that the system does not have is laid out with a free font
//! that stands for it, as the [`fonts`] module chooses (DOC-05).
//!
//! The crate knows nothing about pages: a [`LineSpace`] says where each
//! line may go, and the caller places paragraphs one after another.
//!
//! ```no_run
//! use desk_model::Document;
//! use desk_text::{Column, ParagraphText, TextSystem};
//!
//! let document = Document::new_word_processing();
//! let paragraph = document.body().get(0).unwrap();
//! let text = ParagraphText::new(document.styles(), paragraph);
//! let mut system = TextSystem::new();
//! let layout = system.layout(&text, &Column::new(451.0), 0.0);
//! println!("{} lines", layout.lines.len());
//! ```

mod annotations;
mod breaking;
mod describing;
mod drop_cap;
mod font;
mod font_measures;
pub mod fonts;
mod input;
mod justify;
mod kept;
mod layout;
mod line_tabs;
mod list_label;
mod measured;
mod metrics;
mod space;
mod tabs;
mod vertical;

pub use font::Font;
pub use fonts::{FontChoice, FontMatch, PagesFont};
pub use input::{FieldValues, ObjectRoom, ParagraphText, SMALL_CAPS_SCALE, Screen};
pub use layout::{
    Decoration, DropCapBox, Glyph, GlyphRun, LabelImage, Line, MIN_SEGMENT_WIDTH, ParagraphLayout,
    SCRIPT_SCALE, SOFT_HYPHEN, TextSystem,
};
pub use space::{Column, LineSpace};
pub use vertical::upright_in_vertical;
