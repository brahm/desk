// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Pagination and composition of pages, slides and sheets.
//!
//! Columns, text wrap around objects, page breaks and the placement of
//! everything on a page, a slide or a sheet, including the print view of
//! Desk Tables.
//!
//! For now it lays out the body of a word processing document on pages:
//! margins, the space between paragraphs, page breaks, the rules that
//! keep lines and paragraphs together, and the floating objects that the
//! text goes around.
//!
//! ```no_run
//! use desk_layout::paginate;
//! use desk_model::Document;
//! use desk_text::TextSystem;
//!
//! let document = Document::new_word_processing();
//! let layout = paginate(&document, &mut TextSystem::new());
//! println!("{} pages", layout.pages.len());
//! ```

mod chart_series;
mod equations;
mod joins;
mod notes;
mod objects;
mod outline;
mod pages;
mod screen;
mod table_reuse;
mod tables;

/// The tracked changes whose text does not show as the document shows:
/// the deletions, in the views of markup without them (W148, REV-04).
pub(crate) fn hidden_changes(
    document: &desk_model::Document,
) -> Option<std::sync::Arc<std::collections::HashSet<desk_model::NodeId>>> {
    if document.markup().shows_deletions() {
        return None;
    }
    let hidden: std::collections::HashSet<desk_model::NodeId> = document
        .changes()
        .iter()
        .filter(|c| c.kind == desk_model::ChangeKind::Deletion)
        .map(|c| c.id)
        .collect();
    (!hidden.is_empty()).then(|| std::sync::Arc::new(hidden))
}

pub use equations::{
    EQUATION_FONT, EQUATION_SIZE, EquationLayout, equation_size, lay_out_equation,
};
pub use objects::{
    CAPTION_GAP, CaptionRoom, PlacedObject, caption_at, caption_lines, flow_text_boxes, object_at,
    place_object_text, text_box_lines, text_columns,
};
pub use outline::{outline_document, paginate_outline, paginate_view};
pub use screen::{SCREEN_MARGIN, paginate_screen, screen_document};
pub use tables::{
    CellLayout, CellMark, ChartLabel, ChartLayout, EditedCell, PlacedMark, TableLayout,
    WARNING_SIDE, column_need, lay_out_chart, lay_out_table, row_needs, table_size,
    with_edited_cell,
};

pub use pages::{
    DocumentLayout, NOTE_RULE_LENGTH, NOTE_RULE_WIDTH, Page, PlacedBlock, PlacedLine, Turn,
    field_span, hides_margins, margin_lines, margin_lines_split, margin_of_page, paginate,
    paginate_texts, paginate_texts_spaced,
};

/// Runs a layout of some of a document with the text system laid out for
/// vertical lines when the document has vertical text, and as it was
/// after (W071): the headers, text boxes, captions and tables of such a
/// document, laid out again as they are edited, take the vertical forms
/// of the font as its pages do.
pub(crate) fn with_vertical<T>(
    document: &desk_model::Document,
    system: &mut desk_text::TextSystem,
    layout: impl FnOnce(&mut desk_text::TextSystem) -> T,
) -> T {
    let was = system.set_vertical(document.page_setup().turns_text());
    let out = layout(system);
    system.set_vertical(was);
    out
}
