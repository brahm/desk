// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The paragraphs of a text and their runs, from ODF to the model and back.

use std::collections::HashMap;
use std::sync::Arc;

use desk_model::{
    CharAttrs, Document, FIELD_CHARACTER, Field, LINE_BREAK, NodeId, ParaAttrs, ParaFormat,
    Paragraph, Run, StyleId,
};
use desk_odf as odf;

use super::changes::Events;
use super::fields::{model_field, odf_field};
use super::formats::{
    char_attrs, odf_length, odf_tab_stop, para_attrs, paragraph_properties, shifted, tabs_move_at,
};
use super::lists::ListRestarts;
use super::notes::{NoteRefs, import_note};
use super::source::{Source, inherit_direction, odf_default_size, odf_font_size, odf_rtl};
use super::styles::StyleIds;
use super::tracked::{TakenIds, Track, import_tracked, member_attrs, split_tracked};
use super::{comments, objects};
use crate::FilterError;

/// The paragraphs of the body by the names of their bookmarks of one
/// point, which page references name (EST-22).
pub(super) type Marks = HashMap<String, NodeId>;

/// What the paragraphs of a text of ODF are read with.
#[derive(Clone, Copy)]
pub(super) struct Reader<'a, 'f> {
    pub(super) source: &'a Source<'f>,
    /// The styles of the document by the names of the file.
    pub(super) ids: &'a StyleIds<'f>,
    /// The default paragraph style.
    pub(super) default: StyleId,
    /// Whether tab stops are measured from the indent, as ODF does unless
    /// the settings say otherwise. The model measures them from the left
    /// edge of the text.
    pub(super) relative: bool,
    /// The paragraphs that page references name, which only the body has.
    pub(super) marks: Option<&'a Marks>,
}

impl Reader<'_, '_> {
    /// The paragraph style that a name of the file stands for.
    fn paragraph_style(&self, name: &str) -> Option<StyleId> {
        self.ids.get(&(odf::Family::Paragraph, name)).copied()
    }

    /// The paragraph style and the formatting that a paragraph style of ODF
    /// names: a common style, or an automatic one over its parent or the
    /// default style, with the list style it sets; none for a name that the
    /// file does not have.
    pub(super) fn paragraph_format(&self, name: &str) -> Option<(StyleId, ParaAttrs)> {
        if let Some(id) = self.paragraph_style(name) {
            return Some((id, ParaAttrs::default()));
        }
        let automatic = self.source.automatic(odf::Family::Paragraph, name)?;
        let parent = automatic.parent.as_deref();
        let style = parent.and_then(|name| self.paragraph_style(name));
        let own = &automatic.properties;
        let mut attrs = para_attrs(&own.paragraph, &own.text);
        inherit_direction(&mut attrs, &own.paragraph, odf_rtl(self.source, parent));
        // The list style it sets, empty for none.
        if let Some(list) = &automatic.list_style {
            let list = self.ids.get(&(odf::Family::List, list.as_str()));
            attrs.list_style = Some(list.copied());
        }
        Some((style.unwrap_or(self.default), attrs))
    }

    /// The character style and the formatting that a text style of ODF
    /// names: a common style, or an automatic one over its parent, in text
    /// of the size `size` around it; none for a name that the file does not
    /// have.
    pub(super) fn span_format(
        &self,
        name: &str,
        size: f64,
    ) -> Option<(Option<StyleId>, CharAttrs)> {
        let family = odf::Family::Text;
        if let Some(&id) = self.ids.get(&(family, name)) {
            return Some((Some(id), CharAttrs::default()));
        }
        let automatic = self.source.automatic(family, name)?;
        let parent = automatic.parent.as_deref();
        let style = parent.and_then(|name| self.ids.get(&(family, name)).copied());
        let size = odf_font_size(self.source, family, Some(name)).unwrap_or(size);
        let attrs = char_attrs(self.source, &automatic.properties.text, size);
        Some((style, attrs))
    }

    /// A paragraph of the text whose lists `restarts` follows. Its comments
    /// and the marks of its tracked changes go to `events`, by their offset
    /// in it, when it takes them.
    pub(super) fn paragraph(
        &self,
        document: &mut Document,
        paragraph: &odf::Paragraph,
        restarts: &mut ListRestarts,
        mut events: Option<&mut Vec<(usize, odf::Field)>>,
    ) -> Result<Paragraph, FilterError> {
        let source = self.source;
        // A paragraph style that is automatic holds direct formatting over a
        // common style, its parent.
        let named = paragraph.style.as_deref();
        let (style, mut attrs) = named
            .and_then(|name| self.paragraph_format(name))
            .unwrap_or_else(|| (self.default, ParaAttrs::default()));
        // The size of the text of the paragraph, for the spacing of letters.
        let size = odf_font_size(source, odf::Family::Paragraph, named)
            .unwrap_or_else(|| odf_default_size(source));
        let base = named
            .filter(|name| self.paragraph_style(name).is_none())
            .and_then(|name| source.automatic(odf::Family::Paragraph, name))
            .map(|automatic| char_attrs(source, &automatic.properties.text, size))
            .unwrap_or_default();
        // The list it is an item of (LST-02, B-075, S092).
        if let Some(member) = &paragraph.list
            && let Some(&list) = (self.ids).get(&(odf::Family::List, member.style.as_str()))
        {
            member_attrs(source, document, list, member, style, &mut attrs);
            restarts.start(document, list, member, &mut attrs);
        }
        if self.relative {
            let resolved = document.styles().resolve_paragraph(style, &attrs);
            if tabs_move_at(&attrs, &resolved) {
                attrs.tab_stops = Some(shifted(&resolved.tab_stops, resolved.left_indent));
            }
        }
        let mut runs: Vec<Run> = Vec::with_capacity(paragraph.spans.len());
        for span in &paragraph.spans {
            // Comments, where the text they are on starts and ends: read where
            // `events` takes them, as in the body (W149).
            if let Some(
                field @ (odf::Field::Annotation(_)
                | odf::Field::AnnotationEnd { .. }
                | odf::Field::ChangeStart { .. }
                | odf::Field::ChangeEnd { .. }
                | odf::Field::Change { .. }),
            ) = &span.field
            {
                if let Some(events) = events.as_deref_mut() {
                    events.push((runs.iter().map(Run::len).sum(), field.clone()));
                }
                continue;
            }
            let mut run_style = None;
            let mut run_attrs = base.clone();
            if let Some((style, attrs)) = span
                .style
                .as_deref()
                .and_then(|name| self.span_format(name, size))
            {
                run_style = style;
                run_attrs.merge(&attrs);
            }
            if let Some(odf::Field::Note(note)) = &span.field {
                let id = import_note(self, document, note, &run_attrs, run_style)?;
                run_attrs.field = Some(Some(Field::NoteMark { note: id }));
                runs.push(Run::with_attrs(
                    &FIELD_CHARACTER.to_string(),
                    run_style,
                    run_attrs,
                ));
                continue;
            }
            if let Some(link) = &span.link {
                run_attrs.link = Some(Some(link.as_str().into()));
            }
            if let Some(bookmark) = &span.bookmark {
                run_attrs.bookmark = Some(Some(bookmark.as_str().into()));
            }
            if let Some(ruby) = &span.ruby {
                run_attrs.ruby = Some(Some(ruby.as_str().into()));
            }
            if let Some(odf::Field::Object(_)) = &span.field {
                // The object itself comes with the other objects, by the
                // identifier of its mark.
                let object = document.new_id();
                run_attrs.field = Some(Some(Field::ObjectMark { object }));
                runs.push(Run::with_attrs(
                    &FIELD_CHARACTER.to_string(),
                    run_style,
                    run_attrs,
                ));
                continue;
            }
            if let Some(odf::Field::PageOf { name }) = &span.field {
                // A reference to a bookmark that is not at a paragraph of the
                // body keeps only its text.
                if let Some(&target) = self.marks.and_then(|marks| marks.get(name)) {
                    run_attrs.field = Some(Some(Field::PageOf { paragraph: target }));
                    runs.push(Run::with_attrs(
                        &FIELD_CHARACTER.to_string(),
                        run_style,
                        run_attrs,
                    ));
                } else {
                    runs.push(Run::with_attrs(&span.text, run_style, run_attrs));
                }
                continue;
            }
            if let Some(field) = &span.field {
                run_attrs.field = Some(Some(model_field(field, &span.text)));
                runs.push(Run::with_attrs(
                    &FIELD_CHARACTER.to_string(),
                    run_style,
                    run_attrs,
                ));
                continue;
            }
            // The model keeps paragraph breaks out of runs.
            let text: String = span
                .text
                .chars()
                .map(|c| if matches!(c, '\n' | '\r') { ' ' } else { c })
                .collect();
            runs.push(Run::with_attrs(&text, run_style, run_attrs));
        }
        let id = document.new_id();
        Ok(Paragraph::from_runs(id, style, attrs, runs)?)
    }

    /// The next paragraph of a text, as [`Self::paragraph`] reads it, with
    /// its comments and marks among those of the text.
    pub(super) fn next(
        &self,
        document: &mut Document,
        paragraph: &odf::Paragraph,
        restarts: &mut ListRestarts,
        events: &mut Events,
    ) -> Result<Paragraph, FilterError> {
        let mut found = Vec::new();
        let read = self.paragraph(document, paragraph, restarts, Some(&mut found))?;
        events.extend(found.into_iter().map(|(at, field)| (read.id(), at, field)));
        Ok(read)
    }

    /// Reads the objects in the lines of paragraphs already read.
    pub(super) fn inline_objects(
        &self,
        document: &mut Document,
        written: &[odf::Paragraph],
        read: &mut [Paragraph],
    ) -> Result<(), FilterError> {
        let inside = Self {
            marks: None,
            ..*self
        };
        objects::import_story_inline_objects(
            self.source,
            document,
            written,
            read,
            &mut |document, paragraph, restarts| {
                inside.paragraph(document, paragraph, restarts, None)
            },
        )
    }

    /// Puts the comments and the tracked changes of a text on it, once it
    /// is in the document (W149, W148).
    pub(super) fn events(
        &self,
        document: &mut Document,
        events: Events,
    ) -> Result<(), FilterError> {
        let (tracked, comments) = split_tracked(events);
        comments::import(document, comments)?;
        import_tracked(self, document, &TakenIds::new(), tracked)
    }
}

/// Turns a style name into an ODF name: ASCII letters, digits, `-`, `_`
/// and `.` stay, and anything else becomes `_xx_`, as LibreOffice writes
/// `_20_` for a space. The name shown stays in `style:display-name`.
pub(super) fn odf_name(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_alphabetic()
            || c == '_'
            || (i > 0 && (c.is_ascii_digit() || matches!(c, '-' | '.')))
        {
            out.push(c);
        } else {
            out.push_str(&format!("_{:x}_", u32::from(c)));
        }
    }
    if out.is_empty() { "_".to_owned() } else { out }
}

/// The ODF properties of a level of styles, a style or a paragraph, whose
/// format resolves to `resolved`, with the tab stops measured from the
/// indent. The default style says how far apart the default stops are,
/// which other programs set otherwise.
pub(super) fn odf_paragraph_properties(
    attrs: &ParaAttrs,
    resolved: &ParaFormat,
    default: bool,
) -> odf::ParagraphProperties {
    let mut properties =
        paragraph_properties(&attrs.with_sides_of(resolved), resolved.direction.is_rtl());
    if tabs_move_at(attrs, resolved) {
        let stops = shifted(&resolved.tab_stops, -resolved.left_indent);
        properties.tab_stops = Some(stops.stops().iter().map(odf_tab_stop).collect());
    }
    if default {
        properties.tab_stop_distance = Some(odf_length(resolved.default_tab_interval));
    }
    properties
}

/// `fo:hyphenate` and `desk:hyphenate` of a paragraph or a style that sets
/// hyphenation. In a document that is not hyphenated, other programs read
/// that no paragraph is, and Desk what the paragraph allows.
pub(super) fn odf_hyphenate(
    hyphenate: Option<bool>,
    document: bool,
) -> (Option<bool>, Option<bool>) {
    match hyphenate {
        Some(true) if !document => (Some(false), Some(true)),
        other => (other, None),
    }
}

/// The spans of ODF for the runs of a paragraph, with the text style that
/// `style` gives each run. A field is a span of its own for each of its
/// characters. The marks of notes become notes of ODF when `notes` takes
/// them, as in the body; elsewhere they are left out, since a note of ODF
/// shows its own mark at the start of its text.
pub(super) fn export_spans(
    paragraph: &Paragraph,
    mut notes: Option<&mut NoteRefs<'_>>,
    marks: &CommentMarks,
    track: Option<&mut Track>,
    mut style: impl FnMut(&Run) -> Option<String>,
) -> Vec<odf::Span> {
    let mut spans = Vec::new();
    let mut offset = 0;
    // Where a tracked change starts and ends, by its identifier, which
    // `changes::export` makes regions of (W148). The change open at the
    // start comes from the break before, and the one at the end goes on
    // past the break when it took it.
    // A change of formatting starts again where the formatting before it
    // differs, as its mark names that formatting.
    let track_on = track.is_some();
    let mut open = (track.as_deref().and_then(|t| t.change), None);
    let mut switch =
        |spans: &mut Vec<odf::Span>,
         to: (Option<NodeId>, Option<Arc<desk_model::Formatting>>),
         run: Option<&Run>,
         previous: &mut dyn FnMut(&desk_model::Formatting) -> Option<String>| {
            if track.is_none() || open == to {
                return;
            }
            let link = run.and_then(|r| r.attrs.link.clone().flatten());
            let bookmark = run.and_then(|r| r.attrs.bookmark.clone().flatten());
            let mark = |field| odf::Span {
                field: Some(field),
                link: link.as_deref().map(str::to_owned),
                bookmark: bookmark.as_deref().map(str::to_owned),
                ..odf::Span::default()
            };
            if let Some(id) = open.0 {
                spans.push(mark(odf::Field::ChangeEnd {
                    id: id.get().to_string(),
                }));
            }
            if let Some(id) = to.0 {
                // The mark of a change of formatting carries the style of the
                // formatting before, which `changes::export` puts on its
                // region: no name for text that had none of its own.
                spans.push(odf::Span {
                    style: to
                        .1
                        .as_deref()
                        .map(|before| previous(before).unwrap_or_default()),
                    ..mark(odf::Field::ChangeStart {
                        id: id.get().to_string(),
                    })
                });
            }
            open = to;
        };
    // The comments that start and end before a run (W149).
    let comments = |spans: &mut Vec<odf::Span>, at: usize, run: Option<&Run>| {
        let Some(marks) = marks.get(&(paragraph.id(), at)) else {
            return;
        };
        let link = run.and_then(|r| r.attrs.link.clone().flatten());
        let bookmark = run.and_then(|r| r.attrs.bookmark.clone().flatten());
        for mark in marks {
            spans.push(odf::Span {
                link: link.as_deref().map(str::to_owned),
                bookmark: bookmark.as_deref().map(str::to_owned),
                ..mark.clone()
            });
        }
    };
    let mut last = None;
    // The change that deleted text was in before, whose marks go inside
    // those of the deletion (B-070), with the formatting before that its
    // mark names. It goes on past a break the deletion took, as the
    // deletion does, and starts again where the formatting before differs.
    let mut former_open = track.as_deref().and_then(|t| t.former.clone());
    // The change open, as `switch` leaves it.
    let mut before_change = track.as_deref().and_then(|t| t.change);
    let came = before_change;
    let close_former = |spans: &mut Vec<odf::Span>,
                        former_open: &mut Option<(NodeId, Option<Arc<desk_model::Formatting>>)>,
                        run: Option<&Run>| {
        if let Some((id, _)) = former_open.take() {
            spans.push(odf::Span {
                field: Some(odf::Field::ChangeEnd {
                    id: id.get().to_string(),
                }),
                link: run
                    .and_then(|r| r.attrs.link.clone().flatten())
                    .map(|l| l.to_string()),
                bookmark: run
                    .and_then(|r| r.attrs.bookmark.clone().flatten())
                    .map(|b| b.to_string()),
                ..odf::Span::default()
            });
        }
    };
    for run in paragraph.runs() {
        let change = run.attrs.change.flatten();
        let former = if track_on {
            run.attrs
                .former
                .flatten()
                .map(|id| (id, run.attrs.formatted.clone().flatten()))
        } else {
            None
        };
        // A change of the deletion closes the change before inside it.
        if former_open.is_some() && (former_open != former || before_change != change) {
            close_former(&mut spans, &mut former_open, Some(run));
        }
        before_change = change;
        // The formatting before is that of the change before, when there
        // is one.
        let formatted = if former.is_none() {
            run.attrs.formatted.clone().flatten()
        } else {
            None
        };
        switch(&mut spans, (change, formatted), Some(run), &mut |before| {
            style(&Run::with_attrs("", before.style, before.attrs.clone()))
        });
        if let Some((id, before)) = &former
            && former_open.is_none()
        {
            let previous = before.as_deref().map(|before| {
                style(&Run::with_attrs("", before.style, before.attrs.clone())).unwrap_or_default()
            });
            spans.push(odf::Span {
                style: previous,
                field: Some(odf::Field::ChangeStart {
                    id: id.get().to_string(),
                }),
                link: run.attrs.link.clone().flatten().map(|l| l.to_string()),
                bookmark: run.attrs.bookmark.clone().flatten().map(|b| b.to_string()),
                ..odf::Span::default()
            });
            former_open = former;
        }
        comments(&mut spans, offset, Some(run));
        offset += run.len();
        last = Some(run);
        let name = style(run);
        let link = run.attrs.link.clone().flatten().map(|l| l.to_string());
        let bookmark = run.attrs.bookmark.clone().flatten().map(|b| b.to_string());
        let ruby = run.attrs.ruby.clone().flatten().map(|r| r.to_string());
        let first = spans.len();
        match &run.attrs.field {
            Some(Some(Field::PageOf { paragraph })) => {
                let name_of = notes.as_deref().and_then(|n| n.marks.get(paragraph));
                for _ in run.text().chars() {
                    spans.push(odf::Span {
                        style: name.clone(),
                        text: "1".to_owned(),
                        field: name_of.map(|name| odf::Field::PageOf { name: name.clone() }),
                        ..odf::Span::default()
                    });
                }
            }
            Some(Some(Field::ObjectMark { object })) => {
                // Where the object is written in its place, in the body, a
                // note, a header or a footer (OBJ-01, EST-12, EST-13).
                let mut placeholder = odf::DrawObject::new(odf::DrawKind::Group(Vec::new()));
                placeholder.name = Some(objects::inline_placeholder(*object));
                spans.push(odf::Span {
                    field: Some(odf::Field::Object(Box::new(placeholder))),
                    ..odf::Span::default()
                });
            }
            Some(Some(Field::NoteMark { note })) => {
                let Some(notes) = notes.as_deref_mut() else {
                    continue;
                };
                for _ in run.text().chars() {
                    if let Some((field, shown)) = notes.note(*note) {
                        spans.push(odf::Span {
                            style: name.clone(),
                            text: shown,
                            field: Some(field),
                            ..odf::Span::default()
                        });
                    }
                }
            }
            Some(Some(field)) => {
                let (field, shown) = odf_field(field);
                for _ in run.text().chars() {
                    spans.push(odf::Span {
                        style: name.clone(),
                        text: shown.clone(),
                        field: Some(field.clone()),
                        ..odf::Span::default()
                    });
                }
            }
            _ => spans.push(odf::Span {
                style: name,
                text: run.text().replace(LINE_BREAK, &odf::LINE_BREAK.to_string()),
                ..odf::Span::default()
            }),
        }
        for span in &mut spans[first..] {
            span.link.clone_from(&link);
            span.bookmark.clone_from(&bookmark);
            // A reading goes over text, not over the marks of changes
            // and comments (W071).
            if span.field.is_none() {
                span.ruby.clone_from(&ruby);
            }
        }
    }
    comments(&mut spans, offset, last);
    let ends = paragraph.attrs().break_change.flatten();
    // The insertion that a deleted break was in before (B-072).
    let break_former = paragraph
        .attrs()
        .break_former
        .flatten()
        .filter(|_| track_on && ends.is_some())
        .map(|id| (id, None));
    // The change before goes on past the break only when the deletion it
    // is in took the break too. An insertion goes on only when the break
    // was in it before, as reading takes one open past a break to hold
    // it; a change of formatting, which no break is in, goes on.
    let insertion = former_open
        .as_ref()
        .is_some_and(|(id, _)| track.as_deref().is_some_and(|t| t.insertions.contains(id)));
    if before_change != ends
        || ends.is_none()
        || (insertion && former_open != break_former)
        || (break_former.is_some() && former_open != break_former)
    {
        close_former(&mut spans, &mut former_open, None);
    }
    switch(&mut spans, (ends, None), None, &mut |_| None);
    if let Some((id, _)) = break_former
        && former_open.is_none()
    {
        spans.push(odf::Span {
            field: Some(odf::Field::ChangeStart {
                id: id.get().to_string(),
            }),
            ..odf::Span::default()
        });
        former_open = break_former;
    }
    if let Some(track) = track {
        track.change = open.0;
        track.former = former_open;
        track.came = came;
    }
    spans
}

/// The annotations of the comments, by the paragraph and the offset where
/// they go (W149).
pub(super) type CommentMarks = HashMap<(NodeId, usize), Vec<odf::Span>>;
