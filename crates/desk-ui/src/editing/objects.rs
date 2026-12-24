// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Objects selected, moved, resized and rotated on the pages, as in Pages
//! (OBJ-04, OBJ-06, OBJ-07, OBJ-21, OBJ-23,
//! OBJ-24, OBJ-26, OBJ-27, OBJ-33).
//!
//! A click on an object selects it, with its outline and eight handles;
//! Shift or Ctrl and a click add it to the selection or take it out. A
//! drag of an object moves the selected ones, snapping to the edges and
//! the middle of the page and of the other objects, with blue guides;
//! Shift keeps it straight across, down or at 45 degrees. A drag of a handle resizes the
//! object, keeping its proportions with Shift; with Ctrl it rotates the
//! object around its center, by steps of 45 degrees with Shift. The drag
//! shows the outline where the objects go, and becomes one action of the
//! history when it ends. The arrows nudge the selected objects by a point,
//! or ten with Shift; Delete removes them and Escape deselects them.

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::Arc;

use desk_layout::{DocumentLayout, PlacedObject, object_at};
use desk_model::{
    Adjustments, Anchor, Connection, ConnectionKind, Distribution, Document, Edit, Fill, Frame,
    Gallery, GraphicStyle, Layer, Length, LineEnd, ModelError, NodeId, Object, ObjectAlignment,
    ObjectKind, ObjectShadow, ObjectStyleKind, Paragraph, Rgba, Run, ShadowKind, Shape, Story,
    Stroke, TextBox, Wrap,
};
use gtk::gdk;

use super::snaps::Snaps;
use super::{TextEditor, player};
use crate::preferences::Units;
use crate::view::{DragLabel, ObjectMark};

/// How near the pointer has to be to a handle or a line, in pixels.
pub(super) const REACH: f64 = 5.0;
/// How near an edge has to be to another for a drag to snap it, in
/// pixels.
const SNAP: f64 = 6.0;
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
fn line(object: &Object) -> Option<bool> {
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
fn line_shape(object: &Object) -> Option<LineShape> {
    line(object).map(|rising| (rising, object.flip_horizontal, object.flip_vertical))
}

/// The ends of a line, in the coordinates of its frame, flipped as the
/// line is drawn: the start first.
fn line_ends(placed: &PlacedObject) -> ((f32, f32), (f32, f32)) {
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
    } else if matches!(placed.object.kind, ObjectKind::Equation(_)) {
        &[Handle::Left, Handle::Right]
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
fn turns_by(object: &Object, handle: Handle) -> bool {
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

/// The outline and the handles of a selected object.
pub(super) fn mark(page: usize, placed: &PlacedObject) -> ObjectMark {
    let to_page = |(x, y): (f32, f32)| {
        let (x, y) = placed.to_page(x, y);
        (f64::from(x), f64::from(y))
    };
    let (w, h) = (placed.width, placed.height);
    let outline = match line(&placed.object) {
        _ if connection_spots(placed).is_some() => {
            let segments = match &placed.object.kind {
                ObjectKind::Shape(shape) => {
                    desk_model::flattened(&shape.outline(f64::from(w), f64::from(h)))
                }
                _ => Vec::new(),
            };
            let last = segments.last().map(|s| s.1);
            segments
                .iter()
                .map(|s| s.0)
                .chain(last)
                .map(|(x, y)| to_page((x as f32, y as f32)))
                .collect()
        }
        Some(_) => {
            let (a, b) = line_ends(placed);
            vec![to_page(a), to_page(b)]
        }
        // A sound has a ring.
        None if player::is_sound(&placed.object) => Vec::new(),
        None => [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]
            .into_iter()
            .map(to_page)
            .collect(),
    };
    // The middle of a connection line is a control, as those of a shape.
    let (controls, handles): (Vec<_>, Vec<_>) = handles(placed)
        .into_iter()
        .partition(|(h, _)| *h == Handle::Bend && !placed.object.locked);
    let spots = |handles: Vec<(Handle, (f32, f32))>| {
        let spots = handles.into_iter();
        spots
            .map(|(_, (x, y))| (f64::from(x), f64::from(y)))
            .collect()
    };
    ObjectMark {
        page,
        closed: outline.len() > 2 && connection_spots(placed).is_none(),
        outline,
        handles: spots(handles),
        locked: placed.object.locked,
        holder: false,
        in_line: is_equation_in_text(&placed.object),
        points: false,
        master: placed.object.anchor.is_master(),
        arrows: Vec::new(),
        dots: Vec::new(),
        turn: None,
        controls: spots(controls),
        button: player::sound_button(placed),
    }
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
    fn of(page: usize, placed: &PlacedObject) -> Self {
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
    fn placed(&self, original: &PlacedObject) -> PlacedObject {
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
fn set_line_shape(object: &mut Object, (rising, across, down): LineShape) {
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

/// What a drag tells next to the pointer, as Pages shows it while the
/// preference is on (OBJ-23): where the objects moved are, how big the
/// object resized is, or how far the object is turned.
pub(super) fn drag_text(kind: DragKind, preview: &[Placement], units: Units) -> Option<String> {
    let length = |points: f32| {
        let digits = units.digits() as usize;
        format!(
            "{:.*} {}",
            digits,
            f64::from(points) / units.points(),
            units.symbol()
        )
    };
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
fn opposite(handle: Handle) -> Handle {
    let at = BOX_HANDLES.iter().position(|h| *h == handle);
    at.map_or(handle, |i| BOX_HANDLES[(i + 4) % 8])
}

/// An object turned by dragging `handle` from one point of the page to
/// another around the handle across from it, as Option with Command turns
/// it in Pages: where its frame goes, and its rotation (B-124 AC-16).
fn rotate_across(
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
fn rotate(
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

/// What a drag of objects does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DragKind {
    Move,
    Resize(Handle),
    Rotate(Handle),
}

/// A drag of objects in progress.
#[derive(Clone, Debug)]
pub(super) struct ObjectDrag {
    kind: DragKind,
    /// The page it started on, and where, in points.
    page: usize,
    start: (f32, f32),
    /// The objects dragged, as they were placed when it started, with
    /// their pages.
    objects: Vec<(usize, PlacedObject)>,
    /// Whether Alt is held, so that the drag leaves copies where it
    /// drops and the objects where they were (OBJ-22).
    copying: bool,
    /// Where they go.
    preview: Vec<Placement>,
    /// The mark of a thread it started on, by its page and point, whose
    /// menu opens if the objects stay where they were.
    pub(super) mark: Option<(usize, (f64, f64))>,
}

thread_local! {
    /// The page where an object was last pressed. An object of a master
    /// shows on several pages, and is found on that one when it is there.
    static PRESSED_ON: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// An object inside a placed group, at any depth, as it shows.
fn member(group: &PlacedObject, id: NodeId) -> Option<PlacedObject> {
    group.object.member(id)?;
    let mut members = group.members();
    let at = members
        .iter()
        .position(|m| m.object.id == id || m.object.member(id).is_some())?;
    let found = members.swap_remove(at);
    if found.object.id == id {
        Some(found)
    } else {
        member(&found, id)
    }
}

/// An object of a layout with its page, by identifier.
///
/// One inside a group is as it shows, turned and flipped with the group.
pub(super) fn find(layout: &DocumentLayout, id: NodeId) -> Option<(usize, Cow<'_, PlacedObject>)> {
    let on_page = |on: usize| {
        let objects = &layout.pages.get(on)?.objects;
        let own = objects.iter().find(|o| o.object.id == id);
        own.map(Cow::Borrowed)
            .or_else(|| objects.iter().find_map(|o| member(o, id)).map(Cow::Owned))
            .map(|placed| (on, placed))
    };
    PRESSED_ON
        .get()
        .and_then(on_page)
        .or_else(|| (0..layout.pages.len()).find_map(on_page))
}

/// The selected objects of each page, with every object of the page that
/// has a place in its order: those in the text have none. An object of a
/// section layout, which shows on many pages, counts on the first.
fn orders(layout: &DocumentLayout, selected: &[NodeId]) -> Vec<(Vec<NodeId>, HashSet<NodeId>)> {
    let mut left: HashSet<NodeId> = selected.iter().copied().collect();
    let mut pages = Vec::new();
    for page in &layout.pages {
        let placed = page
            .objects
            .iter()
            .filter(|o| o.object.anchor != Anchor::InText);
        let on_page: HashSet<NodeId> = placed.map(|o| o.object.id).collect();
        let chosen: Vec<NodeId> = on_page
            .iter()
            .copied()
            .filter(|id| left.remove(id))
            .collect();
        if !chosen.is_empty() {
            pages.push((chosen, on_page));
        }
        if left.is_empty() {
            break;
        }
    }
    pages
}

/// Whether a point of a page is on a line of its text.
pub(super) fn on_text(layout: &DocumentLayout, page: usize, x: f32, y: f32) -> bool {
    layout.pages.get(page).is_some_and(|page| {
        page.lines.iter().any(|l| {
            let left = l.origin.0 + l.line.x;
            y >= l.top() && y <= l.bottom() && x >= left && x <= left + l.line.width
        })
    })
}

/// Which objects behind the text a press can select: those sent to the
/// background and those of the masters of the sections, each only once
/// the Arrange menu makes them selectable (OBJ-25, EST-21).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selectable {
    /// Objects behind the text.
    pub background: bool,
    /// Objects of the masters.
    pub masters: bool,
}

impl Selectable {
    /// Whether a press can select an object.
    pub(super) fn allows(self, object: &Object) -> bool {
        if object.anchor.is_master() {
            self.masters
        } else if object.wrap == Wrap::Behind {
            self.background
        } else {
            true
        }
    }
}

/// The object a press on a page lands on: the frontmost under it, or one
/// behind the text that can be selected, where no text is.
pub(super) fn hit(
    layout: &DocumentLayout,
    page: usize,
    x: f32,
    y: f32,
    reach: f32,
    selectable: Selectable,
) -> Option<NodeId> {
    let objects = &layout.pages.get(page)?.objects;
    let index = object_at(objects, x, y, reach, false).or_else(|| {
        if on_text(layout, page, x, y) {
            return None;
        }
        objects
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, o)| selectable.allows(&o.object))
            .find(|(_, o)| o.contains(x, y, reach))
            .map(|(i, _)| i)
    })?;
    Some(objects[index].object.id)
}

/// The object that a press on a page lands on, as [`hit`] finds it, or
/// one inside a group: the group that holds the selected objects gives its
/// own, and a double click, `deeper`, goes into one group more. A locked
/// group is not entered (B-124 AC-18).
pub(super) fn pressed(
    state: &super::State,
    (page, x, y): (usize, f32, f32),
    reach: f32,
    mut deeper: bool,
) -> Option<NodeId> {
    let id = hit(&state.layout, page, x, y, reach, state.selectable)?;
    let objects = &state.layout.pages.get(page)?.objects;
    let mut placed = Cow::Borrowed(objects.iter().find(|o| o.object.id == id)?);
    while !placed.object.locked {
        let inside = |id: &NodeId| placed.object.member(*id).is_some();
        if !state.objects.first().is_some_and(inside) && !std::mem::take(&mut deeper) {
            break;
        }
        let under = |m: &PlacedObject| m.contains(x, y, reach);
        let Some(member) = placed.members().into_iter().rev().find(under) else {
            break;
        };
        placed = Cow::Owned(member);
    }
    Some(placed.object.id)
}

/// The selected objects, or the group of the page that they are inside
/// of.
fn on_the_page(state: &super::State) -> Vec<NodeId> {
    let first = state.objects.first();
    let group = first.and_then(|id| state.editor.document().objects().group_of(*id));
    group.map_or_else(|| state.objects.clone(), |group| vec![group.id])
}

/// The objects of `ids` that are together on the page or in one group,
/// from back to front. Of objects that are not together, those inside
/// groups give their group of the page.
fn together(objects: &desk_model::Objects, ids: &[NodeId]) -> Vec<NodeId> {
    let holder = |id: &NodeId| objects.holder_of(*id).map(|group| group.id);
    let first = ids.first().and_then(holder);
    if let Some(group) = first.and_then(|id| objects.get(id))
        && ids.iter().all(|id| holder(id) == first)
    {
        let members = group.members().iter().map(|m| m.id);
        return members.filter(|id| ids.contains(id)).collect();
    }
    let chosen = |o: &&Object| ids.iter().any(|id| o.id == *id || o.member(*id).is_some());
    objects.iter().filter(chosen).map(|o| o.id).collect()
}

/// Whether an object moves with the text, with a paragraph or in a line.
pub(super) fn moves_with_text(object: &Object) -> bool {
    matches!(object.anchor, Anchor::Paragraph(_) | Anchor::InText)
}

/// The frame of a placed object, from the top left corner of the paper.
fn frame_of(placed: &PlacedObject) -> Frame {
    Frame::from_pt(
        f64::from(placed.x),
        f64::from(placed.y),
        f64::from(placed.width),
        f64::from(placed.height),
    )
}

/// An object given the place a drag left it in, with its anchor and
/// frame in the terms of the document.
fn placed_object(original: &PlacedObject, from_page: usize, placement: &Placement) -> Object {
    let object = &original.object;
    // The frame of an object that moves with a paragraph is measured from
    // the paragraph, which the layout added to it.
    let shift_x = original.x - object.frame.x.to_pt() as f32;
    let shift_y = original.y - object.frame.y.to_pt() as f32;
    let frame = Frame::from_pt(
        f64::from(placement.x - shift_x),
        f64::from(placement.y - shift_y),
        f64::from(placement.width),
        f64::from(placement.height),
    );
    let mut changed = desk_model::reframed(object, frame);
    if placement.page != from_page {
        match object.anchor {
            Anchor::Page(_) => changed.anchor = Anchor::Page(placement.page as u32),
            // It goes to the page, where it takes another paragraph.
            Anchor::Paragraph(_) => {
                let (dx, dy) = (f64::from(shift_x), f64::from(shift_y));
                changed =
                    desk_model::translated(&changed, Length::from_pt(dx), Length::from_pt(dy));
                changed.anchor = Anchor::Page(placement.page as u32);
            }
            _ => {}
        }
    }
    changed.rotation = placement.rotation;
    if let Some(shape) = placement.line {
        set_line_shape(&mut changed, shape);
    }
    changed
}

/// The frame of an object of a size in the middle of a box, given by its
/// left, top, right and bottom, and never past the top or the left of the
/// page.
fn centered_in((x0, y0, x1, y1): (f64, f64, f64, f64), (w, h): (f64, f64)) -> Frame {
    Frame::from_pt(
        ((x0 + x1 - w) / 2.0).max(0.0),
        ((y0 + y1 - h) / 2.0).max(0.0),
        w,
        h,
    )
}

/// A shape to save to My Shapes: its outline, the size of its frame in
/// points, and whether it is flipped across and up and down (W113).
pub type ShapeToSave = (Shape, (f64, f64), (bool, bool));

/// The shapes that the Insert menu puts on the page (OBJ-08).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewShape {
    Rectangle,
    RoundedRectangle,
    Ellipse,
    Triangle,
    RightTriangle,
    Diamond,
    Arrow,
    DoubleArrow,
    Star,
    Polygon,
    QuoteBubble,
    Callout,
    Line,
    /// A line with an arrowhead at its end, or at both ends.
    ArrowLine {
        both: bool,
    },
    Connection(ConnectionKind),
    TextBox,
}

impl NewShape {
    /// The outline of the shape, as Insert and Mask with Shape make it;
    /// none for a line or a text box.
    pub fn shape(self) -> Option<Shape> {
        let s = desk_model::POLYGON_SCALE;
        let polygon = |points: &[(i32, i32)]| Shape::Polygon(Arc::from(points));
        Some(match self {
            Self::Rectangle => Shape::Rectangle,
            Self::RoundedRectangle => Shape::RoundedRectangle {
                radius: Length::from_points(10),
            },
            Self::Ellipse => Shape::Ellipse,
            Self::Triangle => Shape::triangle(),
            Self::RightTriangle => polygon(&[(0, 0), (s, s), (0, s)]),
            Self::Diamond => polygon(&[(s / 2, 0), (s, s / 2), (s / 2, s), (0, s / 2)]),
            Self::Arrow => Shape::arrow(false),
            Self::DoubleArrow => Shape::arrow(true),
            Self::Star => Shape::star(),
            Self::Polygon => Shape::regular_polygon(),
            Self::QuoteBubble => Shape::balloon(true),
            Self::Callout => Shape::balloon(false),
            Self::Line | Self::ArrowLine { .. } | Self::Connection(_) | Self::TextBox => {
                return None;
            }
        })
    }
}

/// The look that a new object of a kind takes, and that Reapply Defaults
/// to Selection gives back (VMI-02): a shape is filled with the blue of
/// Pages and outlined in black, a line is black, and a text box, a
/// picture or a movie has neither.
pub fn default_style(kind: &ObjectKind) -> GraphicStyle {
    let line = Stroke::new(Rgba::BLACK, Length::from_points(1));
    let mut style = GraphicStyle::default();
    if let ObjectKind::Shape(shape) = kind {
        style.stroke = Some(line);
        if !shape.is_line() && !matches!(shape, Shape::Connection(_)) {
            style.fill = Some(Fill::Color(Rgba::rgb(0x6c, 0x9f, 0xd8)));
        }
    }
    style
}

/// The lines between the text boxes linked with `ids`, from the end of
/// each box to the start of the next, where both are on the same page
/// (VMI-03).
fn connection_marks(
    document: &Document,
    layout: &DocumentLayout,
    ids: &[NodeId],
) -> Vec<ObjectMark> {
    let mut chains: Vec<Vec<NodeId>> = Vec::new();
    for &id in ids {
        if !matches!(
            document.objects().get(id).map(|o| &o.kind),
            Some(ObjectKind::TextBox(_))
        ) {
            continue;
        }
        let chain = document.text_box_chain(document.text_box_head(id));
        if chain.len() > 1 && !chains.contains(&chain) {
            chains.push(chain);
        }
    }
    let mut marks = Vec::new();
    for chain in chains {
        for pair in chain.windows(2) {
            let (Some((page, from)), Some((to_page, to))) =
                (find(layout, pair[0]), find(layout, pair[1]))
            else {
                continue;
            };
            if page != to_page {
                continue;
            }
            let out = from.to_page(from.width, from.height);
            let into = to.to_page(0.0, 0.0);
            marks.push(ObjectMark {
                page,
                outline: vec![
                    (f64::from(out.0), f64::from(out.1)),
                    (f64::from(into.0), f64::from(into.1)),
                ],
                closed: false,
                handles: Vec::new(),
                locked: false,
                holder: false,
                in_line: false,
                points: false,
                master: false,
                arrows: Vec::new(),
                dots: Vec::new(),
                turn: None,
                controls: Vec::new(),
                button: None,
            });
        }
    }
    marks
}

/// What the Metrics and Wrap inspectors show of the selected objects.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectInfo {
    /// The first selected object, as it shows on the page when it is
    /// inside a group, and else as the document has it. A line comes after
    /// the other objects, which have all that a line has and more.
    pub object: Object,
    /// All the selected objects, as they show on the page.
    pub objects: Vec<Object>,
    /// Its frame as placed on its page, in points.
    pub frame: (f64, f64, f64, f64),
    /// How many objects are selected.
    pub count: usize,
    /// Whether they are inside a group.
    pub inside: bool,
    /// Whether every selected object moves with a page, so that they can
    /// be grouped.
    pub same_anchor: bool,
    /// Whether they move with the text: none when some do and some stay on
    /// their page.
    pub with_text: Option<bool>,
    /// The object styles that the selected objects take.
    pub styles: ObjectStylesInfo,
    /// Whether every selected object is locked.
    pub all_locked: bool,
    /// Whether a selected object can be turned and flipped: a table, a
    /// chart, an image gallery and a sound stay upright, as in iWork.
    pub turns: bool,
    /// Whether some of the objects can be turned to an angle.
    pub rotates: bool,
    /// The measures of the selected objects.
    pub measures: Measures,
}

/// What the Metrics group shows of the selected objects, in points and in
/// hundredths of a degree: none where they differ.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measures {
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub rotation: Option<i32>,
    /// Constrain Proportions.
    pub proportions: Option<bool>,
    /// Whether Constrain Proportions can change: not that of a table, nor of
    /// equations and 3D objects alone.
    pub chooses_proportions: bool,
    /// The way that the connection lines among them go, whichever way a
    /// corner turns.
    pub connection: Option<ConnectionKind>,
    /// How far from the objects they join the connection lines keep their
    /// starts and their ends.
    pub offsets: [Option<f64>; 2],
}

impl Measures {
    fn of(objects: &[(&Object, Bounds)]) -> Self {
        /// The value of all, or none when they differ.
        fn same<T: Copy>(
            mut values: impl Iterator<Item = T>,
            eq: impl Fn(T, T) -> bool,
        ) -> Option<T> {
            let first = values.next()?;
            values.all(|v| eq(first, v)).then_some(first)
        }
        // A thousandth of a point is what a length keeps.
        let length = |of: fn(&Bounds) -> f64| {
            same(objects.iter().map(|(_, b)| of(b)), |a, b| {
                (a - b).abs() < 0.001
            })
        };
        let lines = || {
            objects.iter().filter_map(|(o, _)| match &o.kind {
                ObjectKind::Shape(Shape::Connection(line)) => Some(line),
                _ => None,
            })
        };
        let is = |f: fn(&ObjectKind) -> bool| move |(o, _): &(&Object, Bounds)| f(&o.kind);
        Self {
            x: length(|b| b.0),
            y: length(|b| b.1),
            width: length(|b| b.2),
            height: length(|b| b.3),
            rotation: same(objects.iter().map(|(o, _)| o.angle()), |a, b| a == b),
            proportions: same(
                objects.iter().map(|(o, _)| o.keeps_proportions()),
                |a, b| a == b,
            ),
            chooses_proportions: !objects
                .iter()
                .any(is(|k| matches!(k, ObjectKind::Table(_))))
                && !objects.iter().all(is(|k| {
                    matches!(k, ObjectKind::Equation(_) | ObjectKind::Model(_))
                })),
            connection: same(lines().map(|line| line.kind.any_way()), |a, b| a == b),
            offsets: [
                same(lines().map(|line| line.start_offset.to_pt()), |a, b| a == b),
                same(lines().map(|line| line.end_offset.to_pt()), |a, b| a == b),
            ],
        }
    }
}

/// A frame: its left, its top, its width and its height, in points.
type Bounds = (f64, f64, f64, f64);

/// The object styles of the kind of the first selected object that has
/// any, as the Inspector shows them (MOD-04).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObjectStylesInfo {
    /// The styles of the kind, in order.
    pub styles: Vec<desk_model::ObjectStyle>,
    /// The default of the kind.
    pub default: Option<desk_model::StyleId>,
    /// The style that the object took, if it took one.
    pub current: Option<desk_model::StyleId>,
    /// Whether the object no longer looks as its style.
    pub modified: bool,
    /// Whether the selected objects took different styles.
    pub different: bool,
}

/// The first of some objects that object styles apply to, with its kind of
/// styles. A line comes after the others, as its styles are for lines alone.
fn styled<'a>(document: &'a Document, ids: &[NodeId]) -> Option<(&'a Object, ObjectStyleKind)> {
    ids.iter()
        .filter_map(|id| {
            let object = document.objects().get(*id)?;
            Some((object, ObjectStyleKind::of(&object.kind)?))
        })
        .min_by_key(|(_, kind)| *kind == ObjectStyleKind::Line)
}

impl ObjectStylesInfo {
    fn of(document: &Document, ids: &[NodeId]) -> Self {
        let Some((object, kind)) = styled(document, ids) else {
            return Self::default();
        };
        let styles = document.object_styles();
        let taken = |object| document.object_style_of(object).map(|(s, _)| s.id);
        let different = ids
            .iter()
            .filter_map(|id| document.objects().get(*id))
            .any(|o| ObjectStyleKind::of(&o.kind) == Some(kind) && taken(o) != taken(object));
        let current = document.object_style_of(object).filter(|_| !different);
        Self {
            different,
            styles: styles.of_kind(kind).cloned().collect(),
            default: styles.default_for(kind).map(|s| s.id),
            current: current.map(|(s, _)| s.id),
            modified: current.is_some_and(|(_, same)| !same),
        }
    }
}

impl TextEditor {
    /// The box around the objects of a page, in points, which may reach
    /// beyond the page (Zoom to Fit Content, B-027).
    pub fn objects_bounds(&self, page: usize) -> Option<(f64, f64, f64, f64)> {
        let state = self.state.borrow();
        let page_layout = state.layout.pages.get(page)?;
        crate::geometry::bounds(
            page_layout
                .objects
                .iter()
                .flat_map(|placed| mark(page, placed).outline),
        )
    }

    /// The objects selected, from back to front.
    pub fn selected_objects(&self) -> Vec<NodeId> {
        self.state.borrow().objects.clone()
    }

    /// What the pane shows for the objects selected when they are of
    /// different kinds (OBJ-30).
    pub fn different_kinds(&self) -> Option<crate::inspector::Context> {
        let state = self.state.borrow();
        let objects = state.editor.document().objects();
        let selected = state.objects.iter().filter_map(|&id| objects.get(id));
        crate::inspector::Context::of_different(selected)
    }

    /// What the rules of the commands read of the objects selected
    /// (B-168 AC-9): how many, of which kinds, and whether the order of
    /// the objects lets them pass others, as Arrange does.
    pub fn selected_object_state(&self, into: &mut crate::commands::State) {
        use desk_model::{Anchor, ObjectKind, Shape};
        let state = self.state.borrow();
        let objects = state.editor.document().objects();
        let selected: Vec<_> = state
            .objects
            .iter()
            .filter_map(|&id| objects.get(id))
            .collect();
        into.objects = selected.len();
        into.thread = self.thread_place().is_some();
        into.inside = selected
            .first()
            .is_some_and(|o| objects.holder_of(o.id).is_some());
        if selected.is_empty() {
            return;
        }
        for o in &selected {
            let count = |yes: bool| usize::from(yes);
            into.groups += count(matches!(o.kind, ObjectKind::Group(_)));
            into.locked += count(o.locked);
            into.flippable += count(o.kind.turns());
            into.inline += count(!o.locked && o.anchor == Anchor::InText);
            into.with_text += count(!o.locked && moves_with_text(o));
            into.text_box |= selected.len() == 1 && matches!(o.kind, ObjectKind::TextBox(_));
            into.lines += count(ObjectStyleKind::of(&o.kind) == Some(ObjectStyleKind::Line));
            match &o.kind {
                ObjectKind::Shape(Shape::Connection(_)) => into.connections += count(!o.locked),
                ObjectKind::Shape(shape) if !shape.is_line() => {
                    into.shapes += 1;
                    into.compound += count(matches!(shape, Shape::Compound(p) if p.len() > 1));
                }
                ObjectKind::Image(_) => {
                    into.images += 1;
                    into.masked +=
                        count(o.picture.mask.is_some() || o.picture.mask_shape.is_some());
                    into.cleared +=
                        count(!o.picture.alpha.is_empty() || o.picture.alpha_kept.is_some());
                }
                ObjectKind::Media(media) => {
                    into.media += 1;
                    into.sounds += count(media.is_sound());
                }
                ObjectKind::Table(_) => into.tables += 1,
                ObjectKind::Equation(_) => into.equations += 1,
                _ => {}
            }
        }
        // Arrange moves the unlocked objects selected past the others,
        // but those in the text, which have no place in the order.
        // Each page has an order of its own (D-114), and each group.
        let (mut front, mut back) = (true, true);
        let mut passes = |order: Vec<bool>| {
            front &= !order.windows(2).any(|w| w[0] && !w[1]);
            back &= !order.windows(2).any(|w| !w[0] && w[1]);
        };
        if let Some(group) = objects.holder_of(selected[0].id) {
            let chosen = |o: &Object| !o.locked && state.objects.contains(&o.id);
            passes(group.members().iter().map(chosen).collect());
            into.entire = group.members().len() == selected.len();
        }
        for (chosen, page) in orders(&state.layout, &state.objects) {
            let order: Vec<bool> = objects
                .iter()
                .filter(|o| page.contains(&o.id))
                .map(|o| !o.locked && chosen.contains(&o.id))
                .collect();
            passes(order);
        }
        into.front = front;
        into.back = back;
    }

    /// Whether objects are selected, rather than text.
    pub fn has_selected_objects(&self) -> bool {
        !self.state.borrow().objects.is_empty()
    }

    /// Answers a right click: the object under the pointer is selected,
    /// unless it is among the objects selected already, and a click away
    /// from them goes back to the text, as in Pages. Whether an object is
    /// under the pointer (B-168 AC-12).
    pub fn select_object_at(&self, x: f64, y: f64) -> bool {
        // In the text of a box, a header or a note, the click stays in
        // that text.
        if self.story().is_some() {
            return false;
        }
        if let Some((page, px, py)) = self.view.page_at(x, y)
            && self.select_cell_at(page, px as f32, py as f32)
        {
            return true;
        }
        let hit_id = self.view.page_at(x, y).and_then(|(page, px, py)| {
            let state = self.state.borrow();
            let reach = (REACH / self.view.scale()) as f32;
            hit(
                &state.layout,
                page,
                px as f32,
                py as f32,
                reach,
                state.selectable,
            )
        });
        let selected = self.selected_objects();
        match hit_id {
            Some(id) if selected.contains(&id) => {}
            Some(id) => self.select_objects(vec![id]),
            None if !selected.is_empty() => self.select_objects(Vec::new()),
            None => {}
        }
        hit_id.is_some()
    }

    /// Selects objects, or none to go back to the text.
    pub fn select_objects(&self, ids: Vec<NodeId>) {
        let had_cells = self.selected_cells().is_some();
        {
            let mut state = self.state.borrow_mut();
            state.cells = None;
            let mut ids = together(state.editor.document().objects(), &ids);
            // The objects in the flow of Screen View are not selected
            // (PXV-01).
            if state.screen.is_some() {
                ids.clear();
            }
            state.objects = ids;
        }
        if had_cells {
            // The cells are not marked any more.
            self.show_selection();
        }
        self.show_objects();
        self.describe_table_or_chart();
        self.selection_changed();
    }

    /// Draws the outline and the handles of the selected objects, or of
    /// where a drag puts them.
    pub(super) fn show_objects(&self) {
        let scale = self.view.scale();
        let cells = self.sheet_cells().is_some();
        let (marks, mask, guides) = {
            let mut state = self.state.borrow_mut();
            let document = state.editor.document().clone();
            state
                .objects
                .retain(|id| document.objects().get(*id).is_some());
            let mut marks = Vec::new();
            let mut mask = None;
            let edited = state
                .points_edit
                .as_ref()
                .map(super::points::PointsEdit::shapes);
            let edited = edited.unwrap_or_default().to_vec();
            // The group that the selected objects are inside of.
            let holder = state.objects.first();
            let holder = holder.and_then(|id| document.objects().holder_of(*id));
            if let Some((page, group)) = holder.and_then(|group| find(&state.layout, group.id)) {
                marks.push(ObjectMark {
                    handles: Vec::new(),
                    holder: true,
                    ..mark(page, &group)
                });
            }
            match &state.object_drag {
                Some(drag) if drag.objects.len() == drag.preview.len() => {
                    for ((_, original), placement) in drag.objects.iter().zip(&drag.preview) {
                        marks.push(mark(placement.page, &placement.placed(original)));
                    }
                }
                // The table of a sheet has its reference tabs.
                _ if cells => {}
                _ => {
                    for &id in &state.objects {
                        if let Some((page, placed)) = find(&state.layout, id) {
                            let mut marked = mark(page, &placed);
                            // Its points show in place of its frame.
                            if edited.contains(&id) {
                                marked.points = true;
                                marked.handles.clear();
                                marks.push(marked);
                                continue;
                            }
                            // Its mask has the handles.
                            if let Some(edit) = state.mask_edit.as_ref().filter(|e| e.id == id) {
                                marked.points = true;
                                marked.handles.clear();
                                mask = Some(edit.mark(page, &placed));
                            }
                            if let Some(player) = &state.player {
                                marked.button = player.button(&placed);
                            }
                            // The arrows of a gallery selected alone, which
                            // step through it (W111).
                            if state.objects.len() == 1 && !placed.object.locked {
                                let steps = super::gallery::steps(&placed, scale);
                                let shown = placed.object.gallery().map(|g| g.shown_index());
                                marked.arrows = (steps.arrows.into_iter())
                                    .map(|(x, y, on)| ((f64::from(x), f64::from(y)), on))
                                    .collect();
                                marked.dots = (steps.dots.into_iter())
                                    .map(|(x, y, i)| {
                                        ((f64::from(x), f64::from(y)), Some(i) == shown)
                                    })
                                    .collect();
                                // The handle that turns a 3D object (W116).
                                marked.turn = super::model3d::model_handle(&placed)
                                    .map(|(x, y)| (f64::from(x), f64::from(y)));
                                // The controls of a shape (OBJ-11).
                                if state.story.is_none() {
                                    marked.controls.extend(
                                        super::shape_controls::shape_controls(&placed, scale)
                                            .into_iter()
                                            .map(|(.., (x, y))| (f64::from(x), f64::from(y))),
                                    );
                                }
                            }
                            marks.push(marked);
                        }
                    }
                    if state.connection_lines {
                        marks.extend(connection_marks(&document, &state.layout, &state.objects));
                    }
                }
            }
            (marks, mask, state.guides.clone())
        };
        // What is selected on another slide shows its slide (S001).
        if let Some(mark) = marks.first() {
            self.view.turn_to(mark.page);
        }
        self.view.set_object_marks(marks, guides);
        self.view.set_mask_mark(mask);
        self.show_reference_tabs();
        self.show_threads();
        self.show_pins();
    }

    /// What the inspectors show of the selected objects.
    pub fn object_info(&self) -> Option<ObjectInfo> {
        let state = self.state.borrow();
        let first = *state.objects.first()?;
        let document = state.editor.document();
        let shown: Vec<Object> = state
            .objects
            .iter()
            .filter_map(|id| document.objects().shown(*id))
            .collect();
        let object = shown
            .iter()
            .find(|o| !matches!(&o.kind, ObjectKind::Shape(shape) if shape.is_line()))
            .or(shown.first())?
            .clone();
        let placed = |object: &Object| {
            find(&state.layout, object.id).map_or(
                (
                    object.frame.x.to_pt(),
                    object.frame.y.to_pt(),
                    object.frame.width.to_pt(),
                    object.frame.height.to_pt(),
                ),
                |(_, p)| {
                    (
                        f64::from(p.x),
                        f64::from(p.y),
                        f64::from(p.width),
                        f64::from(p.height),
                    )
                },
            )
        };
        let frame = placed(&object);
        // X and Y are those of the box that holds the object as turned.
        let selected: Vec<(&Object, Bounds)> = shown
            .iter()
            .map(|o| {
                let (x, y, w, h) = placed(o);
                let (bx, by, _, _) = desk_model::bounding_box((x, y, w, h), o.rotation);
                (o, (bx, by, w, h))
            })
            .collect();
        let styles = ObjectStylesInfo::of(document, &state.objects);
        let mut measures = Measures::of(&selected);
        // A mask changes with no proportions, as in Pages 16.0 (D-162).
        if state.mask_edit.as_ref().is_some_and(|edit| !edit.picture) {
            measures.proportions = Some(false);
            measures.chooses_proportions = false;
        }
        Some(ObjectInfo {
            frame,
            count: state.objects.len(),
            inside: document.objects().holder_of(first).is_some(),
            same_anchor: selected.windows(2).all(|w| w[0].0.anchor == w[1].0.anchor),
            with_text: selected
                .windows(2)
                .all(|w| moves_with_text(w[0].0) == moves_with_text(w[1].0))
                .then(|| moves_with_text(&object)),
            all_locked: selected.iter().all(|(o, _)| o.locked),
            turns: selected.iter().any(|(o, _)| o.kind.turns()),
            rotates: selected.iter().any(|(o, _)| o.kind.rotates()),
            measures,
            styles,
            object,
            objects: shown,
        })
    }

    /// Changes the selected objects as one action of the history, and
    /// then selects those that `change` gives back, or keeps the
    /// selection when it gives none.
    pub fn arrange_objects(
        &self,
        name: &str,
        change: impl FnOnce(&mut Edit, &[NodeId]) -> Result<Option<Vec<NodeId>>, ModelError>,
    ) {
        let ids = self.selected_objects();
        if ids.is_empty() {
            return;
        }
        let selection = self.selection();
        let depth = self.state.borrow().editor.recorded();
        let result = self
            .state
            .borrow_mut()
            .editor
            .edit(name, |edit| change(edit, &ids));
        self.state.borrow_mut().typing = false;
        match result {
            Ok(selected) => {
                if self.state.borrow().editor.recorded() > depth {
                    self.state.borrow_mut().record(selection, selection);
                    if let Some(selected) = selected {
                        self.state.borrow_mut().objects = selected;
                    }
                    self.after_change(selection);
                }
            }
            Err(error) => gtk::glib::g_warning!("desk", "cannot arrange: {error}"),
        }
    }

    /// Which objects behind the text a press selects.
    pub fn selectable(&self) -> Selectable {
        self.state.borrow().selectable
    }

    /// Makes objects behind the text, or those of the masters, selectable
    /// or not, as the Arrange menu does (OBJ-25, EST-21). Those that are
    /// no longer selectable are no longer selected.
    pub fn set_selectable(&self, selectable: Selectable) {
        let ids = {
            let mut state = self.state.borrow_mut();
            state.selectable = selectable;
            let document = state.editor.document();
            state
                .objects
                .iter()
                .copied()
                .filter(|id| {
                    document
                        .objects()
                        .get(*id)
                        .is_some_and(|o| selectable.allows(o))
                })
                .collect::<Vec<_>>()
        };
        if ids != self.selected_objects() {
            self.select_objects(ids);
        }
    }

    /// Moves the selected floating objects to the master of the section
    /// of their page, where they stay as they are and show on every page
    /// of the section (EST-21): "Move Objects to Section Master".
    pub fn move_objects_to_master(&self) {
        let placed: Vec<(NodeId, Anchor, Frame)> = {
            let state = self.state.borrow();
            on_the_page(&state)
                .iter()
                .filter_map(|&id| {
                    let (page, placed) = find(&state.layout, id)?;
                    let o = &placed.object;
                    if o.anchor == Anchor::InText || o.anchor.is_master() {
                        return None;
                    }
                    let section = state.layout.pages[page].section;
                    let key = state.layout.section_margins.get(section).copied().flatten();
                    // The master of the pages it is on: the first page of
                    // the section, its left pages or the others (EST-19).
                    let (place, _) = desk_layout::margin_of_page(
                        &state.layout,
                        page,
                        desk_model::MarginKind::Header,
                    );
                    Some((id, Anchor::Master(key, place.pages), frame_of(&placed)))
                })
                .collect()
        };
        self.move_objects("Move to Section Master", placed);
    }

    /// Moves the selected objects of a master to the page where they are
    /// selected, as floating objects of that page alone: "Move Objects to
    /// Page".
    pub fn move_objects_to_page(&self) {
        let placed: Vec<(NodeId, Anchor, Frame)> = {
            let state = self.state.borrow();
            on_the_page(&state)
                .iter()
                .filter_map(|&id| {
                    let (page, placed) = find(&state.layout, id)?;
                    placed
                        .object
                        .anchor
                        .is_master()
                        .then(|| (id, Anchor::Page(page as u32), frame_of(&placed)))
                })
                .collect()
        };
        self.move_objects("Move to Page", placed);
    }

    /// Gives objects another anchor, with the frame they have on the page,
    /// and keeps those selected that can still be.
    fn move_objects(&self, name: &str, placed: Vec<(NodeId, Anchor, Frame)>) {
        if placed.is_empty() {
            return;
        }
        let selectable = self.selectable();
        let keep: Vec<NodeId> = placed
            .iter()
            .filter(|(_, anchor, _)| !anchor.is_master() || selectable.masters)
            .map(|(id, ..)| *id)
            .collect();
        self.arrange_objects(name, move |edit, _| {
            for (id, anchor, frame) in placed {
                edit.place_object(id, anchor, frame)?;
            }
            Ok(Some(keep))
        });
    }

    /// Puts the selected objects in the line of the text, or takes them
    /// out of it to float where they are drawn (OBJ-01). An object goes in
    /// the text where its top left corner is, or at the cursor when no
    /// text is there.
    pub fn set_objects_inline(&self, inline: bool) {
        if !inline {
            self.float_objects("Floating", true);
            return;
        }
        let mut targets = Vec::new();
        {
            let state = self.state.borrow();
            let document = state.editor.document();
            let cursor = super::at_spot(document, state.selection.ordered().0).ok();
            for id in self.selected_objects() {
                let Some((page, o)) = find(&state.layout, id) else {
                    continue;
                };
                if o.object.anchor == Anchor::InText {
                    continue;
                }
                let (x, y) = (f64::from(o.x), f64::from(o.y));
                let at = crate::text_nav::hit(&state.layout, page, x, y)
                    .and_then(|spot| super::at_spot(document, spot).ok())
                    .or(cursor);
                targets.extend(at.map(|at| (id, at)));
            }
        }
        if targets.is_empty() {
            return;
        }
        self.arrange_objects("Inline", |edit, _| {
            for (id, at) in targets {
                edit.put_object_in_text(id, at)?;
            }
            Ok(None)
        });
    }

    /// Takes the selected objects out of the lines of the text to float
    /// where they are drawn, moving with the text or, with those that move
    /// with it already, fixed on their page (OBJ-01).
    pub(super) fn float_objects(&self, name: &str, moves: bool) {
        let ids = self.selected_objects();
        let moving = if moves { Vec::new() } else { self.moving(&ids) };
        let in_text: Vec<(NodeId, usize, Length, Length)> = {
            let state = self.state.borrow();
            ids.iter()
                .filter_map(|&id| Some((id, find(&state.layout, id)?)))
                .filter(|(_, (_, o))| o.object.anchor == Anchor::InText)
                .map(|(id, (page, o))| {
                    let length = |v: f32| Length::from_pt(f64::from(v));
                    (id, page, length(o.x), length(o.y))
                })
                .collect()
        };
        if in_text.is_empty() && moving.is_empty() {
            return;
        }
        self.arrange_objects(name, |edit, _| {
            for &(id, page, x, y) in &in_text {
                let Some(object) = edit.document().objects().get(id) else {
                    continue;
                };
                let frame = Frame {
                    x,
                    y,
                    ..object.frame
                };
                edit.float_object(id, edit.document().anchor_on(page), frame)?;
            }
            // They stand where they were, which is not a move (W148).
            edit.untracked(|edit| {
                super::placement::fix_on_pages(edit, &moving)?;
                if moves {
                    let floating: Vec<NodeId> = in_text.iter().map(|o| o.0).collect();
                    super::placement::let_move(edit, &floating)?;
                }
                Ok(())
            })?;
            Ok(None)
        });
    }

    /// Moves the selected objects in front of others or behind them.
    pub fn layer_objects(&self, layer: Layer) {
        let name = match layer {
            Layer::Front => "Bring to Front",
            Layer::Forward => "Bring Forward",
            Layer::Backward => "Send Backward",
            Layer::Back => "Send to Back",
        };
        let pages = {
            let state = self.state.borrow();
            orders(&state.layout, &state.objects)
        };
        let inside = self
            .selected_objects()
            .first()
            .is_some_and(|&id| self.in_group(id));
        self.arrange_objects(name, |edit, ids| {
            if inside {
                edit.layer_objects(ids, |_| true, layer)?;
            }
            for (chosen, page) in &pages {
                edit.layer_objects(chosen, |o| page.contains(&o.id), layer)?;
            }
            Ok(None)
        });
    }

    /// Lines up the selected objects.
    pub fn align_objects(&self, alignment: ObjectAlignment) {
        self.arrange_on_pages("Align", |edit, ids| {
            edit.align_objects(ids, alignment).map(|()| None)
        });
    }

    /// Spreads the selected objects evenly.
    pub fn distribute_objects(&self, distribution: Distribution) {
        self.arrange_on_pages("Distribute", |edit, ids| {
            edit.distribute_objects(ids, distribution).map(|()| None)
        });
    }

    /// Groups the selected objects, and selects the group.
    pub fn group_objects(&self) {
        self.arrange_on_pages("Group", |edit, ids| {
            Ok(edit.group_objects(ids)?.map(|id| vec![id]))
        });
    }

    /// Combines the selected shapes into one, as Format > Shapes and
    /// Lines of Pages 15.4 does, and selects it (W113).
    pub fn combine_shapes(&self, how: desk_model::Combine) {
        let name = match how {
            desk_model::Combine::Unite => "Unite",
            desk_model::Combine::Intersect => "Intersect",
            desk_model::Combine::Subtract => "Subtract",
            desk_model::Combine::Exclude => "Exclude",
        };
        self.arrange_on_pages(name, |edit, ids| {
            Ok(edit.combine_shapes(ids, how)?.map(|id| vec![id]))
        });
    }

    /// Makes each selected shape of several parts into one shape for each
    /// part, and selects them (W113).
    pub fn break_apart_shapes(&self) {
        self.arrange_objects("Break Apart", |edit, ids| {
            let made = edit.break_apart_shapes(ids)?;
            Ok((!made.is_empty()).then_some(made))
        });
    }

    /// Breaks the selected groups into their objects, and selects them.
    pub fn ungroup_objects(&self) {
        self.arrange_objects("Ungroup", |edit, ids| Ok(Some(edit.ungroup_objects(ids)?)));
    }

    /// Locks the selected objects, or unlocks them. Those that move with
    /// the text are not locked, as in Pages.
    pub fn lock_objects(&self, locked: bool) {
        let name = if locked { "Lock" } else { "Unlock" };
        self.arrange_objects(name, |edit, ids| {
            let objects = edit.document().objects();
            let fixed = |id: &NodeId| !objects.get(*id).is_some_and(moves_with_text);
            let ids: Vec<NodeId> = (ids.iter().copied())
                .filter(|id| !locked || fixed(id))
                .collect();
            edit.lock_objects(&ids, locked).map(|()| None)
        });
    }

    /// Flips the selected objects left to right, or upside down.
    pub fn flip_objects(&self, horizontally: bool) {
        let name = if horizontally {
            "Flip Horizontally"
        } else {
            "Flip Vertically"
        };
        self.arrange_objects(name, |edit, ids| {
            edit.flip_objects(ids, horizontally).map(|()| None)
        });
    }

    /// Removes the selected objects, but the locked ones.
    pub fn delete_objects(&self) {
        self.arrange_objects("Delete", |edit, ids| {
            edit.delete_objects(ids)?;
            let left = ids
                .iter()
                .copied()
                .filter(|id| edit.document().objects().get(*id).is_some())
                .collect();
            Ok(Some(left))
        });
    }

    /// Turns on Instant Alpha for the selected picture (OBJ-06): clicks
    /// on it take colors out, and a drag after a click takes out more or
    /// less. Returns whether it is on.
    pub fn start_instant_alpha(&self) -> bool {
        let Some(info) = self.object_info() else {
            return false;
        };
        if info.count != 1
            || info.object.locked
            || !matches!(info.object.kind, ObjectKind::Image(_))
        {
            return false;
        }
        self.stop_editing_mask();
        self.state.borrow_mut().alpha_pick = Some((info.object.id, false));
        gtk::prelude::WidgetExt::set_cursor_from_name(self.view.area(), Some("crosshair"));
        self.changed();
        true
    }

    /// Turns Instant Alpha off.
    pub fn stop_instant_alpha(&self) {
        if self.state.borrow_mut().alpha_pick.take().is_some() {
            gtk::prelude::WidgetExt::set_cursor_from_name(self.view.area(), None);
            self.changed();
        }
    }

    /// Restore Colors: puts back what Instant Alpha took out of the
    /// selected picture.
    pub fn restore_colors(&self) {
        self.set_object("Restore Colors", |object| {
            object.picture.alpha = std::sync::Arc::from([]);
            object.picture.alpha_kept = None;
        });
    }

    /// Changes one adjustment of the selected image, named `what` (OBJ-07).
    pub fn adjust_image(&self, what: &'static str, change: impl FnOnce(&mut Adjustments)) {
        self.slide_object("Adjust Image", what, |object| {
            if matches!(object.kind, ObjectKind::Image(_)) {
                change(&mut object.picture.adjust);
            }
        });
    }

    /// Changes the selected object, when one is and it is not locked, from
    /// the slider `what`: the values that the slider goes through are one
    /// step to undo, called `name`.
    pub(super) fn slide_object(
        &self,
        name: &'static str,
        what: &'static str,
        change: impl FnOnce(&mut Object),
    ) {
        let ids = self.selected_objects();
        let [id] = ids[..] else { return };
        let Some(before) = self.shown_object(id).filter(|object| !object.locked) else {
            return;
        };
        let mut object = before.clone();
        change(&mut object);
        if object == before {
            return;
        }
        let steps = || self.state.borrow().editor.recorded();
        let going_on = self.state.borrow().adjusted == Some((what, id, steps()));
        self.edit_objects(name, vec![object], going_on);
        let steps = steps();
        self.state.borrow_mut().adjusted = Some((what, id, steps));
    }

    /// Whether Instant Alpha is on.
    pub fn instant_alpha_on(&self) -> bool {
        self.state.borrow().alpha_pick.is_some()
    }

    /// Where a point of the view is on the picture that Instant Alpha is
    /// on, in ten-thousandths of its width and height; none off it.
    fn alpha_point(&self, x: f64, y: f64) -> Option<(NodeId, u16, u16)> {
        let (id, _) = self.state.borrow().alpha_pick?;
        let (page, px, py) = self.view.page_at(x, y)?;
        let state = self.state.borrow();
        let (on, placed) = find(&state.layout, id)?;
        if on != page {
            return None;
        }
        let object = &placed.object;
        let (w, h) = (f64::from(placed.width), f64::from(placed.height));
        // From the page into the frame, turned back and unflipped.
        let (cx, cy) = (f64::from(placed.x) + w / 2.0, f64::from(placed.y) + h / 2.0);
        let (dx, dy) = (px - cx, py - cy);
        let a = (f64::from(object.rotation) / 100.0).to_radians();
        let (mut lx, mut ly) = (dx * a.cos() - dy * a.sin(), dx * a.sin() + dy * a.cos());
        if object.flip_horizontal {
            lx = -lx;
        }
        if object.flip_vertical {
            ly = -ly;
        }
        let (lx, ly) = (lx + w / 2.0, ly + h / 2.0);
        if !(0.0..=w).contains(&lx) || !(0.0..=h).contains(&ly) {
            return None;
        }
        let (mx, my, mw, mh) = object.picture.mask.map_or((0.0, 0.0, w, h), |m| {
            (m.x.to_pt(), m.y.to_pt(), m.width.to_pt(), m.height.to_pt())
        });
        if mw <= 0.0 || mh <= 0.0 {
            return None;
        }
        let scale = f64::from(desk_model::AlphaSeed::SCALE);
        let fx = ((lx - mx) / mw).clamp(0.0, 1.0);
        let fy = ((ly - my) / mh).clamp(0.0, 1.0);
        Some((id, (fx * scale).round() as u16, (fy * scale).round() as u16))
    }

    /// Changes the clicks of Instant Alpha on a picture, as one step of
    /// the history, or as part of the last when `continuing`.
    fn edit_alpha(
        &self,
        id: NodeId,
        continuing: bool,
        change: impl FnOnce(&mut Vec<desk_model::AlphaSeed>),
    ) {
        let selection = self.selection();
        let depth = self.state.borrow().editor.recorded();
        let edits = |edit: &mut desk_model::Edit| {
            let Some(mut object) = edit.document().objects().get(id).cloned() else {
                return Ok(());
            };
            let mut seeds = object.picture.alpha.to_vec();
            change(&mut seeds);
            let before = object.clone();
            object.picture.alpha = seeds.into();
            refresh_contour(&mut object, &before);
            edit.replace_object(object)
        };
        let result = {
            let mut state = self.state.borrow_mut();
            if continuing {
                state
                    .editor
                    .edit_continuing("Instant Alpha", edits)
                    .map(|_| ())
            } else {
                state.editor.edit("Instant Alpha", edits)
            }
        };
        if let Err(error) = result {
            gtk::glib::g_warning!("desk", "cannot take the color out: {error}");
            return;
        }
        if self.state.borrow().editor.recorded() > depth {
            self.state.borrow_mut().record(selection, selection);
        }
        self.after_change(selection);
    }

    /// A press while Instant Alpha is on: on the picture, it takes out
    /// the color under it; anywhere else, it turns Instant Alpha off.
    /// Returns whether the press is used.
    pub(super) fn press_alpha(&self, x: f64, y: f64) -> bool {
        if !self.instant_alpha_on() {
            return false;
        }
        let Some((id, px, py)) = self.alpha_point(x, y) else {
            self.stop_instant_alpha();
            return false;
        };
        self.state.borrow_mut().alpha_pick = Some((id, true));
        self.edit_alpha(id, false, |seeds| {
            seeds.push(desk_model::AlphaSeed {
                x: px,
                y: py,
                tolerance: desk_model::AlphaSeed::TOLERANCE,
            });
        });
        true
    }

    /// A drag after a press of Instant Alpha: the farther it goes, the
    /// more colors near the one clicked go too, as in Pages. Returns
    /// whether the drag is used.
    pub(super) fn drag_alpha(&self, dx: f64, dy: f64) -> bool {
        let Some((id, true)) = self.state.borrow().alpha_pick else {
            return false;
        };
        let tolerance = (f64::from(desk_model::AlphaSeed::TOLERANCE) + dx.hypot(dy) / 2.0)
            .clamp(0.0, 100.0)
            .round() as u8;
        let last = self
            .state
            .borrow()
            .editor
            .document()
            .objects()
            .get(id)
            .and_then(|o| o.picture.alpha.last().copied());
        if last.is_some_and(|l| l.tolerance != tolerance) {
            self.edit_alpha(id, true, |seeds| {
                if let Some(last) = seeds.last_mut() {
                    last.tolerance = tolerance;
                }
            });
        }
        true
    }

    /// The end of a drag of Instant Alpha.
    pub(super) fn end_alpha_drag(&self) {
        if let Some((_, pressed)) = &mut self.state.borrow_mut().alpha_pick {
            *pressed = false;
        }
    }

    /// Keeps the values of a shadow for the next object that takes one of
    /// its kind, as Pages 16.0 does until the document closes (D-171).
    pub fn keep_shadow(&self, shadow: ObjectShadow) {
        let shadows = &mut self.state.borrow_mut().shadows;
        shadows.retain(|kept| kept.kind.index() != shadow.kind.index());
        shadows.push(shadow);
    }

    /// The shadow of a kind with the values last chosen in this document.
    pub fn kept_shadow(&self, kind: ShadowKind) -> ObjectShadow {
        let shadows = &self.state.borrow().shadows;
        let kept = shadows.iter().find(|s| s.kind.index() == kind.index());
        kept.copied().unwrap_or(ObjectShadow::of_kind(kind))
    }

    /// The shadow last chosen in this document, or the one that a new shadow
    /// starts from.
    pub fn last_shadow(&self) -> ObjectShadow {
        let last = self.state.borrow().shadows.last().copied();
        last.unwrap_or(ObjectShadow::of_kind(ShadowKind::Drop))
    }

    /// Changes the style of the selected objects but the locked ones, and
    /// of the objects of the selected groups, as the Graphic inspector
    /// asks (OBJ-09, OBJ-10, OBJ-11). `change` learns whether the object
    /// is a line.
    pub fn style_objects(&self, name: &str, change: impl Fn(&mut desk_model::GraphicStyle, bool)) {
        fn restyle(object: &mut Object, change: &dyn Fn(&mut desk_model::GraphicStyle, bool)) {
            if let ObjectKind::Group(members) = &object.kind {
                let members: Vec<Object> = members
                    .iter()
                    .map(|m| {
                        let mut m = m.clone();
                        restyle(&mut m, change);
                        m
                    })
                    .collect();
                object.kind = ObjectKind::Group(members.into());
            } else {
                let line = matches!(&object.kind, ObjectKind::Shape(shape) if shape.is_line());
                change(&mut object.style, line);
            }
        }
        self.arrange_objects(name, |edit, ids| {
            for &id in ids {
                let Some(object) = edit.document().objects().get(id).cloned() else {
                    continue;
                };
                if object.locked {
                    continue;
                }
                let mut changed = object.clone();
                restyle(&mut changed, &change);
                refresh_contour(&mut changed, &object);
                if changed != object {
                    edit.replace_object(changed)?;
                }
            }
            Ok(None)
        });
    }

    /// Turns the title or the caption of the selected objects on or off,
    /// as the Style tab of Pages 15.4 does (W122).
    pub fn show_captions(&self, title: bool, shown: bool) {
        let name = if title { "Title" } else { "Caption" };
        self.arrange_objects(name, |edit, ids| {
            for &id in ids {
                if edit.document().objects().get(id).is_some_and(|o| !o.locked) {
                    edit.show_caption(id, title, shown)?;
                }
            }
            Ok(None)
        });
    }

    /// Whether the caption of the selected object shows.
    pub fn caption_shown(&self) -> bool {
        let info = self.object_info();
        info.is_some_and(|info| info.object.shown_caption(false).is_some())
    }

    /// Puts the titles of the selected objects below them, or above
    /// (W122).
    pub fn set_titles_below(&self, below: bool) {
        self.arrange_objects("Title Position", |edit, ids| {
            for &id in ids {
                if edit.document().objects().get(id).is_some_and(|o| !o.locked) {
                    edit.set_title_below(id, below)?;
                }
            }
            Ok(None)
        });
    }

    /// Masks the selected picture with a shape, as Mask with Shape of the
    /// Arrange menu does (OBJ-04): a picture not masked yet shows whole in
    /// the shape at first. Its mask then shows on the page.
    pub fn mask_picture(&self, shape: NewShape) {
        if !self.picture_selected() {
            return;
        }
        let shape = shape.shape().filter(|s| *s != desk_model::Shape::Rectangle);
        self.set_object("Mask with Shape", |object| {
            if object.picture.mask.is_none() {
                object.picture.mask = Some(crate::picture_pane::whole_mask(object.frame));
            }
            object.picture.mask_shape = shape;
        });
        if !self.editing_mask() {
            self.edit_mask();
        }
    }

    /// Whether one picture is selected.
    fn picture_selected(&self) -> bool {
        self.object_info()
            .is_some_and(|info| info.count == 1 && matches!(info.object.kind, ObjectKind::Image(_)))
    }

    /// Changes the first selected object as the inspectors ask: its frame
    /// on its page, in points, its rotation, its wrap and its margin.
    pub fn set_object(&self, name: &str, change: impl FnOnce(&mut Object)) {
        let Some(info) = self.object_info() else {
            return;
        };
        let mut change = Some(change);
        self.change_objects(name, &[info.object.id], |object, _| {
            if let Some(change) = change.take() {
                change(object);
            }
        });
    }

    /// Changes every selected object that is not locked, as one action:
    /// `change` gets each with its frame as placed on its page, in points,
    /// and frames it on the page too, as the Inspector measures them
    /// (OBJ-33).
    pub fn set_each_object(
        &self,
        name: &str,
        change: impl FnMut(&mut Object, (f64, f64, f64, f64)),
    ) {
        let ids = self.selected_objects();
        self.change_objects(name, &ids, change);
    }

    pub(super) fn change_objects(
        &self,
        name: &str,
        ids: &[NodeId],
        mut change: impl FnMut(&mut Object, (f64, f64, f64, f64)),
    ) {
        let originals: Vec<(Object, Option<PlacedObject>)> = {
            let state = self.state.borrow();
            let document = state.editor.document();
            ids.iter()
                .filter_map(|id| {
                    let object = document.objects().shown(*id)?;
                    let placed = find(&state.layout, *id).map(|(_, p)| p.into_owned());
                    Some((object, placed))
                })
                .collect()
        };
        if originals.is_empty() {
            return;
        }
        let moving = self.moving(ids);
        self.arrange_objects(name, |edit, _| {
            let mut moved = false;
            for (before, placed) in &originals {
                if before.locked {
                    continue;
                }
                let frame = placed.as_ref().map_or(
                    (
                        before.frame.x.to_pt(),
                        before.frame.y.to_pt(),
                        before.frame.width.to_pt(),
                        before.frame.height.to_pt(),
                    ),
                    |p| {
                        (
                            f64::from(p.x),
                            f64::from(p.y),
                            f64::from(p.width),
                            f64::from(p.height),
                        )
                    },
                );
                let mut object = before.clone();
                // The inspector shows the frame on the page; an object that
                // moves with a paragraph is measured from it.
                object.frame.x = Length::from_pt(frame.0);
                object.frame.y = Length::from_pt(frame.1);
                let on_page = object.frame;
                change(&mut object, frame);
                if object.frame == on_page {
                    object.frame = before.frame;
                } else {
                    let mut frame = object.frame;
                    frame.x = before.frame.x + (frame.x - on_page.x);
                    frame.y = before.frame.y + (frame.y - on_page.y);
                    let changed = Object {
                        frame: before.frame,
                        ..object.clone()
                    };
                    let reframed = desk_model::reframed(&changed, frame);
                    object.frame = reframed.frame;
                    object.kind = reframed.kind;
                    // A mask grows with the image, unless it changed too.
                    if object.picture.mask == before.picture.mask {
                        object.picture.mask = reframed.picture.mask;
                    }
                }
                refresh_contour(&mut object, before);
                let place = |o: &Object| (o.frame.x, o.frame.y);
                moved |= place(&object) != place(before);
                if object != *before {
                    edit.replace_shown(object)?;
                }
            }
            if moved {
                super::placement::follow_move(edit, &moving)?;
            }
            Ok(None)
        });
    }

    /// Gives the selected objects back the look that a new object of their
    /// kind takes: the default style of the kind (VMI-02, MOD-04). A
    /// group keeps its own.
    pub fn reapply_defaults(&self) {
        let document = self.document();
        self.set_each_object("Reapply Defaults", |object, _| {
            if matches!(object.kind, ObjectKind::Group(_)) {
                return;
            }
            if !document.give_default_style(object) {
                object.style = default_style(&object.kind);
                object.object_style = None;
            }
        });
    }

    /// Gives the selected objects of its kind the look of an object style,
    /// which they remember (MOD-04).
    pub fn apply_object_style(&self, style: desk_model::StyleId) {
        self.arrange_objects("Object Style", |edit, ids| {
            edit.apply_object_style(ids, style)?;
            Ok(None)
        });
    }

    /// The first selected object that object styles apply to, with its
    /// kind of styles.
    fn styled_object(&self) -> Option<(Object, ObjectStyleKind)> {
        let state = self.state.borrow();
        let document = state.editor.document();
        styled(document, &state.objects).map(|(object, kind)| (object.clone(), kind))
    }

    /// Gives the style of the selected object its look, and so the look
    /// of the other objects that still look as the style did: Update
    /// Style (MOD-04).
    pub fn update_object_style(&self) {
        if let Some(style) = self.current_object_style() {
            self.redefine_object_style(style);
        }
    }

    /// The style that the selected object took, if any.
    pub fn current_object_style(&self) -> Option<desk_model::StyleId> {
        self.styled_object().and_then(|(o, _)| o.object_style)
    }

    /// Gives a style of the kind of the selected object the look of this,
    /// which takes it: Redefine Style from Selection of the menu of a
    /// style (PXV-48).
    pub fn redefine_object_style(&self, style: desk_model::StyleId) {
        let Some((object, _)) = self.styled_object() else {
            return;
        };
        self.arrange_objects("Update Style", |edit, _| {
            edit.redefine_object_style(style, object.style.clone())?;
            edit.apply_object_style(&[object.id], style)?;
            Ok(None)
        });
    }

    /// Makes a style of the look of the selected object, which the
    /// selected objects of its kind take (MOD-04).
    pub fn new_object_style(&self) {
        let Some((object, kind)) = self.styled_object() else {
            return;
        };
        let name = crate::i18n::tr("Style");
        self.arrange_objects("New Style", |edit, ids| {
            let style = edit.add_object_style(kind, &name, object.style.clone())?;
            edit.apply_object_style(ids, style)?;
            Ok(None)
        });
    }

    /// Makes the look of the selected object the one that new objects of
    /// its kind take, as Define Default Style of Pages (MOD-04, MOD-07):
    /// its style, when it still looks as it, or a new style of its look.
    pub fn set_default_object_style(&self) {
        let Some((object, kind)) = self.styled_object() else {
            return;
        };
        let name = crate::i18n::tr("Default");
        self.arrange_objects("Define Default Style", |edit, ids| {
            let current = edit
                .document()
                .object_style_of(&object)
                .filter(|(_, same)| *same)
                .map(|(style, _)| style.id);
            let style = match current {
                Some(style) => style,
                None => {
                    let style = edit.add_object_style(kind, &name, object.style.clone())?;
                    edit.apply_object_style(&ids[..1], style)?;
                    style
                }
            };
            edit.set_default_object_style(style)?;
            Ok(None)
        });
    }

    /// Makes the selected text box the appearance of the new text boxes of
    /// the document: its look, the room around its text, the place of its
    /// text, its wrap and the formatting of its text, as Format > Advanced >
    /// Set as Default Text Box Appearance of Pages 15.4 (PXV-10).
    pub fn set_default_text_box(&self) {
        let Some((object, ObjectStyleKind::TextBox)) = self.styled_object() else {
            return;
        };
        let name = crate::i18n::tr("Default");
        self.arrange_objects("Set as Default Text Box Appearance", |edit, _| {
            edit.set_default_text_box(object.id, &name)?;
            Ok(None)
        });
    }

    /// Renames an object style. A name that another style of its kind has
    /// is refused, with the error.
    pub fn rename_object_style(
        &self,
        style: desk_model::StyleId,
        name: &str,
    ) -> Result<(), ModelError> {
        let mut result = Ok(());
        self.arrange_objects("Rename Style", |edit, _| {
            result = edit.rename_object_style(style, name);
            result.clone().map(|()| None)
        });
        result
    }

    /// Deletes an object style; the objects that took it keep their look.
    /// The last style of a kind stays.
    pub fn delete_object_style(&self, style: desk_model::StyleId) {
        self.arrange_objects("Delete Style", |edit, _| {
            edit.remove_object_style(style)?;
            Ok(None)
        });
    }

    /// Puts a new shape or text box in the middle of the page in sight,
    /// in front of the others, and selects it (OBJ-08, OBJ-13).
    pub fn insert_shape(&self, shape: NewShape) {
        self.insert_new_object(shape, None);
    }

    /// Puts a shape of the shape library or of My Shapes in the middle of
    /// the page in sight, and selects it (W113).
    pub(crate) fn insert_library_shape(&self, made: crate::shape_library::Made) {
        match made {
            crate::shape_library::Made::New(NewShape::Connection(kind)) => {
                self.insert_connection(kind);
            }
            crate::shape_library::Made::New(shape) => self.insert_shape(shape),
            crate::shape_library::Made::Shape(outline, size) => {
                self.insert_new_object(NewShape::Rectangle, Some((outline, size, true)));
            }
            crate::shape_library::Made::Saved(outline, size) => {
                self.insert_new_object(NewShape::Rectangle, Some((outline, size, false)));
            }
        }
    }

    /// The outline of each selected shape, the size of its frame in points
    /// and whether it is flipped across and up and down, to save it to My
    /// Shapes as it shows; none for a line or a connection line (W113).
    pub fn shapes_to_save(&self) -> Vec<ShapeToSave> {
        let objects = self.object_info().map_or(Vec::new(), |info| info.objects);
        objects
            .into_iter()
            .filter_map(|object| {
                let ObjectKind::Shape(shape) = object.kind else {
                    return None;
                };
                if shape.is_line() || matches!(shape, Shape::Connection(_)) {
                    return None;
                }
                Some((
                    shape,
                    (object.frame.width.to_pt(), object.frame.height.to_pt()),
                    (object.flip_horizontal, object.flip_vertical),
                ))
            })
            .collect()
    }

    /// Puts a new shape or text box on the page: `outline` and its size in
    /// points, when given, in place of the shape that `shape` names, made
    /// bigger on a slide when it is a size of the library and not one the
    /// user saved.
    fn insert_new_object(&self, shape: NewShape, outline: Option<(Shape, (f64, f64), bool)>) {
        let under = self.under_cursor();
        let page = (under.map(|(page, _)| page))
            .or_else(|| self.view.current_page())
            .unwrap_or(0);
        let (w, h) = match (shape, &outline) {
            (_, Some((_, size, _))) => *size,
            (NewShape::Connection(ConnectionKind::Straight), None) => (100.0, 0.0),
            (NewShape::TextBox, None) => (144.0, 72.0),
            _ => (100.0, 100.0),
        };
        // A slide is read from afar, with bigger text, so its new objects
        // are bigger too: a text box takes a line of 36 pt text.
        let scaled = outline.as_ref().is_none_or(|(_, _, scaled)| *scaled);
        let (w, h) = if self.is_presentation() && scaled {
            match shape {
                NewShape::TextBox => (432.0, 72.0),
                _ => (w * 2.0, h * 2.0),
            }
        } else {
            (w, h)
        };
        let frame = match self.sheet_in_sight() {
            Some(sight) => centered_in(sight, (w, h)),
            None => {
                let state = self.state.borrow();
                let setup = &state.layout.setup;
                let (width, height) = (setup.width.to_pt(), setup.height.to_pt());
                let mut frame = centered_in((0.0, 0.0, width, height), (w, h));
                if let Some((_, top)) = under {
                    frame.y = Length::from_pt(top.min(height - h).max(0.0));
                }
                frame
            }
        };
        // A connection line goes from the corner at the left of its box to
        // the one across from it.
        let (frame, joining) = match shape {
            NewShape::Connection(kind) => {
                let from = (frame.x.to_pt(), frame.y.to_pt());
                let to = (from.0 + frame.width.to_pt(), from.1 + frame.height.to_pt());
                let line = Connection::default().of_kind(kind, from, to);
                let (frame, line) = line.between(from, to);
                (frame, Some(line))
            }
            _ => (frame, None),
        };
        let name = match shape {
            NewShape::TextBox => "Insert Text Box",
            NewShape::Connection(_) => "Insert Connection Line",
            _ => "Insert Shape",
        };
        self.leave_story(None);
        let selection = self.selection();
        let result = self.state.borrow_mut().editor.edit(name, |edit| {
            let id = edit.new_id();
            let kind = match shape {
                // Up at 45 degrees, as in Pages 16.0.
                NewShape::Line | NewShape::ArrowLine { .. } => Shape::Line { rising: true }.into(),
                NewShape::TextBox => {
                    // As the document says new text boxes look (PXV-10).
                    let document = edit.document();
                    let default = document.object_styles().text_box_default().clone();
                    let style = default
                        .paragraph_style
                        .filter(|s| document.styles().paragraph(*s).is_some())
                        .unwrap_or_else(|| document.styles().default_paragraph());
                    let paragraph = Paragraph::from_runs(
                        edit.new_id(),
                        style,
                        default.paragraph.clone(),
                        [Run::with_attrs(
                            &crate::i18n::tr("Text"),
                            None,
                            default.character.clone(),
                        )],
                    )?;
                    let mut text = TextBox::new(Arc::from([paragraph]), default.inset);
                    text.vertical = default.vertical;
                    ObjectKind::TextBox(text)
                }
                other => outline
                    .clone()
                    .map(|(outline, _, _)| outline)
                    .or(joining.map(Shape::Connection))
                    .or_else(|| other.shape())
                    .unwrap_or(Shape::Rectangle)
                    .into(),
            };
            let mut object = Object::new(id, kind, frame);
            object.anchor = edit.document().anchor_on(page);
            // The default style of its kind (MOD-04).
            if !edit.document().give_default_style(&mut object) {
                object.style = default_style(&object.kind);
            }
            if let NewShape::ArrowLine { both } = shape {
                let line = Stroke::new(Rgba::BLACK, Length::from_points(1));
                let stroke = object.style.stroke.get_or_insert(line);
                stroke.start = if both { LineEnd::Arrow } else { LineEnd::None };
                stroke.end = LineEnd::Arrow;
            }
            if shape == NewShape::TextBox {
                object.wrap = edit.document().object_styles().text_box_default().wrap;
            }
            super::placement::add_moving(edit, object)?;
            Ok(id)
        });
        match result {
            Ok(id) => {
                self.select_new_object(selection, id);
                if shape == NewShape::TextBox {
                    // A new text box is edited at once, with its text
                    // selected, so that typing replaces it.
                    self.edit_text_box(id, page, None);
                    let end = self.selection().focus;
                    self.select(super::Selection {
                        anchor: super::Spot::new(0, 0),
                        focus: end,
                    });
                }
            }
            Err(error) => gtk::glib::g_warning!("desk", "cannot insert: {error}"),
        }
    }

    /// Records the step that added an object, and selects it.
    pub(super) fn select_new_object(&self, selection: super::Selection, id: NodeId) {
        {
            let mut state = self.state.borrow_mut();
            state.record(selection, selection);
            state.objects = vec![id];
        }
        self.after_change(selection);
        if self.under_cursor().is_some() {
            self.show_object(id);
        }
    }

    /// The page of the line of the text that has the cursor, and the bottom
    /// of the line: a new object goes under it, as in Pages 16.0 (D-153).
    /// None in a document without body text.
    fn under_cursor(&self) -> Option<(usize, f64)> {
        let state = self.state.borrow();
        let spot = match &state.story {
            Some(mode) => mode.body.focus,
            None => state.selection.focus,
        };
        if !super::placement::has_text(Self::main_document(&state)) {
            return None;
        }
        let caret = crate::text_nav::caret(Self::main_layout(&state), spot)?;
        Some((caret.page, caret.bottom))
    }

    /// The part in sight of the sheet of a spreadsheet: its left, top,
    /// right and bottom, in points. None in the other documents.
    fn sheet_in_sight(&self) -> Option<(f64, f64, f64, f64)> {
        self.is_spreadsheet()
            .then(|| self.view.in_sight())
            .flatten()
            .map(|(x0, y0, x1, y1)| (x0.max(0.0), y0.max(0.0), x1, y1))
    }

    /// Where an object of a size goes: centered on `at`, a point of a
    /// page, or in the middle of the page shown; as large as it is, or
    /// smaller to fit within the margins. On a sheet, which has no edges,
    /// it goes in the middle of the part in sight, and fits in it.
    pub(super) fn placed_frame(
        &self,
        size: impl Fn((f64, f64)) -> (f64, f64),
        at: Option<(usize, f64, f64)>,
    ) -> (usize, Frame) {
        if let Some(sight) = self.sheet_in_sight() {
            let (x0, y0, x1, y1) = sight;
            let (w, h) = size(((x1 - x0).max(36.0), (y1 - y0).max(36.0)));
            return match at {
                Some((page, x, y)) => (page, centered_in((x, y, x, y), (w, h))),
                None => (
                    self.view.current_page().unwrap_or(0),
                    centered_in(sight, (w, h)),
                ),
            };
        }
        let under = self.under_cursor();
        let state = self.state.borrow();
        let setup = &state.layout.setup;
        let (width, height) = (setup.width.to_pt(), setup.height.to_pt());
        let room_w = (width - setup.margin_left.to_pt() - setup.margin_right.to_pt()).max(36.0);
        let room_h = (height - setup.margin_top.to_pt() - setup.margin_bottom.to_pt()).max(36.0);
        let (w, h) = size((room_w, room_h));
        // Inside the page, or over all of it when it is larger.
        let kept = |at: f64, size: f64, page: f64| {
            at.clamp((page - size).min(0.0), (page - size).max(0.0))
        };
        match at {
            Some((page, x, y)) => (
                page,
                Frame::from_pt(
                    kept(x - w / 2.0, w, width),
                    kept(y - h / 2.0, h, height),
                    w,
                    h,
                ),
            ),
            // In the middle of the text between the margins, which is the
            // middle of the page when they are alike, under the line that
            // has the cursor.
            None => (
                (under.map(|(page, _)| page))
                    .or_else(|| self.view.current_page())
                    .unwrap_or(0),
                Frame::from_pt(
                    kept(setup.margin_left.to_pt() + (room_w - w) / 2.0, w, width),
                    under.map_or((height - h) / 2.0, |(_, top)| kept(top, h, height)),
                    w,
                    h,
                ),
            ),
        }
    }

    /// Puts a picture on a page, in front of the others, centered on `at`
    /// or in the middle of the page shown, and selects it: at its size at
    /// 72 pixels to the inch, or a PDF at its size, made smaller to fit
    /// inside the margins (OBJ-01).
    pub fn insert_picture_at(&self, picture: desk_model::Picture, at: Option<(usize, f64, f64)>) {
        if at.is_none() && matches!(self.story(), Some(Story::Margin { .. } | Story::Note(_))) {
            self.insert_picture_in_line(picture);
            return;
        }
        // As large as it is on a slide when the preference asks (KOBJ-02).
        let whole = self.is_presentation() && !crate::preferences::get().scale_placed_images;
        let fitted = |room| match whole {
            true => (f64::from(picture.width()), f64::from(picture.height())),
            false => picture_size(&picture, room),
        };
        let (page, frame) = self.placed_frame(fitted, at);
        self.leave_story(None);
        let selection = self.selection();
        let result = self.state.borrow_mut().editor.edit("Insert Image", |edit| {
            let id = edit.new_id();
            let mut object = Object::new(id, ObjectKind::Image(picture), frame);
            object.anchor = edit.document().anchor_on(page);
            // The default image style (MOD-07).
            edit.document().give_default_style(&mut object);
            super::placement::add_moving(edit, object)?;
            Ok(id)
        });
        match result {
            Ok(id) => self.select_new_object(selection, id),
            Err(error) => gtk::glib::g_warning!("desk", "cannot insert: {error}"),
        }
    }

    /// Puts a picture in the line of the text being edited, at the cursor
    /// or in place of the selection (EST-12, EST-13, TXT-04): no wider
    /// than the text, and no taller than two inches in a header, a footer
    /// or a note.
    pub(super) fn insert_picture_in_line(&self, picture: desk_model::Picture) {
        let before = self.selection();
        let (start, end) = before.ordered();
        let (width, height) = {
            let state = self.state.borrow();
            let setup = state.layout.setup;
            // In a text box or a shape, no wider than its text (W106).
            let room = match self.story() {
                Some(Story::TextBox(id)) => state.editor.document().objects().get(id).map(|o| {
                    let inset = o.text_box().map_or(0.0, |t| t.inset.to_pt());
                    (
                        o.frame.width.to_pt() - 2.0 * inset,
                        o.frame.height.to_pt() - 2.0 * inset,
                    )
                }),
                _ => None,
            };
            room.unwrap_or((setup.body_width().to_pt(), setup.body_height().to_pt()))
        };
        // In a header, a footer or a note, no taller than two inches; in
        // the body, as tall as the page lets it be.
        let tallest = if matches!(self.story(), Some(Story::Margin { .. } | Story::Note(_))) {
            144.0
        } else {
            height
        };
        let (w, h) = picture_size(&picture, (width.max(1.0), tallest.max(1.0)));
        let result = self.state.borrow_mut().editor.edit("Insert Image", |edit| {
            let from = super::at_spot(edit.document(), start)?;
            let to = super::at_spot(edit.document(), end)?;
            let at = if start == end {
                from
            } else {
                edit.delete(from, to)?
            };
            let mut object = Object::new(
                edit.new_id(),
                ObjectKind::Image(picture),
                Frame::from_pt(0.0, 0.0, w, h),
            );
            edit.document().give_default_style(&mut object);
            super::placement::wrap_as_new(edit.document(), &mut object);
            let after = edit.insert_object_in_text(at, object)?;
            Ok(crate::text_nav::Spot::of(edit.document(), after))
        });
        self.finish_edit(before, result);
    }

    /// Adds a text box linked after the last of those linked with the
    /// selected text box, or the one being edited, below it on its page
    /// or on the next page, so that its text goes on there (OBJ-13).
    pub fn add_linked_text_box(&self) {
        let from = match self.story() {
            Some(Story::TextBox(id)) => Some(id),
            _ => match self.selected_objects()[..] {
                [id] => Some(id),
                _ => None,
            },
        };
        let Some(from) = from else {
            return;
        };
        self.leave_story(None);
        let (last, page, placed, height) = {
            let state = self.state.borrow();
            let document = state.editor.document();
            if !matches!(
                document.objects().get(from).map(|o| &o.kind),
                Some(ObjectKind::TextBox(_))
            ) {
                return;
            }
            let chain = document.text_box_chain(document.text_box_head(from));
            let last = *chain.last().unwrap_or(&from);
            let Some((page, placed)) = find(&state.layout, last) else {
                return;
            };
            let Some(object) = document.objects().get(last).cloned() else {
                return;
            };
            (object, page, frame_of(&placed), state.layout.setup.height)
        };
        let selection = self.selection();
        let result = self
            .state
            .borrow_mut()
            .editor
            .edit("Add Linked Text Box", |edit| {
                let mut object = last.clone();
                object.id = edit.new_id();
                let ObjectKind::TextBox(text) = &mut object.kind else {
                    return Ok(None);
                };
                let style = text
                    .paragraphs
                    .first()
                    .map(Paragraph::style)
                    .unwrap_or_else(|| edit.document().styles().default_paragraph());
                text.paragraphs = Arc::from([Paragraph::new(edit.new_id(), style)]);
                text.next = None;
                object.locked = false;
                let moves = matches!(last.anchor, Anchor::Paragraph(_));
                if moves {
                    object.anchor = Anchor::Page(page as u32);
                    object.frame = placed;
                }
                let f = object.frame;
                let below = f.y + f.height + Length::from_points(18);
                if matches!(object.anchor, Anchor::Page(_)) && below + f.height > height {
                    // No room below: the next page, where it was on this one.
                    object.anchor = Anchor::Page(page as u32 + 1);
                } else {
                    object.frame.y = below;
                }
                let id = object.id;
                if moves {
                    super::placement::add_moving(edit, object)?;
                } else {
                    edit.add_object(object)?;
                }
                edit.link_text_box(last.id, id)?;
                Ok(Some(id))
            });
        match result {
            Ok(Some(id)) => {
                {
                    let mut state = self.state.borrow_mut();
                    state.record(selection, selection);
                    state.objects = vec![id];
                }
                self.after_change(selection);
            }
            Ok(None) => {}
            Err(error) => gtk::glib::g_warning!("desk", "cannot link: {error}"),
        }
    }

    /// The pointer for a point of the area, by what a press there does,
    /// as `press_object` decides it: the arrow over the arrows of a
    /// gallery and the controls of a chart, which are buttons; the open
    /// hand over the handle that turns a 3D object and over the green
    /// controls of a shape; the resize pointer over a handle of a
    /// selected object, or with `turning`, while Ctrl is held, the one
    /// that turns it; the cell pointer over the cells of a table selected
    /// alone; the move pointer over an object a
    /// press selects and drags; the text pointer over a text placeholder
    /// and the text being edited; and the arrow over an object a press
    /// only selects, locked or, in Screen View, not in the text. `None`
    /// off the objects, where the text and its links decide.
    pub(super) fn object_pointer(&self, x: f64, y: f64, turning: bool) -> Option<&'static str> {
        let (page, px, py) = self.view.page_at(x, y)?;
        let (px, py) = (px as f32, py as f32);
        if self.gallery_step_at(page, px, py).is_some()
            || self.gallery_add_at(page, px, py).is_some()
            || self.on_media_button(page, px, py)
        {
            return Some("default");
        }
        if self.model_turn_at(page, px, py).is_some() || self.control_at(page, px, py).is_some() {
            return Some("grab");
        }
        let reach = (REACH / self.view.scale()) as f32;
        let screen = self.screen_view();
        let state = self.state.borrow();
        let in_text = |placed: &PlacedObject| placed.object.anchor == Anchor::InText;
        if state.story.is_none() {
            for &id in &state.objects {
                if let Some((p, placed)) = find(&state.layout, id)
                    && p == page
                    && !placed.object.locked
                    && (!screen || in_text(&placed))
                    && let Some((handle, _)) = handles(&placed)
                        .into_iter()
                        .find(|(_, (hx, hy))| (hx - px).abs() <= reach && (hy - py).abs() <= reach)
                {
                    return Some(if turning && turns_by(&placed.object, handle) {
                        super::pointers::TURN
                    } else {
                        handle_pointer(&placed, handle)
                    });
                }
            }
        }
        let id = pressed(&state, (page, px, py), reach, false)?;
        let head = Self::main_document(&state).text_box_head(id);
        if state.story.as_ref().map(|m| m.story) == Some(Story::TextBox(head)) {
            return Some("text");
        }
        let (_, placed) = find(&state.layout, id)?;
        let alone = state.objects == [id];
        if !placed.object.locked {
            let (cx, cy) = placed.to_frame(px, py);
            if let Some(controls) = placed.chart.as_ref().and_then(|c| c.drawing.controls)
                && (controls.press(cx, cy).is_some() || controls.on_slider(cx, cy))
            {
                return Some("default");
            }
            if alone
                && state.editor.document().objects().holder_of(id).is_none()
                && placed
                    .table
                    .as_ref()
                    .and_then(|t| t.cell_at(cx, cy))
                    .is_some()
            {
                return Some("cell");
            }
        }
        let linked = head != id || placed.object.text_box().is_some_and(|t| t.next.is_some());
        let selected = state.objects.contains(&id);
        if !screen && !linked && takes_placeholder_click(&placed.object, selected) {
            return Some("text");
        }
        // A press keeps a selection that holds the object, or selects the
        // object alone, and drags what of it is not locked; in Screen
        // View, only when all of it is in the text.
        let moved = !placed.object.locked
            && (!screen
                || if selected {
                    state
                        .objects
                        .iter()
                        .filter_map(|&s| find(&state.layout, s))
                        .all(|(_, p)| in_text(&p))
                } else {
                    in_text(&placed)
                });
        Some(if moved { "move" } else { "default" })
    }

    /// Answers a press on the pages: on a handle of a selected object, it
    /// starts resizing or rotating it; on an object, it selects it and
    /// starts moving it. Elsewhere the objects are deselected, and the
    /// press is left to the text.
    pub(super) fn press_object(
        &self,
        presses: i32,
        x: f64,
        y: f64,
        modifiers: gdk::ModifierType,
    ) -> bool {
        let Some((page, px, py)) = self.view.page_at(x, y) else {
            return false;
        };
        let (px, py) = (px as f32, py as f32);
        let scale = self.view.scale();
        let reach = (REACH / scale) as f32;
        let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
        let control = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
        // The arrows of a selected gallery come before its handles (W111),
        // and so does the handle that turns a 3D object (W116).
        if presses >= 1 && !shift && !control && self.press_gallery_step(page, px, py) {
            return true;
        }
        // The round button of a selected movie plays it (OBJ-19).
        if presses == 1 && !shift && !control && self.press_media_button(page, px, py) {
            return true;
        }
        // The button of an empty one asks for its images.
        if presses == 1 && !shift && !control && self.press_gallery_add(page, px, py) {
            return true;
        }
        if presses == 1 && !shift && !control && self.press_model_handle(page, px, py) {
            return true;
        }
        if presses == 1 && !shift && !control && self.press_shape_control(page, px, py) {
            return true;
        }
        if self.press_reference_tabs(page, px, py) {
            return true;
        }
        let cells = self.sheet_cells().is_some();
        let (mut grabbed, hit_id) = {
            let state = self.state.borrow();
            let mut grabbed = None;
            if state.story.is_none() && !cells {
                for &id in &state.objects {
                    if let Some((p, placed)) = find(&state.layout, id)
                        && p == page
                        && !placed.object.locked
                    {
                        let near = handles(&placed).into_iter().find(|(_, (hx, hy))| {
                            (hx - px).abs() <= reach && (hy - py).abs() <= reach
                        });
                        if let Some((handle, _)) = near {
                            grabbed = Some((id, handle));
                            break;
                        }
                    }
                }
            }
            (grabbed, pressed(&state, (page, px, py), reach, presses > 1))
        };
        // In Screen View the objects in the text are selected, moved and
        // resized; those that move with it show where the flow puts them,
        // not where they are, so they are only selected, as in Pages 15.4
        // (PXV-01).
        let screen = self.screen_view();
        if screen {
            let in_text = |id| self.object_by_id(id).anchor == Anchor::InText;
            grabbed = grabbed.filter(|&(id, _)| in_text(id));
            if grabbed.is_none() && hit_id.is_none() {
                if self.has_selected_objects() {
                    self.select_objects(Vec::new());
                }
                return false;
            }
        }
        if grabbed.is_some() || hit_id.is_some() {
            PRESSED_ON.set(Some(page));
        }
        if let Some((id, handle)) = grabbed {
            if self.start_connection_drag(id, handle, page) {
                return true;
            }
            let kind = if control && turns_by(&self.object_by_id(id), handle) {
                DragKind::Rotate(handle)
            } else {
                DragKind::Resize(handle)
            };
            self.start_object_drag(kind, page, (px, py), vec![id]);
            return true;
        }
        let Some(id) = hit_id else {
            // A press on a fixed guide moves it (OBJ-28).
            if presses == 1
                && !on_text(&self.state.borrow().layout, page, px, py)
                && self.press_guide(page, px, py)
            {
                return true;
            }
            let marquee = presses == 1 && self.marquee_starts(page, px, py);
            if self.has_selected_objects() && !(marquee && (shift || control)) {
                self.select_objects(Vec::new());
            }
            if marquee {
                return self.start_marquee(page, (px, py));
            }
            return false;
        };
        // A double click on a group selects the object under it.
        let inside = self.in_group(id);
        if inside && presses > 1 && self.selected_objects() != [id] {
            self.select_objects(vec![id]);
            return true;
        }
        // A click on a selected table selects its cells (TAB-05), and a
        // double click on a chart edits its data (GRF-02).
        if self.press_table(id, page, px, py, presses, shift) {
            return true;
        }
        // A click in the text box being edited is a click in its text.
        let head = Self::main_document(&self.state.borrow()).text_box_head(id);
        if self.story() == Some(Story::TextBox(head)) {
            return false;
        }
        // A click on a text placeholder selects all of its text, which
        // typing replaces (INT-04, W024). Esc then selects the box, which
        // a press moves, as does a press on one already selected.
        let object = self.object_by_id(id);
        let linked = head != id || object.text_box().is_some_and(|t| t.next.is_some());
        if presses == 1
            && !shift
            && !control
            && !screen
            && !linked
            && !inside
            && takes_placeholder_click(&object, self.selected_objects().contains(&id))
        {
            self.select_placeholder_text(id, page);
            return true;
        }
        if presses > 1 {
            // A double click on a movie or a sound plays it (OBJ-19).
            if self.play_media(id) {
                return true;
            }
            // A double click on an equation edits it (W104).
            if matches!(self.object_by_id(id).kind, ObjectKind::Equation(_)) {
                if self.selected_objects() != [id] {
                    self.select_objects(vec![id]);
                }
                self.edit_equation_dialog();
                return true;
            }
            // A double click on a drawing draws on it again (W117).
            if self.object_by_id(id).drawing().is_some() {
                if self.selected_objects() != [id] {
                    self.select_objects(vec![id]);
                }
                // A locked one is only selected.
                self.edit_drawing();
                return true;
            }
            // One on an image shows its mask (B-124-images AC-1).
            if matches!(self.object_by_id(id).kind, ObjectKind::Image(_)) {
                if self.selected_objects() != [id] {
                    self.select_objects(vec![id]);
                }
                self.edit_mask();
                return true;
            }
            // One on a gallery places its image (B-124-images AC-29).
            if self.object_by_id(id).gallery().is_some() {
                if self.selected_objects() != [id] {
                    self.select_objects(vec![id]);
                }
                self.place_gallery_image();
                return true;
            }
            // One on the border of a shape edits its points (W114).
            if self.press_border(id, (f64::from(px), f64::from(py))) {
                return true;
            }
            // A double click on a text box or a shape edits its text
            // (OBJ-08, OBJ-13).
            if self.object_by_id(id).holds_text() {
                self.edit_text_box(id, page, Some((x, y)));
            }
            return true;
        }
        self.leave_story(None);
        let mut selected = self.selected_objects();
        let media = matches!(object.kind, ObjectKind::Media(_));
        let clicked = (media && !shift && !control && selected == [id]).then_some(id);
        self.state.borrow_mut().media_click = clicked;
        // One in a line of the text is selected alone, as in Pages (PS-3189).
        let in_text = |id: &NodeId| self.object_by_id(*id).anchor == Anchor::InText;
        if shift || control {
            if let Some(i) = selected.iter().position(|s| *s == id) {
                selected.remove(i);
            } else if in_text(&id) || selected.iter().any(in_text) {
                selected = vec![id];
            } else {
                selected.push(id);
            }
        } else if !selected.contains(&id) {
            selected = vec![id];
        }
        self.select_objects(selected.clone());
        let movable = !screen
            || selected
                .iter()
                .all(|&s| self.object_by_id(s).anchor == Anchor::InText);
        if selected.contains(&id) && movable {
            self.start_object_drag(DragKind::Move, page, (px, py), self.selected_objects());
        }
        true
    }

    /// Selects all the text of a text placeholder, which typing replaces
    /// (INT-04, W024).
    pub(super) fn select_placeholder_text(&self, id: NodeId, page: usize) {
        let head = Self::main_document(&self.state.borrow()).text_box_head(id);
        self.edit_text_box(id, page, None);
        if self.story() == Some(Story::TextBox(head)) {
            self.select_all();
        }
    }

    /// Puts the cursor in the text of a text box: where a point of the
    /// view is, or at its end (OBJ-13).
    pub(super) fn edit_text_box(&self, id: NodeId, page: usize, at: Option<(f64, f64)>) {
        // TODO(B-277): the text of a box inside a group is typed in place.
        if self.in_group(id) {
            return;
        }
        {
            let mut state = self.state.borrow_mut();
            state.objects.clear();
            state.object_drag = None;
            state.guides.clear();
        }
        self.show_objects();
        let id = Self::main_document(&self.state.borrow()).text_box_head(id);
        self.enter_story(Story::TextBox(id), page, None);
        if self.story() != Some(Story::TextBox(id)) {
            return;
        }
        if let Some((x, y)) = at
            && let Some(spot) = self.spot_at(x, y)
        {
            self.select(super::Selection::cursor(spot));
        }
    }

    /// Whether an object is inside a group.
    pub(super) fn in_group(&self, id: NodeId) -> bool {
        let state = self.state.borrow();
        state.editor.document().objects().holder_of(id).is_some()
    }

    /// An object, as it shows on the page.
    pub(super) fn object_by_id(&self, id: NodeId) -> Object {
        self.state
            .borrow()
            .editor
            .document()
            .objects()
            .shown(id)
            .expect("a selected object is in the document")
    }

    pub(super) fn start_object_drag(
        &self,
        kind: DragKind,
        page: usize,
        start: (f32, f32),
        ids: Vec<NodeId>,
    ) {
        let mut state = self.state.borrow_mut();
        let objects: Vec<(usize, PlacedObject)> = ids
            .iter()
            .filter_map(|id| find(&state.layout, *id).map(|(p, o)| (p, o.into_owned())))
            .filter(|(_, o)| !o.object.locked)
            .collect();
        let preview = objects.iter().map(|(p, o)| Placement::of(*p, o)).collect();
        state.object_drag = Some(ObjectDrag {
            kind,
            page,
            start,
            objects,
            preview,
            copying: false,
            mark: None,
        });
    }

    /// Whether a drag of objects is going on.
    pub(super) fn dragging_objects(&self) -> bool {
        self.state.borrow().object_drag.is_some()
    }

    /// Whether objects that are not locked are being moved.
    pub(super) fn moving_objects(&self) -> bool {
        self.state
            .borrow()
            .object_drag
            .as_ref()
            .is_some_and(|d| d.kind == DragKind::Move && !d.objects.is_empty())
    }

    /// Follows the pointer in a drag of objects, to a point of the area.
    pub(super) fn drag_objects(&self, x: f64, y: f64, modifiers: gdk::ModifierType) {
        let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
        let alt = modifiers.contains(gdk::ModifierType::ALT_MASK);
        // Ctrl hides the guides while it is held, as Command does in
        // Pages, and the objects go where the pointer takes them (OBJ-27).
        let unguided = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
        let scale = self.view.scale();
        let Some(drag) = self.state.borrow().object_drag.clone() else {
            return;
        };
        // The point on the page the drag started on, and the page under
        // the pointer, where a moved object fixed on a page goes.
        let Some((px, py)) = self.view.from_area(drag.page, x, y) else {
            return;
        };
        let point = (px as f32, py as f32);
        let under = self.view.page_at(x, y);
        let (sx, sy) = drag.start;
        let mut guides = Vec::new();
        let preview: Vec<Placement> = match drag.kind {
            DragKind::Move => {
                let (mut dx, mut dy) = (point.0 - sx, point.1 - sy);
                if shift {
                    (dx, dy) = constrained(dx, dy);
                }
                let fixed = drag
                    .objects
                    .iter()
                    .all(|(_, o)| matches!(o.object.anchor, Anchor::Page(_) | Anchor::Paragraph(_)))
                    // One inside a group stays on the page of the group.
                    && !drag.objects.iter().any(|(_, o)| self.in_group(o.object.id));
                let target = match under {
                    Some((page, px, py)) if fixed && page != drag.page => {
                        Some((page, px as f32 - sx, py as f32 - sy))
                    }
                    _ => None,
                };
                let page = target.map_or(drag.page, |t| t.0);
                if let Some((_, tx, ty)) = target {
                    (dx, dy) = (tx, ty);
                }
                // Snap the box of the objects on the page it started on.
                let state = self.state.borrow();
                let ids: Vec<NodeId> = drag.objects.iter().map(|(_, o)| o.object.id).collect();
                let starting: Vec<&PlacedObject> = drag
                    .objects
                    .iter()
                    .filter(|(p, _)| *p == drag.page)
                    .map(|(_, o)| o)
                    .collect();
                if let Some(bounds) = starting
                    .iter()
                    .map(|o| o.bounds())
                    .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
                    .filter(|_| !unguided)
                {
                    let snaps = Self::snaps(&state, page, &ids);
                    let moved = (bounds.0 + dx, bounds.1 + dy, bounds.2 + dx, bounds.3 + dy);
                    // Kept to a direction, the move snaps only along it.
                    let along = (!shift || dy == 0.0, !shift || dx == 0.0);
                    let ((ax, ay), found) = snaps.moved(moved, (SNAP / scale) as f32, along);
                    dx += ax;
                    dy += ay;
                    guides = found;
                }
                drag.objects
                    .iter()
                    .map(|(p, o)| {
                        let mut placement = Placement::of(*p, o);
                        placement.x += dx;
                        placement.y += dy;
                        if *p == drag.page {
                            placement.page = page;
                        }
                        placement
                    })
                    .collect()
            }
            DragKind::Resize(handle) => drag
                .objects
                .iter()
                .map(|(p, o)| {
                    let how = (shift || o.object.keeps_proportions(), alt);
                    let (resized, found) = if unguided {
                        (resize(o, handle, point, how.0, how.1), Vec::new())
                    } else {
                        Self::snaps(&self.state.borrow(), *p, &[o.object.id]).resized(
                            o,
                            handle,
                            point,
                            how,
                            (SNAP / scale) as f32,
                        )
                    };
                    guides.extend(found);
                    let (x, y, width, height, shape) = resized;
                    Placement {
                        x,
                        y,
                        width,
                        height,
                        line: shape.or(line_shape(&o.object)),
                        ..Placement::of(*p, o)
                    }
                })
                .collect(),
            DragKind::Rotate(handle) => drag
                .objects
                .iter()
                .map(|(p, o)| {
                    let (x, y, rotation) = if alt {
                        rotate_across(o, handle, drag.start, point, shift)
                    } else {
                        (o.x, o.y, rotate(o, o.center(), drag.start, point, shift))
                    };
                    Placement {
                        x,
                        y,
                        rotation,
                        ..Placement::of(*p, o)
                    }
                })
                .collect(),
        };
        let label = crate::preferences::get()
            .show_size_and_position
            .then(|| drag_text(drag.kind, &preview, crate::preferences::get().units))
            .flatten()
            .map(|text| {
                let (page, at) = match under {
                    Some((page, px, py)) => (page, (px, py)),
                    None => (drag.page, (f64::from(point.0), f64::from(point.1))),
                };
                DragLabel { page, at, text }
            });
        self.view.set_drag_label(label);
        // Screen View moves objects in the text, and copies none.
        let screen = self.screen_view();
        {
            let mut state = self.state.borrow_mut();
            if let Some(drag) = state.object_drag.as_mut() {
                drag.preview = preview;
                drag.copying = alt && drag.kind == DragKind::Move && !screen;
            }
            state.guides = guides;
        }
        self.show_objects();
    }

    /// What the objects dragged on a page snap to, by the preferences.
    fn snaps(state: &super::State, page: usize, moving: &[NodeId]) -> Snaps {
        let (own, template) = Self::guides_in_sight(state);
        let preferences = crate::preferences::get();
        Snaps::new(&state.layout, page, moving)
            .with_fixed(&own)
            .with_fixed(&template)
            .at(preferences.guides_at_center, preferences.guides_at_edges)
            .relative(
                preferences.guides_relative_sizing,
                preferences.guides_relative_spacing,
            )
    }

    /// Ends a drag of objects, as one action of the history.
    pub(super) fn end_object_drag(&self) {
        let Some(drag) = self.state.borrow_mut().object_drag.take() else {
            return;
        };
        self.state.borrow_mut().guides.clear();
        self.view.set_drag_label(None);
        // Delete and Undo work during a drag, and may take its objects.
        let gone = |(_, o): &(usize, PlacedObject)| {
            let state = self.state.borrow();
            let objects = state.editor.document().objects();
            objects.shown(o.object.id).is_none()
        };
        if drag.objects.iter().any(gone) {
            self.show_objects();
            return;
        }
        let changed: Vec<Object> = drag
            .objects
            .iter()
            .zip(&drag.preview)
            .filter(|((p, o), placement)| **placement != Placement::of(*p, o))
            .map(|((p, o), placement)| placed_object(o, *p, placement))
            .collect();
        if changed.is_empty() {
            self.show_objects();
            if let Some(at) = drag.mark {
                self.open_thread_menu(at);
            }
            return;
        }
        if drag.copying {
            self.add_dragged_copies(changed);
            self.show_objects();
            return;
        }
        let name = match drag.kind {
            DragKind::Move => "Move",
            DragKind::Resize(_) => "Resize",
            DragKind::Rotate(_) => "Rotate",
        };
        // An object in the text moves to the place in the text where it
        // is dropped (OBJ-01).
        let dropped = match (&drag.kind, &drag.objects[..], &drag.preview[..]) {
            (DragKind::Move, [(_, original)], [placement])
                if original.object.anchor == Anchor::InText
                    && !self.in_group(original.object.id) =>
            {
                let x = drag.start.0 + placement.x - original.x;
                let y = drag.start.1 + placement.y - original.y;
                let state = self.state.borrow();
                crate::text_nav::hit(&state.layout, placement.page, f64::from(x), f64::from(y))
                    .and_then(|spot| super::at_spot(state.editor.document(), spot).ok())
                    .map(|at| (original.object.id, at))
            }
            _ => None,
        };
        if let Some((id, at)) = dropped {
            self.arrange_objects(name, |edit, _| {
                edit.put_object_in_text(id, at)?;
                Ok(None)
            });
            self.show_objects();
            return;
        }
        let changed: Vec<Object> = changed
            .into_iter()
            .map(|mut object| {
                // Only the size of an object in the text is its own.
                let before = self.object_by_id(object.id);
                if drag.kind == DragKind::Move
                    && object.anchor == Anchor::InText
                    && !self.in_group(object.id)
                {
                    object = before.clone();
                }
                refresh_contour(&mut object, &before);
                if matches!(drag.kind, DragKind::Resize(_)) {
                    self.fit_table_to_frame(&mut object, &before);
                }
                object
            })
            .collect();
        let put = |edit: &mut Edit, _: &[NodeId]| {
            for object in changed {
                edit.replace_shown(object)?;
            }
            Ok(None)
        };
        match drag.kind {
            // Turned, it stands where it was.
            DragKind::Rotate(_) => self.arrange_objects(name, put),
            _ => self.arrange_moved(name, &[], put),
        }
        self.show_objects();
    }

    /// Selects the object after the selected ones on their page, sheet or
    /// slide, or in their group, or the one before them, from back to
    /// front, going around at the ends (B-124 AC-13).
    fn select_next_object(&self, back: bool) {
        let next = {
            let state = self.state.borrow();
            let last = if back {
                state.objects.first()
            } else {
                state.objects.last()
            };
            let Some((page, _)) = last.and_then(|&id| find(&state.layout, id)) else {
                return;
            };
            // Inside a group, the objects of the group (B-124 AC-19).
            let objects = state.editor.document().objects();
            let group = last.and_then(|&id| objects.holder_of(id));
            let members = group.and_then(|g| Some(find(&state.layout, g.id)?.1.members()));
            let around = members
                .as_ref()
                .unwrap_or(&state.layout.pages[page].objects);
            let around: Vec<&PlacedObject> = around
                .iter()
                .filter(|o| state.selectable.allows(&o.object))
                .collect();
            let at = around.iter().position(|o| Some(&o.object.id) == last);
            let count = around.len();
            at.map(|at| around[(at + if back { count - 1 } else { 1 }) % count])
                .map(|o| o.object.id)
        };
        if let Some(next) = next {
            self.show_object(next);
        }
    }

    /// Selects an object of a page and shows it.
    pub(super) fn show_object(&self, id: NodeId) {
        self.select_objects(vec![id]);
        let at = find(&self.state.borrow().layout, id).map(|(page, o)| (page, o.bounds()));
        if let Some((page, (x0, y0, x1, y1))) = at {
            self.view
                .scroll_to_box(page, (x0.into(), y0.into(), x1.into(), y1.into()));
        }
    }

    /// Select the Next Object: the one after the selected ones, or after the
    /// box whose text has the cursor. With none, it leaves the text for the
    /// first object from the page of the cursor on, going around at the end
    /// of the document (SF-69 AC-6).
    pub fn go_to_next_object(&self) {
        if let Some(Story::TextBox(head)) = self.story() {
            self.leave_story(None);
            self.select_objects(vec![head]);
        }
        if self.has_selected_objects() {
            self.select_next_object(false);
        } else {
            self.select_an_object(false);
        }
    }

    /// Selects the first object from the page of the cursor on, or the last
    /// one of the page. Returns whether there was one.
    fn select_an_object(&self, back: bool) -> bool {
        // Screen View shows its objects in the text, and selects none.
        if self.screen_view() {
            return false;
        }
        let from = self.cursor_page().unwrap_or(0);
        let found = {
            let state = self.state.borrow();
            let pages = &Self::main_layout(&state).pages;
            let around = (0..pages.len()).map(|i| (from + i) % pages.len());
            around.into_iter().find_map(|page| {
                let mut objects = pages[page].objects.iter();
                let allowed = |o: &&PlacedObject| state.selectable.allows(&o.object);
                let object = if back {
                    objects.rfind(allowed)
                } else {
                    objects.find(allowed)
                };
                object.map(|o| o.object.id)
            })
        };
        let Some(found) = found else { return false };
        self.leave_story(None);
        self.show_object(found);
        true
    }

    /// Selects the group that the selected objects are inside of, or
    /// nothing when they are in none (B-124 AC-19).
    fn leave_group(&self) {
        let holder = {
            let state = self.state.borrow();
            let objects = state.editor.document().objects();
            let first = state.objects.first();
            first
                .and_then(|id| objects.holder_of(*id))
                .map(|group| group.id)
        };
        self.select_objects(holder.into_iter().collect());
    }

    /// Selects the first object of the selected group, which a double click
    /// does with the pointer; a locked group is not entered. Returns whether
    /// it went in.
    fn go_into_group(&self) -> bool {
        let first = match &self.selected_objects()[..] {
            &[id] => match self.object_by_id(id) {
                Object {
                    kind: ObjectKind::Group(members),
                    locked: false,
                    ..
                } => members.first().map(|o| o.id),
                _ => None,
            },
            _ => None,
        };
        if let Some(first) = first {
            self.select_objects(vec![first]);
        }
        first.is_some()
    }

    /// Answers a key while objects are selected: the arrows nudge them,
    /// with Alt copies of them as in Pages (OBJ-22), Delete removes them
    /// and Escape deselects them.
    pub(super) fn object_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        if !self.has_selected_objects() {
            // On a page or a slide with no text of its own, Tab goes to the
            // objects (SF-69 AC-6). On a sheet it goes to the window.
            let tab = matches!(
                key,
                gdk::Key::Tab | gdk::Key::KP_Tab | gdk::Key::ISO_Left_Tab
            ) && !modifiers.contains(gdk::ModifierType::CONTROL_MASK);
            let back =
                key == gdk::Key::ISO_Left_Tab || modifiers.contains(gdk::ModifierType::SHIFT_MASK);
            return tab
                && self.story().is_none()
                && self.is_page_layout()
                && !self.is_spreadsheet()
                && self.select_an_object(back);
        }
        let step = if modifiers.contains(gdk::ModifierType::SHIFT_MASK) {
            10.0
        } else {
            1.0
        };
        let copy = modifiers.contains(gdk::ModifierType::ALT_MASK);
        // Screen View does not show where objects are, so it moves none
        // (PXV-01).
        let screen = self.screen_view();
        let nudge = |dx: f64, dy: f64| {
            let (dx, dy) = (Length::from_pt(dx), Length::from_pt(dy));
            if screen {
                return;
            }
            if copy {
                self.nudge_copies(dx, dy);
            } else {
                self.arrange_moved("Move", &[], |edit, ids| {
                    edit.move_objects(ids, dx, dy).map(|()| None)
                });
            }
        };
        match key {
            gdk::Key::Left | gdk::Key::KP_Left => nudge(-step, 0.0),
            gdk::Key::Right | gdk::Key::KP_Right => nudge(step, 0.0),
            gdk::Key::Up | gdk::Key::KP_Up => nudge(0.0, -step),
            gdk::Key::Down | gdk::Key::KP_Down => nudge(0.0, step),
            gdk::Key::Delete | gdk::Key::KP_Delete | gdk::Key::BackSpace => self.delete_objects(),
            // Of an object inside a group, Escape selects nothing either, as
            // in iWork 16.0 (D-154).
            gdk::Key::Escape => self.select_objects(Vec::new()),
            gdk::Key::Return | gdk::Key::KP_Enter
                if modifiers.contains(gdk::ModifierType::CONTROL_MASK)
                    && self.in_group(self.selected_objects()[0]) =>
            {
                self.leave_group();
            }
            gdk::Key::Tab | gdk::Key::KP_Tab | gdk::Key::ISO_Left_Tab
                if !modifiers.contains(gdk::ModifierType::CONTROL_MASK) =>
            {
                let back = key == gdk::Key::ISO_Left_Tab
                    || modifiers.contains(gdk::ModifierType::SHIFT_MASK);
                self.select_next_object(back);
            }
            // Return edits the text of a selected text box or shape
            // (OBJ-08, OBJ-13), and goes into a group (SF-69 AC-7).
            gdk::Key::Return | gdk::Key::KP_Enter => {
                let ids = self.selected_objects();
                let found = match ids[..] {
                    [id] => find(&self.state.borrow().layout, id)
                        .map(|(page, placed)| (id, page, placed.object.holds_text())),
                    _ => None,
                };
                match (found, &ids[..]) {
                    (Some((id, page, true)), _) => self.edit_text_box(id, page, None),
                    // Of a gallery it places the image (B-124-images AC-29).
                    _ if self.place_gallery_image() => {}
                    _ if self.go_into_group() => {}
                    // On a sheet it goes into the first cell of a table.
                    (_, &[id])
                        if self.is_spreadsheet()
                            && self.table_of(id).is_some()
                            && !self.in_group(id) =>
                    {
                        self.select_cell(id, (0, 0));
                    }
                    _ => {}
                }
            }
            // The window opens the context menu with Menu and Shift+F10
            // (B-168 AC-12).
            gdk::Key::Menu => return false,
            gdk::Key::F10 if modifiers == gdk::ModifierType::SHIFT_MASK => return false,
            // Other keys do nothing while objects are selected, rather
            // than typing in the text that is not in sight.
            _ => return !modifiers.contains(gdk::ModifierType::CONTROL_MASK),
        }
        true
    }
}

/// The size that a new picture takes, in points: a pixel to a point, or a
/// PDF at its size, kept in proportion to fit `room`.
fn picture_size(picture: &desk_model::Picture, room: (f64, f64)) -> (f64, f64) {
    let (w, h) = (f64::from(picture.width()), f64::from(picture.height()));
    let fit = (room.0 / w).min(room.1 / h).min(1.0);
    (w * fit, h * fit)
}

/// Traces again the contour that text wraps tightly around an object
/// whose shape, picture or size `before` changed (OBJ-17).
pub(crate) fn refresh_contour(object: &mut Object, before: &Object) {
    if object.contour.is_none() {
        return;
    }
    let changed = object.kind != before.kind
        || !object.picture.looks_like(&before.picture)
        || object.wrap_threshold != before.wrap_threshold
        || object.frame.width != before.frame.width
        || object.frame.height != before.frame.height;
    if changed {
        desk_render::trace_contour(object);
    }
}

/// Whether a click on an object selects all of its text, as a click on a
/// text placeholder does (INT-04, W024): not once its text was typed
/// over, nor on one already selected, which the click moves, nor on a
/// locked one.
fn takes_placeholder_click(object: &Object, selected: bool) -> bool {
    let text_placeholder = object
        .placeholder
        .as_ref()
        .is_some_and(|p| p.kind == desk_model::PlaceholderKind::Text && !p.filled);
    text_placeholder && object.holds_text() && !object.locked && !selected
}

#[cfg(test)]
mod tests {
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
    fn obj_08_a_new_line_has_the_arrowheads_its_command_names() {
        crate::with_gtk(|| {
            let document = desk_model::Document::new_word_processing();
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            let ends = |shape| {
                editor.insert_shape(shape);
                let object = editor.selected_objects()[0];
                let document = editor.document();
                let stroke = document
                    .objects()
                    .get(object)
                    .unwrap()
                    .style
                    .stroke
                    .unwrap();
                (stroke.start, stroke.end)
            };
            assert_eq!(ends(NewShape::Line), (LineEnd::None, LineEnd::None));
            let both = ends(NewShape::ArrowLine { both: true });
            assert_eq!(both, (LineEnd::Arrow, LineEnd::Arrow));
            let one = ends(NewShape::ArrowLine { both: false });
            assert_eq!(one, (LineEnd::None, LineEnd::Arrow));
        });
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

    /// T171, S045.
    #[test]
    fn b124_t171_s045_the_order_is_that_of_the_page_the_sheet_or_the_slide() {
        crate::with_gtk(|| {
            let mut slides = desk_model::Editor::new(desk_model::Document::new_presentation());
            slides.edit("Add", |e| e.add_layout_page(0)).unwrap();
            for document in [
                desk_model::Document::new_word_processing(),
                desk_model::Document::new_spreadsheet("Sheet", "Table"),
                slides.document().clone(),
            ] {
                let two_slides = document.slides().is_some_and(|s| s.len() > 1);
                let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
                let insert = |shape| {
                    editor.insert_shape(shape);
                    editor.selected_objects()[0]
                };
                let mut on_page = vec![insert(NewShape::Star), insert(NewShape::Ellipse)];
                if two_slides {
                    // In front in the document, on the other slide.
                    let far = insert(NewShape::Rectangle);
                    editor.set_object("Move", |o| o.anchor = Anchor::Page(1));
                    assert!(!on_page.contains(&far));
                }
                if editor.document().is_spreadsheet() {
                    // The table that a sheet starts with.
                    let objects = editor.document().objects().iter().map(|o| o.id).collect();
                    on_page = objects;
                }
                let state = |ids: &[NodeId]| {
                    editor.select_objects(ids.to_vec());
                    let mut state = crate::commands::State::default();
                    editor.selected_object_state(&mut state);
                    (state.front, state.back)
                };
                let (first, last) = (on_page[0], on_page[on_page.len() - 1]);
                assert_eq!(state(&[last]), (true, false));
                assert_eq!(state(&[first]), (false, true));
                // With every object of the page, none is passed.
                assert_eq!(state(&on_page), (true, true));
                state(&[first]);
                editor.layer_objects(Layer::Front);
                assert_eq!(state(&[first]), (true, false));
                // The order of the other slide stays.
                if two_slides {
                    let document = editor.document();
                    let order: Vec<Anchor> = document.objects().iter().map(|o| o.anchor).collect();
                    assert_eq!(*order.last().unwrap(), Anchor::Page(1));
                }
            }
        });
    }

    /// S110, S111, S112.
    #[test]
    fn b124_s110_s111_s112_objects_are_lined_up_spread_grouped_flipped_and_locked_on_every_surface()
    {
        crate::with_gtk(|| {
            for document in [
                desk_model::Document::new_word_processing(),
                desk_model::Document::new_spreadsheet("Sheet", "Table"),
                desk_model::Document::new_presentation(),
            ] {
                let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
                let ids: Vec<NodeId> = [(10.0, 10.0), (30.0, 90.0), (200.0, 200.0)]
                    .into_iter()
                    .map(|(x, y)| {
                        editor.insert_shape(NewShape::Rectangle);
                        let frame = Frame::from_pt(x, y, 20.0, 40.0);
                        editor.set_object("Place", |o| o.frame = frame);
                        editor.selected_objects()[0]
                    })
                    .collect();
                let places = || -> Vec<(f64, f64)> {
                    let state = editor.state.borrow();
                    let round = |v: f32| (f64::from(v) * 100.0).round() / 100.0;
                    ids.iter()
                        .map(|&id| find(&state.layout, id).unwrap().1)
                        .map(|o| (round(o.x), round(o.y)))
                        .collect()
                };
                editor.select_objects(ids.clone());
                editor.distribute_objects(Distribution::Evenly);
                assert_eq!(places(), [(10.0, 10.0), (105.0, 105.0), (200.0, 200.0)]);
                editor.align_objects(ObjectAlignment::Left);
                assert_eq!(places(), [(10.0, 10.0), (10.0, 105.0), (10.0, 200.0)]);
                editor.group_objects();
                let group = editor.object_info().unwrap();
                assert!(matches!(group.object.kind, ObjectKind::Group(_)));
                assert_eq!(group.measures.height, Some(230.0));
                editor.flip_objects(true);
                assert!(editor.object_info().unwrap().object.flip_horizontal);
                editor.ungroup_objects();
                assert_eq!(editor.selected_objects().len(), 3);
                // A locked object stays where it is.
                editor.set_move_with_text(false);
                editor.lock_objects(true);
                editor.align_objects(ObjectAlignment::Top);
                assert_eq!(places()[2], (10.0, 200.0));
            }
        });
    }

    #[test]
    fn b124_an_object_deleted_or_undone_during_a_drag_is_dropped_nowhere() {
        use gdk::ModifierType as M;
        crate::with_gtk(|| {
            let document = desk_model::Document::new_page_layout();
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            for undo in [false, true] {
                editor.insert_shape(NewShape::Rectangle);
                let frame = Frame::from_pt(100.0, 100.0, 60.0, 40.0);
                let count = || editor.state.borrow().editor.document().objects().len();
                if !undo {
                    editor.set_object("Place", |o| o.frame = frame);
                }
                let (x, y) = {
                    let state = editor.state.borrow();
                    let (_, placed) = find(&state.layout, state.objects[0]).unwrap();
                    placed.center()
                };
                let (px, py) = editor.view.to_area(0, x.into(), y.into()).unwrap();
                assert!(editor.press_object(1, px, py, M::empty()));
                editor.drag_objects(px + 30.0, py + 30.0, M::empty());
                assert!(editor.dragging_objects());
                if undo {
                    editor.undo();
                } else {
                    editor.delete_objects();
                }
                editor.end_object_drag();
                assert!(!editor.dragging_objects());
                assert_eq!(count(), 0);
            }
        });
    }

    /// AC-27 to AC-30 of docs/specs/B-124-arrange.md, and KS-1182.
    #[test]
    fn obj_27_a_handle_dragged_snaps_and_shows_why() {
        use gdk::ModifierType as M;
        crate::with_gtk(|| {
            let document = desk_model::Document::new_page_layout();
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            let ids: Vec<NodeId> = [
                (100.0, 100.0, 60.0),
                (100.0, 200.0, 90.0),
                (400.0, 300.0, 90.0),
            ]
            .into_iter()
            .map(|(x, y, width)| {
                editor.insert_shape(NewShape::Rectangle);
                let frame = Frame::from_pt(x, y, width, 40.0);
                editor.set_object("Place", |o| o.frame = frame);
                editor.selected_objects()[0]
            })
            .collect();
            let shown = |id| {
                let state = editor.state.borrow();
                let (_, placed) = find(&state.layout, id).unwrap();
                (placed.x.round(), placed.width.round())
            };
            // Drags the right handle of the first across the page, to a
            // place, and gives how many lines show.
            let drag = |x: f64, modifiers| {
                editor.select_objects(vec![ids[0]]);
                let area = |x, y| editor.view.to_area(0, x, y).unwrap();
                let (_, width) = shown(ids[0]);
                let (hx, hy) = area(100.0 + f64::from(width), 120.0);
                assert!(editor.press_object(1, hx, hy, M::empty()));
                let (tx, ty) = area(x, 120.0);
                crate::preferences::with_changed(
                    |p| (p.guides_at_center, p.guides_at_edges) = (false, false),
                    || editor.drag_objects(tx, ty, modifiers),
                );
                let lines = editor
                    .state
                    .borrow()
                    .guides
                    .iter()
                    .filter(|g| g.look == crate::view::GuideLook::Measure)
                    .count();
                editor.end_object_drag();
                (shown(ids[0]).1, lines)
            };
            // Three have the size now, and each has its line.
            assert_eq!(drag(188.0, M::empty()), (90.0, 3));
            editor.undo();
            // Ctrl turns the guides off while it is held.
            assert_eq!(drag(188.0, M::CONTROL_MASK), (88.0, 0));
            editor.undo();
            // Inside a group, the others of the group count, and it does not.
            editor.select_objects(vec![ids[0], ids[1]]);
            editor.group_objects();
            editor.select_objects(vec![ids[2]]);
            editor.delete_objects();
            assert_eq!(drag(188.0, M::empty()), (90.0, 2));
        });
    }

    #[test]
    fn b124_ac18_ac19_an_object_inside_a_group_is_selected_and_changed() {
        use gdk::ModifierType as M;
        crate::with_gtk(|| {
            for document in [
                desk_model::Document::new_page_layout(),
                desk_model::Document::new_spreadsheet("Sheet", "Table"),
                desk_model::Document::new_presentation(),
            ] {
                let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
                editor.select_all_objects();
                editor.delete_objects();
                let ids: Vec<NodeId> = [100.0, 220.0, 340.0, 100.0]
                    .into_iter()
                    .enumerate()
                    .map(|(i, x)| {
                        editor.insert_shape(NewShape::Rectangle);
                        let y = if i == 3 { 400.0 } else { 200.0 };
                        let frame = Frame::from_pt(x, y, 60.0, 40.0);
                        editor.set_object("Place", |o| o.frame = frame);
                        editor.selected_objects()[0]
                    })
                    .collect();
                let (a, b, c, outside) = (ids[0], ids[1], ids[2], ids[3]);
                editor.select_objects(vec![a, b, c]);
                editor.group_objects();
                let group = editor.selected_objects()[0];
                let selected = || editor.selected_objects();
                let shown = |id| {
                    let state = editor.state.borrow();
                    let (_, placed) = find(&state.layout, id).unwrap();
                    let (x, y) = placed.center();
                    (x.round(), y.round(), placed.object.rotation)
                };
                let press = |presses, id, modifiers| {
                    let (x, y, _) = shown(id);
                    let (x, y) = editor.view.to_area(0, x.into(), y.into()).unwrap();
                    let used = editor.press_object(presses, x, y, modifiers);
                    (used, x, y)
                };
                let click = |id, modifiers| {
                    assert!(press(1, id, modifiers).0);
                    editor.end_object_drag();
                };
                let none = M::empty();

                // A click selects the group and a double click the object
                // under it; then a click selects another of the group.
                click(b, none);
                assert_eq!(selected(), [group]);
                press(2, b, none);
                assert_eq!(selected(), [b]);
                assert_eq!(editor.object_info().unwrap().object.id, b);
                click(c, none);
                assert_eq!(selected(), [c]);
                // Shift adds one of the group, in the order of the group.
                click(a, M::SHIFT_MASK);
                assert_eq!(selected(), [a, c]);
                // With one outside, the group is what goes along.
                click(outside, M::SHIFT_MASK);
                assert_eq!(selected(), [group, outside]);
                // Tab goes around the group, and Escape out of it.
                press(1, outside, none);
                editor.end_object_drag();
                click(b, none);
                press(2, b, none);
                for next in [c, a, b] {
                    assert!(editor.object_key(gdk::Key::Tab, none));
                    assert_eq!(selected(), [next]);
                }
                // Its outline shows, without handles, under the object.
                {
                    let marks = editor.view.object_marks();
                    let handles: Vec<_> = marks.iter().map(|m| m.handles.len()).collect();
                    assert_eq!((handles, marks[0].holder), (vec![0, 8], true));
                }
                editor.object_key(gdk::Key::Escape, none);
                assert_eq!(selected(), []);
                press(2, b, none);
                editor.object_key(gdk::Key::Return, M::CONTROL_MASK);
                assert_eq!(selected(), [group]);

                // The group keeps the lock of its objects, which have an
                // order of their own.
                let mut state = crate::commands::State::default();
                press(2, b, none);
                editor.selected_object_state(&mut state);
                assert!(state.inside);
                use crate::commands::When;
                for when in [When::Unlocked, When::Objects, When::Group] {
                    assert!(!when.holds(&state), "{when:?}");
                }
                assert!(When::Forward.holds(&state) && When::Backward.holds(&state));

                // Turned with the group, it goes where it is dragged, and
                // the others stay.
                editor.select_objects(vec![group]);
                editor.arrange_objects("Rotate", |edit, ids| {
                    edit.rotate_objects(ids, 9_000).map(|()| None)
                });
                assert_eq!(shown(a), (250.0, 340.0, 9_000));
                let others = (shown(b), shown(c));
                press(2, a, none);
                assert_eq!(selected(), [a]);
                let (_, x, y) = press(1, a, none);
                let scale = editor.view.scale();
                editor.drag_objects(x + 90.0 * scale, y + 33.0 * scale, M::CONTROL_MASK);
                editor.end_object_drag();
                assert_eq!(shown(a), (340.0, 373.0, 9_000));
                assert_eq!((shown(b), shown(c)), others);
                assert_eq!(selected(), [a]);
                // The Inspector measures it as it shows.
                let info = editor.object_info().unwrap();
                assert!(info.inside);
                let rounded = |v: Option<f64>| v.map(f64::round);
                assert_eq!(rounded(info.measures.x), Some(320.0));
                assert_eq!(info.measures.rotation, Some(9_000));
                editor.set_object("Rotate", |o| o.rotation = 0);
                assert_eq!(shown(a), (340.0, 373.0, 0));
                assert_eq!((shown(b), shown(c)), others);
                editor.undo();
                editor.undo();

                // Deleted, it leaves the others, and the last is no group.
                editor.select_objects(vec![a, b]);
                editor.object_key(gdk::Key::Delete, none);
                assert_eq!(selected(), []);
                assert_eq!(editor.document().objects().len(), 2);
                assert_eq!(shown(c), others.1);
                editor.undo();

                // A locked group is not entered.
                editor.select_objects(vec![group]);
                editor.set_move_with_text(false);
                editor.lock_objects(true);
                press(2, b, none);
                assert_eq!(selected(), [group]);
            }
        });
    }

    /// The order, Group and the copies of the objects of a group (D-154).
    #[test]
    fn b124_ac20_the_commands_act_among_the_objects_of_a_group() {
        use crate::commands::When;
        crate::with_gtk(|| {
            for document in [
                desk_model::Document::new_page_layout(),
                desk_model::Document::new_spreadsheet("Sheet", "Table"),
                desk_model::Document::new_presentation(),
            ] {
                let on_page = !document.is_spreadsheet() && !document.is_presentation();
                let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
                editor.select_all_objects();
                editor.delete_objects();
                let ids: Vec<NodeId> = [100.0, 220.0, 340.0]
                    .into_iter()
                    .map(|x| {
                        editor.insert_shape(NewShape::Rectangle);
                        let frame = Frame::from_pt(x, 200.0, 60.0, 40.0);
                        editor.set_object("Place", |o| o.frame = frame);
                        editor.selected_objects()[0]
                    })
                    .collect();
                let [a, b, c] = ids[..] else { unreachable!() };
                editor.select_objects(ids.clone());
                editor.group_objects();
                let group = editor.selected_objects()[0];
                editor.set_object("Rotate", |o| o.rotation = 9_000);
                let members = |id| -> Vec<NodeId> {
                    let document = editor.document();
                    let group = document.objects().get(id).unwrap();
                    group.members().iter().map(|m| m.id).collect()
                };
                let shown = |id| {
                    let state = editor.state.borrow();
                    let (_, placed) = find(&state.layout, id).unwrap();
                    let (x, y) = placed.center();
                    (x.round(), y.round())
                };
                let holds = |when: When| {
                    let mut state = crate::commands::State::default();
                    editor.selected_object_state(&mut state);
                    when.holds(&state)
                };

                editor.select_objects(vec![a]);
                assert!(holds(When::Forward) && !holds(When::Backward));
                editor.layer_objects(Layer::Forward);
                assert_eq!(members(group), [b, a, c]);
                editor.layer_objects(Layer::Front);
                assert_eq!(members(group), [b, c, a]);
                assert!(!holds(When::Forward) && holds(When::Backward));
                editor.undo();
                editor.undo();
                assert_eq!(members(group), [a, b, c]);

                // Two of them make a group inside, and all three do not.
                editor.select_objects(ids.clone());
                assert!(!holds(When::Objects));
                let before = [a, b, c].map(shown);
                editor.select_objects(vec![a, c]);
                assert!(holds(When::Objects));
                editor.group_objects();
                let inner = editor.selected_objects()[0];
                assert_eq!(members(group), [b, inner]);
                assert_eq!(members(inner), [a, c]);
                assert_eq!([a, b, c].map(shown), before);
                assert!(holds(When::Group) && !holds(When::Unlocked));
                editor.ungroup_objects();
                assert_eq!(members(group), [b, a, c]);
                assert_eq!(editor.selected_objects(), [a, c]);
                assert_eq!([a, b, c].map(shown), before);
                editor.undo();
                editor.undo();

                // A copy goes on a page of a document, and stays in the
                // group on a sheet and on a slide.
                editor.select_objects(vec![b]);
                let at = shown(b);
                editor.duplicate_objects();
                let copy = editor.selected_objects()[0];
                assert_eq!(shown(copy), (at.0 + 10.0, at.1 + 10.0));
                let place = |on_page: bool, last: NodeId| {
                    let inside = members(group).last() == Some(&last);
                    assert_eq!((inside, members(group)[..3] == ids), (!on_page, true));
                    assert_eq!([a, b, c].map(shown), before);
                };
                place(on_page, copy);
                editor.undo();

                editor.select_objects(vec![b]);
                assert!(editor.copy_objects());
                assert!(editor.paste_objects());
                let copy = editor.selected_objects()[0];
                assert_eq!(shown(copy), (at.0 + 10.0, at.1 + 10.0));
                place(on_page, copy);
                editor.undo();
            }
        });
    }

    /// T172, S111, S112.
    #[test]
    fn b124_t172_s111_s112_the_keys_and_the_drags_of_the_objects_on_every_surface() {
        use gdk::ModifierType as M;
        crate::with_gtk(|| {
            for document in [
                desk_model::Document::new_page_layout(),
                desk_model::Document::new_spreadsheet("Sheet", "Table"),
                desk_model::Document::new_presentation(),
            ] {
                let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
                // A sheet starts with a table.
                editor.select_all_objects();
                editor.delete_objects();
                let ids: Vec<NodeId> = [100.0, 220.0, 340.0]
                    .into_iter()
                    .map(|x| {
                        editor.insert_shape(NewShape::Rectangle);
                        let frame = Frame::from_pt(x, 200.0, 60.0, 40.0);
                        editor.set_object("Place", |o| o.frame = frame);
                        editor.selected_objects()[0]
                    })
                    .collect();
                let object = |id: NodeId| editor.document().objects().get(id).unwrap().clone();
                let spot = |id: NodeId, across: f32, down: f32| {
                    let state = editor.state.borrow();
                    let (_, placed) = find(&state.layout, id).unwrap();
                    placed.to_page(placed.width * across, placed.height * down)
                };
                let at = |(x, y): (f32, f32)| editor.view.to_area(0, x.into(), y.into()).unwrap();
                let press = |spot, modifiers| {
                    let (x, y) = at(spot);
                    editor.press_object(1, x, y, modifiers)
                };
                let drag = |spot: (f32, f32), (dx, dy): (f32, f32), from: M, modifiers: M| {
                    assert!(press(spot, from));
                    let (x, y) = at((spot.0 + dx, spot.1 + dy));
                    editor.drag_objects(x, y, modifiers);
                    editor.end_object_drag();
                };
                let selected = || editor.selected_objects();
                let none = M::empty();

                // Tab goes over the objects from back to front and around.
                editor.select_objects(vec![ids[0]]);
                for (key, modifiers, next) in [
                    (gdk::Key::Tab, none, 1),
                    (gdk::Key::Tab, none, 2),
                    (gdk::Key::Tab, none, 0),
                    (gdk::Key::ISO_Left_Tab, M::SHIFT_MASK, 2),
                    (gdk::Key::ISO_Left_Tab, M::SHIFT_MASK, 1),
                ] {
                    assert!(editor.object_key(key, modifiers));
                    assert_eq!(selected(), [ids[next]]);
                }
                // An arrow moves by a point, or by ten.
                let before = object(ids[1]).frame.x.to_pt();
                editor.object_key(gdk::Key::Right, none);
                editor.object_key(gdk::Key::Right, M::SHIFT_MASK);
                assert_eq!(object(ids[1]).frame.x.to_pt(), before + 11.0);
                editor.undo();
                editor.undo();

                // A click with Shift or Ctrl adds an object or takes it away.
                assert!(press(spot(ids[0], 0.5, 0.5), none));
                assert!(press(spot(ids[1], 0.5, 0.5), M::SHIFT_MASK));
                assert_eq!(selected(), ids[..2]);
                assert!(press(spot(ids[0], 0.5, 0.5), M::CONTROL_MASK));
                assert_eq!(selected(), ids[1..2]);
                editor.end_object_drag();

                // From a blank place between two objects, a drag takes the
                // one it covers, and with Alt those on both sides.
                editor.select_objects(Vec::new());
                let blank = (190.0, 220.0);
                press(blank, none);
                let (x, y) = at((230.0, 225.0));
                assert!(editor.drag_marquee(x, y, false));
                assert_eq!(selected(), ids[1..2]);
                assert!(editor.drag_marquee(x, y, true));
                assert_eq!(selected(), ids[..2]);
                editor.end_marquee();
                // One that starts with Shift or Ctrl adds what it covers.
                for modifiers in [M::SHIFT_MASK, M::CONTROL_MASK] {
                    editor.select_objects(vec![ids[2]]);
                    press(blank, modifiers);
                    let (x, y) = at((230.0, 225.0));
                    assert!(editor.drag_marquee(x, y, false));
                    assert_eq!(selected(), ids[1..]);
                    editor.end_marquee();
                }

                // Ctrl leaves a move without guides, Shift keeps it straight.
                editor.select_objects(Vec::new());
                let middle = spot(ids[0], 0.5, 0.5);
                drag(middle, (3.0, 50.0), none, M::SHIFT_MASK | M::CONTROL_MASK);
                let frame = object(ids[0]).frame;
                assert_eq!((frame.x.to_pt(), frame.y.to_pt()), (100.0, 250.0));
                editor.undo();

                // A corner, with Shift in proportion, with Alt both ways.
                let frame = |id| {
                    let f = object(id).frame;
                    [f.x, f.y, f.width, f.height].map(|l| l.to_pt().round())
                };
                editor.select_objects(vec![ids[0]]);
                let corner = spot(ids[0], 1.0, 1.0);
                drag(corner, (60.0, 0.0), none, none);
                assert_eq!(frame(ids[0]), [100.0, 200.0, 120.0, 40.0]);
                editor.undo();
                drag(corner, (60.0, 0.0), none, M::SHIFT_MASK);
                assert_eq!(frame(ids[0]), [100.0, 200.0, 120.0, 80.0]);
                editor.undo();
                drag(corner, (10.0, 10.0), none, M::ALT_MASK);
                assert_eq!(frame(ids[0]), [90.0, 190.0, 80.0, 60.0]);
                editor.undo();
                drag(corner, (30.0, 0.0), none, M::SHIFT_MASK | M::ALT_MASK);
                assert_eq!(frame(ids[0]), [70.0, 180.0, 120.0, 80.0]);
                editor.undo();

                // Ctrl turns it about its center, and with Alt about the
                // corner across, which stays where it is; Shift goes by
                // steps of 45 degrees.
                let ctrl = M::CONTROL_MASK;
                drag(spot(ids[0], 1.0, 0.5), (-30.0, -30.0), ctrl, ctrl);
                assert_eq!(object(ids[0]).rotation, 9000);
                assert_eq!(frame(ids[0]), [100.0, 200.0, 60.0, 40.0]);
                editor.undo();
                let steps = ctrl | M::SHIFT_MASK;
                drag(spot(ids[0], 1.0, 0.5), (-28.0, -30.0), ctrl, steps);
                assert_eq!(object(ids[0]).rotation, 9000);
                editor.undo();
                let pivot = spot(ids[0], 0.0, 0.5);
                let turn = M::CONTROL_MASK | M::ALT_MASK | M::SHIFT_MASK;
                drag(spot(ids[0], 1.0, 0.5), (-58.0, -60.0), ctrl, turn);
                assert_eq!(object(ids[0]).rotation, 9000);
                let after = spot(ids[0], 0.0, 0.5);
                assert!((after.0 - pivot.0).abs() < 0.1 && (after.1 - pivot.1).abs() < 0.1);
                editor.undo();

                // The order, the lock and the copies.
                let order = || -> Vec<NodeId> {
                    let document = editor.document();
                    document.objects().iter().map(|o| o.id).collect()
                };
                for (layer, place) in [
                    (Layer::Forward, 1),
                    (Layer::Front, 2),
                    (Layer::Backward, 1),
                    (Layer::Back, 0),
                ] {
                    editor.layer_objects(layer);
                    assert_eq!(order()[place], ids[0], "{layer:?}");
                }
                editor.set_move_with_text(false);
                editor.lock_objects(true);
                editor.object_key(gdk::Key::Right, none);
                assert_eq!(frame(ids[0]), [100.0, 200.0, 60.0, 40.0]);
                editor.lock_objects(false);
                editor.duplicate_objects();
                assert_eq!(order().len(), 4);
                assert_ne!(selected(), ids[..1]);
                editor.undo();
                editor.select_objects(vec![ids[0]]);

                // Alt and an arrow leave a copy, and so does a drag with Alt.
                let count = || editor.document().objects().len();
                editor.object_key(gdk::Key::Down, M::ALT_MASK);
                assert_eq!(count(), 4);
                editor.object_key(gdk::Key::Delete, none);
                assert_eq!(count(), 3);
                drag(spot(ids[2], 0.5, 0.5), (0.0, 90.0), none, M::ALT_MASK);
                assert_eq!(count(), 4);
                assert_eq!(object(ids[2]).frame.y.to_pt(), 200.0);
                editor.object_key(gdk::Key::Escape, none);
                assert!(selected().is_empty());
            }
        });
    }

    /// T171.
    #[test]
    fn b124_t171_the_measures_are_those_that_all_the_objects_share() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                desk_model::Document::new_word_processing(),
            );
            editor.insert_shape(NewShape::Star);
            let star = editor.selected_objects()[0];
            editor.insert_shape(NewShape::Ellipse);
            let both = vec![star, editor.selected_objects()[0]];
            editor.set_object("Size", |o| {
                o.frame.width = Length::from_points(200);
                o.keep_proportions = true;
            });
            editor.select_objects(both.clone());
            let info = editor.object_info().unwrap();
            let measures = info.measures;
            assert!(measures.height.is_some() && measures.width.is_none());
            assert_eq!(measures.rotation, Some(0));
            assert_eq!(measures.proportions, None);
            assert!(measures.chooses_proportions && info.turns && !info.all_locked);
            // One locked object is not all of them.
            editor.select_objects(vec![star]);
            editor.set_move_with_text(false);
            editor.lock_objects(true);
            assert!(editor.object_info().unwrap().all_locked);
            editor.select_objects(both);
            assert!(!editor.object_info().unwrap().all_locked);
            // A table has no proportions to keep, and stays upright.
            editor.insert_table();
            let table = editor.document().objects().iter().last().unwrap().id;
            editor.select_objects(vec![table]);
            let info = editor.object_info().unwrap();
            assert!(!info.measures.chooses_proportions && !info.turns);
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
    fn b168_ac12_the_menu_keys_reach_the_window_with_objects_selected() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                desk_model::Document::new_word_processing(),
            );
            editor.insert_shape(NewShape::Star);
            assert!(editor.has_selected_objects());
            // The window opens the context menu with them, so the objects
            // leave them alone; other keys still do nothing.
            let none = gdk::ModifierType::empty();
            assert!(!editor.object_key(gdk::Key::Menu, none));
            assert!(!editor.object_key(gdk::Key::F10, gdk::ModifierType::SHIFT_MASK));
            assert!(editor.object_key(gdk::Key::a, none));
        });
    }

    #[test]
    fn obj_33_the_pointer_shows_what_a_press_does() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                desk_model::Document::new_word_processing(),
            );
            editor.insert_shape(NewShape::Star);
            let id = editor.selected_objects()[0];
            let (page, placed) = {
                let state = editor.state.borrow();
                let (page, placed) = find(&state.layout, id).unwrap();
                (page, placed.into_owned())
            };
            let at = |(x, y): (f32, f32)| {
                editor
                    .view
                    .to_area(page, f64::from(x), f64::from(y))
                    .unwrap()
            };
            let with = |spot, state| {
                let (x, y) = at(spot);
                editor.pointer_at(x, y, state)
            };
            let pointer = |spot| with(spot, gdk::ModifierType::empty());
            let corner = placed.to_page(placed.width, placed.height);
            assert_eq!(pointer(corner), "se-resize");
            // With Ctrl the handle turns the object (B-112).
            let ctrl = gdk::ModifierType::CONTROL_MASK;
            assert_eq!(with(corner, ctrl), super::super::pointers::TURN);
            let middle = placed.center();
            assert_eq!(pointer(middle), "move");
            // Not selected, a press selects it and drags it at once.
            editor.select_objects(Vec::new());
            assert_eq!(pointer(corner), "move");
            assert_eq!(pointer(middle), "move");
            // Locked, it is selected but not moved nor resized.
            editor.select_objects(vec![id]);
            editor.set_move_with_text(false);
            editor.lock_objects(true);
            assert_eq!(pointer(middle), "default");
            // Over the text of the body, the text pointer.
            let (lx, ly) = {
                let state = editor.state.borrow();
                let line = &state.layout.pages[0].lines[0];
                (
                    line.origin.0 + line.line.x + 1.0,
                    (line.top() + line.bottom()) / 2.0,
                )
            };
            assert_eq!(pointer((lx, ly)), "text");
        });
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

    #[test]
    fn obj_21_obj_25_presses_find_objects_but_behind_ones_only_off_the_text() {
        let mut editor = desk_model::Editor::new(desk_model::Document::new_word_processing());
        let start = editor.document().start();
        let (front, back) = editor
            .edit("Add", |e| {
                e.insert_text(start, "Some text at the top of the page.")?;
                // Filled, as shapes are inserted: an unfilled one is
                // found only on its outline.
                let fill = Some(Fill::Color(Rgba::rgb(0x6c, 0x9f, 0xd8)));
                let front = e.new_id();
                let mut ellipse = Object::new(
                    front,
                    Shape::Ellipse.into(),
                    Frame::from_pt(300.0, 400.0, 100.0, 50.0),
                );
                ellipse.style.fill = fill.clone();
                e.add_object(ellipse)?;
                let back = e.new_id();
                let mut behind = Object::new(
                    back,
                    Shape::Rectangle.into(),
                    Frame::from_pt(0.0, 0.0, 600.0, 800.0),
                );
                behind.style.fill = fill;
                behind.wrap = Wrap::Behind;
                e.insert_object(0, behind)?;
                Ok((front, back))
            })
            .unwrap();
        let layout = crate::lay_out(editor.document());
        let line = &layout.pages[0].lines[0];
        let (tx, ty) = (line.origin.0 + 5.0, (line.top() + line.bottom()) / 2.0);
        let all = Selectable {
            background: true,
            masters: true,
        };
        assert_eq!(hit(&layout, 0, 350.0, 420.0, 2.0, all), Some(front));
        assert_eq!(hit(&layout, 0, 10.0, 700.0, 2.0, all), Some(back));
        assert_eq!(hit(&layout, 0, tx, ty, 2.0, all), None);
        // Until background objects are made selectable (OBJ-25).
        let none = Selectable::default();
        assert_eq!(hit(&layout, 0, 350.0, 420.0, 2.0, none), Some(front));
        assert_eq!(hit(&layout, 0, 10.0, 700.0, 2.0, none), None);
    }

    #[test]
    fn obj_01_a_new_picture_takes_a_point_a_pixel_within_the_margins() {
        let png = |w: u32, h: u32| {
            let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
            bytes.extend_from_slice(&w.to_be_bytes());
            bytes.extend_from_slice(&h.to_be_bytes());
            desk_model::Picture::from_png(bytes).unwrap()
        };
        assert_eq!(picture_size(&png(200, 100), (468.0, 648.0)), (200.0, 100.0));
        assert_eq!(picture_size(&png(936, 200), (468.0, 648.0)), (468.0, 100.0));
    }

    #[test]
    fn vmi_02_the_defaults_are_those_of_a_new_object() {
        let shape = default_style(&Shape::Rectangle.into());
        assert!(shape.fill.is_some() && shape.stroke.is_some());
        assert_eq!(shape.opacity, 100);
        assert!(shape.shadow.is_none() && shape.reflection.is_none());
        let line = default_style(&Shape::Line { rising: false }.into());
        assert!(line.fill.is_none() && line.stroke.is_some());
        let text = default_style(&ObjectKind::TextBox(TextBox::new(
            Arc::from([]),
            Length::from_points(4),
        )));
        assert_eq!(text, GraphicStyle::default());
    }

    #[test]
    fn int_04_a_click_on_a_text_placeholder_selects_all_its_text() {
        crate::with_gtk(|| {
            let document = crate::templates::stationery("envelope-classic").unwrap();
            let recipient = document
                .objects()
                .iter()
                .find(|o| {
                    o.placeholder.as_ref().and_then(|p| p.tag.as_deref()) == Some("recipient")
                })
                .unwrap()
                .clone();
            assert!(takes_placeholder_click(&recipient, false));
            // One selected already is moved; one locked is not edited.
            assert!(!takes_placeholder_click(&recipient, true));
            let mut locked = recipient.clone();
            locked.locked = true;
            assert!(!takes_placeholder_click(&locked, false));
            let mut plain = recipient.clone();
            plain.placeholder = None;
            assert!(!takes_placeholder_click(&plain, false));
            // Once typed over, a click edits it as any text box.
            let mut filled = recipient.clone();
            if let Some(p) = filled.placeholder.as_mut() {
                p.filled = true;
            }
            assert!(!takes_placeholder_click(&filled, false));
            let view = crate::view::DocumentView::new();
            let editor = TextEditor::new(&view, document);
            editor.select_placeholder_text(recipient.id, 0);
            assert_eq!(
                editor.selected_text(),
                "Recipient Name\nStreet Address\nCity and Postal Code"
            );
            // Typing replaces it, and the placeholder is filled.
            editor.replace_selection("Typing", "Ana Souza");
            editor.leave_story(None);
            let typed = editor.object_by_id(recipient.id);
            assert!(typed.placeholder.as_ref().is_some_and(|p| p.filled));
            assert!(!takes_placeholder_click(&typed, false));
        });
    }
}
