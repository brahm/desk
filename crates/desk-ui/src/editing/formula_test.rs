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
pub(super) fn on_two_tables(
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

pub(super) fn fill(editor: &TextEditor, id: NodeId, cells: &[(u32, u32, &str)]) {
    select_cells(editor, id, (1, 1), (1, 1));
    editor.change_table("Typing", |table, _| {
        for (row, col, text) in cells {
            table.type_text(*row, *col, text, &Locale::en_us());
        }
    });
}

/// The point in the middle of a cell, in points of its page.
pub(super) fn middle(editor: &TextEditor, id: NodeId, (row, col): (u32, u32)) -> (usize, f32, f32) {
    let state = editor.state.borrow();
    let (page, placed) = find(&state.layout, id).unwrap();
    let (x, y, w, h) = placed.table.as_ref().unwrap().cell_rect(row, col).unwrap();
    (page, placed.x + x + w / 2.0, placed.y + y + h / 2.0)
}

pub(super) fn press(editor: &TextEditor, id: NodeId, cell: (u32, u32), shift: bool) {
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

// T103 AC-1, T103 AC-2, T103 AC-3, T103 AC-8, T103 AC-17.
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
                _ => None,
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

// T103 AC-12.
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

// T103 AC-14, T103 AC-15, T103 AC-16.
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

// T103 AC-9, T103 AC-10.
#[test]
fn t103_the_arrow_of_a_token_opens_its_menu() {
    on_two_tables(|editor, surface, _, _| {
        editor.edit_cell(Some("=SUM(B3:B4)+C3"));
        editor.type_in_formula("+1");
        let menu = |place: usize| {
            let token = editor.formula_editor().unwrap().field.tokens()[place].clone();
            editor.token_menu(&token).unwrap()
        };
        let sections = |place: usize| {
            let menu = menu(place).downcast::<gtk::PopoverMenu>().unwrap();
            menu.menu_model().unwrap().n_items()
        };
        assert_eq!((sections(1), sections(2)), (2, 1), "{surface}");
        let choose = |place: usize, action: &str| {
            menu(place).activate_action(action, None).unwrap();
            while gtk::glib::MainContext::default().iteration(false) {}
            text(editor)
        };
        let now = choose(2, "token.row0");
        assert_eq!(now, "=SUM(B3:B4)+C$3+1", "{surface}");
        let now = choose(1, "token.column1");
        assert_eq!(now, "=SUM(B3:$B4)+C$3+1", "{surface}");
        // That of a function is its help.
        let help = menu(0).child().unwrap();
        assert!(!help.is::<gtk::PopoverMenu>(), "{surface}");
        editor.cancel_formula();
    });
}

// T103 AC-4, T103 AC-5, T103 AC-6, T103 AC-18.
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
        // What takes the document puts the formula in its cell first.
        editor.edit_cell(Some("=7"));
        editor.leave_cell_for_change();
        assert_eq!(shown((1, 1)), Value::Number(7.0), "{surface}");
        editor.enter_in_cell("Rent");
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

/// The message shown over the canvas, if one is.
fn shown_message(editor: &TextEditor) -> Option<(gtk::Popover, gtk::Label)> {
    let mut child = editor.view.area().first_child();
    while let Some(widget) = child {
        if widget.has_css_class("desk-formula-message") {
            let popover = widget.downcast::<gtk::Popover>().ok()?;
            let label = popover.child().and_downcast::<gtk::Label>()?;
            return Some((popover, label));
        }
        child = widget.next_sibling();
    }
    None
}

// T109 AC-2, T109 AC-13.
#[test]
fn t109_an_error_and_a_warning_say_why_on_every_surface() {
    on_two_tables(|editor, surface, prices, total| {
        let cells = [
            (1, 1, "=1/0"),
            (1, 2, "=B2+1"),
            (2, 1, "=DURATION(0,1)+1"),
            (3, 1, "=SEQUENCE(1,2)"),
            (3, 2, "7"),
            (4, 1, "=SEQUENCE(90,90)"),
        ];
        fill(editor, total, &cells);
        select_cells(editor, prices, (1, 1), (1, 1));
        assert!(editor.message_of(prices, (1, 1)).is_none(), "{surface}");
        // A press on the triangle selects its cell and says why (AC-2).
        let (page, x, y) = middle(editor, total, (1, 1));
        assert!(!editor.press_message(prices, page, x, y));
        assert!(editor.press_message(total, page, x, y), "{surface}");
        let cells = editor.selected_cells().unwrap();
        assert_eq!((cells.id, cells.focus), (total, (1, 1)), "{surface}");
        let (popover, shown) = shown_message(editor).unwrap();
        assert_eq!(shown.text(), "The formula divides by zero.", "{surface}");
        popover.unparent();
        // The name of the cell that brings the error goes to it (AC-3).
        let cause = |at: (u32, u32)| {
            select_cells(editor, total, at, at);
            editor.show_formula_message();
            let (popover, shown) = shown_message(editor).unwrap();
            assert!(shown.emit_by_name::<bool>("activate-link", &[&"cell"]));
            popover.unparent();
            let cells = editor.selected_cells().unwrap();
            (shown.text(), cells.id, cells.focus)
        };
        let says = "The cell B2, which the formula reads, has an error.";
        assert_eq!(cause((1, 2)), (says.into(), total, (1, 1)), "{surface}");
        fill(editor, prices, &[(3, 1, "=1/0")]);
        let name = editor.table_of(prices).unwrap().name.clone();
        fill(editor, total, &[(2, 2, &format!("={name}::B4"))]);
        let (text, id, focus) = cause((2, 2));
        assert!(text.contains(&format!("{name}::B4")), "{surface}: {text}");
        assert_eq!((id, focus), (prices, (3, 1)), "{surface}");
        let says = |cell| editor.message_of(total, cell).unwrap_or_default();
        assert_eq!(
            says((1, 2)),
            "The cell B2, which the formula reads, has an error."
        );
        assert_eq!(
            says((2, 1)),
            "The result left out the units of the duration."
        );
        assert_eq!(
            says((3, 1)),
            "The formula needs these cells to be empty: C4."
        );
        let table = editor.table_of(total).unwrap();
        let needed = format!(
            "The table is too small for the values of the formula. Rows needed: {}. Columns needed: {}.",
            94 - table.rows(),
            91 - table.cols()
        );
        assert_eq!(says((4, 1)), needed);
        // The warning is in the corner, and the middle is as in any cell.
        let (page, x, y) = middle(editor, total, (2, 1));
        assert!(!editor.press_message(total, page, x, y), "{surface}");
        // The command is for a cell with a message alone.
        let on = |cell: (u32, u32)| {
            select_cells(editor, total, cell, cell);
            let mut state = crate::commands::State::default();
            editor.selected_cell_state(&mut state);
            state.has_message
        };
        assert!(on((1, 1)) && on((2, 1)) && !on((3, 2)), "{surface}");
    });
}

// T109 AC-9 to T109 AC-11, T109 AC-13.
#[test]
fn t114_the_result_shows_while_a_formula_is_typed() {
    on_two_tables(|editor, surface, prices, total| {
        let result = |text: &str| {
            let field = editor.formula_editor().unwrap().field.clone();
            field.set_text(text);
            field.select(text.len()..text.len());
            editor.formula_result().unwrap()
        };
        assert_eq!(editor.formula_result(), None, "{surface}");
        editor.edit_cell(Some("="));
        assert_eq!(result(""), Ok(String::new()));
        // A calculator, whose cell stays as it was (AC-11).
        assert_eq!(result("12*3"), Ok("36".into()), "{surface}");
        assert_eq!(
            result("SUM("),
            Err("The formula has a syntax error.".into())
        );
        assert_eq!(result("1/0"), Err("The formula divides by zero.".into()));
        assert_eq!(
            result("B2+1"),
            Err("The formula reads its own cell, directly or through other cells.".into())
        );
        // The values of the reference selected (AC-10).
        let name = editor.table_of(prices).unwrap().name.clone();
        let text = format!("SUM({name}::B2:B3)");
        assert_eq!(result(&text), Ok("30".into()), "{surface}");
        let field = editor.formula_editor().unwrap().field.clone();
        let token = field.tokens().into_iter().nth(1).unwrap();
        field.select(token.range);
        assert_eq!(editor.formula_result(), Some(Ok("{10;20}".into())));
        editor.cancel_formula();
        assert_eq!(formula(editor, total, (1, 1)), "Empty", "{surface}");
    });
}

// T109 AC-12.
#[test]
fn t103_the_bar_shows_the_formula_that_fills_a_cell() {
    on_two_tables(|editor, surface, _, total| {
        fill(editor, total, &[(1, 1, "=SEQUENCE(2)")]);
        select_cells(editor, total, (1, 1), (1, 1));
        assert_eq!(editor.filled_from(), None, "{surface}");
        select_cells(editor, total, (2, 1), (2, 1));
        assert_eq!(editor.filled_from(), Some(((1, 1), "B2".into())));
        assert_eq!(text(editor), "=SEQUENCE(2)", "{surface}");
        // What is typed goes in the cell itself (AC-12).
        editor.enter_in_cell("77");
        assert_eq!(formula(editor, total, (1, 1)), "=SEQUENCE(2)");
        assert_eq!(
            editor.message_of(total, (1, 1)).unwrap(),
            "The formula needs these cells to be empty: B3."
        );
        editor.undo();
        select_cells(editor, total, (2, 1), (2, 1));
        editor.select_source();
        assert_eq!(editor.selected_cells().unwrap().focus, (1, 1), "{surface}");
    });
}
