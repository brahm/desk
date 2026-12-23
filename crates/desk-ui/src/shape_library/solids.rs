// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The solids of Geometry and the ornaments of the shape library, drawn
//! for Desk (D-052). A solid shows its faces side by side, with a gap
//! between them.

use std::f64::consts::{GOLDEN_RATIO as GOLDEN, PI};

use super::{KAPPA, circle, number, polar, polygon};

type Point = [f64; 3];

/// The gap between two faces, where a solid is about 100 across.
const GAP: f64 = 3.0;

/// The faces in sight of the smallest solid around some points, turned to
/// a side and then tipped towards the reader, in degrees.
fn solid(points: &[Point], side: f64, tip: f64) -> String {
    let (s, t) = (side.to_radians(), tip.to_radians());
    // Across, down, and towards the reader.
    let points: Vec<Point> = points
        .iter()
        .map(|&[x, y, z]| {
            let (x, z) = (x * s.cos() + z * s.sin(), z * s.cos() - x * s.sin());
            [x, z * t.sin() - y * t.cos(), z * t.cos() + y * t.sin()]
        })
        .collect();
    let width = |axis: usize| {
        let of = |pick: fn(f64, f64) -> f64, from| points.iter().map(|p| p[axis]).fold(from, pick);
        of(f64::max, f64::MIN) - of(f64::min, f64::MAX)
    };
    let scale = 100.0 / width(0).max(width(1));
    let count = points.len();
    let mut faces: Vec<Vec<usize>> = Vec::new();
    for a in 0..count {
        for b in a + 1..count {
            for c in b + 1..count {
                // The plane through three points holds a face when the
                // others are all on one side of it.
                let [ux, uy, uz] = [0, 1, 2].map(|i| points[b][i] - points[a][i]);
                let [vx, vy, vz] = [0, 1, 2].map(|i| points[c][i] - points[a][i]);
                let normal = [uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx];
                let away =
                    |p: &Point| -> f64 { (0..3).map(|i| normal[i] * (p[i] - points[a][i])).sum() };
                let front = points.iter().all(|p| away(p) < 1e-6);
                let back = points.iter().all(|p| away(p) > -1e-6);
                let towards = if front { normal[2] } else { -normal[2] };
                if front == back || towards < 1e-6 {
                    continue;
                }
                let face: Vec<usize> = (0..count)
                    .filter(|&p| away(&points[p]).abs() < 1e-6)
                    .collect();
                if !faces.contains(&face) {
                    faces.push(face);
                }
            }
        }
    }
    let faces = faces.iter().map(|face| {
        let corners: Vec<(f64, f64)> = face
            .iter()
            .map(|&p| (points[p][0] * scale, points[p][1] * scale))
            .collect();
        polygon(shrunk(corners))
    });
    faces.collect::<Vec<_>>().join(" ")
}

/// The corners of a face in order around its middle, drawn in by half of
/// the gap.
fn shrunk(mut corners: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    let count = corners.len() as f64;
    let (x, y) = corners
        .iter()
        .fold((0.0, 0.0), |(x, y), c| (x + c.0 / count, y + c.1 / count));
    corners.sort_by(|a, b| {
        let angle = |c: &(f64, f64)| (c.1 - y).atan2(c.0 - x);
        angle(a).total_cmp(&angle(b))
    });
    // The nearest side says how much of its size it loses.
    let near = (0..corners.len())
        .map(|i| {
            let ((ax, ay), (bx, by)) = (corners[i], corners[(i + 1) % corners.len()]);
            let across = (bx - ax) * (y - ay) - (by - ay) * (x - ax);
            across.abs() / (bx - ax).hypot(by - ay)
        })
        .fold(f64::MAX, f64::min);
    let kept = (1.0 - GAP / 2.0 / near).max(0.4);
    corners
        .into_iter()
        .map(|(cx, cy)| (x + (cx - x) * kept, y + (cy - y) * kept))
        .collect()
}

/// The corners of a box of three sizes.
fn corners(w: f64, h: f64, d: f64) -> Vec<Point> {
    let ends = [-0.5, 0.5];
    ends.iter()
        .flat_map(|x| ends.iter().map(move |y| (x, y)))
        .flat_map(|(x, y)| ends.iter().map(move |z| [x * w, y * h, z * d]))
        .collect()
}

pub(super) fn cube() -> String {
    solid(&corners(1.0, 1.0, 1.0), 35.0, 25.0)
}

pub(super) fn cuboid() -> String {
    solid(&corners(1.8, 1.0, 0.9), 30.0, 25.0)
}

pub(super) fn prism() -> String {
    let points: Vec<Point> = [-0.8, 0.8]
        .iter()
        .flat_map(|&z| [[-0.6, -0.5, z], [0.6, -0.5, z], [0.0, 0.54, z]])
        .collect();
    solid(&points, 50.0, 20.0)
}

pub(super) fn pyramid() -> String {
    let points = [
        [-0.5, 0.0, -0.5],
        [0.5, 0.0, -0.5],
        [0.5, 0.0, 0.5],
        [-0.5, 0.0, 0.5],
        [0.0, 0.95, 0.0],
    ];
    solid(&points, 30.0, 15.0)
}

pub(super) fn tetrahedron() -> String {
    let points: Vec<Point> = (0..3)
        .map(|i| f64::from(i) * 2.0 * PI / 3.0)
        .map(|a| [a.sin(), 0.0, a.cos()])
        .chain([[0.0, 2.0_f64.sqrt(), 0.0]])
        .collect();
    solid(&points, 20.0, 10.0)
}

pub(super) fn octahedron() -> String {
    let points = [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ];
    solid(&points, 15.0, 10.0)
}

/// Ten kites, as the die of ten sides.
pub(super) fn decahedron() -> String {
    // So far from the middle, the four corners of a kite are on a plane.
    let off = (1.0 - (PI / 5.0).cos()) / (1.0 + (PI / 5.0).cos());
    let mut points: Vec<Point> = (0..10)
        .map(|i| {
            let a = f64::from(i) * PI / 5.0;
            [a.sin(), if i % 2 == 0 { off } else { -off }, a.cos()]
        })
        .collect();
    points.extend([[0.0, 1.0, 0.0], [0.0, -1.0, 0.0]]);
    solid(&points, 0.0, 0.0)
}

/// The three ways to put two sizes and their signs on the axes.
fn turned_rectangles(a: f64, b: f64) -> Vec<Point> {
    [(a, b), (a, -b), (-a, b), (-a, -b)]
        .iter()
        .flat_map(|&(a, b)| [[0.0, a, b], [a, b, 0.0], [b, 0.0, a]])
        .collect()
}

pub(super) fn dodecahedron() -> String {
    let mut points = corners(2.0, 2.0, 2.0);
    points.extend(turned_rectangles(1.0 / GOLDEN, GOLDEN));
    solid(&points, 0.0, -31.7)
}

pub(super) fn icosahedron() -> String {
    solid(&turned_rectangles(1.0, GOLDEN), 0.0, 69.1)
}

/// Half an ellipse from where the path is to the other side, by its lower
/// half or its upper one, and to the right or to the left.
fn half_ellipse(cx: f64, cy: f64, rx: f64, ry: f64) -> String {
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    let points = [
        (cx - rx, cy + ky),
        (cx - kx, cy + ry),
        (cx, cy + ry),
        (cx + kx, cy + ry),
        (cx + rx, cy + ky),
        (cx + rx, cy),
    ];
    let n = |(x, y): (f64, f64)| format!("{} {}", number(x), number(y));
    let p = points.map(n);
    format!("C {} {} {} C {} {} {}", p[0], p[1], p[2], p[3], p[4], p[5])
}

/// A round solid: its top, unless it ends in a point, and its side.
fn round_solid(top: f64) -> String {
    let (foot, flat) = (36.0, 0.32);
    let bottom = 100.0 - foot * flat;
    let start = 50.0 - foot;
    if top == 0.0 {
        return format!("M 50 0 L {} {} {} Z", number(start), number(bottom), {
            half_ellipse(50.0, bottom, foot, foot * flat)
        });
    }
    let height = top * flat;
    let lid = format!(
        "M {} {} {} {} Z",
        number(50.0 - top),
        number(height),
        half_ellipse(50.0, height, top, height),
        half_ellipse(50.0, height, -top, -height),
    );
    // The edge of the side follows that of the lid, under the gap.
    let edge = height + GAP;
    format!(
        "{lid} M {} {} L {} {} {} L {} {} {} Z",
        number(50.0 - top),
        number(edge),
        number(start),
        number(bottom),
        half_ellipse(50.0, bottom, foot, foot * flat),
        number(50.0 + top),
        number(edge),
        half_ellipse(50.0, edge, -top, height),
    )
}

pub(super) fn cylinder() -> String {
    round_solid(36.0)
}

pub(super) fn cone() -> String {
    round_solid(0.0)
}

pub(super) fn truncated_cone() -> String {
    round_solid(20.0)
}

/// The outline of equal circles in a round, `middle` from the center,
/// that are wide enough to meet.
fn lobes(count: u32, middle: f64, radius: f64) -> String {
    let half = PI / f64::from(count);
    let meet = middle * half.cos() + (radius.powi(2) - (middle * half.sin()).powi(2)).sqrt();
    let open = (meet * half.sin()).atan2(meet * half.cos() - middle);
    // Four curves make the arc of a circle.
    let step = open / 2.0;
    let pull = radius * 4.0 / 3.0 * (step / 4.0).tan();
    let mut path = String::new();
    for i in 0..count {
        let lobe = 2.0 * half * f64::from(i) - PI / 2.0;
        let (cx, cy) = (50.0 + middle * lobe.cos(), 50.0 + middle * lobe.sin());
        // A point of the circle, or the handle that is `off` along it.
        let point = |a: f64, off: f64| {
            let x = cx + radius * a.cos() - off * a.sin();
            let y = cy + radius * a.sin() + off * a.cos();
            format!("{} {}", number(x), number(y))
        };
        if i == 0 {
            path.push_str(&format!("M {}", point(lobe - open, 0.0)));
        }
        for part in 0..4 {
            let from = lobe - open + f64::from(part) * step;
            let to = from + step;
            path.push_str(&format!(
                " C {} {} {}",
                point(from, pull),
                point(to, -pull),
                point(to, 0.0)
            ));
        }
    }
    path + " Z"
}

pub(super) fn quatrefoil() -> String {
    lobes(4, 26.0, 24.0)
}

pub(super) fn trefoil() -> String {
    lobes(3, 25.0, 24.0)
}

pub(super) fn scalloped_circle() -> String {
    format!(
        "{} {} {}",
        lobes(16, 41.5, 8.5),
        circle(50.0, 50.0, 37.0, true),
        circle(50.0, 50.0, 33.0, false)
    )
}

/// Beads around a ring.
pub(super) fn beaded_ring() -> String {
    let mut path = format!(
        "{} {}",
        circle(50.0, 50.0, 39.0, false),
        circle(50.0, 50.0, 34.0, true)
    );
    for i in 0..24 {
        let (x, y) = polar(45.5, f64::from(i) * 15.0);
        path.push(' ');
        path.push_str(&circle(x, y, 4.5, false));
    }
    path
}

/// A leaf between two points, as wide on each side as `width` of its
/// length.
fn leaf((ax, ay): (f64, f64), (bx, by): (f64, f64), width: f64) -> String {
    let (dx, dy) = (bx - ax, by - ay);
    let handle = |along: f64, side: f64| {
        format!(
            "{} {}",
            number(ax + dx * along + dy * side),
            number(ay + dy * along - dx * side)
        )
    };
    let (a, b) = (handle(0.0, 0.0), handle(1.0, 0.0));
    // A handle reaches farther than the curve that it pulls.
    let side = width / 0.75;
    format!(
        "M {a} C {} {} {b} C {} {} {a} Z",
        handle(0.25, side),
        handle(0.75, side),
        handle(0.75, -side),
        handle(0.25, -side)
    )
}

pub(super) fn petals() -> String {
    let mut path = circle(50.0, 50.0, 8.0, false);
    for i in 0..8 {
        let a = f64::from(i) * 45.0 - 90.0;
        path.push(' ');
        path.push_str(&leaf(polar(12.0, a), polar(50.0, a), 0.17));
    }
    path
}

/// The leaves of a branch that goes up the left side of a circle, with
/// one at its end; `mirrored` is the branch of the right side.
fn branch(mirrored: bool) -> String {
    let place = |(x, y): (f64, f64)| (if mirrored { 100.0 - x } else { x }, y);
    let mut leaves = Vec::new();
    for i in 0..6 {
        let a = 110.0 + f64::from(i) * 21.0;
        for (off, turn) in [(49.0, 26.0), (29.0, 20.0)] {
            leaves.push(leaf(
                place(polar(40.0, a)),
                place(polar(off, a + turn)),
                0.2,
            ));
        }
    }
    leaves.push(leaf(
        place(polar(40.0, 236.0)),
        place(polar(41.0, 262.0)),
        0.2,
    ));
    leaves.join(" ")
}

pub(super) fn laurel_branch() -> String {
    branch(false)
}

pub(super) fn laurel_wreath() -> String {
    format!("{} {}", branch(false), branch(true))
}

/// A ribbon with two ends that go behind it.
pub(super) fn banner() -> String {
    let end = |x: fn(f64) -> f64| {
        polygon([
            (x(0.0), 14.0),
            (x(17.0), 14.0),
            (x(17.0), 33.0),
            (x(28.0), 33.0),
            (x(28.0), 42.0),
            (x(0.0), 42.0),
            (x(9.0), 28.0),
        ])
    };
    format!(
        "{} {} {}",
        polygon([(20.0, 0.0), (80.0, 0.0), (80.0, 30.0), (20.0, 30.0)]),
        end(|x| x),
        end(|x| 100.0 - x)
    )
}

/// A box whose corners are cut by circles, `inset` within another.
fn notched(inset: f64, corner: f64, hole: bool) -> String {
    let (x0, y0, x1, y1) = (inset, inset, 100.0 - inset, 64.0 - inset);
    // Drawn from the other side, a box goes the other way around.
    let point = |x: f64, y: f64| {
        let x = if hole { 100.0 - x } else { x };
        format!("{} {}", number(x), number(y))
    };
    let mut path = String::new();
    for (i, (x, y, sx, sy)) in [
        (x1, y0, -corner, corner),
        (x1, y1, -corner, -corner),
        (x0, y1, corner, -corner),
        (x0, y0, corner, corner),
    ]
    .into_iter()
    .enumerate()
    {
        let mut arc = [
            point(x + sx, y),
            point(x + sx, y + sy * KAPPA),
            point(x + sx * KAPPA, y + sy),
            point(x, y + sy),
        ];
        if i % 2 == 1 {
            arc.reverse();
        }
        let [from, a, b, to] = arc;
        let verb = if i == 0 { "M" } else { " L" };
        path.push_str(&format!("{verb} {from} C {a} {b} {to}"));
    }
    path + " Z"
}

pub(super) fn plaque() -> String {
    format!(
        "{} {} {}",
        notched(0.0, 14.0, false),
        notched(4.0, 14.0, true),
        notched(7.0, 14.0, false)
    )
}

/// Two lines that end in a point, on the sides of the middle.
fn tapered(gap: f64) -> String {
    let line =
        |x: fn(f64) -> f64| polygon([(x(0.0), 10.0), (x(50.0 - gap), 8.6), (x(50.0 - gap), 11.4)]);
    format!("{} {}", line(|x| x), line(|x| 100.0 - x))
}

pub(super) fn diamond_divider() -> String {
    let diamond = |x: f64, side: f64| {
        polygon([
            (x - side, 10.0),
            (x, 10.0 - side),
            (x + side, 10.0),
            (x, 10.0 + side),
        ])
    };
    format!(
        "{} {} {} {}",
        tapered(19.0),
        diamond(50.0, 8.0),
        diamond(37.0, 3.5),
        diamond(63.0, 3.5)
    )
}

pub(super) fn dotted_divider() -> String {
    format!(
        "{} {} {} {}",
        tapered(19.0),
        circle(50.0, 10.0, 5.0, false),
        circle(38.0, 10.0, 3.0, false),
        circle(62.0, 10.0, 3.0, false)
    )
}

/// The ornament of the top left corner of a page: two lines and leaves.
pub(super) fn corner_ornament() -> String {
    format!(
        "{} {} {} {} {} {}",
        polygon([
            (0.0, 0.0),
            (100.0, 0.0),
            (94.0, 4.0),
            (4.0, 4.0),
            (4.0, 94.0),
            (0.0, 100.0)
        ]),
        leaf((11.0, 11.0), (44.0, 44.0), 0.2),
        leaf((22.0, 11.0), (59.0, 14.0), 0.14),
        leaf((11.0, 22.0), (14.0, 59.0), 0.14),
        circle(69.0, 13.0, 4.0, false),
        circle(13.0, 69.0, 4.0, false)
    )
}

pub(super) fn interlaced_rings() -> String {
    let ring =
        |x: f64, y: f64| format!("{} {}", circle(x, y, 28.0, false), circle(x, y, 22.0, true));
    format!(
        "{} {} {}",
        ring(28.0, 28.0),
        ring(60.0, 28.0),
        ring(44.0, 56.0)
    )
}

/// A star of eight points, each split in a light and a dark half.
pub(super) fn compass_rose() -> String {
    let points = (0..8).map(|i| {
        let a = f64::from(i) * 45.0 - 90.0;
        let (long, near) = if i % 2 == 0 {
            (50.0, 13.0)
        } else {
            (32.0, 13.0)
        };
        polygon([polar(1.5, a + 22.5), polar(long, a), polar(near, a + 22.5)])
    });
    points.collect::<Vec<_>>().join(" ")
}

pub(super) fn sunburst() -> String {
    let rays = (0..24).map(|i| {
        let a = f64::from(i) * 15.0;
        let long = if i % 2 == 0 { 50.0 } else { 42.0 };
        polygon([
            polar(16.0, a - 3.5),
            polar(long, a - 2.5),
            polar(long, a + 2.5),
            polar(16.0, a + 3.5),
        ])
    });
    rays.collect::<Vec<_>>().join(" ")
}
