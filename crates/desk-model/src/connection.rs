// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Connection lines, which join two objects and follow them when they
//! move, as those of Pages do (OBJ-31).
//!
//! A connection line starts and ends on the outline of the objects it
//! joins, or as far from it as its offsets say, on the way from the middle
//! of each to the middle of the line. It is straight, a curve, or goes
//! around the two objects with corners. Each edit moves the lines to the objects they join; one
//! whose object is gone, grouped or put elsewhere lets go of it and stays
//! where it was.

use crate::error::ModelError;
use crate::id::NodeId;
use crate::object::{Anchor, Frame, Object, ObjectKind, POLYGON_SCALE, Shape};
use crate::shape_path::PathSegment;
use crate::transaction::Edit;
use crate::units::Length;

/// The way that a connection line goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ConnectionKind {
    /// Straight from end to end.
    #[default]
    Straight,
    /// A curve, bent at its middle.
    Curved,
    /// In pieces across and down the page: three, or four with
    /// [`Connection::outs`].
    Corner {
        /// Whether its first piece goes down the page, and not across it.
        down: bool,
    },
}

impl ConnectionKind {
    /// The kind whichever way a corner turns.
    pub fn any_way(self) -> Self {
        match self {
            Self::Corner { .. } => Self::Corner { down: false },
            kind => kind,
        }
    }
}

/// A line that joins two objects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Connection {
    /// The way it goes.
    pub kind: ConnectionKind,
    /// The object it starts at, if it is joined to one.
    pub start: Option<NodeId>,
    /// The object it ends at.
    pub end: Option<NodeId>,
    /// Where it starts, in parts of [`POLYGON_SCALE`] of its frame from
    /// the top left corner.
    pub from: (i32, i32),
    /// Where it ends.
    pub to: (i32, i32),
    /// How far its middle is pulled aside. Of a curve, to the left of the
    /// way from its start to its end, or to the right when below zero. Of
    /// a corner, the piece in the middle, from halfway between the ends to
    /// the right or down the page. Of a corner in four pieces, how far the
    /// handle is from the corner in the middle: before it when below zero,
    /// and else after it.
    pub bend: Length,
    /// Of a curve, how far its middle is from halfway, on the way from its
    /// start to its end. Of a corner in three pieces, how far the handle is
    /// from the middle of its piece, to the right or down the page.
    pub slide: Length,
    /// Of a corner in four pieces, which leaves one object across the page
    /// and comes to the other down it, or the other way around: how far
    /// from its start its first corner is, and from its end its last one,
    /// to the right or down the page.
    pub outs: Option<(Length, Length)>,
    /// How far from the object it starts at it keeps, while joined to one.
    pub start_offset: Length,
    /// How far from the object it ends at.
    pub end_offset: Length,
}

/// A point, in points.
type Point = (f64, f64);

/// An end of a line: the object it is joined to, if any, and where it is
/// while joined to none.
pub type ConnectionEnd<'a> = (Option<&'a Object>, Point);

/// How far from the objects a line with corners goes around them, in
/// points.
const AROUND: f64 = 20.0;

/// How near a line with corners goes to the point it is pulled to, in
/// points, when a way with fewer corners does.
const NEAR: f64 = 5.0;

/// How many times a curve is put again at most, to bring its middle to a
/// point.
const STEPS_TO_POINT: usize = 16;

/// In how many pieces a curve is searched for where it leaves an object.
const PIECES: usize = 64;

/// How far apart two placements of an end can be and still be taken as
/// the same, in points, so that an edit leaves a line that has not moved
/// as it is.
const SAME: f64 = 0.01;

impl Connection {
    /// Where it starts and ends, in points from the top left corner of a
    /// frame of `w` by `h` points.
    pub fn ends_in(&self, w: f64, h: f64) -> (Point, Point) {
        let scale = f64::from(POLYGON_SCALE);
        let at = |(x, y): (i32, i32)| (f64::from(x) / scale * w, f64::from(y) / scale * h);
        (at(self.from), at(self.to))
    }

    /// Where it starts and ends on the page of its frame.
    pub fn ends_on(&self, frame: &Frame) -> (Point, Point) {
        let (a, b) = self.ends_in(frame.width.to_pt(), frame.height.to_pt());
        let (x, y) = (frame.x.to_pt(), frame.y.to_pt());
        ((x + a.0, y + a.1), (x + b.0, y + b.1))
    }

    /// The line put between two points, with the frame that holds it.
    pub fn between(self, from: Point, to: Point) -> (Frame, Self) {
        let (x0, y0, x1, y1) = self.bounds(from, to);
        // A straight line along an edge still has a frame.
        let (w, h) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
        let scale = f64::from(POLYGON_SCALE);
        let part = |(x, y): Point| {
            (
                ((x - x0) / w * scale).round() as i32,
                ((y - y0) / h * scale).round() as i32,
            )
        };
        let frame = Frame::from_pt(x0, y0, w, h);
        (
            frame,
            Self {
                from: part(from),
                to: part(to),
                ..self
            },
        )
    }

    /// The line between two points as another kind.
    #[must_use]
    pub fn of_kind(self, kind: ConnectionKind, from: Point, to: Point) -> Self {
        self.turned_into(kind, (None, from), (None, to)).2
    }

    /// The line as another kind, with where it starts and ends. A curve and
    /// a line with corners go through the same middle, where it lets them
    /// go around what they join. A curve that nothing pulled leaves the
    /// object above across the page and comes down on the other one, as in
    /// Pages 16.0, or is straight between two that are level or plumb
    /// (D-160).
    #[must_use]
    pub fn turned_into(
        &self,
        kind: ConnectionKind,
        start: ConnectionEnd<'_>,
        end: ConnectionEnd<'_>,
    ) -> (Point, Point, Self) {
        use ConnectionKind::{Corner, Curved};
        let (from, to) = (start.1, end.1);
        let middle = self.middle(from, to);
        let unbent = Self {
            kind,
            ..self.unbent()
        };
        match (self.kind, kind) {
            (Curved, Curved) | (Corner { .. }, Corner { .. }) => self.reaching(start, end),
            (Curved, Corner { .. }) => {
                let down = (to.1 - from.1).abs() > (to.0 - from.0).abs();
                let kind = Corner { down };
                Self { kind, ..unbent }.pulled_to(start, end, middle)
            }
            (_, Curved) if self.pulled() == (0.0, 0.0) && self.outs.is_none() => {
                let (a, b) = (middle_of(start), middle_of(end));
                let bent = (a.0 - b.0).abs() > SAME && (a.1 - b.1).abs() > SAME;
                let corner = if bent {
                    // From the one above, down onto the other.
                    (if a.1 < b.1 { b.0 } else { a.0 }, a.1.min(b.1))
                } else {
                    ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
                };
                unbent.curved_by(start, end, corner)
            }
            (_, Curved) => unbent.pulled_to(start, end, middle),
            _ => unbent.reaching(start, end),
        }
    }

    /// The line with its middle at rest.
    fn unbent(&self) -> Self {
        Self {
            bend: Length::ZERO,
            slide: Length::ZERO,
            outs: None,
            ..*self
        }
    }

    /// How far its middle is from halfway: aside, and on its way.
    fn pulled(&self) -> Point {
        (self.bend.to_pt(), self.slide.to_pt())
    }

    /// The line with its middle pulled to a point, which makes a curve of a
    /// straight one. One with corners goes through the point around what it
    /// joins, or through the object that the point is in, as in Pages 16.0,
    /// and stays as it is when there is no such way.
    #[must_use]
    pub fn pulled_to(
        &self,
        start: ConnectionEnd<'_>,
        end: ConnectionEnd<'_>,
        point: Point,
    ) -> (Point, Point, Self) {
        let ConnectionKind::Corner { down } = self.kind else {
            return self.curve_through(start, end, point);
        };
        self.corner_through(start, end, down, point)
            .unwrap_or_else(|| self.reaching(start, end))
    }

    /// The curve between the objects at two ends whose middle is at a
    /// point.
    fn curve_through(
        &self,
        start: ConnectionEnd<'_>,
        end: ConnectionEnd<'_>,
        point: Point,
    ) -> (Point, Point, Self) {
        let (a, b) = (middle_of(start), middle_of(end));
        let mut corner = (
            2.0 * point.0 - (a.0 + b.0) / 2.0,
            2.0 * point.1 - (a.1 + b.1) / 2.0,
        );
        let mut curve = self.curved_by(start, end, corner);
        // The objects cover as much of the curve as they are big, so its
        // middle is not that of what shows: a few steps bring that one there.
        for _ in 0..STEPS_TO_POINT {
            let middle = curve.2.middle(curve.0, curve.1);
            let (dx, dy) = (point.0 - middle.0, point.1 - middle.1);
            if dx.hypot(dy) < SAME / 10.0 {
                break;
            }
            corner = (corner.0 + 2.0 * dx, corner.1 + 2.0 * dy);
            curve = self.curved_by(start, end, corner);
        }
        curve
    }

    /// The curve from the middle of one object to that of the other, with
    /// its control point at `corner`, as much of it as the two leave to
    /// show.
    fn curved_by(
        &self,
        start: ConnectionEnd<'_>,
        end: ConnectionEnd<'_>,
        corner: Point,
    ) -> (Point, Point, Self) {
        let (a, b) = (middle_of(start), middle_of(end));
        let at = |t: f64| quadratic(a, corner, b, t);
        let first = start.0.map_or(0.0, |o| leaves_at(o, at, self.start_offset));
        let last = end
            .0
            .map_or(0.0, |o| leaves_at(o, |t| at(1.0 - t), self.end_offset));
        // One over the other hides all of it but its middle.
        let (first, last) = if first + last < 1.0 {
            (first, 1.0 - last)
        } else {
            (0.0, 1.0)
        };
        let (from, to) = (at(first), at(last));
        let (bend, slide) = bend_through(from, to, at((first + last) / 2.0));
        let line = Self {
            kind: ConnectionKind::Curved,
            bend: Length::from_pt(bend),
            slide: Length::from_pt(slide),
            outs: None,
            ..self.joining(start, end)
        };
        (from, to, line)
    }

    /// The line with corners through a point, with as few as let it, or
    /// else the one nearest to it; none when each would cross what the line
    /// joins.
    fn corner_through(
        &self,
        start: ConnectionEnd<'_>,
        end: ConnectionEnd<'_>,
        down: bool,
        point: Point,
    ) -> Option<(Point, Point, Self)> {
        let plain = |down: bool| {
            let at = along(point, down);
            let far = |end: ConnectionEnd<'_>| at >= along(middle_of(end), down);
            let ends = [far(start), far(end)];
            let (from, to, mut line) =
                self.unbent().corners_by(start, end, down, ends, Some(at))?;
            // The handle stays at the point, or as near to it as the piece
            // in the middle goes.
            let (a, b) = (along(from, !down), along(to, !down));
            let near = along(point, !down).clamp(a.min(b), a.max(b));
            line.slide = Length::from_pt(near - (a + b) / 2.0);
            Some((from, to, line))
        };
        let ways = [plain(down), plain(!down)];
        let fewest = ways.iter().flatten().find(|way| goes_by(way, point, NEAR));
        fewest
            .copied()
            .or_else(|| self.in_four(start, end, point))
            .or_else(|| ways.into_iter().flatten().next())
    }

    /// The shortest line with corners in four pieces through a point: it
    /// leaves an object toward the point, turns there, goes back beside the
    /// objects and comes to the other one from that side.
    fn in_four(
        &self,
        start: ConnectionEnd<'_>,
        end: ConnectionEnd<'_>,
        point: Point,
    ) -> Option<(Point, Point, Self)> {
        let ways = [(false, false), (false, true), (true, false), (true, true)];
        ways.into_iter()
            .flat_map(|(from_end, down)| {
                let (one, other) = if from_end { (end, start) } else { (start, end) };
                let far = along(point, down) > along(middle_of(one), down);
                let side = leaves(one, down, far, self.offset(from_end));
                let turn = along(point, down) - along(side, down);
                // Where it goes back: at the point, or beside the objects, or
                // beside the one that the point is in.
                let at = along(point, !down);
                let edge = |of, last| reach_of(of, !down, last).1;
                let beside = if holds(other, point) { other } else { one };
                let above = edge(other, false).min(edge(beside, false)) - AROUND;
                let under = edge(other, true).max(edge(beside, true)) + AROUND;
                let lanes = if far == down {
                    [at, above, under]
                } else {
                    [at, under, above]
                };
                lanes.into_iter().filter_map(move |lane| {
                    let last = lane > along(middle_of(other), !down);
                    let side = leaves(other, !down, last, self.offset(!from_end));
                    let back = lane - along(side, !down);
                    if turn == 0.0 || (turn > 0.0) != far || back == 0.0 || (back > 0.0) != last {
                        return None;
                    }
                    let (turn, back) = (Length::from_pt(turn), Length::from_pt(back));
                    let handle = (lane - at).abs();
                    let line = Self {
                        kind: ConnectionKind::Corner {
                            down: down != from_end,
                        },
                        bend: Length::from_pt(if from_end { handle } else { -handle }),
                        slide: Length::ZERO,
                        outs: Some(if from_end { (back, turn) } else { (turn, back) }),
                        ..*self
                    };
                    line.four_by(start, end)
                        .filter(|way| goes_by(way, point, SAME))
                })
            })
            .min_by(|a, b| way_length(a).total_cmp(&way_length(b)))
    }

    /// The offset of its end, or of its start.
    fn offset(&self, end: bool) -> Length {
        if end {
            self.end_offset
        } else {
            self.start_offset
        }
    }

    /// The line with corners in four pieces between the objects as they
    /// are, or none when it would cross one that its handle is not in.
    fn four_by(
        &self,
        start: ConnectionEnd<'_>,
        end: ConnectionEnd<'_>,
    ) -> Option<(Point, Point, Self)> {
        let (ConnectionKind::Corner { down }, Some((first, last))) = (self.kind, self.outs) else {
            return None;
        };
        let from = leaves(start, down, first > Length::ZERO, self.start_offset);
        let to = leaves(end, !down, last > Length::ZERO, self.end_offset);
        let line = self.joining(start, end);
        let turns = line.turns(from, to);
        let handle = line.middle(from, to);
        let clear = |end: ConnectionEnd<'_>, pieces: &[Point]| {
            holds(end, handle) || !crosses(end.0, pieces)
        };
        (clear(start, &turns[1..]) && clear(end, &turns[..4])).then_some((from, to, line))
    }

    /// Where the line starts and ends with each end joined to an object, or
    /// at its point when it is joined to none.
    #[must_use]
    pub fn reaching(
        &self,
        start: ConnectionEnd<'_>,
        end: ConnectionEnd<'_>,
    ) -> (Point, Point, Self) {
        let line = self.joining(start, end);
        if let ConnectionKind::Corner { .. } = self.kind {
            return line.corners(start, end);
        }
        if line.kind == ConnectionKind::Curved {
            // Its middle stays as far aside from its ends, which move with
            // the objects: halfway there again brings it to rest.
            let mut middle = line.middle(start.1, end.1);
            let mut curve = line.curve_through(start, end, middle);
            for _ in 0..STEPS_TO_POINT {
                let next = line.middle(curve.0, curve.1);
                let (dx, dy) = (next.0 - middle.0, next.1 - middle.1);
                if dx.hypot(dy) < SAME {
                    break;
                }
                middle = (middle.0 + dx / 2.0, middle.1 + dy / 2.0);
                curve = line.curve_through(start, end, middle);
            }
            return curve;
        }
        // A straight line goes on the way from middle to middle.
        let (a, b) = (middle_of(start), middle_of(end));
        let reach =
            |end: ConnectionEnd<'_>, to, offset| end.0.map_or(end.1, |o| away_from(o, to, offset));
        let halfway = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let from = reach(start, halfway, line.start_offset);
        (from, reach(end, halfway, line.end_offset), line)
    }

    /// The line joined to the objects at two ends.
    fn joining(&self, start: ConnectionEnd<'_>, end: ConnectionEnd<'_>) -> Self {
        Self {
            start: start.0.map(|o| o.id),
            end: end.0.map(|o| o.id),
            ..*self
        }
    }

    /// The way of a line with corners that goes around the objects it joins:
    /// the one through the point it was pulled to, or else through the room
    /// between them, along the longer way first, then around both.
    fn corners(&self, start: ConnectionEnd<'_>, end: ConnectionEnd<'_>) -> (Point, Point, Self) {
        let (a, b) = (middle_of(start), middle_of(end));
        let pulled = self.pulled() != (0.0, 0.0) || self.outs.is_some();
        if let ConnectionKind::Corner { down } = self.kind
            && pulled
        {
            // Its handle stays where it is on the page.
            let point = self.middle(start.1, end.1);
            if let Some(kept) = self.corner_through(start, end, down, point) {
                return kept;
            }
        }
        let unbent = self.unbent();
        let longer = (b.1 - a.1).abs() > (b.0 - a.0).abs();
        let between = [longer, !longer].into_iter().find_map(|down| {
            let ahead = along(b, down) >= along(a, down);
            unbent.corners_by(start, end, down, [ahead, !ahead], None)
        });
        let around = || {
            let ways = [
                (longer, true),
                (longer, false),
                (!longer, true),
                (!longer, false),
            ];
            ways.into_iter()
                .filter_map(|(down, far)| {
                    let (_, one) = reach_of(start, down, far);
                    let (_, other) = reach_of(end, down, far);
                    let at = if far {
                        one.max(other) + AROUND
                    } else {
                        one.min(other) - AROUND
                    };
                    unbent.corners_by(start, end, down, [far, far], Some(at))
                })
                .min_by(|a, b| way_length(a).total_cmp(&way_length(b)))
        };
        between.or_else(around).unwrap_or_else(|| {
            // One object on the other leaves no way around: from middle to
            // middle.
            let kind = ConnectionKind::Corner { down: longer };
            let line = Self { kind, ..unbent };
            let middle = line.middle(a, b);
            let toward = |p: Point| {
                if longer {
                    (p.0, middle.1)
                } else {
                    (middle.0, p.1)
                }
            };
            let reach = |end: ConnectionEnd<'_>, p, offset| {
                end.0.map_or(end.1, |o| away_from(o, toward(p), offset))
            };
            let from = reach(start, a, line.start_offset);
            (from, reach(end, b, line.end_offset), line)
        })
    }

    /// The line with corners that leaves each object by its far or its near
    /// side, down the page or across it, with its piece in the middle at a
    /// place, or halfway and as far aside as it is pulled; none when it
    /// would cross an object that it joins.
    fn corners_by(
        &self,
        start: ConnectionEnd<'_>,
        end: ConnectionEnd<'_>,
        down: bool,
        far: [bool; 2],
        at: Option<f64>,
    ) -> Option<(Point, Point, Self)> {
        let sides = [
            reach_of(start, down, far[0]).0,
            reach_of(end, down, far[1]).0,
        ];
        let halfway = |a: Point, b: Point| (along(a, down) + along(b, down)) / 2.0;
        let place = at.unwrap_or_else(|| halfway(sides[0], sides[1]) + self.bend.to_pt());
        let reach = |end: ConnectionEnd<'_>, side: Point, far: bool, offset| {
            let Some(object) = end.0 else {
                return Some(end.1);
            };
            let out = place - along(side, down);
            (if far { out >= -SAME } else { out <= SAME })
                .then(|| away_from(object, put_along(center(object), down, place), offset))
        };
        let from = reach(start, sides[0], far[0], self.start_offset)?;
        let to = reach(end, sides[1], far[1], self.end_offset)?;
        let bend = match at {
            Some(at) => Length::from_pt(at - halfway(from, to)),
            None => self.bend,
        };
        let line = Self {
            kind: ConnectionKind::Corner { down },
            bend,
            ..self.joining(start, end)
        };
        // The first piece leaves its object, and the last one comes to its.
        let points = line.turns(from, to);
        let clear = !crosses(start.0, &points[1..]) && !crosses(end.0, &points[..3]);
        clear.then_some((from, to, line))
    }

    /// The points of a line with corners.
    fn turns(&self, from: Point, to: Point) -> Vec<Point> {
        let down = matches!(self.kind, ConnectionKind::Corner { down: true });
        if let Some((first, last)) = self.outs {
            let first = put_along(from, down, along(from, down) + first.to_pt());
            let last = put_along(to, !down, along(to, !down) + last.to_pt());
            let corner = put_along(first, !down, along(last, !down));
            return vec![from, first, corner, last, to];
        }
        let at = along(self.middle(from, to), down);
        vec![from, put_along(from, down, at), put_along(to, down, at), to]
    }

    /// The middle of the line between two points.
    pub fn middle(&self, from: Point, to: Point) -> Point {
        let bend = self.bend.to_pt();
        let halfway = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
        match self.kind {
            ConnectionKind::Straight => halfway,
            ConnectionKind::Curved => bent_middle(from, to, self.pulled()),
            ConnectionKind::Corner { .. } if self.outs.is_some() => {
                let turns = self.turns(from, to);
                let (corner, next) = (turns[2], turns[if bend < 0.0 { 1 } else { 3 }]);
                let (dx, dy) = (next.0 - corner.0, next.1 - corner.1);
                let length = dx.hypot(dy);
                let part = if length > 0.0 {
                    (bend.abs() / length).min(1.0)
                } else {
                    0.0
                };
                (corner.0 + dx * part, corner.1 + dy * part)
            }
            ConnectionKind::Corner { down } => {
                let slide = self.slide.to_pt();
                let (dx, dy) = if down { (slide, bend) } else { (bend, slide) };
                (halfway.0 + dx, halfway.1 + dy)
            }
        }
    }

    /// The way of the line from one point to another.
    pub fn route(&self, from: Point, to: Point) -> Vec<PathSegment> {
        let mut path = vec![PathSegment::Move(from.0, from.1)];
        let straight = PathSegment::Line(to.0, to.1);
        match self.kind {
            ConnectionKind::Straight => path.push(straight),
            ConnectionKind::Curved => {
                path.push(match bent_controls(from, to, self.pulled()) {
                    Some((c1, c2)) => PathSegment::Curve(c1.0, c1.1, c2.0, c2.1, to.0, to.1),
                    None => straight,
                });
            }
            ConnectionKind::Corner { .. } => {
                // A piece with no length would have no way for an arrow to
                // point.
                let mut at = from;
                for next in self.turns(from, to) {
                    if next != at {
                        path.push(PathSegment::Line(next.0, next.1));
                        at = next;
                    }
                }
                if path.len() == 1 {
                    path.push(straight);
                }
            }
        }
        path
    }

    /// The box of the line between two points.
    fn bounds(&self, from: Point, to: Point) -> (f64, f64, f64, f64) {
        if self.kind == ConnectionKind::Curved {
            return bounds(from, to, self.pulled());
        }
        let box_of = (from.0, from.1, from.0, from.1);
        self.route(from, to)
            .into_iter()
            .fold(box_of, |(x0, y0, x1, y1), segment| match segment {
                PathSegment::Move(x, y) | PathSegment::Line(x, y) => {
                    (x0.min(x), y0.min(y), x1.max(x), y1.max(y))
                }
                _ => (x0, y0, x1, y1),
            })
    }
}

/// The control point of the curve of a quadratic Bézier curve from
/// `from` to `to` whose middle is pulled `bend` points to the left and
/// `slide` points on the way.
fn control(from: Point, to: Point, (bend, slide): Point) -> Point {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx.hypot(dy);
    let (mx, my) = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
    if length == 0.0 {
        return (mx, my);
    }
    // To the left of the way, on a page whose heights go down; twice as
    // far as the middle of the curve.
    let (ux, uy) = (dx / length, dy / length);
    (
        mx + 2.0 * (bend * uy + slide * ux),
        my + 2.0 * (slide * uy - bend * ux),
    )
}

/// The middle of a line from `from` to `to` bent by `bend` points.
fn bent_middle(from: Point, to: Point, bend: Point) -> Point {
    let q = control(from, to, bend);
    (
        (from.0 + 2.0 * q.0 + to.0) / 4.0,
        (from.1 + 2.0 * q.1 + to.1) / 4.0,
    )
}

/// How far the middle of a line from `from` to `to` is from `point`
/// aside, to the left, and on the way, as the bend and the slide that put
/// it there.
fn bend_through(from: Point, to: Point, point: Point) -> Point {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx.hypot(dy);
    if length == 0.0 {
        return (0.0, 0.0);
    }
    let (ux, uy) = (dx / length, dy / length);
    let (x, y) = (
        point.0 - (from.0 + to.0) / 2.0,
        point.1 - (from.1 + to.1) / 2.0,
    );
    (x * uy - y * ux, x * ux + y * uy)
}

/// The two control points of the cubic Bézier curve of a bent line, or
/// none for a straight one.
fn bent_controls(from: Point, to: Point, bend: Point) -> Option<(Point, Point)> {
    if bend == (0.0, 0.0) {
        return None;
    }
    let q = control(from, to, bend);
    let third = |a: Point| (a.0 + 2.0 / 3.0 * (q.0 - a.0), a.1 + 2.0 / 3.0 * (q.1 - a.1));
    Some((third(from), third(to)))
}

/// The box of a line from `from` to `to` bent by `bend` points.
fn bounds(from: Point, to: Point, bend: Point) -> (f64, f64, f64, f64) {
    let q = control(from, to, bend);
    let mut points = vec![from, to];
    // Where the curve turns back, across and down.
    let turn = |a: f64, q: f64, b: f64| {
        let d = a - 2.0 * q + b;
        (d != 0.0)
            .then_some((a - q) / d)
            .filter(|t| *t > 0.0 && *t < 1.0)
    };
    let at = |t: f64| {
        let u = 1.0 - t;
        (
            u * u * from.0 + 2.0 * u * t * q.0 + t * t * to.0,
            u * u * from.1 + 2.0 * u * t * q.1 + t * t * to.1,
        )
    };
    points.extend(turn(from.0, q.0, to.0).map(at));
    points.extend(turn(from.1, q.1, to.1).map(at));
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for (x, y) in points {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    (x0, y0, x1, y1)
}

/// The outline of a connection line in a frame of `w` by `h` points.
pub(crate) fn outline(connection: &Connection, w: f64, h: f64) -> Vec<PathSegment> {
    let (from, to) = connection.ends_in(w, h);
    connection.route(from, to)
}

/// The middle of an object's frame, on its page.
fn center(object: &Object) -> Point {
    let f = &object.frame;
    (
        f.x.to_pt() + f.width.to_pt() / 2.0,
        f.y.to_pt() + f.height.to_pt() / 2.0,
    )
}

impl Object {
    /// A line, or a connection line, that is turned or flipped, as one
    /// between the points where its ends show, with no rotation: a file
    /// keeps the ends of a line alone. None for one that goes as its
    /// frame says, and for any other object. The pieces of a corner go
    /// along the page again.
    pub fn upright_line(&self) -> Option<Self> {
        let line = match &self.kind {
            ObjectKind::Shape(Shape::Connection(line)) => Some(line),
            // Its own ends have its flips in them.
            ObjectKind::Shape(Shape::Line { .. }) if self.rotation != 0 => None,
            _ => return None,
        };
        let (across, down) = match line {
            Some(_) => (self.flip_horizontal, self.flip_vertical),
            None => (false, false),
        };
        if self.rotation == 0 && !across && !down {
            return None;
        }
        let (cx, cy) = center(self);
        let (sin, cos) = (f64::from(self.rotation) / 100.0).to_radians().sin_cos();
        let shown = |(x, y): Point| {
            let dx = if across { cx - x } else { x - cx };
            let dy = if down { cy - y } else { y - cy };
            (cx + dx * cos + dy * sin, cy - dx * sin + dy * cos)
        };
        let Some(line) = line else {
            let f = &self.frame;
            let (x, y) = (f.x.to_pt(), f.y.to_pt());
            let (a, b) = self.line_ends_in(f.width.to_pt(), f.height.to_pt())?;
            let (a, b) = (shown((x + a.0, y + a.1)), shown((x + b.0, y + b.1)));
            let (across, down) = (b.0 - a.0, b.1 - a.1);
            let mut out = self.clone();
            out.rotation = 0;
            out.frame = Frame::from_pt(a.0.min(b.0), a.1.min(b.1), across.abs(), down.abs());
            out.set_line_direction(across, down);
            return Some(out);
        };
        let (from, to) = line.ends_on(&self.frame);
        let (from, to) = (shown(from), shown(to));
        // Whether a piece goes down the page once turned, and whether it
        // goes back, up it or to the left.
        let turned = |along_down: bool| {
            let (x, y) = if along_down {
                let y = if down { -1.0 } else { 1.0 };
                (y * sin, y * cos)
            } else {
                let x = if across { -1.0 } else { 1.0 };
                (x * cos, -x * sin)
            };
            let down = y.abs() > x.abs();
            (down, if down { y } else { x } < 0.0)
        };
        let signed = |length: Length, back: bool| if back { Length::ZERO - length } else { length };
        let mut line = *line;
        if let ConnectionKind::Corner { down: first } = line.kind {
            let ((down, back), (_, last_back)) = (turned(first), turned(!first));
            line.kind = ConnectionKind::Corner { down };
            match &mut line.outs {
                Some((first, last)) => {
                    (*first, *last) = (signed(*first, back), signed(*last, last_back));
                }
                None => line.bend = signed(line.bend, back),
            }
        } else {
            line.bend = signed(line.bend, across != down);
        }
        let (frame, line) = line.between(from, to);
        Some(Self {
            frame,
            kind: ObjectKind::Shape(Shape::Connection(line)),
            rotation: 0,
            flip_horizontal: false,
            flip_vertical: false,
            ..self.clone()
        })
    }
}

/// The segments of an outline, with its curves as short lines.
pub fn flattened(path: &[PathSegment]) -> Vec<(Point, Point)> {
    const STEPS: usize = 12;
    let mut out = Vec::new();
    let (mut at, mut first) = ((0.0, 0.0), (0.0, 0.0));
    for segment in path {
        match *segment {
            PathSegment::Move(x, y) => {
                at = (x, y);
                first = at;
            }
            PathSegment::Line(x, y) => {
                out.push((at, (x, y)));
                at = (x, y);
            }
            PathSegment::Curve(ax, ay, bx, by, x, y) => {
                let from = at;
                for i in 1..=STEPS {
                    let t = i as f64 / STEPS as f64;
                    let u = 1.0 - t;
                    let p = (
                        u * u * u * from.0
                            + 3.0 * u * u * t * ax
                            + 3.0 * u * t * t * bx
                            + t * t * t * x,
                        u * u * u * from.1
                            + 3.0 * u * u * t * ay
                            + 3.0 * u * t * t * by
                            + t * t * t * y,
                    );
                    out.push((at, p));
                    at = p;
                }
            }
            PathSegment::Close => {
                out.push((at, first));
                at = first;
            }
        }
    }
    out
}

/// How far down the page a point is, or across it.
fn along(point: Point, down: bool) -> f64 {
    if down { point.1 } else { point.0 }
}

/// A point put so far down the page, or across it.
fn put_along(point: Point, down: bool, at: f64) -> Point {
    if down { (point.0, at) } else { (at, point.1) }
}

/// The middle of what a line is joined to at an end, or where it is loose.
fn middle_of(end: ConnectionEnd<'_>) -> Point {
    end.0.map_or(end.1, center)
}

/// Whether a point is inside the object at an end.
fn holds(end: ConnectionEnd<'_>, point: Point) -> bool {
    end.0
        .is_some_and(|o| goes_through(point, point, page_box(o)))
}

/// Whether pieces across and down the page cross an object.
fn crosses(object: Option<&Object>, pieces: &[Point]) -> bool {
    object.is_some_and(|o| {
        let bounds = page_box(o);
        pieces.windows(2).any(|w| goes_through(w[0], w[1], bounds))
    })
}

/// Whether a line with corners goes through a point, or as near to it.
fn goes_by((from, to, line): &(Point, Point, Connection), point: Point, near: f64) -> bool {
    line.turns(*from, *to).windows(2).any(|w| {
        let (x, y) = (
            point.0.clamp(w[0].0.min(w[1].0), w[0].0.max(w[1].0)),
            point.1.clamp(w[0].1.min(w[1].1), w[0].1.max(w[1].1)),
        );
        (x - point.0).hypot(y - point.1) <= near
    })
}

/// How far a line with corners goes from its start to its end.
fn way_length((from, to, line): &(Point, Point, Connection)) -> f64 {
    let piece = |w: &[Point]| (w[1].0 - w[0].0).abs() + (w[1].1 - w[0].1).abs();
    line.turns(*from, *to).windows(2).map(piece).sum()
}

/// The box that holds an object as it is turned, on its page.
fn page_box(object: &Object) -> (f64, f64, f64, f64) {
    let f = &object.frame;
    let frame = (f.x.to_pt(), f.y.to_pt(), f.width.to_pt(), f.height.to_pt());
    let (x, y, w, h) = crate::bounding_box(frame, object.rotation);
    (x, y, x + w, y + h)
}

/// Where a line leaves an end by its far or its near side, down the page or
/// across it, and how far the box of the object goes that way.
fn reach_of(end: ConnectionEnd<'_>, down: bool, far: bool) -> (Point, f64) {
    let Some(object) = end.0 else {
        return (end.1, along(end.1, down));
    };
    let (x0, y0, x1, y1) = page_box(object);
    let (near, last) = if down { (y0, y1) } else { (x0, x1) };
    let side = if far { last } else { near };
    let middle = center(object);
    let out = along(middle, down) + if far { 1.0 } else { -1.0 };
    (edge_toward(object, put_along(middle, down, out)), side)
}

/// Where a line leaves an end by its far or its near side, as far from the
/// object as its offset says.
fn leaves(end: ConnectionEnd<'_>, down: bool, far: bool, offset: Length) -> Point {
    let side = reach_of(end, down, far).0;
    if end.0.is_none() {
        return side;
    }
    let out = offset.to_pt().max(0.0);
    put_along(side, down, along(side, down) + if far { out } else { -out })
}

/// Whether a piece across or down the page goes through the inside of a
/// box.
fn goes_through(a: Point, b: Point, (x0, y0, x1, y1): (f64, f64, f64, f64)) -> bool {
    a.0.min(b.0) < x1 - SAME
        && a.0.max(b.0) > x0 + SAME
        && a.1.min(b.1) < y1 - SAME
        && a.1.max(b.1) > y0 + SAME
}

/// How far along a ray from `origin` the way `dir`, of length one, meets
/// a segment, if it does.
fn meets(origin: Point, dir: Point, (p, q): (Point, Point)) -> Option<f64> {
    let (ex, ey) = (q.0 - p.0, q.1 - p.1);
    let cross = dir.0 * ey - dir.1 * ex;
    if cross.abs() < 1e-12 {
        return None;
    }
    let (wx, wy) = (p.0 - origin.0, p.1 - origin.1);
    let t = (wx * ey - wy * ex) / cross;
    let s = (wx * dir.1 - wy * dir.0) / cross;
    (t >= 0.0 && (-1e-9..=1.0 + 1e-9).contains(&s)).then_some(t)
}

/// Where the way from the middle of an object toward a point leaves its
/// outline, as it is rotated and flipped: the farthest it meets, so that
/// the line does not cross it.
fn edge_toward(object: &Object, toward: Point) -> Point {
    let (cx, cy) = center(object);
    let (px, py) = (toward.0 - cx, toward.1 - cy);
    let length = px.hypot(py);
    if length < 1e-9 {
        return (cx, cy);
    }
    let dir = (px / length, py / length);
    let t = page_outline(object)
        .into_iter()
        .filter_map(|segment| meets((cx, cy), dir, segment))
        .fold(0.0, f64::max);
    (cx + dir.0 * t, cy + dir.1 * t)
}

/// The outline of an object on its page, as it is rotated and flipped, in
/// short lines.
fn page_outline(object: &Object) -> Vec<(Point, Point)> {
    let (w, h) = (object.frame.width.to_pt(), object.frame.height.to_pt());
    let outline = match &object.kind {
        ObjectKind::Shape(shape) => flattened(&shape.outline(w, h)),
        _ => Vec::new(),
    };
    let outline = if outline.is_empty() {
        flattened(&Shape::Rectangle.outline(w, h))
    } else {
        outline
    };
    let (cx, cy) = center(object);
    let (sin, cos) = (f64::from(object.rotation) / 100.0).to_radians().sin_cos();
    let shown = |(x, y): Point| {
        let (x, y) = (x - w / 2.0, y - h / 2.0);
        let x = if object.flip_horizontal { -x } else { x };
        let y = if object.flip_vertical { -y } else { y };
        (cx + x * cos + y * sin, cy - x * sin + y * cos)
    };
    outline
        .into_iter()
        .map(|(p, q)| (shown(p), shown(q)))
        .collect()
}

/// A point of the quadratic curve from `a` to `b` with its control point at
/// `corner`.
fn quadratic(a: Point, corner: Point, b: Point, t: f64) -> Point {
    let u = 1.0 - t;
    let mix = |a: f64, q: f64, b: f64| u * u * a + 2.0 * u * t * q + t * t * b;
    (mix(a.0, corner.0, b.0), mix(a.1, corner.1, b.1))
}

/// Where a curve that starts in the middle of an object leaves its outline,
/// as a part of it from 0 to 1, and then goes `offset` farther, up to half
/// of what shows.
fn leaves_at(object: &Object, at: impl Fn(f64) -> Point, offset: Length) -> f64 {
    let outline = page_outline(object);
    let part = |i: usize| i as f64 / PIECES as f64;
    let out = (0..PIECES).find_map(|i| {
        let (p, q) = (at(part(i)), at(part(i + 1)));
        let length = (q.0 - p.0).hypot(q.1 - p.1);
        let dir = ((q.0 - p.0) / length, (q.1 - p.1) / length);
        outline
            .iter()
            .filter_map(|segment| meets(p, dir, *segment))
            .filter(|t| *t <= length)
            .reduce(f64::max)
            .map(|t| part(i) + t / length / PIECES as f64)
    });
    let out = out.unwrap_or(0.0);
    let (mut left, mut t) = (offset.to_pt(), out);
    let half = (1.0 + out) / 2.0;
    while left > 0.0 && t < half {
        let next = (t + part(1)).min(half);
        let (p, q) = (at(t), at(next));
        let length = (q.0 - p.0).hypot(q.1 - p.1);
        if length >= left {
            return t + (next - t) * left / length;
        }
        left -= length;
        t = next;
    }
    t
}

/// The point `offset` out of the outline of an object on the way toward
/// another, and no farther than that one.
fn away_from(object: &Object, toward: Point, offset: Length) -> Point {
    let edge = edge_toward(object, toward);
    let (cx, cy) = center(object);
    let (dx, dy) = (toward.0 - cx, toward.1 - cy);
    let length = dx.hypot(dy);
    let room = length - (edge.0 - cx).hypot(edge.1 - cy);
    if room <= 0.0 {
        return edge;
    }
    let out = offset.to_pt().clamp(0.0, room) / length;
    (edge.0 + dx * out, edge.1 + dy * out)
}

/// Whether an object can be at an end of a connection line of the page: one
/// with the same anchor, not in the text, and not a connection line itself.
fn joinable(line: &Object, object: &Object) -> bool {
    object.id != line.id
        && object.anchor == line.anchor
        && object.anchor != Anchor::InText
        && !matches!(object.kind, ObjectKind::Shape(Shape::Connection(_)))
}

/// What a connection line finds of an object that it joins.
enum Joined {
    /// The object, which it follows.
    Object(Box<Object>),
    /// It is in a group that the line is not in: the end stays in its
    /// middle, loose, as in Pages 16.0.
    Grouped(Point),
    /// Nothing, so the end stays loose where it is.
    Gone,
}

/// A connection line moved to the objects it joins, or none when it stays
/// as it is.
fn followed(line: &Object, find: impl Fn(NodeId) -> Joined) -> Option<Object> {
    let turned = line.upright_line();
    let upright = turned.is_none();
    let line = turned.as_ref().unwrap_or(line);
    let ObjectKind::Shape(Shape::Connection(connection)) = &line.kind else {
        return None;
    };
    if connection.start.is_none() && connection.end.is_none() {
        return None;
    }
    let (old_from, old_to) = connection.ends_on(&line.frame);
    let end = |id: Option<NodeId>, old| match id.map_or(Joined::Gone, &find) {
        Joined::Object(object) => (Some(*object), old),
        Joined::Grouped(middle) => (None, middle),
        Joined::Gone => (None, old),
    };
    let (start, end) = (end(connection.start, old_from), end(connection.end, old_to));
    let (from, to, moved) =
        connection.reaching((start.0.as_ref(), start.1), (end.0.as_ref(), end.1));
    let near = |p: Point, q: Point| (p.0 - q.0).abs() < SAME && (p.1 - q.1).abs() < SAME;
    let same =
        (moved.kind, moved.start, moved.end) == (connection.kind, connection.start, connection.end);
    if same && upright && near(from, old_from) && near(to, old_to) {
        return None;
    }
    let mut followed = line.clone();
    let (frame, moved) = moved.between(from, to);
    followed.frame = frame;
    followed.kind = ObjectKind::Shape(Shape::Connection(moved));
    Some(followed)
}

/// A group with the connection lines in it moved to the objects beside them
/// that they join, or none when each stays as it is (B-305).
fn followed_in(group: &Object) -> Option<Object> {
    let mut members = group.members().to_vec();
    let mut changed = false;
    for i in 0..members.len() {
        let moved = followed_in(&members[i]).or_else(|| {
            followed(&members[i], |id| {
                // Not another line, which a file may name.
                let line = |m: &Object| matches!(m.kind, ObjectKind::Shape(Shape::Connection(_)));
                let beside = members.iter().find(|m| m.id == id && !line(m));
                beside.map_or(Joined::Gone, |m| Joined::Object(Box::new(m.clone())))
            })
        });
        if let Some(moved) = moved {
            members[i] = moved;
            changed = true;
        }
    }
    changed.then(|| group.framed(members))
}

/// Makes the connection lines among copies join the copies of the objects
/// that they joined, in the order of what they copy.
pub(crate) fn join_copies(copies: &mut [Object], sources: &[&Object]) {
    let ids: Vec<NodeId> = copies.iter().map(|o| o.id).collect();
    let copied = |id: Option<NodeId>| {
        let at = sources.iter().position(|o| Some(o.id) == id)?;
        Some(ids[at])
    };
    for (copy, source) in copies.iter_mut().zip(sources) {
        if let ObjectKind::Shape(Shape::Connection(of)) = &source.kind
            && let ObjectKind::Shape(Shape::Connection(line)) = &mut copy.kind
        {
            (line.start, line.end) = (copied(of.start), copied(of.end));
        }
    }
}

/// A connection line of a kind from one object to another, with the frame
/// that holds it, anchored as they are, or none when they cannot be joined:
/// when they are the same, anchored apart or in the text, or connection
/// lines.
pub fn connect(from: &Object, to: &Object, kind: ConnectionKind) -> Option<(Frame, Connection)> {
    let line = |o: &Object| matches!(o.kind, ObjectKind::Shape(Shape::Connection(_)));
    if from.id == to.id
        || from.anchor != to.anchor
        || from.anchor == Anchor::InText
        || line(from)
        || line(to)
    {
        return None;
    }
    let (a, b) = (center(from), center(to));
    // As long as it shows, for how far a curve bends.
    let shown = (edge_toward(from, b), edge_toward(to, a));
    let line = Connection::default().of_kind(kind, shown.0, shown.1);
    let (start, end, line) = line.reaching((Some(from), a), (Some(to), b));
    Some(line.between(start, end))
}

impl Edit {
    /// Moves the connection lines to the objects they join, those of groups
    /// too, after the edits of a transaction.
    pub fn follow_connections(&mut self) -> Result<(), ModelError> {
        let connected = |o: &&Object| {
            matches!(
                o.kind,
                ObjectKind::Shape(Shape::Connection(_)) | ObjectKind::Group(_)
            )
        };
        let objects = self.document().objects();
        let held: Vec<Object> = objects.iter().filter(connected).cloned().collect();
        // Following their shapes, they are in no tracked change (W148).
        self.untracked(|edit| {
            for object in held {
                let objects = edit.document().objects();
                let find = |id| match objects.of_page(id) {
                    Some(other) if joinable(&object, other) => {
                        Joined::Object(Box::new(other.clone()))
                    }
                    Some(_) => Joined::Gone,
                    None => objects
                        .shown(id)
                        .map_or(Joined::Gone, |o| Joined::Grouped(center(&o))),
                };
                if let Some(moved) = followed_in(&object).or_else(|| followed(&object, find)) {
                    edit.replace_object(moved)?;
                }
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Document, Editor};

    fn object(id: NodeId, shape: Shape, x: f64, y: f64) -> Object {
        let mut o = Object::new(id, shape.into(), Frame::from_pt(x, y, 100.0, 100.0));
        o.anchor = Anchor::Page(0);
        o
    }

    fn among(objects: &[&Object], id: NodeId) -> Joined {
        let object = objects.iter().find(|o| o.id == id);
        object.map_or(Joined::Gone, |o| Joined::Object(Box::new((*o).clone())))
    }

    fn ends(editor: &Editor, id: NodeId) -> (Point, Point) {
        let line = editor.document().objects().get(id).unwrap();
        let ObjectKind::Shape(Shape::Connection(c)) = &line.kind else {
            panic!("{line:?}");
        };
        let ((ax, ay), (bx, by)) = c.ends_on(&line.frame);
        ((ax.round(), ay.round()), (bx.round(), by.round()))
    }

    #[test]
    fn obj_31_connection_lines_follow_the_objects_they_join() {
        let mut editor = Editor::new(Document::new_word_processing());
        let (a, b, line) = editor
            .edit("Shapes", |edit| {
                let (a, b, line) = (edit.new_id(), edit.new_id(), edit.new_id());
                let left = object(a, Shape::Rectangle, 0.0, 0.0);
                let right = object(b, Shape::Ellipse, 300.0, 0.0);
                let mut joining = object(line, Shape::Rectangle, 0.0, 0.0);
                let (frame, connection) = connect(&left, &right, ConnectionKind::Straight).unwrap();
                joining.frame = frame;
                joining.kind = ObjectKind::Shape(Shape::Connection(connection));
                edit.add_object(left)?;
                edit.add_object(right)?;
                edit.add_object(joining)?;
                Ok((a, b, line))
            })
            .unwrap();
        // From the right edge of the square to the left of the circle.
        assert_eq!(ends(&editor, line), ((100.0, 50.0), (300.0, 50.0)));
        editor
            .edit("Move", |edit| {
                edit.move_objects(&[b], Length::ZERO, Length::from_points(200))
            })
            .unwrap();
        // Down to the circle, from the right edge of the square, on the
        // way from its middle to that of the circle.
        let ((ax, ay), (bx, by)) = ends(&editor, line);
        assert_eq!((ax, ay), (100.0, 83.0));
        let (cx, cy) = (350.0, 250.0);
        assert!(((bx - cx).hypot(by - cy) - 50.0).abs() < 1.5, "{bx} {by}");
        // An edit that leaves the objects where they are leaves the line.
        let still = editor.document().objects().get(line).cloned();
        editor
            .edit("Lock", |edit| edit.lock_objects(&[a], true))
            .unwrap();
        assert_eq!(editor.document().objects().get(line).cloned(), still);
        // A line whose object is gone stays where it was and lets go.
        let before = ends(&editor, line);
        editor
            .edit("Delete", |edit| edit.delete_objects(&[b]))
            .unwrap();
        assert_eq!(ends(&editor, line), before);
        let ObjectKind::Shape(Shape::Connection(c)) =
            &editor.document().objects().get(line).unwrap().kind
        else {
            panic!();
        };
        assert_eq!((c.start, c.end), (Some(a), None));
        editor.undo().unwrap();
        editor.undo().unwrap();
        editor.undo().unwrap();
        assert_eq!(ends(&editor, line), ((100.0, 50.0), (300.0, 50.0)));
    }

    #[test]
    fn obj_31_a_bent_line_passes_through_its_pulled_middle() {
        let (from, to) = ((0.0, 0.0), (100.0, 0.0));
        let (frame, line) = Connection::default()
            .pulled_to((None, from), (None, to), (50.0, -20.0))
            .2
            .between(from, to);
        assert_eq!(line.kind, ConnectionKind::Curved);
        // Pulled up, to the left of the way right.
        assert_eq!(frame, Frame::from_pt(0.0, -20.0, 100.0, 20.0));
        let (a, b) = line.ends_on(&frame);
        assert_eq!((a, b), ((0.0, 0.0), (100.0, 0.0)));
        let middle = bent_middle(a, b, (20.0, 5.0));
        assert_eq!(middle, (55.0, -20.0));
        let (bend, slide) = bend_through(a, b, middle);
        assert!((bend - 20.0).abs() < 1e-9 && (slide - 5.0).abs() < 1e-9);
        let path = outline(&line, 100.0, 20.0);
        assert!(matches!(path[1], PathSegment::Curve(..)), "{path:?}");
    }

    /// AC-1 and AC-4 of docs/specs/B-124-shapes-and-lines.md.
    #[test]
    fn obj_31_a_corner_leaves_the_objects_across_or_down_the_page() {
        let id = |n| NodeId::new(n).unwrap();
        let left = object(id(1), Shape::Rectangle, 0.0, 0.0);
        let mut right = object(id(2), Shape::Ellipse, 300.0, 200.0);
        let corner = ConnectionKind::Corner { down: false };
        let (frame, line) = connect(&left, &right, corner).unwrap();
        let (from, to) = line.ends_on(&frame);
        assert_eq!((from, to), ((100.0, 50.0), (300.0, 250.0)));
        let points = |line: &Connection, from, to| -> Vec<Point> {
            line.route(from, to)
                .into_iter()
                .map(|s| match s {
                    PathSegment::Move(x, y) | PathSegment::Line(x, y) => (x, y),
                    _ => panic!("a corner has no curves"),
                })
                .collect()
        };
        assert_eq!(
            points(&line, from, to),
            [(100.0, 50.0), (200.0, 50.0), (200.0, 250.0), (300.0, 250.0)]
        );
        // Its middle goes to the point, and the box with it.
        let (start, end) = ((Some(&left), from), (Some(&right), to));
        let (_, _, pulled) = line.pulled_to(start, end, (250.0, 90.0));
        assert_eq!(pulled.middle(from, to), (250.0, 90.0));
        let (pulled_frame, _) = pulled.between(from, to);
        assert_eq!(pulled_frame, Frame::from_pt(100.0, 50.0, 200.0, 200.0));
        // Farther down than across, it leaves downward, unless it was
        // pulled and crosses nothing.
        right.frame.y = Length::from_points(500);
        let follow = |line: Connection, frame| {
            let mut held = object(id(3), Shape::Connection(line), 0.0, 0.0);
            held.frame = frame;
            let find = |i| among(&[&left, &right], i);
            let moved = followed(&held, find).unwrap();
            let ObjectKind::Shape(Shape::Connection(line)) = moved.kind else {
                panic!();
            };
            (line.kind, line.ends_on(&moved.frame))
        };
        let down = ConnectionKind::Corner { down: true };
        assert_eq!(follow(line, frame), (down, ((50.0, 100.0), (350.0, 500.0))));
        assert_eq!(
            follow(pulled, pulled_frame),
            (corner, ((100.0, 50.0), (300.0, 550.0)))
        );
        // Side by side, it is one piece.
        assert_eq!(
            points(
                &Connection {
                    kind: corner,
                    ..Connection::default()
                },
                (0.0, 5.0),
                (10.0, 5.0)
            )
            .len(),
            3
        );
    }

    /// AC-1 and AC-4 of docs/specs/B-124-shapes-and-lines.md: the way of a
    /// line with corners around the objects it joins.
    #[test]
    fn obj_31_a_corner_goes_around_the_objects_it_joins() {
        let id = |n| NodeId::new(n).unwrap();
        let at = |n, x: f64, y: f64, w: f64, h: f64| {
            let mut o = object(id(n), Shape::Rectangle, 0.0, 0.0);
            o.frame = Frame::from_pt(x, y, w, h);
            o
        };
        let corner = ConnectionKind::Corner { down: false };
        // The middles are farther across, and only down is there room.
        let (a, b) = (
            at(1, 0.0, 0.0, 300.0, 50.0),
            at(2, 200.0, 100.0, 300.0, 50.0),
        );
        let (frame, line) = connect(&a, &b, corner).unwrap();
        assert_eq!(line.kind, ConnectionKind::Corner { down: true });
        assert_eq!(line.ends_on(&frame), ((150.0, 50.0), (350.0, 100.0)));

        // Side by side, pulled below both, it leaves by their bottoms and
        // goes through the point.
        let (a, b) = (
            at(1, 0.0, 0.0, 100.0, 100.0),
            at(2, 200.0, 0.0, 100.0, 60.0),
        );
        let (frame, line) = connect(&a, &b, corner).unwrap();
        let (from, to) = line.ends_on(&frame);
        let pull =
            |line: Connection, point| line.pulled_to((Some(&a), from), (Some(&b), to), point);
        let (from_a, to_b, under) = pull(line, (150.0, 180.0));
        assert_eq!(
            under.turns(from_a, to_b),
            [(50.0, 100.0), (50.0, 180.0), (250.0, 180.0), (250.0, 60.0)]
        );
        // It stays so when they move, while it crosses neither.
        let held = |line: Connection, from, to| {
            let mut held = at(3, 0.0, 0.0, 1.0, 1.0);
            let (frame, line) = line.between(from, to);
            (held.frame, held.kind) = (frame, Shape::Connection(line).into());
            held
        };
        let follow = |line: &Object, objects: [&Object; 2]| {
            let moved = followed(line, |i| among(&objects, i));
            let moved = moved.unwrap_or_else(|| line.clone());
            let ObjectKind::Shape(Shape::Connection(c)) = moved.kind else {
                panic!();
            };
            let (from, to) = c.ends_on(&moved.frame);
            let turns = c.turns(from, to).into_iter();
            turns
                .map(|(x, y)| (x.round(), y.round()))
                .collect::<Vec<_>>()
        };
        let below = held(under, from_a, to_b);
        assert_eq!(
            follow(&below, [&a, &b]),
            [(50.0, 100.0), (50.0, 180.0), (250.0, 180.0), (250.0, 60.0)]
        );
        // One of them under the piece: it goes through the room between.
        let deep = at(2, 200.0, 0.0, 100.0, 400.0);
        assert_eq!(
            follow(&below, [&a, &deep]),
            [(100.0, 50.0), (150.0, 50.0), (150.0, 200.0), (200.0, 200.0)]
        );
        // Pulled between them, it comes to one of them from below.
        let (from_a, to_b, looped) = pull(line, (150.0, 80.0));
        assert_eq!(
            looped.turns(from_a, to_b),
            [
                (100.0, 50.0),
                (150.0, 50.0),
                (150.0, 80.0),
                (250.0, 80.0),
                (250.0, 60.0)
            ]
        );
        // A curve pulled below both goes through the point, and so does the
        // line with corners made of it, and the curve made of that one.
        let b = at(2, 200.0, 0.0, 100.0, 100.0);
        let (from, to) = ((100.0, 50.0), (200.0, 50.0));
        let (start, end) = ((Some(&a), from), (Some(&b), to));
        let (from, to, curve) = line.turned_into(ConnectionKind::Curved, start, end);
        let point = (150.0, 180.0);
        let close = |p: Point| (p.0 - point.0).hypot(p.1 - point.1) < 1.0;
        let (f, t, curve) = curve.pulled_to((Some(&a), from), (Some(&b), to), point);
        assert!(close(curve.middle(f, t)), "{:?}", curve.middle(f, t));
        let (f, t, turned) = curve.turned_into(corner, (Some(&a), f), (Some(&b), t));
        assert_eq!(turned.kind, ConnectionKind::Corner { down: true });
        assert!((turned.middle(f, t).1 - 180.0).abs() < 1.0);
        let curved = ConnectionKind::Curved;
        let (f, t, back) = turned.turned_into(curved, (Some(&a), f), (Some(&b), t));
        assert!(close(back.middle(f, t)), "{:?}", back.middle(f, t));

        // With no room between, it goes around both, and one on the other
        // leaves no way.
        let over = at(2, 60.0, 40.0, 100.0, 100.0);
        let (frame, line) = connect(&a, &over, corner).unwrap();
        let (from, to) = line.ends_on(&frame);
        let turns = line.turns(from, to);
        assert!(!goes_through(turns[1], turns[2], page_box(&a)), "{turns:?}");
        assert!(
            !goes_through(turns[0], turns[1], page_box(&over)),
            "{turns:?}"
        );
        let inside = at(2, 40.0, 40.0, 20.0, 20.0);
        assert!(connect(&a, &inside, corner).is_some());
    }

    /// AC-4 of docs/specs/B-124-shapes-and-lines.md: a line with corners
    /// goes through the point it is pulled to, as read in Pages 16.0.
    #[test]
    fn obj_31_a_corner_goes_through_the_point_it_is_pulled_to() {
        let id = |n| NodeId::new(n).unwrap();
        let a = object(id(1), Shape::Rectangle, 0.0, 0.0);
        let b = object(id(2), Shape::Rectangle, 200.0, 0.0);
        let corner = ConnectionKind::Corner { down: false };
        let joining = |from: &Object, to: &Object| {
            let (frame, line) = connect(from, to, corner).unwrap();
            let (start, end) = line.ends_on(&frame);
            (start, end, line)
        };
        let pull = |from: &Object, to: &Object, point| {
            let (start, end, line) = joining(from, to);
            let (start, end, line) = line.pulled_to((Some(from), start), (Some(to), end), point);
            assert_eq!(line.middle(start, end), point, "the handle stays there");
            line.turns(start, end)
        };
        // At the right of both: out of the right one, and back below them.
        let right = [
            (300.0, 50.0),
            (340.0, 50.0),
            (340.0, 120.0),
            (50.0, 120.0),
            (50.0, 100.0),
        ];
        assert_eq!(pull(&b, &a, (340.0, 60.0)), right);
        let back: Vec<Point> = right.into_iter().rev().collect();
        assert_eq!(pull(&a, &b, (340.0, 60.0)), back);
        // As far down as the point, when it is below them too.
        assert_eq!(
            pull(&b, &a, (340.0, 200.0))[2..4],
            [(340.0, 200.0), (50.0, 200.0)]
        );
        // At the left of both: back above them.
        assert_eq!(
            pull(&a, &b, (-40.0, 50.0)),
            [
                (0.0, 50.0),
                (-40.0, 50.0),
                (-40.0, -20.0),
                (250.0, -20.0),
                (250.0, 0.0)
            ]
        );
        // In one of them: through it, and back to the edge the point is
        // nearer to.
        assert_eq!(
            pull(&a, &b, (230.0, 20.0)),
            [
                (100.0, 50.0),
                (230.0, 50.0),
                (230.0, -20.0),
                (250.0, -20.0),
                (250.0, 0.0)
            ]
        );
        assert_eq!(
            pull(&a, &b, (230.0, 70.0))[3..],
            [(250.0, 120.0), (250.0, 100.0)]
        );
        // One above the other, the ways are the same turned.
        let under = object(id(2), Shape::Rectangle, 0.0, 200.0);
        assert_eq!(
            pull(&a, &under, (140.0, 150.0)),
            [(100.0, 50.0), (140.0, 50.0), (140.0, 250.0), (100.0, 250.0)]
        );

        // The point stays on the page when they move.
        let (start, end, line) = joining(&b, &a);
        let (start, end, line) = line.pulled_to((Some(&b), start), (Some(&a), end), (340.0, 60.0));
        for (x, y) in [(-30.0, 30.0), (0.0, -90.0), (500.0, 0.0), (300.0, 300.0)] {
            let moved = object(id(1), Shape::Rectangle, x, y);
            let (from, to, line) = line.reaching((Some(&b), start), (Some(&moved), end));
            assert_eq!(line.middle(from, to), (340.0, 60.0), "with one at {x}, {y}");
        }
        // Another kind of line forgets the corners.
        let curve = line.turned_into(ConnectionKind::Curved, (Some(&b), start), (Some(&a), end));
        assert_eq!(curve.2.outs, None);
        let (from, to, curve) = curve;
        let middle = curve.middle(from, to);
        assert!(
            (middle.0 - 340.0).hypot(middle.1 - 60.0) < 1.0,
            "{middle:?}"
        );

        // Turned or flipped with a group, its corners go with it.
        let (frame, line) = line.between(start, end);
        let mut held = object(id(3), Shape::Connection(line), 0.0, 0.0);
        held.frame = frame;
        let shown = |o: &Object| {
            let o = o.upright_line().unwrap_or_else(|| o.clone());
            let ObjectKind::Shape(Shape::Connection(line)) = o.kind else {
                panic!();
            };
            let (from, to) = line.ends_on(&o.frame);
            line.turns(from, to)
        };
        let (cx, cy) = center(&held);
        let before = shown(&held);
        let near = |points: Vec<Point>, by: &dyn Fn(Point) -> Point| {
            points
                .iter()
                .zip(before.iter().copied().map(by))
                .all(|(p, q)| (p.0 - q.0).hypot(p.1 - q.1) < 0.1)
        };
        held.flip_horizontal = true;
        assert!(near(shown(&held), &|(x, y)| (2.0 * cx - x, y)));
        held.flip_horizontal = false;
        held.rotation = 9_000;
        assert!(near(shown(&held), &|(x, y)| (cx + y - cy, cy - (x - cx))));
    }

    /// AC-5 of docs/specs/B-124-shapes-and-lines.md.
    #[test]
    fn obj_31_the_offsets_keep_the_ends_from_the_objects() {
        let id = |n| NodeId::new(n).unwrap();
        let left = object(id(1), Shape::Rectangle, 0.0, 0.0);
        let right = object(id(2), Shape::Rectangle, 300.0, 0.0);
        let with = |kind, start, end| {
            let (frame, mut line) = connect(&left, &right, kind).unwrap();
            line.start_offset = Length::from_points(start);
            line.end_offset = Length::from_points(end);
            let mut held = object(id(3), Shape::Connection(line), 0.0, 0.0);
            held.frame = frame;
            let find = |i| among(&[&left, &right], i);
            let moved = followed(&held, find).unwrap();
            assert!(followed(&moved, find).is_none());
            let ObjectKind::Shape(Shape::Connection(line)) = &moved.kind else {
                panic!();
            };
            line.ends_on(&moved.frame)
        };
        for kind in [
            ConnectionKind::Straight,
            ConnectionKind::Corner { down: false },
        ] {
            assert_eq!(with(kind, 10, 25), ((110.0, 50.0), (275.0, 50.0)));
            // No farther than the middle of the line.
            assert_eq!(with(kind, 500, 0), ((200.0, 50.0), (300.0, 50.0)));
        }
        // Along the way a curve goes.
        let ((x, y), _) = with(ConnectionKind::Curved, 10, 0);
        assert!((x - 110.0).abs() < 0.1 && y == 50.0, "{x} {y}");
    }

    /// AC-1 and AC-4 of docs/specs/B-124-shapes-and-lines.md: a curve as
    /// read in Pages 16.0, which has these two shapes.
    #[test]
    fn obj_31_a_curve_leaves_across_the_page_and_comes_down_it() {
        let id = |n| NodeId::new(n).unwrap();
        let at = |n, x: f64, y: f64| {
            let mut o = object(id(n), Shape::Rectangle, 0.0, 0.0);
            o.frame = Frame::from_pt(x, y, 90.0, 70.0);
            o
        };
        let (a, b) = (at(1, 120.0, 150.0), at(2, 340.0, 400.0));
        let apart = |p: Point, q: Point| (p.0 - q.0).hypot(p.1 - q.1);
        let (frame, line) = connect(&a, &b, ConnectionKind::Curved).unwrap();
        let (from, to) = line.ends_on(&frame);
        assert!(apart(from, (210.0, 188.0)) < 8.0, "{from:?}");
        assert!(apart(to, (384.0, 400.0)) < 2.0, "{to:?}");
        let middle = line.middle(from, to);
        assert!(apart(middle, (334.0, 250.0)) < 5.0, "{middle:?}");
        // With one of them moved, it bends as much.
        let (lower, last) = (at(2, 440.0, 400.0), at(2, 440.0, 480.0));
        let (from, to, line) = line.reaching((Some(&a), from), (Some(&lower), to));
        let middle = line.middle(from, to);
        assert!(apart(middle, (370.0, 240.0)) < 6.0, "{middle:?}");
        let (from, to, line) = line.reaching((Some(&a), from), (Some(&last), to));
        let middle = line.middle(from, to);
        assert!(apart(middle, (379.0, 285.0)) < 8.0, "{middle:?}");
        // On the other diagonal it goes over them too, whichever is first.
        let (low, high) = (at(1, 120.0, 400.0), at(2, 340.0, 150.0));
        for (one, other) in [(&low, &high), (&high, &low)] {
            let (frame, line) = connect(one, other, ConnectionKind::Curved).unwrap();
            let (from, to) = line.ends_on(&frame);
            let middle = line.middle(from, to);
            assert!(apart(middle, (217.0, 237.0)) < 15.0, "{middle:?}");
        }
        // Pulled anywhere, its middle is there.
        let point = (250.0, 330.0);
        let (from, to, line) = line.pulled_to((Some(&a), from), (Some(&last), to), point);
        assert!(apart(line.middle(from, to), point) < 0.01);
        assert!(!goes_through(from, from, page_box(&a)));
        assert!(!goes_through(to, to, page_box(&last)));
        let again = line.reaching((Some(&a), from), (Some(&last), to));
        assert!(apart(again.0, from) < SAME && apart(again.1, to) < SAME);
        // Between two that are level it is straight.
        let level = at(2, 340.0, 150.0);
        let (_, line) = connect(&a, &level, ConnectionKind::Curved).unwrap();
        assert_eq!((line.bend, line.slide), (Length::ZERO, Length::ZERO));
        // One in the other leaves nothing to hide.
        let inside = at(2, 130.0, 160.0);
        assert!(connect(&a, &inside, ConnectionKind::Curved).is_some());
    }

    /// AC-57 of docs/specs/B-124-shapes-and-lines.md.
    #[test]
    fn obj_30_obj_31_a_line_in_a_group_follows_the_objects_beside_it() {
        let new = || {
            let mut editor = Editor::new(Document::new_word_processing());
            let ids = editor
                .edit("Insert", |edit| {
                    let mut ids = Vec::new();
                    for x in [100.0, 300.0] {
                        let mut o = object(edit.new_id(), Shape::Rectangle, x, 100.0);
                        o.anchor = Anchor::Page(0);
                        ids.push(o.id);
                        edit.add_object(o)?;
                    }
                    let objects = edit.document().objects();
                    let [a, b] = [0, 1].map(|i| objects.get(ids[i]).unwrap().clone());
                    let (frame, line) = connect(&a, &b, ConnectionKind::Straight).unwrap();
                    let mut o = object(edit.new_id(), Shape::Connection(line), 0.0, 0.0);
                    (o.frame, o.anchor) = (frame, Anchor::Page(0));
                    ids.push(o.id);
                    edit.add_object(o)?;
                    Ok(ids)
                })
                .unwrap();
            (editor, ids)
        };
        // The ends of a line as they show, and what it joins.
        let shown = |editor: &Editor, id: NodeId| {
            let line = editor.document().objects().shown(id).unwrap();
            let ObjectKind::Shape(Shape::Connection(c)) = &line.kind else {
                panic!();
            };
            let ((ax, ay), (bx, by)) = c.ends_on(&line.frame);
            ([ax, ay, bx, by].map(f64::round), [c.start, c.end])
        };
        let down = |editor: &mut Editor, id: NodeId| {
            let by = Length::from_points(100);
            editor
                .edit("Move", |edit| edit.move_objects(&[id], Length::ZERO, by))
                .unwrap();
        };
        let (mut editor, ids) = new();
        let (a, b, line) = (ids[0], ids[1], ids[2]);
        let joined = [Some(a), Some(b)];
        assert_eq!(shown(&editor, line), ([200.0, 150.0, 300.0, 150.0], joined));
        let group = editor
            .edit("Group", |edit| edit.group_objects(&ids))
            .unwrap()
            .unwrap();
        down(&mut editor, b);
        let follows = ([200.0, 175.0, 300.0, 225.0], joined);
        assert_eq!(shown(&editor, line), follows);
        editor.undo().unwrap();
        assert_eq!(shown(&editor, line).0, [200.0, 150.0, 300.0, 150.0]);
        editor.redo().unwrap();
        // In a copy it joins the copies.
        let copy = editor
            .edit("Duplicate", |edit| {
                let source = edit.document().objects().get(group).unwrap().clone();
                edit.add_copies(&[source])
            })
            .unwrap()[0];
        let copies: Vec<NodeId> = {
            let objects = editor.document().objects();
            let members = objects.get(copy).unwrap().members();
            members.iter().map(|m| m.id).collect()
        };
        down(&mut editor, copies[0]);
        assert_eq!(
            shown(&editor, copies[2]),
            (
                [200.0, 250.0, 300.0, 250.0],
                [Some(copies[0]), Some(copies[1])]
            )
        );
        assert_eq!(shown(&editor, line), follows);
        // In a group that is turned too.
        editor
            .edit("Rotate", |edit| edit.rotate_objects(&[group], 9_000))
            .unwrap();
        let before = shown(&editor, line).0;
        down(&mut editor, a);
        let after = shown(&editor, line);
        assert_eq!(after.1, joined);
        assert_ne!(after.0, before);
        editor.undo().unwrap();
        editor.undo().unwrap();
        // Ungrouped, it still follows them.
        editor
            .edit("Ungroup", |edit| edit.ungroup_objects(&[group]))
            .unwrap();
        down(&mut editor, a);
        assert_eq!(shown(&editor, line).1, joined);
        assert_eq!(shown(&editor, line).0, [200.0, 250.0, 300.0, 250.0]);

        // A line of a file that names another line joins nothing.
        let mut group = editor.document().objects().get(copy).unwrap().clone();
        let mut members = group.members().to_vec();
        let mut other = members[2].clone();
        other.id = NodeId::new(9_000).unwrap();
        if let ObjectKind::Shape(Shape::Connection(line)) = &mut other.kind {
            line.start = Some(members[2].id);
        }
        members.push(other);
        group.kind = ObjectKind::Group(members.into());
        let moved = followed_in(&group).unwrap();
        let ObjectKind::Shape(Shape::Connection(line)) = &moved.members()[3].kind else {
            panic!();
        };
        assert_eq!((line.start, line.end), (None, Some(copies[1])));

        // With the two objects grouped without it, it lets them go: its ends
        // stay in their middles, whatever happens to the group.
        let (mut editor, ids) = new();
        let group = editor
            .edit("Group", |edit| edit.group_objects(&ids[..2]))
            .unwrap()
            .unwrap();
        let loose = ([150.0, 150.0, 350.0, 150.0], [None, None]);
        assert_eq!(shown(&editor, ids[2]), loose);
        down(&mut editor, group);
        editor
            .edit("Ungroup", |edit| edit.ungroup_objects(&[group]))
            .unwrap();
        down(&mut editor, ids[0]);
        assert_eq!(shown(&editor, ids[2]), loose);
    }
}
