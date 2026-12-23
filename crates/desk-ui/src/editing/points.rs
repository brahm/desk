// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Editing the points of shapes, as Make Editable does in Pages (OBJ-10,
//! W114): the points show, and they and the handles of their curves move
//! by dragging. A drag of the small point in the middle of a line adds a
//! point, and one of the line beside a curve bends it. Shift selects
//! several points, a double click turns a corner into a curve and back,
//! and Delete removes them. A point is sharp, smooth or a Bézier point,
//! and a path can be split, joined and closed at its points.

use desk_layout::PlacedObject;
use desk_model::{NodeId, Object, ObjectKind, Shape};
use gtk::gdk;
use gtk::prelude::WidgetExt;

use super::TextEditor;
use super::objects::find;
use super::paths::{self, Kind, Part, Place, Point};
use crate::view::{PathMark, PointMark};

/// How near a point a click takes it, in pixels.
const REACH: f64 = 5.0;

/// A point of the shapes being edited: its shape, and its place there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Spot {
    shape: NodeId,
    at: Place,
}

/// What a drag moves.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hold {
    /// The selected points, with their handles.
    Points,
    /// The handle into a point.
    Before(Spot),
    /// The handle out of a point.
    After(Spot),
    /// A new point of a kind, in the middle of the line after a point.
    New(Spot, Kind),
    /// The line after a point, taken at a part of its length.
    Line(Spot, f64),
}

/// A shape whose points show.
#[derive(Clone, Debug)]
pub(super) struct Edited {
    pub(super) page: usize,
    /// The shape as it is placed, whose frame its points are measured in.
    placed: PlacedObject,
    pub(super) parts: Vec<Part>,
}

/// A drag of points.
#[derive(Clone, Debug)]
struct PointDrag {
    hold: Hold,
    /// The page it started on, and where.
    page: usize,
    from: (f64, f64),
    /// The shapes as they were, placed and in the document.
    shapes: Vec<(Edited, Object)>,
    /// Whether only one handle of a curve moves (Ctrl), not both.
    one_handle: bool,
    /// Whether it has changed a shape yet, as one step of the history.
    moved: bool,
}

/// The shapes whose points are being edited.
#[derive(Clone, Debug)]
pub(super) struct PointsEdit {
    ids: Vec<NodeId>,
    selected: Vec<Spot>,
    /// How many points each part has, to tell when others are in the
    /// places of the selected ones, as after Undo.
    counts: Vec<usize>,
    drag: Option<PointDrag>,
}

impl PointsEdit {
    pub(super) fn shapes(&self) -> &[NodeId] {
        &self.ids
    }
}

/// What a command of the points does to the selected ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointChange {
    Sharp,
    Smooth,
    Bezier,
    Delete,
    Join,
    Split,
    Close,
}

impl PointChange {
    /// The name of the step of the history.
    fn name(self) -> &'static str {
        match self {
            Self::Sharp => "Make Sharp Point",
            Self::Smooth => "Make Smooth Point",
            Self::Bezier => "Make Bézier Point",
            Self::Delete => "Delete",
            Self::Join => "Join",
            Self::Split => "Split Path",
            Self::Close => "Close Path",
        }
    }

    /// Makes the change at some points of a shape, and returns the points
    /// to select after it; none when it does not apply to them.
    fn make(self, parts: &mut Vec<Part>, at: &[Place]) -> Option<Vec<Place>> {
        if at.is_empty() {
            return None;
        }
        let kind = |parts: &mut Vec<Part>, kind| {
            for &(part, point) in at {
                paths::set_kind(parts, (part, point), kind);
            }
            Some(at.to_vec())
        };
        match self {
            Self::Sharp => kind(parts, Kind::Sharp),
            Self::Smooth => kind(parts, Kind::Smooth),
            Self::Bezier => kind(parts, Kind::Bezier),
            Self::Delete => paths::delete(parts, at).then(Vec::new),
            Self::Join => paths::join(parts, at),
            Self::Split => paths::split(parts, at),
            Self::Close => paths::close(parts, at).then(|| at.to_vec()),
        }
    }
}

/// A point of the frame on the page of a placed object.
pub(super) fn to_page(placed: &PlacedObject, (lx, ly): (f64, f64)) -> (f64, f64) {
    let object = &placed.object;
    let (w, h) = (f64::from(placed.width), f64::from(placed.height));
    let (mut dx, mut dy) = (lx - w / 2.0, ly - h / 2.0);
    if object.flip_horizontal {
        dx = -dx;
    }
    if object.flip_vertical {
        dy = -dy;
    }
    let a = (f64::from(object.rotation) / 100.0).to_radians();
    let (dx, dy) = (dx * a.cos() + dy * a.sin(), -dx * a.sin() + dy * a.cos());
    (
        f64::from(placed.x) + w / 2.0 + dx,
        f64::from(placed.y) + h / 2.0 + dy,
    )
}

/// A point of a page in the frame of a placed object.
pub(super) fn to_frame(placed: &PlacedObject, (px, py): (f64, f64)) -> (f64, f64) {
    let object = &placed.object;
    let (w, h) = (f64::from(placed.width), f64::from(placed.height));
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
    (lx + w / 2.0, ly + h / 2.0)
}

/// A shape that is rotated or flipped, with its outline turned and
/// flipped as it shows and no rotation or flip; none for any other object
/// and for a line, whose ends turn with it (VMI-04).
pub(super) fn unturned(object: &Object) -> Option<Object> {
    let ObjectKind::Shape(shape) = &object.kind else {
        return None;
    };
    if object.locked
        || shape.is_line()
        || matches!(shape, Shape::Connection(_))
        || (object.rotation == 0 && !object.flip_horizontal && !object.flip_vertical)
    {
        return None;
    }
    let (w, h) = (object.frame.width.to_pt(), object.frame.height.to_pt());
    let a = (f64::from(object.rotation) / 100.0).to_radians();
    let turn = |(x, y): (f64, f64)| {
        let (mut dx, mut dy) = (x - w / 2.0, y - h / 2.0);
        if object.flip_horizontal {
            dx = -dx;
        }
        if object.flip_vertical {
            dy = -dy;
        }
        (
            w / 2.0 + dx * a.cos() + dy * a.sin(),
            h / 2.0 - dx * a.sin() + dy * a.cos(),
        )
    };
    let mut parts = paths::parts_of_outline(&shape.outline(w, h));
    for p in parts.iter_mut().flat_map(|part| &mut part.points) {
        *p = p.moved(turn);
    }
    let mut square = object.clone();
    square.rotation = 0;
    square.flip_horizontal = false;
    square.flip_vertical = false;
    let mut changed = paths::with_parts(&square, &parts);
    super::objects::refresh_contour(&mut changed, object);
    Some(changed)
}

/// The parts of a shape, in its frame of `w` by `h` points: those that a
/// shape drawn through points has, or those of its outline.
fn parts_of(shape: &Shape, w: f64, h: f64) -> Vec<Part> {
    paths::parts_of(shape, w, h).unwrap_or_else(|| paths::parts_of_outline(&shape.outline(w, h)))
}

/// A shape that points draw: not a line or a connection line, and not
/// locked.
pub(super) fn editable(object: &Object) -> Option<&Shape> {
    match &object.kind {
        ObjectKind::Shape(shape)
            if !object.locked && !shape.is_line() && !matches!(shape, Shape::Connection(_)) =>
        {
            Some(shape)
        }
        _ => None,
    }
}

impl Edited {
    /// How far a point of a page is from one of the frame, on the page.
    fn distance(&self, local: (f64, f64), (px, py): (f64, f64)) -> f64 {
        let (x, y) = to_page(&self.placed, local);
        (x - px).hypot(y - py)
    }

    fn point(&self, (part, point): Place) -> Option<&Point> {
        self.parts.get(part)?.points.get(point)
    }

    /// Each line between two points, by the first of them.
    fn lines(&self) -> impl Iterator<Item = (Place, paths::Line)> {
        self.parts
            .iter()
            .enumerate()
            .flat_map(|(part, p)| (0..p.lines()).filter_map(move |i| Some(((part, i), p.line(i)?))))
    }

    /// What shows over the page while its points are edited.
    fn mark(&self, selected: &[Spot]) -> PathMark {
        let on_page = |p| to_page(&self.placed, p);
        let is_selected = |at| {
            let shape = self.placed.object.id;
            selected.contains(&Spot { shape, at })
        };
        let outline = self.parts.iter().flat_map(Part::outline);
        let outline = outline.map(|s| s.moved(|x, y| on_page((x, y))));
        let places = self.parts.iter().enumerate().flat_map(|(part, p)| {
            p.points
                .iter()
                .enumerate()
                .map(move |(i, p)| ((part, i), p))
        });
        PathMark {
            page: self.page,
            outline: outline.collect(),
            points: places
                .clone()
                .map(|(at, p)| PointMark {
                    at: on_page(p.at),
                    selected: is_selected(at),
                    curve: p.kind() != Kind::Sharp,
                })
                .collect(),
            // The handles of the selected points, as in Pages. A smooth
            // point sets its own.
            handles: places
                .filter(|(at, p)| is_selected(*at) && p.kind() == Kind::Bezier)
                .flat_map(|(_, p)| {
                    [p.before, p.after].map(|h| h.map(|h| (on_page(p.at), on_page(h))))
                })
                .flatten()
                .collect(),
            middles: self
                .lines()
                .map(|(_, line)| on_page(line.point(0.5)))
                .collect(),
            ink: None,
        }
    }
}

impl TextEditor {
    /// The shapes whose points are edited, with their points.
    fn edited_shapes(&self) -> Vec<Edited> {
        let ids = {
            let state = self.state.borrow();
            let edit = state.points_edit.as_ref();
            edit.map(|e| e.ids.clone()).unwrap_or_default()
        };
        self.drawn_shapes(&ids)
    }

    /// Those of some objects that are drawn through points, as they are
    /// placed, with their points.
    pub(super) fn drawn_shapes(&self, ids: &[NodeId]) -> Vec<Edited> {
        let state = self.state.borrow();
        ids.iter()
            .filter_map(|&id| {
                let (page, placed) = find(&state.layout, id)?;
                let ObjectKind::Shape(shape) = &placed.object.kind else {
                    return None;
                };
                let (w, h) = (f64::from(placed.width), f64::from(placed.height));
                let parts = paths::parts_of(shape, w, h)?;
                Some(Edited {
                    page,
                    placed: placed.into_owned(),
                    parts,
                })
            })
            .collect()
    }

    fn selected_points(&self) -> Vec<Spot> {
        let state = self.state.borrow();
        let edit = state.points_edit.as_ref();
        edit.map(|e| e.selected.clone()).unwrap_or_default()
    }

    fn select_points(&self, selected: Vec<Spot>) {
        if let Some(edit) = self.state.borrow_mut().points_edit.as_mut() {
            edit.selected = selected;
        }
        self.changed();
    }

    /// Edits the points of a shape on a double click on its border, as
    /// Pages does. Returns whether the click is there.
    pub(super) fn press_border(&self, id: NodeId, at: (f64, f64)) -> bool {
        let reach = REACH / self.view.scale();
        let on_border = {
            let state = self.state.borrow();
            find(&state.layout, id).is_some_and(|(_, placed)| {
                let (w, h) = (f64::from(placed.width), f64::from(placed.height));
                let local = to_frame(&placed, at);
                let near = |part: &Part| {
                    let mut lines = (0..part.lines()).filter_map(|i| part.line(i));
                    lines.any(|line| line.nearest(local).1 <= reach)
                };
                editable(&placed.object).is_some_and(|s| parts_of(s, w, h).iter().any(near))
            })
        };
        if !on_border {
            return false;
        }
        if self.selected_objects() != [id] {
            self.select_objects(vec![id]);
        }
        self.make_editable()
    }

    /// Shows the points of the shapes being edited.
    fn show_points(&self) {
        let selected = self.selected_points();
        let shapes = self.edited_shapes();
        self.view
            .set_path_marks(shapes.iter().map(|s| s.mark(&selected)).collect());
    }

    /// Keeps the points of the shapes that are still selected and drawn
    /// through points, as after Undo, and hides the others.
    pub(super) fn follow_points(&self) {
        if !self.editing_points() {
            return;
        }
        let selected = self.selected_objects();
        let shapes = self.edited_shapes();
        let parts = shapes.iter().flat_map(|s| &s.parts);
        let counts: Vec<usize> = parts.map(|part| part.points.len()).collect();
        {
            let mut state = self.state.borrow_mut();
            let Some(edit) = state.points_edit.as_mut() else {
                return;
            };
            edit.ids
                .retain(|id| selected.contains(id) && shapes.iter().any(|s| s.id() == *id));
            if edit.counts != counts {
                edit.counts = counts;
                edit.selected.clear();
            }
        }
        let none = |e: &PointsEdit| e.ids.is_empty();
        if self.state.borrow().points_edit.as_ref().is_some_and(none) {
            self.state.borrow_mut().points_edit = None;
            self.view.set_path_marks(Vec::new());
            self.show_objects();
        } else {
            self.show_points();
        }
    }

    /// Shows the points of the selected shapes to edit them, turning a
    /// shape of another kind into one drawn through points (OBJ-10).
    /// Returns whether they show.
    pub fn make_editable(&self) -> bool {
        let shapes: Vec<Object> = {
            let state = self.state.borrow();
            let objects = state.editor.document().objects();
            let selected = state.objects.iter().filter_map(|&id| objects.get(id));
            selected
                .filter(|o| editable(o).is_some())
                .cloned()
                .collect()
        };
        if shapes.is_empty() {
            return false;
        }
        let changed: Vec<Object> = shapes
            .iter()
            .filter(|o| {
                !matches!(
                    o.kind,
                    ObjectKind::Shape(Shape::Path { .. } | Shape::Compound(_))
                )
            })
            .filter_map(|object| {
                let shape = editable(object)?;
                let (w, h) = (object.frame.width.to_pt(), object.frame.height.to_pt());
                let mut changed = object.clone();
                changed.kind = ObjectKind::Shape(paths::framed(&parts_of(shape, w, h)).1);
                Some(changed)
            })
            .collect();
        if !changed.is_empty() {
            self.replace_shapes("Make Editable", changed, false);
        }
        self.stop_instant_alpha();
        self.state.borrow_mut().points_edit = Some(PointsEdit {
            ids: shapes.iter().map(|o| o.id).collect(),
            selected: Vec::new(),
            counts: Vec::new(),
            drag: None,
        });
        self.show_objects();
        self.changed();
        true
    }

    /// Turns the outline of each selected shape that is rotated or flipped
    /// so that the shape looks the same with no rotation: its text goes
    /// back to horizontal and its handles to a box square with the page,
    /// as Reset Text and Object Handles of Keynote does (VMI-04).
    pub fn reset_text_and_handles(&self) {
        self.stop_editing_points();
        let changed: Vec<Object> = {
            let state = self.state.borrow();
            let document = state.editor.document();
            self.selected_objects()
                .into_iter()
                .filter_map(|id| document.objects().get(id))
                .filter_map(unturned)
                .collect()
        };
        if changed.is_empty() {
            return;
        }
        self.arrange_objects("Reset Text and Object Handles", |edit, _| {
            for object in changed {
                edit.replace_object(object)?;
            }
            Ok(None)
        });
    }

    /// Whether the points of a shape show.
    pub fn editing_points(&self) -> bool {
        self.state.borrow().points_edit.is_some()
    }

    /// Done of the bar under an object: ends the points, the mask,
    /// the place of an image in a gallery or Instant Alpha, and the keyboard goes back to the document.
    pub fn finish_mode(&self) {
        self.stop_editing_points();
        self.stop_editing_mask();
        self.stop_placing_image();
        self.stop_instant_alpha();
        self.view.area().grab_focus();
    }

    /// Hides the points.
    pub fn stop_editing_points(&self) {
        if self.state.borrow_mut().points_edit.take().is_some() {
            self.view.set_path_marks(Vec::new());
            self.show_objects();
            self.changed();
        }
    }

    /// Puts shapes in the place of what they were: see `put_objects`.
    pub(super) fn replace_shapes(&self, name: &str, shapes: Vec<Object>, continuing: bool) {
        self.put_objects(name, shapes, continuing, |edit, o| edit.replace_object(o));
    }

    /// Puts objects, as they show on their page, in the place of what they
    /// were: see `put_objects`.
    pub(super) fn edit_objects(&self, name: &str, objects: Vec<Object>, continuing: bool) {
        self.put_objects(name, objects, continuing, |edit, o| edit.replace_shown(o));
    }

    /// Puts each object in the place of what it was, as a step of the
    /// history, or as part of the last when `continuing`.
    fn put_objects(
        &self,
        name: &str,
        objects: Vec<Object>,
        continuing: bool,
        put: impl Fn(&mut desk_model::Edit, Object) -> Result<(), desk_model::ModelError>,
    ) {
        let selection = self.selection();
        let depth = self.state.borrow().editor.recorded();
        let edits =
            |edit: &mut desk_model::Edit| objects.into_iter().try_for_each(|o| put(edit, o));
        let result = {
            let mut state = self.state.borrow_mut();
            if continuing {
                state.editor.edit_continuing(name, edits).map(|_| ())
            } else {
                state.editor.edit(name, edits)
            }
        };
        if let Err(error) = result {
            gtk::glib::g_warning!("desk", "cannot change the objects: {error}");
            return;
        }
        if self.state.borrow().editor.recorded() > depth {
            self.state.borrow_mut().record(selection, selection);
        }
        self.after_change(selection);
    }

    /// Changes the selected points by a command.
    pub fn change_points(&self, change: PointChange) {
        let selected = self.selected_points();
        let (mut changed, mut after) = (Vec::new(), Vec::new());
        for (mut shape, object) in self.shapes_to_drag() {
            let at = places_of(&selected, shape.id());
            match change.make(&mut shape.parts, &at) {
                Some(places) => {
                    after.extend(places.into_iter().map(|at| Spot {
                        shape: shape.id(),
                        at,
                    }));
                    changed.push(shape.object(&object));
                }
                None => after.extend(at.into_iter().map(|at| Spot {
                    shape: shape.id(),
                    at,
                })),
            }
        }
        if !changed.is_empty() {
            self.replace_shapes(change.name(), changed, false);
            self.select_points(after);
        }
    }

    /// What the commands of the points can do now.
    pub fn points_state(&self, into: &mut crate::commands::State) {
        let selected = self.selected_points();
        into.points = selected.len();
        if selected.is_empty() {
            return;
        }
        for shape in self.edited_shapes() {
            let at = places_of(&selected, shape.id());
            let can = |change: PointChange| change.make(&mut shape.parts.clone(), &at).is_some();
            into.joins |= selected.len() == at.len() && can(PointChange::Join);
            into.splits |= can(PointChange::Split);
            into.closes |= can(PointChange::Close);
        }
    }

    /// The shapes being edited, as they are placed and in the document.
    fn shapes_to_drag(&self) -> Vec<(Edited, Object)> {
        let shapes = self.edited_shapes();
        let state = self.state.borrow();
        let objects = state.editor.document().objects();
        let object = |s: &Edited| objects.get(s.id()).cloned();
        shapes
            .into_iter()
            .filter_map(|s| object(&s).map(|o| (s, o)))
            .collect()
    }

    /// The point, the handle or the line at a point of a page.
    fn hold_at(&self, page: usize, at: (f64, f64), modifiers: gdk::ModifierType) -> Option<Held> {
        let reach = REACH / self.view.scale();
        let selected = self.selected_points();
        let shapes = self.edited_shapes();
        let shapes = || shapes.iter().filter(|s| s.page == page);
        for spot in &selected {
            for shape in shapes().filter(|s| s.id() == spot.shape) {
                let Some(p) = shape.point(spot.at).filter(|p| p.kind() == Kind::Bezier) else {
                    continue;
                };
                let near = |h: Option<_>| h.is_some_and(|h| shape.distance(h, at) <= reach);
                if near(p.before) {
                    return Some(Held::Hold(Hold::Before(*spot)));
                }
                if near(p.after) {
                    return Some(Held::Hold(Hold::After(*spot)));
                }
            }
        }
        for shape in shapes() {
            for (part, p) in shape.parts.iter().enumerate() {
                let near = |p: &Point| shape.distance(p.at, at) <= reach;
                if let Some(point) = p.points.iter().position(near) {
                    return Some(Held::Point(Spot {
                        shape: shape.id(),
                        at: (part, point),
                    }));
                }
            }
        }
        let spot = |shape: &Edited, at| Spot {
            shape: shape.id(),
            at,
        };
        for shape in shapes() {
            for (place, line) in shape.lines() {
                if shape.distance(line.point(0.5), at) <= reach {
                    // The points of Command and Option in Pages.
                    let kind = if modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
                        Kind::Sharp
                    } else if modifiers.contains(gdk::ModifierType::ALT_MASK) {
                        Kind::Bezier
                    } else {
                        Kind::curve()
                    };
                    return Some(Held::Hold(Hold::New(spot(shape, place), kind)));
                }
            }
        }
        for shape in shapes() {
            let local = to_frame(&shape.placed, at);
            for (place, line) in shape.lines() {
                let (t, distance) = line.nearest(local);
                if distance <= reach {
                    return Some(Held::Hold(Hold::Line(spot(shape, place), t)));
                }
            }
        }
        None
    }

    /// The pointer over the points, or none when they do not show.
    pub(super) fn points_pointer(&self, x: f64, y: f64) -> Option<&'static str> {
        if !self.editing_points() {
            return None;
        }
        let (page, px, py) = self.view.page_at(x, y)?;
        let held = self.hold_at(page, (px, py), gdk::ModifierType::empty());
        let moves = match held {
            // A line between two corners does not bend.
            Some(Held::Hold(Hold::Line(spot, t))) => self
                .edited_shapes()
                .iter_mut()
                .any(|s| s.id() == spot.shape && paths::bend(&mut s.parts, spot.at, t, (0.0, 0.0))),
            held => held.is_some(),
        };
        Some(if moves { "move" } else { "default" })
    }

    /// A press while points show: on a point, a handle or a line, it takes
    /// it to drag; a double click on a point turns it into a curve or a
    /// corner. A press anywhere else hides the points. Returns whether the
    /// press is used.
    pub(super) fn press_points(
        &self,
        presses: i32,
        x: f64,
        y: f64,
        modifiers: gdk::ModifierType,
    ) -> bool {
        let Some((page, px, py)) = self.view.page_at(x, y) else {
            return false;
        };
        let Some(held) = self.hold_at(page, (px, py), modifiers) else {
            self.stop_editing_points();
            return false;
        };
        let hold = match held {
            Held::Hold(hold) => hold,
            Held::Point(spot) => {
                let mut selected = self.selected_points();
                if presses > 1 {
                    let point =
                        |s: &Edited| (s.id() == spot.shape).then(|| s.point(spot.at).copied());
                    let point = self.edited_shapes().iter().find_map(point).flatten();
                    let sharp = point.is_some_and(|p| p.kind() == Kind::Sharp);
                    self.select_points(vec![spot]);
                    self.change_points(match (sharp, Kind::curve()) {
                        (false, _) => PointChange::Sharp,
                        (true, Kind::Bezier) => PointChange::Bezier,
                        (true, _) => PointChange::Smooth,
                    });
                    return true;
                }
                if modifiers.contains(gdk::ModifierType::SHIFT_MASK) {
                    match selected.iter().position(|s| *s == spot) {
                        Some(at) => {
                            selected.remove(at);
                        }
                        None => selected.push(spot),
                    }
                    self.select_points(selected);
                } else if !selected.contains(&spot) {
                    self.select_points(vec![spot]);
                }
                Hold::Points
            }
        };
        let drag = PointDrag {
            hold,
            page,
            from: (px, py),
            shapes: self.shapes_to_drag(),
            one_handle: modifiers.contains(gdk::ModifierType::CONTROL_MASK),
            moved: false,
        };
        if let Some(edit) = self.state.borrow_mut().points_edit.as_mut() {
            edit.drag = Some(drag);
        }
        true
    }

    /// Selects the point under a secondary click, for the menu of the
    /// points. Returns whether there is one.
    pub fn select_point_at(&self, x: f64, y: f64) -> bool {
        if !self.editing_points() {
            return false;
        }
        let held = self
            .view
            .page_at(x, y)
            .and_then(|(page, px, py)| self.hold_at(page, (px, py), gdk::ModifierType::empty()));
        let selected = self.selected_points();
        let Some(Held::Point(spot)) = held else {
            // The menu is then that of the shape.
            if !selected.is_empty() {
                self.select_points(Vec::new());
            }
            return false;
        };
        if !selected.contains(&spot) {
            self.select_points(vec![spot]);
        }
        true
    }

    /// A drag of points, of a handle or of a line. Returns whether the
    /// drag is used.
    pub(super) fn drag_points(&self, x: f64, y: f64) -> bool {
        let Some((drag, selected)) = self.state.borrow().points_edit.as_ref().and_then(|e| {
            let drag = e.drag.clone()?;
            Some((drag, e.selected.clone()))
        }) else {
            return false;
        };
        // Another page measures from a corner of its own.
        let at = self.view.page_at(x, y);
        let Some((_, px, py)) = at.filter(|(page, ..)| *page == drag.page) else {
            return true;
        };
        self.move_points(&drag, &selected, (px, py));
        true
    }

    /// Moves what a drag holds to a point of the page. It is measured in
    /// the frames as they were at the press, since a frame grows and moves
    /// with its points.
    fn move_points(&self, drag: &PointDrag, selected: &[Spot], to: (f64, f64)) {
        let mut added = None;
        let mut changed = Vec::new();
        for (shape, object) in &drag.shapes {
            let (from, to) = (
                to_frame(&shape.placed, drag.from),
                to_frame(&shape.placed, to),
            );
            let by = (to.0 - from.0, to.1 - from.1);
            let mut parts = shape.parts.clone();
            let id = shape.id();
            let moved = match drag.hold {
                Hold::Points => paths::shift(&mut parts, &places_of(selected, id), by),
                Hold::Before(spot) if spot.shape == id => {
                    paths::move_handle(&mut parts, spot.at, true, by, drag.one_handle)
                }
                Hold::After(spot) if spot.shape == id => {
                    paths::move_handle(&mut parts, spot.at, false, by, drag.one_handle)
                }
                Hold::New(spot, kind) if spot.shape == id => {
                    let at = paths::insert(&mut parts, spot.at, kind, by);
                    added = at.map(|at| Spot { shape: id, at });
                    at.is_some()
                }
                Hold::Line(spot, t) if spot.shape == id => paths::bend(&mut parts, spot.at, t, by),
                _ => false,
            };
            if moved {
                let mut shape = shape.clone();
                shape.parts = parts;
                changed.push(shape.object(object));
            }
        }
        if by_nothing(drag, to) || changed.is_empty() {
            return;
        }
        if let Some(edit) = self.state.borrow_mut().points_edit.as_mut()
            && let Some(drag) = edit.drag.as_mut()
        {
            drag.moved = true;
        }
        self.replace_shapes("Edit Points", changed, drag.moved);
        if let Some(spot) = added
            && self.selected_points() != [spot]
        {
            self.select_points(vec![spot]);
        }
    }

    /// The end of a drag of points.
    pub(super) fn end_points_drag(&self) {
        if let Some(edit) = self.state.borrow_mut().points_edit.as_mut() {
            edit.drag = None;
        }
    }

    /// The keys while points show: Tab goes from point to point, the arrow
    /// keys move the selected ones by a point, or by ten with Shift,
    /// Delete removes them, and Esc and Return hide them. Returns whether
    /// the key is used.
    pub(super) fn points_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        if !self.editing_points()
            || modifiers.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK)
        {
            return false;
        }
        let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
        let step = if shift { 10.0 } else { 1.0 };
        let (dx, dy) = match key {
            gdk::Key::BackSpace | gdk::Key::Delete | gdk::Key::KP_Delete => {
                self.change_points(PointChange::Delete);
                return true;
            }
            gdk::Key::Escape | gdk::Key::Return | gdk::Key::KP_Enter => {
                self.stop_editing_points();
                return true;
            }
            gdk::Key::Tab | gdk::Key::KP_Tab | gdk::Key::ISO_Left_Tab => {
                self.select_next_point(shift || key == gdk::Key::ISO_Left_Tab);
                return true;
            }
            gdk::Key::Left | gdk::Key::KP_Left => (-step, 0.0),
            gdk::Key::Right | gdk::Key::KP_Right => (step, 0.0),
            gdk::Key::Up | gdk::Key::KP_Up => (0.0, -step),
            gdk::Key::Down | gdk::Key::KP_Down => (0.0, step),
            _ => return false,
        };
        let selected = self.selected_points();
        if selected.is_empty() {
            return false;
        }
        let drag = PointDrag {
            hold: Hold::Points,
            page: 0,
            from: (0.0, 0.0),
            shapes: self.shapes_to_drag(),
            one_handle: false,
            moved: false,
        };
        self.move_points(&drag, &selected, (dx, dy));
        true
    }

    /// Selects the point after the selected one, or before it.
    fn select_next_point(&self, back: bool) {
        let shapes = self.edited_shapes();
        let spots: Vec<Spot> = shapes
            .iter()
            .flat_map(|shape| {
                let id = shape.id();
                shape.parts.iter().enumerate().flat_map(move |(part, p)| {
                    (0..p.points.len()).map(move |point| Spot {
                        shape: id,
                        at: (part, point),
                    })
                })
            })
            .collect();
        let last = self.selected_points().last().copied();
        let at = last.and_then(|last| spots.iter().position(|s| *s == last));
        let next = match (at, back) {
            (None, false) => 0,
            (None, true) => spots.len().saturating_sub(1),
            (Some(at), false) => (at + 1) % spots.len(),
            (Some(at), true) => (at + spots.len() - 1) % spots.len(),
        };
        if let Some(spot) = spots.get(next) {
            self.select_points(vec![*spot]);
        }
    }

    /// Turns every point of the selected shape into a curve, or with
    /// `sharp` into a corner, as Smooth Path and Sharpen Path of Pages '09
    /// do.
    pub fn reshape_path(&self, sharp: bool) {
        let Some(info) = self.object_info() else {
            return;
        };
        let object = &info.object;
        let Some(shape) = editable(object) else {
            return;
        };
        let (w, h) = (object.frame.width.to_pt(), object.frame.height.to_pt());
        let mut parts = parts_of(shape, w, h);
        let (name, kind) = if sharp {
            ("Sharpen Path", Kind::Sharp)
        } else {
            ("Smooth Path", Kind::Smooth)
        };
        for part in 0..parts.len() {
            for i in 0..parts[part].points.len() {
                paths::set_kind(&mut parts, (part, i), kind);
            }
        }
        let mut changed = paths::with_parts(object, &parts);
        super::objects::refresh_contour(&mut changed, object);
        self.replace_shapes(name, vec![changed], false);
    }
}

/// What is at a point of the page while points show.
enum Held {
    Point(Spot),
    Hold(Hold),
}

impl Edited {
    pub(super) fn id(&self) -> NodeId {
        self.placed.object.id
    }

    /// Whether it can change.
    pub(super) fn locked(&self) -> bool {
        self.placed.object.locked
    }

    /// The points of a part, on the page.
    pub(super) fn part_on_page(&self, part: usize) -> Option<Part> {
        let part = self.parts.get(part)?;
        let on_page = |p: &Point| p.moved(|at| to_page(&self.placed, at));
        Some(Part {
            points: part.points.iter().map(on_page).collect(),
            closed: part.closed,
        })
    }

    /// Puts a part measured on the page in the place of one of its own.
    pub(super) fn set_part_from_page(&mut self, part: usize, on_page: &Part) {
        let in_frame = |p: &Point| p.moved(|at| to_frame(&self.placed, at));
        let points = on_page.points.iter().map(in_frame).collect();
        self.parts[part] = Part {
            points,
            closed: on_page.closed,
        };
    }

    /// The object with the points as they are here.
    pub(super) fn object(&self, object: &Object) -> Object {
        let mut changed = paths::with_parts(object, &self.parts);
        super::objects::refresh_contour(&mut changed, object);
        changed
    }
}

/// The places of the spots that are of a shape.
fn places_of(spots: &[Spot], shape: NodeId) -> Vec<Place> {
    let of = spots.iter().filter(|s| s.shape == shape);
    of.map(|s| s.at).collect()
}

/// Whether a drag is still where it started.
fn by_nothing(drag: &PointDrag, to: (f64, f64)) -> bool {
    !drag.moved && drag.from == to
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{State, When};
    use crate::editing::NewShape;
    use desk_model::Frame;

    /// An editor with two rectangles, selected.
    fn two_shapes() -> (TextEditor, [NodeId; 2]) {
        let document = desk_model::Document::new_word_processing();
        let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
        let ids = [(); 2].map(|()| {
            editor.insert_shape(NewShape::Rectangle);
            editor.selected_objects()[0]
        });
        editor.select_objects(ids.to_vec());
        (editor, ids)
    }

    fn points_of(editor: &TextEditor, id: NodeId) -> Vec<(usize, bool)> {
        let document = editor.document();
        match &document.objects().get(id).unwrap().kind {
            ObjectKind::Shape(Shape::Path { points, closed }) => vec![(points.len(), *closed)],
            ObjectKind::Shape(Shape::Compound(parts)) => {
                parts.iter().map(|p| (p.points.len(), p.closed)).collect()
            }
            _ => Vec::new(),
        }
    }

    fn holds(editor: &TextEditor) -> [bool; 4] {
        let mut state = State::default();
        editor.points_state(&mut state);
        [When::Points, When::Join, When::Split, When::Close].map(|w| w.holds(&state))
    }

    #[test]
    fn w114_t161_s102_the_points_of_several_shapes_edit_together() {
        crate::with_gtk(|| {
            let (editor, ids) = two_shapes();
            assert!(editor.make_editable());
            for id in ids {
                assert_eq!(points_of(&editor, id), [(4, true)]);
            }
            // No point is selected yet, so the commands are off.
            assert_eq!(holds(&editor), [false; 4]);
            let none = gdk::ModifierType::empty();
            // Tab goes through the points of one shape and then of the
            // other.
            for _ in 0..5 {
                assert!(editor.points_key(gdk::Key::Tab, none));
            }
            let spot = |shape| Spot { shape, at: (0, 0) };
            assert_eq!(editor.selected_points(), [spot(ids[1])]);
            // The command acts on a point of each at once.
            editor.select_points(ids.map(spot).to_vec());
            let before = editor.document();
            editor.change_points(PointChange::Smooth);
            for id in ids {
                assert_eq!(points_of(&editor, id), [(4, true)]);
            }
            assert!(
                editor
                    .edited_shapes()
                    .iter()
                    .all(|s| { s.point((0, 0)).unwrap().kind() == Kind::Smooth })
            );
            editor.undo();
            assert_eq!(editor.document().objects(), before.objects());
            // Two ends of different shapes do not join.
            assert_eq!(holds(&editor), [true, false, true, false]);
            // A shape not selected any more is no longer edited.
            editor.select_objects(vec![ids[0]]);
            assert_eq!(editor.edited_shapes().len(), 1);
            editor.select_objects(Vec::new());
            assert!(!editor.editing_points());
        });
    }

    #[test]
    fn w114_t161_s102_the_mouse_adds_moves_and_bends() {
        crate::with_gtk(|| {
            let (editor, [_, id]) = two_shapes();
            editor.select_objects(vec![id]);
            let (page, placed) = {
                let state = editor.state.borrow();
                let (page, placed) = find(&state.layout, id).unwrap();
                (page, placed.into_owned())
            };
            let (w, h) = (f64::from(placed.width), f64::from(placed.height));
            let area = |x: f64, y: f64| {
                let (x, y) = to_page(&placed, (x * w, y * h));
                editor.view.to_area(page, x, y).unwrap()
            };
            let none = gdk::ModifierType::empty();
            // A double click on the border shows the points, and one inside
            // the shape edits its text.
            let (x, y) = area(0.3, 0.0);
            assert!(editor.press_object(2, x, y, none) && editor.editing_points());
            let drag = |from: (f64, f64), to: (f64, f64), modifiers| {
                let ((x, y), (tx, ty)) = (area(from.0, from.1), area(to.0, to.1));
                assert!(editor.press_points(1, x, y, modifiers));
                // It moves twice, as one step of the history.
                editor.drag_points(f64::midpoint(x, tx), f64::midpoint(y, ty));
                assert!(editor.drag_points(tx, ty));
                editor.end_points_drag();
            };
            let kinds = || {
                let parts = &editor.edited_shapes()[0].parts;
                parts[0].points.iter().map(Point::kind).collect::<Vec<_>>()
            };
            let was = editor.document();
            let (ctrl, alt) = (gdk::ModifierType::CONTROL_MASK, gdk::ModifierType::ALT_MASK);
            for (modifiers, kind) in [
                (none, Kind::Smooth),
                (ctrl, Kind::Sharp),
                (alt, Kind::Bezier),
            ] {
                drag((0.5, 0.0), (0.5, -0.4), modifiers);
                let mut want = vec![Kind::Sharp; 5];
                want[1] = kind;
                assert_eq!(kinds(), want);
                assert_eq!(editor.selected_points().len(), 1);
                editor.undo();
                assert_eq!(editor.document().objects(), was.objects());
            }
            // The preferences can make its curves Bézier points (B-238).
            let bezier = |p: &mut crate::preferences::Preferences| {
                p.curves_default_to_bezier = true;
            };
            crate::preferences::with_changed(bezier, || {
                drag((0.5, 0.0), (0.5, -0.4), none);
                assert_eq!(kinds()[1], Kind::Bezier);
                editor.undo();
                let (x, y) = area(0.0, 0.0);
                assert!(editor.press_points(2, x, y, none));
                assert_eq!(kinds()[0], Kind::Bezier);
                editor.undo();
            });
            // A double click turns a corner into a curve, and back.
            let (x, y) = area(0.0, 0.0);
            assert_eq!(editor.points_pointer(x, y), Some("move"));
            assert!(editor.press_points(2, x, y, none));
            assert_eq!(kinds()[0], Kind::Smooth);
            // A secondary click on it takes it, for its menu, and one
            // elsewhere on the shape leaves the menu to the shape.
            assert!(editor.select_point_at(x, y));
            let (x, y) = area(0.5, 0.5);
            assert!(!editor.select_point_at(x, y));
            assert!(editor.editing_points() && editor.selected_points().is_empty());
            // Its line bends now, and a line between corners does not.
            let (x, y) = area(1.0, 0.3);
            assert_eq!(editor.points_pointer(x, y), Some("default"));
            let bent = editor.edited_shapes()[0].parts[0].line(0).unwrap();
            let on = editor.edited_shapes()[0].placed.clone();
            let (x, y) = to_page(&on, bent.point(0.3));
            let (x, y) = editor.view.to_area(page, x, y).unwrap();
            assert_eq!(editor.points_pointer(x, y), Some("move"));
            assert!(editor.press_points(1, x, y, none));
            assert!(editor.drag_points(x, y - 20.0));
            editor.end_points_drag();
            assert_eq!(kinds()[0], Kind::Bezier);
            // The points show in place of the frame until a press away.
            let (x, y) = area(0.5, 0.5);
            assert!(!editor.press_points(1, x, y, none));
            assert!(!editor.editing_points());
        });
    }

    #[test]
    fn w114_t161_s102_the_menu_of_a_point_splits_and_closes_its_path() {
        crate::with_gtk(|| {
            let (editor, [id, _]) = two_shapes();
            editor.select_objects(vec![id]);
            assert!(editor.make_editable());
            let at = |point| {
                vec![Spot {
                    shape: id,
                    at: (0, point),
                }]
            };
            editor.select_points(at(1));
            editor.change_points(PointChange::Split);
            assert_eq!(points_of(&editor, id), [(5, false)]);
            assert_eq!(editor.selected_points(), at(4));
            assert_eq!(holds(&editor), [true, false, false, true]);
            // The arrow keys move the end, which Close Path joins with a
            // line.
            editor.points_key(gdk::Key::Down, gdk::ModifierType::SHIFT_MASK);
            editor.change_points(PointChange::Close);
            assert_eq!(points_of(&editor, id), [(5, true)]);
            // Undo gives other points, so none of them is selected.
            for _ in 0..3 {
                editor.undo();
            }
            assert_eq!(points_of(&editor, id), [(4, true)]);
            assert!(editor.editing_points() && editor.selected_points().is_empty());
            editor.select_points(at(1));
            editor.points_key(gdk::Key::Delete, gdk::ModifierType::empty());
            assert_eq!(points_of(&editor, id), [(3, true)]);
            // Esc ends it and keeps the shape selected.
            editor.points_key(gdk::Key::Escape, gdk::ModifierType::empty());
            assert!(!editor.editing_points());
            assert_eq!(editor.selected_objects(), [id]);
        });
    }

    #[test]
    fn vmi_04_reset_turns_the_outline_and_squares_the_frame() {
        let mut object = Object::new(
            NodeId::new(1).unwrap(),
            Shape::Rectangle.into(),
            Frame::from_pt(100.0, 200.0, 100.0, 50.0),
        );
        // Not turned: nothing to reset.
        assert!(unturned(&object).is_none());
        object.rotation = 9000;
        let square = unturned(&object).expect("a turned shape is reset");
        assert_eq!(square.rotation, 0);
        assert!(!square.flip_horizontal && !square.flip_vertical);
        // A quarter turn stands the frame up, around the same middle.
        let f = square.frame;
        assert!((f.width.to_pt() - 50.0).abs() < 0.01, "{f:?}");
        assert!((f.height.to_pt() - 100.0).abs() < 0.01, "{f:?}");
        assert!((f.x.to_pt() + f.width.to_pt() / 2.0 - 150.0).abs() < 0.01);
        assert!((f.y.to_pt() + f.height.to_pt() / 2.0 - 225.0).abs() < 0.01);
        assert!(matches!(square.kind, ObjectKind::Shape(Shape::Path { .. })));
        // A line keeps its rotation, and so does a locked shape.
        let mut line = object.clone();
        line.kind = Shape::Line { rising: false }.into();
        assert!(unturned(&line).is_none());
        object.locked = true;
        assert!(unturned(&object).is_none());
    }
}
