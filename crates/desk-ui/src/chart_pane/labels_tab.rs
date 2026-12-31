// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Labels tab: what the labels chosen in a chart show, and the look of
//! their text (T121, T122, C5-chart-panes AC-63).

use std::cell::Cell;
use std::rc::Rc;

use desk_model::chart::{AxisId, Chart, ChartPart};

use super::controls::Controls;
use super::part_tabs::{background, letters, text_shadow};
use super::series_tab::{Chosen, Series};
use super::text_rows::{NAME, Part};
use super::{axis_tab, series_tab, wedges_tab};
use crate::rows;

/// The labels chosen, as the rows need them.
#[derive(Clone)]
pub(super) struct Label {
    part: Rc<Cell<ChartPart>>,
    /// The axis, while they are of one.
    axis: Rc<Cell<AxisId>>,
    /// The series, while they are of one.
    series: Chosen,
}

impl Default for Label {
    fn default() -> Self {
        Self {
            part: Rc::new(Cell::new(ChartPart::Title)),
            axis: Rc::new(Cell::new(AxisId::Value)),
            series: Chosen::default(),
        }
    }
}

impl Label {
    /// Shows the labels chosen now.
    pub(super) fn follow(&self, part: ChartPart) {
        self.part.set(part);
        match part {
            ChartPart::Axis(axis) => self.axis.set(axis),
            ChartPart::Series(s) => self.series.follow(vec![s]),
            _ => {}
        }
    }
}

/// The groups of the tab. The first say what the labels show, each for labels
/// of its sort.
pub(super) fn groups(controls: &Rc<Controls>, label: &Label) -> Vec<rows::Group> {
    let series = Series {
        controls: controls.clone(),
        chosen: label.series.clone(),
    };
    type Sort = fn(&Chart, ChartPart) -> bool;
    let of_axis: Sort = |_, part| matches!(part, ChartPart::Axis(_));
    let of_series: Sort =
        |chart, part| matches!(part, ChartPart::Series(_)) && !chart.kind.is_round();
    let of_slice: Sort =
        |chart, part| matches!(part, ChartPart::Series(_)) && chart.kind.is_round();
    let [values, categories] = axis_tab::label_groups(controls, &label.axis);
    let [bubbles, points] = series_tab::label_groups(&series);
    let sorts = [
        (values, of_axis),
        (categories, of_axis),
        (bubbles, of_series),
        (points, of_series),
        (wedges_tab::labels(&series), of_slice),
        (series_tab::summary_labels(controls, false), |_, part| {
            part == ChartPart::Summary
        }),
    ];
    let mut all = Vec::new();
    for (group, sort) in sorts {
        let (widget, part) = (group.widget().clone(), label.part.clone());
        // After what the group itself says of the chart.
        controls.on_show(move |chart| {
            if !sort(chart, part.get()) {
                gtk::prelude::WidgetExt::set_visible(&widget, false);
            }
        });
        all.push(group);
    }
    let own = label.part.clone();
    let part: Part = Rc::new(move |_| Some(own.get()));
    all.extend([
        letters(controls, &part),
        background(controls, NAME, &part),
        text_shadow(controls, &part),
    ]);
    all
}
