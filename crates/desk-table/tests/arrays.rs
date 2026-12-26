// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The functions of Numbers 16.0 that take or give arrays, lambdas and
//! references, against the examples of the guide of its formulas, and the
//! cells that an array fills (T106, T107, W133, S126, B-042).

use desk_table::{Area, Locale, Table, Value};

/// A table with some cells typed from A1 on and room for an array.
fn table(rows: &[&[&str]]) -> Table<String> {
    let mut table = Table::new(40, 40);
    table.set_header_rows(0).unwrap();
    table.set_header_cols(0).unwrap();
    for (r, row) in rows.iter().enumerate() {
        for (c, text) in row.iter().enumerate() {
            type_in(&mut table, r as u32, c as u32, text);
        }
    }
    table
}

fn type_in(table: &mut Table<String>, row: u32, col: u32, text: &str) {
    table.type_text(row, col, text, &Locale::en_us());
}

fn shown(value: &Value) -> String {
    match value {
        Value::Empty => "nothing".to_owned(),
        Value::Text(t) => t.clone(),
        Value::Date(d) => Locale::en_us().date(*d, "yyyy-MM-dd"),
        Value::Duration(d) => format!("{d} d"),
        Value::Bool(b) => b.to_string().to_uppercase(),
        Value::Error(e) => e.code().to_owned(),
        Value::Number(n) => n.to_string(),
    }
}

/// What a formula in a cell gives, as `1,2;3,4` with the rows after each
/// other.
fn given(table: &Table<String>, row: u32, col: u32) -> String {
    let values = table.values(46_381.5, &Locale::en_us());
    let (rows, cols) = values.array(row, col).unwrap_or((1, 1));
    let line = |r: u32| {
        let cells = (0..cols).map(|c| shown(values.get(row + r, col + c)));
        cells.collect::<Vec<_>>().join(",")
    };
    (0..rows).map(line).collect::<Vec<_>>().join(";")
}

/// Each formula, in the tenth row of the first free column, gives what is
/// beside it.
fn check(rows: &[&[&str]], cases: &[(&str, &str)]) {
    let table = table(rows);
    let column = rows.iter().map(|r| r.len()).max().unwrap_or(0) as u32;
    let mut wrong = Vec::new();
    for (formula, expected) in cases {
        let mut table = table.clone();
        type_in(&mut table, 9, column, formula);
        let is = given(&table, 9, column);
        if is != *expected {
            wrong.push(format!("{formula} gives {is}, and not {expected}"));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

const SALES: &[&[&str]] = &[
    &["Sales Rep", "Genre", "Units"],
    &["Amanda", "Fiction", "21"],
    &["Brandon", "Fiction", "23"],
    &["Sofia", "Nonfiction", "49"],
    &["Julian", "Comic", "22"],
    &["Gregory", "Nonfiction", "32"],
    &["Julian", "Comic", "55"],
    &["Julian", "Comic", "44"],
    &["Sofia", "Fiction", "31"],
    &["Amanda", "Comic", "20"],
    &["Gregory", "Nonfiction", "55"],
];

const PEOPLE: &[&[&str]] = &[
    &["Name", "Age", "Salary"],
    &["Amy", "35", "71000"],
    &["Matthew", "27", "81000"],
    &["Chloe", "42", "86000"],
    &["Sophia", "51", "66000"],
    &["Kenneth", "28", "52000"],
    &["Tom", "49", "62000"],
    &["Aaron", "63", "89000"],
    &["Mary", "22", "34000"],
    &["Alice", "29", "52000"],
    &["Brian", "35", "52500"],
];

#[test]
fn t107_arrays_of_rows_and_columns() {
    let five: &[&[&str]] = &[
        &["1", "2", "3", "4", "5"],
        &["6", "7", "8", "9", "10"],
        &["11", "", "13", "14", "15"],
        &["16", "17", "18", "19", "20"],
        &["21", "22", "23", "24", "25"],
    ];
    check(
        five,
        &[
            ("=CHOOSECOLS(A1:E2,1,4)", "1,4;6,9"),
            ("=CHOOSECOLS(A1:E2,1,-1)", "1,5;6,10"),
            ("=CHOOSECOLS(A1:E2,{3,1})", "3,1;8,6"),
            ("=CHOOSECOLS(A1:E2,6)", "#VALUE!"),
            ("=CHOOSEROWS(A1:E5,1,-1)", "1,2,3,4,5;21,22,23,24,25"),
            ("=CHOOSEROWS(A1:E5,0)", "#VALUE!"),
            // An empty cell gives 0.
            ("=CHOOSEROWS(A1:E5,3)", "11,0,13,14,15"),
            (
                "=DROP(A1:E5,1,1)",
                "7,8,9,10;0,13,14,15;17,18,19,20;22,23,24,25",
            ),
            ("=DROP(A1:E5,3)", "16,17,18,19,20;21,22,23,24,25"),
            ("=DROP(A1:E2,,1)", "2,3,4,5;7,8,9,10"),
            ("=DROP(A1:E2,,-3)", "1,2;6,7"),
            ("=DROP(A1:E2,2)", "#VALUE!"),
            ("=TAKE(A1:E5,2,2)", "1,2;6,7"),
            ("=TAKE(A1:E5,-2,-2)", "19,20;24,25"),
            ("=TAKE(A1:E2,,-2)", "4,5;9,10"),
            ("=TAKE(A1:E2,9)", "1,2,3,4,5;6,7,8,9,10"),
            ("=EXPAND(A1:B2,3,3,0)", "1,2,0;6,7,0;0,0,0"),
            ("=EXPAND(A1:B2,3,,\"-\")", "1,2;6,7;-,-"),
            ("=EXPAND(A1:B2,2,3)", "1,2,#N/A;6,7,#N/A"),
            ("=EXPAND(A1:B2,1)", "#VALUE!"),
            ("=HSTACK(A1:B2,D1:E2)", "1,2,4,5;6,7,9,10"),
            ("=HSTACK(A1:A2,9)", "1,9;6,#N/A"),
            ("=VSTACK(A1:B1,D2:E2)", "1,2;9,10"),
            ("=TRANSPOSE(A1:C2)", "1,6;2,7;3,8"),
            ("=TOROW(A2:C3)", "6,7,8,11,0,13"),
            ("=TOROW(A2:C3,1)", "6,7,8,11,13"),
            ("=TOROW(A2:C3,1,TRUE)", "6,11,7,8,13"),
            ("=TOCOL(A2:B3)", "6;7;11;0"),
            ("=TOCOL({1,#N/A;2,3},2)", "1;2;3"),
            ("=WRAPROWS(A1:E1,2)", "1,2;3,4;5,#N/A"),
            ("=WRAPROWS(A1:E1,2,\"x\")", "1,2;3,4;5,x"),
            ("=WRAPCOLS(A1:E1,2)", "1,3,5;2,4,#N/A"),
            ("=WRAPCOLS(A1:E1,9)", "1;2;3;4;5"),
            ("=WRAPCOLS(A1:B2,2)", "#VALUE!"),
            ("=WRAPROWS(A1:E1,0)", "#VALUE!"),
            ("=SEQUENCE(2,3,5,5)", "5,10,15;20,25,30"),
            ("=SEQUENCE(3)", "1;2;3"),
            (
                "=SEQUENCE(1,3,DATE(2025,4,1),1)",
                "2025-04-01,2025-04-02,2025-04-03",
            ),
            ("=SEQUENCE(0)", "#VALUE!"),
            // A list where a function takes a value.
            ("=ABS({-1,2;3,-4})", "1,2;3,4"),
            ("=A1:C1*10", "10,20,30"),
            ("=A1:C1+A1:A2", "2,3,4;7,8,9"),
            ("=IF(A1:C1>1,\"more\",A2:C2)", "6,more,more"),
            ("=SUM(A1:C1*{1,0,1})", "4"),
            ("=SUM(LEN(A1:E2))", "11"),
            ("=ROWS(SEQUENCE(4))", "4"),
            ("={1,2;3,4}", "1,2;3,4"),
            ("={1,2;3,4,5,6}", "#ERROR!"),
            ("=COUNT(IF(A1:E1>2,A1:E1))", "3"),
            ("=\"n\"&A1:B1", "n1,n2"),
            ("=-A1:B1", "-1,-2"),
            // As in other spreadsheets, a shorter list has no values.
            ("=A1:C1+A2:B2", "7,9,#N/A"),
        ],
    );
}

#[test]
fn t107_arrays_sorted_and_filtered() {
    let sorted = "Amanda,Comic,20;Amanda,Fiction,21;Julian,Comic,22;Brandon,Fiction,23;\
                  Sofia,Fiction,31;Gregory,Nonfiction,32;Julian,Comic,44;Sofia,Nonfiction,49;\
                  Julian,Comic,55;Gregory,Nonfiction,55";
    check(
        SALES,
        &[
            (
                "=FILTER(A1:C11,A1:A11=A5)",
                "Julian,Comic,22;Julian,Comic,55;Julian,Comic,44",
            ),
            (
                "=FILTER(A2:C11,(C2:C11>25)*(A2:A11=A5))",
                "Julian,Comic,55;Julian,Comic,44",
            ),
            ("=FILTER(A2:C11,C2:C11>99)", "#N/A"),
            ("=FILTER(A2:C11,C2:C11>99,\"none\")", "none"),
            ("=FILTER(A2:A11,A2:A11=REGEX(\"^S\"))", "Sofia;Sofia"),
            ("=FILTER(A2:C2,{TRUE,FALSE,TRUE})", "Amanda,21"),
            ("=SORT(A2:C11,3,1,FALSE)", sorted),
            ("=SORTBY(A2:C11,C2:C11,1)", sorted),
            (
                "=TAKE(SORT(A2:C11),3)",
                "Amanda,Fiction,21;Amanda,Comic,20;Brandon,Fiction,23",
            ),
            (
                "=TAKE(SORT(A2:C11,3,-1),2)",
                "Julian,Comic,55;Gregory,Nonfiction,55",
            ),
            ("=SORT({3,1,2},1,1,TRUE)", "1,2,3"),
            ("=SORT(A2:C11,4)", "#VALUE!"),
            (
                "=TAKE(SORTBY(A2:C11,A2:A11,-1,C2:C11,1),2)",
                "Sofia,Fiction,31;Sofia,Nonfiction,49",
            ),
            ("=UNIQUE(A2:A11)", "Amanda;Brandon;Sofia;Julian;Gregory"),
            ("=UNIQUE(A2:A11,,TRUE)", "Brandon"),
            ("=UNIQUE({1,2,1;3,4,3},TRUE)", "1,2;3,4"),
            // Numbers, text, true and false, and what is empty at the end.
            ("=SORT(E30:E30)", "0"),
            ("=SORT({\"b\";TRUE;2;\"A\";1},1,-1)", "TRUE;b;A;2;1"),
        ],
    );
}

/// T095 AC-6: letters with an accent have the places that Sort gives them.
#[test]
fn t095_functions_and_signs_order_accents_as_sort() {
    check(
        &[
            &["fig", "1"],
            &["Água", "2"],
            &["agua", "3"],
            &["Azul", "4"],
        ],
        &[
            ("=SORT(A1:A4)", "agua;Água;Azul;fig"),
            ("=SORTBY(B1:B4,A1:A4,-1)", "1;4;2;3"),
            ("=A2<A4", "TRUE"),
            ("=A2>A3", "TRUE"),
            ("=A2=A3", "FALSE"),
        ],
    );
}

#[test]
fn t107_names_and_functions_of_a_formula() {
    check(
        &[&["70", "2", "3"], &["4", "5", "6"], &["7", "8", "9"]],
        &[
            ("=LET(Rate,10,Rate*7)", "70"),
            ("=LET(Rate, 10, x, 7, y, 30, z, 365, Rate*x)", "70"),
            (
                "=LET(Rate, 10, x, 7, y, 30, z, 365, Rate*2*x+Rate*2*y+Rate*2*z)",
                "8040",
            ),
            ("=LET(a,2,b,a*3,a+b)", "8"),
            ("=LET(cells,A1:C1,SUM(cells)+COLUMNS(cells))", "78"),
            ("=LET('my rate',2,'My Rate'*4)", "8"),
            ("=LET(a,1)", "#ERROR!"),
            // The nearest name counts, and is gone after its part.
            ("=LET(a,1,LET(a,2,a)+a)", "3"),
            ("=LET(a,1,f,LAMBDA(b,a+b),LET(a,10,f(1)))", "2"),
            ("=LET(double,LAMBDA(n,n*2),double(double(3)))", "12"),
            (
                "=LAMBDA.APPLY(A1,LAMBDA(temp,ROUND((temp-32)*5/9,2)))",
                "21.11",
            ),
            ("=LAMBDA(n,n+1)(2)", "3"),
            ("=LAMBDA(n,n+1)", "#VALUE!"),
            ("=LAMBDA.APPLY(1,2)", "#VALUE!"),
            ("=LAMBDA.APPLY(1,2,LAMBDA(n,n))", "#VALUE!"),
            (
                "=LAMBDA.APPLY( , LAMBDA(temp, IF(ISOMITTED(temp), \"missing\", (temp−32)×5÷9)))",
                "missing",
            ),
            (
                "=LAMBDA.APPLY(A1,LAMBDA(temp,IF(ISOMITTED(temp),1,2)))",
                "2",
            ),
            // One is not made inside another.
            (
                "=MAP(A1:B1,LAMBDA(a,SUM(MAP(A2:B2,LAMBDA(b,a*b)))))",
                "#VALUE!,#VALUE!",
            ),
            ("=MAP(A2:C3,LAMBDA(n,n^2))", "16,25,36;49,64,81"),
            ("=MAP(A2:C2,A3:C3,LAMBDA(a,b,a*b))", "28,40,54"),
            ("=BYCOL(A2:C3,LAMBDA(c,MAX(c)))", "7,8,9"),
            ("=BYROW(A2:C3,LAMBDA(r,SUMPRODUCT(r)))", "15;24"),
            ("=MAKEARRAY(2,3,LAMBDA(r,c,r*c))", "1,2,3;2,4,6"),
            ("=REDUCE(5,{1;2;3},LAMBDA(sum,n,sum*n))", "30"),
            ("=REDUCE(1,{1,2,3;4,5,6},LAMBDA(sum,n,sum+SUMSQ(n)))", "92"),
            ("=SCAN(5,{1;2;3},LAMBDA(sum,n,sum*n))", "5;10;30"),
            (
                "=SCAN(10,{10,20,30;40,50,60},LAMBDA(sum,n,sum+n))",
                "20,40,70;110,160,220",
            ),
            ("=REDUCE(0,A2:C2,LAMBDA(all,n,HSTACK(all,n)))", "0,4,5,6"),
            // A name is not a header, and a header is not a name.
            ("=nothing+1", "#NAME?"),
        ],
    );
}

#[test]
fn t107_matrices_and_statistics() {
    check(
        &[
            &["1", "3", "5", "0", "-1"],
            &["2", "4", "6", "8", "10"],
            &["", "", "", "9", "12"],
            &["1", "2", "7", "4", "5"],
            &["3", "4", "8", "1", "3"],
            &["5", "6", "9", "", ""],
        ],
        &[
            ("=MMULT(A1:C2,A4:C6)", "35,44,76;44,56,100"),
            ("=MMULT(A1:C2,A4:C5)", "#VALUE!"),
            ("=MINVERSE({1,2;3,4})", "-2,1;1.5,-0.5"),
            ("=MINVERSE({1,2;2,4})", "#NUM!"),
            ("=MINVERSE(A1:C2)", "#VALUE!"),
            ("=MUNIT(2)", "1,0;0,1"),
            ("=ROUND(MMULT({2,1;7,4},MINVERSE({2,1;7,4})),9)", "1,0;0,1"),
            (
                "=ROUND(LINEST(D1:D5,E1:E5,1,0),12)",
                "0.752707581227,0.034296028881",
            ),
            ("=ROUND(LINEST({1,3,5,7}),9)", "2,-1"),
            ("=ROUND(LINEST({2,4,6},{1,2,3},FALSE),9)", "2,0"),
            // The statistics, computed by hand from their definitions.
            (
                "=ROUND(LINEST(D1:D5,E1:E5,TRUE,TRUE),6)",
                "0.752708,0.034296;0.085399,0.637925;0.962819,0.898923;77.686821,3;62.775812,2.424188",
            ),
            (
                "=ROUND(LINEST({3;5;4;8;9;14},{1,2;2,1;3,5;4,3;5,8;6,1},TRUE,TRUE),6)",
                "-0.478764,2.220077,0.992278;0.167409,0.244517,0.971358;0.964948,0.983781,#N/A;\
                 41.293551,3,#N/A;79.929858,2.903475,#N/A",
            ),
        ],
    );
    let scores: &[&[&str]] = &[
        &["55", "75", "90", "65", "91"],
        &["33", "88", "74", "97", "77"],
        &["83", "76", "89", "93", "92"],
        &["74", "96", "51", "87", "81"],
        &["99", "100", "82", "86", "76"],
        &["84", "85", "61", "74", "78"],
        &["", "%", "Gr."],
        &["", "65", "1"],
        &["", "74", "2"],
        &["", "83", "3"],
        &["", "91", "4"],
    ];
    check(
        scores,
        &[
            ("=FREQUENCY($A$1:$E$6,$B$8:$B$11)", "5;3;8;8;6"),
            ("=INDEX(FREQUENCY($A$1:$E$6,$B$8:$B$11),5)", "6"),
            // In the order in which they are given.
            ("=FREQUENCY({1,2,3,4,5},{4,2})", "2;2;1"),
        ],
    );
}

#[test]
fn t107_values_looked_up() {
    check(
        PEOPLE,
        &[
            ("=XLOOKUP(49,B2:B11,C2:C11)", "62000"),
            ("=XLOOKUP(60000,C2:C11,B2:B11,\"No match\")", "No match"),
            ("=XLOOKUP(60000,C2:C11,B2:B11)", "#N/A"),
            ("=XLOOKUP(REGEX(\"^C.*\"),A2:A11,B2:B11,FALSE,2)", "42"),
            ("=XLOOKUP(REGEX(\"^C.*\"),A2:A11,B2:B11)", "#VALUE!"),
            ("=XLOOKUP(\"m?ry\",A2:A11,B2:B11,,2)", "22"),
            ("=XLOOKUP(\"m?ry\",A2:A11,B2:B11)", "#N/A"),
            ("=XLOOKUP(\"Amy\",A2:A11,B2:C11)", "35,71000"),
            ("=XLOOKUP(35,B2:B11,A2:A11)", "Amy"),
            ("=XLOOKUP(35,B2:B11,A2:A11,,0,-1)", "Brian"),
            ("=XLOOKUP(30,B2:B11,A2:A11,,-1)", "Alice"),
            ("=XLOOKUP(30,B2:B11,A2:A11,,1)", "Amy"),
            ("=XLOOKUP(30,B2:B11,A2:A11,,1,-1)", "Brian"),
            ("=XLOOKUP(3,{1,2,3},{4,5,6},,0,2)", "6"),
            // A list that is not in the order said.
            ("=XLOOKUP(35,B2:B11,A2:A11,,0,2)", "#VALUE!"),
            ("=XLOOKUP(\"Age\",A1:C1,A4:C4)", "42"),
            (
                "=SUM(XLOOKUP(\"Amy\",A2:A11,B2:B11):XLOOKUP(\"Chloe\",A2:A11,B2:B11))",
                "104",
            ),
            ("=XLOOKUP({49;42},B2:B11,A2:A11)", "Tom;Chloe"),
            ("=XMATCH(49000,C2:C11,1)", "5"),
            ("=XMATCH(30,B2:B11,-1)", "9"),
            ("=XMATCH(REGEX(\"^S.*\"),A2:A11,2)", "4"),
            ("=XMATCH(\"amy\",A2:A11)", "1"),
            ("=XMATCH(1,A2:C11)", "#VALUE!"),
        ],
    );
    check(
        &[
            &["0", "20", "40", "60", "80"],
            &["A", "E", "I", "O", "U"],
            &["vel", "elit", "dolor", "sit", "amet"],
            &["1", "2", "3", "4", "5"],
        ],
        &[
            ("=LOOKUP(20,A1:E1,A2:E2)", "E"),
            ("=LOOKUP(\"E\",B1:B4,A4:D4)", "2"),
            ("=LOOKUP(20,A1:E2,A4:E4)", "2"),
            ("=LOOKUP(\"vel\",A1:B4,B2:E2)", "O"),
            ("=LOOKUP(\"vel\",A1:B4,B2:E4)", "#VALUE!"),
            ("=LOOKUP(100,A1:E1,A4:E4)", "5"),
            ("=LOOKUP(REGEX(\"^a.*\"),A3:E3,A1:E1)", "80"),
            ("=LOOKUP(-1,A1:E1)", "#N/A"),
            ("=LOOKUP(40,A1:E2)", "I"),
        ],
    );
}

#[test]
fn t107_references_that_functions_give() {
    let mut table = table(&[
        &["1", "11", "21"],
        &["2", "12", "22"],
        &["3", "13", "23"],
        &["4", "14", "24"],
        &["a", "b", "c"],
        &["d", "e", "f"],
        &["A2", "=SUM(A1:A3)", "Sales"],
    ]);
    let cases = [
        ("=INDEX(A1:C4,2,3)", "22"),
        ("=INDEX((A1:C4,A5:C6),2,3,2)", "f"),
        ("=INDEX((A1:C4,A5:C6),2,3,3)", "#REF!"),
        ("=SUM(INDEX(A1:C4,,3))", "90"),
        ("=AVERAGE(INDEX(A1:C4,2))", "12"),
        ("=INDEX(A1:C4,2,0)", "2,12,22"),
        ("=INDEX(A1:C4,0,1)", "1;2;3;4"),
        ("=INDEX(A1:A4,3)", "3"),
        ("=INDEX(A1:C1,3)", "21"),
        ("=INDEX(A1:C4,5,1)", "#REF!"),
        ("=INDEX(A1:A4,{3;1})", "3;1"),
        ("=SUM(A1:INDEX(A1:A4,3))", "6"),
        ("=OFFSET(A1,2,1)", "13"),
        ("=SUM(OFFSET(A1,1,1,2,2))", "70"),
        ("=OFFSET(A1:A2,0,1)", "11;12"),
        ("=OFFSET(A1,-1,0)", "#REF!"),
        ("=INDIRECT(A7)", "2"),
        ("=SUM(INDIRECT(\"A1:C1\",1))", "33"),
        ("=INDIRECT(\"R2C3\",FALSE)", "22"),
        ("=SUM(INDIRECT(\"R1C1:R2C1\",FALSE))", "3"),
        ("=INDIRECT(\"R[-9]C[-4]\",FALSE)", "1"),
        ("=INDIRECT(\"A1+1\")", "#REF!"),
        ("=ADDRESS(3,5)", "$E$3"),
        ("=ADDRESS(3,5,2)", "E$3"),
        ("=ADDRESS(3,5,3)", "$E3"),
        ("=ADDRESS(3,5,4)", "E3"),
        (
            "=ADDRESS(3,3,,,\"Sheet 2::Table 1\")",
            "Sheet 2::Table 1::$C$3",
        ),
        ("=ADDRESS(3,5,1,FALSE)", "R3C5"),
        ("=ADDRESS(0,5)", "#VALUE!"),
        ("=AREAS(A1:C4)", "1"),
        ("=AREAS((A1:C1,A3:C3,A5:C5))", "3"),
        ("=FORMULATEXT(B7)", "=SUM(A1:A3)"),
        ("=FORMULATEXT(A7)", "#N/A"),
        ("=INTERSECT.RANGES(A1:B4,B2:C3)", "12;13"),
        ("=SUM(INTERSECT.RANGES(A1:C2,A2:C4,B1:C9))", "34"),
        ("=INTERSECT.RANGES(A1,B2)", "#REF!"),
        ("=HYPERLINK(\"http://www.apple.com\",\"Apple\")", "Apple"),
        (
            "=HYPERLINK(\"http://www.apple.com\")",
            "http://www.apple.com",
        ),
        ("=REFERENCE.NAME(B2)", "B2"),
        ("=REFERENCE.NAME(B2:C3)", "B2:C3"),
        ("=REFERENCE.NAME()", "E10"),
        // The cell in the row of the formula, or in its column.
        ("=@A10:A12", "nothing"),
        ("=@SEQUENCE(3)+1", "2"),
        ("=@A1:A3", "#VALUE!"),
        ("=ROW(OFFSET(A1,4,0))", "5"),
    ];
    let mut wrong = Vec::new();
    for (formula, expected) in cases {
        type_in(&mut table, 9, 4, formula);
        let is = given(&table, 9, 4);
        if is != expected {
            wrong.push(format!("{formula} gives {is}, and not {expected}"));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    type_in(
        &mut table,
        9,
        4,
        "=HYPERLINK(\"mailto:a@example.com\",\"Get Quote\")",
    );
    let values = table.values(0.0, &Locale::en_us());
    assert_eq!(values.link(9, 4), Some("mailto:a@example.com"));
    assert_eq!(values.link(0, 0), None);

    // The cell where two ranges cross, as the guide of OFFSET shows it.
    let mut table = self::table(&[]);
    for (row, col, text) in [(6, 3, "1"), (7, 3, "2"), (8, 3, "3"), (6, 4, "4")] {
        type_in(&mut table, row, col, text);
    }
    for (row, col, formula, expected) in [
        (5, 1, "=@OFFSET(D7,0,0,3,1)", "#VALUE!"),
        (3, 3, "=@OFFSET(D7,0,0,3,1)", "#VALUE!"),
        (7, 1, "=@OFFSET(D7,0,0,3,1)", "2"),
        (6, 1, "=@OFFSET(D7:D9,0,1,3,1)", "4"),
    ] {
        let mut table = table.clone();
        type_in(&mut table, row, col, formula);
        assert_eq!(
            given(&table, row, col),
            expected,
            "{formula} at {row} {col}"
        );
    }

    // The union of ranges, with no gaps.
    let mut table = self::table(&[&["7", "8"], &["19", "20"]]);
    type_in(&mut table, 4, 4, "30");
    type_in(&mut table, 4, 5, "31");
    for (formula, expected) in [
        ("=UNION.RANGES(FALSE,A1,B2)", "7;20"),
        ("=UNION.RANGES(TRUE,A1,B2)", "7,20"),
        ("=VLOOKUP(7,UNION.RANGES(FALSE,A1,B2),2,0)", "#REF!"),
        ("=VLOOKUP(7,UNION.RANGES(TRUE,A1,B2),2,0)", "20"),
        ("=UNION.RANGES(FALSE,A1:B1,E5)", "7,8,30"),
        ("=UNION.RANGES(TRUE,A1:B1,E5)", "7,8,30"),
        (
            "=UNION.RANGES(FALSE,A1:B2,D4:F5)",
            "7,8,19,20,0,0,0,0,30,31",
        ),
        ("=UNION.RANGES(TRUE,A1:B2,D4:F5)", "7,8,0,0,0;19,20,0,30,31"),
        ("=UNION.RANGES(FALSE,A1:B1,B1)", "7,8"),
        ("=UNION.RANGES(FALSE,3)", "#REF!"),
    ] {
        type_in(&mut table, 9, 9, formula);
        assert_eq!(given(&table, 9, 9), expected, "{formula}");
    }
}

#[test]
fn t107_names_of_references_go_by_the_headers() {
    let mut table = table(&[
        &["", "December", "January"],
        &["Sales", "1", "2"],
        &["Rent", "B2", "4"],
    ]);
    table.set_header_rows(1).unwrap();
    table.set_header_cols(1).unwrap();
    table.name = "Table 1".to_owned();
    for (formula, expected) in [
        ("=REFERENCE.NAME(B2)", "December Sales"),
        ("=REFERENCE.NAME(B2,0,1)", "B2"),
        ("=REFERENCE.NAME(B2,1)", "Table 1::December Sales"),
        ("=REFERENCE.NAME(December)", "December"),
        ("=REFERENCE.NAME(Rent)", "Rent"),
        ("=REFERENCE.NAME(INDIRECT(B3))", "December Sales"),
        ("=REFERENCE.NAME(B1)", "B1"),
        ("=REFERENCE.NAME(B2:C3)", "December Sales:January Rent"),
    ] {
        type_in(&mut table, 9, 9, formula);
        assert_eq!(given(&table, 9, 9), expected, "{formula}");
    }
}

#[test]
fn t107_texts_split() {
    check(
        &[
            &["A, B, C, D, E"],
            &["Olivia Carol Smith-Annalise Robin Banks-Meredith Jean"],
        ],
        &[
            (
                "=SUBSTITUTE(TEXTSPLIT(A1,\" \",,0),\",\",\".\")",
                "A.,B.,C.,D.,E",
            ),
            (
                "=SUBSTITUTE(TEXTSPLIT(A1,,\" \",0,0),\",\",\".\")",
                "A.;B.;C.;D.;E",
            ),
            (
                "=TEXTSPLIT(A2,\" \",\"-\",1,0,\"none\")",
                "Olivia,Carol,Smith;Annalise,Robin,Banks;Meredith,Jean,none",
            ),
            // A place with no part is an error in Numbers 16.0 (D-206).
            ("=TEXTSPLIT(\"a b-c\",\" \",\"-\")", "a,b;c,#N/A"),
            ("=TEXTSPLIT(\"a--b\",\"-\")", "a,,b"),
            ("=TEXTSPLIT(\"a--b\",\"-\",,1)", "a,b"),
            ("=TEXTSPLIT(\"1x2X3\",\"x\")", "1,2X3"),
            ("=TEXTSPLIT(\"1x2X3\",\"x\",,,1)", "1,2,3"),
            ("=TEXTSPLIT(\"1;2+3\",{\";\",\"+\"})", "1,2,3"),
            ("=TEXTSPLIT(\"a\",,)", "#VALUE!"),
        ],
    );
}

#[test]
fn t107_an_array_fills_the_cells_beside_its_formula() {
    let mut t = table(&[&["1"], &["2"], &["3"]]);
    // It is read before the formula is, by those above it too.
    type_in(&mut t, 0, 2, "=SUM(D5:D9)");
    type_in(&mut t, 1, 2, "=D7+1");
    type_in(&mut t, 4, 3, "=A1:A3*10");
    type_in(&mut t, 2, 2, "=SUM(D5#)");
    type_in(&mut t, 3, 2, "=ROWS(D5#)");
    let now = |t: &Table<String>, r: u32, c: u32| shown(t.values(0.0, &Locale::en_us()).get(r, c));
    for (row, is) in [(0, "60"), (1, "31"), (2, "60"), (3, "3")] {
        assert_eq!(now(&t, row, 2), is, "row {row}");
    }
    assert_eq!(given(&t, 4, 3), "10;20;30");
    let values = t.values(0.0, &Locale::en_us());
    assert_eq!(values.array(4, 3), Some((3, 1)));
    assert_eq!(values.array(0, 2), None);

    // A cell on its way leaves no room, and the others are as they were.
    type_in(&mut t, 6, 3, "9");
    assert_eq!(now(&t, 4, 3), "#SPILL!");
    assert_eq!(now(&t, 5, 3), "nothing");
    assert_eq!(now(&t, 6, 3), "9");
    assert_eq!(now(&t, 0, 2), "#SPILL!");
    type_in(&mut t, 6, 3, "");
    assert_eq!(given(&t, 4, 3), "10;20;30");

    // The table does not grow for it, as in Numbers.
    type_in(&mut t, 38, 9, "=SEQUENCE(3)");
    assert_eq!(now(&t, 38, 9), "#SPILL!");
    type_in(&mut t, 38, 9, "=SEQUENCE(2)");
    assert_eq!(given(&t, 38, 9), "1;2");

    // The first of two that ask for one cell has it.
    type_in(&mut t, 20, 9, "=SEQUENCE(1,3)");
    type_in(&mut t, 19, 10, "=SEQUENCE(3)");
    assert_eq!(given(&t, 19, 10), "1;2;3");
    assert_eq!(now(&t, 20, 9), "#SPILL!");

    // An array of the size of another.
    type_in(&mut t, 0, 5, "=SEQUENCE(COUNT(D5:D20))");
    type_in(&mut t, 0, 6, "=F1#*2");
    assert_eq!(given(&t, 0, 6), "2;4;6");
    // Merged cells are no room for one.
    t.merge(Area::between((1, 5), (1, 6)), &Locale::en_us())
        .unwrap();
    assert_eq!(now(&t, 0, 5), "#SPILL!");
}

#[test]
fn t107_an_array_that_depends_on_itself_is_circular() {
    let mut t = table(&[]);
    type_in(&mut t, 0, 0, "=SEQUENCE(3)+A3");
    assert_eq!(given(&t, 0, 0), "#CIRC!");
    type_in(&mut t, 0, 0, "=SEQUENCE(1+COUNT(A2:A9))");
    assert_eq!(given(&t, 0, 0), "1");
    type_in(&mut t, 0, 0, "=SEQUENCE(3-COUNT(A2:A9))");
    assert_eq!(given(&t, 0, 0), "#CIRC!");
    // Through functions that say what they read only when computed.
    let mut t = table(&[&["=OFFSET(A1,1,0)", ""], &["=INDIRECT(\"A\"&1)"]]);
    assert_eq!(given(&t, 0, 0), "#CIRC!");
    type_in(&mut t, 1, 0, "=INDIRECT(\"B\"&1)");
    type_in(&mut t, 0, 1, "=OFFSET(C3,0,0)");
    type_in(&mut t, 2, 2, "=5+1");
    assert_eq!(given(&t, 0, 0), "6");
}

#[test]
fn t107_a_chain_of_cells_read_by_offset_is_computed() {
    // Each says which cell it reads only when it is computed: by
    // recursion, it overflowed the stack.
    let rows = 20_000;
    let mut t: Table<String> = Table::new(rows, 1);
    t.set_header_rows(0).unwrap();
    t.set_header_cols(0).unwrap();
    for r in 0..rows - 1 {
        type_in(&mut t, r, 0, &format!("=OFFSET(A{},1,0)+1", r + 1));
    }
    type_in(&mut t, rows - 1, 0, "1");
    let values = t.values(0.0, &Locale::en_us());
    assert_eq!(values.get(0, 0), &Value::Number(f64::from(rows)));
}
