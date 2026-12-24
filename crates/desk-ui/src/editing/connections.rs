// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Connection lines (OBJ-31): a new one joins the two selected objects
//! and follows them; with no two that can be joined, it goes in the middle
//! of the page, to be joined by hand. Dragging an end of a selected line
//! onto another object joins it there, and anywhere else lets go; dragging
//! its middle bends it, or moves the piece between its corners.

use desk_layout::PlacedObject;
use desk_model::{Anchor, Connection, ConnectionKind, Length, NodeId, Object, ObjectKind, Shape};

use super::TextEditor;
use super::objects::{Handle, default_style, find, hit};
use crate::view::{PathMark, PointMark};

/// A drag of an end or of the middle of a connection line.
#[derive(Clone, Debug)]
pub(super) struct ConnectionDrag {
    handle: Handle,
    page: usize,
    /// The line as it was placed when the drag started.
    placed: PlacedObject,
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

/// What a drag makes of a connection line, with an end dropped on
/// `target`.
fn dragged(drag: &ConnectionDrag, target: Option<NodeId>) -> Option<Dragged> {
    let line = *connection(&drag.placed)?;
    let at = drag.at?;
    let (a, b) = ends(&drag.placed, &line);
    Some(match drag.handle {
        Handle::Start => {
            let start = target;
            (at, b, Connection { start, ..line }.aimed(at, b))
        }
        Handle::End => {
            let end = target;
            (a, at, Connection { end, ..line }.aimed(a, at))
        }
        _ => (a, b, line.pulled(a, b, at)),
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
                [from, to] => on_page(from).zip(on_page(to)),
                _ => None,
            }
            .and_then(|(from, to)| {
                let (frame, line) = desk_model::connect(&from, &to, kind)?;
                Some((frame, line, from.anchor))
            })
        };
        let Some((frame, line, anchor)) = joined else {
            self.insert_shape(super::objects::NewShape::Connection(kind));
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
                edit.add_object(object)?;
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

    /// Changes each selected connection line, which `change` gets with its
    /// start and its end on the page.
    fn change_connections(
        &self,
        name: &str,
        change: impl Fn(Connection, (f64, f64), (f64, f64)) -> Connection,
    ) {
        self.set_each_object(name, |object, frame| {
            let ObjectKind::Shape(Shape::Connection(line)) = object.kind else {
                return;
            };
            if let Some((from, to)) = crate::arrange_pane::line_ends(object, frame) {
                put(object, change(line, from, to), from, to);
            }
        });
    }

    /// Makes the selected connection lines straight, curved or with
    /// corners.
    pub fn set_connection_kind(&self, kind: ConnectionKind) {
        self.change_connections("Change Line Type", |line, from, to| {
            line.of_kind(kind, from, to)
        });
    }

    /// Change Line Type: each selected connection line that is a curve gets
    /// corners, and any other becomes a curve (NS-0207).
    pub fn change_line_type(&self) {
        self.change_connections("Change Line Type", |line, from, to| {
            let kind = match line.kind {
                ConnectionKind::Curved => ConnectionKind::Corner { down: false },
                _ => ConnectionKind::Curved,
            };
            line.of_kind(kind, from, to)
        });
    }

    /// Keeps the starts, or the ends, of the selected connection lines so
    /// many points from the objects they join.
    pub fn set_connection_offset(&self, end: bool, points: f64) {
        let offset = Length::from_pt(points);
        self.change_connections("Offset", |line, _, _| {
            if end {
                Connection {
                    end_offset: offset,
                    ..line
                }
            } else {
                Connection {
                    start_offset: offset,
                    ..line
                }
            }
        });
    }

    /// Moves the start, or the end, of the selected connection line to a
    /// point of the page, where it lets go of the object it was joined to.
    pub fn move_connection_end(&self, end: bool, at: (f64, f64)) {
        self.set_each_object("Move", |object, frame| {
            let ObjectKind::Shape(Shape::Connection(line)) = object.kind else {
                return;
            };
            let Some((from, to)) = crate::arrange_pane::line_ends(object, frame) else {
                return;
            };
            let (from, to, line) = if end {
                (from, at, Connection { end: None, ..line })
            } else {
                (
                    at,
                    to,
                    Connection {
                        start: None,
                        ..line
                    },
                )
            };
            put(object, line.aimed(from, to), from, to);
        });
    }

    /// Starts dragging a handle of a connection line, when the object is
    /// one. Returns whether it is.
    pub(super) fn start_connection_drag(&self, id: NodeId, handle: Handle, page: usize) -> bool {
        let mut state = self.state.borrow_mut();
        let Some((_, placed)) = find(&state.layout, id) else {
            return false;
        };
        if connection(&placed).is_none() {
            return false;
        }
        let placed = placed.into_owned();
        state.connection_drag = Some(ConnectionDrag {
            handle,
            page,
            placed,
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
        let shown = {
            let mut state = self.state.borrow_mut();
            let Some(drag) = state.connection_drag.as_mut() else {
                return true;
            };
            drag.at = Some((px, py));
            dragged(drag, None)
        };
        if let Some((a, b, line)) = shown {
            self.view.set_path_marks(vec![PathMark {
                page,
                outline: line.route(a, b),
                points: [a, b].map(PointMark::corner).into(),
                handles: Vec::new(),
                middles: Vec::new(),
                ink: None,
            }]);
        }
        true
    }

    /// Ends a drag of a connection line: an end dropped on an object
    /// joins it, and the middle bends the line.
    pub(super) fn end_connection_drag(&self) {
        let Some(drag) = self.state.borrow_mut().connection_drag.take() else {
            return;
        };
        self.view.set_path_marks(Vec::new());
        let Some((x, y)) = drag.at else {
            return;
        };
        let id = drag.placed.object.id;
        let target = matches!(drag.handle, Handle::Start | Handle::End)
            .then(|| {
                let state = self.state.borrow();
                let reach = (super::objects::REACH / self.view.scale()) as f32;
                hit(
                    &state.layout,
                    drag.page,
                    x as f32,
                    y as f32,
                    reach,
                    state.selectable,
                )
            })
            .flatten()
            .filter(|&other| {
                let state = self.state.borrow();
                let objects = state.editor.document().objects();
                objects
                    .get(other)
                    .zip(objects.get(id))
                    .is_some_and(|(o, line)| {
                        // Both are on the page of the drag.
                        let moves = |o: &Object| matches!(o.anchor, Anchor::Paragraph(_));
                        o.id != line.id
                            && (o.anchor == line.anchor || moves(o) || moves(line))
                            && o.anchor != Anchor::InText
                            && !matches!(o.kind, ObjectKind::Shape(Shape::Connection(_)))
                    })
            });
        let Some((a, b, line)) = dragged(&drag, target) else {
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
        let joined: Vec<NodeId> = target.into_iter().collect();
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
            at: Some((50.0, 30.0)),
        };
        let (a, b, line) = dragged(&drag, None).unwrap();
        assert_eq!((a, b), ((0.0, 0.0), (100.0, 0.0)));
        // Down is to the right of the way right.
        assert_eq!(line.bend, Length::from_points(-30));
        assert_eq!(line.kind, ConnectionKind::Curved);
        drag.handle = Handle::End;
        let target = NodeId::new(3).unwrap();
        let (_, b, line) = dragged(&drag, Some(target)).unwrap();
        assert_eq!(
            (b, line.start, line.end),
            ((50.0, 30.0), None, Some(target))
        );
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
                assert!(line().0.bend > Length::ZERO);
                editor.change_line_type();
                assert_eq!((line().0.kind, line().0.bend), (corner, Length::ZERO));
                editor.set_connection_kind(ConnectionKind::Straight);
                assert_eq!(line().0.kind, ConnectionKind::Straight);
                // An end typed elsewhere lets go of its object alone.
                editor.move_connection_end(true, (300.0, 400.0));
                let (free, (_, to)) = line();
                assert_eq!((free.start, free.end), (Some(ids[0]), None));
                assert!(near(to, (300.0, 400.0)), "{to:?}");
                editor.undo();
                assert_eq!(line().0.end, Some(ids[1]));
            }
        });
    }
}
