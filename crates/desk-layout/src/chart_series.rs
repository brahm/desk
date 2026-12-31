// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where the series of a chart are: the one under the pointer, and the
//! outline of the one chosen (B-123).

use desk_model::chart::{Mark, PathOp};

use crate::ChartLayout;
use crate::objects::distance_to_segment;

type Point = (f32, f32);

/// A shape that shows a series, or a slice.
struct Drawn {
    series: usize,
    /// Its sides, with its curves as short lines.
    sides: Vec<(Point, Point)>,
    /// Whether it is a surface, and not a line.
    filled: bool,
    /// Half the width of its line.
    half: f32,
}

impl Drawn {
    /// What a mark shows of a series, if it does and is in sight.
    fn of(mark: &Mark) -> Option<Self> {
        let Mark::Shape {
            path,
            fill,
            stroke,
            series: Some(series),
            ..
        } = mark
        else {
            return None;
        };
        let half = stroke.as_ref().map(|(width, ..)| width / 2.0);
        if fill.is_none() && half.is_none() {
            return None;
        }
        let point = |x: f32, y: f32| (f64::from(x), f64::from(y));
        let path: Vec<_> = path.iter().map(|step| step.moved(point)).collect();
        let near = |(x, y): (f64, f64)| (x as f32, y as f32);
        let sides = desk_model::flattened(&path).into_iter();
        Some(Self {
            series: *series,
            sides: sides.map(|(a, b)| (near(a), near(b))).collect(),
            filled: fill.is_some() || path.last() == Some(&PathOp::Close),
            half: half.unwrap_or_default(),
        })
    }

    fn is_at(&self, (x, y): Point, reach: f32) -> bool {
        // A line to the right of a point in a surface crosses an odd number
        // of its sides.
        let crossed = self.sides.iter().filter(|((ax, ay), (bx, by))| {
            (*ay > y) != (*by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax
        });
        let reach = reach.max(self.half);
        self.filled && crossed.count() % 2 == 1
            || (self.sides.iter()).any(|(a, b)| distance_to_segment((x, y), *a, *b) <= reach)
    }
}

impl ChartLayout {
    /// The series, or the slice, at a point of the frame: the one in front
    /// when others are there too. The point can be as far as `reach` from it.
    pub fn series_at(&self, x: f32, y: f32, reach: f32) -> Option<usize> {
        let front = self.drawing.marks.iter().rev();
        front
            .filter_map(Drawn::of)
            .find(|drawn| drawn.is_at((x, y), reach))
            .map(|drawn| drawn.series)
    }

    /// The points around each shape that shows a series, or along its line,
    /// and whether they go around.
    pub fn outlines(&self, series: usize) -> Vec<(Vec<Point>, bool)> {
        let own = self.drawing.marks.iter().filter_map(Drawn::of);
        own.filter(|drawn| drawn.series == series)
            .map(|drawn| {
                let end = drawn.sides.last().filter(|_| !drawn.filled);
                let points = drawn.sides.iter().map(|side| side.0);
                (points.chain(end.map(|side| side.1)).collect(), drawn.filled)
            })
            .collect()
    }
}
