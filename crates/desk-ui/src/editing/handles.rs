// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The handles of a selected object: where they are, how each one resizes or
//! rotates it, and the pointer over them (OBJ-33, OBJ-34).

use desk_layout::PlacedObject;
use desk_model::{Anchor, Gallery, NodeId, Object, ObjectKind, Shape};

use crate::preferences::Units;

use super::object_drags::DragKind;
use super::player;

/// The smallest side an object is resized to, in points.
pub(super) const SMALLEST: f32 = 1.0;

/// A handle of a selected object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Handle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
    /// The start of a line, at the left of its frame.
    Start,
    /// The end of a line, at the right of its frame.
    End,
    /// The middle of a connection line, which bends it.
    Bend,
}

impl Handle {
    /// The sides of a box that the handle drags, across and down: whether
    /// each is the right or the bottom one, or none.
    pub(super) fn sides(self) -> (Option<bool>, Option<bool>) {
        let across = match self {
            Self::TopLeft | Self::Left | Self::BottomLeft => Some(false),
            Self::TopRight | Self::Right | Self::BottomRight => Some(true),
            _ => None,
        };
        let down = match self {
            Self::TopLeft | Self::Top | Self::TopRight => Some(false),
            Self::BottomLeft | Self::Bottom | Self::BottomRight => Some(true),
            _ => None,
        };
        (across, down)
    }
}

const BOX_HANDLES: [Handle; 8] = [
    Handle::TopLeft,
    Handle::Top,
    Handle::TopRight,
    Handle::Right,
    Handle::BottomRight,
    Handle::Bottom,
    Handle::BottomLeft,
    Handle::Left,
];

/// Whether an object is a line, and whether it rises.
pub(super) fn line(object: &Object) -> Option<bool> {
    match object.kind {
        ObjectKind::Shape(Shape::Line { rising }) => Some(rising),
        _ => None,
    }
}

/// How a line is drawn in its frame: whether it rises, and whether it
/// is flipped across and down, which keeps its start and end apart.
type LineShape = (bool, bool, bool);

/// An object resized: its left and top, its width and height, and the
/// shape of a line.
pub(super) type Resized = (f32, f32, f32, f32, Option<LineShape>);

/// The shape of a line, or `None` when the object is no line.
pub(super) fn line_shape(object: &Object) -> Option<LineShape> {
    line(object).map(|rising| (rising, object.flip_horizontal, object.flip_vertical))
}

/// The ends of a line, in the coordinates of its frame, flipped as the
/// line is drawn: the start first.
pub(super) fn line_ends(placed: &PlacedObject) -> ((f32, f32), (f32, f32)) {
    let to = |(x, y): (f64, f64)| (x as f32, y as f32);
    placed
        .object
        .line_ends_in(f64::from(placed.width), f64::from(placed.height))
        .map_or(((0.0, 0.0), (placed.width, placed.height)), |(a, b)| {
            (to(a), to(b))
        })
}

/// The start, middle and end of a connection line, in the coordinates of
/// its frame.
pub(super) fn connection_spots(placed: &PlacedObject) -> Option<[(f32, f32); 3]> {
    let ObjectKind::Shape(Shape::Connection(line)) = &placed.object.kind else {
        return None;
    };
    let (a, b) = line.ends_in(f64::from(placed.width), f64::from(placed.height));
    let middle = line.middle(a, b);
    Some([a, middle, b].map(|(x, y)| (x as f32, y as f32)))
}

/// Whether an object is an equation in the line of the text, which has no
/// handles and the background of selected text (PS-1074).
pub(super) fn is_equation_in_text(object: &Object) -> bool {
    matches!(object.kind, ObjectKind::Equation(_)) && object.anchor == Anchor::InText
}

/// Where a handle is, in the coordinates of the frame.
fn handle_spot(placed: &PlacedObject, handle: Handle) -> (f32, f32) {
    let (w, h) = (placed.width, placed.height);
    if let Some([start, middle, end]) = connection_spots(placed) {
        return match handle {
            Handle::Start => start,
            Handle::End => end,
            _ => middle,
        };
    }
    let (start, end) = line_ends(placed);
    match handle {
        Handle::TopLeft => (0.0, 0.0),
        Handle::Top => (w / 2.0, 0.0),
        Handle::TopRight => (w, 0.0),
        Handle::Right => (w, h / 2.0),
        Handle::BottomRight => (w, h),
        Handle::Bottom => (w / 2.0, h),
        Handle::BottomLeft => (0.0, h),
        Handle::Left => (0.0, h / 2.0),
        Handle::Start => start,
        Handle::End => end,
        Handle::Bend => (w / 2.0, h / 2.0),
    }
}

/// The handles of an object, with where they are on the page.
pub(super) fn handles(placed: &PlacedObject) -> Vec<(Handle, (f32, f32))> {
    let list: &[Handle] = if connection_spots(placed).is_some() {
        &[Handle::Start, Handle::Bend, Handle::End]
    } else if line(&placed.object).is_some() {
        &[Handle::Start, Handle::End]
    } else if player::is_sound(&placed.object) {
        &[]
    } else if player::is_movie_in_text(&placed.object) {
        &[Handle::Right, Handle::BottomRight, Handle::Bottom]
    } else if is_equation_in_text(&placed.object) {
        &[]
    } else if placed.grows || matches!(placed.object.kind, ObjectKind::Equation(_)) {
        // The side that follows vertical text is the width.
        match placed.object.text_box() {
            Some(text) if text.top_to_bottom => &[Handle::Top, Handle::Bottom],
            _ => &[Handle::Left, Handle::Right],
        }
    } else {
        &BOX_HANDLES
    };
    list.iter()
        .map(|&h| {
            let (fx, fy) = handle_spot(placed, h);
            (h, placed.to_page(fx, fy))
        })
        .collect()
}

/// Whether a drag of a handle with Ctrl turns the object: of the frame of
/// what can be turned, and not of the ends of a line.
pub(super) fn turns_by(object: &Object, handle: Handle) -> bool {
    object.kind.rotates() && BOX_HANDLES.contains(&handle)
}

/// The pointer over a handle (OBJ-33): over a handle of the frame, the
/// resize pointer of the side or corner it moves, turned with the object
/// to the nearest of the eight ways; over the ends and the middle of a
/// line, which a drag puts on a point, a cross.
pub(super) fn handle_pointer(placed: &PlacedObject, handle: Handle) -> &'static str {
    let (ux, uy) = match handle {
        Handle::TopLeft => (-1.0, -1.0),
        Handle::Top => (0.0, -1.0),
        Handle::TopRight => (1.0, -1.0),
        Handle::Right => (1.0, 0.0),
        Handle::BottomRight => (1.0, 1.0),
        Handle::Bottom => (0.0, 1.0),
        Handle::BottomLeft => (-1.0, 1.0),
        Handle::Left => (-1.0, 0.0),
        Handle::Start | Handle::End | Handle::Bend => return "crosshair",
    };
    // Turned as PlacedObject::to_page turns the frame.
    let (sin, cos) = placed.angle().sin_cos();
    let (dx, dy): (f32, f32) = (ux * cos + uy * sin, -ux * sin + uy * cos);
    let eighth = (dy.atan2(dx) / std::f32::consts::FRAC_PI_4).round();
    [
        "e-resize",
        "se-resize",
        "s-resize",
        "sw-resize",
        "w-resize",
        "nw-resize",
        "n-resize",
        "ne-resize",
    ][eighth.rem_euclid(8.0) as usize]
}

/// An object as a drag leaves it: its frame on the page, as it is placed,
/// and how it is rotated.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Placement {
    pub id: NodeId,
    pub page: usize,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub rotation: i32,
    /// How a line is drawn, which dragging one of its ends can change.
    pub line: Option<LineShape>,
}

impl Placement {
    pub(super) fn of(page: usize, placed: &PlacedObject) -> Self {
        Self {
            id: placed.object.id,
            page,
            x: placed.x,
            y: placed.y,
            width: placed.width,
            height: placed.height,
            rotation: placed.object.rotation,
            line: line_shape(&placed.object),
        }
    }

    /// The object placed this way, to draw its outline.
    pub(super) fn placed(&self, original: &PlacedObject) -> PlacedObject {
        let mut placed = original.clone();
        placed.x = self.x;
        placed.y = self.y;
        placed.width = self.width;
        placed.height = self.height;
        placed.object.rotation = self.rotation;
        if let Some(shape) = self.line {
            set_line_shape(&mut placed.object, shape);
        }
        placed
    }
}

/// Draws a line the way `shape` says.
pub(super) fn set_line_shape(object: &mut Object, (rising, across, down): LineShape) {
    object.kind = ObjectKind::Shape(Shape::Line { rising });
    object.flip_horizontal = across;
    object.flip_vertical = down;
}

/// An object resized by dragging a handle to a point of the page: the
/// handles on the other side stay where they are, as the object is
/// rotated. With `keep`, the object keeps its proportions, a side handle
/// growing it both ways along the side across from it; with `from_center`,
/// the opposite handles move as far the other way, and the center stays
/// where it is, as Option resizes in Pages (OBJ-33).
pub(super) fn resize(
    placed: &PlacedObject,
    handle: Handle,
    point: (f32, f32),
    keep: bool,
    from_center: bool,
) -> Resized {
    let (fx, fy) = placed.to_frame(point.0, point.1);
    let (w, h) = (placed.width, placed.height);
    let (mut l, mut t, mut r, mut b) = (0.0, 0.0, w, h);
    let mut shape = None;
    // A gallery has a least size, which one that is smaller still keeps.
    let (least_w, least_h) = match placed.object.kind {
        ObjectKind::Gallery(_) => (
            w.min(Gallery::LEAST.0 as f32),
            h.min(Gallery::LEAST.1 as f32),
        ),
        _ => (SMALLEST, SMALLEST),
    };
    match handle {
        Handle::Start | Handle::End => {
            let (start, end) = line_ends(placed);
            let (a, z) = if handle == Handle::Start {
                ((fx, fy), end)
            } else {
                (start, (fx, fy))
            };
            l = a.0.min(z.0);
            r = a.0.max(z.0);
            t = a.1.min(z.1);
            b = a.1.max(z.1);
            // The start stays the start, wherever it goes (OBJ-29).
            let mut moved = placed.object.clone();
            moved.set_line_direction(f64::from(z.0 - a.0), f64::from(z.1 - a.1));
            shape = line_shape(&moved);
        }
        _ => {
            let (across, down) = handle.sides();
            let (moves_left, moves_right) = (across == Some(false), across == Some(true));
            let (moves_top, moves_bottom) = (down == Some(false), down == Some(true));
            if moves_left {
                l = fx.min(r - least_w);
            }
            if moves_right {
                r = fx.max(l + least_w);
            }
            if moves_top {
                t = fy.min(b - least_h);
            }
            if moves_bottom {
                b = fy.max(t + least_h);
            }
            if from_center {
                // The other edge mirrors the one dragged about the center.
                let mirrored = |near: f32, size: f32, least: f32| {
                    let half = (size / 2.0 - near).abs().max(least / 2.0);
                    (size / 2.0 - half, size / 2.0 + half)
                };
                if moves_left {
                    (l, r) = mirrored(l, w, least_w);
                } else if moves_right {
                    (l, r) = mirrored(r, w, least_w);
                }
                if moves_top {
                    (t, b) = mirrored(t, h, least_h);
                } else if moves_bottom {
                    (t, b) = mirrored(b, h, least_h);
                }
            }
            let (across, down) = (across.is_some(), down.is_some());
            if keep && w > 0.0 && h > 0.0 {
                let scale = match (across, down) {
                    (true, false) => (r - l) / w,
                    (false, true) => (b - t) / h,
                    _ => ((r - l) / w).max((b - t) / h),
                };
                let scale = match placed.object.kind {
                    ObjectKind::Gallery(_) => scale.max(least_w / w).max(least_h / h),
                    _ => scale,
                };
                let (nw, nh) = (w * scale, h * scale);
                if from_center || !across {
                    (l, r) = ((w - nw) / 2.0, (w + nw) / 2.0);
                } else if moves_left {
                    l = r - nw;
                } else {
                    r = l + nw;
                }
                if from_center || !down {
                    (t, b) = ((h - nh) / 2.0, (h + nh) / 2.0);
                } else if moves_top {
                    t = b - nh;
                } else {
                    b = t + nh;
                }
            }
        }
    }
    let (nw, nh) = (r - l, b - t);
    let (cx, cy) = placed.to_page((l + r) / 2.0, (t + b) / 2.0);
    (cx - nw / 2.0, cy - nh / 2.0, nw, nh, shape)
}

/// A move kept across, down or at 45 degrees, as Shift keeps it in Pages
/// (OBJ-23): the direction nearest to the pointer's, as far along it as
/// the pointer went.
pub(super) fn constrained(dx: f32, dy: f32) -> (f32, f32) {
    let step = std::f32::consts::FRAC_PI_4;
    let angle = (dy.atan2(dx) / step).round() * step;
    let along = dx * angle.cos() + dy * angle.sin();
    let (x, y) = (along * angle.cos(), along * angle.sin());
    // Straight across or down stays exactly so.
    let clean = |v: f32| if v.abs() < 1e-4 { 0.0 } else { v };
    (clean(x), clean(y))
}

/// A length as a drag tells it.
pub(super) fn length_text(points: f32, units: Units) -> String {
    let digits = units.digits() as usize;
    let size = f64::from(points) / units.points();
    format!("{size:.digits$} {}", units.symbol())
}

/// What a drag tells next to the pointer, as Pages shows it while the
/// preference is on (OBJ-23): where the objects moved are, how big the
/// object resized is, or how far the object is turned.
pub(super) fn drag_text(kind: DragKind, preview: &[Placement], units: Units) -> Option<String> {
    let length = |points| length_text(points, units);
    let first = preview.first()?;
    Some(match kind {
        DragKind::Move => {
            let on_page = preview.iter().filter(|p| p.page == first.page);
            let x = on_page.clone().map(|p| p.x).fold(f32::MAX, f32::min);
            let y = on_page.map(|p| p.y).fold(f32::MAX, f32::min);
            format!("x: {}  y: {}", length(x), length(y))
        }
        DragKind::Resize(_) => {
            format!("w: {}  h: {}", length(first.width), length(first.height))
        }
        DragKind::Rotate(_) => format!("{:.0}°", f64::from(first.rotation) / 100.0),
    })
}

/// The handle across from one of a frame.
pub(super) fn opposite(handle: Handle) -> Handle {
    let at = BOX_HANDLES.iter().position(|h| *h == handle);
    at.map_or(handle, |i| BOX_HANDLES[(i + 4) % 8])
}

/// An object turned by dragging `handle` from one point of the page to
/// another around the handle across from it, as Option with Command turns
/// it in Pages: where its frame goes, and its rotation (B-124 AC-16).
pub(super) fn rotate_across(
    placed: &PlacedObject,
    handle: Handle,
    from: (f32, f32),
    to: (f32, f32),
    steps: bool,
) -> (f32, f32, i32) {
    let (fx, fy) = handle_spot(placed, opposite(handle));
    let pivot = placed.to_page(fx, fy);
    let rotation = rotate(placed, pivot, from, to, steps);
    let mut turned = placed.clone();
    turned.object.rotation = rotation;
    // The frame turns about its center: move it for the pivot to stay.
    let (px, py) = turned.to_page(fx, fy);
    (placed.x + pivot.0 - px, placed.y + pivot.1 - py, rotation)
}

/// The rotation of an object turned by dragging from one point of the
/// page to another around `pivot`, in hundredths of a degree; by
/// steps of 45 degrees with `steps`.
pub(super) fn rotate(
    placed: &PlacedObject,
    (cx, cy): (f32, f32),
    from: (f32, f32),
    to: (f32, f32),
    steps: bool,
) -> i32 {
    // Counterclockwise, on a page whose heights go down.
    let angle = |(x, y): (f32, f32)| (cy - y).atan2(x - cx);
    let turn = (angle(to) - angle(from)).to_degrees();
    let mut rotation = placed.object.rotation + (turn * 100.0).round() as i32;
    if steps {
        rotation = (rotation as f32 / 4500.0).round() as i32 * 4500;
    }
    rotation.rem_euclid(36_000)
}

#[cfg(test)]
mod tests {
    use super::super::TextEditor;
    use super::super::object_inserts::NewShape;
    use desk_model::{Frame, Length};

    use super::*;

    fn placed(rotation: i32, shape: Shape) -> PlacedObject {
        let mut object = Object::new(
            NodeId::new(1).unwrap(),
            ObjectKind::Shape(shape),
            Frame::from_pt(100.0, 100.0, 100.0, 50.0),
        );
        object.rotation = rotation;
        let mut editor = desk_model::Editor::new(desk_model::Document::new_word_processing());
        editor.edit("Add", |e| e.add_object(object)).unwrap();
        let layout = crate::lay_out(editor.document());
        layout.pages[0].objects[0].clone()
    }

    fn near(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
        (a.0 - b.0).abs() < 0.01
            && (a.1 - b.1).abs() < 0.01
            && (a.2 - b.2).abs() < 0.01
            && (a.3 - b.3).abs() < 0.01
    }

    #[test]
    fn obj_33_handles_resize_from_the_other_side() {
        let flat = placed(0, Shape::Rectangle);
        let (x, y, w, h, _) = resize(&flat, Handle::BottomRight, (250.0, 170.0), false, false);
        assert!(near((x, y, w, h), (100.0, 100.0, 150.0, 70.0)));
        let (x, y, w, h, _) = resize(&flat, Handle::Left, (80.0, 0.0), false, false);
        assert!(near((x, y, w, h), (80.0, 100.0, 120.0, 50.0)));
        // Shift keeps the proportions, from the corner across.
        let (x, y, w, h, _) = resize(&flat, Handle::TopLeft, (0.0, 90.0), true, false);
        assert!(near((x, y, w, h), (0.0, 50.0, 200.0, 100.0)));
        // Alt keeps the center where it is, with Shift too.
        let (x, y, w, h, _) = resize(&flat, Handle::BottomRight, (250.0, 170.0), false, true);
        assert!(near((x, y, w, h), (50.0, 80.0, 200.0, 90.0)));
        let (x, y, w, h, _) = resize(&flat, Handle::TopLeft, (0.0, 90.0), true, true);
        assert!(near((x, y, w, h), (0.0, 50.0, 300.0, 150.0)));
        let (x, y, w, h, _) = resize(&flat, Handle::Top, (0.0, 110.0), false, true);
        assert!(near((x, y, w, h), (100.0, 110.0, 100.0, 30.0)));
        // A side handle in proportion grows the object both ways along the
        // side across from it (B-124 AC-10).
        let (x, y, w, h, _) = resize(&flat, Handle::Right, (300.0, 0.0), true, false);
        assert!(near((x, y, w, h), (100.0, 75.0, 200.0, 100.0)));
        let (x, y, w, h, _) = resize(&flat, Handle::Bottom, (0.0, 200.0), true, false);
        assert!(near((x, y, w, h), (50.0, 100.0, 200.0, 100.0)));
        // Turned a quarter, the right handle is at the top: dragging it up
        // makes the object wider, with its bottom where it was.
        let standing = placed(9000, Shape::Rectangle);
        let (hx, hy) = handles(&standing)[3].1;
        assert!((hx - 150.0).abs() < 0.01 && (hy - 75.0).abs() < 0.01);
        let (x, y, w, h, _) = resize(&standing, Handle::Right, (150.0, 55.0), false, false);
        assert!(near((x, y, w, h), (90.0, 90.0, 120.0, 50.0)));
    }

    /// AC-8 of docs/specs/B-124-shapes-and-lines.md.
    #[test]
    fn obj_34_rotate_gives_the_angle_a_line_goes_at() {
        crate::with_gtk(|| {
            let document = desk_model::Document::new_word_processing();
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            let angle = || editor.object_info().unwrap().measures.rotation;
            editor.insert_shape(NewShape::Line);
            assert_eq!(angle(), Some(4_500));
            // One that goes across, and is turned to stand.
            editor.set_object("Resize", |line| {
                line.frame.height = Length::ZERO;
                line.set_line_direction(100.0, 0.0);
            });
            assert_eq!(angle(), Some(0));
            editor.set_object("Rotate", |line| line.turn_to(9_000));
            assert_eq!(angle(), Some(9_000));
            assert_eq!(editor.object_info().unwrap().object.rotation, 9_000);
            // One that goes down and to the left is turned to stand too.
            editor.set_object("Resize", |line| {
                line.rotation = 0;
                line.frame.height = line.frame.width;
                line.set_line_direction(-100.0, 100.0);
            });
            assert_eq!(angle(), Some(22_500));
            editor.set_object("Rotate", |line| line.turn_to(9_000));
            assert_eq!(angle(), Some(9_000));
            assert_eq!(editor.object_info().unwrap().object.rotation, 22_500);
        });
    }

    #[test]
    fn obj_33_a_handle_shows_the_way_it_resizes() {
        let flat = placed(0, Shape::Rectangle);
        let pointers = BOX_HANDLES.map(|h| handle_pointer(&flat, h));
        assert_eq!(
            pointers,
            [
                "nw-resize",
                "n-resize",
                "ne-resize",
                "e-resize",
                "se-resize",
                "s-resize",
                "sw-resize",
                "w-resize"
            ]
        );
        // Turned a quarter counterclockwise, the right handle is at the
        // top and the top right one at the top left.
        let standing = placed(9000, Shape::Rectangle);
        assert_eq!(handle_pointer(&standing, Handle::Right), "n-resize");
        assert_eq!(handle_pointer(&standing, Handle::TopRight), "nw-resize");
        // Turned an eighth, the right handle points up and right.
        let leaning = placed(4500, Shape::Rectangle);
        assert_eq!(handle_pointer(&leaning, Handle::Right), "ne-resize");
        // The ends of a line are put on a point.
        let line = placed(0, Shape::Line { rising: false });
        assert_eq!(handle_pointer(&line, Handle::End), "crosshair");
    }

    #[test]
    fn obj_23_a_drag_tells_where_the_objects_go() {
        let square = placed(0, Shape::Rectangle);
        let mut placement = Placement::of(0, &square);
        placement.x = 72.0;
        placement.y = 36.0;
        placement.rotation = 4500;
        let preview = [placement];
        assert_eq!(
            drag_text(DragKind::Move, &preview, Units::Points).as_deref(),
            Some("x: 72.0 pt  y: 36.0 pt")
        );
        assert_eq!(
            drag_text(DragKind::Resize(Handle::Right), &preview, Units::Inches).as_deref(),
            Some("w: 1.39 in  h: 0.69 in")
        );
        assert_eq!(
            drag_text(DragKind::Rotate(Handle::Top), &preview, Units::Points).as_deref(),
            Some("45°")
        );
    }

    #[test]
    fn obj_23_shift_keeps_a_move_across_down_or_at_45_degrees() {
        let near =
            |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01;
        assert_eq!(constrained(30.0, 4.0), (30.0, 0.0));
        assert_eq!(constrained(-3.0, -40.0), (0.0, -40.0));
        // Nearer the diagonal than either axis: along it.
        let (x, y) = constrained(30.0, 20.0);
        assert!(near((x, y), (25.0, 25.0)), "{x} {y}");
        let (x, y) = constrained(-20.0, 30.0);
        assert!(near((x, y), (-25.0, 25.0)), "{x} {y}");
    }

    #[test]
    fn obj_29_the_handles_of_a_flipped_line_sit_on_its_ends() {
        let mut line = placed(0, Shape::Line { rising: false });
        let ends = |l: &PlacedObject| {
            let h = handles(l);
            (h[0].1, h[1].1)
        };
        let (start, end) = ends(&line);
        line.object.flip_horizontal = true;
        let (flipped_start, flipped_end) = ends(&line);
        // Flipped across, the start is where the top right corner is.
        assert!((flipped_start.0 - end.0).abs() < 0.01 && (flipped_start.1 - start.1).abs() < 0.01);
        assert!((flipped_end.0 - start.0).abs() < 0.01 && (flipped_end.1 - end.1).abs() < 0.01);
        // Dragging the end of the flipped line keeps it flipped.
        let (x, y, w, h, shape) = resize(&line, Handle::End, (start.0 - 20.0, end.1), false, false);
        assert!(near(
            (x, y, w, h),
            (
                start.0 - 20.0,
                start.1,
                end.0 - start.0 + 20.0,
                end.1 - start.1
            )
        ));
        assert_eq!(shape, Some((false, true, false)));
    }

    #[test]
    fn obj_33_the_ends_of_a_line_move_and_it_turns() {
        let line = placed(0, Shape::Line { rising: false });
        // Dragged to the left of its start, the end stays the end: the
        // line flips across instead of trading its ends (OBJ-29).
        let (x, y, w, h, shape) = resize(&line, Handle::End, (50.0, 20.0), false, false);
        assert!(near((x, y, w, h), (50.0, 20.0, 50.0, 80.0)));
        assert_eq!(shape, Some((true, true, false)));
        let (x, y, w, h, shape) = resize(&line, Handle::End, (50.0, 180.0), false, false);
        assert!(near((x, y, w, h), (50.0, 100.0, 50.0, 80.0)));
        assert_eq!(shape, Some((false, true, false)));
        let (_, _, _, _, shape) = resize(&line, Handle::End, (250.0, 180.0), false, false);
        assert_eq!(shape, Some((false, false, false)));
        let square = placed(0, Shape::Rectangle);
        let (cx, cy) = square.center();
        // From the right of the center up to above it: a quarter turn
        // counterclockwise, and by steps of 45 degrees with Shift.
        assert_eq!(
            rotate(&square, (cx, cy), (cx + 50.0, cy), (cx, cy - 50.0), false),
            9000
        );
        assert_eq!(
            rotate(
                &square,
                (cx, cy),
                (cx + 50.0, cy),
                (cx + 50.0, cy - 30.0),
                true
            ),
            4500
        );
        assert_eq!(
            rotate(&square, (cx, cy), (cx + 50.0, cy), (cx, cy + 50.0), false),
            27_000
        );
    }
}
