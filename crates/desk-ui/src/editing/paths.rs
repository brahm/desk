// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The points of a shape, measured in its frame, and what the editing of
//! points does to them (OBJ-10, W114). A point is sharp, with no handles;
//! smooth, with handles that follow the points beside it; or a Bézier
//! point, with handles of its own. The document keeps the handles alone,
//! and a point whose handles are those of a smooth one is smooth.

use desk_model::{
    Frame, KAPPA, Object, ObjectKind, POLYGON_SCALE, PathPart, PathPoint, PathSegment, Shape,
    drawn_box,
};

type Xy = (f64, f64);

/// The part of a point, and its place in the part.
pub(super) type Place = (usize, usize);

/// How far the handles of a smooth point may be from where they would be
/// now, and how much longer those of a Bézier point are made to tell it
/// from a smooth one, in the unit that a document keeps points in.
const SAME: f64 = 2.0;
const APART: f64 = 4.0;

/// How near two ends are when they join as one point, in points.
const TOGETHER: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Sharp,
    Smooth,
    Bezier,
}

impl Kind {
    /// The kind of a curve that is drawn, by Curves Default to Bézier of
    /// the preferences (B-238).
    pub(super) fn curve() -> Self {
        if crate::preferences::get().curves_default_to_bezier {
            Self::Bezier
        } else {
            Self::Smooth
        }
    }
}

/// A point, with the handles of its curves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Point {
    pub at: Xy,
    pub before: Option<Xy>,
    pub after: Option<Xy>,
    smooth: bool,
}

impl Point {
    pub(super) fn sharp(at: Xy) -> Self {
        Self {
            at,
            before: None,
            after: None,
            smooth: false,
        }
    }

    /// A Bézier point whose handle out of it is `after`, and the one into
    /// it is on the opposite side.
    pub(super) fn bezier(at: Xy, after: Xy) -> Self {
        Self {
            before: Some(minus(at, minus(after, at))),
            after: Some(after),
            ..Self::sharp(at)
        }
    }

    pub(super) fn kind(&self) -> Kind {
        if self.smooth {
            Kind::Smooth
        } else if self.before.is_some() || self.after.is_some() {
            Kind::Bezier
        } else {
            Kind::Sharp
        }
    }

    /// The point with its handles, each moved by `place`.
    pub(super) fn moved(&self, place: impl Fn(Xy) -> Xy) -> Self {
        Self {
            at: place(self.at),
            before: self.before.map(&place),
            after: self.after.map(&place),
            smooth: self.smooth,
        }
    }

    /// The point as the end of a path drawn the other way.
    fn reversed(self) -> Self {
        Self {
            before: self.after,
            after: self.before,
            ..self
        }
    }
}

/// The points of a part of a shape.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Part {
    pub points: Vec<Point>,
    pub closed: bool,
}

/// A line of a part, straight or curved, from a point to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Line {
    from: Xy,
    /// The two handles, unless it is straight.
    curve: Option<(Xy, Xy)>,
    to: Xy,
}

fn between(a: Xy, b: Xy, t: f64) -> Xy {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

fn length((x, y): Xy) -> f64 {
    x.hypot(y)
}

fn minus(a: Xy, b: Xy) -> Xy {
    (a.0 - b.0, a.1 - b.1)
}

fn plus(a: Xy, b: Xy) -> Xy {
    (a.0 + b.0, a.1 + b.1)
}

impl Line {
    fn segment(&self) -> PathSegment {
        match self.curve {
            None => PathSegment::Line(self.to.0, self.to.1),
            Some((a, b)) => PathSegment::Curve(a.0, a.1, b.0, b.1, self.to.0, self.to.1),
        }
    }

    /// The four points of its curve; a straight line has its handles at a
    /// third of it.
    fn controls(&self) -> [Xy; 4] {
        let (a, b) = self.curve.unwrap_or((
            between(self.from, self.to, 1.0 / 3.0),
            between(self.from, self.to, 2.0 / 3.0),
        ));
        [self.from, a, b, self.to]
    }

    /// Where it is at a part `t` of the way.
    pub(super) fn point(&self, t: f64) -> Xy {
        let [p0, p1, p2, p3] = self.controls();
        let (ab, bc, cd) = (between(p0, p1, t), between(p1, p2, t), between(p2, p3, t));
        between(between(ab, bc, t), between(bc, cd, t), t)
    }

    /// The part of the way where it is nearest to a point, and how near.
    pub(super) fn nearest(&self, p: Xy) -> (f64, f64) {
        const STEPS: u32 = 32;
        let mut best = (0.0, f64::MAX);
        let mut a = self.from;
        for step in 0..STEPS {
            let b = self.point(f64::from(step + 1) / f64::from(STEPS));
            let (v, w) = (minus(b, a), minus(p, a));
            let square = v.0 * v.0 + v.1 * v.1;
            let along = if square > 0.0 {
                ((w.0 * v.0 + w.1 * v.1) / square).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let distance = length(minus(p, between(a, b, along)));
            if distance < best.1 {
                best = ((f64::from(step) + along) / f64::from(STEPS), distance);
            }
            a = b;
        }
        best
    }
}

impl Part {
    /// How many lines it has.
    pub(super) fn lines(&self) -> usize {
        match self.closed {
            true => self.points.len(),
            false => self.points.len().saturating_sub(1),
        }
    }

    /// Its outline, which drawing closes.
    pub(super) fn outline(&self) -> Vec<PathSegment> {
        let first = self
            .points
            .first()
            .map(|p| PathSegment::Move(p.at.0, p.at.1));
        let lines = (0..self.lines()).filter_map(|i| self.line(i));
        first
            .into_iter()
            .chain(lines.map(|line| line.segment()))
            .collect()
    }

    /// The line after a point.
    pub(super) fn line(&self, i: usize) -> Option<Line> {
        if i >= self.lines() {
            return None;
        }
        let (a, b) = (self.points[i], self.points[(i + 1) % self.points.len()]);
        let curve = (a.after.is_some() || b.before.is_some())
            .then(|| (a.after.unwrap_or(a.at), b.before.unwrap_or(b.at)));
        Some(Line {
            from: a.at,
            curve,
            to: b.at,
        })
    }

    /// Whether a point is an end of an open part.
    fn is_end(&self, i: usize) -> bool {
        !self.closed && (i == 0 || i + 1 == self.points.len())
    }

    /// The handles of a smooth point: along the line between the points
    /// beside it, a sixth of its length each.
    fn smooth_handles(&self, i: usize) -> (Option<Xy>, Option<Xy>) {
        let n = self.points.len();
        let p = self.points[i].at;
        let last = if self.closed { Some(n - 1) } else { None };
        let before = if i > 0 { Some(i - 1) } else { last };
        let first = if self.closed { Some(0) } else { None };
        let after = if i + 1 < n { Some(i + 1) } else { first };
        let at = |other: Option<usize>| other.map_or(p, |o| self.points[o].at);
        let (from, to) = (at(before), at(after));
        let along = ((to.0 - from.0) / 6.0, (to.1 - from.1) / 6.0);
        (
            before.map(|_| minus(p, along)),
            after.map(|_| plus(p, along)),
        )
    }

    /// Puts the handles of the smooth points where the others say.
    pub(super) fn settle(&mut self) {
        for i in 0..self.points.len() {
            if self.points[i].smooth {
                let (before, after) = self.smooth_handles(i);
                (self.points[i].before, self.points[i].after) = (before, after);
            }
        }
    }

    /// Finds the smooth points, in a frame of `w` by `h` points.
    fn find_smooth(&mut self, w: f64, h: f64) {
        let unit = SAME / f64::from(POLYGON_SCALE);
        let same = |a: Option<Xy>, b: Option<Xy>| match (a, b) {
            (Some(a), Some(b)) => {
                (a.0 - b.0).abs() <= w * unit + 1e-6 && (a.1 - b.1).abs() <= h * unit + 1e-6
            }
            (a, b) => a.is_none() && b.is_none(),
        };
        for i in 0..self.points.len() {
            let p = self.points[i];
            let (before, after) = self.smooth_handles(i);
            self.points[i].smooth = (p.before.is_some() || p.after.is_some())
                && same(p.before, before)
                && same(p.after, after);
        }
    }

    /// Turns the part around, to be drawn from its last point.
    pub(super) fn reverse(&mut self) {
        self.points.reverse();
        for p in &mut self.points {
            *p = p.reversed();
        }
    }

    /// Makes two points that were ends smooth, as Join leaves them.
    fn smooth_ends(&mut self, a: usize, b: usize) {
        self.points[a].smooth = true;
        self.points[b].smooth = true;
        self.settle();
    }

    /// Joins the last point with the first.
    fn join_ends(&mut self) {
        let n = self.points.len();
        if n > 3 && length(minus(self.points[0].at, self.points[n - 1].at)) < TOGETHER {
            let last = self.points[n - 1];
            self.points.pop();
            self.points[0].before = last.before;
            self.points[0].smooth = false;
        }
        self.closed = true;
        self.settle();
    }
}

/// The parts of a shape drawn through points, in its frame of `w` by `h`
/// points; none for a shape of another kind.
pub(super) fn parts_of(shape: &Shape, w: f64, h: f64) -> Option<Vec<Part>> {
    let scale = f64::from(POLYGON_SCALE);
    let at = |(x, y): (i32, i32)| (f64::from(x) / scale * w, f64::from(y) / scale * h);
    let part = |points: &[PathPoint], closed: bool| {
        let points = points.iter().map(|p| Point {
            at: at(p.at),
            before: p.before.map(at),
            after: p.after.map(at),
            smooth: false,
        });
        let mut part = Part {
            points: points.collect(),
            closed,
        };
        part.find_smooth(w, h);
        part
    };
    match shape {
        Shape::Path { points, closed } => Some(vec![part(points, *closed)]),
        Shape::Compound(parts) => Some(parts.iter().map(|p| part(&p.points, p.closed)).collect()),
        _ => None,
    }
}

/// The points of an oval that fills a frame of `w` by `h` points: four on
/// its diagonals, from the top left one, as Make Editable gives them in
/// Pages.
pub(super) fn oval(w: f64, h: f64) -> Part {
    let place = |(x, y): Xy| (w / 2.0 * (1.0 + x), h / 2.0 * (1.0 + y));
    let points = [225.0_f64, 315.0, 45.0, 135.0].map(|angle| {
        let (sin, cos) = angle.to_radians().sin_cos();
        let after = (cos - KAPPA * sin, sin + KAPPA * cos);
        Point::bezier((cos, sin), after).moved(place)
    });
    Part {
        points: points.to_vec(),
        closed: true,
    }
}

/// The points of an outline, as Make Editable turns a shape into them.
pub(crate) fn parts_of_outline(outline: &[PathSegment]) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    for segment in outline {
        if let PathSegment::Move(x, y) = *segment {
            parts.push(Part {
                points: vec![Point::sharp((x, y))],
                closed: false,
            });
            continue;
        }
        let Some(part) = parts.last_mut() else {
            continue;
        };
        match *segment {
            PathSegment::Line(x, y) => part.points.push(Point::sharp((x, y))),
            PathSegment::Curve(ax, ay, bx, by, x, y) => {
                if let Some(last) = part.points.last_mut() {
                    last.after = Some((ax, ay));
                }
                part.points.push(Point {
                    before: Some((bx, by)),
                    ..Point::sharp((x, y))
                });
            }
            PathSegment::Close => {
                part.closed = true;
                // An outline that comes back to its start ends on its
                // first point.
                let n = part.points.len();
                if n > 1 && length(minus(part.points[0].at, part.points[n - 1].at)) < 1e-6 {
                    let last = part.points.pop();
                    part.points[0].before = last.and_then(|p| p.before);
                }
            }
            PathSegment::Move(..) => {}
        }
    }
    parts.retain(|part| part.points.len() > 1);
    parts
}

/// The box of what the parts draw: left, top, right, bottom.
fn around(parts: &[Part]) -> (f64, f64, f64, f64) {
    let outline: Vec<_> = parts.iter().flat_map(Part::outline).collect();
    drawn_box(&outline).unwrap_or_default()
}

/// The frame that holds the points, as left, top, width and height in
/// the old frame, and the shape with the points in parts of it.
pub(super) fn framed(parts: &[Part]) -> ((f64, f64, f64, f64), Shape) {
    let (x0, y0, x1, y1) = around(parts);
    let (w, h) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
    let frame = (x0, y0, w, h);
    (frame, shape_in(parts, frame))
}

/// The shape of parts, whose points are kept in parts of a frame.
pub(crate) fn shape_in(parts: &[Part], (x0, y0, w, h): (f64, f64, f64, f64)) -> Shape {
    let scale = f64::from(POLYGON_SCALE);
    let within = |(x, y): Xy| {
        (
            ((x - x0) / w * scale).round() as i32,
            ((y - y0) / h * scale).round() as i32,
        )
    };
    let made = |part: &Part| PathPart {
        points: part
            .points
            .iter()
            .map(|p| PathPoint {
                at: within(p.at),
                before: p.before.map(within),
                after: p.after.map(within),
            })
            .collect(),
        closed: part.closed,
    };
    match parts {
        [part] => {
            let PathPart { points, closed } = made(part);
            Shape::Path { points, closed }
        }
        _ => Shape::Compound(parts.iter().map(made).collect()),
    }
}

/// The object with new points: its frame grows or shrinks to hold them,
/// staying where it was on the page, turned as it was.
pub(super) fn with_parts(object: &Object, parts: &[Part]) -> Object {
    let (frame, shape) = framed(parts);
    with_shape(object, frame, shape)
}

/// The object with a new shape, whose frame is given by its left, top,
/// width and height in the frame of the object: what does not change stays
/// where it was on the page, turned as it was.
pub(super) fn with_shape(
    object: &Object,
    (bx, by, bw, bh): (f64, f64, f64, f64),
    shape: Shape,
) -> Object {
    let mut changed = object.clone();
    let f = object.frame;
    let (w, h) = (f.width.to_pt(), f.height.to_pt());
    // The middle moves by the middle of the new frame, turned and flipped
    // as the object is.
    let (mut dx, mut dy) = (bx + bw / 2.0 - w / 2.0, by + bh / 2.0 - h / 2.0);
    if object.flip_horizontal {
        dx = -dx;
    }
    if object.flip_vertical {
        dy = -dy;
    }
    let a = (f64::from(object.rotation) / 100.0).to_radians();
    let (dx, dy) = (dx * a.cos() + dy * a.sin(), -dx * a.sin() + dy * a.cos());
    let (cx, cy) = (f.x.to_pt() + w / 2.0 + dx, f.y.to_pt() + h / 2.0 + dy);
    changed.frame = Frame::from_pt(cx - bw / 2.0, cy - bh / 2.0, bw, bh);
    changed.kind = ObjectKind::Shape(shape);
    changed
}

/// The handles of a smooth point, a little longer than its own.
fn bezier_handles(parts: &[Part], (part, i): Place) -> (Option<Xy>, Option<Xy>) {
    let (x0, y0, x1, y1) = around(parts);
    let more = APART / f64::from(POLYGON_SCALE) * (x1 - x0).max(y1 - y0).max(1.0);
    let at = parts[part].points[i].at;
    let (before, after) = parts[part].smooth_handles(i);
    let longer = |handle: Xy, none: f64| {
        let way = minus(handle, at);
        let long = length(way);
        if long < 1e-6 {
            return (at.0 + none * more, at.1);
        }
        let by = (long + more) / long;
        (at.0 + way.0 * by, at.1 + way.1 * by)
    };
    (
        before.map(|h| longer(h, -1.0)),
        after.map(|h| longer(h, 1.0)),
    )
}

/// Makes a point of a kind. Returns whether there is one.
pub(super) fn set_kind(parts: &mut [Part], (part, i): Place, kind: Kind) -> bool {
    let Some(p) = parts.get(part).and_then(|p| p.points.get(i)).copied() else {
        return false;
    };
    let (before, after) = match kind {
        Kind::Sharp => (None, None),
        Kind::Smooth => parts[part].smooth_handles(i),
        // A Bézier point keeps the handles it has.
        Kind::Bezier if p.kind() == Kind::Bezier => (p.before, p.after),
        Kind::Bezier => bezier_handles(parts, (part, i)),
    };
    parts[part].points[i] = Point {
        at: p.at,
        before,
        after,
        smooth: kind == Kind::Smooth,
    };
    true
}

/// Moves points with their handles.
pub(super) fn shift(parts: &mut [Part], at: &[Place], by: Xy) -> bool {
    for &(part, i) in at {
        if let Some(p) = parts.get_mut(part).and_then(|p| p.points.get_mut(i)) {
            *p = p.moved(|q| plus(q, by));
        }
    }
    parts.iter_mut().for_each(Part::settle);
    !at.is_empty()
}

/// Moves a handle of a point, the one before it or after it, and the
/// other to the opposite side unless it moves alone.
pub(super) fn move_handle(
    parts: &mut [Part],
    (part, i): Place,
    before: bool,
    by: Xy,
    alone: bool,
) -> bool {
    let Some(p) = parts.get_mut(part).and_then(|p| p.points.get_mut(i)) else {
        return false;
    };
    let moved = plus(if before { p.before } else { p.after }.unwrap_or(p.at), by);
    let across = (2.0 * p.at.0 - moved.0, 2.0 * p.at.1 - moved.1);
    let (this, other) = if before {
        (&mut p.before, &mut p.after)
    } else {
        (&mut p.after, &mut p.before)
    };
    *this = Some(moved);
    if !alone && other.is_some() {
        *other = Some(across);
    }
    p.smooth = false;
    true
}

/// Adds a point of a kind in the middle of the line after a point, moved
/// by `by`, and returns its place. The rest of the line keeps its form.
pub(super) fn insert(parts: &mut [Part], (part, i): Place, kind: Kind, by: Xy) -> Option<Place> {
    let line = parts.get(part)?.line(i)?;
    let mut new = Point::sharp(line.point(0.5));
    let points = &mut parts[part].points;
    if line.curve.is_some() {
        let [p0, p1, p2, p3] = line.controls();
        let middle = between(p1, p2, 0.5);
        let next = (i + 1) % points.len();
        let (a, b) = (between(p0, p1, 0.5), between(p2, p3, 0.5));
        points[i].after = points[i].after.map(|_| a);
        points[next].before = points[next].before.map(|_| b);
        new.before = Some(between(a, middle, 0.5));
        new.after = Some(between(middle, b, 0.5));
    }
    points.insert(i + 1, new.moved(|q| plus(q, by)));
    let place = (part, i + 1);
    set_kind(parts, place, kind);
    parts[part].settle();
    Some(place)
}

/// Bends the line after a point, which a drag took at a part `t` of its
/// length. A corner keeps its side of the line straight, so a line
/// between two of them does not bend.
pub(super) fn bend(parts: &mut [Part], (part, i): Place, t: f64, by: Xy) -> bool {
    let Some(line) = parts.get(part).and_then(|p| p.line(i)) else {
        return false;
    };
    let points = &mut parts[part].points;
    let next = (i + 1) % points.len();
    let curved = |p: &Point| p.kind() != Kind::Sharp;
    // How much of the bend the second handle takes: more the nearer the
    // drag is to its point.
    let share = match (curved(&points[i]), curved(&points[next])) {
        (false, false) => return false,
        (true, false) => 0.0,
        (false, true) => 1.0,
        (true, true) => t * t * (3.0 - 2.0 * t),
    };
    let t = t.clamp(0.1, 0.9);
    let u = 1.0 - t;
    let first = (1.0 - share) / (3.0 * u * u * t);
    let second = share / (3.0 * u * t * t);
    let [_, a, b, _] = line.controls();
    let bent = |handle: Xy, much: f64| (handle.0 + by.0 * much, handle.1 + by.1 * much);
    if share < 1.0 {
        turn_to(&mut points[i], bent(a, first), false);
    }
    if share > 0.0 {
        turn_to(&mut points[next], bent(b, second), true);
    }
    true
}

/// Moves a handle of a curve, and turns the other to stay in line with it
/// when it was, as long as it was.
fn turn_to(p: &mut Point, handle: Xy, before: bool) {
    let (this, other) = if before {
        (&mut p.before, &mut p.after)
    } else {
        (&mut p.after, &mut p.before)
    };
    if let (Some(old), Some(opposite)) = (*this, *other) {
        let (a, b) = (minus(old, p.at), minus(opposite, p.at));
        let long = length(a) * length(b);
        let in_line = a.0 * b.0 + a.1 * b.1 < -0.999 * long;
        let way = minus(handle, p.at);
        if long > 0.0 && in_line && length(way) > 1e-6 {
            let by = length(b) / length(way);
            *other = Some((p.at.0 - way.0 * by, p.at.1 - way.1 * by));
        }
    }
    *this = Some(handle);
    p.smooth = false;
}

/// Takes points away, with the parts that have fewer than two left. A
/// shape keeps two points at least. Returns whether it changed.
pub(super) fn delete(parts: &mut Vec<Part>, at: &[Place]) -> bool {
    let mut left = parts.clone();
    for (n, part) in left.iter_mut().enumerate() {
        if !at.iter().any(|(p, _)| *p == n) {
            continue;
        }
        let mut i = 0;
        part.points.retain(|_| {
            i += 1;
            !at.contains(&(n, i - 1))
        });
        part.closed &= part.points.len() > 2;
        part.settle();
    }
    left.retain(|part| part.points.len() > 1);
    if left.is_empty() || left == *parts {
        return false;
    }
    *parts = left;
    true
}

/// Closes the open parts that have a point among `at`, with a line from
/// the last point to the first. Returns whether one closed.
pub(super) fn close(parts: &mut [Part], at: &[Place]) -> bool {
    let mut any = false;
    for (n, part) in parts.iter_mut().enumerate() {
        if !part.closed && part.points.len() > 2 && at.iter().any(|(p, _)| *p == n) {
            part.join_ends();
            any = true;
        }
    }
    any
}

/// Joins two ends of open parts: with a line that leaves both smooth, or
/// as one point when they are together. Returns the points to select; none
/// for other points.
pub(super) fn join(parts: &mut Vec<Part>, at: &[Place]) -> Option<Vec<Place>> {
    let &[(p, i), (q, j)] = at else {
        return None;
    };
    if !parts.get(p)?.is_end(i) || !parts.get(q)?.is_end(j) || (p, i) == (q, j) {
        return None;
    }
    if p == q {
        let points = parts[p].points.len();
        if !close(parts, at) {
            return None;
        }
        if parts[p].points.len() == points {
            parts[p].smooth_ends(points - 1, 0);
        }
        return Some(vec![(p, 0)]);
    }
    let (mut first, mut second) = (parts[p].clone(), parts[q].clone());
    if i == 0 {
        first.reverse();
    }
    if j != 0 {
        second.reverse();
    }
    let end = first.points.len() - 1;
    let together = length(minus(first.points[end].at, second.points[0].at)) < TOGETHER;
    if together {
        first.points[end].after = second.points[0].after;
        first.points[end].smooth = false;
        second.points.remove(0);
    }
    first.points.append(&mut second.points);
    if !together {
        first.smooth_ends(end, end + 1);
    }
    first.settle();
    let (keep, gone) = (p.min(q), p.max(q));
    parts[keep] = first;
    parts.remove(gone);
    Some(vec![(keep, end)])
}

/// Cuts the path at points: a closed part opens there, and an open one
/// makes two. Returns the points to select, the first of each cut; none
/// when no point can be cut.
pub(super) fn split(parts: &mut Vec<Part>, at: &[Place]) -> Option<Vec<Place>> {
    let mut left = Vec::new();
    let mut cut = Vec::new();
    for (n, part) in parts.iter().enumerate() {
        let mut places: Vec<usize> = at
            .iter()
            .filter(|(p, i)| *p == n && *i < part.points.len() && !part.is_end(*i))
            .map(|(_, i)| *i)
            .collect();
        places.sort_unstable();
        let mut points = part.points.clone();
        if places.is_empty() {
            left.push(part.clone());
            continue;
        }
        if part.closed {
            // It starts at the first cut, and ends there too.
            let start = places.remove(0);
            points.rotate_left(start);
            points.push(points[0]);
            places.iter_mut().for_each(|i| *i -= start);
        }
        places.push(points.len() - 1);
        let mut from = 0;
        for to in places {
            let mut piece = points[from..=to].to_vec();
            // Each side keeps its own handle where it was.
            let last = piece.len() - 1;
            if part.closed || from > 0 {
                piece[0].before = None;
                piece[0].smooth = false;
            }
            if part.closed || to + 1 < points.len() {
                piece[last].after = None;
                piece[last].smooth = false;
                cut.push((left.len(), last));
            }
            left.push(Part {
                points: piece,
                closed: false,
            });
            from = to;
        }
    }
    if cut.is_empty() {
        return None;
    }
    *parts = left;
    Some(cut)
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::{Length, NodeId};

    fn corner(x: f64, y: f64) -> Point {
        Point::sharp((x, y))
    }

    fn part(points: &[Xy], closed: bool) -> Part {
        Part {
            points: points.iter().map(|p| Point::sharp(*p)).collect(),
            closed,
        }
    }

    fn square() -> Vec<Part> {
        vec![part(
            &[(0.0, 0.0), (60.0, 0.0), (60.0, 60.0), (0.0, 60.0)],
            true,
        )]
    }

    /// The parts as a document keeps them and gives them back.
    fn kept(parts: &[Part]) -> Vec<Part> {
        let ((_, _, w, h), shape) = framed(parts);
        parts_of(&shape, w, h).unwrap()
    }

    fn kinds(part: &Part) -> Vec<Kind> {
        part.points.iter().map(Point::kind).collect()
    }

    #[test]
    fn obj_10_make_editable_takes_the_points_of_the_outline() {
        let parts = parts_of_outline(&Shape::Rectangle.outline(100.0, 50.0));
        let corners = [(0.0, 0.0), (100.0, 0.0), (100.0, 50.0), (0.0, 50.0)];
        assert_eq!(parts, [part(&corners, true)]);
        // The points of an oval are curves on its diagonals, and it draws
        // the same.
        let round = oval(100.0, 50.0);
        assert_eq!(kinds(&round), [Kind::Bezier; 4]);
        let at: Vec<Xy> = round.points.iter().map(|p| p.at).collect();
        assert!(at[0].0 < 50.0 && at[0].1 < 25.0 && at[2].0 > 50.0 && at[2].1 > 25.0);
        let (x0, y0, x1, y1) = around(&[round]);
        for (got, want) in [(x0, 0.0), (y0, 0.0), (x1, 100.0), (y1, 50.0)] {
            assert!((got - want).abs() < 0.01, "{got} {want}");
        }
        // The last point of a round outline is its first.
        let parts = parts_of_outline(&Shape::Ellipse.outline(100.0, 50.0));
        assert!(parts[0].closed);
        assert_eq!(kinds(&parts[0]), [Kind::Bezier; 4]);
        assert!(
            parts[0]
                .points
                .iter()
                .all(|p| p.before.is_some() && p.after.is_some())
        );
    }

    #[test]
    fn obj_10_points_moved_out_of_the_frame_grow_it() {
        let object = Object::new(
            NodeId::new(1).unwrap(),
            ObjectKind::Shape(Shape::Rectangle),
            Frame::from_pt(100.0, 100.0, 100.0, 50.0),
        );
        let triangle = [part(&[(0.0, 0.0), (120.0, 0.0), (0.0, 50.0)], true)];
        let changed = with_parts(&object, &triangle);
        assert_eq!(changed.frame, Frame::from_pt(100.0, 100.0, 120.0, 50.0));
        let ObjectKind::Shape(Shape::Path { points, closed }) = &changed.kind else {
            panic!("a path");
        };
        assert!(closed);
        assert_eq!(points[1].at, (POLYGON_SCALE, 0));
        assert_eq!(changed.frame.width, Length::from_pt(120.0));
        // Turned or flipped, it grows the other way on the page: what
        // did not move stays where it was.
        let corner = |change: fn(&mut Object)| {
            let mut object = object.clone();
            change(&mut object);
            let f = with_parts(&object, &triangle).frame;
            assert_eq!(f.width, Length::from_pt(120.0));
            (f.x.to_pt().round(), f.y.to_pt().round())
        };
        assert_eq!(corner(|o| o.rotation = 18_000), (80.0, 100.0));
        assert_eq!(corner(|o| o.flip_horizontal = true), (80.0, 100.0));
        assert_eq!(corner(|o| o.flip_vertical = true), (100.0, 100.0));
        assert_eq!(corner(|o| o.rotation = 9000), (90.0, 90.0));
    }

    #[test]
    fn obj_10_smooth_and_sharpen_change_every_point() {
        let mut parts = vec![part(&[(0.0, 0.0), (60.0, 0.0), (60.0, 60.0)], false)];
        let sharp = parts.clone();
        for i in 0..3 {
            assert!(set_kind(&mut parts, (0, i), Kind::Smooth));
        }
        let smooth = &parts[0].points;
        // The ends of an open shape have one handle each.
        assert_eq!(smooth[0].before, None);
        assert_eq!(smooth[0].after, Some((10.0, 0.0)));
        assert_eq!(smooth[1].before, Some((50.0, -10.0)));
        assert_eq!(smooth[1].after, Some((70.0, 10.0)));
        for i in 0..3 {
            set_kind(&mut parts, (0, i), Kind::Sharp);
        }
        assert_eq!(parts, sharp);
    }

    #[test]
    fn w114_t161_s102_a_document_keeps_the_kind_of_each_point() {
        let mut parts = square();
        set_kind(&mut parts, (0, 1), Kind::Smooth);
        set_kind(&mut parts, (0, 2), Kind::Bezier);
        set_kind(&mut parts, (0, 3), Kind::Smooth);
        set_kind(&mut parts, (0, 3), Kind::Bezier);
        let want = [Kind::Sharp, Kind::Smooth, Kind::Bezier, Kind::Bezier];
        assert_eq!(kinds(&parts[0]), want);
        assert_eq!(kinds(&kept(&parts)[0]), want);
        // In a flat shape too, and on a straight line.
        let mut flat = vec![part(&[(0.0, 0.0), (300.0, 0.0), (600.0, 3.0)], false)];
        set_kind(&mut flat, (0, 1), Kind::Smooth);
        assert_eq!(kinds(&kept(&flat)[0])[1], Kind::Smooth);
        set_kind(&mut flat, (0, 1), Kind::Bezier);
        assert_eq!(kinds(&kept(&flat)[0])[1], Kind::Bezier);
    }

    #[test]
    fn w114_t161_s102_a_smooth_point_follows_the_points_beside_it() {
        let mut parts = square();
        set_kind(&mut parts, (0, 1), Kind::Smooth);
        set_kind(&mut parts, (0, 3), Kind::Bezier);
        let bezier = parts[0].points[3];
        shift(&mut parts, &[(0, 2)], (30.0, 30.0));
        let [first, smooth, moved, last] = parts[0].points[..] else {
            panic!("four points");
        };
        assert_eq!(moved.at, (90.0, 90.0));
        assert_eq!((first.at, last), ((0.0, 0.0), bezier));
        assert_eq!(smooth.after, Some((75.0, 15.0)));
        assert_eq!(smooth.before, Some((45.0, -15.0)));
    }

    #[test]
    fn w114_t161_s102_the_middle_of_a_line_makes_a_point_of_each_kind() {
        for kind in [Kind::Sharp, Kind::Smooth, Kind::Bezier] {
            let mut parts = square();
            // The line from the last point to the first.
            let at = insert(&mut parts, (0, 3), kind, (-20.0, 0.0));
            assert_eq!(at, Some((0, 4)));
            assert_eq!(parts[0].points[4].at, (-20.0, 30.0));
            assert_eq!(parts[0].points[4].kind(), kind);
            assert_eq!(kinds(&parts[0])[..4], [Kind::Sharp; 4]);
        }
        // An open part has no line after its last point.
        let mut open = vec![part(&[(0.0, 0.0), (9.0, 0.0)], false)];
        assert_eq!(insert(&mut open, (0, 1), Kind::Smooth, (0.0, 0.0)), None);
        // A curve keeps its form when a Bézier point is added to it.
        let mut oval = parts_of_outline(&Shape::Ellipse.outline(100.0, 100.0));
        let line = oval[0].line(0).unwrap();
        insert(&mut oval, (0, 0), Kind::Bezier, (0.0, 0.0));
        for (half, t, whole) in [(0, 0.5, 0.25), (1, 0.5, 0.75)] {
            let (a, b) = (oval[0].line(half).unwrap().point(t), line.point(whole));
            assert!(length(minus(a, b)) < 1e-9, "{a:?} {b:?}");
        }
    }

    #[test]
    fn w114_t161_s102_a_line_beside_a_curve_bends() {
        let mut parts = square();
        // Between two corners it stays straight.
        assert!(!bend(&mut parts, (0, 0), 0.5, (0.0, -10.0)));
        assert_eq!(parts, square());
        set_kind(&mut parts, (0, 1), Kind::Smooth);
        let (t, by) = (0.4, (3.0, -10.0));
        let old = parts[0].line(0).unwrap().point(t);
        assert!(bend(&mut parts, (0, 0), t, by));
        // The line follows the pointer, and the corner stays one.
        let new = parts[0].line(0).unwrap().point(t);
        assert!(length(minus(new, plus(old, by))) < 1e-9, "{old:?} {new:?}");
        assert_eq!(parts[0].points[0], corner(0.0, 0.0));
        // The two handles stay in line.
        let p = parts[0].points[1];
        let (a, b) = (
            minus(p.before.unwrap(), p.at),
            minus(p.after.unwrap(), p.at),
        );
        assert!((a.0 * b.1 - a.1 * b.0).abs() < 1e-6);
    }

    #[test]
    fn obj_10_a_handle_moves_the_other_or_goes_alone() {
        for alone in [false, true] {
            let mut parts = parts_of_outline(&Shape::Ellipse.outline(100.0, 100.0));
            let old = parts[0].points[0];
            move_handle(&mut parts, (0, 0), false, (5.0, 5.0), alone);
            let new = parts[0].points[0];
            assert_eq!(new.after, old.after.map(|h| plus(h, (5.0, 5.0))));
            assert_eq!(new.before == old.before, alone);
        }
    }

    #[test]
    fn w114_t161_s102_a_path_splits_joins_and_closes_at_its_points() {
        let mut parts = square();
        // A closed path opens at a point, which becomes two.
        assert_eq!(split(&mut parts, &[(0, 1)]), Some(vec![(0, 4)]));
        assert!(!parts[0].closed);
        assert_eq!(parts[0].points.len(), 5);
        assert_eq!(parts[0].points[0].at, parts[0].points[4].at);
        // An end cannot be cut, and a point inside makes two parts.
        assert_eq!(split(&mut parts, &[(0, 0)]), None);
        assert_eq!(split(&mut parts, &[(0, 2)]), Some(vec![(0, 2)]));
        assert_eq!(parts.len(), 2);
        assert_eq!(kept(&parts).len(), 2);
        // Two ends that are together join as one point.
        assert_eq!(join(&mut parts, &[(1, 0), (0, 2)]), Some(vec![(0, 2)]));
        assert_eq!((parts.len(), parts[0].points.len()), (1, 5));
        // Points that are not ends do not join.
        assert_eq!(join(&mut parts, &[(0, 1), (0, 4)]), None);
        assert_eq!(join(&mut parts, &[(0, 0), (0, 4)]), Some(vec![(0, 0)]));
        assert!(parts[0].closed);
        assert_eq!(parts[0].points.len(), 4);
        // Ends apart join with a line, and so does Close Path.
        let mut two = vec![
            part(&[(0.0, 0.0), (10.0, 0.0)], false),
            part(&[(0.0, 20.0), (10.0, 20.0)], false),
        ];
        assert_eq!(join(&mut two, &[(0, 0), (1, 0)]), Some(vec![(0, 1)]));
        let at: Vec<Xy> = two[0].points.iter().map(|p| p.at).collect();
        assert_eq!(at, [(10.0, 0.0), (0.0, 0.0), (0.0, 20.0), (10.0, 20.0)]);
        // Join leaves the two ends smooth, and Close Path does not.
        let sharp_smooth = [Kind::Sharp, Kind::Smooth, Kind::Smooth, Kind::Sharp];
        assert_eq!(kinds(&two[0]), sharp_smooth);
        assert!(close(&mut two, &[(0, 2)]));
        assert!(two[0].closed && !close(&mut two, &[(0, 2)]));
        assert_eq!(kinds(&two[0]), sharp_smooth);
        let mut open = vec![part(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], false)];
        assert_eq!(join(&mut open, &[(0, 2), (0, 0)]), Some(vec![(0, 0)]));
        assert_eq!(kinds(&open[0]), [Kind::Smooth, Kind::Sharp, Kind::Smooth]);
    }

    #[test]
    fn w114_t161_s102_a_cut_keeps_the_curves() {
        let oval = parts_of_outline(&Shape::Ellipse.outline(100.0, 100.0));
        let mut parts = oval.clone();
        assert_eq!(
            split(&mut parts, &[(0, 3), (0, 1)]),
            Some(vec![(0, 2), (1, 2)])
        );
        let lines = |part: &Part| (0..part.lines()).filter_map(|i| part.line(i)).collect();
        let cut: Vec<Line> = parts.iter().flat_map(lines).collect();
        let mut whole: Vec<Line> = lines(&oval[0]);
        whole.rotate_left(1);
        assert_eq!(cut, whole);
        // Joined again at both places, it is the oval.
        join(&mut parts, &[(0, 2), (1, 0)]).unwrap();
        join(&mut parts, &[(0, 0), (0, 4)]).unwrap();
        assert_eq!(lines(&parts[0]), whole);
    }

    #[test]
    fn obj_10_a_shape_keeps_two_points() {
        let mut parts = square();
        assert!(delete(&mut parts, &[(0, 0), (0, 2)]));
        assert_eq!((parts[0].points.len(), parts[0].closed), (2, false));
        assert!(!delete(&mut parts, &[(0, 0)]));
        // A part goes when another stays.
        let mut two = [square(), square()].concat();
        let all = [(0, 0), (0, 1), (0, 2), (0, 3)];
        assert!(delete(&mut two, &all));
        assert_eq!(two, square());
        // A part of two curves stays closed when a point of another goes.
        let mut lens = part(&[(0.0, 0.0), (60.0, 0.0)], true);
        lens.points[0].after = Some((0.0, 30.0));
        lens.points[1].after = Some((60.0, -30.0));
        let mut parts = vec![square().remove(0), lens.clone()];
        assert!(delete(&mut parts, &[(0, 1)]));
        assert_eq!(parts[1], lens);
    }
}
