// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The commands that show and hide the parts of a chart: those of Format >
//! Chart of iWork (NS-0197 to NS-0200, NS-1166). Each says Show or Hide, as the
//! chart has the part or not, in the context menu and in Search Commands.

use desk_model::Chart;
use desk_model::chart::AxisId;
use gtk::gio;

use crate::chart_pane::{axis_tab, chart_tab};
use crate::commands;
use crate::editing::chart_series::drawn_series;
use crate::i18n::{n_, tr};

/// A part of a chart that a command shows and hides.
pub(crate) struct Part {
    /// The action of the window, without its prefix.
    pub action: &'static str,
    /// The command while the part shows. The register has it while it does not.
    hide: &'static str,
    /// The step of the history, the same as that of its row in the Inspector.
    pub step: &'static str,
    /// Whether the chart shows it; none for a chart that never has it.
    pub shown: fn(&Chart) -> Option<bool>,
    pub show: fn(&mut Chart, bool),
}

/// The parts, in the order of the menu of iWork. The first three are in the
/// context menu too.
pub(crate) const PARTS: [Part; 11] = [
    Part {
        action: "chart-title",
        hide: n_("Hide _Title"),
        step: "Title",
        shown: |chart| Some(chart.title.is_some()),
        show: |chart, on| chart.title = on.then(|| tr("Title")),
    },
    Part {
        action: "chart-legend",
        hide: n_("Hide Le_gend"),
        step: "Legend",
        shown: |chart| Some(chart.legend),
        show: |chart, on| chart.legend = on,
    },
    Part {
        action: "chart-border",
        hide: n_("Hide _Border"),
        step: "Borders",
        shown: chart_tab::border_shown,
        show: chart_tab::show_border,
    },
    Part {
        action: "chart-y-name",
        hide: n_("Hide Y Axis Name"),
        step: "Axis Name",
        shown: |chart| axis_tab::name_shown(chart, upright(chart)?),
        show: |chart, on| show_name(chart, upright(chart), on),
    },
    Part {
        action: "chart-y-labels",
        hide: n_("Hide Y Axis Labels"),
        step: "Value Labels",
        shown: |chart| Some(axis_tab::labels_shown(chart, upright(chart)?)),
        show: |chart, on| show_labels(chart, upright(chart), on),
    },
    Part {
        action: "chart-y2-name",
        hide: n_("Hide Y2 Axis Name"),
        step: "Axis Name",
        shown: |chart| axis_tab::name_shown(chart, second(chart)?),
        show: |chart, on| show_name(chart, second(chart), on),
    },
    Part {
        action: "chart-y2-labels",
        hide: n_("Hide Y2 Axis Labels"),
        step: "Value Labels",
        shown: |chart| Some(axis_tab::labels_shown(chart, second(chart)?)),
        show: |chart, on| show_labels(chart, second(chart), on),
    },
    Part {
        action: "chart-x-name",
        hide: n_("Hide X Axis Name"),
        step: "Axis Name",
        shown: |chart| axis_tab::name_shown(chart, level(chart)?),
        show: |chart, on| show_name(chart, level(chart), on),
    },
    Part {
        action: "chart-x-labels",
        hide: n_("Hide X Axis Labels"),
        step: "Category Labels",
        shown: |chart| Some(axis_tab::labels_shown(chart, level(chart)?)),
        show: |chart, on| show_labels(chart, level(chart), on),
    },
    Part {
        action: "chart-series-names",
        hide: n_("Hide Series Names"),
        step: "Series Names",
        shown: axis_tab::series_names_shown,
        show: |chart, on| chart.category_axis.series_names = on,
    },
    Part {
        action: "chart-value-labels",
        hide: n_("Hide Series Value Labels"),
        step: "Value Labels",
        shown: |chart| {
            let mut series = drawn_series(chart).into_iter();
            Some(series.all(|s| chart.style(s).labels.show))
        },
        show: |chart, on| {
            let drawn = drawn_series(chart);
            for (s, style) in chart.styles_mut().iter_mut().enumerate() {
                if drawn.contains(&s) {
                    style.labels.show = on;
                }
            }
        },
    },
];

/// The axis that stands: that of the values, or of the categories of bars
/// that lie.
fn upright(chart: &Chart) -> Option<AxisId> {
    of_the_chart(
        chart,
        match chart.kind.is_horizontal() {
            true => AxisId::Category,
            false => AxisId::Value,
        },
    )
}

/// The axis along the foot of the chart.
fn level(chart: &Chart) -> Option<AxisId> {
    of_the_chart(
        chart,
        match () {
            () if chart.kind.is_horizontal() => AxisId::Value,
            () if chart.kind.has_x_values() => AxisId::X,
            () => AxisId::Category,
        },
    )
}

/// The axis on the right of a chart with two.
fn second(chart: &Chart) -> Option<AxisId> {
    of_the_chart(chart, AxisId::Second)
}

fn of_the_chart(chart: &Chart, axis: AxisId) -> Option<AxisId> {
    chart.axes().contains(&axis).then_some(axis)
}

fn show_name(chart: &mut Chart, axis: Option<AxisId>, on: bool) {
    if let Some(axis) = axis {
        axis_tab::show_name(chart, axis, on);
    }
}

fn show_labels(chart: &mut Chart, axis: Option<AxisId>, on: bool) {
    if let Some(axis) = axis {
        axis_tab::show_labels(chart, axis, on);
    }
}

/// The commands on a chart that no other menu of Search Commands has.
pub(crate) fn search_menu(chart: Option<&Chart>) -> gio::Menu {
    let menu = menu(chart, &PARTS);
    let types = crate::chart_types::change_menu();
    menu.append_submenu(Some(&commands::label("win.chart-type")), &types);
    menu.append_item(&commands::item("win.copy-as-pdf"));
    menu
}

/// The commands on `parts`, each named by what it does to `chart`.
pub(crate) fn menu(chart: Option<&Chart>, parts: &[Part]) -> gio::Menu {
    let menu = gio::Menu::new();
    for part in parts {
        let action = format!("win.{}", part.action);
        let hides = chart.and_then(part.shown) == Some(true);
        menu.append_item(&match hides {
            true => commands::item_as(&action, &tr(part.hide)),
            false => commands::item(&action),
        });
    }
    menu
}
