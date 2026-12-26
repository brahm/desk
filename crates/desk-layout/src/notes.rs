// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The notes of a document on its pages (EST-13, EST-14).
//!
//! The rules, from the PDFs of Pages:
//!
//! - Notes are numbered in the order the body refers to them, in the
//!   format of the document, again from 1 on each page or in each section
//!   when the document says so. A note with a mark of its own shows it
//!   and takes no number.
//! - Footnotes go at the foot of the page whose line refers to them, the
//!   last one on the bottom margin, with the space between notes above
//!   each. The lines of the body leave them room.
//! - Endnotes follow the last paragraph of the document, or of their
//!   section, as paragraphs of the body would, with the space between
//!   notes above each.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use desk_model::{
    Document, Field, NodeId, NoteKind, NoteNumbering, NoteSettings, PageSetup, Start,
};
use desk_text::{Column, FieldValues, ParagraphText, TextSystem};

use crate::pages::{
    Around, DocumentLayout, Footnotes, NOTE_RULE_BELOW, NOTE_SEPARATION, paginate_with_footnotes,
    rule_space,
};

/// The marks of the notes, by note.
pub(crate) type Labels = Arc<HashMap<NodeId, String>>;

/// The notes that the body refers to, in order.
pub(crate) struct NotePlan {
    /// The paragraph of the body and the offset of each mark, with its
    /// note.
    refs: Vec<(usize, usize, NodeId)>,
    settings: NoteSettings,
    /// The paragraphs of each note as they show, by its mark, when some
    /// of them join (B-074).
    shown: Vec<Option<crate::joins::Shown>>,
}

impl NotePlan {
    /// The notes that the body of a document refers to.
    pub fn new(document: &Document) -> Self {
        let notes = document.notes();
        let mut refs = Vec::new();
        for (index, paragraph) in document.body().iter().enumerate() {
            let mut offset = 0;
            for run in paragraph.runs() {
                if let Some(Some(Field::NoteMark { note })) = &run.attrs.field
                    && notes.get(*note).is_some()
                {
                    for (i, _) in run.text().char_indices() {
                        refs.push((index, offset + i, *note));
                    }
                }
                offset += run.len();
            }
        }
        let hidden = crate::hidden_changes(document);
        let shown = refs
            .iter()
            .map(|&(_, _, id)| {
                let note = notes.get(id)?;
                crate::joins::Shown::new(&note.paragraphs, hidden.as_deref())
            })
            .collect();
        Self {
            refs,
            settings: document.text_settings().notes,
            shown,
        }
    }

    /// The notes, in the order that the body refers to them.
    pub fn note_ids(&self) -> Vec<NodeId> {
        self.refs.iter().map(|&(_, _, id)| id).collect()
    }

    /// Whether the numbers of the notes depend on their pages.
    pub fn numbered_by_page(&self, _document: &Document) -> bool {
        self.settings.numbering == NoteNumbering::Page && !self.refs.is_empty()
    }

    /// The marks of the notes, numbered by page from a layout when there
    /// is one.
    pub fn labels(&self, document: &Document, layout: Option<&DocumentLayout>) -> Labels {
        let mut labels = HashMap::new();
        let mut number = 0;
        let mut previous: Option<usize> = None;
        for &(paragraph, offset, id) in &self.refs {
            let group = match self.settings.numbering {
                NoteNumbering::Continuous => 0,
                NoteNumbering::Section => document.section_at(paragraph).0.map_or(0, |i| i + 1),
                NoteNumbering::Page => layout.map_or(0, |l| page_of_offset(l, paragraph, offset)),
            };
            if previous != Some(group) {
                number = 0;
                previous = Some(group);
            }
            let note = document.notes().get(id).expect("the plan has only notes");
            let label = match &note.mark {
                Some(mark) => mark.to_string(),
                None => {
                    number += 1;
                    self.settings.format.label(number)
                }
            };
            labels.insert(id, label);
        }
        Arc::new(labels)
    }

    /// Gives the lines of the notes laid out as their paragraphs show back
    /// to those paragraphs, each with lines of its own, numbered from its
    /// first (B-074).
    fn split_note_lines(&self, layout: &mut DocumentLayout) {
        if self.shown.iter().all(Option::is_none) {
            return;
        }
        // The lines of each joining note on each page, with the paragraph
        // of the note each is in.
        let notes = self.shown.len();
        let mut groups: Vec<Vec<Vec<crate::PlacedLine>>> = (0..notes)
            .map(|_| vec![Vec::new(); layout.pages.len()])
            .collect();
        for (p, page) in layout.pages.iter_mut().enumerate() {
            for (line, &part) in page.note_lines.iter().zip(&page.note_parts) {
                if self.shown.get(line.paragraph).is_some_and(Option::is_some) {
                    let mut line = line.clone();
                    let note = std::mem::replace(&mut line.paragraph, part);
                    groups[note][p].push(line);
                }
            }
        }
        for (shown, groups) in self.shown.iter().zip(&mut groups) {
            if let Some(shown) = shown {
                shown.restore(groups.iter_mut());
                // Every line of the note numbered from the first of its
                // paragraph, as those of the body are.
                let mut counts: HashMap<usize, usize> = HashMap::new();
                for line in groups.iter_mut().flatten() {
                    let count = counts.entry(line.paragraph).or_default();
                    line.index = *count;
                    *count += 1;
                }
            }
        }
        // The lines again, in their places, each note where it was.
        for (p, page) in layout.pages.iter_mut().enumerate() {
            let lines = std::mem::take(&mut page.note_lines);
            let parts = std::mem::take(&mut page.note_parts);
            let mut done = vec![false; notes];
            for (line, part) in lines.into_iter().zip(parts) {
                let note = line.paragraph;
                if self.shown.get(note).is_none_or(Option::is_none) {
                    page.note_lines.push(line);
                    page.note_parts.push(part);
                } else if !std::mem::replace(&mut done[note], true) {
                    for mut piece in std::mem::take(&mut groups[note][p]) {
                        let part = std::mem::replace(&mut piece.paragraph, note);
                        page.note_lines.push(piece);
                        page.note_parts.push(part);
                    }
                }
            }
        }
    }

    /// The prepared paragraphs of each note, in the order the body refers
    /// to them.
    fn note_texts(
        &self,
        document: &Document,
        values: &[FieldValues],
        labels: &Labels,
    ) -> Vec<Vec<ParagraphText>> {
        let styles = document.styles();
        let settings = document.text_settings();
        self.refs
            .iter()
            .zip(&self.shown)
            .map(|(&(paragraph, _, id), shown)| {
                let note = document.notes().get(id).expect("the plan has only notes");
                let values = FieldValues {
                    notes: Some(labels.clone()),
                    ..values.get(paragraph).cloned().unwrap_or_default()
                };
                // Its paragraphs as they show, joined where a deleted break
                // does not (B-074).
                let paragraphs = shown
                    .as_ref()
                    .map_or(&note.paragraphs[..], |s| &s.paragraphs);
                let items = styles.list_items(paragraphs.iter());
                paragraphs
                    .iter()
                    .zip(&items)
                    .map(|(p, item)| {
                        ParagraphText::new_in_document_with(
                            styles,
                            settings,
                            p,
                            item.as_ref(),
                            values.clone(),
                        )
                    })
                    .collect()
            })
            .collect()
    }

    /// Lays out the body with its notes, and the paragraphs whose deleted
    /// breaks do not show joined (B-071).
    pub fn paginate(
        &self,
        document: &Document,
        values: &[FieldValues],
        labels: &Labels,
        system: &mut TextSystem,
        setup: PageSetup,
        sum: bool,
    ) -> DocumentLayout {
        let hidden = crate::hidden_changes(document);
        let mut joins = crate::joins::joins(document, hidden.as_deref());
        let joined: Vec<Option<desk_model::Paragraph>> = (0..joins.len())
            .map(|i| crate::joins::joined_paragraph(document, &joins, i))
            .collect();
        // Paragraphs that could not be joined show on their own.
        for join in &mut joins {
            if join.is_some_and(|(head, _)| joined[head].is_none()) {
                *join = None;
            }
        }
        let mut layout = self.paginate_joined(
            document, values, labels, system, setup, sum, &joins, &joined,
        );
        crate::joins::split_lines(&mut layout, &joins);
        self.split_note_lines(&mut layout);
        layout
    }

    /// Lays out the body with its notes, each paragraph joined to others
    /// laid out with them.
    #[allow(clippy::too_many_arguments)]
    fn paginate_joined(
        &self,
        document: &Document,
        values: &[FieldValues],
        labels: &Labels,
        system: &mut TextSystem,
        setup: PageSetup,
        sum: bool,
        joins: &[Option<(usize, usize)>],
        joined: &[Option<desk_model::Paragraph>],
    ) -> DocumentLayout {
        let styles = document.styles();
        let settings = document.text_settings();
        // The items of lists as they show: a paragraph joined to the one
        // before is no item of its own (B-071).
        let shown = styles.list_items(
            document
                .body()
                .iter()
                .enumerate()
                .filter(|(i, _)| joins[*i].is_none())
                .map(|(_, p)| p),
        );
        let mut shown = shown.into_iter();
        let items: Vec<Option<desk_model::ListItem>> = joins
            .iter()
            .map(|join| match join {
                Some(_) => None,
                None => shown.next().flatten(),
            })
            .collect();
        let mut body: Vec<ParagraphText> = document
            .body()
            .iter()
            .enumerate()
            .map(|(i, paragraph)| {
                let mut text = ParagraphText::new_in_document_with(
                    styles,
                    settings,
                    joined[i].as_ref().unwrap_or(paragraph),
                    items[i].as_ref(),
                    values.get(i).cloned().unwrap_or_default(),
                );
                text.set_joined(joins[i].is_some());
                system.screen_spacing(&mut text);
                text.set_page_margins(setup.margin_left.to_pt(), setup.margin_right.to_pt());
                text
            })
            .collect();
        // A paragraph joined to the one before keeps with the next as that
        // one does, starts no page, column or section, and its objects go
        // with it (B-071).
        for (i, join) in joins.iter().enumerate() {
            if let Some((head, _)) = *join {
                let keep = body[head].paragraph().keep_with_next;
                let format = body[i].paragraph_mut();
                format.keep_with_next = keep;
                format.page_break_before = false;
                format.column_break_before = false;
                format.start = None;
            }
        }
        let mut room = crate::pages::MarginRoom::new(document, system);
        if joins.iter().any(Option::is_some) {
            room.floats = std::sync::Arc::new(
                room.floats
                    .iter()
                    .map(|f| {
                        let mut joined = f.clone();
                        if let crate::objects::Place::Paragraph(p) = f.anchor
                            && let Some((head, start)) = joins.get(p).copied().flatten()
                        {
                            joined.anchor = crate::objects::Place::Paragraph(head);
                            if f.object.anchor != desk_model::Anchor::InText {
                                let start = u32::try_from(start).unwrap_or(u32::MAX);
                                joined.pin.at = joined.pin.at.saturating_add(start);
                            }
                        }
                        joined
                    })
                    .collect(),
            );
        }
        if self.refs.is_empty() {
            return paginate_with_footnotes(setup, &body, system, sum, None, Some(&room));
        }
        let notes = self.note_texts(document, values, labels);
        let gap = self.settings.gap.to_pt() as f32;
        match self.settings.kind {
            NoteKind::Footnotes => {
                let width = setup.body_width().to_pt() as f32;
                let mut refs = vec![Vec::new(); body.len()];
                for (index, &(paragraph, offset, _)) in self.refs.iter().enumerate() {
                    // A note of a joined paragraph is in the text of the
                    // first of them.
                    match joins[paragraph] {
                        Some((head, start)) => refs[head].push((start + offset, index)),
                        None => refs[paragraph].push((offset, index)),
                    }
                }
                let mut parts = Vec::with_capacity(notes.len());
                let laid = notes
                    .iter()
                    .map(|texts| {
                        let mut lines = Vec::new();
                        let mut part = Vec::new();
                        let mut y = 0.0f32;
                        for (i, text) in texts.iter().enumerate() {
                            let format = text.paragraph();
                            if i > 0 {
                                y += format.space_before.to_pt() as f32;
                            }
                            let laid = system.layout(text, &Column::new(width), 0.0).lines;
                            let Some(first) = laid.first() else {
                                continue;
                            };
                            let (above, below) = rule_space(&format.border);
                            y += above;
                            let around = Around::lines(format, width);
                            let dy = y - first.top;
                            for (n, line) in laid.iter().enumerate() {
                                y = dy + line.top + line.height;
                                lines.push((line.clone(), dy, around(n, laid.len())));
                                part.push(i);
                            }
                            y += below;
                            y += format.space_after.to_pt() as f32
                                * f32::from(u8::from(i + 1 < texts.len()));
                        }
                        parts.push(part);
                        (lines, y)
                    })
                    .collect();
                let footnotes = Rc::new(Footnotes {
                    refs,
                    notes: laid,
                    parts,
                    gap,
                });
                paginate_with_footnotes(setup, &body, system, sum, Some(footnotes), Some(&room))
            }
            NoteKind::DocumentEndnotes | NoteKind::SectionEndnotes => {
                self.paginate_endnotes(document, body, notes, gap, system, setup, sum, &room)
            }
        }
    }

    /// Lays out the body with its endnotes after the paragraphs of the
    /// document or of each section.
    #[allow(clippy::too_many_arguments)]
    fn paginate_endnotes(
        &self,
        document: &Document,
        body: Vec<ParagraphText>,
        notes: Vec<Vec<ParagraphText>>,
        gap: f32,
        system: &mut TextSystem,
        setup: PageSetup,
        sum: bool,
        room: &crate::pages::MarginRoom,
    ) -> DocumentLayout {
        let n = body.len();
        // Where the notes of each section go: before the paragraph that
        // starts the next one, or at the end.
        let ends: Vec<usize> = match self.settings.kind {
            NoteKind::SectionEndnotes => document
                .body()
                .iter()
                .enumerate()
                .filter(|(i, p)| {
                    *i > 0
                        && matches!(
                            p.attrs().start.clone().flatten().as_deref(),
                            Some(Start::Section(..))
                        )
                })
                .map(|(i, _)| i)
                .chain([n])
                .collect(),
            _ => vec![n],
        };
        // Each text of the flow, as a paragraph of the body or of a note.
        let mut flow: Vec<ParagraphText> = Vec::with_capacity(n + notes.len());
        // Endnotes of the document follow its text with no more room than
        // between notes; those of sections take a rule above them.
        let rule = self.settings.kind == NoteKind::SectionEndnotes;
        let mut sources: Vec<Result<usize, (usize, usize, bool)>> = Vec::new();
        let mut notes: Vec<Option<Vec<ParagraphText>>> = notes.into_iter().map(Some).collect();
        let mut body = body.into_iter().map(Some).collect::<Vec<_>>();
        let mut next = 0;
        for end in ends {
            while next < end {
                flow.push(body[next].take().expect("each paragraph once"));
                sources.push(Ok(next));
                next += 1;
            }
            let mut first = true;
            for (index, &(paragraph, _, _)) in self.refs.iter().enumerate() {
                if paragraph < end
                    && let Some(texts) = notes[index].take()
                {
                    for (i, mut text) in texts.into_iter().enumerate() {
                        let format = text.paragraph_mut();
                        format.page_break_before = false;
                        format.start = None;
                        let starts = i == 0 && std::mem::take(&mut first);
                        if i == 0 {
                            let above = match (starts, rule) {
                                (true, true) => NOTE_SEPARATION,
                                (true, false) => 0.0,
                                (false, _) => gap,
                            };
                            format.space_before = desk_model::Length::from_pt(f64::from(above));
                        }
                        flow.push(text);
                        sources.push(Err((index, i, starts && rule)));
                    }
                }
            }
        }
        // The notes show the headers and footers of the paragraph before.
        let mut key = None;
        let keys = sources
            .iter()
            .map(|source| {
                if let Ok(paragraph) = source {
                    key = room.keys.get(*paragraph).copied().flatten();
                }
                key
            })
            .collect();
        let toc = sources
            .iter()
            .map(|source| {
                source
                    .as_ref()
                    .is_ok_and(|&p| room.toc.get(p).copied().unwrap_or(false))
            })
            .collect();
        let mut room = room.with_keys(keys, toc);
        // The objects move with the paragraphs of the body where they are
        // in the flow.
        let flow_index: HashMap<usize, usize> = sources
            .iter()
            .enumerate()
            .filter_map(|(j, source)| source.as_ref().ok().map(|&p| (p, j)))
            .collect();
        room.floats = Arc::new(
            room.floats
                .iter()
                .map(|f| crate::objects::Floating {
                    anchor: match f.anchor {
                        crate::objects::Place::Paragraph(p) => flow_index
                            .get(&p)
                            .map_or(f.anchor, |&j| crate::objects::Place::Paragraph(j)),
                        page => page,
                    },
                    ..f.clone()
                })
                .collect(),
        );
        let mut layout = paginate_with_footnotes(setup, &flow, system, sum, None, Some(&room));
        for page in &mut layout.pages {
            let lines = std::mem::take(&mut page.lines);
            for mut line in lines {
                match sources[line.paragraph] {
                    Ok(paragraph) => {
                        line.paragraph = paragraph;
                        page.lines.push(line);
                    }
                    Err((note, part, ruled)) => {
                        if ruled && line.index == 0 {
                            page.note_rule = Some((page.margins.0, line.top() - NOTE_RULE_BELOW));
                        }
                        line.paragraph = note;
                        page.note_lines.push(line);
                        page.note_parts.push(part);
                    }
                }
            }
            for object in &mut page.objects {
                if let Some(Ok(paragraph)) = object.paragraph.map(|p| sources[p]) {
                    object.paragraph = Some(paragraph);
                }
            }
            page.blocks
                .retain_mut(|block| match sources[block.paragraph] {
                    Ok(paragraph) => {
                        block.paragraph = paragraph;
                        true
                    }
                    Err(_) => false,
                });
        }
        layout
    }
}

/// The index of the page whose line holds an offset of a paragraph.
///
/// A line that holds it comes first: a mark that starts a line is on the
/// page of that line, not of the line before, which ends where it starts;
/// only an offset at the end of the paragraph is held by none.
fn page_of_offset(layout: &DocumentLayout, paragraph: usize, offset: usize) -> usize {
    let pages = layout.pages.iter().map(|page| {
        page.lines
            .iter()
            .map(|l| (l.paragraph, l.line.range.clone()))
    });
    page_holding(pages, paragraph, offset)
}

/// [`page_of_offset`] over the paragraphs and ranges of the lines of each
/// page.
fn page_holding<P, L>(pages: P, paragraph: usize, offset: usize) -> usize
where
    P: Iterator<Item = L> + Clone,
    L: Iterator<Item = (usize, std::ops::Range<usize>)>,
{
    let on = |at: &dyn Fn(&std::ops::Range<usize>) -> bool| {
        pages
            .clone()
            .position(|mut lines| lines.any(|(p, range)| p == paragraph && at(&range)))
    };
    on(&|range| range.contains(&offset))
        .or_else(|| on(&|range| range.end == offset))
        .unwrap_or(0)
}

#[cfg(test)]
mod page_tests {
    use super::*;

    #[test]
    fn a_mark_that_starts_a_page_is_numbered_on_it() {
        // Review RV, batch 4: the line before, on the page before, ends
        // where the mark starts, and was found first.
        let pages = [vec![(0, 0..10)], vec![(0, 10..20)]];
        let lines = || pages.iter().map(|p| p.iter().cloned());
        assert_eq!(page_holding(lines(), 0, 10), 1);
        assert_eq!(page_holding(lines(), 0, 5), 0);
        // The end of the paragraph is held by no line.
        assert_eq!(page_holding(lines(), 0, 20), 1);
    }
}
