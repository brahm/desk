// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The rows of the panes of a chart, each made of what it shows of a chart
//! and of what it changes in it. A row that has nothing to show of a chart
//! is not there for it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use desk_model::Fill;
use desk_model::chart::Chart;
use desk_model::table::Border;

use crate::editing::TextEditor;
use crate::fill_rows::{FillRows, Kind};
use crate::formatting::EditorOf;
use crate::graphic_pane::BLUE;
use crate::i18n::tr;
use crate::rows;
use crate::table_lines::{Change, LineRows};

/// What shows a chart in a row.
type Show = Box<dyn Fn(&Chart)>;

/// What a change does after it.
type After = Box<dyn Fn(&TextEditor)>;

/// The rows of the panes, with the editor whose chart they change.
pub(super) struct Controls {
    editor: EditorOf,
    updating: Cell<bool>,
    shows: RefCell<Vec<Show>>,
    after: RefCell<Option<After>>,
}

/// What a spin row takes: the least and the most, the step, and the unit with
/// what it means.
pub(super) struct Numbers {
    pub(super) range: (f64, f64),
    pub(super) step: f64,
    pub(super) unit: Option<(rows::Unit, &'static str)>,
}

impl Controls {
    pub(super) fn new(editor: EditorOf) -> Rc<Self> {
        Rc::new(Self {
            editor,
            updating: Cell::new(false),
            shows: RefCell::new(Vec::new()),
            after: RefCell::new(None),
        })
    }

    /// Calls `after` when a row has changed the chart.
    pub(super) fn connect_changed(&self, after: impl Fn(&TextEditor) + 'static) {
        *self.after.borrow_mut() = Some(Box::new(after));
    }

    /// Shows a chart in every row.
    pub(super) fn show(&self, chart: &Chart) {
        let was = self.updating.replace(true);
        for show in self.shows.borrow().iter() {
            show(chart);
        }
        self.updating.set(was);
    }

    pub(super) fn on_show(&self, show: impl Fn(&Chart) + 'static) {
        self.shows.borrow_mut().push(Box::new(show));
    }

    /// What a row calls with its new value: a step of the history that changes
    /// the chart, but not while the rows show one.
    pub(super) fn changes<T: 'static>(
        self: &Rc<Self>,
        name: &'static str,
        set: impl Fn(&mut Chart, T) + 'static,
    ) -> impl Fn(T) + 'static {
        let weak = Rc::downgrade(self);
        move |value| {
            let Some(this) = weak.upgrade().filter(|this| !this.updating.get()) else {
                return;
            };
            let Some(editor) = (this.editor)() else {
                return;
            };
            editor.change_chart(name, |chart| set(chart, value));
            if let Some(after) = this.after.borrow().as_ref() {
                after(&editor);
            }
        }
    }

    /// A group, there for the charts that `has` says.
    pub(super) fn group(&self, title: &str, has: impl Fn(&Chart) -> bool + 'static) -> rows::Group {
        let group = rows::Group::builder().title(tr(title)).build();
        let widget = group.widget().downgrade();
        self.on_show(move |chart| {
            if let Some(group) = widget.upgrade() {
                group.set_visible(has(chart));
            }
        });
        group
    }

    pub(super) fn switch(
        self: &Rc<Self>,
        title: &str,
        name: &'static str,
        get: impl Fn(&Chart) -> Option<bool> + 'static,
        set: impl Fn(&mut Chart, bool) + 'static,
    ) -> rows::SwitchRow {
        let row = rows::SwitchRow::builder().title(tr(title)).build();
        let change = self.changes(name, set);
        row.connect_active_notify(move |row| change(row.is_active()));
        let shown = row.clone();
        self.on_show(move |chart| {
            let on = get(chart);
            shown.set_visible(on.is_some());
            if let Some(on) = on.filter(|on| *on != shown.is_active()) {
                shown.set_active(on);
            }
        });
        row
    }

    pub(super) fn combo(
        self: &Rc<Self>,
        title: &str,
        items: &[&str],
        name: &'static str,
        get: impl Fn(&Chart) -> Option<usize> + 'static,
        set: impl Fn(&mut Chart, usize) + 'static,
    ) -> rows::ComboRow {
        let names: Vec<String> = items.iter().map(|item| tr(item)).collect();
        let row = crate::fill_rows::combo(&tr(title), &names);
        let change = self.changes(name, set);
        row.connect_selected_notify(move |row| change(row.selected() as usize));
        let shown = row.clone();
        self.on_show(move |chart| {
            let at = get(chart);
            shown.set_visible(at.is_some());
            if let Some(at) = at.filter(|at| *at != shown.selected() as usize) {
                shown.set_selected(at as u32);
            }
        });
        row
    }

    pub(super) fn spin(
        self: &Rc<Self>,
        title: &str,
        numbers: &Numbers,
        name: &'static str,
        get: impl Fn(&Chart) -> Option<f64> + 'static,
        set: impl Fn(&mut Chart, f64) + 'static,
    ) -> rows::SpinRow {
        let (least, most) = numbers.range;
        let row = crate::fill_rows::spin(&tr(title), least, most, numbers.step);
        if let Some((unit, hint)) = numbers.unit {
            row.set_unit(unit, &tr(hint));
        }
        let change = self.changes(name, set);
        row.connect_value_notify(move |row| change(row.value()));
        let shown = row.clone();
        self.on_show(move |chart| {
            let value = get(chart);
            shown.set_visible(value.is_some());
            if let Some(value) = value {
                rows::set_value(&shown, value);
            }
        });
        row
    }

    /// A few choices side by side, each with its name and what it does.
    pub(super) fn buttons(
        self: &Rc<Self>,
        title: &str,
        items: &[(&str, &str)],
        name: &'static str,
        get: impl Fn(&Chart) -> Option<usize> + 'static,
        set: impl Fn(&mut Chart, usize) + 'static,
    ) -> rows::ActionRow {
        let group = adw::ToggleGroup::builder()
            .valign(gtk::Align::Center)
            .can_shrink(false)
            .build();
        for (item, tip) in items {
            let toggle = adw::Toggle::builder().label(tr(item)).tooltip(tr(tip));
            group.add(toggle.build());
        }
        let row = rows::ActionRow::builder().title(tr(title)).build();
        row.add_suffix(&group);
        let change = self.changes(name, set);
        group.connect_active_notify(move |group| change(group.active() as usize));
        let shown = row.clone();
        self.on_show(move |chart| {
            let at = get(chart);
            shown.set_visible(at.is_some());
            if let Some(at) = at.filter(|at| *at != group.active() as usize) {
                group.set_active(at as u32);
            }
        });
        row
    }

    /// A share in percent, with a slider and its field.
    pub(super) fn slider(
        self: &Rc<Self>,
        title: &str,
        (least, most): (f64, f64),
        name: &'static str,
        get: impl Fn(&Chart) -> Option<f64> + 'static,
        set: impl Fn(&mut Chart, f64) + 'static,
    ) -> Rc<rows::SliderRow> {
        let row = rows::SliderRow::written(&tr(title), least, most, rows::PERCENT);
        row.connect_changed(self.changes(name, set));
        let shown = row.clone();
        self.on_show(move |chart| {
            let value = get(chart);
            shown.set_visible(value.is_some());
            if let Some(value) = value {
                shown.show(value);
            }
        });
        row
    }

    /// The rows of a line: its kind, its color and its width, named in this
    /// order, and then what no line is called.
    pub(super) fn line(
        self: &Rc<Self>,
        group: &rows::Group,
        [style, color, width, none]: [&str; 4],
        name: &'static str,
        get: impl Fn(&Chart) -> Option<Option<Border>> + 'static,
        set: impl Fn(&mut Chart, Change) + 'static,
    ) {
        let line = Rc::new(LineRows::new([style, color, width], none));
        for row in line.rows() {
            group.add(row);
        }
        let change = Rc::new(self.changes(name, set));
        LineRows::connect(&line, |line| line, move |_, new| change(new));
        self.on_show(move |chart| match get(chart) {
            Some(shown) => {
                line.set_visible(true);
                line.show([shown]);
            }
            None => line.set_visible(false),
        });
    }

    /// The rows of a fill, which can be none.
    pub(super) fn fill(
        self: &Rc<Self>,
        group: &rows::Group,
        title: &str,
        name: &'static str,
        get: impl Fn(&Chart) -> Option<Fill> + 'static,
        set: impl Fn(&mut Chart, Option<Fill>) + 'static,
    ) -> Rc<FillRows> {
        // In the order of Numbers 16.0 (NS-0453).
        let kinds = [
            Kind::Plain,
            Kind::Color,
            Kind::Gradient,
            Kind::Advanced,
            Kind::Image,
            Kind::TintedImage,
        ];
        let fill = FillRows::new(&kinds, &tr("No Fill"));
        fill.set_title(&tr(title));
        for row in fill.rows() {
            group.add(row);
        }
        let change = self.changes(name, set);
        let weak = Rc::downgrade(&fill);
        fill.connect_changed(move || {
            if let Some(fill) = weak.upgrade() {
                change(fill.value());
            }
        });
        let shown = fill.clone();
        self.on_show(move |chart| shown.show(get(chart).as_ref(), BLUE));
        fill
    }
}
