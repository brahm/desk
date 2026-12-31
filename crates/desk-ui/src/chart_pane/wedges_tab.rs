// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Wedges tab of a pie and the Segments tab of a donut: the labels of the
//! slices, the lines that lead to them, and how the slices stand. The list at
//! the top chooses one slice, or all of them.

use std::rc::Rc;

use adw::prelude::*;
use desk_model::chart::{Chart, ChartKind, LeaderLines};
use desk_model::table::LineEnd;

use super::controls::Numbers;
use super::series_tab::{Series, style_of};
use crate::i18n::{n_, tr};
use crate::rows;

/// The groups of the tab, after the list of the slices.
pub(super) fn groups(series: &Series) -> [rows::Group; 6] {
    [
        inner_radius(series),
        labels(series),
        label_options(series),
        leader_lines(series),
        position(series, n_("Wedge Position"), ChartKind::Pie),
        position(series, n_("Segment Position"), ChartKind::Donut),
    ]
}

/// A group of what all the slices share, which goes while one is chosen.
fn of_all(series: &Series, title: &str, has: impl Fn(&Chart) -> bool + 'static) -> rows::Group {
    let chosen = series.chosen.clone();
    series
        .controls
        .group(title, move |chart| chosen.is_all(chart) && has(chart))
}

fn inner_radius(series: &Series) -> rows::Group {
    const NAME: &str = n_("Inner Radius");
    let group = of_all(series, NAME, |chart| chart.kind == ChartKind::Donut);
    let radius = series.controls.slider(
        NAME,
        (0.0, 95.0),
        NAME,
        |chart| Some(f64::from(chart.inner_radius)),
        |chart, radius| chart.inner_radius = radius.round() as u8,
    );
    group.add(radius.row());
    group
}

/// What the labels of the slices show.
pub(super) fn labels(series: &Series) -> rows::Group {
    const NAME: &str = n_("Value Labels");
    let group = series.controls.group(n_("Labels"), |_| true);
    group.add(&series.switch_of(
        n_("Data Point Names"),
        NAME,
        |chart, s, _| Some(chart.names_slice(s)),
        |chart, s, on| {
            chart.split_slice_labels();
            style_of(chart, s).labels.series_name = on;
        },
    ));
    group.add(&series.switch(
        n_("Values"),
        NAME,
        |_, _, style| Some(style.labels.show),
        |style, on| style.labels.show = on,
    ));
    let chosen = series.chosen.clone();
    series.controls.numbers(
        &group,
        series.all(|chart, s, style| style.labels.show.then(|| chart.slice_number(s))),
        move |chart| {
            chart.split_slice_labels();
            let chosen = chosen.of(chart);
            let styles = chart.styles_mut().iter_mut().enumerate();
            styles
                .filter(|(s, style)| chosen.contains(s) && style.labels.show)
                .map(|(_, style)| &mut style.labels.number)
                .collect()
        },
    );
    group
}

fn label_options(series: &Series) -> rows::Group {
    let group = of_all(series, n_("Label Options"), has_labels);
    let distance = series.controls.slider(
        n_("Distance from Center"),
        (0.0, 200.0),
        n_("Label Position"),
        |chart| Some(f64::from(chart.pie.label_distance)),
        |chart, distance| chart.pie.label_distance = distance.round() as u16,
    );
    group.add(distance.row());
    group
}

/// Whether a slice has a label.
fn has_labels(chart: &Chart) -> bool {
    let mut all = 0..chart.series_count();
    all.any(|s| chart.names_slice(s) || chart.style(s).labels.show)
}

fn leader_lines(series: &Series) -> rows::Group {
    const NAME: &str = n_("Leader Lines");
    let controls = &series.controls;
    let group = of_all(series, NAME, has_labels);
    group.add(&controls.combo(
        NAME,
        &[n_("None"), n_("Straight"), n_("Angled")],
        NAME,
        |chart| {
            let leader = chart.pie.leader.as_ref();
            Some(leader.map_or(0, |own| 1 + usize::from(own.angled)))
        },
        |chart, at| {
            chart.pie.leader = (at > 0).then(|| LeaderLines {
                angled: at == 2,
                ..chart.pie.leader.take().unwrap_or_default()
            });
        },
    ));
    controls.line(
        &group,
        [n_("Line"), n_("Line Color"), n_("Line Width")],
        Some(n_("None")),
        NAME,
        |chart| Some(Some(chart.pie.leader.as_ref()?.line)),
        |chart, change| {
            chart.pie.leader = chart.pie.leader.take().and_then(|own| {
                let line = change.of(Some(own.line), own.line)?;
                Some(LeaderLines { line, ..own })
            });
        },
    );
    type Part = fn(&mut LeaderLines) -> &mut LineEnd;
    let ends: [(&str, Part); 2] = [
        (n_("Start"), |own| &mut own.ends.0),
        (n_("End"), |own| &mut own.ends.1),
    ];
    for (title, part) in ends {
        let row = crate::ready::end_row(&tr(title));
        let change = controls.changes(NAME, move |chart, end| {
            if let Some(own) = &mut chart.pie.leader {
                *part(own) = end;
            }
        });
        let from = Rc::downgrade(&row);
        row.connect_changed(move || {
            if let Some(row) = from.upgrade() {
                change(row.value());
            }
        });
        group.add(row.row());
        controls.on_show(move |chart| {
            let mut leader = chart.pie.leader.clone();
            row.row().set_visible(leader.is_some());
            if let Some(own) = &mut leader {
                row.set_value(*part(own));
            }
        });
    }
    group
}

/// How the slices stand: how far each is from the center, a row that only a
/// pie has, and how all of them are turned.
fn position(series: &Series, title: &str, kind: ChartKind) -> rows::Group {
    let chosen = series.chosen.clone();
    let group = series.controls.group(title, move |chart| {
        chart.kind == kind && (kind == ChartKind::Pie || chosen.is_all(chart))
    });
    if kind == ChartKind::Pie {
        let distance = series.slider(
            n_("Distance from Center"),
            (0.0, 100.0),
            n_("Wedge Position"),
            |_, _, style| Some(f64::from(style.explode)),
            |style, distance| style.explode = distance.round() as u8,
        );
        group.add(distance.row());
    }
    let chosen = series.chosen.clone();
    let degrees = Numbers {
        range: (0.0, 359.0),
        step: 5.0,
        unit: Some((rows::Unit::Degrees, n_("Degrees, clockwise"))),
    };
    group.add(&series.controls.spin(
        n_("Rotation Angle"),
        &degrees,
        n_("Rotate"),
        move |chart| {
            let all = chosen.is_all(chart);
            all.then_some(f64::from(chart.pie.rotation))
        },
        |chart, angle| chart.pie.rotation = angle.round() as u16,
    ));
    group
}
