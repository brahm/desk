// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The pen of Pages, which draws a shape point by point (OBJ-09): each
//! click adds a corner, and a drag makes the point a curve, smooth or, by
//! the preferences, with handles that follow the pointer. A click on the
//! first point closes the shape; a double click, Return or Esc leave it
//! open. Delete takes back the last point. With an open shape selected,
//! the pen goes on from the end that is clicked.

use desk_model::{Fill, Frame, Length, NodeId, Object, Rgba, Stroke};
use gtk::gdk;

use super::TextEditor;
use super::paths::{self, Kind, Part, Point};
use super::points::Edited;
use crate::view::{PathMark, PointMark};

/// The open part of a shape that the pen goes on from.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Continued {
    shape: NodeId,
    part: usize,
    /// Whether it goes on from the first point, so that the part is drawn
    /// the other way.
    from_first: bool,
    /// How many points it had, which Delete does not take.
    had: usize,
}

/// A shape being drawn with the pen.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Pen {
    /// The page it is drawn on, from its first point.
    page: Option<usize>,
    /// Its points so far, on the page.
    part: Part,
    /// Where the press that added the last point was, in the view, while
    /// it is dragged into a curve.
    pressed: Option<(f64, f64)>,
    /// The shapes selected when the pen started, whose ends it can go on
    /// from.
    selected: Vec<NodeId>,
    continued: Option<Continued>,
}

/// How near a point a click takes it, in pixels.
const REACH: f64 = 6.0;

/// The ends of the open parts of shapes: the page and the point, and how
/// the pen goes on from there.
fn open_ends(shapes: &[Edited]) -> Vec<(usize, Point, Continued)> {
    let mut ends = Vec::new();
    for shape in shapes.iter().filter(|s| !s.locked()) {
        for part in 0..shape.parts.len() {
            let Some(on_page) = shape.part_on_page(part).filter(|p| !p.closed) else {
                continue;
            };
            let (Some(first), Some(last)) = (on_page.points.first(), on_page.points.last()) else {
                continue;
            };
            for (point, from_first) in [(last, false), (first, true)] {
                ends.push((
                    shape.page,
                    *point,
                    Continued {
                        shape: shape.id(),
                        part,
                        from_first,
                        had: on_page.points.len(),
                    },
                ));
            }
        }
    }
    ends
}

impl TextEditor {
    /// Turns the pen on, so that clicks draw a shape (OBJ-09).
    pub fn start_pen(&self) {
        // The key pressed again keeps what is drawn.
        self.finish_pen(false);
        self.finish_drawing();
        self.stop_instant_alpha();
        self.leave_story(None);
        let selected = self.selected_objects();
        self.select_objects(Vec::new());
        self.state.borrow_mut().pen = Some(Pen {
            selected,
            ..Pen::default()
        });
        gtk::prelude::WidgetExt::set_cursor_from_name(self.view.area(), Some("crosshair"));
        self.changed();
        self.show_pen();
    }

    /// Whether the pen is on.
    pub fn pen_on(&self) -> bool {
        self.state.borrow().pen.is_some()
    }

    /// Shows the shape being drawn, or the ends that it can go on from.
    fn show_pen(&self) {
        let Some(pen) = self.state.borrow().pen.clone() else {
            return;
        };
        let mark = |p: &Point| PointMark {
            curve: p.kind() != Kind::Sharp,
            ..PointMark::corner(p.at)
        };
        let marks = match pen.page {
            Some(page) => {
                let points = &pen.part.points;
                let curves = points.iter().filter(|p| p.kind() == Kind::Bezier);
                vec![PathMark {
                    page,
                    outline: pen.part.outline(),
                    points: points.iter().map(mark).collect(),
                    handles: curves
                        .flat_map(|p| [p.before, p.after].map(|h| h.map(|h| (p.at, h))))
                        .flatten()
                        .collect(),
                    middles: Vec::new(),
                    ink: None,
                }]
            }
            None => open_ends(&self.drawn_shapes(&pen.selected))
                .iter()
                .map(|(page, point, _)| PathMark {
                    page: *page,
                    outline: Vec::new(),
                    points: vec![mark(point)],
                    handles: Vec::new(),
                    middles: Vec::new(),
                    ink: None,
                })
                .collect(),
        };
        self.view.set_path_marks(marks);
    }

    /// Ends the pen: the shape drawn, if it has two points, goes on the
    /// page, closed or open, and is selected.
    fn finish_pen(&self, closed: bool) {
        let Some(mut pen) = self.state.borrow_mut().pen.take() else {
            return;
        };
        gtk::prelude::WidgetExt::set_cursor_from_name(self.view.area(), None);
        self.view.set_path_marks(Vec::new());
        pen.part.closed = closed && pen.part.points.len() > 2;
        pen.part.settle();
        if let Some(from) = pen.continued
            && self.finish_continued(from, &mut pen.part)
        {
            return;
        }
        let Some(page) = pen.page.filter(|_| pen.part.points.len() > 1) else {
            self.changed();
            return;
        };
        let ((x, y, w, h), shape) = paths::framed(std::slice::from_ref(&pen.part));
        let selection = self.selection();
        let result: Result<NodeId, desk_model::ModelError> =
            self.state.borrow_mut().editor.edit("Draw Shape", |edit| {
                let id = edit.new_id();
                let mut object = Object::new(id, shape.into(), Frame::from_pt(x, y, w, h));
                object.anchor = edit.document().anchor_on(page);
                // Filled with the blue of the shapes of Pages when
                // closed; an open one is only its line.
                let blue = Fill::Color(Rgba::rgb(0x6c, 0x9f, 0xd8));
                object.style.fill = pen.part.closed.then_some(blue);
                object.style.stroke = Some(Stroke::new(Rgba::BLACK, Length::from_points(1)));
                super::placement::add_moving(edit, object)?;
                Ok(id)
            });
        match result {
            Ok(id) => self.select_new_object(selection, id),
            Err(error) => gtk::glib::g_warning!("desk", "cannot draw: {error}"),
        }
    }

    /// Puts what was drawn from the end of a shape in the shape. Returns
    /// whether that end is still there: Undo may have taken it.
    fn finish_continued(&self, from: Continued, part: &mut Part) -> bool {
        let Some(mut shape) = self.drawn_shapes(&[from.shape]).pop() else {
            return false;
        };
        let same = |p: &Part| !p.closed && p.points.len() == from.had;
        if !shape.parts.get(from.part).is_some_and(same) {
            return false;
        }
        // Selected first, so that the view stays where the shape is.
        self.select_objects(vec![from.shape]);
        if part.closed || part.points.len() > from.had {
            if from.from_first {
                part.reverse();
            }
            shape.set_part_from_page(from.part, part);
            let object = {
                let state = self.state.borrow();
                let object = state.editor.document().objects().get(from.shape);
                object.map(|object| shape.object(object))
            };
            self.replace_shapes("Draw Shape", object.into_iter().collect(), false);
        }
        true
    }

    /// A press while the pen is on: a point, or on the first point the
    /// end of a closed shape; a double click ends an open one. Returns
    /// whether the press is used.
    pub(super) fn press_pen(&self, presses: i32, x: f64, y: f64) -> bool {
        let Some(mut pen) = self.state.borrow().pen.clone() else {
            return false;
        };
        if presses >= 2 {
            // The first click of the two added the last point.
            self.finish_pen(false);
            return true;
        }
        let Some((page, px, py)) = self.view.page_at(x, y) else {
            return true;
        };
        // The shape stays on the page of its first point.
        if pen.page.is_some_and(|on| on != page) {
            return true;
        }
        let reach = REACH / self.view.scale();
        let near = |p: &Point| (p.at.0 - px).hypot(p.at.1 - py) <= reach;
        let points = &mut pen.part.points;
        if points.len() > 2 && points.first().is_some_and(near) {
            self.finish_pen(true);
            return true;
        }
        let end = match pen.page {
            None => open_ends(&self.drawn_shapes(&pen.selected))
                .into_iter()
                .find(|(on, point, _)| *on == page && near(point)),
            Some(_) => None,
        };
        pen.page = Some(page);
        if let Some((.., from)) = end {
            let shape = self.drawn_shapes(&[from.shape]).pop();
            pen.part = shape
                .and_then(|s| s.part_on_page(from.part))
                .unwrap_or_default();
            if from.from_first {
                pen.part.reverse();
            }
            pen.continued = Some(from);
        } else {
            points.push(Point::sharp((px, py)));
            pen.part.settle();
            pen.pressed = Some((x, y));
        }
        self.state.borrow_mut().pen = Some(pen);
        self.show_pen();
        true
    }

    /// A drag after a press of the pen makes the point a curve: smooth, or
    /// with the handle following the pointer. Returns whether the drag is
    /// used.
    pub(super) fn drag_pen(&self, dx: f64, dy: f64) -> bool {
        let pressed = match self.state.borrow().pen.as_ref() {
            Some(pen) => pen.pressed,
            None => return false,
        };
        let Some((x, y)) = pressed else { return true };
        let to = self.view.page_at(x + dx, y + dy);
        if let Some(pen) = self.state.borrow_mut().pen.as_mut()
            && let Some((_, px, py)) = to.filter(|(page, ..)| pen.page == Some(*page))
            && let Some(last) = pen.part.points.last_mut()
        {
            // A small drag, of a few pixels, is still a click.
            let curve = (dx.hypot(dy) > 3.0).then(Kind::curve);
            *last = match curve {
                Some(Kind::Bezier) => Point::bezier(last.at, (px, py)),
                _ => Point::sharp(last.at),
            };
            if curve == Some(Kind::Smooth) {
                let place = (0, pen.part.points.len() - 1);
                paths::set_kind(std::slice::from_mut(&mut pen.part), place, Kind::Smooth);
            }
            pen.part.settle();
        }
        self.show_pen();
        true
    }

    /// The end of a drag of the pen.
    pub(super) fn end_pen_drag(&self) {
        if let Some(pen) = self.state.borrow_mut().pen.as_mut() {
            pen.pressed = None;
        }
    }

    /// The keys of the pen: Delete takes back the last point, and Return
    /// and Esc end the shape open. Returns whether the key is used.
    pub(super) fn pen_key(&self, key: gdk::Key) -> bool {
        if !self.pen_on() {
            return false;
        }
        match key {
            gdk::Key::BackSpace | gdk::Key::Delete | gdk::Key::KP_Delete => {
                if let Some(pen) = self.state.borrow_mut().pen.as_mut() {
                    let had = pen.continued.map_or(0, |from| from.had);
                    if pen.part.points.len() > had {
                        pen.part.points.pop();
                        pen.part.settle();
                    }
                    if pen.part.points.is_empty() {
                        pen.page = None;
                    }
                }
                self.show_pen();
                true
            }
            gdk::Key::Escape | gdk::Key::Return | gdk::Key::KP_Enter => {
                self.finish_pen(false);
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::with_changed;
    use desk_model::{Document, ObjectKind, PathPoint, Shape};

    fn blank() -> TextEditor {
        TextEditor::new(
            &crate::view::DocumentView::new(),
            Document::new_word_processing(),
        )
    }

    /// Clicks a point of the first page, and drags from it.
    fn click(editor: &TextEditor, at: (f64, f64), drag: (f64, f64)) {
        let (x, y) = editor.view.to_area(0, at.0, at.1).unwrap();
        assert!(editor.press_pen(1, x, y));
        let scale = editor.view.scale();
        if drag != (0.0, 0.0) {
            assert!(editor.drag_pen(drag.0 * scale, drag.1 * scale));
        }
        editor.end_pen_drag();
    }

    /// The object selected, its points and whether it is closed.
    fn drawn(editor: &TextEditor) -> (Object, Vec<PathPoint>, bool) {
        let [id] = editor.selected_objects()[..] else {
            panic!("one object is selected");
        };
        let object = editor.document().objects().get(id).unwrap().clone();
        let ObjectKind::Shape(Shape::Path { points, closed }) = &object.kind else {
            panic!("{:?}", object.kind);
        };
        let (points, closed) = (points.to_vec(), *closed);
        (object, points, closed)
    }

    /// Draws an arch from (100, 200) over (200, 100) to (300, 200).
    fn arch(editor: &TextEditor) {
        editor.start_pen();
        click(editor, (100.0, 200.0), (0.0, 0.0));
        click(editor, (200.0, 100.0), (50.0, 0.0));
        click(editor, (300.0, 200.0), (0.0, 0.0));
        assert!(editor.pen_key(gdk::Key::Return));
        assert!(!editor.pen_on());
    }

    #[test]
    fn obj_09_a_drag_of_the_pen_makes_a_smooth_point() {
        crate::with_gtk(|| {
            let editor = blank();
            arch(&editor);
            let (object, points, closed) = drawn(&editor);
            assert!(!closed);
            // Handles that the points beside it give: a third of the way
            // between them, in the two of them.
            assert_eq!(points[0], PathPoint::corner(0, 10_000));
            assert_eq!(points[1].at, (5_000, 0));
            assert_eq!(points[1].before, Some((3_333, 0)));
            assert_eq!(points[1].after, Some((6_667, 0)));
            let f = editor.object_info().unwrap().frame;
            assert_eq!((f.0.round(), f.1.round()), (100.0, 100.0));
            assert_eq!(f.2.round(), 200.0);
            assert!(object.style.fill.is_none());
        });
    }

    #[test]
    fn obj_09_the_preferences_give_the_pen_bezier_points() {
        crate::with_gtk(|| {
            let bezier = |p: &mut crate::preferences::Preferences| {
                p.curves_default_to_bezier = true;
            };
            with_changed(bezier, || {
                let editor = blank();
                arch(&editor);
                let (_, points, _) = drawn(&editor);
                // The handles follow the pointer.
                assert_eq!(points[1].before, Some((2_500, 0)));
                assert_eq!(points[1].after, Some((7_500, 0)));
            });
        });
    }

    #[test]
    fn obj_09_delete_takes_a_point_back_and_the_first_closes_the_shape() {
        crate::with_gtk(|| {
            let editor = blank();
            editor.start_pen();
            for at in [
                (100.0, 100.0),
                (200.0, 100.0),
                (200.0, 200.0),
                (90.0, 300.0),
            ] {
                click(&editor, at, (0.0, 0.0));
            }
            assert!(editor.pen_key(gdk::Key::Delete));
            click(&editor, (101.0, 101.0), (0.0, 0.0));
            let (object, points, closed) = drawn(&editor);
            assert!(closed);
            assert_eq!(points.len(), 3);
            assert!(object.style.fill.is_some());
            // One point is no shape.
            let count = editor.document().objects().iter().count();
            editor.start_pen();
            click(&editor, (100.0, 400.0), (0.0, 0.0));
            assert!(editor.pen_key(gdk::Key::Escape));
            assert_eq!(editor.document().objects().iter().count(), count);
        });
    }

    #[test]
    fn obj_09_the_pen_goes_on_from_an_end_of_the_open_shape_selected() {
        crate::with_gtk(|| {
            let editor = blank();
            arch(&editor);
            let (object, ..) = drawn(&editor);
            // From the first point, back to the left.
            editor.start_pen();
            click(&editor, (100.0, 200.0), (0.0, 0.0));
            click(&editor, (50.0, 250.0), (0.0, 0.0));
            assert!(editor.pen_key(gdk::Key::Return));
            let (longer, points, closed) = drawn(&editor);
            assert_eq!(longer.id, object.id);
            assert!(!closed);
            assert_eq!(points.len(), 4);
            assert_eq!(points[0], PathPoint::corner(0, 10_000));
            assert_eq!(longer.frame.x.to_pt().round(), 50.0);
            // Delete keeps the points the shape had, and a click on the
            // other end closes it.
            editor.start_pen();
            click(&editor, (300.0, 200.0), (0.0, 0.0));
            assert!(editor.pen_key(gdk::Key::Delete));
            click(&editor, (50.0, 250.0), (0.0, 0.0));
            let (whole, points, closed) = drawn(&editor);
            assert_eq!(whole.id, object.id);
            assert!(closed);
            assert_eq!(points.len(), 4);
            // Each is a step of the history.
            editor.undo();
            assert_eq!(editor.document().objects().get(object.id), Some(&longer));
            // Away from its ends, the pen starts another shape. The pen
            // turned on again keeps it.
            editor.select_objects(vec![object.id]);
            editor.start_pen();
            click(&editor, (300.0, 400.0), (0.0, 0.0));
            click(&editor, (350.0, 450.0), (0.0, 0.0));
            editor.start_pen();
            assert!(editor.pen_key(gdk::Key::Escape));
            let last = editor.document().objects().iter().last().unwrap().id;
            editor.select_objects(vec![last]);
            assert_ne!(drawn(&editor).0.id, object.id);
        });
    }
}
