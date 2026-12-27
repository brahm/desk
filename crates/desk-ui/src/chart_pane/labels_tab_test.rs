// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Labels tab of the labels chosen in a chart, on the three surfaces
//! (T121, T122, T123, C5-chart-panes AC-63).

use desk_model::chart::{AxisId, ChartKind, ChartPart, Element};

use super::pane_test::{LABELS, Pane, chart, choose, spin, switch, titles, turn};
use crate::editing::TextEditor;
use crate::editing::surfaces_test::{changes, on_every_surface};

/// The rows of the text of any label.
const TEXT: [&str; 7] = [
    "Family",
    "Type",
    "Size",
    "Style",
    "Text Color",
    "Fill",
    "Shadow",
];

fn choose_labels(editor: &TextEditor, pane: &Pane, part: ChartPart) {
    editor.choose_elements(&[Element::Text(part)]);
    pane.show(editor);
}

/// The rows that show or not by the format of a number.
const NUMBER: [&str; 4] = [
    "Decimals",
    "Negative Numbers",
    "Thousands Separator",
    "Custom Formats",
];

/// The rows of the tab before those of the text, but those of [`NUMBER`].
fn own_rows(pane: &Pane, said: &str) -> Vec<String> {
    let mut rows = titles(pane);
    let text = rows.split_off(rows.len() - TEXT.len());
    assert_eq!(text, TEXT, "{said}");
    rows.retain(|row| !NUMBER.contains(&row.as_str()));
    rows
}

#[test]
fn t121_t122_the_labels_chosen_have_the_rows_of_their_sort() {
    use AxisId::{Category, Second, Value};
    use ChartPart::{Axis, AxisName, Series, Summary};
    let sums = ["Format", "Prefix", "Suffix", "Offset"];
    crate::with_gtk(move || {
        on_every_surface(|editor, surface| {
            let pane = Pane::new(editor, LABELS, ChartKind::TwoAxis, |chart| {
                chart.value_axis2.title = Some("People".into());
                chart.styles_mut()[1].labels.show = true;
            });
            let show = |part| {
                choose_labels(editor, &pane, part);
                own_rows(&pane, &format!("{surface}: {part:?}"))
            };
            let labels = [
                "Format",
                "Prefix",
                "Suffix",
                "Show Minimum Value",
                "Label Angle",
            ];
            assert_eq!(show(Axis(Second)), labels, "{surface}");
            assert_eq!(show(Axis(Value)), labels, "{surface}");
            let names = ["Category Labels", "Show Last Category", "Label Angle"];
            assert_eq!(show(Axis(Category)), names, "{surface}");
            assert!(show(AxisName(Second)).is_empty(), "{surface}");
            let values = [
                "Format",
                "Prefix",
                "Suffix",
                "Position",
                "Fit Automatically",
            ];
            assert_eq!(show(Series(1)), values, "{surface}");

            editor.change_chart("Chart Type", |chart| {
                chart.set_kind(ChartKind::StackedColumn, "");
                chart.summary = Some(Default::default());
            });
            assert_eq!(show(Summary), sums, "{surface}");
            editor.change_chart("Chart Type", |chart| {
                chart.set_kind(ChartKind::Pie, "");
                chart.styles_mut()[1].labels.show = true;
            });
            let slice = ["Data Point Names", "Values", "Format", "Prefix", "Suffix"];
            assert_eq!(show(Series(1)), slice, "{surface}");
        });
    });
}

#[test]
fn t121_the_labels_chosen_change_alone() {
    use AxisId::{Category, Value};
    use ChartPart::{Axis, AxisName, Series};
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let pane = Pane::new(editor, LABELS, ChartKind::Column, |chart| {
                chart.value_axis.title = Some("Money".into());
                chart.styles_mut()[0].labels.show = true;
            });
            for (part, others) in [
                (Axis(Value), [AxisName(Value), Axis(Category), Series(0)]),
                (AxisName(Value), [Axis(Value), Axis(Category), Series(0)]),
                (Series(0), [Axis(Value), Axis(Category), Series(1)]),
            ] {
                let choose_again = || choose_labels(editor, &pane, part);
                let before = chart(editor);
                choose_again();
                changes(editor, surface, || spin(&pane, "Size", 17.0));
                choose_again();
                changes(editor, surface, || turn(&pane, "Underline"));
                choose_again();
                changes(editor, surface, || choose(&pane, "Fill", 1));
                choose_again();
                changes(editor, surface, || switch(&pane, "Shadow", true));
                let now = chart(editor);
                let text = now.text_of(part);
                assert_eq!(text.size, 17_000, "{surface}: {part:?}");
                assert!(text.underline && text.shadow.is_some(), "{surface}");
                assert!(text.background.is_some(), "{surface}: {part:?}");
                for other in others {
                    let same = now.text_of(other) == before.text_of(other);
                    assert!(same, "{surface}: {part:?} changed {other:?}");
                }
            }
            // The rows of the axis are those of the axis chosen.
            choose_labels(editor, &pane, Axis(Category));
            changes(editor, surface, || choose(&pane, "Label Angle", 1));
            assert_eq!(chart(editor).category_axis.label_angle, 45, "{surface}");
            choose_labels(editor, &pane, Axis(Value));
            changes(editor, surface, || {
                switch(&pane, "Show Minimum Value", false)
            });
            assert!(!chart(editor).value_axis.min_label, "{surface}");
        });
    });
}
