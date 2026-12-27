// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The cells of the series of a chart and their order, in the tabs
//! (T117, C5-chart-references).

use adw::prelude::*;
use desk_model::NodeId;
use desk_model::chart::ChartKind;

use super::pane_test::{Pane, button, chart, choose, control, titles, write};
use crate::editing::TextEditor;
use crate::editing::chart_cells_test::on_a_sheet;
use crate::editing::surfaces_test::{changes, on_every_surface, select_cells};

/// The Series tab of a chart of the sales of two teas.
fn sales(editor: &TextEditor, table: NodeId, kind: ChartKind) -> Pane {
    select_cells(editor, table, (1, 1), (3, 2));
    let tab = if kind.is_round() { 3 } else { 2 };
    Pane::new(editor, tab, kind, |_| {})
}

fn field(pane: &Pane, title: &str) -> Option<adw::EntryRow> {
    let mut rows = pane.all::<adw::EntryRow>().into_iter();
    rows.find(|row| row.title() == title)
}

fn text(pane: &Pane, title: &str) -> String {
    field(pane, title).unwrap().text().into()
}

fn names(editor: &TextEditor) -> Vec<String> {
    let chart = chart(editor);
    let of = |series| chart.series_name(series).to_string();
    (0..chart.series_count()).map(of).collect()
}

fn order(pane: &Pane) -> (gtk::DropDown, String) {
    let list = control::<gtk::DropDown>(pane, "Order");
    let own = list.selected_item().unwrap();
    let own = own.downcast::<gtk::StringObject>().unwrap().string();
    (list, own.into())
}

#[test]
fn t117_the_cells_of_a_series_show_and_change() {
    // C5-chart-references AC-14 and AC-15. NGRF-07.
    on_a_sheet(|editor, table| {
        let pane = sales(editor, table, ChartKind::Column);
        assert!(field(&pane, "Value").is_none(), "of all the series");
        pane.choose_one(editor, 1);
        assert_eq!(text(&pane, "Value"), "Table 2::C2:C4");
        assert_eq!(text(&pane, "Name"), "Table 2::C1");
        changes(editor, "values", || write(&pane, "Value", "C2:C3"));
        assert_eq!(chart(editor).value(1, 2), None);
        assert_eq!(text(&pane, "Value"), "Table 2::C2:C3");
        assert_eq!(chart(editor).value(1, 1), Some(21.0));
        assert_eq!(editor.undo_name().as_deref(), Some("Edit Chart Data"));
        changes(editor, "a name", || write(&pane, "Name", "A2"));
        assert_eq!(names(editor), ["Green", "Jan"]);

        // What is no line of cells leaves the chart, and the text goes back.
        let before = editor.document();
        for wrong in ["", "B2:C3", "tea", "Nowhere::B2"] {
            write(&pane, "Value", wrong);
            assert_eq!(text(&pane, "Value"), "Table 2::C2:C3", "{wrong}");
        }
        assert!(editor.document().objects() == before.objects());

        // The table has what it had: Undo takes the changes of the chart alone.
        let kept = editor.table_of(table);
        editor.undo();
        editor.undo();
        assert_eq!(names(editor), ["Green", "Black"]);
        assert!(editor.table_of(table) == kept);
    });
}

#[test]
fn t117_the_order_of_a_series_is_a_list() {
    // C5-chart-references AC-16. NS-0495.
    on_a_sheet(|editor, table| {
        for kind in [ChartKind::Column, ChartKind::Mixed, ChartKind::Pie] {
            let pane = sales(editor, table, kind);
            let (list, own) = order(&pane);
            assert_eq!((list.is_sensitive(), own.as_str()), (false, "Multiple"));
            pane.choose_one(editor, 1);
            assert_eq!(order(&pane).1, "2");
            changes(editor, "the order", || choose(&pane, "Order", 0));
            assert_eq!(names(editor), ["Black", "Green"]);
            assert_eq!(editor.chosen_series(), [0], "the same series");
            assert_eq!(order(&pane).1, "1");
        }
    });
}

#[test]
fn t117_points_have_cells_of_each_value() {
    // C5-chart-references AC-14. NS-0499.
    on_a_sheet(|editor, table| {
        let pane = sales(editor, table, ChartKind::Scatter);
        assert_eq!(text(&pane, "X Value"), "Table 2::B2:B4");
        assert_eq!(text(&pane, "Y Value"), "Table 2::C2:C4");
        assert!(field(&pane, "Size").is_none() && field(&pane, "Value").is_none());
        changes(editor, "x", || write(&pane, "X Value", "B2, B4"));
        assert_eq!(chart(editor).value(0, 1), Some(12.0));
        let pane = sales(editor, table, ChartKind::Bubble);
        assert!(field(&pane, "Size").is_some(), "{:?}", titles(&pane));
    });
}

#[test]
fn t117_the_categories_have_cells_in_the_axis_tab() {
    // C5-chart-references AC-17. NS-0469.
    on_a_sheet(|editor, table| {
        select_cells(editor, table, (1, 1), (3, 2));
        let pane = Pane::new(editor, 1, ChartKind::Column, |_| {});
        assert!(field(&pane, "Labels").is_none(), "of the axis of values");
        pane.first::<adw::ToggleGroup>().set_active(1);
        assert_eq!(text(&pane, "Labels"), "Table 2::A2:A4");
        changes(editor, "labels", || write(&pane, "Labels", "C2:C4"));
        assert_eq!(chart(editor).category_name(0), "20");
        changes(editor, "no labels", || write(&pane, "Labels", ""));
        assert_eq!(chart(editor).category_name(0), "1");

        // The button goes to the cells on the sheet.
        let row = field(&pane, "Labels").unwrap();
        button(&row, "Choose the Cells");
        assert!(editor.chart_of_references().is_some());
    });
}

#[test]
fn t117_a_chart_with_data_of_its_own_has_no_cells_to_write() {
    // C5-chart-references AC-14.
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let pane = Pane::new(editor, 2, ChartKind::Column, |_| {});
            pane.choose_one(editor, 1);
            assert!(field(&pane, "Value").is_none(), "{surface}");
            assert!(!titles(&pane).contains(&"Order".to_string()), "{surface}");
        });
    });
}
