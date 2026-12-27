// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Series tab, on the three surfaces (C5-chart-panes).

use adw::prelude::*;
use desk_model::chart::{
    Chart, ChartKind, ErrorAmount, ErrorDirection, LabelPosition, PointPlace, PointValue,
    SeriesKind, Symbol, TrendKind,
};
use desk_model::table::{CustomFormat, Format, Num};

use super::pane_test::{Pane, chart, choose, control, find, spin, switch, titles, toggle, write};
use crate::editing::TextEditor;
use crate::editing::surfaces_test::{changes, on_every_surface};

const DIFFERENT: &str = "Different Values";

/// The Series tab of a new chart of a kind.
fn panes(editor: &TextEditor, kind: ChartKind, set: impl Fn(&mut Chart) + 'static) -> Pane {
    Pane::new(editor, 2, kind, set)
}

/// What a list has.
fn items(list: &gtk::DropDown) -> Vec<String> {
    let model = list.model().unwrap();
    let names = (0..model.n_items()).filter_map(|i| model.item(i));
    names
        .filter_map(|name| Some(name.downcast::<gtk::StringObject>().ok()?.string().into()))
        .collect()
}

/// The list in sight of a row that says that the series differ, if it does.
fn different(pane: &Pane, title: &str) -> Option<gtk::DropDown> {
    let row = find(pane, title)?.upcast::<gtk::Widget>();
    let mut all = pane.all::<gtk::DropDown>().into_iter();
    all.find(|list| list.is_ancestor(&row) && items(list).first().unwrap() == DIFFERENT)
}

/// C5-chart-panes AC-20. T126.
#[test]
fn t126_the_rows_are_of_all_the_series_or_of_one() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let pane = panes(editor, ChartKind::Column, |_| {});
            let series = || control::<gtk::DropDown>(&pane, "Series");
            assert_eq!(items(&series()), ["All Series", "Region 1", "Region 2"]);
            let what = format!("the series on a {surface}");
            let shows = || {
                let own = chart(editor).series;
                own.iter().map(|own| own.labels.show).collect::<Vec<_>>()
            };
            changes(editor, &what, || switch(&pane, "Value Labels", true));
            assert_eq!(shows(), [true, true]);

            // One series alone. To choose it changes nothing.
            let before = editor.document();
            choose(&pane, "Series", 2);
            assert!(editor.document().objects() == before.objects());
            changes(editor, &what, || switch(&pane, "Value Labels", false));
            assert_eq!(shows(), [true, false]);
            assert!(find(&pane, "Position").is_none());

            // The rows say what differs, and a new value goes to each.
            assert!(different(&pane, "Value Labels").is_none());
            choose(&pane, "Series", 0);
            let list = different(&pane, "Value Labels").unwrap();
            assert_eq!(items(&list), [DIFFERENT, "On", "Off"]);
            changes(editor, &what, || list.set_selected(1));
            assert_eq!(shows(), [true, true]);
            assert!(different(&pane, "Value Labels").is_none());

            // Texts that differ are not lost when the line is left.
            choose(&pane, "Series", 1);
            changes(editor, &what, || write(&pane, "Prefix", "~"));
            choose(&pane, "Series", 0);
            let before = editor.document();
            write(&pane, "Prefix", "");
            assert!(editor.document().objects() == before.objects());
            changes(editor, &what, || write(&pane, "Prefix", "+"));
            let own = chart(editor).series;
            assert!(own.iter().all(|own| own.labels.number.prefix == "+"));

            // A chart of points has the series of its values of y.
            let points = panes(editor, ChartKind::Scatter, |_| {});
            let all = control::<gtk::DropDown>(&points, "Series");
            assert_eq!(items(&all), ["All Series", "Region 2"]);
            choose(&points, "Series", 1);
            changes(editor, &what, || choose(&points, "Data Symbol", 5));
            let own = chart(editor).series;
            assert_eq!(own[0].symbol, Symbol::Circle);
            assert_eq!(own[1].symbol, Symbol::Diamond);
        });
    });
}

/// C5-chart-panes AC-21. T116, T126.
#[test]
fn t116_a_series_of_a_mixed_chart_chooses_how_it_shows() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let what = format!("a series on a {surface}");
            let pane = panes(editor, ChartKind::TwoAxis, |_| {});
            assert!(find(&pane, "Show Series As").is_none());
            assert!(find(&pane, "Plot On").is_none());
            choose(&pane, "Series", 1);
            for (at, kind) in [(1, SeriesKind::Line), (2, SeriesKind::Area)] {
                changes(editor, &what, || toggle(&pane, "Show Series As", at));
                assert_eq!(chart(editor).drawn_as(0), kind);
            }
            assert!(!chart(editor).on_second_axis(0));
            changes(editor, &what, || toggle(&pane, "Plot On", 1));
            assert!(chart(editor).on_second_axis(0));
            let mixed = panes(editor, ChartKind::Mixed, |_| {});
            choose(&mixed, "Series", 1);
            assert!(find(&mixed, "Show Series As").is_some());
            assert!(find(&mixed, "Plot On").is_none());
        });
    });
}

/// C5-chart-panes AC-22. T122.
#[test]
fn t122_the_labels_of_bars_and_lines() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let what = format!("the labels on a {surface}");
            let pane = panes(editor, ChartKind::Column, |chart| {
                for style in chart.styles_mut() {
                    style.labels.show = true;
                }
            });
            let labels = || chart(editor).series[1].labels.clone();
            let sheet = usize::from(surface == "sheet") as u32;
            changes(editor, &what, || choose(&pane, "Format", 2 + sheet));
            assert!(matches!(
                labels().number.format,
                Some(Format::Percent { .. })
            ));
            changes(editor, &what, || spin(&pane, "Decimals", 2.0));
            let all = chart(editor).series;
            assert_eq!(all[0].labels.number, all[1].labels.number);
            changes(editor, &what, || write(&pane, "Suffix", " kg"));
            assert_eq!(labels().number.suffix, " kg");
            let places = control::<gtk::DropDown>(&pane, "Position");
            assert_eq!(
                items(&places),
                ["Outside", "Inside End", "Middle", "Inside Base"]
            );
            changes(editor, &what, || choose(&pane, "Position", 3));
            assert_eq!(labels().position, LabelPosition::InsideBase);
            switch(&pane, "Fit Automatically", false);
            assert!(!labels().fit);

            // A custom format is one more of the menu for all of them.
            let named = CustomFormat {
                name: "Cups".into(),
                pattern: "0 \"c\"".into(),
            };
            editor.save_chart_format(None, named.clone(), |chart, format| {
                for style in chart.styles_mut() {
                    style.labels.number.format = Some(format.clone());
                }
            });
            pane.show(editor);
            assert!(different(&pane, "Format").is_none());
            choose(&pane, "Series", 1);
            choose(&pane, "Format", sheet);
            choose(&pane, "Series", 0);
            assert!(different(&pane, "Format").is_some());
            assert_eq!(labels().number.format, Some(Format::Custom(named)));

            // The end of a part of a stack is where the next one starts.
            let on = |chart: &mut Chart| {
                for style in chart.styles_mut() {
                    style.labels.show = true;
                }
            };
            let stack = panes(editor, ChartKind::StackedBar, on);
            let places = control::<gtk::DropDown>(&stack, "Position");
            assert_eq!(items(&places), ["Inside End", "Middle", "Inside Base"]);
            assert_eq!(places.selected(), 0);
            changes(editor, &what, || choose(&stack, "Position", 1));
            assert_eq!(labels().position, LabelPosition::Middle);

            for kind in [ChartKind::Line, ChartKind::Area, ChartKind::Radar] {
                let points = panes(editor, kind, on);
                let places = control::<gtk::DropDown>(&points, "Position");
                assert_eq!((items(&places).len(), places.selected()), (9, 1));
                changes(editor, &what, || choose(&points, "Position", 5));
                assert_eq!(labels().place, Some(PointPlace::Right));
            }
            // Bars and lines have no places in common.
            let mixed = panes(editor, ChartKind::Mixed, on);
            assert!(find(&mixed, "Position").is_none());
            choose(&mixed, "Series", 2);
            changes(editor, &what, || choose(&mixed, "Position", 7));
            assert_eq!(labels().place, Some(PointPlace::Bottom));
        });
    });
}

/// C5-chart-panes AC-23, AC-24. T122.
#[test]
fn t122_the_labels_of_points_and_bubbles() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let what = format!("the labels of points on a {surface}");
            let pane = panes(editor, ChartKind::Scatter, |_| {});
            assert!(find(&pane, "Fit Automatically").is_none());
            let labels = |s: usize| chart(editor).series[s].labels.clone();
            changes(editor, &what, || switch(&pane, "Show Series Names", true));
            assert!(find(&pane, "Fit Automatically").is_some());
            assert!(find(&pane, "Format").is_none());
            changes(editor, &what, || switch(&pane, "Values", true));
            let values = control::<gtk::DropDown>(&pane, "Value Shown");
            assert_eq!(
                (items(&values), values.selected()),
                (["X", "Y"].map(String::from).to_vec(), 1)
            );
            changes(editor, &what, || choose(&pane, "Value Shown", 0));
            assert_eq!(labels(1).value, Some(PointValue::X));
            // The series of the values of x keeps its own look.
            assert_eq!(labels(0), desk_model::chart::SeriesStyle::nth(0).labels);

            let bubble = panes(editor, ChartKind::Bubble, |_| {});
            switch(&bubble, "Values", true);
            assert!(find(&bubble, "Fit Automatically").is_none());
            let y = chart(editor).point_series()[0].y;
            let values = control::<gtk::DropDown>(&bubble, "Value Shown");
            assert_eq!((items(&values).len(), values.selected()), (3, 2));
            changes(editor, &what, || choose(&bubble, "Value Shown", 1));
            assert_eq!(labels(y).value, Some(PointValue::Y));
            assert_eq!(control::<gtk::DropDown>(&bubble, "Position").selected(), 4);
            changes(editor, &what, || choose(&bubble, "Position", 0));
            assert_eq!(labels(y).place, Some(PointPlace::TopLeft));
            changes(editor, &what, || choose(&bubble, "Size Values As", 1));
            changes(editor, &what, || spin(&bubble, "Bubble Size", 50.0));
            editor.change_chart("Edit Chart Data", |chart| {
                let size = chart.point_series()[0].size.unwrap();
                let series = &mut chart.data.values[size];
                series[0] = Some(Num(-20.0));
            });
            changes(editor, &what, || {
                switch(
                    &bubble,
                    "Show Negative Bubbles",
                    !chart(editor).bubble.negative,
                );
            });
            let own = chart(editor).bubble;
            assert_eq!((own.by_diameter, own.scale), (true, 50));
        });
    });
}

/// C5-chart-panes AC-25. T123.
#[test]
fn t123_the_sums_of_a_stack() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let what = format!("the sums on a {surface}");
            let pane = panes(editor, ChartKind::StackedColumn, |_| {});
            assert!(find(&pane, "Offset").is_none());
            changes(editor, &what, || switch(&pane, "Summary Labels", true));
            let sheet = usize::from(surface == "sheet") as u32;
            changes(editor, &what, || choose(&pane, "Format", 1 + sheet));
            changes(editor, &what, || write(&pane, "Prefix", "= "));
            changes(editor, &what, || spin(&pane, "Offset", 12.0));
            let sums = chart(editor).summary.unwrap();
            assert!(matches!(sums.number.format, Some(Format::Currency { .. })));
            assert_eq!((sums.number.prefix.as_str(), sums.offset), ("= ", 12));
            changes(editor, &what, || switch(&pane, "Summary Labels", false));
            assert!(chart(editor).summary.is_none());
            let flat = panes(editor, ChartKind::Column, |_| {});
            assert!(find(&flat, "Summary Labels").is_none());
        });
    });
}

/// C5-chart-panes AC-26, AC-27. T126, S132.
#[test]
fn t126_s132_the_symbols_and_the_lines_of_the_points() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let what = format!("the symbols on a {surface}");
            let pane = panes(editor, ChartKind::Line, |_| {});
            let own = || chart(editor).series[1].clone();
            changes(editor, &what, || choose(&pane, "Data Symbol", 3));
            assert_eq!(own().symbol, Symbol::InvertedTriangle);
            changes(editor, &what, || spin(&pane, "Symbol Size", 14.0));
            assert_eq!((own().symbol_size, own().mark_size()), (14, 14));
            changes(editor, &what, || spin(&pane, "Symbol Size", 0.0));
            let size = control::<adw::SpinRow>(&pane, "Symbol Size");
            assert_eq!((size.text().as_str(), own().mark_size()), ("Auto", 6));
            changes(editor, &what, || choose(&pane, "Data Symbol", 0));
            assert!(find(&pane, "Symbol Size").is_none());
            changes(editor, &what, || choose(&pane, "Connection Lines", 1));
            assert!(own().curved);

            let area = panes(editor, ChartKind::Area, |_| {});
            assert_eq!(control::<gtk::DropDown>(&area, "Data Symbol").selected(), 0);
            changes(editor, &what, || choose(&area, "Data Symbol", 4));
            assert_eq!(
                (own().area_symbol, own().symbol),
                (Symbol::Square, Symbol::Circle)
            );
            assert!(find(&area, "Connection Lines").is_none());

            let points = panes(editor, ChartKind::Scatter, |_| {});
            let lines = control::<gtk::DropDown>(&points, "Connection Lines");
            assert_eq!(items(&lines), ["No Line", "Straight", "Curved"]);
            changes(editor, &what, || choose(&points, "Connection Lines", 2));
            assert!(own().connect && own().curved);
            changes(editor, &what, || choose(&points, "Data Symbol", 0));
            changes(editor, &what, || choose(&points, "Connection Lines", 0));
            assert!(!own().connect);

            // Of a mixed chart, those of its lines.
            let mixed = panes(editor, ChartKind::Mixed, |_| {});
            changes(editor, &what, || choose(&mixed, "Data Symbol", 2));
            let all = chart(editor).series;
            assert_eq!(all[0].symbol, Symbol::Circle);
            assert_eq!(all[1].symbol, Symbol::Triangle);
            choose(&mixed, "Series", 1);
            assert!(find(&mixed, "Data Symbol").is_none());
        });
    });
}

/// C5-chart-panes AC-28. T124, S132.
#[test]
fn t124_s132_the_trendlines_of_the_series() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let what = format!("the trendlines on a {surface}");
            let pane = panes(editor, ChartKind::Column, |_| {});
            let trend = |s: usize| chart(editor).series[s].trend.clone();
            choose(&pane, "Series", 1);
            changes(editor, &what, || choose(&pane, "Trendline", 3));
            assert_eq!(trend(0).unwrap().kind, TrendKind::Polynomial(2));
            assert_eq!(trend(1), None);
            spin(&pane, "Order", 3.0);
            assert_eq!(trend(0).unwrap().kind, TrendKind::Polynomial(3));
            changes(editor, &what, || write(&pane, "Name", "Growth"));
            changes(editor, &what, || switch(&pane, "Show Equation", true));
            changes(editor, &what, || switch(&pane, "Show R² Value", true));
            // Another one takes the name, and a new name goes to both.
            choose(&pane, "Series", 2);
            changes(editor, &what, || choose(&pane, "Trendline", 6));
            assert_eq!(trend(1).unwrap().label, "Growth");
            assert!(find(&pane, "Show Equation").is_none());
            changes(editor, &what, || spin(&pane, "Period", 3.0));
            assert_eq!(trend(1).unwrap().kind, TrendKind::MovingAverage(3));
            write(&pane, "Name", "Trend");
            assert_eq!(trend(0).unwrap().label, "Trend");
            // All of them at once: the one with a polynomial keeps its order.
            choose(&pane, "Series", 0);
            let list = different(&pane, "Trendline").unwrap();
            list.set_selected(4);
            assert_eq!(trend(0).unwrap().kind, TrendKind::Polynomial(3));
            assert_eq!(trend(1).unwrap().kind, TrendKind::Polynomial(2));
            changes(editor, &what, || choose(&pane, "Trendline", 0));
            assert_eq!((trend(0), trend(1)), (None, None));
        });
    });
}

/// C5-chart-panes AC-29. T124, S132.
#[test]
fn t124_s132_the_error_bars_of_the_series() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let what = format!("the error bars on a {surface}");
            let pane = panes(editor, ChartKind::Column, |_| {});
            let errors = || chart(editor).series[1].errors.clone().unwrap();
            assert!(find(&pane, "Use").is_none());
            changes(editor, &what, || choose(&pane, "Error Bars", 1));
            assert_eq!(errors().direction, ErrorDirection::Both);
            assert_eq!(errors().amount, ErrorAmount::Percent(Num(5.0)));
            changes(editor, &what, || spin(&pane, "Range", 40.0));
            changes(editor, &what, || choose(&pane, "Error Bars", 2));
            assert_eq!(errors().direction, ErrorDirection::Positive);
            changes(editor, &what, || choose(&pane, "Use", 0));
            assert_eq!(errors().amount, ErrorAmount::Fixed(Num(40.0)));
            changes(editor, &what, || spin(&pane, "Range", 12.5));
            assert_eq!(errors().amount, ErrorAmount::Fixed(Num(12.5)));
            choose(&pane, "Use", 2);
            changes(editor, &what, || spin(&pane, "Range", 1.5));
            assert_eq!(errors().amount, ErrorAmount::StandardDeviation(Num(1.5)));
            changes(editor, &what, || choose(&pane, "Use", 3));
            assert!(find(&pane, "Range").is_none());
            switch(&pane, "Fit Automatically", false);
            assert!(!errors().fit);
            changes(editor, &what, || choose(&pane, "Error Bars", 0));
            assert!(chart(editor).series.iter().all(|own| own.errors.is_none()));

            let points = panes(editor, ChartKind::Scatter, |_| {});
            assert!(find(&points, "Error Bars").is_none());
            changes(editor, &what, || choose(&points, "X Axis Error Bars", 1));
            changes(editor, &what, || choose(&points, "Y Axis Error Bars", 3));
            let own = chart(editor).series[1].clone();
            assert_eq!(own.x_errors.unwrap().direction, ErrorDirection::Both);
            assert_eq!(own.errors.unwrap().direction, ErrorDirection::Negative);
        });
    });
}

/// C5-chart-panes AC-23, AC-24, AC-26, AC-27, AC-28, AC-29, AC-30. T122, T126.
#[test]
fn t122_t126_the_series_have_what_their_kind_of_chart_has() {
    crate::with_gtk(|| {
        let document = desk_model::Document::new_page_layout();
        let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
        let rows = |kind, set: fn(&mut Chart)| titles(&panes(&editor, kind, set));
        let flat: fn(&mut Chart) = |_| {};
        const FIRST: [&str; 2] = ["Series", "Value Labels"];
        const SYMBOL: [&str; 2] = ["Data Symbol", "Symbol Size"];
        const LINE: &str = "Connection Lines";
        const LAST: [&str; 2] = ["Trendline", "Error Bars"];
        let with = |parts: &[&[&'static str]]| [&FIRST[..], &parts.concat()].concat();
        for kind in [ChartKind::Column, ChartKind::Bar] {
            assert_eq!(rows(kind, flat), with(&[&LAST]));
        }
        let stack = with(&[&["Summary Labels", "Error Bars"]]);
        assert_eq!(rows(ChartKind::StackedColumn, flat), stack);
        assert_eq!(
            rows(ChartKind::Line, flat),
            with(&[&SYMBOL, &[LINE], &LAST])
        );
        // The areas have no symbol at first, and so no size of it.
        assert_eq!(rows(ChartKind::Area, flat), with(&[&SYMBOL[..1], &LAST]));
        let bands = with(&[&["Summary Labels"], &SYMBOL[..1], &LAST[1..]]);
        assert_eq!(rows(ChartKind::StackedArea, flat), bands);
        assert_eq!(rows(ChartKind::Radar, flat), with(&[&SYMBOL, &[LINE]]));
        assert_eq!(rows(ChartKind::Pie, flat), FIRST);
        let errors = ["Trendline", "X Axis Error Bars", "Y Axis Error Bars"];
        let points = [
            &["Series", "Show Series Names", "Values"],
            &SYMBOL[..],
            &[LINE],
            &errors,
        ];
        assert_eq!(rows(ChartKind::Scatter, flat), points.concat());
        let bubbles = [
            &["Series", "Show Series Names", "Values"][..],
            &["Size Values As", "Show Negative Bubbles", "Bubble Size"],
            &errors,
        ];
        assert_eq!(rows(ChartKind::Bubble, flat), bubbles.concat());

        let deep: fn(&mut Chart) = |chart| chart.three_d = true;
        for kind in [
            ChartKind::Column,
            ChartKind::StackedBar,
            ChartKind::Line,
            ChartKind::Area,
        ] {
            assert_eq!(rows(kind, deep), FIRST, "{kind:?}");
        }
        let moving: fn(&mut Chart) = |chart| chart.interactive = Some(Default::default());
        assert_eq!(rows(ChartKind::Column, moving), FIRST);
        assert_eq!(rows(ChartKind::Scatter, moving), points[..2].concat());
    });
}
