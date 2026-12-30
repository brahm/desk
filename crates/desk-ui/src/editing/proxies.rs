// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the accessibility tree has of the objects of the pages (SF-69).

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use desk_layout::PlacedObject;
use desk_model::{NodeId, ObjectKind};
use gtk::glib;

use super::TextEditor;
use crate::canvas_objects::{CanvasObject, CanvasObjects};

/// How long the objects of the tree wait after a change of the pages, so
/// that typing and scrolling do not wait for them.
const REST: Duration = Duration::from_millis(200);

/// How many objects the tree has at most: each is a widget, and a file may
/// have any number on a page.
// shortcut: the tree has the first 1,000 objects of the pages in sight, until a real page has more
const MOST: usize = 1_000;

impl TextEditor {
    /// Keeps the objects of the pages in sight in the accessibility tree,
    /// from now on.
    pub(super) fn follow_objects(&self) {
        let objects = Rc::new(CanvasObjects::default());
        self.lay_over(objects.widget().clone());
        let weak = self.downgrade();
        let waiting = Rc::new(Cell::new(false));
        self.view.connect_moved(move || {
            if waiting.replace(true) {
                return;
            }
            let (weak, objects, waiting) = (weak.clone(), objects.clone(), waiting.clone());
            glib::timeout_add_local_once(REST, move || {
                waiting.set(false);
                let Some(this) = weak.upgrade() else { return };
                let select = weak.clone();
                objects.show(this.objects_of(&this.view.pages_in_sight()), move |id| {
                    if let Some(this) = select.upgrade() {
                        this.choose_object(id);
                    }
                });
            });
        });
    }

    /// Selects an object of the pages, wherever the cursor is, and shows it.
    /// One that a press does not select, as those of a page template, stays
    /// so.
    fn choose_object(&self, id: NodeId) {
        let document = self.document();
        let objects = document.objects();
        // The pages may have changed since the tree last followed them.
        let on_page = objects.group_of(id).or_else(|| objects.get(id));
        let selectable = self.state.borrow().selectable;
        if on_page.is_some_and(|object| selectable.allows(object)) {
            self.leave_story(None);
            self.show_object(id);
            self.focus();
        }
    }

    /// The objects of some pages, from the first page to the last and from
    /// back to front.
    fn objects_of(&self, pages: &[usize]) -> Vec<CanvasObject> {
        let state = self.state.borrow();
        let laid = &Self::main_layout(&state).pages;
        let room = Cell::new(MOST);
        pages
            .iter()
            .filter_map(|&page| Some((page, laid.get(page)?)))
            .flat_map(|(page, laid)| laid.objects.iter().map(move |o| (page, o)))
            .filter_map(|(page, placed)| self.canvas_object(page, placed, None, &room))
            .collect()
    }

    /// An object as the tree has it; none when its page does not show or the
    /// tree has no `room` for more. Its
    /// action selects it, or `holder`: one in a locked group, which is not
    /// entered (B-124 AC-18), or in the text of another object.
    fn canvas_object(
        &self,
        page: usize,
        placed: &PlacedObject,
        holder: Option<NodeId>,
        room: &Cell<usize>,
    ) -> Option<CanvasObject> {
        room.set(room.get().checked_sub(1)?);
        let (left, top, right, bottom) = placed.bounds();
        let corner = |x: f32, y: f32| (f64::from(x), f64::from(y));
        let place = self
            .view
            .to_area_rect(page, corner(left, top), corner(right, bottom))?;
        let (name, description) = crate::access::object_name(&placed.object);
        let role = match &placed.object.kind {
            ObjectKind::Table(_) => gtk::AccessibleRole::Table,
            ObjectKind::Group(_) | ObjectKind::TextBox(_) => gtk::AccessibleRole::Group,
            _ => gtk::AccessibleRole::Img,
        };
        let id = holder.unwrap_or(placed.object.id);
        let held = holder.or(placed.object.locked.then_some(id));
        let children = placed.children.iter().map(|o| (o, held));
        let inline = placed.inline.iter().map(|o| (o, Some(id)));
        Some(CanvasObject {
            id,
            role,
            name,
            description,
            place,
            members: children
                .chain(inline)
                .filter_map(|(member, holder)| self.canvas_object(page, member, holder, room))
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use desk_model::{Document, Frame, Story, Wrap};
    use gtk::gdk;
    use gtk::prelude::*;

    use super::*;
    use crate::editing::NewShape;

    /// Every object on a page, on a sheet and on a slide.
    fn on_each_surface(test: fn(&TextEditor)) {
        crate::with_gtk(move || {
            for document in [
                Document::new_word_processing(),
                Document::new_page_layout(),
                Document::new_spreadsheet("Sheet", "Table"),
                Document::new_presentation(),
            ] {
                let editor = TextEditor::new(&crate::DocumentView::new(), document);
                // A sheet starts with a table.
                let ids = editor.document().objects().iter().map(|o| o.id).collect();
                editor.select_objects(ids);
                editor.delete_objects();
                test(&editor);
            }
        });
    }

    fn square(editor: &TextEditor, x: f64) -> NodeId {
        editor.insert_shape(NewShape::Rectangle);
        let frame = Frame::from_pt(x, 60.0, 40.0, 30.0);
        editor.set_object("Place", |o| o.frame = frame);
        editor.selected_objects()[0]
    }

    /// AC-1 to AC-4 of docs/specs/SF-69-accessibility.md (GNM-04, W163,
    /// T185, S185).
    #[test]
    fn sf_69_the_tree_has_each_object_with_its_role_name_and_place() {
        on_each_surface(|editor| {
            let [a, b] = [80.0, 160.0].map(|x| square(editor, x));
            editor.set_object("Description", |o| {
                o.picture.description = Some("A red square".into());
            });
            editor.select_objects(vec![a, b]);
            editor.group_objects();
            let group = editor.selected_objects()[0];
            editor.insert_shape(NewShape::TextBox);
            editor.replace_selection("Typing", "Hello");
            let Some(Story::TextBox(text_box)) = editor.story() else {
                panic!("the new text box is not being edited");
            };
            editor.insert_table();
            let objects = editor.objects_of(&[0]);
            let said: Vec<_> = objects
                .iter()
                .map(|o| (o.role, &*o.name, &*o.description))
                .collect();
            use gtk::AccessibleRole as Role;
            assert_eq!(said[0], (Role::Group, "Group", ""));
            assert_eq!(said[1], (Role::Group, "Text Box", "Hello"));
            assert_eq!(said[2].0, Role::Table);
            assert!(said[2].1.starts_with("Table"), "{said:?}");
            assert!(said[2].2.contains("rows, "), "{said:?}");
            assert_eq!((objects[0].id, objects[1].id), (group, text_box));
            // The members of the group are inside it, where they show.
            let members = &objects[0].members;
            assert_eq!(members.iter().map(|m| m.id).collect::<Vec<_>>(), [a, b]);
            assert_eq!(members[1].description, "A red square");
            let scale = editor.view.scale();
            let apart = members[1].place.0 - members[0].place.0;
            assert!((apart - 80.0 * scale).abs() < 0.01);
            assert!((members[0].place.2 - 40.0 * scale).abs() < 1.5);
            // Only the pages asked for are there.
            assert!(editor.objects_of(&[1]).is_empty());
        });
    }

    /// AC-5.
    #[test]
    fn sf_69_the_tree_selects_an_object_from_anywhere() {
        on_each_surface(|editor| {
            let [a, b] = [80.0, 160.0].map(|x| square(editor, x));
            editor.insert_shape(NewShape::TextBox);
            editor.choose_object(a);
            assert_eq!((editor.selected_objects(), editor.story()), (vec![a], None));
            editor.select_objects(vec![a, b]);
            editor.group_objects();
            let group = editor.selected_objects()[0];
            editor.choose_object(b);
            assert_eq!(editor.selected_objects(), [b]);
            // A locked group is not entered: its members select it.
            let members = || editor.objects_of(&[0])[0].members.clone();
            assert_eq!(members()[1].id, b);
            editor.select_objects(vec![group]);
            editor.set_move_with_text(false);
            editor.lock_objects(true);
            assert_eq!(members()[1].id, group);
            editor.lock_objects(false);
            // One behind the text is selected only as a press selects it,
            // and one gone never.
            editor.set_object("Behind", |o| o.wrap = Wrap::Behind);
            editor.select_objects(Vec::new());
            editor.choose_object(group);
            assert!(editor.selected_objects().is_empty());
            editor.select_objects(vec![group]);
            editor.delete_objects();
            editor.choose_object(b);
            assert!(editor.selected_objects().is_empty());
        });
    }

    #[test]
    fn sf_69_a_page_with_too_many_objects_has_the_first_ones_in_the_tree() {
        on_each_surface(|editor| {
            square(editor, 80.0);
            for _ in 0..10 {
                editor.select_all_objects();
                editor.duplicate_objects();
            }
            assert_eq!(editor.document().objects().len(), 1_024);
            assert_eq!(editor.objects_of(&[0]).len(), MOST);
        });
    }

    /// AC-6 and AC-7.
    #[test]
    fn sf_69_the_keyboard_reaches_every_object() {
        on_each_surface(|editor| {
            let none = gdk::ModifierType::empty();
            let key = |key| editor.object_key(key, none);
            // Nothing to go to: the key is not used here.
            editor.go_to_next_object();
            assert!(!key(gdk::Key::Tab) && editor.selected_objects().is_empty());
            let [a, b, c] = [80.0, 160.0, 240.0].map(|x| square(editor, x));
            editor.select_objects(Vec::new());
            editor.go_to_next_object();
            assert_eq!(editor.selected_objects(), [a]);
            editor.go_to_next_object();
            assert_eq!(editor.selected_objects(), [b]);

            // Tab does it where the page has no text and is no sheet.
            editor.select_objects(Vec::new());
            let has_text = !editor.is_page_layout();
            let tab = !has_text && !editor.is_spreadsheet();
            assert_eq!(key(gdk::Key::Tab), tab);
            assert_eq!(
                editor.selected_objects(),
                if tab { vec![a] } else { vec![] }
            );
            editor.select_objects(Vec::new());
            assert_eq!(key(gdk::Key::ISO_Left_Tab), tab);
            assert_eq!(
                editor.selected_objects(),
                if tab { vec![c] } else { vec![] }
            );

            // Return goes into a group, and Ctrl+Return out of it.
            editor.select_objects(vec![a, b]);
            editor.group_objects();
            let group = editor.selected_objects();
            assert!(key(gdk::Key::Return));
            assert_eq!(editor.selected_objects(), [a]);
            // Tab goes to the next one of the group, or where the page has
            // text into that of the object, which the command goes on from
            // (B-169 AC-6).
            assert!(key(gdk::Key::Tab));
            if has_text {
                assert_eq!(editor.story(), Some(Story::TextBox(a)));
                editor.go_to_next_object();
            }
            assert_eq!((editor.selected_objects(), editor.story()), (vec![b], None));
            editor.object_key(gdk::Key::Return, gdk::ModifierType::CONTROL_MASK);
            assert_eq!(editor.selected_objects(), group);

            // From the text of a box, the object after the box, which is on
            // top of the others.
            editor.insert_shape(NewShape::TextBox);
            assert!(editor.story().is_some());
            editor.go_to_next_object();
            assert_eq!((editor.selected_objects(), editor.story()), (group, None));
        });
    }

    #[test]
    fn sf_69_an_object_that_did_not_change_keeps_its_node() {
        crate::with_gtk(|| {
            let layer = CanvasObjects::default();
            let object = |id, x| CanvasObject {
                id: NodeId::new(id).unwrap(),
                role: gtk::AccessibleRole::Img,
                name: "Shape".into(),
                description: String::new(),
                place: (x, 0.0, 10.0, 10.0),
                members: Vec::new(),
            };
            let nodes = || -> Vec<gtk::Widget> {
                let first = layer.widget().first_child();
                std::iter::successors(first, |w| w.next_sibling()).collect()
            };
            let chosen = Rc::new(Cell::new(None));
            let choose = {
                let chosen = chosen.clone();
                move |id| chosen.set(Some(id))
            };
            layer.show(vec![object(1, 0.0), object(2, 20.0)], choose.clone());
            let before = nodes();
            layer.show(vec![object(2, 20.0), object(1, 5.0)], choose);
            let after = nodes();
            assert_eq!(after.len(), 2);
            assert!(after[0] == before[1] && after[1] != before[0]);
            after[1].activate_action("object.select", None).unwrap();
            assert_eq!(chosen.get(), NodeId::new(1));
        });
    }
}
