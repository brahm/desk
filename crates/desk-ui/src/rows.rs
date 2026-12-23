// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the panes of the Inspector add to the rows of Libadwaita (D-065):
//! the unit of a number under its title, a number that several objects do
//! not share, and buttons with an icon at the end of a row.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;

use crate::commands;
use crate::compact::Unit;
use crate::formatting::labelled;
use crate::i18n::tr;
use crate::preferences::Units;

/// Shows the symbol of `unit` under the title of a row, and `hint`, which
/// says it in words, as its tooltip.
pub fn set_unit(row: &impl IsA<adw::ActionRow>, unit: Unit, hint: &str) {
    row.as_ref().set_subtitle(&unit.symbol());
    row.as_ref().set_tooltip_text(Some(hint));
}

/// Makes a row measure lengths in `units`, from `min` to `max` points.
pub fn set_units(row: &adw::SpinRow, units: Units, min: f64, max: f64) {
    let adjustment = row.adjustment();
    adjustment.set_lower(min / units.points());
    adjustment.set_upper(max / units.points());
    adjustment.set_step_increment(units.step());
    adjustment.set_page_increment(units.step() * 10.0);
    row.set_digits(units.digits());
    set_unit(row, Unit::Length(units), &units.name());
}

/// Sets the value of a row, when it is another.
pub fn set_value(row: &adw::SpinRow, value: f64) {
    if (row.value() - value).abs() > 0.001 {
        row.set_value(value);
    }
}

/// A row with a button for each icon and its command, which names it.
pub fn buttons(title: &str, buttons: &[(&str, &str)]) -> adw::ActionRow {
    let line = gtk::Box::builder()
        .spacing(2)
        .valign(gtk::Align::Center)
        .build();
    for (icon, action) in buttons {
        let name = crate::i18n::without_mnemonic(&commands::label(action));
        let button = gtk::Button::builder()
            .icon_name(*icon)
            .action_name(*action)
            .tooltip_text(&name)
            .build();
        labelled(&button, &name);
        line.append(&button);
    }
    let row = adw::ActionRow::builder().title(title).build();
    row.add_suffix(&line);
    row
}

/// A number of the selected objects: a spin row, and while they do not
/// share the number a field with "…", where a number typed goes to all.
pub struct NumberRow {
    spin: adw::SpinRow,
    mixed: adw::ActionRow,
    entry: gtk::Entry,
    /// Whether the row is being set, and not changed by the user.
    updating: Cell<bool>,
}

impl NumberRow {
    pub fn new(title: &str, min: f64, max: f64) -> Rc<Self> {
        let entry = gtk::Entry::builder()
            .placeholder_text("…")
            .tooltip_text(tr("Different Values"))
            .width_chars(8)
            .max_width_chars(8)
            .xalign(1.0)
            .input_purpose(gtk::InputPurpose::Number)
            .valign(gtk::Align::Center)
            .build();
        labelled(&entry, title);
        let mixed = adw::ActionRow::builder()
            .title(title)
            .activatable_widget(&entry)
            .visible(false)
            .build();
        mixed.add_suffix(&entry);
        Rc::new(Self {
            spin: crate::spin_row(title, min, max),
            mixed,
            entry,
            updating: Cell::new(false),
        })
    }

    /// Adds the row to a group.
    pub fn add_to(&self, group: &adw::PreferencesGroup) {
        group.add(&self.spin);
        group.add(&self.mixed);
    }

    /// Measures lengths in `units`, from `min` to `max` points.
    pub fn set_units(&self, units: Units, min: f64, max: f64) {
        self.updating.set(true);
        set_units(&self.spin, units, min, max);
        set_unit(&self.mixed, Unit::Length(units), &units.name());
        self.updating.set(false);
    }

    /// Shows another unit than those of lengths.
    pub fn set_unit(&self, unit: Unit, hint: &str) {
        set_unit(&self.spin, unit, hint);
        set_unit(&self.mixed, unit, hint);
    }

    /// The spin row of one value.
    pub fn spin(&self) -> &adw::SpinRow {
        &self.spin
    }

    /// Shows the number the objects share, or that they share none.
    pub fn show(&self, value: Option<f64>) {
        self.updating.set(true);
        // First: a field that hides loses the focus, and what was typed
        // there for the objects selected before would go to these.
        self.entry.set_text("");
        self.spin.set_visible(value.is_some());
        self.mixed.set_visible(value.is_none());
        if let Some(value) = value {
            set_value(&self.spin, value);
        }
        self.updating.set(false);
    }

    pub fn hide(&self) {
        self.entry.set_text("");
        self.spin.set_visible(false);
        self.mixed.set_visible(false);
    }

    pub fn set_sensitive(&self, sensitive: bool) {
        self.spin.set_sensitive(sensitive);
        self.mixed.set_sensitive(sensitive);
    }

    /// Calls `f` with each number that the user sets.
    pub fn connect_changed(self: &Rc<Self>, f: impl Fn(f64) + 'static) {
        let f = Rc::new(f);
        let weak = Rc::downgrade(self);
        let changed = f.clone();
        self.spin.connect_value_notify(move |spin| {
            if weak.upgrade().is_some_and(|this| !this.updating.get()) {
                changed(spin.value());
            }
        });
        let weak = Rc::downgrade(self);
        connect_number(&self.entry, move |value| {
            let Some(this) = weak.upgrade() else { return };
            let range = this.spin.adjustment();
            f(value.clamp(range.lower(), range.upper()));
        });
    }
}

/// Calls `f` with each number typed in a field that stands for different
/// values, and empties the field.
pub fn connect_number(entry: &gtk::Entry, f: impl Fn(f64) + 'static) {
    let typed = Rc::new(move |entry: &gtk::Entry| {
        let value = number(&entry.text());
        // Taken once: Return and leaving the field both end the typing.
        entry.set_text("");
        if let Some(value) = value {
            f(value);
        }
    });
    let done = typed.clone();
    entry.connect_activate(move |entry| done(entry));
    let focus = gtk::EventControllerFocus::new();
    let field = entry.downgrade();
    focus.connect_leave(move |_| {
        if let Some(entry) = field.upgrade() {
            typed(&entry);
        }
    });
    entry.add_controller(focus);
}

/// The number that a field holds, with a comma or a point for its decimals.
fn number(text: &str) -> Option<f64> {
    text.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn b124_a_number_takes_a_comma_or_a_point() {
        assert_eq!(number(" 2,5 "), Some(2.5));
        assert_eq!(number("2.5"), Some(2.5));
        for text in ["", "…", "a", "inf", "NaN"] {
            assert_eq!(number(text), None, "{text}");
        }
    }

    #[test]
    fn b124_different_values_show_a_field_whose_number_goes_to_all() {
        crate::with_gtk(|| {
            let row = NumberRow::new("X", 0.0, 100.0);
            let set = Rc::new(RefCell::new(Vec::new()));
            let into = set.clone();
            row.connect_changed(move |value| into.borrow_mut().push(value));
            row.show(Some(12.0));
            assert!(row.spin.is_visible() && !row.mixed.is_visible());
            row.show(None);
            assert!(!row.spin.is_visible() && row.mixed.is_visible());
            assert!(set.borrow().is_empty(), "showing a value sets nothing");
            row.entry.set_text("7,5");
            row.entry.emit_activate();
            row.entry.set_text("nothing");
            row.entry.emit_activate();
            row.entry.set_text("500");
            row.entry.emit_activate();
            assert_eq!(*set.borrow(), [7.5, 100.0]);
            // A number left in the field is not for the next selection.
            row.entry.set_text("9");
            row.show(Some(7.5));
            row.entry.emit_activate();
            row.spin.set_value(8.0);
            assert_eq!(*set.borrow(), [7.5, 100.0, 8.0]);
        });
    }
}
