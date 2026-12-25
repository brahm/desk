// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The green controls of a selected shape (OBJ-11), as Pages 15.4 shows
//! them: the corners of a rounded rectangle and a balloon, the head and
//! tail of an arrow, the inner corners and the number of points of a star,
//! the number of sides of a polygon, and the point and the width of the
//! tail of a balloon. While a control is dragged the shape changes on the
//! page; the change is one action, made when the drag ends, as the handle
//! of a 3D object turns it.

use desk_layout::PlacedObject;
use desk_model::{Balloon, Frame, Length, NodeId, Object, ObjectKind, POLYGON_SCALE, Shape};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::TextEditor;
use super::objects::find;
use super::paths;
use crate::i18n::tr;
use crate::view::DragLabel;

/// The radius of a control, in pixels.
pub(crate) const CONTROL_RADIUS: f64 = 4.0;

/// How far from the middle the controls of the number of points and of
/// sides go around, in parts of the half width and half height, as in
/// Pages.
const AROUND: f32 = 0.7;

/// The most points of a star and sides of a polygon that the controls
/// give, as in Pages; the Shape group of the Inspector goes further.
const MOST_POINTS: u8 = 20;
const MOST_SIDES: u8 = 11;

/// What a control changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Control {
    /// The radius of the corners, along the top edge.
    Radius,
    /// The length of the head of an arrow, across, and the thickness of
    /// its tail, up and down.
    Arrow,
    /// How far the inner corners of a star are from the middle.
    Inner,
    /// How many points a star has, by its angle around the middle.
    Points,
    /// How many sides a polygon has, by its angle around the middle.
    Sides,
    /// Where the point of the tail of a balloon is.
    Tip,
    /// How wide the tail of a balloon is where it leaves the body.
    Base,
}

/// A fraction as parts of [`POLYGON_SCALE`].
fn parts(fraction: f32) -> u16 {
    (fraction.clamp(0.0, 1.0) * POLYGON_SCALE as f32).round() as u16
}

/// A part of [`POLYGON_SCALE`] as a fraction.
fn fraction(part: u16) -> f32 {
    f32::from(part) / POLYGON_SCALE as f32
}

/// The angle of a control of a count around the middle: clockwise from
/// the top, a step for each point or side past three.
fn count_angle(count: u8, step: f32) -> f32 {
    f32::from(count.max(3) - 3) * step
}

/// The point at an angle clockwise from the top, `AROUND` of the way out.
fn around(angle: f32, w: f32, h: f32) -> (f32, f32) {
    (
        w / 2.0 * (1.0 + AROUND * angle.sin()),
        h / 2.0 * (1.0 - AROUND * angle.cos()),
    )
}

/// The count whose angle is nearest the point, from three up to `most`.
fn count_at((x, y): (f32, f32), w: f32, h: f32, step: f32, most: u8) -> u8 {
    let (dx, dy) = (x / (w / 2.0) - 1.0, y / (h / 2.0) - 1.0);
    let angle = dx.atan2(-dy).rem_euclid(TAU);
    (3.0 + (angle / step).round()).min(f32::from(most)) as u8
}

/// The angle of the first inner corner of a star, from the right, as the
/// star is drawn.
fn inner_angle(points: u8) -> f32 {
    PI / f32::from(points.clamp(3, desk_model::MAX_SHAPE_SIDES)) - FRAC_PI_2
}

/// The controls of a shape of `w` by `h`, with where they are in its
/// frame.
pub(super) fn controls(shape: &Shape, w: f32, h: f32) -> Vec<(Control, (f32, f32))> {
    let radius = |r: Length, body: f32| (r.to_pt() as f32).clamp(0.0, w.min(body) / 2.0);
    match *shape {
        Shape::RoundedRectangle { radius: r } => vec![(Control::Radius, (radius(r, h), 0.0))],
        Shape::Arrow { double, head, tail } => {
            let head = w * fraction(head).clamp(0.0, if double { 0.5 } else { 1.0 });
            let top = (h - h * fraction(tail).min(1.0)) / 2.0;
            let x = if double { head } else { w - head };
            vec![(Control::Arrow, (x, top))]
        }
        Shape::Star { points, inner } => {
            let a = inner_angle(points);
            let r = fraction(inner).min(1.0);
            vec![
                (
                    Control::Inner,
                    (w / 2.0 * (1.0 + r * a.cos()), h / 2.0 * (1.0 + r * a.sin())),
                ),
                (
                    Control::Points,
                    around(count_angle(points.min(MOST_POINTS), TAU / 18.0), w, h),
                ),
            ]
        }
        Shape::RegularPolygon { sides } => {
            vec![(
                Control::Sides,
                around(count_angle(sides.min(MOST_SIDES), TAU / 9.0), w, h),
            )]
        }
        Shape::Balloon { .. } => {
            let Some(balloon) = Balloon::of(shape, w.into(), h.into()) else {
                return Vec::new();
            };
            let place = |(x, y): (f64, f64)| (x as f32, y as f32);
            let corner = (balloon.body.0 + balloon.corner(), balloon.body.1);
            let mut list = vec![(Control::Radius, place(corner))];
            list.extend(balloon.base_end().map(|end| (Control::Base, place(end))));
            list.push((Control::Tip, place(balloon.tip)));
            list
        }
        _ => Vec::new(),
    }
}

/// The shape as a control dragged to a point of its frame leaves it.
pub(super) fn adjusted(shape: &Shape, control: Control, at: (f32, f32), w: f32, h: f32) -> Shape {
    let (x, y) = at;
    let radius = |body: f32| Length::from_pt(f64::from(x.clamp(0.0, w.min(body) / 2.0)));
    match (shape.clone(), control) {
        (Shape::RoundedRectangle { .. }, Control::Radius) => {
            Shape::RoundedRectangle { radius: radius(h) }
        }
        (Shape::Arrow { double, .. }, Control::Arrow) => {
            let head = if double {
                (x / w).min(0.5)
            } else {
                1.0 - x / w
            };
            Shape::Arrow {
                double,
                head: parts(head),
                tail: parts(1.0 - 2.0 * y / h),
            }
        }
        (Shape::Star { points, .. }, Control::Inner) => {
            // Along the line from the middle through the inner corner, up
            // to the edge of the polygon of its points, where the star
            // becomes that polygon.
            let a = inner_angle(points);
            let (dx, dy) = (x / (w / 2.0) - 1.0, y / (h / 2.0) - 1.0);
            let most = (PI / f32::from(points.clamp(3, desk_model::MAX_SHAPE_SIDES))).cos();
            Shape::Star {
                points,
                inner: parts((dx * a.cos() + dy * a.sin()).clamp(0.0, most)),
            }
        }
        (Shape::Star { inner, .. }, Control::Points) => Shape::Star {
            points: count_at(at, w, h, TAU / 18.0, MOST_POINTS),
            inner,
        },
        (Shape::RegularPolygon { .. }, Control::Sides) => Shape::RegularPolygon {
            sides: count_at(at, w, h, TAU / 9.0, MOST_SIDES),
        },
        (shape, _) => shape,
    }
}

/// A shape, and its frame by the left, the top, the width and the height
/// in the frame that it had, when that changes.
type Dragged = (Shape, Option<(f64, f64, f64, f64)>);

/// What a control dragged to a point of the frame of a shape makes of it:
/// see `adjusted`. The frame of a balloon follows its tail, and its body
/// stays.
fn dragged(shape: &Shape, control: Control, at: (f32, f32), w: f32, h: f32) -> Dragged {
    let Some(mut balloon) = Balloon::of(shape, w.into(), h.into()) else {
        return (adjusted(shape, control, at, w, h), None);
    };
    let (x, y) = (f64::from(at.0), f64::from(at.1));
    match control {
        Control::Radius => {
            balloon.radius = x - balloon.body.0;
            balloon.radius = balloon.corner();
        }
        Control::Tip => balloon.tip = (x, y),
        Control::Base => balloon.move_base_end((x, y)),
        _ => {}
    }
    let (frame, shape) = balloon.framed();
    (shape, Some(frame))
}

/// The shape that the controls of an object change: its own, or that of
/// the mask of an image (B-124-images AC-11).
fn shape_of(object: &Object) -> Option<&Shape> {
    match &object.kind {
        ObjectKind::Shape(shape) => Some(shape),
        ObjectKind::Image(_) => object.picture.mask_shape.as_ref(),
        _ => None,
    }
}

/// An object with the shape that a control gives it. It is framed on its
/// page. The picture under a mask stays where it is.
fn with_dragged(object: &Object, (shape, frame): &Dragged) -> Object {
    let mut changed = match frame {
        Some(frame) => paths::with_shape(object, *frame, shape.clone()),
        None => Object {
            kind: ObjectKind::Shape(shape.clone()),
            ..object.clone()
        },
    };
    if let ObjectKind::Image(_) = object.kind {
        changed.kind = object.kind.clone();
        changed.picture.mask_shape = Some(shape.clone());
        if let (Some(mask), Some((x, y, _, _))) = (&mut changed.picture.mask, frame) {
            mask.x = mask.x - Length::from_pt(*x);
            mask.y = mask.y - Length::from_pt(*y);
        }
    }
    changed
}

/// A point of the frame as it is drawn, flipped as the object is, and
/// back: flipping is its own inverse.
fn flipped(placed: &PlacedObject, (x, y): (f32, f32)) -> (f32, f32) {
    let o = &placed.object;
    (
        if o.flip_horizontal {
            placed.width - x
        } else {
            x
        },
        if o.flip_vertical {
            placed.height - y
        } else {
            y
        },
    )
}

/// How far a control stays from the handles of the frame, in pixels, so
/// that both can be pressed: Pages too keeps the control of square
/// corners off the corner.
const CLEAR: f32 = 12.0;

/// Where a control at `at` of a frame of `w` by `h` shows: moved `clear`
/// towards the middle when it would fall on a handle of the frame.
fn shown(at: (f32, f32), w: f32, h: f32, clear: f32) -> (f32, f32) {
    let handles = [0.0, 0.5, 1.0]
        .into_iter()
        .flat_map(|u| [0.0, 0.5, 1.0].map(|v| (w * u, h * v)))
        .filter(|&(x, y)| (x, y) != (w / 2.0, h / 2.0));
    let on_handle = handles
        .into_iter()
        .any(|(x, y)| (x - at.0).hypot(y - at.1) < clear);
    let (dx, dy) = (w / 2.0 - at.0, h / 2.0 - at.1);
    let far = dx.hypot(dy);
    if !on_handle || far == 0.0 {
        return at;
    }
    let k = clear.min(far) / far;
    (at.0 + dx * k, at.1 + dy * k)
}

/// A control of a placed shape: what it changes, the point of the shape
/// it stands for, in the frame, and where it shows on the page.
pub(super) type PlacedControl = (Control, (f32, f32), (f32, f32));

/// The controls of a placed shape at a scale of the view: each with the
/// point of the shape it stands for, and where it shows on the page.
pub(super) fn shape_controls(placed: &PlacedObject, scale: f64) -> Vec<PlacedControl> {
    let Some(shape) = shape_of(&placed.object) else {
        return Vec::new();
    };
    let (w, h) = (placed.width, placed.height);
    let clear = CLEAR / scale as f32;
    controls(shape, w, h)
        .into_iter()
        .map(|(control, at)| {
            let (x, y) = flipped(placed, shown(at, w, h, clear));
            (control, at, placed.to_page(x, y))
        })
        .collect()
}

/// A drag of a control of a shape.
#[derive(Clone, Debug)]
pub(super) struct ControlDrag {
    id: NodeId,
    page: usize,
    control: Control,
    /// From the point pressed to the point of the shape the control
    /// stands for, in the frame, so that a press changes nothing.
    grab: (f32, f32),
    /// The shape as it was placed when the drag started.
    placed: PlacedObject,
    /// The shape as the drag leaves it.
    shape: Dragged,
}

impl TextEditor {
    /// The control under a point of a page, of the one shape selected
    /// when it is not locked and, in Screen View, is in the text, as a
    /// handle resizes it; with the point of the shape it stands for.
    fn control_under(&self, page: usize, x: f32, y: f32) -> Option<(NodeId, Control, (f32, f32))> {
        let scale = self.view.scale();
        let reach = (CONTROL_RADIUS * 1.5 / scale) as f32;
        let screen = self.screen_view();
        let state = self.state.borrow();
        let [id] = state.objects[..] else {
            return None;
        };
        let (on, placed) = find(&state.layout, id)?;
        if on != page
            || placed.object.locked
            || state.story.is_some()
            || (screen && placed.object.anchor != desk_model::Anchor::InText)
        {
            return None;
        }
        shape_controls(&placed, scale)
            .into_iter()
            .find(|(_, _, (cx, cy))| (cx - x).hypot(cy - y) <= reach)
            .map(|(control, at, _)| (id, control, at))
    }

    /// The control under a point of a page: see `control_under`.
    pub(super) fn control_at(&self, page: usize, x: f32, y: f32) -> Option<(NodeId, Control)> {
        self.control_under(page, x, y)
            .map(|(id, control, _)| (id, control))
    }

    /// Starts dragging the control under a press, if there is one.
    pub(super) fn press_shape_control(&self, page: usize, x: f32, y: f32) -> bool {
        let Some((id, control, at)) = self.control_under(page, x, y) else {
            return false;
        };
        let mut state = self.state.borrow_mut();
        let Some((_, placed)) = find(&state.layout, id) else {
            return false;
        };
        let Some(shape) = shape_of(&placed.object).cloned() else {
            return false;
        };
        let pressed = flipped(&placed, placed.to_frame(x, y));
        state.control_drag = Some(ControlDrag {
            id,
            page,
            control,
            grab: (at.0 - pressed.0, at.1 - pressed.1),
            placed: placed.into_owned(),
            shape: (shape, None),
        });
        true
    }

    /// Changes the shape whose control is being dragged, to a point of
    /// the area, and shows it changed. Whether a control is being dragged.
    pub(super) fn drag_shape_control(&self, x: f64, y: f64) -> bool {
        let Some(drag) = self.state.borrow().control_drag.clone() else {
            return false;
        };
        let Some((page, px, py)) = self.view.page_at(x, y) else {
            return true;
        };
        if page != drag.page {
            return true;
        }
        let placed = &drag.placed;
        let (fx, fy) = flipped(placed, placed.to_frame(px as f32, py as f32));
        let at = (fx + drag.grab.0, fy + drag.grab.1);
        let Some(shape) = shape_of(&placed.object) else {
            return true;
        };
        let shape = dragged(shape, drag.control, at, placed.width, placed.height);
        if shape == drag.shape {
            return true;
        }
        let object = with_dragged(&placed.object, &shape);
        let (was, is) = (placed.object.frame, object.frame);
        let by = |from: Length, to: Length| (to - from).to_pt() as f32;
        {
            let mut state = self.state.borrow_mut();
            for page in &mut state.layout.pages {
                for shown in page.objects.iter_mut().filter_map(|o| o.inner_mut(drag.id)) {
                    shown.object.kind = object.kind.clone();
                    shown.object.picture = object.picture.clone();
                    shown.object.frame = is;
                    shown.x = placed.x + by(was.x, is.x);
                    shown.y = placed.y + by(was.y, is.y);
                    shown.width = placed.width + by(was.width, is.width);
                    shown.height = placed.height + by(was.height, is.height);
                }
            }
            if let Some(d) = &mut state.control_drag {
                d.shape = shape;
            }
        }
        // The radius shows next to the pointer, as Pages 16.0 shows it.
        let radius = match shape_of(&object) {
            Some(Shape::Balloon { radius, .. } | Shape::RoundedRectangle { radius })
                if drag.control == Control::Radius =>
            {
                Some(radius.to_pt())
            }
            _ => None,
        };
        self.view.set_drag_label(radius.map(|radius| DragLabel {
            page,
            at: (px, py),
            text: tr("Radius: {n} pt").replace("{n}", &format!("{radius:.0}")),
        }));
        self.show_pages();
        self.show_objects();
        true
    }

    /// Ends a drag of a control, changing the shape as the drag left it,
    /// as one action.
    pub(super) fn end_control_drag(&self) {
        let Some(drag) = self.state.borrow_mut().control_drag.take() else {
            return;
        };
        self.view.set_drag_label(None);
        // The change starts from where the shape was.
        for page in &mut self.state.borrow_mut().layout.pages {
            for shown in page.objects.iter_mut().filter_map(|o| o.inner_mut(drag.id)) {
                *shown = drag.placed.clone();
            }
        }
        if Some(&drag.shape.0) != shape_of(&drag.placed.object) {
            self.change_shape("Adjust Shape", drag.id, |_, _, _| Some(drag.shape));
        }
    }

    /// Changes a shape and the frame that it is drawn in: `change` gets it
    /// with the width and the height of its frame, in points.
    fn change_shape(
        &self,
        name: &str,
        id: NodeId,
        change: impl FnOnce(&Shape, f64, f64) -> Option<Dragged>,
    ) {
        let mut change = Some(change);
        self.change_objects(name, &[id], |object, (x, y, w, h)| {
            let Some(shape) = shape_of(object) else {
                return;
            };
            let Some(changed) = change.take().and_then(|change| change(shape, w, h)) else {
                return;
            };
            // Where it shows on the page, as its new frame is given.
            if changed.1.is_some() {
                object.frame = Frame::from_pt(x, y, w, h);
            }
            *object = with_dragged(object, &changed);
        });
    }

    /// Changes the balloon that is selected, whose frame follows its tail.
    pub fn change_balloon(&self, change: impl FnOnce(&mut Balloon)) {
        let Some(info) = self.object_info() else {
            return;
        };
        self.change_shape("Shape", info.object.id, |shape, w, h| {
            let mut balloon = Balloon::of(shape, w, h)?;
            change(&mut balloon);
            let (frame, shape) = balloon.framed();
            Some((shape, Some(frame)))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::prelude::WidgetExt;

    /// Where a control is, rounded to a point.
    fn spot(shape: &Shape, control: Control) -> (i32, i32) {
        let (_, (x, y)) = controls(shape, 100.0, 100.0)
            .into_iter()
            .find(|(c, _)| *c == control)
            .unwrap();
        (x.round() as i32, y.round() as i32)
    }

    #[test]
    fn obj_11_the_corner_control_rounds_up_to_a_pill() {
        let shape = Shape::RoundedRectangle {
            radius: Length::from_points(10),
        };
        assert_eq!(spot(&shape, Control::Radius), (10, 0));
        let rounder = adjusted(&shape, Control::Radius, (30.0, 4.0), 100.0, 100.0);
        assert_eq!(
            rounder,
            Shape::RoundedRectangle {
                radius: Length::from_points(30)
            }
        );
        // No further than half the shorter side.
        let Shape::RoundedRectangle { radius } =
            adjusted(&shape, Control::Radius, (90.0, 0.0), 100.0, 60.0)
        else {
            unreachable!()
        };
        assert_eq!(radius, Length::from_points(30));
    }

    #[test]
    fn obj_11_the_arrow_control_sets_the_head_across_and_the_tail_up_and_down() {
        let arrow = Shape::Arrow {
            double: false,
            head: 4_000,
            tail: 5_000,
        };
        // Where the tail meets the head.
        assert_eq!(spot(&arrow, Control::Arrow), (60, 25));
        assert_eq!(
            adjusted(&arrow, Control::Arrow, (80.0, 10.0), 100.0, 100.0),
            Shape::Arrow {
                double: false,
                head: 2_000,
                tail: 8_000,
            }
        );
        // A double arrow has its control on the left head, half at most.
        let double = Shape::Arrow {
            double: true,
            head: 3_000,
            tail: 5_000,
        };
        assert_eq!(spot(&double, Control::Arrow), (30, 25));
        let Shape::Arrow { head, .. } =
            adjusted(&double, Control::Arrow, (90.0, 25.0), 100.0, 100.0)
        else {
            unreachable!()
        };
        assert_eq!(head, 5_000);
    }

    #[test]
    fn obj_11_the_star_controls_set_its_inner_corners_and_its_points() {
        let star = Shape::Star {
            points: 5,
            inner: 5_000,
        };
        // The inner corner right of the top point.
        let (x, y) = spot(&star, Control::Inner);
        assert!(x > 50 && y < 50, "{x}, {y}");
        // Dragged out, as far as the pentagon of its points.
        let Shape::Star { points, inner } =
            adjusted(&star, Control::Inner, (100.0, 0.0), 100.0, 100.0)
        else {
            unreachable!()
        };
        assert_eq!((points, inner), (5, 8_090));
        // Around the middle: 20 degrees for each point past three.
        let eight = around(count_angle(8, TAU / 18.0), 100.0, 100.0);
        assert_eq!(
            adjusted(&star, Control::Points, eight, 100.0, 100.0),
            Shape::Star {
                points: 8,
                inner: 5_000
            }
        );
        // Just left of the top it is the most, not three.
        let Shape::Star { points, .. } =
            adjusted(&star, Control::Points, (49.0, 0.0), 100.0, 100.0)
        else {
            unreachable!()
        };
        assert_eq!(points, MOST_POINTS);
    }

    #[test]
    fn obj_11_the_polygon_control_goes_around_from_3_to_11_sides() {
        let polygon = Shape::RegularPolygon { sides: 5 };
        // 40 degrees for each side past three.
        let seven = around(count_angle(7, TAU / 9.0), 100.0, 100.0);
        assert_eq!(
            adjusted(&polygon, Control::Sides, seven, 100.0, 100.0),
            Shape::RegularPolygon { sides: 7 }
        );
        assert_eq!(
            adjusted(&polygon, Control::Sides, (50.0, 10.0), 100.0, 100.0),
            Shape::RegularPolygon { sides: 3 }
        );
        assert_eq!(
            adjusted(&polygon, Control::Sides, (45.0, 10.0), 100.0, 100.0),
            Shape::RegularPolygon { sides: MOST_SIDES }
        );
    }

    #[test]
    fn obj_11_a_balloon_has_its_corners_and_the_point_and_width_of_its_tail() {
        let balloon = Shape::Balloon {
            radius: Length::from_points(10),
            body: (0, 0, 10_000, 8_000),
            tip: (5_000, 10_000),
            base: 2_000,
        };
        assert_eq!(spot(&balloon, Control::Radius), (10, 0));
        assert_eq!(spot(&balloon, Control::Tip), (50, 100));
        assert_eq!(spot(&balloon, Control::Base), (40, 80));
        // The point goes anywhere, and the frame around it and the body.
        let (shape, frame) = dragged(&balloon, Control::Tip, (150.0, -20.0), 100.0, 100.0);
        assert_eq!(frame, Some((0.0, -20.0, 150.0, 100.0)));
        assert_eq!(
            shape,
            Shape::Balloon {
                radius: Length::from_points(10),
                body: (0, 2_000, 6_667, 10_000),
                tip: (10_000, 0),
                base: 2_000,
            }
        );
        // The corners of the body, which is 80 points tall, round up to 40.
        let (shape, frame) = dragged(&balloon, Control::Radius, (60.0, 0.0), 100.0, 100.0);
        assert_eq!(frame, Some((0.0, 0.0, 100.0, 100.0)));
        assert!(matches!(shape, Shape::Balloon { radius, .. } if radius.to_pt() == 40.0));
        let (shape, _) = dragged(&balloon, Control::Base, (30.0, 90.0), 100.0, 100.0);
        assert!(
            matches!(
                shape,
                Shape::Balloon {
                    base: 4_400..4_500,
                    ..
                }
            ),
            "{shape:?}"
        );
        // With its point in the body there is no tail to widen, and the
        // point can be dragged out again.
        let (bubble, _) = dragged(&balloon, Control::Tip, (50.0, 40.0), 100.0, 100.0);
        let kinds: Vec<_> = controls(&bubble, 100.0, 80.0).iter().map(|c| c.0).collect();
        assert_eq!(kinds, [Control::Radius, Control::Tip]);
    }

    #[test]
    fn b_114_the_body_of_a_balloon_stays_while_its_tail_moves() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                desk_model::Document::new_word_processing(),
            );
            editor.insert_shape(crate::editing::NewShape::Callout);
            let id = editor.selected_objects()[0];
            let placed = |editor: &TextEditor| {
                let state = editor.state.borrow();
                let (page, placed) = find(&state.layout, id).unwrap();
                (page, placed.into_owned())
            };
            // Where a point of the body is on the page.
            let corner = |editor: &TextEditor| {
                let (_, p) = placed(editor);
                let ObjectKind::Shape(shape) = &p.object.kind else {
                    unreachable!()
                };
                let balloon = Balloon::of(shape, p.width.into(), p.height.into()).unwrap();
                let (x, y) = p.to_page(balloon.body.0 as f32, balloon.body.1 as f32);
                (x.round(), y.round())
            };
            for rotation in [0, 3_000] {
                editor.set_object("Rotate", |o| o.rotation = rotation);
                let before = (editor.document(), corner(&editor));
                let (page, p) = placed(&editor);
                let tip = shape_controls(&p, editor.view.scale())
                    .into_iter()
                    .find(|c| c.0 == Control::Tip)
                    .unwrap();
                let (x, y) = tip.2;
                assert!(editor.press_shape_control(page, x, y));
                let to = (f64::from(x) + 60.0, f64::from(y) - 150.0);
                let (ax, ay) = editor.view.to_area(page, to.0, to.1).unwrap();
                assert!(editor.drag_shape_control(ax, ay));
                assert_eq!(corner(&editor), before.1, "while it is dragged");
                editor.end_control_drag();
                assert_eq!(corner(&editor), before.1);
                assert_ne!(editor.document().objects(), before.0.objects());
                editor.undo();
                assert_eq!(editor.document().objects(), before.0.objects());
            }
            // The rows of the Inspector change it too.
            let before = corner(&editor);
            editor.change_balloon(|b| b.point_at(90.0, 40.0));
            assert_eq!(corner(&editor), before);
            let (_, p) = placed(&editor);
            let tip = shape_controls(&p, editor.view.scale());
            assert_eq!(tip.last().unwrap().1.1, 0.0);
        });
    }

    #[test]
    fn w113_t161_s102_the_radius_shows_while_its_control_is_dragged() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                desk_model::Document::new_word_processing(),
            );
            editor.insert_shape(crate::editing::NewShape::Callout);
            let id = editor.selected_objects()[0];
            let (page, placed) = {
                let state = editor.state.borrow();
                let (page, placed) = find(&state.layout, id).unwrap();
                (page, placed.into_owned())
            };
            let controls = shape_controls(&placed, editor.view.scale());
            let (.., (x, y)) = controls.iter().find(|c| c.0 == Control::Radius).unwrap();
            assert!(editor.press_shape_control(page, *x, *y));
            let area = |x: f64| editor.view.to_area(page, x, f64::from(*y)).unwrap();
            let (ax, ay) = area(f64::from(*x) + 5.0);
            assert!(editor.drag_shape_control(ax, ay));
            let radius = |editor: &TextEditor| {
                let state = editor.state.borrow();
                match &find(&state.layout, id).unwrap().1.object.kind {
                    ObjectKind::Shape(Shape::Balloon { radius, .. }) => radius.to_pt(),
                    kind => panic!("{kind:?}"),
                }
            };
            let want = format!("Radius: {:.0} pt", radius(&editor));
            assert_eq!(editor.view.drag_label(), Some(want));
            editor.end_control_drag();
            assert_eq!(editor.view.drag_label(), None);
        });
    }

    #[test]
    fn obj_11_dragging_a_control_changes_the_shape_as_one_action() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                desk_model::Document::new_word_processing(),
            );
            editor.insert_shape(crate::editing::NewShape::Star);
            let id = editor.selected_objects()[0];
            let star =
                |editor: &TextEditor| editor.document().objects().get(id).unwrap().kind.clone();
            let before = star(&editor);
            let (page, placed) = {
                let state = editor.state.borrow();
                let (page, placed) = find(&state.layout, id).unwrap();
                (page, placed.into_owned())
            };
            let (_, _, (cx, cy)) = shape_controls(&placed, editor.view.scale())
                .into_iter()
                .find(|(c, ..)| *c == Control::Points)
                .unwrap();
            let area = |x: f32, y: f32| {
                editor
                    .view
                    .to_area(page, f64::from(x), f64::from(y))
                    .unwrap()
            };
            // The open hand over the control, the closed one as it drags.
            let (ax, ay) = area(cx, cy);
            assert_eq!(
                editor.pointer_at(ax, ay, gtk::gdk::ModifierType::empty()),
                "grab"
            );
            assert!(editor.press_object(1, ax, ay, gtk::gdk::ModifierType::empty()));
            editor.show_grabbing();
            let cursor = editor.view.area().cursor().and_then(|c| c.name());
            assert_eq!(cursor.as_deref(), Some("grabbing"));
            // Around to 8 points.
            let (fx, fy) = around(count_angle(8, TAU / 18.0), placed.width, placed.height);
            let (x, y) = placed.to_page(fx, fy);
            let (ax, ay) = area(x, y);
            assert!(editor.drag_shape_control(ax, ay));
            editor.end_control_drag();
            let ObjectKind::Shape(Shape::Star { points, .. }) = star(&editor) else {
                unreachable!()
            };
            assert_eq!(points, 8);
            editor.undo();
            assert_eq!(star(&editor), before);
        });
    }

    #[test]
    fn obj_11_a_control_on_a_handle_shows_off_it() {
        // Square corners: the control moves in from the corner handle.
        let (x, y) = shown((0.0, 0.0), 100.0, 100.0, 12.0);
        assert!(
            (x - 8.49).abs() < 0.01 && (y - 8.49).abs() < 0.01,
            "{x}, {y}"
        );
        // The point of a tail in the middle of the bottom moves up.
        assert_eq!(shown((50.0, 100.0), 100.0, 100.0, 12.0), (50.0, 88.0));
        // Elsewhere it stays.
        assert_eq!(shown((30.0, 0.0), 100.0, 100.0, 12.0), (30.0, 0.0));
    }

    #[test]
    fn obj_11_shapes_without_settings_have_no_controls() {
        for shape in [Shape::Rectangle, Shape::Ellipse] {
            assert!(controls(&shape, 100.0, 100.0).is_empty());
        }
    }

    /// B-261, the survey of Pages (PS-1072, PS-1587, PS-2576, PS-2578): a
    /// line has a handle at each end and the other shapes eight; the
    /// green point of a polygon sets its sides, and a square, a circle, a
    /// triangle and a diamond have none.
    #[test]
    fn b261_the_handles_and_the_controls_of_each_shape() {
        use crate::editing::NewShape as New;
        crate::with_gtk(|| {
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                desk_model::Document::new_word_processing(),
            );
            let shape = |new| {
                editor.insert_shape(new);
                let id = editor.selected_objects()[0];
                let state = editor.state.borrow();
                let (page, placed) = find(&state.layout, id).unwrap();
                (page, placed.into_owned())
            };
            for (new, handles, controls) in [
                (New::Line, 2, 0),
                (New::Rectangle, 8, 0),
                (New::Ellipse, 8, 0),
                (New::Triangle, 8, 0),
                (New::Diamond, 8, 0),
                (New::RoundedRectangle, 8, 1),
                (New::Star, 8, 2),
            ] {
                let (_, placed) = shape(new);
                let found = super::super::handles::handles(&placed).len();
                assert_eq!(found, handles, "{new:?}");
                let found = shape_controls(&placed, editor.view.scale()).len();
                assert_eq!(found, controls, "{new:?}");
            }
            // The handles of a locked one show as gray crosses (PS-1418).
            editor.set_object("Place", |o| o.anchor = desk_model::Anchor::Page(0));
            for locked in [false, true] {
                editor.lock_objects(locked);
                let state = editor.state.borrow();
                let (page, placed) = find(&state.layout, state.objects[0]).unwrap();
                let mark = super::super::objects::mark(page, &placed);
                assert_eq!((mark.locked, mark.handles.len()), (locked, 8));
            }
            let (page, placed) = shape(New::Polygon);
            let area = |x: f32, y: f32| {
                let at = editor.view.to_area(page, f64::from(x), f64::from(y));
                at.unwrap()
            };
            let (_, _, (x, y)) = shape_controls(&placed, editor.view.scale())[0];
            let (x, y) = area(x, y);
            assert!(editor.press_object(1, x, y, gtk::gdk::ModifierType::empty()));
            let (x, y) = around(count_angle(7, TAU / 9.0), placed.width, placed.height);
            let (x, y) = placed.to_page(x, y);
            let (x, y) = area(x, y);
            assert!(editor.drag_shape_control(x, y));
            editor.end_control_drag();
            let id = editor.selected_objects()[0];
            let kind = editor.document().objects().get(id).unwrap().kind.clone();
            let sides = matches!(kind, ObjectKind::Shape(Shape::RegularPolygon { sides: 7 }));
            assert!(sides, "{kind:?}");
        });
    }
}
