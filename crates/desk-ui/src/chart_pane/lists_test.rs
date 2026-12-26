// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The lists of the tabs of a chart whose choices are of the chart itself.

use std::rc::Rc;

use desk_model::chart::{Chart, ChartKind, ChartLine, Interactive, ReferenceKind, ReferenceLine};

use super::ChartGroups;
use crate::editing::surfaces_test::on_every_surface;
use crate::rows::ComboRow;

/// T121, W141 and B-013: a choice in a list of the parts, the axes, the series,
/// the reference lines or the data sets stays. Each once filled its list again
/// while it told of the choice, which went round without an end.
#[test]
fn t121_a_choice_in_a_list_of_the_chart_stays() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            editor.insert_chart(ChartKind::TwoAxis);
            let held = editor.clone();
            let groups = ChartGroups::new(Rc::new(move || Some(held.clone())));
            groups.show(editor);
            let choose = |name: &str, list: &ComboRow| {
                list.set_selected(1);
                assert_eq!(list.selected(), 1, "{name} on a {surface}");
            };
            choose("Axis", &groups.axis_which);
            choose("Text Of", &groups.text_part);
            choose("Series", &groups.which);
            editor.change_chart("Reference Line", |chart: &mut Chart| {
                let line = ReferenceLine {
                    kind: ReferenceKind::Average,
                    name: String::new(),
                    show_name: false,
                    show_value: false,
                    line: ChartLine::REFERENCE,
                };
                chart.kind = ChartKind::Column;
                chart.value_axis.reference_lines = vec![line.clone(), line];
            });
            groups.show(editor);
            choose("Reference Line", &groups.reference_which);
            editor.change_chart("Interactive Chart", |chart: &mut Chart| {
                chart.interactive = Some(Interactive::default());
            });
            groups.show(editor);
            choose("Data Set", &groups.data_set);
            let chart = editor.selected_chart().unwrap();
            assert_eq!(chart.interactive.unwrap().shown, 1, "on a {surface}");
        });
    });
}
