// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the tests of the tabs of a chart share: the rows in sight of a tab, by
//! their titles.

use std::rc::Rc;

use adw::prelude::*;
use desk_model::Length;
use desk_model::chart::{Chart, ChartKind};

use super::ChartGroups;
use crate::editing::TextEditor;

/// Lets GTK work until something is so.
pub(super) fn until(done: impl Fn() -> bool) {
    while !done() {
        gtk::glib::MainContext::default().iteration(true);
    }
}

/// The grids of pictures in a widget.
pub(super) fn pages(of: &gtk::Widget) -> Vec<gtk::FlowBox> {
    let all = descendants(of).into_iter();
    all.filter_map(|widget| widget.downcast().ok()).collect()
}

/// The place of the group Chart Font alone.
pub(super) const FONT: usize = 9;

/// The places of the Title tab, and of the two tabs of the legend.
pub(super) const TITLE: usize = 10;
pub(super) const LEGEND: usize = TITLE + 1;
pub(super) const LEGEND_PLACE: usize = TITLE + 2;

/// The place of the Labels tab.
pub(super) const LABELS: usize = LEGEND_PLACE + 1;

/// The places of the tab of error bars, and of that of the other lines.
pub(super) const BARS: usize = LABELS + 1;
pub(super) const LINE: usize = LABELS + 2;

/// A tab of a new chart.
pub(super) struct Pane {
    groups: Rc<ChartGroups>,
    tab: usize,
}

impl Pane {
    /// The tab at a place, of a chart of a kind that is inserted and changed as
    /// `set` says.
    pub(super) fn new(
        editor: &TextEditor,
        tab: usize,
        kind: ChartKind,
        set: impl Fn(&mut Chart) + 'static,
    ) -> Self {
        editor.insert_chart(kind);
        // With no window to say how much of the page is in sight, it is tiny.
        editor.set_object("Resize", |chart| {
            (chart.frame.width, chart.frame.height) =
                (Length::from_pt(360.0), Length::from_pt(240.0));
        });
        editor.change_chart("Chart Type", set);
        let of = editor.clone();
        let groups = ChartGroups::new(Rc::new(move || Some(of.clone())));
        match tab {
            BARS | LINE => drop(groups.line_tabs()),
            LABELS => drop(groups.labels_tab()),
            TITLE.. => drop(groups.part_tabs()),
            _ => {}
        }
        groups.show(editor);
        Self { groups, tab }
    }

    /// Chooses one series, as a click on it does.
    pub(super) fn choose_one(&self, editor: &TextEditor, s: usize) {
        editor.choose_series(vec![s]);
        self.show(editor);
    }

    pub(super) fn show(&self, editor: &TextEditor) {
        self.groups.show(editor);
    }

    /// Whether the rows of an interactive chart show.
    pub(super) fn is_interactive(&self) -> bool {
        self.groups.interactive.widget().get_visible()
    }

    /// The widgets of a type in sight.
    pub(super) fn all<T: IsA<gtk::Widget>>(&self) -> Vec<T> {
        let all = self.in_sight().into_iter();
        all.filter_map(|widget| widget.downcast::<T>().ok())
            .collect()
    }

    /// The first of them.
    pub(super) fn first<T: IsA<gtk::Widget>>(&self) -> T {
        self.all::<T>().remove(0)
    }

    /// What is in sight of the tab; of the Chart tab, only the group Chart and
    /// those of what the kind of chart has.
    pub(super) fn in_sight(&self) -> Vec<gtk::Widget> {
        fn visible(widget: &gtk::Widget) -> Vec<gtk::Widget> {
            if !widget.is_visible() && !widget.get_visible() {
                return Vec::new();
            }
            let mut all = vec![widget.clone()];
            let mut child = widget.first_child();
            while let Some(c) = child {
                child = c.next_sibling();
                all.extend(visible(&c));
            }
            all
        }
        let groups = match self.tab {
            0 => {
                let own = self.groups.kind_groups.iter();
                own.chain([&self.groups.chart, &self.groups.interactive])
                    .collect()
            }
            FONT => vec![&self.groups.font_group],
            TITLE | LEGEND | LEGEND_PLACE => self.groups.part_tabs()[self.tab - TITLE].clone(),
            LABELS => self.groups.labels_tab(),
            BARS | LINE => self.groups.line_tabs()[self.tab - BARS].clone(),
            tab => self.groups.tabs()[tab].clone(),
        };
        groups
            .iter()
            .flat_map(|group| visible(group.widget().upcast_ref()))
            .collect()
    }
}

pub(super) fn descendants(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut all = vec![widget.clone()];
    let mut child = widget.first_child();
    while let Some(c) = child {
        child = c.next_sibling();
        all.extend(descendants(&c));
    }
    all
}

/// The titles of the rows in sight in the groups after Chart Font.
pub(super) fn titles(pane: &Pane) -> Vec<String> {
    let chart = pane.groups.chart.widget().clone().upcast::<gtk::Widget>();
    pane.in_sight()
        .iter()
        .filter(|widget| !widget.is_ancestor(&chart))
        .filter_map(|widget| widget.downcast_ref::<adw::PreferencesRow>())
        .map(|row| row.title().to_string())
        .collect()
}

/// The row in sight with a title.
pub(super) fn find(pane: &Pane, title: &str) -> Option<adw::ActionRow> {
    pane.in_sight()
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::ActionRow>().ok())
        .find(|row| row.title() == title)
}

/// The control of a type in the row with a title.
pub(super) fn control<T: IsA<gtk::Widget>>(pane: &Pane, title: &str) -> T {
    let row = find(pane, title).unwrap_or_else(|| panic!("no {title}: {:?}", titles(pane)));
    let all = descendants(row.upcast_ref());
    all.into_iter()
        .find_map(|widget| widget.downcast::<T>().ok())
        .unwrap()
}

pub(super) fn switch(pane: &Pane, title: &str, on: bool) {
    control::<gtk::Switch>(pane, title).set_active(on);
}

pub(super) fn spin(pane: &Pane, title: &str, value: f64) {
    control::<adw::SpinRow>(pane, title).set_value(value);
}

pub(super) fn choose(pane: &Pane, title: &str, at: u32) {
    control::<gtk::DropDown>(pane, title).set_selected(at);
}

pub(super) fn toggle(pane: &Pane, title: &str, at: u32) {
    control::<adw::ToggleGroup>(pane, title).set_active(at);
}

pub(super) fn chart(editor: &TextEditor) -> Chart {
    (*editor.selected_chart().unwrap()).clone()
}

/// Types in the line of text with a title, and ends it with Enter.
pub(super) fn write(pane: &Pane, title: &str, text: &str) {
    let mut rows = pane.in_sight().into_iter();
    let row = rows.find_map(|widget| {
        let row = widget.downcast::<adw::EntryRow>().ok()?;
        (row.title() == title).then_some(row)
    });
    let row = row.unwrap_or_else(|| panic!("no {title}: {:?}", titles(pane)));
    row.set_text(text);
    row.emit_by_name::<()>("entry-activated", &[]);
}

/// Presses the row that is a button with a title.
pub(super) fn press(pane: &Pane, title: &str) {
    let mut rows = pane.in_sight().into_iter();
    let row = rows.find_map(|widget| {
        let row = widget.downcast::<adw::ButtonRow>().ok()?;
        (row.title() == title).then_some(row)
    });
    row.unwrap().emit_by_name::<()>("activated", &[]);
}

/// Presses the button in a row that the tooltip names.
pub(super) fn button(row: &impl IsA<gtk::Widget>, tip: &str) {
    let button = descendants(row.upcast_ref())
        .into_iter()
        .find_map(|widget| {
            let button = widget.downcast::<gtk::Button>().ok()?;
            (button.tooltip_text().as_deref() == Some(tip)).then_some(button)
        });
    button.unwrap().emit_clicked();
}

/// Turns one of the buttons of the row Style.
pub(super) fn turn(pane: &Pane, name: &str) {
    let row = find(pane, "Style").unwrap();
    let mut all = descendants(row.upcast_ref()).into_iter();
    let button = all.find_map(|part| {
        let button = part.downcast::<gtk::ToggleButton>().ok()?;
        (button.tooltip_text().as_deref() == Some(name)).then_some(button)
    });
    let button = button.unwrap();
    button.set_active(!button.is_active());
}
