// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The formats of cells as the data styles of ODF, which LibreOffice
//! writes the values by (T084, B-122-cell-formats AC-11 and AC-12).

use std::sync::Arc;

use desk_filters::write_ods_with_thumbnail;
use desk_model::{Document, Editor, Language, Object, ObjectKind, Table};
use desk_odf as odf;
use desk_odf::DataStyle;
use desk_table::{
    Choice, Choices, Content, CustomFormat, DateStyle, Dial, DurationStyle, DurationUnit, Format,
    FractionPrecision, Negative, Num, TimeStyle,
};

/// Formats with a value for each.
type Cases = Vec<(Format, Content<desk_model::RichText>)>;

fn number(n: f64) -> Content<desk_model::RichText> {
    Content::Number(Num(n))
}

fn custom(pattern: &str) -> Format {
    Format::Custom(CustomFormat {
        name: format!("As {pattern}"),
        pattern: pattern.into(),
    })
}

const NEGATIVES: [Negative; 4] = [
    Negative::Minus,
    Negative::Red,
    Negative::Parentheses,
    Negative::RedParentheses,
];

/// The formats that a file has and gives back.
fn formats(symbol: &str) -> Cases {
    let mut cases = Vec::new();
    for negative in NEGATIVES {
        for n in [1234.5, -1234.5] {
            for (decimals, thousands) in [(2, true), (0, false)] {
                let decimals = Some(decimals);
                let symbol = symbol.to_owned();
                cases.extend([
                    (
                        Format::Number {
                            decimals,
                            thousands,
                            negative,
                        },
                        number(n),
                    ),
                    (
                        Format::Percent {
                            decimals,
                            thousands,
                            negative,
                        },
                        number(n),
                    ),
                    (
                        Format::Currency {
                            symbol,
                            decimals,
                            thousands,
                            negative,
                            accounting: false,
                        },
                        number(n),
                    ),
                ]);
            }
        }
    }
    for n in [1234.5, -1234.5, 0.0] {
        for negative in [Negative::Minus, Negative::Red] {
            let accounting = Format::Currency {
                symbol: symbol.into(),
                decimals: Some(2),
                thousands: true,
                negative,
                accounting: true,
            };
            cases.push((accounting, number(n)));
        }
        cases.push((Format::Scientific { decimals: Some(2) }, number(n)));
    }
    for n in [0.5, 2.25, -1.75, 3.0] {
        for precision in [
            FractionPrecision::UpTo(1),
            FractionPrecision::UpTo(3),
            FractionPrecision::Exactly(4),
            FractionPrecision::Exactly(16),
        ] {
            cases.push((Format::Fraction { precision }, number(n)));
        }
    }
    let moment = Content::Date(Num(46_345.562_5));
    for date in DateStyle::FORMS {
        let time = TimeStyle::None;
        cases.push((Format::DateTime { date, time }, moment.clone()));
    }
    for time in TimeStyle::FORMS {
        for date in [DateStyle::None, DateStyle::Short, DateStyle::Medium] {
            cases.push((Format::DateTime { date, time }, moment.clone()));
        }
    }
    cases.push((Format::Text, Content::Text("007".into())));
    cases
}

/// The custom formats, which come back as custom ones.
fn customs() -> Cases {
    let mut cases = Vec::new();
    for (pattern, values) in [
        ("#,##0.00\" kg\"", &[1234.5, -1.0][..]),
        ("\"abc \"0", &[5.0, -5.0]),
        ("00000", &[42.0]),
        ("0.0#", &[1.0, 1.25]),
        ("(000) 000-0000", &[5_551_234_567.0]),
        ("0.0[Thousands]\"K\"", &[1234.0, -1234.0]),
        ("0;[Red](0);\"none\"", &[5.0, -5.0, 0.0]),
        ("[>100]\"many\";[<=0]\"none\";0", &[500.0, -5.0, 7.0]),
        ("[<0]\"debt \"0;0", &[5.0, -5.0, 0.0]),
        ("[>=0]\"has \"0;0", &[5.0, -5.0]),
        (
            "[>100]\"A\";[>50]\"B\";[>10]\"C\";0",
            &[500.0, 60.0, 20.0, 1.0, -1.0],
        ),
    ] {
        let values = values.iter().map(|n| (custom(pattern), number(*n)));
        cases.extend(values);
    }
    for pattern in ["EEEE, d MMM yy", "'Week' w", "ss.SSS", "h 'o''clock' a"] {
        cases.push((custom(pattern), Content::Date(Num(46_345.562_505))));
    }
    cases.push((custom("\"To: \"@"), Content::Text("Ana".into())));
    cases
}

fn durations() -> Cases {
    let mut cases = Vec::new();
    for style in [
        DurationStyle::Clock,
        DurationStyle::Compact,
        DurationStyle::Full,
    ] {
        for units in [
            None,
            Some((DurationUnit::Hours, DurationUnit::Minutes)),
            Some((DurationUnit::Minutes, DurationUnit::Seconds)),
        ] {
            for seconds in [0.0, 5.0, 3665.0, 183_600.0, -7200.0] {
                let length = Content::Duration(Num(seconds / 86_400.0));
                cases.push((Format::Duration { style, units }, length));
            }
        }
    }
    cases
}

/// A spreadsheet with a value of each format in the second column.
fn spreadsheet(language: &str, cases: &Cases) -> Document {
    let mut editor = Editor::new(Document::new_spreadsheet("Sheet", "Table"));
    editor
        .edit("Language", |edit| {
            edit.set_document_language(Language::new(language))
        })
        .unwrap();
    let mut document = editor.document().clone();
    let object = document.objects().iter().last().unwrap().clone();
    let mut table = Table::new(cases.len() as u32, 2);
    for (row, (format, content)) in cases.iter().enumerate() {
        let row = row as u32;
        table.set_content(row, 0, Content::Text(format!("case {row}").as_str().into()));
        let cell = table.cell_mut(row, 1);
        cell.content = content.clone();
        cell.format = format.clone();
    }
    document
        .apply(desk_model::Op::ReplaceObject {
            object: Object {
                kind: ObjectKind::Table(Arc::new(table)),
                ..object
            },
        })
        .unwrap();
    document
}

fn table_of(document: &Document) -> Table {
    match &document.objects().iter().last().unwrap().kind {
        ObjectKind::Table(table) => Table::clone(table),
        _ => unreachable!(),
    }
}

/// What each cell shows, a line each. For the comparison with LibreOffice
/// it goes beside the file, when `DESK_ODF_OUT` names a directory.
fn shown(document: &Document, table: &Table) -> Vec<String> {
    let locale = document.locale();
    let values = table.values(0.0, &locale);
    let text = |row| {
        let shown = table.shown(&values, row, 1, &locale);
        let red = if shown.red { " red" } else { "" };
        let left = shown.left_symbol.unwrap_or_default();
        format!("{left}{}{red}", shown.text)
    };
    (0..table.rows()).map(text).collect()
}

/// The document written, and read again with nothing of Desk in it.
fn through_a_file(name: &str, document: &Document) -> (odf::TextDocument, Document) {
    let bytes = write_ods_with_thumbnail(document, None).unwrap();
    if let Some(dir) = std::env::var_os("DESK_ODF_OUT") {
        let dir = std::path::Path::new(&dir);
        std::fs::write(dir.join(format!("{name}.ods")), &bytes).unwrap();
        let shown = shown(document, &table_of(document)).join("\n");
        std::fs::write(dir.join(format!("{name}.txt")), shown).unwrap();
    }
    let mut source = odf::read_ods_document(&bytes).unwrap();
    for range in &mut source.named_ranges {
        range.desk = None;
    }
    let read = desk_filters::odt::import_spreadsheet(&source, "Sheet", "Table").unwrap();
    (source, read)
}

#[test]
fn b122_t084_the_formats_of_cells_come_back_without_the_copy_of_desk() {
    for (language, symbol) in [("en-US", "$"), ("pt-BR", "R$"), ("fr-FR", "€")] {
        let cases = formats(symbol);
        let document = spreadsheet(language, &cases);
        let (_, read) = through_a_file(&format!("formats-{language}"), &document);
        let table = table_of(&read);
        let own = table_of(&document);
        for (row, (format, content)) in cases.iter().enumerate() {
            let cell = table.cell(row as u32, 1);
            assert_eq!(&cell.content, content, "{language}: {format:?}");
            // Two forms that a language writes alike come back as the first,
            // and the accounting style has parentheses in each.
            let same = &cell.format == format;
            let locale = document.locale();
            let value = own.values(0.0, &locale).get(row as u32, 1).clone();
            assert!(
                same || cell.format.show(&value, &locale) == format.show(&value, &locale),
                "{language}: {format:?} came back as {:?}",
                cell.format
            );
            assert!(
                !matches!(cell.format, Format::Custom(_) | Format::Automatic),
                "{language}: {format:?} came back as {:?}",
                cell.format
            );
        }
    }
}

#[test]
fn b122_t084_custom_formats_come_back_with_their_names() {
    let cases = customs();
    let document = spreadsheet("en-US", &cases);
    let (_, read) = through_a_file("formats-custom", &document);
    let table = table_of(&read);
    let (was, is) = (shown(&document, &table_of(&document)), shown(&read, &table));
    assert_eq!(was, is);
    for (row, (format, _)) in cases.iter().enumerate() {
        // LibreOffice takes two rules: with three, the cell has the part
        // that writes its value.
        if matches!(format, Format::Custom(own) if own.pattern.matches('[').count() > 2) {
            continue;
        }
        let (Format::Custom(own), Format::Custom(back)) =
            (format, &table.cell(row as u32, 1).format)
        else {
            panic!("{format:?} came back as another");
        };
        assert_eq!(own.name, back.name);
    }
}

#[test]
fn b122_t084_a_length_of_time_goes_in_hours_minutes_and_seconds() {
    let cases = durations();
    let document = spreadsheet("en-US", &cases);
    let (source, read) = through_a_file("formats-durations", &document);
    // The largest unit has all of it: 51 hours, and not 3.
    assert!(source.data_styles.iter().all(|s| s.overflows));
    let table = table_of(&read);
    let clock = |units| Format::Duration {
        style: DurationStyle::Clock,
        units,
    };
    for (row, (_, content)) in cases.iter().enumerate() {
        let cell = table.cell(row as u32, 1);
        let (Content::Duration(was), Content::Duration(is)) = (content, &cell.content) else {
            panic!("a length came back as {:?}", cell.content);
        };
        assert!((was.0 - is.0).abs() < 1e-9);
        assert!(matches!(cell.format, Format::Duration { .. }));
    }
    assert_eq!(table.cell(3, 1).format, clock(None));
    let units = Some((DurationUnit::Hours, DurationUnit::Minutes));
    assert_eq!(table.cell(8, 1).format, clock(units));
}

/// What the standard or LibreOffice has no place for: the cell goes with
/// no data style, or as a date with no format.
#[test]
fn b122_t084_what_has_no_data_style_is_left_to_the_other_program() {
    let date = Content::Date(Num(46_345.0));
    let base = Format::Base {
        base: 16,
        places: 0,
        twos_complement: false,
    };
    let cases = vec![
        (Format::Automatic, number(1.5)),
        (base, number(255.0)),
        // LibreOffice would write 0.25, and not 25 nor 0.0025.
        (custom("0[Percent]"), number(0.25)),
        (custom("0[Hundreds]\"C\""), number(500.0)),
        (Format::Automatic, Content::Bool(true)),
        // The day of the year.
        (custom("D"), date.clone()),
        (Format::Automatic, date),
        (custom("\"To: \"@"), Content::Text("Ana".into())),
    ];
    let document = spreadsheet("en-US", &cases);
    let (source, read) = through_a_file("formats-none", &document);
    let grid = &source.sheets.as_ref().unwrap()[0].grid;
    let style = |row: usize| -> Option<&DataStyle> {
        let cell = &grid.rows[row].cells[1];
        let style = source.style(odf::Family::TableCell, cell.style.as_deref()?)?;
        let name = style.properties.table.data_style.as_deref()?;
        source.data_styles.iter().find(|s| s.name == name)
    };
    for row in 0..5 {
        assert_eq!(style(row), None, "row {row}");
    }
    assert!(style(5).is_some());
    assert_eq!(style(5), style(6));
    // The text of the cell is apart from what its format adds.
    let text = &grid.rows[7].cells[1];
    assert_eq!(text.value.as_deref(), Some("Ana"));
    assert_eq!(text.paragraphs[0].text(), "To: Ana");
    assert_eq!(
        table_of(&read).cell(7, 1).content,
        Content::Text("Ana".into())
    );
    // The hexadecimal number is one with its format lost.
    assert_eq!(table_of(&read).cell(1, 1).content, number(255.0));
}

/// The table of a spreadsheet of another program with these data styles
/// and a cell for each, by its data style and its value.
fn of_another_program(styles: &str, cells: &[(&str, &str)]) -> Table {
    let namespaces = [
        ("office", "office:1.0"),
        ("style", "style:1.0"),
        ("text", "text:1.0"),
        ("table", "table:1.0"),
        ("number", "datastyle:1.0"),
        ("fo", "xsl-fo-compatible:1.0"),
    ]
    .map(|(prefix, name)| {
        format!(" xmlns:{prefix}=\"urn:oasis:names:tc:opendocument:xmlns:{name}\"")
    })
    .concat();
    let mut of_cells = String::new();
    let mut rows = String::new();
    for (row, (style, value)) in cells.iter().enumerate() {
        of_cells += &format!(
            "<style:style style:name=\"p{row}\" style:family=\"table-cell\" \
             style:data-style-name=\"{style}\"/>\
             <style:style style:name=\"c{row}\" style:family=\"table-cell\" \
             style:parent-style-name=\"p{row}\"/>"
        );
        rows += &format!(
            "<table:table-row><table:table-cell table:style-name=\"c{row}\" {value}>\
             <text:p>x</text:p></table:table-cell></table:table-row>"
        );
    }
    let content = format!(
        "<office:document-content{namespaces} office:version=\"1.3\">\
         <office:automatic-styles>{styles}{of_cells}</office:automatic-styles>\
         <office:body><office:spreadsheet><table:table table:name=\"S\">\
         <table:table-column/>{rows}</table:table></office:spreadsheet></office:body>\
         </office:document-content>"
    );
    // LibreOffice names the language of a spreadsheet in its cells.
    let common = format!(
        "<office:document-styles{namespaces} office:version=\"1.3\"><office:styles>\
         <style:default-style style:family=\"table-cell\">\
         <style:text-properties fo:language=\"pt\" fo:country=\"BR\"/></style:default-style>\
         </office:styles></office:document-styles>"
    );
    let source = odf::read_streams(&content, Some(&common), None).unwrap();
    let read = desk_filters::odt::import_spreadsheet(&source, "Sheet", "Table").unwrap();
    assert_eq!(read.language(), Language::new("pt-BR"));
    table_of(&read)
}

#[test]
fn b122_t084_the_formats_of_libreoffice_are_those_of_desk() {
    let float = "office:value-type=\"float\" office:value=\"-1234.5\"";
    let time = "office:value-type=\"time\" office:time-value=\"PT13H30M00S\"";
    let currency = "<number:currency-symbol number:language=\"pt\" \
        number:country=\"BR\">R$</number:currency-symbol><number:text> </number:text>\
        <number:number number:decimal-places=\"2\" number:min-integer-digits=\"1\" \
        number:grouping=\"true\"/>";
    let clock = "<number:hours number:style=\"long\"/><number:text>:</number:text>\
        <number:minutes number:style=\"long\"/>";
    let styles = format!(
        "<number:number-style style:name=\"N0\">\
         <number:number number:min-integer-digits=\"1\"/></number:number-style>\
         <number:number-style style:name=\"N4\"><number:number number:decimal-places=\"2\" \
         number:min-integer-digits=\"1\" number:grouping=\"true\"/></number:number-style>\
         <number:currency-style style:name=\"N1P0\" style:volatile=\"true\">{currency}\
         </number:currency-style>\
         <number:currency-style style:name=\"N1\"><number:text>-</number:text>{currency}\
         <style:map style:condition=\"value()&gt;=0\" style:apply-style-name=\"N1P0\"/>\
         </number:currency-style>\
         <number:currency-style style:name=\"N2\">\
         <style:text-properties fo:color=\"#ff0000\"/><number:text>-</number:text>{currency}\
         <style:map style:condition=\"value()&gt;=0\" style:apply-style-name=\"N1P0\"/>\
         </number:currency-style>\
         <number:number-style style:name=\"N3\"><number:number number:decimal-places=\"1\" \
         number:min-integer-digits=\"1\"/><number:text> kg</number:text></number:number-style>\
         <number:time-style style:name=\"N40\">{clock}</number:time-style>\
         <number:time-style style:name=\"N42\">{clock}<number:text> </number:text>\
         <number:am-pm/></number:time-style>\
         <number:date-style style:name=\"N36\"><number:day number:style=\"long\"/>\
         <number:text>/</number:text><number:month number:style=\"long\"/>\
         <number:text>/</number:text><number:year number:style=\"long\"/></number:date-style>\
         <number:boolean-style style:name=\"N99\"><number:boolean/></number:boolean-style>\
         <number:text-style style:name=\"N100\"><number:text-content/></number:text-style>\
         <number:number-style style:name=\"N9\"><number:number number:decimal-places=\"1\" \
         number:min-integer-digits=\"1\"/>\
         <style:map style:condition=\"value()&gt;5\" style:apply-style-name=\"missing\"/>\
         <style:map style:condition=\"cell-content()=1\" style:apply-style-name=\"N0\"/>\
         </number:number-style>"
    );
    let table = of_another_program(
        &styles,
        &[
            ("N0", float),
            ("N4", float),
            ("N1", float),
            ("N2", float),
            ("N3", float),
            ("N40", time),
            ("N42", time),
            (
                "N40",
                "office:value-type=\"time\" office:time-value=\"PT1112293H30M00S\"",
            ),
            (
                "N36",
                "office:value-type=\"date\" office:date-value=\"2026-11-19\"",
            ),
            (
                "N99",
                "office:value-type=\"boolean\" office:boolean-value=\"true\"",
            ),
            ("N100", "office:value-type=\"string\""),
            ("N9", float),
            ("none", float),
        ],
    );
    let format = |row: u32| table.cell(row, 0).format.clone();
    let of_number = |decimals, thousands| Format::Number {
        decimals: Some(decimals),
        thousands,
        negative: Negative::Minus,
    };
    assert_eq!(format(0), Format::Automatic);
    assert_eq!(format(1), of_number(2, true));
    assert_eq!(
        format(2),
        Format::Currency {
            symbol: "R$".into(),
            decimals: Some(2),
            thousands: true,
            negative: Negative::Minus,
            accounting: false,
        }
    );
    // Red with a minus sign, which no format of Desk has.
    assert!(matches!(format(3), Format::Custom(_)));
    assert!(matches!(format(4), Format::Custom(_)));
    let locale = desk_table::Locale::pt_br();
    let values = table.values(0.0, &locale);
    let shown = |row| table.shown(&values, row, 0, &locale);
    assert_eq!(shown(2).text, "-R$\u{a0}1.234,50");
    assert_eq!(shown(3).text, "-R$ 1.234,50");
    assert!(shown(3).red);
    assert_eq!(shown(4).text, "-1234,5 kg");
    // A time with its half of the day is one, and else it is a length; a
    // date that shows only its time is none.
    assert_eq!(shown(5).text, "13:30");
    assert!(matches!(table.cell(5, 0).content, Content::Duration(_)));
    assert_eq!(shown(6).text, "01:30 PM");
    assert!(matches!(table.cell(6, 0).content, Content::Date(_)));
    assert_eq!(shown(7).text, "13:30");
    assert!(matches!(table.cell(7, 0).content, Content::Date(_)));
    assert_eq!(
        format(8),
        Format::DateTime {
            date: DateStyle::Short,
            time: TimeStyle::None,
        }
    );
    assert_eq!(shown(9).text, "VERDADEIRO");
    assert_eq!(format(10), Format::Text);
    // The maps that name nothing, or test what a number style cannot.
    assert_eq!(format(11), of_number(1, false));
    assert_eq!(shown(12).text, "-1234,5");
}

/// A file may ask for more digits than a number has, for a pattern as long
/// as the file, or name a style as its own parent.
#[test]
fn b122_t084_a_damaged_data_style_takes_little() {
    let long = "x".repeat(100_000);
    let styles = format!(
        "<number:number-style style:name=\"N1\"><number:number \
         number:decimal-places=\"4000000000\" number:min-integer-digits=\"4000000000\"/>\
         </number:number-style>\
         <number:number-style style:name=\"N2\"><number:text>{long}</number:text>\
         <number:number number:decimal-places=\"1\"/></number:number-style>\
         <number:number-style style:name=\"N4\" number:title=\"{long}\"><number:number \
         number:decimal-places=\"1\"/><number:text> kg</number:text></number:number-style>\
         <number:currency-style style:name=\"N5\"><number:currency-symbol>{long}\
         </number:currency-symbol><number:number number:decimal-places=\"1\"/>\
         </number:currency-style>\
         <style:style style:name=\"p2\" style:family=\"table-cell\" \
         style:parent-style-name=\"p2\"/>"
    );
    let float = "office:value-type=\"float\" office:value=\"1\"";
    let table = of_another_program(
        &styles,
        &[
            ("N1", float),
            ("N2", float),
            ("", float),
            ("N4", float),
            ("N5", float),
        ],
    );
    let Format::Custom(own) = &table.cell(0, 0).format else {
        panic!("{:?}", table.cell(0, 0).format);
    };
    assert_eq!(own.pattern.len(), 61);
    assert!(!matches!(table.cell(1, 0).format, Format::Custom(_)));
    let Format::Custom(own) = &table.cell(3, 0).format else {
        panic!("{:?}", table.cell(3, 0).format);
    };
    assert_eq!(own.name.len(), 255);
    // The sign of a currency is in each cell too.
    assert_eq!(table.cell(4, 0).format, table.cell(1, 0).format);
}

/// T088, T089 (B-122-cell-formats AC-23, IOP-12): the controls come back
/// from the file, and another program shows their values, with the items of
/// a pop-up menu as a list of its own.
#[test]
fn b122_ac23_t088_t089_iop_12_controls_go_as_values_and_lists() {
    let dial = |shown| {
        Arc::new(Dial {
            most: Num(10.0),
            shown,
            ..Dial::default()
        })
    };
    let money = Format::Currency {
        symbol: "$".into(),
        decimals: Some(2),
        thousands: false,
        negative: Negative::Minus,
        accounting: false,
    };
    let locale = desk_table::Locale::en_us();
    let menu = Format::PopUp(Arc::new(Choices {
        items: ["To \"do\"", "$5.00", "Done; or not"]
            .map(|text| Choice::typed(text, &locale))
            .into(),
        blank: true,
    }));
    let cases = vec![
        (Format::Checkbox, Content::Bool(true)),
        (Format::Rating, number(3.5)),
        (Format::Slider(dial(money.clone())), number(7.0)),
        (Format::Stepper(dial(Format::Automatic)), number(2.0)),
        (menu.clone(), number(5.0)),
        (menu.clone(), Content::Text("Done; or not".into())),
        (menu.clone(), Content::Empty),
    ];
    let document = spreadsheet("en-US", &cases);
    // Desk reads its own copy.
    let bytes = write_ods_with_thumbnail(&document, None).unwrap();
    let own = desk_filters::read_ods(&bytes, "Sheet", "Table").unwrap();
    let own = table_of(&own);
    for (row, (format, content)) in cases.iter().enumerate() {
        let cell = own.cell(row as u32, 1);
        assert_eq!((&cell.format, &cell.content), (format, content));
    }
    // Without it, the values and the menus are left.
    let (source, read) = through_a_file("controls", &document);
    assert_eq!(source.validations.len(), 4);
    let table = table_of(&read);
    let shown = shown(&read, &table);
    assert_eq!(
        shown,
        ["TRUE", "3.5", "$7.00", "2", "$5.00", "Done; or not", ""]
    );
    for (row, (_, content)) in cases.iter().enumerate() {
        let cell = table.cell(row as u32, 1);
        assert_eq!(&cell.content, content);
        assert_eq!(cell.format == menu, row > 3, "{row}");
    }
}
