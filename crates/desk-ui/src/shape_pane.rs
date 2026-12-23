// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The settings of a selected shape that Pages changes with its controls:
//! the corners of a rounded rectangle, the points of a star, the sides of
//! a polygon, the head and tail of an arrow and the tail of a balloon
//! (OBJ-11, B-114).

use crate::compact;
use std::cell::Cell;
use std::rc::Rc;

use desk_model::{Balloon, Length, MAX_SHAPE_SIDES, ObjectKind, POLYGON_SCALE, Shape};

use crate::editing::ObjectInfo;
use crate::formatting::EditorOf;
use crate::i18n::tr;

/// What a row sets.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Setting {
    Radius,
    Points,
    Inner,
    Sides,
    Head,
    Tail,
    TailAngle,
    TailLength,
    TailWidth,
}

/// The Shape group of the Inspector.
pub struct ShapeGroup {
    group: compact::Group,
    rows: Vec<(Setting, compact::SpinRow)>,
    updating: Cell<bool>,
}

/// A percent of [`POLYGON_SCALE`].
fn percent(part: u16) -> f64 {
    f64::from(part) * 100.0 / f64::from(POLYGON_SCALE)
}

/// The part of [`POLYGON_SCALE`] of a percent.
fn part(percent: f64) -> u16 {
    (percent.clamp(0.0, 100.0) * f64::from(POLYGON_SCALE) / 100.0).round() as u16
}

/// The settings that a shape has in a frame of `w` by `h` points, with
/// their values in the rows' units.
fn settings(shape: &Shape, w: f64, h: f64) -> Vec<(Setting, f64)> {
    if let Some(balloon) = Balloon::of(shape, w, h) {
        return vec![
            (Setting::Radius, balloon.radius),
            (Setting::TailAngle, balloon.angle()),
            (Setting::TailLength, balloon.length()),
            (Setting::TailWidth, balloon.base),
        ];
    }
    match *shape {
        Shape::RoundedRectangle { radius } => vec![(Setting::Radius, radius.to_pt())],
        Shape::Star { points, inner } => {
            vec![
                (Setting::Points, f64::from(points)),
                (Setting::Inner, percent(inner)),
            ]
        }
        Shape::RegularPolygon { sides } => vec![(Setting::Sides, f64::from(sides))],
        Shape::Arrow { head, tail, .. } => {
            vec![
                (Setting::Head, percent(head)),
                (Setting::Tail, percent(tail)),
            ]
        }
        _ => Vec::new(),
    }
}

/// Changes a setting of a balloon.
fn change_balloon(balloon: &mut Balloon, setting: Setting, value: f64) {
    match setting {
        Setting::Radius => balloon.radius = value,
        Setting::TailAngle => balloon.point_at(value, balloon.length()),
        Setting::TailLength => balloon.point_at(balloon.angle(), value),
        Setting::TailWidth => balloon.base = value,
        _ => {}
    }
}

/// The shape with a setting changed.
fn changed(shape: &Shape, setting: Setting, value: f64) -> Shape {
    let mut shape = shape.clone();
    let count = |v: f64| v.round().clamp(3.0, f64::from(MAX_SHAPE_SIDES)) as u8;
    match (&mut shape, setting) {
        (Shape::RoundedRectangle { radius }, Setting::Radius) => {
            *radius = Length::from_pt(value.max(0.0))
        }
        (Shape::Star { points, .. }, Setting::Points) => *points = count(value),
        (Shape::Star { inner, .. }, Setting::Inner) => *inner = part(value),
        (Shape::RegularPolygon { sides }, Setting::Sides) => *sides = count(value),
        (Shape::Arrow { head, .. }, Setting::Head) => *head = part(value),
        (Shape::Arrow { tail, .. }, Setting::Tail) => *tail = part(value),
        _ => {}
    }
    shape
}

impl ShapeGroup {
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let row = |title: String,
                   unit: Option<(compact::Unit, String)>,
                   min: f64,
                   max: f64,
                   digits: u32| {
            let row = compact::SpinRow::with_range(min, max, 1.0);
            row.set_title(&title);
            if let Some((unit, hint)) = unit {
                row.set_unit(unit, &hint);
            }
            row.set_digits(digits);
            row
        };
        let sides = f64::from(MAX_SHAPE_SIDES);
        let rows = vec![
            (
                Setting::Radius,
                row(
                    tr("Corner Radius"),
                    Some((compact::Unit::Points, tr("Points"))),
                    0.0,
                    1000.0,
                    1,
                ),
            ),
            (Setting::Points, row(tr("Star Points"), None, 3.0, sides, 0)),
            (
                Setting::Inner,
                row(
                    tr("Inner Radius"),
                    Some((compact::Unit::Percent, tr("Percent of the outer radius"))),
                    0.0,
                    100.0,
                    0,
                ),
            ),
            (Setting::Sides, row(tr("Sides"), None, 3.0, sides, 0)),
            (
                Setting::Head,
                row(
                    tr("Arrow Head"),
                    Some((compact::Unit::Percent, tr("Percent of the width"))),
                    0.0,
                    100.0,
                    0,
                ),
            ),
            (
                Setting::Tail,
                row(
                    tr("Arrow Tail"),
                    Some((compact::Unit::Percent, tr("Percent of the height"))),
                    0.0,
                    100.0,
                    0,
                ),
            ),
            (
                Setting::TailAngle,
                row(
                    tr("Tail Angle"),
                    Some((compact::Unit::Degrees, tr("Degrees, counterclockwise"))),
                    0.0,
                    359.0,
                    0,
                ),
            ),
            (
                Setting::TailLength,
                row(
                    tr("Tail Length"),
                    Some((compact::Unit::Points, tr("Points"))),
                    0.0,
                    1000.0,
                    0,
                ),
            ),
            (
                Setting::TailWidth,
                row(
                    tr("Tail Width"),
                    Some((compact::Unit::Points, tr("Points"))),
                    1.0,
                    1000.0,
                    0,
                ),
            ),
        ];
        let group = compact::Group::builder().title(tr("Shape")).build();
        for (_, row) in &rows {
            group.add(row);
        }
        let this = Rc::new(Self {
            group,
            rows,
            updating: Cell::new(false),
        });
        this.show(None);
        for (setting, row) in &this.rows {
            let weak = Rc::downgrade(&this);
            let editor = editor.clone();
            let setting = *setting;
            row.connect_value_notify(move |row| {
                let Some(this) = weak.upgrade() else { return };
                if this.updating.get() {
                    return;
                }
                let value = row.value();
                if let Some(editor) = editor() {
                    let shape = editor.object_info().map(|info| info.object.kind);
                    if let Some(ObjectKind::Shape(Shape::Balloon { .. })) = shape {
                        editor.change_balloon(|b| change_balloon(b, setting, value));
                        return;
                    }
                    editor.set_object("Shape", |object| {
                        if let ObjectKind::Shape(shape) = &object.kind {
                            object.kind = ObjectKind::Shape(changed(shape, setting, value));
                        }
                    });
                }
            });
        }
        this
    }

    /// The group, to put in the Inspector.
    pub fn group(&self) -> &compact::Group {
        &self.group
    }

    /// Shows the settings of the selected shape, or hides the group when
    /// it has none.
    pub fn show(&self, info: Option<&ObjectInfo>) {
        let shown = match info.map(|i| (&i.object.kind, i.object.frame)) {
            Some((ObjectKind::Shape(shape), frame)) => {
                settings(shape, frame.width.to_pt(), frame.height.to_pt())
            }
            _ => Vec::new(),
        };
        self.group.set_visible(!shown.is_empty());
        let Some(info) = info else { return };
        self.group
            .set_sensitive(info.count == 1 && !info.object.locked);
        self.updating.set(true);
        for (setting, row) in &self.rows {
            let value = shown.iter().find(|(s, _)| s == setting).map(|(_, v)| *v);
            row.set_visible(value.is_some());
            if let Some(value) = value
                && (row.value() - value).abs() > 0.001
            {
                row.set_value(value);
            }
        }
        self.updating.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obj_11_the_rows_change_the_settings_of_the_shape() {
        let star = Shape::star();
        assert_eq!(
            changed(&star, Setting::Points, 8.4),
            Shape::Star {
                points: 8,
                inner: 3_820
            }
        );
        assert_eq!(
            changed(&star, Setting::Inner, 50.0),
            Shape::Star {
                points: 5,
                inner: 5_000
            }
        );
        // Settings of other shapes leave it alone.
        assert_eq!(changed(&star, Setting::Sides, 9.0), star);
        assert!(settings(&Shape::Ellipse, 100.0, 100.0).is_empty());
    }

    #[test]
    fn b_114_the_rows_point_and_widen_the_tail_of_a_balloon() {
        let mut balloon = Balloon::of(&Shape::balloon(true), 120.0, 100.0).unwrap();
        for (setting, value) in [
            (Setting::Radius, 8.0),
            (Setting::TailAngle, 90.0),
            (Setting::TailLength, 30.0),
            (Setting::TailWidth, 25.0),
        ] {
            change_balloon(&mut balloon, setting, value);
        }
        let ((.., w, h), shape) = balloon.framed();
        let shown: Vec<_> = settings(&shape, w, h).iter().map(|s| s.1.round()).collect();
        assert_eq!(shown, [8.0, 90.0, 30.0, 25.0]);
        assert_eq!((w.round(), h.round()), (120.0, 105.0));
    }
}
