// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The picture frames around an object (OBJ-36).

use desk_model::chart::PathOp;
use desk_model::{FrameStyle, PictureFrame, Rgba, Shape};

use crate::display::{Item, Paint, PathStroke};
use crate::object_items::shape_path;

/// A band between two rectangles, the outer one `out` beyond the frame
/// and the inner one `inside` within it: the outer clockwise and the inner
/// the other way, so that the inner one is a hole.
pub(crate) fn band(frame: (f32, f32, f32, f32), out: f32, inside: f32) -> Vec<PathOp> {
    let (x, y, w, h) = frame;
    let (x0, y0, x1, y1) = (x - out, y - out, x + w + out, y + h + out);
    let (i0, j0) = (x + inside, y + inside);
    let (i1, j1) = ((x + w - inside).max(i0), (y + h - inside).max(j0));
    vec![
        PathOp::Move(x0, y0),
        PathOp::Line(x1, y0),
        PathOp::Line(x1, y1),
        PathOp::Line(x0, y1),
        PathOp::Close,
        PathOp::Move(i0, j0),
        PathOp::Line(i0, j1),
        PathOp::Line(i1, j1),
        PathOp::Line(i1, j0),
        PathOp::Close,
    ]
}

/// The color of the frames that are only lines.
const DARK_FRAME: Rgba = Rgba::rgb(0x4d, 0x4d, 0x52);

/// The holes of a stamp or a film above and below a frame, in a border as
/// thick as `d`: as many as fit, spread from side to side.
fn holes(frame: (f32, f32, f32, f32), d: f32) -> Vec<PathOp> {
    /// As the frame of a very long object still has only so many.
    const MOST: f32 = 500.0;
    let (x, y, w, h) = frame;
    let count = (w / d.max(0.1)).floor().clamp(1.0, MOST);
    let step = (w + d) / count;
    let (width, height) = (step * 0.45, d * 0.35);
    let mut path = Vec::new();
    for i in 0..count as u16 {
        let left = x - d / 2.0 + step * f32::from(i) + (step - width) / 2.0;
        for top in [y - d / 2.0, y + h + d / 2.0] {
            let top = top - height / 2.0;
            path.extend(shape_path(&Shape::Rectangle, left, top, width, height));
        }
    }
    path
}

/// The items that draw a picture frame of the library around a frame
/// (OBJ-36), out from its edges.
pub(crate) fn frame_items(frame: PictureFrame, rect: (f32, f32, f32, f32)) -> Vec<Item> {
    let (x, y, w, h) = rect;
    let d = frame.width().to_pt() as f32;
    let fill = |path: Vec<PathOp>, paint: Paint| Item::Path {
        path,
        fill: Some(paint),
        stroke: None,
    };
    let line = |at: f32, width: f32, color: Rgba| Item::Path {
        path: shape_path(
            &Shape::Rectangle,
            x - at,
            y - at,
            w + 2.0 * at,
            h + 2.0 * at,
        ),
        fill: None,
        stroke: Some(PathStroke {
            width,
            color,
            dashes: Vec::new(),
            brush: None,
            round: false,
        }),
    };
    // Lit from the top left, across the band.
    let across = |stops: &[(f32, Rgba)]| Paint::Linear {
        start: (x - d, y - d),
        end: (x + w + d, y + h + d),
        stops: stops.to_vec(),
    };
    let mut items = Vec::new();
    match frame.style {
        FrameStyle::Photo | FrameStyle::Tape => {
            // A soft shadow below and right of the print.
            let s = (d / 4.0).max(1.0);
            // Only beyond the print, which it falls from.
            let mut shadow = band((x + s, y + s, w, h), d, 0.0);
            shadow.truncate(5);
            shadow.extend(
                band((x - d, y - d, w + 2.0 * d, h + 2.0 * d), 0.0, 0.0)[5..]
                    .iter()
                    .copied(),
            );
            items.push(fill(
                shadow,
                Paint::Color(Rgba {
                    a: 40,
                    ..Rgba::BLACK
                }),
            ));
            items.push(fill(band(rect, d, 0.0), Paint::Color(Rgba::WHITE)));
            items.push(line(d, 0.5, Rgba::rgb(0xb0, 0xb0, 0xb0)));
            items.push(line(0.0, 0.5, Rgba::rgb(0xd0, 0xd0, 0xd0)));
            if frame.style == FrameStyle::Tape {
                // A strip across each top corner, along its diagonal.
                let tape = Rgba {
                    a: 170,
                    ..Rgba::rgb(0xf3, 0xe9, 0xc6)
                };
                let (half_long, half_wide) = (d * 2.0, d * 0.8);
                let r = std::f32::consts::FRAC_1_SQRT_2;
                for (cx, cy, dir) in [
                    (x - d / 2.0, y - d / 2.0, 1.0),
                    (x + w + d / 2.0, y - d / 2.0, -1.0),
                ] {
                    let (ax, ay) = (dir * r, -r);
                    let (nx, ny) = (-ay, ax);
                    let corner = |a: f32, b: f32| (cx + ax * a + nx * b, cy + ay * a + ny * b);
                    let points = [
                        corner(-half_long, -half_wide),
                        corner(half_long, -half_wide),
                        corner(half_long, half_wide),
                        corner(-half_long, half_wide),
                    ];
                    let mut path = vec![PathOp::Move(points[0].0, points[0].1)];
                    path.extend(points[1..].iter().map(|p| PathOp::Line(p.0, p.1)));
                    path.push(PathOp::Close);
                    items.push(fill(path, Paint::Color(tape)));
                }
            }
        }
        FrameStyle::Gallery => {
            let edge = (d * 0.15).max(1.0);
            items.push(fill(band(rect, d, 0.0), Paint::Color(Rgba::WHITE)));
            items.push(fill(
                band(rect, d, -(d - edge)),
                Paint::Color(Rgba::rgb(0x1a, 0x1a, 0x1a)),
            ));
            items.push(line(0.0, 0.75, Rgba::rgb(0xc8, 0xc8, 0xc8)));
        }
        FrameStyle::Classic => {
            let gold = (d * 0.18).max(1.0);
            items.push(fill(
                band(rect, d, -gold),
                across(&[
                    (0.0, Rgba::rgb(0x7a, 0x4a, 0x24)),
                    (0.45, Rgba::rgb(0x4a, 0x2a, 0x12)),
                    (1.0, Rgba::rgb(0x2e, 0x18, 0x0a)),
                ]),
            ));
            items.push(fill(
                band(rect, gold, 0.0),
                across(&[
                    (0.0, Rgba::rgb(0xf0, 0xd0, 0x7a)),
                    (1.0, Rgba::rgb(0xa8, 0x80, 0x30)),
                ]),
            ));
            items.push(line(d, 0.75, Rgba::rgb(0x1e, 0x0e, 0x04)));
        }
        FrameStyle::Metal => {
            items.push(fill(
                band(rect, d, 0.0),
                across(&[
                    (0.0, Rgba::rgb(0xf4, 0xf4, 0xf4)),
                    (0.35, Rgba::rgb(0xa8, 0xa8, 0xa8)),
                    (0.6, Rgba::rgb(0xe0, 0xe0, 0xe0)),
                    (1.0, Rgba::rgb(0x80, 0x80, 0x80)),
                ]),
            ));
            items.push(line(d, 0.75, Rgba::rgb(0x60, 0x60, 0x60)));
            items.push(line(0.0, 0.75, Rgba::rgb(0x50, 0x50, 0x50)));
        }
        FrameStyle::Thin => items.push(fill(band(rect, d, 0.0), Paint::Color(DARK_FRAME))),
        FrameStyle::Double => {
            items.push(fill(band(rect, d, 0.0), Paint::Color(Rgba::WHITE)));
            items.push(fill(band(rect, d, -d * 0.65), Paint::Color(DARK_FRAME)));
            items.push(fill(band(rect, d * 0.25, 0.0), Paint::Color(DARK_FRAME)));
        }
        FrameStyle::Oak => {
            items.push(fill(
                band(rect, d, 0.0),
                across(&[
                    (0.0, Rgba::rgb(0xcb, 0xa0, 0x6c)),
                    (0.5, Rgba::rgb(0xb8, 0x8c, 0x5c)),
                    (1.0, Rgba::rgb(0x98, 0x6f, 0x43)),
                ]),
            ));
            items.push(line(d, 0.75, Rgba::rgb(0x80, 0x5b, 0x34)));
            items.push(line(0.0, 0.75, Rgba::rgb(0x80, 0x5b, 0x34)));
        }
        FrameStyle::Walnut => {
            let mat = d * 0.35;
            items.push(fill(
                band(rect, d, -mat),
                across(&[
                    (0.0, Rgba::rgb(0x66, 0x45, 0x32)),
                    (0.5, Rgba::rgb(0x54, 0x38, 0x29)),
                    (1.0, Rgba::rgb(0x3c, 0x26, 0x1b)),
                ]),
            ));
            items.push(fill(band(rect, mat, 0.0), Paint::Color(Rgba::WHITE)));
            items.push(line(0.0, 0.5, Rgba::rgb(0xc8, 0xc8, 0xc8)));
        }
        FrameStyle::Linen => {
            let edge = d * 0.15;
            items.push(fill(
                band(rect, d, -edge),
                Paint::Color(Rgba::rgb(0xeb, 0xe3, 0xd4)),
            ));
            items.push(fill(band(rect, edge, 0.0), Paint::Color(Rgba::WHITE)));
            items.push(line(d, 0.5, Rgba::rgb(0xcf, 0xc5, 0xb2)));
        }
        FrameStyle::Stamp => {
            items.push(fill(band(rect, d, 0.0), Paint::Color(Rgba::WHITE)));
            items.push(line(d, 0.5, Rgba::rgb(0xd0, 0xd0, 0xd0)));
            let holes = holes(rect, d);
            items.push(fill(holes, Paint::Color(Rgba::rgb(0xbf, 0xc4, 0xcc))));
        }
        FrameStyle::Film => {
            let film = Paint::Color(Rgba::rgb(0x21, 0x21, 0x24));
            items.push(fill(band(rect, d, 0.0), film));
            let holes = holes(rect, d);
            items.push(fill(holes, Paint::Color(Rgba::rgb(0xed, 0xed, 0xf0))));
        }
        FrameStyle::Corners => {
            items.push(fill(
                band(rect, d, 0.0),
                Paint::Color(Rgba::rgb(0xdb, 0xde, 0xe3)),
            ));
            let size = d * 1.6;
            for left in [x - d, x + w + d - size] {
                for top in [y - d, y + h + d - size] {
                    items.push(fill(
                        shape_path(&Shape::Ellipse, left, top, size, size),
                        Paint::Color(Rgba::rgb(0x40, 0x40, 0x47)),
                    ));
                }
            }
        }
        FrameStyle::Rounded => {
            // Round outside and square around the object.
            let radius = desk_model::Length::from_pt(f64::from(d) * 1.75);
            let (width, height) = (w + 2.0 * d, h + 2.0 * d);
            let round = Shape::RoundedRectangle { radius };
            let mut path = shape_path(&round, x - d, y - d, width, height);
            path.extend(band(rect, d, 0.0).drain(5..));
            items.push(fill(path, Paint::Color(Rgba::rgb(0x35, 0x84, 0xe4))));
        }
    }
    items
}
