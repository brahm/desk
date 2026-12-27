// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The paths of SVG, which ODF and iWork draw shapes with, as shapes of the
//! model.

use desk_model::{POLYGON_SCALE, Shape};

/// A piece of a path: a command or a number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PathToken {
    Command(char),
    Number(f64),
}

/// The commands and the numbers of a path. A sign or a second point starts
/// another number, and nothing has to stand between a number and a command:
/// `M0 0L10-5.5.5Z` is `M 0 0 L 10 -5.5 .5 Z`. None when there is anything
/// else in it, such as an equation.
pub(super) fn path_tokens(path: &str) -> Option<Vec<PathToken>> {
    let bytes = path.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while let Some(&byte) = bytes.get(i) {
        match byte {
            b',' => i += 1,
            _ if byte.is_ascii_whitespace() => i += 1,
            _ if byte.is_ascii_alphabetic() => {
                tokens.push(PathToken::Command(char::from(byte)));
                i += 1;
            }
            _ => {
                let start = i;
                let digits = |mut i: usize| {
                    while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                        i += 1;
                    }
                    i
                };
                let sign = |i: usize| i + usize::from(matches!(bytes.get(i), Some(b'+' | b'-')));
                i = digits(sign(i));
                if bytes.get(i) == Some(&b'.') {
                    i = digits(i + 1);
                }
                if matches!(bytes.get(i), Some(b'e' | b'E')) {
                    let power = sign(i + 1);
                    // An `e` with no digits is no power.
                    if digits(power) > power {
                        i = digits(power);
                    }
                }
                let number: f64 = path.get(start..i)?.parse().ok()?;
                if !number.is_finite() {
                    return None;
                }
                tokens.push(PathToken::Number(number));
            }
        }
    }
    Some(tokens)
}

/// A shape drawn with the pen from a `draw:enhanced-path` in the units
/// of its view box, or none when the path is not one of plain numbers in
/// `M`, `L`, `C` and `Z`, or has fewer than two points (OBJ-09).
pub(crate) fn path_shape(path: &str, view_box: Option<(f64, f64, f64, f64)>) -> Option<Shape> {
    let tokens = path_tokens(path)?;
    let mut flat: Vec<(char, Vec<f64>)> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let PathToken::Command(command) = tokens[i] else {
            return None;
        };
        i += 1;
        let count = match command {
            'M' | 'L' => 2,
            'C' => 6,
            'Z' | 'N' | 'F' | 'S' => 0,
            _ => return None,
        };
        // A command repeats while numbers follow it.
        loop {
            let values: Vec<f64> = tokens
                .get(i..i + count)?
                .iter()
                .map(|token| match token {
                    PathToken::Number(number) => Some(*number),
                    PathToken::Command(_) => None,
                })
                .collect::<Option<_>>()?;
            i += count;
            flat.push((command, values));
            if count == 0 || !matches!(tokens.get(i), Some(PathToken::Number(_))) {
                break;
            }
        }
    }
    // The view box, or the box of the points.
    let all = || {
        flat.iter()
            .flat_map(|(_, v)| v.as_chunks::<2>().0.iter().copied())
    };
    let (x0, y0, w, h) = view_box.unwrap_or_else(|| {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for [x, y] in all() {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        (x0, y0, x1 - x0, y1 - y0)
    });
    let scale = f64::from(POLYGON_SCALE);
    let at = |x: f64, y: f64| {
        let part = |v: f64, origin: f64, size: f64| {
            if size > 0.0 {
                ((v - origin) / size * scale).round() as i32
            } else {
                0
            }
        };
        (part(x, x0, w), part(y, y0, h))
    };
    // Each part, with whether it is closed.
    let mut parts: Vec<(Vec<desk_model::PathPoint>, bool)> = vec![(Vec::new(), false)];
    for (command, v) in &flat {
        // A part drawn on after it closed starts again where it started.
        if *command != 'M'
            && *command != 'Z'
            && let Some((points, true)) = parts.last()
        {
            let start = points
                .first()
                .map(|p| desk_model::PathPoint::corner(p.at.0, p.at.1));
            parts.push((start.into_iter().collect(), false));
        }
        if parts.len() > desk_model::MAX_SHAPE_PARTS {
            break;
        }
        let (points, closed) = parts.last_mut()?;
        match command {
            'M' if !points.is_empty() => {
                // Another part starts (W113).
                let (x, y) = at(v[0], v[1]);
                parts.push((vec![desk_model::PathPoint::corner(x, y)], false));
            }
            'M' | 'L' => {
                let (x, y) = at(v[0], v[1]);
                points.push(desk_model::PathPoint::corner(x, y));
            }
            'C' => {
                // A handle on its point is no handle: a corner.
                let handle = |p: (i32, i32), of: (i32, i32)| (p != of).then_some(p);
                let last = points.last_mut()?;
                last.after = handle(at(v[0], v[1]), last.at);
                let to = at(v[4], v[5]);
                points.push(desk_model::PathPoint {
                    at: to,
                    before: handle(at(v[2], v[3]), to),
                    after: None,
                });
            }
            'Z' => *closed = true,
            _ => {}
        }
    }
    for (points, closed) in &mut parts {
        // A closed path that ends where it starts ends on its first point.
        if *closed
            && points.len() > 1
            && points.first().map(|p| p.at) == points.last().map(|p| p.at)
        {
            let last = points.pop()?;
            if let Some(first) = points.first_mut() {
                first.before = last.before;
            }
        }
    }
    parts.retain(|(points, _)| points.len() >= 2);
    // One part is a shape drawn with the pen.
    if parts.len() > 1 {
        return Some(Shape::Compound(
            parts
                .into_iter()
                .take(desk_model::MAX_SHAPE_PARTS)
                .map(|(points, closed)| desk_model::PathPart {
                    points: points.into(),
                    closed,
                })
                .collect(),
        ));
    }
    let (points, closed) = parts.into_iter().next()?;
    Some(Shape::Path {
        points: points.into(),
        closed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w113_the_parts_of_a_path_are_read_each_from_its_start() {
        let ring = path_shape(
            "M 0 0 L 100 0 L 100 100 L 0 100 Z M 25 25 L 25 75 L 75 75 L 75 25 Z",
            Some((0.0, 0.0, 100.0, 100.0)),
        );
        assert!(matches!(ring, Some(Shape::Compound(parts)) if parts.len() == 2));
        // Drawn on after it closes, a part starts again where it started.
        let Some(Shape::Compound(parts)) = path_shape(
            "M 0 0 L 100 0 L 100 100 Z L 50 0 L 0 50 Z",
            Some((0.0, 0.0, 100.0, 100.0)),
        ) else {
            panic!("two parts");
        };
        assert_eq!(parts[1].points[0].at, (0, 0));
        assert_eq!(parts[1].points.len(), 3);
        // A part may be open, as a path that was split has them.
        let Some(Shape::Compound(parts)) = path_shape(
            "M 0 0 L 100 0 M 0 100 L 100 100 L 50 50 Z",
            Some((0.0, 0.0, 100.0, 100.0)),
        ) else {
            panic!("an open part and a closed one");
        };
        assert_eq!(
            parts.iter().map(|p| p.closed).collect::<Vec<_>>(),
            [false, true]
        );
    }

    #[test]
    fn b216_the_numbers_of_a_path_need_no_blank_between_them() {
        let view = Some((-10.0, -10.0, 20.0, 20.0));
        let read = |path: &str| path_shape(path, view);
        let spaced = read("M -10 -5 L 5 -5 C 6 -4 7.5 .5 1e1 10 L -10 10 Z N");
        assert!(matches!(&spaced, Some(Shape::Path { points, closed: true }) if points.len() == 4));
        for glued in [
            "M-10-5L5-5C6-4 7.5.5 1e1 10L-10 10ZN",
            "M-10,-5L+5,-5C6,-4,7.5,.5,1E+1,10L-10,10Z",
        ] {
            assert_eq!(read(glued), spaced, "{glued}");
        }
        for bad in [
            "M 0 0 L ?f0 1",
            "M 0 0 L 1",
            "M 0 0 L 1e999 0",
            "0 0",
            "M 0 0 L 1 é",
        ] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }
}
