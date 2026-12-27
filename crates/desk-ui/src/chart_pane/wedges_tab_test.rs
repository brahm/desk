// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Wedges and the Segments tab, on the three surfaces (C5-chart-panes).

use adw::prelude::*;
use desk_model::chart::{Chart, ChartKind};
use desk_model::table::{Format, LineEnd};

use super::pane_test::{
    Pane, chart, choose, control, descendants, find, spin, switch, titles, write,
};
use crate::editing::TextEditor;
use crate::editing::surfaces_test::{changes, on_every_surface};

/// The tab of the slices of a new chart.
fn panes(editor: &TextEditor, kind: ChartKind, set: impl Fn(&mut Chart) + 'static) -> Pane {
    Pane::new(editor, 3, kind, set)
}

fn slide(pane: &Pane, title: &str, value: f64) {
    control::<gtk::Scale>(pane, title).set_value(value);
}

/// Clicks a choice of the list that the button of a row opens.
fn pick(pane: &Pane, title: &str, name: &str) {
    let list = control::<gtk::MenuButton>(pane, title).popover().unwrap();
    let named = |choice: &gtk::Button| {
        let parts = descendants(choice.upcast_ref()).into_iter();
        let mut labels = parts.filter_map(|part| part.downcast::<gtk::Label>().ok());
        labels.any(|label| label.label() == name)
    };
    let mut all = descendants(list.upcast_ref()).into_iter();
    let choice = all.find_map(|part| part.downcast::<gtk::Button>().ok().filter(named));
    choice.unwrap().emit_clicked();
}

/// C5-chart-panes AC-31, AC-32, AC-33. T122, T128.
#[test]
fn t128_the_labels_of_all_the_wedges_or_of_one() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let pane = panes(editor, ChartKind::Pie, |_| {});
            let what = format!("the labels of a pie on a {surface}");
            assert_eq!(
                titles(&pane),
                [
                    "Wedge",
                    "Data Point Names",
                    "Values",
                    "Distance from Center",
                    "Rotation Angle"
                ]
            );
            changes(editor, &what, || switch(&pane, "Data Point Names", true));
            changes(editor, &what, || switch(&pane, "Values", true));
            let shown = |s| {
                let chart = chart(editor);
                (chart.names_slice(s), chart.slice_number(s).format)
            };
            let percent = |shown: Option<Format>| matches!(shown, Some(Format::Percent { .. }));
            assert!((0..2).all(|s| shown(s).0 && percent(shown(s).1)));

            // One wedge has its own format and no name.
            choose(&pane, "Wedge", 1);
            assert!(find(&pane, "Rotation Angle").is_none());
            assert!(find(&pane, "Leader Lines").is_none());
            changes(editor, &what, || switch(&pane, "Data Point Names", false));
            changes(editor, &what, || choose(&pane, "Format", 0));
            changes(editor, &what, || write(&pane, "Suffix", " kg"));
            assert!(!shown(0).0 && !percent(shown(0).1));
            assert!(shown(1).0 && percent(shown(1).1));
            choose(&pane, "Wedge", 0);
            changes(editor, &what, || choose(&pane, "Format", 1));
        });
    });
}

/// C5-chart-panes AC-34, AC-35. T128, S132.
#[test]
fn t128_s132_the_lines_to_the_labels_and_the_place_of_the_wedges() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let pane = panes(editor, ChartKind::Pie, |chart| {
                chart.pie.series_names = true;
            });
            let what = format!("the wedges on a {surface}");
            changes(editor, &what, || {
                slide(&pane, "Distance from Center", 130.0);
            });
            assert_eq!(chart(editor).pie.label_distance, 130);
            changes(editor, &what, || choose(&pane, "Leader Lines", 1));
            changes(editor, &what, || choose(&pane, "Leader Lines", 2));
            changes(editor, &what, || spin(&pane, "Line Width", 2.0));
            changes(editor, &what, || pick(&pane, "Start", "Circle"));
            let leader = || chart(editor).pie.leader;
            assert_eq!(leader().unwrap().ends, (LineEnd::Circle, LineEnd::None));
            assert_eq!(leader().unwrap().line.width, 2000);
            assert!(leader().unwrap().angled);
            changes(editor, &what, || choose(&pane, "Leader Lines", 0));
            assert!(leader().is_none() && find(&pane, "Line Width").is_none());
            changes(editor, &what, || spin(&pane, "Rotation Angle", 45.0));

            // The distance of the wedges is that of all, or of one.
            let apart = || {
                let own = chart(editor);
                [0, 1].map(|s| own.style(s).explode)
            };
            let distance = || pane.all::<gtk::Scale>().pop().unwrap();
            changes(editor, &what, || distance().set_value(10.0));
            assert_eq!(apart(), [10, 10]);
            choose(&pane, "Wedge", 1);
            changes(editor, &what, || distance().set_value(40.0));
            assert_eq!(apart(), [40, 10]);
        });
    });
}

/// C5-chart-panes AC-31, AC-33, AC-35, AC-36. T128, T130.
#[test]
fn t130_the_segments_of_a_donut() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let pane = panes(editor, ChartKind::Donut, |chart| {
                chart.series[0].labels.show = true;
            });
            let what = format!("the segments on a {surface}");
            changes(editor, &what, || slide(&pane, "Inner Radius", 75.0));
            assert_eq!(chart(editor).inner_radius, 75);
            // It has the labels of a pie, and no distance between its segments.
            assert_eq!(pane.all::<gtk::Scale>().len(), 2);
            changes(editor, &what, || spin(&pane, "Rotation Angle", 90.0));
            choose(&pane, "Segment", 1);
            assert_eq!(pane.all::<gtk::Scale>().len(), 0);
            assert_eq!(titles(&pane)[..2], ["Segment", "Data Point Names"]);
        });
    });
}
