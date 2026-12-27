// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The objects on the pages and the text around them (OBJ-01, OBJ-13,
//! OBJ-17).
//!
//! The rules, as Pages '09 places floating objects:
//!
//! - An object fixed on a page is where its frame says, from the top left
//!   corner of the paper. One on a page past the last is drawn on the
//!   last page.
//! - An object that moves with a paragraph goes on the page where the
//!   paragraph starts, its top measured from the top of the paragraph's
//!   first line, and moves with it to the next page or column.
//! - The text goes around the box that holds the object, rotated, with
//!   the room of its wrap margin on every side: on both sides, only on
//!   the side with more room, only on its left or its right, or above and
//!   below it. A piece of a line narrower than
//!   [`desk_text::MIN_SEGMENT_WIDTH`] is left empty. An object that the
//!   text goes through takes no room.

use std::collections::HashMap;
use std::sync::Arc;

use desk_model::{
    Anchor, Document, Length, NumberFormat, Object, ObjectKind, Pin, Shape, VerticalAlignment, Wrap,
};
use desk_text::{Column, FieldValues, LineSpace, ObjectRoom, ParagraphText, TextSystem};

use crate::pages::{Around, DocumentLayout, PlacedLine, Turn, rule_space};

/// What the fields for the page and the pages show in the text of an
/// object: those of the page that it is on (EST-27).
#[derive(Clone, Copy, Debug)]
pub(crate) struct PageNumbers {
    /// The number that the page shows.
    page: u32,
    /// How many pages the document has.
    pages: u32,
    /// How the section of the page writes them.
    format: NumberFormat,
}

impl Default for PageNumbers {
    fn default() -> Self {
        Self {
            page: 1,
            pages: 1,
            format: NumberFormat::Decimal,
        }
    }
}

impl PageNumbers {
    /// What the fields of a text of the page show.
    fn values(self) -> FieldValues {
        FieldValues {
            page: self.page,
            pages: self.pages,
            page_format: self.format,
            ..FieldValues::default()
        }
    }
}

/// An object placed on a page.
#[derive(Clone, Debug)]
pub struct PlacedObject {
    /// The object.
    pub object: Object,
    /// The paragraph of the body it moves with, by index, if it does.
    pub paragraph: Option<usize>,
    /// The left edge of its frame before it is rotated, in points from
    /// the left of the paper.
    pub x: f32,
    /// The top edge of its frame before it is rotated, in points from the
    /// top of the paper.
    pub y: f32,
    /// The width of its frame.
    pub width: f32,
    /// The height of its frame.
    pub height: f32,
    /// The lines of a text box, placed on the page as if it were not
    /// rotated. Their paragraphs are indexes in the text box.
    pub lines: Vec<PlacedLine>,
    /// The objects of a group, placed.
    pub children: Vec<PlacedObject>,
    /// The objects in the lines of its text, placed on the page as its
    /// lines are (W106).
    pub inline: Vec<PlacedObject>,
    /// What the objects above a text box on its page take from its text,
    /// which goes around them as body text does (OBJ-13, OBJ-17).
    pub(crate) wraps: Arc<[Exclusion]>,
    /// The numbers that the fields in its text show.
    pub(crate) numbers: PageNumbers,
    /// Whether its height follows its text (T132).
    pub grows: bool,
    /// The widest that a box as wide as its text gets, and the size that
    /// its text takes, the insets with it (T132).
    pub(crate) widest: Option<f32>,
    pub(crate) natural: Option<(f32, f32)>,
    /// A table laid out, from the top left corner of the frame (TAB-01).
    pub table: Option<Arc<crate::TableLayout>>,
    /// A chart laid out, from the top left corner of the frame (GRF-01).
    pub chart: Option<Arc<crate::ChartLayout>>,
    /// An equation laid out, scaled into the frame (W104).
    pub equation: Option<Arc<crate::EquationLayout>>,
    /// The room its title and caption take above and below it (W122).
    pub room: CaptionRoom,
    /// The lines of its title, placed on the page; their paragraphs are
    /// indexes in the title.
    pub title: Vec<PlacedLine>,
    /// The lines of its caption, placed on the page.
    pub caption: Vec<PlacedLine>,
}

/// The room that the title and the caption of an object take above and
/// below its frame, in points (W122).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CaptionRoom {
    /// Above the frame: the title and the gap under it.
    pub above: f32,
    /// Below the frame: the gap, then the title when it is below, and the
    /// caption.
    pub below: f32,
}

/// The gap between an object and its title or caption, and between a
/// title below and the caption, in points.
pub const CAPTION_GAP: f32 = 4.0;

/// The lines of the paragraphs of a title or a caption, laid out at the
/// width of the object from a top of 0, and the bottom of the last.
fn caption_block(
    document: &Document,
    caption: &desk_model::Caption,
    width: f32,
    numbers: PageNumbers,
    system: &mut TextSystem,
) -> (Vec<PlacedLine>, f32) {
    let values = FieldValues {
        hidden: crate::hidden_changes(document),
        ..numbers.values()
    };
    crate::pages::margin_block(
        document,
        &caption.paragraphs,
        width.max(1.0),
        &values,
        system,
    )
}

/// The room that the title and the caption of an object take (W122).
pub(crate) fn caption_room(
    document: &Document,
    object: &Object,
    system: &mut TextSystem,
) -> CaptionRoom {
    let Some(captions) = object.captions.as_deref() else {
        return CaptionRoom::default();
    };
    let width = object.frame.width.to_pt() as f32;
    // The page is not known yet: its number takes one line in any case.
    let numbers = PageNumbers::default();
    let (above, below) = captions.shown();
    let mut room = CaptionRoom::default();
    if let Some(title) = above {
        room.above = caption_block(document, title, width, numbers, system).1 + CAPTION_GAP;
    }
    for caption in below {
        room.below += CAPTION_GAP + caption_block(document, caption, width, numbers, system).1;
    }
    room
}

/// The lines of the title or the caption of a placed object with other
/// paragraphs, as they are being edited (W122).
pub fn caption_lines(
    document: &Document,
    placed: &PlacedObject,
    title: bool,
    paragraphs: &[desk_model::Paragraph],
    system: &mut TextSystem,
) -> Vec<PlacedLine> {
    let mut placed = placed.clone();
    let Some(captions) = placed.object.captions.as_mut() else {
        return Vec::new();
    };
    Arc::make_mut(captions).get_mut(title).paragraphs = paragraphs.into();
    crate::with_vertical(document, system, |system| {
        lay_out_captions(document, &mut placed, system);
    });
    if title { placed.title } else { placed.caption }
}

/// The title or the caption under a point of the page, of the objects on
/// it from front to back but those of the masters: the index of the
/// object, and whether it is the title.
pub fn caption_at(objects: &[PlacedObject], x: f32, y: f32) -> Option<(usize, bool)> {
    let within = |lines: &[PlacedLine], placed: &PlacedObject| {
        let (Some(first), Some(last)) = (lines.first(), lines.last()) else {
            return false;
        };
        let left = placed.center().0 - placed.width / 2.0;
        (left..=left + placed.width).contains(&x)
            && (first.top() - 1.0..=last.bottom() + 1.0).contains(&y)
    };
    objects
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, o)| !o.object.anchor.is_master())
        .find_map(|(i, o)| {
            if within(&o.title, o) {
                Some((i, true))
            } else if within(&o.caption, o) {
                Some((i, false))
            } else {
                None
            }
        })
}

/// Lays out the title and the caption of a placed object above and below
/// it, at the width of its frame, over the box it takes as it is rotated
/// (W122).
fn lay_out_captions(document: &Document, placed: &mut PlacedObject, system: &mut TextSystem) {
    placed.title.clear();
    placed.caption.clear();
    placed.room = CaptionRoom::default();
    // A text box that hangs in the line takes no room there for them.
    let in_line = placed.object.anchor == Anchor::InText;
    if in_line && hangs(&placed.object) && !floats_in_text(&placed.object) {
        return;
    }
    let Some(captions) = placed.object.captions.clone() else {
        return;
    };
    let (_, y0, _, y1) = placed.bounds();
    let left = placed.center().0 - placed.width / 2.0;
    let (above, below) = captions.shown();
    let mut room = CaptionRoom::default();
    let shift = |lines: Vec<PlacedLine>, top: f32| {
        lines
            .into_iter()
            .map(|mut l| {
                l.origin.0 += left;
                l.origin.1 += top;
                l
            })
            .collect::<Vec<_>>()
    };
    if let Some(title) = above {
        let (lines, bottom) = caption_block(document, title, placed.width, placed.numbers, system);
        room.above = bottom + CAPTION_GAP;
        placed.title = shift(lines, y0 - room.above);
    }
    for caption in below {
        let (lines, bottom) =
            caption_block(document, caption, placed.width, placed.numbers, system);
        let top = y1 + room.below + CAPTION_GAP;
        room.below += CAPTION_GAP + bottom;
        let lines = shift(lines, top);
        if std::ptr::eq(caption, &captions.title) {
            placed.title = lines;
        } else {
            placed.caption = lines;
        }
    }
    placed.room = room;
}

impl PlacedObject {
    /// The height that the text of a text box that grows with it takes,
    /// or the width for vertical text, with the inset before and after;
    /// none for another object (T132).
    pub fn depth_of_text(&self) -> Option<f32> {
        let text = self.object.text_box().filter(|_| self.grows)?;
        let bottom = (self.lines.iter())
            .map(PlacedLine::outer_bottom)
            .reduce(f32::max)?;
        Some(bottom - self.y + text.inset.to_pt() as f32)
    }

    /// The object as wide as its text can make it.
    #[must_use]
    pub fn widened(mut self) -> Self {
        self.width = self.widest.unwrap_or(self.width);
        self
    }

    /// The size that the text of a text box as wide as it takes, with the
    /// inset around it; none for another object (T132).
    pub fn size_of_text(&self) -> Option<(f32, f32)> {
        self.natural
    }

    /// Notes whether its height and its width follow its text.
    fn follow_text(&mut self, document: &Document) {
        self.grows = document.grows(&self.object);
        self.widest = document.widest(&self.object).map(|w| w.to_pt() as f32);
    }

    /// Whether its lines run from top to bottom, turned on the page
    /// (PXV-41).
    pub fn is_turned(&self) -> bool {
        self.lines.iter().any(|line| line.turn.is_some())
    }

    /// Turns lines laid out in its frame as the page shows them, with it
    /// (D-243).
    pub fn turn_lines(&self, lines: &mut [PlacedLine]) {
        if self.object.rotation == 0 {
            return;
        }
        let turn = Turn::around(-self.angle(), self.center());
        for line in lines {
            line.turn = Some(line.turn.map_or(turn, |own| turn.after(own)));
        }
    }

    /// How far its lines go one after the other: down its height, or across
    /// its width for vertical text.
    pub fn depth(&self) -> f32 {
        if self.is_turned() {
            self.width
        } else {
            self.height
        }
    }

    /// Whether a line of the text of a text box is drawn: as in Pages,
    /// those that run past the bottom of the box are not, in the last of
    /// linked boxes too (OBJ-13).
    pub fn shows_line(&self, line: &PlacedLine) -> bool {
        let depth = if line.turn.is_some() {
            self.width
        } else {
            self.height
        };
        line.top() + line.line.height <= self.y + depth + 0.5
    }

    /// Whether an object in the lines of a text box is drawn, as its line
    /// is.
    pub fn shows_inline(&self, inline: &Self) -> bool {
        if self.is_turned() {
            inline.x >= self.x - 0.5
        } else {
            inline.y + inline.height <= self.y + self.height + 0.5
        }
    }

    /// What the fields in its text show, on its page.
    pub fn field_values(&self) -> FieldValues {
        self.numbers.values()
    }

    /// Whether some of its text does not show, for want of room (OBJ-12).
    pub fn clips_text(&self) -> bool {
        if matches!(self.object.kind, ObjectKind::TextBox(_)) {
            return !self.lines.iter().all(|line| self.shows_line(line));
        }
        // The lines of a shape stop where no more fit.
        let paragraphs = self.object.text_box().map(|t| &t.paragraphs[..]);
        let Some([before @ .., last]) = paragraphs else {
            return false;
        };
        let end = (before.len(), last.len());
        let shown = self.lines.last().map(|l| (l.paragraph, l.line.range.end));
        shown.unwrap_or_default() < end
    }

    /// An object placed by itself, with none of what a layout puts in it,
    /// for a picture of its look.
    pub fn alone(object: &Object) -> Self {
        Self::new(object, None, 0.0)
    }

    /// An object placed with its frame moved down by `dy`, as its anchor
    /// says, with the objects of a group moved with it.
    pub(crate) fn new(object: &Object, paragraph: Option<usize>, dy: f32) -> Self {
        let frame = object.frame;
        let children = match &object.kind {
            ObjectKind::Group(objects) => objects
                .iter()
                .map(|o| Self::new(o, paragraph, dy))
                .collect(),
            _ => Vec::new(),
        };
        Self {
            object: object.clone(),
            paragraph,
            x: frame.x.to_pt() as f32,
            y: frame.y.to_pt() as f32 + dy,
            width: frame.width.to_pt() as f32,
            height: frame.height.to_pt() as f32,
            lines: Vec::new(),
            children,
            inline: Vec::new(),
            wraps: Arc::from([]),
            grows: false,
            widest: None,
            natural: None,
            numbers: PageNumbers::default(),
            table: None,
            chart: None,
            equation: None,
            room: CaptionRoom::default(),
            title: Vec::new(),
            caption: Vec::new(),
        }
    }

    /// The objects of a group as they show on the page, turned and flipped
    /// with it, from back to front (B-124 AC-18).
    pub fn members(&self) -> Vec<Self> {
        let show = |child: &Self| {
            let object = self.object.show(&child.object);
            let (from, to) = (child.object.frame, object.frame);
            let mut shown = child.clone();
            shown.move_by(to.x - from.x, to.y - from.y);
            shown.object = object;
            shown
        };
        self.children.iter().map(show).collect()
    }

    /// The lines of a cell of this table, where the page shows them.
    pub fn cell_lines(&self, cell: (u32, u32)) -> Option<Vec<PlacedLine>> {
        let mut cells = self.table.as_ref()?.cells.iter();
        let found = cells.find(|c| (c.row, c.col) == cell)?;
        Some(found.lines_from(self.x, self.y))
    }

    /// This object, or the one inside it, in a group at any depth, with an
    /// identifier.
    pub fn inner_mut(&mut self, id: desk_model::NodeId) -> Option<&mut Self> {
        if self.object.id == id {
            return Some(self);
        }
        self.children.iter_mut().find_map(|c| c.inner_mut(id))
    }

    /// Moves what is placed, with its text and its objects.
    fn move_by(&mut self, across: Length, down: Length) {
        let (dx, dy) = (across.to_pt() as f32, down.to_pt() as f32);
        self.object = desk_model::translated(&self.object, across, down);
        self.x += dx;
        self.y += dy;
        for lines in [&mut self.lines, &mut self.title, &mut self.caption] {
            crate::tables::shift(lines, dx, dy);
        }
        for inner in self.children.iter_mut().chain(&mut self.inline) {
            inner.move_by(across, down);
        }
    }

    /// The box that the object takes with its title and caption, as it
    /// is rotated: left, top, right and bottom (W122).
    pub fn bounds_with_captions(&self) -> (f32, f32, f32, f32) {
        let (x0, y0, x1, y1) = self.bounds();
        if self.room == CaptionRoom::default() {
            return (x0, y0, x1, y1);
        }
        let left = self.center().0 - self.width / 2.0;
        (
            x0.min(left),
            y0 - self.room.above,
            x1.max(left + self.width),
            y1 + self.room.below,
        )
    }

    /// The center of the frame, which it rotates around.
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    /// The angle it is rotated by, in radians, counterclockwise.
    pub fn angle(&self) -> f32 {
        (self.object.rotation as f32 / 100.0).to_radians()
    }

    /// The smallest upright box that holds the object as it is rotated:
    /// left, top, right and bottom. That of a line holds its two ends.
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        let (width, height) = (f64::from(self.width), f64::from(self.height));
        if let Some((start, end)) = self.object.line_ends_in(width, height) {
            let on_page = |(x, y): (f64, f64)| self.to_page(x as f32, y as f32);
            let ((ax, ay), (bx, by)) = (on_page(start), on_page(end));
            return (ax.min(bx), ay.min(by), ax.max(bx), ay.max(by));
        }
        let (cx, cy) = self.center();
        let (sin, cos) = self.angle().sin_cos();
        let half_w = (self.width * cos).abs() / 2.0 + (self.height * sin).abs() / 2.0;
        let half_h = (self.width * sin).abs() / 2.0 + (self.height * cos).abs() / 2.0;
        (cx - half_w, cy - half_h, cx + half_w, cy + half_h)
    }

    /// A point of the page in the frame's own coordinates: from its top
    /// left corner, as if it were not rotated.
    pub fn to_frame(&self, x: f32, y: f32) -> (f32, f32) {
        let (cx, cy) = self.center();
        let (sin, cos) = self.angle().sin_cos();
        let (dx, dy) = (x - cx, y - cy);
        // The page has y going down, so a counterclockwise rotation by a
        // is undone by turning the point clockwise on the screen.
        let fx = dx * cos - dy * sin;
        let fy = dx * sin + dy * cos;
        (fx + self.width / 2.0, fy + self.height / 2.0)
    }

    /// A point of the frame, from its top left corner as if it were not
    /// rotated, on the page.
    pub fn to_page(&self, fx: f32, fy: f32) -> (f32, f32) {
        let (cx, cy) = self.center();
        let (sin, cos) = self.angle().sin_cos();
        let (dx, dy) = (fx - self.width / 2.0, fy - self.height / 2.0);
        (cx + dx * cos + dy * sin, cy - dx * sin + dy * cos)
    }

    /// Whether a point of the page is on the object, or within
    /// `tolerance` of a line (OBJ-21). A shape is hit anywhere in its
    /// frame, but one without a fill or text only on its outline, as
    /// Pages selects it, and a group only on one of its objects
    /// (B-124 AC-18).
    pub fn contains(&self, x: f32, y: f32, tolerance: f32) -> bool {
        let (fx, fy) = self.to_frame(x, y);
        if !self.children.is_empty() {
            // Where the point is in the group, as if it were neither
            // turned nor flipped, as its objects are placed.
            let unflipped = |at: f32, side: f32, flip: bool| if flip { side - at } else { at };
            let x = self.x + unflipped(fx, self.width, self.object.flip_horizontal);
            let y = self.y + unflipped(fy, self.height, self.object.flip_vertical);
            return self.children.iter().any(|c| c.contains(x, y, tolerance));
        }
        let (w, h) = (f64::from(self.width), f64::from(self.height));
        if let Some((a, b)) = self.object.line_ends_in(w, h) {
            let to = |(x, y): (f64, f64)| (x as f32, y as f32);
            return distance_to_segment((fx, fy), to(a), to(b)) <= tolerance;
        }
        if let ObjectKind::Shape(shape @ desk_model::Shape::Connection(_)) = &self.object.kind {
            // Near the line, along its curve.
            let outline = shape.outline(f64::from(self.width), f64::from(self.height));
            let point = |(x, y): (f64, f64)| (x as f32, y as f32);
            return desk_model::flattened(&outline)
                .into_iter()
                .any(|(a, b)| distance_to_segment((fx, fy), point(a), point(b)) <= tolerance);
        }
        let in_frame = fx >= -tolerance
            && fy >= -tolerance
            && fx <= self.width + tolerance
            && fy <= self.height + tolerance;
        if let ObjectKind::Shape(shape) = &self.object.kind
            && self.object.style.fill.is_none()
            && self
                .object
                .text
                .as_ref()
                .is_none_or(|t| t.paragraphs.iter().all(|p| p.is_empty()))
        {
            let stroke = self
                .object
                .style
                .stroke
                .as_ref()
                .map_or(0.0, |s| s.width.to_pt() as f32 / 2.0);
            let outline = shape.outline(f64::from(self.width), f64::from(self.height));
            let point = |(x, y): (f64, f64)| (x as f32, y as f32);
            return in_frame
                && desk_model::flattened(&outline).into_iter().any(|(a, b)| {
                    distance_to_segment((fx, fy), point(a), point(b)) <= tolerance + stroke
                });
        }
        in_frame
    }

    /// The box of the room the object takes from the text, if it takes
    /// any, without the profile of its contour.
    pub(crate) fn exclusion_box(&self) -> Option<Exclusion> {
        if matches!(self.object.wrap, Wrap::Through | Wrap::Behind) {
            return None;
        }
        let margin = self.wrap_margin();
        let (x0, y0, x1, y1) = self.bounds_with_captions();
        Some(Exclusion {
            x0: x0 - margin,
            y0: y0 - margin,
            x1: x1 + margin,
            y1: y1 + margin,
            wrap: self.object.wrap,
            profile: None,
            // As wide as it stands on the page, turned and with its
            // captions.
            width: x1 - x0,
        })
    }

    /// The room the object takes from the text, if it takes any, with the
    /// profile of its contour, which takes the time of its points: only
    /// for an object in the way.
    #[cfg(test)]
    pub(crate) fn exclusion(&self) -> Option<Exclusion> {
        self.exclusion_box().map(|e| self.with_profile(e))
    }

    /// The profile of the contour added to the box of the room it takes.
    pub(crate) fn with_profile(&self, mut e: Exclusion) -> Exclusion {
        // The text goes around the box of an object with a title or a
        // caption, which its contour does not hold (W122).
        if self.room != CaptionRoom::default() {
            return e;
        }
        e.profile = self.profile(self.wrap_margin());
        e
    }

    /// The margin of the wrap, from the outside of the stroke, as in
    /// Pages (OBJ-17).
    fn wrap_margin(&self) -> f32 {
        let stroke = self
            .object
            .style
            .stroke
            .as_ref()
            .map_or(0.0, |s| s.width.to_pt() as f32 / 2.0);
        self.object.wrap_margin.to_pt() as f32 + stroke
    }

    /// The room that the contour of the object takes from the text, band
    /// by band down the page, with the margin around it: each band is
    /// from a top to a bottom, and from a left to a right.
    fn profile(&self, margin: f32) -> Option<Profile> {
        let contour = self.object.contour.as_ref().filter(|c| c.len() >= 3)?;
        let mut bands = Vec::new();
        // Each part apart of the outline takes its own room (B-047).
        let parts: Vec<&[(i32, i32)]> = std::iter::once(contour)
            .chain(self.object.contour_parts.iter())
            .map(|c| &c[..])
            .filter(|c| c.len() >= 3)
            .collect();
        // An outline of a file, or traced from the specks of a picture, may
        // have hundreds of thousands of points and parts. Past a number of
        // parts the text goes around the box. Each part keeps a few points
        // and a share of the rest by its own points, and an even share of
        // the bands, so that none is left out.
        if parts.len() > MAX_PROFILE_PARTS {
            return None;
        }
        let share = parts.len().max(1);
        let total: usize = parts.iter().map(|c| c.len()).sum();
        let spare = MAX_PROFILE_POINTS.saturating_sub(MIN_PART_POINTS * share);
        let most = MAX_PROFILE_BANDS / share as f32;
        for (part, contour) in parts.into_iter().enumerate() {
            let points = MIN_PART_POINTS + spare * contour.len() / total.max(1);
            let mut kept = thinned(contour, points);
            if kept.len() < 3 {
                // A speck of points all in one place, or in a line: its box.
                kept = bounding_box(contour);
            }
            self.part_profile(&kept, margin, part as u16, most, &mut bands);
        }
        Some(bands.into())
    }

    /// The bands of one part of the outline, numbered `part`.
    fn part_profile(
        &self,
        contour: &[(i32, i32)],
        margin: f32,
        part: u16,
        most: f32,
        bands: &mut Vec<(f32, f32, f32, f32, u16)>,
    ) {
        let scale = desk_model::POLYGON_SCALE as f32;
        let points: Vec<(f32, f32)> = contour
            .iter()
            .map(|&(x, y)| {
                self.to_page(
                    x as f32 / scale * self.width,
                    y as f32 / scale * self.height,
                )
            })
            .collect();
        let top = points.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let bottom = points.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        // Bands counted, and widened past a number of them: a margin of a
        // file may make millions, and far down a quarter of a point added
        // to a position no longer moves it.
        let start = top - margin;
        let length = bottom + margin - start;
        let count = (length / PROFILE_BAND).ceil().clamp(0.0, most) as usize;
        let band = (length / count.max(1) as f32).max(PROFILE_BAND);
        for k in 0..count {
            let b0 = start + k as f32 * band;
            let b1 = b0 + band;
            // The contour grown by the margin all around, as Pages grows
            // it: a point of the contour takes the room of a circle of the
            // margin around it, so that the room ends round over the top
            // and bottom of a round picture (OBJ-17).
            let mut span: Option<(f32, f32)> = None;
            let mut take = |x: f32, y: f32| {
                let dy = if y < b0 {
                    b0 - y
                } else if y > b1 {
                    y - b1
                } else {
                    0.0
                };
                if dy > margin {
                    return;
                }
                let reach = (margin * margin - dy * dy).max(0.0).sqrt();
                let (s, t) = (x - reach, x + reach);
                span = Some(span.map_or((s, t), |(a, b)| (a.min(s), b.max(t))));
            };
            let (lo, hi) = (b0 - margin, b1 + margin);
            for (i, &a) in points.iter().enumerate() {
                let b = points[(i + 1) % points.len()];
                let (ya, yb) = (a.1.min(b.1), a.1.max(b.1));
                if yb < lo || ya > hi {
                    continue;
                }
                let at = |y: f32| {
                    if (b.1 - a.1).abs() < f32::EPSILON {
                        (a.0, y)
                    } else {
                        (a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1), y)
                    }
                };
                if (b.1 - a.1).abs() < f32::EPSILON {
                    take(a.0, a.1);
                    take(b.0, b.1);
                    continue;
                }
                // The edge where it is near the band, at its ends, where
                // it crosses the band and in steps above and below it.
                let (from, to) = (lo.max(ya), hi.min(yb));
                let mut ys = vec![from, to];
                ys.extend([b0, b1].into_iter().filter(|y| (from..=to).contains(y)));
                for k in 1..PROFILE_STEPS {
                    ys.push(from + (to - from) * k as f32 / PROFILE_STEPS as f32);
                }
                for y in ys {
                    let (x, y) = at(y);
                    take(x, y);
                }
            }
            if let Some(span) = span {
                bands.push((b0, b1, span.0, span.1, part));
            }
        }
    }
}

/// A floating object of a document, with what it moves with.
#[derive(Clone, Debug)]
pub(crate) struct Floating {
    pub object: Object,
    pub anchor: Place,
    /// Where it is pinned in the paragraph it moves with (B-313).
    pub pin: Pin,
    /// The room of its title and caption (W122).
    pub room: CaptionRoom,
}

impl Floating {
    /// The object placed with its frame moved down by `dy`, with the room
    /// of its title and caption.
    pub(crate) fn place(&self, paragraph: Option<usize>, dy: f32) -> PlacedObject {
        let mut placed = PlacedObject::new(&self.object, paragraph, dy);
        placed.room = self.room;
        placed
    }
}

/// Where a floating object goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Place {
    /// On a page or a sheet, by index.
    Page(usize),
    /// With a paragraph of the text laid out, by index.
    Paragraph(usize),
}

/// The floating objects of a document. An object whose paragraph is gone
/// stays on the first page.
pub(crate) fn floating(document: &Document, system: &mut TextSystem) -> Arc<Vec<Floating>> {
    let objects = document.objects();
    if objects.is_empty() {
        return Arc::default();
    }
    let indexes: HashMap<desk_model::NodeId, usize> = document
        .body()
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id(), i))
        .collect();
    let sheets: HashMap<desk_model::NodeId, usize> = document
        .sheets()
        .map(|sheets| sheets.iter().zip(0..).map(|(s, i)| (s.id, i)).collect())
        .unwrap_or_default();
    let marks = document.object_marks();
    // Those in the texts of objects go with their lines too (W106).
    let in_texts: std::collections::HashSet<desk_model::NodeId> =
        desk_model::objects_in_texts(objects.iter())
            .into_iter()
            .collect();
    Arc::new(
        objects
            .iter()
            // Objects in the text are placed with their lines, but those
            // that float with their paragraph, and those of the masters on
            // every page of their sections.
            .filter(|object| {
                (object.anchor != Anchor::InText
                    || (floats_in_text(object)
                        && (marks.contains_key(&object.id) || !in_texts.contains(&object.id))))
                    && !object.anchor.is_master()
            })
            .map(|object| Floating {
                room: caption_room(document, object, system),
                object: object.clone(),
                pin: match object.anchor {
                    Anchor::Paragraph(_, pin) => pin,
                    _ => Pin::START,
                },
                anchor: match object.anchor {
                    Anchor::Page(page) => Place::Page(page as usize),
                    Anchor::Paragraph(id, _) => indexes
                        .get(&id)
                        .map_or(Place::Page(0), |&i| Place::Paragraph(i)),
                    Anchor::InText => marks
                        .get(&object.id)
                        .and_then(|at| indexes.get(&at.paragraph))
                        .map_or(Place::Page(0), |&i| Place::Paragraph(i)),
                    Anchor::Sheet(id) => Place::Page(sheets.get(&id).copied().unwrap_or(0)),
                    Anchor::Master(..) => Place::Page(0),
                },
            })
            .collect(),
    )
}

/// Puts the objects of the master of each section behind everything else
/// on the pages that show the headers and footers of that section, but
/// for the pages left blank (INT-05, EST-16).
pub(crate) fn place_master_objects(document: &Document, layout: &mut crate::DocumentLayout) {
    let masters: Vec<&Object> = document
        .objects()
        .iter()
        .filter(|o| o.anchor.is_master())
        .collect();
    if masters.is_empty() {
        return;
    }
    for index in 0..layout.pages.len() {
        if layout.pages[index].blank {
            continue;
        }
        let section = layout.pages[index].section;
        let key = layout.section_margins.get(section).copied().flatten();
        // The pages of the section it is: the first, a left page or any
        // other, as for its header (EST-19).
        let pages = crate::margin_of_page(layout, index, desk_model::MarginKind::Header)
            .0
            .pages;
        let placed: Vec<PlacedObject> = masters
            .iter()
            .filter(|o| o.anchor == Anchor::Master(key, pages))
            .map(|o| PlacedObject::new(o, None, 0.0))
            .collect();
        layout.pages[index].objects.splice(0..0, placed);
    }
}

/// The bands of a contour down the page, each from a top to a bottom and
/// from a left to a right, in points, and the part of the outline it is of.
pub(crate) type Profile = Arc<[(f32, f32, f32, f32, u16)]>;

/// How tall the bands of the contour of an object are, in points.
const PROFILE_BAND: f32 = 0.25;

/// The four corners of the box of a contour.
fn bounding_box(contour: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for &(x, y) in contour {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

/// At most about `most` points of a contour, in their order: of each run
/// of points, those that reach furthest up, down, left and right, so that
/// the outline keeps its extent and a zigzag its teeth.
fn thinned(contour: &[(i32, i32)], most: usize) -> Vec<(i32, i32)> {
    if contour.len() <= most {
        return contour.to_vec();
    }
    let run = (contour.len() * 4).div_ceil(most.max(4));
    let mut kept = Vec::with_capacity(most + 4);
    for chunk in contour.chunks(run) {
        let mut ends: Vec<usize> = Vec::with_capacity(4);
        let pick = |key: fn(&(i32, i32)) -> i32, max: bool| {
            let found = chunk.iter().enumerate().map(|(i, p)| (key(p), i));
            if max { found.max() } else { found.min() }.map(|(_, i)| i)
        };
        ends.extend(pick(|p| p.0, false));
        ends.extend(pick(|p| p.0, true));
        ends.extend(pick(|p| p.1, false));
        ends.extend(pick(|p| p.1, true));
        ends.sort_unstable();
        ends.dedup();
        kept.extend(ends.into_iter().filter_map(|i| chunk.get(i).copied()));
    }
    kept
}

/// The most bands of the profile of an object, all its parts together, each
/// part an even share: enough for one part down a page at a quarter of a
/// point each; a part taller, or of an outline of many parts, gets wider
/// ones.
const MAX_PROFILE_BANDS: f32 = 20_000.0;

/// The fewest points of each part of an outline that its profile goes
/// through, when the parts together have more than [`MAX_PROFILE_POINTS`].
const MIN_PART_POINTS: usize = 4;

/// The most points of an outline, all its parts together, that its profile
/// goes through, about: each part keeps some, and a share of the rest by
/// its own points.
const MAX_PROFILE_POINTS: usize = 2048;

/// The most parts apart of an outline that the text goes between.
const MAX_PROFILE_PARTS: usize = 256;

/// The most objects that the text of a box goes around, from the top.
const MAX_WRAPS: usize = 256;

/// How many steps an edge of a contour near a band is taken in.
const PROFILE_STEPS: usize = 8;

/// The room that an object takes from the text, in points on the page:
/// its box, and the bands of its contour when the text wraps tightly
/// around it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Exclusion {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub wrap: Wrap,
    pub profile: Option<Profile>,
    /// How wide the object is, without the room around it, which
    /// chooses an Automatic wrap by the width of the column (B-085).
    pub width: f32,
}

impl Exclusion {
    /// The left and right of the room it takes from a line from `y0` to
    /// `y1`, or none when it takes none there.
    fn span(&self, y0: f32, y1: f32) -> Option<(f32, f32)> {
        self.spans(y0, y1)
            .into_iter()
            .reduce(|(s, t), (a, b)| (s.min(a), t.max(b)))
    }

    /// The left and right of the room that each part of it takes from a
    /// line from `y0` to `y1`, left to right, merged where they meet.
    fn spans(&self, y0: f32, y1: f32) -> Vec<(f32, f32)> {
        if self.y1 <= y0 || self.y0 >= y1 {
            return Vec::new();
        }
        let Some(bands) = &self.profile else {
            return vec![(self.x0, self.x1)];
        };
        let mut parts: Vec<(u16, f32, f32)> = Vec::new();
        for b in bands.iter().filter(|b| b.1 > y0 && b.0 < y1) {
            match parts.iter_mut().find(|p| p.0 == b.4) {
                Some(p) => (p.1, p.2) = (p.1.min(b.2), p.2.max(b.3)),
                None => parts.push((b.4, b.2, b.3)),
            }
        }
        parts.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut spans: Vec<(f32, f32)> = Vec::new();
        for (_, a, b) in parts {
            match spans.last_mut() {
                Some(last) if a <= last.1 => last.1 = last.1.max(b),
                _ => spans.push((a, b)),
            }
        }
        spans
    }
}

/// The part of a paragraph on one page or column: from a height of the
/// paragraph down, where the paragraph is on the page and what takes room
/// there.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Piece {
    /// The height in the paragraph where the part starts.
    pub from: f32,
    /// The left of the column on the page.
    pub left: f32,
    /// Where the top of the paragraph would be on the page.
    pub origin: f32,
    /// The objects in the way.
    pub exclusions: Arc<[Exclusion]>,
    /// The shape whose outline the column is in, when it has columns.
    pub inside: Option<Arc<ShapeSpace>>,
}

impl Piece {
    /// Whether the column is free all the way across and down.
    pub fn is_free(&self) -> bool {
        self.exclusions.is_empty() && self.inside.is_none()
    }
}

/// A column with objects in it, part by part of a paragraph.
pub(crate) struct WrapSpace<'a> {
    pub width: f32,
    pub pieces: &'a [Piece],
}

impl LineSpace for WrapSpace<'_> {
    fn width(&self) -> f32 {
        self.width
    }

    fn segments(&self, top: f32, height: f32) -> Vec<(f32, f32)> {
        let Some(piece) = self
            .pieces
            .iter()
            .rev()
            .find(|p| p.from <= top + 0.001)
            .or(self.pieces.first())
        else {
            return vec![(0.0, self.width)];
        };
        free_segments(piece, self.width, top, height)
    }

    /// Below the last part, under its objects, the column is free.
    fn uniform_below(&self) -> Option<f32> {
        let Some(last) = self.pieces.last() else {
            return Some(f32::NEG_INFINITY);
        };
        let below = last
            .exclusions
            .iter()
            .map(|e| e.y1)
            .chain(last.inside.as_ref().map(|space| space.bottom()))
            .map(|bottom| bottom - last.origin)
            .fold(last.from, f32::max);
        Some(below)
    }
}

/// The pieces of a column of a width that the objects of a part of a
/// paragraph leave free, for a line from `top` that is `height` tall.
fn free_segments(piece: &Piece, width: f32, top: f32, height: f32) -> Vec<(f32, f32)> {
    let (y0, y1) = (piece.origin + top, piece.origin + top + height);
    let mut free = match &piece.inside {
        Some(space) => space.within(piece.left, width, y0, height),
        None => vec![(0.0f32, width)],
    };
    for e in piece.exclusions.iter() {
        if free.is_empty() {
            break;
        }
        if e.y1 <= y0 || e.y0 >= y1 || e.x1 <= piece.left || e.x0 >= piece.left + width {
            continue;
        }
        let wrap = e.wrap.in_column(f64::from(e.width), f64::from(width));
        // On both sides, the text also runs between the parts of an
        // outline apart, as in Pages 15.4 (B-047).
        if wrap == Wrap::Both {
            for (x0, x1) in e.spans(y0, y1) {
                free = cut(free, x0 - piece.left, x1 - piece.left);
            }
            continue;
        }
        let Some((x0, x1)) = e.span(y0, y1) else {
            continue;
        };
        let (a, b) = (x0 - piece.left, x1 - piece.left);
        if b <= 0.0 || a >= width {
            continue;
        }
        let (cut0, cut1) = match wrap {
            Wrap::Both | Wrap::Automatic => (a, b),
            // The text only on the left of the object.
            Wrap::Left => (a, f32::INFINITY),
            Wrap::Right => (f32::NEG_INFINITY, b),
            Wrap::Largest => {
                if a >= width - b {
                    (a, f32::INFINITY)
                } else {
                    (f32::NEG_INFINITY, b)
                }
            }
            Wrap::AboveAndBelow => (f32::NEG_INFINITY, f32::INFINITY),
            Wrap::Through | Wrap::Behind => continue,
        };
        free = cut(free, cut0, cut1);
    }
    free.into_iter().map(|(s, t)| (s, t - s)).collect()
}

/// What is left of the pieces `free`, each from a left to a right, once
/// what is from `cut0` to `cut1` is taken out, without those too narrow for
/// a line: what rounding leaves beside a box as wide as the column kept the
/// other boxes over it in the search for room (S-034).
fn cut(free: Vec<(f32, f32)>, cut0: f32, cut1: f32) -> Vec<(f32, f32)> {
    free.into_iter()
        .flat_map(|(s, t)| {
            let mut out = Vec::with_capacity(2);
            if cut0 > s {
                out.push((s, cut0.min(t)));
            }
            if cut1 < t {
                out.push((cut1.max(s), t));
            }
            out
        })
        .filter(|(s, t)| t - s >= desk_text::MIN_SEGMENT_WIDTH)
        .collect()
}

/// Whether an exclusion is in the way of a column from `left` to `right`
/// below `top` on its page.
pub(crate) fn in_the_way(e: &Exclusion, left: f32, right: f32, top: f32) -> bool {
    e.y1 > top && e.x1 > left && e.x0 < right
}

/// Whether an object in the text hangs from the top of its line instead
/// of standing on its baseline: a text box, as Pages places one (OBJ-14).
fn hangs(object: &Object) -> bool {
    matches!(object.kind, ObjectKind::TextBox(_))
}

/// Whether an object in the text floats with its paragraph instead: a
/// text box that the text wraps around, which Pages centers in the column
/// at the top of its paragraph, and the text of the paragraph goes around
/// it (OBJ-14).
pub(crate) fn floats_in_text(object: &Object) -> bool {
    object.anchor == Anchor::InText
        && hangs(object)
        && !matches!(object.wrap, Wrap::Through | Wrap::Behind)
}

/// The rooms of objects in the text, by object.
pub(crate) type InlineRooms = HashMap<desk_model::NodeId, ObjectRoom>;

/// The rooms of the objects in the text of a document, for the marks that
/// hold their places (OBJ-01); none when it has none.
pub(crate) fn inline_sizes(
    document: &Document,
    system: &mut TextSystem,
) -> Option<Arc<InlineRooms>> {
    let sizes: HashMap<_, _> = document
        .objects()
        .iter()
        .filter(|o| o.anchor == Anchor::InText)
        .map(|o| {
            let floats = floats_in_text(o);
            (o.id, inline_size(document, o, floats, true, system))
        })
        .collect();
    (!sizes.is_empty()).then(|| Arc::new(sizes))
}

/// The room of an object in the line of a text, as wide as its frame or,
/// when it floats with its paragraph, as nothing; as high as its frame
/// with its title and caption when they show there (W122).
fn inline_size(
    document: &Document,
    o: &Object,
    floats: bool,
    captions: bool,
    system: &mut TextSystem,
) -> ObjectRoom {
    // A text box in the text hangs from the top of its line, as in
    // Pages, and does not make the line taller; one that floats with its
    // paragraph takes no room in the line (OBJ-14).
    let room = if !captions || hangs(o) || floats {
        CaptionRoom::default()
    } else {
        caption_room(document, o, system)
    };
    let captions = desk_model::Length::from_pt(f64::from(room.above + room.below));
    let height = if hangs(o) {
        desk_model::Length::ZERO
    } else if is_sound(o) {
        o.frame.height + desk_model::Length::from_pt(SOUND_HEADROOM) + captions
    } else {
        o.frame.height + captions
    };
    let width = if floats {
        desk_model::Length::ZERO
    } else if is_sound(o) {
        o.frame.width + desk_model::Length::from_pt(SOUND_SIDE_ROOM)
    } else {
        o.frame.width
    };
    let below = if captions == desk_model::Length::ZERO {
        below_baseline(document, o, system)
    } else {
        desk_model::Length::ZERO
    };
    ObjectRoom {
        width,
        height,
        below,
    }
}

/// How much of an object in the text is below the baseline of its line: an
/// equation shares the baseline, and the others stand on it. One whose
/// caption stands there does too (B-124-equations AC-9).
fn below_baseline(
    document: &Document,
    object: &Object,
    system: &mut TextSystem,
) -> desk_model::Length {
    match &object.kind {
        ObjectKind::Equation(equation) => {
            crate::lay_out_equation(document, equation, system).below(object.frame)
        }
        _ => desk_model::Length::ZERO,
    }
}

/// The rooms of the objects in the text of a text box or a shape, for their
/// marks in its paragraphs (W106): each in the line, as none floats with a
/// paragraph there. None when it has none. In vertical text an object stays
/// upright, so it takes its height along the line.
fn text_object_sizes(
    document: &Document,
    paragraphs: &[desk_model::Paragraph],
    turned: bool,
    system: &mut TextSystem,
) -> Option<Arc<InlineRooms>> {
    let sizes: HashMap<_, _> = desk_model::marks_in(paragraphs)
        .into_iter()
        .filter_map(|(id, _)| document.objects().get(id))
        .filter(|o| o.anchor == Anchor::InText)
        .map(|o| {
            let room = inline_size(document, o, false, false, system);
            if !turned {
                return (o.id, room);
            }
            let across = if hangs(o) {
                desk_model::Length::ZERO
            } else {
                o.frame.width
            };
            let room = ObjectRoom {
                width: o.frame.height,
                height: across,
                below: desk_model::Length::ZERO,
            };
            (o.id, room)
        })
        .collect();
    (!sizes.is_empty()).then(|| Arc::new(sizes))
}

/// The objects in the lines of the text of a text box or a shape, placed
/// where the lines put their marks, as those of the body are (W106).
fn text_objects(
    document: &Document,
    paragraphs: &[desk_model::Paragraph],
    lines: &[PlacedLine],
    system: &mut TextSystem,
) -> Vec<PlacedObject> {
    let marks = desk_model::marks_in(paragraphs);
    if marks.is_empty() {
        return Vec::new();
    }
    let index: HashMap<desk_model::NodeId, usize> = paragraphs
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id(), i))
        .collect();
    let mut out = Vec::new();
    for (id, at) in marks {
        let (Some(&paragraph), Some(object)) =
            (index.get(&at.paragraph), document.objects().get(id))
        else {
            continue;
        };
        if object.anchor != Anchor::InText {
            continue;
        }
        let Some(line) = lines
            .iter()
            .find(|l| l.paragraph == paragraph && l.line.range.contains(&at.offset))
        else {
            continue;
        };
        let mut placed = PlacedObject::new(object, None, 0.0);
        placed.x = line.origin.0 + line.line.caret_x(at.offset);
        if let Some(turn) = line.turn {
            let depth = if hangs(object) {
                line.top()
            } else {
                line.baseline() - placed.width
            };
            let (right, top) = turn.on_page(placed.x, depth);
            (placed.x, placed.y) = (right - placed.width, top);
            out.push(placed);
            continue;
        }
        placed.y = if hangs(object) {
            line.top()
        } else {
            let below = below_baseline(document, object, system).to_pt() as f32;
            line.baseline() + below - placed.height
        };
        out.push(placed);
    }
    out
}

/// How much higher than a sound in the text Pages 15.4 makes its line,
/// in points (B-025): in the PDF of `obj-18-audio-video` the line of a
/// sound 53 points high is 7.23 points taller than the sound, while a movie
/// takes its own height. The sound stands on the baseline under that room.
const SOUND_HEADROOM: f64 = 7.23;

/// How much wider than a sound in the text Pages 15.4 leaves its room, in
/// points: in the PDF of `obj-18-sound-sizes` the words after a sound 53
/// points wide start 7 points further on than in that of Pages '09, at
/// every size of text (B-025).
const SOUND_SIDE_ROOM: f64 = 7.0;

/// Whether an object is a sound, whose line Pages 15.4 makes taller and
/// wider.
fn is_sound(object: &Object) -> bool {
    matches!(&object.kind, ObjectKind::Media(media) if media.is_sound())
}

/// Puts the objects in the text on the pages, where the lines put their
/// marks: from the left of the mark, standing on the baseline (OBJ-01).
pub fn place_inline_objects(
    document: &Document,
    layout: &mut DocumentLayout,
    system: &mut TextSystem,
) {
    if !document
        .objects()
        .iter()
        .any(|o| o.anchor == Anchor::InText)
    {
        return;
    }
    // The room of the titles and captions of those standing in the lines
    // (W122).
    let rooms: HashMap<desk_model::NodeId, CaptionRoom> = document
        .objects()
        .iter()
        .filter(|o| o.anchor == Anchor::InText && o.captions.is_some() && !hangs(o))
        .map(|o| (o.id, caption_room(document, o, system)))
        .collect();
    let shares = |o: &&Object| matches!(o.kind, ObjectKind::Equation(_));
    let below: HashMap<desk_model::NodeId, f32> = document
        .objects()
        .iter()
        .filter(|o| o.anchor == Anchor::InText)
        .filter(shares)
        .map(|o| (o.id, below_baseline(document, o, system).to_pt() as f32))
        .collect();
    let indexes: HashMap<desk_model::NodeId, usize> = document
        .body()
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id(), i))
        .collect();
    // The marks of each paragraph, by index: their offsets and objects.
    let mut marks: HashMap<usize, Vec<(usize, &Object)>> = HashMap::new();
    for (id, at) in document.object_marks() {
        if let (Some(&paragraph), Some(object)) =
            (indexes.get(&at.paragraph), document.objects().get(id))
            && object.anchor == Anchor::InText
            && !floats_in_text(object)
        {
            marks
                .entry(paragraph)
                .or_default()
                .push((at.offset, object));
        }
    }
    // Those in the lines of headers, footers and notes (EST-12, EST-13),
    // by the identifier of their paragraph.
    let mut story_marks: HashMap<desk_model::NodeId, Vec<(usize, &Object)>> = HashMap::new();
    for (id, (_, at)) in document.story_object_marks() {
        if let Some(object) = document.objects().get(id)
            && object.anchor == Anchor::InText
        {
            story_marks
                .entry(at.paragraph)
                .or_default()
                .push((at.offset, object));
        }
    }
    let place = |line: &PlacedLine, found: &[(usize, &Object)], paragraph: Option<usize>| {
        found
            .iter()
            .filter(|(offset, _)| line.line.range.contains(offset))
            .map(|&(offset, object)| {
                let mut at = PlacedObject::new(object, paragraph, 0.0);
                at.x = line.origin.0 + line.line.caret_x(offset);
                at.y = if hangs(object) {
                    line.top()
                } else {
                    // Its caption stands on the baseline, under it (W122).
                    at.room = rooms.get(&object.id).copied().unwrap_or_default();
                    let below = match at.room == CaptionRoom::default() {
                        true => below.get(&object.id).copied().unwrap_or_default(),
                        false => 0.0,
                    };
                    line.baseline() + below - at.room.below - at.height
                };
                at
            })
            .collect::<Vec<_>>()
    };
    for index in 0..layout.pages.len() {
        let mut placed = Vec::new();
        let page = &layout.pages[index];
        for line in &page.lines {
            if let Some(found) = marks.get(&line.paragraph) {
                placed.extend(place(line, found, Some(line.paragraph)));
            }
        }
        if !story_marks.is_empty() {
            for (line, margin) in page.margin_lines.iter().zip(&page.margin_places) {
                let (_, section) = crate::margin_of_page(layout, index, margin.kind);
                let paragraphs = document.section_headers_footers(section).get(*margin);
                if let Some(found) = paragraphs
                    .get(line.paragraph)
                    .and_then(|p| story_marks.get(&p.id()))
                {
                    placed.extend(place(line, found, None));
                }
            }
            for (line, part) in page.note_lines.iter().zip(&page.note_parts) {
                let found = layout
                    .notes
                    .get(line.paragraph)
                    .and_then(|id| document.notes().get(*id))
                    .and_then(|note| note.paragraphs.get(*part))
                    .and_then(|p| story_marks.get(&p.id()));
                if let Some(found) = found {
                    placed.extend(place(line, found, None));
                }
            }
        }
        // They are part of the text, under what floats over it.
        layout.pages[index].objects.splice(0..0, placed);
    }
}

/// What the objects above each text box of a page take from its text, for
/// each object of the page. The room and the contour of an object are found
/// once, and a box keeps only those its text can meet: a file may have
/// thousands of boxes on a page (S-030).
fn wraps_of_boxes(
    objects: &[PlacedObject],
    head_of: &dyn Fn(desk_model::NodeId) -> desk_model::NodeId,
) -> Vec<Arc<[Exclusion]>> {
    let is_box = |o: &PlacedObject| matches!(o.object.kind, ObjectKind::TextBox(_));
    if !objects.iter().any(is_box) {
        return vec![Arc::from([]); objects.len()];
    }
    let rooms: Vec<(Option<Exclusion>, Option<desk_model::NodeId>)> = objects
        .iter()
        .map(|o| (o.exclusion_box(), is_box(o).then(|| head_of(o.object.id))))
        .collect();
    let mut whole: Vec<Option<Exclusion>> = vec![None; objects.len()];
    objects
        .iter()
        .enumerate()
        .map(|(i, placed)| {
            let head = rooms[i].1;
            if head.is_none() {
                return Arc::from([]);
            }
            let (left, right) = (placed.x, placed.x + placed.width);
            let mut above: Vec<usize> = (i + 1..objects.len())
                .filter(|&k| rooms[k].1 != head)
                .filter(|&k| {
                    let room = rooms[k].0.as_ref();
                    room.is_some_and(|e| in_the_way(e, left, right, placed.y))
                })
                .collect();
            if above.len() > MAX_WRAPS {
                let top = |k: &usize| rooms[*k].0.as_ref().map_or(f32::MAX, |e| e.y0);
                above.sort_by(|a, b| top(a).total_cmp(&top(b)));
                above.truncate(MAX_WRAPS);
            }
            above
                .into_iter()
                .filter_map(|k| {
                    if whole[k].is_none() {
                        whole[k] = rooms[k].0.clone().map(|e| objects[k].with_profile(e));
                    }
                    whole[k].clone()
                })
                .collect()
        })
        .collect()
}

/// Lays out the text of the text boxes on the pages of a layout (OBJ-13):
/// inside the frame less its inset, from the top, as a column without a
/// bottom.
pub fn place_object_text(
    document: &Document,
    layout: &mut DocumentLayout,
    system: &mut TextSystem,
) {
    // Where each object is placed, to find the boxes linked to a first.
    let mut at: HashMap<desk_model::NodeId, (usize, usize)> = HashMap::new();
    for (p, page) in layout.pages.iter().enumerate() {
        for (i, placed) in page.objects.iter().enumerate() {
            at.insert(placed.object.id, (p, i));
        }
    }
    // Pages takes from the text of a box the room of the objects above it
    // on its page that the text wraps around, other than the boxes linked
    // to it.
    // The heads of all the boxes, found once: each by itself goes through
    // all the objects.
    let heads = document.text_box_heads();
    let head_of = |id: desk_model::NodeId| heads.get(&id).copied().unwrap_or(id);
    let pages = layout.pages.len() as u32;
    for page in &mut layout.pages {
        let wraps = wraps_of_boxes(&page.objects, &head_of);
        let numbers = PageNumbers {
            page: page.number,
            pages,
            format: layout
                .sections
                .get(page.section)
                .map_or(layout.setup.section.number_format, |s| s.number_format),
        };
        for (placed, wraps) in page.objects.iter_mut().zip(wraps) {
            placed.wraps = wraps;
            placed.numbers = numbers;
            placed.follow_text(document);
        }
    }
    for p in 0..layout.pages.len() {
        for i in 0..layout.pages[p].objects.len() {
            let placed = &layout.pages[p].objects[i];
            let id = placed.object.id;
            if !matches!(placed.object.kind, ObjectKind::TextBox(_)) {
                lay_out_text(document, &mut layout.pages[p].objects[i], system);
                continue;
            }
            // The lines of a box come through its chain, its title and
            // caption by themselves (W122).
            lay_out_captions(document, &mut layout.pages[p].objects[i], system);
            let placed = &layout.pages[p].objects[i];
            let ObjectKind::TextBox(text) = &placed.object.kind else {
                continue;
            };
            if document.objects().get(id).is_none() || head_of(id) != id {
                continue;
            }
            let paragraphs = text.paragraphs.clone();
            let chain: Vec<(usize, usize)> = document
                .text_box_chain(id)
                .iter()
                .filter_map(|b| at.get(b).copied())
                .collect();
            let boxes: Vec<PlacedObject> = chain
                .iter()
                .map(|&(p, i)| layout.pages[p].objects[i].clone())
                .collect();
            let refs: Vec<&PlacedObject> = boxes.iter().collect();
            let flowed = flow_text_boxes(document, &refs, &paragraphs, system);
            for ((p, i), lines) in chain.into_iter().zip(flowed) {
                let placed = &mut layout.pages[p].objects[i];
                placed.inline = text_objects(document, &paragraphs, &lines, system);
                for object in &mut placed.inline {
                    object.numbers = placed.numbers;
                    lay_out_text_within(document, object, system, 1);
                }
                placed.lines = lines;
                placed.natural = natural_size(document, placed, &paragraphs, system);
            }
        }
    }
}

fn lay_out_text(document: &Document, placed: &mut PlacedObject, system: &mut TextSystem) {
    lay_out_text_within(document, placed, system, 0);
    lay_out_captions(document, placed, system);
}

/// How deep the objects in the texts of objects are laid out, each in the
/// text of the one before (W106): a mark in the text of its own object
/// goes no deeper.
const NESTED_TEXT_DEPTH: usize = 16;

/// Lays out the content of an object placed in the texts of `depth`
/// others.
fn lay_out_text_within(
    document: &Document,
    placed: &mut PlacedObject,
    system: &mut TextSystem,
    depth: usize,
) {
    for child in &mut placed.children {
        child.numbers = placed.numbers;
        child.follow_text(document);
        lay_out_text_within(document, child, system, depth);
    }
    match &placed.object.kind {
        ObjectKind::Table(table) => {
            let locale = document.locale();
            let values = placed.numbers.values();
            let laid = match crate::tables::edited_cell(placed.object.id) {
                Some(edited) => {
                    let known = (&locale, &edited.values);
                    let edited = Some(&*edited);
                    crate::tables::lay_out_typed(document, table, system, known, &values, edited)
                }
                None => {
                    let now = desk_model::table::now();
                    crate::lay_out_table(document, table, system, &locale, now, &values)
                }
            };
            // The objects in the lines of its cells, on the page where
            // the cells put them (W106).
            placed.inline = Vec::new();
            if depth < NESTED_TEXT_DEPTH {
                for cell in &laid.cells {
                    for (id, (x, y, w, h)) in &cell.objects {
                        let Some(object) = document.objects().get(*id) else {
                            continue;
                        };
                        let mut inner = PlacedObject::new(object, None, 0.0);
                        inner.x = placed.x + x;
                        inner.y = placed.y + y;
                        inner.width = *w;
                        inner.height = *h;
                        inner.numbers = placed.numbers;
                        lay_out_text_within(document, &mut inner, system, depth + 1);
                        placed.inline.push(inner);
                    }
                }
            }
            let laid = Arc::new(laid);
            crate::table_reuse::keep(&laid);
            placed.table = Some(laid);
            return;
        }
        ObjectKind::Chart(chart) => {
            let locale = document.locale();
            let now = desk_model::table::now();
            let shown = document.chart_shown(placed.object.id, chart, now, &locale);
            let laid = crate::lay_out_chart(
                document,
                &shown,
                placed.width,
                placed.height,
                system,
                &locale,
            );
            placed.chart = Some(Arc::new(laid));
            return;
        }
        ObjectKind::Equation(equation) => {
            let laid = crate::lay_out_equation(document, equation, system);
            placed.equation = Some(Arc::new(laid));
            return;
        }
        _ => {}
    }
    let Some(text) = placed.object.text_box() else {
        return;
    };
    let paragraphs = text.paragraphs.clone();
    placed.lines = text_box_lines(document, placed, &paragraphs, system);
    placed.natural = natural_size(document, placed, &paragraphs, system);
    if depth < NESTED_TEXT_DEPTH {
        placed.inline = text_objects(document, &paragraphs, &placed.lines, system);
        for object in &mut placed.inline {
            object.numbers = placed.numbers;
            lay_out_text_within(document, object, system, depth + 1);
        }
    }
}

/// The size of a text box as wide as its longest line, which breaks at the
/// widest that the box gets, and as tall as its text. None for a box that
/// keeps its width.
fn natural_size(
    document: &Document,
    placed: &PlacedObject,
    paragraphs: &[desk_model::Paragraph],
    system: &mut TextSystem,
) -> Option<(f32, f32)> {
    let widest = placed.widest?;
    let mut wide = placed.clone().widened();
    let (_, inner) = *text_columns(&wide).first()?;
    wide.lines = text_box_lines(document, &wide, paragraphs, system);
    // Each line has the column less its indents.
    let longest = (wide.lines.iter())
        .map(|placed| inner - placed.line.width + placed.line.advance)
        .reduce(f32::max)?
        .clamp(desk_text::MIN_SEGMENT_WIDTH, inner);
    // A little more, for the last word of the line to fit again.
    let width = (widest - inner + longest + 0.05).min(widest);
    Some((width, wide.depth_of_text()?))
}

/// The lines of paragraphs laid out in a text box placed on a page, as if
/// it were not rotated, with the styles of a document: those of the text
/// box, or those being edited in it (OBJ-13).
pub fn text_box_lines(
    document: &Document,
    placed: &PlacedObject,
    paragraphs: &[desk_model::Paragraph],
    system: &mut TextSystem,
) -> Vec<PlacedLine> {
    flow_text_boxes(document, &[placed], paragraphs, system)
        .pop()
        .unwrap_or_default()
}

/// The room of a text box for its text: its columns, each by its left,
/// top and width, the height of each, and where the text sits.
struct BoxRoom {
    columns: Vec<(f32, f32, f32)>,
    height: f32,
    vertical: VerticalAlignment,
}

/// Where each column of the text of an object starts across the page, and
/// how wide it is, in points, as the object is without its rotation.
pub fn text_columns(placed: &PlacedObject) -> Vec<(f32, f32)> {
    let room = box_room(placed);
    room.columns.iter().map(|&(x, _, w)| (x, w)).collect()
}

fn box_room(placed: &PlacedObject) -> BoxRoom {
    let inset = placed.object.text_inset() as f32;
    let one = desk_model::Columns::ONE;
    let (inset, vertical, columns) = match placed.object.text_box() {
        Some(text) => (
            inset,
            // A box as tall as its text has no room to move it in.
            if placed.grows {
                VerticalAlignment::Top
            } else {
                text.vertical
            },
            text.placed_columns(),
        ),
        // The text about to be typed in a shape.
        None if placed.object.holds_text() => (4.0, VerticalAlignment::Middle, one),
        None => (0.0, VerticalAlignment::Top, one),
    };
    // The text about to be typed in an oval goes in the rectangle inside it.
    let (inset_x, inset_y) = match &placed.object.kind {
        ObjectKind::Shape(Shape::Ellipse) if placed.object.text_box().is_none() => {
            let side = (1.0 - std::f32::consts::FRAC_1_SQRT_2) / 2.0;
            (inset + placed.width * side, inset + placed.height * side)
        }
        _ => (inset, inset),
    };
    let inner = (placed.width - 2.0 * inset_x).max(1.0);
    let height = (placed.height - 2.0 * inset_y).max(1.0);
    let mut spans = columns.spans(f64::from(inner));
    // Columns narrower than a few characters are not columns any more.
    if spans
        .iter()
        .any(|&(_, width)| (width as f32) < desk_text::MIN_SEGMENT_WIDTH)
    {
        spans = vec![(0.0, f64::from(inner))];
    }
    let left = placed.x + inset_x;
    let top = placed.y + inset_y;
    BoxRoom {
        columns: spans
            .iter()
            .map(|&(x, width)| (left + x as f32, top, (width as f32).max(1.0)))
            .collect(),
        height,
        vertical,
    }
}

/// The lines of paragraphs laid out through linked text boxes, in order:
/// each line goes in the next column, or the next box, when it does not
/// fit, and the last column of the last box takes what is left (OBJ-13).
pub fn flow_text_boxes(
    document: &Document,
    boxes: &[&PlacedObject],
    paragraphs: &[desk_model::Paragraph],
    system: &mut TextSystem,
) -> Vec<Vec<PlacedLine>> {
    // On pages of vertical text it is turned with all that they have.
    let turned = !document.page_setup().turns_text()
        && (boxes.first())
            .and_then(|first| first.object.text_box())
            .is_some_and(|text| text.top_to_bottom);
    if !turned {
        return crate::with_vertical(document, system, |system| {
            flow_boxes(document, boxes, paragraphs, false, system)
        });
    }
    let on_side: Vec<PlacedObject> = boxes.iter().map(|b| on_its_side(b)).collect();
    let on_side: Vec<&PlacedObject> = on_side.iter().collect();
    let was = system.set_vertical(true);
    let mut out = flow_boxes(document, &on_side, paragraphs, true, system);
    system.set_vertical(was);
    for (placed, lines) in boxes.iter().zip(&mut out) {
        let turn = Turn::of(placed.x, placed.y, placed.width);
        for line in lines {
            line.turn = Some(turn);
        }
    }
    out
}

/// An object with vertical text as its lines are laid out: on its side at
/// its top left corner, with the room that the objects over it take
/// (PXV-41).
fn on_its_side(placed: &PlacedObject) -> PlacedObject {
    let turn = Turn::of(placed.x, placed.y, placed.width);
    let wraps = placed.wraps.iter().map(|room| {
        let ((x0, y1), (x1, y0)) = (
            turn.laid_out(room.x0, room.y0),
            turn.laid_out(room.x1, room.y1),
        );
        Exclusion {
            x0,
            y0,
            x1,
            y1,
            wrap: room.wrap,
            // shortcut: a contour counts as its box, until vertical text goes around one
            profile: None,
            width: x1 - x0,
        }
    });
    PlacedObject {
        width: placed.height,
        height: placed.width,
        wraps: wraps.collect(),
        ..placed.clone()
    }
}

/// [`flow_text_boxes`], with the text system as the document needs it. The
/// boxes of `turned` text are on their side.
fn flow_boxes(
    document: &Document,
    boxes: &[&PlacedObject],
    paragraphs: &[desk_model::Paragraph],
    turned: bool,
    system: &mut TextSystem,
) -> Vec<Vec<PlacedLine>> {
    // Paragraphs whose deleted breaks do not show, joined (B-074).
    let hidden = crate::hidden_changes(document);
    let Some(shown) = crate::joins::Shown::new(paragraphs, hidden.as_deref()) else {
        return flow_shown(document, boxes, paragraphs, turned, system);
    };
    let mut out = flow_shown(document, boxes, &shown.paragraphs, turned, system);
    shown.restore(out.iter_mut());
    out
}

/// The lines of paragraphs laid out through linked text boxes, as they
/// show.
fn flow_shown(
    document: &Document,
    boxes: &[&PlacedObject],
    paragraphs: &[desk_model::Paragraph],
    turned: bool,
    system: &mut TextSystem,
) -> Vec<Vec<PlacedLine>> {
    let rooms: Vec<BoxRoom> = boxes.iter().map(|b| box_room(b)).collect();
    let mut inside = None;
    if let [placed] = boxes
        && let Some(space) = ShapeSpace::of(placed, turned)
    {
        if rooms[0].columns.len() < 2 {
            return vec![shape_lines(document, placed, &space, paragraphs, system)];
        }
        inside = Some(Arc::new(space));
    }
    let slots: Vec<(usize, (f32, f32, f32))> = rooms
        .iter()
        .enumerate()
        .flat_map(|(b, room)| room.columns.iter().map(move |c| (b, *c)))
        .collect();
    let mut out: Vec<Vec<PlacedLine>> = vec![Vec::new(); boxes.len()];
    if slots.is_empty() {
        return out;
    }
    let styles = document.styles();
    let settings = document.text_settings();
    let items = styles.list_items(paragraphs.iter());
    let hidden = crate::hidden_changes(document);
    let objects = text_object_sizes(document, paragraphs, turned, system);
    // Where the next line goes: its slot, and its top from the top of the
    // column.
    let mut slot = 0;
    let mut y = 0.0f32;
    let mut after = 0.0f32;
    for (i, paragraph) in paragraphs.iter().enumerate() {
        let mut text = ParagraphText::new_in_document_with(
            styles,
            settings,
            paragraph,
            items[i].as_ref(),
            FieldValues {
                hidden: hidden.clone(),
                objects: objects.clone(),
                // Those of the box that the paragraph starts in.
                ..boxes[slots[slot].0].numbers.values()
            },
        );
        system.screen_spacing(&mut text);
        let format = text.paragraph();
        // In the last column there is no other to go on in.
        if format.column_break_before && y > 0.0 && slot + 1 < slots.len() {
            slot += 1;
            y = 0.0;
        }
        if i > 0 && y > 0.0 {
            y += after.max(format.space_before.to_pt() as f32);
        }
        after = format.space_after.to_pt() as f32;
        let (above, below) = rule_space(&format.border);
        let below_text_before = y > 0.0;
        y += above;
        // Linked boxes may have columns of other widths; the paragraph is
        // laid out at the width of the column it starts in.
        let width = slots[slot].1.2;
        let around = Around::lines(format, width);
        // Where the paragraph is in each column it goes through, for the
        // objects that its text goes around.
        let piece = |slot: usize, from: f32, origin: f32| {
            let (b, (left, top, _)) = slots[slot];
            Piece {
                from,
                left,
                origin: top + origin,
                exclusions: boxes[b].wraps.clone(),
                inside: inside.clone(),
            }
        };
        let mut pieces = vec![piece(slot, f32::NEG_INFINITY, y)];
        let lay_out = |system: &mut TextSystem, pieces: &[Piece]| {
            if pieces.iter().all(Piece::is_free) {
                system.layout(&text, &Column::new(width), 0.0).lines
            } else {
                let space = WrapSpace { width, pieces };
                system.layout(&text, &space, 0.0).lines
            }
        };
        let mut laid = lay_out(system, &pieces);
        let first_top = laid.first().map_or(0.0, |l| l.top);
        // The lines of the paragraph keep their spacing from its first.
        let mut start = y - first_top;
        let mut n = 0;
        // Where the first line of a column goes: below the rule above,
        // for the first of the paragraph.
        let top_of = |n: usize| if n == 0 { above } else { 0.0 };
        // The lines of the paragraph in the column it is in now, and
        // whether the paragraph starts there below other text.
        let mut here = 0;
        let mut below_text = below_text_before;
        while let Some(line) = laid.get(n).cloned() {
            let mut line_top = start + line.top;
            let bottom = line_top + line.height;
            // A line that does not fit goes to the top of the next column,
            // unless it is the first of its column or the last column.
            let height = rooms[slots[slot].0].height;
            if bottom > height && line_top > top_of(n) && slot + 1 < slots.len() {
                // With widow control, the first line of a paragraph is not
                // left alone at the bottom of a column, nor its last at the
                // top of the next: the line before goes with it (EST-05).
                let mut back = 0;
                if format.widow_control {
                    if laid.len() - n == 1 && here >= 2 {
                        back = 1;
                    }
                    if here - back == 1 && below_text {
                        back = here;
                    }
                }
                if back > 0 {
                    let b = slots[slot].0;
                    let keep = out[b].len() - back;
                    out[b].truncate(keep);
                    n -= back;
                    let line = &laid[n];
                    slot += 1;
                    start = top_of(n) - line.top;
                    here = 0;
                    below_text = false;
                    if !pieces.iter().all(Piece::is_free) || !piece(slot, line.top, start).is_free()
                    {
                        let from = line.top;
                        pieces.retain(|p| p.from < from);
                        pieces.push(piece(slot, from, start));
                        laid = lay_out(system, &pieces);
                        let Some(line) = laid.get(n) else { break };
                        start = top_of(n) - line.top;
                    }
                    continue;
                }
                here = 0;
                below_text = false;
                slot += 1;
                start = top_of(n) - line.top;
                line_top = top_of(n);
                // The rest of the paragraph goes around what is in the
                // next column.
                let next = piece(slot, line.top, start);
                if !next.is_free() || !pieces.iter().all(Piece::is_free) {
                    pieces.retain(|p| p.from < line.top);
                    pieces.push(next);
                    laid = lay_out(system, &pieces);
                    let Some(line) = laid.get(n) else { break };
                    start = top_of(n) - line.top;
                    continue;
                }
            }
            let (b, (x, top, _)) = slots[slot];
            y = line_top + line.height;
            out[b].push(PlacedLine {
                paragraph: i,
                index: n,
                line,
                origin: (x, top + start),
                around: around(n, laid.len()),
                turn: None,
            });
            n += 1;
            here += 1;
        }
        y += below;
    }
    // The text of a shape stops where no more fits in it (OBJ-12).
    if let Some(space) = &inside {
        out[0].retain(|line| line.bottom() <= space.bottom() + 0.01);
    }
    // Text that does not fill a box sits where its alignment says. Pages
    // centers the text from the top of its first line to the baseline of
    // its last, without the descent below it (FMT-19).
    for (b, lines) in out.iter_mut().enumerate() {
        let top = rooms[b].columns.first().map_or(0.0, |c| c.1);
        let lowest = lines
            .iter()
            .map(|l| l.outer_bottom() - top)
            .fold(0.0f32, f32::max);
        let room = (rooms[b].height - lowest).max(0.0);
        let below = lines
            .iter()
            .max_by(|a, c| a.bottom().total_cmp(&c.bottom()))
            .map_or(0.0, |l| {
                l.top() + l.line.height - (l.origin.1 + l.line.baseline)
            });
        let shift = match rooms[b].vertical {
            VerticalAlignment::Top => 0.0,
            VerticalAlignment::Middle => ((room + below) / 2.0).min(rooms[b].height),
            VerticalAlignment::Bottom => room,
        };
        // Lower down, a shape may be too narrow for its lines.
        let fits = |line: &PlacedLine| {
            inside
                .as_ref()
                .is_none_or(|space| space.holds(line, line.top() + shift))
        };
        if shift > 0.0 && lines.iter().all(fits) {
            for line in lines {
                line.origin.1 += shift;
            }
        }
    }
    out
}

/// The narrowest room of a line in a shape, half a point above the line:
/// Pages moves the text down until a line has at least this much
/// (OBJ-12).
const SHAPE_MIN_WIDTH: f32 = 21.25;

/// The room for the text inside a shape, as Pages lays it out (OBJ-12):
/// each line takes what the outline of the shape leaves free across its
/// height, its inset and half its stroke in from the outline, and the
/// text starts at the top and stops where no line fits any more. Points
/// are from the top left corner of the frame, and the column starts at
/// the inset.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShapeSpace {
    /// The top left corner of the frame on the page.
    at: (f32, f32),
    edges: Vec<((f32, f32), (f32, f32))>,
    inset: f32,
    width: f32,
    height: f32,
    vertical: VerticalAlignment,
    /// Whether the shape is on its side, for vertical text.
    turned: bool,
}

impl ShapeSpace {
    /// The room of a shape with text, but a text box. One of `turned` text
    /// is on its side.
    fn of(placed: &PlacedObject, turned: bool) -> Option<Self> {
        let ObjectKind::Shape(shape) = &placed.object.kind else {
            return None;
        };
        let text = placed.object.text_box()?;
        let (mut w, mut h) = (f64::from(placed.width), f64::from(placed.height));
        if turned {
            (w, h) = (h, w);
        }
        let point = |(x, y): (f64, f64)| {
            if turned {
                (y as f32, (w - x) as f32)
            } else {
                (x as f32, y as f32)
            }
        };
        let edges: Vec<_> = desk_model::flattened(&shape.outline(w, h))
            .into_iter()
            .map(|(a, b)| (point(a), point(b)))
            .collect();
        if edges.is_empty() {
            return None;
        }
        let inset = placed.object.text_inset() as f32;
        Some(Self {
            at: (placed.x, placed.y),
            edges,
            inset,
            width: (placed.width - 2.0 * inset).max(1.0),
            height: placed.height,
            vertical: text.vertical,
            turned,
        })
    }

    /// Where the room ends on the page.
    fn bottom(&self) -> f32 {
        self.at.1 + self.height - self.inset
    }

    /// The pieces of a line, each from a left to a right, that a column of
    /// the shape leaves free: from `left` on the page, `width` wide, for a
    /// line `height` tall from `y`. Below the room a line has all the
    /// width, to go on in the next column.
    fn within(&self, left: f32, width: f32, y: f32, height: f32) -> Vec<(f32, f32)> {
        if y + height > self.bottom() + 0.01 {
            return vec![(0.0, width)];
        }
        let from = left - self.at.0 - self.inset;
        self.segments(y - self.at.1, height)
            .into_iter()
            .map(|(x, w)| ((x - from).max(0.0), (x - from + w).min(width)))
            .filter(|(s, t)| t > s)
            .collect()
    }

    /// Whether a line of its text fits with its top at `y` on the page.
    fn holds(&self, line: &PlacedLine, y: f32) -> bool {
        let left = line.origin.0 + line.line.x - self.at.0 - self.inset;
        let right = left + line.line.width;
        self.segments(y - self.at.1, line.line.height)
            .iter()
            .any(|&(x, w)| x <= left + 0.5 && right <= x + w + 0.5)
    }

    /// The pieces of a line across the shape at height `y` that are at
    /// least the inset from its outline, from left to right.
    fn across(&self, y: f32) -> Vec<(f32, f32)> {
        let mut crossings: Vec<f32> = self
            .edges
            .iter()
            .filter(|((_, y0), (_, y1))| (*y0 > y) != (*y1 > y))
            .map(|&((x0, y0), (x1, y1))| x0 + (y - y0) * (x1 - x0) / (y1 - y0))
            .collect();
        crossings.sort_by(f32::total_cmp);
        let mut free: Vec<(f32, f32)> = crossings
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[u, v]| (u, v))
            .collect();
        let d = self.inset;
        for &(a, b) in &self.edges {
            // What is within the inset of the edge, on this line: the
            // edge widened into a capsule, which is convex.
            let Some((cut0, cut1)) = capsule_span(a, b, d, y) else {
                continue;
            };
            free = free
                .into_iter()
                .flat_map(|(s, t)| {
                    let mut out = Vec::with_capacity(2);
                    if cut0 > s {
                        out.push((s, cut0.min(t)));
                    }
                    if cut1 < t {
                        out.push((cut1.max(s), t));
                    }
                    out
                })
                .filter(|(s, t)| t > s)
                .collect();
        }
        free
    }
}

/// Where a horizontal line at `y` meets the points within `d` of the
/// segment from `a` to `b`, if it does.
fn capsule_span(a: (f32, f32), b: (f32, f32), d: f32, y: f32) -> Option<(f32, f32)> {
    let mut span: Option<(f32, f32)> = None;
    let mut add = |x0: f32, x1: f32| {
        span = Some(span.map_or((x0, x1), |(s, t)| (s.min(x0), t.max(x1))));
    };
    for (cx, cy) in [a, b] {
        let dy = y - cy;
        if dy.abs() <= d {
            let dx = (d * d - dy * dy).sqrt();
            add(cx - dx, cx + dx);
        }
    }
    // The band along the segment: a parallelogram, its sides the
    // segment moved by `d` either way.
    let (ex, ey) = (b.0 - a.0, b.1 - a.1);
    let length = (ex * ex + ey * ey).sqrt();
    if length > 0.0 {
        let (nx, ny) = (-ey / length * d, ex / length * d);
        let corners = [
            (a.0 + nx, a.1 + ny),
            (b.0 + nx, b.1 + ny),
            (b.0 - nx, b.1 - ny),
            (a.0 - nx, a.1 - ny),
        ];
        let mut xs = Vec::new();
        for i in 0..4 {
            let (p, q) = (corners[i], corners[(i + 1) % 4]);
            if (p.1 > y) != (q.1 > y) {
                xs.push(p.0 + (y - p.1) * (q.0 - p.0) / (q.1 - p.1));
            } else if p.1 == y {
                xs.push(p.0);
            }
        }
        if let (Some(lo), Some(hi)) = (
            xs.iter().copied().reduce(f32::min),
            xs.iter().copied().reduce(f32::max),
        ) {
            add(lo, hi);
        }
    }
    span
}

impl LineSpace for ShapeSpace {
    fn width(&self) -> f32 {
        self.width
    }

    fn segments(&self, top: f32, height: f32) -> Vec<(f32, f32)> {
        if top + height > self.height - self.inset + 0.01 || top < self.inset - 0.01 {
            return Vec::new();
        }
        // Pages measures whether a line has room half a point above it.
        if !self
            .across((top - 0.5).max(self.inset + 0.01))
            .iter()
            .any(|(s, t)| t - s >= SHAPE_MIN_WIDTH)
        {
            return Vec::new();
        }
        // What is free all across the height of the line.
        let steps = (height * 2.0).ceil().max(1.0) as usize;
        let mut free = self.across(top);
        for k in 1..=steps {
            let y = (top + height * k as f32 / steps as f32).min(self.height);
            let row = self.across(y);
            free = free
                .into_iter()
                .flat_map(|(s, t)| {
                    row.iter()
                        .map(move |&(u, v)| (s.max(u), t.min(v)))
                        .filter(|&(u, v)| u < v)
                })
                .collect();
        }
        free.into_iter()
            .map(|(s, t)| (s - self.inset, t - s))
            .collect()
    }

    fn is_exhausted(&self, top: f32) -> bool {
        top > self.height - self.inset
    }

    fn min_piece(&self) -> f32 {
        0.5
    }
}

/// The lines of the text of a shape, from the top of its room down, as
/// many as fit (OBJ-12). Text aligned to the middle that fits is laid out
/// again lower, by half the room left below it. Otherwise the text shows
/// what it shows from the top, and goes down while it shows the same, as
/// Pages lays it out (B-024, B-046):
///
/// - text aligned to the middle that does not fit, as long as it does
///   from the top down;
/// - text aligned to the bottom that does not fit, by the room its lines
///   leave less a point, when it shows the same there;
/// - otherwise text aligned to the bottom, to the lowest heights that
///   show the same: in a triangle, the wide part, on fewer lines; in a
///   diamond, below its middle, on lines that break otherwise. Pages 15.4
///   does not find heights lower down that show what does not fit for
///   less than [`SHAPE_RUN_MIN`].
///
/// The text then starts [`SHAPE_RUN_SHORT`] above the lowest height that
/// shows the same, if it shows the same there too.
fn shape_lines(
    document: &Document,
    placed: &PlacedObject,
    space: &ShapeSpace,
    paragraphs: &[desk_model::Paragraph],
    system: &mut TextSystem,
) -> Vec<PlacedLine> {
    let first = space.inset.ceil();
    let (lines, end, fits) = shape_lines_from(document, placed, space, paragraphs, system, first);
    let start = lines.first().map_or(first, |l| l.line.top);
    let room = (space.height - space.inset - end).max(0.0);
    let bottom = space.vertical == VerticalAlignment::Bottom;
    if space.vertical == VerticalAlignment::Top || lines.is_empty() {
        return lines;
    }
    if fits && !bottom {
        let lower = (room / 2.0).floor();
        if lower > 0.0 {
            return shape_lines_from(document, placed, space, paragraphs, system, start + lower).0;
        }
        return lines;
    }
    // The lines from a height, if they show what the lines from the top
    // show.
    let shown = |l: &[PlacedLine]| l.last().map(|l| (l.paragraph, l.line.range.end));
    let text = shown(&lines);
    let same = |y: f32, system: &mut TextSystem| {
        let (l, _, f) = shape_lines_from(document, placed, space, paragraphs, system, y);
        (f == fits && shown(&l) == text).then_some(l)
    };
    if !fits
        && bottom
        && room > 1.0
        && let Some(lines) = same(start + room - 1.0, system)
    {
        return lines;
    }
    // The lowest height tried that shows the same: down from the top for
    // the middle, up from the bottom for the bottom.
    let heights: Vec<f32> = (0..)
        .map(|k| start + k as f32 * SHAPE_RUN_STEP)
        .take_while(|&y| y <= space.height - space.inset)
        .collect();
    let mut to = start;
    if bottom {
        let mut run_end = None;
        for &y in heights.iter().rev() {
            if y <= start || same(y, system).is_some() {
                let end = *run_end.get_or_insert(y);
                if fits || y <= start || end - y >= SHAPE_RUN_MIN {
                    to = end;
                    break;
                }
            } else {
                run_end = None;
            }
        }
    } else {
        for &y in &heights[1..] {
            if same(y, system).is_none() {
                break;
            }
            to = y;
        }
    }
    // Where the heights that show the same end, between the last tried
    // and the next.
    let mut step = SHAPE_RUN_STEP;
    for _ in 0..4 {
        step /= 2.0;
        if same(to + step, system).is_some() {
            to += step;
        }
    }
    if to - start > SHAPE_RUN_SHORT
        && let Some(lines) = same(to - SHAPE_RUN_SHORT, system)
    {
        return lines;
    }
    if to > start {
        return shape_lines_from(document, placed, space, paragraphs, system, to).0;
    }
    lines
}

/// How far above the lowest height that shows the same Pages 15.4 sets
/// the text of a shape (B-046): from a point less, in a diamond 120 by 80,
/// to a tenth of a point, in a diamond 160 by 80.
const SHAPE_RUN_SHORT: f32 = 0.5;

/// How far apart the heights are that the text of a shape is tried at,
/// to find where it shows the same as from the top (B-046).
const SHAPE_RUN_STEP: f32 = 0.5;

/// The fewest points of heights in a row, below those of the top, that
/// show the same overflowing text of a shape for Pages 15.4 to set it
/// there (B-046): it leaves the text of a diamond 160 by 80 aligned to
/// the bottom at the top, where Pages '09 moves it 14 points down, to
/// heights 2.2 points apart.
const SHAPE_RUN_MIN: f32 = 3.0;

/// The lines of the text of a shape from `y` down, where the last ends,
/// and whether all the text fits.
fn shape_lines_from(
    document: &Document,
    placed: &PlacedObject,
    space: &ShapeSpace,
    paragraphs: &[desk_model::Paragraph],
    system: &mut TextSystem,
    mut y: f32,
) -> (Vec<PlacedLine>, f32, bool) {
    let styles = document.styles();
    let settings = document.text_settings();
    let items = styles.list_items(paragraphs.iter());
    let hidden = crate::hidden_changes(document);
    let objects = text_object_sizes(document, paragraphs, space.turned, system);
    let origin = (placed.x + space.inset, placed.y);
    let mut out = Vec::new();
    let mut after = 0.0f32;
    for (i, paragraph) in paragraphs.iter().enumerate() {
        let mut text = ParagraphText::new_in_document_with(
            styles,
            settings,
            paragraph,
            items[i].as_ref(),
            FieldValues {
                hidden: hidden.clone(),
                objects: objects.clone(),
                ..placed.numbers.values()
            },
        );
        system.screen_spacing(&mut text);
        let format = text.paragraph();
        if i > 0 {
            y += after.max(format.space_before.to_pt() as f32);
        }
        after = format.space_after.to_pt() as f32;
        let (above, below) = rule_space(&format.border);
        y += above;
        let laid = system.layout(&text, space, y).lines;
        let Some(last) = laid.last() else {
            return (out, y, false);
        };
        y = last.top + last.height + below;
        let (around, count) = (Around::lines(format, space.width), laid.len());
        let cut = last.range.end < text.to_model(text.text().len());
        for (n, line) in laid.into_iter().enumerate() {
            out.push(PlacedLine {
                paragraph: i,
                index: n,
                line,
                origin,
                around: around(n, count),
                turn: None,
            });
        }
        if cut || (i + 1 < paragraphs.len() && space.is_exhausted(y)) {
            return (out, y, false);
        }
    }
    (out, y, true)
}

/// How far a point is from a segment.
pub(crate) fn distance_to_segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length).clamp(0.0, 1.0)
    };
    let (x, y) = (a.0 + t * dx, a.1 + t * dy);
    ((p.0 - x).powi(2) + (p.1 - y).powi(2)).sqrt()
}

/// The frontmost object on a page under a point, by its index among the
/// objects of the page, if any is (OBJ-21). Objects behind the text, and
/// those of the master of the section, are found only when `behind` is
/// set, as Pages selects them only when nothing else is under the
/// pointer.
pub fn object_at(
    objects: &[PlacedObject],
    x: f32,
    y: f32,
    tolerance: f32,
    behind: bool,
) -> Option<usize> {
    objects
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, o)| behind || (o.object.wrap != Wrap::Behind && !o.object.anchor.is_master()))
        .find(|(_, o)| o.contains(x, y, tolerance))
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(wrap: Wrap) -> Piece {
        Piece {
            from: f32::NEG_INFINITY,
            left: 100.0,
            origin: 50.0,
            exclusions: Arc::from([Exclusion {
                x0: 200.0,
                y0: 100.0,
                x1: 300.0,
                y1: 200.0,
                wrap,
                profile: None,
                width: 100.0,
            }]),
            inside: None,
        }
    }

    #[test]
    fn obj_17_text_wraps_tightly_around_a_contour() {
        use desk_model::{Frame, NodeId, Object, ObjectKind, Shape};
        let mut object = Object::new(
            NodeId::new(1).unwrap(),
            ObjectKind::Shape(Shape::triangle()),
            Frame::from_pt(200.0, 100.0, 100.0, 100.0),
        );
        object.wrap_margin = desk_model::Length::ZERO;
        object.contour = object.shape_contour();
        let placed = PlacedObject::new(&object, None, 0.0);
        let e = placed.exclusion().unwrap();
        // Near the point of the triangle, little room is taken; near its
        // base, all its width.
        let (a, b) = e.span(100.0, 102.0).unwrap();
        assert!(a > 245.0 && b < 255.0, "{a} {b}");
        let (a, b) = e.span(196.0, 198.0).unwrap();
        assert!(a < 203.0 && b > 297.0, "{a} {b}");
        assert_eq!(e.span(201.0, 210.0), None);
        // Without a contour, the box.
        object.contour = None;
        let e = PlacedObject::new(&object, None, 0.0).exclusion().unwrap();
        assert_eq!(e.span(100.0, 102.0), Some((200.0, 300.0)));
    }

    #[test]
    fn b124_ac18_a_point_is_on_a_group_over_one_of_its_objects() {
        use desk_model::{Frame, NodeId, Object, ObjectKind, Shape, Stroke};
        let id = |n| NodeId::new(n).unwrap();
        let filled = |n, frame| {
            let mut shape = Object::new(id(n), Shape::Rectangle.into(), frame);
            shape.style.fill = Some(desk_model::Fill::Color(desk_model::Rgba::BLACK));
            shape.style.stroke = None::<Stroke>;
            shape
        };
        let members = vec![
            filled(2, Frame::from_pt(100.0, 100.0, 40.0, 20.0)),
            filled(3, Frame::from_pt(260.0, 180.0, 40.0, 20.0)),
        ];
        let mut group = Object::new(
            id(1),
            ObjectKind::Group(members.into()),
            Frame::from_pt(100.0, 100.0, 200.0, 100.0),
        );
        let placed = PlacedObject::new(&group, None, 50.0);
        assert!(placed.contains(120.0, 160.0, 0.0));
        assert!(placed.contains(280.0, 240.0, 0.0));
        // Between them there is nothing of the group.
        assert!(!placed.contains(200.0, 200.0, 0.0));
        assert_eq!(placed.members()[1].x, 260.0);
        assert_eq!(placed.members()[1].y, 230.0);

        // Turned a quarter counterclockwise about (200, 200), the first is
        // below on the left and stands up.
        group.rotation = 9_000;
        let placed = PlacedObject::new(&group, None, 50.0);
        assert!(!placed.contains(120.0, 160.0, 0.0));
        assert!(placed.contains(160.0, 280.0, 0.0));
        let first = &placed.members()[0];
        assert_eq!(first.center(), (160.0, 280.0));
        assert_eq!(first.object.rotation, 9_000);

        // And flipped across, it is above on the left.
        group.flip_horizontal = true;
        let placed = PlacedObject::new(&group, None, 50.0);
        let first = placed.members()[0].center();
        assert!(placed.contains(first.0, first.1, 0.0));
        assert_eq!(first, (160.0, 120.0));
    }

    #[test]
    fn s030_a_box_goes_around_what_its_text_can_meet_up_to_a_limit() {
        use desk_model::{Frame, NodeId, Object, ParaAttrs, Paragraph, Run, TextBox};
        let id = |n: usize| NodeId::new(n as u64 + 1).unwrap();
        let default = desk_model::Document::new_word_processing()
            .styles()
            .default_paragraph();
        let text = |n: usize, y: f64| {
            let run = Run::new("text");
            let paragraph =
                Paragraph::from_runs(id(n + 9_000), default, ParaAttrs::default(), [run]).unwrap();
            let text = TextBox::new([paragraph].into(), desk_model::Length::ZERO);
            let mut object = Object::new(
                id(n),
                ObjectKind::TextBox(text),
                Frame::from_pt(100.0, y, 50.0, 20.0),
            );
            object.wrap = Wrap::Both;
            PlacedObject::new(&object, None, 0.0)
        };
        let alone = |n: NodeId| n;
        let met = |objects: &[PlacedObject], head: &dyn Fn(NodeId) -> NodeId| {
            let wraps = wraps_of_boxes(objects, head);
            wraps.iter().map(|w| w.len()).collect::<Vec<_>>()
        };
        let mut aside = text(2, 100.0);
        aside.x = 300.0;
        let objects = [text(0, 100.0), text(1, 105.0), aside, text(3, 20.0)];
        // Not the one beside it, nor the one above it on the page.
        assert_eq!(met(&objects, &alone), [1, 0, 0, 0]);
        // Nor one of its own chain.
        assert_eq!(met(&objects, &|_| id(0)), [0, 0, 0, 0]);
        // Of many, those nearest to the top.
        let many: Vec<PlacedObject> = (0..MAX_WRAPS + 9)
            .map(|n| text(n, 100.0 + (n * 7 % 300) as f64))
            .collect();
        let wraps = wraps_of_boxes(&many, &alone);
        assert_eq!(wraps[0].len(), MAX_WRAPS);
        assert!(wraps[0].iter().any(|e| e.y0 < 102.0));
        assert!(wraps[0].iter().all(|e| e.y0 < 399.0));
    }

    #[test]
    fn a_column_is_the_same_all_the_way_down_below_its_objects() {
        // Review of RV batch 4: a line with no room in a column with
        // objects looked thousands of points down, past them too.
        let wrap = piece(Wrap::Both);
        let pieces = [wrap];
        let space = WrapSpace {
            width: 300.0,
            pieces: &pieces,
        };
        // The object ends 200 points down the page; the paragraph starts 50.
        assert_eq!(space.uniform_below(), Some(150.0));
        let free = WrapSpace {
            width: 300.0,
            pieces: &[],
        };
        assert_eq!(free.uniform_below(), Some(f32::NEG_INFINITY));
    }

    #[test]
    fn a_contour_of_many_parts_and_points_takes_a_bounded_profile() {
        // Review of RV batch 4: the bands were bounded for each part, and
        // a path of 65,536 parts of three points, 800 points tall, made
        // hundreds of millions of them, for each paragraph near it.
        use desk_model::{Frame, NodeId, Object, ObjectKind, Shape};
        let mut object = Object::new(
            NodeId::new(1).unwrap(),
            ObjectKind::Shape(Shape::triangle()),
            Frame::from_pt(100.0, 100.0, 400.0, 800.0),
        );
        let s = desk_model::POLYGON_SCALE;
        let tall: Vec<(i32, i32)> = vec![(0, 0), (s / 2, s), (s, 0)];
        object.contour = Some(tall.clone().into());
        object.contour_parts = std::iter::repeat_n(Arc::<[(i32, i32)]>::from(tall), 65_535)
            .collect::<Vec<_>>()
            .into();
        let started = std::time::Instant::now();
        let placed = PlacedObject::new(&object, None, 0.0);
        // The text goes around the box.
        assert!(placed.profile(10.0).is_none());
        // Of fewer parts, with many points, their points are thinned.
        object.contour_parts = object.contour_parts[..255]
            .iter()
            .map(|_| {
                let zigzag: Vec<(i32, i32)> = (0..1000)
                    .map(|k| (k * s / 1000, if k % 2 == 0 { 0 } else { s }))
                    .chain([(s, s), (0, s)])
                    .collect();
                Arc::<[(i32, i32)]>::from(zigzag)
            })
            .collect::<Vec<_>>()
            .into();
        let profile = PlacedObject::new(&object, None, 0.0).profile(10.0).unwrap();
        assert!(profile.len() <= 20_000, "{}", profile.len());
        assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
        // A contour of a few points keeps them all.
        object.contour_parts = Default::default();
        let profile = PlacedObject::new(&object, None, 0.0).profile(10.0).unwrap();
        assert!(profile.len() > 3000);
    }

    #[test]
    fn every_part_of_a_large_contour_keeps_its_room() {
        // Second review of RV batch 4: one stride for all the parts thinned
        // a small part beside a large one to nothing, and the parts after
        // the budget of bands was spent got none: text ran over them.
        use desk_model::{Frame, NodeId, Object, ObjectKind, Shape};
        let mut object = Object::new(
            NodeId::new(1).unwrap(),
            ObjectKind::Shape(Shape::triangle()),
            Frame::from_pt(100.0, 100.0, 512.0, 800.0),
        );
        object.style.stroke = None;
        let s = desk_model::POLYGON_SCALE;
        // A left fifth of 100,000 points and a right fifth of four.
        let large: Vec<(i32, i32)> = (0..100_000)
            .map(|k| (if k % 2 == 0 { 0 } else { s / 5 }, k * s / 100_000))
            .chain([(0, s)])
            .collect();
        object.contour = Some(large.into());
        object.contour_parts = Arc::from([Arc::from(
            &[(s * 4 / 5, 0), (s, 0), (s, s), (s * 4 / 5, s)][..],
        )]);
        let e = PlacedObject::new(&object, None, 0.0).exclusion().unwrap();
        let spans = e.spans(500.0, 510.0);
        assert_eq!(spans.len(), 2, "{spans:?}");
        assert!(spans[0].1 > 200.0, "the teeth of the zigzag: {spans:?}");
        assert!(spans[1].1 > 600.0, "{spans:?}");
        // Third review: beside 255 specks traced from a picture, of a point
        // each, the large part kept 8 points and lost its teeth, and a
        // speck that thinned to nothing sent the text around the box.
        let speck = |k: i32| {
            let at = (s * 2 / 5 + k * 10, s / 2);
            Arc::<[(i32, i32)]>::from(&[at, at, at][..])
        };
        object.contour_parts = std::iter::once(object.contour_parts[0].clone())
            .chain((0..254).map(speck))
            .collect::<Vec<_>>()
            .into();
        let e = PlacedObject::new(&object, None, 0.0).exclusion().unwrap();
        assert!(e.profile.is_some());
        for y in (120..880).step_by(7) {
            let spans = e.spans(y as f32, y as f32 + 1.0);
            assert!(
                spans[0].1 > 205.0,
                "the teeth of the zigzag at {y}: {spans:?}"
            );
            assert!(spans.last().unwrap().1 > 600.0, "{spans:?}");
        }
        // 256 thin parts across the frame, each down its whole height.
        object.contour = Some(Arc::from(&[(0, 0), (s / 512, 0), (s / 512, s), (0, s)][..]));
        object.contour_parts = (1..256)
            .map(|k| {
                let x = k * s / 256;
                Arc::<[(i32, i32)]>::from(&[(x, 0), (x + s / 512, 0), (x + s / 512, s), (x, s)][..])
            })
            .collect::<Vec<_>>()
            .into();
        let e = PlacedObject::new(&object, None, 0.0).exclusion().unwrap();
        let profile = e.profile.as_ref().unwrap();
        assert!(profile.len() <= 20_000, "{}", profile.len());
        let mut parts: Vec<u16> = profile.iter().map(|b| b.4).collect();
        parts.dedup();
        assert_eq!(parts.len(), 256);
        // Down to the bottom of the last part.
        let last = profile.iter().filter(|b| b.4 == 255).map(|b| b.1);
        assert!(last.fold(0.0, f32::max) >= 900.0);
    }

    #[test]
    fn a_contour_with_a_huge_margin_takes_a_bounded_profile() {
        // Review RV, batch 4: a margin of two million points made 16
        // million bands for each paragraph placed, and far down the page
        // a band added to a position no longer moved it, without end.
        use desk_model::{Frame, NodeId, Object, ObjectKind, Shape};
        let mut object = Object::new(
            NodeId::new(1).unwrap(),
            ObjectKind::Shape(Shape::triangle()),
            Frame::from_pt(200.0, 2_100_000.0, 100.0, 100.0),
        );
        object.wrap_margin = desk_model::Length::from_points(2_000_000);
        object.contour = object.shape_contour();
        let started = std::time::Instant::now();
        let placed = PlacedObject::new(&object, None, 0.0);
        let profile = placed.profile(2_000_000.0).unwrap();
        assert!(profile.len() <= 20_000, "{}", profile.len());
        assert!(started.elapsed().as_secs() < 10);
    }

    #[test]
    fn obj_17_the_parts_apart_of_a_contour_each_take_their_own_room() {
        use desk_model::{Frame, NodeId, Object, ObjectKind, Shape};
        let mut object = Object::new(
            NodeId::new(1).unwrap(),
            ObjectKind::Shape(Shape::Rectangle),
            Frame::from_pt(200.0, 100.0, 100.0, 100.0),
        );
        object.wrap_margin = desk_model::Length::from_points(5);
        // The left and the right fifths of the frame (B-047).
        object.contour = Some(Arc::from([
            (0, 0),
            (2_000, 0),
            (2_000, 10_000),
            (0, 10_000),
        ]));
        object.contour_parts = Arc::from([Arc::from(
            &[(8_000, 0), (10_000, 0), (10_000, 10_000), (8_000, 10_000)][..],
        )]);
        let e = PlacedObject::new(&object, None, 0.0).exclusion().unwrap();
        let spans = e.spans(150.0, 160.0);
        assert_eq!(spans.len(), 2, "{spans:?}");
        assert!((spans[0].0 - 195.0).abs() < 0.01 && (spans[0].1 - 225.0).abs() < 0.01);
        assert!((spans[1].0 - 275.0).abs() < 0.01 && (spans[1].1 - 305.0).abs() < 0.01);
        assert_eq!(e.span(150.0, 160.0).map(|s| s.1 - s.0), Some(110.0));
        // On both sides, the text runs between them; on one side, not.
        let piece = Piece {
            from: 0.0,
            left: 0.0,
            origin: 0.0,
            exclusions: Arc::from([e.clone()]),
            inside: None,
        };
        let free = free_segments(&piece, 500.0, 150.0, 10.0);
        assert_eq!(free.len(), 3, "{free:?}");
        assert!((free[1].0 - 225.0).abs() < 0.01 && (free[1].1 - 50.0).abs() < 0.01);
        let piece = Piece {
            exclusions: Arc::from([Exclusion {
                wrap: Wrap::Left,
                ..e
            }]),
            ..piece
        };
        assert_eq!(free_segments(&piece, 500.0, 150.0, 10.0).len(), 1);
    }

    #[test]
    fn obj_17_the_margin_of_a_contour_is_round_and_from_the_outside_of_its_stroke() {
        use desk_model::{Frame, Length, NodeId, Object, ObjectKind, Shape, Stroke};
        let mut object = Object::new(
            NodeId::new(1).unwrap(),
            ObjectKind::Shape(Shape::Rectangle),
            Frame::from_pt(200.0, 100.0, 100.0, 100.0),
        );
        object.wrap_margin = Length::from_points(12);
        object.style.stroke = Some(Stroke::new(desk_model::Rgba::BLACK, Length::from_points(1)));
        object.contour = object.shape_contour();
        let e = PlacedObject::new(&object, None, 0.0).exclusion().unwrap();
        // Beside the rectangle, its margin and half its stroke.
        let (a, b) = e.span(150.0, 151.0).unwrap();
        assert!(
            (a - 187.5).abs() < 0.01 && (b - 312.5).abs() < 0.01,
            "{a} {b}"
        );
        // Ten points below it, the corners of the margin are round, as
        // Pages draws them: 7.5 points at their side.
        let (a, b) = e.span(210.0, 211.0).unwrap();
        assert!(
            (a - 192.5).abs() < 0.3 && (b - 307.5).abs() < 0.3,
            "{a} {b}"
        );
        assert_eq!(e.span(213.0, 220.0), None);
    }

    #[test]
    fn obj_17_wraps_leave_the_sides_they_say() {
        let width = 400.0;
        // Above the object, the whole column.
        assert_eq!(
            free_segments(&piece(Wrap::Both), width, 0.0, 20.0),
            vec![(0.0, 400.0)]
        );
        // Beside it, both sides, one side or none.
        assert_eq!(
            free_segments(&piece(Wrap::Both), width, 60.0, 20.0),
            vec![(0.0, 100.0), (200.0, 200.0)]
        );
        assert_eq!(
            free_segments(&piece(Wrap::Left), width, 60.0, 20.0),
            vec![(0.0, 100.0)]
        );
        assert_eq!(
            free_segments(&piece(Wrap::Right), width, 60.0, 20.0),
            vec![(200.0, 200.0)]
        );
        assert_eq!(
            free_segments(&piece(Wrap::Largest), width, 60.0, 20.0),
            vec![(200.0, 200.0)]
        );
        assert!(free_segments(&piece(Wrap::AboveAndBelow), width, 60.0, 20.0).is_empty());
        assert_eq!(
            free_segments(&piece(Wrap::Through), width, 60.0, 20.0),
            vec![(0.0, 400.0)]
        );
    }

    #[test]
    fn b_085_automatic_chooses_by_a_third_of_the_column() {
        // An object 100 wide, as Pages 15.4 laid out objects of 5.2 and
        // 5.7 cm in a column of 15.9: beside the text up to a third.
        assert_eq!(
            free_segments(&piece(Wrap::Automatic), 300.0, 60.0, 20.0),
            vec![(0.0, 100.0), (200.0, 100.0)]
        );
        assert!(free_segments(&piece(Wrap::Automatic), 299.0, 60.0, 20.0).is_empty());
        assert_eq!(Wrap::Automatic.in_column(5.21, 15.92), Wrap::Both);
        assert_eq!(Wrap::Automatic.in_column(5.69, 15.92), Wrap::AboveAndBelow);
        assert_eq!(Wrap::Left.in_column(15.0, 15.92), Wrap::Left);
    }

    #[test]
    fn obj_17_rotated_objects_take_their_bounding_box() {
        let mut object = Object::new(
            desk_model::NodeId::new(1).unwrap(),
            ObjectKind::Shape(desk_model::Shape::Rectangle),
            desk_model::Frame::from_pt(100.0, 100.0, 100.0, 50.0),
        );
        object.rotation = 9000;
        let placed = PlacedObject::new(&object, None, 0.0);
        let (x0, y0, x1, y1) = placed.bounds();
        assert!((x0 - 125.0).abs() < 0.01 && (x1 - 175.0).abs() < 0.01);
        assert!((y0 - 75.0).abs() < 0.01 && (y1 - 175.0).abs() < 0.01);
    }

    /// A sheet is as large as what is on it, and a line comes back from a
    /// file with the box of its two ends (B-307).
    #[test]
    fn obj_29_a_rotated_line_takes_the_box_of_its_ends() {
        for flip_horizontal in [false, true] {
            let mut object = Object::new(
                desk_model::NodeId::new(1).unwrap(),
                ObjectKind::Shape(desk_model::Shape::Line { rising: true }),
                desk_model::Frame::from_pt(100.0, 100.0, 100.0, 100.0),
            );
            object.flip_horizontal = flip_horizontal;
            object.rotation = 4500;
            let (x0, y0, x1, y1) = PlacedObject::new(&object, None, 0.0).bounds();
            // The diagonal of the square, 141.4 long, stands or lies.
            let (long, thin) = if flip_horizontal {
                ((x0, x1), (y0, y1))
            } else {
                ((y0, y1), (x0, x1))
            };
            assert!((long.0 - 79.29).abs() < 0.01 && (long.1 - 220.71).abs() < 0.01);
            assert!((thin.0 - 150.0).abs() < 0.01 && (thin.1 - 150.0).abs() < 0.01);
        }
    }

    #[test]
    fn obj_21_objects_are_hit_where_they_are_drawn() {
        use desk_model::{Frame, NodeId, Shape};
        let shape = |id: u64, shape: Shape, rotation: i32| {
            let mut object = Object::new(
                NodeId::new(id).unwrap(),
                ObjectKind::Shape(shape),
                Frame::from_pt(100.0, 100.0, 100.0, 20.0),
            );
            object.rotation = rotation;
            object.style.fill = Some(desk_model::Fill::Color(desk_model::Rgba::rgb(200, 0, 0)));
            PlacedObject::new(&object, None, 0.0)
        };
        let flat = shape(1, Shape::Rectangle, 0);
        // Without a fill, a shape is hit only on its outline, as in
        // Pages.
        let mut empty = flat.object.clone();
        empty.style.fill = None;
        let empty = PlacedObject::new(&empty, None, 0.0);
        assert!(!empty.contains(150.0, 110.0, 2.0));
        assert!(empty.contains(150.0, 101.0, 2.0));
        assert!(empty.contains(199.0, 110.0, 2.0));
        assert!(flat.contains(190.0, 115.0, 0.0));
        assert!(!flat.contains(150.0, 150.0, 0.0));
        // Turned a quarter, it stands from 60 to 160 down the page.
        let standing = shape(2, Shape::Rectangle, 9000);
        assert!(standing.contains(150.0, 150.0, 0.0));
        assert!(!standing.contains(190.0, 115.0, 0.0));
        let (fx, fy) = standing.to_frame(150.0, 65.0);
        let (px, py) = standing.to_page(fx, fy);
        assert!((px - 150.0).abs() < 1e-3 && (py - 65.0).abs() < 1e-3);
        // Counterclockwise: the right end of the frame goes to the top.
        assert!(fx > 90.0 && (fy - 10.0).abs() < 1e-3);
        // A line is hit near it, not anywhere in its frame.
        let line = shape(3, Shape::Line { rising: false }, 0);
        assert!(line.contains(150.0, 111.0, 2.0));
        assert!(!line.contains(110.0, 118.0, 2.0));
        let objects = [flat, line];
        assert_eq!(object_at(&objects, 150.0, 110.0, 2.0, false), Some(1));
        assert_eq!(object_at(&objects, 110.0, 118.0, 2.0, false), Some(0));
        assert_eq!(object_at(&objects, 10.0, 10.0, 2.0, false), None);
        // A bent connection line is hit along its curve (OBJ-31).
        let (from, to) = ((100.0, 120.0), (200.0, 120.0));
        let (frame, bent) = desk_model::Connection::default()
            .pulled_to((None, from), (None, to), (150.0, 100.0))
            .2
            .between(from, to);
        let bent = PlacedObject::new(
            &Object::new(
                NodeId::new(4).unwrap(),
                Shape::Connection(bent).into(),
                frame,
            ),
            None,
            0.0,
        );
        assert!(bent.contains(150.0, 100.0, 2.0));
        assert!(!bent.contains(150.0, 119.0, 2.0));
    }
}
