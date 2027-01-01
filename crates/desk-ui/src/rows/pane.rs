// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The groups and the rows of the panes of the Inspector (D-065). Each is a
//! group or a row of Libadwaita, and holds what the panes add to it: a value
//! that the selected objects do not share, the unit of a number, and a
//! button after a control.
//!
//! A row dereferences to its control (a spin row, a switch, a drop-down) and
//! has the title, the visibility and the sensitivity of its line. The
//! subtitle of an action row is a caption under its title, and that of a
//! switch or a list its tooltip.

#![allow(
    dead_code,
    reason = "the rows have one API, of which each pane uses a part"
)]

use std::cell::{Cell, OnceCell};
use std::ops::Deref;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use super::NumberRow;
use crate::formatting::labelled;
use crate::i18n::tr;

/// Anything a group holds as a row: one line, or the two that a number has.
pub trait Row {
    /// The lines of the row, of which one shows at a time.
    fn lines(&self) -> Vec<gtk::Widget>;

    /// Shows or hides the row.
    fn show(&self, visible: bool) {
        for line in self.lines() {
            line.set_visible(visible);
        }
    }
}

/// The unit of the value of a spin row, which the row shows by its symbol
/// after the value, as the fields of Pages do (B-200).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// A length in the units of the preferences.
    Length(crate::preferences::Units),
    Points,
    Percent,
    Degrees,
    Seconds,
}

impl Unit {
    /// The symbol after the value.
    pub(crate) fn symbol(self) -> String {
        use crate::i18n::tr;
        match self {
            Self::Length(units) => units.symbol(),
            Self::Points => tr("pt"),
            Self::Percent => "%".to_owned(),
            Self::Degrees => "°".to_owned(),
            Self::Seconds => tr("s"),
        }
    }
}

/// Lets a widget be a row of a group.
impl<T: IsA<gtk::Widget>> Row for T {
    fn lines(&self) -> Vec<gtk::Widget> {
        vec![self.clone().upcast()]
    }
}

/// The methods of a row whose control is a widget at the end of its line.
macro_rules! line_methods {
    ($type:ty) => {
        impl $type {
            /// The line of the row, to put in a box.
            pub fn widget(&self) -> &adw::ActionRow {
                &self.line
            }

            /// Sets the title, which is markup as in Libadwaita, and names
            /// the control.
            pub fn set_title(&self, title: &str) {
                self.line.set_title(title);
                labelled(self.control(), &plain(title));
            }

            /// The title, as markup.
            pub fn title(&self) -> glib::GString {
                self.line.title()
            }

            /// Sets the text that explains the row, as its tooltip.
            pub fn set_subtitle(&self, subtitle: &str) {
                self.line
                    .set_tooltip_markup((!subtitle.is_empty()).then_some(subtitle));
            }

            /// Shows or hides the row.
            pub fn set_visible(&self, visible: bool) {
                self.line.set_visible(visible);
            }

            /// Whether the row shows, when what holds it does.
            pub fn is_visible(&self) -> bool {
                self.line.get_visible()
            }

            /// Lets the row be used, or not.
            pub fn set_sensitive(&self, sensitive: bool) {
                self.line.set_sensitive(sensitive);
            }

            /// Whether the row can be used.
            pub fn is_sensitive(&self) -> bool {
                self.line.is_sensitive()
            }

            /// Puts a widget after the control.
            pub fn add_suffix(&self, widget: &impl IsA<gtk::Widget>) {
                widget.as_ref().set_valign(gtk::Align::Center);
                self.line.add_suffix(widget);
                self.control().remove_css_class(PLAIN);
            }

            /// Puts a widget at the start of the row.
            pub fn add_prefix(&self, widget: &impl IsA<gtk::Widget>) {
                widget.as_ref().set_valign(gtk::Align::Center);
                self.line.add_prefix(widget);
            }

            /// The line of the row as a widget.
            pub fn upcast_ref(&self) -> &gtk::Widget {
                self.line.upcast_ref()
            }

            /// The window of the row, once it is in one.
            pub fn root(&self) -> Option<gtk::Root> {
                self.line.root()
            }
        }

        impl Row for $type {
            fn lines(&self) -> Vec<gtk::Widget> {
                vec![self.line.clone().upcast()]
            }
        }
    };
}

/// The style of a list that is alone at the end of its row, which has no
/// button around it, as the lists of Libadwaita.
const PLAIN: &str = "desk-plain-list";

/// The text of a title, which is markup.
fn plain(title: &str) -> String {
    gtk::pango::parse_markup(title, '\0')
        .map_or_else(|_| title.to_owned(), |(_, text, _)| text.into())
}

/// The list in place of a control whose value the selected objects do not
/// share: Different Values, and the values of the control. `chosen` gets
/// the place of the value chosen among those of the control.
fn different_list(
    line: &adw::ActionRow,
    names: &impl IsA<gio::ListModel>,
    chosen: impl Fn(u32) + 'static,
) -> gtk::DropDown {
    let models = gio::ListStore::new::<gio::ListModel>();
    models.append(&gtk::StringList::new(&[&tr("Different Values")]));
    models.append(names.as_ref());
    let list = gtk::DropDown::builder()
        .model(&gtk::FlattenListModel::new(Some(models)))
        .valign(gtk::Align::Center)
        .visible(false)
        .css_classes([PLAIN])
        .build();
    list.set_factory(Some(&crate::formatting::label_factory(Some(16))));
    list.set_list_factory(Some(&crate::formatting::label_factory(None)));
    labelled(&list, &plain(&line.title()));
    list.connect_selected_notify(move |list| {
        if let Some(value) = list.selected().checked_sub(1) {
            // Ready for other objects, once these share the value.
            list.set_selected(0);
            chosen(value);
        }
    });
    list
}

/// Shows `different` in the place of the control of a row, or the control.
fn show_instead(
    line: &adw::ActionRow,
    control: &impl IsA<gtk::Widget>,
    different: &gtk::DropDown,
    differs: bool,
) {
    let control = control.as_ref();
    if different.parent().is_none()
        && let Some(line) = control.parent()
    {
        different.insert_after(&line, Some(control));
    }
    different.set_visible(differs);
    control.set_visible(!differs);
    let shown = if differs {
        different.upcast_ref()
    } else {
        control
    };
    line.set_activatable_widget(Some(shown));
}

/// A titled group of rows.
#[derive(Clone, Default)]
pub struct Group(adw::PreferencesGroup);

impl Group {
    /// An empty group with no title.
    pub fn new() -> Self {
        Self::default()
    }

    /// A builder of a group.
    pub fn builder() -> GroupBuilder {
        GroupBuilder::default()
    }

    /// The group, to put in a box.
    pub fn widget(&self) -> &adw::PreferencesGroup {
        &self.0
    }

    /// Adds a row at the end.
    pub fn add(&self, row: &(impl Row + ?Sized)) {
        for line in row.lines() {
            self.0.add(&line);
        }
    }

    /// Takes out a row.
    pub fn remove(&self, row: &impl Row) {
        for line in row.lines() {
            self.0.remove(&line);
        }
    }
}

impl Deref for Group {
    type Target = adw::PreferencesGroup;

    fn deref(&self) -> &adw::PreferencesGroup {
        &self.0
    }
}

/// Builds a [`Group`].
#[derive(Default)]
pub struct GroupBuilder {
    title: Option<String>,
    description: Option<String>,
    header_suffix: Option<gtk::Widget>,
    visible: Option<bool>,
}

impl GroupBuilder {
    /// The title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The text under the title.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// A widget at the end of the title.
    pub fn header_suffix(mut self, suffix: &impl IsA<gtk::Widget>) -> Self {
        self.header_suffix = Some(suffix.clone().upcast());
        self
    }

    /// Whether the group shows.
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = Some(visible);
        self
    }

    /// The group.
    pub fn build(self) -> Group {
        let group = Group::new();
        group.0.set_header_suffix(self.header_suffix.as_ref());
        if let Some(title) = self.title {
            group.set_title(&title);
        }
        group.set_description(self.description.as_deref());
        if let Some(visible) = self.visible {
            group.set_visible(visible);
        }
        group
    }
}

/// A row with a number and its unit.
#[derive(Clone)]
pub struct SpinRow {
    number: Rc<NumberRow>,
    shown: Rc<Cell<bool>>,
    differs: Rc<Cell<bool>>,
}

impl SpinRow {
    /// A row for numbers from `min` to `max` in steps of `step`.
    pub fn with_range(min: f64, max: f64, step: f64) -> Self {
        let number = NumberRow::new("", min, max);
        number.spin().adjustment().set_step_increment(step);
        let spin = number.spin().downgrade();
        number.connect_typed(move |value| {
            let Some(spin) = spin.upgrade() else { return };
            if (spin.value() - value).abs() < 1e-6 {
                spin.notify("value");
            } else {
                spin.set_value(value);
            }
        });
        Self {
            number,
            shown: Rc::new(Cell::new(true)),
            differs: Rc::default(),
        }
    }

    /// Sets the title.
    pub fn set_title(&self, title: &str) {
        self.number.set_title(title);
    }

    /// Adds a button at the end of the row, made by `button`: the line of
    /// different values has one too.
    pub fn add_button(&self, button: impl Fn() -> gtk::Button) {
        self.number.add_button(button);
    }

    /// Shows the symbol of `unit` under the title, and `hint`, which says
    /// what the value measures in words, as the tooltip. The row never reads
    /// the unit from a translated text (B-200).
    pub fn set_unit(&self, unit: Unit, hint: &str) {
        self.number.set_unit(unit, hint);
    }

    /// Writes the least number of the row as `name`, such as Auto. An empty
    /// field and the name typed are that number too.
    pub fn set_nothing(&self, name: &str) {
        let nothing = |row: &adw::SpinRow| row.value() <= row.adjustment().lower();
        let shown = name.to_owned();
        self.connect_output(move |row| {
            let nothing = nothing(row);
            if nothing && row.text() != shown {
                row.set_text(&shown);
            }
            nothing
        });
        let typed = name.to_lowercase();
        self.connect_input(move |row| {
            let text = row.text().trim().to_lowercase();
            (text.is_empty() || text == typed).then(|| Ok(row.adjustment().lower()))
        });
        self.update();
    }

    /// Shows a field with "…" in place of the number, while the selected
    /// objects do not share it, or the number again. A number typed there
    /// is a new value of the row, also when it is the one it had.
    pub fn set_different(&self, differs: bool) {
        self.differs.set(differs);
        self.refresh();
    }

    /// Shows or hides the row.
    pub fn set_visible(&self, visible: bool) {
        self.shown.set(visible);
        self.refresh();
    }

    fn refresh(&self) {
        self.number
            .show_line(self.shown.get().then(|| !self.differs.get()));
    }

    /// Whether the row shows.
    pub fn is_visible(&self) -> bool {
        self.shown.get()
    }

    /// Lets the row be used, or not.
    pub fn set_sensitive(&self, sensitive: bool) {
        self.number.set_sensitive(sensitive);
    }

    /// Types in the field of different values.
    #[cfg(test)]
    pub fn type_different(&self, text: &str) {
        assert!(self.differs.get());
        self.number.type_number(text);
    }
}

impl Row for SpinRow {
    fn lines(&self) -> Vec<gtk::Widget> {
        self.number.lines()
    }

    fn show(&self, visible: bool) {
        self.set_visible(visible);
    }
}

impl Deref for SpinRow {
    type Target = adw::SpinRow;

    fn deref(&self) -> &adw::SpinRow {
        self.number.spin()
    }
}

/// A row that turns something on or off.
#[derive(Clone)]
pub struct SwitchRow {
    line: adw::ActionRow,
    switch: gtk::Switch,
    different: Rc<OnceCell<gtk::DropDown>>,
}

line_methods!(SwitchRow);

impl SwitchRow {
    /// A row with no title, off.
    pub fn new() -> Self {
        let switch = gtk::Switch::builder().valign(gtk::Align::Center).build();
        let line = adw::ActionRow::builder()
            .activatable_widget(&switch)
            .build();
        line.add_suffix(&switch);
        Self {
            line,
            switch,
            different: Rc::default(),
        }
    }

    /// A builder of a row.
    pub fn builder() -> SwitchRowBuilder {
        SwitchRowBuilder::default()
    }

    fn control(&self) -> &gtk::Switch {
        &self.switch
    }

    /// Shows Different Values, On and Off in place of the switch, while the
    /// selected objects do not share it, or the switch again.
    pub fn set_different(&self, differs: bool) {
        if !differs && self.different.get().is_none() {
            return;
        }
        let list = self.different.get_or_init(|| {
            let switch = self.switch.downgrade();
            let names = gtk::StringList::new(&[&tr("On"), &tr("Off")]);
            different_list(&self.line, &names, move |value| {
                let Some(switch) = switch.upgrade() else {
                    return;
                };
                let on = value == 0;
                if switch.is_active() == on {
                    switch.notify("active");
                } else {
                    switch.set_active(on);
                }
            })
        });
        show_instead(&self.line, &self.switch, list, differs);
    }

    /// Chooses in the list of different values, by its place.
    #[cfg(test)]
    pub fn choose_different(&self, place: u32) {
        let list = self.different.get().filter(|l| l.get_visible()).unwrap();
        list.set_selected(place);
    }
}

impl Default for SwitchRow {
    fn default() -> Self {
        Self::new()
    }
}

impl Deref for SwitchRow {
    type Target = gtk::Switch;

    fn deref(&self) -> &gtk::Switch {
        &self.switch
    }
}

/// Builds a [`SwitchRow`].
#[derive(Default)]
pub struct SwitchRowBuilder {
    title: Option<String>,
    subtitle: Option<String>,
    active: Option<bool>,
    visible: Option<bool>,
}

impl SwitchRowBuilder {
    /// The title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The text that explains the row.
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// Whether it is on.
    pub fn active(mut self, active: bool) -> Self {
        self.active = Some(active);
        self
    }

    /// Whether the row shows.
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = Some(visible);
        self
    }

    /// The row.
    pub fn build(self) -> SwitchRow {
        let row = SwitchRow::new();
        if let Some(title) = self.title {
            row.set_title(&title);
        }
        if let Some(subtitle) = self.subtitle {
            row.set_subtitle(&subtitle);
        }
        if let Some(active) = self.active {
            row.set_active(active);
        }
        if let Some(visible) = self.visible {
            row.set_visible(visible);
        }
        row
    }
}

/// A row that chooses one of a list.
#[derive(Clone)]
pub struct ComboRow {
    line: adw::ActionRow,
    dropdown: gtk::DropDown,
    different: Rc<OnceCell<gtk::DropDown>>,
}

line_methods!(ComboRow);

impl ComboRow {
    /// A row with an empty list.
    pub fn new() -> Self {
        let dropdown = gtk::DropDown::builder()
            .valign(gtk::Align::Center)
            .css_classes([PLAIN])
            .build();
        // The button cuts a long name short, so that the row keeps to the
        // width of the Inspector; the list shows names whole.
        dropdown.set_factory(Some(&crate::formatting::label_factory(Some(16))));
        dropdown.set_list_factory(Some(&crate::formatting::label_factory(None)));
        let line = adw::ActionRow::builder()
            .activatable_widget(&dropdown)
            .build();
        line.add_suffix(&dropdown);
        Self {
            line,
            dropdown,
            different: Rc::default(),
        }
    }

    /// A builder of a row.
    pub fn builder() -> ComboRowBuilder {
        ComboRowBuilder::default()
    }

    fn control(&self) -> &gtk::DropDown {
        &self.dropdown
    }

    /// Lets the button show names of up to so many letters whole, in a row
    /// whose title is short.
    pub fn set_name_chars(&self, chars: i32) {
        self.dropdown
            .set_factory(Some(&crate::formatting::label_factory(Some(chars))));
    }

    /// Lists some names. A list that has them stays as it is: a new one would
    /// tell of another choice, and a row that fills its list when a choice is
    /// made would never end.
    #[expect(clippy::disallowed_methods, reason = "a list that differs")]
    pub fn set_names(&self, names: &[impl AsRef<str>]) {
        let list = self.dropdown.model().and_downcast::<gtk::StringList>();
        let same = list.is_some_and(|list| {
            let own = (0..list.n_items()).map(|at| list.string(at));
            own.map(Option::unwrap_or_default)
                .eq(names.iter().map(AsRef::as_ref))
        });
        if !same {
            let names: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
            self.dropdown.set_model(Some(&gtk::StringList::new(&names)));
        }
    }

    /// Shows Different Values before the choices of the list, while the
    /// selected objects do not share the choice, or the list again.
    pub fn set_different(&self, differs: bool) {
        if !differs && self.different.get().is_none() {
            return;
        }
        let list = self.different.get_or_init(|| {
            // The same choices, also when the row gets others.
            let names = gtk::NoSelection::new(self.dropdown.model());
            self.dropdown
                .bind_property("model", &names, "model")
                .build();
            let dropdown = self.dropdown.downgrade();
            different_list(&self.line, &names, move |value| {
                let Some(dropdown) = dropdown.upgrade() else {
                    return;
                };
                if dropdown.selected() == value {
                    dropdown.notify("selected");
                } else {
                    dropdown.set_selected(value);
                }
            })
        });
        show_instead(&self.line, &self.dropdown, list, differs);
    }

    /// Chooses in the list of different values, by its place.
    #[cfg(test)]
    pub fn choose_different(&self, place: u32) {
        let list = self.different.get().filter(|l| l.get_visible()).unwrap();
        list.set_selected(place);
    }
}

impl Default for ComboRow {
    fn default() -> Self {
        Self::new()
    }
}

impl Deref for ComboRow {
    type Target = gtk::DropDown;

    fn deref(&self) -> &gtk::DropDown {
        &self.dropdown
    }
}

/// Builds a [`ComboRow`].
#[derive(Default)]
pub struct ComboRowBuilder {
    title: Option<String>,
    subtitle: Option<String>,
    model: Option<gio::ListModel>,
    selected: Option<u32>,
    enable_search: Option<bool>,
    expression: Option<gtk::Expression>,
    visible: Option<bool>,
}

impl ComboRowBuilder {
    /// The title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The text that explains the row.
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// The choices.
    pub fn model(mut self, model: &impl IsA<gio::ListModel>) -> Self {
        self.model = Some(model.clone().upcast());
        self
    }

    /// The choice made.
    pub fn selected(mut self, selected: u32) -> Self {
        self.selected = Some(selected);
        self
    }

    /// Whether the list can be searched.
    pub fn enable_search(mut self, enable: bool) -> Self {
        self.enable_search = Some(enable);
        self
    }

    /// How a choice is named, for the search.
    pub fn expression(mut self, expression: impl AsRef<gtk::Expression>) -> Self {
        self.expression = Some(expression.as_ref().clone());
        self
    }

    /// Whether the row shows.
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = Some(visible);
        self
    }

    /// The row.
    #[expect(clippy::disallowed_methods, reason = "a new row tells nobody")]
    pub fn build(self) -> ComboRow {
        let row = ComboRow::new();
        if let Some(title) = self.title {
            row.set_title(&title);
        }
        if let Some(subtitle) = self.subtitle {
            row.set_subtitle(&subtitle);
        }
        if let Some(expression) = self.expression {
            row.set_expression(Some(&expression));
        }
        if let Some(model) = self.model {
            row.set_model(Some(&model));
        }
        if let Some(selected) = self.selected {
            row.set_selected(selected);
        }
        if let Some(enable) = self.enable_search {
            row.set_enable_search(enable);
        }
        if let Some(visible) = self.visible {
            row.set_visible(visible);
        }
        row
    }
}

/// A row with a title and widgets after it, such as buttons.
#[derive(Clone, Default)]
pub struct ActionRow(adw::ActionRow);

impl ActionRow {
    /// A row with no title.
    pub fn new() -> Self {
        Self::default()
    }

    /// A builder of a row.
    pub fn builder() -> ActionRowBuilder {
        ActionRowBuilder::default()
    }

    /// The row, to put in a box.
    pub fn widget(&self) -> &adw::ActionRow {
        &self.0
    }

    /// Puts a widget after the title.
    pub fn add_suffix(&self, widget: &impl IsA<gtk::Widget>) {
        widget.as_ref().set_valign(gtk::Align::Center);
        self.0.add_suffix(widget);
    }

    /// Puts a widget before the title.
    pub fn add_prefix(&self, widget: &impl IsA<gtk::Widget>) {
        widget.as_ref().set_valign(gtk::Align::Center);
        self.0.add_prefix(widget);
    }
}

impl Row for ActionRow {
    fn lines(&self) -> Vec<gtk::Widget> {
        vec![self.0.clone().upcast()]
    }
}

impl Deref for ActionRow {
    type Target = adw::ActionRow;

    fn deref(&self) -> &adw::ActionRow {
        &self.0
    }
}

/// Builds an [`ActionRow`].
#[derive(Default)]
pub struct ActionRowBuilder {
    title: Option<String>,
    subtitle: Option<String>,
    activatable_widget: Option<gtk::Widget>,
    visible: Option<bool>,
}

impl ActionRowBuilder {
    /// The title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The caption under the title.
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// The widget that a click on the title activates.
    pub fn activatable_widget(mut self, widget: &impl IsA<gtk::Widget>) -> Self {
        self.activatable_widget = Some(widget.clone().upcast());
        self
    }

    /// Whether the row shows.
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = Some(visible);
        self
    }

    /// The row.
    pub fn build(self) -> ActionRow {
        let row = ActionRow::new();
        if let Some(title) = self.title {
            row.set_title(&title);
        }
        if let Some(subtitle) = self.subtitle {
            row.set_subtitle(&subtitle);
        }
        row.set_activatable_widget(self.activatable_widget.as_ref());
        if let Some(visible) = self.visible {
            row.set_visible(visible);
        }
        row
    }
}

/// A row to type text in.
#[derive(Clone, Default)]
pub struct EntryRow(adw::EntryRow);

impl EntryRow {
    /// A row with no title.
    pub fn new() -> Self {
        Self::default()
    }

    /// A builder of a row.
    pub fn builder() -> EntryRowBuilder {
        EntryRowBuilder::default()
    }

    /// Sets the text that explains the row, as its tooltip.
    pub fn set_subtitle(&self, subtitle: &str) {
        self.0
            .set_tooltip_markup((!subtitle.is_empty()).then_some(subtitle));
    }

    /// Calls `f` when the text is confirmed with Enter or by leaving the
    /// entry.
    pub fn connect_apply(&self, f: impl Fn(&Self) + 'static) {
        let f = Rc::new(f);
        let apply = f.clone();
        self.0
            .connect_entry_activated(move |row| apply(&Self(row.clone())));
        let row = self.0.downgrade();
        let focus = gtk::EventControllerFocus::new();
        focus.connect_leave(move |_| {
            if let Some(row) = row.upgrade() {
                f(&Self(row));
            }
        });
        self.0.add_controller(focus);
    }
}

impl Row for EntryRow {
    fn lines(&self) -> Vec<gtk::Widget> {
        vec![self.0.clone().upcast()]
    }
}

impl Deref for EntryRow {
    type Target = adw::EntryRow;

    fn deref(&self) -> &adw::EntryRow {
        &self.0
    }
}

/// Builds an [`EntryRow`].
#[derive(Default)]
pub struct EntryRowBuilder {
    title: Option<String>,
    text: Option<String>,
    visible: Option<bool>,
}

impl EntryRowBuilder {
    /// The title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The text.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// Whether the row shows.
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = Some(visible);
        self
    }

    /// The row.
    pub fn build(self) -> EntryRow {
        let row = EntryRow::new();
        if let Some(title) = self.title {
            row.set_title(&title);
        }
        if let Some(text) = self.text {
            row.set_text(&text);
        }
        if let Some(visible) = self.visible {
            row.set_visible(visible);
        }
        row
    }
}

/// A row that opens to show more rows.
#[derive(Clone, Default)]
pub struct ExpanderRow(adw::ExpanderRow);

impl ExpanderRow {
    /// A closed row with no title.
    pub fn new() -> Self {
        Self::default()
    }

    /// A builder of a row.
    pub fn builder() -> ExpanderRowBuilder {
        ExpanderRowBuilder::default()
    }

    /// Adds a row inside.
    pub fn add_row(&self, row: &(impl Row + ?Sized)) {
        for line in row.lines() {
            self.0.add_row(&line);
        }
    }

    /// Takes out a row.
    pub fn remove(&self, row: &impl Row) {
        for line in row.lines() {
            self.0.remove(&line);
        }
    }

    /// Puts a widget at the end of the title.
    pub fn add_suffix(&self, widget: &impl IsA<gtk::Widget>) {
        widget.as_ref().set_valign(gtk::Align::Center);
        self.0.add_suffix(widget);
    }
}

impl Row for ExpanderRow {
    fn lines(&self) -> Vec<gtk::Widget> {
        vec![self.0.clone().upcast()]
    }
}

impl Deref for ExpanderRow {
    type Target = adw::ExpanderRow;

    fn deref(&self) -> &adw::ExpanderRow {
        &self.0
    }
}

/// Builds an [`ExpanderRow`].
#[derive(Default)]
pub struct ExpanderRowBuilder {
    title: Option<String>,
    subtitle: Option<String>,
    expanded: Option<bool>,
}

impl ExpanderRowBuilder {
    /// The title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The caption under the title.
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// Whether it starts open.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// The row.
    pub fn build(self) -> ExpanderRow {
        let row = ExpanderRow::new();
        if let Some(title) = self.title {
            row.set_title(&title);
        }
        if let Some(subtitle) = self.subtitle {
            row.set_subtitle(&subtitle);
        }
        if let Some(expanded) = self.expanded {
            row.set_expanded(expanded);
        }
        row
    }
}

/// Types `text` in a row and presses Return, as a user does.
#[cfg(test)]
pub fn type_and_return(row: &adw::EntryRow, text: &str) {
    let window = gtk::Window::builder().build();
    if row.root().is_none() {
        window.set_child(Some(row));
    }
    let field = row.delegate().and_downcast::<gtk::Text>().unwrap();
    // The row takes what is typed while its field has the focus.
    field.set_state_flags(gtk::StateFlags::FOCUS_WITHIN, false);
    field.set_text(text);
    field.emit_activate();
    window.destroy();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_shows_as_its_symbol_in_every_language() {
        use crate::i18n::{in_language, languages, tr};
        let units = [
            (Unit::Points, "Points from the text", "pt"),
            (Unit::Percent, "Percent of the outer radius", "%"),
            (Unit::Degrees, "Degrees, counterclockwise", "°"),
            (Unit::Seconds, "Seconds", "s"),
            (
                Unit::Length(crate::preferences::Units::Centimeters),
                "Centimeters",
                "cm",
            ),
        ];
        crate::with_gtk(move || {
            let languages = std::iter::once(None).chain(languages().into_iter().map(Some));
            for language in languages {
                in_language(language, || {
                    for (unit, hint, symbol) in units {
                        let symbol = match symbol {
                            "pt" | "s" | "cm" => tr(symbol),
                            other => other.to_owned(),
                        };
                        let row = SpinRow::with_range(0.0, 1.0, 1.0);
                        row.set_unit(unit, &tr(hint));
                        assert_eq!(row.subtitle().unwrap(), symbol, "{language:?} {hint}");
                        assert_eq!(row.tooltip_text().unwrap(), tr(hint));
                    }
                });
            }
        });
    }

    #[test]
    fn rows_with_handlers_are_freed() {
        // Review RV, batch 5: a row held itself in the handlers of its own
        // widgets, and rows built again for each document stayed.
        crate::with_gtk(|| {
            let action = ActionRow::new();
            action.connect_activated(|_| {});
            let action_root = action.widget().downgrade();
            drop(action);
            assert!(action_root.upgrade().is_none());
            let entry = EntryRow::new();
            entry.connect_apply(|_| {});
            let entry_root = entry.0.downgrade();
            drop(entry);
            assert!(entry_root.upgrade().is_none());
        });
    }

    #[test]
    fn b233_a_row_keeps_its_value_and_shows_one_line() {
        crate::with_gtk(|| {
            let group = Group::builder().title("Spacing").build();
            let spin = SpinRow::with_range(0.0, 10.0, 0.5);
            spin.set_title("Before Paragraph");
            spin.set_value(4.5);
            group.add(&spin);
            let shown = || {
                spin.lines()
                    .iter()
                    .map(|l| l.is_visible())
                    .collect::<Vec<_>>()
            };
            assert_eq!(shown(), [true, false]);
            spin.set_different(true);
            assert_eq!(shown(), [false, true]);
            // The number it had is a new value of all the objects.
            let asked = Rc::new(Cell::new(0));
            let count = asked.clone();
            spin.connect_value_notify(move |_| count.set(count.get() + 1));
            spin.type_different("4.5");
            spin.type_different("6");
            assert_eq!((spin.value(), asked.get()), (6.0, 2));
            // Hidden, it stays so for objects that differ and that do not.
            spin.set_visible(false);
            spin.set_different(false);
            assert_eq!(shown(), [false, false]);
            spin.set_visible(true);
            assert_eq!(shown(), [true, false]);

            let switch = SwitchRow::builder().title("Shadow").active(true).build();
            group.add(&switch);
            switch.set_different(true);
            assert!(!switch.switch.is_visible() && switch.is_visible());
            switch.choose_different(2);
            assert!(!switch.is_active());

            // The choices that a list gets later are those of its other list.
            let combo = ComboRow::builder().title("Language").build();
            group.add(&combo);
            combo.set_names(&["None", "German"]);
            combo.set_different(true);
            combo.set_names(&["None", "German", "Thai"]);
            assert_eq!(combo.different.get().unwrap().model().unwrap().n_items(), 4);
            combo.choose_different(3);
            assert_eq!(combo.selected(), 2);
        });
    }
}
