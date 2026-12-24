// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The outline of a speech balloon: a body with round or square corners,
//! and a tail that comes out where the line from the middle of the body to
//! its point crosses the edge, wherever the point is around the body
//! (OBJ-11, B-114).

use crate::shape_path::{KAPPA, PathSegment};
use crate::{Length, POLYGON_SCALE, Shape};
use std::f64::consts::FRAC_PI_2;

type Xy = (f64, f64);

/// How far out of the body the point of a tail is, in points, for the tail
/// to show.
const LEAST_TAIL: f64 = 0.1;

/// How wide a tail gets by dragging, in parts of the width of the body.
const WIDEST_TAIL: f64 = 0.6;

/// A balloon in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Balloon {
    /// The radius of the corners.
    pub radius: f64,
    /// The left, the top, the width and the height of the body.
    pub body: (f64, f64, f64, f64),
    /// The point of the tail.
    pub tip: Xy,
    /// How wide the tail is where it leaves the body, along the edge.
    pub base: f64,
}

/// A place on the edge of the body.
#[derive(Clone, Copy, Debug)]
struct Edge {
    /// Which of the eight pieces of the edge it is on, clockwise from the
    /// top one: the sides are even, and the corners after them odd.
    piece: usize,
    /// The part of the way along the piece.
    t: f64,
}

fn between(a: Xy, b: Xy, t: f64) -> Xy {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

/// The two parts of a curve cut at a part `t` of it.
fn split([a, b, c, d]: [Xy; 4], t: f64) -> ([Xy; 4], [Xy; 4]) {
    let (ab, bc, cd) = (between(a, b, t), between(b, c, t), between(c, d, t));
    let (abc, bcd) = (between(ab, bc, t), between(bc, cd, t));
    let middle = between(abc, bcd, t);
    ([a, ab, abc, middle], [middle, bcd, cd, d])
}

impl Balloon {
    /// The balloon that a shape is in a frame of `w` by `h` points.
    pub fn of(shape: &Shape, w: f64, h: f64) -> Option<Self> {
        let Shape::Balloon {
            radius,
            body: (left, top, right, bottom),
            tip,
            base,
        } = *shape
        else {
            return None;
        };
        let part = |v: u16| f64::from(v) / f64::from(POLYGON_SCALE);
        let (x, y) = (w * part(left), h * part(top));
        let (width, height) = (
            (w * part(right) - x).max(0.0),
            (h * part(bottom) - y).max(0.0),
        );
        Some(Self {
            radius: radius.to_pt(),
            body: (x, y, width, height),
            tip: (w * part(tip.0), h * part(tip.1)),
            base: width * part(base),
        })
    }

    /// The frame around the body and the point of the tail, as left, top,
    /// width and height, and the shape in it.
    pub fn framed(&self) -> ((f64, f64, f64, f64), Shape) {
        let (x, y, w, h) = self.body;
        let (x0, y0) = (x.min(self.tip.0), y.min(self.tip.1));
        let (x1, y1) = ((x + w).max(self.tip.0), (y + h).max(self.tip.1));
        let (width, height) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
        let part = |v: f64, whole: f64| {
            let scale = f64::from(POLYGON_SCALE);
            (v / whole * scale).round().clamp(0.0, scale) as u16
        };
        let (px, py) = (|v: f64| part(v - x0, width), |v: f64| part(v - y0, height));
        let shape = Shape::Balloon {
            radius: Length::from_pt(self.radius),
            body: (px(x), py(y), px(x + w), py(y + h)),
            tip: (px(self.tip.0), py(self.tip.1)),
            base: part(self.base, w.max(1.0)),
        };
        ((x0, y0, width, height), shape)
    }

    /// The radius of its corners, which take half the shorter side at most.
    pub fn corner(&self) -> f64 {
        self.radius.clamp(0.0, self.body.2.min(self.body.3) / 2.0)
    }

    /// The middle of the body.
    fn middle(&self) -> Xy {
        let (x, y, w, h) = self.body;
        (x + w / 2.0, y + h / 2.0)
    }

    /// The angle of the point of the tail from the middle of the body, in
    /// degrees counterclockwise from the right.
    pub fn angle(&self) -> f64 {
        let (x, y) = self.middle();
        (y - self.tip.1)
            .atan2(self.tip.0 - x)
            .to_degrees()
            .rem_euclid(360.0)
    }

    /// How far the point of the tail is out of the body, on the way from
    /// the middle.
    pub fn length(&self) -> f64 {
        let (x, y) = self.middle();
        let far = (self.tip.0 - x).hypot(self.tip.1 - y);
        (far - self.reach(self.angle())).max(0.0)
    }

    /// Puts the point of the tail at an angle, out of the body by `length`.
    pub fn point_at(&mut self, angle: f64, length: f64) {
        let (x, y) = self.middle();
        let far = self.reach(angle) + length;
        let (sin, cos) = angle.to_radians().sin_cos();
        self.tip = (x + far * cos, y - far * sin);
    }

    /// The place of the edge that the tail comes out of, on the way from the
    /// middle of the body to the point; none with the point in the body.
    fn root(&self) -> Option<Edge> {
        self.nearest(self.tip)?;
        let (x, y) = self.middle();
        let far = self.reach(self.angle());
        let (sin, cos) = self.angle().to_radians().sin_cos();
        self.nearest((x + far * cos, y - far * sin))
    }

    /// How far the edge of the body is from the middle at an angle, just out
    /// of the body.
    fn reach(&self, angle: f64) -> f64 {
        let (x, y) = self.middle();
        let (sin, cos) = angle.to_radians().sin_cos();
        let (mut inside, mut out) = (0.0, self.body.2 + self.body.3);
        for _ in 0..40 {
            let far = f64::midpoint(inside, out);
            if self.nearest((x + far * cos, y - far * sin)).is_some() {
                out = far;
            } else {
                inside = far;
            }
        }
        out
    }

    /// The place of the edge nearest to a point out of the body.
    fn nearest(&self, (px, py): Xy) -> Option<Edge> {
        let (x, y, w, h) = self.body;
        let r = self.corner();
        // From the body without its corners, the way out is straight up,
        // down or to a side, or through a corner.
        let (x0, y0) = (x + r, y + r);
        let (x1, y1) = ((x + w - r).max(x0), (y + h - r).max(y0));
        let (dx, dy) = (px - px.clamp(x0, x1), py - py.clamp(y0, y1));
        if dx.hypot(dy) <= r + 1e-9 {
            return None;
        }
        let along = |from: f64, to: f64, v: f64| {
            if to == from {
                0.5
            } else {
                (v - from) / (to - from)
            }
        };
        let turn = |a: f64, b: f64| a.abs().atan2(b.abs()) / FRAC_PI_2;
        let (piece, t) = match (dx, dy) {
            (0.0, dy) if dy < 0.0 => (0, along(x0, x1, px)),
            (dx, 0.0) if dx > 0.0 => (2, along(y0, y1, py)),
            (0.0, _) => (4, along(x1, x0, px)),
            (_, 0.0) => (6, along(y1, y0, py)),
            (dx, dy) if dx > 0.0 && dy < 0.0 => (1, turn(dx, dy)),
            (dx, _) if dx > 0.0 => (3, turn(dy, dx)),
            (_, dy) if dy > 0.0 => (5, turn(dx, dy)),
            _ => (7, turn(dy, dx)),
        };
        Some(Edge { piece, t })
    }

    /// The pieces of the edge, clockwise from the top one, each by its
    /// four points; a side has its handles at its thirds.
    fn pieces(&self) -> [[Xy; 4]; 8] {
        let (x, y, w, h) = self.body;
        let r = self.corner();
        let k = r * (1.0 - KAPPA);
        let (x1, y1) = (x + w, y + h);
        let side = |a: Xy, b: Xy| [a, between(a, b, 1.0 / 3.0), between(a, b, 2.0 / 3.0), b];
        [
            side((x + r, y), (x1 - r, y)),
            [(x1 - r, y), (x1 - k, y), (x1, y + k), (x1, y + r)],
            side((x1, y + r), (x1, y1 - r)),
            [(x1, y1 - r), (x1, y1 - k), (x1 - k, y1), (x1 - r, y1)],
            side((x1 - r, y1), (x + r, y1)),
            [(x + r, y1), (x + k, y1), (x, y1 - k), (x, y1 - r)],
            side((x, y1 - r), (x, y + r)),
            [(x, y + r), (x, y + k), (x + k, y), (x + r, y)],
        ]
    }

    fn lengths(&self) -> [f64; 8] {
        let r = self.corner();
        let (w, h) = (self.body.2 - 2.0 * r, self.body.3 - 2.0 * r);
        let corner = r * FRAC_PI_2;
        [w, corner, h, corner, w, corner, h, corner]
    }

    /// The place `by` points along the edge from another, clockwise, and
    /// no further than the point of the tail sees.
    fn along(&self, from: Edge, by: f64) -> Edge {
        let lengths = self.lengths();
        let at = |by: f64| {
            let mut s = lengths[..from.piece].iter().sum::<f64>() + from.t * lengths[from.piece];
            s = (s + by).rem_euclid(lengths.iter().sum::<f64>().max(1e-9));
            for (piece, &length) in lengths.iter().enumerate() {
                if s < length {
                    let t = s / length;
                    return Edge { piece, t };
                }
                s -= length;
            }
            Edge { piece: 7, t: 1.0 }
        };
        if self.sees(at(by)) {
            return at(by);
        }
        let (mut seen, mut hidden) = (0.0, by);
        for _ in 0..40 {
            let half = f64::midpoint(seen, hidden);
            if self.sees(at(half)) {
                seen = half;
            } else {
                hidden = half;
            }
        }
        if seen == 0.0 { from } else { at(seen) }
    }

    /// Whether a place of the edge faces the point of the tail.
    fn sees(&self, edge: Edge) -> bool {
        let (x, y) = self.place(edge);
        // Out of the piece: up at the top, and a quarter of a turn for
        // each corner.
        let corner = if edge.piece % 2 == 1 { edge.t } else { 0.0 };
        let quarter = (edge.piece / 2) as f64 + corner;
        let (sin, cos) = (quarter * FRAC_PI_2).sin_cos();
        (self.tip.0 - x) * sin - (self.tip.1 - y) * cos > 1e-6
    }

    fn place(&self, edge: Edge) -> Xy {
        split(self.pieces()[edge.piece], edge.t).0[3]
    }

    /// The two ends of the tail on the edge, clockwise, when it shows.
    fn tail(&self) -> Option<[Edge; 2]> {
        let middle = self.root()?;
        let (x, y) = self.place(middle);
        let out = (self.tip.0 - x).hypot(self.tip.1 - y);
        (out > LEAST_TAIL && self.base > 0.0)
            .then(|| [-0.5, 0.5].map(|half| self.along(middle, half * self.base)))
    }

    /// The end of the tail on the edge that is further from the middle of
    /// it, where the width is taken to be changed; none without a tail.
    pub fn base_end(&self) -> Option<Xy> {
        let ends = self.tail()?.map(|end| self.place(end));
        let middle = self.place(self.root()?);
        let far = |p: Xy| (p.0 - middle.0).hypot(p.1 - middle.1);
        Some(if far(ends[0]) > far(ends[1]) + 1e-6 {
            ends[0]
        } else {
            ends[1]
        })
    }

    /// Widens or narrows the tail so that its end is as far from the middle
    /// of it as a point is, at least a point wide in all and at most
    /// `WIDEST_TAIL` of the body.
    pub fn move_base_end(&mut self, (x, y): Xy) {
        if let Some(middle) = self.root() {
            let (mx, my) = self.place(middle);
            let most = (self.body.2 * WIDEST_TAIL).max(1.0);
            self.base = (2.0 * (x - mx).hypot(y - my)).clamp(1.0, most);
        }
    }

    /// Its outline.
    pub(crate) fn outline(&self) -> Vec<PathSegment> {
        let pieces = self.pieces();
        let line = |p: Xy| PathSegment::Line(p.0, p.1);
        let mut path = Vec::new();
        let mut add = |piece: usize, [a, b, c, d]: [Xy; 4]| {
            if piece.is_multiple_of(2) {
                path.push(line(d));
            } else if a != d {
                path.push(PathSegment::Curve(b.0, b.1, c.0, c.1, d.0, d.1));
            }
        };
        let tail = self.tail();
        let from = match tail {
            None => {
                pieces.iter().enumerate().for_each(|(i, &p)| add(i, p));
                pieces[0][0]
            }
            // From where the tail ends, around the body to where it starts.
            Some([start, end]) => {
                add(end.piece, split(pieces[end.piece], end.t).1);
                let mut piece = (end.piece + 1) % 8;
                while piece != start.piece {
                    add(piece, pieces[piece]);
                    piece = (piece + 1) % 8;
                }
                add(piece, split(pieces[piece], start.t).0);
                self.place(end)
            }
        };
        path.insert(0, PathSegment::Move(from.0, from.1));
        path.extend(tail.map(|_| line(self.tip)));
        path.push(PathSegment::Close);
        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body from (0, 0) to (100, 60) with a tail 20 points wide.
    fn balloon(radius: f64, tip: Xy) -> Balloon {
        Balloon {
            radius,
            body: (0.0, 0.0, 100.0, 60.0),
            tip,
            base: 20.0,
        }
    }

    fn ends(balloon: &Balloon) -> Option<[(i64, i64); 2]> {
        let whole = |v: f64| v.round() as i64;
        let ends = balloon.tail()?.map(|end| balloon.place(end));
        Some(ends.map(|(x, y)| (whole(x), whole(y))))
    }

    #[test]
    fn b_114_the_tail_comes_out_on_the_way_from_the_middle_to_its_point() {
        for (tip, want) in [
            ((50.0, 90.0), [(60, 60), (40, 60)]),
            ((50.0, -30.0), [(40, 0), (60, 0)]),
            ((130.0, 30.0), [(100, 20), (100, 40)]),
            ((-30.0, 30.0), [(0, 40), (0, 20)]),
            // As wide to both sides, away from the middle too.
            ((95.0, 90.0), [(83, 60), (63, 60)]),
            ((130.0, 90.0), [(100, 60), (80, 60)]),
            // Around a corner it takes a part of both sides.
            ((140.0, 90.0), [(100, 55), (85, 60)]),
        ] {
            assert_eq!(ends(&balloon(0.0, tip)), Some(want), "{tip:?}");
        }
        // A point in the body has no tail.
        assert_eq!(ends(&balloon(0.0, (50.0, 30.0))), None);
        assert_eq!(balloon(10.0, (50.0, 30.0)).outline().len(), 10);
        // A body with round ends has a tail there too.
        let round = balloon(30.0, (150.0, 30.0));
        let [a, b] = ends(&round).unwrap();
        assert!(a.0 < 100 && a.0 == b.0 && a.1 + b.1 == 60, "{a:?} {b:?}");
    }

    #[test]
    fn b_114_the_outline_goes_around_the_body_and_through_the_point() {
        for tip in [
            (50.0, 90.0),
            (130.0, 90.0),
            (-9.0, -40.0),
            (20.0, -5.0),
            (103.0, 1.0),
        ] {
            for radius in [0.0, 12.0, 30.0] {
                let balloon = balloon(radius, tip);
                let edges = crate::flattened(&balloon.outline());
                assert!(edges.iter().any(|&(_, to)| to == tip));
                // It starts where it ends, and the middle is inside.
                let (first, last) = (edges[0].0, edges[edges.len() - 1].1);
                assert!((first.0 - last.0).abs() < 1e-6 && (first.1 - last.1).abs() < 1e-6);
                let crossings = edges
                    .iter()
                    .filter(|((_, y0), (_, y1))| (*y0 > 30.3) != (*y1 > 30.3))
                    .filter(|((x0, y0), (x1, y1))| x0 + (30.3 - y0) * (x1 - x0) / (y1 - y0) > 50.0);
                assert_eq!(crossings.count() % 2, 1, "{tip:?} {radius}");
            }
        }
    }

    #[test]
    fn b_114_the_angle_and_the_length_put_the_point_of_the_tail() {
        let mut moved = balloon(12.0, (50.0, 90.0));
        assert_eq!(
            (moved.angle().round(), moved.length().round()),
            (270.0, 30.0)
        );
        for (angle, length) in [(0.0, 25.0), (45.0, 40.0), (200.0, 5.0)] {
            moved.point_at(angle, length);
            assert!((moved.angle() - angle).abs() < 1e-6);
            assert!((moved.length() - length).abs() < 1e-6);
        }
        moved.point_at(90.0, 25.0);
        assert!((moved.tip.0 - 50.0).abs() < 1e-6 && (moved.tip.1 + 25.0).abs() < 1e-6);
        // In the body, the tail has no length.
        moved.tip = (60.0, 30.0);
        assert_eq!(moved.length(), 0.0);
    }

    #[test]
    fn b_114_the_end_of_the_tail_changes_how_wide_it_is() {
        let mut wider = balloon(0.0, (50.0, 90.0));
        assert_eq!(wider.base_end().map(|p| p.0.round()), Some(40.0));
        wider.move_base_end((25.0, 60.0));
        assert_eq!(wider.base.round(), 50.0);
        // No wider than six tenths of the body.
        wider.move_base_end((-500.0, 60.0));
        assert_eq!(wider.base, 60.0);
        // Beside a corner, the end is on the side with more room.
        let near = Balloon {
            base: 40.0,
            ..balloon(0.0, (130.0, 90.0))
        };
        assert_eq!(near.base_end().map(|p| p.0.round()), Some(70.0));
        assert_eq!(balloon(0.0, (50.0, 30.0)).base_end(), None);
    }

    #[test]
    fn b_114_the_frame_goes_around_the_body_and_the_tail() {
        let turned = balloon(12.0, (150.0, -40.0));
        let ((x, y, w, h), shape) = turned.framed();
        assert_eq!((x, y, w, h), (0.0, -40.0, 150.0, 100.0));
        assert_eq!(
            shape,
            Shape::Balloon {
                radius: Length::from_points(12),
                body: (0, 4_000, 6_667, 10_000),
                tip: (10_000, 0),
                base: 2_000,
            }
        );
        let back = Balloon::of(&shape, w, h).unwrap();
        assert!((back.tip.0 - 150.0).abs() < 0.02 && back.tip.1.abs() < 0.02);
        assert!((back.body.1 - 40.0).abs() < 0.02 && (back.base - 20.0).abs() < 0.02);
    }
}
