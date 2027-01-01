// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The keys that act on the selected objects, and the way from one object to
//! the next (OBJ-21).

use desk_layout::PlacedObject;
use desk_model::{Length, NodeId, Object, ObjectKind, Story};
use gtk::gdk;

use super::TextEditor;
use super::objects::find;
use super::tables::shows_cells;

impl TextEditor {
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

    /// Whether Tab puts the cursor in the text of a selected object rather
    /// than selecting the next one.
    fn tab_goes_into(&self, id: NodeId) -> bool {
        let object = self.object_by_id(id);
        self.in_group(id) && !self.is_page_layout() && object.holds_text() && !object.locked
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
            if self.nudge_legend(dx.to_pt(), dy.to_pt()) || screen {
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
            gdk::Key::Delete | gdk::Key::KP_Delete | gdk::Key::BackSpace => {
                // Of a chart with a part chosen, it is for that part.
                if !self.delete_element() {
                    self.delete_objects();
                }
            }
            // Of an object inside a group, Escape selects nothing either, as
            // in iWork 16.0 (D-154).
            // Of a chart with a part chosen, it leaves the whole chart.
            gdk::Key::Escape => {
                if !self.leave_elements() {
                    self.select_objects(Vec::new());
                }
            }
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
                // Inside a group of a word processing document Tab goes
                // into the text of the object, as read in Pages 16.0
                // (B-277).
                match &self.selected_objects()[..] {
                    &[id] if !back && self.tab_goes_into(id) => {
                        let page = find(&self.state.borrow().layout, id).map_or(0, |(p, _)| p);
                        self.edit_text_box(id, page, None);
                    }
                    // Of a chart with a part chosen, it goes on to the next
                    // part (B-358).
                    _ if self.choose_next_part(back) => {}
                    _ => self.select_next_object(back),
                }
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
                    // Of the title of a chart, or of a name in it, it goes into
                    // the text (C5-chart-panes AC-67).
                    _ if self.edit_name() => {}
                    // Of a gallery it places the image (B-124-images AC-29).
                    _ if self.place_gallery_image() => {}
                    _ if self.go_into_group() => {}
                    // Of a chart it chooses its first part (B-358).
                    _ if self.go_into_chart() => {}
                    // Of a table it selects the first cell (NS-1596, PS-0986).
                    (_, &[id])
                        if find(&self.state.borrow().layout, id)
                            .is_some_and(|(_, placed)| shows_cells(&placed)) =>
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

#[cfg(test)]
mod tests {
    use super::super::object_inserts::NewShape;
    use desk_model::{Frame, Layer};

    use super::*;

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
}
