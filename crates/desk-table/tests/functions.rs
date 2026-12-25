// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The functions of Numbers 16.0 against the results that the guide of its
//! formulas gives, and against LibreOffice (T106, W133, S126, B-042).

use desk_table::{ErrorKind, FUNCTIONS, Locale, Table, Value};

/// A table of cells typed by rows, with an empty column for the formulas.
struct Sheet {
    table: Table<String>,
    column: u32,
}

impl Sheet {
    fn new(rows: &[&[&str]]) -> Self {
        let cols = rows.iter().map(|r| r.len()).max().unwrap_or(0) as u32;
        let mut table = Table::new(rows.len().max(1) as u32, cols + 1);
        table.set_header_rows(0).unwrap();
        table.set_header_cols(0).unwrap();
        for (r, row) in rows.iter().enumerate() {
            for (c, text) in row.iter().enumerate() {
                table.type_text(r as u32, c as u32, text, &Locale::en_us());
            }
        }
        Self {
            table,
            column: cols,
        }
    }

    fn value(&self, formula: &str) -> Value {
        let mut table = self.table.clone();
        table.type_text(0, self.column, formula, &Locale::en_us());
        // 25 December 2026 at noon.
        let values = table.values(46_381.5, &Locale::en_us());
        values.get(0, self.column).clone()
    }

    /// Each formula gives what is beside it: a number to 11 digits, a text
    /// between quotes, a date as 2010-10-31, a number of days as `19 d`, TRUE
    /// or FALSE, or an error.
    fn check(&self, cases: &[(&str, &str)]) {
        let mut wrong = Vec::new();
        for (formula, expected) in cases {
            let value = self.value(formula);
            let shown = match &value {
                Value::Empty => "nothing".to_owned(),
                Value::Text(t) => format!("\"{t}\""),
                Value::Date(d) => Locale::en_us().date(*d, "yyyy-MM-dd"),
                Value::Duration(d) => format!("{d} d"),
                Value::Bool(b) => b.to_string().to_uppercase(),
                Value::Error(e) => e.code().to_owned(),
                Value::Number(n) => n.to_string(),
            };
            let near = match (&value, expected.parse::<f64>()) {
                (Value::Number(n), Ok(x)) => (n - x).abs() <= x.abs() * 1e-11 + 1e-300,
                _ => false,
            };
            if shown != *expected && !near {
                wrong.push(format!("{formula} gives {shown}, and not {expected}"));
            }
        }
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    }
}

#[test]
fn t106_functions_of_dates() {
    let sheet = Sheet::new(&[
        &["8/2/1979 6:30", "'10/16/2008", "6"],
        &["11/11/2009", "", ""],
        &["11/26/2009", "", ""],
    ]);
    sheet.check(&[
        ("=DATEVALUE(A1)", "1979-08-02"),
        ("=DATEVALUE(\"12/29/1979\")", "1979-12-29"),
        ("=DATEVALUE(\"soon\")", "#VALUE!"),
        ("=TIMEVALUE(\"4/6/88 12:00\")", "0.5"),
        ("=TIMEVALUE(\"12:00:59\")", "0.500682870370370"),
        ("=TIMEVALUE(\"9:00pm\")", "0.875"),
        ("=DAYNAME(A1)", "\"Thursday\""),
        ("=DAYNAME(C1)", "\"Friday\""),
        ("=DAYNAME(\"12/29/1979\")", "\"Saturday\""),
        ("=DAYNAME(8)", "#NUM!"),
        ("=MONTHNAME(9)", "\"September\""),
        ("=MONTHNAME(6.9)", "\"June\""),
        ("=MONTHNAME(0)", "#NUM!"),
        ("=DAYS(\"3/1/2024\",\"2/1/2024\")", "29"),
        ("=EOMONTH(\"5/15/2010\",5)", "2010-10-31"),
        ("=EOMONTH(\"5/15/2010\",-5)", "2009-12-31"),
        ("=EOMONTH(\"1/31/2012\",1)", "2012-02-29"),
        ("=ISOWEEKNUM(DATE(2022,3,1))", "9"),
        ("=ISOWEEKNUM(\"1/1/2021\")", "53"),
        ("=WEEKNUM(\"7/12/2009\",1)", "29"),
        ("=WEEKNUM(\"7/12/2009\",2)", "28"),
        ("=WEEKNUM(\"7/12/2009\")", "29"),
        ("=NETWORKDAYS(\"11/01/2009\",\"11/30/2009\",A2:A3)", "19 d"),
        ("=NETWORKDAYS(\"11/30/2009\",\"11/01/2009\")", "-21 d"),
        ("=WORKDAY(\"11/01/2009\",20,A2:A3)", "2009-12-01"),
        ("=WORKDAY(\"12/1/2009\",-20,A2:A3)", "2009-10-30"),
        ("=WORKDAY(\"1/1/2026\",2600)", "2035-12-20"),
        (
            "=YEARFRAC(\"12/15/2009\",\"6/30/2010\",0)",
            "0.541666666666667",
        ),
        (
            "=YEARFRAC(\"12/15/2009\",\"6/30/2010\",1)",
            "0.53972602739726",
        ),
        (
            "=YEARFRAC(\"12/15/2009\",\"6/30/2010\",2)",
            "0.547222222222222",
        ),
        (
            "=YEARFRAC(\"12/15/2009\",\"6/30/2010\",3)",
            "0.53972602739726",
        ),
        (
            "=YEARFRAC(\"12/15/2009\",\"6/30/2010\",4)",
            "0.541666666666667",
        ),
        ("=YEARFRAC(\"1/1/2009\",\"1/1/2011\",5)", "#NUM!"),
        // The older functions take the text of a date too.
        ("=YEAR(\"5/15/2010\")", "2010"),
        ("=WEEKDAY(\"7/12/2009\")", "1"),
    ]);
}

#[test]
fn t106_functions_of_durations() {
    Sheet::new(&[]).check(&[
        ("=DUR2MILLISECONDS(\"2w3d2h10m0s5ms\")", "1476600005"),
        ("=DUR2MILLISECONDS(\"10:0:13:00:05.500\")", "6094805500"),
        ("=DUR2SECONDS(\"1h 30m\")", "5400"),
        ("=DUR2MINUTES(DURATION(,,1,30))", "90"),
        ("=DUR2HOURS(DURATION(1))", "168"),
        ("=DUR2DAYS(DURATION(1.5))", "10.5"),
        ("=DUR2WEEKS(DURATION(0,21))", "3"),
        // Read in Numbers 16.0 (D-206).
        ("=DURATION(0,1)*2", "2 d"),
        ("=2*DURATION(0,1)", "2 d"),
        ("=DURATION(0,4)/2", "2 d"),
        ("=DURATION(0,2)/DURATION(0,1)", "2"),
        ("=DURATION(0,1)+1", "2"),
        ("=SUBSTITUTE(\"abc\",\"?\",\"x\")", "\"abc\""),
        ("=LEN(LEFT(\"abc\",0))", "0"),
        ("=DUR2HOURS(\"a while\")", "#VALUE!"),
        ("=DURATION(0,2,-24)", "1 d"),
        ("=STRIPDURATION(\"abc\")", "\"abc\""),
        ("=STRIPDURATION(12)", "12"),
        ("=STRIPDURATION(DURATION(1))", "7"),
        ("=DURATION(,,12,3)=DURATION(0,0,12,3)", "TRUE"),
    ]);
}

#[test]
fn t106_functions_of_engineering() {
    Sheet::new(&[]).check(&[
        ("=BASETONUM(\"3F\",16)", "63"),
        ("=BASETONUM(1000100,2)", "68"),
        ("=BASETONUM(-1000100,2)", "#VALUE!"),
        ("=-BASETONUM(1000100,2)", "-68"),
        ("=BASETONUM(7279,8)", "#VALUE!"),
        ("=NUMTOBASE(16,16)", "\"10\""),
        ("=NUMTOBASE(100,32,4)", "\"0034\""),
        ("=NUMTOBASE(100,2)", "\"1100100\""),
        ("=NUMTOBASE(-16,16)", "\"-10\""),
        ("=NUMTOBASE(4,1)", "\"1111\""),
        ("=NUMTOBASE(1E15,1)", "#NUM!"),
        ("=BIN2DEC(\"1001\")", "9"),
        ("=BIN2DEC(\"100111\",3)", "\"039\""),
        ("=BIN2DEC(-101101)", "#VALUE!"),
        ("=BIN2HEX(\"100111\",3)", "\"027\""),
        ("=BIN2HEX(101101)", "\"2D\""),
        ("=BIN2OCT(\"100111\",3)", "\"047\""),
        ("=DEC2BIN(100)", "\"1100100\""),
        ("=DEC2BIN(\"1001\",12)", "\"001111101001\""),
        ("=DEC2BIN(-100)", "\"11111111111111111111111110011100\""),
        ("=DEC2HEX(\"1001\",4)", "\"03E9\""),
        ("=DEC2HEX(-100)", "\"FFFFFF9C\""),
        ("=DEC2OCT(\"1001\",5)", "\"01751\""),
        ("=DEC2OCT(-100)", "\"37777777634\""),
        ("=HEX2BIN(\"F\",8)", "\"00001111\""),
        ("=HEX2DEC(\"3F\")", "63"),
        ("=HEX2DEC(\"F\",3)", "\"015\""),
        ("=HEX2DEC(\"FFFFFF9C\")", "-100"),
        ("=HEX2OCT(\"3F\")", "\"77\""),
        ("=HEX2BIN(\"-F\",8)", "#VALUE!"),
        ("=OCT2BIN(127,8)", "\"01010111\""),
        ("=OCT2DEC(127,4)", "\"0087\""),
        ("=OCT2HEX(15)", "\"D\""),
        ("=OCT2HEX(15,13)", "#NUM!"),
        ("=BITAND(9,13)", "9"),
        ("=BITOR(9,6)", "15"),
        ("=BITXOR(12,3)", "15"),
        ("=BITXOR(1.5,3)", "#VALUE!"),
        ("=BITLSHIFT(12,3)", "96"),
        ("=BITRSHIFT(12,3)", "1"),
        ("=BITRSHIFT(-12,3)", "#NUM!"),
        ("=BESSELJ(25,3)", "0.108343081061509"),
        ("=BESSELJ(-25,3.9)", "-0.108343081061509"),
        ("=BESSELY(25,3)", "0.117924850396893"),
        ("=BESSELY(-25,3)", "#NUM!"),
        ("=DELTA(5,-5)", "0"),
        ("=DELTA(5,5)", "1"),
        ("=GESTEP(-4,-5)", "1"),
        ("=GESTEP(4,5)", "0"),
        ("=ERF(0,1)", "0.842700792949715"),
        ("=ERF(-1,1)", "1.68540158589943"),
        ("=ERF(1,8)", "0.157299207050285"),
        ("=ERFC(12)", "1.3562611692059E-64"),
    ]);
}

#[test]
fn t106_convert_takes_the_units_of_the_guide() {
    Sheet::new(&[]).check(&[
        ("=CONVERT(9,\"lbm\",\"kg\")", "4.08233133"),
        ("=CONVERT(26.2,\"mi\",\"m\")", "42164.8128"),
        ("=CONVERT(1,\"tsp\",\"ml\")", "4.92892159375"),
        ("=CONVERT(212,\"F\",\"C\")", "100"),
        ("=CONVERT(0,\"C\",\"mK\")", "273150"),
        ("=CONVERT(80,\"Reau\",\"Rank\")", "671.67"),
        ("=CONVERT(1,\"Mibyte\",\"kbit\")", "8388.608"),
        ("=CONVERT(1,\"cal\",\"c\")", "1.00066921606119"),
        ("=CONVERT(6,\"Pica\",\"in\")", "1"),
        ("=CONVERT(1,\"yr\",\"day\")", "365.25"),
        ("=CONVERT(36,\"km/h\",\"m/s\")", "10"),
        // Kinds that do not go together, and a unit of no kind.
        ("=CONVERT(1,\"kg\",\"m\")", "#N/A"),
        ("=CONVERT(1,\"kmi\",\"m\")", "#N/A"),
        ("=CONVERT(1,\"KG\",\"g\")", "#N/A"),
    ]);
}

#[test]
fn t106_numeric_functions() {
    let sheet = Sheet::new(&[
        &["2", "7", "5", "3", "7"],
        &["9", "5", "6", "9", "2"],
        &["3", "6", "1", "8", "3"],
        &["11", "8", "", "", ""],
        &["1", "12", "", "", ""],
        &["5", "9", "", "", ""],
        &["=SUBTOTAL(9,A1:A6)", "", "", "", ""],
    ]);
    sheet.check(&[
        ("=COMBIN(3,2)", "3"),
        ("=COMBIN(3.2,2.3)", "3"),
        ("=COMBIN(5,3)", "10"),
        ("=COMBIN(3,5)", "#NUM!"),
        ("=COMBIN(1E9,3)", "1.66666666166666667E26"),
        ("=COMBIN(3000,1500)", "#NUM!"),
        ("=COMBINA(4,3)", "20"),
        ("=FACTDOUBLE(4.7)", "8"),
        ("=FACTDOUBLE(10)", "3840"),
        ("=FACTDOUBLE(-1)", "1"),
        ("=FACTDOUBLE(7)", "105"),
        ("=GCD(99,102,105)", "3"),
        ("=GCD(34,51)", "17"),
        ("=LCM(30.25,40.333,60.5)", "120"),
        ("=LCM(2,-3)", "#NUM!"),
        ("=MROUND(4.4999,3)", "3"),
        ("=MROUND(4.5,3)", "6"),
        ("=MROUND(-4.5,-3)", "-6"),
        ("=MROUND(-4.5,3)", "#NUM!"),
        ("=MROUND(6.05,0.1)", "6.1"),
        ("=MULTINOMIAL(2)", "1"),
        ("=MULTINOMIAL(1,2,3)", "60"),
        ("=MULTINOMIAL(4,5,6)", "630630"),
        ("=POLYNOMIAL(2,9)", "9"),
        ("=POLYNOMIAL(2,A1:A3)", "29"),
        ("=SERIESSUM(2,0,1,A1:A3)", "32"),
        ("=SERIESSUM(2,1,2,A1:A3)", "172"),
        ("=ROMAN(12)", "\"XII\""),
        ("=ROMAN(999)", "\"CMXCIX\""),
        ("=ROMAN(999,1)", "\"LMVLIV\""),
        ("=ROMAN(999,2)", "\"XMIX\""),
        ("=ROMAN(999,3)", "\"VMIV\""),
        ("=ROMAN(999,4)", "\"IM\""),
        ("=ROMAN(3888)", "\"MMMDCCCLXXXVIII\""),
        ("=ROMAN(0)", "\"\""),
        ("=ROMAN(4000)", "#NUM!"),
        ("=SQRTPI(5)", "3.96332729760601"),
        ("=SQRTPI(8)", "5.013256549262"),
        ("=SUMX2MY2(A1:A6,B1:B6)", "-158"),
        ("=SUMXMY2(A1:A6,B1:B6)", "196"),
        ("=SUMX2PY2(A1:A6,B1:B6)", "640"),
        ("=SUMXMY2(A1:A6,B1:B5)", "#N/A"),
        ("=MDETERM(C1:E3)", "280"),
        ("=MDETERM(C1:D2)", "27"),
        ("=MDETERM(C1:E2)", "#VALUE!"),
        ("=MDETERM(C1:C1)", "5"),
        // The subtotal among the cells does not count.
        ("=SUBTOTAL(9,A1:A7)", "31"),
        ("=SUBTOTAL(1,A1:A7)", "5.16666666666667"),
        ("=SUBTOTAL(102,A1:A7)", "6"),
        ("=SUBTOTAL(5,A1:A7,B1:B6)", "1"),
        ("=SUBTOTAL(12,A1:A7)", "#VALUE!"),
    ]);
}

#[test]
fn t106_numbers_by_chance_stay_until_a_cell_changes() {
    let mut sheet = Sheet::new(&[&["=RAND()", "=RANDBETWEEN(1,10)", "=RAND()", "x"]]);
    let one = |s: &Sheet| match s.table.values(0.0, &Locale::en_us()).get(0, 0) {
        Value::Number(n) => *n,
        other => panic!("{other:?}"),
    };
    let first = one(&sheet);
    assert!((0.0..1.0).contains(&first));
    assert_eq!(one(&sheet), first);
    let mut seen = Vec::new();
    for i in 0..200 {
        sheet
            .table
            .type_text(0, 3, &i.to_string(), &Locale::en_us());
        let values = sheet.table.values(0.0, &Locale::en_us());
        let Value::Number(n) = values.get(0, 1) else {
            panic!("no number");
        };
        seen.push(*n);
        assert_ne!(values.get(0, 0), values.get(0, 2));
    }
    assert_ne!(one(&sheet), first);
    seen.sort_by(f64::total_cmp);
    seen.dedup();
    assert_eq!(seen, (1..=10).map(f64::from).collect::<Vec<_>>());
}

#[test]
fn t106_sums_with_several_conditions() {
    let sheet = Sheet::new(&[
        &["6", "1", "12/10/12"],
        &["15", "2", "12/10/12"],
        &["5", "1", "12/13/12"],
        &["7", "2", "12/13/12"],
        &["8", "2", "12/14/12"],
        &["6", "1", "12/15/12"],
        &["7", "2", "12/15/12"],
        &["4", "2", "12/16/12"],
        &["7", "1", "12/16/12"],
        &["8", "2", "12/16/12"],
        &["5", "1", "12/17/12"],
        &["11", "2", "12/20/12"],
    ]);
    let week = "C1:C12,\">=12/13/2012\",C1:C12,\"<=12/17/2012\"";
    sheet.check(&[
        (&format!("=SUMIFS(A1:A12,B1:B12,\"=1\",{week})"), "23"),
        (&format!("=SUMIFS(A1:A12,B1:B12,\"=2\",{week})"), "34"),
        ("=SUMIFS(A1:A12,B1:B12,\"≠2\",C1:C12,\"≥12/10/2012\")", "29"),
        ("=SUMIFS(A1:A12,B1:B12,1)", "29"),
        ("=SUMIFS(A1:A12,B1:B11,1)", "#VALUE!"),
        ("=SUMIFS(A1:A12,B1:B12)", "#VALUE!"),
        ("=COUNTIF(C1:C12,\"12/13/2012\")", "2"),
    ]);
}

#[test]
fn t106_logical_functions() {
    let sheet = Sheet::new(&[
        &["1", "0", "-1", "1/1/2020", "Hello", "3.2"],
        &["", "", "", "", "", ""],
    ]);
    sheet.check(&[
        ("=SWITCH(A1,1,\"Yes\",\"No\")", "\"Yes\""),
        ("=SWITCH(B1,1,\"Yes\",\"No\")", "\"No\""),
        ("=SWITCH(B1,1,\"Yes\",0,\"Maybe\",\"No\")", "\"Maybe\""),
        ("=SWITCH(C1,1,\"Yes\",0,\"Maybe\",\"No\")", "\"No\""),
        ("=SWITCH(C1,1,\"Yes\")", "#N/A"),
        (
            "=IFS(F1>3,\"Proficient+\",F1=3,\"Proficient\",TRUE,\"Novice\")",
            "\"Proficient+\"",
        ),
        ("=IFS(F1>91,\"A\",TRUE,)", "0"),
        ("=IFS(F1>91,\"A\")", "#N/A"),
        ("=XOR(TRUE,TRUE,TRUE)", "TRUE"),
        ("=XOR(TRUE,A1:B1)", "FALSE"),
        ("=ISDATE(D1)", "TRUE"),
        ("=ISDATE(E1)", "FALSE"),
        ("=ISNUMBERORDATE(A1)", "TRUE"),
        ("=ISNUMBERORDATE(E1)", "FALSE"),
        ("=ISNUMBERORDATE(D1)", "TRUE"),
    ]);
}

#[test]
fn t106_functions_of_text() {
    let sheet = Sheet::new(&[
        &["1", "A", "", "=B2&\"x\"", "Item1, item2, item3"],
        &[
            "2",
            "B",
            "",
            "apple",
            "marina@example.com john@example.ca mike@example.de",
        ],
        &[
            "3",
            "C",
            "",
            "Banana",
            "Email: j@icloud.com Name: Julie Talma Date: 05/17/2021",
        ],
    ]);
    let email = "\"([A-Z0-9a-z._%+-]+)@([A-Za-z0-9.-]+\\.[A-Za-z]{2,4})\"";
    let commas = "\"Please, could you, if you don’t mind, count the number of commas?\"";
    sheet.check(&[
        ("=CONCAT(A1:A3,B1:B3)", "\"123ABC\""),
        ("=CONCAT(B1:B2,A2:A3)", "\"AB23\""),
        ("=TEXTJOIN(\" \",TRUE,A1:A3,B1:B3)", "\"1 2 3 A B C\""),
        ("=TEXTJOIN(A1,TRUE,B1:B3)", "\"A1B1C\""),
        ("=TEXTJOIN(\",\",FALSE,A1:A3,C1:C3,B1:B3)", "\"1,2,3,,,,A,B,C\""),
        ("=ARRAYTOTEXT(A1:A3)", "\"1, 2, 3\""),
        ("=ARRAYTOTEXT(A1:A3,1)", "\"{1;2;3}\""),
        ("=ARRAYTOTEXT(A1:B2,1)", "\"{1,\"A\";2,\"B\"}\""),
        ("=ARRAYTOTEXT(A1:A3,2)", "#VALUE!"),
        (&format!("=COUNTMATCHES({commas},\",\")"), "3"),
        ("=COUNTMATCHES(\"asasa\",\"asa\")", "2"),
        ("=COUNTMATCHES(\"ASasa\",\"asa\")", "2"),
        ("=COUNTMATCHES(\"To count all words, use regex.\",REGEX(\"\\w+\"))", "6"),
        ("=COUNTMATCHES(E1,REGEX(\"item[0-9]\"))", "2"),
        ("=COUNTMATCHES(E1,REGEX(\"item[0-9]\",FALSE))", "3"),
        ("=DOLLAR(2323.124)", "\"$2,323.12\""),
        ("=DOLLAR(2323.125)", "\"$2,323.13\""),
        ("=DOLLAR(99.554,0)", "\"$100\""),
        ("=DOLLAR(12,3)", "\"$12.000\""),
        ("=DOLLAR(-12,3)", "\"($12.000)\""),
        ("=DOLLAR(123,-1)", "\"$120\""),
        ("=PLAINTEXT(42)", "\"42\""),
        ("=REPLACE(\"received applicant’s forms\",10,9,\"Frank\")", "\"received Frank’s forms\""),
        ("=REPLACE(6060606,2,2,30303)", "\"6303030606\""),
        ("=REPLACE(\"ab\",9,1,\"c\")", "\"abc\""),
        ("=T(B1)", "\"A\""),
        ("=T(A1)", "\"\""),
        ("=T(C1)", "\"\""),
        ("=TEXTAFTER(\"email: email@example.com\",\"email: \")", "\"email@example.com\""),
        ("=TEXTAFTER(\"The last occurrence of text like this.\",\"text\",-1)", "\" like this.\""),
        ("=TEXTAFTER(\"a b c d e f\",\" \",5)", "\"f\""),
        ("=TEXTAFTER(\"a b\",\" \",2)", "#VALUE!"),
        ("=TEXTBEFORE(\"Marina Cavanna\",\" \")", "\"Marina\""),
        ("=TEXTBEFORE(\"All the text\",\" \",2)", "\"All the\""),
        (
            "=TEXTBETWEEN(\"Apple,Banana,Strawberry\",\",\",\",\")",
            "\"Banana\"",
        ),
        (
            "=TEXTBETWEEN(\"Get all the text between the two numbers 45120 and 31233\",REGEX(\"[0-9]+\"),REGEX(\"[0-9]+\"))",
            "\" and \"",
        ),
        ("=TEXTBETWEEN(\"the a text b text\",\"the\",\"text\",1,-1)", "\" a text b \""),
        (&format!("=REGEX.EXTRACT(E2,{email})"), "\"marina@example.com\""),
        (&format!("=REGEX.EXTRACT(E2,{email},-1)"), "\"mike@example.de\""),
        (&format!("=REGEX.EXTRACT(E2,{email},2,2)"), "\"example.ca\""),
        (&format!("=REGEX.EXTRACT(E2,{email},4)"), "#VALUE!"),
        ("=REGEX.EXTRACT(E3,\"(?<=Name: )(.*)(?= Date)\")", "\"Julie Talma\""),
        ("=REGEX.EXTRACT(E3,\"(\")", "#VALUE!"),
        ("=REGEX(\"a+\")", "\"a+\""),
        ("=COUNTIF(D1:D3,REGEX(\"a+\",FALSE))", "2"),
        ("=COUNTIF(D1:D3,REGEX(\"^a\"))", "1"),
        ("=IF(D2=REGEX(\"p{2}\"),\"yes\",\"no\")", "\"yes\""),
        (
            "=SUBSTITUTE(\"example@example.com: Marina Email\",REGEX(\"[a-z]+@[a-z]+\\.com\") & REGEX(\": *\"),\"\")",
            "\"Marina Email\"",
        ),
        (
            "=SUBSTITUTE(\"marina@example.com\",REGEX(\"([a-z]+)@([a-z]+)(\\.[A-Za-z]{2,4})\"),\"$2@$1$3\")",
            "\"example@marina.com\"",
        ),
        ("=SUBSTITUTE(\"a1b2\",REGEX(\"[0-9]\"),\"-\",2)", "\"a1b-\""),
        // A character that is not a wildcard after ~.
        ("=COUNTIF(D1:D3,\"*na~*\")", "0"),
        ("=COUNTIF(D1:D3,\"*na\")", "1"),
        ("=SEARCH(\"~?\",\"what?\")", "5"),
        ("=SEARCH(\"h?t\",\"what?\")", "2"),
    ]);
}

#[test]
fn t106_trigonometric_functions() {
    Sheet::new(&[]).check(&[
        ("=ACOS(0.5)", "1.0471975511966"),
        ("=ACOS(2)", "#NUM!"),
        ("=ACOSH(10.0676619957778)", "3"),
        ("=ACOT(-1)", "2.35619449019234"),
        ("=ACOTH(6)", "0.168236118310606"),
        ("=ASIN(1)", "1.5707963267949"),
        ("=ASINH(1)", "0.881373587019543"),
        ("=ATAN2(1,1)", "0.785398163397448"),
        ("=ATAN2(-1,-1)", "-2.35619449019234"),
        ("=ATAN2(0,0)", "#DIV/0!"),
        ("=ATANH(0.5)", "0.549306144334055"),
        ("=COSH(1)", "1.54308063481524"),
        ("=COT(1)", "0.642092615934331"),
        ("=COT(0)", "#DIV/0!"),
        ("=COTH(1)", "1.31303528549933"),
        ("=CSC(1)", "1.18839510577812"),
        ("=CSCH(1)", "0.850918128239322"),
        ("=SEC(1)", "1.85081571768093"),
        ("=SECH(1)", "0.648054273663885"),
        ("=SINH(1)", "1.1752011936438"),
        ("=TANH(1)", "0.761594155955765"),
    ]);
}

#[test]
fn t106_functions_of_loans_and_cash_flows() {
    let sheet = Sheet::new(&[
        &[
            "-75000", "-5000", "-7000", "-8000", "-9000", "-10000", "150000",
        ],
        &[
            "-50000", "-25000", "-10000", "0", "10000", "30000", "100000",
        ],
        &["-7000", "3000", "2500", "1000", "2000", "", ""],
        &[
            "1/1/2019",
            "3/2/2019",
            "5/17/2019",
            "8/26/2019",
            "10/27/2019",
            "",
            "",
        ],
    ]);
    sheet.check(&[
        ("=CUMIPMT(0.06/12,30*12,550000,1,12,0)", "-32816.2702425597"),
        (
            "=CUMIPMT(0.06/12,30*12,550000,349,360,0)",
            "-1256.58213702501",
        ),
        (
            "=CUMPRINC(0.06/12,30*12,550000,349,360,0)",
            "-38313.752523057",
        ),
        (
            "=CUMPRINC(0.06/12,30*12,550000,1,12,0)",
            "-6754.06441752226",
        ),
        ("=CUMPRINC(0.06/12,30*12,550000,5,3,0)", "#NUM!"),
        ("=EFFECT(0.05,365)", "0.0512674964674473"),
        ("=EFFECT(0.05,12)", "0.051161897881733"),
        ("=EFFECT(0.05,1)", "0.05"),
        ("=NOMINAL(0.0513,365)", "0.0500309221810813"),
        ("=NOMINAL(0.0506,2)", "0.049975609611002"),
        (
            "=ROUND(IPMT(0.06/12,25,10*12,200000,-100000,0),2)",
            "-922.41",
        ),
        (
            "=ROUND(PPMT(0.06/12,25,10*12,200000,-100000,0),2)",
            "-687.8",
        ),
        ("=ROUND(PMT(0.06/12,10*12,200000,-100000,0),2)", "-1610.21"),
        // At the start of the periods, the first payment has no interest.
        ("=IPMT(0.01,1,12,1000,0,1)", "0"),
        ("=ROUND(IPMT(0.01,3,12,1000,0,1),8)", "-8.33182114"),
        ("=ISPMT(0.06/12,25,10*12,200000)", "-791.666666666667"),
        ("=NPER(0.045/12,-200,-50000,150000,1)", "180.587402472846"),
        ("=NPER(0.07/12,-1500,170000,0,1)", "184.106221541724"),
        ("=NPER(0,-100,1000)", "10"),
        (
            "=RATE(15*12,-200,-50000,150000,1,0.1/12)",
            "0.00376962210924744",
        ),
        ("=RATE(15*12,-200,-50000,150000,1)", "0.00376962210924744"),
        ("=RATE(12,-100,1200)", "0"),
        ("=RATE(12,100,1200)", "#NUM!"),
        ("=IRR(A1:G1)", "0.0569965598016224"),
        ("=IRR(A2:G2)", "0.102411564203"),
        ("=IRR(A2:C2)", "#NUM!"),
        ("=MIRR(A2:G2,0.09,0.0425)", "0.0974693238643805"),
        ("=ROUND(XIRR(A3:E3,A4:E4),8)", "0.58496548"),
        ("=ROUND(XNPV(0.08,A3:E3,A4:E4),2)", "1220.67"),
        ("=XNPV(0.08,A3:E3,A4:D4)", "#NUM!"),
    ]);
}

#[test]
fn t106_functions_of_assets() {
    Sheet::new(&[]).check(&[
        ("=DB(1000,100,4,1,12)", "438"),
        ("=ROUND(DB(1000,100,4,2,12),2)", "246.16"),
        ("=ROUND(DB(1000,100,4,3),2)", "138.34"),
        ("=ROUND(DB(1000,100,4,4,12),2)", "77.75"),
        ("=DB(1000,100,4,1,9)", "328.5"),
        ("=DB(1000,100,4,1,6)", "219"),
        ("=DB(1000,100,4,5)", "#NUM!"),
        ("=DDB(1000,100,4,1,2)", "500"),
        ("=DDB(1000,100,4,3)", "125"),
        ("=DDB(1000,100,4,4,2)", "25"),
        ("=DDB(1000,100,4,1,1)", "250"),
        ("=DDB(1000,100,4,1,3)", "750"),
        ("=SLN(10000,1000,6)", "1500"),
        ("=SYD(10000,1000,9,1)", "1800"),
        ("=SYD(10000,1000,9,8)", "400"),
        ("=VDB(11000,1000,5,0,1,1.5,0)", "3300"),
        ("=VDB(11000,1000,5,4,5,1.5,0)", "1386.5"),
        ("=VDB(11000,1000,5,4,5,1.5,1)", "792.33"),
        ("=VDB(11000,1000,5,0,5)", "10000"),
    ]);
}

#[test]
fn t106_functions_of_bonds() {
    let bond = "\"4/2/2010\",\"12/31/2015\"";
    let other = "\"05/01/2009\",\"06/30/2015\"";
    Sheet::new(&[]).check(&[
        (
            "=ACCRINT(\"12/14/2008\",\"07/01/2009\",\"05/01/2009\",0.1,1000,2,0)",
            "38.0555555555556",
        ),
        (
            "=ACCRINT(\"12/14/2008\",\"07/01/2009\",\"09/15/2009\",0.1,,2)",
            "75.2777777777778",
        ),
        (
            "=ACCRINTM(\"12/14/2007\",\"05/01/2009\",0.1,1000,0)",
            "138.055555555556",
        ),
        (
            &format!("=BONDDURATION({bond},0.05,0.05284,4,1)"),
            "5.02084875998691",
        ),
        (
            &format!("=BONDMDURATION({bond},0.05,0.05284,4,1)"),
            "4.95538808340513",
        ),
        (&format!("=COUPDAYBS({bond},4,1)"), "2"),
        (&format!("=COUPDAYS({bond},4,1)"), "91"),
        (&format!("=COUPDAYSNC({bond},4,1)"), "89"),
        (&format!("=COUPNUM({bond},4,1)"), "23"),
        (&format!("=COUPNUM({bond},3,1)"), "#NUM!"),
        (&format!("=ROUND(DISC({other},67.14,100,0),4)"), "0.0533"),
        (
            &format!("=INTRATE({other},685,1000,0)"),
            "0.0746045269290106",
        ),
        (
            &format!("=PRICE({other},0.065,0.0525,100,2,0)"),
            "106.501107821594",
        ),
        (
            &format!("=PRICEDISC({other},0.0525,100,0)"),
            "67.6395833333333",
        ),
        (
            &format!("=PRICEMAT({other},\"12/14/2008\",0.065,0.0525,0)"),
            "105.216355782734",
        ),
        (
            "=RECEIVED(\"12/14/2008\",\"06/30/2015\",1000,0.065,0)",
            "1740.30745431693",
        ),
        (
            &format!("=YIELD({other},0.065,106.50,100,2,0)"),
            "0.0525020473181683",
        ),
        (
            &format!("=YIELDDISC({other},65.98,100,0)"),
            "0.0836502410155835",
        ),
        (
            &format!("=YIELDDISC({other},65.98,100,1)"),
            "0.083639092604964",
        ),
        (
            &format!("=ROUND(YIELDMAT({other},\"12/14/2008\",0.065,99.002,0),5)"),
            "0.06565",
        ),
    ]);
}

#[test]
fn t106_distributions() {
    Sheet::new(&[]).check(&[
        ("=BETADIST(0.5,1,2,0.3,2)", "0.221453287197232"),
        ("=BETADIST(1,1,2,0,1)", "1"),
        ("=BETADIST(0.1,2,2,0,2)", "0.00725"),
        ("=BETAINV(0.5,1,2,0.3,2)", "0.797918471982869"),
        ("=BETAINV(0.99,1,2,0,1)", "0.9"),
        ("=BETAINV(0.1,2,2,0,2)", "0.391600211318183"),
        ("=BINOMDIST(3,98,0.04,1)", "0.445507210083272"),
        ("=BINOMDIST(3,98,0.04,0)", "0.201402522366024"),
        ("=CHIDIST(5,2)", "0.0820849986238988"),
        ("=CHIDIST(10,10)", "0.440493285065212"),
        ("=CHIDIST(5,1)", "0.0253473186774683"),
        ("=CHIINV(0.5,2)", "1.38629436111989"),
        ("=CHIINV(0.1,10)", "15.9871791721053"),
        ("=CHIINV(0.5,1)", "0.454936423119572"),
        ("=CONFIDENCE(0.05,1,10)", "0.619795032304561"),
        ("=CONFIDENCE(0.1,1,10)", "0.520148387875558"),
        ("=CONFIDENCE(0.05,1,40)", "0.309897516152281"),
        ("=CRITBINOM(97,0.05,0.05)", "2"),
        ("=CRITBINOM(97,0.25,0.1)", "19"),
        ("=CRITBINOM(97,0.25,0.05)", "17"),
        ("=EXPONDIST(4,2,1)", "0.999664537372097"),
        ("=EXPONDIST(4,2,0)", "0.000670925255805024"),
        ("=FDIST(0.77,1,2)", "0.472763488223567"),
        ("=FDIST(0.77,1,1)", "0.541479597634413"),
        ("=FDIST(0.77,2,1)", "0.627455805138159"),
        ("=FINV(0.77,1,2)", "0.111709428782599"),
        ("=FINV(0.77,1,1)", "0.142784612191674"),
        ("=FINV(0.77,2,1)", "0.34331253162422"),
        ("=GAMMA(5)", "24"),
        ("=GAMMA(-1)", "#NUM!"),
        ("=GAMMADIST(0.8,1,2,1)", "0.329679953964361"),
        ("=GAMMADIST(0.8,1,2,0)", "0.33516002301782"),
        ("=GAMMAINV(0.8,1,2)", "3.2188758248682"),
        ("=GAMMAINV(0.8,2,1)", "2.99430834700212"),
        ("=GAMMALN(0.92)", "0.051658003497744"),
        ("=GAMMALN(0.29)", "1.13144836880416"),
        ("=LOGINV(0.78,1.7,2.2)", "29.9289150377259"),
        ("=LOGNORMDIST(0.78,1.7,2.2)", "0.187899237956868"),
        ("=NEGBINOMDIST(3,68,0.95)", "0.20913174716192"),
        ("=NORMDIST(22,15,2.5,1)", "0.997444869669572"),
        ("=NORMDIST(22,15,2.5,0)", "0.00316618063319199"),
        ("=NORMINV(0.89,15,2.5)", "18.0663203000915"),
        ("=NORMSDIST(4.3)", "0.999991460094529"),
        ("=NORMSINV(0.89)", "1.22652812003661"),
        ("=PHI(0)", "0.398942280401433"),
        ("=POISSON(8,10,FALSE)", "0.11259903214902"),
        ("=POISSON(8,10,TRUE)", "0.332819678750719"),
        ("=TDIST(4,2,1)", "0.0285954792089682"),
        ("=TDIST(4,2,2)", "0.0571909584179364"),
        ("=TINV(0.88,2)", "0.170940864689457"),
        ("=WEIBULL(1.5,0.5,2,1)", "0.579379973945885"),
        ("=WEIBULL(1.5,0.5,2,0)", "0.121422542634445"),
    ]);
}

#[test]
fn t106_statistics_of_sets() {
    let sheet = Sheet::new(&[
        &[
            "4.50", "64", "57", "5", "58", "12", "0.17", "15", "9", "12", "4.5",
        ],
        &[
            "4.20", "65", "75", "6", "84", "13", "0.32", "56", "35", "10.2", "3.83",
        ],
        &[
            "3.91", "65", "66", "9", "82", "14", "0.15", "11", "23", "4.92", "1.85",
        ],
        &[
            "3.22", "66", "98", "3", "78", "15", "0.19", "10", "23", "4.82", "1.81",
        ],
        &[
            "3.09", "66", "92", "7", "n/a", "16", "0.17", "8", "10", "4.21", "1.58",
        ],
        &["3.15", "66", "80", "11", "81"],
        &["2.98", "68", "", "8", "93"],
        &["2.56", "70", "", "2", ""],
        &["2.60", "70", "", "14", ""],
        &["2.20", "72", "", "", ""],
    ]);
    sheet.check(&[
        ("=AVEDEV(2,2,2,4,4,4)", "1"),
        ("=AVEDEV(2,2,2,2,3,3,3,3,4,4,4,4)", "0.666666666666667"),
        ("=AVEDEV(\"3d\",\"6d\",\"4d\",\"7d\")", "1.5 d"),
        (
            "=ROUND(DUR2MINUTES(AVEDEV(\"12/1/2010\",\"12/31/2011\",\"9/30/2013\")),6)",
            "535360",
        ),
        ("=AVEDEV(\"3d\",2)", "#VALUE!"),
        ("=CORREL(A1:A10,B1:B10)", "-0.907629573252938"),
        ("=PEARSON(A1:A10,B1:B10)", "-0.907629573252938"),
        ("=ROUND(RSQ(A1:A10,B1:B10),10)", "0.8237914422"),
        ("=COVAR(A1:A10,B1:B10)", "-1.6202"),
        ("=SLOPE(B1:B10,A1:A10)", "-3.23374495288702"),
        ("=ROUND(INTERCEPT(B1:B10,A1:A10),0)", "78"),
        ("=ROUND(FORECAST(4.5,B1:B10,A1:A10),6)", "63.128715"),
        ("=CHITEST(H1:I5,J1:K5)/1.3382569E-218<1.00001", "TRUE"),
        ("=CHITEST(H1:I5,J1:K5)/1.3382569E-218>0.99999", "TRUE"),
        ("=DEVSQ(1,7,19,8,3,9)", "196.833333333333"),
        ("=FISHERINV(FISHER(0.75))", "0.75"),
        ("=FISHER(1)", "#NUM!"),
        ("=GEOMEAN(5,7,3,2,6,22)", "5.50130264578853"),
        ("=HARMEAN(1,2,8)", "1.84615384615385"),
        ("=HARMEAN(1,0)", "#NUM!"),
        ("=PERCENTILE(D1:D9,0.5)", "7"),
        ("=PERCENTILE(D1:D9,0.9)", "11.6"),
        ("=PERCENTILE(D1:D9,1.1)", "#NUM!"),
        ("=PERCENTRANK(D1:D9,10)", "0.813"),
        ("=PERCENTRANK(D1:D9,14)", "1"),
        ("=PERCENTRANK(D1:D9,15)", "#N/A"),
        ("=PERMUT(25,5)", "6375600"),
        ("=PERMUT(10,3)", "720"),
        ("=PERMUTATIONA(3,2)", "9"),
        ("=PROB(F1:F5,G1:G5,15,16)", "0.36"),
        ("=PROB(F1:F5,G1:G5,14)", "0.15"),
        ("=PROB(F1:F5,H1:H5,14)", "#NUM!"),
        ("=QUARTILE(D1:D9,0)", "2"),
        ("=QUARTILE(D1:D9,1)", "5"),
        ("=QUARTILE(D1:D9,2)", "7"),
        ("=QUARTILE(D1:D9,3)", "9"),
        ("=QUARTILE(D1:D9,4)", "14"),
        ("=QUARTILE(D1:D9,5)", "#NUM!"),
        ("=STANDARDIZE(6,15,2.1)", "-4.28571428571429"),
        ("=STDEVA(E1:E7)", "31.8067078879073"),
        ("=STDEVPA(E1:E7)", "29.4472894702188"),
        ("=VARA(E1:E7)", "1011.66666666667"),
        ("=VARPA(E1:E7)", "867.142857142857"),
        ("=ZTEST(C1:C6,70,9)", "0.0147281928162857"),
        ("=ROUND(ZTEST(C1:C6,70),6)", "0.102384"),
    ]);
}

#[test]
fn t106_the_test_of_student() {
    let sheet = Sheet::new(&[
        &["57", "75", "66", "98", "92", "80"],
        &["87", "65", "45", "95", "88", "79"],
    ]);
    sheet.check(&[
        ("=TTEST(A1:F1,A2:F2,1,1)", "0.418946725989974"),
        ("=TTEST(A1:F1,A2:F2,2,1)", "0.837893451979947"),
        ("=TTEST(A1:F1,A2:F2,1,2)", "0.440983897602811"),
        ("=TTEST(A1:F1,A2:F2,2,2)", "0.881967795205622"),
        ("=TTEST(A1:F1,A2:F2,1,3)", "0.441031763311189"),
        ("=TTEST(A1:F1,A2:F2,1,4)", "#NUM!"),
    ]);
}

#[test]
fn t106_statistics_with_several_conditions() {
    let sheet = Sheet::new(&[
        &["35", "M", "M", "71000", "45", "marina@example.com"],
        &["27", "F", "M", "81000", "41", "Aaron"],
        &["42", "M", "M", "86000", "29", "michael@example.com"],
        &["51", "M", "S", "66000", "64", "katrina@example.com"],
        &["28", "M", "S", "52000", "12", "Sarah"],
        &["49", "F", "S", "62000"],
        &["63", "F", "M", "89000"],
        &["22", "M", "M", "34000"],
        &["29", "F", "S", "42000"],
        &["35", "F", "M", "56000"],
        &["33", "M", "S", "62000"],
        &["61", "M", "M", "91000"],
    ]);
    let email = "REGEX(\"([A-Z0-9a-z._%+-]+)@([A-Za-z0-9.-]+\\.[A-Za-z]{2,4})\")";
    let mail = format!("F1:F5,{email},E1:E5,\">10\"");
    let men = "A1:A12,\"<40\",B1:B12,\"=M\"";
    sheet.check(&[
        (&format!("=AVERAGEIFS(D1:D12,{men})"), "54750"),
        (&format!("=AVERAGEIFS(D1:D12,{men},C1:C12,\"=S\")"), "57000"),
        (&format!("=AVERAGEIFS(D1:D12,{men},C1:C12,\"=M\")"), "52500"),
        (
            "=AVERAGEIFS(D1:D12,A1:A12,\"≥40\",B1:B12,\"=M\",C1:C12,\"=M\")",
            "88500",
        ),
        (
            "=ROUND(AVERAGEIFS(D1:D12,A1:A12,\"<40\",B1:B12,\"=F\"),0)",
            "59667",
        ),
        ("=AVERAGEIFS(D1:D12,A1:A12,\"<>35\",C1:C12,\"=S\")", "56800"),
        ("=AVERAGEIFS(D1:D12,A1:A12,\">90\")", "#DIV/0!"),
        (&format!("=AVERAGEIFS(E1:E5,{mail})"), "46"),
        (&format!("=COUNTIFS({men})"), "4"),
        ("=COUNTIFS(A1:A12,\"≠35\",B1:B12,\"=M\")", "6"),
        (&format!("=COUNTIFS({men},C1:C12,\"=S\")"), "2"),
        ("=COUNTIFS(A1:A12,\"<40\",B1:B12,\"=F\")", "3"),
        (&format!("=COUNTIFS({mail})"), "3"),
        ("=MAXIFS(D1:D12,B1:B12,\"F\")", "89000"),
        (&format!("=MAXIFS(E1:E5,{mail})"), "64"),
        ("=MINIFS(D1:D12,B1:B12,\"F\")", "42000"),
        (&format!("=MINIFS(E1:E5,{mail})"), "29"),
        ("=MAXIFS(D1:D12,A1:A12,\">90\")", "0"),
        ("=MAXIFS(D1:D12,A1:A11,\">90\")", "#VALUE!"),
    ]);
}

#[test]
fn t106_first_functions_of_dates_and_logic() {
    let sheet = Sheet::new(&[
        &["2014", "4/6/1988", "", "75", "5"],
        &["11", "10/30/2006", "Hello", "", "0"],
        &["10", "marina@example.com", "TRUE", "", ""],
    ]);
    sheet.check(&[
        ("=DATE(A1,A2,A3)", "2014-11-10"),
        ("=DATE(A1,A3,A2)", "2014-10-11"),
        ("=TIME(12,0,0)-TIME(0,0,0)", "0.5 d"),
        ("=HOUR(TIME(16,45,30))", "16"),
        ("=MINUTE(TIME(16,45,30))", "45"),
        ("=SECOND(TIME(16,45,30))", "30"),
        ("=HOUR(TIME(0,900,0))", "15"),
        ("=HOUR(TIME(60,0,0))", "12"),
        ("=HOUR(TIME(4.25,0,0))", "4"),
        ("=MINUTE(TIME(4.25,0,0))", "0"),
        ("=TODAY()", "2026-12-25"),
        ("=YEAR(\"4/6/88 11:59:22pm\")", "1988"),
        ("=YEAR(NOW())", "2026"),
        ("=MONTH(\"April 6, 1988 11:59:22pm\")", "4"),
        ("=DAY(\"4/6/88 11:59:22pm\")", "6"),
        ("=DAY(\"5/12/2009\")", "12"),
        ("=HOUR(\"4/6/88 11:59:22pm\")", "23"),
        ("=MINUTE(\"4/6/88 11:59:22pm\")", "59"),
        ("=SECOND(\"4/6/88 11:59:22pm\")", "22"),
        ("=WEEKDAY(\"Apr 6, 1988\",1)", "4"),
        ("=WEEKDAY(\"Apr 6, 1988\")", "4"),
        ("=WEEKDAY(\"Apr 6, 1988\",2)", "3"),
        ("=WEEKDAY(\"Apr 6, 1988\",3)", "2"),
        ("=WEEKDAY(\"Apr 6, 1988\",4)", "#NUM!"),
        ("=DAYS360(\"12/20/2008\",\"3/31/2009\")", "101 d"),
        ("=DAYS360(\"2/27/2008\",\"3/31/2009\",0)", "394 d"),
        ("=DAYS360(\"2/27/2008\",\"3/31/2009\",1)", "393 d"),
        ("=DATEDIF(B1,B2,\"D\")", "6781"),
        ("=DATEDIF(B1,B2,\"M\")", "222"),
        ("=DATEDIF(B1,B2,\"Y\")", "18"),
        ("=DATEDIF(B1,B2,\"MD\")", "24"),
        ("=DATEDIF(B1,B2,\"YM\")", "6"),
        ("=DATEDIF(B1,B2,\"YD\")", "207"),
        ("=DATEDIF(\"12/30/2020\",\"1/2/2022\",\"YD\")", "3"),
        ("=EDATE(\"1/15/2000\",1)", "2000-02-15"),
        ("=EDATE(\"1/15/2000\",-24)", "1998-01-15"),
        ("=EDATE(\"1/31/2000\",1)", "2000-02-29"),
        ("=EDATE(\"1/15/2000\",1E300)", "#NUM!"),
        ("=IF(E1>=0,\"Nonnegative\",\"Negative\")", "\"Nonnegative\""),
        ("=IF(E2<>0,\"Nonzero\",\"Zero\")", "\"Zero\""),
        ("=IF(TRUE,,5)", "0"),
        ("=IF(FALSE,5,)", "0"),
        ("=IF(FALSE,5)", "FALSE"),
        (
            "=IF(B3=REGEX(\"([A-Z0-9a-z._%+-]+)@([A-Za-z0-9.-]+\\.[A-Za-z]{2,4})\"),\"Contains e-mail\",\"No e-mail\")",
            "\"Contains e-mail\"",
        ),
        (
            "=IF(IFERROR(OR(ISEVEN(A1+C2),ISODD(A1+C2)),FALSE),\"All numbers\",\"Not all numbers\")",
            "\"Not all numbers\"",
        ),
        ("=IFERROR(E1/E2,0)", "0"),
        ("=IFERROR(E1/E2,)", "0"),
        ("=IF(ISERROR(E1/E2),0,E1/E2)", "0"),
        ("=AND(TRUE,TRUE)", "TRUE"),
        ("=AND(1,0,1,1)", "FALSE"),
        ("=AND(D1>60,D1<=100)", "TRUE"),
        ("=AND(1,TRUE())", "TRUE"),
        ("=OR(5,0,6)", "TRUE"),
        ("=OR(D9,NOT(D9))", "TRUE"),
        ("=NOT(0)", "TRUE"),
        ("=NOT(OR(FALSE,FALSE()))", "TRUE"),
        ("=ISBLANK(C1)", "TRUE"),
        ("=ISBLANK(C2)", "FALSE"),
        ("=ISBLANK(D2:D3)", "FALSE"),
        ("=ISNUMBER(A1)", "TRUE"),
        ("=ISNUMBER(C2)", "FALSE"),
        ("=ISTEXT(C2)", "TRUE"),
        ("=ISTEXT(A1)", "FALSE"),
        ("=ISEVEN(2)", "TRUE"),
        ("=ISEVEN(2.75)", "TRUE"),
        ("=ISEVEN(3)", "FALSE"),
        ("=ISEVEN(TRUE)", "FALSE"),
        ("=ISODD(3)", "TRUE"),
        ("=ISODD(3.75)", "TRUE"),
        ("=ISODD(2)", "FALSE"),
    ]);
}

#[test]
fn t106_first_functions_of_numbers() {
    let sheet = Sheet::new(&[
        &["1", "10", "a", "a", "c"],
        &["2", "20", "b", "c", "b"],
        &["3", "30", "a", "a", "c"],
        &["4", "40", "", "", ""],
        &["5", "50", "1", "5", "9"],
    ]);
    sheet.check(&[
        ("=ABS(5-8)", "3"),
        ("=ABS(0)", "0"),
        ("=ABS(D4)", "0"),
        ("=ABS(\"1/1/2020\"-\"1/3/2020\")", "#VALUE!"),
        ("=ABS(DATE(2020,1,1)-DATE(2020,1,3))", "2 d"),
        ("=ABS(\"-2d\")", "2 d"),
        ("=CEILING(0.25,1)", "1"),
        ("=CEILING(1.25,1)", "2"),
        ("=CEILING(-1.25,-1)", "-2"),
        ("=CEILING(5,2)", "6"),
        ("=CEILING(73,10)", "80"),
        ("=CEILING(7,2.5)", "7.5"),
        ("=CEILING(-1.25,1)", "#NUM!"),
        ("=FLOOR(0.25,1)", "0"),
        ("=FLOOR(1.25,1)", "1"),
        ("=FLOOR(5,2)", "4"),
        ("=FLOOR(73,10)", "70"),
        ("=FLOOR(-0.25,-1)", "0"),
        ("=FLOOR(9,2.5)", "7.5"),
        ("=EVEN(1)", "2"),
        ("=EVEN(2)", "2"),
        ("=EVEN(2.5)", "4"),
        ("=EVEN(-2.5)", "-4"),
        ("=EVEN(0)", "0"),
        ("=ODD(1)", "1"),
        ("=ODD(2)", "3"),
        ("=ODD(2.5)", "3"),
        ("=ODD(-2.5)", "-3"),
        ("=ODD(0)", "1"),
        ("=EXP(1)", "2.71828182845905"),
        ("=FACT(5)", "120"),
        ("=FACT(0)", "1"),
        ("=FACT(4.5)", "24"),
        ("=FACT(-1)", "#NUM!"),
        ("=INT(1.49)", "1"),
        ("=INT(1.73456)", "1"),
        ("=INT(-2.2)", "-3"),
        ("=LN(2.71828)", "0.999999327347282"),
        ("=LOG(8,2)=3", "TRUE"),
        ("=LOG(100)=2", "TRUE"),
        ("=LOG(5.0625,1.5)", "4"),
        ("=LOG(5,1)", "#DIV/0!"),
        ("=LOG10(1000)", "3"),
        ("=MOD(6,3)", "0"),
        ("=MOD(8,3)", "2"),
        ("=MOD(-8,3)", "1"),
        ("=MOD(4.5,2)", "0.5"),
        ("=MOD(7,0.75)", "0.25"),
        ("=MOD(7,0)", "#DIV/0!"),
        ("=PI()", "3.14159265358979"),
        ("=POWER(2,10)", "1024"),
        ("=POWER(0.5,3)", "0.125"),
        ("=POWER(100,0.5)", "10"),
        ("=PRODUCT(2,4)", "8"),
        ("=PRODUCT(0.5,5,4,5)", "50"),
        ("=QUOTIENT(5.99,2)", "2"),
        ("=QUOTIENT(-5,2)", "-2"),
        ("=QUOTIENT(-6,-2)", "3"),
        ("=QUOTIENT(5,6)", "0"),
        ("=ROUND(1.49,0)", "1"),
        ("=ROUND(1.50,0)", "2"),
        ("=ROUND(1.23456,3)", "1.235"),
        ("=ROUND(1111.222,-2)", "1100"),
        ("=ROUND(-2.2,0)", "-2"),
        ("=ROUND(-2.8,0)", "-3"),
        ("=ROUNDDOWN(1.50,0)", "1"),
        ("=ROUNDDOWN(1.23456,3)", "1.234"),
        ("=ROUNDDOWN(1111.222,-2)", "1100"),
        ("=ROUNDDOWN(-2.8,0)", "-2"),
        ("=ROUNDUP(1.49,0)", "2"),
        ("=ROUNDUP(1.23456,3)", "1.235"),
        ("=ROUNDUP(1111.222,-2)", "1200"),
        ("=ROUNDUP(-2.2,0)", "-3"),
        ("=SIGN(2)", "1"),
        ("=SIGN(0)", "0"),
        ("=SIGN(-2)", "-1"),
        ("=SQRT(16)", "4"),
        ("=SQRT(12.25)", "3.5"),
        ("=TRUNC(1.23456,3)", "1.234"),
        ("=TRUNC(-2.8)", "-2"),
        ("=SUM(A1:B4,100)", "210"),
        ("=SUM(\"2d\",\"12h\")", "2.5 d"),
        ("=SUM(DATE(2020,1,1),1,\"2d\")", "2020-01-04"),
        ("=SUM(DATE(2020,1,1),DATE(2020,1,2))", "#VALUE!"),
        ("=SUM(1,\"2d\")", "#VALUE!"),
        ("=SUMIF(A1:A5,\"<5\")", "10"),
        ("=SUMIF(A1:A5,\"<>4\")", "11"),
        ("=SUMIF(A1:A5,\"≠4\")", "11"),
        ("=SUMIF(A1:A5,\"<5\",B1:B5)", "100"),
        ("=SUMIF(D1:E3,\"=c\",A3:B5)", "84"),
        ("=SUMIF(A1:D5,1)", "2"),
        ("=SUMIF(A1:D5,SUM(1))", "2"),
        ("=SUMPRODUCT(A1:A4,B1:B4)", "300"),
        ("=SUMPRODUCT(A1:A4)", "10"),
        ("=SUMSQ(3,4)", "25"),
        ("=SUMSQ(A1:A4)", "30"),
        ("=SIN(1)", "0.841470984807897"),
        ("=SIN(RADIANS(30))", "0.5"),
        ("=COS(1)", "0.54030230586814"),
        ("=COS(PI())", "-1"),
        ("=TAN(1)", "1.5574077246549"),
        ("=TAN(3*PI()/4)", "-1"),
        ("=ATAN(1)", "0.785398163397448"),
        ("=DEGREES(ATAN(1))", "45"),
        ("=DEGREES(1)", "57.2957795130823"),
        ("=RADIANS(90)", "1.5707963267949"),
    ]);
}

#[test]
fn t106_first_functions_of_statistics() {
    let sheet = Sheet::new(&[
        &["30", "75", "92", "86", "51", "100", "200", "300", "400"],
        &[
            "83", "100", "92", "68", "70", "lorem", "ipsum", "dolor", "sit",
        ],
        &["77", "91", "86", "85", "83", "100", "200", "300", "sit"],
        &[
            "77", "90", "83", "75", "80", "TRUE", "TRUE", "FALSE", "FALSE",
        ],
        &["", "", "", "", "", "", "200", "", "400"],
        &["-1", "-10", "hello", "1", "TRUE", "10", "hello", "", ""],
    ]);
    sheet.check(&[
        ("=AVERAGE(4,4,4,6,6,6)", "5"),
        ("=AVERAGE(\"3d\",\"6d\",\"4d\",\"7d\")", "5 d"),
        (
            "=AVERAGE(\"12/1/2010\",\"12/31/2011\",\"9/30/2013\")",
            "2012-03-21",
        ),
        (
            "=HOUR(AVERAGE(\"12/1/2010\",\"12/31/2011\",\"9/30/2013\"))",
            "8",
        ),
        ("=AVERAGE(\"12/1/2010\",\"3d\")", "#VALUE!"),
        ("=AVERAGE(F2:I2)", "#DIV/0!"),
        ("=AVERAGEA(D6:G6)", "3"),
        ("=AVERAGEA(F4:I4)", "0.5"),
        ("=AVERAGEA(\"12/31/2010\",\"3d\")", "#VALUE!"),
        ("=COUNT(F1:I1)", "4"),
        ("=COUNT(F2:I2)", "0"),
        ("=COUNT(F3:I3)", "3"),
        ("=COUNT(F4:I4)", "0"),
        ("=COUNT(F5:I5)", "2"),
        ("=COUNT(2,3,F5:I5,SUM(F1:I1),\"A\",\"b\")", "5"),
        ("=COUNTA(F2:I2)", "4"),
        ("=COUNTA(F4:I4)", "4"),
        ("=COUNTA(F5:I5)", "2"),
        ("=COUNTA(2,3,F5:I5,SUM(F1:I1),\"A\",\"b\")", "7"),
        ("=COUNTBLANK(F1:I1)", "0"),
        ("=COUNTBLANK(F5:I5)", "2"),
        ("=COUNTBLANK(F1:I1,F5:I5)", "#VALUE!"),
        ("=COUNTIF(F1:I1,\">0\")", "4"),
        ("=COUNTIF(F1:I1,\"<>100\")", "3"),
        ("=COUNTIF(F3:I3,\">=100\")", "3"),
        ("=COUNTIF(F1:I5,\"=ipsum\")", "1"),
        ("=COUNTIF(F1:I5,\"=*t\")", "2"),
        ("=LARGE(A1:E4,1)", "100"),
        ("=LARGE(A1:E4,3)", "92"),
        ("=LARGE(A1:E4,6)", "86"),
        ("=LARGE(A1:E4,21)", "#NUM!"),
        ("=SMALL(A1:E4,1)", "30"),
        ("=SMALL(A1:E4,2)", "51"),
        ("=SMALL(A1:E4,6)", "75"),
        ("=MAX(5,5,5,5,6)", "6"),
        ("=MAX(DATE(2020,1,1),DATE(2021,1,1))", "2021-01-01"),
        ("=MAX(DATE(2020,1,1),1)", "#VALUE!"),
        ("=MAX(\"a\")", "#VALUE!"),
        ("=MAX(F2:I2)", "0"),
        ("=MAXA(1,2,3,4)", "4"),
        ("=MAXA(A6:C6)", "0"),
        ("=MIN(1,2,3,4,5)", "1"),
        ("=MIN(\"2d\",\"3h\")", "0.125 d"),
        ("=MINA(A6:C6)", "-10"),
        ("=MINA(D6,F6:G6)", "0"),
        ("=MEDIAN(1,2,3,4,5)", "3"),
        ("=MEDIAN(1,2,3,4,5,6)", "3.5"),
        ("=MEDIAN(\"1d\",\"4d\")", "2.5 d"),
        ("=MODE(5,5,5,5,6)", "5"),
        ("=MODE(1,2,3,4,5)", "#N/A"),
        ("=MODE(2,2,4,6,6)", "2"),
        ("=MODE(6,6,4,2,2)", "6"),
        ("=RANK(30,A1:E4,1)", "1"),
        ("=RANK(92,A1:E4,0)", "2"),
        ("=RANK(91,A1:E4,0)", "4"),
        ("=RANK(1,A1:E4)", "#N/A"),
        (
            "=STDEV(DATE(2020,1,1),DATE(2020,1,3))",
            "1.4142135623730951 d",
        ),
        ("=STDEVP(5)", "#DIV/0!"),
    ]);
    let tests = Sheet::new(&[
        &["75", "82", "90", "78", "84"],
        &["100", "90", "95", "88", "90"],
        &["40", "80", "78", "90", "85"],
        &["80", "35", "95", "98", "92"],
        &["90", "98", "75", "97", "88"],
    ]);
    tests.check(&[
        ("=STDEV(A1:A5)", "22.8035085019828"),
        ("=STDEV(B1:B5)", "24.5356882927706"),
        ("=STDEV(D1:D5)", "8.07465169527454"),
        ("=STDEV(E1:E5)", "3.3466401061363"),
        ("=VARP(A1:A5)", "416"),
        ("=VARP(B1:B5)", "481.6"),
        ("=STDEVP(B1:B5)", "21.9453867589523"),
        ("=VARP(E1:E5)", "8.96"),
        ("=VAR(E1:E5)", "11.2"),
    ]);
}

#[test]
fn t106_first_functions_of_lookup() {
    let sheet = Sheet::new(&[
        &["0", "A", "lorem", "1", "10", "vel", "40"],
        &["20", "E", "ipsum", "2", "20", "elit", "20"],
        &["40", "I", "dolor", "3", "30", "lorex", "30"],
        &["60", "O", "sit", "4", "40", "felis", "50"],
        &["80", "U", "amet", "5", "50", "facit", "10"],
        &["45", "marina@cavanna.com", "", "", "", "", ""],
        &["41", "Aaron", "", "", "", "", ""],
        &["29", "michael@cavanna.com", "", "", "", "", ""],
    ]);
    sheet.check(&[
        (
            "=CHOOSE(4,\"Monday\",\"Tuesday\",\"Wednesday\",\"Thursday\")",
            "\"Thursday\"",
        ),
        ("=CHOOSE(3,\"1st\",\"second\",7,\"last\")", "7"),
        ("=CHOOSE(1,,2)", "0"),
        ("=CHOOSE(0,1,2)", "#VALUE!"),
        ("=INDEX(A1:D5,2,3)", "\"ipsum\""),
        ("=INDEX(A1:D5,6,1)", "#REF!"),
        ("=MATCH(40,E1:E5)", "4"),
        ("=MATCH(40,G1:G5)", "1"),
        ("=MATCH(35,G1:G5,1)", "3"),
        ("=MATCH(35,G1:G5,-1)", "1"),
        ("=MATCH(35,G1:G5,0)", "#N/A"),
        ("=MATCH(\"vel\",F1:F5)", "1"),
        ("=MATCH(\"*x\",F1:F5,0)", "3"),
        ("=MATCH(\"vel\",F1:G5)", "#VALUE!"),
        ("=MATCH(REGEX(\"^f.*\"),F1:F5,0)", "4"),
        ("=VLOOKUP(20,A1:D5,2)", "\"E\""),
        ("=VLOOKUP(39,A1:D5,2)", "\"E\""),
        ("=VLOOKUP(\"M\",B1:D5,2)", "\"dolor\""),
        ("=VLOOKUP(\"C\",B1:D5,2)", "\"lorem\""),
        ("=VLOOKUP(\"blandit\",C1:D5,2)", "5"),
        ("=VLOOKUP(\"C\",B1:D5,3,TRUE)", "1"),
        ("=VLOOKUP(\"C\",B1:D5,3,FALSE)", "#N/A"),
        ("=VLOOKUP(\"C\",B1:D5,4,TRUE)", "#REF!"),
        ("=VLOOKUP(REGEX(\"^a.*\"),C1:D5,2,FALSE)", "5"),
        ("=ROWS(A3:D7)", "5"),
        ("=COLUMNS(B3:D10)", "3"),
        ("=ROW(B7)", "7"),
        ("=ROW()", "1"),
        ("=COLUMN(B7)", "2"),
        ("=COLUMN()", "8"),
        (
            "=SUMIF(B6:B8,REGEX(\"([A-Z0-9a-z._%+-]+)@([A-Za-z0-9.-]+\\.[A-Za-z]{2,4})\"),A6:A8)",
            "74",
        ),
    ]);
    let across = Sheet::new(&[
        &["0", "20", "40", "60", "80"],
        &["A", "E", "I", "O", "U"],
        &["vel", "elit", "dolor", "sit", "amet"],
        &["1", "2", "3", "4", "5"],
    ]);
    across.check(&[
        ("=HLOOKUP(20,A1:E4,2)", "\"E\""),
        ("=HLOOKUP(39,A1:E4,2)", "\"E\""),
        ("=HLOOKUP(\"M\",A2:E4,2)", "\"dolor\""),
        ("=HLOOKUP(\"C\",A2:E3,2)", "\"vel\""),
        ("=HLOOKUP(\"blandit\",A3:E4,2)", "5"),
        ("=HLOOKUP(\"C\",A2:E4,3,TRUE)", "1"),
        ("=HLOOKUP(\"C\",A2:E4,3,FALSE)", "#N/A"),
        ("=HLOOKUP(\"C\",A2:E4,4,TRUE)", "#REF!"),
        ("=HLOOKUP(REGEX(\"^a.*\"),A3:E4,2,FALSE)", "5"),
    ]);
    let mut table: Table<String> = Table::new(12, 5);
    table.set_header_rows(1).unwrap();
    table.set_header_cols(1).unwrap();
    table.set_footer_rows(2).unwrap();
    let us = Locale::en_us();
    for (row, formula) in [
        (2, "=ROWS(A1:D5,1)"),
        (3, "=ROWS(A1:D12,1)"),
        (4, "=COLUMNS(A1:D10,1)"),
        (5, "=COLUMNS(A1:D10,0)"),
        (6, "=ROW()"),
    ] {
        table.type_text(row, 4, formula, &us);
    }
    let values = table.values(0.0, &us);
    let given: Vec<_> = (2..7).map(|r| values.get(r, 4).clone()).collect();
    assert_eq!(given, [4.0, 9.0, 3.0, 4.0, 7.0].map(Value::Number));
}

#[test]
fn t106_first_functions_of_text() {
    let sheet = Sheet::new(&[&["Lorem", "Ipsum", "1234.5"]]);
    let email = "REGEX(\"([A-Z0-9a-z._%+-]+)@([A-Za-z0-9.-]+\\.[A-Za-z]{2,4})\")";
    let start = format!("=FIND({email},\"Where does marina@example.com start?\")");
    let search = start.replace("FIND", "SEARCH");
    sheet.check(&[
        ("=CHAR(98.6)", "\"b\""),
        ("=CHAR(97)", "\"a\""),
        ("=CHAR(7)", "#VALUE!"),
        ("=CHAR(130)", "#VALUE!"),
        ("=CHAR(70000)", "#VALUE!"),
        ("=CODE(\"abc\")", "97"),
        ("=CODE(\"三二一\")", "19977"),
        (
            "=CLEAN(\"a b\"&CHAR(9)&\"c\"&CHAR(160)&\"d\")",
            "\"a bc\u{a0}d\"",
        ),
        ("=CONCATENATE(B1,\", \",A1)", "\"Ipsum, Lorem\""),
        ("=CONCATENATE(60,60)", "\"6060\""),
        ("=EXACT(\"toledo\",\"toledo\")", "TRUE"),
        ("=EXACT(\"Toledo\",\"toledo\")", "FALSE"),
        ("=FIND(\"e\",\"where on earth\")", "3"),
        ("=FIND(\"e\",\"where on earth\",8)", "10"),
        (&start, "12"),
        (&search, "12"),
        ("=SEARCH(\"ra\",\"abracadabra\")", "3"),
        ("=SEARCH(\"RA\",\"abracadabra\",5)", "10"),
        ("=SEARCH(\"*lock\",\"capslock\")", "1"),
        ("=SEARCH(\"*lok\",\"capslock\")", "#VALUE!"),
        ("=SEARCH(\"?lock\",\"capslock\")", "4"),
        ("=SEARCH(\"l*k\",\"capslock\")", "5"),
        ("=SEARCH(\"~?\",\"Capslock on? No.\")", "12"),
        ("=SEARCH(\"t\",\"İstanbul\")", "3"),
        ("=FIXED(6789.123,2)", "\"6,789.12\""),
        ("=FIXED(6789.123,1,1)", "\"6789.1\""),
        ("=FIXED(6789.123,-2)", "\"6,800\""),
        ("=FIXED(12.4,0)", "\"12\""),
        ("=FIXED(12.5,0)", "\"13\""),
        ("=FIXED(4,-1)", "\"0\""),
        ("=FIXED(5,-1)", "\"10\""),
        ("=LEFT(\"one two three\",2)", "\"on\""),
        ("=LEFT(\"abc\")", "\"a\""),
        ("=LEFT(60,1)", "\"6\""),
        ("=RIGHT(\"one two three\",2)", "\"ee\""),
        ("=RIGHT(606,2)", "\"06\""),
        ("=MID(\"lorem ipsum dolor sit amet\",7,5)", "\"ipsum\""),
        ("=MID(\"shorten\",5,20)", "\"ten\""),
        ("=LEN(\" abc  def \")", "10"),
        // An e with its accent apart is one character, as a flag is.
        ("=LEN(\"cafe\u{301} 🇧🇷\")", "6"),
        ("=LEFT(\"e\u{301}a\")", "\"e\u{301}\""),
        ("=FIND(\"a\",\"e\u{301}a\")", "2"),
        ("=REPLACE(\"e\u{301}a\",1,1,\"o\")", "\"oa\""),
        ("=LOWER(\"MiXeD\")", "\"mixed\""),
        ("=UPPER(\"a b c\")", "\"A B C\""),
        ("=UPPER(60)", "\"60\""),
        ("=PROPER(\"lorem’s ip-sum\")", "\"Lorem’s Ip-Sum\""),
        ("=PROPER(\"1a23 b456\")", "\"1A23 B456\""),
        ("=REPT(\"ha\",3)", "\"hahaha\""),
        ("=REPT(5,3)", "\"555\""),
        (
            "=SUBSTITUTE(\"a b c d e f\",\"b\",\"B\")",
            "\"a B c d e f\"",
        ),
        (
            "=SUBSTITUTE(\"a a b b b c\",\"a\",\"A\",2)",
            "\"a A b b b c\"",
        ),
        ("=SUBSTITUTE(\"aaabbccc\",\"bc\",\"BC\",2)", "\"aaabbccc\""),
        ("=SUBSTITUTE(60606,6,3)", "\"30303\""),
        (
            "=TRIM(\"  spaces   spaces spaces  \")",
            "\"spaces spaces spaces\"",
        ),
        ("=VALUE(\"$100.50\")", "100.5"),
        ("=VALUE(\"75%\")", "0.75"),
        ("=VALUE(\"1 3/4\")", "1.75"),
        ("=VALUE(\"3E+08\")", "300000000"),
        ("=VALUE(RIGHT(\"The year 1953\",2))", "53"),
        ("=VALUE(\"some\")", "#VALUE!"),
        ("=SWITCH(\"abc\",REGEX(\"^x\"),1,REGEX(\"c$\"),2,3)", "2"),
    ]);
}

#[test]
fn t106_first_functions_of_money_and_conditions() {
    let sheet = Sheet::new(&[
        &["35", "M", "M", "71000"],
        &["27", "F", "M", "81000"],
        &["42", "M", "M", "86000"],
        &["51", "M", "S", "66000"],
        &["28", "M", "S", "52000"],
        &["49", "F", "S", "62000"],
        &["63", "F", "M", "89000"],
        &["22", "M", "M", "34000"],
        &["29", "F", "S", "42000"],
        &["35", "F", "M", "56000"],
        &["33", "M", "S", "62000"],
        &["61", "M", "M", "91000"],
    ]);
    sheet.check(&[
        ("=ROUND(AVERAGEIF(A1:A12,\"<40\",D1:D12),0)", "56857"),
        ("=AVERAGEIF(B1:B12,\"=F\",D1:D12)", "66000"),
        ("=AVERAGEIF(C1:C12,\"S\",D1:D12)", "56800"),
        ("=AVERAGEIF(A1:A12,\">=40\",D1:D12)", "78800"),
        ("=AVERAGEIF(C1:C12,\"<>M\",D1:D12)", "56800"),
        ("=ROUND(FV(0.045/12,15*12,-200,-50000,1),2)", "149553"),
        ("=ROUND(FV(0.0525,14,0,-50000,0),2)", "102348.03"),
        (
            "=ROUND(NPV(0.10,-25000,-10000,0,10000,30000,100000),2)",
            "50913.43",
        ),
        ("=ROUND(PV(0.045/12,15*12,-200,150000,1),2)", "-50227.88"),
        ("=ROUND(PV(0.0525/12,14*12,0,100000,0),2)", "-48027.48"),
        ("=ROUND(PMT(0.06/12,10*12,200000,-100000,0),2)", "-1610.21"),
        ("=ROUND(PMT(0.06/12,20*12,200000,0,0),2)", "-1432.86"),
    ]);
}

/// What a file writes as the arguments of a function reaches it: no value
/// stops the app, however large, and none holds it.
#[test]
fn t106_no_argument_stops_a_function() {
    let us = Locale::en_us();
    let values = [
        "0",
        "-1",
        "1",
        "2",
        "1E300",
        "1.7E308",
        "-1E300",
        "1E15",
        "1E9",
        "50000",
        "0.5",
        "1E-300",
        "\"x\"",
        "\"2d\"",
        "DATE(2020,1,1)",
        "DATE(9999,1,1)",
        "A1:B40",
        "B1:B40",
        "A1",
        "B1",
        "TRUE",
        "",
        "\"<5\"",
        "REGEX(\"(a*)*b\")",
        "5",
        "100",
        "0.05",
        "A41:A80",
        "1/0",
        "{1,2;3,4}",
        "SEQUENCE(40,3)",
        "(A1:A3,B2:B9)",
        "LAMBDA(x,x*2)",
        "LAMBDA(x,y,HSTACK(x,y))",
        "LAMBDA(x,y,z,x+y+z)",
    ];
    // The same numbers by chance at each run.
    let mut seed = 12_345_u64;
    let mut chance = |below: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        ((seed >> 33) as usize) % below
    };
    let mut table: Table<String> = Table::new(80, 3);
    table.set_header_rows(0).unwrap();
    for r in 0..80 {
        table.type_text(r, 0, &(r * 7 % 13).to_string(), &us);
        table.type_text(r, 1, &(1.5 * f64::from(r) - 20.0).to_string(), &us);
    }
    for f in FUNCTIONS.iter() {
        for _ in 0..200 {
            let arguments = (0..chance(8)).map(|_| values[chance(values.len())]);
            let arguments: Vec<&str> = arguments.collect();
            let formula = format!("={}({})", f.name, arguments.join(","));
            let mut table = table.clone();
            table.type_text(0, 2, &formula, &us);
            let started = std::time::Instant::now();
            let _ = table.values(46_000.5, &us);
            assert!(started.elapsed().as_secs() < 5, "{formula}");
        }
    }
}

/// A short formula may ask for more work than would ever end: it gives an
/// error in place of an answer, and the table goes on.
#[test]
fn t106_long_texts_and_lists_do_not_hold_the_table() {
    let us = Locale::en_us();
    let mut table: Table<String> = Table::new(10_000, 5);
    table.set_header_rows(0).unwrap();
    for r in 0..10_000 {
        table.type_text(r, 0, &r.to_string(), &us);
    }
    table.type_text(0, 1, "=REPT(\"a\",32000)", &us);
    table.type_text(1, 1, "=REPT(\"$0\",16000)", &us);
    let refused = Value::Error(ErrorKind::Value);
    for (formula, wanted) in [
        // Each letter is looked at again from each of those before it.
        ("COUNTMATCHES($B$1,REGEX(\"(a|aa)++b\"))", Some(&refused)),
        ("COUNTIF($B$1:$B$1,REGEX(\"(?=.*b)a\"))", Some(&refused)),
        ("COUNTMATCHES($B$1,REGEX(\"a(.*b)?\"))", None),
        // The text found, 16,000 times.
        ("SUBSTITUTE($B$1,REGEX(\".*\"),$B$2)", Some(&refused)),
        ("ARRAYTOTEXT($B$1:$B$10000,1)", Some(&refused)),
        // Each week has five days off.
        ("WORKDAY(1,9,$A$1:$A$10000)", None),
        ("GAMMAINV(0.5,6000000,1)", None),
    ] {
        let mut table = table.clone();
        for r in 0..20 {
            table.type_text(r, 4, &format!("={formula}"), &us);
        }
        let started = std::time::Instant::now();
        let values = table.values(46_000.5, &us);
        assert!(started.elapsed().as_secs() < 30, "{formula}");
        if let Some(wanted) = wanted {
            assert_eq!(values.get(0, 4), wanted, "{formula}");
        }
    }
}

/// Numbers and dates in text are those of the document.
#[test]
fn t106_text_of_numbers_goes_by_the_region() {
    let brazil = Locale::pt_br();
    let mut table: Table<String> = Table::new(8, 2);
    table.set_header_rows(0).unwrap();
    table.type_text(0, 0, "1234,5", &brazil);
    let cases = [
        ("=A1&\" m\"", Value::Text("1234,5 m".into())),
        ("=FIXED(A1,1)", Value::Text("1.234,5".into())),
        ("=VALUE(\"1.234,50\")", Value::Number(1234.5)),
        ("=\"2,5\"*2", Value::Number(5.0)),
        ("=MONTH(\"6 de abril de 1988\")", Value::Number(4.0)),
        ("=DAY(\"3/4/1988\")", Value::Number(3.0)),
    ];
    for (row, (formula, _)) in cases.iter().enumerate() {
        table.type_text(row as u32, 1, formula, &brazil);
    }
    let values = table.values(0.0, &brazil);
    for (row, (formula, expected)) in cases.iter().enumerate() {
        assert_eq!(values.get(row as u32, 1), expected, "{formula}");
    }
}
