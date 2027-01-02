// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Copy, paste and move of cells on a page, a sheet and a slide
//! (T079-copy-of-cells).

use desk_model::table::{Area, Axis, CellFill, Locale};
use desk_model::{NodeId, Rgba};
use gtk::prelude::*;

use super::TextEditor;
use super::comments::CommentTarget;
use super::formula_test::{fill, on_two_tables};
use super::object_inserts::NewShape;
use super::surfaces_test::{changes, last, select_cells};

/// A command of the editor.
type Run = fn(&TextEditor);

const RED: Option<CellFill> = Some(CellFill::Color(Rgba::rgb(200, 30, 30)));

/// What was typed in a cell.
fn source(editor: &TextEditor, id: NodeId, row: u32, col: u32) -> String {
    let table = editor.table_of(id).unwrap();
    table.source_text(row, col, &Locale::en_us())
}

fn fill_of(editor: &TextEditor, id: NodeId, row: u32, col: u32) -> Option<CellFill> {
    editor.table_of(id).unwrap().cell_fill(row, col)
}

/// Copies the prices with their totals under them: B2 to C4, where row 4 sums
/// the two above, with a color.
fn copy_totals(editor: &TextEditor, prices: NodeId) {
    fill(editor, prices, &[(3, 1, "=SUM(B2:B3)"), (3, 2, "=C$2+1")]);
    select_cells(editor, prices, (3, 1), (3, 2));
    editor.set_cell_fill(RED);
    select_cells(editor, prices, (1, 1), (3, 2));
    editor.copy();
}

/// T079 AC-1, T079 AC-2, T079 AC-4: cells are pasted with formulas and look, in
/// their table and in another, and are selected.
#[test]
fn t079_ncel_10_cells_are_pasted_with_their_formulas() {
    on_two_tables(|editor, surface, prices, total| {
        copy_totals(editor, prices);
        let sizes = |id| {
            let table = editor.table_of(id).unwrap();
            (table.rows(), table.cols())
        };
        let (rows, cols) = sizes(total);
        select_cells(editor, total, (1, 1), (1, 1));
        changes(editor, surface, || editor.paste());
        assert_eq!(source(editor, total, 2, 1), "20", "{surface}");
        assert_eq!(source(editor, total, 3, 1), "=SUM(B2:B3)", "{surface}");
        assert_eq!(fill_of(editor, total, 3, 2), RED, "{surface}");
        // Past the end, the table grows.
        select_cells(editor, total, (rows - 2, cols - 1), (rows - 2, cols - 1));
        editor.paste();
        assert_eq!(sizes(total), (rows + 1, cols + 1), "{surface}");
        assert_eq!(
            editor
                .selected_cells()
                .map(|cells| (cells.anchor, cells.focus)),
            Some(((rows - 2, cols - 1), (rows, cols))),
            "{surface}"
        );
        // A reference with a $ keeps its row, and the column moves along.
        let kept = source(editor, total, rows, cols);
        assert!(kept.ends_with("$2+1") && kept != "=C$2+1", "{kept}");
    });
}

/// T079 AC-3: one cell copied fills those selected, and is one step to undo.
#[test]
fn t079_one_cell_goes_in_all_those_selected() {
    on_two_tables(|editor, surface, prices, total| {
        fill(editor, prices, &[(3, 1, "=B2*2")]);
        editor.select_cell(prices, (3, 1));
        editor.copy();
        select_cells(editor, total, (1, 1), (2, 2));
        changes(editor, surface, || editor.paste());
        for (row, col, text) in [(1, 1, "=#REF!*2"), (2, 1, "=#REF!*2")] {
            assert_ne!(source(editor, total, row, col), "", "{surface}: {text}");
        }
        select_cells(editor, prices, (3, 2), (4, 3));
        editor.paste();
        assert_eq!(source(editor, prices, 3, 2), "=C2*2", "{surface}");
        assert_eq!(source(editor, prices, 4, 3), "=D3*2", "{surface}");
    });
}

/// T079 AC-6, T079 AC-7: the look of the place stays with Paste and Match
/// Style, and Paste Formula Results leaves the formulas out.
#[test]
fn t079_nfor_13_what_is_pasted_can_leave_the_look_or_the_formulas() {
    on_two_tables(|editor, surface, prices, total| {
        editor.view.area().clipboard().set_text("Words");
        assert_eq!(editor.copied_cells_have_formulas(), None, "{surface}");
        select_cells(editor, prices, (1, 1), (2, 1));
        editor.copy();
        assert_eq!(
            editor.copied_cells_have_formulas(),
            Some(false),
            "{surface}"
        );
        copy_totals(editor, prices);
        assert_eq!(editor.copied_cells_have_formulas(), Some(true), "{surface}");
        select_cells(editor, total, (1, 1), (1, 1));
        changes(editor, surface, || editor.paste_matching_style());
        assert_eq!(source(editor, total, 3, 1), "=SUM(B2:B3)", "{surface}");
        assert_ne!(fill_of(editor, total, 3, 1), RED, "{surface}");
        editor.undo();
        select_cells(editor, total, (1, 1), (1, 1));
        changes(editor, surface, || editor.paste_formula_results());
        assert_eq!(source(editor, total, 3, 1), "30", "{surface}");
        assert_eq!(source(editor, total, 3, 2), "2", "{surface}");
        assert_eq!(fill_of(editor, total, 3, 1), RED, "{surface}");
    });
}

/// T079 AC-8, T079 AC-10: cells make a table where none is selected, and a
/// table copied alone goes in the cells selected.
#[test]
fn t079_iop_19_cells_make_a_table_and_a_table_goes_in_cells() {
    on_two_tables(|editor, surface, prices, total| {
        copy_totals(editor, prices);
        let count = editor.document().objects().len();
        editor.select_objects(Vec::new());
        changes(editor, surface, || editor.paste());
        assert_eq!(editor.document().objects().len(), count + 1, "{surface}");
        let new = last(editor);
        let table = editor.table_of(new).unwrap();
        assert_eq!((table.rows(), table.cols()), (3, 2), "{surface}");
        assert_eq!(source(editor, new, 2, 0), "=SUM(A1:A2)", "{surface}");
        assert_eq!(fill_of(editor, new, 2, 0), RED, "{surface}");
        // In the text of a cell, what they show.
        editor.select_cell(total, (1, 1));
        editor.edit_cell(None);
        assert!(!editor.paste_cells_as_table(desk_model::table::Paste::Whole));
        editor.leave_story(None);
        editor.select_objects(vec![new]);
        editor.copy();
        select_cells(editor, total, (1, 1), (1, 1));
        changes(editor, surface, || editor.paste());
        assert_eq!(source(editor, total, 3, 1), "=SUM(B2:B3)", "{surface}");
        assert_eq!(fill_of(editor, total, 3, 1), RED, "{surface}");
    });
}

/// T079 AC-9: the rows and the columns copied make room for themselves.
#[test]
fn t079_copied_rows_and_columns_go_over_no_cell() {
    on_two_tables(|editor, surface, prices, _| {
        fill(editor, prices, &[(3, 1, "=B2+B3"), (3, 2, "=B$3")]);
        let size = || {
            let table = editor.table_of(prices).unwrap();
            (table.rows(), table.cols())
        };
        let (rows, cols) = size();
        editor.select_cell(prices, (3, 0));
        select_cells(editor, prices, (3, 0), (3, cols - 1));
        editor.copy();
        editor.select_cell(prices, (2, 1));
        changes(editor, surface, || editor.insert_copied_cells(Axis::Rows));
        assert_eq!(size(), (rows + 1, cols), "{surface}");
        assert_eq!(source(editor, prices, 3, 0), "Milk", "{surface}");
        // The row that $ keeps is now one row down, with its cell.
        assert_eq!(source(editor, prices, 2, 2), "=B$4", "{surface}");
        select_cells(editor, prices, (0, 1), (rows, 1));
        editor.copy();
        editor.select_cell(prices, (1, 2));
        changes(editor, surface, || {
            editor.insert_copied_cells(Axis::Columns)
        });
        assert_eq!(size(), (rows + 1, cols + 1), "{surface}");
        assert_eq!(source(editor, prices, 0, 2), "Net price", "{surface}");
        assert_eq!(source(editor, prices, 0, 3), "Tax", "{surface}");
    });
}

/// T079 AC-3: several cells copied repeat in an area of several cells, where
/// what is left over is cut.
#[test]
fn t079_ns_0044_cells_repeat_in_the_area_selected() {
    on_two_tables(|editor, surface, prices, total| {
        fill(editor, total, &[(1, 1, "a"), (1, 2, "b")]);
        select_cells(editor, total, (1, 1), (1, 2));
        editor.copy();
        // A selection dragged backwards takes them from its first cell.
        select_cells(editor, prices, (2, 3), (1, 0));
        changes(editor, surface, || editor.paste());
        for row in [1, 2] {
            let line: String = (0..4).map(|col| source(editor, prices, row, col)).collect();
            assert_eq!(line, "abab", "{surface}");
        }
        select_cells(editor, prices, (3, 0), (4, 2));
        editor.paste();
        for row in [3, 4] {
            let line: String = (0..3).map(|col| source(editor, prices, row, col)).collect();
            assert_eq!(line, "aba", "{surface}");
        }
        assert_ne!(source(editor, prices, 3, 3), "b", "{surface}");
        // One column takes the first of theirs, and the table stays as it is.
        let cols = editor.table_of(prices).unwrap().cols();
        select_cells(editor, prices, (1, cols - 1), (3, cols - 1));
        editor.paste();
        let texts = [1, 2, 3].map(|row| source(editor, prices, row, cols - 1));
        assert_eq!(texts, ["a"; 3], "{surface}");
        assert_eq!(editor.table_of(prices).unwrap().cols(), cols, "{surface}");
    });
}

/// T079 AC-11, T079 AC-13, T080: a pasted comment is a copy, and Cut takes the
/// comment with the content and leaves the look.
#[test]
fn t079_t080_a_comment_goes_with_its_cell() {
    on_two_tables(|editor, surface, prices, total| {
        editor.select_cell(prices, (1, 1));
        editor.set_cell_fill(RED);
        let target = editor.comment_target().unwrap();
        assert_eq!(target, CommentTarget::Cell(prices, 1, 1), "{surface}");
        editor.add_comment_on(target, "Ana", "Check").unwrap();
        let comment = |id| editor.table_of(id).unwrap().cell(1, 1).comment;
        let first = comment(prices);
        assert!(first.is_some(), "{surface}");
        editor.select_cell(prices, (1, 1));
        changes(editor, surface, || editor.cut());
        assert_eq!(source(editor, prices, 1, 1), "", "{surface}");
        assert_eq!(comment(prices), None, "{surface}");
        assert_eq!(fill_of(editor, prices, 1, 1), RED, "{surface}");
        editor.select_cell(total, (1, 1));
        editor.paste();
        let pasted = comment(total);
        assert!(pasted.is_some() && pasted != first, "{surface}");
        let document = editor.document();
        let copy = document
            .comments()
            .get(NodeId::from_nonzero(pasted.unwrap()));
        assert_eq!(&*copy.unwrap().text, "Check", "{surface}");
    });
}

/// T079 AC-14, T108 (T108-references AC-13): cells moved to another table keep
/// reading what they read, and what reads them names the table where they are.
#[test]
fn t079_t108_formulas_follow_cells_to_another_table() {
    on_two_tables(|editor, surface, prices, total| {
        let name = |id| editor.table_of(id).unwrap().name.clone();
        let (from, to) = (name(prices), name(total));
        let read = |row, col| format!("={from}::B2+{to}::{}{}", ["B", "C"][col], row + 1);
        // One that reads outside the cells that go, one that reads beside it,
        // and one that reads the other table.
        let formulas = [
            (3, 1, "=C2+B4".to_owned()),
            (3, 2, format!("=SUM(B2:B3)+{to}::A5")),
            (4, 1, "=B3*2+B2".to_owned()),
        ];
        let set = |id, cells: &[(u32, u32, String)]| {
            let cells: Vec<_> = (cells.iter())
                .map(|(row, col, text)| (*row, *col, text.as_str()))
                .collect();
            fill(editor, id, &cells);
        };
        set(prices, &formulas);
        fill(editor, prices, &[(3, 1, "=C2+1")]);
        set(
            total,
            &[
                (1, 2, read(1, 0)),
                (2, 2, format!("={from}::B4+{from}::C2")),
            ],
        );
        let was = editor.document();
        // B3 and B4 of the first table go to B4 and B5 of the second.
        editor.select_cell(prices, (2, 1));
        let area = desk_model::table::Area::between((2, 1), (3, 1));
        changes(editor, surface, || {
            editor.move_cells_to(prices, area, total, (3, 1));
        });
        assert_eq!(source(editor, prices, 2, 1), "", "{surface}");
        assert_eq!(source(editor, total, 3, 1), "20", "{surface}");
        assert_eq!(
            source(editor, total, 4, 1),
            format!("={from}::C2+1"),
            "{surface}"
        );
        // A range that went in part stays.
        let part = format!("=SUM(B2:B3)+{to}::A5");
        assert_eq!(source(editor, prices, 3, 2), part, "{surface}");
        assert_eq!(
            source(editor, prices, 4, 1),
            format!("={to}::B4*2+B2"),
            "{surface}"
        );
        assert_eq!(source(editor, total, 1, 2), read(1, 0), "{surface}");
        assert_eq!(
            source(editor, total, 2, 2),
            format!("=B5+{from}::C2"),
            "{surface}"
        );
        assert_ne!(editor.document(), was);
        // To rows that the table gets for them.
        let rows = editor.table_of(total).unwrap().rows();
        let area = desk_model::table::Area::between((4, 1), (4, 1));
        editor.move_cells_to(prices, area, total, (rows, 1));
        let now = source(editor, total, rows, 1);
        assert_eq!(now, format!("=B4*2+{from}::B2"), "{surface}");
        assert_eq!(
            source(editor, total, 2, 2),
            format!("=B5+{from}::C2"),
            "{surface}"
        );
    });
}

/// T079 AC-16, T080: Delete leaves all but the content and the comment, and
/// Clear leaves nothing.
#[test]
fn t080_delete_empties_a_cell_and_clear_makes_it_new() {
    on_two_tables(|editor, surface, prices, _| {
        editor.select_cell(prices, (1, 1));
        editor.set_cell_fill(RED);
        editor.set_cell_format(desk_model::table::Format::Text);
        let target = editor.comment_target().unwrap();
        editor.add_comment_on(target, "Ana", "Check").unwrap();
        let cell = || editor.table_of(prices).unwrap().cell(1, 1).clone();
        let before = cell();
        for (all, what) in [(false, "Delete"), (true, "Clear")] {
            editor.select_cell(prices, (1, 1));
            changes(editor, surface, || editor.clear_cells(all));
            let now = cell();
            assert!(now.content.is_empty(), "{what} on a {surface}");
            assert_eq!(now.style == before.style, !all, "{what} on a {surface}");
            assert_eq!(now.format == before.format, !all, "{what} on a {surface}");
            assert_eq!(now.comment, None, "{what} on a {surface}");
        }
    });
}

/// T079 AC-11: an object in the line of a cell is copied with it. On a sheet
/// and on a slide a cell takes none (T082).
#[test]
fn t079_an_object_goes_with_its_cell() {
    on_two_tables(|editor, surface, prices, total| {
        if !editor.cells_hold_objects() {
            return;
        }
        let held = |id| {
            let table = editor.object_by_id(id);
            editor.document().objects_in_texts_of(&[table])
        };
        editor.insert_shape(NewShape::Star);
        editor.copy();
        editor.select_cell(prices, (4, 1));
        editor.paste();
        let star = held(prices);
        assert_eq!(star.len(), 1, "{surface}");
        editor.select_cell(prices, (4, 1));
        editor.copy();
        for (id, count) in [(total, 1), (prices, 2)] {
            editor.select_cell(id, (1, 2));
            changes(editor, surface, || editor.paste());
            let now = held(id);
            assert_eq!(now.len(), count, "{surface}");
            let copy = now.iter().find(|object| object.id != star[0].id);
            assert_eq!(copy.unwrap().kind, star[0].kind, "{surface}");
        }
    });
}

/// W106: an object pasted while a text box is typed in goes in its text.
#[test]
fn w106_an_object_pasted_in_a_text_box_goes_in_its_text() {
    crate::with_gtk(|| {
        super::surfaces_test::with_words("Words", |editor, surface, id| {
            editor.leave_story(None);
            editor.insert_shape(NewShape::Star);
            editor.copy();
            editor.edit_text_box(id, 0, None);
            editor.paste();
            editor.leave_story(None);
            let held = [editor.object_by_id(id)];
            let held = editor.document().objects_in_texts_of(&held);
            assert_eq!(held.len(), 1, "{surface}");
        });
    });
}

/// T079 AC-14, T079 AC-15: cells marked move to a cell of any table, with
/// their look, and what reads them follows.
#[test]
fn t079_marked_cells_move_later() {
    on_two_tables(|editor, surface, prices, total| {
        fill(editor, prices, &[(3, 1, "=B2+B3")]);
        editor.select_cell(prices, (1, 1));
        editor.set_cell_fill(RED);
        editor.mark_for_move();
        assert!(editor.has_marked_cells() && editor.marked_rect().is_some());
        editor.select_cell(prices, (4, 2));
        changes(editor, surface, || editor.move_marked_cells());
        assert!(!editor.has_marked_cells(), "{surface}");
        assert_eq!(source(editor, prices, 4, 2), "10", "{surface}");
        assert_eq!(source(editor, prices, 1, 1), "", "{surface}");
        assert_eq!(source(editor, prices, 3, 1), "=C5+B3", "{surface}");
        assert_eq!(fill_of(editor, prices, 4, 2), RED, "{surface}");
        assert_ne!(fill_of(editor, prices, 1, 1), RED, "{surface}");
        select_cells(editor, prices, (1, 0), (2, 0));
        editor.mark_for_move();
        editor.select_cell(total, (1, 1));
        changes(editor, surface, || editor.move_marked_cells());
        assert_eq!(source(editor, total, 2, 1), "Milk", "{surface}");
        assert_eq!(source(editor, prices, 2, 0), "", "{surface}");
        // A change of the table takes the mark away.
        editor.select_cell(prices, (1, 1));
        editor.mark_for_move();
        fill(editor, prices, &[(4, 1, "9")]);
        assert!(!editor.has_marked_cells(), "{surface}");
    });
}

/// T079: a locked table takes no cells, and none moves out of it.
#[test]
fn t079_a_locked_table_stays_as_it_is() {
    on_two_tables(|editor, surface, prices, total| {
        copy_totals(editor, prices);
        editor.select_cell(prices, (1, 1));
        editor.mark_for_move();
        for id in [prices, total] {
            let mut object = editor.object_by_id(id);
            object.locked = true;
            editor.edit_objects("Lock", vec![object], false);
        }
        assert!(!editor.has_marked_cells(), "{surface}");
        editor.select_cell(total, (1, 1));
        // A paste may add a table beside it.
        let tables = || [prices, total].map(|id| editor.table_of(id).unwrap());
        let before = tables();
        let commands: [(&str, Run); 4] = [
            ("paste", TextEditor::paste),
            ("results", TextEditor::paste_formula_results),
            ("rows", |editor| editor.insert_copied_cells(Axis::Rows)),
            ("move", TextEditor::move_marked_cells),
        ];
        for (name, run) in commands {
            run(editor);
            assert!(tables() == before, "{name}: {surface}");
        }
    });
}

/// T079 AC-12: a drag with Alt copies the cells, their lines and all.
#[test]
fn t079_tab_26_a_drag_with_alt_copies() {
    on_two_tables(|editor, surface, prices, total| {
        copy_totals(editor, prices);
        for (id, at) in [(total, (1, 1)), (prices, (1, 3))] {
            let (page, x, y) = super::formula_test::middle(editor, id, at);
            let (x, y) = editor.view.to_area(page, x.into(), y.into()).unwrap();
            editor.start_cell_drag(prices, Area::between((1, 1), (3, 1)), (1, 1));
            assert!(editor.drag_cells(20.0, 20.0, true), "{surface}");
            changes(editor, surface, || {
                assert!(editor.end_cell_drag(x, y, true));
            });
            assert_eq!(source(editor, prices, 3, 1), "=SUM(B2:B3)", "{surface}");
            assert_eq!(source(editor, id, at.0, at.1), "10", "{surface}");
            assert_eq!(fill_of(editor, id, 3, at.1), RED, "{surface}");
        }
        assert_eq!(source(editor, prices, 3, 3), "=SUM(D2:D3)", "{surface}");
    });
}
