// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What casts the shadow of an object: the object itself, the object laid flat,
//! or the object with its foot curled (OBJ-37).

use desk_model::chart::PathOp;
use desk_model::{Rgba, ShadowKind, Shape};

use crate::display::{Item, Paint, tagged};
use crate::object_items::shape_path;

/// What casts the shadow of a kind (B-098): the object itself for a drop
/// shadow; for a contact shadow, the object as it stands on the page laid
/// flat on the ground, its height times the sine of the angle it is seen
/// from, its middle at its foot; for a curved shadow, the object with its
/// foot bent by the curvature, turned as the object is.
pub(crate) fn shadow_caster(
    kind: ShadowKind,
    object: &Item,
    transform: [f32; 6],
    (x, y, w, h): (f32, f32, f32, f32),
    upside_down: bool,
) -> Item {
    match kind.clamped() {
        ShadowKind::Drop => object.clone(),
        ShadowKind::Contact { perspective } => {
            // The top and the foot of the object as it stands.
            let ys = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)]
                .map(|(px, py)| transform[1] * px + transform[3] * py + transform[5]);
            let top = ys.iter().copied().fold(f32::INFINITY, f32::min);
            let foot = ys.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let middle = (top + foot) / 2.0;
            // Seen from the ground itself the shadow would have no height, and
            // a transform with none has no inverse: a sliver at least.
            let k = (perspective as f32 / 100.0).to_radians().sin().max(1e-3);
            Item::Group {
                transform: [1.0, 0.0, 0.0, k, 0.0, foot - middle * k],
                opacity: 1.0,
                items: vec![object.clone()],
            }
        }
        ShadowKind::Curved { curvature } => {
            // The middle of the foot moves down by up to half the height,
            // less towards the sides and none in the upper third, so that the
            // shadow keeps the outline of the object (a star casts a
            // star) with its foot bent.
            // Flipped upside down, the foot on the page is the top of
            // the object, and down on the page is up in the object.
            let mut bend = curvature as f32 / 100.0 * h / 2.0;
            if upside_down {
                bend = -bend;
            }
            let warp = |px: f32, py: f32| {
                let t = ((px - x) / w).clamp(0.0, 1.0);
                let mut s = ((py - y) / h).clamp(0.0, 1.0);
                if upside_down {
                    s = 1.0 - s;
                }
                // None in the upper third and all of it in the lower half, as
                // measured on a star (D-171).
                let low = ((s - 0.3) * 4.0).clamp(0.0, 1.0);
                if t.is_finite() && s.is_finite() {
                    (
                        px,
                        py + bend * 4.0 * t * (1.0 - t) * low * low * (3.0 - 2.0 * low),
                    )
                } else {
                    (px, py)
                }
            };
            let Item::Group { items, .. } = object else {
                unreachable!("the object is a group")
            };
            Item::Group {
                transform,
                opacity: 1.0,
                items: bent_items(items, IDENTITY_TRANSFORM, &warp),
            }
        }
    }
}

pub(crate) const IDENTITY_TRANSFORM: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// How many straight pieces a line or a curve is cut into before it is
/// bent, so that a straight foot curves.
const BEND_PIECES: usize = 16;

/// Items bent by a warp of the points of the object, `m` taking them
/// from where they are drawn to the object (OBJ-37): paths, strokes,
/// pictures and clips are bent; glyphs and 3D objects, whose outlines
/// cannot be, stay as they are.
fn bent_items(items: &[Item], m: [f32; 6], warp: &impl Fn(f32, f32) -> (f32, f32)) -> Vec<Item> {
    let at = |px: f32, py: f32| warp(m[0] * px + m[2] * py + m[4], m[1] * px + m[3] * py + m[5]);
    let solid = |path: Vec<PathOp>| Item::Path {
        path,
        fill: Some(Paint::Color(Rgba::BLACK)),
        stroke: None,
    };
    let rect = |(x, y, w, h): (f32, f32, f32, f32)| {
        bent_path(&shape_path(&Shape::Rectangle, x, y, w, h), &at)
    };
    items
        .iter()
        .map(|item| match item {
            Item::Path { path, fill, stroke } => Item::Path {
                path: bent_path(path, &at),
                fill: fill.clone(),
                stroke: stroke.clone(),
            },
            Item::Stroke {
                points,
                closed,
                width,
                color,
                dashes,
            } => Item::Stroke {
                points: bent_points(points, *closed, &at),
                closed: *closed,
                width: *width,
                color: *color,
                dashes: dashes.clone(),
            },
            Item::Rect {
                x,
                y,
                width,
                height,
                color,
            } => Item::Path {
                path: rect((*x, *y, *width, *height)),
                fill: Some(Paint::Color(*color)),
                stroke: None,
            },
            Item::Image {
                x,
                y,
                width,
                height,
                ..
            } => solid(rect((*x, *y, *width, *height))),
            Item::AdjustedImage { rect: r, .. } => solid(rect(*r)),
            Item::Clipped { rect: r, items } => Item::ClippedTo {
                path: rect(*r),
                items: bent_items(items, m, warp),
            },
            Item::ClippedTo { path, items } => Item::ClippedTo {
                path: bent_path(path, &at),
                items: bent_items(items, m, warp),
            },
            Item::Group {
                transform,
                opacity,
                items,
            } => Item::Group {
                transform: IDENTITY_TRANSFORM,
                opacity: *opacity,
                items: bent_items(items, compose(m, *transform), warp),
            },
            Item::Tagged { items, .. } => tagged(None, 0, bent_items(items, m, warp)),
            other => Item::Group {
                transform: m,
                opacity: 1.0,
                items: vec![other.clone()],
            },
        })
        .collect()
}

/// The points of a stroke bent by `at`, each segment cut into pieces
/// first, as `bent_path` cuts lines; the last point of a closed one goes
/// back to the first.
fn bent_points(
    points: &[(f32, f32)],
    closed: bool,
    at: &impl Fn(f32, f32) -> (f32, f32),
) -> Vec<(f32, f32)> {
    let Some(&first) = points.first() else {
        return Vec::new();
    };
    let mut out = vec![at(first.0, first.1)];
    let back = closed.then_some(first);
    for pair in points.windows(2).map(|p| (p[0], p[1])).chain(
        back.zip(points.last().copied())
            .map(|(first, last)| (last, first)),
    ) {
        let ((ax, ay), (bx, by)) = pair;
        for i in 1..=BEND_PIECES {
            let t = i as f32 / BEND_PIECES as f32;
            out.push(at(ax + (bx - ax) * t, ay + (by - ay) * t));
        }
    }
    if closed {
        // The stroke closes itself: the copy of the first point goes.
        out.pop();
    }
    out
}

/// The affine transform that applies `inner` and then `outer`.
fn compose(outer: [f32; 6], inner: [f32; 6]) -> [f32; 6] {
    let [a, b, c, d, e, f] = outer;
    let [g, h, i, j, k, l] = inner;
    [
        a * g + c * h,
        b * g + d * h,
        a * i + c * j,
        b * i + d * j,
        a * k + c * l + e,
        b * k + d * l + f,
    ]
}

/// A path bent point by point by `at`, its lines and curves cut into
/// pieces first.
fn bent_path(path: &[PathOp], at: &impl Fn(f32, f32) -> (f32, f32)) -> Vec<PathOp> {
    let mut out = Vec::with_capacity(path.len() * BEND_PIECES);
    let (mut start, mut pen) = ((0.0, 0.0), (0.0, 0.0));
    let lerp = |(ax, ay): (f32, f32), (bx, by): (f32, f32), t: f32| {
        (ax + (bx - ax) * t, ay + (by - ay) * t)
    };
    let line = |out: &mut Vec<PathOp>, from: (f32, f32), to: (f32, f32)| {
        for i in 1..=BEND_PIECES {
            let (px, py) = lerp(from, to, i as f32 / BEND_PIECES as f32);
            let (qx, qy) = at(px, py);
            out.push(PathOp::Line(qx, qy));
        }
    };
    for op in path {
        match *op {
            PathOp::Move(px, py) => {
                let (qx, qy) = at(px, py);
                out.push(PathOp::Move(qx, qy));
                (start, pen) = ((px, py), (px, py));
            }
            PathOp::Line(px, py) => {
                line(&mut out, pen, (px, py));
                pen = (px, py);
            }
            PathOp::Curve(x1, y1, x2, y2, px, py) => {
                // Each piece of the curve, cut by de Casteljau, keeps its
                // own control points, bent with it.
                let mut rest = [pen, (x1, y1), (x2, y2), (px, py)];
                for i in 0..BEND_PIECES {
                    let t = 1.0 / (BEND_PIECES - i) as f32;
                    let [p0, p1, p2, p3] = rest;
                    let (a, b, c) = (lerp(p0, p1, t), lerp(p1, p2, t), lerp(p2, p3, t));
                    let (d, e) = (lerp(a, b, t), lerp(b, c, t));
                    let f = lerp(d, e, t);
                    let ((ax, ay), (dx, dy), (fx, fy)) = (at(a.0, a.1), at(d.0, d.1), at(f.0, f.1));
                    out.push(PathOp::Curve(ax, ay, dx, dy, fx, fy));
                    rest = [f, e, c, p3];
                }
                pen = (px, py);
            }
            PathOp::Close => {
                line(&mut out, pen, start);
                out.push(PathOp::Close);
                pen = start;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDENTITY: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

    #[test]
    fn b098_a_contact_shadow_lies_flat_at_the_foot_of_the_object() {
        let object = Item::Group {
            transform: IDENTITY,
            opacity: 1.0,
            items: Vec::new(),
        };
        let frame = (10.0, 20.0, 40.0, 60.0);
        // Seen from 30 degrees, half as tall, its middle at the foot.
        let caster = shadow_caster(
            ShadowKind::Contact { perspective: 3000 },
            &object,
            IDENTITY,
            frame,
            false,
        );
        let Item::Group { transform, .. } = caster else {
            panic!("{caster:?}")
        };
        let y = |y: f32| transform[3] * y + transform[5];
        assert!((transform[3] - 0.5).abs() < 1e-6, "{transform:?}");
        assert!((y(20.0) - 65.0).abs() < 1e-4 && (y(80.0) - 95.0).abs() < 1e-4);
        // Seen from the ground, still a sliver, which can be undone.
        let Item::Group { transform, .. } = shadow_caster(
            ShadowKind::Contact { perspective: 0 },
            &object,
            IDENTITY,
            frame,
            false,
        ) else {
            unreachable!()
        };
        assert!(transform[3] > 0.0, "{transform:?}");
        // The drop shadow is cast by the object itself.
        assert_eq!(
            shadow_caster(ShadowKind::Drop, &object, IDENTITY, frame, false),
            object
        );
    }

    /// The points of the paths an item draws, where they fall on the page.
    fn path_points(item: &Item, m: [f32; 6], out: &mut Vec<(f32, f32)>) {
        let at = |x: f32, y: f32| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
        match item {
            Item::Group {
                transform, items, ..
            } => items
                .iter()
                .for_each(|i| path_points(i, compose(m, *transform), out)),
            Item::Path { path, .. } => out.extend(path.iter().filter_map(|op| match *op {
                PathOp::Move(x, y) | PathOp::Line(x, y) | PathOp::Curve(.., x, y) => Some(at(x, y)),
                PathOp::Close => None,
            })),
            _ => {}
        }
    }

    fn shape_object(shape: &Shape, (x, y, w, h): (f32, f32, f32, f32)) -> Item {
        Item::Group {
            transform: IDENTITY,
            opacity: 1.0,
            items: vec![Item::Path {
                path: shape_path(shape, x, y, w, h),
                fill: Some(Paint::Color(Rgba::BLACK)),
                stroke: None,
            }],
        }
    }

    #[test]
    fn b098_a_curved_shadow_bends_its_foot() {
        let frame = (10.0, 20.0, 40.0, 60.0);
        let caster = shadow_caster(
            ShadowKind::Curved { curvature: -50 },
            &shape_object(&Shape::Rectangle, frame),
            IDENTITY,
            frame,
            false,
        );
        let mut points = Vec::new();
        path_points(&caster, IDENTITY, &mut points);
        // Its middle rises by a quarter of the height, its corners stay
        // and its top stays straight.
        let foot = |x: f32| {
            points
                .iter()
                .filter(|p| (p.0 - x).abs() < 1e-3)
                .map(|p| p.1)
                .fold(f32::NEG_INFINITY, f32::max)
        };
        assert!((foot(30.0) - 65.0).abs() < 1e-3, "{points:?}");
        assert!((foot(10.0) - 80.0).abs() < 1e-3 && (foot(50.0) - 80.0).abs() < 1e-3);
        assert!(points.iter().all(|p| p.1 >= 20.0 - 1e-3), "{points:?}");
    }

    #[test]
    fn a_curved_shadow_keeps_the_outline_of_the_shape() {
        // An oval casts an oval with its foot bent, not its frame: no
        // point of the shadow reaches the corners of the frame.
        let frame = (10.0, 20.0, 40.0, 60.0);
        let caster = shadow_caster(
            ShadowKind::Curved { curvature: 50 },
            &shape_object(&Shape::Ellipse, frame),
            IDENTITY,
            frame,
            false,
        );
        let mut points = Vec::new();
        path_points(&caster, IDENTITY, &mut points);
        assert!(!points.is_empty());
        for (cx, cy) in [(10.0, 20.0), (50.0, 20.0), (10.0, 80.0), (50.0, 80.0)] {
            assert!(
                points
                    .iter()
                    .all(|&(x, y)| (x - cx).abs() > 2.0 || (y - cy).abs() > 2.0),
                "a corner of the frame at {cx}, {cy}: {points:?}"
            );
        }
        // The middle of its foot falls by a quarter of the height.
        let lowest = points.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        assert!((lowest - 95.0).abs() < 0.5, "{lowest}");
    }

    #[test]
    fn a_curved_shadow_bends_the_foot_of_an_object_flipped_upside_down() {
        // Flipped, the top of the frame is the foot on the page: it bends
        // up in the frame, which is down on the page.
        let frame = (10.0, 20.0, 40.0, 60.0);
        let caster = shadow_caster(
            ShadowKind::Curved { curvature: 50 },
            &shape_object(&Shape::Rectangle, frame),
            IDENTITY,
            frame,
            true,
        );
        let mut points = Vec::new();
        path_points(&caster, IDENTITY, &mut points);
        let highest = points.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let lowest = points.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        assert!((highest - 5.0).abs() < 1e-3, "{highest}");
        assert!((lowest - 80.0).abs() < 1e-3, "{lowest}");
    }

    #[test]
    fn a_curved_shadow_bends_the_strokes_along_the_foot() {
        let bend = |x: f32, y: f32| (x, y + 10.0 * (x / 40.0) * (1.0 - x / 40.0));
        let points = bent_points(&[(0.0, 0.0), (40.0, 0.0)], false, &bend);
        assert_eq!(points.len(), BEND_PIECES + 1);
        let middle = points[BEND_PIECES / 2];
        assert!((middle.0 - 20.0).abs() < 1e-4 && (middle.1 - 2.5).abs() < 1e-4);
        // Closed, it comes back to the first point without repeating it.
        let closed = bent_points(&[(0.0, 0.0), (40.0, 0.0), (20.0, 20.0)], true, &bend);
        assert_eq!(closed.len(), 3 * BEND_PIECES);
    }
}
