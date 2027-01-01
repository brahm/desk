// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Whole sections cut, copied, pasted, moved and deleted, as the page
//! thumbnails of Pages do (EST-17, TXT-02).
//!
//! A section is the paragraphs from one that starts a section to the next
//! one that does. The first section has its settings in the page setup
//! and its headers and footers as those of the document; the others have
//! them on the paragraph that starts them. When a section becomes the
//! first, or stops being it, its settings move between the two.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use crate::document::Document;
use crate::error::ModelError;
use crate::header::{Field, HeadersFooters, MarginPlace};
use crate::id::NodeId;
use crate::note::Note;
use crate::object::{Anchor, Object};
use crate::op::Op;
use crate::section::{Layout, Section, Start};
use crate::style::StyleId;
use crate::text::Paragraph;
use crate::transaction::Edit;

/// Gives the section of each page of a document, by index, as a layout of
/// it has them.
pub type SectionPages = fn(&Document) -> Vec<usize>;

/// How often the pages are looked for again until the objects that stay on
/// them are on those of their sections, as the text that goes around them
/// moves the pages.
const LAYOUTS: usize = 3;

/// An object that stays on its page, with the first paragraph of the
/// section of the page, and how many pages of that section come before.
type OnPage = (NodeId, NodeId, usize);

/// Sections copied, to paste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectionsClip {
    sections: Vec<ClipSection>,
    /// The objects whose marks its texts hold, and those in their texts,
    /// which a paste copies as objects of their own (OBJ-01).
    objects: Vec<Object>,
    /// The objects that move with its paragraphs, and those in their
    /// texts, which a paste copies too (OBJ-01, B-257).
    moving: Vec<Object>,
    /// The objects that stay on its pages, and those in their texts, by the
    /// page among those of the clip (B-257).
    on_pages: Vec<Object>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ClipSection {
    section: Section,
    layout: Layout,
    /// The paragraphs, the first without its start.
    paragraphs: Vec<Paragraph>,
    /// Its headers and footers, when it has its own.
    margins: Option<HeadersFooters>,
    /// The notes whose marks it holds.
    notes: Vec<Note>,
}

impl SectionsClip {
    /// How many sections it holds.
    pub fn len(&self) -> usize {
        self.sections.len()
    }

    /// Whether it holds none.
    pub fn is_empty(&self) -> bool {
        self.sections.is_empty()
    }

    /// The text of its sections, the first paragraph of each.
    pub fn first_paragraphs(&self) -> impl Iterator<Item = &Paragraph> {
        self.sections.iter().filter_map(|s| s.paragraphs.first())
    }

    /// The same sections with the styles that `style` gives for theirs,
    /// as when they come from another document with styles of the same
    /// names (EST-20).
    pub fn restyled(&self, style: &dyn Fn(StyleId) -> StyleId) -> Self {
        self.map_styles(&|id| Some(style(id)), None)
    }

    /// Whether any of its text uses a style.
    pub fn uses_style(&self, id: StyleId) -> bool {
        self.sections.iter().any(|s| {
            s.paragraphs.iter().any(|p| p.uses_style(id))
                || s.margins
                    .as_ref()
                    .is_some_and(|m| m.paragraphs().any(|p| p.uses_style(id)))
                || s.notes
                    .iter()
                    .any(|n| n.paragraphs.iter().any(|p| p.uses_style(id)))
        }) || self
            .objects
            .iter()
            .chain(&self.moving)
            .chain(&self.on_pages)
            .any(|o| o.every_paragraph().iter().any(|p| p.uses_style(id)))
    }

    /// The same sections with the styles that `style` gives for theirs:
    /// a paragraph whose style it takes away takes `paragraph`, or keeps
    /// its own without one, and a run or a list loses its style.
    pub(crate) fn map_styles(
        &self,
        style: &dyn Fn(StyleId) -> Option<StyleId>,
        paragraph: Option<StyleId>,
    ) -> Self {
        let restyle = |p: &Paragraph| restyled(p, style, paragraph);
        let objects =
            |objects: &[Object]| objects.iter().map(|o| o.map_paragraphs(&restyle)).collect();
        Self {
            sections: self
                .sections
                .iter()
                .map(|s| ClipSection {
                    section: s.section,
                    layout: s.layout,
                    paragraphs: s.paragraphs.iter().map(restyle).collect(),
                    margins: s.margins.as_ref().map(|m| m.map_paragraphs(&restyle)),
                    notes: s
                        .notes
                        .iter()
                        .map(|n| Note {
                            paragraphs: n.paragraphs.iter().map(restyle).collect(),
                            ..n.clone()
                        })
                        .collect(),
                })
                .collect(),
            objects: objects(&self.objects),
            moving: objects(&self.moving),
            on_pages: objects(&self.on_pages),
        }
    }

    /// The identifiers of the paragraphs of its text.
    fn paragraph_ids(&self) -> HashSet<NodeId> {
        let paragraphs = self.sections.iter().flat_map(|s| &s.paragraphs);
        paragraphs.map(Paragraph::id).collect()
    }

    /// The objects whose marks are in its text, its notes and its headers
    /// and footers.
    fn marked(&self) -> Vec<NodeId> {
        self.sections
            .iter()
            .flat_map(|s| {
                let notes = s.notes.iter().flat_map(|n| n.paragraphs.iter());
                let margins = s.margins.iter().flat_map(HeadersFooters::paragraphs);
                s.paragraphs.iter().chain(notes).chain(margins)
            })
            .flat_map(|p| crate::marks_in(std::slice::from_ref(p)))
            .map(|(id, _)| id)
            .collect()
    }
}

/// A paragraph with the styles that `style` gives for its own: one it
/// takes away from the paragraph gives way to `paragraph`.
pub(crate) fn restyled(
    paragraph: &Paragraph,
    style: &dyn Fn(StyleId) -> Option<StyleId>,
    default: Option<StyleId>,
) -> Paragraph {
    let mut attrs = paragraph.attrs().clone();
    if let Some(Some(list)) = attrs.list_style {
        attrs.list_style = Some(style(list));
    }
    let runs = paragraph.runs().map(|run| {
        let mut run = run.clone();
        run.style = run.style.and_then(style);
        run
    });
    // A paragraph as its cell stays so (B-317).
    let own = (paragraph.style() != crate::CELL_STYLE)
        .then(|| style(paragraph.style()).or(default))
        .flatten()
        .unwrap_or(paragraph.style());
    Paragraph::from_runs(paragraph.id(), own, attrs, runs).unwrap_or_else(|_| paragraph.clone())
}

/// Pages captured by name, to insert again: Capture Pages of Pages '09,
/// kept by D-003 (EST-20).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapturedPages {
    /// The name they go by.
    pub name: Arc<str>,
    /// Their sections.
    pub pages: SectionsClip,
}

impl CapturedPages {
    /// A document of their own, titled with their name, as a file keeps
    /// them: the styles, the page and the settings of the `source` they were
    /// captured in, an empty first section, then theirs. `pages` finds the
    /// pages of its sections, for the objects on them.
    pub fn document(&self, source: &Document, pages: SectionPages) -> Result<Document, ModelError> {
        let mut document = source.clone();
        let style = document.styles().default_paragraph();
        let first = Paragraph::new(document.new_id(), style);
        let flow = document.flow_mut()?;
        *flow = crate::PagedFlow {
            page: flow.page,
            body: crate::TextFlow::new(first),
            margins: Default::default(),
            section_margins: Default::default(),
            backgrounds: Default::default(),
            captures: Default::default(),
            page_templates: Default::default(),
            notes: Default::default(),
            comments: Default::default(),
            changes: Default::default(),
            objects: Default::default(),
        };
        document.apply(Op::SetMetadata {
            metadata: crate::Metadata {
                title: self.name.to_string(),
                ..source.metadata().clone()
            },
        })?;
        document.transact("Capture Pages", |edit| {
            edit.know_pages(pages);
            edit.paste_sections(1, &self.pages).map(drop)
        })?;
        Ok(document)
    }
}

impl Document {
    /// The document that pages are captured from: a copy as final when it
    /// has tracked changes or comments, as those stay with the text they
    /// are on.
    pub fn to_capture(&self) -> Result<Cow<'_, Document>, ModelError> {
        if self.changes().iter().next().is_none() && self.comments().iter().next().is_none() {
            return Ok(Cow::Borrowed(self));
        }
        self.final_copy().map(Cow::Owned)
    }

    /// The paragraphs of the body that each section holds, by index.
    pub fn section_ranges(&self) -> Vec<Range<usize>> {
        let body = self.body();
        let mut starts: Vec<usize> = vec![0];
        for (index, paragraph) in body.iter().enumerate().skip(1) {
            if let Some(Some(start)) = &paragraph.attrs().start
                && matches!(**start, Start::Section(..))
            {
                starts.push(index);
            }
        }
        let mut out = Vec::with_capacity(starts.len());
        for (i, &start) in starts.iter().enumerate() {
            let end = starts.get(i + 1).copied().unwrap_or(body.len());
            out.push(start..end);
        }
        out
    }

    /// The section, first layout and headers and footers of section `k`.
    fn section_start(
        &self,
        k: usize,
        range: &Range<usize>,
    ) -> (Section, Layout, Option<HeadersFooters>) {
        if k == 0 {
            let setup = self.page_setup();
            let mut section = setup.section;
            // Pasted elsewhere, it keeps the headers of the document.
            section.own_margins = true;
            return (section, setup.layout, Some(self.headers_footers().clone()));
        }
        let Some(first) = self.body().get(range.start) else {
            return (self.page_setup().section, self.page_setup().layout, None);
        };
        match first.attrs().start.as_ref().and_then(|s| s.as_deref()) {
            Some(Start::Section(section, layout)) => {
                let margins = section
                    .own_margins
                    .then(|| self.section_headers_footers(Some(first.id())).clone());
                (*section, *layout, margins)
            }
            _ => (self.page_setup().section, self.page_setup().layout, None),
        }
    }

    /// The objects that move with some paragraphs of the body.
    fn moving_with(&self, paragraphs: &HashSet<NodeId>) -> Vec<Object> {
        let objects = self.objects().iter();
        let moves = |o: &&Object| match o.anchor {
            Anchor::Paragraph(id, _) => paragraphs.contains(&id),
            _ => false,
        };
        objects.filter(moves).cloned().collect()
    }

    /// The objects that stay on their pages, with their places in the
    /// sections of `pages`. One past the last page is of the last section.
    fn on_pages(&self, pages: &[usize]) -> Vec<OnPage> {
        let Some(&last) = pages.last() else {
            return Vec::new();
        };
        let ranges = self.section_ranges();
        let place = |o: &Object| {
            let Anchor::Page(page) = o.anchor else {
                return None;
            };
            let section = pages.get(page as usize).copied().unwrap_or(last);
            let start = pages.iter().position(|&s| s == section)?;
            let first = self.body().get(ranges.get(section)?.start)?.id();
            Some((o.id, first, page as usize - start))
        };
        self.objects().iter().filter_map(place).collect()
    }

    /// A copy of some sections, by index, in order, with what is in their
    /// text and moves with it.
    pub fn copy_sections(&self, indices: &[usize]) -> SectionsClip {
        self.copy_sections_with_pages(indices, &[])
    }

    /// Whether an object stays on a page, and does not move with the text.
    pub fn has_objects_on_pages(&self) -> bool {
        let on_a_page = |object: &Object| matches!(object.anchor, Anchor::Page(_));
        self.objects().iter().any(on_a_page)
    }

    /// A copy of some sections, by index, in order, and of the objects that
    /// stay on their pages, where `pages` has the section of each page
    /// (B-257).
    pub fn copy_sections_with_pages(&self, indices: &[usize], pages: &[usize]) -> SectionsClip {
        let ranges = self.section_ranges();
        let mut indices: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|&k| k < ranges.len())
            .collect();
        indices.sort_unstable();
        indices.dedup();
        let taken = indices.clone();
        let mut sections = Vec::new();
        for k in indices {
            let range = &ranges[k];
            let (section, layout, margins) = self.section_start(k, range);
            let mut paragraphs: Vec<Paragraph> = range
                .clone()
                .filter_map(|i| self.body().get(i).cloned())
                .collect();
            if let Some(first) = paragraphs.first_mut() {
                let mut attrs = first.attrs().clone();
                attrs.start = None;
                *first = with_attrs(first, attrs);
            }
            let mut notes = Vec::new();
            for paragraph in &paragraphs {
                for run in paragraph.runs() {
                    if let Some(Some(Field::NoteMark { note })) = &run.attrs.field
                        && let Some(note) = self.notes().get(*note)
                        && !notes.iter().any(|n: &Note| n.id == note.id)
                    {
                        notes.push(note.clone());
                    }
                }
            }
            sections.push(ClipSection {
                section,
                layout,
                paragraphs,
                margins,
                notes,
            });
        }
        let mut clip = SectionsClip {
            sections,
            objects: Vec::new(),
            moving: Vec::new(),
            on_pages: Vec::new(),
        };
        clip.objects = self.marked_objects(&clip.marked());
        clip.moving = self.moving_with(&clip.paragraph_ids());
        let inner = self.objects_in_texts_of(&clip.moving);
        clip.moving.extend(inner);
        // The first page of each section among those of the clip.
        let mut start = 0;
        let mut starts = HashMap::new();
        for (section, k) in clip.sections.iter().zip(taken) {
            let first = section.paragraphs.first().map(Paragraph::id);
            starts.extend(first.map(|id| (id, start)));
            start += pages.iter().filter(|&&s| s == k).count();
        }
        for (id, first, page) in self.on_pages(pages) {
            if let (Some(start), Some(object)) = (starts.get(&first), self.objects().get(id)) {
                let page = u32::try_from(start + page).unwrap_or(u32::MAX);
                clip.on_pages.push(Object {
                    anchor: Anchor::Page(page),
                    ..object.clone()
                });
            }
        }
        let inner = self.objects_in_texts_of(&clip.on_pages);
        clip.on_pages.extend(inner);
        clip
    }
}

/// A paragraph with other attributes.
fn with_attrs(paragraph: &Paragraph, attrs: crate::ParaAttrs) -> Paragraph {
    Paragraph::from_runs(
        paragraph.id(),
        paragraph.style(),
        attrs,
        paragraph.runs().cloned(),
    )
    .unwrap_or_else(|_| paragraph.clone())
}

/// A paragraph with another identifier, whose marks of notes name other
/// notes.
fn renumbered(
    paragraph: &Paragraph,
    id: NodeId,
    notes: &HashMap<NodeId, NodeId>,
    objects: &HashMap<NodeId, NodeId>,
) -> Paragraph {
    let runs = paragraph.runs().map(|run| {
        let mut run = run.clone();
        match &mut run.attrs.field {
            Some(Some(Field::NoteMark { note })) => {
                *note = notes.get(note).copied().unwrap_or(*note);
            }
            Some(Some(Field::ObjectMark { object })) => {
                *object = objects.get(object).copied().unwrap_or(*object);
            }
            _ => {}
        }
        run
    });
    Paragraph::from_runs(id, paragraph.style(), paragraph.attrs().clone(), runs)
        .unwrap_or_else(|_| Paragraph::new(id, paragraph.style()))
}

impl Edit {
    fn set_start(&mut self, index: usize, start: Option<Start>) -> Result<(), ModelError> {
        let paragraph = self
            .document()
            .body()
            .get(index)
            .ok_or(ModelError::IndexOutOfBounds {
                index,
                len: self.document().body().len(),
            })?
            .clone();
        let mut attrs = paragraph.attrs().clone();
        attrs.start = start.map(|s| Some(Arc::new(s)));
        if &attrs != paragraph.attrs() {
            self.apply(Op::SetParagraphFormat {
                paragraph: paragraph.id(),
                style: paragraph.style(),
                attrs,
            })?;
        }
        Ok(())
    }

    fn set_margins(
        &mut self,
        section: Option<NodeId>,
        margins: &HeadersFooters,
    ) -> Result<(), ModelError> {
        for place in MarginPlace::ALL {
            self.set_section_header_footer(section, place, margins.get(place).to_vec())?;
        }
        Ok(())
    }

    /// Makes the paragraph at index 0 start the first section: its
    /// section goes to the page setup.
    fn make_first(&mut self) -> Result<(), ModelError> {
        let Some(first) = self.document().body().get(0).cloned() else {
            return Ok(());
        };
        let Some(Start::Section(section, layout)) = first
            .attrs()
            .start
            .as_ref()
            .and_then(|s| s.as_deref())
            .cloned()
        else {
            return Ok(());
        };
        if section.own_margins {
            let margins = self
                .document()
                .section_headers_footers(Some(first.id()))
                .clone();
            self.set_margins(None, &margins)?;
            self.set_margins(Some(first.id()), &HeadersFooters::default())?;
        }
        let mut setup = *self.document().page_setup();
        setup.section = Section {
            own_margins: false,
            ..section
        };
        setup.layout = layout;
        self.set_page_setup(setup)?;
        self.set_start(0, None)
    }

    /// Deletes some sections, by index (TXT-02, EST-17). Deleting every
    /// section leaves one empty paragraph.
    pub fn delete_sections(&mut self, indices: &[usize]) -> Result<(), ModelError> {
        let pages = self.section_pages();
        let clip = self.document().copy_sections_with_pages(indices, &pages);
        let on_pages = self.document().on_pages(&pages);
        let marked = clip.marked();
        // Those that move with its text and those on its pages go with it,
        // the locked ones too.
        let moving: Vec<NodeId> = (clip.moving.iter().chain(&clip.on_pages))
            .filter(|o| o.anchor != Anchor::InText)
            .map(|o| o.id)
            .collect();
        self.lock_objects(&moving, false)?;
        self.delete_objects(&moving)?;
        self.remove_sections(indices)?;
        self.remove_unmarked_objects(&marked)?;
        self.follow_sections(&on_pages)
    }

    /// Says how the pages of the document are found, so that the objects
    /// that stay on their page go with it when sections move (B-257).
    /// Without it they stay on the page of the same number.
    pub fn know_pages(&mut self, pages: SectionPages) {
        self.pages = Some(pages);
    }

    /// The section of each page; none when no one said how to find them.
    pub(crate) fn section_pages(&self) -> Vec<usize> {
        self.section_pages_of(self.document())
    }

    /// The section of each page of a copy of the document.
    pub(crate) fn section_pages_of(&self, document: &Document) -> Vec<usize> {
        match self.pages {
            Some(pages) if document.has_objects_on_pages() => pages(document),
            _ => Vec::new(),
        }
    }

    /// Puts objects that stay on their pages on those of their sections,
    /// after the sections moved. Those that are gone stay gone.
    fn follow_sections(&mut self, on_pages: &[OnPage]) -> Result<(), ModelError> {
        if on_pages.is_empty() {
            return Ok(());
        }
        for _ in 0..LAYOUTS {
            let starts = self.section_starts();
            let mut changed = false;
            for (id, first, page) in on_pages {
                let Some(start) = starts.get(first) else {
                    continue;
                };
                let anchor = Anchor::Page(u32::try_from(start + page).unwrap_or(u32::MAX));
                let object = self.document().objects().get(*id);
                let Some(object) = object.filter(|o| o.anchor != anchor).cloned() else {
                    continue;
                };
                self.untracked(|edit| edit.replace_object(Object { anchor, ..object }))?;
                changed = true;
            }
            if !changed {
                break;
            }
        }
        Ok(())
    }

    /// The first page of each section, by the first paragraph of it.
    fn section_starts(&self) -> HashMap<NodeId, usize> {
        let pages = self.pages.map(|pages| pages(self.document()));
        let pages = pages.unwrap_or_default();
        let ranges = self.document().section_ranges();
        let start = |(section, range): (usize, &Range<usize>)| {
            let first = self.document().body().get(range.start)?.id();
            Some((first, pages.iter().position(|&s| s == section)?))
        };
        ranges.iter().enumerate().filter_map(start).collect()
    }

    /// Deletes some sections, and leaves the objects in their text.
    fn remove_sections(&mut self, indices: &[usize]) -> Result<(), ModelError> {
        let ranges = self.document().section_ranges();
        let mut indices: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|&k| k < ranges.len())
            .collect();
        indices.sort_unstable();
        indices.dedup();
        if indices.is_empty() {
            return Ok(());
        }
        if indices.len() == ranges.len() {
            let style = self.document().body().get(0).map_or_else(
                || self.document().styles().default_paragraph(),
                Paragraph::style,
            );
            let id = self.new_id();
            self.apply(Op::InsertParagraph {
                index: 0,
                paragraph: Paragraph::new(id, style),
            })?;
            let old: Vec<NodeId> = self
                .document()
                .body()
                .iter()
                .skip(1)
                .map(Paragraph::id)
                .collect();
            for paragraph in old {
                self.apply(Op::RemoveParagraph { paragraph })?;
            }
            self.remove_lost_notes()?;
            return Ok(());
        }
        let first_goes = indices[0] == 0;
        for &k in indices.iter().rev() {
            let ids: Vec<NodeId> = ranges[k]
                .clone()
                .filter_map(|i| self.document().body().get(i).map(Paragraph::id))
                .collect();
            if k > 0
                && let Some(first) = ids.first()
            {
                self.set_margins(Some(*first), &HeadersFooters::default())?;
            }
            for paragraph in ids {
                self.apply(Op::RemoveParagraph { paragraph })?;
            }
        }
        if first_goes {
            self.make_first()?;
        }
        self.remove_lost_notes()
    }

    /// Removes the notes whose marks are gone from the body.
    fn remove_lost_notes(&mut self) -> Result<(), ModelError> {
        let lost: Vec<NodeId> = self
            .document()
            .notes()
            .iter()
            .map(|n| n.id)
            .filter(|id| !self.document().has_note_mark(*id))
            .collect();
        for id in lost {
            self.set_note(id, None)?;
        }
        Ok(())
    }

    /// Pastes sections before section `before`, or after the last when it
    /// is their count, and gives the indices of the sections pasted.
    pub fn paste_sections(
        &mut self,
        before: usize,
        clip: &SectionsClip,
    ) -> Result<Range<usize>, ModelError> {
        let on_pages = self.document().on_pages(&self.section_pages());
        let (pasted, paragraphs) = self.paste_text_of(before, clip)?;
        let mut moving = clip.moving.clone();
        for object in &mut moving {
            if let Anchor::Paragraph(id, _) = &mut object.anchor {
                *id = paragraphs.get(id).copied().unwrap_or(*id);
            }
        }
        self.add_copies(&moving)?;
        self.follow_sections(&on_pages)?;
        let first = clip.first_paragraphs().next().map(Paragraph::id);
        let first = first.and_then(|id| paragraphs.get(&id));
        if !clip.on_pages.is_empty()
            && let Some(start) = first.and_then(|id| self.section_starts().get(id).copied())
        {
            let start = u32::try_from(start).unwrap_or(u32::MAX);
            let mut copied = clip.on_pages.clone();
            for object in &mut copied {
                if let Anchor::Page(page) = &mut object.anchor {
                    *page = page.saturating_add(start);
                }
            }
            self.add_copies(&copied)?;
            // The text goes around them, and may take other pages.
            self.follow_sections(&on_pages)?;
        }
        Ok(pasted)
    }

    /// Pastes sections without the objects that move with their
    /// paragraphs, and gives the paragraph that each of theirs became too.
    fn paste_text_of(
        &mut self,
        before: usize,
        clip: &SectionsClip,
    ) -> Result<(Range<usize>, HashMap<NodeId, NodeId>), ModelError> {
        let ranges = self.document().section_ranges();
        let before = before.min(ranges.len());
        let mut pasted = HashMap::new();
        if clip.sections.is_empty() {
            return Ok((before..before, pasted));
        }
        let mut index = ranges
            .get(before)
            .map_or(self.document().body().len(), |r| r.start);
        if index == 0 {
            // The first section becomes one like the others.
            let setup = *self.document().page_setup();
            let first = self.document().body().get(0).map(Paragraph::id);
            let margins = self.document().headers_footers().clone();
            self.set_start(
                0,
                Some(Start::Section(
                    Section {
                        own_margins: true,
                        ..setup.section
                    },
                    setup.layout,
                )),
            )?;
            if let Some(first) = first {
                self.set_margins(Some(first), &margins)?;
            }
        }
        let objects = self.copy_marked_objects(&clip.marked(), &clip.objects)?;
        for copied in &clip.sections {
            let mut notes: HashMap<NodeId, NodeId> = HashMap::new();
            for note in &copied.notes {
                let id = self.new_id();
                notes.insert(note.id, id);
            }
            let mut first_id = None;
            for (i, paragraph) in copied.paragraphs.iter().enumerate() {
                let id = self.new_id();
                pasted.insert(paragraph.id(), id);
                let mut paragraph = renumbered(paragraph, id, &notes, &objects);
                if i == 0 {
                    first_id = Some(id);
                    let mut attrs = paragraph.attrs().clone();
                    attrs.start = Some(Some(Arc::new(Start::Section(
                        copied.section,
                        copied.layout,
                    ))));
                    paragraph = with_attrs(&paragraph, attrs);
                }
                self.apply(Op::InsertParagraph { index, paragraph })?;
                index += 1;
            }
            for note in &copied.notes {
                let id = notes[&note.id];
                let paragraphs: Vec<Paragraph> = note
                    .paragraphs
                    .iter()
                    .map(|p| {
                        let new = self.new_id();
                        renumbered(p, new, &notes, &objects)
                    })
                    .collect();
                self.set_note(
                    id,
                    Some(Note {
                        id,
                        mark: note.mark.clone(),
                        paragraphs: paragraphs.into(),
                    }),
                )?;
            }
            if let (Some(first), Some(margins)) = (first_id, &copied.margins) {
                let margins = margins.map_paragraphs(&|p| renumbered(p, p.id(), &notes, &objects));
                self.set_margins(Some(first), &margins)?;
            }
        }
        if before == 0 {
            self.make_first()?;
        }
        Ok((before..before + clip.sections.len(), pasted))
    }

    /// Duplicates some sections, each copy after the last of them, and
    /// gives the indices of the copies.
    pub fn duplicate_sections(&mut self, indices: &[usize]) -> Result<Range<usize>, ModelError> {
        let pages = self.section_pages();
        let clip = self.document().copy_sections_with_pages(indices, &pages);
        let after = indices.iter().max().map_or(0, |k| k + 1);
        self.paste_sections(after, &clip)
    }

    /// Moves some sections before section `before` (as counted before the
    /// move), and gives their indices after it.
    pub fn move_sections(
        &mut self,
        indices: &[usize],
        before: usize,
    ) -> Result<Range<usize>, ModelError> {
        let mut clip = self.document().copy_sections(indices);
        // The marks moved are of the same objects.
        clip.objects.clear();
        let gone = indices.iter().filter(|&&k| k < before).count();
        let count = self.document().section_ranges().len();
        if clip.len() == count {
            return Ok(0..count);
        }
        let mut on_pages = self.document().on_pages(&self.section_pages());
        self.remove_sections(indices)?;
        let (moved, paragraphs) = self.paste_text_of(before - gone, &clip)?;
        // The objects that moved with them do still.
        for object in clip.moving {
            if let Anchor::Paragraph(id, pin) = object.anchor
                && let Some(&now) = paragraphs.get(&id)
            {
                let anchor = Anchor::Paragraph(now, pin);
                self.untracked(|edit| edit.replace_object(Object { anchor, ..object }))?;
            }
        }
        for (_, first, _) in &mut on_pages {
            *first = paragraphs.get(first).copied().unwrap_or(*first);
        }
        self.follow_sections(&on_pages)?;
        Ok(moved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{Position, Run};

    /// A document of three sections, "A", "B" and "C", the second with a
    /// header of its own.
    fn three() -> Document {
        let mut document = Document::new_word_processing();
        document
            .transact("Sections", |edit| {
                let first = edit.document().body().get(0).unwrap().id();
                edit.insert_text(Position::new(first, 0), "A")?;
                let style = edit.document().styles().default_paragraph();
                let setup = *edit.document().page_setup();
                for (i, text) in ["B", "C"].iter().enumerate() {
                    let id = edit.new_id();
                    let mut attrs = crate::ParaAttrs::default();
                    let section = Section {
                        own_margins: i == 0,
                        ..setup.section
                    };
                    attrs.start = Some(Some(Arc::new(Start::Section(section, setup.layout))));
                    let paragraph = Paragraph::from_runs(id, style, attrs, [Run::new(text)])?;
                    let index = edit.document().body().len();
                    edit.apply(Op::InsertParagraph { index, paragraph })?;
                    if i == 0 {
                        let header = Paragraph::from_runs(
                            edit.new_id(),
                            style,
                            Default::default(),
                            [Run::new("Head B")],
                        )?;
                        edit.set_section_header_footer(
                            Some(id),
                            MarginPlace::ALL[0],
                            vec![header],
                        )?;
                    }
                }
                Ok(())
            })
            .unwrap();
        document
    }

    fn texts(document: &Document) -> Vec<String> {
        document.body().iter().map(Paragraph::text).collect()
    }

    #[test]
    fn est_17_sections_are_ranges_of_paragraphs() {
        let document = three();
        assert_eq!(document.section_ranges(), vec![0..1, 1..2, 2..3]);
    }

    #[test]
    fn b257_the_objects_that_move_with_the_text_go_with_their_sections() {
        let mut document = three();
        let frame = crate::Frame::from_pt(10.0, 20.0, 30.0, 40.0);
        let shape = |id, at| {
            let mut shape = Object::new(id, crate::Shape::Rectangle.into(), frame);
            shape.anchor = Anchor::Paragraph(at, crate::Pin::START);
            shape
        };
        let ids = document
            .transact("Shapes", |edit| {
                let at: Vec<NodeId> = edit.document().body().iter().map(Paragraph::id).collect();
                let ids = [edit.new_id(), edit.new_id()];
                edit.add_object(shape(ids[0], at[1]))?;
                let mut locked = shape(ids[1], at[2]);
                locked.locked = true;
                edit.add_object(locked)?;
                Ok(ids)
            })
            .unwrap()
            .0;
        // The text of the paragraph that each object moves with.
        let with = |document: &Document| -> Vec<(NodeId, String)> {
            let text = |o: &Object| match o.anchor {
                Anchor::Paragraph(id, _) => document.paragraph(id).unwrap().text(),
                _ => panic!("{:?}", o.anchor),
            };
            document.objects().iter().map(|o| (o.id, text(o))).collect()
        };
        document
            .transact("Move", |edit| edit.move_sections(&[2], 0))
            .unwrap();
        assert_eq!(texts(&document), ["C", "A", "B"]);
        assert_eq!(
            with(&document),
            [(ids[0], "B".into()), (ids[1], "C".into())]
        );
        document
            .transact("Duplicate", |edit| edit.duplicate_sections(&[2]))
            .unwrap();
        let now = with(&document);
        assert_eq!(now.len(), 3);
        assert_eq!(now[2].1, "B");
        assert_ne!(document.objects().iter().last().unwrap().id, ids[0]);
        assert_eq!(document.objects().get(now[2].0).unwrap().frame, frame);
        // Deleted, they go with the text, the locked one too.
        document
            .transact("Delete", |edit| edit.delete_sections(&[0, 2]))
            .unwrap();
        assert_eq!(texts(&document), ["A", "B"]);
        assert_eq!(with(&document), [(now[2].0, "B".into())]);
    }

    /// Two pages for the section of B, and one for each other.
    fn pages(document: &Document) -> Vec<usize> {
        let texts = texts(document).into_iter().enumerate();
        let two = |(k, text): (usize, String)| vec![k; if text == "B" { 2 } else { 1 }];
        texts.flat_map(two).collect()
    }

    /// W098.
    #[test]
    fn b257_the_objects_that_stay_on_a_page_go_with_it() {
        let mut document = three();
        let frame = crate::Frame::from_pt(10.0, 20.0, 30.0, 40.0);
        let ids = document
            .transact("Shapes", |edit| {
                let mut ids = Vec::new();
                for page in 0..4 {
                    let id = edit.new_id();
                    let mut shape = Object::new(id, crate::Shape::Rectangle.into(), frame);
                    shape.anchor = Anchor::Page(page);
                    shape.locked = page == 2;
                    edit.add_object(shape)?;
                    ids.push(id);
                }
                Ok(ids)
            })
            .unwrap()
            .0;
        // Whose object is on each page.
        let on = |document: &Document| -> Vec<(u32, usize)> {
            let page = |o: &Object| match o.anchor {
                Anchor::Page(page) => page,
                _ => panic!("{:?}", o.anchor),
            };
            let whose = |o: &Object| ids.iter().position(|id| *id == o.id).unwrap_or(9);
            let mut all: Vec<_> = (document.objects().iter())
                .map(|o| (page(o), whose(o)))
                .collect();
            all.sort_unstable();
            all
        };
        let start = document.clone();
        // A and the two pages of B give way to C.
        let (_, moved) = document
            .transact("Move", |edit| {
                edit.know_pages(pages);
                edit.move_sections(&[2], 0)
            })
            .unwrap();
        assert_eq!(texts(&document), ["C", "A", "B"]);
        assert_eq!(on(&document), [(0, 3), (1, 0), (2, 1), (3, 2)]);
        document.revert(&moved).unwrap();
        assert_eq!(document, start);
        // B copied after itself: copies of its two, and C goes on.
        document
            .transact("Duplicate", |edit| {
                edit.know_pages(pages);
                edit.duplicate_sections(&[1])
            })
            .unwrap();
        assert_eq!(
            on(&document),
            [(0, 0), (1, 1), (2, 2), (3, 9), (4, 9), (5, 3)]
        );
        // Deleted, its objects go with it, the locked one too.
        document
            .transact("Delete", |edit| {
                edit.know_pages(pages);
                edit.delete_sections(&[0, 1])
            })
            .unwrap();
        assert_eq!(texts(&document), ["B", "C"]);
        assert_eq!(on(&document), [(0, 9), (1, 9), (2, 3)]);
        // Captured and inserted before C.
        document
            .transact("Capture", |edit| {
                edit.know_pages(pages);
                edit.capture_pages("Two", &[0])?;
                edit.insert_captured_pages("Two", 1)
            })
            .unwrap();
        assert_eq!(texts(&document), ["B", "B", "C"]);
        assert_eq!(on(&document), [(0, 9), (1, 9), (2, 9), (3, 9), (4, 3)]);
    }

    #[test]
    fn txt_02_deleting_the_first_section_makes_the_next_first() {
        let mut document = three();
        document
            .transact("Delete", |edit| edit.delete_sections(&[0]))
            .unwrap();
        assert_eq!(texts(&document), ["B", "C"]);
        assert_eq!(document.section_ranges().len(), 2);
        // Its header is now that of the document.
        assert_eq!(
            document.headers_footers().get(MarginPlace::ALL[0])[0].text(),
            "Head B"
        );
        assert!(document.body().get(0).unwrap().attrs().start.is_none());
        document
            .transact("Delete", |edit| edit.delete_sections(&[0, 1]))
            .unwrap();
        assert_eq!(texts(&document), [""]);
    }

    #[test]
    fn est_17_sections_move_and_duplicate() {
        let mut document = three();
        document
            .transact("Move", |edit| edit.move_sections(&[2], 0))
            .unwrap();
        assert_eq!(texts(&document), ["C", "A", "B"]);
        assert_eq!(document.section_ranges().len(), 3);
        // The first section keeps the headers of the document, now its
        // own.
        let a = document.body().get(1).unwrap();
        assert!(matches!(
            a.attrs().start.as_ref().and_then(|s| s.as_deref()),
            Some(Start::Section(section, _)) if section.own_margins
        ));
        document
            .transact("Duplicate", |edit| edit.duplicate_sections(&[2]))
            .unwrap();
        assert_eq!(texts(&document), ["C", "A", "B", "B"]);
        let copy = document.body().get(3).unwrap().id();
        assert_ne!(copy, document.body().get(2).unwrap().id());
        assert_eq!(
            document
                .section_headers_footers(Some(copy))
                .get(MarginPlace::ALL[0])[0]
                .text(),
            "Head B"
        );
        let clip = document.copy_sections(&[0, 1]);
        document
            .transact("Paste", |edit| edit.paste_sections(4, &clip))
            .unwrap();
        assert_eq!(texts(&document), ["C", "A", "B", "B", "C", "A"]);
    }

    #[test]
    fn b256_sections_take_the_objects_in_their_text_with_them() {
        use crate::{Frame, Object, ObjectKind, Shape, TextBox};
        let object = |id, kind| Object::new(id, kind, Frame::from_pt(0.0, 0.0, 30.0, 20.0));
        let mut document = three();
        let b = document.body().get(1).unwrap().id();
        // A text box with a shape in its text, in the text of "B", and a
        // shape in its header.
        document
            .transact("Objects", |edit| {
                let style = edit.document().styles().default_paragraph();
                let line = Paragraph::new(edit.new_id(), style);
                let text = TextBox::new(Arc::from([line]), crate::Length::ZERO);
                let boxed = object(edit.new_id(), ObjectKind::TextBox(text));
                let in_box = crate::Story::TextBox(boxed.id);
                edit.insert_object_in_text(Position::new(b, 0), boxed)?;
                let in_header = crate::Story::Margin {
                    section: Some(b),
                    place: MarginPlace::ALL[0],
                };
                for story in [in_box, in_header] {
                    edit.edit_story(story, |edit| {
                        let start = edit.document().start();
                        let shape = object(edit.new_id(), ObjectKind::Shape(Shape::Rectangle));
                        edit.insert_object_in_text(start, shape)
                    })?;
                }
                Ok(())
            })
            .unwrap();
        let ids = |document: &Document| -> Vec<NodeId> {
            document.objects().iter().map(|o| o.id).collect()
        };
        let marks = |document: &Document| {
            document.object_marks().len() + document.story_object_marks().len()
        };
        let own = ids(&document);
        assert_eq!((own.len(), marks(&document)), (3, 3));

        // Moved, they are the same objects.
        document
            .transact("Move", |edit| edit.move_sections(&[1], 3))
            .unwrap();
        assert_eq!((ids(&document), marks(&document)), (own.clone(), 3));

        // Copied, they are others, which stay when the first ones go.
        document
            .transact("Duplicate", |edit| edit.duplicate_sections(&[2]))
            .unwrap();
        assert_eq!((ids(&document).len(), marks(&document)), (6, 6));
        document
            .transact("Delete", |edit| edit.delete_sections(&[2]))
            .unwrap();
        assert_eq!((ids(&document).len(), marks(&document)), (3, 3));
        assert!(ids(&document).iter().all(|id| !own.contains(id)));

        // In another document, they come along.
        let clip = document.copy_sections(&[2]);
        let style = document.styles().default_paragraph();
        assert!(clip.uses_style(style));
        let mut other = Document::new_word_processing();
        other
            .transact("Paste", |edit| edit.paste_sections(1, &clip))
            .unwrap();
        assert_eq!((ids(&other).len(), marks(&other)), (3, 3));
    }

    #[test]
    fn est_20_pages_captured_by_name_are_inserted_again() {
        let mut document = three();
        document
            .transact("Capture", |edit| edit.capture_pages("Second", &[1]))
            .unwrap();
        assert_eq!(document.captured_pages().len(), 1);
        // Capturing under the same name replaces them, where they were.
        document
            .transact("Capture", |edit| {
                edit.capture_pages("Other", &[2])?;
                edit.capture_pages("Second", &[0])
            })
            .unwrap();
        let names: Vec<&str> = document.captured_pages().iter().map(|c| &*c.name).collect();
        assert_eq!(names, ["Second", "Other"]);
        document
            .transact("Insert", |edit| {
                edit.insert_captured_pages("Other", 0)?;
                edit.insert_captured_pages("Nothing", 0).map(drop)
            })
            .unwrap();
        assert_eq!(texts(&document), ["C", "A", "B", "C"]);
        document
            .transact("Delete", |edit| edit.remove_captured_pages("Second"))
            .unwrap();
        assert_eq!(document.captured_pages().len(), 1);
        // Restyled, as from another document.
        let clip = document.copy_sections(&[0]);
        let style = document.styles().default_paragraph();
        let same = clip.restyled(&|id| id);
        assert_eq!(same, clip);
        assert!(clip.first_paragraphs().all(|p| p.style() == style));
    }

    /// EST-20, D-275: the pages captured have no tracked change and no
    /// comment, which stay with the text they are on.
    #[test]
    fn est_20_pages_captured_leave_changes_and_comments_out() {
        let mut document = three();
        document
            .transact("Set up", |edit| {
                let second = edit.document().body().get(1).unwrap().id();
                let at = edit.insert_text(Position::new(second, 1), " and gone")?;
                let comment = crate::Comment {
                    id: edit.new_id(),
                    author: "Ana".into(),
                    date: None,
                    text: "A comment".into(),
                    replies: [].into(),
                    surface: None,
                };
                edit.add_comment(Position::new(second, 0), at, comment)?;
                edit.set_text_settings(crate::TextSettings {
                    tracking: crate::Tracking::On,
                    ..edit.document().text_settings().clone()
                })
            })
            .unwrap();
        let mut editor = crate::Editor::new(document);
        editor
            .edit("Delete", |edit| {
                // The end of the second section, then all of the third.
                let body = edit.document().body();
                let (second, third) = (body.get(1).unwrap().id(), body.get(2).unwrap().id());
                edit.delete(Position::new(second, 1), Position::new(third, 1))?;
                edit.capture_pages("Second", &[1])?;
                // The section that the deletion takes has no pages to capture.
                edit.capture_pages("Third", &[2])
            })
            .unwrap();
        let mut document = editor.into_document();
        assert_eq!(document.captured_pages().len(), 1);
        assert_eq!(document.changes().iter().count(), 1);
        document
            .transact("Insert", |edit| {
                edit.insert_captured_pages("Second", 3).map(drop)
            })
            .unwrap();
        assert_eq!(texts(&document), ["A", "B and gone", "C", "B"]);
        let inserted = document.body().get(3).unwrap();
        let marked = |run: &Run| run.attrs.change.is_some() || run.attrs.comments.is_some();
        assert!(!inserted.runs().any(marked));
        // In a file, they are a document of their own, with an empty first
        // section and nothing else of the one they were captured in.
        let captured = &document.captured_pages()[0];
        let alone = captured.document(&document, |_| Vec::new()).unwrap();
        assert_eq!(texts(&alone), ["", "B"]);
        assert_eq!(alone.metadata().title, "Second");
        assert!(alone.changes().iter().next().is_none());
    }
}
