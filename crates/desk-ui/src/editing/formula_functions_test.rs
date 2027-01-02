// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The functions put in a formula on a page, a sheet and a slide
//! (T104-functions-browser).

use std::rc::Rc;

use desk_model::NodeId;
use desk_model::table::{Content, blanks};
use gtk::gdk;
use gtk::prelude::*;

use super::TextEditor;
use super::formula_test::{on_two_tables, press};
use super::surfaces_test::select_cells;
use crate::formula_field::Stands;

const NONE: gdk::ModifierType = gdk::ModifierType::empty();

/// The formula being edited, with `<name>` for an argument to fill and
/// `[name]` for one that may be left out, and with `|` around what is
/// selected.
fn shown(editor: &TextEditor) -> String {
    let field = editor.formula_editor().unwrap().field.clone();
    let (mut text, selected) = (field.text(), field.selected());
    let mut edits: Vec<_> = blanks(&text)
        .into_iter()
        .map(|blank| {
            let (open, close) = if blank.optional {
                ("[", "]")
            } else {
                ("<", ">")
            };
            (blank.range, format!("{open}{}{close}", blank.name))
        })
        .collect();
    if let Some((_, name)) = edits.iter_mut().find(|(range, _)| *range == selected) {
        *name = format!("|{name}|");
    } else {
        edits.push((selected.clone(), format!("|{}|", &text[selected])));
        edits.sort_by_key(|(range, _)| range.start);
    }
    for (range, name) in edits.into_iter().rev() {
        text.replace_range(range, &name);
    }
    text.replace("||", "|")
}

/// Types as the keyboard does: a sign that the editor does not take goes in
/// the text.
fn types(editor: &TextEditor, text: &str) {
    for c in text.chars() {
        let key = gdk::Key::from_name(match c {
            '(' => "parenleft",
            ')' => "parenright",
            ',' => "comma",
            ';' => "semicolon",
            _ => "a",
        });
        let sign = "(),;".contains(c);
        if !(sign && editor.formula_key(key.unwrap(), NONE)) {
            // A letter over a selection takes it out first, as GTK does.
            let field = Rc::clone(&editor.formula_editor().unwrap().field);
            let buffer = field.widget().buffer();
            buffer.delete_selection(true, true);
            buffer.insert_at_cursor(&c.to_string());
            field.settle();
        }
    }
}

fn formula(editor: &TextEditor, id: NodeId) -> String {
    match &editor.table_of(id).unwrap().cell(1, 1).content {
        Content::Formula(text) => text.to_string(),
        other => format!("{other:?}"),
    }
}

/// The functions suggested, with `*` before the one marked.
fn suggested(editor: &TextEditor) -> Vec<String> {
    let (functions, marked) = editor.formula_editor().unwrap().suggestions.names();
    let mark = |at: usize| if at == marked { "*" } else { "" };
    let names = functions.iter().enumerate();
    names.map(|(at, name)| mark(at).to_owned() + name).collect()
}

// T104 AC-7, T104 AC-9, T104 AC-10, T104 AC-13.
#[test]
fn t104_a_function_goes_in_with_its_arguments_on_every_surface() {
    on_two_tables(|editor, surface, prices, total| {
        assert!(!editor.insert_function("IF"), "{surface}");
        editor.edit_cell(Some("="));
        assert!(editor.insert_function("IF"));
        assert_eq!(
            shown(editor),
            "IF(|<condition>|,<if-true>,[if-false])",
            "{surface}"
        );
        let field = editor.formula_editor().unwrap().field.clone();
        field.settle();
        let tokens = field.placed_tokens();
        assert_eq!(tokens.len(), 4, "{surface}");
        assert_eq!(
            tokens[3].stands,
            Stands::Blank {
                function: "IF",
                name: "if-false".into(),
                optional: true
            }
        );
        // A cell takes the place of the one selected.
        press(editor, prices, (1, 1), false);
        assert_eq!(
            shown(editor),
            "IF(Tea Net price|,<if-true>,[if-false])",
            "{surface}"
        );
        types(editor, ">5,");
        assert_eq!(
            shown(editor),
            "IF(Tea Net price>5,|<if-true>|,[if-false])",
            "{surface}"
        );
        assert_eq!(editor.formula_result(), Some(Ok(String::new())));
        types(editor, "7");
        // The result leaves out what is not filled, and so does the cell.
        assert_eq!(editor.formula_result(), Some(Ok("7".into())), "{surface}");
        editor.accept_formula();
        let kept = formula(editor, total);
        assert!(
            kept.starts_with("=IF(") && kept.ends_with("::B2>5,7)"),
            "{kept}"
        );
        // After an operand the function gets its sign.
        select_cells(editor, total, (1, 1), (1, 1));
        editor.edit_cell(Some("=2"));
        editor.insert_function("PI");
        assert_eq!(shown(editor), "2+PI()|", "{surface}");
        editor.cancel_formula();
    });
}

// T104 AC-12.
#[test]
fn t104_the_keys_go_from_an_argument_to_the_next() {
    on_two_tables(|editor, surface, _, total| {
        for (typed, kept) in [
            ("round(2.345,2)", "=ROUND(2.345,2)"),
            ("if(2>1,(3+4)-2)", "=IF(2>1,(3+4)-2)"),
            ("sum(1,2,3)", "=SUM(1,2,3)"),
            (
                "sum(map(a,lambda(x,x+2)))+today()",
                "=SUM(MAP(a,LAMBDA(x,x+2)))+TODAY()",
            ),
            ("switch(2,1,5,2,6,7)", "=SWITCH(2,1,5,2,6,7)"),
        ] {
            editor.edit_cell(Some("="));
            types(editor, typed);
            editor.accept_formula();
            assert_eq!(formula(editor, total), kept, "{surface}");
        }
        // A formula shown as text has no arguments to fill.
        editor.edit_cell(Some("="));
        let field = editor.formula_editor().unwrap().field.clone();
        field.set_plain(true);
        types(editor, "sum(");
        assert_eq!(shown(editor), "sum(|", "{surface}");
        editor.insert_function("MAX");
        assert_eq!(shown(editor), "sum(MAX(|)", "{surface}");
        field.set_plain(false);
        editor.cancel_formula();
    });
}

// T104 AC-14, T104 AC-15.
#[test]
fn t104_functions_are_suggested_while_a_name_is_typed() {
    on_two_tables(|editor, surface, _, total| {
        editor.edit_cell(Some("="));
        types(editor, "s");
        assert!(suggested(editor).is_empty(), "{surface}");
        types(editor, "u");
        assert_eq!(
            suggested(editor),
            ["*SUBSTITUTE", "SUBTOTAL", "SUM", "SUMIF", "SUMIFS"],
            "{surface}"
        );
        for (key, marked) in [(gdk::Key::Down, 1), (gdk::Key::Down, 2), (gdk::Key::Up, 1)] {
            assert!(editor.formula_key(key, NONE));
            assert!(suggested(editor)[marked].starts_with('*'), "{surface}");
        }
        // More letters leave fewer of them.
        types(editor, "mi");
        assert_eq!(suggested(editor), ["*SUMIF", "SUMIFS"], "{surface}");
        assert!(editor.formula_key(gdk::Key::Tab, NONE));
        assert!(suggested(editor).is_empty(), "{surface}");
        assert_eq!(
            shown(editor),
            "SUMIF(|<test-values>|,<condition>,[sum-values])",
            "{surface}"
        );
        assert_eq!(crate::preferences::get().recent_functions[0], "SUMIF");
        // Escape hides the strip, and the next one leaves the cell as it was.
        editor.edit_cell(Some("="));
        types(editor, "ro");
        assert!(!suggested(editor).is_empty());
        editor.formula_key(gdk::Key::Escape, NONE);
        assert!(
            suggested(editor).is_empty() && editor.formula_open(),
            "{surface}"
        );
        types(editor, "u");
        assert_eq!(suggested(editor)[0], "*ROUND", "{surface}");
        editor.formula_key(gdk::Key::Escape, NONE);
        editor.formula_key(gdk::Key::Escape, NONE);
        assert!(!editor.formula_open(), "{surface}");
        // Return saves what is typed, and not the one suggested.
        editor.edit_cell(Some("="));
        types(editor, "b2");
        editor.formula_key(gdk::Key::Return, NONE);
        assert_eq!(formula(editor, total).to_lowercase(), "=b2", "{surface}");
    });
}

// T104 AC-11.
#[test]
fn t104_an_argument_lists_its_values() {
    on_two_tables(|editor, surface, _, _| {
        editor.edit_cell(Some("="));
        editor.insert_function("WEEKDAY");
        let field = editor.formula_editor().unwrap().field.clone();
        let tokens = field.tokens();
        let menu = |at: usize| {
            let of = desk_model::table::function("WEEKDAY").unwrap();
            editor.choices_menu(&tokens[at], of.choices(&tokens[at].label))
        };
        assert!(menu(1).is_none(), "{surface}");
        let popover = menu(2).unwrap();
        popover.set_parent(field.widget());
        popover
            .activate_action("token.value", Some(&"2".to_variant()))
            .unwrap();
        while gtk::glib::MainContext::default().iteration(false) {}
        assert_eq!(shown(editor), "WEEKDAY(<date>,2|)", "{surface}");
        popover.unparent();
        editor.cancel_formula();
    });
}

// T106 AC-1, T106 AC-3, T106 AC-5, T106 AC-6.
#[test]
fn t106_formulas_have_the_names_of_the_language() {
    on_two_tables(|editor, surface, prices, total| {
        editor.set_document_language(desk_model::Language::new("pt-BR"));
        crate::function_words::speaking("pt_BR", || {
            select_cells(editor, total, (1, 1), (1, 1));
            editor.edit_cell(Some("="));
            types(editor, "som");
            assert_eq!(suggested(editor)[0], "*SUM", "{surface}");
            assert!(editor.formula_key(gdk::Key::Tab, NONE));
            assert_eq!(shown(editor), "SOMA(|<value>|)", "{surface}");
            let field = editor.formula_editor().unwrap().field.clone();
            let labels = || field.tokens().into_iter().map(|token| token.label);
            assert_eq!(
                labels().collect::<Vec<_>>(),
                ["SOMA", "Número"],
                "{surface}"
            );
            // The formula bar has the names too, and what is typed there stays.
            let bar = editor.cell_source().unwrap();
            assert!(bar.contains("Número"), "{surface} {bar}");
            editor.type_in_bar(&bar);
            assert_eq!(shown(editor), "SOMA(<value>)|", "{surface}");
            let blank = field.tokens()[1].range.clone();
            field.select(blank);
            press(editor, prices, (1, 1), false);
            // The comma is that of the decimals after a digit.
            types(editor, ";1,5");
            assert_eq!(shown(editor), "SOMA(Tea Net price;1,5|)", "{surface}");
            assert_eq!(editor.formula_result(), Some(Ok("11,5".into())));
            editor.accept_formula();
            let kept = formula(editor, total);
            assert!(
                kept.starts_with("=SUM(") && kept.ends_with("::B2,1.5)"),
                "{kept}"
            );
            assert_eq!(editor.cell_source().unwrap(), "=SOMA(Tea Net price;1,5)");
            // Opened and left with no change, it is the same.
            editor.edit_cell(None);
            assert_eq!(shown(editor), "SOMA(Tea Net price;1,5)|", "{surface}");
            editor.accept_formula();
            assert_eq!(formula(editor, total), kept, "{surface}");
            // A function between the arguments gets a semicolon, and its own.
            editor.edit_cell(None);
            editor.type_in_bar("=SOMA(2");
            editor.insert_function("ROUND");
            assert_eq!(
                shown(editor),
                "SOMA(2;ARRED(|<number>|;<decimals>)",
                "{surface}"
            );
            editor.cancel_formula();
            // An English name is read, and what is wrong says the one shown.
            editor.edit_cell(Some("=average(\"a\")"));
            let error = editor.formula_result().unwrap().unwrap_err();
            assert!(error.contains("MÉDIA"), "{surface} {error}");
            editor.cancel_formula();
        });
    });
}

// T106 AC-3.
#[test]
fn t106_a_formula_pasted_or_made_of_a_text_is_read() {
    on_two_tables(|editor, surface, _, total| {
        editor.set_document_language(desk_model::Language::new("pt-BR"));
        crate::function_words::speaking("pt_BR", || {
            select_cells(editor, total, (1, 1), (1, 1));
            assert!(editor.paste_in_cells("=média(1,5;2,5)\n=soma(1;2)\tx;y"));
            assert_eq!(formula(editor, total), "=AVERAGE(1.5,2.5)", "{surface}");
            select_cells(editor, total, (2, 1), (2, 1));
            assert_eq!(editor.cell_source().unwrap(), "=SOMA(1;2)", "{surface}");
            select_cells(editor, total, (2, 2), (2, 2));
            assert_eq!(editor.cell_source().unwrap(), "x;y", "{surface}");
            // A sign put before a text makes it a formula.
            editor.edit_cell(Some("soma(1;2)"));
            editor.move_to(crate::text_nav::Spot::new(0, 0), false, false);
            editor.type_text("=");
            editor.leave_story(None);
            select_cells(editor, total, (2, 2), (2, 2));
            assert_eq!(editor.cell_source().unwrap(), "=SOMA(1;2)", "{surface}");
        });
    });
}
