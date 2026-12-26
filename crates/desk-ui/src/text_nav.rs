// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where the text cursor stands and how it moves, over a document and its
//! layout, apart from GTK so that it can be tested without a display.
//!
//! A place in the text is a [`Spot`]: the index of a paragraph in the body
//! and a byte offset in its text. The window turns spots into positions of
//! the model when it edits.

use std::borrow::Cow;

use desk_layout::{DocumentLayout, PlacedLine, PlacedObject, Turn};
use desk_model::{Document, Position};
use unicode_segmentation::UnicodeSegmentation;

/// A place in the body: a paragraph by index and a byte offset in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Spot {
    /// The index of the paragraph in the body.
    pub paragraph: usize,
    /// The byte offset in the text of the paragraph.
    pub offset: usize,
}

impl Spot {
    /// A spot.
    pub const fn new(paragraph: usize, offset: usize) -> Self {
        Self { paragraph, offset }
    }

    /// The position of the model at this spot.
    pub fn position(self, document: &Document) -> Option<Position> {
        let paragraph = document.body().get(self.paragraph)?;
        Some(Position::new(paragraph.id(), self.offset))
    }

    /// The spot of a position of the model.
    pub fn of(document: &Document, position: Position) -> Option<Self> {
        let index = document.body().index_of(position.paragraph)?;
        Some(Self::new(index, position.offset))
    }
}

/// A selection: where it started and where the cursor is. When both are
/// the same, it is a cursor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// Where the selection started; it stays when Shift extends it.
    pub anchor: Spot,
    /// Where the cursor is.
    pub focus: Spot,
}

impl Selection {
    /// A cursor at a spot.
    pub const fn cursor(spot: Spot) -> Self {
        Self {
            anchor: spot,
            focus: spot,
        }
    }

    /// Whether nothing is selected.
    pub fn is_empty(&self) -> bool {
        self.anchor == self.focus
    }

    /// The first and the last spot.
    pub fn ordered(&self) -> (Spot, Spot) {
        if self.anchor <= self.focus {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }
}

/// The cursor drawn on a page, in points from its top left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaretRect {
    /// The page.
    pub page: usize,
    /// Where the cursor stands, or its left in vertical text.
    pub x: f64,
    /// The top of its line, or its own in vertical text.
    pub top: f64,
    /// The bottom of its line, or its own in vertical text.
    pub bottom: f64,
    /// How wide the box that holds it is; zero where it stands.
    pub width: f64,
    /// Where it is in its line, when that is turned.
    pub laid_out: Option<LaidOut>,
}

impl CaretRect {
    /// How much of the line it goes through.
    pub fn length(&self) -> f64 {
        self.laid_out
            .map_or(self.bottom - self.top, |at| at.y1 - at.y0)
    }

    /// The rectangle it stands on.
    pub fn span(&self) -> SpanRect {
        SpanRect {
            page: self.page,
            x0: self.x,
            y0: self.top,
            x1: self.x + self.width,
            y1: self.bottom,
            laid_out: self.laid_out,
        }
    }
}

/// A rectangle of a line that is turned on its page, as it is laid out: in
/// the vertical text of an object (PXV-41), or in an object turned (D-243).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LaidOut {
    /// How the line is turned.
    pub turn: Turn,
    /// The left edge.
    pub x0: f64,
    /// The top.
    pub y0: f64,
    /// The right edge.
    pub x1: f64,
    /// The bottom.
    pub y1: f64,
}

/// A rectangle of a selection on a page, in points. When its line is turned,
/// the upright one that holds it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpanRect {
    /// The page.
    pub page: usize,
    /// The left edge.
    pub x0: f64,
    /// The top.
    pub y0: f64,
    /// The right edge.
    pub x1: f64,
    /// The bottom.
    pub y1: f64,
    /// The rectangle itself, when its line is turned.
    pub laid_out: Option<LaidOut>,
}

impl SpanRect {
    /// The rectangle of the page that one of a line covers, both as left,
    /// top, right and bottom.
    fn of_line(page: usize, line: &PlacedLine, rect: (f32, f32, f32, f32)) -> Self {
        let (x0, y0, x1, y1) = line.on_page(rect);
        Self {
            page,
            x0: f64::from(x0),
            y0: f64::from(y0),
            x1: f64::from(x1),
            y1: f64::from(y1),
            laid_out: line.turn.map(|turn| LaidOut {
                turn,
                x0: f64::from(rect.0),
                y0: f64::from(rect.1),
                x1: f64::from(rect.2),
                y1: f64::from(rect.3),
            }),
        }
    }
}

fn text_of(document: &Document, paragraph: usize) -> String {
    document
        .body()
        .get(paragraph)
        .map(|p| p.text())
        .unwrap_or_default()
}

fn last_spot(document: &Document) -> Spot {
    let last = document.body().len().saturating_sub(1);
    Spot::new(last, text_of(document, last).len())
}

/// Keeps a spot inside the document and on a character boundary.
pub fn clamp(document: &Document, spot: Spot) -> Spot {
    let body = document.body();
    if spot.paragraph >= body.len() {
        return last_spot(document);
    }
    let text = text_of(document, spot.paragraph);
    let mut offset = spot.offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    Spot::new(spot.paragraph, offset)
}

/// The lines of a paragraph, with the page each is on.
pub(crate) fn lines_of(
    layout: &DocumentLayout,
    paragraph: usize,
) -> impl Iterator<Item = (usize, &PlacedLine)> {
    layout.pages.iter().enumerate().flat_map(move |(page, p)| {
        p.lines
            .iter()
            .filter(move |l| l.paragraph == paragraph)
            .map(move |l| (page, l))
    })
}

/// The line a spot is on, and its page. A spot at the end of a line that
/// another line continues belongs to the next line, as the cursor after a
/// space at a break shows at the start of the next line.
fn line_of(layout: &DocumentLayout, spot: Spot) -> Option<(usize, &PlacedLine)> {
    let mut found = None;
    for (page, line) in lines_of(layout, spot.paragraph) {
        if line.line.range.start <= spot.offset {
            found = Some((page, line));
        }
    }
    found
}

/// Where the cursor at a spot is drawn.
pub fn caret(layout: &DocumentLayout, spot: Spot) -> Option<CaretRect> {
    let (page, line) = line_of(layout, spot)?;
    let x = line.origin.0 + line.line.caret_x(spot.offset);
    let rect = SpanRect::of_line(page, line, (x, line.top(), x, line.bottom()));
    Some(CaretRect {
        page,
        x: rect.x0,
        top: rect.y0,
        bottom: rect.y1,
        width: rect.x1 - rect.x0,
        laid_out: rect.laid_out,
    })
}

/// How far along its line the cursor at a spot is, as the lines are laid
/// out: what [`move_line`] keeps.
pub fn along(layout: &DocumentLayout, spot: Spot) -> Option<f64> {
    let (_, line) = line_of(layout, spot)?;
    Some(f64::from(line.origin.0 + line.line.caret_x(spot.offset)))
}

/// How far `x` is from the space a line was given, across the page.
fn across(line: &PlacedLine, x: f32) -> f32 {
    let left = line.origin.0 + line.line.x;
    let right = left + line.line.width;
    (left - x).max(x - right).max(0.0)
}

/// The line nearest to a point of a page.
fn nearest(layout: &DocumentLayout, page: usize, x: f32, y: f32) -> Option<&PlacedLine> {
    let lines = &layout.pages.get(page)?.lines;
    lines.iter().min_by(|a, b| {
        let distance = |l: &PlacedLine| {
            let (_, y) = l.laid_out(x, y);
            if y < l.top() {
                l.top() - y
            } else if y >= l.bottom() {
                y - l.bottom() + 0.001
            } else {
                0.0
            }
        };
        // Beside a wrapped object, a line has pieces on one height: the
        // nearest across.
        distance(a)
            .total_cmp(&distance(b))
            .then(across(a, a.laid_out(x, y).0).total_cmp(&across(b, b.laid_out(x, y).0)))
    })
}

/// How the line nearest to a point of a page is turned; none for one across
/// it.
pub fn turn_at(layout: &DocumentLayout, page: usize, x: f64, y: f64) -> Option<Turn> {
    nearest(layout, page, x as f32, y as f32)?.turn
}

/// The spot nearest to a point of a page, in points.
pub fn hit(layout: &DocumentLayout, page: usize, x: f64, y: f64) -> Option<Spot> {
    let (x, y) = (x as f32, y as f32);
    let line = nearest(layout, page, x, y)?;
    let (x, _) = line.laid_out(x, y);
    Some(Spot::new(
        line.paragraph,
        line.line.offset_at(x - line.origin.0),
    ))
}

/// The paragraph whose list label is at a point of a page, a few points
/// around it included (LST-02).
pub fn label_at(layout: &DocumentLayout, page: usize, x: f64, y: f64) -> Option<usize> {
    const SLACK: f32 = 3.0;
    let (x, y) = (x as f32, y as f32);
    layout.pages.get(page)?.lines.iter().find_map(|line| {
        let label = line.line.label.as_ref()?;
        let (x, y) = line.laid_out(x, y);
        let x = x - line.origin.0;
        (y >= line.top() && y < line.bottom() && x >= label.start - SLACK && x <= label.end + SLACK)
            .then_some(line.paragraph)
    })
}

/// A place between paragraphs of a page where a dragged list item can
/// go (PXV-11).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListDrop {
    /// The paragraph it goes before.
    pub before: usize,
    /// The height of the place on the page.
    pub y: f64,
    /// The left edge of the text column there.
    pub left: f64,
    /// Its right edge.
    pub right: f64,
}

/// The place between paragraphs of the body nearest to a height of a
/// page: the top of a paragraph, or the bottom of the last one on the
/// page (PXV-11). The height and the place are those of the lines with a
/// turn, as they are laid out.
pub fn list_drop_at(
    layout: &DocumentLayout,
    page: usize,
    turn: Option<Turn>,
    y: f64,
) -> Option<ListDrop> {
    let lines = layout.pages.get(page)?.lines.iter();
    let lines: Vec<&PlacedLine> = lines.filter(|line| line.turn == turn).collect();
    let right_of = |origin: f32| {
        lines
            .iter()
            .filter(|l| l.origin.0 == origin)
            .map(|l| l.origin.0 + l.line.x + l.line.width)
            .fold(origin, f32::max)
    };
    let gaps = lines
        .iter()
        .filter(|l| l.index == 0)
        .map(|l| (l.paragraph, l.top(), l.origin.0))
        .chain(
            lines
                .last()
                .map(|l| (l.paragraph + 1, l.bottom(), l.origin.0)),
        );
    gaps.min_by(|a, b| {
        (f64::from(a.1) - y)
            .abs()
            .total_cmp(&(f64::from(b.1) - y).abs())
    })
    .map(|(before, at, origin)| ListDrop {
        before,
        y: f64::from(at),
        left: f64::from(origin),
        right: f64::from(right_of(origin)),
    })
}

/// The level a list item dragged before paragraph `before` takes when
/// the drag asks for `wanted`: from the first level to one deeper than
/// the item it would follow, or the first after a paragraph outside a
/// list (PXV-11).
pub fn list_drop_level(document: &Document, item: usize, before: usize, wanted: i32) -> u8 {
    let range = document.list_item_range(item);
    let previous = if (range.start..=range.end).contains(&before) {
        range.start.checked_sub(1)
    } else {
        before.checked_sub(1)
    };
    let deepest = previous
        .and_then(|i| document.list_level(i))
        .map_or(0, |level| i32::from(level) + 1)
        .min(desk_model::LIST_LEVELS as i32 - 1);
    wanted.clamp(0, deepest) as u8
}

/// The rectangles that show a selection, line by line.
pub fn selection_rects(layout: &DocumentLayout, selection: &Selection) -> Vec<SpanRect> {
    let pages = layout.pages.iter().enumerate();
    pages
        .flat_map(|(page, on)| rects_on(page, &on.lines, selection))
        .collect()
}

/// The same, on lines of a page.
pub(crate) fn rects_on(page: usize, lines: &[PlacedLine], selection: &Selection) -> Vec<SpanRect> {
    let (start, end) = selection.ordered();
    let mut rects = Vec::new();
    if start == end {
        return rects;
    }
    for line in lines {
        let range = &line.line.range;
        let here = Spot::new(line.paragraph, range.start);
        let line_end = Spot::new(line.paragraph, range.end);
        if line_end < start || here > end {
            continue;
        }
        let from = if start > here {
            start.offset
        } else {
            range.start
        };
        let to = if end < line_end {
            end.offset
        } else {
            range.end
        };
        let x0 = line.origin.0 + line.line.caret_x(from);
        let mut x1 = line.origin.0 + line.line.caret_x(to);
        // A selection that goes on past the line shows the end of its
        // paragraph or its break as a little more.
        if end > line_end && line.paragraph < end.paragraph && range.end == line_end.offset {
            x1 += 4.0;
        }
        if x1 > x0 {
            let rect = (x0, line.top(), x1, line.bottom());
            rects.push(SpanRect::of_line(page, line, rect));
        }
    }
    rects
}

/// One character back or forward, across paragraphs. A character is what
/// people see as one, such as a letter with its accents.
fn char_step(document: &Document, spot: Spot, forward: bool) -> Spot {
    let text = text_of(document, spot.paragraph);
    let boundaries: Vec<usize> = text
        .grapheme_indices(true)
        .map(|(i, _)| i)
        .chain(std::iter::once(text.len()))
        .collect();
    if forward {
        match boundaries.iter().find(|&&b| b > spot.offset) {
            Some(&b) => Spot::new(spot.paragraph, b),
            None if spot.paragraph + 1 < document.body().len() => Spot::new(spot.paragraph + 1, 0),
            None => spot,
        }
    } else {
        match boundaries.iter().rev().find(|&&b| b < spot.offset) {
            Some(&b) => Spot::new(spot.paragraph, b),
            None if spot.paragraph > 0 => Spot::new(
                spot.paragraph - 1,
                text_of(document, spot.paragraph - 1).len(),
            ),
            None => spot,
        }
    }
}

/// One character back or forward, across paragraphs, past text that the
/// view hides (REV-04).
pub fn move_char(document: &Document, spot: Spot, forward: bool) -> Spot {
    past_hidden(document, spot, forward, char_step)
}

/// To the start of the previous word or the end of the next one, as
/// Option and an arrow do on the Mac and Control and an arrow on GNOME,
/// past text that the view hides (REV-04).
pub fn move_word(document: &Document, spot: Spot, forward: bool) -> Spot {
    past_hidden(document, spot, forward, word_step)
}

/// A step from a spot that lands out of the text the view hides, and
/// moves where it shows: a step over hidden text alone takes another.
fn past_hidden(
    document: &Document,
    spot: Spot,
    forward: bool,
    step: fn(&Document, Spot, bool) -> Spot,
) -> Spot {
    let mut from = spot;
    loop {
        let to = skip_hidden(document, step(document, from, forward), forward);
        if to == from || !shows_same(document, spot, to) {
            return to;
        }
        from = to;
    }
}

/// The ranges of a paragraph whose text the view hides: the deletions,
/// in the views of markup without them (REV-04).
fn hidden_ranges(document: &Document, paragraph: usize) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    if document.markup().shows_deletions() {
        return out;
    }
    let Some(paragraph) = document.body().get(paragraph) else {
        return out;
    };
    let mut offset = 0;
    for run in paragraph.runs() {
        let end = offset + run.len();
        if document.is_deleted(run) {
            match out.last_mut() {
                Some(last) if last.1 == offset => last.1 = end,
                _ => out.push((offset, end)),
            }
        }
        offset = end;
    }
    out
}

/// A spot out of the text the view hides: past its end going forward,
/// before its start going back. Elsewhere, the spot itself.
pub fn skip_hidden(document: &Document, spot: Spot, forward: bool) -> Spot {
    let mut spot = within_hidden(document, spot, forward);
    // Past a break that does not show, to where the next paragraph
    // shows, which is the same place (B-071).
    loop {
        let next = if forward
            && spot.offset == text_of(document, spot.paragraph).len()
            && break_hidden(document, spot.paragraph)
        {
            Spot::new(spot.paragraph + 1, 0)
        } else if !forward
            && spot.offset == 0
            && spot.paragraph > 0
            && break_hidden(document, spot.paragraph - 1)
        {
            Spot::new(
                spot.paragraph - 1,
                text_of(document, spot.paragraph - 1).len(),
            )
        } else {
            return spot;
        };
        spot = within_hidden(document, next, forward);
    }
}

/// A spot out of the text of its paragraph that the view hides.
fn within_hidden(document: &Document, spot: Spot, forward: bool) -> Spot {
    for (start, end) in hidden_ranges(document, spot.paragraph) {
        if forward && (start..end).contains(&spot.offset) {
            return Spot::new(spot.paragraph, end);
        }
        if !forward && spot.offset > start && spot.offset <= end {
            return Spot::new(spot.paragraph, start);
        }
    }
    spot
}

/// A selection out of the text the view hides (REV-04): an end inside
/// it goes to its start, and a selection of hidden text alone is a
/// cursor, so that typing does not replace what does not show.
pub fn out_of_hidden(document: &Document, selection: Selection) -> Selection {
    let inside = |spot: Spot| {
        hidden_ranges(document, spot.paragraph)
            .into_iter()
            .find(|&(start, end)| start < spot.offset && spot.offset < end)
            .map_or(spot, |(start, _)| Spot::new(spot.paragraph, start))
    };
    let (anchor, focus) = (inside(selection.anchor), inside(selection.focus));
    if anchor != focus && shows_same(document, anchor, focus) {
        return Selection::cursor(anchor.min(focus));
    }
    Selection { anchor, focus }
}

/// Whether the break of a paragraph does not show: deleted, in the views
/// of markup without deletions, where it joins the paragraph to the next
/// (B-071).
pub(crate) fn break_hidden(document: &Document, paragraph: usize) -> bool {
    let body = document.body();
    paragraph + 1 < body.len() && break_deleted(document, body.get(paragraph))
}

/// Whether the break at the end of a paragraph that is not the last of
/// its text does not show, as [`break_hidden`] for the body (B-074).
fn break_deleted(document: &Document, paragraph: Option<&desk_model::Paragraph>) -> bool {
    !document.markup().shows_deletions()
        && paragraph
            .and_then(|p| p.attrs().break_change.flatten())
            .and_then(|id| document.changes().get(id))
            .is_some_and(|c| c.kind == desk_model::ChangeKind::Deletion)
}

/// Whether two spots show at the same place, with only hidden text
/// between them, and hidden breaks when they are in paragraphs that
/// show joined (B-071).
fn shows_same(document: &Document, a: Spot, b: Spot) -> bool {
    let (a, b) = (a.min(b), a.max(b));
    // Whether the text of a paragraph between two offsets is hidden.
    let hidden = |paragraph: usize, from: usize, to: usize| {
        from >= to
            || hidden_ranges(document, paragraph)
                .iter()
                .any(|&(start, end)| start <= from && to <= end)
    };
    if a.paragraph == b.paragraph {
        return hidden(a.paragraph, a.offset, b.offset);
    }
    let len = |paragraph: usize| text_of(document, paragraph).len();
    hidden(a.paragraph, a.offset, len(a.paragraph))
        && (a.paragraph..b.paragraph).all(|p| break_hidden(document, p))
        && (a.paragraph + 1..b.paragraph).all(|p| hidden(p, 0, len(p)))
        && hidden(b.paragraph, 0, b.offset)
}

/// The word around a spot: its start and end, or the spot itself between
/// words.
fn words(text: &str) -> Vec<(usize, usize)> {
    text.split_word_bound_indices()
        .filter(|(_, w)| w.chars().any(char::is_alphanumeric))
        .map(|(i, w)| (i, i + w.len()))
        .collect()
}

/// To the start of the previous word or the end of the next one, as
/// Option and an arrow do on the Mac and Control and an arrow on GNOME.
fn word_step(document: &Document, spot: Spot, forward: bool) -> Spot {
    let text = text_of(document, spot.paragraph);
    let words = words(&text);
    if forward {
        match words.iter().find(|w| w.1 > spot.offset) {
            Some(w) => Spot::new(spot.paragraph, w.1),
            None if spot.paragraph + 1 < document.body().len() => {
                word_step(document, Spot::new(spot.paragraph + 1, 0), true)
            }
            None => Spot::new(spot.paragraph, text.len()),
        }
    } else {
        match words.iter().rev().find(|w| w.0 < spot.offset) {
            Some(w) => Spot::new(spot.paragraph, w.0),
            None if spot.paragraph > 0 && spot.offset == 0 => {
                let previous = Spot::new(
                    spot.paragraph - 1,
                    text_of(document, spot.paragraph - 1).len(),
                );
                word_step(document, previous, false)
            }
            None => Spot::new(spot.paragraph, 0),
        }
    }
}

/// The word at a spot, for a double click (TXT-03). Between words it is
/// the white space or punctuation there.
pub fn word_at(document: &Document, spot: Spot) -> Selection {
    let text = text_of(document, spot.paragraph);
    for (i, piece) in text.split_word_bound_indices() {
        let end = i + piece.len();
        if spot.offset < end || end == text.len() {
            return Selection {
                anchor: Spot::new(spot.paragraph, i),
                focus: Spot::new(spot.paragraph, end),
            };
        }
    }
    Selection::cursor(spot)
}

/// The paragraph at a spot, for a triple click (TXT-03).
pub fn paragraph_at(document: &Document, spot: Spot) -> Selection {
    Selection {
        anchor: Spot::new(spot.paragraph, 0),
        focus: Spot::new(spot.paragraph, text_of(document, spot.paragraph).len()),
    }
}

/// The start or the end of the line a spot is on.
pub fn line_edge(layout: &DocumentLayout, spot: Spot, end: bool) -> Spot {
    let Some((page, line)) = line_of(layout, spot) else {
        return spot;
    };
    // Paragraphs joined by a break that does not show have parts of one
    // line, with one origin: the edge is that of the first or the last
    // (B-071).
    let row = layout.pages[page].lines.iter().filter(|l| {
        (l.top() - line.top()).abs() < 0.01
            && l.origin.0 == line.origin.0
            && (l.paragraph != line.paragraph || std::ptr::eq(*l, line))
    });
    let line = if end {
        row.max_by_key(|l| l.paragraph)
    } else {
        row.min_by_key(|l| l.paragraph)
    }
    .unwrap_or(line);
    let spot = Spot::new(line.paragraph, spot.offset);
    let range = &line.line.range;
    if !end {
        return Spot::new(spot.paragraph, range.start);
    }
    // Before the space or break that ends a line that goes on.
    let last = line.line.carets.last().map_or(range.end, |c| c.0);
    let continues = lines_of(layout, spot.paragraph)
        .any(|(_, l)| l.line.range.start == range.end && range.end > range.start);
    if continues {
        let before = line
            .line
            .carets
            .iter()
            .rev()
            .nth(1)
            .map_or(range.start, |c| c.0);
        Spot::new(spot.paragraph, before)
    } else {
        Spot::new(spot.paragraph, last)
    }
}

/// The start or the end of the paragraph a spot is in, or of the next or
/// previous one when it is there already.
pub fn paragraph_edge(document: &Document, spot: Spot, forward: bool) -> Spot {
    let len = text_of(document, spot.paragraph).len();
    if forward {
        if spot.offset < len {
            Spot::new(spot.paragraph, len)
        } else if spot.paragraph + 1 < document.body().len() {
            Spot::new(
                spot.paragraph + 1,
                text_of(document, spot.paragraph + 1).len(),
            )
        } else {
            spot
        }
    } else if spot.offset > 0 {
        Spot::new(spot.paragraph, 0)
    } else if spot.paragraph > 0 {
        Spot::new(spot.paragraph - 1, 0)
    } else {
        spot
    }
}

/// The start or the end of the document.
pub fn document_edge(document: &Document, end: bool) -> Spot {
    if end {
        last_spot(document)
    } else {
        Spot::default()
    }
}

/// The spot on the line above or below, nearest to `goal`, how far
/// [`along`] its line the cursor stays while it goes up and down. `lines` is
/// how many lines to go: one for an arrow, a screenful for Page Up and Page
/// Down.
pub fn move_line(layout: &DocumentLayout, spot: Spot, goal: f64, down: bool, lines: usize) -> Spot {
    let all: Vec<(usize, &PlacedLine)> = layout
        .pages
        .iter()
        .enumerate()
        .flat_map(|(page, p)| p.lines.iter().map(move |l| (page, l)))
        .collect();
    let Some((page, current)) = line_of(layout, spot) else {
        return spot;
    };
    let Some(index) = all
        .iter()
        .position(|(p, l)| *p == page && std::ptr::eq(*l, current))
    else {
        return spot;
    };
    // Lines beside a wrapped object are pieces of one row: a step goes
    // to the next row, and to its piece nearest the goal.
    let same_row = |a: (usize, &PlacedLine), b: (usize, &PlacedLine)| {
        a.0 == b.0 && (a.1.top() - b.1.top()).abs() < 0.01
    };
    let mut target = index;
    for _ in 0..lines {
        let row = all[target];
        let mut next = target;
        if down {
            while next + 1 < all.len() && same_row(all[next], row) {
                next += 1;
            }
            if same_row(all[next], row) {
                break;
            }
        } else {
            while next > 0 && same_row(all[next], row) {
                next -= 1;
            }
            if same_row(all[next], row) {
                break;
            }
        }
        target = next;
    }
    if same_row(all[target], all[index]) {
        // At the first or last line: to the start or the end.
        return if down {
            Spot::new(current.paragraph, current.line.range.end)
        } else {
            Spot::new(current.paragraph, current.line.range.start)
        };
    }
    let (first, last) = {
        let (mut first, mut last) = (target, target);
        while first > 0 && same_row(all[first - 1], all[target]) {
            first -= 1;
        }
        while last + 1 < all.len() && same_row(all[last + 1], all[target]) {
            last += 1;
        }
        (first, last)
    };
    let (_, line) = all[first..=last]
        .iter()
        .copied()
        .min_by(|a, b| across(a.1, goal as f32).total_cmp(&across(b.1, goal as f32)))
        .unwrap_or(all[target]);
    let offset = line.line.offset_at(goal as f32 - line.origin.0);
    Spot::new(line.paragraph, offset)
}

/// A character that prints nothing, which Show Invisibles marks (INT-10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invisible {
    /// A space.
    Space,
    /// A space that does not break.
    NoBreakSpace,
    /// A tab.
    Tab,
    /// A line break.
    LineBreak,
    /// The end of a paragraph.
    Paragraph,
    /// The end of a paragraph before a page break.
    PageBreak,
    /// The end of a paragraph before a column break.
    ColumnBreak,
    /// The end of a paragraph before a layout break.
    LayoutBreak,
    /// The end of a paragraph before a section break.
    SectionBreak,
}

impl Invisible {
    /// The mark drawn for it, as in Pages, or `None` for a break, which
    /// is drawn as a small picture of what it starts.
    pub fn mark(self) -> Option<&'static str> {
        match self {
            Self::Space => Some("·"),
            Self::NoBreakSpace => Some("°"),
            Self::Tab => Some("→"),
            Self::LineBreak => Some("↵"),
            Self::Paragraph => Some("¶"),
            Self::PageBreak | Self::ColumnBreak | Self::LayoutBreak | Self::SectionBreak => None,
        }
    }

    /// The mark of the end of a paragraph, which Pages draws as the break
    /// that starts the next one, if any (INT-10).
    fn end_of(next: Option<&desk_model::Paragraph>) -> Self {
        let Some(attrs) = next.map(desk_model::Paragraph::attrs) else {
            return Self::Paragraph;
        };
        match attrs.start.as_ref().and_then(|s| s.as_deref()) {
            Some(desk_model::Start::Section(..)) => Self::SectionBreak,
            Some(desk_model::Start::Layout(_)) => Self::LayoutBreak,
            None if attrs.page_break_before == Some(true) => Self::PageBreak,
            None if attrs.column_break_before == Some(true) => Self::ColumnBreak,
            None => Self::Paragraph,
        }
    }
}

/// Where an invisible character falls on a page, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InvisibleMark {
    /// The index of the page.
    pub page: usize,
    /// The character.
    pub kind: Invisible,
    /// The left edge of the character.
    pub x0: f64,
    /// The right edge of the character; the left edge for the end of a
    /// paragraph, which takes no room.
    pub x1: f64,
    /// The baseline of its line.
    pub baseline: f64,
    /// The height of its line above the baseline.
    pub ascent: f64,
    /// How the line it is in is turned on the page: the places above are
    /// those of the line before.
    pub turn: Option<Turn>,
}

/// The invisible characters of a document as laid out.
pub fn invisibles(document: &Document, layout: &DocumentLayout) -> Vec<InvisibleMark> {
    let mut marks = Vec::new();
    let body: Vec<&desk_model::Paragraph> = document.body().iter().collect();
    // The heads of the boxes, found once: each by itself goes through all
    // the objects.
    let heads = document.text_box_heads();
    for (page, p) in layout.pages.iter().enumerate() {
        for line in &p.lines {
            line_invisibles(&mut marks, page, line, &body, &|i| {
                break_hidden(document, i)
            });
        }
        // Those of the text in text boxes and shapes (INT-10).
        let mut objects: Vec<Cow<'_, PlacedObject>> = p.objects.iter().map(Cow::Borrowed).collect();
        while let Some(mut placed) = objects.pop() {
            if !placed.children.is_empty() {
                objects.extend(placed.members().into_iter().map(Cow::Owned));
            }
            if placed.lines.is_empty() {
                continue;
            }
            if placed.object.rotation != 0 {
                let mut lines = placed.lines.clone();
                placed.turn_lines(&mut lines);
                placed.to_mut().lines = lines;
            }
            let id = placed.object.id;
            let head = heads.get(&id).copied().unwrap_or(id);
            let Some(text) = document.objects().get(head).and_then(|o| o.text_box()) else {
                continue;
            };
            let paragraphs: Vec<&desk_model::Paragraph> = text.paragraphs.iter().collect();
            for line in &placed.lines {
                line_invisibles(&mut marks, page, line, &paragraphs, &|i| {
                    i + 1 < paragraphs.len() && break_deleted(document, paragraphs.get(i).copied())
                });
            }
        }
    }
    marks
}

/// The invisible characters of a line of some paragraphs.
fn line_invisibles(
    marks: &mut Vec<InvisibleMark>,
    page: usize,
    line: &desk_layout::PlacedLine,
    paragraphs: &[&desk_model::Paragraph],
    joined: &dyn Fn(usize) -> bool,
) {
    let Some(paragraph) = paragraphs.get(line.paragraph) else {
        return;
    };
    let text = paragraph.text();
    let range = line.line.range.clone();
    let x = |offset: usize| f64::from(line.origin.0 + line.line.caret_x(offset));
    let baseline = f64::from(line.baseline());
    let ascent = baseline - f64::from(line.top());
    let Some(slice) = text.get(range.clone()) else {
        return;
    };
    for (at, c) in slice.char_indices() {
        let kind = match c {
            ' ' => Invisible::Space,
            desk_model::NO_BREAK_SPACE => Invisible::NoBreakSpace,
            '\t' => Invisible::Tab,
            desk_model::LINE_BREAK => Invisible::LineBreak,
            _ => continue,
        };
        let offset = range.start + at;
        marks.push(InvisibleMark {
            page,
            kind,
            x0: x(offset),
            x1: x(offset + c.len_utf8()),
            baseline,
            ascent,
            turn: line.turn,
        });
    }
    // No mark for a break that does not show (B-071).
    if range.end == text.len()
        && !slice.ends_with(desk_model::LINE_BREAK)
        && !joined(line.paragraph)
    {
        let end = x(text.len());
        marks.push(InvisibleMark {
            page,
            kind: Invisible::end_of(paragraphs.get(line.paragraph + 1).copied()),
            x0: end,
            x1: end,
            baseline,
            ascent,
            turn: line.turn,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::{Editor, Length, PageSetup};
    use desk_text::TextSystem;

    const TEXT: &str = "Desk lays out text the way Pages does, one line at a time, \
                        and decides itself where every line of the paragraph ends.";

    fn document(paragraphs: &[&str]) -> Document {
        let mut editor = Editor::new(Document::new_word_processing());
        editor
            .edit("Type", |edit| {
                let first = edit.document().body().get(0).unwrap().id();
                let text = paragraphs.join("\n");
                edit.insert_text(Position::new(first, 0), &text)?;
                // Narrow pages, so that a paragraph takes several lines.
                edit.set_page_setup(PageSetup::with_size(
                    Length::from_points(300),
                    Length::from_points(400),
                ))
            })
            .unwrap();
        editor.into_document()
    }

    fn laid_out(document: &Document) -> DocumentLayout {
        let mut system = TextSystem::new();
        desk_layout::paginate(document, &mut system)
    }

    #[test]
    fn txt_03_the_cursor_moves_by_character_and_word() {
        let doc = document(&["Café crème", "Second"]);
        // "é" is two bytes in one character.
        assert_eq!(move_char(&doc, Spot::new(0, 3), true), Spot::new(0, 5));
        assert_eq!(move_char(&doc, Spot::new(0, 5), false), Spot::new(0, 3));
        // Across paragraphs.
        let end = Spot::new(0, "Café crème".len());
        assert_eq!(move_char(&doc, end, true), Spot::new(1, 0));
        assert_eq!(move_char(&doc, Spot::new(1, 0), false), end);
        assert_eq!(move_char(&doc, Spot::default(), false), Spot::default());
        // Words: to the end of this one, then the next.
        assert_eq!(move_word(&doc, Spot::new(0, 1), true), Spot::new(0, 5));
        assert_eq!(move_word(&doc, Spot::new(0, 5), true), end);
        assert_eq!(move_word(&doc, end, true), Spot::new(1, 6));
        assert_eq!(move_word(&doc, Spot::new(1, 0), false), Spot::new(0, 6));
        assert_eq!(move_word(&doc, Spot::new(0, 8), false), Spot::new(0, 6));
    }

    #[test]
    fn txt_05_special_characters_move_as_one() {
        // A family emoji joined by zero-width joiners, a flag, a letter with
        // a combining accent and Japanese, as the special characters and
        // the input methods type them.
        let family = "👩\u{200d}👩\u{200d}👧";
        let text = format!("{family}🇧🇷e\u{301}日本");
        let doc = document(&[&text]);
        let mut spot = Spot::default();
        let mut stops = Vec::new();
        while let next = move_char(&doc, spot, true)
            && next != spot
        {
            stops.push(next.offset);
            spot = next;
        }
        let flag = family.len() + "🇧🇷".len();
        assert_eq!(stops, [family.len(), flag, flag + 3, flag + 6, flag + 9]);
    }

    #[test]
    fn txt_03_double_and_triple_click_select_a_word_and_a_paragraph() {
        let doc = document(&["Select a word here"]);
        let word = word_at(&doc, Spot::new(0, 10));
        assert_eq!(word.ordered(), (Spot::new(0, 9), Spot::new(0, 13)));
        let paragraph = paragraph_at(&doc, Spot::new(0, 3));
        assert_eq!(paragraph.ordered(), (Spot::new(0, 0), Spot::new(0, 18)));
    }

    #[test]
    fn txt_03_clicks_land_where_the_cursor_is_drawn() {
        let doc = document(&[TEXT, "Short"]);
        let layout = laid_out(&doc);
        for paragraph in 0..2 {
            let text = text_of(&doc, paragraph);
            for (offset, _) in text.char_indices() {
                let spot = Spot::new(paragraph, offset);
                let rect = caret(&layout, spot).unwrap();
                let back = hit(
                    &layout,
                    rect.page,
                    rect.x + 0.1,
                    (rect.top + rect.bottom) / 2.0,
                );
                assert_eq!(back, Some(spot), "{spot:?} at {rect:?}");
            }
        }
        // Above the text, a click goes to the first line; below, to the last.
        assert_eq!(hit(&layout, 0, 0.0, 0.0), Some(Spot::new(0, 0)));
        let last = hit(&layout, 0, 1000.0, 399.0).unwrap();
        assert_eq!(last, Spot::new(1, 5));
    }

    #[test]
    fn obj_17_clicks_and_arrows_beside_a_wrapped_object() {
        use desk_model::{Frame, Object, ObjectKind, Shape};
        let mut editor = Editor::new(document(&[&TEXT.repeat(4)]));
        editor
            .edit("Shape", |edit| {
                let mut object = Object::new(
                    edit.new_id(),
                    ObjectKind::Shape(Shape::Rectangle),
                    Frame::from_pt(120.0, 60.0, 60.0, 80.0),
                );
                object.wrap_margin = Length::ZERO;
                edit.add_object(object)
            })
            .unwrap();
        let doc = editor.into_document();
        let layout = laid_out(&doc);
        let lines = &layout.pages[0].lines;
        // A row with a piece on each side of the object.
        let left = lines
            .iter()
            .position(|l| l.top() > 70.0 && l.origin.0 + l.line.x < 100.0)
            .unwrap();
        let (a, b) = (&lines[left], &lines[left + 1]);
        assert!((a.top() - b.top()).abs() < 0.01);
        // A click on the right piece lands in it.
        let x = b.origin.0 + b.line.x + 5.0;
        let spot = hit(&layout, 0, f64::from(x), f64::from(b.top() + 2.0)).unwrap();
        assert!(b.line.range.contains(&spot.offset), "{spot:?}");
        // Down from the left piece goes to the next row, on its left.
        let start = Spot::new(0, a.line.range.start + 1);
        let goal = caret(&layout, start).unwrap().x;
        let down = move_line(&layout, start, goal, true, 1);
        let rect = caret(&layout, down).unwrap();
        assert!(f64::from(b.top()) < rect.top && rect.x < 120.0, "{rect:?}");
    }

    #[test]
    fn txt_03_lines_up_and_down_keep_the_column() {
        let doc = document(&[TEXT, "Short"]);
        let layout = laid_out(&doc);
        let start = Spot::new(0, 10);
        let rect = caret(&layout, start).unwrap();
        let down = move_line(&layout, start, rect.x, true, 1);
        let down_rect = caret(&layout, down).unwrap();
        assert!(down_rect.top > rect.top);
        assert!((down_rect.x - rect.x).abs() < 8.0, "{down_rect:?} {rect:?}");
        assert_eq!(move_line(&layout, down, rect.x, false, 1), start);
        // From the first line up: to the start; from the last down: the end.
        assert_eq!(move_line(&layout, start, rect.x, false, 1), Spot::new(0, 0));
        let end = Spot::new(1, 2);
        assert_eq!(move_line(&layout, end, 0.0, true, 1), Spot::new(1, 5));
        // Home and End of a line.
        let home = line_edge(&layout, down, false);
        assert_eq!(caret(&layout, home).unwrap().top, down_rect.top);
        let end_of_line = line_edge(&layout, down, true);
        assert_eq!(caret(&layout, end_of_line).unwrap().top, down_rect.top);
        assert!(end_of_line.offset > down.offset);
    }

    #[test]
    fn txt_03_a_selection_shows_on_every_line_it_covers() {
        let doc = document(&[TEXT, "Short"]);
        let layout = laid_out(&doc);
        let selection = Selection {
            anchor: Spot::new(1, 3),
            focus: Spot::new(0, 5),
        };
        let rects = selection_rects(&layout, &selection);
        let lines = layout.pages[0].lines.len();
        assert_eq!(rects.len(), lines);
        assert!(rects.iter().all(|r| r.x1 > r.x0));
        assert!(selection_rects(&layout, &Selection::cursor(Spot::new(0, 2))).is_empty());
    }

    #[test]
    fn int_10_invisibles_mark_spaces_tabs_breaks_and_paragraph_ends() {
        let doc = document(&["a b\tc", ""]);
        let layout = laid_out(&doc);
        let kinds: Vec<_> = invisibles(&doc, &layout).iter().map(|m| m.kind).collect();
        assert_eq!(
            kinds,
            [
                Invisible::Space,
                Invisible::Tab,
                Invisible::Paragraph,
                Invisible::Paragraph
            ]
        );
        let marks = invisibles(&doc, &layout);
        // The space lies between "a" and "b", and takes room.
        assert!(marks[0].x1 > marks[0].x0);
        assert!(marks[0].ascent > 0.0);
        // The empty paragraph ends at its start, on the next line.
        assert!(marks[3].baseline > marks[2].baseline);
    }

    #[test]
    fn int_10_invisibles_show_in_text_boxes_too() {
        use desk_model::{Frame, Object, ObjectKind, ParaAttrs, Paragraph, Run, TextBox};
        use std::sync::Arc;
        let mut editor = Editor::new(Document::new_page_layout());
        editor
            .edit("Add", |e| {
                let style = e.document().styles().default_paragraph();
                let paragraph = Paragraph::from_runs(
                    e.new_id(),
                    style,
                    ParaAttrs::default(),
                    [Run::new("a b")],
                )?;
                let id = e.new_id();
                e.add_object(Object::new(
                    id,
                    ObjectKind::TextBox(TextBox::new(
                        Arc::from([paragraph]),
                        Length::from_points(4),
                    )),
                    Frame::from_pt(100.0, 100.0, 200.0, 100.0),
                ))
            })
            .unwrap();
        let doc = editor.document().clone();
        let layout = laid_out(&doc);
        let kinds: Vec<_> = invisibles(&doc, &layout).iter().map(|m| m.kind).collect();
        assert_eq!(kinds, [Invisible::Space, Invisible::Paragraph]);
        let marks = invisibles(&doc, &layout);
        assert!(marks[0].x0 > 100.0 && marks[0].baseline > 100.0);
    }

    #[test]
    fn int_10_the_end_before_a_break_is_drawn_as_the_break() {
        use desk_model::{Layout, ParaAttrs, Section, Start};
        use std::sync::Arc;
        let mut editor = Editor::new(document(&["a", "b", "c", "d", "e"]));
        editor
            .edit("Breaks", |edit| {
                let breaks = [
                    ParaAttrs {
                        page_break_before: Some(true),
                        ..ParaAttrs::default()
                    },
                    ParaAttrs {
                        column_break_before: Some(true),
                        ..ParaAttrs::default()
                    },
                    ParaAttrs {
                        start: Some(Some(Arc::new(Start::Layout(Layout::default())))),
                        ..ParaAttrs::default()
                    },
                    ParaAttrs {
                        start: Some(Some(Arc::new(Start::Section(
                            Section::default(),
                            Layout::default(),
                        )))),
                        ..ParaAttrs::default()
                    },
                ];
                for (index, attrs) in breaks.iter().enumerate() {
                    let id = edit.document().body().get(index + 1).unwrap().id();
                    let at = Position::new(id, 0);
                    edit.set_paragraph_attrs(at, at, attrs)?;
                }
                Ok(())
            })
            .unwrap();
        let doc = editor.into_document();
        let kinds: Vec<_> = invisibles(&doc, &laid_out(&doc))
            .iter()
            .map(|m| m.kind)
            .collect();
        assert_eq!(
            kinds,
            [
                Invisible::PageBreak,
                Invisible::ColumnBreak,
                Invisible::LayoutBreak,
                Invisible::SectionBreak,
                Invisible::Paragraph
            ]
        );
        assert!(kinds[..4].iter().all(|k| k.mark().is_none()));
        // Deleting the mark of a break removes the break with it.
        let mut editor = Editor::new(doc);
        editor
            .edit("Delete", |edit| {
                let body = edit.document().body();
                let (a, b) = (body.get(0).unwrap().id(), body.get(1).unwrap().id());
                edit.delete(Position::new(a, 1), Position::new(b, 0))
            })
            .unwrap();
        let doc = editor.into_document();
        assert_eq!(doc.body().get(0).unwrap().text(), "ab");
        assert_ne!(
            doc.body().get(0).unwrap().attrs().page_break_before,
            Some(true)
        );
        let kinds: Vec<_> = invisibles(&doc, &laid_out(&doc))
            .iter()
            .map(|m| m.kind)
            .collect();
        assert_eq!(kinds[0], Invisible::ColumnBreak);
    }

    #[test]
    fn lst_02_the_label_of_an_item_is_found_under_the_pointer() {
        let mut editor = Editor::new(document(&["Item", "Text"]));
        editor
            .edit("List", |edit| {
                let first = Position::new(edit.document().body().get(0).unwrap().id(), 0);
                let style = edit.list_style_or_add("Bullet", desk_model::ListStyle::bullet)?;
                edit.set_list_style(first, first, Some(style))
            })
            .unwrap();
        let layout = laid_out(editor.document());
        let line = &layout.pages[0].lines[0];
        let label = line.line.label.clone().expect("a bullet");
        let (x, y) = (
            f64::from(line.origin.0 + (label.start + label.end) / 2.0),
            f64::from(line.top() + 1.0),
        );
        assert_eq!(label_at(&layout, 0, x, y), Some(0));
        // Not on the text of the item, nor on a paragraph outside a list.
        let text = caret(&layout, Spot::new(0, 2)).unwrap();
        assert_eq!(label_at(&layout, 0, text.x, y), None);
        let second = &layout.pages[0].lines[1];
        assert!(second.line.label.is_none());
    }

    #[test]
    fn pxv_11_a_dragged_item_goes_at_most_one_level_under_the_item_before() {
        let mut editor = Editor::new(document(&["Intro", "a", "b", "c"]));
        editor
            .edit("List", |edit| {
                let id = |i: usize| edit.document().body().get(i).unwrap().id();
                let (a, c) = (Position::new(id(1), 0), Position::new(id(3), 0));
                let b = Position::new(id(2), 0);
                let style = edit.list_style_or_add("Bullet", desk_model::ListStyle::bullet)?;
                edit.set_list_style(a, c, Some(style))?;
                edit.change_list_level(b, b, 1, false)
            })
            .unwrap();
        let document = editor.document();
        // c after b, which is at the second level: down to the third.
        assert_eq!(list_drop_level(document, 3, 4, 5), 2);
        assert_eq!(list_drop_level(document, 3, 4, -2), 0);
        // c after a: down to the second.
        assert_eq!(list_drop_level(document, 3, 2, 5), 1);
        // a, the first item, stays at the first level at its place, with b
        // under it, and after the paragraph outside the list.
        assert_eq!(list_drop_level(document, 1, 1, 3), 0);
        assert_eq!(list_drop_level(document, 1, 3, 3), 0);
        assert_eq!(list_drop_level(document, 1, 0, 3), 0);
    }

    #[test]
    fn pxv_11_a_dragged_item_goes_between_the_paragraphs_nearest_the_pointer() {
        let editor = Editor::new(document(&["One", "Two", "Three"]));
        let layout = laid_out(editor.document());
        let lines = &layout.pages[0].lines;
        let (first, second, third) = (&lines[0], &lines[1], &lines[2]);
        // Just above the middle of the second paragraph: before it.
        let y = f64::from(second.top() + second.line.height * 0.4);
        let drop = list_drop_at(&layout, 0, None, y).unwrap();
        assert_eq!(drop.before, 1);
        assert_eq!(drop.y, f64::from(second.top()));
        assert!(drop.left <= f64::from(first.origin.0));
        assert!(drop.right > drop.left);
        // Below the last paragraph: after it.
        let y = f64::from(third.bottom() + 20.0);
        assert_eq!(list_drop_at(&layout, 0, None, y).unwrap().before, 3);
        // Above the first: before it.
        assert_eq!(list_drop_at(&layout, 0, None, 0.0).unwrap().before, 0);
    }
}
