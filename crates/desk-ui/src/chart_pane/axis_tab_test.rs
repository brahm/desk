// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Axis tab, on the three surfaces (C5-chart-panes).

use adw::prelude::*;
use desk_model::chart::{
    AxisSide, CategoryAxis, Chart, ChartKind, ReferenceKind, Scale, TickPlace,
};
use desk_model::table::{Border, CustomFormat, Format, LineStyle, Negative, Num};

use super::pane_test::{Pane, chart, choose, control, find, press, spin, switch, titles, write};
use crate::editing::TextEditor;
use crate::editing::surfaces_test::{changes, on_every_surface};

/// The Axis tab of a new chart of a kind.
fn panes(editor: &TextEditor, kind: ChartKind, set: impl Fn(&mut Chart) + 'static) -> Pane {
    Pane::new(editor, 1, kind, set)
}

fn axes(pane: &Pane) -> adw::ToggleGroup {
    pane.first::<adw::ToggleGroup>()
}

fn names(pane: &Pane) -> Vec<String> {
    let group = axes(pane);
    let toggles = (0..group.n_toggles()).filter_map(|i| group.toggle(i));
    toggles.filter_map(|t| Some(t.label()?.into())).collect()
}

/// C5-chart-panes AC-10. T121.
#[test]
fn t121_the_buttons_choose_the_axis_whose_rows_show() {
    crate::with_gtk(|| {
        let document = desk_model::Document::new_page_layout();
        let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
        let pane = panes(&editor, ChartKind::Bar, |_| {});
        assert_eq!(names(&pane), ["Value (X)", "Category (Y)"]);
        assert!(find(&pane, "Fixed Minimum").is_some());
        assert!(find(&pane, "Category Labels").is_none());
        let before = editor.document();
        axes(&pane).set_active(1);
        assert!(find(&pane, "Fixed Minimum").is_none());
        assert!(find(&pane, "Category Labels").is_some());
        assert!(editor.document().objects() == before.objects());
        // Another kind keeps the axis chosen, or shows its first.
        editor.change_chart("Chart Type", |chart| chart.kind = ChartKind::Column);
        pane.show(&editor);
        assert_eq!(names(&pane), ["Value (Y)", "Category (X)"]);
        assert_eq!(axes(&pane).active(), 1);
        editor.change_chart("Chart Type", |chart| chart.kind = ChartKind::Bubble);
        pane.show(&editor);
        assert_eq!(names(&pane), ["Value (X)", "Value (Y)"]);
        assert_eq!(axes(&pane).active(), 0);
        // A round chart has no axis.
        editor.change_chart("Chart Type", |chart| chart.kind = ChartKind::Pie);
        pane.show(&editor);
        assert!(titles(&pane).is_empty(), "{:?}", titles(&pane));
    });
}

/// C5-chart-panes AC-11, AC-12, AC-13, AC-15, AC-17, AC-18, AC-19. T121.
#[test]
fn t121_t125_an_axis_has_what_its_kind_of_chart_has() {
    crate::with_gtk(|| {
        let document = desk_model::Document::new_page_layout();
        let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
        let rows = |kind, three_d, at| {
            let pane = panes(&editor, kind, move |chart| {
                chart.three_d = three_d;
                (chart.value_axis.gridlines, chart.x_axis.gridlines) = (true, true);
            });
            axes(&pane).set_active(at);
            titles(&pane)
        };
        const NAME: [&str; 2] = ["Axis Name", "Axis Line"];
        const ENDS: [&str; 6] = [
            "Scale",
            "Fixed Minimum",
            "Minimum",
            "Fixed Maximum",
            "Maximum",
            "Major Steps",
        ];
        const LABELS: [&str; 8] = [
            "Value Labels",
            "Format",
            "Decimals",
            "Negative Numbers",
            "Thousands Separator",
            "Custom Formats",
            "Prefix",
            "Suffix",
        ];
        const LAST: [&str; 2] = ["Show Minimum Value", "Label Angle"];
        const MAJOR: [&str; 4] = [
            "Major Gridlines",
            "Major Gridlines Color",
            "Major Gridlines Width",
            "Major Gridlines Shadow",
        ];
        let flat = |first: &[&'static str], lines: &[&'static str]| {
            let parts = [
                first,
                &ENDS,
                &["Minor Steps"],
                &LABELS,
                &LAST,
                lines,
                &MAJOR,
                &["Minor Gridlines", "Tick Marks", "Minor Tick Marks"],
            ];
            parts.concat()
        };
        const ADD: [&str; 1] = ["Add Reference Line"];
        assert_eq!(rows(ChartKind::Line, false, 0), flat(&NAME, &ADD));
        assert_eq!(rows(ChartKind::Scatter, false, 0), flat(&NAME, &ADD));
        assert_eq!(rows(ChartKind::StackedBar, false, 0), flat(&NAME, &[]));
        let mut radar = flat(&["Axis Line"], &[]);
        radar.retain(|row| *row != "Scale");
        assert_eq!(rows(ChartKind::Radar, false, 0), radar);
        let last = ["Tick Marks", "Minor Tick Marks"];
        let second = [&NAME[..], &ENDS, &["Minor Steps"], &LABELS, &LAST, &last].concat();
        assert_eq!(rows(ChartKind::TwoAxis, false, 1), second);
        let deep = |last: &[&'static str]| {
            let labels = [&LABELS[..], &LAST[..1], last].concat();
            [&NAME[..1], &ENDS, &labels, &MAJOR].concat()
        };
        assert_eq!(rows(ChartKind::Column, true, 0), deep(&["Label Position"]));
        assert_eq!(rows(ChartKind::Bar, true, 0), deep(&[]));

        const NAMES: [&str; 3] = ["Category Labels", "Show Last Category", "Label Angle"];
        let own = |first: &[&'static str]| [first, &NAMES, &["Gridlines", "Tick Marks"]].concat();
        assert_eq!(rows(ChartKind::Line, false, 1), own(&NAME));
        let bars = ["Axis Name", "Axis Line", "Series Names"];
        assert_eq!(rows(ChartKind::Column, false, 1), own(&bars));
        assert_eq!(rows(ChartKind::StackedColumn, false, 1), own(&NAME));
        const RADIAL: [&str; 7] = [
            "Distance from Edge",
            "Radial Lines",
            "Radial Lines Color",
            "Radial Lines Width",
            "Radial Lines Shadow",
            "Extend Radial Lines",
            "Tick Marks",
        ];
        let radar = [&NAMES[..], &RADIAL].concat();
        assert_eq!(rows(ChartKind::Radar, false, 1), radar);
    });
}

/// C5-chart-panes AC-11, AC-19. T121, S132.
#[test]
fn t121_s132_the_name_the_line_and_the_ticks_of_an_axis() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let pane = panes(editor, ChartKind::Column, |_| {});
            let what = format!("an axis on a {surface}");
            changes(editor, &what, || switch(&pane, "Axis Name", true));
            assert_eq!(chart(editor).value_axis.title.unwrap(), "Value Axis");
            changes(editor, &what, || write(&pane, "Name", "Cups"));
            assert_eq!(chart(editor).value_axis.title.unwrap(), "Cups");
            let line = chart(editor).value_axis.line;
            changes(editor, &what, || switch(&pane, "Axis Line", !line));
            changes(editor, &what, || choose(&pane, "Tick Marks", 2));
            let axis = chart(editor).value_axis;
            assert_eq!((axis.ticks, axis.tick_place), (true, TickPlace::Centered));
            changes(editor, &what, || switch(&pane, "Minor Tick Marks", true));
            assert!(chart(editor).value_axis.minor_ticks);
            axes(&pane).set_active(1);
            changes(editor, &what, || switch(&pane, "Series Names", true));
            changes(editor, &what, || choose(&pane, "Tick Marks", 0));
            switch(&pane, "Axis Name", true);
            let axis = chart(editor).category_axis;
            assert_eq!(axis.title.unwrap(), "Category Axis");
            assert!(axis.series_names && !axis.ticks);
            switch(&pane, "Axis Name", false);
            assert_eq!(chart(editor).category_axis.title, None);
            assert!(chart(editor).value_axis.title.is_some());
        });
    });
}

/// C5-chart-panes AC-12: B-298. T121.
#[test]
fn b_298_the_ends_of_an_axis_show_where_it_goes() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let pane = panes(editor, ChartKind::Column, |_| {});
            let field = |title| control::<adw::SpinRow>(&pane, title);
            assert_eq!(field("Minimum").text(), "0");
            assert_eq!(field("Maximum").text(), "100");
            assert!(!field("Maximum").is_sensitive());
            switch(&pane, "Fixed Maximum", true);
            assert_eq!(chart(editor).value_axis.max, Some(Num(100.0)));
            assert!(field("Maximum").is_sensitive());
            let what = format!("the scale on a {surface}");
            changes(editor, &what, || spin(&pane, "Maximum", 250.5));
            assert_eq!(field("Maximum").text(), "250.5");
            changes(editor, &what, || spin(&pane, "Major Steps", 7.0));
            assert_eq!(chart(editor).value_axis.steps, Some(7));
            spin(&pane, "Major Steps", 0.0);
            assert_eq!(chart(editor).value_axis.steps, None);
            assert_eq!(field("Major Steps").text(), "Auto");
            switch(&pane, "Fixed Maximum", false);
            assert_eq!(chart(editor).value_axis.max, None);
            assert_eq!(field("Maximum").text(), "100");
            choose(&pane, "Minor Gridlines", 0);
            changes(editor, &what, || spin(&pane, "Minor Steps", 3.0));
            changes(editor, &what, || choose(&pane, "Scale", 1));
            assert_eq!(chart(editor).value_axis.scale, Scale::Logarithmic);
            assert!(find(&pane, "Major Steps").is_none());

            // The parts of a whole are of stacks alone, and each axis of a
            // chart has its own ends.
            let scales = |pane: &Pane| control::<gtk::DropDown>(pane, "Scale").model();
            assert_eq!(scales(&pane).unwrap().n_items(), 2);
            let stack = panes(editor, ChartKind::StackedColumn, |_| {});
            assert_eq!(scales(&stack).unwrap().n_items(), 3);
            choose(&stack, "Scale", 2);
            assert_eq!(chart(editor).value_axis.scale, Scale::Percent);
            let field = control::<adw::SpinRow>(&stack, "Maximum");
            assert_eq!(field.text(), "100");
            let points = panes(editor, ChartKind::Scatter, |_| {});
            switch(&points, "Fixed Minimum", true);
            spin(&points, "Minimum", -10.0);
            let own = chart(editor);
            assert_eq!(own.x_axis.min, Some(Num(-10.0)));
            assert_eq!(own.value_axis.min, None);
        });
    });
}

/// C5-chart-panes AC-13. T122.
#[test]
fn t122_the_labels_of_an_axis_have_a_format() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let pane = panes(editor, ChartKind::Column, |_| {});
            let menu = control::<gtk::DropDown>(&pane, "Format").model().unwrap();
            let sheet = surface == "sheet";
            // With Create Custom Format.
            assert_eq!(menu.n_items(), if sheet { 9 } else { 8 });
            assert_eq!(find(&pane, "Decimals").is_some(), !sheet);
            let percent = if sheet { 3 } else { 2 };
            let what = format!("the labels on a {surface}");
            changes(editor, &what, || choose(&pane, "Format", percent));
            changes(editor, &what, || spin(&pane, "Decimals", 1.0));
            let Some(Format::Percent { decimals, .. }) = chart(editor).value_axis.number.format
            else {
                panic!("{:?}", chart(editor).value_axis.number);
            };
            assert_eq!(decimals, Some(1));
            choose(&pane, "Format", percent - 2);
            choose(&pane, "Negative Numbers", 2);
            let Some(Format::Number { negative, .. }) = chart(editor).value_axis.number.format
            else {
                panic!("{:?}", chart(editor).value_axis.number);
            };
            assert_eq!(negative, Negative::Parentheses);
            if sheet {
                choose(&pane, "Format", 0);
                assert_eq!(chart(editor).value_axis.number.format, None);
                assert!(find(&pane, "Decimals").is_none());
            }
            changes(editor, &what, || write(&pane, "Prefix", "~"));
            changes(editor, &what, || write(&pane, "Suffix", " kg"));
            let number = chart(editor).value_axis.number;
            assert_eq!((number.prefix, number.suffix), ("~".into(), " kg".into()));
            changes(editor, &what, || {
                let shown = control::<gtk::Switch>(&pane, "Show Minimum Value");
                shown.set_active(!shown.is_active());
            });
            // Labels that do not show have no more rows.
            changes(editor, &what, || switch(&pane, "Value Labels", false));
            let rows = titles(&pane);
            for row in ["Format", "Custom Formats", "Prefix", "Label Angle"] {
                assert!(!rows.contains(&row.to_owned()), "{row}: {rows:?}");
            }

            let deep = panes(editor, ChartKind::Area, |chart| chart.three_d = true);
            changes(editor, &what, || choose(&deep, "Label Position", 2));
            assert_eq!(chart(editor).value_axis.side, AxisSide::Right);
        });
    });
}

/// C5-chart-panes AC-14. T122.
#[test]
fn t122_a_label_takes_a_custom_format() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            panes(editor, ChartKind::Column, |_| {});
            let named = |pattern: &str| CustomFormat {
                name: "Cups".into(),
                pattern: pattern.into(),
            };
            let what = format!("a custom format on a {surface}");
            let give = |chart: &mut Chart, format| chart.value_axis.number.format = Some(format);
            changes(editor, &what, || {
                editor.save_chart_format(None, named("0 \"c\""), give);
            });
            assert_eq!(editor.custom_formats(), [named("0 \"c\"")]);
            let format = || chart(editor).value_axis.number.format;
            assert_eq!(format(), Some(Format::Custom(named("0 \"c\""))));
            // It changes in every label that has it, also of a chart that is
            // not selected.
            changes(editor, &what, || {
                editor.save_chart_format(Some(0), named("0.0 \"c\""), |_, _| {});
            });
            assert_eq!(format(), Some(Format::Custom(named("0.0 \"c\""))));
            changes(editor, &what, || editor.delete_custom_format(0));
            assert_eq!(format(), None);
        });
    });
}

/// C5-chart-panes AC-15, AC-16. T121, T130.
#[test]
fn t121_the_labels_of_the_categories_and_their_angle() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let pane = panes(editor, ChartKind::Line, |_| {});
            axes(&pane).set_active(1);
            let labels = |axis: &CategoryAxis| (axis.labels, axis.fit, axis.every);
            let what = format!("the categories on a {surface}");
            changes(editor, &what, || choose(&pane, "Category Labels", 3));
            assert_eq!(labels(&chart(editor).category_axis), (true, false, 2));
            changes(editor, &what, || switch(&pane, "Show Last Category", true));
            changes(editor, &what, || spin(&pane, "Show Every", 3.0));
            choose(&pane, "Category Labels", 2);
            assert_eq!(labels(&chart(editor).category_axis), (true, false, 1));
            assert!(find(&pane, "Show Every").is_none());
            choose(&pane, "Category Labels", 0);
            assert!(!chart(editor).category_axis.labels);
            assert!(find(&pane, "Label Angle").is_none());
            choose(&pane, "Category Labels", 1);
            assert!(chart(editor).category_axis.fit);

            let angle = || chart(editor).category_axis.label_angle;
            for (at, degrees) in [(0, 90), (1, 45), (3, -45), (4, -90)] {
                changes(editor, &what, || choose(&pane, "Label Angle", at));
                assert_eq!(angle(), degrees);
            }
            // Custom starts from the angle of the label.
            assert!(find(&pane, "Angle").is_none());
            choose(&pane, "Label Angle", 5);
            assert_eq!(angle(), -90);
            // It is chosen for this axis alone.
            axes(&pane).set_active(0);
            assert!(find(&pane, "Angle").is_none());
            axes(&pane).set_active(1);
            changes(editor, &what, || spin(&pane, "Angle", 30.0));
            assert_eq!(angle(), 30);
            choose(&pane, "Label Angle", 2);
            assert_eq!(angle(), 0);
            assert!(find(&pane, "Angle").is_none());

            let radar = panes(editor, ChartKind::Radar, |_| {});
            axes(&radar).set_active(1);
            changes(editor, &what, || choose(&radar, "Label Angle", 1));
            changes(editor, &what, || spin(&radar, "Distance from Edge", 40.0));
            assert_eq!(chart(editor).radar.label_distance, 40);
        });
    });
}

/// C5-chart-panes AC-17. T125.
#[test]
fn t125_the_reference_lines_of_an_axis() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let pane = panes(editor, ChartKind::Column, |_| {});
            let add = || press(&pane, "Add Reference Line");
            let what = format!("a reference line on a {surface}");
            changes(editor, &what, add);
            let line = || chart(editor).value_axis.reference_lines[0].clone();
            assert_eq!(line().kind, ReferenceKind::Average);
            let row = pane.first::<adw::ExpanderRow>();
            let values =
                desk_model::chart::axis_values(&chart(editor), desk_model::chart::AxisId::Value);
            let mean = ReferenceKind::Average.value(&values).unwrap();
            let text = chart(editor)
                .value_axis
                .number
                .write(mean, &editor.locale());
            assert_eq!(
                (row.title(), row.subtitle()),
                ("Average".into(), text.into())
            );

            // A line made custom keeps its value, and the name of its kind.
            changes(editor, &what, || choose(&pane, "Kind", 3));
            assert_eq!(line().name, "Maximum");
            let most = line().kind.value(&values).unwrap();
            choose(&pane, "Kind", 4);
            assert_eq!(line().kind, ReferenceKind::Custom(Num(most)));
            changes(editor, &what, || spin(&pane, "Value", 40.0));
            changes(editor, &what, || write(&pane, "Name", "Aim"));
            changes(editor, &what, || switch(&pane, "Show Name", false));
            changes(editor, &what, || switch(&pane, "Show Value", false));
            assert_eq!(line().name, "Aim");
            assert_eq!(pane.first::<adw::ExpanderRow>().title(), "Aim");

            // Five at most; one is taken out by its button.
            (0..4).for_each(|_| add());
            assert_eq!(chart(editor).value_axis.reference_lines.len(), 5);
            assert!(!titles(&pane).contains(&"Add Reference Line".to_owned()));
            let first = pane.first::<adw::ExpanderRow>();
            let delete = || super::pane_test::button(&first, "Delete Reference Line");
            changes(editor, &what, delete);
            assert_eq!(line().name, "Average");
            // A file can have more, and each has a row to be taken out.
            editor.change_chart("Reference Line", |chart| {
                let lines = &mut chart.value_axis.reference_lines;
                lines.extend(lines.clone());
                lines[6].name = "Seventh".to_owned();
            });
            pane.show(editor);
            let expanders = pane.in_sight().into_iter();
            let mut expanders = expanders.filter_map(|w| w.downcast::<adw::ExpanderRow>().ok());
            let row = expanders.find(|row| row.title() == "Seventh");
            let row = row.expect("the row of the seventh line");
            changes(editor, &what, || {
                super::pane_test::button(&row, "Delete Reference Line");
            });
            let left = chart(editor).value_axis.reference_lines;
            assert_eq!(left.len(), 7);
            assert!(left.iter().all(|line| line.name != "Seventh"));
            assert!(!titles(&pane).contains(&"Add Reference Line".to_owned()));
            // A stack keeps them, to be taken out, and adds none.
            editor.change_chart("Chart Type", |chart| chart.kind = ChartKind::StackedColumn);
            pane.show(editor);
            let rows = titles(&pane);
            assert!(rows.contains(&"Average".to_owned()), "{rows:?}");
            assert!(!rows.contains(&"Add Reference Line".to_owned()));
        });
    });
}

/// C5-chart-panes AC-18. T121, S132.
#[test]
fn t121_s132_the_gridlines_and_the_radial_lines() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let pane = panes(editor, ChartKind::Column, |_| {});
            let what = format!("the gridlines on a {surface}");
            changes(editor, &what, || choose(&pane, "Major Gridlines", 2));
            changes(editor, &what, || spin(&pane, "Major Gridlines Width", 3.0));
            changes(editor, &what, || {
                switch(&pane, "Major Gridlines Shadow", true)
            });
            let grid = chart(editor).value_axis.grid;
            assert_eq!(
                (grid.line.style, grid.line.width),
                (LineStyle::Dotted, 3_000)
            );
            assert!(grid.shadow.is_some());
            // A line that shows again looks as it did.
            choose(&pane, "Major Gridlines", 3);
            assert!(!chart(editor).value_axis.gridlines);
            assert!(find(&pane, "Major Gridlines Width").is_none());
            choose(&pane, "Major Gridlines", 0);
            let shown: Border = chart(editor).value_axis.grid.line;
            assert_eq!((shown.style, shown.width), (LineStyle::Solid, 3_000));
            changes(editor, &what, || choose(&pane, "Minor Gridlines", 1));
            assert!(chart(editor).value_axis.minor_gridlines);
            axes(&pane).set_active(1);
            changes(editor, &what, || choose(&pane, "Gridlines", 0));
            assert!(chart(editor).category_axis.gridlines);

            let radar = panes(editor, ChartKind::Radar, |_| {});
            axes(&radar).set_active(1);
            changes(editor, &what, || spin(&radar, "Radial Lines Width", 2.0));
            changes(editor, &what, || {
                switch(&radar, "Extend Radial Lines", true)
            });
            changes(editor, &what, || choose(&radar, "Radial Lines", 3));
            let axis = chart(editor).category_axis;
            assert!(!axis.line && !axis.gridlines);
            assert_eq!(axis.radial.line.width, 2_000);
        });
    });
}
