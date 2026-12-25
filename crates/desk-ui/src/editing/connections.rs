// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Connection lines (OBJ-31): a new one joins the two selected objects
//! and follows them; with no two that can be joined, it goes in the middle
//! of the page, to be joined by hand. Dragging an end of a selected line
//! onto another object joins it there, and anywhere else lets go; dragging
//! its middle bends it, or moves the piece between its corners.

use desk_layout::PlacedObject;
use desk_model::{
    Anchor, Connection, ConnectionEnd, ConnectionKind, Length, NodeId, Object, ObjectKind,
    PathSegment, Shape,
};

use super::TextEditor;
use super::handles::Handle;
use super::object_inserts::default_style;
use super::objects::{find, pressed};
use crate::view::{PathMark, PointMark};

/// A drag of an end or of the middle of a connection line.
#[derive(Clone, Debug)]
pub(super) struct ConnectionDrag {
    handle: Handle,
    page: usize,
    /// The line as it was placed when the drag started.
    placed: PlacedObject,
    /// The objects at its start and at its end, as they are placed.
    joined: Joined,
    /// Where the pointer is, in points on the page.
    at: Option<(f64, f64)>,
}

/// The line of a placed object, if it is a connection line.
fn connection(placed: &PlacedObject) -> Option<&Connection> {
    match &placed.object.kind {
        ObjectKind::Shape(Shape::Connection(line)) => Some(line),
        _ => None,
    }
}

/// The objects at the two ends of a connection line, as they show on the
/// page.
type Joined = [Option<Object>; 2];

/// An object with its frame where the layout puts it on the page.
fn on_page(placed: &PlacedObject) -> Object {
    let mut object = placed.object.clone();
    let [x, y, w, h] = [placed.x, placed.y, placed.width, placed.height].map(f64::from);
    object.frame = desk_model::Frame::from_pt(x, y, w, h);
    object
}

/// The outline of a placed object on its page: of a shape, its own, and of
/// anything else its frame.
fn outline(placed: &PlacedObject) -> Vec<PathSegment> {
    let (w, h) = (f64::from(placed.width), f64::from(placed.height));
    let object = &placed.object;
    let path = match &object.kind {
        ObjectKind::Shape(shape) => shape.outline(w, h),
        _ => Shape::Rectangle.outline(w, h),
    };
    let at = |x: f64, y: f64| {
        let x = if object.flip_horizontal { w - x } else { x };
        let y = if object.flip_vertical { h - y } else { y };
        let (x, y) = placed.to_page(x as f32, y as f32);
        (f64::from(x), f64::from(y))
    };
    path.into_iter()
        .map(|segment| match segment {
            PathSegment::Move(x, y) => {
                let (x, y) = at(x, y);
                PathSegment::Move(x, y)
            }
            PathSegment::Line(x, y) => {
                let (x, y) = at(x, y);
                PathSegment::Line(x, y)
            }
            PathSegment::Curve(ax, ay, bx, by, x, y) => {
                let ((ax, ay), (bx, by), (x, y)) = (at(ax, ay), at(bx, by), at(x, y));
                PathSegment::Curve(ax, ay, bx, by, x, y)
            }
            PathSegment::Close => PathSegment::Close,
        })
        .collect()
}

/// How far the layout puts an object from where its frame says, as the
/// paragraph it moves with.
fn shift(placed: &PlacedObject) -> (f64, f64) {
    let frame = &placed.object.frame;
    (
        f64::from(placed.x) - frame.x.to_pt(),
        f64::from(placed.y) - frame.y.to_pt(),
    )
}

/// The ends of a placed connection line, on the page.
fn ends(placed: &PlacedObject, line: &Connection) -> ((f64, f64), (f64, f64)) {
    let (a, b) = line.ends_in(f64::from(placed.width), f64::from(placed.height));
    let (x, y) = (f64::from(placed.x), f64::from(placed.y));
    ((x + a.0, y + a.1), (x + b.0, y + b.1))
}

/// The ends that a drag gives a connection line, on the page, and the line
/// between them, with the objects it then joins.
type Dragged = ((f64, f64), (f64, f64), Connection);

/// What a drag makes of a connection line, with an end over `target`: that
/// end goes to the outline of the object.
fn dragged(drag: &ConnectionDrag, target: Option<&Object>) -> Option<Dragged> {
    let line = connection(&drag.placed)?;
    let at = drag.at?;
    let (a, b) = ends(&drag.placed, line);
    let [start, end] = drag.joined.each_ref().map(Option::as_ref);
    Some(match drag.handle {
        Handle::Start => line.reaching((target, at), (end, b)),
        Handle::End => line.reaching((start, a), (target, at)),
        _ => line.pulled_to((start, a), (end, b), at),
    })
}

/// Puts a line between two points of the page, in an object that is not
/// turned: the line says which way it goes.
fn put(object: &mut Object, line: Connection, from: (f64, f64), to: (f64, f64)) {
    let (frame, line) = line.between(from, to);
    object.frame = frame;
    object.rotation = 0;
    object.flip_horizontal = false;
    object.flip_vertical = false;
    object.kind = ObjectKind::Shape(Shape::Connection(line));
}

impl TextEditor {
    /// Joins the two selected objects with a connection line, or puts one
    /// that joins nothing in the middle of the page (OBJ-31).
    pub fn insert_connection(&self, kind: ConnectionKind) {
        let ids = self.selected_objects();
        // Measured on the page, where they can move with two paragraphs.
        let moving = self.moving(&ids);
        let joined = {
            let state = self.state.borrow();
            let objects = state.editor.document().objects();
            let on_page = |id: NodeId| {
                let object = objects.get(id)?;
                let moves = moving.iter().find(|m| m.id == id);
                Some(moves.map_or_else(|| object.clone(), |m| m.on_page(object)))
            };
            match ids[..] {
                [from, to] => {
                    let holder = |id| objects.holder_of(id).map(|group| group.id);
                    (holder(from) == holder(to))
                        .then(|| on_page(from).zip(on_page(to)))
                        .flatten()
                }
                _ => None,
            }
            .and_then(|(from, to)| {
                let (frame, line) = desk_model::connect(&from, &to, kind)?;
                Some((frame, line, from.anchor))
            })
        };
        let Some((frame, line, anchor)) = joined else {
            self.insert_shape(super::object_inserts::NewShape::Connection(kind));
            return;
        };
        let selection = self.selection();
        let result = self
            .state
            .borrow_mut()
            .editor
            .edit("Insert Connection Line", |edit| {
                let id = edit.new_id();
                let mut object = Object::new(id, Shape::Connection(line).into(), frame);
                object.anchor = anchor;
                if !edit.document().give_default_style(&mut object) {
                    object.style = default_style(&object.kind);
                }
                super::placement::fix_on_pages(edit, &moving)?;
                edit.add_object_beside(object, ids[0])?;
                if !moving.is_empty() {
                    super::placement::let_move(edit, &[id])?;
                }
                Ok(id)
            });
        match result {
            Ok(id) => self.select_new_object(selection, id),
            Err(error) => gtk::glib::g_warning!("desk", "cannot connect: {error}"),
        }
    }

    /// The objects that a connection line joins, as they show.
    fn joined(&self, line: &Connection) -> Joined {
        let state = self.state.borrow();
        let placed = |id: Option<NodeId>| find(&state.layout, id?).map(|(_, p)| on_page(&p));
        [placed(line.start), placed(line.end)]
    }

    /// Changes each selected connection line, which `change` gets with its
    /// start and its end on the page, and gives back with new ones.
    fn change_connections(
        &self,
        name: &str,
        change: impl Fn(Connection, ConnectionEnd<'_>, ConnectionEnd<'_>) -> Dragged,
    ) {
        let lines: Vec<Connection> = {
            let state = self.state.borrow();
            let objects = state.editor.document().objects();
            let line = |id: &NodeId| match objects.get(*id)?.kind {
                ObjectKind::Shape(Shape::Connection(line)) => Some(line),
                _ => None,
            };
            state.objects.iter().filter_map(line).collect()
        };
        let joined: Vec<(Connection, Joined)> =
            lines.into_iter().map(|l| (l, self.joined(&l))).collect();
        self.set_each_object(name, |object, frame| {
            let ObjectKind::Shape(Shape::Connection(line)) = object.kind else {
                return;
            };
            let Some((from, to)) = crate::arrange_pane::line_ends(object, frame) else {
                return;
            };
            let of = joined.iter().find(|(of, _)| *of == line);
            let [start, end] = of.map_or([None, None], |(_, joined)| {
                joined.each_ref().map(Option::as_ref)
            });
            let (from, to, line) = change(line, (start, from), (end, to));
            put(object, line, from, to);
        });
    }

    /// Makes the selected connection lines straight, curved or with
    /// corners.
    pub fn set_connection_kind(&self, kind: ConnectionKind) {
        self.change_connections("Change Line Type", |line, start, end| {
            line.turned_into(kind, start, end)
        });
    }

    /// Change Line Type: each selected connection line with corners becomes
    /// a curve, and any other gets corners (NS-0207).
    pub fn change_line_type(&self) {
        self.change_connections("Change Line Type", |line, start, end| {
            let kind = match line.kind {
                ConnectionKind::Corner { .. } => ConnectionKind::Curved,
                _ => ConnectionKind::Corner { down: false },
            };
            line.turned_into(kind, start, end)
        });
    }

    /// Keeps the starts, or the ends, of the selected connection lines so
    /// many points from the objects they join.
    pub fn set_connection_offset(&self, end: bool, points: f64) {
        let offset = Length::from_pt(points);
        self.change_connections("Offset", |mut line, from, to| {
            if end {
                line.end_offset = offset;
            } else {
                line.start_offset = offset;
            }
            line.reaching(from, to)
        });
    }

    /// Moves the start, or the end, of the selected connection line to a
    /// point of the page, when it is joined to no object.
    pub fn move_connection_end(&self, end: bool, at: (f64, f64)) {
        self.change_connections("Move", |line, from, to| {
            // A joined end reaches its object, wherever the point is.
            let [from, to] = if end {
                [from, (to.0, at)]
            } else {
                [(from.0, at), to]
            };
            line.reaching(from, to)
        });
    }

    /// Starts dragging a handle of a connection line, when the object is
    /// one. Returns whether it is.
    pub(super) fn start_connection_drag(&self, id: NodeId, handle: Handle, page: usize) -> bool {
        let placed = find(&self.state.borrow().layout, id).map(|(_, p)| p.into_owned());
        let Some((line, placed)) = placed.and_then(|p| Some((*connection(&p)?, p))) else {
            return false;
        };
        let joined = self.joined(&line);
        self.state.borrow_mut().connection_drag = Some(ConnectionDrag {
            handle,
            page,
            placed,
            joined,
            at: None,
        });
        true
    }

    /// Follows the pointer in a drag of a connection line, to a point of
    /// the area. Returns whether one is being dragged.
    pub(super) fn drag_connection(&self, x: f64, y: f64) -> bool {
        let page = match self.state.borrow().connection_drag.as_ref() {
            Some(drag) => drag.page,
            None => return false,
        };
        let Some((on, px, py)) = self.view.page_at(x, y) else {
            return true;
        };
        if on != page {
            return true;
        }
        if let Some(drag) = self.state.borrow_mut().connection_drag.as_mut() {
            drag.at = Some((px, py));
        }
        let drag = self.state.borrow().connection_drag.clone();
        let Some(drag) = drag else { return true };
        let target = self.end_target(&drag);
        let joined = target.as_ref().map(|(object, _)| object);
        let Some((a, b, line)) = dragged(&drag, joined) else {
            return true;
        };
        let mark = |outline, points: Vec<PointMark>| PathMark {
            page,
            outline,
            points,
            handles: Vec::new(),
            middles: Vec::new(),
            ink: None,
        };
        // The outline of the object that the end would join, in blue.
        let over = target.map(|(_, outline)| mark(outline, Vec::new()));
        let line = mark(line.route(a, b), [a, b].map(PointMark::corner).into());
        self.view
            .set_path_marks(over.into_iter().chain([line]).collect());
        true
    }

    /// The object under the end that a drag moves, which the line can join,
    /// as it shows, and its outline.
    fn end_target(&self, drag: &ConnectionDrag) -> Option<(Object, Vec<PathSegment>)> {
        if !matches!(drag.handle, Handle::Start | Handle::End) {
            return None;
        }
        let (x, y) = drag.at?;
        let reach = (super::objects::REACH / self.view.scale()) as f32;
        let state = self.state.borrow();
        let (x, y) = (x as f32, y as f32);
        // Of the page, or beside it in its group.
        let other = pressed(&state, (drag.page, x, y), reach, false)?;
        let line = &drag.placed.object;
        let objects = state.editor.document().objects();
        let object = objects.get(other)?;
        let holder = |id| objects.holder_of(id).map(|group| group.id);
        // Both are on the page of the drag.
        let moves = |o: &Object| matches!(o.anchor, Anchor::Paragraph(..));
        let joins = object.id != line.id
            && holder(object.id) == holder(line.id)
            && (object.anchor == line.anchor || moves(object) || moves(line))
            && object.anchor != Anchor::InText
            && !matches!(object.kind, ObjectKind::Shape(Shape::Connection(_)));
        let placed = find(&state.layout, other).filter(|_| joins)?.1;
        Some((on_page(&placed), outline(&placed)))
    }

    /// Ends a drag of a connection line: an end dropped on an object
    /// joins it, and the middle bends the line.
    pub(super) fn end_connection_drag(&self) {
        let Some(drag) = self.state.borrow_mut().connection_drag.take() else {
            return;
        };
        self.view.set_path_marks(Vec::new());
        let target = self.end_target(&drag);
        let target = target.map(|(object, _)| object);
        let Some((a, b, line)) = dragged(&drag, target.as_ref()) else {
            return;
        };
        let (dx, dy) = shift(&drag.placed);
        let mut changed = drag.placed.object.clone();
        put(
            &mut changed,
            line,
            (a.0 - dx, a.1 - dy),
            (b.0 - dx, b.1 - dy),
        );
        let name = if drag.handle == Handle::Bend {
            "Bend Connection Line"
        } else {
            "Move Connection Line"
        };
        let joined: Vec<NodeId> = target.iter().map(|o| o.id).collect();
        self.arrange_moved(name, &joined, |edit, _| {
            edit.replace_shown(changed)?;
            Ok(None)
        });
        self.show_objects();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obj_31_dragging_a_connection_line_moves_an_end_or_bends_it() {
        let (frame, line) = Connection::default().between((0.0, 0.0), (100.0, 0.0));
        let id = NodeId::new(7).unwrap();
        let mut object = Object::new(id, Shape::Connection(line).into(), frame);
        object.anchor = Anchor::Page(0);
        let mut editor = desk_model::Editor::new(desk_model::Document::new_word_processing());
        editor.edit("Add", |e| e.add_object(object)).unwrap();
        let layout = crate::lay_out(editor.document());
        let placed = find(&layout, id).unwrap().1.into_owned();
        let mut drag = ConnectionDrag {
            handle: Handle::Bend,
            page: 0,
            placed,
            joined: [None, None],
            at: Some((50.0, 30.0)),
        };
        let (a, b, line) = dragged(&drag, None).unwrap();
        assert_eq!((a, b), ((0.0, 0.0), (100.0, 0.0)));
        // Down is to the right of the way right.
        assert_eq!(line.bend, Length::from_points(-30));
        assert_eq!(line.kind, ConnectionKind::Curved);
        drag.handle = Handle::End;
        // Over an object, the end goes to its outline.
        let target = NodeId::new(3).unwrap();
        let frame = desk_model::Frame::from_pt(40.0, 20.0, 20.0, 20.0);
        let square = Object::new(target, Shape::Rectangle.into(), frame);
        let (_, b, line) = dragged(&drag, Some(&square)).unwrap();
        assert_eq!((line.start, line.end), (None, Some(target)));
        assert_eq!((b.0, b.1.round()), (40.0, 24.0));
    }

    /// AC-1 to AC-5 of docs/specs/B-124-shapes-and-lines.md, on the three
    /// surfaces (OBJ-31, S103, T162).
    #[test]
    fn obj_31_s103_t162_connection_lines_of_the_three_kinds() {
        use crate::editing::NewShape;
        use desk_model::Document;
        crate::with_gtk(|| {
            let corner = ConnectionKind::Corner { down: false };
            for document in [
                Document::new_word_processing(),
                Document::new_presentation(),
                Document::new_spreadsheet("Sheet", "Table"),
            ] {
                let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
                let line = || {
                    let info = editor.object_info().unwrap();
                    let ObjectKind::Shape(Shape::Connection(line)) = info.object.kind else {
                        panic!("{:?}", info.object.kind);
                    };
                    let (x, y, w, h) = info.frame;
                    (line, line.ends_on(&desk_model::Frame::from_pt(x, y, w, h)))
                };
                let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).hypot(a.1 - b.1) < 0.02;
                // With nothing to join, it goes on the page by itself.
                for kind in [ConnectionKind::Straight, ConnectionKind::Curved, corner] {
                    editor.select_objects(Vec::new());
                    editor.insert_connection(kind);
                    let (new, _) = line();
                    assert_eq!((new.kind, new.start, new.end), (kind, None, None));
                    assert_eq!(new.bend != Length::ZERO, kind == ConnectionKind::Curved);
                }
                editor.select_objects(Vec::new());
                let ids = [100.0, 400.0].map(|x| {
                    editor.insert_shape(NewShape::Rectangle);
                    let id = editor.selected_objects()[0];
                    editor.change_objects("Move", &[id], |object, _| {
                        object.frame = desk_model::Frame::from_pt(x, 100.0, 100.0, 100.0);
                    });
                    id
                });
                editor.select_objects(ids.to_vec());
                editor.insert_connection(corner);
                let (joined, (from, to)) = line();
                assert_eq!((joined.start, joined.end), (Some(ids[0]), Some(ids[1])));
                assert!(near(from, (200.0, 150.0)) && near(to, (400.0, 150.0)));
                // The offsets take the ends from the objects.
                editor.set_connection_offset(false, 10.0);
                editor.set_connection_offset(true, 20.0);
                let (_, (from, to)) = line();
                assert!(near(from, (210.0, 150.0)) && near(to, (380.0, 150.0)));
                assert_eq!(
                    editor.object_info().unwrap().measures.offsets,
                    [Some(10.0), Some(20.0)]
                );
                // Change Line Type goes from corners to a curve and back.
                editor.change_line_type();
                assert_eq!(line().0.kind, ConnectionKind::Curved);
                // Straight, as the two are level.
                assert_eq!(line().0.bend, Length::ZERO);
                editor.change_line_type();
                assert_eq!((line().0.kind, line().0.bend), (corner, Length::ZERO));
                editor.set_connection_kind(ConnectionKind::Straight);
                assert_eq!(line().0.kind, ConnectionKind::Straight);
                editor.change_line_type();
                assert_eq!(line().0.kind, corner);
                // A joined end stays: only a loose one is typed.
                editor.move_connection_end(true, (300.0, 400.0));
                assert_eq!(line().0.end, Some(ids[1]));
                editor.change_objects("Let Go", &editor.selected_objects(), |object, _| {
                    if let ObjectKind::Shape(Shape::Connection(line)) = &mut object.kind {
                        line.end = None;
                    }
                });
                editor.move_connection_end(true, (300.0, 400.0));
                let (free, (_, to)) = line();
                assert_eq!((free.start, free.end), (Some(ids[0]), None));
                assert!(near(to, (300.0, 400.0)), "{to:?}");
            }
        });
    }

    /// AC-57 of docs/specs/B-124-shapes-and-lines.md, on the three surfaces
    /// (OBJ-30, OBJ-31, S103, T162).
    #[test]
    fn obj_30_obj_31_s103_t162_a_connection_line_in_a_group() {
        use crate::editing::NewShape;
        use desk_model::Document;
        crate::with_gtk(|| {
            for document in [
                Document::new_word_processing(),
                Document::new_presentation(),
                Document::new_spreadsheet("Sheet", "Table"),
            ] {
                let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
                let ids: Vec<NodeId> = [100.0, 300.0, 500.0]
                    .into_iter()
                    .map(|x| {
                        editor.select_objects(Vec::new());
                        editor.insert_shape(NewShape::Rectangle);
                        let id = editor.selected_objects()[0];
                        editor.change_objects("Move", &[id], |object, _| {
                            object.frame = desk_model::Frame::from_pt(x, 100.0, 100.0, 100.0);
                        });
                        id
                    })
                    .collect();
                editor.select_objects(ids.clone());
                editor.group_objects();
                let group = editor.selected_objects()[0];
                // Between two objects of the group, the line goes in it.
                editor.select_objects(ids[..2].to_vec());
                editor.insert_connection(ConnectionKind::Straight);
                let id = editor.selected_objects()[0];
                let ends = || {
                    let held = editor.document().objects().holder_of(id).map(|g| g.id);
                    assert_eq!(held, Some(group));
                    editor.select_objects(vec![id]);
                    let info = editor.object_info().unwrap();
                    let ObjectKind::Shape(Shape::Connection(c)) = info.object.kind else {
                        panic!("{:?}", info.object.kind);
                    };
                    let (x, y, w, h) = info.frame;
                    let (from, to) = c.ends_on(&desk_model::Frame::from_pt(x, y, w, h));
                    let places = [from, to].map(|(x, y)| (x.round(), y.round()));
                    (places, [c.start, c.end])
                };
                let joined = [Some(ids[0]), Some(ids[1])];
                assert_eq!(ends(), ([(200.0, 150.0), (300.0, 150.0)], joined));
                editor.change_objects("Move", &ids[1..2], |object, _| {
                    object.frame.y = Length::from_points(300);
                });
                assert_eq!(ends(), ([(200.0, 200.0), (300.0, 300.0)], joined));
                // Its end goes to another object of the group.
                let page = find(&editor.state.borrow().layout, id).unwrap().0;
                assert!(editor.start_connection_drag(id, Handle::End, page));
                let (x, y) = editor.view.to_area(page, 550.0, 120.0).unwrap();
                assert!(editor.drag_connection(x, y));
                editor.end_connection_drag();
                assert_eq!(ends().1, [Some(ids[0]), Some(ids[2])]);
            }
        });
    }
}
