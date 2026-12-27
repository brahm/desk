// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The shapes of the model that ODF draws by a path, and connection lines.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use desk_model::{
    ConnectionKind, Document, Frame, Length, NodeId, Object, ObjectKind, POLYGON_SCALE, Shape,
};
use desk_odf as odf;

use crate::odt::formats::length;
use crate::paths::{PathToken, path_tokens};

/// A shape of Desk that ODF has no element for, as a custom shape that
/// other programs draw by its path, with its settings for Desk (OBJ-11).
pub(super) fn parametric_shape(shape: &Shape, w: f64, h: f64) -> odf::DrawKind {
    use desk_model::PathSegment;
    // The path in the unit of the frame, so that its points come back on
    // the same place however many times the file is saved.
    let n = |v: f64| format!("{}", (v * 1000.0).round() as i64);
    let path: Vec<String> = shape
        .outline(w, h)
        .into_iter()
        .map(|segment| match segment {
            PathSegment::Move(x, y) => format!("M {} {}", n(x), n(y)),
            PathSegment::Line(x, y) => format!("L {} {}", n(x), n(y)),
            PathSegment::Curve(ax, ay, bx, by, cx, cy) => format!(
                "C {} {} {} {} {} {}",
                n(ax),
                n(ay),
                n(bx),
                n(by),
                n(cx),
                n(cy)
            ),
            PathSegment::Close => "Z".to_owned(),
        })
        .chain(["N".to_owned()])
        .collect();
    let settings = match *shape {
        Shape::Star { points, inner } => format!("star {points} {inner}"),
        Shape::RegularPolygon { sides } => format!("polygon {sides}"),
        Shape::Arrow { double, head, tail } => {
            format!(
                "{} {head} {tail}",
                if double { "double-arrow" } else { "arrow" }
            )
        }
        Shape::Balloon {
            radius,
            body: (left, top, right, bottom),
            tip: (x, y),
            base,
        } => {
            let radius = radius.to_pt();
            format!("balloon {radius} {left} {top} {right} {bottom} {x} {y} {base}")
        }
        Shape::Path { closed, .. } => {
            format!("path {}", if closed { "closed" } else { "open" })
        }
        // docs/odf-extensions.md: desk:shape (W113).
        Shape::Compound(_) => "path compound".to_owned(),
        _ => String::new(),
    };
    odf::DrawKind::CustomShape {
        shape: "non-primitive".into(),
        view_box: Some((0.0, 0.0, (w * 1000.0).round(), (h * 1000.0).round())),
        path: Some(path.join(" ")),
        desk_shape: Some(settings),
    }
}

/// The shape that `desk:shape` gives, or none when it is not one.
pub(super) fn desk_shape_of(settings: &str) -> Option<Shape> {
    let mut words = settings.split_whitespace();
    let kind = words.next()?;
    let numbers: Vec<f64> = words.map(str::parse).collect::<Result<_, _>>().ok()?;
    let count = |v: f64| v.clamp(3.0, f64::from(desk_model::MAX_SHAPE_SIDES)) as u8;
    let part = |v: f64| v.clamp(0.0, f64::from(POLYGON_SCALE)) as u16;
    let balloon =
        |radius: f64, [left, top, right, bottom]: [f64; 4], tip: (f64, f64), base| Shape::Balloon {
            radius: Length::from_pt(radius.clamp(0.0, 10_000.0)),
            body: (part(left), part(top), part(right), part(bottom)),
            tip: (part(tip.0), part(tip.1)),
            base: part(base),
        };
    Some(match (kind, &numbers[..]) {
        ("star", &[points, inner]) => Shape::Star {
            points: count(points),
            inner: part(inner),
        },
        ("polygon", &[sides]) => Shape::RegularPolygon {
            sides: count(sides),
        },
        ("arrow" | "double-arrow", &[head, tail]) => Shape::Arrow {
            double: kind == "double-arrow",
            head: part(head),
            tail: part(tail),
        },
        // As Desk wrote it before B-114: the tail below, a sixth of the
        // width wide.
        ("balloon", &[radius, bottom, x]) => balloon(
            radius,
            [0.0, 0.0, f64::from(POLYGON_SCALE), bottom],
            (x, f64::from(POLYGON_SCALE)),
            1_667.0,
        ),
        ("balloon", &[radius, left, top, right, bottom, x, y, base]) => {
            balloon(radius, [left, top, right, bottom], (x, y), base)
        }
        _ => return None,
    })
}

/// A predefined shape of other programs, as near as Desk has one.
pub(super) fn custom_shape(shape: &str) -> Shape {
    let s = POLYGON_SCALE;
    let polygon = |points: &[(i32, i32)]| Shape::Polygon(Arc::from(points));
    match shape {
        "ellipse" | "circle" => Shape::Ellipse,
        "round-rectangle" | "round-square" => Shape::RoundedRectangle {
            radius: Length::from_points(9),
        },
        "isosceles-triangle" => Shape::triangle(),
        "star4" | "star5" | "star6" | "star8" | "star12" | "star24" => Shape::Star {
            points: shape[4..].parse().unwrap_or(5),
            inner: if shape == "star5" { 3_820 } else { 5_000 },
        },
        "octagon" => Shape::RegularPolygon { sides: 8 },
        "right-arrow" => Shape::arrow(false),
        "left-right-arrow" => Shape::arrow(true),
        "round-rectangular-callout" => Shape::balloon(true),
        "rectangular-callout" => Shape::balloon(false),
        "right-triangle" => polygon(&[(0, 0), (s, s), (0, s)]),
        "diamond" => polygon(&[(s / 2, 0), (s, s / 2), (s / 2, s), (0, s / 2)]),
        "pentagon" => polygon(&[(s / 2, 0), (s, 3_820), (8_090, s), (1_910, s), (0, 3_820)]),
        "hexagon" => polygon(&[
            (2_500, 0),
            (7_500, 0),
            (s, s / 2),
            (7_500, s),
            (2_500, s),
            (0, s / 2),
        ]),
        _ => Shape::Rectangle,
    }
}

/// The line of a connector, as it joins nothing yet, with its frame, or
/// none for another object.
pub(super) fn connector_line(object: &odf::DrawObject) -> Option<(Frame, desk_model::Connection)> {
    let odf::DrawKind::Connector {
        x1,
        y1,
        x2,
        y2,
        line_type,
        bend,
        slide,
        offsets,
        path,
        ..
    } = &object.kind
    else {
        return None;
    };
    let (from, to) = ((x1.0, y1.0), (x2.0, y2.0));
    let mut line = desk_model::Connection {
        bend: bend.map_or(Length::ZERO, length),
        slide: slide.map_or(Length::ZERO, length),
        start_offset: offsets[0].map_or(Length::ZERO, length).max(Length::ZERO),
        end_offset: offsets[1].map_or(Length::ZERO, length).max(Length::ZERO),
        ..desk_model::Connection::default()
    };
    match line_type.as_deref() {
        Some("curve") => line.kind = ConnectionKind::Curved,
        // What ODF takes a connector for when it says no type.
        None | Some("standard") => {
            let turn = path.as_deref().and_then(|p| corner_turn(p, from, to));
            line = match turn {
                Some((down, Turns::Three(pulled))) => desk_model::Connection {
                    kind: ConnectionKind::Corner { down },
                    bend: bend.map_or(Length::from_pt(pulled), length),
                    ..line
                },
                Some((down, Turns::Four(first, last))) => desk_model::Connection {
                    kind: ConnectionKind::Corner { down },
                    outs: Some((Length::from_pt(first), Length::from_pt(last))),
                    ..line
                },
                None => line.of_kind(ConnectionKind::Corner { down: false }, from, to),
            };
        }
        _ => (line.bend, line.slide) = (Length::ZERO, Length::ZERO),
    }
    Some(line.between(from, to))
}

/// Where the path of a connector with corners turns, in points to the right
/// or down the page.
enum Turns {
    /// How far from halfway between its ends it turns for the first time.
    Three(f64),
    /// Of a path in four pieces, how far from its start it turns for the
    /// first time, and from its end for the last one.
    Four(f64, f64),
}

/// Whether the path of a connector with corners leaves its start going down
/// the page, and where it turns. None for a path of anything but straight
/// pieces.
fn corner_turn(path: &str, from: (f64, f64), to: (f64, f64)) -> Option<(bool, Turns)> {
    let mut tokens = path_tokens(path)?.into_iter().peekable();
    let mut points: Vec<(f64, f64)> = Vec::new();
    while let Some(token) = tokens.next() {
        let PathToken::Command(command) = token else {
            return None;
        };
        while let Some(PathToken::Number(first)) = tokens.peek().copied() {
            tokens.next();
            let (x, y) = points.last().copied().unwrap_or_default();
            let (dx, dy) = if command.is_ascii_lowercase() {
                (x, y)
            } else {
                (0.0, 0.0)
            };
            points.push(match command.to_ascii_uppercase() {
                'H' => (dx + first, y),
                'V' => (x, dy + first),
                'M' | 'L' => {
                    let Some(PathToken::Number(second)) = tokens.next() else {
                        return None;
                    };
                    (dx + first, dy + second)
                }
                _ => return None,
            });
        }
    }
    let (&start, &end) = (points.first()?, points.last()?);
    let turn = *points.iter().find(|p| **p != start)?;
    let down = (turn.1 - start.1).abs() > (turn.0 - start.0).abs();
    // The units of the path, by the longer side of it.
    let (width, height) = (end.0 - start.0, end.1 - start.1);
    let unit = if width.abs() > height.abs() {
        (to.0 - from.0) / width
    } else {
        (to.1 - from.1) / height
    };
    points.dedup();
    let along = |(x, y): (f64, f64), down: bool| if down { y } else { x };
    let turns = |at: usize, down| along(points[at], down) == along(points[at + 1], down);
    if points.len() == 5 && turns(0, !down) && turns(1, down) && turns(2, !down) && turns(3, down) {
        let first = (along(turn, down) - along(start, down)) * unit;
        let last = (along(points[3], !down) - along(end, !down)) * unit;
        let finite = first.is_finite() && last.is_finite();
        return finite.then_some((down, Turns::Four(first, last)));
    }
    let halfway = (along(start, down) + along(end, down)) / 2.0;
    let pulled = (along(turn, down) - halfway) * unit;
    // A path is in whole units, a hundredth of a point or of a millimetre
    // long: a turn as near halfway as that is halfway.
    let pulled = if pulled.abs() < 0.03 { 0.0 } else { pulled };
    pulled.is_finite().then_some((down, Turns::Three(pulled)))
}

/// The objects that the connection lines of a document join, which the
/// lines name in its file.
pub(in crate::odt) fn joined(document: &Document) -> HashSet<NodeId> {
    fn ends(objects: &mut dyn Iterator<Item = &Object>, joined: &mut HashSet<NodeId>) {
        for object in objects {
            match &object.kind {
                ObjectKind::Shape(Shape::Connection(line)) => {
                    joined.extend([line.start, line.end].into_iter().flatten());
                }
                ObjectKind::Group(members) => ends(&mut members.iter(), joined),
                _ => {}
            }
        }
    }
    let mut joined = HashSet::new();
    ends(&mut document.objects().iter(), &mut joined);
    joined
}

/// Makes the connectors among some objects join the others that they name
/// by the ids of `shapes`: those of a group, or of a page template.
pub(super) fn join_connectors(
    objects: &mut [(&odf::DrawObject, Object)],
    shapes: &HashMap<&str, NodeId>,
) {
    for (object, built) in objects {
        if let odf::DrawKind::Connector {
            start_shape,
            end_shape,
            ..
        } = &object.kind
            && let ObjectKind::Shape(Shape::Connection(line)) = &mut built.kind
        {
            let own = built.id;
            let end = |name: &Option<String>| {
                let shape = shapes.get(name.as_deref()?).copied();
                shape.filter(|other| *other != own)
            };
            (line.start, line.end) = (end(start_shape), end(end_shape));
        }
    }
}

#[cfg(test)]
mod tests {
    use desk_model::Length;

    use super::*;

    #[test]
    fn b_114_a_balloon_of_an_older_file_keeps_its_tail_below() {
        let balloon = |body, tip, base| Shape::Balloon {
            radius: Length::from_points(8),
            body,
            tip,
            base,
        };
        assert_eq!(
            desk_shape_of("balloon 8 7000 2500"),
            Some(balloon((0, 0, 10_000, 7_000), (2_500, 10_000), 1_667))
        );
        assert_eq!(
            desk_shape_of("balloon 8 0 2000 6000 99999 10000 -5 500"),
            Some(balloon((0, 2_000, 6_000, 10_000), (10_000, 0), 500))
        );
        assert_eq!(desk_shape_of("balloon 8 7000"), None);
        // A body turned inside out still draws.
        let odd = desk_shape_of("balloon 8 9000 9000 10 10 0 0 500").unwrap();
        assert!(!odd.outline(100.0, 100.0).is_empty());
    }
}
