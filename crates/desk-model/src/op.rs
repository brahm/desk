// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The operations that change a document.

use std::ops::Range;

use crate::comment::Comment;
use crate::document::{Metadata, PageSetup, TextSettings};
use crate::format::ParaAttrs;
use crate::header::MarginPlace;
use crate::id::NodeId;
use crate::note::Note;
use crate::object::Object;
use crate::style::{Style, StyleId};
use crate::text::{Paragraph, Run};

/// One small change to a document.
///
/// Every operation has an inverse, which [`Document::apply`] returns, and
/// applying the inverse brings the document back to what it was. Larger
/// edits, such as splitting a paragraph, are sequences of operations in a
/// [`Transaction`].
///
/// Operations on table cells join this list in later phases, so that
/// undo and tracked changes cover them in the same way.
///
/// [`Document::apply`]: crate::Document::apply
/// [`Transaction`]: crate::Transaction
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Op {
    /// Replaces a range of the text of a paragraph with runs. It inserts
    /// text when the range is empty, deletes text when there are no runs,
    /// and changes the formatting when the runs have the same text.
    ReplaceText {
        /// The paragraph.
        paragraph: NodeId,
        /// The range, in bytes of the paragraph text.
        range: Range<usize>,
        /// The runs that take the place of the range.
        runs: Vec<Run>,
    },
    /// Inserts a paragraph in the body.
    InsertParagraph {
        /// The index that the paragraph takes.
        index: usize,
        /// The paragraph.
        paragraph: Paragraph,
    },
    /// Removes a paragraph from the body.
    RemoveParagraph {
        /// The paragraph.
        paragraph: NodeId,
    },
    /// Sets the style of a paragraph and the attributes set on it.
    SetParagraphFormat {
        /// The paragraph.
        paragraph: NodeId,
        /// The paragraph style.
        style: StyleId,
        /// The attributes set on the paragraph itself.
        attrs: ParaAttrs,
    },
    /// Adds a style, or replaces the style with the same identifier.
    PutStyle {
        /// The style.
        style: Style,
    },
    /// Sets the object styles and their defaults (MOD-04, MOD-07).
    SetObjectStyles {
        /// The styles.
        styles: crate::ObjectStyles,
    },
    /// Sets the table styles (PXV-14).
    SetTableStyles {
        /// The styles.
        styles: crate::TableStyles,
    },
    /// Removes a style that nothing uses.
    RemoveStyle {
        /// The style.
        style: StyleId,
    },
    /// Sets the size and margins of the pages.
    SetPageSetup {
        /// The page setup.
        page: PageSetup,
    },
    /// Sets the text of a header or a footer (EST-12, EST-19).
    SetHeaderFooter {
        /// The section, by the paragraph that starts it; none for the
        /// first section.
        section: Option<NodeId>,
        /// The header or footer.
        place: MarginPlace,
        /// Its paragraphs; none to empty it.
        paragraphs: Vec<Paragraph>,
    },
    /// Sets the page templates and the template of each page (W095).
    SetPageTemplates {
        /// All of them.
        templates: crate::PageTemplates,
    },
    /// Sets the pages captured to insert again (EST-20).
    SetCapturedPages {
        /// All of them, in order.
        captures: imbl::Vector<crate::CapturedPages>,
    },
    /// Sets or removes the background of the pages of a section (W098).
    SetSectionBackground {
        /// The section, by the paragraph that starts it; none for the
        /// first section.
        section: Option<NodeId>,
        /// What fills its pages; none for no fill.
        fill: Option<crate::object::Fill>,
    },
    /// Adds, replaces or removes a note (EST-13).
    SetNote {
        /// The note.
        id: NodeId,
        /// The note; none to remove it.
        note: Option<Note>,
    },
    /// Adds, replaces or removes a comment (W149).
    SetComment {
        /// The comment.
        id: NodeId,
        /// The comment; none to remove it.
        comment: Option<Comment>,
    },
    /// Adds, replaces or removes a tracked change, leaving the text it
    /// covers as it is (W148).
    SetChange {
        /// The change.
        id: NodeId,
        /// The change; none to remove it.
        change: Option<crate::Change>,
    },
    /// Puts an object among the objects of the document (OBJ-01).
    InsertObject {
        /// Its place from the back.
        index: usize,
        /// The object.
        object: Object,
    },
    /// Removes an object.
    RemoveObject {
        /// The object.
        object: NodeId,
    },
    /// Replaces an object with another with the same identifier, as when
    /// it is moved, resized or formatted.
    ReplaceObject {
        /// The object.
        object: Object,
    },
    /// Sets the information about the document.
    SetMetadata {
        /// The metadata.
        metadata: Metadata,
    },
    /// Sets the settings of the text of the whole document.
    SetTextSettings {
        /// The settings.
        settings: TextSettings,
    },
    /// Puts a sheet in the list of a spreadsheet, at an index (NTAB-02).
    InsertSheet {
        /// Where, from 0.
        index: usize,
        /// The sheet.
        sheet: crate::Sheet,
    },
    /// Takes a sheet that holds no objects out of the list of a
    /// spreadsheet, unless it is the only one (NTAB-02).
    RemoveSheet {
        /// The sheet.
        sheet: NodeId,
    },
    /// Replaces a sheet with another with the same identifier, as when it
    /// is renamed (NTAB-04).
    ReplaceSheet {
        /// The sheet.
        sheet: crate::Sheet,
    },
    /// Moves a sheet in the list of a spreadsheet, with what it holds
    /// (NTAB-03).
    MoveSheet {
        /// The sheet.
        sheet: NodeId,
        /// Where it lands, from 0.
        to: usize,
    },
    /// Puts a slide in the list of a presentation, at an index.
    InsertSlide {
        /// Where, from 0.
        index: usize,
        /// The slide.
        slide: crate::Slide,
    },
    /// Takes a slide out of the list of a presentation.
    RemoveSlide {
        /// The slide.
        slide: NodeId,
    },
    /// Replaces a slide with another with the same identifier, as when
    /// its notes change or it is skipped (KSLD-06, KSLD-15).
    ReplaceSlide {
        /// The slide.
        slide: crate::Slide,
    },
}
