// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The cells that a chart shows, as references: those of each series, with its
//! place among the others, and those of the categories (NGRF-07,
//! C5-chart-references).

use std::rc::Rc;

use adw::prelude::*;
use desk_model::ChartField;
use desk_model::chart::Chart;

use super::controls::Controls;
use super::series_tab::Series;
use crate::editing::TextEditor;
use crate::editing::chart_series::drawn_series;
use crate::i18n::{n_, tr};
use crate::rows;

/// The fields of a series.
#[derive(Clone, Copy)]
enum Part {
    Value,
    X,
    Y,
    Size,
    Name,
}

impl Part {
    /// The field of a series of a chart; none for a chart of another kind.
    fn of(self, chart: &Chart, series: usize) -> Option<ChartField> {
        let mut points = chart.point_series().into_iter();
        let point = points.find(|point| point.y == series);
        Some(match self {
            Self::Value if chart.kind.has_x_values() => return None,
            Self::Value => ChartField::Values(series),
            Self::X => ChartField::Values(point?.x),
            Self::Y => ChartField::Values(point?.y),
            Self::Size => ChartField::Values(point?.size?),
            Self::Name => ChartField::Name(series),
        })
    }
}

/// The group Data of the series, or of the slices: the cells of the one that
/// shows, and its place.
pub(super) fn data(series: &Series) -> rows::Group {
    let controls = &series.controls;
    let group = controls.group(n_("Data"), |chart| chart.cells.is_some());
    for (title, part) in [
        (n_("Value"), Part::Value),
        (n_("X Value"), Part::X),
        (n_("Y Value"), Part::Y),
        (n_("Size"), Part::Size),
        (n_("Name"), Part::Name),
    ] {
        let chosen = series.chosen.clone();
        group.add(&cells(controls, title, move |chart| {
            // Several series share no cells.
            match chosen.of(chart)[..] {
                [one] => part.of(chart, one),
                _ => None,
            }
        }));
    }
    group.add(&order(series));
    group
}

/// The group of the cells of the categories, while `has` says that they show.
pub(super) fn categories(
    controls: &Rc<Controls>,
    has: impl Fn(&Chart) -> bool + 'static,
) -> rows::Group {
    let group = controls.group(n_("Label Cells"), move |chart| {
        chart.cells.is_some() && has(chart)
    });
    group.add(&cells(controls, n_("Labels"), |_| {
        Some(ChartField::Categories)
    }));
    group
}

/// The references of a field, with the button that chooses the cells of the
/// chart on the sheet.
fn cells(
    controls: &Rc<Controls>,
    title: &str,
    field: impl Fn(&Chart) -> Option<ChartField> + 'static,
) -> rows::EntryRow {
    let row = rows::EntryRow::builder().title(tr(title)).build();
    let field = Rc::new(field);
    let of = field.clone();
    let write = controls.does(move |editor, text: String| {
        if let Some(field) = editor.selected_chart().and_then(|chart| of(&chart)) {
            editor.write_chart_field(field, &text);
        }
    });
    row.connect_apply(move |row| write(row.text().to_string()));
    let button = gtk::Button::builder()
        .icon_name("desk-table-symbolic")
        .tooltip_text(tr("Choose the Cells"))
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    let choose = controls.does(|editor, ()| editor.edit_chart_references());
    button.connect_clicked(move |_| choose(()));
    row.add_suffix(&button);
    let shown = row.clone();
    controls.on_show(move |chart| {
        let text = field(chart).and_then(|field| field.text(chart));
        shown.set_visible(text.is_some());
        if let Some(text) = text.filter(|text| *text != shown.text()) {
            shown.set_text(&text);
        }
    });
    row
}

/// The place of a series among the others.
fn order(series: &Series) -> rows::ComboRow {
    let controls = &series.controls;
    let row = rows::ComboRow::builder()
        .title(tr("Order"))
        .model(&gtk::StringList::new(&[]))
        .build();
    let place = |chart: &Chart, chosen: &[usize]| match chosen {
        &[one] => drawn_series(chart).iter().position(|s| *s == one),
        _ => None,
    };
    let chosen = series.chosen.clone();
    let go = controls.does(move |editor: &TextEditor, to: u32| {
        let chart = editor.selected_chart();
        if let Some(from) = chart.and_then(|chart| place(&chart, &chosen.of(&chart))) {
            editor.order_series(from, to as usize);
        }
    });
    row.connect_selected_notify(move |row| go(row.selected()));
    let (chosen, shown) = (series.chosen.clone(), row.clone());
    controls.on_show(move |chart| {
        let at = place(chart, &chosen.of(chart));
        shown.set_sensitive(at.is_some());
        match at {
            Some(at) => {
                let places = 1..=drawn_series(chart).len();
                shown.set_names(&places.map(|place| place.to_string()).collect::<Vec<_>>());
                shown.set_selected(at as u32);
            }
            None => shown.set_names(&[tr("Multiple")]),
        }
    });
    row
}
