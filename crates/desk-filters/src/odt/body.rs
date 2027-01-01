// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The body of a text document of ODF: its paragraphs, its sections and
//! the pages they are on.

use std::sync::Arc;

use desk_model::{
    Document, Field, Layout, Length, NodeId, NumberFormat, Op, PageSetup, Paragraph, Section,
    Start, TocEntry,
};
use desk_odf as odf;

use super::changes::Events;
use super::fields::{number_format, toc_scope};
use super::formats::length;
use super::lists::ListRestarts;
use super::source::Source;
use super::text::{Marks, Reader};
use super::tracked::TakenIds;
use crate::FilterError;
use crate::sections;

thread_local! {
    /// How many sections of the document read now were left without the
    /// headers and footers of their master pages, for the log.
    pub(super) static MASTERS_LEFT_OUT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts what the sections of a document copy of its master pages, as each
/// has headers, footers and objects of its own in Desk (S-031). The first
/// section with a master page costs nothing: the file held it.
struct MasterCopies<'a> {
    seen: std::collections::HashSet<&'a str>,
    left: usize,
}

impl<'a> MasterCopies<'a> {
    fn new() -> Self {
        Self {
            seen: std::collections::HashSet::new(),
            left: odf::MAX_MASTER_BYTES,
        }
    }

    /// Whether another section may have a master page. One that may not
    /// keeps the headers and footers of the section before.
    fn take(&mut self, name: &'a str, page: &odf::MasterPage) -> bool {
        let first = self.seen.insert(name);
        let cost = if first { 0 } else { page.weight.0 };
        let fits = cost <= self.left;
        if fits {
            self.left -= cost;
        } else {
            MASTERS_LEFT_OUT.set(MASTERS_LEFT_OUT.get() + 1);
        }
        fits
    }
}

/// The break before a paragraph and the number that its page starts at, from
/// its automatic style or that of the table in its place.
fn own_break(source: &Source<'_>, paragraph: &odf::Paragraph) -> (Option<odf::Break>, Option<u32>) {
    let style = paragraph.starting_style();
    let style = style.and_then(|(family, name)| source.automatic(family, name));
    let Some(style) = style else {
        return (None, None);
    };
    let (own, table) = (&style.properties.paragraph, &style.properties.table);
    (
        own.break_before.or(table.break_before),
        own.page_number.or(table.page_number).flatten(),
    )
}

/// The master page that an ODF paragraph of the body starts, with its name.
fn master_of<'f>(
    source: &Source<'f>,
    paragraph: &odf::Paragraph,
) -> Option<(&'f str, &'f odf::MasterPage)> {
    let (family, style) = paragraph.starting_style()?;
    let name = odf::master_page_of(style, |name| source.style(family, name))?;
    Some((name, source.master_page(name)?))
}

/// Whether Desk wrote the section that starts at a paragraph, which says
/// whether its first and its left pages are different.
fn of_desk(source: &Source<'_>, paragraph: &odf::Paragraph) -> bool {
    let style = paragraph.section.as_deref();
    let style = style.and_then(|name| source.section_style(name));
    style.is_some_and(|style| sections::section(style, None).is_some())
}

/// The layout outside any section: the columns of the pages.
fn page_layout(source: &odf::TextDocument, setup: &PageSetup) -> Layout {
    Layout {
        columns: source
            .page_layout
            .columns
            .as_ref()
            .map_or(desk_model::Columns::ONE, |c| {
                let width = setup.width - setup.margin_left - setup.margin_right;
                let mode = source.page_layout.writing_mode.as_deref();
                let mode = mode.and_then(odf::WritingMode::parse);
                sections::ordered(sections::columns(c, width.to_pt()), mode)
            }),
        ..Layout::default()
    }
}

/// The number that the pages start at from a paragraph, from its own style.
fn first_number(source: &Source<'_>, paragraph: &odf::Paragraph) -> Option<u32> {
    own_break(source, paragraph).1
}

/// The section of a paragraph that only numbers its pages again.
fn restart(first_number: Option<u32>, layout: Layout) -> Option<Start> {
    let section = Section {
        first_number: Some(first_number?),
        ..Section::default()
    };
    Some(Start::Section(section, layout))
}

/// The section or the layout that the sections of ODF start at a paragraph:
/// that of the pages again where one ends.
fn written_start(
    source: &Source<'_>,
    paragraph: &odf::Paragraph,
    setup: &PageSetup,
) -> Option<Start> {
    let number = first_number(source, paragraph);
    let plain = |layout| restart(number, layout).unwrap_or(Start::Layout(layout));
    match paragraph.section.as_deref()? {
        "" => Some(plain(page_layout(source, setup))),
        name => source.section_style(name).map(|style| {
            let layout = sections::layout(style, setup);
            match sections::section(style, number) {
                Some(section) => Start::Section(section, layout),
                None => plain(layout),
            }
        }),
    }
}

/// How a section numbers its pages: as its master page does when it does
/// not say (W094).
fn numbered(section: Section, of_master: NumberFormat) -> Section {
    Section {
        number_format: match section.number_format {
            NumberFormat::Decimal => of_master,
            own => own,
        },
        ..section
    }
}

/// How a master page numbers its pages.
fn format_of(source: &Source<'_>, master: &str) -> NumberFormat {
    let page = source.master_page(master);
    page.map(|page| number_format(page.num_format.as_deref()))
        .unwrap_or_default()
}

/// The section of a paragraph that starts a master page, whose pages it
/// numbers in `format`: that of `start`, or one of its own with the layout
/// `layout`.
fn in_master(
    start: Option<Start>,
    format: NumberFormat,
    own_margins: bool,
    first_number: Option<u32>,
    layout: Layout,
) -> Start {
    let (section, layout) = match start {
        Some(Start::Section(section, layout)) => (numbered(section, format), layout),
        other => {
            let section = Section {
                first_number,
                number_format: format,
                ..Section::default()
            };
            (section, other.map_or(layout, |start| *start.layout()))
        }
    };
    let section = Section {
        own_margins,
        ..section
    };
    Start::Section(section, layout)
}

/// The start of a section at a paragraph that a deletion took. A master page
/// of its own gives it its headers and footers, which come with those of the
/// body (B-076).
fn taken_start(
    source: &Source<'_>,
    paragraph: &odf::Paragraph,
    setup: &PageSetup,
) -> Option<Start> {
    let start = written_start(source, paragraph, setup);
    match taken_master(source, paragraph) {
        Some(master) => {
            let layout = page_layout(source, setup);
            let format = format_of(source, master);
            let number = first_number(source, paragraph);
            Some(in_master(start, format, true, number, layout))
        }
        None => start,
    }
}

/// The master page with the headers and footers of the section that starts
/// at a paragraph a deletion took.
fn taken_master<'f>(source: &Source<'f>, paragraph: &odf::Paragraph) -> Option<&'f str> {
    let section = paragraph.section.as_deref()?;
    (!section.is_empty())
        .then(|| master_of(source, paragraph))
        .flatten()
        .filter(|(_, page)| !page.match_previous)
        .map(|(name, _)| name)
}

/// A paragraph with its id and what it starts: its entry of a table of
/// contents and its section.
pub(super) fn placed(
    source: &Source<'_>,
    written: &odf::Paragraph,
    read: Paragraph,
    id: NodeId,
    start: Option<Start>,
) -> Result<Paragraph, FilterError> {
    let mut attrs = read.attrs().clone();
    if written.toc {
        let target = read.runs().find_map(|r| match &r.attrs.field {
            Some(Some(Field::PageOf { paragraph })) => Some(*paragraph),
            _ => None,
        });
        attrs.toc_entry = Some(Some(TocEntry {
            target,
            scope: toc_scope(source, written.toc_scope.as_deref()),
        }));
    }
    if written.style.is_none() {
        // A line that a table is has the break in the style of the table.
        let (before, _) = own_break(source, written);
        attrs.page_break_before = (before == Some(odf::Break::Page)).then_some(true);
        attrs.column_break_before = (before == Some(odf::Break::Column)).then_some(true);
    }
    if let Some(start) = start {
        if matches!(start, Start::Section(..)) {
            // The break of a section is part of it.
            attrs.page_break_before = None;
        }
        attrs.start = Some(Some(Arc::new(start)));
    }
    let runs: Vec<_> = read.runs().cloned().collect();
    Ok(Paragraph::from_runs(id, read.style(), attrs, runs)?)
}

/// A paragraph that a deletion took, with what it starts (B-068).
pub(super) fn placed_taken(
    source: &Source<'_>,
    document: &Document,
    written: &odf::Paragraph,
    read: Paragraph,
    id: NodeId,
) -> Result<Paragraph, FilterError> {
    let start = taken_start(source, written, document.page_setup());
    placed(source, written, read, id, start)
}

/// The master page of the first section: the one its first paragraph names,
/// when it names one, for its background (W098) and the format of its page
/// numbers (W094).
pub(super) fn first_master<'f>(source: &Source<'f>) -> &'f odf::MasterPage {
    let first = source.document.body.first();
    first
        .and_then(|paragraph| master_of(source, paragraph))
        .map_or(&source.document.master, |(_, page)| page)
}

/// The paper of a document, its margins and where its headers and footers
/// go.
fn page_setup(source: &Source<'_>) -> PageSetup {
    let page = &source.page_layout;
    let mut setup = PageSetup::default();
    let set = |field: &mut Length, value: Option<odf::Length>| {
        if let Some(value) = value.filter(|v| v.0 >= 0.0) {
            *field = length(value);
        }
    };
    set(&mut setup.width, page.width);
    set(&mut setup.height, page.height);
    set(&mut setup.margin_top, page.margin_top);
    set(&mut setup.margin_bottom, page.margin_bottom);
    set(&mut setup.margin_left, page.margin_left);
    set(&mut setup.margin_right, page.margin_right);
    setup.facing_pages = page.mirrored == Some(true);
    // Text from top to bottom, whichever way its lines go (W071).
    setup.vertical = page
        .writing_mode
        .as_deref()
        .is_some_and(|m| m.starts_with("tb"));
    // The margin of ODF is above the header, and the body starts below
    // it (EST-12).
    let shown = |part: &Option<odf::HeaderFooter>| part.as_ref().is_some_and(|p| p.display);
    setup.headers = shown(&source.master.header);
    setup.footers = shown(&source.master.footer);
    let size = |style: &odf::HeaderFooterStyle| {
        length(style.min_height.unwrap_or_default()) + length(style.spacing.unwrap_or_default())
    };
    if setup.headers
        && let Some(style) = &page.header
    {
        setup.header_margin = setup.margin_top;
        setup.margin_top = setup.margin_top + size(style);
    }
    if setup.footers
        && let Some(style) = &page.footer
    {
        setup.footer_margin = setup.margin_bottom;
        setup.margin_bottom = setup.margin_bottom + size(style);
    }
    // Where a header or footer that is off would go, which Desk keeps.
    let kept = |value: &Option<String>| value.as_deref().and_then(odf::Length::parse).map(length);
    if !setup.headers
        && let Some(margin) = kept(&source.text_settings.header_margin)
    {
        setup.header_margin = margin;
    }
    if !setup.footers
        && let Some(margin) = kept(&source.text_settings.footer_margin)
    {
        setup.footer_margin = margin;
    }
    setup.layout = page_layout(source, &setup);
    setup.section.number_format = number_format(first_master(source).num_format.as_deref());
    setup
}

/// The master page of a section.
pub(super) struct SectionMaster<'f> {
    /// The paragraph that starts the section, none for the first one.
    pub(super) section: Option<NodeId>,
    pub(super) page: &'f odf::MasterPage,
    /// Whether the section is of another program, whose first and left
    /// pages are different when the master page has headers or footers for
    /// them.
    pub(super) other: bool,
}

/// What the body of a document says of the rest of it.
pub(super) struct Body {
    /// The pages, with the first section and its layout.
    pub(super) setup: PageSetup,
    /// The sections with headers and footers of their own, by the paragraph
    /// that starts each, with the names of their master pages (EST-16) and
    /// whether another program made it.
    own_masters: Vec<(NodeId, String, bool)>,
    /// Those that start at a paragraph a deletion took (B-076).
    pub(super) taken_masters: Vec<(NodeId, String)>,
    /// Every section with a master page, for its background (W098).
    pub(super) section_pages: Vec<(NodeId, String)>,
    /// Where the comments and the tracked changes start and end, in order
    /// (W149, W148).
    pub(super) events: Events,
    /// The paragraphs that page references name.
    pub(super) marks: Marks,
    /// The ids of the paragraphs that deletions took.
    pub(super) taken_ids: TakenIds,
}

impl Body {
    /// The master pages with the headers, the footers and the objects of
    /// the sections, the first one's first.
    pub(super) fn masters<'f>(&self, source: &Source<'f>) -> Vec<SectionMaster<'f>> {
        let part = |id: &NodeId, name: &str, other| {
            Some(SectionMaster {
                section: Some(*id),
                page: source.master_page(name)?,
                other,
            })
        };
        let own = self.own_masters.iter();
        let taken = self.taken_masters.iter();
        let first = source.document.body.first();
        std::iter::once(SectionMaster {
            section: None,
            page: &source.document.master,
            other: !first.is_some_and(|paragraph| of_desk(source, paragraph)),
        })
        .chain(own.filter_map(|(id, name, other)| part(id, name, *other)))
        .chain(taken.filter_map(|(id, name)| part(id, name, false)))
        .collect()
    }
}

/// The sections of the body while it is read.
struct Sections<'a, 'f> {
    source: &'a Source<'f>,
    body: &'a mut Body,
    copies: MasterCopies<'f>,
    /// How the master page in effect numbers its pages (W094).
    format: NumberFormat,
    layout: Layout,
}

impl Sections<'_, '_> {
    /// The section or the layout that starts at a paragraph, the one of
    /// `index`, whose id is `id`.
    fn start(&mut self, index: usize, paragraph: &odf::Paragraph, id: NodeId) -> Option<Start> {
        let source = self.source;
        let (before, number) = own_break(source, paragraph);
        // A master page other than the one of the first section gives the
        // section headers and footers of its own (EST-16).
        let master = (index > 0).then(|| master_of(source, paragraph)).flatten();
        let breaks = master.is_some() || before == Some(odf::Break::Page);
        let start = match &paragraph.section {
            Some(_) => written_start(source, paragraph, &self.body.setup),
            // A page that numbers its pages again starts a section.
            None if breaks || index == 0 => restart(number, self.layout),
            None => None,
        };
        let start = match (master, start) {
            (Some((name, page)), start) => {
                // One that only gives the section its background keeps
                // the headers and footers of the section before (W098).
                let own = !page.match_previous && self.copies.take(name, page);
                let other = !of_desk(source, paragraph);
                if own {
                    self.body.own_masters.push((id, name.to_owned(), other));
                }
                self.body.section_pages.push((id, name.to_owned()));
                self.format = format_of(source, name);
                let start = in_master(start, self.format, own, number, self.layout);
                Some(match start {
                    Start::Section(section, layout) if own && other => {
                        let (first_page_different, left_right_different) = page.varies();
                        let section = Section {
                            first_page_different,
                            left_right_different,
                            ..section
                        };
                        Start::Section(section, layout)
                    }
                    start => start,
                })
            }
            // It goes on in the master page before.
            (None, Some(Start::Section(section, layout))) => {
                Some(Start::Section(numbered(section, self.format), layout))
            }
            (None, start) => start,
        };
        if let Some(start) = &start {
            self.layout = *start.layout();
        }
        start
    }
}

/// Reads the body in a new document, in place of its empty paragraph.
pub(super) fn import_body(
    reader: &Reader<'_, '_>,
    document: &mut Document,
) -> Result<Body, FilterError> {
    let source = reader.source;
    let setup = page_setup(source);
    let mut body = Body {
        setup,
        own_masters: Vec::new(),
        taken_masters: Vec::new(),
        section_pages: Vec::new(),
        events: Events::new(),
        marks: Marks::new(),
        taken_ids: TakenIds::new(),
    };
    let first = document.body().iter().next().map(Paragraph::id);
    // The ids of the paragraphs, ahead, for the page references to them.
    let ids: Vec<NodeId> = source.body.iter().map(|_| document.new_id()).collect();
    for (paragraph, id) in source.body.iter().zip(&ids) {
        for mark in &paragraph.marks {
            body.marks.entry(mark.clone()).or_insert(*id);
        }
    }
    // Those of the paragraphs that deletions took, which keep their
    // bookmarks (B-068).
    let mut copies = MasterCopies::new();
    for region in &source.tracked_changes {
        for (i, paragraph) in region.deleted.iter().enumerate() {
            let id = document.new_id();
            body.taken_ids.insert((region.id.clone(), i), id);
            if let Some(name) = taken_master(source, paragraph)
                && source
                    .master_page(name)
                    .is_some_and(|page| copies.take(name, page))
            {
                body.taken_masters.push((id, name.to_owned()));
            }
            for mark in &paragraph.marks {
                body.marks.entry(mark.clone()).or_insert(id);
            }
        }
    }
    let marks = std::mem::take(&mut body.marks);
    let reader = Reader {
        marks: Some(&marks),
        ..*reader
    };
    let mut sections = Sections {
        source,
        body: &mut body,
        copies,
        format: setup.section.number_format,
        layout: setup.layout,
    };
    let mut restarts = ListRestarts::default();
    for (index, (paragraph, &id)) in source.body.iter().zip(&ids).enumerate() {
        let mut found = Vec::new();
        let read = reader.paragraph(document, paragraph, &mut restarts, Some(&mut found))?;
        let mut start = sections.start(index, paragraph, id);
        let body = &mut *sections.body;
        body.events
            .extend(found.into_iter().map(|(at, field)| (id, at, field)));
        if index == 0
            && let Some(start) = start.take()
        {
            // The first section is that of the pages.
            body.setup.layout = *start.layout();
            if let Start::Section(section, _) = start {
                body.setup.section = section;
            }
        }
        document.apply(Op::InsertParagraph {
            index: index + 1,
            paragraph: placed(source, paragraph, read, id, start)?,
        })?;
    }
    if let Some(first) = first.filter(|_| !source.body.is_empty()) {
        document.apply(Op::RemoveParagraph { paragraph: first })?;
    }
    body.marks = marks;
    Ok(body)
}
