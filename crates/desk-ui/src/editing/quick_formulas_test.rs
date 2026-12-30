// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The quick formulas and the instant calculations on a page, a sheet and a
//! slide (T105-quick-formulas).

use desk_model::NodeId;
use desk_model::table::{Area, blanks, filled};

use super::formula_test::{fill, on_two_tables};
use super::surfaces_test::select_cells;
use super::{DraggedCalculation, TextEditor};

/// What a cell holds and what it shows.
fn cell(editor: &TextEditor, id: NodeId, (row, col): (u32, u32)) -> (String, String) {
    let table = editor.table_of(id).unwrap();
    let source = table.source_text(row, col, &editor.locale());
    let values = editor.table_values(&table);
    let shown = table.shown(&values, row, col, &editor.locale()).text;
    (source, shown)
}

fn pair(source: &str, shown: &str) -> (String, String) {
    (source.into(), shown.into())
}

// T105 AC-2 to T105 AC-7.
#[test]
fn t105_a_quick_formula_goes_beside_the_cells() {
    on_two_tables(|editor, surface, prices, total| {
        let focus = || editor.selected_cells().unwrap().focus;
        // Two columns, whose results go below in one step of Undo.
        select_cells(editor, prices, (1, 1), (2, 2));
        editor.quick_formula("SUM");
        assert_eq!(
            cell(editor, prices, (3, 1)),
            pair("=SUM(B2:B3)", "30"),
            "{surface}"
        );
        assert_eq!(
            cell(editor, prices, (3, 2)),
            pair("=SUM(C2:C3)", "3"),
            "{surface}"
        );
        let cells = editor.selected_cells().unwrap();
        assert_eq!((cells.anchor, cells.focus), ((3, 1), (3, 2)), "{surface}");
        editor.undo();
        assert_eq!(cell(editor, prices, (3, 1)).0, "");
        assert_eq!(cell(editor, prices, (3, 2)).0, "");
        // A row, whose result goes after it.
        select_cells(editor, prices, (1, 1), (1, 2));
        editor.quick_formula("PRODUCT");
        assert_eq!(focus(), (1, 3), "{surface}");
        assert_eq!(cell(editor, prices, (1, 3)), pair("=PRODUCT(B2:C2)", "10"));
        // Whole columns, with a footer more.
        let rows = editor.table_of(prices).unwrap().rows();
        select_cells(editor, prices, (0, 1), (rows - 1, 1));
        editor.quick_formula("AVERAGE");
        assert_eq!(
            editor.table_of(prices).unwrap().footer_rows(),
            1,
            "{surface}"
        );
        assert_eq!(focus(), (rows, 1), "{surface}");
        assert_eq!(cell(editor, prices, (rows, 1)).1, "15", "{surface}");
        editor.undo();
        assert_eq!(editor.table_of(prices).unwrap().rows(), rows);
        // An empty cell takes those above it.
        select_cells(editor, prices, (3, 1), (3, 1));
        editor.quick_formula("MAX");
        assert_eq!(
            cell(editor, prices, (3, 1)),
            pair("=MAX(B2:B3)", "20"),
            "{surface}"
        );
        // With nothing beside it, the function waits in the editor.
        select_cells(editor, total, (2, 2), (2, 2));
        editor.quick_formula("SUM");
        let field = editor.formula_editor().unwrap().field.clone();
        let blank = blanks(&field.text()).remove(0);
        assert_eq!(filled(&field.text()), "SUM()", "{surface}");
        assert_eq!(field.selected(), blank.range, "{surface}");
        editor.cancel_formula();
        // A new formula, and a function that is not one of them.
        editor.new_formula();
        assert!(editor.formula_open(), "{surface}");
        editor.cancel_formula();
        editor.quick_formula("NOW");
        assert!(!editor.formula_open());
    });
}

// T105 AC-1.
#[test]
fn t105_the_commands_follow_the_selection() {
    on_two_tables(|editor, surface, prices, _| {
        let on = |action: &str| {
            let mut state = crate::commands::State::default();
            editor.selected_cell_state(&mut state);
            state.objects = 1;
            let command = crate::commands::SHARED
                .iter()
                .find(|c| c.action == Some(action));
            command.unwrap().when.unwrap().holds(&state)
        };
        select_cells(editor, prices, (1, 1), (1, 1));
        assert!(
            on("win.quick-formula('SUM')") && on("win.new-formula"),
            "{surface}"
        );
        select_cells(editor, prices, (1, 1), (2, 1));
        assert!(
            on("win.quick-formula('SUM')") && !on("win.new-formula"),
            "{surface}"
        );
        editor.toggle_cells(prices, Area::cell(1, 2));
        assert!(!on("win.quick-formula('SUM')"), "{surface}");
    });
}

// T105 AC-8, T105 AC-10.
#[test]
fn t008_the_calculations_read_the_cells_and_go_in_another() {
    on_two_tables(|editor, surface, prices, total| {
        let names = ["SUM", "COUNTA", "MEDIAN", "COUNTBLANK", "RANGE"].map(str::to_owned);
        select_cells(editor, prices, (1, 1), (1, 1));
        assert_eq!(editor.calculated_cells(), None, "{surface}");
        select_cells(editor, prices, (1, 1), (3, 1));
        let cells = editor.calculated_cells().unwrap();
        let results = editor.calculations(&cells, &names);
        let shown = ["30", "2", "15", "1", "10"].map(|text| Some(text.to_owned()));
        assert_eq!(results, shown, "{surface}");
        // Cells in two places.
        editor.toggle_cells(prices, Area::cell(1, 2));
        let cells = editor.calculated_cells().unwrap();
        assert_eq!(editor.calculations(&cells, &names)[0], Some("31".into()));
        // One dropped on a cell of another table writes its formula.
        let sum = DraggedCalculation {
            name: "SUM".into(),
            cells,
        };
        assert!(editor.drop_calculation(&sum, total, (2, 1)), "{surface}");
        let name = editor.table_of(prices).unwrap().name.clone();
        let formula = format!("=SUM({name}::C2,{name}::B2:B4)");
        assert_eq!(
            cell(editor, total, (2, 1)),
            (formula, "31".into()),
            "{surface}"
        );
        assert_eq!(editor.selected_cells().unwrap().id, total);
        // What an error leaves out.
        fill(editor, prices, &[(3, 1, "=1/0")]);
        select_cells(editor, prices, (1, 1), (3, 1));
        let cells = editor.calculated_cells().unwrap();
        let results = editor.calculations(&cells, &names);
        assert_eq!(
            (&results[0], &results[1]),
            (&None, &Some("3".into())),
            "{surface}"
        );
    });
}
