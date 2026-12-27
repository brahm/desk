// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The footnotes and endnotes, and how they show (EST-13).

use std::collections::HashMap;

use desk_model::{
    CharAttrs, Document, FIELD_CHARACTER, Field, NodeId, Note, NoteFormat, NoteKind, NoteNumbering,
    NoteSettings, Op, Paragraph, Run, StyleId,
};
use desk_odf as odf;

use super::changes::Events;
use super::formats::{length, odf_length};
use super::lists::ListRestarts;
use super::text::Reader;
use crate::FilterError;

/// How the notes of a document show, from the settings Desk keeps, or as
/// the notes of other programs' files are: endnotes at the end of the
/// document when they are endnotes.
pub(super) fn note_settings(
    text: &odf::TextSettings,
    body: &[odf::Paragraph],
    configuration: &[odf::NotesConfiguration],
) -> NoteSettings {
    let defaults = NoteSettings::default();
    // What other apps say, when Desk's own settings do not.
    let footnotes = configuration.iter().find(|c| c.class == "footnote");
    let format = text.note_format.clone().or_else(|| {
        match footnotes.and_then(|c| c.num_format.as_deref()) {
            Some("i" | "I") => Some("roman".to_owned()),
            _ => None,
        }
    });
    let numbering = text.note_numbering.clone().or_else(|| {
        match footnotes.and_then(|c| c.start_numbering_at.as_deref()) {
            Some("page") => Some("page".to_owned()),
            Some("chapter") => Some("section".to_owned()),
            _ => None,
        }
    });
    let text = &odf::TextSettings {
        note_format: format,
        note_numbering: numbering,
        ..text.clone()
    };
    let endnotes = body
        .iter()
        .flat_map(|p| &p.spans)
        .any(|s| matches!(&s.field, Some(odf::Field::Note(note)) if note.endnote));
    NoteSettings {
        kind: match text.note_kind.as_deref() {
            Some("document") => NoteKind::DocumentEndnotes,
            Some("section") => NoteKind::SectionEndnotes,
            Some(_) => NoteKind::Footnotes,
            None if endnotes => NoteKind::DocumentEndnotes,
            None => NoteKind::Footnotes,
        },
        format: match text.note_format.as_deref() {
            Some("roman") => NoteFormat::Roman,
            Some("symbols") => NoteFormat::Symbols,
            _ => NoteFormat::Arabic,
        },
        numbering: match text.note_numbering.as_deref() {
            Some("page") => NoteNumbering::Page,
            Some("section") => NoteNumbering::Section,
            _ => NoteNumbering::Continuous,
        },
        gap: text
            .note_gap
            .as_deref()
            .and_then(odf::Length::parse)
            .map_or(defaults.gap, length),
    }
}

/// The configuration of footnotes and endnotes that other apps read: how
/// they are numbered, and where footnotes go.
pub(super) fn notes_configuration(settings: NoteSettings) -> Vec<odf::NotesConfiguration> {
    let num_format = match settings.format {
        NoteFormat::Arabic => Some("1"),
        NoteFormat::Roman => Some("i"),
        // ODF has no symbols: other apps number them.
        NoteFormat::Symbols => None,
    };
    let start = match settings.numbering {
        NoteNumbering::Continuous => "document",
        NoteNumbering::Page => "page",
        NoteNumbering::Section => "chapter",
    };
    ["footnote", "endnote"]
        .into_iter()
        .map(|class| odf::NotesConfiguration {
            class: class.to_owned(),
            num_format: num_format.map(str::to_owned),
            start_numbering_at: Some(start.to_owned()),
            footnotes_position: (class == "footnote").then(|| "page".to_owned()),
        })
        .collect()
}

/// The settings Desk keeps for the notes of a document, when they are not
/// the defaults.
pub(super) fn odf_note_settings(settings: NoteSettings) -> odf::TextSettings {
    let defaults = NoteSettings::default();
    let given = |differs: bool, value: &str| differs.then(|| value.to_owned());
    odf::TextSettings {
        note_kind: given(
            settings.kind != defaults.kind,
            match settings.kind {
                NoteKind::Footnotes => "footnotes",
                NoteKind::DocumentEndnotes => "document",
                NoteKind::SectionEndnotes => "section",
            },
        ),
        note_format: given(
            settings.format != defaults.format,
            match settings.format {
                NoteFormat::Arabic => "arabic",
                NoteFormat::Roman => "roman",
                NoteFormat::Symbols => "symbols",
            },
        ),
        note_numbering: given(
            settings.numbering != defaults.numbering,
            match settings.numbering {
                NoteNumbering::Continuous => "continuous",
                NoteNumbering::Page => "page",
                NoteNumbering::Section => "section",
            },
        ),
        note_gap: given(
            settings.gap != defaults.gap,
            &odf_length(settings.gap).to_string(),
        ),
        ..odf::TextSettings::default()
    }
}

/// Adds the note of the model for a note of ODF, whose text starts with
/// its mark in the format of the citation in the body, and returns its
/// id.
pub(super) fn import_note(
    reader: &Reader<'_, '_>,
    document: &mut Document,
    note: &odf::Note,
    mark_attrs: &CharAttrs,
    mark_style: Option<StyleId>,
) -> Result<NodeId, FilterError> {
    let reader = Reader {
        marks: None,
        ..*reader
    };
    let id = document.new_id();
    let mut paragraphs = Vec::with_capacity(note.body.len().max(1));
    // Its lists start again as those of the body do, on their own.
    let mut restarts = ListRestarts::default();
    // Its comments, after its mark in its first paragraph (W149).
    let mut events = Events::new();
    for (i, paragraph) in note.body.iter().enumerate() {
        let mut found = Vec::new();
        let built = reader.paragraph(document, paragraph, &mut restarts, Some(&mut found))?;
        let shift = if i == 0 {
            FIELD_CHARACTER.len_utf8()
        } else {
            0
        };
        events.extend(found.into_iter().map(|(at, f)| (built.id(), at + shift, f)));
        if i > 0 {
            paragraphs.push(built);
            continue;
        }
        let mark = Run::with_attrs(
            &FIELD_CHARACTER.to_string(),
            mark_style,
            CharAttrs {
                field: Some(Some(Field::NoteMark { note: id })),
                ..mark_attrs.clone()
            },
        );
        let runs = std::iter::once(mark).chain(built.runs().cloned());
        paragraphs.push(Paragraph::from_runs(
            built.id(),
            built.style(),
            built.attrs().clone(),
            runs,
        )?);
    }
    // The objects in its lines (EST-13).
    reader.inline_objects(document, &note.body, &mut paragraphs)?;
    if paragraphs.is_empty() {
        paragraphs.push(Paragraph::new(document.new_id(), reader.default));
    }
    document.apply(Op::SetNote {
        id,
        note: Some(Note {
            id,
            mark: note.label.as_deref().map(Into::into),
            paragraphs: paragraphs.into(),
        }),
    })?;
    reader.events(document, events)?;
    Ok(id)
}

/// The notes that the body refers to, in order, as they are exported.
pub(super) struct NoteRefs<'a> {
    pub(super) document: &'a Document,
    pub(super) order: Vec<NodeId>,
    /// How many of them have no mark of their own.
    pub(super) numbered: u32,
    /// The names of the bookmarks of one point at the paragraphs that
    /// page references name.
    pub(super) marks: HashMap<NodeId, String>,
}

impl NoteRefs<'_> {
    /// The note of ODF that a mark in the body stands for, with the text
    /// of its citation, its body left to fill.
    pub(super) fn note(&mut self, id: NodeId) -> Option<(odf::Field, String)> {
        let note = self.document.notes().get(id)?;
        let settings = self.document.text_settings().notes;
        self.order.push(id);
        let n = self.order.len();
        let shown = match &note.mark {
            Some(mark) => mark.to_string(),
            None => {
                self.numbered += 1;
                settings.format.label(self.numbered)
            }
        };
        let field = odf::Field::Note(Box::new(odf::Note {
            id: Some(format!("ftn{n}")),
            endnote: settings.kind != NoteKind::Footnotes,
            label: note.mark.as_deref().map(str::to_owned),
            body: Vec::new(),
        }));
        Some((field, shown))
    }
}
