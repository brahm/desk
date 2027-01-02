// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The formulas that read other tables of the document, on a sheet, a page
//! and a slide (T108, T108-references).

use std::sync::Arc;

use desk_model::table::Locale;
use desk_model::{Anchor, Document, Editor, Frame, NodeId, Object, ObjectKind, Table};

/// Three documents, each with two tables of 5 rows and 3 columns, "Prices"
/// and "Sum", at one place of it.
fn documents() -> Vec<(&'static str, Editor, NodeId, NodeId)> {
    let documents = [
        ("sheet", Document::new_spreadsheet("Sheet", "Table")),
        ("page", Document::new_page_layout()),
        ("slide", Document::new_presentation()),
    ];
    let of = |(name, document): (&'static str, Document)| {
        let anchor = document.anchor_on(0);
        let mut editor = Editor::new(document);
        let prices = add(&mut editor, "Prices", anchor);
        let sum = add(&mut editor, "Sum", anchor);
        for (r, c, text) in [
            (0, 1, "Net price"),
            (0, 2, "Tax"),
            (1, 0, "Tea"),
            (2, 0, "Milk"),
            (1, 1, "10"),
            (2, 1, "20"),
            (1, 2, "1"),
            (2, 2, "2"),
        ] {
            write(&mut editor, prices, r, c, text);
        }
        (name, editor, prices, sum)
    };
    documents.into_iter().map(of).collect()
}

fn add(editor: &mut Editor, name: &str, anchor: Anchor) -> NodeId {
    let mut table = Table::new(5, 3);
    table.name = name.into();
    let add = |edit: &mut desk_model::Edit| {
        let id = edit.new_id();
        let kind = ObjectKind::Table(Arc::new(table));
        let mut object = Object::new(id, kind, Frame::from_pt(0.0, 0.0, 200.0, 100.0));
        object.anchor = anchor;
        edit.add_object(object)?;
        Ok(id)
    };
    editor.edit("Add Table", add).unwrap()
}

fn change(editor: &mut Editor, id: NodeId, change: impl FnOnce(&mut Table)) {
    let mut object = editor.document().objects().get(id).unwrap().clone();
    let ObjectKind::Table(table) = &mut object.kind else {
        panic!("no table")
    };
    change(Arc::make_mut(table));
    let replace = |edit: &mut desk_model::Edit| edit.replace_object(object);
    editor.edit("Change Table", replace).unwrap();
}

/// Types in a cell, as the apps do.
fn write(editor: &mut Editor, id: NodeId, row: u32, col: u32, text: &str) {
    let text = editor.document().typed_formula(id, text);
    put(editor, id, row, col, &text);
}

/// Puts in a cell what a file has, where a formula may name headers.
fn put(editor: &mut Editor, id: NodeId, row: u32, col: u32, text: &str) {
    change(editor, id, |table| {
        table.type_text(row, col, text, &Locale::en_us());
    });
}

fn table(editor: &Editor, id: NodeId) -> &Table {
    match &editor.document().objects().get(id).unwrap().kind {
        ObjectKind::Table(table) => table,
        _ => panic!("no table"),
    }
}

/// The formula of a cell and what it shows.
fn read(editor: &Editor, id: NodeId, row: u32, col: u32) -> (String, String) {
    let table = table(editor, id);
    let locale = Locale::en_us();
    let values = editor.document().table_values(table, 0.0, &locale);
    let text = table.source_text(row, col, &locale);
    let formula = desk_model::table::Formula::parse(&text);
    (
        formula.map_or(text, |formula| formula.to_string()),
        table.shown(&values, row, col, &locale).text,
    )
}

fn both(formula: &str, shown: &str) -> (String, String) {
    (formula.into(), shown.into())
}

/// AC-5, AC-7, AC-8, AC-12: a formula typed keeps the names in full.
// T108 AC-5, T108 AC-7, T108 AC-8, T108 AC-12.
#[test]
fn t108_a_typed_formula_names_the_other_table() {
    for (name, mut editor, prices, sum) in documents() {
        for (typed, kept, shown) in [
            ("=SUM(prices::B)", "=SUM(Prices::B)", "30"),
            ("=SUM(net price)", "=SUM(Prices::B)", "30"),
            ("=net price tea", "=Prices::B2", "10"),
            ("=Prices::tax Milk+1", "=Prices::C3+1", "3"),
            ("=Sum::A3", "=A3", ""),
            ("=Gross", "=Gross", "#NAME?"),
            ("=1+ 1", "=1+1", "2"),
        ] {
            write(&mut editor, sum, 1, 1, typed);
            let shown = if shown.is_empty() { "0" } else { shown };
            let (formula, now) = read(&editor, sum, 1, 1);
            assert_eq!(formula, kept, "{typed} on a {name}");
            if typed != "=Sum::A3" {
                assert_eq!(now, shown, "{typed} on a {name}");
            }
        }
        // A header that is also the letters of a column is the header, and
        // stays its name when its own letters are the text of another.
        write(&mut editor, prices, 0, 1, "Abr");
        write(&mut editor, prices, 4, 2, "=SUM(abr)");
        assert_eq!(read(&editor, prices, 4, 2), both("=SUM(B)", "30"));
        write(&mut editor, prices, 0, 2, "B");
        write(&mut editor, prices, 4, 2, "=SUM(abr)");
        assert_eq!(read(&editor, prices, 4, 2), both("=SUM('Abr')", "30"));
    }
}

/// AC-13, AC-14: rows, columns, headers and names change the formulas that
/// read them in the same step, which Undo and Redo take back and do again.
// T108 AC-13, T108 AC-14.
#[test]
fn t108_b015_formulas_follow_the_tables_that_they_read() {
    for (name, mut editor, prices, sum) in documents() {
        write(&mut editor, sum, 1, 1, "=SUM(Prices::B2:B3)");
        put(&mut editor, sum, 2, 1, "=Prices::Net price Milk");
        put(&mut editor, sum, 3, 1, "=SUM(Prices::Net price)");
        write(&mut editor, sum, 4, 1, "=SUM(Prices::C)");
        put(&mut editor, prices, 4, 1, "=SUM(Tax)");
        let all = |editor: &Editor| -> Vec<(String, String)> {
            let own = read(editor, prices, table(editor, prices).rows() - 1, 1);
            let rows = (1..5).map(|row| read(editor, sum, row, 1));
            rows.chain([own]).collect()
        };
        let first = [
            both("=SUM(Prices::B2:B3)", "30"),
            both("=Prices::Net price Milk", "20"),
            both("=SUM(Prices::Net price)", "33"),
            both("=SUM(Prices::C)", "3"),
            both("=SUM(Tax)", "3"),
        ];
        assert_eq!(all(&editor), first, "{name}");
        type Step<'a> = (&'a dyn Fn(&mut Editor), [(String, String); 5]);
        let steps: [Step<'_>; 5] = [
            (
                &|editor| change(editor, prices, |t| t.insert_rows(2, 1).unwrap()),
                [
                    both("=SUM(Prices::B2:B4)", "30"),
                    both("=Prices::Net price Milk", "20"),
                    both("=SUM(Prices::Net price)", "33"),
                    both("=SUM(Prices::C)", "3"),
                    both("=SUM(Tax)", "3"),
                ],
            ),
            (
                &|editor| change(editor, prices, |t| t.move_cols(1, 1, 2).unwrap()),
                [
                    both("=SUM(Prices::C2:C4)", "30"),
                    both("=Prices::Net price Milk", "20"),
                    both("=SUM(Prices::Net price)", "33"),
                    both("=SUM(Prices::B)", "3"),
                    both("", ""),
                ],
            ),
            (
                &|editor| write(editor, prices, 0, 2, "Cost"),
                [
                    both("=SUM(Prices::C2:C4)", "30"),
                    both("=Prices::Cost Milk", "20"),
                    both("=SUM(Prices::Cost)", "33"),
                    both("=SUM(Prices::B)", "3"),
                    both("", ""),
                ],
            ),
            (
                &|editor| change(editor, prices, |t| t.name = "Shop: tea".into()),
                [
                    both("=SUM('Shop: tea'::C2:C4)", "30"),
                    both("='Shop: tea'::Cost Milk", "20"),
                    both("=SUM('Shop: tea'::Cost)", "33"),
                    both("=SUM('Shop: tea'::B)", "3"),
                    both("", ""),
                ],
            ),
            (
                &|editor| change(editor, prices, |t| t.delete_cols(2, 1).unwrap()),
                [
                    both("=SUM(#REF!)", "#REF!"),
                    both("=#REF!", "#REF!"),
                    both("=SUM(#REF!)", "#REF!"),
                    both("=SUM('Shop: tea'::B)", "3"),
                    both("", ""),
                ],
            ),
        ];
        let mut seen = vec![all(&editor)];
        for (step, (act, expected)) in steps.iter().enumerate() {
            act(&mut editor);
            let now = all(&editor);
            assert_eq!(now[..4], expected[..4], "{step} on a {name}");
            seen.push(now);
        }
        for step in seen.iter().rev().skip(1) {
            editor.undo().unwrap();
            assert_eq!(&all(&editor), step, "{name}");
        }
        for step in seen.iter().skip(1) {
            editor.redo().unwrap();
            assert_eq!(&all(&editor), step, "{name}");
        }
    }
}

/// AC-13: a cell dragged to another one of its table is followed, and a range
/// when all of it goes.
// T108 AC-13.
#[test]
fn t108_formulas_follow_the_cells_dragged() {
    use desk_model::table::Area;
    for (name, mut editor, prices, sum) in documents() {
        write(&mut editor, sum, 1, 1, "=SUM(Prices::B2:B3)+Prices::C2");
        let moved = Area::between((1, 1), (2, 1));
        change(&mut editor, prices, |t| {
            t.move_cells(moved, (3, 1));
        });
        let kept = both("=SUM(Prices::B4:B5)+Prices::C2", "31");
        assert_eq!(read(&editor, sum, 1, 1), kept, "{name}");
        editor.undo().unwrap();
        let before = both("=SUM(Prices::B2:B3)+Prices::C2", "31");
        assert_eq!(read(&editor, sum, 1, 1), before, "{name}");
    }
}

/// AC-14: a header that loses its text leaves the letters of its column, and
/// one that goes to another row is still the one named.
// T108 AC-14.
#[test]
fn t108_a_header_without_text_leaves_its_letters() {
    for (name, mut editor, prices, sum) in documents() {
        let named = "=SUM(Prices::Net price)+Prices::Tea Tax";
        put(&mut editor, sum, 1, 1, named);
        change(&mut editor, prices, |t| t.move_rows(1, 1, 3).unwrap());
        let shown = "31";
        let kept = both("=SUM(Prices::Net price)+Prices::Tea Tax", shown);
        assert_eq!(read(&editor, sum, 1, 1), kept, "{name}");
        write(&mut editor, prices, 0, 1, "");
        write(&mut editor, prices, 3, 0, "");
        let kept = both("=SUM(Prices::B)+Prices::C4", shown);
        assert_eq!(read(&editor, sum, 1, 1), kept, "{name}");
    }
}

/// AC-10: a table deleted gives an error, and its formulas compute again with
/// Undo.
// T108 AC-10.
#[test]
fn t108_a_deleted_table_is_an_error_until_undo() {
    for (name, mut editor, prices, sum) in documents() {
        write(&mut editor, sum, 1, 1, "=Prices::B2");
        editor
            .edit("Delete", |edit| edit.remove_object(prices))
            .unwrap();
        assert_eq!(
            read(&editor, sum, 1, 1),
            both("=Prices::B2", "#REF!"),
            "{name}"
        );
        editor.undo().unwrap();
        assert_eq!(
            read(&editor, sum, 1, 1),
            both("=Prices::B2", "10"),
            "{name}"
        );
    }
}

/// AC-7, AC-8, AC-14, AC-15: tables of other sheets have the name of their
/// sheet, a new name of a sheet goes to the formulas, a copy of a table reads
/// the same cells, and a copy of a sheet reads its own.
// T108 AC-7, T108 AC-8, T108 AC-14, T108 AC-15.
#[test]
fn t108_b106_formulas_read_other_sheets() {
    let (_, mut editor, prices, sum) = documents().remove(0);
    let first = editor.document().sheets().unwrap()[0].id;
    let add_sheet = |edit: &mut desk_model::Edit| edit.add_sheet(None, "Sheet", "Table");
    let second = editor.edit("Add Sheet", add_sheet).unwrap();
    let other = add(&mut editor, "Prices", Anchor::Sheet(second));
    write(&mut editor, other, 1, 1, "7");
    let there = add(&mut editor, "Report", Anchor::Sheet(second));
    put(&mut editor, there, 1, 1, "=Sheet 1::Prices::Net price Tea");
    write(&mut editor, there, 2, 1, "=Prices::B2");
    write(&mut editor, there, 3, 1, "=Sheet 2::Prices::B2");
    write(&mut editor, sum, 1, 1, "=Prices::B2");
    let kept = both("=Sheet 1::Prices::Net price Tea", "10");
    assert_eq!(read(&editor, there, 1, 1), kept);
    assert_eq!(read(&editor, there, 2, 1), both("=Prices::B2", "7"));
    assert_eq!(read(&editor, there, 3, 1), both("=Prices::B2", "7"));
    let rename = |edit: &mut desk_model::Edit| edit.rename_sheet(first, "R&D");
    editor.edit("Rename Sheet", rename).unwrap();
    let kept = both("='R&D'::Prices::Net price Tea", "10");
    assert_eq!(read(&editor, there, 1, 1), kept);
    // A copy on the other sheet, where another table has the name.
    let mut copied = editor.document().objects().get(sum).unwrap().clone();
    copied.anchor = Anchor::Sheet(second);
    let copy = |edit: &mut desk_model::Edit| edit.add_copies(&[copied]);
    let copy = editor.edit("Paste", copy).unwrap()[0];
    assert_eq!(read(&editor, copy, 1, 1), both("='R&D'::Prices::B2", "10"));
    // Moved there, it still reads the first.
    let to = |edit: &mut desk_model::Edit| edit.move_to_sheet(sum, second);
    editor.edit("Move", to).unwrap();
    assert_eq!(read(&editor, sum, 1, 1), both("='R&D'::Prices::B2", "10"));
    editor.undo().unwrap();
    // A copy of the first sheet reads its own tables.
    let twice = |edit: &mut desk_model::Edit| edit.duplicate_sheet(first, "copy");
    let twice = editor.edit("Duplicate Sheet", twice).unwrap();
    let on_it = editor.document().sheet_objects(twice);
    let named = |name: &str| {
        let is = |o: &&&Object| matches!(&o.kind, ObjectKind::Table(t) if t.name == name);
        on_it.iter().find(is).unwrap().id
    };
    let (own_prices, own_sum) = (named("Prices"), named("Sum"));
    write(&mut editor, own_prices, 1, 1, "99");
    assert_eq!(read(&editor, own_sum, 1, 1), both("=Prices::B2", "99"));
    assert_eq!(read(&editor, sum, 1, 1), both("=Prices::B2", "10"));
    // Deleted, the table of the same name of another sheet is not read.
    editor
        .edit("Delete", |edit| edit.remove_object(prices))
        .unwrap();
    assert_eq!(
        read(&editor, sum, 1, 1),
        both("='R&D'::Prices::B2", "#REF!")
    );
}

/// T103, NFOR-10 (T103-formula-editor AC-7, AC-11, AC-13): what the formulas
/// of a table name, the cells of it, and how cells chosen are named.
#[test]
fn t103_the_editor_of_formulas_knows_what_is_named() {
    use desk_model::table::{Area, Axis, Expr, Formula};
    let shown = |part: Expr| Formula { expr: part }.to_string();
    let read = |text: &str| Formula::parse(text).unwrap().expr;
    for (name, editor, prices, sum) in documents() {
        let mut names = editor.document().formula_names(sum).unwrap();
        for (text, cells, label) in [
            ("=B2", Some((sum, Area::cell(1, 1))), "=B2"),
            (
                "=Prices::B2",
                Some((prices, Area::cell(1, 1))),
                "=Tea Net price",
            ),
            (
                "=Prices::$B2",
                Some((prices, Area::cell(1, 1))),
                "=Prices::$B2",
            ),
            (
                "=Prices::B4",
                Some((prices, Area::cell(3, 1))),
                "=Prices::B4",
            ),
            (
                "=net price",
                Some((prices, Area::between((1, 1), (4, 1)))),
                "=Net price",
            ),
            (
                "=Prices::2:2",
                Some((prices, Area::between((1, 1), (1, 2)))),
                "=Tea",
            ),
            (
                "=Prices::B2:C3",
                Some((prices, Area::between((1, 1), (2, 2)))),
                "=Prices::B2:C3",
            ),
            ("=Gross", None, "=Gross"),
            ("=Z99", None, "=Z99"),
        ] {
            assert_eq!(names.cells(&read(text)), cells, "{text} on a {name}");
            assert_eq!(
                shown(names.labelled(&read(text))),
                label,
                "{text} on a {name}"
            );
        }
        for (table, area, whole, text) in [
            (sum, Area::cell(1, 1), None, "=B2"),
            (
                prices,
                Area::between((1, 1), (2, 2)),
                None,
                "=Prices::B2:C3",
            ),
            (
                prices,
                Area::between((0, 1), (4, 1)),
                Some(Axis::Columns),
                "=Prices::B",
            ),
            (
                prices,
                Area::between((1, 0), (2, 2)),
                Some(Axis::Rows),
                "=Prices::2:3",
            ),
        ] {
            let named = names.naming(table, area, whole).map(shown);
            assert_eq!(named.as_deref(), Some(text), "{name}");
        }
    }
    // A header that both tables have goes with the name of the other one.
    let (_, mut editor, _, sum) = documents().remove(0);
    write(&mut editor, sum, 0, 1, "Tax");
    let mut names = editor.document().formula_names(sum).unwrap();
    let label = names.labelled(&read("=Prices::C"));
    assert_eq!(shown(label), "=Prices::Tax");
    // Of two tables with one name, a formula reads the first.
    let (_, mut editor, prices, sum) = documents().remove(0);
    change(&mut editor, sum, |table| table.name = "Prices".into());
    let mut names = editor.document().formula_names(prices).unwrap();
    assert_eq!(names.naming(sum, Area::cell(1, 1), None), None);
}

/// B-122-look-of-tables AC-32, NS-0408: a rule that compares with a cell of
/// another table follows it as a formula does, and looks at what it shows.
// T090 AC-32.
#[test]
fn b348_t090_a_rule_reads_a_cell_of_another_table() {
    use desk_model::table::{Area, Condition, Formula, Operand, Rule, RuleKind, RuleStyle};
    let rule = |cell: &str| Rule {
        kind: RuleKind::Number,
        condition: Condition::Greater(Operand::of_reference(&Formula::parse(cell).unwrap().expr)),
        style: RuleStyle {
            bold: Some(true),
            ..RuleStyle::default()
        },
    };
    // The cell that the rule of a cell names, and whether it applies.
    let seen = |editor: &Editor, id: NodeId, (row, col): (u32, u32)| {
        let table = table(editor, id);
        let values = editor.document().table_values(table, 0.0, &Locale::en_us());
        let operands = table.cell(row, col).rules[0].condition.operands();
        let named = operands[0].address().unwrap();
        (
            named,
            table.rule_style(&values, row, col).bold == Some(true),
        )
    };
    let is = |cell: &str, applies: bool| (cell.to_owned(), applies);
    for (name, mut editor, prices, sum) in documents() {
        write(&mut editor, sum, 1, 1, "15");
        write(&mut editor, sum, 2, 1, "15");
        change(&mut editor, sum, |t| {
            t.cell_mut(1, 1).rules = Arc::from([rule("Prices::B2")]);
            t.fill(Area::cell(1, 1), desk_model::table::FillDirection::Down, 1);
        });
        assert_eq!(seen(&editor, sum, (1, 1)), is("Prices::B2", true), "{name}");
        assert_eq!(
            seen(&editor, sum, (2, 1)),
            is("Prices::B3", false),
            "{name}"
        );
        // What a formula there gives counts, also one that reads this table.
        write(&mut editor, prices, 1, 1, "=Sum::B2+1");
        assert_eq!(
            seen(&editor, sum, (1, 1)),
            is("Prices::B2", false),
            "{name}"
        );
        editor.undo().unwrap();
        change(&mut editor, prices, |t| t.insert_rows(1, 1).unwrap());
        assert_eq!(seen(&editor, sum, (1, 1)), is("Prices::B3", true), "{name}");
        change(&mut editor, prices, |t| t.name = "Shop: tea".into());
        let named = is("'Shop: tea'::B3", true);
        assert_eq!(seen(&editor, sum, (1, 1)), named, "{name}");
        // A row deleted takes the cell, and the rule applies no more.
        change(&mut editor, prices, |t| t.delete_rows(2, 1).unwrap());
        assert_eq!(seen(&editor, sum, (1, 1)), is("#REF!", false), "{name}");
        assert_eq!(seen(&editor, sum, (2, 1)).0, "'Shop: tea'::B3", "{name}");
        editor.undo().unwrap();
        assert_eq!(seen(&editor, sum, (1, 1)), named, "{name}");
        // A table deleted leaves its name, until Undo.
        let delete = |edit: &mut desk_model::Edit| edit.remove_object(prices);
        editor.edit("Delete", delete).unwrap();
        let gone = is("'Shop: tea'::B3", false);
        assert_eq!(seen(&editor, sum, (1, 1)), gone, "{name}");
        editor.undo().unwrap();
        assert_eq!(seen(&editor, sum, (1, 1)), named, "{name}");

        // A cell that goes to another table keeps comparing with the same one,
        // and one compared with is followed there.
        change(&mut editor, sum, |t| {
            t.cell_mut(3, 1).rules = Arc::from([rule("B2")]);
        });
        let went = Area::cell(1, 1);
        let (from, to) = (table(&editor, sum), table(&editor, prices));
        let cell = from.cell(1, 1).clone();
        let (mut from, mut to) = (from.clone(), to.clone());
        *from.cell_mut(1, 1) = from.cell(1, 1).cleared();
        *to.cell_mut(5, 2) = cell;
        let put = |edit: &mut desk_model::Edit| {
            for (id, table) in [(sum, from), (prices, to)] {
                let mut object = edit.document().objects().get(id).unwrap().clone();
                object.kind = ObjectKind::Table(Arc::new(table));
                edit.replace_object(object)?;
            }
            edit.carry_formulas(sum, went, prices, (5, 2));
            Ok(())
        };
        editor.edit("Drag Cells", put).unwrap();
        assert_eq!(seen(&editor, prices, (5, 2)), is("B3", true), "{name}");
        assert_eq!(seen(&editor, sum, (3, 1)).0, "'Shop: tea'::C6", "{name}");
    }
}
