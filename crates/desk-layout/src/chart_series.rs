// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where the parts of a chart are: the one under the pointer, and the
//! outline of the one chosen (B-123).

use desk_model::chart::{Element, Mark, PathOp};

use crate::ChartLayout;
use crate::objects::distance_to_segment;

type Point = (f32, f32);

/// A shape that shows a series, a slice, or a line that a click chooses.
struct Drawn {
    element: Element,
    /// Its sides, with its curves as short lines.
    sides: Vec<(Point, Point)>,
    /// Whether it is a surface, and not a line.
    filled: bool,
    /// Half the width of its line.
    half: f32,
}

impl Drawn {
    /// What a mark shows of a part, if it does and is in sight.
    fn of(mark: &Mark) -> Option<Self> {
        let Mark::Shape {
            path,
            fill,
            stroke,
            element: Some(element),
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
            element: *element,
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

/// Where a label is drawn, with all its lines.
struct Written {
    element: Element,
    /// The point that it is turned around, and how much, counterclockwise.
    at: Point,
    angle: f32,
    /// Its left, top, right and bottom from there, before it is turned.
    sides: [f32; 4],
}

impl Written {
    /// Whether a point of the chart is in it.
    fn within(&self, (x, y): Point) -> bool {
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let (dx, dy) = (x - self.at.0, y - self.at.1);
        let (x, y) = (dx * cos - dy * sin, dx * sin + dy * cos);
        let [left, top, right, bottom] = self.sides;
        (left..=right).contains(&x) && (top..=bottom).contains(&y)
    }

    fn corners(&self) -> [Point; 4] {
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let [left, top, right, bottom] = self.sides;
        [(left, top), (right, top), (right, bottom), (left, bottom)]
            .map(|(x, y)| (self.at.0 + x * cos + y * sin, self.at.1 - x * sin + y * cos))
    }
}

impl ChartLayout {
    /// The labels that are of a part of the chart.
    fn written(&self) -> Vec<Written> {
        let texts = self.drawing.marks.iter().filter_map(|mark| match mark {
            Mark::Text { element, line, .. } => Some((*element, *line)),
            _ => None,
        });
        let mut all: Vec<Written> = Vec::new();
        for ((element, line), label) in texts.zip(&self.labels) {
            let Some(element) = element else { continue };
            let (left, top, w, h) = label.frame;
            let sides = [left, top, left + w, top + h];
            match all.last_mut().filter(|_| line > 0) {
                // The lines of a label are level, one under the other.
                Some(first) => {
                    let (dx, dy) = (label.at.0 - first.at.0, label.at.1 - first.at.1);
                    let own = &mut first.sides;
                    *own = [
                        own[0].min(sides[0] + dx),
                        own[1].min(sides[1] + dy),
                        own[2].max(sides[2] + dx),
                        own[3].max(sides[3] + dy),
                    ];
                }
                None => all.push(Written {
                    element,
                    at: label.at,
                    angle: label.angle,
                    sides,
                }),
            }
        }
        all
    }

    /// The part at a point of the frame: the one in front when others are
    /// there too. The point can be as far as `reach` from a series or a line.
    pub fn element_at(&self, x: f32, y: f32, reach: f32) -> Option<Element> {
        // The legend lies over the plot, and the labels over the series.
        let legend = self.drawing.legend.filter(|(left, top, w, h)| {
            (*left..=left + w).contains(&x) && (*top..=top + h).contains(&y)
        });
        if legend.is_some() {
            return Some(Element::Legend);
        }
        let mut labels = self.written().into_iter().rev();
        let label = labels.find(|label| label.within((x, y)));
        label.map(|label| label.element).or_else(|| {
            let front = self.drawing.marks.iter().rev();
            let mut front = front.filter_map(Drawn::of);
            let drawn = front.find(|drawn| drawn.is_at((x, y), reach))?;
            Some(drawn.element)
        })
    }

    /// The corners of the legend, or those of each label of a part, from the
    /// top left one and clockwise.
    pub fn boxes(&self, element: Element) -> Vec<[(f32, f32); 4]> {
        if element == Element::Legend {
            let legend = self.drawing.legend.into_iter();
            return legend
                .map(|(x, y, w, h)| [(x, y), (x + w, y), (x + w, y + h), (x, y + h)])
                .collect();
        }
        let labels = self.written().into_iter();
        let own = labels.filter(|label| label.element == element);
        own.map(|label| label.corners()).collect()
    }

    /// The points around each shape that shows a part, or along its line, and
    /// whether they go around.
    pub fn outlines(&self, element: Element) -> Vec<(Vec<Point>, bool)> {
        let own = self.drawing.marks.iter().filter_map(Drawn::of);
        own.filter(|drawn| drawn.element == element)
            .map(|drawn| {
                let end = drawn.sides.last().filter(|_| !drawn.filled);
                let points = drawn.sides.iter().map(|side| side.0);
                (points.chain(end.map(|side| side.1)).collect(), drawn.filled)
            })
            .collect()
    }
}
