// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The editor of formulas on a page, a sheet and a slide
//! (T103-formula-editor).

use desk_model::NodeId;
use desk_model::table::{Content, Locale, Value};
use gtk::gdk;
use gtk::prelude::*;

use super::TextEditor;
use super::objects::find;
use super::surfaces_test::{last, on_every_surface, select_cells};
use crate::formula_field::{COLORS, Stands};

const NONE: gdk::ModifierType = gdk::ModifierType::empty();
const SHIFT: gdk::ModifierType = gdk::ModifierType::SHIFT_MASK;
const CONTROL: gdk::ModifierType = gdk::ModifierType::CONTROL_MASK;
const ALT: gdk::ModifierType = gdk::ModifierType::ALT_MASK;

/// Runs a test on each surface, in a window, with a table of prices and
/// another one of 5 rows and 4 columns or more.
fn on_two_tables(
    test: impl Fn(&TextEditor, &str, NodeId, NodeId) + Send + std::panic::UnwindSafe + 'static,
) {
    crate::with_gtk(move || {
        on_every_surface(|editor, surface| {
            let window = gtk::Window::builder().child(editor.view.widget()).build();
            window.set_default_size(900, 700);
            window.present();
            editor.insert_table();
            let prices = last(editor);
            // Below the next one, which comes at the same place.
            let mut object = editor.object_by_id(prices);
            object.frame.y = desk_model::Length::from_pt(object.frame.y.to_pt() + 220.0);
            editor.edit_objects("Move", vec![object], false);
            editor.insert_table();
            let total = last(editor);
            fill(
                editor,
                prices,
                &[
                    (0, 1, "Net price"),
                    (0, 2, "Tax"),
                    (1, 0, "Tea"),
                    (2, 0, "Milk"),
                    (1, 1, "10"),
                    (2, 1, "20"),
                    (1, 2, "1"),
                    (2, 2, "2"),
                ],
            );
            editor.change_table("Test", |table, _| {
                table.set_header_cols(1).unwrap();
            });
            select_cells(editor, total, (1, 1), (1, 1));
            test(editor, surface, prices, total);
            window.destroy();
        });
    });
}

fn fill(editor: &TextEditor, id: NodeId, cells: &[(u32, u32, &str)]) {
    select_cells(editor, id, (1, 1), (1, 1));
    editor.change_table("Typing", |table, _| {
        for (row, col, text) in cells {
            table.type_text(*row, *col, text, &Locale::en_us());
        }
    });
}

/// The point in the middle of a cell, in points of its page.
fn middle(editor: &TextEditor, id: NodeId, (row, col): (u32, u32)) -> (usize, f32, f32) {
    let state = editor.state.borrow();
    let (page, placed) = find(&state.layout, id).unwrap();
    let (x, y, w, h) = placed.table.as_ref().unwrap().cell_rect(row, col).unwrap();
    (page, placed.x + x + w / 2.0, placed.y + y + h / 2.0)
}

fn press(editor: &TextEditor, id: NodeId, cell: (u32, u32), shift: bool) {
    let (page, x, y) = middle(editor, id, cell);
    assert!(editor.press_for_formula(page, x, y, shift));
}

fn drag(editor: &TextEditor, id: NodeId, cell: (u32, u32)) {
    let (page, x, y) = middle(editor, id, cell);
    let (x, y) = editor.view.to_area(page, x.into(), y.into()).unwrap();
    assert!(editor.drag_for_formula(x, y));
}

fn text(editor: &TextEditor) -> String {
    editor.cell_source().unwrap()
}

/// What the tokens that show say, once GTK is done.
fn labels(editor: &TextEditor) -> Vec<String> {
    let field = editor.formula_editor().unwrap().field.clone();
    field.settle();
    let tokens = field.placed_tokens();
    tokens.into_iter().map(|token| token.label).collect()
}

fn formula(editor: &TextEditor, id: NodeId, (row, col): (u32, u32)) -> String {
    match &editor.table_of(id).unwrap().cell(row, col).content {
        Content::Formula(text) => text.to_string(),
        other => format!("{other:?}"),
    }
}

#[test]
fn t103_a_formula_is_typed_with_tokens_on_every_surface() {
    on_two_tables(|editor, surface, prices, total| {
        editor.edit_cell(Some("="));
        assert!(
            editor.formula_open() && !editor.types_in_cell(),
            "{surface}"
        );
        assert_eq!(text(editor), "=");
        // A name is a token once the cursor leaves it (AC-8).
        editor.type_in_formula("sum(b3");
        assert_eq!(labels(editor), ["SUM"], "{surface}");
        editor.type_in_formula(")*tea net price");
        assert_eq!(labels(editor), ["SUM", "B3"], "{surface}");
        editor.type_in_formula("<=B3");
        assert_eq!(labels(editor), ["SUM", "B3", "Tea Net price"], "{surface}");
        let editing = editor.formula_editor().unwrap();
        assert_eq!(text(editor), "=sum(b3)×tea net price≤B3", "{surface}");
        // The two references to one cell have one color, on the cell too.
        let colors: Vec<usize> = (editing.field.tokens().iter())
            .filter_map(|token| match token.stands {
                Stands::Reference(_, color) => Some(color),
                Stands::Function(_) => None,
            })
            .collect();
        assert_eq!(colors, [0, 1, 0], "{surface}");
        let marks = editor.view.shown_reference_marks();
        let shown: Vec<_> = marks.iter().map(|mark| mark.color).collect();
        assert_eq!(shown, [COLORS[0], COLORS[1], COLORS[0]], "{surface}");
        // Accept keeps the cells, and the editor shows their names.
        editor.accept_formula();
        assert!(!editor.formula_open());
        // The cells stay marked while the cell of the formula is selected.
        assert_eq!(editor.view.shown_reference_marks().len(), 3, "{surface}");
        select_cells(editor, total, (2, 2), (2, 2));
        editor.selection_changed();
        assert!(editor.view.shown_reference_marks().is_empty());
        select_cells(editor, total, (1, 1), (1, 1));
        let name = editor.table_of(prices).unwrap().name.clone();
        let kept = format!("=SUM(B3)*{name}::B2<=B3");
        assert_eq!(formula(editor, total, (1, 1)), kept, "{surface}");
        editor.edit_cell(None);
        assert_eq!(text(editor), "=SUM(B3)×Tea Net price≤B3", "{surface}");
        assert_eq!(labels(editor).len(), 4, "{surface}");
        // Cancel leaves the cell as it was, and so does Undo of all of it.
        editor.type_in_formula("+1");
        editor.cancel_formula();
        assert_eq!(formula(editor, total, (1, 1)), kept, "{surface}");
        editor.edit_cell(None);
        editor.type_in_formula("+1");
        editor.undo();
        assert_eq!(text(editor), "=SUM(B3)×Tea Net price≤B3", "{surface}");
        editor.redo();
        assert_eq!(text(editor), "=SUM(B3)×Tea Net price≤B3+1", "{surface}");
        editor.cancel_formula();
        editor.undo();
        assert_eq!(formula(editor, total, (1, 1)), "Empty", "{surface}");
    });
}

#[test]
fn t103_nfor_12_the_pointer_puts_cells_in_the_formula() {
    on_two_tables(|editor, surface, prices, total| {
        editor.edit_cell(Some("="));
        press(editor, prices, (1, 1), false);
        assert_eq!(text(editor), "=Tea Net price", "{surface}");
        // Another one is added, and a drag takes a range (AC-11, AC-12).
        press(editor, prices, (1, 1), false);
        drag(editor, prices, (2, 2));
        let name = editor.table_of(prices).unwrap().name.clone();
        assert_eq!(
            text(editor),
            format!("=Tea Net price+{name}::B2:C3"),
            "{surface}"
        );
        drag(editor, prices, (2, 1));
        editor.end_formula_drag();
        assert_eq!(
            text(editor),
            format!("=Tea Net price+{name}::B2:B3"),
            "{surface}"
        );
        // Shift takes the range to the cell pressed.
        press(editor, prices, (3, 1), true);
        assert_eq!(
            text(editor),
            format!("=Tea Net price+{name}::B2:B4"),
            "{surface}"
        );
        // The cell of the formula itself is not put.
        press(editor, total, (1, 1), false);
        assert_eq!(
            text(editor),
            format!("=Tea Net price+{name}::B2:B4"),
            "{surface}"
        );
        // The dots of the marks change them, with what they preserve.
        let field = editor.formula_editor().unwrap().field.clone();
        field.set_text("SUM($B3:C$4)");
        let mark = editor.view.shown_reference_marks()[0];
        assert!(mark.handles, "{surface}");
        let (x, y) = (mark.at.x1 as f32, mark.at.y1 as f32);
        assert!(editor.press_for_formula(mark.at.page, x, y, false));
        drag(editor, total, (4, 3));
        assert_eq!(text(editor), "=SUM($B3:D$5)", "{surface}");
        let (x, y) = (mark.at.x0 as f32, mark.at.y0 as f32);
        assert!(editor.press_for_formula(mark.at.page, x, y, false));
        drag(editor, total, (3, 1));
        editor.end_formula_drag();
        assert_eq!(text(editor), "=SUM($B4:D$5)", "{surface}");
        field.set_text(&format!("Tea Net price+{name}::B2:B4"));
        // One selected gives its place, and a function takes a comma.
        let field = editor.formula_editor().unwrap().field.clone();
        field.select(0..13);
        press(editor, total, (2, 2), false);
        assert_eq!(text(editor), format!("=C3+{name}::B2:B4"), "{surface}");
        editor.cancel_formula();
        editor.edit_cell(Some("=SUM("));
        press(editor, total, (2, 2), false);
        press(editor, total, (3, 2), false);
        editor.type_in_formula(")");
        press(editor, total, (3, 3), false);
        assert_eq!(text(editor), "=SUM(C3,C4)+D4", "{surface}");
        editor.accept_formula();
        assert_eq!(
            formula(editor, total, (1, 1)),
            "=SUM(C3,C4)+D4",
            "{surface}"
        );
        // A decimal comma leaves the semicolon for the arguments.
        let language = desk_model::Language::new("pt-BR");
        editor.set_document_language(language);
        editor.edit_cell(Some("=SUM("));
        press(editor, total, (2, 2), false);
        press(editor, total, (3, 2), false);
        assert_eq!(text(editor), "=SUM(C3;C4", "{surface}");
        editor.cancel_formula();
        // The Preferences may say to name cells by their letters.
        let letters = |p: &mut crate::preferences::Preferences| p.header_labels = false;
        crate::preferences::with_changed(letters, || {
            editor.edit_cell(Some("="));
            press(editor, prices, (1, 1), false);
            assert_eq!(text(editor), format!("={name}::B2"), "{surface}");
            editor.cancel_formula();
        });
    });
}

#[test]
fn t103_the_keyboard_puts_cells_in_the_formula() {
    on_two_tables(|editor, surface, _, total| {
        let key = |key: gdk::Key, held: gdk::ModifierType| {
            assert!(editor.formula_key(key, held), "{key:?} on a {surface}");
            text(editor)
        };
        editor.edit_cell(Some("="));
        assert_eq!(key(gdk::Key::Down, ALT), "=B3", "{surface}");
        assert_eq!(key(gdk::Key::Right, ALT), "=C3", "{surface}");
        assert_eq!(key(gdk::Key::Down, ALT | SHIFT), "=C3:C4", "{surface}");
        editor.type_in_formula("-");
        assert_eq!(key(gdk::Key::Up, ALT), "=C3:C4-B1", "{surface}");
        assert_eq!(key(gdk::Key::Right, ALT), "=C3:C4-C1", "{surface}");
        assert_eq!(key(gdk::Key::Page_Up, ALT), "=C3:C4-C2", "{surface}");
        // The keys go past the cell of the formula.
        assert_eq!(key(gdk::Key::Left, ALT), "=C3:C4-A2", "{surface}");
        let table = editor.table_of(total).unwrap();
        let end = desk_model::table::CellRef::column_name(table.cols() - 1);
        assert_eq!(
            key(gdk::Key::End, ALT),
            format!("=C3:C4-{end}2"),
            "{surface}"
        );
        // Ctrl+K goes through the ways to preserve it (AC-15).
        assert_eq!(key(gdk::Key::k, CONTROL), format!("=C3:C4-${end}$2"));
        assert_eq!(key(gdk::Key::k, CONTROL), format!("=C3:C4-{end}$2"));
        assert_eq!(
            key(gdk::Key::K, CONTROL | SHIFT),
            format!("=C3:C4-${end}$2")
        );
        // Another table, a line and a tab.
        let other = key(gdk::Key::Page_Down, CONTROL | ALT);
        assert!(
            other.contains("::") || other.contains(' '),
            "{other} on a {surface}"
        );
        editor.type_in_formula("*");
        key(gdk::Key::Return, ALT);
        key(gdk::Key::Tab, CONTROL);
        editor.type_in_formula("2");
        labels(editor);
        let now = text(editor);
        assert!(now.ends_with("×\n\t2"), "{now:?} on a {surface}");
        // Tab saves it and goes to the next cell.
        assert!(editor.formula_key(gdk::Key::Tab, NONE));
        assert!(!editor.formula_open());
        assert_eq!(editor.selected_cells().unwrap().focus, (1, 2), "{surface}");
        // Alt+K preserves the start, the end and both of a range.
        editor.edit_cell(Some("=B3:B4"));
        assert_eq!(key(gdk::Key::k, ALT), "=$B$3:B4", "{surface}");
        assert_eq!(key(gdk::Key::k, ALT), "=B3:$B$4", "{surface}");
        assert_eq!(key(gdk::Key::k, ALT), "=$B$3:$B$4", "{surface}");
        assert_eq!(key(gdk::Key::k, ALT), "=B3:B4", "{surface}");
        assert_eq!(key(gdk::Key::K, ALT | SHIFT), "=$B$3:$B$4", "{surface}");
        assert_eq!(key(gdk::Key::K, ALT | SHIFT), "=B3:$B$4", "{surface}");
        assert_eq!(key(gdk::Key::K, ALT | SHIFT), "=$B$3:B4", "{surface}");
        // Escape leaves it as it was.
        assert!(editor.formula_key(gdk::Key::Escape, NONE));
        assert_eq!(formula(editor, total, (1, 2)), "Empty", "{surface}");
    });
}

#[test]
fn t103_a_formula_becomes_text_and_text_a_formula() {
    on_two_tables(|editor, surface, _, total| {
        let shown = |cell: (u32, u32)| {
            let table = editor.table_of(total).unwrap();
            let values = editor.table_values(&table);
            values.get(cell.0, cell.1).clone()
        };
        editor.edit_cell(Some("=1+2"));
        editor.accept_formula();
        assert_eq!(shown((1, 1)), Value::Number(3.0), "{surface}");
        editor.edit_as_formula();
        assert_eq!(text(editor), "=1+2", "{surface}");
        let field = editor.formula_editor().unwrap().field.clone();
        editor.type_in_formula("+SUM(B3)+");
        assert_eq!(labels(editor), ["SUM", "B3"], "{surface}");
        field.set_plain(true);
        assert!(labels(editor).is_empty(), "{surface}");
        field.set_plain(false);
        editor.undo();
        // The same command makes it text, and a formula again (AC-5).
        editor.edit_as_formula();
        assert_eq!(shown((1, 1)), Value::Text("1+2".into()), "{surface}");
        assert_eq!(
            editor.undo_name().as_deref(),
            Some("Convert Formula to Text")
        );
        editor.edit_as_formula();
        editor.accept_formula();
        assert_eq!(shown((1, 1)), Value::Number(3.0), "{surface}");
        // The formula bar (AC-6).
        editor.type_in_bar("=1+2*2");
        assert_eq!(text(editor), "=1+2×2", "{surface}");
        editor.enter_in_cell("=1+2*2");
        assert_eq!(shown((1, 1)), Value::Number(5.0), "{surface}");
        editor.enter_in_cell("Rent");
        assert_eq!(shown((1, 1)), Value::Text("Rent".into()), "{surface}");
        // One with nothing in it leaves the cell as it was.
        editor.edit_cell(Some("="));
        editor.accept_formula();
        assert_eq!(shown((1, 1)), Value::Text("Rent".into()), "{surface}");
    });
}

/// A formula of a file may have thousands of names: the first of them are
/// tokens, and the others stay as text.
#[test]
fn t103_a_formula_of_thousands_of_names_opens() {
    on_two_tables(|editor, surface, _, total| {
        let long = format!("=C3{}", "+C3".repeat(3_000));
        let kept = long.clone();
        editor.change_table("Test", |table, _| {
            table.type_text(1, 1, &long, &Locale::en_us());
        });
        editor.edit_cell(None);
        assert_eq!(text(editor), kept, "{surface}");
        let shown = labels(editor).len();
        assert!((100..1_000).contains(&shown), "{shown} on a {surface}");
        editor.type_in_formula("+1");
        editor.accept_formula();
        assert_eq!(formula(editor, total, (1, 1)), format!("{kept}+1"));
    });
}
