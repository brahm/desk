// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the objects dragged snap to, with the alignment guides that show
//! it (OBJ-27): the middles and the edges of the page and of the other
//! objects, the guides fixed on the pages, and the sizes and the spaces
//! of the other objects (B-124 AC-27 to AC-30).

use desk_layout::{DocumentLayout, PlacedObject};
use desk_model::{NodeId, ObjectKind};

use super::handles::{Handle, Resized, SMALLEST, resize};
use crate::view::{Guide, GuideLook};

/// A box on a page: left, top, right and bottom.
type Bounds = (f32, f32, f32, f32);

/// Where a part of a box is along an axis: where it starts and ends.
type Span = (f32, f32);

/// How far apart two places are the same, in points.
const SAME: f32 = 0.05;

/// How far from an object the line of its size is, in times the reach of
/// a drag, which keeps it clear of the handles at any zoom.
const AWAY: f32 = 2.0;

/// What a drag snaps to: a middle, an edge, or a guide fixed on the
/// pages, which the middle and the edges of what is dragged snap to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Middle,
    Edge,
    Fixed,
}

/// The place of a box along the axis that is being looked at, and along
/// the other one.
#[derive(Clone, Copy, Debug)]
struct Placed {
    along: Span,
    beside: Span,
}

impl Placed {
    fn new((x0, y0, x1, y1): Bounds, down: bool) -> Self {
        let (across, height) = ((x0, x1), (y0, y1));
        if down {
            Self {
                along: height,
                beside: across,
            }
        } else {
            Self {
                along: across,
                beside: height,
            }
        }
    }

    fn size(self) -> f32 {
        self.along.1 - self.along.0
    }

    /// The part beside the axis that two boxes share, when they do.
    fn shared(self, other: Self) -> Option<Span> {
        let from = self.beside.0.max(other.beside.0);
        let to = self.beside.1.min(other.beside.1);
        (to > from).then_some((from, to))
    }
}

/// The edges and middles that a drag snaps to, across and down, on a
/// page: those of the paper and of its margins, and those of the objects
/// that are not dragged.
pub(super) struct Snaps {
    across: Vec<(f32, Target)>,
    down: Vec<(f32, Target)>,
    width: f32,
    height: f32,
    /// The page, from 0, whose fixed guides count.
    page: usize,
    /// The other objects, but the lines, and whether each is upright.
    boxes: Vec<(Bounds, bool)>,
    /// Whether an object snaps to the sizes of the others.
    sizes: bool,
    /// Whether it snaps to the spaces between them.
    spaces: bool,
}

impl Snaps {
    pub fn new(layout: &DocumentLayout, page: usize, moving: &[NodeId]) -> Self {
        use Target::{Edge, Middle};
        let mut out = Self {
            across: Vec::new(),
            down: Vec::new(),
            width: 0.0,
            height: 0.0,
            page,
            boxes: Vec::new(),
            sizes: true,
            spaces: true,
        };
        let Some(page) = layout.pages.get(page) else {
            return out;
        };
        let (width, height) = layout.size_of(page);
        (out.width, out.height) = (width, height);
        // A sheet has no edges of its own: only what is on it counts.
        if page.size.is_none() {
            out.across
                .extend([(0.0, Edge), (width / 2.0, Middle), (width, Edge)]);
            out.down
                .extend([(0.0, Edge), (height / 2.0, Middle), (height, Edge)]);
            out.across
                .extend([(page.margins.0, Edge), (width - page.margins.1, Edge)]);
            out.down.extend([(page.body.0, Edge), (page.body.1, Edge)]);
        }
        out.add(&page.objects, moving);
        out
    }

    /// Adds the objects that are not dragged. A group with one of those
    /// dragged in it gives its other objects.
    fn add(&mut self, objects: &[PlacedObject], moving: &[NodeId]) {
        use Target::{Edge, Middle};
        for other in objects {
            if moving.contains(&other.object.id) {
                continue;
            }
            if moving.iter().any(|id| other.object.member(*id).is_some()) {
                self.add(&other.members(), moving);
                continue;
            }
            let bounds @ (x0, y0, x1, y1) = other.bounds();
            self.across
                .extend([(x0, Edge), ((x0 + x1) / 2.0, Middle), (x1, Edge)]);
            self.down
                .extend([(y0, Edge), ((y0 + y1) / 2.0, Middle), (y1, Edge)]);
            let line = matches!(&other.object.kind, ObjectKind::Shape(s) if s.is_line());
            if !line {
                self.boxes.push((bounds, other.object.rotation == 0));
            }
        }
    }

    /// The same, and the guides fixed on its page too (OBJ-28).
    pub fn with_fixed(mut self, guides: &[desk_model::FixedGuide]) -> Self {
        for guide in guides.iter().filter(|g| g.is_on(self.page)) {
            let at = guide.at.to_pt() as f32;
            if guide.vertical {
                self.across.push((at, Target::Fixed));
            } else {
                self.down.push((at, Target::Fixed));
            }
        }
        self
    }

    /// Only the middles, the edges, both or neither, as the preferences
    /// show guides at them (OBJ-27); the fixed guides stay.
    pub fn at(mut self, middles: bool, edges: bool) -> Self {
        let keep = |(_, target): &(f32, Target)| match target {
            Target::Middle => middles,
            Target::Edge => edges,
            Target::Fixed => true,
        };
        self.across.retain(keep);
        self.down.retain(keep);
        self
    }

    /// Whether the sizes and the spaces of the other objects count, as the
    /// preferences show guides for them (B-238).
    pub fn relative(mut self, sizes: bool, spaces: bool) -> Self {
        (self.sizes, self.spaces) = (sizes, spaces);
        self
    }

    fn targets(&self, down: bool) -> &[(f32, Target)] {
        if down { &self.down } else { &self.across }
    }

    /// The guide across or down the whole page at a place.
    fn guide(&self, at: f32, down: bool) -> Guide {
        let (from, to) = if down {
            ((0.0, at), (self.width, at))
        } else {
            ((at, 0.0), (at, self.height))
        };
        self.line(from, to, GuideLook::Alignment)
    }

    fn line(&self, from: (f32, f32), to: (f32, f32), look: GuideLook) -> Guide {
        let point = |(x, y): (f32, f32)| (f64::from(x), f64::from(y));
        Guide {
            page: self.page,
            from: point(from),
            to: point(to),
            look,
        }
    }

    /// The line of a size or a space along an axis, at a place beside it.
    fn measure(&self, (from, to): Span, beside: f32, down: bool) -> Guide {
        if down {
            self.line((beside, from), (beside, to), GuideLook::Measure)
        } else {
            self.line((from, beside), (to, beside), GuideLook::Measure)
        }
    }

    /// How far to move a box for its edges or middles to meet the nearest
    /// within `reach`, or for the spaces beside it to be equal, with the
    /// guides that show it. `along` says whether it can go across and
    /// down.
    pub fn moved(
        &self,
        bounds: Bounds,
        reach: f32,
        along: (bool, bool),
    ) -> ((f32, f32), Vec<Guide>) {
        let mut guides = Vec::new();
        let mut shifts = [0.0; 2];
        for (down, free) in [(false, along.0), (true, along.1)] {
            let own = Placed::new(bounds, down);
            let reach = if free { reach } else { SAME };
            let (lo, hi) = own.along;
            let met = self
                .targets(down)
                .iter()
                .flat_map(|&(at, of)| {
                    // Middles meet middles and edges meet edges, as in
                    // Pages; a fixed guide takes either.
                    let edges = [lo, hi].into_iter().filter(move |_| of != Target::Middle);
                    let middle = (of != Target::Edge).then_some((lo + hi) / 2.0);
                    edges.chain(middle).map(move |point| (at - point, at))
                })
                .filter(|(shift, _)| shift.abs() <= reach)
                .min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
            let spaced = self
                .even_places(own, reach, down)
                .into_iter()
                .filter(|shift| shift.abs() <= reach)
                .min_by(|a, b| a.abs().total_cmp(&b.abs()));
            // An alignment wins a tie, and both show where they agree.
            let shift = match (met, spaced) {
                (Some((met, _)), Some(spaced)) if spaced.abs() < met.abs() => spaced,
                (Some((met, _)), _) => met,
                (None, spaced) => spaced.unwrap_or_default(),
            };
            if let Some((_, at)) = met.filter(|(met, _)| (met - shift).abs() <= SAME) {
                guides.push(self.guide(at, down));
            }
            shifts[usize::from(down)] = if free { shift } else { 0.0 };
        }
        let [dx, dy] = shifts;
        let (x0, y0, x1, y1) = bounds;
        let at = (x0 + dx, y0 + dy, x1 + dx, y1 + dy);
        for down in [false, true] {
            guides.extend(self.even_spaces(Placed::new(at, down), down));
        }
        ((dx, dy), guides)
    }

    /// The other objects that one would meet going along an axis, in
    /// order.
    fn row(&self, own: Placed, down: bool) -> Vec<Placed> {
        if !self.spaces {
            return Vec::new();
        }
        let mut row: Vec<Placed> = self
            .boxes
            .iter()
            .map(|(b, _)| Placed::new(*b, down))
            .filter(|b| b.shared(own).is_some())
            .collect();
        row.sort_by(|a, b| a.along.0.total_cmp(&b.along.0));
        row
    }

    /// How far a box is from each place where the space beside it is that
    /// on its other side, or one between two others.
    fn even_places(&self, own: Placed, reach: f32, down: bool) -> Vec<f32> {
        let row = self.row(own, down);
        let (lo, hi) = own.along;
        let (before, after) = beside(&row, (lo + reach, hi - reach));
        let mut out = Vec::new();
        if let (Some(before), Some(after)) = (before, after)
            && after.along.0 - before.along.1 > own.size()
        {
            out.push((before.along.1 + after.along.0 - lo - hi) / 2.0);
        }
        for (from, to, _) in spaces(&row) {
            let space = to - from;
            out.extend(before.map(|b| b.along.1 + space - lo));
            out.extend(after.map(|a| a.along.0 - space - hi));
        }
        out
    }

    /// The lines of the spaces beside a box and between the others that
    /// are equal, when two of them are.
    fn even_spaces(&self, own: Placed, down: bool) -> Vec<Guide> {
        let row = self.row(own, down);
        let (lo, hi) = own.along;
        let (before, after) = beside(&row, (lo + SAME, hi - SAME));
        let middle = |s: Span| (s.0 + s.1) / 2.0;
        let mut all: Vec<(f32, f32, f32)> = Vec::new();
        for (other, space) in [
            (before, before.map(|b| (b.along.1, lo))),
            (after, after.map(|a| (hi, a.along.0))),
        ] {
            if let (Some(shared), Some((from, to))) = (other.and_then(|o| o.shared(own)), space)
                && to - from > SAME
            {
                all.push((from, to, middle(shared)));
            }
        }
        let near = all.clone();
        // The space the box is in is not one between two others.
        all.extend(
            spaces(&row)
                .into_iter()
                .filter(|(from, to, _)| *to <= lo + SAME || *from >= hi - SAME),
        );
        let equal =
            |a: &(f32, f32, f32), b: &(f32, f32, f32)| ((a.1 - a.0) - (b.1 - b.0)).abs() <= SAME;
        all.iter()
            .filter(|s| near.iter().any(|n| equal(n, s)))
            .filter(|s| all.iter().filter(|o| equal(o, s)).count() > 1)
            .map(|&(from, to, at)| self.measure((from, to), at, down))
            .collect()
    }

    /// An object resized by a handle dragged to a point, as [`resize`]
    /// does, with its side, its middle or its size on the nearest place
    /// within `reach`, and the guides that show it.
    pub fn resized(
        &self,
        placed: &PlacedObject,
        handle: Handle,
        point: (f32, f32),
        (keep, from_center): (bool, bool),
        reach: f32,
    ) -> (Resized, Vec<Guide>) {
        let resize = |point| resize(placed, handle, point, keep, from_center);
        if matches!(handle, Handle::Start | Handle::End) {
            let (x, y) = point;
            let ((dx, dy), guides) = self.moved((x, y, x, y), reach, (true, true));
            return (resize((x + dx, y + dy)), guides);
        }
        let free = resize(point);
        let sides = handle.sides();
        // A corner that keeps the proportions goes along the diagonal.
        let diagonal = |(x, y, width, height, _): &Resized| {
            let (right, down) = (sides.0?, sides.1?);
            (keep && self.sizes).then(|| {
                let mut now = placed.clone();
                (now.x, now.y, now.width, now.height) = (*x, *y, *width, *height);
                let corner = |right: bool, down: bool| {
                    let at = |far: bool, size: &f32| if far { *size } else { 0.0 };
                    now.to_page(at(right, width), at(down, height))
                };
                let across = corner(!right, !down);
                self.line(across, corner(right, down), GuideLook::Diagonal)
            })
        };
        // The sides of a turned object do not run along the page.
        if placed.object.rotation != 0 {
            let guides = diagonal(&free).into_iter().collect();
            return (free, guides);
        }
        let axis = |side: Option<bool>, down: bool| {
            let was = Placed::new(placed.bounds(), down).along;
            let now = Placed::new(bounds_of(&free), down).along;
            side.map(|far| Side::new(was, now, far, from_center))
        };
        let (across, down) = (axis(sides.0, false), axis(sides.1, true));
        let near =
            |side: Option<Side>, down: bool| side.and_then(|side| self.nearest(side, reach, down));
        let (x, y) = (near(across, false), near(down, true));
        if x.is_none() && y.is_none() {
            let guides = diagonal(&free).into_iter().collect();
            return (free, guides);
        }
        let to = if keep && placed.width > 0.0 && placed.height > 0.0 {
            // The side that is nearer takes the other along, on the line
            // from the point that stays through the handle.
            let scale = match (across.zip(x), down.zip(y)) {
                (Some((a, x)), Some((d, y))) => {
                    if (x - a.now).abs() <= (y - d.now).abs() {
                        a.scale(x)
                    } else {
                        d.scale(y)
                    }
                }
                (Some((side, at)), None) | (None, Some((side, at))) => side.scale(at),
                (None, None) => 1.0,
            };
            let at = |side: Option<Side>, point| side.map_or(point, |s| s.at_scale(scale));
            (at(across, point.0), at(down, point.1))
        } else {
            (x.unwrap_or(point.0), y.unwrap_or(point.1))
        };
        let out = resize(to);
        let mut guides = self.met(bounds_of(&out), sides, from_center, AWAY * reach);
        guides.extend(diagonal(&out));
        (out, guides)
    }

    /// The nearest place within `reach` for the side dragged.
    fn nearest(&self, side: Side, reach: f32, down: bool) -> Option<f32> {
        let places = self.targets(down).iter().flat_map(|&(at, of)| {
            // The middle goes half as far as the side, and stays when the
            // object grows both ways.
            let middle = (of != Target::Edge && !side.from_center).then_some(2.0 * at - side.still);
            let edge = (of != Target::Middle).then_some(at);
            edge.into_iter().chain(middle)
        });
        let sizes = self
            .sized()
            .map(|bounds| side.at_size(Placed::new(bounds, down).size()));
        places
            .chain(sizes)
            .filter(|at| side.can_be_at(*at) && (at - side.now).abs() <= reach)
            .min_by(|a, b| (a - side.now).abs().total_cmp(&(b - side.now).abs()))
    }

    /// The objects whose size another can take: the upright ones.
    fn sized(&self) -> impl Iterator<Item = Bounds> + '_ {
        self.boxes
            .iter()
            .filter(|(_, upright)| *upright && self.sizes)
            .map(|(bounds, _)| *bounds)
    }

    /// The guides that a box resized by some of its sides meets, with the
    /// lines of sizes so far away from the objects.
    fn met(
        &self,
        bounds: Bounds,
        sides: (Option<bool>, Option<bool>),
        from_center: bool,
        away: f32,
    ) -> Vec<Guide> {
        let mut guides = Vec::new();
        for (side, down) in [(sides.0, false), (sides.1, true)] {
            let Some(far) = side else { continue };
            let own = Placed::new(bounds, down);
            let (lo, hi) = own.along;
            let meets = |point: f32, other: Target| {
                self.targets(down)
                    .iter()
                    .find(|(at, of)| *of != other && (at - point).abs() <= SAME)
                    .map(|(at, _)| self.guide(*at, down))
            };
            if !far || from_center {
                guides.extend(meets(lo, Target::Middle));
            }
            if far || from_center {
                guides.extend(meets(hi, Target::Middle));
            }
            if !from_center {
                guides.extend(meets((lo + hi) / 2.0, Target::Edge));
            }
            let same: Vec<Placed> = self
                .sized()
                .map(|bounds| Placed::new(bounds, down))
                .filter(|other| (other.size() - own.size()).abs() <= SAME)
                .collect();
            if !same.is_empty() {
                guides.extend(
                    std::iter::once(own)
                        .chain(same)
                        .map(|b| self.measure(b.along, b.beside.0 - away, down)),
                );
            }
        }
        guides
    }
}

/// A side of a box that a handle drags along an axis.
#[derive(Clone, Copy, Debug)]
struct Side {
    /// Where it was before the drag, and where the pointer has it.
    was: f32,
    now: f32,
    /// What stays: the side across from it, or the middle.
    still: f32,
    /// Whether it is the right or the bottom one.
    far: bool,
    from_center: bool,
}

impl Side {
    fn new(was: Span, now: Span, far: bool, from_center: bool) -> Self {
        let of = |(lo, hi): Span| if far { (hi, lo) } else { (lo, hi) };
        let (side, across) = of(was);
        Self {
            was: side,
            now: of(now).0,
            still: if from_center {
                (was.0 + was.1) / 2.0
            } else {
                across
            },
            far,
            from_center,
        }
    }

    /// Where it is when the box has a size.
    fn at_size(self, size: f32) -> f32 {
        let out = if self.from_center { size / 2.0 } else { size };
        self.still + if self.far { out } else { -out }
    }

    /// Whether it can go to a place without passing what stays.
    fn can_be_at(self, at: f32) -> bool {
        let out = if self.far {
            at - self.still
        } else {
            self.still - at
        };
        out >= SMALLEST
    }

    /// How many times larger the box is with the side at a place.
    fn scale(self, at: f32) -> f32 {
        (at - self.still) / (self.was - self.still)
    }

    fn at_scale(self, scale: f32) -> f32 {
        self.still + (self.was - self.still) * scale
    }
}

fn bounds_of((x, y, width, height, _): &Resized) -> Bounds {
    (*x, *y, x + width, y + height)
}

/// The nearest of a row that ends before a place, and the nearest that
/// starts after another.
fn beside(row: &[Placed], (before, after): Span) -> (Option<Placed>, Option<Placed>) {
    let ends = row.iter().filter(|b| b.along.1 <= before);
    let starts = row.iter().filter(|b| b.along.0 >= after);
    (
        ends.max_by(|a, b| a.along.1.total_cmp(&b.along.1)).copied(),
        starts
            .min_by(|a, b| a.along.0.total_cmp(&b.along.0))
            .copied(),
    )
}

/// The spaces between the objects of a row, each with where its line goes
/// beside the axis.
fn spaces(row: &[Placed]) -> Vec<(f32, f32, f32)> {
    let mut out = Vec::new();
    let mut last: Option<Placed> = None;
    for next in row {
        if let Some(last) = last
            && next.along.0 - last.along.1 > SAME
            && let Some((from, to)) = last.shared(*next)
        {
            out.push((last.along.1, next.along.0, (from + to) / 2.0));
        }
        if last.is_none_or(|last| next.along.1 > last.along.1) {
            last = Some(*next);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use desk_model::{Frame, Object, Shape};

    use super::*;

    #[test]
    fn obj_27_drags_snap_to_the_page_and_other_objects() {
        let mut editor = desk_model::Editor::new(desk_model::Document::new_word_processing());
        let other = editor
            .edit("Add", |e| {
                let id = e.new_id();
                e.add_object(Object::new(
                    id,
                    Shape::Rectangle.into(),
                    Frame::from_pt(300.0, 400.0, 100.0, 50.0),
                ))?;
                Ok(id)
            })
            .unwrap();
        let layout = crate::lay_out(editor.document());
        let snaps = Snaps::new(&layout, 0, &[]);
        let width = layout.setup.width.to_pt() as f32;
        // The middle of a box near the middle of the page snaps to it.
        let ((dx, dy), guides) = snaps.moved(
            (width / 2.0 - 52.0, 10.0, width / 2.0 + 48.0, 20.0),
            5.0,
            (true, true),
        );
        assert!((dx - 2.0).abs() < 0.01 && dy == 0.0);
        assert_eq!(guides.len(), 1);
        // Its top snaps to the bottom of the other object, unless that is
        // the one moved.
        let ((_, dy), _) = snaps.moved((10.0, 448.0, 20.0, 460.0), 5.0, (true, true));
        assert!((dy - 2.0).abs() < 0.01);
        let alone = Snaps::new(&layout, 0, &[other]);
        let ((_, dy), _) = alone.moved((10.0, 448.0, 20.0, 460.0), 5.0, (true, true));
        assert_eq!(dy, 0.0);
        // As Pages comes, only middles snap: the edges do not meet, and
        // the middle of a box meets the middle of the other object.
        let middles = Snaps::new(&layout, 0, &[]).at(true, false);
        let ((_, dy), _) = middles.moved((10.0, 448.0, 20.0, 460.0), 5.0, (true, true));
        assert_eq!(dy, 0.0);
        let ((_, dy), _) = middles.moved((10.0, 419.0, 20.0, 429.0), 5.0, (true, true));
        assert!((dy - 1.0).abs() < 0.01);
    }

    /// A page with rectangles at these places and of these sizes.
    fn page_with(frames: &[(f64, f64, f64, f64)]) -> (DocumentLayout, Vec<PlacedObject>) {
        let mut editor = desk_model::Editor::new(desk_model::Document::new_word_processing());
        for &(x, y, width, height) in frames {
            editor
                .edit("Add", |e| {
                    let id = e.new_id();
                    let frame = Frame::from_pt(x, y, width, height);
                    e.add_object(Object::new(id, Shape::Rectangle.into(), frame))
                })
                .unwrap();
        }
        let layout = crate::lay_out(editor.document());
        let mut placed = layout.pages[0].objects.clone();
        placed.sort_by_key(|p| p.object.id);
        (layout, placed)
    }

    /// The ends of the lines that show a size or a space along the page.
    fn measures(guides: &[Guide]) -> Vec<(f64, f64)> {
        let mut out: Vec<_> = guides
            .iter()
            .filter(|g| g.look == GuideLook::Measure && g.from.1 == g.to.1)
            .map(|g| (g.from.0.round(), g.to.0.round()))
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    const FREE: (bool, bool) = (false, false);

    /// AC-27 of docs/specs/B-124-arrange.md.
    #[test]
    fn obj_27_a_side_dragged_snaps_to_edges_and_middles() {
        let (layout, placed) =
            page_with(&[(100.0, 100.0, 60.0, 40.0), (300.0, 400.0, 100.0, 50.0)]);
        let of = |middles, edges| {
            Snaps::new(&layout, 0, &[placed[0].object.id])
                .at(middles, edges)
                .relative(false, false)
        };
        // The right side meets the left one of the other object.
        let near = (297.0, 120.0);
        let ((x, _, width, ..), guides) =
            of(false, true).resized(&placed[0], Handle::Right, near, FREE, 5.0);
        assert_eq!((x, width), (100.0, 200.0));
        assert_eq!((guides.len(), guides[0].from.0), (1, 300.0));
        // Its middle meets the middle, twice as far from the side.
        let near = (597.0, 120.0);
        let ((_, _, width, ..), guides) =
            of(true, false).resized(&placed[0], Handle::Right, near, FREE, 5.0);
        assert_eq!(width, 500.0);
        assert_eq!((guides.len(), guides[0].from.0), (1, 350.0));
        // With the switches off, it goes where the pointer is.
        let ((_, _, width, ..), guides) =
            of(false, false).resized(&placed[0], Handle::Right, near, FREE, 5.0);
        assert_eq!((width, guides.len()), (497.0, 0));
        // With its proportions kept, a corner takes both sides along.
        let ((x, y, width, height, _), _) = of(false, true).resized(
            &placed[0],
            Handle::BottomRight,
            (297.0, 180.0),
            (true, false),
            5.0,
        );
        assert_eq!((x, y.round(), width), (100.0, 100.0, 200.0));
        assert!((height - 200.0 * 40.0 / 60.0).abs() < 0.01);
        // About its middle, the side across goes as far the other way.
        let ((x, _, width, ..), _) = of(false, true).resized(
            &placed[0],
            Handle::Right,
            (297.0, 120.0),
            (false, true),
            5.0,
        );
        assert_eq!((x, width), (-40.0, 340.0));
        // A turned object has no sides along the page.
        let mut turned = placed[0].clone();
        turned.object.rotation = 4500;
        let snaps = of(true, true);
        let (_, guides) = snaps.resized(&turned, Handle::Right, near, FREE, 5.0);
        assert_eq!(guides, []);
    }

    /// AC-27 of docs/specs/B-124-arrange.md: a line has ends and no sides.
    #[test]
    fn obj_27_an_end_of_a_line_snaps() {
        let (layout, placed) =
            page_with(&[(100.0, 100.0, 60.0, 40.0), (300.0, 400.0, 100.0, 50.0)]);
        let mut line = placed[0].clone();
        line.object.kind = Shape::Line { rising: false }.into();
        let snaps = Snaps::new(&layout, 0, &[line.object.id]).at(false, true);
        let ((_, _, width, height, _), guides) =
            snaps.resized(&line, Handle::End, (298.0, 397.0), FREE, 5.0);
        assert_eq!((width, height, guides.len()), (200.0, 300.0, 2));
    }

    /// AC-28 of docs/specs/B-124-arrange.md, and KS-0709.
    #[test]
    fn obj_27_a_size_snaps_to_that_of_another() {
        let (layout, placed) =
            page_with(&[(100.0, 100.0, 60.0, 40.0), (300.0, 400.0, 110.0, 50.0)]);
        let snaps = Snaps::new(&layout, 0, &[placed[0].object.id]).at(false, false);
        let near = (207.0, 120.0);
        let ((_, _, width, ..), guides) = snaps.resized(&placed[0], Handle::Right, near, FREE, 5.0);
        assert_eq!(width, 110.0);
        assert_eq!(measures(&guides), [(100.0, 210.0), (300.0, 410.0)]);
        // The lines are above the objects.
        assert!(guides[0].from.1 < 100.0 && guides[1].from.1 < 400.0);
        // About its middle, each side goes half as far.
        let ((x, _, width, ..), _) = snaps.resized(
            &placed[0],
            Handle::Right,
            (183.0, 120.0),
            (false, true),
            5.0,
        );
        assert_eq!((x, width), (75.0, 110.0));
        let off = snaps.relative(false, true);
        let ((_, _, width, ..), guides) = off.resized(&placed[0], Handle::Right, near, FREE, 5.0);
        assert_eq!((width, guides.len()), (107.0, 0));
    }

    /// AC-28 of docs/specs/B-124-arrange.md: what a corner that
    /// keeps the proportions shows.
    #[test]
    fn obj_27_a_corner_in_proportion_shows_its_diagonal() {
        let (layout, placed) =
            page_with(&[(100.0, 100.0, 60.0, 40.0), (300.0, 400.0, 110.0, 50.0)]);
        let snaps = Snaps::new(&layout, 0, &[placed[0].object.id]).at(false, false);
        let corner = |snaps: &Snaps, placed: &PlacedObject, at, keep| {
            let ((_, _, width, height, _), guides) =
                snaps.resized(placed, Handle::BottomRight, at, (keep, false), 5.0);
            (width.round(), height.round(), guides)
        };
        let diagonals = |guides: &[Guide]| -> Vec<_> {
            let of = guides.iter().filter(|g| g.look == GuideLook::Diagonal);
            of.map(|g| [g.from.0, g.from.1, g.to.0, g.to.1].map(f64::round))
                .collect()
        };
        // It stops at the width of the other, which alone shows its line.
        let (width, height, guides) = corner(&snaps, &placed[0], (207.0, 171.0), true);
        assert_eq!((width, height), (110.0, 73.0));
        assert_eq!(measures(&guides).len(), 2);
        assert_eq!(guides.len(), 3);
        assert_eq!(diagonals(&guides), [[100.0, 100.0, 210.0, 173.0]]);
        // Away from every size, the diagonal is alone.
        let far = (250.0, 200.0);
        let (.., guides) = corner(&snaps, &placed[0], far, true);
        assert_eq!((guides.len(), diagonals(&guides).len()), (1, 1));
        // A turned object has it between its own corners.
        let mut turned = placed[0].clone();
        turned.object.rotation = 9_000;
        let (width, height, guides) = corner(&snaps, &turned, (170.0, 60.0), true);
        assert!(width > 60.0 && height > 40.0);
        let [x0, y0, x1, y1] = diagonals(&guides)[0];
        assert_eq!((x1 - x0).abs(), f64::from(height));
        assert_eq!((y1 - y0).abs(), f64::from(width));
        // None with the proportions free, nor with the switch off.
        assert!(diagonals(&corner(&snaps, &placed[0], far, false).2).is_empty());
        let page = snaps.relative(false, false);
        assert!(corner(&page, &placed[0], far, true).2.is_empty());
    }

    /// AC-29 of docs/specs/B-124-arrange.md, and KS-0709.
    #[test]
    fn obj_27_spaces_snap_to_those_of_the_others() {
        let row = [
            (50.0, 100.0, 40.0, 40.0),
            (120.0, 110.0, 40.0, 40.0),
            (400.0, 100.0, 50.0, 40.0),
        ];
        let (layout, _) = page_with(&row);
        let snaps = Snaps::new(&layout, 0, &[]).at(false, false);
        let moved = |x: f32, y: f32| snaps.moved((x, y, x + 60.0, y + 30.0), 5.0, (true, true));
        // In the middle of the two beside it.
        let ((dx, dy), guides) = moved(247.0, 105.0);
        assert_eq!((dx, dy), (3.0, 0.0));
        assert_eq!(measures(&guides), [(160.0, 250.0), (310.0, 400.0)]);
        // As far from the one before as that is from the one before it.
        let ((dx, _), guides) = moved(188.0, 105.0);
        assert_eq!(dx, 2.0);
        assert_eq!(measures(&guides), [(90.0, 120.0), (160.0, 190.0)]);
        // Beside none, it goes where the pointer takes it.
        let ((dx, _), guides) = moved(188.0, 300.0);
        assert_eq!((dx, measures(&guides).len()), (0.0, 0));
        // A move kept down the page does not snap across it.
        let kept = snaps.moved((188.0, 105.0, 248.0, 135.0), 5.0, (false, true));
        assert_eq!(kept.0.0, 0.0);
        let off = snaps.relative(true, false);
        let ((dx, _), guides) = off.moved((247.0, 105.0, 307.0, 135.0), 5.0, (true, true));
        assert_eq!((dx, guides.len()), (0.0, 0));
    }
}
