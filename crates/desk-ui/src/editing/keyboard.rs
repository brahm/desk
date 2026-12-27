// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The keys and the input methods (TXT-03, TXT-04, W065).

use desk_layout::DocumentLayout;
use desk_model::{LINE_BREAK, Story};
use gtk::prelude::*;
use gtk::{gdk, glib};

use crate::text_nav::{self, Spot};

use super::{BreakKind, TextEditor};

/// The arrow key that does on the page laid out what an arrow does on the
/// paper of vertical text, which is that page turned a quarter turn
/// clockwise (W071).
fn vertical_arrow(key: gdk::Key) -> gdk::Key {
    match key {
        gdk::Key::Down => gdk::Key::Right,
        gdk::Key::KP_Down => gdk::Key::KP_Right,
        gdk::Key::Up => gdk::Key::Left,
        gdk::Key::KP_Up => gdk::Key::KP_Left,
        gdk::Key::Left => gdk::Key::Down,
        gdk::Key::KP_Left => gdk::Key::KP_Down,
        gdk::Key::Right => gdk::Key::Up,
        gdk::Key::KP_Right => gdk::Key::KP_Up,
        key => key,
    }
}

/// Whether the paragraph at a spot of the body reads from right to left
/// (W071).
fn rtl_at(document: &desk_model::Document, spot: Spot) -> bool {
    document.body().get(spot.paragraph).is_some_and(|p| {
        document
            .styles()
            .resolve_paragraph(p.style(), p.attrs())
            .direction
            .is_rtl()
    })
}

/// The space that keeps two words on one line.
pub(super) const NONBREAKING_SPACE: &str = "\u{a0}";

/// Whether a key types it: Ctrl+Shift+Space, as in LibreOffice, for the
/// Option-Space of macOS, since Alt+Space is the menu of the window in
/// GNOME (TXT-08).
pub(super) fn is_nonbreaking_space(key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
    let held = modifiers & gtk::accelerator_get_default_mod_mask();
    key == gdk::Key::space
        && held == gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK
}

impl TextEditor {
    pub(super) fn handle_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        if is_nonbreaking_space(key, modifiers) {
            self.type_text(NONBREAKING_SPACE);
            return true;
        }
        // A sheet has no text of its own: with nothing selected the key is
        // for the window, so that Tab leaves the sheet.
        if self.is_spreadsheet() && self.story().is_none() {
            return false;
        }
        let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
        let control = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
        let (document, layout, selection) = {
            let state = self.state.borrow();
            (
                state.editor.snapshot(),
                state.layout.clone(),
                state.selection,
            )
        };
        let focus = selection.focus;
        let (start, end) = selection.ordered();
        // Without Shift, an arrow first collapses a selection to its side.
        let collapse = |forward: bool| {
            (!shift && !selection.is_empty()).then_some(if forward { end } else { start })
        };
        let alt = modifiers.contains(gdk::ModifierType::ALT_MASK);
        // In vertical text, Down and Up go along the line, which the page
        // laid out has across, and Left goes to the next line (W071).
        let key = if layout.setup.turns_text() || self.types_downwards() {
            vertical_arrow(key)
        } else {
            key
        };
        match key {
            // In a list, Alt+Shift+Right and Alt+Shift+Left change the
            // level of the item alone, as Option-Tab does in Pages:
            // Alt+Tab belongs to GNOME (LST-02).
            gdk::Key::Right | gdk::Key::KP_Right | gdk::Key::Left | gdk::Key::KP_Left
                if alt
                    && shift
                    && !control
                    && self.change_list_level(
                        // Toward the text: from right to left, Left goes
                        // deeper (W071).
                        if matches!(key, gdk::Key::Left | gdk::Key::KP_Left)
                            != rtl_at(&document, focus)
                        {
                            -1
                        } else {
                            1
                        },
                        false,
                    ) => {}
            gdk::Key::Left | gdk::Key::KP_Left | gdk::Key::Right | gdk::Key::KP_Right => {
                // The arrows go the way the paragraph reads: from right to
                // left, Left goes on through the text (W071).
                let right = matches!(key, gdk::Key::Right | gdk::Key::KP_Right);
                let forward = right != rtl_at(&document, focus);
                let spot = collapse(forward).unwrap_or_else(|| {
                    if control {
                        text_nav::move_word(&document, focus, forward)
                    } else {
                        text_nav::move_char(&document, focus, forward)
                    }
                });
                self.move_to(spot, shift, false);
            }
            gdk::Key::Up | gdk::Key::KP_Up | gdk::Key::Down | gdk::Key::KP_Down => {
                let down = matches!(key, gdk::Key::Down | gdk::Key::KP_Down);
                // Alt, as Option in Pages, goes to the edge of the
                // paragraph too (TXT-03).
                if control || modifiers.contains(gdk::ModifierType::ALT_MASK) {
                    self.move_to(
                        text_nav::paragraph_edge(&document, focus, down),
                        shift,
                        false,
                    );
                } else {
                    let goal = self.goal_for(&layout, focus);
                    let spot = text_nav::move_line(&layout, focus, goal, down, 1);
                    self.move_to(spot, shift, true);
                    self.state.borrow_mut().goal = Some(goal);
                }
            }
            gdk::Key::Page_Up
            | gdk::Key::Page_Down
            | gdk::Key::KP_Page_Up
            | gdk::Key::KP_Page_Down => {
                let down = matches!(key, gdk::Key::Page_Down | gdk::Key::KP_Page_Down);
                let goal = self.goal_for(&layout, focus);
                // About a screenful of lines of the size of this one.
                let lines = text_nav::caret(&layout, focus).map_or(20, |c| {
                    let height =
                        c.length().max(1.0) * self.view.zoom() * crate::geometry::PIXELS_PER_POINT;
                    ((self.view.widget().height() as f64 / height) as usize).max(1)
                });
                let spot = text_nav::move_line(&layout, focus, goal, down, lines);
                self.move_to(spot, shift, true);
                self.state.borrow_mut().goal = Some(goal);
            }
            gdk::Key::Home | gdk::Key::KP_Home => {
                let spot = if control {
                    text_nav::document_edge(&document, false)
                } else {
                    text_nav::line_edge(&layout, focus, false)
                };
                self.move_to(spot, shift, false);
            }
            gdk::Key::End | gdk::Key::KP_End => {
                let spot = if control {
                    text_nav::document_edge(&document, true)
                } else {
                    text_nav::line_edge(&layout, focus, true)
                };
                self.move_to(spot, shift, false);
            }
            gdk::Key::BackSpace => self.delete(false, control),
            gdk::Key::Delete | gdk::Key::KP_Delete => {
                if shift && !selection.is_empty() {
                    self.cut();
                } else {
                    self.delete(true, control);
                }
            }
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter => {
                if shift {
                    // A line break inside the paragraph.
                    self.replace_selection("Typing", &LINE_BREAK.to_string());
                } else if control && self.story().is_none() && !self.is_page_layout() {
                    // A page break, as Cmd-Return in Pages. It is no
                    // accelerator, as Ctrl+Return leaves the text of a box
                    // and ends a comment.
                    self.insert_break(BreakKind::Page);
                } else {
                    self.split();
                }
            }
            gdk::Key::Tab | gdk::Key::ISO_Left_Tab if !control => {
                // In a list, Tab and Shift-Tab change the level of the
                // item and the items under it (LST-02).
                let by = if shift { -1 } else { 1 };
                if !self.change_list_level(by, true) {
                    self.replace_selection("Typing", "\t");
                }
            }
            // While text is written, Ctrl+[ and Ctrl+] change its indent as
            // Cmd-[ and Cmd-] do in iWork. With an object selected they
            // are Send Backward and Bring Forward, which are off here and
            // leave the keys to the text (FMT-18).
            gdk::Key::bracketleft | gdk::Key::bracketright
                if control && !alt && !self.has_selected_objects() =>
            {
                let out = key == gdk::Key::bracketleft;
                if !out || self.can_outdent() {
                    self.indent(out);
                }
            }
            gdk::Key::Insert if shift => self.paste(),
            gdk::Key::Insert if control => self.copy(),
            _ => return false,
        }
        true
    }

    /// Types a text where the keyboard is, as a key or Special Characters
    /// gives it: in the selected cell (TAB-18), or in the text with the
    /// cursor. Objects selected take none.
    pub(super) fn type_text(&self, text: &str) {
        if !self.type_in_cell(text) && !self.has_selected_objects() {
            self.type_in_text(text);
        }
    }

    fn goal_for(&self, layout: &DocumentLayout, focus: Spot) -> f64 {
        self.state
            .borrow()
            .goal
            .or_else(|| text_nav::along(layout, focus))
            .unwrap_or(0.0)
    }

    pub(super) fn connect_keyboard(&self) {
        let keys = gtk::EventControllerKey::new();
        keys.set_im_context(Some(&self.im));
        let weak = self.downgrade();
        keys.connect_key_pressed(move |keys, key, _, modifiers| {
            let Some(this) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            // Since GTK 4.20 the input method of Wayland leaves dead keys
            // and Compose to an input method of the compositor. Without
            // one, as in KDE Plasma by default, they reach this handler
            // and the accent was lost: "não" came out "nao". They start a
            // sequence of the context that GTK used for them before.
            if crate::compose::is_compose_key(key)
                && keys
                    .current_event()
                    .is_some_and(|event| this.compose.filter_keypress(&event))
            {
                this.state.borrow_mut().composing = true;
                return glib::Propagation::Stop;
            }
            // Esc takes the cursor from a header, footer or note back to
            // the body.
            if this.bar_key(key)
                || (key == gdk::Key::Escape && this.finish_chart_references())
                || this.drawing_key(key)
                || this.pen_key(key)
                || this.frame_drawing_key(key)
                || this.points_key(key, modifiers)
                || this.mask_key(key, modifiers)
                || this.placing_key(key, modifiers)
            {
                return glib::Propagation::Stop;
            }
            if matches!(
                key,
                gdk::Key::Escape | gdk::Key::Return | gdk::Key::KP_Enter
            ) && this.instant_alpha_on()
            {
                this.stop_instant_alpha();
                return glib::Propagation::Stop;
            }
            if this.cell_text_key(key, modifiers) {
                return glib::Propagation::Stop;
            }
            // Ctrl+Return leaves the text of a box too, as Command does it
            // in iWork (B-124 AC-14).
            let leaves = key == gdk::Key::Escape
                || (matches!(key, gdk::Key::Return | gdk::Key::KP_Enter)
                    && modifiers.contains(gdk::ModifierType::CONTROL_MASK)
                    && matches!(this.story(), Some(Story::TextBox(_))));
            if leaves && this.story().is_some() {
                let story = this.story();
                this.leave_story(None);
                // The box is then selected, as in Pages, which a press
                // moves (OBJ-13, INT-04).
                if let Some(Story::TextBox(head)) = story {
                    this.select_objects(vec![head]);
                }
                return glib::Propagation::Stop;
            }
            // The keys that edit, in a locked document, only ring the
            // bell (W027); typing does in the input method.
            if matches!(
                key,
                gdk::Key::BackSpace
                    | gdk::Key::Delete
                    | gdk::Key::KP_Delete
                    | gdk::Key::Return
                    | gdk::Key::KP_Enter
                    | gdk::Key::ISO_Enter
            ) && this.refuse_if_locked()
            {
                return glib::Propagation::Stop;
            }
            // A sheet has no pages to turn: these keys scroll it.
            if this.is_spreadsheet()
                && matches!(
                    key,
                    gdk::Key::Page_Up
                        | gdk::Key::KP_Page_Up
                        | gdk::Key::Page_Down
                        | gdk::Key::KP_Page_Down
                        | gdk::Key::Home
                        | gdk::Key::KP_Home
                        | gdk::Key::End
                        | gdk::Key::KP_End
                )
            {
                return glib::Propagation::Proceed;
            }
            if this.table_key(key, modifiers)
                || this.page_key(key, modifiers)
                || this.object_key(key, modifiers)
                || this.handle_key(key, modifiers)
            {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        self.attach(keys);

        // The keys of a sequence begun above go to it before the input
        // method, which would type the letter without its accent.
        let sequence = gtk::EventControllerKey::new();
        sequence.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = self.downgrade();
        sequence.connect_key_pressed(move |sequence, _, _, _| {
            let Some(this) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let composing = this.state.borrow().composing;
            if composing
                && sequence
                    .current_event()
                    .is_some_and(|event| this.compose.filter_keypress(&event))
            {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        self.attach(sequence);

        let focus = gtk::EventControllerFocus::new();
        let weak = self.downgrade();
        focus.connect_enter(move |_| {
            if let Some(this) = weak.upgrade() {
                this.im.focus_in();
                this.view.area().queue_draw();
            }
        });
        let weak = self.downgrade();
        focus.connect_leave(move |_| {
            if let Some(this) = weak.upgrade() {
                this.im.focus_out();
                this.compose.reset();
                this.view.area().queue_draw();
            }
        });
        self.attach(focus);
    }

    pub(super) fn connect_input_method(&self) {
        // A sequence ends when it gives its letter, or when it is dropped;
        // before the letter is typed, which moves the cursor.
        let weak = self.downgrade();
        let ended = move || {
            if let Some(this) = weak.upgrade() {
                this.state.borrow_mut().composing = false;
            }
        };
        let end = ended.clone();
        self.compose.connect_commit(move |_, _| end());
        self.compose.connect_preedit_end(move |_| ended());
        for context in [
            self.im.upcast_ref::<gtk::IMContext>(),
            self.compose.upcast_ref(),
        ] {
            self.connect_context(context);
        }
    }

    fn connect_context(&self, im: &gtk::IMContext) {
        im.set_client_widget(Some(self.view.area()));
        let weak = self.downgrade();
        im.connect_commit(move |_, text| {
            let Some(this) = weak.upgrade() else {
                return Default::default();
            };
            this.view.set_preedit("");
            this.type_text(text);
        });
        let weak = self.downgrade();
        im.connect_preedit_changed(move |im| {
            let Some(this) = weak.upgrade() else {
                return Default::default();
            };
            let (text, _, _) = im.preedit_string();
            this.view.set_preedit(&text);
        });
        let weak = self.downgrade();
        im.connect_preedit_end(move |_| {
            if let Some(this) = weak.upgrade() {
                this.view.set_preedit("");
            }
        });
    }
}
