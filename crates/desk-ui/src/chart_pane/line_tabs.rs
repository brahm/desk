// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tab of the error bars, of the trendline or of the reference line
//! chosen in a chart (T124, T125, C5-chart-panes AC-65).

use std::cell::Cell;
use std::rc::Rc;

use desk_model::LineEnd;
use desk_model::chart::Element;

use super::controls::Controls;
use super::part_tabs::{cast, group, shown};
use super::shadow;
use crate::i18n::n_;
use crate::ready::line_end_title;
use crate::rows;

/// The line chosen, as the rows need it.
pub(super) type Line = Rc<Cell<Element>>;

/// Bar Style of the error bars, the Stroke of the others, and the Shadow of
/// them all.
pub(super) fn groups(controls: &Rc<Controls>, line: &Line) -> [rows::Group; 3] {
    let bars = group(n_("Bar Style"));
    let (of, to) = (line.clone(), line.clone());
    bars.add(&controls.combo(
        n_("Ends"),
        &LineEnd::ALL.map(line_end_title),
        n_("Error Bars"),
        move |chart| {
            let ends = chart.error_bars(of.get())?.ends;
            LineEnd::ALL.iter().position(|own| *own == ends)
        },
        move |chart, at| chart.set_error_ends(to.get(), LineEnd::ALL[at]),
    ));
    let names = [n_("Line"), n_("Line Color"), n_("Line Width")];
    stroke(controls, &bars, line, names, n_("Error Bars"));

    let other = group(n_("Stroke"));
    let names = [n_("Stroke"), n_("Stroke Color"), n_("Stroke Width")];
    stroke(controls, &other, line, names, n_("Stroke"));

    let below = group(n_("Shadow"));
    let (of, to) = (line.clone(), line.clone());
    shadow::add_rows(
        controls,
        &below,
        move |chart| shown(chart.line_of(of.get())?.shadow),
        move |chart, change| {
            chart.change_line_of(to.get(), |line| cast(&mut line.shadow, change));
        },
    );
    [bars, other, below]
}

/// The kind, the color and the width of the line.
fn stroke(
    controls: &Rc<Controls>,
    group: &rows::Group,
    line: &Line,
    names: [&str; 3],
    name: &'static str,
) {
    let (of, to) = (line.clone(), line.clone());
    controls.line(
        group,
        names,
        None,
        name,
        move |chart| Some(Some(chart.line_of(of.get())?.line)),
        move |chart, change| {
            chart.change_line_of(to.get(), |own| {
                own.line = change.of(Some(own.line), own.line).unwrap_or(own.line);
            });
        },
    );
}
