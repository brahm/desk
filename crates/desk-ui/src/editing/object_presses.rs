// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a press on an object does, and the pointer over it (OBJ-21).

use desk_layout::PlacedObject;
use desk_model::{Anchor, NodeId, Object, ObjectKind, Story};
use gtk::gdk;

use super::TextEditor;
use super::clicks::Click;
use super::handles::{handle_pointer, handles, turns_by};
use super::object_drags::DragKind;
use super::objects::{PRESSED_ON, REACH, find, on_text, pressed};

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

impl TextEditor {
    /// The pointer for a point of the area, by what a press there does,
    /// as `press_object` decides it: the hand of links over the badge of an
    /// object with a link; the arrow over the arrows of a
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
        if self.link_badge_at(x, y).is_some() {
            return Some("pointer");
        }
        let (page, px, py) = self.view.page_at(x, y)?;
        let (px, py) = (px as f32, py as f32);
        if self.gallery_step_at(page, px, py).is_some()
            || self.gallery_add_at(page, px, py).is_some()
            || self.on_media_button(page, px, py)
        {
            return Some("default");
        }
        if self.model_turn_at(page, px, py).is_some()
            || self.on_scene_handle(page, (px, py))
            || self.control_at(page, px, py).is_some()
        {
            return Some("grab");
        }
        if self.in_typed_cell(page, px, py) {
            return Some("text");
        }
        if let Some(part) = self.bar_at(page, px, py) {
            return Some(Self::bar_pointer(part));
        }
        let cells = self.shown_cells().is_some();
        let reach = (REACH / self.view.scale()) as f32;
        let screen = self.screen_view();
        let state = self.state.borrow();
        let in_text = |placed: &PlacedObject| placed.object.anchor == Anchor::InText;
        if state.story.is_none() && !cells {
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
        let typed = state.typed_cell().map(|visit| visit.cells().id);
        let alone = state.objects == [id] || typed == Some(id);
        if !placed.object.locked {
            let (cx, cy) = placed.to_frame(px, py);
            if let Some(controls) = placed.chart.as_ref().and_then(|c| c.drawing.controls)
                && (controls.press(cx, cy).is_some() || controls.on_slider(cx, cy))
            {
                return Some("default");
            }
            if alone
                && super::tables::shows_cells(&placed)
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
        self.close_name(true);
        // A press outside the cell being edited leaves it.
        if self.types_in_cell() {
            if self.in_typed_cell(page, px, py) {
                return false;
            }
            self.close_cell_editor(true);
        }
        if self.formula_open() {
            let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
            if self.press_for_formula(page, px, py, shift) {
                return true;
            }
            self.close_cell_editor(true);
        }
        if self.press_for_rule(page, px, py) {
            return true;
        }
        if self.press_for_references(page, px, py, presses) {
            return true;
        }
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
        if presses == 1 && !shift && !control && self.press_scene_handle(page, (px, py)) {
            return true;
        }
        if presses == 1 && !shift && !control && self.press_shape_control(page, px, py) {
            return true;
        }
        if self.press_bar((page, px, py), presses, (shift, control)) {
            return true;
        }
        let cells = self.shown_cells().is_some();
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
        // A click in the text box being edited is a click in its text.
        let head = Self::main_document(&self.state.borrow()).text_box_head(id);
        if self.story() == Some(Story::TextBox(head)) {
            return false;
        }
        // A double click on a group selects the object under it.
        let inside = self.in_group(id);
        if inside && presses > 1 && self.selected_objects() != [id] {
            self.select_objects(vec![id]);
            return true;
        }
        // A click on a selected table selects its cells (TAB-05), and a
        // double click on a chart edits its data (GRF-02).
        if self.press_table(id, page, px, py, presses, (shift, control)) {
            return true;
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
        let again = !shift && !control && selected == [id];
        let click = match object.kind {
            _ if !again => None,
            ObjectKind::Media(_) => Some(Click::Media(id)),
            ObjectKind::Chart(_) if !object.locked => {
                Some(Click::Chart(self.element_at(id, px, py)))
            }
            _ => None,
        };
        self.state.borrow_mut().click = click;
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
        if matches!(click, Some(Click::Chart(_)))
            && (self.start_slice_drag(id, page, (px, py))
                || self.start_legend_drag(id, page, (px, py)))
        {
            return true;
        }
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
    pub(crate) fn edit_text_box(&self, id: NodeId, page: usize, at: Option<(f64, f64)>) {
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
}

#[cfg(test)]
mod tests {
    use super::super::object_inserts::NewShape;

    use super::*;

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
