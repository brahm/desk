// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How the result of a formula in an Automatic cell shows: a sum of money
//! is money (B-122-cell-formats AC-18).

use desk_formula::{BinaryOp, CellRef, Expr, UnaryOp};

use crate::format::{Format, Negative};

/// What a formula reads of its table to know the format of its result.
pub(crate) trait Formats {
    /// How a cell with a number, a date or a duration shows, when its
    /// format is one of [`rank`]; none for a cell with anything else.
    fn at(&self, cell: CellRef) -> Option<Option<Format>>;
    /// The cells that a header names.
    fn header(&self, name: &str) -> Option<(CellRef, CellRef)>;
}

/// The functions whose result is of the kind of the values they take.
const OF_EVERY: [&str; 32] = [
    "ABS",
    "AVERAGE",
    "AVERAGEA",
    "CEILING",
    "EVEN",
    "FLOOR",
    "GEOMEAN",
    "HARMEAN",
    "IFERROR",
    "INT",
    "LARGE",
    "MAX",
    "MAXA",
    "MEDIAN",
    "MIN",
    "MINA",
    "MODE",
    "MROUND",
    "ODD",
    "PERCENTILE",
    "QUARTILE",
    "ROUND",
    "ROUNDDOWN",
    "ROUNDUP",
    "SMALL",
    "STDEV",
    "STDEVA",
    "STDEVP",
    "STDEVPA",
    "SUM",
    "TRANSPOSE",
    "TRUNC",
];

/// Those that take them first, and conditions or places after.
const OF_THE_FIRST: [&str; 9] = [
    "AVERAGEIFS",
    "FILTER",
    "INDEX",
    "MAXIFS",
    "MINIFS",
    "SORT",
    "SUMIFS",
    "TAKE",
    "UNIQUE",
];

/// The cells of a range looked at for the first number: a file can have
/// many formulas that each read a long one with none.
const LOOKED_AT: usize = 100;

/// Which of two formats a sum takes, the smaller; none for one that says
/// nothing of a result.
pub(crate) fn rank(format: &Format) -> Option<u8> {
    match format {
        // The symbol comes from a file, and each result has its own copy.
        Format::Currency { symbol, .. } => (symbol.len() <= 32).then_some(0),
        Format::Percent { .. } => Some(1),
        Format::DateTime { .. } => Some(2),
        Format::Duration { .. } => Some(3),
        _ => None,
    }
}

fn of_range(a: CellRef, b: CellRef, table: &impl Formats) -> Option<Format> {
    let (rows, cols) = (
        a.row.min(b.row)..=a.row.max(b.row),
        a.col.min(b.col)..=a.col.max(b.col),
    );
    let mut cells = cols.flat_map(|col| rows.clone().map(move |row| CellRef::new(col, row)));
    cells.by_ref().take(LOOKED_AT).find_map(|at| table.at(at))?
}

/// The first of some formats that a sum of their values takes.
fn sum(formats: impl IntoIterator<Item = Option<Format>>) -> Option<Format> {
    formats.into_iter().flatten().min_by_key(rank)
}

/// The format of what a formula gives, when it is money, a percentage, a
/// date or a duration.
pub(crate) fn format_of(expr: &Expr, table: &impl Formats) -> Option<Format> {
    let of = |expr: &Expr| format_of(expr, table);
    match expr {
        Expr::Cell(at) | Expr::Spilled(at) => of_range(*at, *at, table),
        Expr::Range(a, b) => of_range(*a, *b, table),
        Expr::Header(name) => {
            let (a, b) = table.header(name)?;
            of_range(a, b, table)
        }
        Expr::List(parts) => sum(parts.iter().map(of)),
        Expr::Unary(UnaryOp::Percent, _) => Some(Format::Percent {
            decimals: None,
            thousands: false,
            negative: Negative::Minus,
        }),
        Expr::Unary(_, one) => of(one),
        Expr::Binary(op, a, b) => {
            let (a, b) = (of(a), of(b));
            let kind = |format: &Option<Format>| format.as_ref().and_then(rank);
            match op {
                // A date with a length of time added has a time, which the
                // form of the date may not write.
                BinaryOp::Add | BinaryOp::Subtract => match (kind(&a), kind(&b)) {
                    (Some(2), Some(3)) | (Some(3), Some(2)) => None,
                    _ => sum([a, b]),
                },
                // Half of a half is a quarter, and 10% of 200 is 20.
                BinaryOp::Multiply => match (kind(&a), kind(&b)) {
                    (Some(0), Some(0)) => None,
                    (Some(0), _) => a,
                    (_, Some(0)) => b,
                    (Some(1), Some(1)) => a,
                    (Some(3), None | Some(1)) => a,
                    (None | Some(1), Some(3)) => b,
                    _ => None,
                },
                // Money by money is a rate.
                BinaryOp::Divide => a.filter(|_| kind(&b) != Some(0)).filter(|own| {
                    let own = rank(own);
                    own != Some(2) && own != kind(&b)
                }),
                _ => None,
            }
        }
        Expr::Call(name, args) => {
            let arg = |at: usize| args.get(at).and_then(of);
            match name.as_str() {
                name if OF_EVERY.contains(&name) => sum(args.iter().map(of)),
                name if OF_THE_FIRST.contains(&name) => arg(0),
                "SUBTOTAL" => sum(args.iter().skip(1).map(of)),
                "IF" | "CHOOSE" => sum(args.iter().skip(1).map(of)),
                "SUMIF" | "AVERAGEIF" if args.len() > 2 => arg(2),
                "SUMIF" | "AVERAGEIF" => arg(0),
                "LOOKUP" => args.last().and_then(of),
                "XLOOKUP" => arg(2),
                // The column, or the row, that the third argument counts.
                "VLOOKUP" | "HLOOKUP" => {
                    let [_, Expr::Range(a, b), Expr::Number(at), ..] = &args[..] else {
                        return None;
                    };
                    let at = (*at as u32).checked_sub(1)?;
                    let (mut from, mut to) = (*a, *b);
                    if name == "VLOOKUP" {
                        let col = a.col.min(b.col).checked_add(at)?;
                        (from.col, to.col) = (col, col);
                    } else {
                        let row = a.row.min(b.row).checked_add(at)?;
                        (from.row, to.row) = (row, row);
                    }
                    of_range(from, to, table)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::{Format, Locale, Negative, Table};

    /// A table with these texts typed in it, by rows.
    fn typed(rows: &[&[&str]]) -> Table<String> {
        let mut table = Table::new(rows.len() as u32, rows[0].len() as u32);
        for (r, row) in rows.iter().enumerate() {
            for (c, text) in row.iter().enumerate() {
                table.type_text(r as u32, c as u32, text, &Locale::en_us());
            }
        }
        table
    }

    fn shown(table: &Table<String>, row: u32, col: u32) -> String {
        let locale = Locale::en_us();
        let values = table.values(0.0, &locale);
        table.shown(&values, row, col, &locale).text
    }

    /// T084 (B-122-cell-formats AC-17): what is typed in an Automatic cell
    /// says how it shows, and one with a format keeps it.
    #[test]
    fn b122_ac17_a_typed_value_shows_as_it_was_typed() {
        let mut table = typed(&[&["$5"], &["12%"], &["1h 30m"], &["1 1/2"], &["1E3"]]);
        let texts = (0..5).map(|row| shown(&table, row, 0)).collect::<Vec<_>>();
        assert_eq!(texts, ["$5.00", "12%", "1h 30m", "1 1/2", "1.00E+03"]);
        assert!((0..5).all(|row| table.cell(row, 0).format.is_automatic()));
        assert_eq!(table.source_text(1, 0, &Locale::en_us()), "12%");
        // What is typed next says it again.
        table.type_text(0, 0, "7", &Locale::en_us());
        assert_eq!(table.cell(0, 0).format, Format::Automatic);
        let two = Format::Number {
            decimals: Some(2),
            thousands: false,
            negative: Negative::Minus,
        };
        table.cell_mut(0, 0).format = two.clone();
        table.type_text(0, 0, "$8", &Locale::en_us());
        assert_eq!(
            (shown(&table, 0, 0), &table.cell(0, 0).format),
            ("8.00".into(), &two)
        );
        // A cell emptied, or a row added beside, has nothing typed.
        assert!(matches!(
            table.cell(1, 0).cleared().format,
            Format::Automatic
        ));
        table.clear(crate::Area::cell(1, 0), false);
        assert_eq!(table.cell(1, 0).format, Format::Automatic);
    }

    /// T084 (B-122-cell-formats AC-18): the result of a formula takes the
    /// format of what it adds.
    #[test]
    fn b122_ac18_the_result_of_a_formula_shows_as_what_it_adds() {
        let base: &[&[&str]] = &[
            &["Price", "Rate", "Count", "Day", "Time"],
            &["$1200", "10%", "4", "1/6/2009", "1h 30m"],
            &["$300", "20%", "2", "1/8/2009", "45m"],
        ];
        let of = |formula: &str| {
            let mut rows: Vec<Vec<&str>> = base.iter().map(|row| row.to_vec()).collect();
            rows.push(vec![formula, "", "", "", ""]);
            let rows: Vec<&[&str]> = rows.iter().map(Vec::as_slice).collect();
            shown(&typed(&rows), 3, 0)
        };
        for (formula, text) in [
            ("=A2", "$1,200.00"),
            ("=A2+A3", "$1,500.00"),
            ("=SUM(A1:A3)", "$1,500.00"),
            ("=-A2", "-$1,200.00"),
            ("=A2*C2", "$4,800.00"),
            ("=B2*A2", "$120.00"),
            ("=A2*10%", "$120.00"),
            ("=A2/C2", "$300.00"),
            ("=A2/A3", "4"),
            ("=A2*A3", "360000"),
            ("=A2>A3", "TRUE"),
            ("=COUNT(A2:A3)", "2"),
            ("=ROUND(A2/7,1)", "$171.40"),
            ("=IF(C2>3,A2,0)", "$1,200.00"),
            ("=IF(A2>3,C2,C3)", "4"),
            ("=SUMIF(C2:C3,\">2\",A2:A3)", "$1,200.00"),
            ("=SUMIFS(A2:A3,C2:C3,2)", "$300.00"),
            ("=VLOOKUP(4,C2:E3,2,FALSE)", "1/6/2009"),
            ("=INDEX(B2:B3,2)", "20%"),
            ("=B2+B3", "30%"),
            ("=1-B2", "90%"),
            ("=B2*B3", "2%"),
            ("=B2*C2", "0.4"),
            ("=C2*50%", "2"),
            ("=C2+C3", "6"),
            ("=D3-D2", "2d"),
            ("=D2+E2", "1/6/2009 01:30"),
            ("=E2*C2", "6h"),
            ("=AVERAGE(E2:E3)", "1h 7m 30s"),
            ("=A2&\"\"", "1200"),
        ] {
            assert_eq!(of(formula), text, "{formula}");
        }
    }

    /// A formula that reads another shows as it does, an array gives its
    /// format to the cells it fills, and a format chosen stays.
    #[test]
    fn b122_ac18_the_format_goes_from_a_formula_to_the_next() {
        let mut table = typed(&[
            &["=B1*2", "=C1+1", "$3"],
            &["=C1:C2*2", "", "$4"],
            &["", "", ""],
        ]);
        assert_eq!(
            (shown(&table, 0, 0), shown(&table, 0, 1)),
            ("$8.00".into(), "$4.00".into())
        );
        assert_eq!(
            (shown(&table, 1, 0), shown(&table, 2, 0)),
            ("$6.00".into(), "$8.00".into())
        );
        table.cell_mut(0, 1).format = Format::Percent {
            decimals: Some(0),
            thousands: false,
            negative: Negative::Minus,
        };
        assert_eq!(
            (shown(&table, 0, 0), shown(&table, 0, 1)),
            ("8".into(), "400%".into())
        );
        // The rows say that they show another thing.
        let locale = Locale::en_us();
        let before = table.values(0.0, &locale);
        table.cell_mut(0, 1).format = Format::Automatic;
        let after = table.values(0.0, &locale);
        assert!(!after.same_row(0, &before, 0) && after.same_row(1, &before, 1));
    }

    /// The symbol of a file, of any length, is not copied to the results.
    #[test]
    fn b122_ac18_a_long_symbol_stays_in_its_cell() {
        let mut table = typed(&[&["5", "=A1"]]);
        table.cell_mut(0, 0).format = Format::Currency {
            symbol: "$".repeat(1000),
            decimals: None,
            thousands: false,
            negative: Negative::Minus,
            accounting: false,
        };
        assert_eq!(shown(&table, 0, 1), "5");
    }
}
