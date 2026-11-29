// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The formulas of the cells of a table of the current Pages, from the
//! list of formulas of the table (field 6 of its cells, a list of type
//! 3 or 5 whose entries hold the formula in field 5).
//!
//! A formula is its tokens in reverse Polish order (field 1 → 1), each
//! of a type (1): the operators 1 to 15 (`+ - * / ^ & > >= < <= = <>`,
//! a minus or plus sign and a percent), a range of two references (29
//! and 45), a function (16: its number, 2, and how many arguments it
//! takes, 3), a number (17, in field 4), a truth value (18, in 5), a text
//! (19, in 6), an empty argument (22 and 23), parentheses (25: around how
//! many, 13), and a reference (36: the column, 26, and the row, 27, each
//! an offset from the cell of the formula, 1, unless absolute, 2). The
//! numbers of the types and of the functions are those that the import
//! filter of LibreOffice reads (D-011).

use crate::iwa::proto::Message;

/// The longest formula that is read, in tokens.
const MAX_TOKENS: usize = 4096;

/// The name of a column, from 0: A, B, …, Z, AA.
fn column_name(mut column: u32) -> String {
    let mut name = Vec::new();
    loop {
        name.push(b'A' + (column % 26) as u8);
        if column < 26 {
            break;
        }
        column = column / 26 - 1;
    }
    name.reverse();
    String::from_utf8(name).unwrap_or_default()
}

/// One coordinate of a reference, from the cell of the formula at `at`.
fn coordinate(message: Option<Message<'_>>, at: u32) -> Option<(u32, bool)> {
    let message = message?;
    let value = message.sint(1)?;
    let absolute = message.bool(2) == Some(true);
    let index = if absolute {
        value
    } else {
        i64::from(at).checked_add(value)?
    };
    Some((u32::try_from(index).ok()?, absolute))
}

/// How tightly a part of a formula binds, as the engine reads it: a part
/// that binds less than the operator around it is put in parentheses.
mod bind {
    /// `= <> < <= > >=`.
    pub const COMPARE: u8 = 1;
    /// `&`.
    pub const CONCAT: u8 = 2;
    /// `+ -`.
    pub const ADD: u8 = 3;
    /// `* /`.
    pub const MULTIPLY: u8 = 4;
    /// `^`.
    pub const POWER: u8 = 5;
    /// A minus or plus sign.
    pub const SIGN: u8 = 6;
    /// A percent.
    pub const PERCENT: u8 = 7;
    /// A range of two references.
    pub const RANGE: u8 = 8;
    /// A value, a reference, a function or parentheses.
    pub const ATOM: u8 = 9;
}

/// A part in parentheses when it binds less than `at least`.
fn wrapped((text, binds): (String, u8), at_least: u8) -> String {
    if binds < at_least {
        format!("({text})")
    } else {
        text
    }
}

/// The text of a formula, with its `=`, for the cell at `row` and
/// `column`; none when a token is not known, when the formula names
/// another table or a cell beyond the last, or when it is longer than
/// [`MAX_TOKENS`].
pub(super) fn formula(message: Message<'_>, row: u32, column: u32) -> Option<String> {
    // Each part with how tightly it binds.
    let mut stack: Vec<(String, u8)> = Vec::new();
    let tokens = message.message(1)?;
    let mut count = 0;
    for token in tokens.messages(1) {
        count += 1;
        if count > MAX_TOKENS {
            return None;
        }
        let kind = token.uint(1)?;
        match kind {
            1..=12 => {
                let b = stack.pop()?;
                let a = stack.pop()?;
                let (op, binds) = match kind {
                    1 => ("+", bind::ADD),
                    2 => ("-", bind::ADD),
                    3 => ("*", bind::MULTIPLY),
                    4 => ("/", bind::MULTIPLY),
                    5 => ("^", bind::POWER),
                    6 => ("&", bind::CONCAT),
                    7 => (">", bind::COMPARE),
                    8 => (">=", bind::COMPARE),
                    9 => ("<", bind::COMPARE),
                    10 => ("<=", bind::COMPARE),
                    11 => ("=", bind::COMPARE),
                    _ => ("<>", bind::COMPARE),
                };
                // From left to right: the right part binds more.
                let text = format!("{}{op}{}", wrapped(a, binds), wrapped(b, binds + 1));
                stack.push((text, binds));
            }
            29 | 45 => {
                let b = stack.pop()?;
                let a = stack.pop()?;
                // Only references make a range.
                if a.1 != bind::ATOM || b.1 != bind::ATOM {
                    return None;
                }
                stack.push((format!("{}:{}", a.0, b.0), bind::RANGE));
            }
            13 | 14 => {
                let a = stack.pop()?;
                let sign = if kind == 13 { "-" } else { "+" };
                stack.push((format!("{sign}{}", wrapped(a, bind::SIGN)), bind::SIGN));
            }
            15 => {
                let a = stack.pop()?;
                stack.push((format!("{}%", wrapped(a, bind::PERCENT)), bind::PERCENT));
            }
            16 => {
                let number = u32::try_from(token.uint(2)?).ok()?;
                let name = FUNCTIONS
                    .binary_search_by_key(&number, |(n, _)| *n)
                    .ok()
                    .and_then(|i| FUNCTIONS.get(i))?
                    .1;
                let count = usize::try_from(token.uint(3)?).ok()?;
                let args: Vec<String> = stack
                    .split_off(stack.len().checked_sub(count)?)
                    .into_iter()
                    .map(|(text, _)| text)
                    .collect();
                let text = match (name, args.as_slice()) {
                    // The engine reads them as values.
                    ("TRUE" | "FALSE", []) => name.to_owned(),
                    _ => format!("{name}({})", args.join(",")),
                };
                stack.push((text, bind::ATOM));
            }
            17 => {
                let value = token.double(4).filter(|v| v.is_finite())?;
                let binds = if value < 0.0 { bind::SIGN } else { bind::ATOM };
                stack.push((value.to_string(), binds));
            }
            18 => stack.push((
                if token.bool(5)? { "TRUE" } else { "FALSE" }.into(),
                bind::ATOM,
            )),
            19 => {
                let text = token.string(6)?;
                stack.push((format!("\"{}\"", text.replace('"', "\"\"")), bind::ATOM));
            }
            22 | 23 => stack.push((String::new(), bind::ATOM)),
            25 => {
                let count = usize::try_from(token.uint(13)?).ok()?;
                let args: Vec<String> = stack
                    .split_off(stack.len().checked_sub(count)?)
                    .into_iter()
                    .map(|(text, _)| text)
                    .collect();
                stack.push((format!("({})", args.join(",")), bind::ATOM));
            }
            // Separators and the bounds of arguments.
            32..=35 => {}
            36 => {
                // A cell of another table (its UUID, 28) is not read.
                if token.message(28).is_some() {
                    return None;
                }
                let (col, col_abs) = coordinate(token.message(26), column)?;
                let (r, row_abs) = coordinate(token.message(27), row)?;
                let dollar = |abs: bool| if abs { "$" } else { "" };
                stack.push((
                    format!(
                        "{}{}{}{}",
                        dollar(col_abs),
                        column_name(col),
                        dollar(row_abs),
                        r.checked_add(1)?
                    ),
                    bind::ATOM,
                ));
            }
            _ => return None,
        }
    }
    match stack.as_slice() {
        [(only, _)] => Some(format!("={only}")),
        _ => None,
    }
}

/// The functions by their numbers, in order.
const FUNCTIONS: &[(u32, &str)] = &[
    (1, "ABS"),
    (2, "ACCRINT"),
    (3, "ACCRINTM"),
    (4, "ACOS"),
    (5, "ACOSH"),
    (6, "ADDRESS"),
    (7, "AND"),
    (8, "AREAS"),
    (9, "ASIN"),
    (10, "ASINH"),
    (11, "ATAN"),
    (12, "ATAN2"),
    (13, "ATANH"),
    (14, "AVEDEV"),
    (15, "AVERAGE"),
    (16, "AVERAGEA"),
    (17, "CEILING"),
    (18, "CHAR"),
    (19, "CHOOSE"),
    (20, "CLEAN"),
    (21, "CODE"),
    (22, "COLUMN"),
    (23, "COLUMNS"),
    (24, "COMBIN"),
    (25, "CONCATENATE"),
    (26, "CONFIDENCE"),
    (27, "CORREL"),
    (28, "COS"),
    (29, "COSH"),
    (30, "COUNT"),
    (31, "COUNTA"),
    (32, "COUNTBLANK"),
    (33, "COUNTIF"),
    (34, "COUPDAYBS"),
    (35, "COUPDAYS"),
    (36, "COUPDAYSNC"),
    (37, "COUPNUM"),
    (38, "COVAR"),
    (39, "DATE"),
    (40, "DATEDIF"),
    (41, "DAY"),
    (42, "DB"),
    (43, "DDB"),
    (44, "DEGREES"),
    (45, "DISC"),
    (46, "DOLLAR"),
    (47, "EDATE"),
    (48, "EVEN"),
    (49, "EXACT"),
    (50, "EXP"),
    (51, "FACT"),
    (52, "FALSE"),
    (53, "FIND"),
    (54, "FIXED"),
    (55, "FLOOR"),
    (56, "FORECAST"),
    (57, "FREQUENCY"),
    (58, "GCD"),
    (59, "HLOOKUP"),
    (60, "HOUR"),
    (61, "HYPERLINK"),
    (62, "IF"),
    (63, "INDEX"),
    (64, "INDIRECT"),
    (65, "INT"),
    (66, "INTERCEPT"),
    (67, "IPMT"),
    (68, "IRR"),
    (69, "ISBLANK"),
    (70, "ISERROR"),
    (71, "ISEVEN"),
    (72, "ISODD"),
    (73, "ISPMT"),
    (74, "LARGE"),
    (75, "LCM"),
    (76, "LEFT"),
    (77, "LEN"),
    (78, "LN"),
    (79, "LOG"),
    (80, "LOG10"),
    (81, "LOOKUP"),
    (82, "LOWER"),
    (83, "MATCH"),
    (84, "MAX"),
    (85, "MAXA"),
    (86, "MEDIAN"),
    (87, "MID"),
    (88, "MIN"),
    (89, "MINA"),
    (90, "MINUTE"),
    (91, "MIRR"),
    (92, "MOD"),
    (93, "MODE"),
    (94, "MONTH"),
    (95, "MROUND"),
    (96, "NOT"),
    (97, "NOW"),
    (98, "NPER"),
    (99, "NPV"),
    (100, "ODD"),
    (101, "OFFSET"),
    (102, "OR"),
    (103, "PERCENTILE"),
    (104, "PI"),
    (105, "PMT"),
    (106, "POISSON"),
    (107, "POWER"),
    (108, "PPMT"),
    (109, "PRICE"),
    (110, "PRICEDISC"),
    (111, "PRICEMAT"),
    (112, "PROB"),
    (113, "PRODUCT"),
    (114, "PROPER"),
    (115, "PV"),
    (116, "QUOTIENT"),
    (117, "RADIANS"),
    (118, "RAND"),
    (119, "RANDBETWEEN"),
    (120, "RANK"),
    (121, "RATE"),
    (122, "REPLACE"),
    (123, "REPT"),
    (124, "RIGHT"),
    (125, "ROMAN"),
    (126, "ROUND"),
    (127, "ROUNDDOWN"),
    (128, "ROUNDUP"),
    (129, "ROW"),
    (130, "ROWS"),
    (131, "SEARCH"),
    (132, "SECOND"),
    (133, "SIGN"),
    (134, "SIN"),
    (135, "SINH"),
    (136, "SLN"),
    (137, "SLOPE"),
    (138, "SMALL"),
    (139, "SQRT"),
    (140, "STDEV"),
    (141, "STDEVA"),
    (142, "STDEVP"),
    (143, "STDEVPA"),
    (144, "SUBSTITUTE"),
    (145, "SUMIF"),
    (146, "SUMPRODUCT"),
    (147, "SUMSQ"),
    (148, "SYD"),
    (149, "T"),
    (150, "TAN"),
    (151, "TANH"),
    (152, "TIME"),
    (153, "TIMEVALUE"),
    (154, "TODAY"),
    (155, "TRIM"),
    (156, "TRUE"),
    (157, "TRUNC"),
    (158, "UPPER"),
    (159, "VALUE"),
    (160, "VAR"),
    (161, "VARA"),
    (162, "VARP"),
    (163, "VARPA"),
    (164, "VDB"),
    (165, "VLOOKUP"),
    (166, "WEEKDAY"),
    (167, "YEAR"),
    (168, "SUM"),
    (185, "EFFECT"),
    (186, "NOMINAL"),
    (187, "NORMDIST"),
    (188, "NORMSDIST"),
    (189, "NORMINV"),
    (190, "NORMSINV"),
    (191, "YIELD"),
    (192, "YIELDDISC"),
    (193, "YIELDMAT"),
    (194, "BONDDURATION"),
    (195, "BONDMDURATION"),
    (196, "ERF"),
    (197, "ERFC"),
    (198, "STANDARDIZE"),
    (199, "INTRATE"),
    (200, "RECEIVED"),
    (201, "CUMIPMT"),
    (202, "CUMPRINC"),
    (203, "EOMONTH"),
    (204, "WORKDAY"),
    (205, "MONTHNAME"),
    (206, "WEEKNUM"),
    (207, "DUR2HOURS"),
    (208, "DUR2MINUTES"),
    (209, "DUR2SECONDS"),
    (210, "DUR2DAYS"),
    (211, "DUR2WEEKS"),
    (212, "DURATION"),
    (213, "EXPONDIST"),
    (214, "YEARFRAC"),
    (215, "ZTEST"),
    (216, "SUMX2MY2"),
    (217, "SUMX2PY2"),
    (218, "SUMXMY2"),
    (219, "SQRTPI"),
    (220, "TRANSPOSE"),
    (221, "DEVSQ"),
    (222, "FV"),
    (223, "DELTA"),
    (224, "FACTDOUBLE"),
    (225, "GESTEP"),
    (226, "PERCENTRANK"),
    (227, "GAMMALN"),
    (228, "DATEVALUE"),
    (229, "GAMMADIST"),
    (230, "GAMMAINV"),
    (231, "SUMIFS"),
    (232, "AVERAGEIFS"),
    (233, "COUNTIFS"),
    (234, "AVERAGEIF"),
    (235, "IFERROR"),
    (236, "DAYNAME"),
    (237, "BESSELJ"),
    (238, "BESSELY"),
    (239, "LOGNORMDIST"),
    (240, "LOGINV"),
    (241, "TDIST"),
    (242, "BINOMDIST"),
    (243, "NEGBINOMDIST"),
    (244, "FDIST"),
    (245, "PERMUT"),
    (246, "CHIDIST"),
    (247, "CHITEST"),
    (248, "TTEST"),
    (249, "QUARTILE"),
    (250, "MULTINOMIAL"),
    (251, "CRITBINOM"),
    (252, "BASETONUM"),
    (253, "NUMTOBASE"),
    (254, "TINV"),
    (255, "CONVERT"),
    (256, "CHIINV"),
    (257, "FINV"),
    (258, "BETADIST"),
    (259, "BETAINV"),
    (260, "NETWORKDAYS"),
    (261, "DAYS360"),
    (262, "HARMEAN"),
    (263, "GEOMEAN"),
    (264, "DEC2HEX"),
    (265, "DEC2BIN"),
    (266, "DEC2OCT"),
    (267, "BIN2HEX"),
    (268, "BIN2DEC"),
    (269, "BIN2OCT"),
    (270, "OCT2BIN"),
    (271, "OCT2DEC"),
    (272, "OCT2HEX"),
    (273, "HEX2BIN"),
    (274, "HEX2DEC"),
    (275, "HEX2OCT"),
    (276, "LINEST"),
    (277, "DUR2MILLISECONDS"),
    (278, "STRIPDURATION"),
    (286, "SERIESSUM"),
    (287, "POLYNOMIAL"),
    (288, "WEIBULL"),
    (297, "PLAINTEXT"),
    (298, "STOCK"),
    (299, "STOCKH"),
    (300, "CURRENCY"),
    (301, "CURRENCYH"),
    (302, "CURRENCYCONVERT"),
    (303, "CURRENCYCODE"),
    (304, "ISNUMBER"),
    (305, "ISTEXT"),
    (306, "ISDATE"),
    (309, "MAXIFS"),
    (310, "MINIFS"),
    (311, "XIRR"),
    (312, "XNPV"),
    (313, "IFS"),
    (314, "XLOOKUP"),
    (315, "XMATCH"),
    (316, "SUBTOTAL"),
    (317, "COUNTMATCHES"),
    (318, "TEXTBEFORE"),
    (319, "TEXTBETWEEN"),
    (320, "TEXTAFTER"),
    (321, "REGEX"),
    (323, "FORMULATEXT"),
    (324, "REGEX.EXTRACT"),
    (325, "GETPIVOTDATA"),
    (328, "TEXTJOIN"),
    (329, "CONCAT"),
    (330, "BITAND"),
    (331, "BITOR"),
    (332, "BITXOR"),
    (333, "BITLSHIFT"),
    (334, "BITRSHIFT"),
    (335, "ISOWEEKNUM"),
    (336, "SWITCH"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iwa::proto::Writer;

    fn zigzag(v: i64) -> u64 {
        ((v << 1) ^ (v >> 63)) as u64
    }

    fn reference(column: i64, row: i64, absolute: bool) -> Writer {
        let coordinate = |v| Writer::new().uint(1, zigzag(v)).bool(2, absolute);
        Writer::new()
            .uint(1, 36)
            .message(26, &coordinate(column))
            .message(27, &coordinate(row))
    }

    fn read(tokens: &[Writer], row: u32, column: u32) -> Option<String> {
        let list = tokens.iter().fold(Writer::new(), |l, t| l.message(1, t));
        let bytes = Writer::new().message(1, &list).finish();
        formula(Message::new(&bytes), row, column)
    }

    #[test]
    fn formulas_are_written_as_pages_09_writes_them() {
        // SUM(A1:B1), in the third column of the first row.
        let sum = [
            reference(-2, 0, false),
            reference(-1, 0, false),
            Writer::new().uint(1, 29),
            Writer::new().uint(1, 16).uint(2, 168).uint(3, 1),
        ];
        assert_eq!(read(&sum, 0, 2).as_deref(), Some("=SUM(A1:B1)"));
        // $A$1+(2*"x")%: the percent is of the product.
        let mixed = [
            reference(0, 0, true),
            Writer::new().uint(1, 17).double(4, 2.0),
            Writer::new().uint(1, 19).string(6, "x\""),
            Writer::new().uint(1, 3),
            Writer::new().uint(1, 15),
            Writer::new().uint(1, 1),
        ];
        assert_eq!(read(&mixed, 4, 4).as_deref(), Some("=$A$1+(2*\"x\"\"\")%"));
        assert_eq!(column_name(27), "AB");
    }

    #[test]
    fn a_formula_that_cannot_be_read_is_none() {
        // An operator with nothing to work on, a reference before the
        // table, an unknown function and two values left over.
        assert_eq!(read(&[Writer::new().uint(1, 1)], 0, 0), None);
        assert_eq!(read(&[reference(-1, 0, false)], 0, 0), None);
        let unknown = [Writer::new().uint(1, 16).uint(2, 9999).uint(3, 0)];
        assert_eq!(read(&unknown, 0, 0), None);
        let two = [
            Writer::new().uint(1, 17).double(4, 1.0),
            Writer::new().uint(1, 17).double(4, 2.0),
        ];
        assert_eq!(read(&two, 0, 0), None);
        // A cell of another table, and a row beyond the last.
        let other = [reference(0, 0, true).message(28, &Writer::new().uint(1, 7))];
        assert_eq!(read(&other, 0, 0), None);
        assert_eq!(read(&[reference(0, i64::from(u32::MAX), true)], 0, 0), None);
        // Longer than is read.
        let long = vec![Writer::new().uint(1, 32); MAX_TOKENS + 1];
        assert_eq!(read(&long, 0, 0), None);
    }

    #[test]
    fn parentheses_keep_the_order_of_the_tokens() {
        let number = |v: f64| Writer::new().uint(1, 17).double(4, v);
        let op = |k: u64| Writer::new().uint(1, k);
        // (1+2)*3, 1-(2-3), -(2^2) and 2^3^4 read left to right.
        let product = [number(1.0), number(2.0), op(1), number(3.0), op(3)];
        assert_eq!(read(&product, 0, 0).as_deref(), Some("=(1+2)*3"));
        let minus = [number(1.0), number(2.0), number(3.0), op(2), op(2)];
        assert_eq!(read(&minus, 0, 0).as_deref(), Some("=1-(2-3)"));
        let sign = [number(2.0), number(2.0), op(5), op(13)];
        assert_eq!(read(&sign, 0, 0).as_deref(), Some("=-(2^2)"));
        let power = [number(2.0), number(3.0), op(5), number(4.0), op(5)];
        assert_eq!(read(&power, 0, 0).as_deref(), Some("=2^3^4"));
        // TRUE() is the value TRUE.
        let truth = [Writer::new().uint(1, 16).uint(2, 156).uint(3, 0)];
        assert_eq!(read(&truth, 0, 0).as_deref(), Some("=TRUE"));
    }
}
