// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A press on an object that was selected: a click while the pointer stays, and
//! a drag of the object once it moves away.

use desk_model::NodeId;
use desk_model::chart::Element;
use gtk::prelude::WidgetExt;

use super::TextEditor;

/// What the press is on.
#[derive(Clone, Copy, Debug)]
pub(super) enum Click {
    /// A movie or a sound (B-124-media).
    Media(NodeId),
    /// A chart, and its part there.
    Chart(Option<Element>),
}

impl TextEditor {
    /// Whether the pointer has moved so little that the press is a click still,
    /// and drags nothing.
    pub(super) fn holds_click(&self, (dx, dy): (f64, f64)) -> bool {
        if self.state.borrow().click.is_none() {
            return false;
        }
        let dragged = (self.view.area()).drag_check_threshold(0, 0, dx as i32, dy as i32);
        if dragged {
            self.state.borrow_mut().click = None;
        }
        !dragged
    }

    /// Ends the click, if it is one still.
    pub(super) fn end_click(&self) {
        let click = self.state.borrow_mut().click.take();
        match click {
            Some(Click::Media(id)) => self.click_media(id),
            Some(Click::Chart(part)) => self.choose_elements(part.as_slice()),
            None => {}
        }
    }
}
