// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The lines of a text in the display list, with their decorations (TXT-06).

use desk_model::LineEnd;
use desk_model::chart::PathOp;

use crate::display::{Item, Paint, PathStroke};
use crate::object_items::KAPPA;

/// The items that draw a line along an open path with its ends (OBJ-10):
/// the line stops short of a filled arrowhead, which ends where the line
/// would, and at the outline of an open one.
pub(crate) fn line_items(
    mut path: Vec<PathOp>,
    stroke: PathStroke,
    start: LineEnd,
    end: LineEnd,
) -> Vec<Item> {
    // The way out of each end, along the curve when it is bent.
    let unit = |from: (f32, f32), to: (f32, f32)| {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let length = (dx * dx + dy * dy).sqrt();
        if length > 0.0 {
            (dx / length, dy / length)
        } else {
            (1.0, 0.0)
        }
    };
    // The points of a piece: the first after its start, the last before
    // its end, and its end.
    let points = |op: &PathOp| match *op {
        PathOp::Move(x, y) | PathOp::Line(x, y) => Some((None, (x, y))),
        PathOp::Curve(ax, ay, bx, by, x, y) => Some((Some(((ax, ay), (bx, by))), (x, y))),
        PathOp::Close => None,
    };
    let [Some(first), Some(second), Some(before), Some(last)] = [
        path.first(),
        path.get(1),
        path.len().checked_sub(2).and_then(|i| path.get(i)),
        path.last(),
    ]
    .map(|op| op.and_then(points)) else {
        return Vec::new();
    };
    let (from, to) = (first.1, last.1);
    let start_way = unit(from, second.0.map_or(second.1, |(c, _)| c));
    let end_way = unit(last.0.map_or(before.1, |(_, c)| c), to);
    // As large as Pages draws them beside a line of a width.
    let size = (stroke.width * 3.0).max(6.0);
    let mut items = Vec::new();
    let mut ends = |at: (f32, f32), dir: (f32, f32), kind: LineEnd| -> (f32, f32) {
        use PathOp::{Close, Curve, Line, Move};
        let (px, py) = (-dir.1, dir.0);
        let back = |d: f32| (at.0 - dir.0 * d, at.1 - dir.1 * d);
        let filled = |path| Item::Path {
            path,
            fill: Some(Paint::Color(stroke.color)),
            stroke: None,
        };
        // An outline that the line stops at, so that nothing shows in it.
        let outlined = |path, stroke| Item::Path {
            path,
            fill: None,
            stroke: Some(stroke),
        };
        // Points along the way out of the end and aside from it, in halves
        // of its size.
        let polygon = |points: &[(f32, f32)]| {
            let half = size / 2.0;
            let corner = |&(along, aside): &(f32, f32)| {
                (
                    at.0 + (dir.0 * along + px * aside) * half,
                    at.1 + (dir.1 * along + py * aside) * half,
                )
            };
            let corners = points.iter().map(corner).enumerate();
            corners
                .map(|(i, (x, y))| if i == 0 { Move(x, y) } else { Line(x, y) })
                .chain([Close])
                .collect::<Vec<_>>()
        };
        let plain = PathStroke {
            dashes: Vec::new(),
            brush: None,
            round: false,
            ..stroke.clone()
        };
        match kind {
            LineEnd::None => at,
            LineEnd::Arrow => {
                items.push(filled(polygon(&[(0.0, 0.0), (-3.0, 1.0), (-3.0, -1.0)])));
                back(size * 1.5 - stroke.width / 2.0)
            }
            LineEnd::NotchedArrow => {
                items.push(filled(polygon(&[
                    (0.0, 0.0),
                    (-3.0, 1.0),
                    (-2.1, 0.0),
                    (-3.0, -1.0),
                ])));
                back(size - stroke.width / 2.0)
            }
            LineEnd::ReversedArrow => {
                items.push(filled(polygon(&[(-3.0, 0.0), (0.0, 1.0), (0.0, -1.0)])));
                // Where the arrow is as wide as the line.
                back(size)
            }
            LineEnd::Diamond => {
                items.push(filled(polygon(&[
                    (1.0, 0.0),
                    (0.0, 1.0),
                    (-1.0, 0.0),
                    (0.0, -1.0),
                ])));
                at
            }
            LineEnd::OpenArrow => {
                let base = back(size * 1.5);
                items.push(Item::Path {
                    path: vec![
                        Move(base.0 + px * size / 2.0, base.1 + py * size / 2.0),
                        Line(at.0, at.1),
                        Line(base.0 - px * size / 2.0, base.1 - py * size / 2.0),
                    ],
                    fill: None,
                    stroke: Some(plain),
                });
                at
            }
            LineEnd::Circle | LineEnd::OpenCircle => {
                let r = size / 2.0;
                let k = r * KAPPA;
                let (cx, cy) = at;
                let circle = vec![
                    Move(cx + r, cy),
                    Curve(cx + r, cy + k, cx + k, cy + r, cx, cy + r),
                    Curve(cx - k, cy + r, cx - r, cy + k, cx - r, cy),
                    Curve(cx - r, cy - k, cx - k, cy - r, cx, cy - r),
                    Curve(cx + k, cy - r, cx + r, cy - k, cx + r, cy),
                    Close,
                ];
                if kind == LineEnd::Circle {
                    items.push(filled(circle));
                    at
                } else {
                    items.push(outlined(circle, plain));
                    back(r)
                }
            }
            LineEnd::Square | LineEnd::OpenSquare => {
                let square = polygon(&[(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]);
                if kind == LineEnd::Square {
                    items.push(filled(square));
                    at
                } else {
                    items.push(outlined(square, plain));
                    back(size / 2.0)
                }
            }
            LineEnd::Bar => {
                items.push(Item::Path {
                    path: vec![
                        Move(at.0 + px * size / 2.0, at.1 + py * size / 2.0),
                        Line(at.0 - px * size / 2.0, at.1 - py * size / 2.0),
                    ],
                    fill: None,
                    stroke: Some(plain),
                });
                at
            }
        }
    };
    let a = ends(from, (-start_way.0, -start_way.1), start);
    let b = ends(to, end_way, end);
    path[0] = PathOp::Move(a.0, a.1);
    if let Some(PathOp::Line(x, y) | PathOp::Curve(_, _, _, _, x, y)) = path.last_mut() {
        (*x, *y) = b;
    }
    let mut out = vec![Item::Path {
        path,
        fill: None,
        stroke: Some(stroke),
    }];
    out.extend(items);
    out
}

/// The path of a line drawn freehand through points, smoothed: a curve
/// through the middles of its pieces, with each point as its handle.
pub(crate) fn smooth_path(points: &[(f32, f32)]) -> Vec<PathOp> {
    let mut path = Vec::with_capacity(points.len() + 2);
    let Some(&(x0, y0)) = points.first() else {
        return path;
    };
    path.push(PathOp::Move(x0, y0));
    if points.len() < 3 {
        path.extend(points[1..].iter().map(|&(x, y)| PathOp::Line(x, y)));
        if points.len() == 1 {
            // A dot: a line as long as nothing, drawn with its round ends.
            path.push(PathOp::Line(x0 + 0.01, y0));
        }
        return path;
    }
    let mut from = (x0, y0);
    for pair in points[1..].windows(2) {
        let (p, next) = (pair[0], pair[1]);
        let to = ((p.0 + next.0) / 2.0, (p.1 + next.1) / 2.0);
        // The quadratic curve from `from` to `to` round `p`, as a cubic.
        path.push(PathOp::Curve(
            from.0 + 2.0 / 3.0 * (p.0 - from.0),
            from.1 + 2.0 / 3.0 * (p.1 - from.1),
            to.0 + 2.0 / 3.0 * (p.0 - to.0),
            to.1 + 2.0 / 3.0 * (p.1 - to.1),
            to.0,
            to.1,
        ));
        from = to;
    }
    let &(xn, yn) = points.last().unwrap_or(&(x0, y0));
    path.push(PathOp::Line(xn, yn));
    path
}
