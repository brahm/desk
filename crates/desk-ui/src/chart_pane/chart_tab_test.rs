// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Chart tab, on the three surfaces (C5-chart-panes).

use std::rc::Rc;

use adw::prelude::*;
use desk_model::chart::{BarShape, Chart, ChartKind, Lighting, RadarStyle};
use desk_model::table::{Border, Num, Rgba};
use desk_model::{Fill, Length};

use super::ChartGroups;
use crate::editing::TextEditor;
use crate::editing::surfaces_test::{changes, on_every_surface};

/// The panes of a chart of a kind in an editor, changed as `set` says.
fn panes(
    editor: &TextEditor,
    kind: ChartKind,
    set: impl Fn(&mut Chart) + 'static,
) -> Rc<ChartGroups> {
    editor.insert_chart(kind);
    // With no window to say how much of the page is in sight, it is tiny.
    editor.set_object("Resize", |chart| {
        (chart.frame.width, chart.frame.height) = (Length::from_pt(360.0), Length::from_pt(240.0));
    });
    editor.change_chart("Chart Type", set);
    let of = editor.clone();
    let panes = ChartGroups::new(Rc::new(move || Some(of.clone())));
    panes.show(editor);
    panes
}

fn descendants(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut all = vec![widget.clone()];
    let mut child = widget.first_child();
    while let Some(c) = child {
        child = c.next_sibling();
        all.extend(descendants(&c));
    }
    all
}

/// What is in sight in the groups of what the kind of chart has.
fn in_sight(panes: &ChartGroups) -> Vec<gtk::Widget> {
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
    let groups = panes.kind_groups.iter().chain([&panes.chart]);
    groups
        .flat_map(|group| visible(group.widget().upcast_ref()))
        .collect()
}

/// The titles of the rows in sight in the groups after Interactive Chart.
fn titles(panes: &ChartGroups) -> Vec<String> {
    let chart = panes.chart.widget().clone().upcast::<gtk::Widget>();
    in_sight(panes)
        .iter()
        .filter(|widget| !widget.is_ancestor(&chart))
        .filter_map(|widget| widget.downcast_ref::<adw::PreferencesRow>())
        .map(|row| row.title().to_string())
        .collect()
}

/// The row in sight with a title.
fn find(panes: &ChartGroups, title: &str) -> Option<adw::ActionRow> {
    in_sight(panes)
        .into_iter()
        .filter_map(|widget| widget.downcast::<adw::ActionRow>().ok())
        .find(|row| row.title() == title)
}

/// The control of a type in the row with a title.
fn control<T: IsA<gtk::Widget>>(panes: &ChartGroups, title: &str) -> T {
    let row = find(panes, title).unwrap_or_else(|| panic!("no {title}: {:?}", titles(panes)));
    let all = descendants(row.upcast_ref());
    all.into_iter()
        .find_map(|widget| widget.downcast::<T>().ok())
        .unwrap()
}

fn switch(panes: &ChartGroups, title: &str, on: bool) {
    control::<gtk::Switch>(panes, title).set_active(on);
}

fn spin(panes: &ChartGroups, title: &str, value: f64) {
    control::<adw::SpinRow>(panes, title).set_value(value);
}

fn choose(panes: &ChartGroups, title: &str, at: u32) {
    control::<gtk::DropDown>(panes, title).set_selected(at);
}

fn toggle(panes: &ChartGroups, title: &str, at: u32) {
    control::<adw::ToggleGroup>(panes, title).set_active(at);
}

fn chart(editor: &TextEditor) -> Chart {
    (*editor.selected_chart().unwrap()).clone()
}

/// C5-chart-panes AC-1, AC-4, AC-5, AC-6, AC-7, AC-8, AC-9.
#[test]
fn t121_t131_the_chart_tab_has_what_the_kind_of_chart_has() {
    crate::with_gtk(|| {
        let document = desk_model::Document::new_page_layout();
        let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
        const SCENE: [&str; 4] = ["Depth", "Lighting Style", "Rotation X", "Rotation Y"];
        const BARS: [&str; 5] = [
            "Depth",
            "Lighting Style",
            "Bar Shape",
            "Rotation X",
            "Rotation Y",
        ];
        const STACK: [&str; 6] = [
            "Depth",
            "Lighting Style",
            "Bar Shape",
            "Show Bevels",
            "Rotation X",
            "Rotation Y",
        ];
        const CORNERS: [&str; 2] = ["Rounded Corners", "Outer Corners Only"];
        const PLOT: [&str; 2] = ["Background", "Border Line"];
        const SHADOW: [&str; 1] = ["Shadow"];
        let columns = ["Between Columns", "Between Sets"];
        let bars = ["Between Bars", "Between Sets"];
        let round = [&["Background"][..], &SHADOW].concat();
        let flat = |gaps: &[&'static str]| [&CORNERS[..], gaps, &PLOT, &SHADOW].concat();
        let has: [(ChartKind, bool, Vec<&str>); 16] = [
            (ChartKind::Column, false, flat(&columns)),
            (ChartKind::Bar, false, flat(&bars)),
            (ChartKind::StackedColumn, false, flat(&columns[..1])),
            (ChartKind::StackedBar, false, flat(&bars[..1])),
            (ChartKind::Mixed, false, flat(&columns[..1])),
            (ChartKind::Line, false, [&PLOT[..], &SHADOW].concat()),
            (ChartKind::Area, false, [&PLOT[..], &SHADOW].concat()),
            (ChartKind::Scatter, false, [&PLOT[..], &SHADOW].concat()),
            (ChartKind::Pie, false, round.clone()),
            (ChartKind::Donut, false, round),
            (
                ChartKind::Radar,
                false,
                [
                    &["Grid Shape", "Style", "Rotation Angle"][..],
                    &PLOT,
                    &SHADOW,
                ]
                .concat(),
            ),
            (
                ChartKind::Column,
                true,
                [&BARS[..], &columns, &SHADOW].concat(),
            ),
            (
                ChartKind::StackedBar,
                true,
                [&STACK[..], &bars[..1], &SHADOW].concat(),
            ),
            (
                ChartKind::Line,
                true,
                [&SCENE[..], &["Between Series"], &SHADOW].concat(),
            ),
            (ChartKind::StackedArea, true, [&SCENE[..], &SHADOW].concat()),
            (
                ChartKind::Pie,
                true,
                [&SCENE[..2], &["Show Bevels"], &SCENE[2..]].concat(),
            ),
        ];
        for (kind, three_d, rows) in has {
            let panes = panes(&editor, kind, move |chart| chart.three_d = three_d);
            assert_eq!(titles(&panes), rows, "{kind:?}, in 3D: {three_d}");
        }
        // A chart of an earlier Desk with bevels can lose them, and cylinders
        // have no edges.
        let panes = panes(&editor, ChartKind::Column, |chart| {
            chart.three_d = true;
            chart.scene.bevel = true;
        });
        switch(&panes, "Show Bevels", false);
        assert!(find(&panes, "Show Bevels").is_none());
        editor.undo();
        choose(&panes, "Bar Shape", 1);
        assert!(find(&panes, "Show Bevels").is_none());
    });
}

/// C5-chart-panes AC-2: T119 AC-3.
#[test]
fn t119_the_chart_tab_tells_that_a_chart_shows_a_sample() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let small = panes(editor, ChartKind::Line, |_| {});
            assert!(find(&small, "Large Data Set").is_none());
            let large = panes(editor, ChartKind::Line, |chart| {
                chart.series_in_rows = false;
                chart.data.rows = (0..24_000).map(|row| row.to_string()).collect();
                chart.data.cols = vec!["Green".into(), "Black".into()];
                chart.data.values = vec![vec![Some(Num(1.0)); 2]; 24_000];
            });
            let row = find(&large, "Large Data Set").unwrap();
            let text = "The chart shows a sample of its 48,000 points";
            assert_eq!(row.subtitle().unwrap(), text, "{surface}");
        });
    });
}

/// C5-chart-panes AC-3: T121, S132.
#[test]
fn t121_s132_the_title_of_a_donut_and_the_border_of_a_plot() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let donut = panes(editor, ChartKind::Donut, |chart| {
                chart.title = Some("Teas".into());
            });
            assert!(find(&donut, "Border").is_none());
            changes(
                editor,
                &format!("the title of a donut on a {surface}"),
                || {
                    choose(&donut, "Title Position", 1);
                },
            );
            assert!(chart(editor).pie.title_in_middle);

            let columns = panes(editor, ChartKind::Column, |_| {});
            assert!(find(&columns, "Title Position").is_none());
            changes(editor, &format!("the border on a {surface}"), || {
                switch(&columns, "Border", true);
            });
            let line = Border::solid(1_000, Rgba::BLACK);
            assert_eq!(chart(editor).border, Some(line));
            // The rows of the line are those of the same border.
            spin(&columns, "Border Width", 2.5);
            assert_eq!(chart(editor).border.unwrap().width, 2_500);
            choose(&columns, "Border Line", 3);
            assert_eq!(chart(editor).border, None);
            assert!(!control::<gtk::Switch>(&columns, "Border").is_active());
        });
    });
}

/// C5-chart-panes AC-4: T129, S134.
#[test]
fn t129_s134_the_scene_of_a_chart_in_3d() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let panes = panes(editor, ChartKind::StackedColumn, |chart| {
                chart.three_d = true;
            });
            let steps: [fn(&ChartGroups); 5] = [
                |panes| spin(panes, "Depth", 200.0),
                |panes| choose(panes, "Lighting Style", 6),
                |panes| choose(panes, "Bar Shape", 1),
                |panes| spin(panes, "Rotation X", 30.0),
                |panes| spin(panes, "Rotation Y", -10.0),
            ];
            for step in steps {
                changes(editor, &format!("the scene on a {surface}"), || {
                    step(&panes)
                });
            }
            let scene = chart(editor).scene;
            assert_eq!((scene.depth, scene.pitch, scene.yaw), (200, 30, -10));
            assert_eq!(scene.lighting, Lighting::Glossy);
            assert_eq!(scene.bar_shape, BarShape::Cylinder);
            choose(&panes, "Bar Shape", 0);
            switch(&panes, "Show Bevels", true);
            assert!(chart(editor).scene.bevel);
        });
    });
}

/// C5-chart-panes AC-5: T130.
#[test]
fn t130_the_grid_the_style_and_the_turn_of_a_radar() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let panes = panes(editor, ChartKind::Radar, |_| {});
            let steps: [fn(&ChartGroups); 3] = [
                |panes| toggle(panes, "Grid Shape", 1),
                |panes| toggle(panes, "Style", 1),
                |panes| spin(panes, "Rotation Angle", 45.0),
            ];
            for step in steps {
                changes(editor, &format!("a radar on a {surface}"), || step(&panes));
            }
            let chart = chart(editor);
            assert!(chart.radar_circular);
            assert_eq!(chart.radar.style, RadarStyle::Line);
            assert_eq!(chart.radar.rotation, 45);
        });
    });
}

/// C5-chart-panes AC-6, AC-7: T130.
#[test]
fn t130_the_corners_and_the_gaps_of_bars() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let columns = panes(editor, ChartKind::Column, |_| {});
            let steps: [fn(&ChartGroups); 4] = [
                |panes| control::<gtk::Scale>(panes, "Rounded Corners").set_value(20.0),
                |panes| switch(panes, "Outer Corners Only", true),
                |panes| spin(panes, "Between Columns", 25.0),
                |panes| spin(panes, "Between Sets", 80.0),
            ];
            for step in steps {
                changes(editor, &format!("the bars on a {surface}"), || {
                    step(&columns)
                });
            }
            let shown = chart(editor);
            assert_eq!(
                (shown.corner_radius, shown.outside_corners_only),
                (20, true)
            );
            assert_eq!((shown.bar_gap, shown.set_gap), (25, 80));

            // Stacks have one gap, which is that of the sets.
            let stacks = panes(editor, ChartKind::StackedBar, |_| {});
            let between = chart(editor).bar_gap;
            spin(&stacks, "Between Bars", 60.0);
            let shown = chart(editor);
            assert_eq!((shown.bar_gap, shown.set_gap), (between, 60));

            let lines = panes(editor, ChartKind::Line, |chart| chart.three_d = true);
            spin(&lines, "Between Series", 100.0);
            assert_eq!(chart(editor).series_gap, 100);
        });
    });
}

/// C5-chart-panes AC-8: T131.
#[test]
fn t131_the_background_of_a_plot() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let panes = panes(editor, ChartKind::Scatter, |_| {});
            changes(editor, &format!("the background on a {surface}"), || {
                choose(&panes, "Background", 1);
            });
            assert!(matches!(chart(editor).background, Some(Fill::Color(_))));
            choose(&panes, "Background", 0);
            assert_eq!(chart(editor).background, None);
        });
    });
}

/// C5-chart-panes AC-9: T126.
#[test]
fn t126_one_shadow_for_all_the_series_or_one_for_each() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let columns = panes(editor, ChartKind::Column, |_| {});
            assert!(find(&columns, "Shadow Offset").is_none());
            changes(editor, &format!("the shadow on a {surface}"), || {
                choose(&columns, "Shadow", 2);
            });
            spin(&columns, "Shadow Offset", 9.0);
            spin(&columns, "Shadow Opacity", 40.0);
            let shown = chart(editor);
            assert!(shown.casts_one_shadow());
            assert_eq!(shown.series.len(), shown.series_count());
            for style in &shown.series {
                assert!(style.shadow);
                assert_eq!(style.shadow_look.offset, Length::from_pt(9.0));
                assert_eq!(style.shadow_look.opacity, 40);
            }
            choose(&columns, "Shadow", 1);
            assert!(!chart(editor).casts_one_shadow());
            choose(&columns, "Shadow", 0);
            assert!(chart(editor).series.iter().all(|style| !style.shadow));

            let lines = panes(editor, ChartKind::Line, |_| {});
            switch(&lines, "Shadow", true);
            assert!(chart(editor).series.iter().all(|style| style.shadow));
            // A series with a shadow of its own shows that they differ.
            editor.change_chart("Shadow", |chart| {
                chart.series[0].shadow_look.angle = 90;
            });
            lines.show(editor);
            assert_eq!(
                control::<adw::SpinRow>(&lines, "Shadow Angle").value(),
                90.0
            );
        });
    });
}
