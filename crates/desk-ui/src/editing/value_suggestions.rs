// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The list of values of the column under a cell while it is typed in
//! (T076, T074-keys-of-cells AC-7 to AC-10).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use desk_model::table::CellText;
use gtk::gdk;
use gtk::prelude::*;

use super::TextEditor;
use super::cell_typing::{CellVisit, table_in};
use super::tables::cells_rect;
use crate::i18n::tr;
use crate::surface_comments::Layer;
use crate::text_nav;

/// The most values listed.
const MOST: usize = 8;
/// The space between the cell and the list, in pixels.
const GAP: f64 = 4.0;
/// The most letters of a value that show.
const LETTERS: i32 = 40;

/// The list, over the document.
pub(super) struct ValueSuggestions {
    layer: Layer,
    list: gtk::Box,
    values: RefCell<Vec<String>>,
    /// The one that Return puts in the cell.
    marked: Cell<Option<usize>>,
}

impl ValueSuggestions {
    /// The values listed, and the place of the one marked.
    #[cfg(test)]
    pub(super) fn listed(&self) -> (Vec<String>, Option<usize>) {
        (self.values.borrow().clone(), self.marked.get())
    }

    fn mark(&self, marked: Option<usize>) {
        self.marked.set(marked);
        let mut child = self.list.first_child();
        let mut at = 0;
        while let Some(button) = child {
            if Some(at) == marked {
                button.add_css_class("marked");
            } else {
                button.remove_css_class("marked");
            }
            child = button.next_sibling();
            at += 1;
        }
    }
}

impl TextEditor {
    /// The texts of the column that what is typed at the end of the cell being
    /// edited starts.
    fn values_to_suggest(&self) -> Vec<String> {
        let state = self.state.borrow();
        let Some(visit) = state.typed_cell() else {
            return Vec::new();
        };
        let document = state.editor.document();
        let end = text_nav::document_edge(document, true);
        if document.body().len() != 1
            || state.selection != super::Selection::cursor(end)
            || !crate::preferences::get().cell_suggestions
        {
            return Vec::new();
        }
        let typed = document.body().get(0).map(|p| p.text());
        let typed = typed.unwrap_or_default();
        let cells = visit.cells();
        let table = table_in(Self::main_document(&state), cells.id);
        let (row, col) = cells.focus;
        match table {
            Some(table) if visit.asks_for_values(&typed) => {
                table.suggestions(row, col, &typed, MOST)
            }
            _ => Vec::new(),
        }
    }

    /// Lists the values for what is being typed in a cell under it, or takes
    /// the list away.
    pub(super) fn suggest_values(&self) {
        let values = self.values_to_suggest();
        let list = self.state.borrow().value_suggestions.clone();
        if values.is_empty() {
            if let Some(list) = list {
                list.values.take();
                list.list.set_visible(false);
            }
            return;
        }
        let suggestions = list.unwrap_or_else(|| self.make_suggestions());
        if *suggestions.values.borrow() != values {
            while let Some(button) = suggestions.list.first_child() {
                suggestions.list.remove(&button);
            }
            for value in &values {
                suggestions.list.append(&self.value_button(value));
            }
            suggestions.marked.set(None);
            *suggestions.values.borrow_mut() = values;
        }
        self.place_suggestions(&suggestions);
    }

    fn make_suggestions(&self) -> Rc<ValueSuggestions> {
        let list = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["suggestions"])
            .accessible_role(gtk::AccessibleRole::List)
            .visible(false)
            .build();
        crate::formatting::labelled(&list, &tr("Values of the Column"));
        let suggestions = Rc::new(ValueSuggestions {
            layer: Layer::default(),
            list,
            values: RefCell::default(),
            marked: Cell::default(),
        });
        suggestions.layer.put(&suggestions.list, 0.0, 0.0);
        self.lay_over(suggestions.layer.clone());
        self.state.borrow_mut().value_suggestions = Some(suggestions.clone());
        suggestions
    }

    fn value_button(&self, value: &str) -> gtk::Button {
        let label = gtk::Label::builder()
            .label(value)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(LETTERS)
            .build();
        let button = gtk::Button::builder()
            .child(&label)
            .css_classes(["flat"])
            .focus_on_click(false)
            .can_focus(false)
            .build();
        let (weak, value) = (self.downgrade(), value.to_owned());
        button.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.take_value(&value);
            }
        });
        button
    }

    /// Puts the list under the cell, or over it with no room there.
    fn place_suggestions(&self, suggestions: &ValueSuggestions) {
        let at = {
            let state = self.state.borrow();
            let cells = state.typed_cell().map(CellVisit::cells);
            cells.and_then(|cells| cells_rect(&state.layout, cells))
        };
        let list = &suggestions.list;
        let place = at.and_then(|at| {
            let corner = self
                .view
                .to_area_rect(at.page, (at.x0, at.y0), (at.x1, at.y1));
            corner.filter(|_| self.view.pages_in_sight().contains(&at.page))
        });
        list.set_visible(place.is_some());
        let Some((x, y, _, h)) = place else {
            return;
        };
        let size = |side| f64::from(list.measure(side, -1).1);
        let (wide, tall) = (
            size(gtk::Orientation::Horizontal),
            size(gtk::Orientation::Vertical),
        );
        let (left, top, width, height) = self.view.sight();
        let under = y + h + GAP;
        let over = y - tall - GAP;
        let y = match under + tall <= top + height || over < top {
            true => under,
            false => over,
        };
        let x = x.min(left + width - wide - GAP).max(left + GAP);
        suggestions.layer.move_(list, x, y);
    }

    /// Answers a key for the list, while it shows: Tab and Down go to the next
    /// value and Shift+Tab and Up to the one before, as in Numbers, and Escape
    /// sends it away. Whether it took it.
    pub(super) fn value_key(&self, key: gdk::Key, shift: bool) -> bool {
        let list = self.state.borrow().value_suggestions.clone();
        let Some(suggestions) = list.filter(|list| !list.values.borrow().is_empty()) else {
            return false;
        };
        let count = suggestions.values.borrow().len();
        let back = match key {
            gdk::Key::Down | gdk::Key::KP_Down if !shift => false,
            gdk::Key::Up | gdk::Key::KP_Up if !shift => true,
            gdk::Key::Tab | gdk::Key::KP_Tab => shift,
            gdk::Key::ISO_Left_Tab => true,
            gdk::Key::Escape => {
                let typed = self.document_text();
                self.refuse_values(&typed);
                self.suggest_values();
                return true;
            }
            _ => return false,
        };
        let marked = match (suggestions.marked.get(), back) {
            (None, false) => 0,
            (None, true) => count - 1,
            (Some(at), false) => (at + 1) % count,
            (Some(at), true) => (at + count - 1) % count,
        };
        suggestions.mark(Some(marked));
        super::speech::say(self.view.area(), &suggestions.values.borrow()[marked]);
        true
    }

    /// Puts the value marked in the list in the cell. Whether there was one.
    pub(super) fn take_marked_value(&self) -> bool {
        let list = self.state.borrow().value_suggestions.clone();
        let value = list.and_then(|list| {
            let values = list.values.borrow();
            values.get(list.marked.get()?).cloned()
        });
        let Some(value) = value else {
            return false;
        };
        self.take_value(&value);
        true
    }

    /// Puts a value of the list in place of what was typed.
    fn take_value(&self, value: &str) {
        self.refuse_values(value);
        self.select_all();
        self.replace_selection("Typing", value);
    }

    /// Lists nothing for a text of the cell being edited, until it changes.
    fn refuse_values(&self, typed: &str) {
        if let Some(mode) = self.state.borrow_mut().story.as_mut()
            && let Some(visit) = mode.cell.as_mut()
        {
            visit.refuse_values(typed);
        }
    }

    /// The text of the story being edited, or of the document.
    fn document_text(&self) -> String {
        let state = self.state.borrow();
        let body = state.editor.document().body();
        body.get(0)
            .map(|p| p.text())
            .unwrap_or_default()
            .to_string()
    }
}

impl CellVisit {
    /// Whether values are listed for what is typed: for a text that is not the
    /// one that the cell had, nor one whose list was sent away.
    fn asks_for_values(&self, typed: &str) -> bool {
        let had = match &self.was.content {
            desk_model::table::Content::Text(text) => text.plain(),
            _ => String::new(),
        };
        typed != had && self.refused.as_deref() != Some(typed)
    }

    fn refuse_values(&mut self, typed: &str) {
        self.refused = Some(typed.to_owned());
    }
}
