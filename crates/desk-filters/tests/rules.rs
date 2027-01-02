// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The rules of Conditional Highlighting as the conditions of ODF, which
//! LibreOffice follows (T090, B-122-look-of-tables AC-12), and the lines of
//! a table (T065, AC-19).

use std::sync::Arc;

use desk_filters::write_ods_with_thumbnail;
use desk_model::{Document, Editor, Object, ObjectKind, Table};
use desk_odf as odf;
use desk_table::{
    Border, BorderSet, CellFill, CellRef, Condition, Content, DateUnit, Format, FromToday,
    LineStyle, Num, Operand, Rgba, Rule, RuleKind, RuleStyle, TableName, now,
};

const RED: Rgba = Rgba::rgb(0xf6, 0x61, 0x51);

fn number(n: f64) -> Operand {
    Operand::Number(Num(n))
}

fn text(text: &str) -> Operand {
    Operand::Text(text.into())
}

/// A rule of each test, with a red fill.
fn rules() -> Vec<Rule> {
    let first = || Operand::Cell(CellRef::parse("$B2").unwrap());
    let today = now().floor();
    let mut all: Vec<(RuleKind, Condition)> = Vec::new();
    let compared = |a: Operand, b: Operand| {
        [
            Condition::Equal(a.clone()),
            Condition::NotEqual(a.clone()),
            Condition::Greater(a.clone()),
            Condition::GreaterOrEqual(a.clone()),
            Condition::Less(a.clone()),
            Condition::LessOrEqual(a.clone()),
            Condition::Between(b.clone(), a.clone()),
            Condition::NotBetween(a, b),
        ]
    };
    for (kind, a, b) in [
        (RuleKind::Number, number(5.0), number(12.0)),
        (RuleKind::Number, number(-3.0), number(0.5)),
        (RuleKind::Number, first(), number(-1e-7)),
        (RuleKind::Date, number(today), number(today - 6.0)),
        (RuleKind::Duration, number(0.5), number(2.0)),
    ] {
        all.extend(compared(a, b).map(|condition| (kind, condition)));
    }
    for sample in ["APPLE", "pine", "a \"b\";1)"] {
        let texts: [fn(Operand) -> Condition; 8] = [
            Condition::TextIs,
            Condition::TextIsNot,
            Condition::StartsWith,
            Condition::DoesNotStartWith,
            Condition::EndsWith,
            Condition::DoesNotEndWith,
            Condition::Contains,
            Condition::DoesNotContain,
        ];
        all.extend(texts.map(|make| (RuleKind::Text, make(text(sample)))));
    }
    for condition in [
        Condition::Empty,
        Condition::NotEmpty,
        Condition::Checked,
        Condition::NotChecked,
        Condition::True,
        Condition::False,
    ] {
        all.push((RuleKind::Cell, condition));
    }
    for condition in [Condition::Positive, Condition::Negative] {
        all.push((RuleKind::Number, condition));
    }
    let mut dates = vec![Condition::Yesterday, Condition::Today, Condition::Tomorrow];
    dates.extend([DateUnit::Weeks, DateUnit::Months, DateUnit::Years].map(Condition::InThis));
    for (count, unit) in [
        (6, DateUnit::Days),
        (2, DateUnit::Weeks),
        (3, DateUnit::Months),
        (1, DateUnit::Years),
    ] {
        dates.push(Condition::InNext(count, unit));
        dates.push(Condition::InLast(count, unit));
        for ago in [true, false] {
            let day = FromToday { count, unit, ago };
            let other = FromToday { ago: !ago, ..day };
            dates.extend([
                Condition::OnDay(day),
                Condition::BeforeDay(day),
                Condition::AfterDay(day),
                Condition::BetweenDays(day, other),
            ]);
        }
    }
    all.extend(dates.into_iter().map(|date| (RuleKind::Date, date)));
    let red = RuleStyle {
        fill: Some(RED),
        ..RuleStyle::default()
    };
    let rule = |(kind, condition)| Rule {
        kind,
        condition,
        style: red.clone(),
    };
    all.into_iter().map(rule).collect()
}

/// A table with a row for each rule and a column for each value.
fn table(rules: &[Rule]) -> Table {
    let today = now().floor();
    let mut values = vec![Content::Empty];
    values.extend([-3.0, 0.0, 5.0, 12.0].map(|n| Content::Number(Num(n))));
    values.extend(["apple", "Pineapple", "A \"B\";1) c"].map(|t| Content::Text(t.into())));
    let days = [0.4, -1.0, 1.0, 6.0, -6.0, 7.0, -7.0, 40.0, -40.0, 366.0];
    values.extend(days.map(|days| Content::Date(Num(today + days))));
    values.extend([0.5, 3.0].map(|days| Content::Duration(Num(days))));
    values.extend([true, false, true].map(Content::Bool));
    let mut table = Table::new(rules.len() as u32 + 1, values.len() as u32);
    table.name = "Rules".into();
    table.options.fixed_rows = true;
    for (r, rule) in (1u32..).zip(rules) {
        for (c, value) in (0u32..).zip(&values) {
            // LibreOffice takes dates, lengths of time and true or false for
            // numbers: a rule of one of them meets the values of its own.
            let own = match value {
                Content::Number(_) => RuleKind::Number,
                Content::Date(_) => RuleKind::Date,
                Content::Duration(_) => RuleKind::Duration,
                Content::Bool(_) => RuleKind::Cell,
                _ => rule.kind,
            };
            let numbers = [RuleKind::Number, RuleKind::Date, RuleKind::Duration];
            if own != rule.kind && numbers.contains(&rule.kind) {
                continue;
            }
            let cell = table.cell_mut(r, c);
            cell.content = value.clone();
            if c + 1 == values.len() as u32 {
                cell.format = Format::Checkbox;
            }
        }
        // The addresses of a rule are told from the row of the cell.
        let of_row = desk_table::moved_rules(&Arc::from([rule.clone()]), 0, i64::from(r) - 1);
        for c in 0..table.cols() {
            table.cell_mut(r, c).rules = of_row.clone();
        }
    }
    table
}

/// A spreadsheet with a table under another.
fn spreadsheet(table: Table) -> Document {
    let mut editor = Editor::new(Document::new_spreadsheet("Rob's sheet", "Table"));
    let object = editor.document().objects().iter().next().unwrap().clone();
    let first = Object {
        kind: ObjectKind::Table(Arc::new(Table::new(2, 2))),
        ..object.clone()
    };
    editor
        .edit("Test", |edit| {
            edit.replace_object(first)?;
            let id = edit.new_id();
            edit.add_object(Object {
                id,
                kind: ObjectKind::Table(Arc::new(table)),
                ..object
            })
        })
        .unwrap();
    editor.document().clone()
}

fn save(name: &str, document: &Document) -> Vec<u8> {
    let bytes = write_ods_with_thumbnail(document, None).unwrap();
    if let Some(dir) = std::env::var_os("DESK_ODF_OUT") {
        let file = std::path::Path::new(&dir).join(format!("{name}.ods"));
        std::fs::write(file, &bytes).unwrap();
    }
    bytes
}

/// The rules that came back from a file with nothing of Desk in it, each
/// with the cell that has it.
fn read(bytes: &[u8]) -> Table {
    let mut source = odf::read_ods_document(bytes).unwrap();
    for range in &mut source.named_ranges {
        range.desk = None;
    }
    let read = desk_filters::odt::import_spreadsheet(&source, "Sheet", "Table").unwrap();
    match &read.objects().iter().last().unwrap().kind {
        ObjectKind::Table(table) => Table::clone(table),
        _ => unreachable!(),
    }
}

/// T090: each test goes to ODF and comes back as the same rule. The second
/// file has, in fills, the cells for which the rules hold: LibreOffice draws
/// the two alike.
#[test]
fn b122_ac12_t090_each_rule_goes_to_odf_and_comes_back() {
    let rules = rules();
    let table = table(&rules);
    let bytes = save("rules", &spreadsheet(table.clone()));
    let came = read(&bytes);
    // The table starts at the fourth row of the sheet.
    let top = 3;
    for r in 1..table.rows() {
        let own = desk_table::moved_rules(&table.cell(r, 3).rules, 0, i64::from(top));
        let back = came.cell(r + top, 3).rules.clone();
        let (own, back) = (&own[0], back.first());
        let Some(back) = back else {
            // A cell that shows no checkbox is never checked.
            let checked = matches!(own.condition, Condition::Checked | Condition::NotChecked);
            assert!(checked, "{own:?} did not come back");
            let last = table.cols() - 1;
            assert_eq!(came.cell(r + top, last).rules[0], *own);
            continue;
        };
        assert_eq!(own.style, back.style);
        assert_eq!(own.of_kind(), back.of_kind(), "{own:?}");
        match (&own.condition, &back.condition) {
            (Condition::Positive, Condition::Greater(zero))
            | (Condition::Negative, Condition::Less(zero)) => assert_eq!(*zero, number(0.0)),
            // Two numbers go from the least.
            (Condition::Between(a, b), Condition::Between(c, d)) => {
                assert!((a, b) == (c, d) || (a, b) == (d, c), "{own:?}: {back:?}");
            }
            (own, back) => assert_eq!(own, back),
        }
    }

    let locale = spreadsheet(table.clone()).locale();
    let values = table.values(now(), &locale);
    let mut filled = table.clone();
    let mut held = vec![0; table.rows() as usize];
    for r in 1..table.rows() {
        for c in 0..table.cols() {
            let holds = table.rule_style(&values, r, c).fill.is_some();
            held[r as usize] += u32::from(holds);
            let cell = filled.cell_mut(r, c);
            cell.rules = Arc::from([]);
            if holds {
                cell.style.fill = Some(CellFill::Color(RED));
            }
        }
    }
    save("rules-filled", &spreadsheet(filled));
}

/// T090 (B-122-look-of-tables AC-32, NS-0408): a rule that names a cell of
/// another table goes to ODF by the sheet and the place of the cell there.
#[test]
fn b348_t090_a_rule_of_another_table_goes_to_odf_and_comes_back() {
    let than = |sheet: Option<&str>, table: &str, cell: &str| {
        let sheet = sheet.map(str::to_owned);
        let table = table.to_owned();
        Operand::Of(TableName { sheet, table }, CellRef::parse(cell).unwrap())
    };
    let rule = |than| Rule {
        kind: RuleKind::Number,
        condition: Condition::Greater(than),
        style: RuleStyle {
            fill: Some(RED),
            ..RuleStyle::default()
        },
    };
    let mut table = Table::new(4, 4);
    table.name = "Rules".into();
    let named = [
        than(None, "Limits", "B2"),
        than(Some("It's [2] 1"), "Far", "$B$1"),
        than(None, "Gone", "B2"),
    ];
    for (c, named) in (0u32..).zip(named) {
        let rules: Arc<[Rule]> = Arc::from([rule(named)]);
        for r in 0..4 {
            let cell = table.cell_mut(r, c);
            cell.content = Content::Number(Num(f64::from(r) * 2.0));
            cell.rules = desk_table::moved_rules(&rules, 0, i64::from(r) - 1);
        }
    }
    let mut limits = Table::new(5, 2);
    limits.name = "Limits".into();
    for r in 0..5 {
        limits.cell_mut(r, 1).content = Content::Number(Num(f64::from(r) + 1.0));
    }
    let mut far = Table::new(1, 2);
    far.name = "Far".into();
    far.cell_mut(0, 1).content = Content::Number(Num(3.0));

    let mut editor = Editor::new(spreadsheet(table));
    let object = editor.document().objects().iter().next().unwrap().clone();
    editor
        .edit("Test", |edit| {
            edit.replace_object(Object {
                kind: ObjectKind::Table(Arc::new(limits)),
                ..object.clone()
            })?;
            edit.add_sheet(None, "It's [2]", "Far")?;
            Ok(())
        })
        .unwrap();
    let last = editor.document().objects().iter().last().unwrap().clone();
    editor
        .edit("Test", |edit| {
            edit.replace_object(Object {
                kind: ObjectKind::Table(Arc::new(far)),
                ..last
            })
        })
        .unwrap();
    let document = editor.document();
    let bytes = save("rules-of-tables", document);
    let source = odf::read_ods_document(&bytes).unwrap();
    let maps = |style: &odf::Style| style.properties.table.maps.clone();
    let mut conditions: Vec<String> = source
        .automatic_styles
        .iter()
        .flat_map(maps)
        .map(|map| map.condition)
        .collect();
    conditions.sort();
    // An empty row is between the two tables of the first sheet, and the
    // header of a table has a style of its own.
    let limits = "[$'Rob''s sheet 1'.B";
    let far = "[$'It''s [2] 1'.$B$1]";
    assert_eq!(
        conditions,
        [
            format!("is-true-formula(AND(ISNUMBER([.A7]);[.A7]>{limits}1]))"),
            format!("is-true-formula(AND(ISNUMBER([.A8]);[.A8]>{limits}2]))"),
            format!("is-true-formula(AND(ISNUMBER([.B7]);[.B7]>{far}))"),
            format!("is-true-formula(AND(ISNUMBER([.B8]);[.B8]>{far}))"),
        ]
    );

    let source = {
        let mut source = source;
        for range in &mut source.named_ranges {
            range.desk = None;
        }
        source
    };
    let read = desk_filters::odt::import_spreadsheet(&source, "Sheet", "Table").unwrap();
    let ObjectKind::Table(came) = &read.objects().iter().next().unwrap().kind else {
        panic!("a table");
    };
    // The cells of one sheet of another program are one table.
    let of = |r: u32, c: u32| came.cell(6 + r, c).rules[0].condition.operands()[0].clone();
    assert_eq!(of(1, 0), Operand::Cell(CellRef::parse("B2").unwrap()));
    assert_eq!(of(3, 0), Operand::Cell(CellRef::parse("B4").unwrap()));
    assert_eq!(of(2, 1), than(Some("It's [2] 1"), "Table 1", "$B$1"));
    let values = read.table_values(came, now(), &read.locale());
    let red = |c| (0..4).map(move |r| (r, c));
    let holds = |(r, c): (u32, u32)| came.rule_style(&values, 6 + r, c).fill.is_some();
    // 0, 2, 4 and 6 over 1, 2, 3 and 4, and over 3.
    assert_eq!(
        red(0).map(holds).collect::<Vec<_>>(),
        [false, false, true, true]
    );
    assert_eq!(
        red(1).map(holds).collect::<Vec<_>>(),
        [false, false, true, true]
    );
}

/// T090: the cells of one rule share a style, and what a file has beside the
/// tests of Desk is left out.
#[test]
fn b122_ac12_t090_cells_share_the_style_of_their_rules() {
    let rule = |condition, style| Rule {
        kind: RuleKind::Number,
        condition,
        style,
    };
    let above = Condition::Greater(Operand::Cell(CellRef::new(0, 0)));
    let bold = RuleStyle {
        bold: Some(true),
        text_color: Some(RED),
        ..RuleStyle::default()
    };
    let struck = RuleStyle {
        strike: Some(true),
        italic: Some(false),
        ..RuleStyle::default()
    };
    let rules: Arc<[Rule]> = Arc::from([
        rule(above, bold),
        rule(Condition::Less(number(0.0)), struck),
        rule(Condition::Less(text("")), RuleStyle::default()),
    ]);
    let mut table = Table::new(20, 2);
    for r in 1..20 {
        table.cell_mut(r, 0).content = Content::Number(Num(f64::from(r)));
        table.cell_mut(r, 0).rules = desk_table::moved_rules(&rules, 0, i64::from(r) - 1);
    }
    let bytes = save("rules-shared", &spreadsheet(table.clone()));
    let mut source = odf::read_ods_document(&bytes).unwrap();
    let with_maps = |source: &odf::TextDocument| {
        let styles = source.automatic_styles.iter();
        let maps = styles.map(|style| style.properties.table.maps.clone());
        maps.filter(|maps| !maps.is_empty()).collect::<Vec<_>>()
    };
    let maps = with_maps(&source);
    assert_eq!(maps.len(), 1);
    assert_eq!(maps[0].len(), 2, "{maps:?}");
    let base = Some(("Rob's sheet 1".to_owned(), 4, 0));
    assert_eq!(maps[0][0].base, base);
    let above = "is-true-formula(AND(ISNUMBER([.A5]);[.A5]>[.A4]))";
    assert_eq!(maps[0][0].condition, above);
    let came = read(&bytes);
    let own = desk_table::moved_rules(&table.cell(19, 0).rules, 0, 3);
    assert_eq!(came.cell(22, 0).rules[0], own[0]);
    assert_eq!(came.cell(22, 0).rules[1].style, own[1].style);

    // What other programs write.
    let styles = source.automatic_styles.iter_mut();
    let style = styles
        .map(|style| &mut style.properties.table.maps)
        .find(|maps| !maps.is_empty())
        .unwrap();
    let like = style[0].clone();
    let cases = [
        ("cell-content()>5", Some(Condition::Greater(number(5.0)))),
        (
            "cell-content() <= -1.5E2",
            Some(Condition::LessOrEqual(number(-150.0))),
        ),
        (
            "cell-content()=\"a \"\"b\"\"\"",
            Some(Condition::TextIs(text("a \"b\""))),
        ),
        (
            "cell-content-is-not-between(1,[.B5])",
            Some(Condition::NotBetween(
                number(1.0),
                Operand::Cell(CellRef::new(1, 4)),
            )),
        ),
        ("cell-content()>1+1", None),
        ("cell-content()>", None),
        ("cell-content()=\"a", None),
        ("cell-content()>1e999", None),
        ("cell-content-is-between(1)", None),
        ("is-true-formula([.A5]>[.A4])", None),
        ("is-true-formula(AND(ISNUMBER([.A6]);[.A6]>[.A4]))", None),
        ("is-true-formula(AND(ISNUMBER([.A5]);[.A5]>[.A4])", None),
        ("is-true-formula()", None),
        ("value()>5", None),
        ("", None),
    ];
    *style = cases
        .iter()
        .map(|(condition, _)| odf::CellMap {
            condition: (*condition).to_owned(),
            ..like.clone()
        })
        .collect();
    for range in &mut source.named_ranges {
        range.desk = None;
    }
    let read = desk_filters::odt::import_spreadsheet(&source, "Sheet", "Table").unwrap();
    let ObjectKind::Table(came) = &read.objects().iter().last().unwrap().kind else {
        unreachable!()
    };
    let conditions = came.cell(4, 0).rules.iter().map(|r| r.condition.clone());
    let expected = cases.into_iter().filter_map(|(_, condition)| condition);
    assert_eq!(conditions.collect::<Vec<_>>(), expected.collect::<Vec<_>>());
}

/// T065 (AC-19): a file that has the lines of each cell alone, as that of
/// another program, opens with those of its look and those of its cells.
#[test]
fn b122_ac19_t065_the_lines_of_a_table_come_back() {
    let mut table = Table::new(6, 5);
    for (row, col) in [(0, 0), (5, 4)] {
        table.set_content(row, col, Content::Text("a".into()));
    }
    // A spreadsheet of another program has no headers.
    table.set_header_rows(0).unwrap();
    table.set_header_cols(0).unwrap();
    for (line, width) in table.style.lines.each_mut().into_iter().zip(1..) {
        line.border = Border::solid(1_000 * width, RED);
    }
    table.style.lines.outline.border.style = LineStyle::Dashed;
    table.style.lines.body_columns.shown = false;
    let cell = table.span(2, 2);
    let own = Border::solid(500, Rgba::BLACK);
    table.set_borders(cell, BorderSet::Outside, Some(own));
    table.set_borders(table.span(3, 3), BorderSet::Bottom, None);
    let mut editor = Editor::new(Document::new_spreadsheet("Sheet", "Table"));
    let mut object = editor.document().objects().iter().next().unwrap().clone();
    object.kind = ObjectKind::Table(Arc::new(table.clone()));
    let alone = editor.edit("Test", |edit| edit.replace_object(object));
    alone.unwrap();
    let bytes = save("lines", editor.document());
    let back = read(&bytes);
    let drawn = |table: &Table| {
        let lines = table.style.lines;
        [lines.outline, lines.body_rows, lines.body_columns].map(desk_table::Line::drawn)
    };
    assert_eq!(drawn(&back), drawn(&table));
    assert_eq!((back.rows(), back.cols()), (6, 5));
    let mut plain = back.clone();
    for row in 0..6 {
        for col in 0..5 {
            assert_eq!(
                back.h_border(row, col),
                table.h_border(row, col),
                "{row} {col}"
            );
            assert_eq!(
                back.v_border(row, col),
                table.v_border(row, col),
                "{row} {col}"
            );
        }
    }
    // Only the cells with a line of their own keep it when the look changes.
    for line in plain.style.lines.each_mut() {
        line.shown = false;
    }
    assert_eq!(plain.h_border(2, 2), Some(own));
    assert_eq!(plain.h_border(2, 1), None);
    let whole = table.span(0, 0).union(&table.span(5, 4));
    let left = plain.borders(whole, BorderSet::All).flatten().count();
    assert_eq!(left, 4);
}
