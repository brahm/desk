// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The pen of Pages, which draws a shape point by point (OBJ-09): each
//! click adds a corner, and a drag makes the point a curve, smooth or, by
//! the preferences, with handles that follow the pointer. A click on the
//! first point closes the shape; a double click, Return or Esc leave it
//! open. Delete takes back the last point.

use desk_model::{Fill, Frame, Length, NodeId, Object, Rgba, Stroke};
use gtk::gdk;

use super::TextEditor;
use super::paths::{self, Kind, Part, Point};
use crate::view::{PathMark, PointMark};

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
}

/// How near a point a click takes it, in pixels.
const REACH: f64 = 6.0;

impl TextEditor {
    /// Turns the pen on, so that clicks draw a shape (OBJ-09).
    pub fn start_pen(&self) {
        // The key pressed again keeps what is drawn.
        self.finish_pen(false);
        self.stop_table_drawing();
        self.finish_drawing();
        self.stop_instant_alpha();
        self.leave_story(None);
        self.select_objects(Vec::new());
        self.state.borrow_mut().pen = Some(Pen::default());
        gtk::prelude::WidgetExt::set_cursor_from_name(self.view.area(), Some("crosshair"));
        self.changed();
        self.show_pen();
    }

    /// Whether the pen is on.
    pub fn pen_on(&self) -> bool {
        self.state.borrow().pen.is_some()
    }

    /// Whether the pen has drawn a point yet; none when it is off.
    pub fn pen_started(&self) -> Option<bool> {
        let state = self.state.borrow();
        state.pen.as_ref().map(|pen| !pen.part.points.is_empty())
    }

    /// Shows the shape being drawn.
    fn show_pen(&self) {
        let Some(pen) = self.state.borrow().pen.clone() else {
            return;
        };
        let mark = |p: &Point| PointMark {
            curve: p.kind() != Kind::Sharp,
            ..PointMark::corner(p.at)
        };
        let points = &pen.part.points;
        let curves = points.iter().filter(|p| p.kind() == Kind::Bezier);
        let marks = pen.page.map(|page| PathMark {
            page,
            outline: pen.part.outline(),
            points: points.iter().map(mark).collect(),
            handles: curves
                .flat_map(|p| [p.before, p.after].map(|h| h.map(|h| (p.at, h))))
                .flatten()
                .collect(),
            middles: Vec::new(),
            ink: None,
        });
        self.view.set_path_marks(marks.into_iter().collect());
    }

    /// Ends the pen: the shape drawn, if it has two points, goes on the
    /// page, closed or open, and is selected.
    pub(super) fn finish_pen(&self, closed: bool) {
        let Some(mut pen) = self.state.borrow_mut().pen.take() else {
            return;
        };
        gtk::prelude::WidgetExt::set_cursor_from_name(self.view.area(), None);
        self.view.set_path_marks(Vec::new());
        pen.part.closed = closed && pen.part.points.len() > 2;
        pen.part.settle();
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
        points.push(Point::sharp((px, py)));
        pen.part.settle();
        pen.pressed = Some((x, y));
        pen.page = Some(page);
        self.state.borrow_mut().pen = Some(pen);
        self.show_pen();
        self.changed();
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
                    pen.part.points.pop();
                    pen.part.settle();
                    if pen.part.points.is_empty() {
                        pen.page = None;
                    }
                }
                self.show_pen();
                self.changed();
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
    fn w113_t161_s102_the_pen_on_the_end_of_an_open_shape_starts_another() {
        crate::with_gtk(|| {
            let editor = blank();
            arch(&editor);
            let (arch, ..) = drawn(&editor);
            editor.start_pen();
            assert_eq!(editor.pen_started(), Some(false));
            click(&editor, (300.0, 200.0), (0.0, 0.0));
            assert_eq!(editor.pen_started(), Some(true));
            click(&editor, (350.0, 250.0), (0.0, 0.0));
            // The pen turned on again keeps what is drawn.
            editor.start_pen();
            assert!(editor.pen_key(gdk::Key::Escape));
            assert_eq!(editor.pen_started(), None);
            assert_eq!(editor.document().objects().get(arch.id), Some(&arch));
            let last = editor.document().objects().iter().last().unwrap().id;
            editor.select_objects(vec![last]);
            let (other, points, closed) = drawn(&editor);
            assert_ne!(other.id, arch.id);
            assert_eq!((points.len(), closed), (2, false));
        });
    }
}
