// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Formulas that name whole columns, headers and the cells of other tables
//! (T108, T108-references).

use std::sync::Arc;

use desk_table::{Axis, Book, BookTable, LineChange, Locale, Names, Table, share_work};

type Sheets = Vec<(u32, &'static str, Arc<Table<String>>)>;

/// A table with a header row, a header column and these texts by rows.
fn table(name: &str, rows: &[&[&str]]) -> Arc<Table<String>> {
    let mut table = Table::new(rows.len() as u32, rows[0].len() as u32);
    table.name = name.into();
    for (r, row) in rows.iter().enumerate() {
        for (c, text) in row.iter().enumerate() {
            table.type_text(r as u32, c as u32, text, &Locale::en_us());
        }
    }
    Arc::new(table)
}

fn book(sheets: &Sheets) -> Book<'_, String> {
    Book::new(sheets.iter().map(|(on, sheet, table)| BookTable {
        on: *on,
        sheet: Some(sheet),
        table,
        kept: Some(table),
    }))
}

/// What a formula in the last cell of a table shows.
fn computed(sheets: &Sheets, at: usize, formula: &str) -> String {
    let mut sheets = sheets.clone();
    let table = Arc::make_mut(&mut sheets[at].2);
    let (r, c) = (table.rows() - 1, table.cols() - 1);
    table.type_text(r, c, formula, &Locale::en_us());
    shown(&sheets, at, r, c)
}

fn shown(sheets: &Sheets, at: usize, row: u32, col: u32) -> String {
    let locale = Locale::en_us();
    let values = book(sheets).values(at, 0.0, &locale);
    sheets[at].2.shown(&values, row, col, &locale).text
}

fn prices() -> Sheets {
    let first = table(
        "Prices",
        &[
            &["", "Net price", "Tax", "Abr"],
            &["Tea", "10", "1", "7"],
            &["2006", "20", "2", "8"],
            &["", "", "", ""],
        ],
    );
    let second = table(
        "Table 2",
        &[
            &["", "Class Enrollment", "Hall"],
            &["2006", "300", "A"],
            &["2007", "400", "B"],
            &["", "", ""],
        ],
    );
    let third = table("Table 2", &[&["", "One"], &["x", "5"], &["", ""]]);
    vec![
        (0, "Sheet 1", first),
        (0, "Sheet 1", second),
        (1, "Sheet 2", third),
    ]
}

/// AC-1 to AC-5: whole columns and rows are their body cells, and the text of
/// headers names a column, a row, or the cell where they cross.
// T108 AC-1, T108 AC-2, T108 AC-3, T108 AC-4, T108 AC-5.
#[test]
fn t108_whole_columns_headers_and_crossings() {
    let sheets = prices();
    for (formula, text) in [
        ("=SUM(B)", "30"),
        ("=SUM(B:C)", "33"),
        ("=SUM(2:2)", "18"),
        ("=SUM(2:3)", "48"),
        ("=COUNTA(1:1)", "3"),
        ("=SUM(Net price)", "30"),
        ("=SUM('net PRICE')", "30"),
        ("=SUM(Tea)", "18"),
        ("=Net price Tea*2", "20"),
        ("=Tea Net price", "10"),
        ("=2006 Tax", "2"),
        ("=SUM(Abr)", "#CIRC!"),
        ("=SUM(Z)", "#REF!"),
        ("=SUM(9:9)", "#REF!"),
        ("=SUM(Gross)", "#NAME?"),
        ("=ROWS(B)", "3"),
        ("=COLUMN(Tax)", "3"),
        ("=SUM(INDIRECT(\"B\"))", "30"),
        ("=INDIRECT(\"Tea Tax\")", "1"),
    ] {
        assert_eq!(computed(&sheets, 0, formula), text, "{formula}");
    }
    // A total in the footer adds its column and not itself.
    let mut sheets = sheets;
    let first = Arc::make_mut(&mut sheets[0].2);
    first.set_footer_rows(1).unwrap();
    assert_eq!(computed(&sheets, 0, "=SUM(D)"), "15");
    assert_eq!(computed(&sheets, 0, "=SUM(Abr)"), "15");
    // A header over two columns names both, and the header nearest to the
    // body comes first.
    let locale = Locale::en_us();
    let mut two = Table::<String>::new(4, 3);
    two.set_header_rows(2).unwrap();
    for (r, c, text) in [
        (0, 1, "Total"),
        (1, 1, "a"),
        (1, 2, "Total"),
        (2, 1, "3"),
        (2, 2, "4"),
    ] {
        two.type_text(r, c, text, &locale);
    }
    two.set_footer_rows(1).unwrap();
    let sheets = vec![(0, "Sheet 1", Arc::new(two.clone()))];
    assert_eq!(computed(&sheets, 0, "=SUM(Total)"), "4");
    two.type_text(1, 2, "b", &locale);
    let over = desk_table::Area {
        row: 0,
        col: 1,
        rows: 1,
        cols: 2,
    };
    two.merge(over, &locale).unwrap();
    let sheets = vec![(0, "Sheet 1", Arc::new(two))];
    assert_eq!(computed(&sheets, 0, "=SUM(Total)"), "7");
}

/// AC-6, AC-7, AC-10, AC-11: cells of other tables, on the sheet of the
/// formula first, and what reads where a cell is.
// T108 AC-6, T108 AC-7, T108 AC-10, T108 AC-11.
#[test]
fn t108_b015_cells_of_other_tables() {
    let sheets = prices();
    for (formula, text) in [
        ("=Table 2::B2", "300"),
        ("='table 2'::b2+1", "301"),
        ("=Sheet 2::Table 2::B2", "5"),
        ("=Sheet 1::Table 2::2006 Class Enrollment", "300"),
        ("=SUM(Table 2::Class Enrollment)", "700"),
        ("=SUM(Table 2::B)", "700"),
        ("=SUM(Table 2::B2:B9)", "700"),
        ("=SUM(Prices::B2:B3)", "30"),
        ("=Table 3::B2", "#REF!"),
        ("=Sheet 3::Table 2::B2", "#REF!"),
        ("=Table 2::Nope", "#NAME?"),
        ("=VLOOKUP(2007,Table 2::A2:C3,3,FALSE)", "B"),
        ("=XLOOKUP(\"B\",Table 2::Hall,Table 2::A2:A4)", "2007"),
        ("=SUMIF(Table 2::A2:A3,2006,Table 2::B2:B3)", "300"),
        ("=OFFSET(Table 2::A1,1,1)", "300"),
        ("=OFFSET(Table 2::A1,0,-1)", "#REF!"),
        ("=INDIRECT(\"Sheet 2::Table 2::B2\")", "5"),
        ("=COLUMN(Table 2::C1)&ROW(Table 2::C4)", "34"),
        ("=COLUMNS(Table 2::A1:C1)&COLUMNS(Table 2::A1:C1,1)", "32"),
        (
            "=REFERENCE.NAME(Table 2::B2,2)",
            "Sheet 1::Table 2::Class Enrollment 2006",
        ),
        ("=REFERENCE.NAME(Table 2::B2,1,1)", "Table 2::B2"),
        (
            "=REFERENCE.NAME(Sheet 2::Table 2::B2,2,1)",
            "Sheet 2::Table 2::B2",
        ),
        ("=SUM(Table 2::B2:B3)/2", "350"),
        ("=SUM(B2,Table 2::B2)", "310"),
    ] {
        assert_eq!(computed(&sheets, 0, formula), text, "{formula}");
    }
    // The other table of that name, on its own sheet.
    assert_eq!(computed(&sheets, 2, "=Table 2::B2"), "5");
}

/// AC-9: the formulas of the tables that one reads are computed, tables read
/// one another, and a cell that reads itself through another is a cycle.
// T108 AC-9.
#[test]
fn t108_tables_read_one_another() {
    let mut sheets: Sheets = vec![
        (0, "Sheet 1", table("A", &[&["1", "=B::A1*2", "=B::C1"]])),
        (
            0,
            "Sheet 1",
            table("B", &[&["=A::A1+1", "=A::B1+1", "=A::C1"]]),
        ),
        (
            1,
            "Sheet 2",
            table("C", &[&["=SUM(A::A1:B1)", "$5", "=SEQUENCE(1,2)", ""]]),
        ),
        (
            1,
            "Sheet 2",
            table(
                "D",
                &[&["=C::B1", "=C::D1", "=SUM(C::C1#)", "=FORMULATEXT(C::A1)"]],
            ),
        ),
    ];
    let row = |sheets: &Sheets, at: usize| -> Vec<String> {
        let cols = sheets[at].2.cols();
        (0..cols).map(|c| shown(sheets, at, 0, c)).collect()
    };
    let all = |sheets: &Sheets| {
        assert_eq!(row(sheets, 0), ["1", "4", "#CIRC!"]);
        assert_eq!(row(sheets, 1), ["2", "5", "#CIRC!"]);
        assert_eq!(row(sheets, 2), ["5", "$5.00", "1", "2"]);
        assert_eq!(row(sheets, 3), ["$5.00", "2", "3", "=SUM(A::A1:B1)"]);
    };
    all(&sheets);
    // As a document that is laid out, which computes each table once.
    {
        let _scope = share_work();
        all(&sheets);
        all(&sheets);
    }
    Arc::make_mut(&mut sheets[0].2).type_text(0, 0, "3", &Locale::en_us());
    assert_eq!(row(&sheets, 2)[0], "11");
}

/// A long chain of tables, and many that read one with many cells, take no
/// more work than their cells.
#[test]
fn t108_many_tables_are_computed_once() {
    let mut sheets: Sheets = vec![(0, "Sheet 1", table("T0", &[&["1"]]))];
    for i in 1..300 {
        let formula = format!("=T{}::A1+1", i - 1);
        sheets.push((
            0,
            "Sheet 1",
            table(&format!("T{i}"), &[&[formula.as_str()]]),
        ));
    }
    let mut long = Table::<String>::new(20_000, 1);
    long.name = "Long".into();
    long.type_text(9, 0, "7", &Locale::en_us());
    sheets.push((0, "Sheet 1", Arc::new(long)));
    for i in 0..300 {
        let name = format!("S{i}");
        sheets.push((0, "Sheet 1", table(&name, &[&["=SUM(Long::A2:A20000)"]])));
    }
    let _scope = share_work();
    assert_eq!(shown(&sheets, 299, 0, 0), "300");
    for at in 1..299 {
        assert_eq!(shown(&sheets, at, 0, 0), (at + 1).to_string());
    }
    for at in 301..601 {
        assert_eq!(shown(&sheets, at, 0, 0), "7");
    }
}

/// T108 (T108-references AC-13): a table says what became of its rows and
/// columns since a copy of it, however many changes came before, and one that
/// it does not come from says nothing.
#[test]
fn t108_a_table_tells_the_changes_since_a_copy() {
    let mut table: Table<String> = Table::new(3, 3);
    let start = table.clone();
    for _ in 0..200_000 {
        table.insert_rows(1, 1).unwrap();
        table.delete_rows(1, 1).unwrap();
    }
    let old = table.clone();
    assert_eq!(table.changes_since(&old), []);
    table.insert_rows(2, 1).unwrap();
    table.insert_cols(0, 2).unwrap();
    let shift = |axis, at, count| LineChange::Shift { axis, at, count };
    let made = [shift(Axis::Rows, 2, 1), shift(Axis::Columns, 0, 2)];
    assert_eq!(table.changes_since(&old), made);
    assert_eq!(table.changes_since(&start).len(), 400_002);
    let mut other = old.clone();
    other.insert_rows(0, 1).unwrap();
    assert_eq!(table.changes_since(&other), []);
}

/// T108 (T108-references AC-4): two headers that cross are found in a name,
/// and a name of a million words takes no time to say that it has none.
#[test]
fn t108_a_name_of_a_million_words_is_no_name() {
    let table = table("T", &[&["", "Net price"], &["Year 2026", "7"]]);
    let names = Names::of(&table);
    assert!(names.has("Net price Year 2026"));
    let start = std::time::Instant::now();
    assert!(!names.has(&"a ".repeat(1_000_000)));
    assert!(start.elapsed().as_secs() < 2, "{:?}", start.elapsed());
}
