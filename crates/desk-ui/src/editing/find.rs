// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Find and Replace, and the counts of the text (TXT-09, DOC-20).
//!
//! A search goes through all that a document shows (W153, T173, S163): the
//! body, and then page by page, sheet by sheet or slide by slide the
//! headers, notes, text boxes and captions, the tables, the titles of the
//! charts, the presenter notes and the comments. A cell matches by the text that it shows, and
//! not by its formula, and Replace passes over what cannot be typed in: a
//! cell with a formula, a value that does not show whole, a locked object,
//! and a comment, whose words are those of its author (D-175).

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use desk_layout::PlacedObject;
use desk_model::chart::ChartTitle;
use desk_model::table::{Content, parse_input, share_work};
use desk_model::{Document, NodeId, Object, ObjectKind, Query, Story, StyleId, Table};

use crate::i18n::tr;
use crate::text_nav::{self, Selection, Spot};

use super::{TextEditor, Unit, stories};

/// What a search found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Match {
    /// A piece of the body, of a header, a footer, a note, a text box, a
    /// shape or a caption.
    Text(desk_model::Found),
    /// A piece of the text that a cell shows.
    Cell {
        /// The table.
        table: NodeId,
        /// The row and the column of the cell.
        cell: (u32, u32),
        /// The range in the text that the cell shows, in bytes.
        range: Range<usize>,
    },
    /// A piece of a title that a chart shows.
    Chart {
        /// The chart.
        chart: NodeId,
        /// Which of its titles.
        title: ChartTitle,
        /// The range in it, in bytes.
        range: Range<usize>,
    },
    /// A piece of the presenter notes of a slide.
    Notes {
        /// The slide, from 0.
        slide: usize,
        /// The range in the notes, in bytes.
        range: Range<usize>,
    },
    /// A piece of a comment.
    Comment {
        /// The comment.
        id: NodeId,
        /// Which text of its thread: 0 for its own, or a reply from 1.
        part: usize,
        /// The range in that text, in bytes.
        range: Range<usize>,
    },
}

/// A place in the order of a search: where the text is among those
/// searched, the body first; its paragraph, cell or reply; and the offset.
pub type Place = (usize, usize, usize);

/// The ranges found in the cells of a table, by row and column.
type CellRanges = BTreeMap<(u32, u32), Vec<Range<usize>>>;

/// What a search found, and where it starts and ends in the order of the
/// search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    /// What it found.
    pub what: Match,
    /// The page, the sheet or the slide it is on, from 0; none in the body,
    /// where `page_of` finds it, and for a comment that no page shows.
    pub page: Option<usize>,
    /// Where it starts.
    pub start: Place,
    /// Where it ends.
    pub end: Place,
}

/// A text, or several, that a search goes through after the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holder {
    Story(Story),
    Table(NodeId),
    Chart(NodeId),
    Notes(usize),
    Comment(NodeId),
}

/// The tables and the charts of a placed object: itself, or those inside it.
fn held_in(placed: &PlacedObject) -> Vec<Holder> {
    let own = match placed.object.kind {
        ObjectKind::Table(_) => Some(Holder::Table(placed.object.id)),
        ObjectKind::Chart(_) => Some(Holder::Chart(placed.object.id)),
        _ => None,
    };
    let inside = placed.children.iter().chain(&placed.inline);
    own.into_iter().chain(inside.flat_map(held_in)).collect()
}

/// A text with some of its pieces, in order, replaced.
fn replaced(text: &str, ranges: &[Range<usize>], with: &str) -> String {
    let mut out = text.to_owned();
    for range in ranges.iter().rev() {
        out.replace_range(range.clone(), with);
    }
    out
}

/// What the cells of a table show, by row and column.
fn shown_cells(document: &Document, table: &Table) -> Vec<((u32, u32), String)> {
    let locale = &document.locale();
    let values = document.table_values(table, desk_model::table::now(), locale);
    let cells = (0..table.rows()).flat_map(|r| (0..table.cols()).map(move |c| (r, c)));
    cells
        // A cell that the array of a formula fills shows its value too.
        .filter(|&(r, c)| {
            let empty = table.cell(r, c).content.is_empty();
            (!empty || *values.get(r, c) != desk_model::table::Value::Empty)
                && !table.is_covered(r, c)
                && !table.cell(r, c).format.draws(values.get(r, c))
        })
        .map(|(r, c)| ((r, c), table.shown(&values, r, c, locale).text))
        .collect()
}

/// Types in a cell what it shows with pieces of it replaced, and keeps its
/// link.
fn replace_in_cell(
    table: &mut Table,
    (row, col): (u32, u32),
    text: &str,
    locale: &desk_model::table::Locale,
) {
    let link = table.cell(row, col).linked().cloned();
    table.type_text(row, col, text, locale);
    table.cell_mut(row, col).link = link;
}

impl TextEditor {
    /// The word at the cursor or the start of the selection, when there is
    /// one: what Never Hyphenate takes.
    pub fn word_at_cursor(&self) -> Option<String> {
        let state = self.state.borrow();
        let document = state.editor.document();
        let (start, _) = state.selection.ordered();
        let text = document.body().get(start.paragraph)?.text();
        desk_lang::words(&text)
            .into_iter()
            .find(|r| r.start <= start.offset && start.offset <= r.end)
            .map(|r| text[r].to_owned())
    }

    /// The text that the Writing Tools look up (INT-20): the selection,
    /// or the word at the cursor.
    pub fn lookup_text(&self) -> String {
        let selection = self.selection();
        if !selection.is_empty() {
            return self.selected_text();
        }
        let word = self.unit_at(selection.focus, Unit::Word);
        let (start, end) = word.ordered();
        let state = self.state.borrow();
        state
            .editor
            .document()
            .body()
            .get(start.paragraph)
            .filter(|_| start.paragraph == end.paragraph)
            .and_then(|p| p.text().get(start.offset..end.offset).map(str::to_owned))
            .unwrap_or_default()
            .trim()
            .to_owned()
    }

    /// The counts of the document, and of the selection when there is
    /// one (INT-20).
    pub fn statistics(&self) -> (desk_model::Statistics, Option<desk_model::Statistics>) {
        let all = self.state.borrow().editor.document().statistics();
        (all, self.selection_statistics())
    }

    /// The counts of the text selected, when there is some (DOC-20).
    pub fn selection_statistics(&self) -> Option<desk_model::Statistics> {
        let state = self.state.borrow();
        let document = state.editor.document();
        let (start, end) = state.selection.ordered();
        (start != end)
            .then(|| {
                document
                    .statistics_between(start.position(document)?, end.position(document)?)
                    .ok()
            })
            .flatten()
    }

    /// The lines of the document, and of the selection when there is one
    /// (DOC-20).
    pub fn line_counts(&self) -> (usize, Option<usize>) {
        let state = self.state.borrow();
        let (start, end) = state.selection.ordered();
        let selected = (start != end).then(|| {
            state
                .layout
                .lines_between((start.paragraph, start.offset), (end.paragraph, end.offset))
        });
        (state.layout.line_count(), selected)
    }

    /// What a search goes through after the body, with the page of each, in
    /// the order of the pages.
    fn holders(&self) -> Vec<(Holder, usize)> {
        let comments = self.comments_in_order();
        let state = self.state.borrow();
        let layout = Self::main_layout(&state);
        let mut out: Vec<(Holder, usize)> = stories::story_pages(layout)
            .into_iter()
            .map(|(story, page)| (Holder::Story(story), page))
            .collect();
        for (index, page) in layout.pages.iter().enumerate() {
            for held in page.objects.iter().flat_map(held_in) {
                // A table goes on over several pages.
                if !out.iter().any(|(holder, _)| *holder == held) {
                    out.push((held, index));
                }
            }
        }
        let slides = Self::main_document(&state).slides();
        let slides = slides.map_or(0, |slides| slides.len());
        out.extend((0..slides).map(|slide| (Holder::Notes(slide), slide)));
        let page = |page: Option<usize>| page.unwrap_or(usize::MAX);
        out.extend(
            comments
                .iter()
                .map(|c| (Holder::Comment(c.id), page(c.page))),
        );
        out.sort_by_key(|(_, page)| *page);
        out
    }

    /// Everything that a search finds in the document, in order (TXT-12,
    /// TXT-13).
    pub fn find(&self, query: &Query) -> Vec<Hit> {
        let mut out = Vec::new();
        if query.text.is_empty() {
            return out;
        }
        let mut add = |(rank, page): (usize, Option<usize>), index, range: Range<usize>, what| {
            out.push(Hit {
                what,
                page,
                start: (rank, index, range.start),
                end: (rank, index, range.end),
            });
        };
        let holders = self.holders();
        let state = self.state.borrow();
        let document = Self::main_document(&state);
        for found in document.find(query) {
            add(
                (0, None),
                found.index,
                found.range.clone(),
                Match::Text(found),
            );
        }
        // The tables may read one another: each is computed once.
        let _work = share_work();
        for (rank, (holder, page)) in (1..).zip(holders) {
            let on = (rank, Some(page).filter(|page| *page != usize::MAX));
            match holder {
                Holder::Story(story) => {
                    for found in document.find_in_story(query, story) {
                        add(on, found.index, found.range.clone(), Match::Text(found));
                    }
                }
                Holder::Table(table) => {
                    let object = document.objects().get(table);
                    let Some(ObjectKind::Table(cells)) = object.map(|o| &o.kind) else {
                        continue;
                    };
                    for (cell, text) in shown_cells(document, cells) {
                        let index = (cell.0 * cells.cols() + cell.1) as usize;
                        for range in query.matches_in(&text) {
                            add(on, index, range.clone(), Match::Cell { table, cell, range });
                        }
                    }
                }
                Holder::Chart(id) => {
                    let object = document.objects().get(id);
                    let Some(ObjectKind::Chart(chart)) = object.map(|o| &o.kind) else {
                        continue;
                    };
                    for (index, title) in ChartTitle::ALL.into_iter().enumerate() {
                        let text = chart.title_of(title).unwrap_or_default();
                        for range in query.matches_in(text) {
                            let what = Match::Chart {
                                chart: id,
                                title,
                                range: range.clone(),
                            };
                            add(on, index, range, what);
                        }
                    }
                }
                Holder::Notes(slide) => {
                    let notes = u32::try_from(slide).ok().and_then(|s| document.slide(s));
                    for range in notes.map_or(Vec::new(), |s| query.matches_in(&s.notes)) {
                        add(on, 0, range.clone(), Match::Notes { slide, range });
                    }
                }
                Holder::Comment(id) => {
                    let Some(comment) = document.comments().get(id) else {
                        continue;
                    };
                    let replies = comment.replies.iter().map(|r| &r.text);
                    for (part, text) in std::iter::once(&comment.text).chain(replies).enumerate() {
                        for range in query.matches_in(text) {
                            add(on, part, range.clone(), Match::Comment { id, part, range });
                        }
                    }
                }
            }
        }
        out
    }

    /// The text that a match is in: its paragraph, or what its cell shows.
    pub fn text_of(&self, found: &Match) -> String {
        let state = self.state.borrow();
        let document = Self::main_document(&state);
        let text = match found {
            Match::Text(found) => match found.story {
                None => document.body().get(found.index).map(|p| p.text()),
                Some(story) => {
                    let paragraphs = document.story_paragraphs(story);
                    paragraphs.get(found.index).map(|p| p.text())
                }
            },
            Match::Cell { table, cell, .. } => match document.objects().get(*table) {
                Some(Object {
                    kind: ObjectKind::Table(table),
                    ..
                }) => {
                    let values =
                        document.table_values(table, desk_model::table::now(), &document.locale());
                    Some(
                        table
                            .shown(&values, cell.0, cell.1, &document.locale())
                            .text,
                    )
                }
                _ => None,
            },
            Match::Chart { chart, title, .. } => {
                match document.objects().get(*chart).map(|o| &o.kind) {
                    Some(ObjectKind::Chart(chart)) => chart.title_of(*title).map(str::to_owned),
                    _ => None,
                }
            }
            Match::Notes { slide, .. } => {
                let slide = u32::try_from(*slide).ok().and_then(|s| document.slide(s));
                slide.map(|s| s.notes.clone())
            }
            Match::Comment { id, part, .. } => {
                document.comments().get(*id).and_then(|c| match part {
                    0 => Some(c.text.to_string()),
                    _ => c.replies.get(part - 1).map(|r| r.text.to_string()),
                })
            }
        };
        text.unwrap_or_default()
    }

    /// What a match outside the text of the page is in: a cell of a table,
    /// a title of a chart, the presenter notes or a comment.
    pub fn holder_name(&self, found: &Match) -> Option<String> {
        let state = self.state.borrow();
        let document = Self::main_document(&state);
        match found {
            Match::Text(_) => None,
            Match::Cell { table, cell, .. } => {
                let object = document.objects().get(*table).map(|o| &o.kind);
                let name = match object {
                    Some(ObjectKind::Table(table)) if table.options.show_name => {
                        table.name.as_str()
                    }
                    _ => "",
                };
                let holder = if name.is_empty() {
                    tr("Table, cell {cell}")
                } else {
                    tr("Table “{name}”, cell {cell}").replace("{name}", name)
                };
                Some(holder.replace("{cell}", &super::tables::cell_name(cell.0, cell.1)))
            }
            Match::Chart { title, .. } => Some(match title {
                ChartTitle::Chart => tr("Chart, title"),
                _ => tr("Chart, axis title"),
            }),
            Match::Notes { .. } => Some(tr("Presenter Notes")),
            Match::Comment { id, part, .. } => {
                let comment = document.comments().get(*id)?;
                let reply = part.checked_sub(1).and_then(|at| comment.replies.get(at));
                let author = reply.map_or(&comment.author, |reply| &reply.author);
                Some(tr("Comment by {author}").replace("{author}", author))
            }
        }
    }

    /// The headers, footers, notes, text boxes and shapes with text that
    /// the pages show.
    pub fn all_stories(&self) -> Vec<Story> {
        stories::story_pages(Self::main_layout(&self.state.borrow()))
            .into_iter()
            .map(|(story, _)| story)
            .collect()
    }

    /// Whether any text uses a style: in the body, or in a header, a
    /// footer, a note, a text box or a shape, or a title or a caption, one
    /// turned off too (STY-09).
    pub fn style_used(&self, style: StyleId) -> bool {
        let stories = self.all_stories();
        let state = self.state.borrow();
        let document = Self::main_document(&state);
        !document.style_uses(style).is_empty()
            || stories.iter().any(|&story| {
                !document
                    .with_body(document.story_paragraphs(story))
                    .style_uses(style)
                    .is_empty()
            })
            || document.objects().use_style(style)
    }

    /// Where the next search starts from: what the last one found, while it
    /// is selected, or else the selection, or the start of the sheet or the
    /// slide in use with no text or cell selected.
    pub fn search_place(&self) -> (Place, Place) {
        let found = self.state.borrow().found;
        if let Some((slide, start, end)) = found
            && slide.is_none_or(|slide| slide == self.current_slide())
        {
            return (start, end);
        }
        let holders = self.holders();
        let rank = |holder: Holder| {
            let at = holders.iter().position(|(h, _)| *h == holder);
            at.map_or(usize::MAX, |at| at + 1)
        };
        let (start, end) = self.selection().ordered();
        let text = |rank| {
            (
                (rank, start.paragraph, start.offset),
                (rank, end.paragraph, end.offset),
            )
        };
        if let Some((cells, (table, area))) = self.shown_cells().zip(self.table_shown(true)) {
            let cell = (area.row * table.cols() + area.col) as usize;
            let place = (rank(Holder::Table(cells.id)), cell, 0);
            return (place, place);
        }
        if let Some(story) = self.story() {
            return text(rank(Holder::Story(story)));
        }
        if self.is_page_layout() {
            let page = self.cursor_page().unwrap_or(0);
            let first = holders.iter().position(|(_, on)| *on >= page);
            let place = (first.unwrap_or(holders.len()) + 1, 0, 0);
            return (place, place);
        }
        text(0)
    }

    /// Selects what a search found, and shows it: the text in the header,
    /// footer, note or text box it is in, the cell, the chart, the text of
    /// the comment, or the slide of the notes.
    pub fn select_found(&self, hit: &Hit) {
        match &hit.what {
            Match::Text(found) => {
                self.go_to_story(found.story);
                self.state.borrow_mut().typing = false;
                self.select(Selection {
                    anchor: Spot::new(found.index, found.range.start),
                    focus: Spot::new(found.index, found.range.end),
                });
            }
            Match::Cell { table, cell, .. } => {
                self.leave_story(None);
                self.select_objects(vec![*table]);
                self.select_cell(*table, *cell);
                self.show_in_sight(*table, Some(*cell));
            }
            Match::Chart { chart, .. } => {
                self.leave_story(None);
                self.select_objects(vec![*chart]);
                self.show_in_sight(*chart, None);
            }
            Match::Notes { slide, .. } => self.go_to_page(*slide),
            Match::Comment { id, .. } => {
                self.select_comment(*id);
            }
        }
        self.keep_found(&hit.what, hit.start, hit.end);
        let callbacks = self.state.borrow().on_found.clone();
        for callback in callbacks {
            callback(&hit.what);
        }
    }

    /// Keeps where the last search found something, until the selection
    /// changes, or another slide shows when it is in the notes of one.
    fn keep_found(&self, found: &Match, start: Place, end: Place) {
        let slide = match found {
            Match::Notes { slide, .. } => Some(*slide),
            _ => None,
        };
        self.state.borrow_mut().found = Some((slide, start, end));
    }

    /// Calls `f` with what a search found, when it is shown: the window
    /// shows the presenter notes and the comments.
    pub fn connect_found(&self, f: impl Fn(&Match) + 'static) {
        self.state.borrow_mut().on_found.push(std::rc::Rc::new(f));
    }

    /// What Use Selection for Find takes: the text selected, or what the
    /// selected cell shows, in one paragraph.
    pub fn text_to_find(&self) -> Option<String> {
        let text = match self.selected_cells().zip(self.table_selection()) {
            Some((cells, (_, area))) => self.text_of(&Match::Cell {
                table: cells.id,
                cell: (area.row, area.col),
                range: 0..0,
            }),
            None => self.selected_text(),
        };
        (!text.is_empty() && !text.contains('\n')).then_some(text)
    }

    /// Scrolls to the selection (Jump to Selection): the cell, the object or
    /// the text.
    pub fn jump_to_selection(&self) {
        match self.selected_objects().first() {
            Some(&id) => self.show_in_sight(id, self.selected_cells().map(|cells| cells.focus)),
            None => self.show_selection(),
        }
    }

    /// Shows the text selected and its marks again.
    pub fn show_selection(&self) {
        let selection = self.selection();
        self.select(selection);
    }

    /// The page, from 0, that a match is on.
    pub fn page_of(&self, hit: &Hit) -> Option<usize> {
        match &hit.what {
            Match::Text(found) if found.story.is_none() => {
                let state = self.state.borrow();
                let spot = Spot::new(found.index, found.range.start);
                text_nav::caret(Self::main_layout(&state), spot).map(|c| c.page)
            }
            _ => hit.page,
        }
    }

    /// Whether a match can be replaced.
    fn replaceable(&self, found: &Match) -> bool {
        let state = self.state.borrow();
        let objects = Self::main_document(&state).objects();
        let open = |id: NodeId| {
            objects.get(id).is_some_and(|o| !o.locked)
                && objects.group_of(id).is_none_or(|group| !group.locked)
        };
        match found {
            Match::Text(found) => match found.story {
                Some(
                    Story::TextBox(id)
                    | Story::Caption { object: id, .. }
                    | Story::Cell { table: id, .. },
                ) => open(id),
                _ => true,
            },
            Match::Cell { table, cell, .. } => {
                let object = objects.get(*table).filter(|_| open(*table));
                let Some(ObjectKind::Table(table)) = object.map(|o| &o.kind) else {
                    return false;
                };
                let cell = table.cell(cell.0, cell.1);
                match &cell.content {
                    Content::Formula(_) => false,
                    // The item of a menu is chosen, and not written.
                    _ if cell.format.is_control() => false,
                    Content::Text(_) => true,
                    // What it shows is typed again, which would lose the
                    // decimals or the time that it does not show.
                    value => {
                        let shown = self.text_of(found);
                        let locale = Self::main_document(&state).locale();
                        parse_input(&shown, &cell.format, &locale).0 == *value
                    }
                }
            }
            Match::Chart { chart, .. } => open(*chart),
            Match::Notes { .. } => true,
            Match::Comment { .. } => false,
        }
    }

    /// Replaces a piece of text of the body or of the story in use, as one
    /// action of the history, and puts the cursor after it.
    pub(super) fn replace_text(&self, found: &desk_model::Found, with: &str) {
        self.go_to_story(found.story);
        let before = self.selection();
        let result = self.state.borrow_mut().editor.edit("Replace", |edit| {
            let after = edit.replace_found(found, with)?;
            Ok(Spot::of(edit.document(), after))
        });
        self.finish_edit(before, result);
    }

    /// Replaces what a search found, as one action of the history, so that
    /// the next search goes on after it. Rings the bell for what cannot be
    /// replaced.
    pub fn replace_found(&self, hit: &Hit, with: &str) {
        if !self.replaceable(&hit.what) {
            gtk::prelude::WidgetExt::error_bell(self.view.area());
            return;
        }
        let text = self.text_of(&hit.what);
        match &hit.what {
            Match::Text(found) => return self.replace_text(found, with),
            Match::Cell { cell, range, .. } => {
                self.select_found(hit);
                let text = replaced(&text, std::slice::from_ref(range), with);
                let locale = self.locale();
                self.change_table("Replace", |table, _| {
                    replace_in_cell(table, *cell, &text, &locale);
                });
            }
            Match::Chart { title, range, .. } => {
                self.select_found(hit);
                let text = replaced(&text, std::slice::from_ref(range), with);
                self.change_chart("Replace", |chart| chart.set_title(*title, &text));
            }
            Match::Notes { slide, range } => {
                let notes = replaced(&text, std::slice::from_ref(range), with);
                self.keeping_selection("Replace", |edit| {
                    edit.set_slide_notes(u32::try_from(*slide).unwrap_or(u32::MAX), &notes)
                });
            }
            Match::Comment { .. } => return,
        }
        let (rank, index, offset) = hit.start;
        let after = (rank, index, offset + with.len());
        self.keep_found(&hit.what, after, after);
    }

    /// Replaces everything that a search finds and that can be replaced, as
    /// one action of the history, and gives how many pieces were replaced.
    pub fn replace_all(&self, query: &Query, with: &str) -> usize {
        self.leave_story(None);
        let before = self.selection();
        let mut stories: Vec<Story> = Vec::new();
        let mut cells: BTreeMap<NodeId, CellRanges> = BTreeMap::new();
        let mut titles: BTreeMap<(NodeId, ChartTitle), Vec<Range<usize>>> = BTreeMap::new();
        let mut notes: BTreeMap<usize, Vec<Range<usize>>> = BTreeMap::new();
        let mut count = 0;
        let hits = self.find(query);
        // Each table is computed once for all of its cells.
        let work = share_work();
        for hit in hits {
            if !self.replaceable(&hit.what) {
                continue;
            }
            match hit.what {
                Match::Text(found) => {
                    if let Some(story) = found.story
                        && !stories.contains(&story)
                    {
                        stories.push(story);
                    }
                    continue;
                }
                Match::Cell { table, cell, range } => {
                    let cells = cells.entry(table).or_default();
                    cells.entry(cell).or_default().push(range);
                }
                Match::Chart {
                    chart,
                    title,
                    range,
                } => titles.entry((chart, title)).or_default().push(range),
                Match::Notes { slide, range } => notes.entry(slide).or_default().push(range),
                Match::Comment { .. } => {}
            }
            count += 1;
        }
        drop(work);
        let locale = self.locale();
        let document = self.document();
        // The objects that the change of the tables gives, of their size.
        let tables: Vec<Object> = cells
            .into_iter()
            .filter_map(|(id, cells)| {
                let mut object = document.objects().get(id)?.clone();
                let ObjectKind::Table(table) = &mut object.kind else {
                    return None;
                };
                let values = document.table_values(table, desk_model::table::now(), &locale);
                let table = Arc::make_mut(table);
                let texts: Vec<_> = cells
                    .into_iter()
                    .map(|((r, c), ranges)| {
                        let shown = table.shown(&values, r, c, &locale).text;
                        ((r, c), replaced(&shown, &ranges, with))
                    })
                    .collect();
                for (cell, text) in texts {
                    replace_in_cell(table, cell, &text, &locale);
                }
                let (width, height) = self.table_size(table);
                object.frame.width = desk_model::Length::from_pt(width);
                object.frame.height = desk_model::Length::from_pt(height);
                Some(object)
            })
            .collect();
        let result = self.state.borrow_mut().editor.edit("Replace All", |edit| {
            count += edit.replace_everywhere(query, with, &stories)?;
            for table in tables {
                edit.replace_object(table)?;
            }
            for ((id, title), ranges) in titles {
                let Some(mut object) = edit.document().objects().get(id).cloned() else {
                    continue;
                };
                if let ObjectKind::Chart(chart) = &mut object.kind {
                    let new = replaced(chart.title_of(title).unwrap_or_default(), &ranges, with);
                    Arc::make_mut(chart).set_title(title, &new);
                    edit.replace_object(object)?;
                }
            }
            for (slide, ranges) in notes {
                let slide = u32::try_from(slide).unwrap_or(u32::MAX);
                if let Some(old) = edit.document().slide(slide) {
                    let new = replaced(&old.notes, &ranges, with);
                    edit.set_slide_notes(slide, &new)?;
                }
            }
            let last = edit.document().body().len().saturating_sub(1);
            let (start, _) = before.ordered();
            let paragraph = start.paragraph.min(last);
            let length = edit.document().body().get(paragraph).map_or(0, |p| p.len());
            Ok(Some(Spot::new(paragraph, start.offset.min(length))))
        });
        if count > 0 {
            self.finish_edit(before, result);
        }
        count
    }
}
