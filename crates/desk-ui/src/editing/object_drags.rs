// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The drags that move, resize and rotate the selected objects (OBJ-23,
//! OBJ-27).

use desk_layout::PlacedObject;
use desk_model::{Anchor, Edit, NodeId, Object};
use gtk::gdk;

use crate::view::DragLabel;

use super::TextEditor;
use super::handles::{
    Handle, Placement, constrained, drag_text, line_shape, resize, rotate, rotate_across,
};
use super::objects::{find, placed_object, refresh_contour};
use super::snaps::Snaps;

/// How near an edge has to be to another for a drag to snap it, in
/// pixels.
const SNAP: f64 = 6.0;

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
    pub(super) objects: Vec<(usize, PlacedObject)>,
    /// Whether Alt is held, so that the drag leaves copies where it
    /// drops and the objects where they were (OBJ-22).
    copying: bool,
    /// Where they go.
    pub(super) preview: Vec<Placement>,
    /// The mark of a thread it started on, by its page and point, whose
    /// menu opens if the objects stay where they were.
    pub(super) mark: Option<(usize, (f64, f64))>,
}

impl TextEditor {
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
                    .all(|(_, o)| matches!(o.object.anchor, Anchor::Page(_) | Anchor::Paragraph(..)))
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
                    let how = ((shift || o.object.keeps_proportions()) && !o.grows, alt);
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
    pub(super) fn snaps(state: &super::State, page: usize, moving: &[NodeId]) -> Snaps {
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
        // Delete and Undo work during a drag, and may take or change its
        // objects.
        let gone = |(_, o): &(usize, PlacedObject)| {
            let state = self.state.borrow();
            let objects = state.editor.document().objects();
            objects.shown(o.object.id).as_ref() != Some(&o.object)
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
                    super::tables::fit_tables(&self.document(), &mut object, &before);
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
}

#[cfg(test)]
mod tests {
    use super::super::object_inserts::NewShape;
    use desk_model::Frame;

    use super::*;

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

    /// The drag would write the object as it was before Undo, with its place in
    /// the text (B-307).
    #[test]
    fn b307_an_object_changed_back_during_a_drag_stays_as_undo_left_it() {
        use gdk::ModifierType as M;
        crate::with_gtk(|| {
            let document = desk_model::Document::new_word_processing();
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            editor.insert_shape(NewShape::Rectangle);
            let id = editor.selected_objects()[0];
            editor.set_objects_inline(true);
            let inline = editor.object_by_id(id);
            assert_eq!(inline.anchor, Anchor::InText);
            editor.set_objects_inline(false);
            assert_ne!(editor.object_by_id(id).anchor, Anchor::InText);
            let (x, y) = {
                let state = editor.state.borrow();
                find(&state.layout, id).unwrap().1.center()
            };
            let (px, py) = editor.view.to_area(0, x.into(), y.into()).unwrap();
            assert!(editor.press_object(1, px, py, M::empty()));
            editor.drag_objects(px + 30.0, py + 30.0, M::empty());
            assert!(editor.dragging_objects());
            editor.undo();
            editor.drag_objects(px + 60.0, py + 60.0, M::empty());
            editor.end_object_drag();
            assert_eq!(editor.object_by_id(id), inline);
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
}
