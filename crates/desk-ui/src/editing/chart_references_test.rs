// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The cells of a chart chosen on its sheet (T117, C5-chart-references).

use desk_model::NodeId;
use desk_model::chart::ChartKind;

use super::super::TextEditor;
use super::super::chart_cells_test::on_a_sheet;
use super::super::formula_test::middle;
use super::super::surfaces_test::{last, select_cells};
use super::*;

/// Runs a test on a column chart of the sales of green tea, with its cells being
/// chosen. The table has those of black tea too.
fn on_a_chart(
    test: impl Fn(&TextEditor, NodeId, NodeId) + Send + std::panic::UnwindSafe + 'static,
) {
    on_a_sheet(move |editor, table| {
        select_cells(editor, table, (1, 1), (3, 1));
        editor.insert_chart(ChartKind::Column);
        let chart = last(editor);
        editor.edit_chart_references();
        assert_eq!(editor.chart_of_references(), Some(chart));
        test(editor, table, chart);
    });
}

/// A press in the middle of a cell, and whether the mode took it.
fn press(editor: &TextEditor, table: NodeId, cell: (u32, u32)) -> bool {
    let (page, x, y) = middle(editor, table, cell);
    editor.press_for_references(page, x, y, 1)
}

/// Moves the pointer to a cell and lets go there.
fn drop_on(editor: &TextEditor, table: NodeId, cell: (u32, u32)) {
    let (page, x, y) = middle(editor, table, cell);
    let (x, y) = editor.view.to_area(page, x.into(), y.into()).unwrap();
    assert!(editor.drag_for_references(x, y));
    editor.end_references_drag();
}

fn names(editor: &TextEditor, chart: NodeId) -> Vec<String> {
    let chart = editor.chart_of(chart).unwrap();
    let of = |series| chart.series_name(series).to_string();
    (0..chart.series_count()).map(of).collect()
}

/// The marks of the values, which have dots, and of the names.
fn marks(editor: &TextEditor) -> (usize, usize) {
    let marks = editor.view.shown_reference_marks();
    let values = marks.iter().filter(|mark| mark.handles).count();
    (values, marks.len() - values)
}

#[test]
fn t117_a_drag_over_cells_adds_them_to_the_chart() {
    // C5-chart-references AC-5, AC-7 and AC-12.
    on_a_chart(|editor, table, chart| {
        assert_eq!(marks(editor), (1, 1));
        assert!(press(editor, table, (1, 2)));
        assert_eq!(marks(editor), (2, 1), "the cells of the drag");
        drop_on(editor, table, (3, 2));
        assert_eq!(names(editor, chart), ["Green", "Black"]);
        assert_eq!(marks(editor), (2, 2));
        let undo = editor.undo_name();
        assert_eq!(undo.as_deref(), Some("Edit Chart Data"));
        editor.undo();
        assert_eq!(names(editor, chart), ["Green"]);
        assert_eq!(editor.chart_of_references(), Some(chart), "still on");
        assert_eq!(marks(editor), (1, 1));
        editor.redo();
        assert_eq!(marks(editor), (2, 2));

        // One cell alone is a series too.
        editor.undo();
        assert!(press(editor, table, (1, 3)));
        editor.end_references_drag();
        assert_eq!(names(editor, chart).len(), 2);
    });
}

#[test]
fn t117_headers_letters_and_numbers_add_a_whole_line() {
    // C5-chart-references AC-6 and AC-8.
    on_a_chart(|editor, table, chart| {
        let (of, plotted) = editor.plotted_lines().unwrap();
        let line = plotted.lines[0];
        assert_eq!((of, plotted.rows, line.0, line.2), (table, false, 1, 0));

        assert!(press(editor, table, (2, 0)), "a header of a row");
        assert_eq!(names(editor, chart), ["Green"], "adds nothing");
        assert!(press(editor, table, (0, 2)));
        assert_eq!(names(editor, chart), ["Green", "Black"]);
        assert_eq!(editor.plotted_lines().unwrap().1.lines.len(), 2);

        editor.undo();
        let on = middle(editor, table, (0, 2));
        editor.press_reference_bar(chart, Part::Row(2), on);
        assert_eq!(names(editor, chart), ["Green"]);
        editor.press_reference_bar(chart, Part::Column(2), on);
        assert_eq!(names(editor, chart), ["Green", "Black"]);
    });
}

#[test]
fn t117_the_dots_of_a_series_change_its_cells() {
    // C5-chart-references AC-9.
    on_a_chart(|editor, table, chart| {
        let mark = editor.view.shown_reference_marks()[1].at;
        let dot = |x: f64, y: f64| (mark.page, x as f32, y as f32);
        let points = || {
            let chart = editor.chart_of(chart).unwrap();
            let first = chart.category_name(0).to_string();
            (first, chart.category_count(), chart.series_count())
        };
        assert_eq!(points(), ("Jan".into(), 3, 1));
        let (page, x, y) = dot(mark.x1, mark.y1);
        assert!(editor.press_for_references(page, x, y, 1));
        // The pointer leaves the column, and the cells do not.
        drop_on(editor, table, (2, 2));
        assert_eq!(points(), ("Jan".into(), 2, 1));
        editor.undo();
        let (page, x, y) = dot(mark.x0, mark.y0);
        assert!(editor.press_for_references(page, x, y, 1));
        drop_on(editor, table, (2, 1));
        assert_eq!(points(), ("Feb".into(), 2, 1));
    });
}

#[test]
fn t117_the_menu_of_a_series_deletes_it() {
    // C5-chart-references AC-10 and AC-13.
    on_a_chart(|editor, table, chart| {
        assert!(press(editor, table, (0, 2)));
        let menu = editor.series_menu(1).unwrap();
        let name = menu.item_attribute_value(0, "label", None).unwrap();
        assert_eq!(name.str(), Some("Black"));
        let look = editor.chart_of(chart).unwrap().style(1);
        let delete = || {
            let actions = editor.series_actions();
            actions.activate_action("delete", Some(&0_u32.to_variant()));
        };
        delete();
        assert_eq!(names(editor, chart), ["Black"]);
        assert_eq!(editor.chart_of(chart).unwrap().style(0), look);
        delete();
        assert!(names(editor, chart).is_empty());
        assert_eq!(marks(editor), (0, 0));
        assert_eq!(editor.chart_of_references(), Some(chart));
        assert!(press(editor, table, (0, 1)));
        assert_eq!(names(editor, chart), ["Green"]);
    });
}

#[test]
fn t117_the_rows_or_the_columns_are_the_series() {
    // C5-chart-references AC-11.
    on_a_chart(|editor, table, chart| {
        assert!(press(editor, table, (1, 2)));
        drop_on(editor, table, (3, 2));
        assert_eq!(editor.references_plot(), Some((false, None)));
        editor.plot_references(true);
        assert_eq!(names(editor, chart), ["Jan", "Feb", "Mar"]);
        assert_eq!(editor.references_plot(), Some((true, None)));
        assert!(editor.plotted_lines().unwrap().1.rows);
        editor.plot_references(false);
        assert_eq!(names(editor, chart), ["Green", "Black"]);

        editor.change_chart("Chart Type", |chart| {
            chart.set_kind(ChartKind::Scatter, "Size");
        });
        let (_, share) = editor.references_plot().unwrap();
        editor.share_x_of_references(!share.unwrap());
        assert_eq!(editor.references_plot(), Some((false, share.map(|on| !on))));
    });
}

#[test]
fn t117_what_ends_the_choice_of_the_cells() {
    // C5-chart-references AC-3 and AC-4.
    on_a_chart(|editor, table, chart| {
        let document = editor.document();
        let sheet = document.sheets().unwrap()[0].id;
        assert_eq!(editor.sheets_of_references(), [sheet]);
        let again = || {
            assert!(editor.chart_of_references().is_none());
            assert_eq!(marks(editor), (0, 0));
            assert!(editor.plotted_lines().is_none());
            editor.select_objects(vec![chart]);
            editor.edit_chart_references();
            assert!(editor.chart_of_references().is_some());
        };
        assert!(editor.finish_chart_references());
        assert_eq!(editor.selected_objects(), [chart]);
        again();
        // A place with nothing on it.
        assert!(!editor.press_for_references(0, 2.0, 2.0, 1));
        again();
        select_cells(editor, table, (1, 1), (1, 1));
        again();
        editor.lock_objects(true);
        assert!(editor.chart_of_references().is_none());
        editor.edit_chart_references();
        assert!(editor.chart_of_references().is_none(), "a locked chart");
    });
}

#[test]
fn t117_the_first_cells_take_the_place_of_the_data_of_a_chart() {
    // C5-chart-references AC-1.
    on_a_sheet(|editor, table| {
        editor.select_objects(Vec::new());
        editor.insert_chart(ChartKind::Column);
        let chart = last(editor);
        assert!(editor.chart_of(chart).unwrap().cells.is_none());
        editor.edit_chart_references();
        assert_eq!(marks(editor), (0, 0));
        assert!(press(editor, table, (1, 1)));
        drop_on(editor, table, (3, 2));
        assert_eq!(names(editor, chart), ["Green", "Black"]);
    });
}

#[test]
fn t117_the_cells_of_another_sheet_enter_the_chart() {
    // C5-chart-references AC-2, AC-3 and AC-7.
    on_a_chart(|editor, _, chart| {
        editor.change_document("Add Sheet", |edit| edit.add_sheet(None, "Sheet", "Table"));
        assert_eq!(editor.chart_of_references(), Some(chart));
        let document = editor.document();
        let sheets = document.sheets().unwrap();
        let there = |object: &&desk_model::Object| object.anchor == Anchor::Sheet(sheets[1].id);
        let table = document.objects().iter().find(there).unwrap().id;
        editor.view.turn_to(1);
        assert!(press(editor, table, (1, 1)));
        drop_on(editor, table, (3, 1));
        assert_eq!(names(editor, chart).len(), 2);
        assert_eq!(editor.sheets_of_references().len(), 2);
    });
}
