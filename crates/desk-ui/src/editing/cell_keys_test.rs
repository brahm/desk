// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The keys of cells and the values listed under them, on a page, a sheet and
//! a slide (T074-keys-of-cells).

use desk_model::NodeId;
use desk_model::table::{Area, CellText, Content, LastCellTab};
use gtk::gdk::Key;

use super::TextEditor;
use super::cell_typing::tests::{CONTROL, NONE, SHIFT, cell, press, with_table, write};

fn at(editor: &TextEditor) -> (u32, u32) {
    let cells = editor.selected_cells().unwrap();
    assert_eq!(cells.anchor, cells.focus);
    cells.focus
}

fn size(editor: &TextEditor, id: NodeId) -> (u32, u32) {
    let table = editor.table_of(id).unwrap();
    (table.rows(), table.cols())
}

fn text(editor: &TextEditor, id: NodeId, row: u32, col: u32) -> String {
    match cell(editor, id, row, col).content {
        Content::Text(text) => text.plain(),
        _ => String::new(),
    }
}

#[test]
fn t074_s123_return_goes_into_a_table_and_select_all_takes_its_cells() {
    // T074 AC-1 and T074 AC-2, for S123.
    with_table(|editor, id| {
        editor.select_objects(vec![id]);
        press(editor, Key::Return, NONE);
        assert_eq!(at(editor), (0, 0));
        editor.select_cell(id, (2, 1));
        editor.select_all();
        let (rows, cols) = size(editor, id);
        let (table, area) = editor.table_selection().unwrap();
        assert_eq!(area, table.whole());
        assert_eq!(
            area,
            Area {
                row: 0,
                col: 0,
                rows,
                cols
            }
        );
        assert_eq!(editor.selected_objects(), [id]);
        // In the text of a cell, its text.
        editor.select_cell(id, (1, 1));
        write(editor, "Lisbon");
        editor.select_all();
        assert_eq!(editor.selected_text(), "Lisbon");
    });
}

#[test]
fn t074_s123_tab_at_the_end_of_a_row_goes_as_in_each_app() {
    // T074 AC-3, for S123.
    with_table(|editor, id| {
        let (rows, cols) = size(editor, id);
        editor.select_cell(id, (1, cols - 1));
        press(editor, Key::Tab, NONE);
        if editor.is_spreadsheet() {
            assert_eq!(
                (size(editor, id), at(editor)),
                ((rows, cols + 1), (1, cols))
            );
            editor.undo();
            assert_eq!(size(editor, id), (rows, cols));
            // T074 AC-12: after typing, the first Tab only keeps the text.
            editor.select_cell(id, (1, cols - 1));
            write(editor, "Typed");
            press(editor, Key::Tab, NONE);
            assert_eq!(
                (size(editor, id), at(editor)),
                ((rows, cols), (1, cols - 1))
            );
            assert_eq!(text(editor, id, 1, cols - 1), "Typed");
            write(editor, "=1+1");
            press(editor, Key::Tab, NONE);
            assert_eq!(size(editor, id), (rows, cols));
            press(editor, Key::Tab, NONE);
            assert_eq!(size(editor, id), (rows, cols + 1));
            editor.undo();
        } else {
            assert_eq!((size(editor, id), at(editor)), ((rows, cols), (2, 0)));
            editor.select_cell(id, (rows - 1, cols - 1));
            press(editor, Key::Tab, NONE);
            assert_eq!(
                (size(editor, id), at(editor)),
                ((rows + 1, cols), (rows, 0))
            );
        }
        // From the text of the cell too, and as the option says.
        editor.select_cell(id, (1, 1));
        editor.change_table("Table Options", |table, _| {
            table.options.last_cell_tab = Some(LastCellTab::Wrap);
        });
        let (rows, cols) = size(editor, id);
        editor.select_cell(id, (rows - 1, cols - 1));
        write(editor, "Last");
        press(editor, Key::Tab, NONE);
        assert_eq!((size(editor, id), at(editor)), ((rows, cols), (0, 0)));
        assert_eq!(text(editor, id, rows - 1, cols - 1), "Last");
        press(editor, Key::Tab, NONE);
        press(editor, Key::ISO_Left_Tab, SHIFT);
        assert_eq!(at(editor), (0, 0));
    });
}

#[test]
fn t074_t075_ntab_14_return_in_the_last_row_adds_one() {
    // T074 AC-4 and T074 AC-6, for T075.
    with_table(|editor, id| {
        editor.change_table("Table Options", |table, _| {
            table.options.return_moves = Some(true);
            table.set_footer_rows(1).unwrap();
        });
        let (rows, cols) = size(editor, id);
        editor.select_cell(id, (rows - 2, 1));
        press(editor, Key::Return, NONE);
        assert_eq!(at(editor), (rows - 1, 1));
        write(editor, "Total");
        press(editor, Key::Return, NONE);
        if editor.is_spreadsheet() {
            // T074 AC-12.
            assert_eq!(
                (size(editor, id), at(editor)),
                ((rows, cols), (rows - 1, 1))
            );
            press(editor, Key::Return, NONE);
        }
        // The new row stands over the footer.
        assert_eq!(
            (size(editor, id), at(editor)),
            ((rows + 1, cols), (rows - 1, 1))
        );
        assert_eq!(text(editor, id, rows, 1), "Total");
        press(editor, Key::Return, SHIFT);
        assert_eq!(at(editor), (rows - 2, 1));
        // Down stops at the last row, as every arrow does at its edge.
        editor.select_cell(id, (rows, 1));
        press(editor, Key::Down, NONE);
        assert_eq!(
            (size(editor, id), at(editor)),
            ((rows + 1, cols), (rows, 1))
        );
        // With the option off, Return edits the cell, as F2 does always.
        editor.change_table("Table Options", |table, _| {
            table.options.return_moves = Some(false);
        });
        press(editor, Key::Return, NONE);
        assert!(editor.types_in_cell());
        assert_eq!(size(editor, id), (rows + 1, cols));
        press(editor, Key::Return, CONTROL);
        press(editor, Key::F2, NONE);
        assert!(editor.types_in_cell());
    });
}

#[test]
fn t074_return_after_tab_goes_back_to_the_column_where_it_started() {
    // T074 AC-5.
    with_table(|editor, id| {
        editor.change_table("Table Options", |table, _| {
            table.options.return_moves = Some(true);
        });
        editor.select_cell(id, (1, 1));
        for word in ["One", "Two"] {
            write(editor, word);
            press(editor, Key::Tab, NONE);
        }
        write(editor, "Three");
        press(editor, Key::Return, NONE);
        assert_eq!(at(editor), (2, 1));
        // Another way to a cell starts again there.
        press(editor, Key::Tab, NONE);
        press(editor, Key::Left, NONE);
        press(editor, Key::Right, NONE);
        press(editor, Key::Return, NONE);
        assert_eq!(at(editor), (3, 2));
        press(editor, Key::Tab, NONE);
        press(editor, Key::Tab, NONE);
        editor.select_cell(id, (1, 0));
        editor.select_cell(id, (3, 4.min(size(editor, id).1 - 1)));
        let col = at(editor).1;
        press(editor, Key::Return, NONE);
        assert_eq!(at(editor), (4, col));
    });
}

#[test]
fn t076_tab_17_the_values_of_the_column_are_listed_under_the_cell() {
    // T076: T074 AC-7, T074 AC-8, T074 AC-9 and T074 AC-10.
    with_table(|editor, id| {
        editor.change_table("Text", |table, _| {
            for (row, text) in [(0, "Library"), (1, "Lisbon"), (2, "Lima")] {
                table.type_text(row, 1, text, &desk_model::table::Locale::default());
            }
        });
        let listed = || {
            let list = editor.state.borrow().value_suggestions.clone();
            list.map(|list| list.listed()).unwrap_or_default()
        };
        let values = |all: &[&str]| all.iter().map(ToString::to_string).collect::<Vec<_>>();
        editor.select_cell(id, (3, 1));
        write(editor, "li");
        assert_eq!(listed(), (values(&["Lisbon", "Lima"]), None));
        assert_eq!(editor.selected_text(), "");
        write(editor, "s");
        assert_eq!(listed(), (values(&["Lisbon"]), None));
        editor.delete(false, false);
        press(editor, Key::Tab, NONE);
        assert_eq!(listed().1, Some(0));
        press(editor, Key::Down, NONE);
        assert_eq!(listed().1, Some(1));
        press(editor, Key::Tab, NONE);
        press(editor, Key::ISO_Left_Tab, SHIFT);
        assert_eq!(listed().1, Some(1));
        press(editor, Key::Up, NONE);
        // Return puts it in the cell, and goes on as it does in the app.
        press(editor, Key::Return, NONE);
        assert_eq!(text(editor, id, 3, 1), "Lisbon");
        assert_eq!(editor.types_in_cell(), !editor.is_spreadsheet());
        assert_eq!(listed().0, values(&[]));
        if editor.types_in_cell() {
            press(editor, Key::Return, CONTROL);
        }
        // With none marked, Return leaves what was typed. Escape sends the list
        // away first, and Tab then goes to the next cell.
        editor.select_cell(id, (3, 1));
        write(editor, "Li");
        press(editor, Key::Escape, NONE);
        assert!(editor.types_in_cell());
        assert_eq!(listed().0, values(&[]));
        press(editor, Key::Tab, NONE);
        assert_eq!((at(editor), text(editor, id, 3, 1)), ((3, 2), "Li".into()));
        // A cell opened as it is lists nothing before it changes.
        editor.select_cell(id, (3, 1));
        editor.edit_cell(None);
        assert_eq!(listed().0, values(&[]));
        write(editor, "m");
        assert_eq!(listed().0, values(&["Lima"]));
        press(editor, Key::Return, CONTROL);
        // Each table has its option, and the Preferences one for all (NS-0642).
        let none = || {
            editor.select_cell(id, (3, 1));
            write(editor, "Li");
            assert_eq!(listed().0, values(&[]));
            press(editor, Key::Return, CONTROL);
        };
        let off = |p: &mut crate::preferences::Preferences| p.cell_suggestions = false;
        crate::preferences::with_changed(off, none);
        editor.change_table("Table Options", |table, _| {
            table.options.autocomplete = false
        });
        none();
    });
}
