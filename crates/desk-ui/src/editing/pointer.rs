// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The pointer: presses, drags, and what it shows over the text (TXT-03).

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};

use crate::text_nav::{self, Selection, Spot};

use super::{TextEditor, cell_drag, link_at, pointers};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Unit {
    Character,
    Word,
    Paragraph,
}

impl TextEditor {
    pub(super) fn spot_at(&self, x: f64, y: f64) -> Option<Spot> {
        let (page, px, py) = self.view.page_at(x, y)?;
        text_nav::hit(&self.state.borrow().layout, page, px, py)
    }

    /// The selection that a click selects: a cursor, a word or a paragraph.
    pub(super) fn unit_at(&self, spot: Spot, unit: Unit) -> Selection {
        let document = self.state.borrow().editor.snapshot();
        match unit {
            Unit::Character => Selection::cursor(spot),
            Unit::Word => text_nav::word_at(&document, spot),
            Unit::Paragraph => text_nav::paragraph_at(&document, spot),
        }
    }

    /// Extends a selection that started as `from` to cover `spot`, by
    /// whole units.
    pub(super) fn extend(&self, from: Selection, spot: Spot) {
        let unit = self.state.borrow().unit;
        let (from_start, from_end) = from.ordered();
        let here = self.unit_at(spot, unit);
        let (here_start, here_end) = here.ordered();
        let selection = if spot < from_start {
            Selection {
                anchor: from_end,
                focus: here_start,
            }
        } else {
            Selection {
                anchor: from_start,
                focus: here_end.max(from_end),
            }
        };
        self.select(selection);
    }

    pub(super) fn connect_pointer(&self) {
        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_PRIMARY)
            .build();
        let weak = self.downgrade();
        click.connect_pressed(move |gesture, presses, x, y| {
            let Some(this) = weak.upgrade() else {
                return Default::default();
            };
            this.view.area().grab_focus();
            this.view.hold(Some((x, y)));
            // While Instant Alpha is on, a click on the picture takes out
            // the color under it (OBJ-06).
            if this.press_alpha(x, y)
                || this.press_drawing(x, y)
                || this.press_pen(presses, x, y)
                || this.press_frame_drawing(x, y)
                || this.press_mask(presses, x, y)
                || this.press_placing(presses, x, y)
                || (this.editing_points()
                    && this.press_points(presses, x, y, gesture.current_event_state()))
            {
                this.state.borrow_mut().drag_from = None;
                return;
            }
            // A click on an object selects it, or on a handle of one
            // starts resizing it (OBJ-33).
            if (presses == 1 && this.press_link_badge(x, y))
                || this.press_thread(x, y)
                || this.press_object(presses, x, y, gesture.current_event_state())
            {
                this.state.borrow_mut().drag_from = None;
                return;
            }
            // A click on the mark of a comment in the margin selects its
            // text and shows its bubble (W149).
            if presses == 1 && this.press_comment_mark(x, y) {
                this.state.borrow_mut().drag_from = None;
                return;
            }
            // A click in a header, footer or note puts the cursor there,
            // and a click in the body takes it back (EST-12, EST-13).
            if !gesture
                .current_event_state()
                .contains(gdk::ModifierType::SHIFT_MASK)
            {
                this.press_story(x, y);
            }
            let Some(spot) = this.spot_at(x, y) else {
                return;
            };
            // A double click on the mark of a note goes to the note, and
            // on the mark at the start of the note back to the body.
            if presses == 2 && this.double_click_mark(spot) {
                let mut state = this.state.borrow_mut();
                state.drag_from = None;
                return;
            }
            let modifiers = gesture.current_event_state();
            let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
            let control = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
            {
                // Ctrl and a click start another range, and keep what was
                // selected (TXT-03).
                let mut state = this.state.borrow_mut();
                state.adding = control && !shift;
                if state.adding {
                    let current = state.selection;
                    if !current.is_empty() && !state.others.contains(&current) {
                        state.others.push(current);
                    }
                }
            }
            // A press on the label of a list item selects the item, and a
            // drag of it moves the item to another level (LST-02).
            if presses == 1 && !shift && !control && this.press_list_label(x, y) {
                return;
            }
            // A click on a link follows it, unless the document's links
            // are inactive (EST-25).
            if presses == 1
                && !shift
                && !control
                && (this.click_toc_entry(spot) || this.follow_link(spot))
            {
                let mut state = this.state.borrow_mut();
                state.adding = false;
                state.drag_from = None;
                return;
            }
            let unit = match presses {
                1 => Unit::Character,
                2 => Unit::Word,
                _ => Unit::Paragraph,
            };
            this.state.borrow_mut().unit = unit;
            this.state.borrow_mut().typing = false;
            if shift && presses == 1 {
                // Shift and a click extend the selection (TXT-03).
                let anchor = this.selection().anchor;
                this.select(Selection {
                    anchor,
                    focus: spot,
                });
                this.state.borrow_mut().drag_from = Some(Selection::cursor(anchor));
            } else {
                let selection = this.unit_at(spot, unit);
                this.select(selection);
                this.state.borrow_mut().drag_from = Some(selection);
            }
        });
        let weak = self.downgrade();
        click.connect_released(move |_, _, _, _| {
            if let Some(this) = weak.upgrade() {
                this.state.borrow_mut().adding = false;
            }
        });
        self.attach(click);

        let drag = gtk::GestureDrag::builder()
            .button(gdk::BUTTON_PRIMARY)
            .build();
        let weak = self.downgrade();
        drag.connect_drag_update(move |gesture, dx, dy| {
            let Some(this) = weak.upgrade() else {
                return Default::default();
            };
            let Some((x, y)) = gesture.start_point() else {
                return;
            };
            this.show_grabbing();
            let state = gesture.current_event_state();
            let copying = cell_drag::copying(state);
            let outward = state.contains(gdk::ModifierType::ALT_MASK);
            if this.drag_for_formula(x + dx, y + dy)
                || this.drag_for_references(x + dx, y + dy)
                || this.drag_bar(x + dx, y + dy, copying)
                || this.drag_cells(dx, dy, copying)
                || this.sweep_cells((x, y), (dx, dy))
                || this.drag_slider(x + dx, y + dy)
                || this.drag_model(x + dx, y + dy)
                || this.drag_scene(x + dx, y + dy)
                || this.drag_shape_control(x + dx, y + dy)
                || this.drag_alpha(dx, dy)
                || this.drag_drawing(dx, dy)
                || this.drag_pen(dx, dy)
                || this.drag_frame_drawing(x + dx, y + dy, outward)
                || this.drag_points(x + dx, y + dy)
                || this.drag_mask(x + dx, y + dy, gesture.current_event_state())
                || this.drag_placing(x + dx, y + dy)
                || this.drag_connection(x + dx, y + dy)
            {
                return;
            }
            if this.drag_guide(x + dx, y + dy) {
                this.state.borrow_mut().drag_from = None;
                return;
            }
            if this.drag_marquee(x + dx, y + dy, outward) {
                this.state.borrow_mut().drag_from = None;
                return;
            }
            if this.holds_click((dx, dy)) {
                return;
            }
            if this.drag_slices(x + dx, y + dy) || this.drag_legend(x + dx, y + dy) {
                return;
            }
            if this.dragging_objects() {
                this.drag_objects(x + dx, y + dy, gesture.current_event_state());
                return;
            }
            let item_drag = this.state.borrow().item_drag;
            if let Some(drag) = item_drag {
                this.drag_list_item(drag, x + dx, y + dy);
                return;
            }
            let Some(from) = this.state.borrow().drag_from else {
                return;
            };
            if let Some(spot) = this.spot_at(x + dx, y + dy) {
                this.extend(from, spot);
            }
        });
        let weak = self.downgrade();
        drag.connect_drag_end(move |gesture, dx, dy| {
            let Some(this) = weak.upgrade() else {
                return Default::default();
            };
            if let Some((x, y)) = gesture.start_point() {
                let copying = cell_drag::copying(gesture.current_event_state());
                this.end_cell_drag(x + dx, y + dy, copying);
            }
            this.state.borrow_mut().cell_sweep = None;
            this.end_formula_drag();
            this.end_references_drag();
            this.end_bar_drag();
            this.end_object_drag();
            this.end_slice_drag();
            this.end_legend_drag();
            this.end_click();
            this.end_slider_drag();
            this.end_model_drag();
            this.end_scene_drag();
            this.end_control_drag();
            this.end_marquee();
            this.end_guide_drag();
            this.end_alpha_drag();
            this.end_pen_drag();
            this.end_frame_drawing();
            this.end_drawing_drag();
            this.end_points_drag();
            this.end_mask_drag();
            this.end_placing_drag();
            this.end_connection_drag();
            this.view.hold(None);
            this.end_item_drag();
            {
                let mut state = this.state.borrow_mut();
                state.drag_from = None;
                state.adding = false;
            }
            // The pointer of what a press does where the drag ended.
            if let Some((x, y)) = gesture.start_point() {
                this.show_pointer(x + dx, y + dy, gesture.current_event_state());
            }
        });
        self.attach(drag);
    }

    /// Shows by the pointer what a press under it does, as GTK names its
    /// pointers: resize over a handle, move over a selected object, the
    /// hand over a link that a click follows, and the text pointer over
    /// text (OBJ-33). Drawing, the pen and Instant Alpha keep their cross.
    /// A drag keeps the pointer it started with, but for the closed hand
    /// of `show_grabbing`, until it ends.
    pub(super) fn follow_pointer(&self) {
        // Where the pointer last was, to show again what a press does
        // when the selection changes under it.
        let at = Rc::new(std::cell::Cell::new(None));
        let motion = gtk::EventControllerMotion::new();
        let weak = self.downgrade();
        let last = at.clone();
        motion.connect_motion(move |controller, x, y| {
            let Some(this) = weak.upgrade() else { return };
            let state = controller.current_event_state();
            let held = state.intersects(
                gdk::ModifierType::BUTTON1_MASK
                    | gdk::ModifierType::BUTTON2_MASK
                    | gdk::ModifierType::BUTTON3_MASK,
            );
            last.set((!held).then_some((x, y)));
            if !held {
                this.show_pointer(x, y, state);
            }
        });
        let last = at.clone();
        let weak = self.downgrade();
        motion.connect_leave(move |_| {
            last.set(None);
            if let Some(this) = weak.upgrade() {
                this.view.hover_bars(None);
                this.view.set_cross(None);
            }
        });
        self.attach(motion);
        // Ctrl makes a handle turn its object (B-112).
        let keys = gtk::EventControllerKey::new();
        let (weak, last) = (self.downgrade(), at.clone());
        let show = Rc::new(move |key, state, pressed| {
            if let (Some(this), Some((x, y))) = (weak.upgrade(), last.get())
                && let Some(state) = held_after(key, state, pressed)
                && !this.dragging_objects()
            {
                this.show_pointer(x, y, state);
            }
        });
        let pressed = show.clone();
        keys.connect_key_pressed(move |_, key, _, state| {
            pressed(key, state, true);
            glib::Propagation::Proceed
        });
        keys.connect_key_released(move |_, key, _, state| show(key, state, false));
        self.attach(keys);
        let weak = self.downgrade();
        self.connect_selection_changed(move || {
            if let (Some(this), Some((x, y))) = (weak.upgrade(), at.get()) {
                this.show_pointer(x, y, gdk::ModifierType::empty());
            }
        });
    }

    /// Shows the closed hand while something that was taken hold of is
    /// dragged: objects being moved, a control of a shape, the handle
    /// that turns a 3D object, or the label of a list item, as GNOME shows
    /// a drag. Selected cells show theirs (TAB-26).
    pub(super) fn show_grabbing(&self) {
        let grabbing = {
            let state = self.state.borrow();
            state.model_turn.is_some() || state.control_drag.is_some() || state.item_drag.is_some()
        } || self.moving_objects();
        let area = self.view.area();
        if grabbing && area.cursor().and_then(|c| c.name()).as_deref() != Some("grabbing") {
            area.set_cursor_from_name(Some("grabbing"));
        }
    }

    /// Sets the pointer for a point of the area: see `follow_pointer`.
    fn show_pointer(&self, x: f64, y: f64, state: gdk::ModifierType) {
        let crosses = self.drawing_on() || self.pen_on() || self.draws_frame();
        if crosses || self.instant_alpha_on() {
            return;
        }
        self.view.hover_bars(self.view.page_at(x, y));
        let alt = state.contains(gdk::ModifierType::ALT_MASK);
        self.view
            .set_cross(alt.then(|| self.cross_at(x, y)).flatten());
        pointers::show(self.view.area(), self.pointer_at(x, y, state));
    }

    /// The name of the pointer for a point of the area: see
    /// `follow_pointer`.
    pub(super) fn pointer_at(&self, x: f64, y: f64, state: gdk::ModifierType) -> &'static str {
        let turning = state.contains(gdk::ModifierType::CONTROL_MASK);
        if let Some(name) = self
            .points_pointer(x, y)
            .or_else(|| self.mask_pointer(x, y))
        {
            return name;
        }
        if let Some(name) = self.object_pointer(x, y, turning) {
            return if name == "cell" && self.active_cell_link(x, y).is_some() {
                "pointer"
            } else {
                name
            };
        }
        // As `follow_link` finds the link a click follows.
        let on_link = self.spot_at(x, y).is_some_and(|spot| {
            let state = self.state.borrow();
            let document = state.editor.document();
            !document.text_settings().links_inactive && link_at(document, spot).is_some()
        });
        if on_link { "pointer" } else { "text" }
    }

    /// Shows the whole address of a link while the pointer is over it, or
    /// the name of the sheet or the slide that it goes to, as
    /// a link opens with a click (decided by the owner in review RV,
    /// batch 5).
    pub(super) fn show_link_addresses(&self) {
        let area = self.view.area();
        area.set_has_tooltip(true);
        let weak = self.downgrade();
        let handler = area.connect_query_tooltip(move |_, x, y, keyboard, tooltip| {
            let Some(this) = weak.upgrade() else {
                return false;
            };
            if keyboard {
                return false;
            }
            let (x, y) = (f64::from(x), f64::from(y));
            let badge = this.link_badge_at(x, y).map(|(.., link)| link);
            if let Some(link) = badge.or_else(|| this.cell_link_under(x, y)) {
                let state = this.state.borrow();
                let words = super::links::link_words(Self::main_document(&state), &link);
                tooltip.set_text(Some(&words));
                return true;
            }
            let Some(spot) = this.spot_at(x, y) else {
                return false;
            };
            let link = {
                let state = this.state.borrow();
                // Over the link, not just after it.
                link_at(state.editor.document(), spot)
                    .filter(|(_, range)| range.contains(&spot.offset))
                    .map(|(link, _)| super::links::link_words(Self::main_document(&state), &link))
            };
            match link {
                Some(words) => {
                    tooltip.set_text(Some(&words));
                    true
                }
                None => false,
            }
        });
        self.state.borrow_mut().attached.handlers.push(handler);
    }
}

/// What is held down once a key goes down or up, as its event has the state of
/// before it; none for a key that changes no pointer.
fn held_after(key: gdk::Key, state: gdk::ModifierType, pressed: bool) -> Option<gdk::ModifierType> {
    let own = match key {
        gdk::Key::Alt_L | gdk::Key::Alt_R => gdk::ModifierType::ALT_MASK,
        gdk::Key::Control_L | gdk::Key::Control_R => gdk::ModifierType::CONTROL_MASK,
        gdk::Key::Shift_L | gdk::Key::Shift_R => gdk::ModifierType::SHIFT_MASK,
        _ => return None,
    };
    Some(if pressed { state | own } else { state - own })
}
