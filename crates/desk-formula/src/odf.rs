// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Formulas in OpenFormula, the syntax of formulas in ODF, as
//! `of:=SUM([.A1:.B2];3)`.

use crate::ErrorKind;
use crate::parse::{Expr, Formula, ParseError, TableName, UnaryOp, is_several, map, map_operands};

/// The functions with another name in a file, by their names here.
///
/// OpenFormula keeps a prefix for those of the first spreadsheets whose
/// name it gave to others: its FDIST gives the other side of the
/// distribution. LibreOffice writes another prefix before those that Excel
/// has and OpenFormula has not. And its DURATION is that of a bond, which
/// has another name in iWork.
const NAMES: &[(&str, &str)] = &[
    ("BONDDURATION", "DURATION"),
    ("BONDMDURATION", "MDURATION"),
    // Its own rounds a number below 0 up, and FLOOR down.
    ("CEILING", "COM.MICROSOFT.CEILING"),
    ("CHIDIST", "LEGACY.CHIDIST"),
    ("CHIINV", "LEGACY.CHIINV"),
    ("CHITEST", "LEGACY.CHITEST"),
    ("CHOOSECOLS", "COM.MICROSOFT.CHOOSECOLS"),
    ("CHOOSEROWS", "COM.MICROSOFT.CHOOSEROWS"),
    ("CONCAT", "COM.MICROSOFT.CONCAT"),
    ("DROP", "COM.MICROSOFT.DROP"),
    ("DURATION", "BR.COM.BRAHM.DESK.DURATION"),
    ("EXPAND", "COM.MICROSOFT.EXPAND"),
    ("FDIST", "LEGACY.FDIST"),
    ("FILTER", "COM.MICROSOFT.FILTER"),
    ("FINV", "LEGACY.FINV"),
    ("FLOOR", "COM.MICROSOFT.FLOOR"),
    ("FORMULATEXT", "FORMULA"),
    ("HSTACK", "COM.MICROSOFT.HSTACK"),
    ("IFS", "COM.MICROSOFT.IFS"),
    ("LET", "COM.MICROSOFT.LET"),
    ("MAXIFS", "COM.MICROSOFT.MAXIFS"),
    ("MINIFS", "COM.MICROSOFT.MINIFS"),
    ("NORMSDIST", "LEGACY.NORMSDIST"),
    ("NORMSINV", "LEGACY.NORMSINV"),
    ("RANDARRAY", "COM.MICROSOFT.RANDARRAY"),
    ("SEQUENCE", "COM.MICROSOFT.SEQUENCE"),
    ("SORT", "COM.MICROSOFT.SORT"),
    ("SORTBY", "COM.MICROSOFT.SORTBY"),
    ("SWITCH", "COM.MICROSOFT.SWITCH"),
    ("TAKE", "COM.MICROSOFT.TAKE"),
    ("TEXTAFTER", "COM.MICROSOFT.TEXTAFTER"),
    ("TEXTBEFORE", "COM.MICROSOFT.TEXTBEFORE"),
    ("TEXTJOIN", "COM.MICROSOFT.TEXTJOIN"),
    ("TEXTSPLIT", "COM.MICROSOFT.TEXTSPLIT"),
    ("TOCOL", "COM.MICROSOFT.TOCOL"),
    ("TOROW", "COM.MICROSOFT.TOROW"),
    ("UNIQUE", "COM.MICROSOFT.UNIQUE"),
    ("VSTACK", "COM.MICROSOFT.VSTACK"),
    ("WRAPCOLS", "COM.MICROSOFT.WRAPCOLS"),
    ("WRAPROWS", "COM.MICROSOFT.WRAPROWS"),
    ("XLOOKUP", "COM.MICROSOFT.XLOOKUP"),
    ("XMATCH", "COM.MICROSOFT.XMATCH"),
];

/// The functions that stand for `@x`, for `A1#`, and for a header or an `A1#`
/// of another table in a file, which OpenFormula has no other way to write.
const SINGLE: &str = "BR.COM.BRAHM.DESK.SINGLE";
const SPILLED: &str = "BR.COM.BRAHM.DESK.SPILLED";
const OF: &str = "BR.COM.BRAHM.DESK.OF";

/// The operators that only Desk has as functions.
fn with_functions(expr: &Expr) -> Expr {
    map(expr, &mut |part| match part {
        Expr::Unary(UnaryOp::Single, a) => {
            Some(Expr::Call(SINGLE.to_owned(), vec![with_functions(a)]))
        }
        Expr::Spilled(cell) => Some(Expr::Call(SPILLED.to_owned(), vec![Expr::Cell(*cell)])),
        Expr::Of(table, cells) if matches!(**cells, Expr::Header(_) | Expr::Spilled(_)) => {
            let names = table.sheet.iter().chain([&table.table]);
            let mut args: Vec<Expr> = names.cloned().map(Expr::Text).collect();
            args.push(with_functions(cells));
            Some(Expr::Call(OF.to_owned(), args))
        }
        _ => None,
    })
}

/// A formula with whole rows and columns and the cells of other tables as
/// names that no header has, which [`Formula::to_odf`] writes from the list.
/// A table stands for the sheet of that name, and its sheet for a file.
fn without_tables(expr: &Expr, tables: &mut Vec<String>) -> Expr {
    let written = |cells: &Expr| {
        let cells = match cells {
            Expr::Cell(_) | Expr::Range(..) | Expr::Lines(..) => cells.clone(),
            // No other program names cells by a header.
            _ => return None,
        };
        // A column alone is a range for other programs.
        let alone = matches!(&cells, Expr::Lines(_, a, b) if a == b);
        let cells = Formula { expr: cells }.to_string();
        let cells = cells.trim_start_matches('=');
        Some(if alone && !cells.contains(':') {
            format!("{cells}:.{cells}")
        } else {
            cells.replace(':', ":.")
        })
    };
    map(expr, &mut |part| {
        if let Expr::Between(a, b) = part
            && is_several(b)
        {
            let a = without_tables(a, tables);
            let b = without_tables(b, tables);
            // After another : it stands in parentheses, as in a formula.
            if let (Expr::Header(_), Some(last)) = (&b, tables.last_mut()) {
                *last = format!("({last})");
            }
            return Some(Expr::Between(Box::new(a), Box::new(b)));
        }
        tables.push(match part {
            Expr::Lines(..) => format!("[.{}]", written(part)?),
            Expr::Header(name) => format!("'{}'", name.replace('\'', "''")),
            Expr::Of(name, cells) => {
                let quoted = |name: &str| format!("'{}'", name.replace('\'', "''"));
                let file = name.sheet.as_deref().map(quoted);
                let file = file.map_or(String::new(), |file| format!("{file}#"));
                let Some(cells) = written(cells) else {
                    return Some(Expr::Error(ErrorKind::Reference));
                };
                format!("[{file}${}.{cells}]", quoted(&name.table))
            }
            _ => return None,
        });
        Some(Expr::Header(format!("{OTHER}{}", tables.len() - 1)))
    })
}

/// What starts the names of [`without_tables`].
const OTHER: char = '\0';

/// The cells that a reference of a file names, as a formula of Desk has them.
fn read_reference(reference: &str) -> Option<String> {
    // Where a character is outside quotes.
    let outside = |text: &str, wanted: char, last: bool| {
        let mut quoted = false;
        let mut places = text.char_indices().filter(|(_, c)| {
            quoted ^= *c == '\'';
            !quoted && *c == wanted
        });
        let place = if last { places.last() } else { places.next() };
        place.map(|(at, _)| at)
    };
    let name = |text: &str| {
        let text = text.strip_prefix('$').unwrap_or(text);
        let inner = text.strip_prefix('\'').and_then(|t| t.strip_suffix('\''));
        inner.map_or(text.to_owned(), |inner| inner.replace("''", "'"))
    };
    let (file, rest) = match outside(reference, '#', false) {
        Some(at) => (Some(name(&reference[..at])), &reference[at + 1..]),
        None => (None, reference),
    };
    let mut table: Option<String> = None;
    let mut cells = Vec::new();
    let mut left = Some(rest);
    while let Some(text) = left {
        let (part, after) = match outside(text, ':', false) {
            Some(at) => (&text[..at], Some(&text[at + 1..])),
            None => (text, None),
        };
        left = after;
        let dot = outside(part, '.', true)?;
        let sheet = (dot > 0).then(|| name(&part[..dot]));
        // A range over several sheets names cells of several tables.
        if sheet.is_some() && (cells.is_empty() || sheet != table) {
            if !cells.is_empty() {
                return None;
            }
            table = sheet;
        }
        cells.push(&part[dot + 1..]);
    }
    // What was deleted has no name.
    let empty = |name: &String| name.is_empty();
    if file.as_ref().is_some_and(empty) || table.as_ref().is_some_and(empty) {
        return None;
    }
    let cells = cells.join(":");
    let table = table.map(|table| TableName { sheet: file, table });
    Some(table.map_or(cells.clone(), |table| format!("{table}{cells}")))
}

/// Whether a part names several cells, as a range does.
fn is_range(part: &Expr) -> bool {
    match part {
        Expr::Range(..) | Expr::Header(_) | Expr::Lines(..) => true,
        Expr::Of(_, part) => is_range(part),
        _ => false,
    }
}

/// The functions of [`with_functions`] as operators again.
fn with_operators(expr: &Expr) -> Expr {
    map(expr, &mut |part| match part {
        Expr::Call(name, args) => match (name.as_str(), args.as_slice()) {
            (SINGLE, [a]) => Some(Expr::Unary(UnaryOp::Single, Box::new(with_operators(a)))),
            (SPILLED, [Expr::Cell(cell)]) => Some(Expr::Spilled(*cell)),
            (OF, [names @ .., cells]) => {
                let (sheet, table) = match names {
                    [Expr::Text(table)] => (None, table),
                    [Expr::Text(sheet), Expr::Text(table)] => (Some(sheet.clone()), table),
                    _ => return None,
                };
                let table = table.clone();
                let cells = with_operators(cells);
                matches!(cells, Expr::Header(_) | Expr::Spilled(_))
                    .then(|| Expr::Of(Box::new(TableName { sheet, table }), Box::new(cells)))
            }
            _ => None,
        },
        _ => None,
    })
}

/// The functions that LibreOffice computes with whole ranges, also in a
/// formula that is no array: what is in them stays as it is.
const WHOLE: &[&str] = &[
    "CHITEST",
    "CORREL",
    "COVAR",
    "FILTER",
    "FORECAST",
    "FREQUENCY",
    "FTEST",
    "INTERCEPT",
    "LINEST",
    "LOOKUP",
    "MDETERM",
    "MINVERSE",
    "MMULT",
    "MODE",
    "PEARSON",
    "PROB",
    "RSQ",
    "SLOPE",
    "SORT",
    "SORTBY",
    "STEYX",
    "SUMPRODUCT",
    "SUMX2MY2",
    "SUMX2PY2",
    "SUMXMY2",
    "TRANSPOSE",
    "TTEST",
    "UNIQUE",
    "XLOOKUP",
    "XMATCH",
    "ZTEST",
];

/// What the parentheses and braces of a formula are around.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    /// The arguments of a function.
    Arguments,
    /// A part of the formula, or several references.
    Part,
    /// The values of an array.
    Array,
}

impl Formula {
    /// The formula as a file has it, without the operators that only Desk
    /// has.
    pub(crate) fn with_functions(&self) -> Self {
        Self {
            expr: with_functions(&self.expr),
        }
    }

    /// The formula in OpenFormula, with the `of:` namespace prefix.
    pub fn to_odf(&self) -> String {
        let mut tables = Vec::new();
        let text = Self {
            expr: without_tables(&self.with_functions().expr, &mut tables),
        }
        .to_string();
        let mut groups: Vec<Group> = Vec::new();
        let mut out = String::from("of:");
        let mut chars = text.chars().peekable();
        let mut in_text = false;
        let mut in_quote = false;
        let mut token = String::new();
        let flush = |token: &mut String, out: &mut String| {
            // Two cells are a range, and any other : joins two references.
            let is_cell = |part: &&str| crate::CellRef::parse(part).is_some();
            let mut parts = token.split(':').peekable();
            while let Some(part) = parts.next() {
                let end = is_cell(&part).then(|| parts.next_if(is_cell));
                out.push_str(&match end {
                    Some(Some(end)) => format!("[.{part}:.{end}]"),
                    Some(None) => format!("[.{part}]"),
                    None => part.to_owned(),
                });
                if parts.peek().is_some() {
                    out.push(':');
                }
            }
            token.clear();
        };
        while let Some(c) = chars.next() {
            if in_text {
                out.push(c);
                if c == '"' {
                    if chars.peek() == Some(&'"') {
                        out.push(chars.next().unwrap_or('"'));
                    } else {
                        in_text = false;
                    }
                }
                continue;
            }
            if in_quote {
                out.push(c);
                if c == '\'' {
                    in_quote = false;
                }
                continue;
            }
            match c {
                '"' => {
                    flush(&mut token, &mut out);
                    in_text = true;
                    out.push(c);
                }
                '\'' if chars.peek() == Some(&OTHER) => {
                    flush(&mut token, &mut out);
                    let name: String = chars.by_ref().skip(1).take_while(|c| *c != '\'').collect();
                    let table = name.parse::<usize>().ok().and_then(|at| tables.get(at));
                    out.push_str(table.map_or("#REF!", String::as_str));
                }
                '\'' => {
                    flush(&mut token, &mut out);
                    in_quote = true;
                    out.push(c);
                }
                c if c.is_alphanumeric() || c == '$' || c == ':' || c == '.' || c == '_' => {
                    token.push(c);
                }
                // The union of references, the values of a row and the rows
                // of an array have separators of their own.
                ',' | ';' => {
                    flush(&mut token, &mut out);
                    out.push(match (c, groups.last()) {
                        (_, Some(Group::Part)) => '~',
                        (';', _) => '|',
                        _ => ';',
                    });
                }
                '{' => {
                    groups.push(Group::Array);
                    out.push(c);
                }
                ')' | '}' => {
                    groups.pop();
                    flush(&mut token, &mut out);
                    out.push(c);
                }
                // A name before a parenthesis is a function, whatever
                // it looks like: LOG10 is also a cell.
                '(' => {
                    if let Some(at) = token.rfind(':') {
                        let name = token.split_off(at + 1);
                        flush(&mut token, &mut out);
                        token = name;
                    }
                    groups.push(if token.is_empty() {
                        Group::Part
                    } else {
                        Group::Arguments
                    });
                    let name = NAMES.iter().find(|n| n.0 == token);
                    out.push_str(name.map_or(token.as_str(), |n| n.1));
                    token.clear();
                    out.push(c);
                }
                c => {
                    flush(&mut token, &mut out);
                    out.push(c);
                }
            }
        }
        flush(&mut token, &mut out);
        out
    }

    /// The formula of a file that says of a cell whether its formula is an
    /// array, when this one is none: a range that stands for one value is
    /// its cell in the row or the column of the formula, `@A1:A3`.
    // shortcut: a range where a function takes one value stays an array, when a file needs it
    #[must_use]
    pub fn of_one_value(&self) -> Self {
        Self {
            expr: map_operands(&self.expr, true, &mut |part, operand| match part {
                part if operand && is_range(part) => {
                    Some(Expr::Unary(UnaryOp::Single, Box::new(part.clone())))
                }
                Expr::Call(name, _) if WHOLE.contains(&name.as_str()) => Some(part.clone()),
                _ => None,
            }),
        }
    }

    /// What [`Formula::of_one_value`] reads as this formula: other programs
    /// take one cell of a range by themselves, and know no `@`.
    #[must_use]
    pub fn as_one_value(&self) -> Self {
        Self {
            expr: map_operands(&self.expr, true, &mut |part, operand| match part {
                Expr::Unary(UnaryOp::Single, a) if operand => is_range(a).then(|| (**a).clone()),
                Expr::Call(name, _) if WHOLE.contains(&name.as_str()) => Some(part.clone()),
                _ => None,
            }),
        }
    }

    /// Reads a formula in OpenFormula, with or without a namespace prefix
    /// such as `of:` or `oooc:`. A cell of another sheet is one of the table
    /// of that name, and one of another file has the name of the file as that
    /// of its sheet; a range over several sheets is `#REF!`.
    pub fn parse_odf(text: &str) -> Result<Self, ParseError> {
        let body = text
            .split_once(':')
            .filter(|(prefix, _)| {
                !prefix.is_empty() && prefix.chars().all(|c| c.is_ascii_alphabetic())
            })
            .map_or(text, |(_, rest)| rest);
        let mut out = String::new();
        let mut chars = body.chars().peekable();
        let mut in_text = false;
        let mut in_quote = false;
        let mut in_array = false;
        while let Some(c) = chars.next() {
            if in_text {
                out.push(c);
                if c == '"' {
                    if chars.peek() == Some(&'"') {
                        out.push(chars.next().unwrap_or('"'));
                    } else {
                        in_text = false;
                    }
                }
                continue;
            }
            // A header named in quotes may hold a bracket, or the name of a
            // function.
            if in_quote {
                out.push(c);
                if c == '\'' {
                    in_quote = false;
                }
                continue;
            }
            if c == '(' {
                let is_name = |c: char| c.is_alphanumeric() || matches!(c, '.' | '_' | '$');
                let start = out.trim_end_matches(is_name).len();
                let name = out.split_off(start);
                let ours = NAMES.iter().find(|n| n.1.eq_ignore_ascii_case(&name));
                out.push_str(ours.map_or(name.as_str(), |n| n.0));
            }
            match c {
                '"' => {
                    in_text = true;
                    out.push(c);
                }
                '\'' => {
                    in_quote = true;
                    out.push(c);
                }
                '[' => {
                    // A sheet named in quotes may hold a bracket too.
                    let mut reference = String::new();
                    let mut quoted = false;
                    for d in chars.by_ref() {
                        if d == ']' && !quoted {
                            break;
                        }
                        if d == '\'' {
                            quoted = !quoted;
                        }
                        reference.push(d);
                    }
                    let cells = read_reference(&reference);
                    let cells = cells.as_deref().unwrap_or("#REF!");
                    // Before another : the cells of a table stand in
                    // parentheses, as in a formula.
                    let joined = chars.clone().find(|c| *c != ' ') == Some(':');
                    if joined && cells.contains("::") {
                        out.push_str(&format!("({cells})"));
                    } else {
                        out.push_str(cells);
                    }
                }
                '{' | '}' => {
                    in_array = c == '{';
                    out.push(c);
                }
                ';' if in_array => out.push(','),
                '|' if in_array => out.push(';'),
                '~' => out.push(','),
                _ => out.push(c),
            }
        }
        let read = Self::parse(&out)?;
        Ok(Self {
            expr: with_operators(&read.expr),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_32_formulas_go_to_odf_and_back() {
        let f = Formula::parse("=SUM(A1:$B$2,3)&\"a,b\"").unwrap();
        assert_eq!(f.to_odf(), "of:=SUM([.A1:.$B$2];3)&\"a,b\"");
        assert_eq!(Formula::parse_odf(&f.to_odf()).unwrap(), f);
    }

    /// T108 (T108-references AC-16, AC-17): whole columns and the cells of
    /// other sheets.
    #[test]
    fn t108_other_tables_go_to_odf_and_back() {
        for (formula, file) in [
            ("=SUM(C:C)", "of:=SUM([.C:.C])"),
            ("=SUM(B:$C)*A1", "of:=SUM([.B:.$C])*[.A1]"),
            ("=SUM(2:6)", "of:=SUM([.2:.6])"),
            ("=Table 2::B5+1", "of:=[$'Table 2'.B5]+1"),
            (
                "=SUM('R&D: ''26'::$B$5:C6,2)",
                "of:=SUM([$'R&D: ''26'.$B$5:.C6];2)",
            ),
            ("=SUM(T::C:D)", "of:=SUM([$'T'.C:.D])"),
            (
                "=S::T::Price*2",
                "of:=BR.COM.BRAHM.DESK.OF(\"S\";\"T\";'Price')*2",
            ),
            (
                "=T::A1#",
                "of:=BR.COM.BRAHM.DESK.OF(\"T\";BR.COM.BRAHM.DESK.SPILLED([.A1]))",
            ),
            (
                "='file:///x [1].ods'::Sheet 1::A1",
                "of:=['file:///x [1].ods'#$'Sheet 1'.A1]",
            ),
        ] {
            let read = Formula::parse(formula).unwrap();
            assert_eq!(read.to_odf(), file, "{formula}");
            assert_eq!(Formula::parse_odf(file).unwrap(), read, "{file}");
        }
        for (file, formula) in [
            ("of:=[Sheet2.A1]+1", "=Sheet2::A1+1"),
            ("of:=SUM([$Sheet2.A1:$Sheet2.B2])", "=SUM(Sheet2::A1:B2)"),
            ("of:=SUM([Sheet2.A1:Sheet4.B2])", "=SUM(#REF!)"),
            ("of:=SUM([.A1:Sheet4.B2])", "=SUM(#REF!)"),
            ("of:=[#REF!.A1]", "=#REF!"),
            ("of:=[]", "=#REF!"),
        ] {
            let read = Formula::parse_odf(file).unwrap().to_string();
            assert_eq!(read, formula, "{file}");
        }
        // A range of another table is one value too in a formula that is no
        // array.
        let one = Formula::parse("=T::A1:A3*2").unwrap().of_one_value();
        assert_eq!(one.to_string(), "=@T::A1:A3*2");
        assert_eq!(one.as_one_value().to_odf(), "of:=[$'T'.A1:.A3]*2");
    }

    #[test]
    fn t107_a_reference_beside_a_colon_has_its_brackets_in_a_file() {
        for (formula, file) in [
            ("=A1:INDEX(B1:B9,2)", "of:=[.A1]:INDEX([.B1:.B9];2)"),
            ("=A1:B2:C3", "of:=[.A1:.B2]:[.C3]"),
            ("=A1:(B1:C1)", "of:=[.A1]:([.B1:.C1])"),
            ("=A1:(C)", "of:=[.A1]:([.C:.C])"),
            ("=C:A1", "of:=[.C:.C]:[.A1]"),
            ("=A1:VSTACK(A2)", "of:=[.A1]:COM.MICROSOFT.VSTACK([.A2])"),
        ] {
            let read = Formula::parse(formula).unwrap();
            assert_eq!(read.to_odf(), file);
            assert_eq!(Formula::parse_odf(file).as_ref(), Ok(&read));
        }
    }

    #[test]
    fn t107_a_formula_that_reads_is_written_so_that_it_reads_again() {
        let at = |n: usize| format!("={}SUM(A1:B1:B^A3)", "@".repeat(n));
        // The fuzz test found the last one: each @ took a parenthesis.
        for formula in [
            "=A1:(B1:C1)",
            "=@(@A1)",
            "=LAMBDA(x,)",
            "=LET(x,,)",
            &at(106),
        ] {
            let read = Formula::parse(formula).unwrap();
            assert_eq!(Formula::parse(&read.to_string()).as_ref(), Ok(&read));
            assert_eq!(Formula::parse_odf(&read.to_odf()).as_ref(), Ok(&read));
        }
        assert_eq!(Formula::parse(&at(106)).unwrap().to_string().len(), 124);
        // A header where a name stands would read again as the name.
        for formula in ["=LAMBDA(1B,2)", "=LET((f),1,2)"] {
            assert!(Formula::parse(formula).is_err(), "{formula}");
        }
        // A form that is written longer, or deeper, than it was typed is
        // refused at the depth where it would no longer read.
        let call = |n: usize| {
            let (open, close) = ("LAMBDA(".repeat(n), ")(1)".repeat(n));
            format!("={open}1{close}")
        };
        let sums = |n: usize| format!("={}1{}+A1#", "(".repeat(n), "+1)".repeat(n));
        let named = |n: usize| {
            let (open, close) = ("f(".repeat(n), ")".repeat(n));
            format!("=LET(f,LAMBDA(x,x),{open}{close})")
        };
        let forms: [&dyn Fn(usize) -> String; 4] = [&at, &call, &sums, &named];
        for form in forms {
            let mut refused = false;
            for n in 1..300 {
                let Ok(read) = Formula::parse(&form(n)) else {
                    refused = true;
                    continue;
                };
                assert!(!refused, "{}", form(n));
                assert_eq!(Formula::parse(&read.to_string()).as_ref(), Ok(&read));
                assert_eq!(Formula::parse_odf(&read.to_odf()).as_ref(), Ok(&read));
            }
            assert!(refused, "{}", form(1));
        }
    }

    #[test]
    fn t107_a_formula_that_is_no_array_takes_one_cell_of_a_range() {
        for (formula, one) in [
            ("=A1:A3", "=@A1:A3"),
            ("=A1:A3*2-B1:B3", "=@A1:A3*2-@B1:B3"),
            ("=SUM(A1:A3)*SUM(B1:B3+1)", "=SUM(A1:A3)*SUM(@B1:B3+1)"),
            (
                "=SUMPRODUCT(A1:A3*B1:B3)+-A1:A3",
                "=SUMPRODUCT(A1:A3*B1:B3)+-@A1:A3",
            ),
            ("=@A1:A3", "=@A1:A3"),
        ] {
            let read = Formula::parse(formula).unwrap().of_one_value();
            assert_eq!(read.to_string(), one, "{formula}");
            assert_eq!(read.as_one_value().of_one_value(), read);
            assert_eq!(Formula::parse_odf(&read.to_odf()).unwrap(), read);
        }
    }

    #[test]
    fn t107_arrays_and_their_functions_go_to_odf_and_back() {
        for (formula, odf) in [
            (
                "=SORT(FILTER(A1:B3,A1:A3>1),2)",
                "of:=COM.MICROSOFT.SORT(COM.MICROSOFT.FILTER([.A1:.B3];[.A1:.A3]>1);2)",
            ),
            ("=SUM({1,2;3,-4})", "of:=SUM({1;2|3;-4})"),
            ("=AREAS((A1:B2,C3))", "of:=AREAS(([.A1:.B2]~[.C3]))"),
            ("=LET(x,1,x+A1)", "of:=COM.MICROSOFT.LET(x;1;x+[.A1])"),
            (
                "=SUM(A1#)+@B1:B3",
                "of:=SUM(BR.COM.BRAHM.DESK.SPILLED([.A1]))+BR.COM.BRAHM.DESK.SINGLE([.B1:.B3])",
            ),
            ("=FORMULATEXT(A1)", "of:=FORMULA([.A1])"),
        ] {
            let f = Formula::parse(formula).unwrap();
            assert_eq!(f.to_odf(), odf);
            assert_eq!(Formula::parse_odf(odf).unwrap(), f);
        }
    }

    #[test]
    fn a_function_named_like_a_cell_stays_a_function() {
        // LOG10 is also the cell in column LOG, row 10: it was written as
        // [.LOG10](100), which no reader takes (review RV, batch 2).
        let f = Formula::parse("=LOG10(100)+A1").unwrap();
        assert_eq!(f.to_odf(), "of:=LOG10(100)+[.A1]");
        assert_eq!(Formula::parse_odf(&f.to_odf()).unwrap(), f);
    }

    #[test]
    fn t106_functions_of_excel_have_the_name_libreoffice_reads() {
        let f = Formula::parse("=IFS(A1>1,CONCAT(\"IFS(\",B1),TRUE,)").unwrap();
        assert_eq!(
            f.to_odf(),
            "of:=COM.MICROSOFT.IFS([.A1]>1;COM.MICROSOFT.CONCAT(\"IFS(\";[.B1]);TRUE;)"
        );
        assert_eq!(Formula::parse_odf(&f.to_odf()).unwrap(), f);
        // The FDIST of OpenFormula gives the other side.
        let f = Formula::parse("=FDIST(1,2,3)+CHIDIST(1,2)").unwrap();
        assert_eq!(f.to_odf(), "of:=LEGACY.FDIST(1;2;3)+LEGACY.CHIDIST(1;2)");
        assert_eq!(Formula::parse_odf(&f.to_odf()).unwrap(), f);
        // Its CEILING rounds -1.5 to -1, and that of Excel to -2.
        let f = Formula::parse("=CEILING(A1,-1)").unwrap();
        assert_eq!(f.to_odf(), "of:=COM.MICROSOFT.CEILING([.A1];-1)");
        assert_eq!(Formula::parse_odf(&f.to_odf()).unwrap(), f);
        // And its DURATION is that of a bond.
        let f = Formula::parse_odf("of:=DURATION(1;2;3;4;1)").unwrap();
        assert_eq!(f.to_string(), "=BONDDURATION(1,2,3,4,1)");
        assert_eq!(f.to_odf(), "of:=DURATION(1;2;3;4;1)");
        // A name that only ends as one of them is another name.
        for text in ["=DURATION(1)", "=$$DURATION(1)", "=éDURATION(1)"] {
            let f = Formula::parse(text).unwrap();
            assert_eq!(Formula::parse_odf(&f.to_odf()).unwrap(), f);
        }
    }

    #[test]
    fn t106_a_header_named_like_a_function_keeps_its_name() {
        let f = Formula::parse("=SUM('Duration(min)')+DURATION(1)").unwrap();
        assert_eq!(Formula::parse_odf(&f.to_odf()).unwrap(), f);
    }

    #[test]
    fn a_header_with_a_bracket_goes_to_odf_and_back() {
        let f = Formula::parse("=SUM('Preço [R$]')+A1").unwrap();
        assert_eq!(Formula::parse_odf(&f.to_odf()).unwrap(), f);
        assert_eq!(
            Formula::parse_odf("of:=['Plan [1]'.A1]+1")
                .unwrap()
                .to_string(),
            "='Plan [1]'::A1+1"
        );
    }
}
