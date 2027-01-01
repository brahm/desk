// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The charts of the cells of a spreadsheet, in the editor
//! (T117-charts-of-cells).

use desk_model::chart::{Chart, ChartKind};
use desk_model::{Document, Frame, NodeId, ObjectKind};

use super::TextEditor;
use super::formula_test::fill;
use super::objects::find;
use super::surfaces_test::{last, select_cells};

/// Runs a test in a sheet with a table of two teas in two months.
pub(super) fn on_a_sheet(
    test: impl Fn(&TextEditor, NodeId) + Send + std::panic::UnwindSafe + 'static,
) {
    crate::with_gtk(move || {
        let document = Document::new_spreadsheet("Sheet", "Table");
        let editor = editor_of(document);
        editor.insert_table_of(None, Some(desk_model::table::TableKind::Headers));
        let table = last(&editor);
        fill(
            &editor,
            table,
            &[
                (0, 1, "Green"),
                (0, 2, "Black"),
                (1, 0, "Jan"),
                (2, 0, "Feb"),
                (3, 0, "Mar"),
                (1, 1, "10"),
                (2, 1, "11"),
                (3, 1, "12"),
                (1, 2, "20"),
                (2, 2, "21"),
                (3, 2, "22"),
            ],
        );
        test(&editor, table);
    });
}

fn editor_of(document: Document) -> TextEditor {
    TextEditor::new(&crate::view::DocumentView::new(), document)
}

fn names(chart: &Chart) -> Vec<&str> {
    (0..chart.series_count())
        .map(|s| chart.series_name(s))
        .collect()
}

/// The chart as it is drawn on the page.
fn drawn(editor: &TextEditor, id: NodeId) -> String {
    let state = editor.state.borrow();
    let (_, placed) = find(&state.layout, id).unwrap();
    format!("{:?}", placed.chart.as_ref().unwrap().drawing)
}

fn has_cells(editor: &TextEditor, id: NodeId) -> bool {
    match &editor.object_by_id(id).kind {
        ObjectKind::Chart(chart) => chart.cells.is_some(),
        _ => panic!("no chart"),
    }
}

/// T117 AC-1, T117 AC-5, T117 AC-14: a chart of the cells selected stands
/// under their table and is drawn again as they change.
#[test]
fn t117_a_new_chart_shows_the_cells_selected() {
    on_a_sheet(|editor, table| {
        select_cells(editor, table, (1, 1), (3, 2));
        editor.insert_chart(ChartKind::Column);
        let id = last(editor);
        assert_eq!(editor.selected_objects(), [id]);
        let chart = editor.selected_chart().unwrap();
        assert_eq!(names(&chart), ["Green", "Black"]);
        assert_eq!(chart.category_name(2), "Mar");
        let (over, under) = (
            editor.object_by_id(table).frame,
            editor.object_by_id(id).frame,
        );
        assert_eq!(under.x, over.x);
        assert!(under.y >= over.y + over.height);

        // Without a window it is too small for its bars.
        let mut object = editor.object_by_id(id);
        object.frame = Frame::from_pt(100.0, 300.0, 300.0, 200.0);
        editor.edit_objects("Resize", vec![object], false);
        let before = drawn(editor, id);
        select_cells(editor, table, (1, 1), (1, 1));
        editor.change_table("Typing", |table, _| {
            table.type_text(1, 1, "=B3*9", &desk_model::table::Locale::en_us());
        });
        assert_ne!(drawn(editor, id), before);
        editor.select_objects(vec![id]);
        assert_eq!(editor.selected_chart().unwrap().value(0, 0), Some(99.0));
        editor.undo();
        assert_eq!(drawn(editor, id), before);

        // Its look changes and its cells stay.
        editor.select_objects(vec![id]);
        editor.change_chart("Title", |chart| chart.title = Some("Teas".into()));
        assert!(has_cells(editor, id));

        // A table selected as an object gives all its cells.
        editor.select_objects(vec![table]);
        editor.insert_chart(ChartKind::Line);
        let all = editor.selected_chart().unwrap();
        assert!(names(&all).starts_with(&["Green", "Black"]));

        // Nothing selected, and the chart has data of its own.
        editor.select_objects(Vec::new());
        editor.insert_chart(ChartKind::Column);
        assert!(!has_cells(editor, last(editor)));
    });
}

/// T117 AC-10, T117 AC-11: a copy in the document shows the same cells, and one
/// in another document has the values.
#[test]
fn t117_copies_of_a_chart_go_to_other_documents() {
    on_a_sheet(|editor, table| {
        select_cells(editor, table, (1, 1), (3, 2));
        editor.insert_chart(ChartKind::Column);
        let id = last(editor);
        let copied = editor.selected_on_page().unwrap();
        editor.paste_copied(&copied, true);
        let copy = last(editor);
        assert!(copy != id && has_cells(editor, copy));
        editor.select_objects(vec![id]);
        editor.duplicate_objects();
        assert!(has_cells(editor, last(editor)));

        // A new sheet starts with the same names and the same identifiers.
        for document in [
            Document::new_word_processing(),
            Document::new_presentation(),
            Document::new_spreadsheet("Sheet", "Table"),
        ] {
            let other = editor_of(document);
            other.paste_copied(&copied, true);
            let pasted = last(&other);
            assert!(!has_cells(&other, pasted));
            other.select_objects(vec![pasted]);
            let chart = other.selected_chart().unwrap();
            assert_eq!(names(&chart), ["Green", "Black"]);
            assert_eq!(chart.value(1, 2), Some(22.0));
        }

        // A chart of a text keeps its own data on a sheet.
        let text = editor_of(Document::new_word_processing());
        text.insert_chart(ChartKind::Column);
        let own = text.selected_chart().unwrap();
        let copied = text.selected_on_page().unwrap();
        editor.paste_copied(&copied, true);
        let pasted = editor.selected_chart().unwrap();
        assert_eq!(pasted.data, own.data);
        assert!(pasted.cells.is_none());
    });
}
