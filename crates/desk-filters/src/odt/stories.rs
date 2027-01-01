// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The texts of a document as paragraphs of ODF: the body, its notes, the
//! headers and footers, and the text of the objects and of the cells.

use std::collections::HashMap;
use std::sync::Arc;

use desk_model::{Document, ParaAttrs, ParaFormatting, Paragraph, Run, StyleId};
use desk_odf as odf;

use super::automatic::Automatic;
use super::formats::{TextFills, text_properties};
use super::lists::{ListOverrides, StoryLists, list_style_name};
use super::notes::NoteRefs;
use super::text::{CommentMarks, export_spans, odf_hyphenate, odf_paragraph_properties};
use super::tracked::{Track, paragraph_change};

/// What the names of the automatic styles of paragraphs and of letters
/// start with.
pub(super) type Prefixes = [&'static str; 2];

/// Those of the body and its notes.
pub(super) const BODY: Prefixes = ["P", "T"];
/// Those of the text of the objects.
pub(super) const OBJECTS: Prefixes = ["OP", "OT"];
/// Those of the headers and footers.
pub(super) const MARGINS: Prefixes = ["MP", "MT"];
/// Those of the text of the objects of master pages, whose styles are in
/// styles.xml: names of their own, as the tracked changes of both name them
/// from content.xml (W148).
pub(super) const MASTER_OBJECTS: Prefixes = ["MOP", "MOT"];

/// What writes the texts of a document, with the styles and the pictures
/// that they add to the file.
pub(super) struct Stories<'a> {
    pub(super) document: &'a Document,
    /// The names of the styles of the document.
    pub(super) names: &'a HashMap<StyleId, String>,
    /// The annotations of the comments on their text (W149).
    pub(super) comments: &'a CommentMarks,
    pub(super) automatic: Automatic,
    pub(super) prefixes: Prefixes,
    pub(super) pictures: Vec<(String, Arc<[u8]>)>,
    /// The gradients and pictures that fill letters.
    pub(super) fills: TextFills,
    /// The list styles of the items with levels of their own.
    pub(super) lists: ListOverrides,
}

/// What a paragraph of the body has and no other text has.
pub(super) struct InBody<'n, 'd> {
    pub(super) notes: &'n mut NoteRefs<'d>,
    /// The number of the first page, on the first paragraph.
    pub(super) first_number: Option<u32>,
}

impl<'a> Stories<'a> {
    /// The paragraphs of a text, with its lists.
    pub(super) fn story(
        &mut self,
        paragraphs: &[Paragraph],
        track: &mut Track,
    ) -> Vec<odf::Paragraph> {
        let mut lists = StoryLists::new(self.document, paragraphs);
        paragraphs
            .iter()
            .map(|p| odf::Paragraph {
                list: self.member(&mut lists, p),
                ..self.paragraph(p, track, None)
            })
            .collect()
    }

    /// The list of the next paragraph of a text.
    pub(super) fn member(
        &mut self,
        lists: &mut StoryLists<'_>,
        paragraph: &Paragraph,
    ) -> Option<odf::ListMember> {
        lists.member(paragraph, self.names, &mut self.lists, &mut self.pictures)
    }

    /// A paragraph, with automatic styles for what is set on it and its
    /// text.
    pub(super) fn paragraph(
        &mut self,
        paragraph: &Paragraph,
        track: &mut Track,
        body: Option<InBody<'_, '_>>,
    ) -> odf::Paragraph {
        let mut own = set_on(paragraph.attrs());
        let (notes, first_number) = match body {
            Some(body) => {
                // Only the body breaks columns and starts sections.
                own.start.clone_from(&paragraph.attrs().start);
                own.column_break_before = paragraph.attrs().column_break_before;
                (Some(body.notes), body.first_number)
            }
            None => (None, None),
        };
        // That of a cell has no style in the file: the cell has its look
        // (B-317).
        let named = self.names.get(&paragraph.style()).cloned();
        let style = if own.is_empty() && first_number.is_none() {
            named
        } else {
            Some(self.paragraph_style(paragraph.style(), named, &own, first_number))
        };
        let comments = self.comments;
        let mut spans = export_spans(paragraph, notes, comments, Some(track), |run| {
            self.run_style(paragraph.style(), run)
        });
        let came = track.came_deleted(self.document);
        paragraph_change(paragraph, came, &mut spans, |before| self.before(before));
        odf::Paragraph {
            style,
            spans,
            ..odf::Paragraph::default()
        }
    }

    /// The name of the style of the formatting that a paragraph had before
    /// a tracked change.
    fn before(&mut self, before: &ParaFormatting) -> String {
        let default = self.document.styles().default_paragraph();
        let named = self.names.get(&before.style);
        let named = named.unwrap_or_else(|| &self.names[&default]).clone();
        let own = set_on(&before.attrs);
        if own.is_empty() {
            return named;
        }
        self.paragraph_style(before.style, Some(named), &own, None)
    }

    /// The name of the automatic style of a paragraph of `style`, whose
    /// name is `named`, with `own` set on it.
    fn paragraph_style(
        &mut self,
        style: StyleId,
        named: Option<String>,
        own: &ParaAttrs,
        first_number: Option<u32>,
    ) -> String {
        let resolved = self.document.styles().resolve_paragraph(style, own);
        let mut properties = odf::Properties {
            paragraph: odf_paragraph_properties(own, &resolved, false),
            ..Default::default()
        };
        if first_number.is_some() {
            properties.paragraph.page_number = Some(first_number);
        }
        // The styles of the document do not say how a cell aligns.
        if style == desk_model::CELL_STYLE && own.alignment.is_none() {
            properties.paragraph.align = None;
        }
        let hyphenation = self.document.text_settings().hyphenation;
        (properties.text.hyphenate, properties.text.desk_hyphenate) =
            odf_hyphenate(own.hyphenate, hyphenation);
        let list = list_style_name(own, self.names);
        let [prefix, _] = self.prefixes;
        let family = odf::Family::Paragraph;
        self.automatic.name(prefix, family, named, list, properties)
    }

    /// The name of the text style of a run in a paragraph of `style`: an
    /// automatic one for what is set on it, and none for a run without a
    /// look of its own.
    fn run_style(&mut self, style: StyleId, run: &Run) -> Option<String> {
        let named = run.style.and_then(|id| self.names.get(&id).cloned());
        let attrs = run.attrs.without_field();
        if attrs.is_empty() {
            return named;
        }
        let styles = self.document.styles();
        let resolved = styles.resolve_character(style, run.style, &run.attrs);
        let properties = odf::Properties {
            text: text_properties(&attrs, &resolved, &mut self.fills),
            ..Default::default()
        };
        let [_, prefix] = self.prefixes;
        let family = odf::Family::Text;
        Some(self.automatic.name(prefix, family, named, None, properties))
    }
}

/// What is set on a paragraph that its style says: the level and the start
/// of an item are in the list elements.
fn set_on(attrs: &ParaAttrs) -> ParaAttrs {
    ParaAttrs {
        list_level: None,
        list_start: None,
        list_override: None,
        ..attrs.without_structure()
    }
}
