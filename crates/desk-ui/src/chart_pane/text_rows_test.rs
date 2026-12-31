// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Chart Font, on the three surfaces (C5-chart-panes AC-54 to AC-56).

use adw::prelude::*;
use desk_model::chart::{AxisId, Chart, ChartKind, ChartPart};
use desk_model::table::Rgba;

use super::pane_test::{FONT, Pane, chart, choose, control, descendants, spin, titles, turn};
use super::text_rows::part_name;
use crate::editing::surfaces_test::{changes, on_every_surface};

/// The names that a list has.
fn listed(pane: &Pane, title: &str) -> Vec<String> {
    let model = control::<gtk::DropDown>(pane, title).model().unwrap();
    let names = (0..model.n_items()).filter_map(|at| model.item(at));
    names
        .filter_map(|name| name.downcast::<gtk::StringObject>().ok())
        .map(|name| name.string().to_string())
        .collect()
}

#[test]
fn t121_the_text_of_each_part_of_a_chart_has_a_font() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let pane = Pane::new(editor, FONT, ChartKind::Column, |chart| {
                chart.title = Some("Sales".into());
            });
            let rows = ["Text Of", "Family", "Type", "Size", "Style", "Text Color"];
            assert_eq!(titles(&pane), rows, "{surface}");
            let text = |part| chart(editor).text_of(part).clone();

            // The whole chart, and then the title alone.
            changes(editor, surface, || turn(&pane, "Underline"));
            assert!(text(ChartPart::Legend).underline, "{surface}");
            choose(&pane, "Text Of", 1);
            changes(editor, surface, || turn(&pane, "Strikethrough"));
            changes(editor, surface, || turn(&pane, "Italic"));
            changes(editor, surface, || spin(&pane, "Size", 20.0));
            changes(editor, surface, || {
                let colors = control::<gtk::MenuButton>(&pane, "Text Color").popover();
                let mut buttons = descendants(colors.unwrap().upcast_ref()).into_iter();
                let first = buttons.find_map(|part| part.downcast::<gtk::Button>().ok());
                first.unwrap().emit_clicked();
            });
            let title = text(ChartPart::Title);
            assert!(title.underline && title.strikethrough && title.italic);
            assert_eq!(
                (title.size, title.color),
                (20_000, Rgba::rgb(0x99, 0xc1, 0xf1))
            );
            assert_eq!(chart(editor).title_face(), 700, "{surface}: still bold");
            assert!(!text(ChartPart::Chart).strikethrough, "{surface}");
            changes(editor, surface, || turn(&pane, "Bold"));
            assert_eq!(chart(editor).title_face(), 400, "{surface}");
        });
    });
}

#[test]
fn t121_the_faces_of_a_family_and_the_parts_with_text() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let pane = Pane::new(
                editor,
                FONT,
                ChartKind::StackedColumn,
                |chart: &mut Chart| {
                    chart.summary = Some(Default::default());
                    // One of the fonts that the tests have.
                    chart.text.font = "DejaVu Sans".into();
                },
            );
            let names = listed(&pane, "Text Of");
            let parts = [
                "Whole Chart",
                "Title",
                "Legend",
                "Value (Y)",
                "Category (X)",
                "Summary Labels",
            ];
            assert_eq!(names[..6], parts, "{surface}");
            assert_eq!(names.len(), 6 + chart(editor).series_count(), "{surface}");

            choose(&pane, "Text Of", 2);
            let faces = listed(&pane, "Type");
            let bold = faces.iter().position(|name| name == "Bold").unwrap() as u32;
            assert_eq!(faces.iter().filter(|name| *name == "Bold").count(), 1);
            changes(editor, surface, || choose(&pane, "Type", bold));
            assert_eq!(chart(editor).text_of(ChartPart::Legend).face(), 700);
            assert!(chart(editor).has_own_text(ChartPart::Legend), "{surface}");
            pane.show(editor);
            let face = control::<gtk::DropDown>(&pane, "Type");
            assert_eq!(face.selected(), bold, "{surface}: the face stays");
        });
    });
}

/// C5-chart-panes AC-56. T121.
#[test]
fn t121_a_part_with_no_name_of_its_own_is_called_by_its_sort() {
    let mut chart = Chart::new(ChartKind::Column);
    let name = ChartPart::AxisName(AxisId::Value);
    assert_eq!(part_name(&chart, name), "Axis Name");
    chart.value_axis.title = Some("Money".into());
    assert_eq!(part_name(&chart, name), "Axis Name: Money");
    let line = ChartPart::Reference(AxisId::Value, 0);
    assert_eq!(part_name(&chart, line), "Reference Line");
}
