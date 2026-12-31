// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Display list, effects and the Cairo back end.
//!
//! Everything the apps draw goes through one display list, which the Cairo
//! back end paints on screen, for printing and into PDF files. Shadows,
//! reflections and the other object effects are part of the display list.
//!
//! For now the display list holds glyphs, rectangles, pictures, paths and
//! groups, enough for the text and the objects of a word processing
//! document, and the back end writes it as PDF with the fonts embedded.
//!
//! ```no_run
//! use desk_layout::paginate;
//! use desk_model::Document;
//! use desk_render::{DisplayList, Painter};
//! use desk_text::TextSystem;
//!
//! let document = Document::new_word_processing();
//! let layout = paginate(&document, &mut TextSystem::new());
//! let pages = DisplayList::pages(&layout);
//! Painter::new()?.write_pdf(&pages, document.metadata(), "out.pdf")?;
//! # Ok::<(), desk_render::RenderError>(())
//! ```

mod backend;
mod brush;
mod contour;
mod display;
mod fills;
mod frames;
mod line_items;
mod links;
mod object_items;
mod print;
mod shadow_shape;
mod table_items;
mod tags;
mod upright;

/// The Cairo bindings, for painting on a context of one's own.
pub use cairo;

pub use backend::{
    Painter, RenderError, adjusted_surface, encrypt_pdf, heic_size, histogram, pdf_size,
    picture_surface, reduced_picture, svg_size,
};
pub use brush::outline as brush_outline;
pub use contour::{object_contour, object_contours, trace_contour};
pub use display::{
    DisplayList, GlyphOutline, Item, LinkTarget, PageLink, Paint, PathOp, PathStroke, PlacedGlyph,
};
pub use links::{Links, cell_links};
pub use object_items::{SOUND_BUTTON, drawing_items, shape_path};
pub use print::{
    MarkKind, OutlineEntry, PrintOptions, Printed, PrintedBar, PrintedComment, PrintedDestination,
    PrintedLink, PrintedMark, PrintedPlace, paged_sheets, sheets,
};
pub use tags::{Element, Tagging};
