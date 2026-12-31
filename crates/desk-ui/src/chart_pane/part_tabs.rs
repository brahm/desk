// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tabs of the title and of the legend of a chart, while one of them is
//! chosen (T121, GRF-07, C5-chart-panes AC-59 and AC-60).

use std::cell::Cell;
use std::rc::Rc;

use desk_model::Fill;
use desk_model::chart::{Chart, ChartKind, ChartPart, DEFAULT_SHADOW};
use desk_model::table::{Border, HAlign, Rgba, Shadow};

use super::controls::{Controls, NO_FILL};
use super::shadow::{self, Cast, Change, Shown};
use super::text_rows::{Part, font};
use crate::i18n::{n_, tr};
use crate::rows;
use crate::tab_stops::{from_units, in_units, set_units};

const TITLE: &str = n_("Title");
const LEGEND: &str = n_("Legend");

/// The alignments of a title, as the buttons have them.
const ALIGNMENTS: [(HAlign, &str, &str); 4] = [
    (
        HAlign::Left,
        "format-justify-left-symbolic",
        n_("Align Left"),
    ),
    (
        HAlign::Center,
        "format-justify-center-symbolic",
        n_("Center"),
    ),
    (
        HAlign::Right,
        "format-justify-right-symbolic",
        n_("Align Right"),
    ),
    (
        HAlign::Justify,
        "format-justify-fill-symbolic",
        n_("Justify"),
    ),
];

/// The groups of the title and of the legend.
pub(super) struct PartTabs {
    /// The Title tab.
    pub(super) title: [rows::Group; 4],
    /// The Style tab of the legend.
    pub(super) legend: [rows::Group; 5],
    /// Its Arrange tab.
    pub(super) place: rows::Group,
}

impl PartTabs {
    pub(super) fn new(controls: &Rc<Controls>) -> Self {
        let title: Part = Rc::new(|_| Some(ChartPart::Title));
        let legend: Part = Rc::new(|_| Some(ChartPart::Legend));
        Self {
            title: [
                alignment(controls),
                letters(controls, &title),
                background(controls, TITLE, &title),
                text_shadow(controls, &title),
            ],
            legend: [
                letters(controls, &legend),
                background(controls, LEGEND, &legend),
                fill(controls),
                stroke(controls),
                legend_shadow(controls),
            ],
            place: place(controls),
        }
    }
}

fn group(title: &str) -> rows::Group {
    rows::Group::builder().title(tr(title)).build()
}

fn alignment(controls: &Rc<Controls>) -> rows::Group {
    // A title in the hole of a donut is in its middle.
    let own = controls.group(n_("Alignment"), |chart| {
        chart.kind != ChartKind::Donut || !chart.pie.title_in_middle
    });
    let buttons = ALIGNMENTS.map(|(_, icon, name)| {
        let button = adw::Toggle::builder().icon_name(icon).tooltip(tr(name));
        button.build()
    });
    own.add(&controls.toggles(
        n_("Alignment"),
        &buttons,
        TITLE,
        |chart| {
            let align = match chart.title_align {
                HAlign::Auto => HAlign::Center,
                align => align,
            };
            ALIGNMENTS.iter().position(|(own, ..)| *own == align)
        },
        |chart, at| chart.title_align = ALIGNMENTS[at].0,
    ));
    own
}

pub(super) fn letters(controls: &Rc<Controls>, part: &Part) -> rows::Group {
    let own = group(n_("Font"));
    font(controls, &own, part);
    own
}

/// What is behind the letters of a part.
pub(super) fn background(controls: &Rc<Controls>, name: &'static str, part: &Part) -> rows::Group {
    let own = group(n_("Text Background"));
    let (of, to) = (part.clone(), part.clone());
    controls.fill(
        &own,
        [n_("Fill"), NO_FILL],
        name,
        move |chart| Some(chart.text_of(of(chart)?).background.clone()),
        move |chart, fill: Option<Fill>| {
            if let Some(part) = to(chart) {
                chart.change_text(part, |text| text.background = fill.clone());
            }
        },
    );
    own
}

/// What the rows show of a shadow that is there or not.
fn shown(shadow: Option<Shadow>) -> Option<Shown> {
    Some(Shown {
        cast: shadow.map_or(Cast::None, |_| Cast::Each),
        together: false,
        look: shadow.unwrap_or(DEFAULT_SHADOW),
        differs: false,
    })
}

/// Changes a shadow that is there or not.
fn cast(shadow: &mut Option<Shadow>, change: Change) {
    match change {
        Change::Cast(Cast::None) => *shadow = None,
        Change::Cast(_) => *shadow = Some(shadow.unwrap_or(DEFAULT_SHADOW)),
        look => {
            if let Some(shadow) = shadow {
                look.of(shadow);
            }
        }
    }
}

pub(super) fn text_shadow(controls: &Rc<Controls>, part: &Part) -> rows::Group {
    let own = group(n_("Shadow"));
    let (of, to) = (part.clone(), part.clone());
    shadow::add_rows(
        controls,
        &own,
        move |chart| shown(chart.text_of(of(chart)?).shadow),
        move |chart, change| {
            if let Some(part) = to(chart) {
                chart.change_text(part, |text| cast(&mut text.shadow, change));
            }
        },
    );
    own
}

fn fill(controls: &Rc<Controls>) -> rows::Group {
    let own = group(n_("Fill"));
    controls.fill(
        &own,
        [n_("Fill"), NO_FILL],
        LEGEND,
        |chart| Some(chart.legend_look.fill.clone()),
        |chart, fill| chart.legend_look.fill = fill,
    );
    own
}

fn stroke(controls: &Rc<Controls>) -> rows::Group {
    let own = group(n_("Stroke"));
    let first = Border::solid(1_000, Rgba::BLACK);
    controls.line(
        &own,
        [
            n_("Stroke"),
            n_("Stroke Color"),
            n_("Stroke Width"),
            n_("None"),
        ],
        LEGEND,
        |chart| Some(chart.legend_look.stroke),
        move |chart, change| {
            chart.legend_look.stroke = change.of(chart.legend_look.stroke, first);
        },
    );
    own
}

fn legend_shadow(controls: &Rc<Controls>) -> rows::Group {
    let own = group(n_("Shadow"));
    shadow::add_rows(
        controls,
        &own,
        |chart| shown(chart.legend_look.shadow),
        |chart, change| cast(&mut chart.legend_look.shadow, change),
    );
    own
}

/// The width and the place of the legend, in the units of the preferences.
fn place(controls: &Rc<Controls>) -> rows::Group {
    let own = group(n_("Position"));
    let numbers = [
        (n_("Width"), "Resize"),
        (n_("X"), "Move"),
        (n_("Y"), "Move"),
    ];
    for (at, (title, name)) in numbers.into_iter().enumerate() {
        let row = crate::fill_rows::spin(&tr(title), 0.0, 1.0, 1.0);
        let units = Rc::new(Cell::new(None));
        let (editor, used) = (controls.editor(), units.clone());
        let change = controls.changes(name, |chart, place| chart.legend_look.place = place);
        row.connect_value_notify(move |row| {
            let legend = editor().and_then(|editor| editor.legend());
            if let (Some(legend), Some(units)) = (legend, used.get()) {
                let new = from_units(row.value(), units).to_pt() as f32;
                let (left, top, width, _) = legend.frame;
                change(Some(match at {
                    0 => legend.place(left, top, new),
                    1 => legend.place(new, top, width),
                    _ => legend.place(left, new, width),
                }));
            }
        });
        own.add(&row);
        let editor = controls.editor();
        controls.on_show(move |_: &Chart| {
            let Some(legend) = editor().and_then(|editor| editor.legend()) else {
                return;
            };
            let now = crate::preferences::get().units;
            let (left, top, width, height) = legend.frame;
            let (value, most) = match at {
                0 => (width, legend.chart.0),
                1 => (left, legend.chart.0 - width),
                _ => (top, legend.chart.1 - height),
            };
            units.set(Some(now));
            set_units(&row, now, 0.0, f64::from(most.max(value)));
            let value = in_units(desk_model::Length::from_pt(f64::from(value)), now);
            // The row keeps fewer digits than the place.
            if (row.value() - value).abs() > 10_f64.powi(-(row.digits() as i32)) / 2.0 {
                row.set_value(value);
            }
        });
    }
    own
}
