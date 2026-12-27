// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the panes of the Inspector add to the rows of Libadwaita (D-065):
//! the unit of a number under its title, a number that several objects do
//! not share, and buttons with an icon at the end of a row.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;

mod pane;
pub use pane::*;

use crate::commands;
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

    /// Sets the title.
    pub fn set_title(&self, title: &str) {
        self.spin.set_title(title);
        self.mixed.set_title(title);
        labelled(&self.entry, title);
    }

    /// The line of one value, and that of different ones.
    pub fn lines(&self) -> Vec<gtk::Widget> {
        vec![self.spin.clone().upcast(), self.mixed.clone().upcast()]
    }

    /// Adds a button at the end of both lines, made by `button`.
    pub fn add_button(&self, button: impl Fn() -> gtk::Button) {
        self.spin.add_suffix(&button());
        self.mixed.add_suffix(&button());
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
        self.entry.set_placeholder_text(Some("…"));
        self.entry.set_tooltip_text(Some(&tr("Different Values")));
        self.show_line(Some(value.is_some()));
        if let Some(value) = value {
            set_value(&self.spin, value);
        }
        self.updating.set(false);
    }

    /// Shows an empty field, for objects that have no such number.
    pub fn show_empty(&self) {
        self.entry.set_placeholder_text(None);
        self.entry.set_tooltip_text(None);
        self.show_line(Some(false));
    }

    pub fn hide(&self) {
        self.show_line(None);
    }

    /// Shows the line of one value, or that of different ones, or none.
    pub fn show_line(&self, one: Option<bool>) {
        // First: a field that hides loses the focus, and what was typed
        // there for the objects selected before would go to these.
        self.entry.set_text("");
        self.spin.set_visible(one == Some(true));
        self.mixed.set_visible(one == Some(false));
    }

    /// Types in the field of different values.
    #[cfg(test)]
    pub fn type_number(&self, text: &str) {
        self.entry.set_text(text);
        self.entry.emit_activate();
    }

    pub fn set_sensitive(&self, sensitive: bool) {
        self.spin.set_sensitive(sensitive);
        self.mixed.set_sensitive(sensitive);
    }

    /// Whether a number can be set.
    #[cfg(test)]
    pub fn is_sensitive(&self) -> bool {
        self.spin.get_sensitive()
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
        self.connect_typed(move |value| f(value));
    }

    /// Calls `f` with each number typed for objects that differ.
    pub fn connect_typed(self: &Rc<Self>, f: impl Fn(f64) + 'static) {
        let weak = Rc::downgrade(self);
        connect_number(&self.entry, move |value| {
            let Some(this) = weak.upgrade() else { return };
            let range = this.spin.adjustment();
            f(value.clamp(range.lower(), range.upper()));
        });
    }
}

/// How the field of a [`SliderRow`] says its value and reads what is typed.
pub struct Written {
    say: fn(f64) -> String,
    read: fn(&str) -> Option<f64>,
    /// How many characters the field has room for.
    width: i32,
    /// Which keys an on-screen keyboard shows.
    purpose: gtk::InputPurpose,
}

/// A number alone.
pub const PLAIN: Written = Written {
    say: |value| format!("{value:.0}"),
    read: number,
    width: 4,
    purpose: gtk::InputPurpose::Number,
};

/// A number of percent, as `80 %`.
pub const PERCENT: Written = Written {
    say: |value| format!("{value:.0} %"),
    read: |text| number(text.trim_end().trim_end_matches('%')),
    width: 5,
    purpose: gtk::InputPurpose::Number,
};

/// Milliseconds as the hours, minutes, seconds and thousandths of a second
/// of a movie, as `00:01:05.250`.
pub const TIME: Written = Written {
    say: time,
    read: read_time,
    width: 11,
    purpose: gtk::InputPurpose::FreeForm,
};

fn time(ms: f64) -> String {
    let ms = ms.max(0.0) as u64;
    let (s, m, h) = (ms / 1000, ms / 60_000, ms / 3_600_000);
    format!("{h:02}:{:02}:{:02}.{:03}", m % 60, s % 60, ms % 1000)
}

/// Seconds, or minutes and seconds, or hours, minutes and seconds, in
/// milliseconds.
fn read_time(text: &str) -> Option<f64> {
    let parts: Option<Vec<f64>> = text.split(':').map(number).collect();
    let parts = parts.filter(|parts| parts.len() <= 3 && parts.iter().all(|n| *n >= 0.0))?;
    Some(parts.iter().fold(0.0, |all, part| all * 60.0 + part) * 1000.0)
}

/// A whole number with a slider and the field that says the same value.
pub struct SliderRow {
    row: adw::ActionRow,
    scale: gtk::Scale,
    field: gtk::Entry,
    written: Written,
    /// Whether the selected objects do not share the value.
    different: Cell<bool>,
    /// Whether the row is being set, and not changed by the user.
    updating: Cell<bool>,
}

impl SliderRow {
    pub fn new(title: &str, min: f64, max: f64) -> Rc<Self> {
        Self::written(title, min, max, PLAIN)
    }

    /// A row whose field says the value in another way.
    pub fn written(title: &str, min: f64, max: f64, written: Written) -> Rc<Self> {
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, min, max, 1.0);
        scale.set_width_request(110);
        scale.set_valign(gtk::Align::Center);
        labelled(&scale, title);
        without_the_wheel(&scale);
        let field = gtk::Entry::builder()
            .width_chars(written.width)
            .max_width_chars(written.width)
            .input_purpose(written.purpose)
            .xalign(1.0)
            .valign(gtk::Align::Center)
            .css_classes(["flat", "numeric", "dimmed"])
            .build();
        labelled(&field, title);
        let row = adw::ActionRow::builder().title(title).build();
        row.add_suffix(&scale);
        row.add_suffix(&field);
        let this = Rc::new(Self {
            row,
            scale,
            field,
            written,
            different: Cell::new(false),
            updating: Cell::new(false),
        });
        this.show(0.0);
        let weak = Rc::downgrade(&this);
        let typed = Rc::new(move || {
            let Some(this) = weak.upgrade() else { return };
            if let Some(value) = (this.written.read)(&this.field.text()) {
                let different = this.different.replace(false);
                let before = this.scale.value();
                // The slider keeps it in its range.
                this.scale.set_value(value.round());
                // The value of one object is a new one of the others.
                if different && this.scale.value() == before {
                    this.scale.emit_by_name::<()>("value-changed", &[]);
                }
            }
            this.say();
        });
        let done = typed.clone();
        this.field.connect_activate(move |_| done());
        let focus = gtk::EventControllerFocus::new();
        focus.connect_leave(move |_| typed());
        this.field.add_controller(focus);
        this
    }

    /// The row, to put in a group.
    pub fn row(&self) -> &adw::ActionRow {
        &self.row
    }

    /// Shows or hides the row.
    pub fn set_visible(&self, visible: bool) {
        self.row.set_visible(visible);
    }

    /// Sets the least value of the slider.
    pub fn set_least(&self, least: f64) {
        self.updating.set(true);
        self.scale.adjustment().set_lower(least);
        self.updating.set(false);
    }

    /// Lets the slider go further than usual, for a value that a file gave.
    pub fn reach_to(&self, value: f64) {
        self.updating.set(true);
        let reach = self.scale.adjustment();
        reach.set_lower(reach.lower().min(value));
        reach.set_upper(reach.upper().max(value));
        self.updating.set(false);
    }

    /// Leaves the field alone, in the color of a value.
    pub fn without_slider(&self) {
        self.scale.set_visible(false);
        self.field.remove_css_class("dimmed");
    }

    /// Sets how far the slider goes, and by how much a key moves it.
    pub fn set_reach(&self, max: f64, step: f64) {
        self.updating.set(true);
        self.scale.set_range(0.0, max);
        self.scale.set_increments(step, step * 10.0);
        self.updating.set(false);
    }

    /// Writes the value of the slider in the field.
    fn say(&self) {
        let value = if self.different.get() {
            String::new()
        } else {
            (self.written.say)(self.scale.value())
        };
        if self.field.text() != value {
            self.field.set_text(&value);
        }
    }

    /// Shows a value, which nobody chose.
    pub fn show(&self, value: f64) {
        self.show_shared(value, true);
    }

    /// Shows a value that all the objects share, or that of the first of
    /// them and "…" in the field.
    pub fn show_shared(&self, value: f64, shared: bool) {
        self.updating.set(true);
        self.different.set(!shared);
        self.field.set_placeholder_text((!shared).then_some("…"));
        let tip = (!shared).then(|| tr("Different Values"));
        self.field.set_tooltip_text(tip.as_deref());
        self.scale.set_value(value);
        self.say();
        self.updating.set(false);
    }

    /// Calls `f` with each value that the user sets.
    pub fn connect_changed(self: &Rc<Self>, f: impl Fn(f64) + 'static) {
        let weak = Rc::downgrade(self);
        self.scale.connect_value_changed(move |scale| {
            if let Some(this) = weak.upgrade().filter(|this| !this.updating.get()) {
                this.different.set(false);
                this.say();
                f(scale.value().round());
            }
        });
    }

    /// Moves the slider, as the user does.
    #[cfg(test)]
    pub fn slide(&self, value: f64) {
        self.scale.set_value(value);
    }

    /// Types in the field, and presses Return.
    #[cfg(test)]
    pub fn type_text(&self, text: &str) {
        self.field.set_text(text);
        self.field.emit_activate();
    }

    /// What the field says.
    #[cfg(test)]
    pub fn text(&self) -> gtk::glib::GString {
        self.field.text()
    }

    /// The value it shows.
    pub fn value(&self) -> f64 {
        self.scale.value()
    }
}

/// Leaves the wheel to the pane: a slider under the pointer would change its
/// value while the pane scrolls.
fn without_the_wheel(scale: &gtk::Scale) {
    let controllers = scale.observe_controllers();
    let wheels: Vec<gtk::EventControllerScroll> = controllers
        .iter::<gtk::glib::Object>()
        .flatten()
        .filter_map(|c| c.downcast().ok())
        .collect();
    for wheel in wheels {
        scale.remove_controller(&wheel);
    }
}

/// A row that does something when it is activated, and says after its title
/// what.
pub fn command(title: &str, value: &str) -> adw::ActionRow {
    command_saying(title, value).0
}

/// The row of [`command`], and the label that says what it does.
pub fn command_saying(title: &str, value: &str) -> (adw::ActionRow, gtk::Label) {
    let row = adw::ActionRow::builder()
        .title(title)
        .activatable(true)
        .build();
    let says = gtk::Label::builder()
        .label(value)
        .css_classes(["dimmed"])
        .build();
    row.add_suffix(&says);
    row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    (row, says)
}

/// Calls `f` with the text of a row when Return or the end of the typing
/// confirms it.
pub fn connect_text(row: &adw::EntryRow, f: impl Fn(&str) + 'static) {
    let f = Rc::new(f);
    let done = f.clone();
    row.connect_entry_activated(move |row| done(&row.text()));
    let focus = gtk::EventControllerFocus::new();
    let weak = row.downgrade();
    focus.connect_leave(move |_| {
        if let Some(row) = weak.upgrade() {
            f(&row.text());
        }
    });
    row.add_controller(focus);
}

/// Ends the typing in the field that has the focus, as leaving it does,
/// and gives it the focus back with its cursor and its selection: a save,
/// which leaves no field, has what was typed.
pub fn confirm_typing(window: &impl IsA<gtk::Window>) {
    let window = window.upcast_ref::<gtk::Window>();
    confirm_text(window);
    if let Some(field) = gtk::prelude::GtkWindowExt::focus(window).and_downcast::<gtk::Text>() {
        let cursor = field.position();
        let other_end = match field.selection_bounds() {
            Some((start, end)) if start == cursor => end,
            Some((start, _)) => start,
            None => cursor,
        };
        gtk::prelude::GtkWindowExt::set_focus(window, None::<&gtk::Widget>);
        // A field over the canvas closes with its typing.
        if !field.is_mapped() {
            return;
        }
        gtk::prelude::GtkWindowExt::set_focus(window, Some(&field));
        // The focus selects the whole text, which the next key would replace.
        field.select_region(other_end, cursor);
    }
}

/// Ends the typing in the text that has the focus, such as the notes of a
/// slide or a comment on it, which goes into the document a moment after
/// the last key: Undo takes it back, and not what was done before it.
pub fn confirm_text(window: &impl IsA<gtk::Window>) {
    let window = window.upcast_ref::<gtk::Window>();
    if let Some(text) = gtk::prelude::GtkWindowExt::focus(window).and_downcast::<gtk::TextView>() {
        gtk::prelude::GtkWindowExt::set_focus(window, None::<&gtk::Widget>);
        if text.root().is_some() {
            gtk::prelude::GtkWindowExt::set_focus(window, Some(&text));
        }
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
    fn b124_media_ac4_a_time_is_said_and_read() {
        assert_eq!(time(5_250.0), "00:00:05.250");
        assert_eq!(time(3_723_004.0), "01:02:03.004");
        for (typed, ms) in [
            ("00:00:05.250", Some(5_250.0)),
            ("1:05,5", Some(65_500.0)),
            ("90", Some(90_000.0)),
            ("1:00:00", Some(3_600_000.0)),
            ("1:0:0:0", None),
            ("-3", None),
            ("", None),
            ("1:x", None),
        ] {
            assert_eq!(read_time(typed), ms, "{typed}");
        }
        assert_eq!((PERCENT.say)(80.0), "80 %");
        for typed in ["75", "75%", " 75 % "] {
            assert_eq!((PERCENT.read)(typed), Some(75.0), "{typed}");
        }
    }

    #[test]
    fn doc_09_a_save_has_what_is_being_typed_in_a_field() {
        crate::with_gtk(|| {
            let (text, number) = (adw::EntryRow::new(), crate::spin_row("Size", 0.0, 100.0));
            let typed = Rc::new(RefCell::new(String::new()));
            let of = typed.clone();
            connect_text(&text, move |text| *of.borrow_mut() = text.to_owned());
            let list = gtk::ListBox::new();
            list.append(&text);
            list.append(&number);
            // As the notes of a slide, which wait for a pause.
            let (notes, left) = (gtk::TextView::new(), Rc::new(Cell::new(0)));
            let leave = gtk::EventControllerFocus::new();
            let count = left.clone();
            leave.connect_leave(move |_| count.set(count.get() + 1));
            notes.add_controller(leave);
            list.append(&notes);
            let window = gtk::Window::builder().child(&list).build();
            window.present();
            // The fields know the focus once the window has it.
            for _ in 0..200 {
                while gtk::glib::MainContext::default().iteration(false) {}
                if window.is_active() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            // A click in a row goes to its field.
            let field_of = |row: &gtk::Editable| {
                std::iter::successors(row.delegate(), |inner| inner.delegate())
                    .find_map(|inner| inner.downcast::<gtk::Text>().ok())
            };
            let field = field_of(text.upcast_ref()).unwrap();
            field.grab_focus();
            text.set_text("The team");
            assert_eq!(*typed.borrow(), "");
            confirm_typing(&window);
            assert_eq!(*typed.borrow(), "The team");
            let focus = gtk::prelude::GtkWindowExt::focus(&window);
            assert_eq!(focus, Some(field.clone().upcast()));
            // The next key goes on from there, and takes the place of nothing.
            field.set_position(4);
            confirm_typing(&window);
            assert_eq!((field.position(), field.selection_bounds()), (4, None));
            field.select_region(7, 3);
            confirm_typing(&window);
            assert_eq!(
                (field.position(), field.selection_bounds()),
                (3, Some((3, 7)))
            );
            // A number too.
            let field = field_of(number.upcast_ref()).unwrap();
            field.grab_focus();
            field.set_text("42");
            assert_eq!(number.value(), 0.0);
            confirm_typing(&window);
            assert_eq!(number.value(), 42.0);
            // And a text of many lines, which keeps the keyboard.
            notes.grab_focus();
            assert_eq!(left.get(), 0);
            confirm_typing(&window);
            assert_eq!(left.get(), 1);
            assert!(notes.is_focus());
            window.destroy();
        });
    }

    #[test]
    fn b124_images_ac18_a_slider_and_its_field_say_the_same() {
        crate::with_gtk(|| {
            let row = SliderRow::new("Shadows", 0.0, 100.0);
            let set = Rc::new(RefCell::new(Vec::new()));
            let got = set.clone();
            row.connect_changed(move |v| got.borrow_mut().push(v));
            row.show(30.0);
            assert_eq!(row.field.text(), "30");
            assert!(set.borrow().is_empty(), "nobody chose what shows");
            row.slide(45.0);
            assert_eq!(row.field.text(), "45");
            for (typed, value) in [("60", "60"), ("900", "100"), ("x", "100"), ("-3", "0")] {
                row.field.set_text(typed);
                row.field.emit_activate();
                assert_eq!(row.field.text(), value, "{typed}");
            }
            assert_eq!(*set.borrow(), [45.0, 60.0, 100.0, 0.0]);
            // The wheel scrolls the pane and leaves the value.
            let wheels = row.scale.observe_controllers();
            assert!(
                wheels
                    .iter::<gtk::glib::Object>()
                    .flatten()
                    .all(|c| !c.is::<gtk::EventControllerScroll>())
            );
        });
    }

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
