// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The formats of cells as the data styles of ODF, which other programs
//! write the values by (T084).
//!
//! The pattern of a custom format is the bridge between both: each format
//! of Desk writes by one, and a data style of another program becomes the
//! format whose pattern it is, or a custom one.

use std::cell::OnceCell;
use std::collections::HashMap;

use desk_odf as odf;
use desk_odf::{DataKind, DataPart, DateUnit};
use desk_table::{
    CURRENCIES, CustomFormat, DateStyle, DurationStyle, DurationUnit, Fill, Format,
    FractionPrecision, Locale, Negative, Pattern, PatternKind, Piece, Scale, Section, Space, Test,
    TimeStyle, Value, currency,
};

/// The red of the numbers under zero. LibreOffice shows this one, and
/// leaves out the red that Desk writes with.
const RED: odf::Color = odf::Color {
    r: 0xff,
    g: 0,
    b: 0,
};

/// The longest pattern that a format takes from a file: each cell has its
/// own copy and reads it again.
const MAX_PATTERN: usize = 1024;

/// The letters of the name of a custom format that a file gives, as each
/// cell has its own copy.
const MAX_NAME: usize = 255;

/// A format as a data style, with the styles that take its place for some
/// values and the conditions of these.
#[derive(Debug)]
pub(crate) struct Written {
    /// The style, whose name and maps are still empty.
    pub style: odf::DataStyle,
    /// The conditions and their styles, in order.
    pub maps: Vec<(String, odf::DataStyle)>,
}

fn is_digits(piece: &Piece) -> bool {
    matches!(
        piece,
        Piece::Integers { .. } | Piece::Decimals { .. } | Piece::Fraction(_)
    )
}

/// The section with a minus sign before its digits.
fn with_minus(section: &Section) -> Section {
    let mut section = section.clone();
    let at = section.pieces.iter().position(is_digits).unwrap_or(0);
    section.pieces.insert(at, Piece::Text("-".to_owned()));
    section
}

/// Whether the digits of a section have something before them.
fn has_start(section: &Section) -> bool {
    section.pieces.iter().position(is_digits).unwrap_or(0) > 0
}

fn condition(test: Test, value: f64) -> String {
    let sign = match test {
        Test::Different => "!=",
        test => test.sign(),
    };
    format!("value(){sign}{value}")
}

/// The sections of a pattern with the condition of each, the last for the
/// values that are left. LibreOffice writes the minus sign of a number
/// before all of its text, and writes none in a section that takes only
/// numbers under zero, so that sign is in the text here.
fn conditions(pattern: &Pattern, n: Option<f64>) -> Option<Vec<(Option<String>, Section)>> {
    let by_sign = |section: &Section, under: Section| {
        vec![
            (Some(condition(Test::GreaterOrEqual, 0.0)), section.clone()),
            (None, under),
        ]
    };
    let whole = |section: &Section| {
        if has_start(section) {
            by_sign(section, with_minus(section))
        } else {
            vec![(None, section.clone())]
        }
    };
    let (rules, plain): (Vec<&Section>, Vec<&Section>) = pattern
        .sections
        .iter()
        .partition(|section| section.rule.is_some());
    if rules.is_empty() {
        return Some(match plain[..] {
            [] => return None,
            [one] => whole(one),
            [over, under] => by_sign(over, under.clone()),
            [over, under, zero, ..] => vec![
                (Some(condition(Test::Greater, 0.0)), over.clone()),
                (Some(condition(Test::Less, 0.0)), under.clone()),
                (None, zero.clone()),
            ],
        });
    }
    // The rules that leave a number out write it as it is.
    let rest = plain.first().map_or_else(
        || Section {
            pieces: vec![
                Piece::Integers {
                    digits: 1,
                    fill: Fill::Nothing,
                    separator: false,
                },
                Piece::Decimals {
                    digits: 10,
                    least: 0,
                    spaces: false,
                },
            ],
            ..Section::default()
        },
        |section| (*section).clone(),
    );
    // LibreOffice takes two conditions: with more, the cell has the format
    // that its value has now.
    if rules.len() > 2 {
        let n = n.unwrap_or(0.0);
        let holds = |section: &&&Section| section.rule.is_some_and(|(test, v)| test.holds(n, v));
        let section = rules.iter().find(holds).map_or(rest, |s| (*s).clone());
        return Some(if section.has_own_sign() {
            by_sign(&section, section.clone())
        } else {
            whole(&section)
        });
    }
    let rule = |at: usize| rules.get(at).and_then(|section| section.rule);
    let of_zero = [rule(0), rule(1)]
        .into_iter()
        .flatten()
        .all(|(_, value)| value == 0.0);
    // Whether LibreOffice writes no sign in the first section, and in the
    // second.
    let (first, second) = match (rule(0).map(|r| r.0), rule(1).map(|r| r.0)) {
        _ if !of_zero => (false, false),
        (Some(Test::Less), other) => (
            !matches!(
                other,
                Some(Test::Less | Test::LessOrEqual | Test::Different)
            ),
            false,
        ),
        (Some(Test::LessOrEqual), other) => (matches!(other, None | Some(Test::Greater)), false),
        (Some(Test::Greater | Test::GreaterOrEqual), other) => {
            (false, matches!(other, None | Some(Test::Less)))
        }
        _ => (false, false),
    };
    let under = |section: &Section, bare: bool| {
        if bare && !section.has_own_sign() && n != Some(0.0) {
            with_minus(section)
        } else {
            section.clone()
        }
    };
    let mut out: Vec<(Option<String>, Section)> = Vec::new();
    for (at, section) in rules.iter().enumerate() {
        let (test, value) = section.rule?;
        let bare = if at == 0 { first } else { second };
        out.push((Some(condition(test, value)), under(section, bare)));
    }
    out.push((None, under(&rest, second && rules.len() == 1)));
    Some(out)
}

/// Adds text, to the text before it when there is some.
fn push(parts: &mut Vec<DataPart>, text: &str) {
    if let Some(DataPart::Text(before)) = parts.last_mut() {
        before.push_str(text);
    } else if !text.is_empty() {
        parts.push(DataPart::Text(text.to_owned()));
    }
}

fn space(space: Space) -> &'static str {
    match space {
        Space::Narrow => "\u{2009}",
        Space::Normal | Space::Flexible => " ",
        Space::Wide => "\u{2003}",
    }
}

/// The parts around the digits of a number. The standard has one symbol of
/// a currency, and one place on each side that fills the cell.
fn around(pieces: &[Piece], symbol: &mut bool, out: &mut Vec<DataPart>) -> Option<()> {
    let mut fill = true;
    for piece in pieces {
        match piece {
            Piece::Text(text) => push(out, text),
            Piece::Currency(sign) if std::mem::take(symbol) => {
                out.push(DataPart::Currency(sign.clone()));
            }
            Piece::Currency(sign) => push(out, sign),
            Piece::Space(Space::Flexible) if std::mem::take(&mut fill) => {
                out.push(DataPart::Fill(" ".to_owned()));
            }
            Piece::Space(own) => push(out, space(*own)),
            Piece::Scale(scale) if *scale != Scale::Scientific => push(out, scale.sign()),
            _ => return None,
        }
    }
    Some(())
}

/// The digits of a number. None when the standard has no place for what is
/// among them.
fn digits(pieces: &[Piece], factor: f64, scientific: bool) -> Option<DataPart> {
    if let [whole @ .., Piece::Fraction(precision)] = pieces {
        let least_integers = match whole {
            [] => None,
            [Piece::Integers { .. }, rest @ ..]
                if rest.iter().all(|p| *p == Piece::Space(Space::Normal)) =>
            {
                Some(0)
            }
            _ => return None,
        };
        let (count, value) = match precision {
            FractionPrecision::UpTo(digits) => (u32::from(*digits), None),
            FractionPrecision::Exactly(under) => {
                let count = under.saturating_sub(1).max(1).ilog10() + 1;
                (count, Some(u32::from(*under)))
            }
        };
        return Some(DataPart::Fraction {
            least_integers,
            numerator: count,
            denominator: count,
            value,
        });
    }
    let (whole, decimals, least) = match pieces {
        [whole @ .., Piece::Decimals { digits, least, .. }] => (whole, *digits, *least),
        whole => (whole, 0, 0),
    };
    let (mut grouping, mut least_integers, mut after) = (false, 0, 0);
    let mut texts: Vec<(u32, String)> = Vec::new();
    // From the last digit, as the standard counts them.
    for piece in whole.iter().rev() {
        let text = match piece {
            Piece::Integers {
                digits,
                fill,
                separator,
            } => {
                after += digits;
                if *fill == Fill::Zeros {
                    least_integers = after;
                }
                grouping |= *separator;
                continue;
            }
            Piece::Text(text) => text.as_str(),
            Piece::Space(own) => space(*own),
            _ => return None,
        };
        // Text between the digits and the decimals has no place.
        if after == 0 {
            return None;
        }
        match texts.last_mut() {
            Some((at, later)) if *at == after => later.insert_str(0, text),
            _ => texts.push((after, text.to_owned())),
        }
    }
    if !whole.is_empty() {
        least_integers = least_integers.max(1);
    }
    let least_decimals = (least < decimals).then_some(least);
    if scientific {
        return (texts.is_empty() && !grouping && factor == 1.0).then_some(DataPart::Scientific {
            decimals: Some(decimals),
            least_decimals,
            least_integers,
            least_exponent: 2,
        });
    }
    Some(DataPart::Number {
        decimals: Some(decimals),
        least_decimals,
        least_integers,
        grouping,
        factor: (1.0 / factor).round(),
        texts,
    })
}

/// A section of a number as a data style.
fn number_style(section: &Section) -> Option<odf::DataStyle> {
    let pieces = &section.pieces;
    let first = pieces.iter().position(is_digits).unwrap_or(pieces.len());
    let last = pieces
        .iter()
        .rposition(is_digits)
        .map_or(first, |last| last + 1);
    let (before, rest) = pieces.split_at_checked(first)?;
    let (own, after) = rest.split_at_checked(last - first)?;
    let percent = pieces.contains(&Piece::Scale(Scale::PercentSign));
    let scales = pieces.iter().filter_map(|piece| match piece {
        Piece::Scale(scale) => Some(scale.factor()),
        _ => None,
    });
    let factor: f64 = scales.product::<f64>() / if percent { 100.0 } else { 1.0 };
    // LibreOffice divides by thousands and by nothing else.
    if ![1.0, 1e-3, 1e-6, 1e-9, 1e-12].contains(&factor) || (percent && factor != 1.0) {
        return None;
    }
    let (scientific, after) = match after.split_first() {
        Some((Piece::Scale(Scale::Scientific), after)) => (true, after),
        _ => (false, after),
    };
    let digits = (!own.is_empty())
        .then(|| digits(own, factor, scientific))
        .map_or(Some(None), |digits| digits.map(Some))?;
    let is_number = matches!(digits, Some(DataPart::Number { .. }));
    if percent && !is_number {
        return None;
    }
    let money = pieces.iter().any(|p| matches!(p, Piece::Currency(_)));
    let kind = match (percent, money && is_number) {
        (true, _) => DataKind::Percentage,
        (_, true) => DataKind::Currency,
        _ => DataKind::Number,
    };
    let mut symbol = kind == DataKind::Currency;
    let mut parts = Vec::new();
    around(before, &mut symbol, &mut parts)?;
    parts.extend(digits);
    around(after, &mut symbol, &mut parts)?;
    Some(odf::DataStyle {
        kind,
        color: section.red.then_some(RED),
        parts,
        ..odf::DataStyle::default()
    })
}

/// The pieces of a date or a time as a data style. None with a part that
/// the standard does not have.
fn date_style(pieces: &[Piece], overflows: bool) -> Option<odf::DataStyle> {
    let halves = pieces.iter().any(|p| matches!(p, Piece::Date('a', _)));
    let mut parts: Vec<DataPart> = Vec::new();
    let mut time = true;
    for piece in pieces {
        let (symbol, n) = match piece {
            Piece::Date(symbol, n) => (*symbol, *n),
            Piece::Text(text) => {
                push(&mut parts, text);
                continue;
            }
            _ => return None,
        };
        let (unit, long, textual) = match symbol {
            'y' => (DateUnit::Year, n > 2, false),
            'M' => (DateUnit::Month, n == 2 || n > 3, n > 2),
            'd' => (DateUnit::Day, n > 1, false),
            'E' => (DateUnit::Weekday, n > 3, false),
            'G' => (DateUnit::Era, n > 3, false),
            'w' => (DateUnit::Week, false, false),
            // With the half of the day, the hours go up to 12.
            'H' if !halves => (DateUnit::Hours, n > 1, false),
            'h' | 'K' if halves => (DateUnit::Hours, n > 1, false),
            'm' => (DateUnit::Minutes, n > 1, false),
            's' => (DateUnit::Seconds, n > 1, false),
            'a' => (DateUnit::HalfOfDay, false, false),
            'S' => {
                // The parts of a second are its decimals.
                let Some(DataPart::Text(point)) = parts.pop() else {
                    return None;
                };
                match parts.last_mut() {
                    Some(DataPart::Date {
                        unit: DateUnit::Seconds,
                        decimals,
                        ..
                    }) if matches!(point.as_str(), "." | ",") => *decimals = n,
                    _ => return None,
                }
                continue;
            }
            _ => return None,
        };
        time &= matches!(
            unit,
            DateUnit::Hours | DateUnit::Minutes | DateUnit::Seconds | DateUnit::HalfOfDay
        );
        parts.push(DataPart::Date {
            unit,
            long,
            textual,
            decimals: 0,
        });
    }
    let has_date = parts.iter().any(|p| matches!(p, DataPart::Date { .. }));
    has_date.then_some(odf::DataStyle {
        kind: if time { DataKind::Time } else { DataKind::Date },
        overflows,
        parts,
        ..odf::DataStyle::default()
    })
}

fn text_style(pieces: &[Piece]) -> Option<odf::DataStyle> {
    let mut parts = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Text(text) => push(&mut parts, text),
            Piece::Space(own) => push(&mut parts, space(*own)),
            Piece::CellText => parts.push(DataPart::TextContent),
            _ => return None,
        }
    }
    Some(odf::DataStyle {
        kind: DataKind::Text,
        parts,
        ..odf::DataStyle::default()
    })
}

/// The data style that writes a value of a cell as its format does. None
/// when the standard has none, and the other program chooses.
pub(super) fn export(format: &Format, value: &Value, locale: &Locale) -> Option<Written> {
    let pattern = format.pattern(value, locale)?;
    let pieces = pattern.sections.first().map_or(&[][..], |s| &s.pieces);
    let alone = |style| Written {
        style,
        maps: Vec::new(),
    };
    let mut written = match pattern.kind {
        PatternKind::Text => alone(text_style(pieces)?),
        PatternKind::Date => {
            let length = matches!(value, Value::Duration(_))
                || matches!(format, Format::Duration { .. }) && !matches!(value, Value::Date(_));
            match date_style(pieces, length) {
                Some(style) => alone(style),
                // A date with a part that the standard lacks goes as one
                // with no format.
                None if matches!(value, Value::Date(_)) && *format != Format::Automatic => {
                    return export(&Format::Automatic, value, locale);
                }
                None => return None,
            }
        }
        PatternKind::Number => {
            let n = match value {
                Value::Number(n) => Some(*n),
                _ => None,
            };
            let mut sections = conditions(&pattern, n)?;
            let (_, last) = sections.pop()?;
            let maps = sections.into_iter().map(|(condition, section)| {
                Some((condition.unwrap_or_default(), number_style(&section)?))
            });
            Written {
                maps: maps.collect::<Option<_>>()?,
                style: number_style(&last)?,
            }
        }
    };
    if let Format::Custom(custom) = format {
        written.style.title = Some(custom.name.clone());
    }
    Some(written)
}

/// The code of the currency of a symbol, for `office:currency`.
pub(super) fn currency_code(symbol: &str, locale: &Locale) -> String {
    if symbol == locale.currency {
        return locale.money.to_owned();
    }
    let known = CURRENCIES.iter().find(|c| c.sign == symbol);
    match symbol {
        "$" => "USD",
        other => known.map_or(other, |c| c.code),
    }
    .to_owned()
}

/// The symbol of the currency of a code, or that of the region for none.
pub(super) fn currency_symbol(code: Option<&str>, locale: &Locale) -> String {
    match code {
        None => locale.currency.clone(),
        Some(code) if code == locale.money => locale.currency.clone(),
        Some(code) => currency(code).map_or(code, |c| c.sign).to_owned(),
    }
}

/// The pieces of a data style of numbers.
fn number_pieces(style: &odf::DataStyle) -> Option<Vec<Piece>> {
    let mut out: Vec<Piece> = Vec::new();
    let mut percent = style.kind == DataKind::Percentage;
    let text = |out: &mut Vec<Piece>, text: &str| {
        if !text.is_empty() {
            out.push(Piece::Text(text.to_owned()));
        }
    };
    let decimals = |out: &mut Vec<Piece>, most: Option<u32>, least: Option<u32>| {
        let (digits, least) = match (most, least) {
            (Some(most), least) => (most, least.unwrap_or(most).min(most)),
            (None, _) => (10, 0),
        };
        if digits > 0 {
            out.push(Piece::Decimals {
                digits,
                least,
                spaces: false,
            });
        }
    };
    for part in &style.parts {
        match part {
            DataPart::Text(own) => match own.split_once('%').filter(|_| percent) {
                Some((before, after)) => {
                    percent = false;
                    text(&mut out, before);
                    out.push(Piece::Scale(Scale::PercentSign));
                    text(&mut out, after);
                }
                None => text(&mut out, own),
            },
            DataPart::Fill(_) => out.push(Piece::Space(Space::Flexible)),
            DataPart::Currency(sign) => out.push(Piece::Currency(sign.clone())),
            DataPart::Number {
                decimals: most,
                least_decimals,
                least_integers,
                grouping,
                factor,
                texts,
            } => {
                let mut texts: Vec<&(u32, String)> = texts.iter().collect();
                texts.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
                let first = texts.first().map_or(0, |(at, _)| *at);
                let mut left = (*least_integers).max(first + 1);
                let fill = if *least_integers > 1 {
                    Fill::Zeros
                } else {
                    Fill::Nothing
                };
                let whole = |digits| Piece::Integers {
                    digits,
                    fill,
                    separator: *grouping,
                };
                for (at, own) in texts {
                    // Those at one place, or after the last digit, stay
                    // together.
                    if *at < left && *at > 0 {
                        out.push(whole(left - at));
                        left = *at;
                    }
                    text(&mut out, own);
                }
                out.push(whole(left));
                decimals(&mut out, *most, *least_decimals);
                let scale = [
                    (1e3, Scale::Thousands),
                    (1e6, Scale::Millions),
                    (1e9, Scale::Billions),
                    (1e12, Scale::Trillions),
                ];
                match scale.iter().find(|(divided, _)| divided == factor) {
                    Some((_, scale)) => out.push(Piece::Scale(*scale)),
                    None if *factor == 1.0 => {}
                    None => return None,
                }
            }
            DataPart::Scientific {
                decimals: most,
                least_decimals,
                ..
            } => {
                out.push(Piece::Integers {
                    digits: 1,
                    fill: Fill::Nothing,
                    separator: false,
                });
                decimals(&mut out, *most, *least_decimals);
                out.push(Piece::Scale(Scale::Scientific));
            }
            DataPart::Fraction {
                least_integers,
                denominator,
                value,
                ..
            } => {
                if least_integers.is_some() {
                    out.push(Piece::Integers {
                        digits: 1,
                        fill: Fill::Nothing,
                        separator: false,
                    });
                    out.push(Piece::Space(Space::Normal));
                }
                out.push(Piece::Fraction(match value {
                    Some(under) if *under > 0 => {
                        FractionPrecision::Exactly(u16::try_from(*under).ok()?)
                    }
                    _ => FractionPrecision::UpTo((*denominator).clamp(1, 3) as u8),
                }));
            }
            DataPart::Date { .. } | DataPart::TextContent | DataPart::Boolean => return None,
        }
    }
    if percent {
        out.push(Piece::Scale(Scale::Percent));
    }
    Some(out)
}

/// The pieces of a data style of dates, times or text.
fn other_pieces(style: &odf::DataStyle) -> Option<Vec<Piece>> {
    let halves = style.parts.iter().any(|part| {
        matches!(
            part,
            DataPart::Date {
                unit: DateUnit::HalfOfDay,
                ..
            }
        )
    });
    let mut out: Vec<Piece> = Vec::new();
    for part in &style.parts {
        match part {
            DataPart::Text(text) => out.push(Piece::Text(text.clone())),
            DataPart::Fill(text) => out.push(Piece::Text(text.clone())),
            DataPart::TextContent => out.push(Piece::CellText),
            DataPart::Date {
                unit,
                long,
                textual,
                decimals,
            } => {
                let digits = if *long { 2 } else { 1 };
                let (symbol, n) = match unit {
                    DateUnit::Era => ('G', 1),
                    DateUnit::Year => ('y', digits * 2),
                    DateUnit::Month if *textual => ('M', digits + 2),
                    DateUnit::Month => ('M', digits),
                    DateUnit::Week => ('w', 1),
                    DateUnit::Weekday => ('E', digits + 2),
                    DateUnit::Day => ('d', digits),
                    DateUnit::Hours if halves => ('h', digits),
                    DateUnit::Hours => ('H', digits),
                    DateUnit::Minutes => ('m', digits),
                    DateUnit::Seconds => ('s', digits),
                    DateUnit::HalfOfDay => ('a', 1),
                    DateUnit::Quarter => return None,
                };
                out.push(Piece::Date(symbol, n));
                if *decimals > 0 {
                    out.push(Piece::Text(".".to_owned()));
                    out.push(Piece::Date('S', *decimals));
                }
            }
            _ => return None,
        }
    }
    Some(out)
}

/// The condition of a map of a data style of numbers.
fn read_condition(condition: &str) -> Option<(Test, f64)> {
    let rest = condition.trim().strip_prefix("value()")?.trim_start();
    let signs = [
        ("<=", Test::LessOrEqual),
        (">=", Test::GreaterOrEqual),
        ("!=", Test::Different),
        ("<>", Test::Different),
        ("<", Test::Less),
        (">", Test::Greater),
        ("=", Test::Equal),
    ];
    let (test, value) = signs
        .iter()
        .find_map(|(sign, test)| Some((*test, rest.strip_prefix(sign)?)))?;
    let value: f64 = value.trim().parse().ok()?;
    value.is_finite().then_some((test, value))
}

/// The pattern of a data style, whose maps name others.
fn read_pattern<'a>(
    style: &odf::DataStyle,
    named: &dyn Fn(&str) -> Option<&'a odf::DataStyle>,
) -> Option<Pattern> {
    let kind = match style.kind {
        DataKind::Number | DataKind::Currency | DataKind::Percentage => PatternKind::Number,
        DataKind::Date | DataKind::Time => PatternKind::Date,
        DataKind::Text => PatternKind::Text,
        DataKind::Boolean => return None,
    };
    if kind != PatternKind::Number {
        let section = Section {
            pieces: other_pieces(style)?,
            ..Section::default()
        };
        return Some(Pattern {
            kind,
            sections: vec![section],
        });
    }
    let section = |style: &odf::DataStyle| {
        Some(Section {
            rule: None,
            red: (style.color).is_some_and(|c| c.r > 0xa0 && c.g < 0x60 && c.b < 0x60),
            pieces: number_pieces(style)?,
        })
    };
    let mut rules = Vec::new();
    // LibreOffice writes two at most.
    for map in style.maps.iter().take(8) {
        if let Some(rule) = read_condition(&map.condition)
            && let Some(own) = named(&map.style)
        {
            rules.push((rule, section(own)?));
        }
    }
    let rest = section(style)?;
    let sections = if rules.is_empty() {
        // LibreOffice writes the minus sign before all of the text.
        if has_start(&rest) {
            let mut under = rest.clone();
            under.pieces.insert(0, Piece::Text("-".to_owned()));
            vec![rest, under]
        } else {
            vec![rest]
        }
    } else {
        // Conditions that only part the numbers by their sign are the
        // sections of every spreadsheet.
        let of = |n: f64| {
            let place = rules
                .iter()
                .position(|((test, value), _)| test.holds(n, *value));
            place.unwrap_or(rules.len())
        };
        let (over, under, zero) = (of(1.0), of(-1.0), of(0.0));
        let at_zero = rules.iter().all(|((_, value), _)| *value == 0.0);
        let at = |place: usize| rules.get(place).map_or(&rest, |(_, s)| s).clone();
        if at_zero && over != under {
            let mut sections = vec![at(over), at(under)];
            if zero != over {
                sections.push(at(zero));
            }
            sections
        } else {
            let with_rule = |(rule, section): &((Test, f64), Section)| Section {
                rule: Some(*rule),
                ..section.clone()
            };
            let mut sections: Vec<Section> = rules.iter().map(with_rule).collect();
            sections.push(rest.clone());
            sections
        }
    };
    Some(Pattern { kind, sections })
}

/// What a pattern has in common with those that write the same: a space is
/// one in the text or by itself, and so is one that no line breaks at.
fn key(pattern: &Pattern) -> String {
    let mut out = String::new();
    for section in &pattern.sections {
        out += &format!("\n{:?} {}", section.rule, section.red);
        for piece in &section.pieces {
            match piece {
                Piece::Text(text) => out += &text.replace('\u{a0}', " "),
                Piece::Space(Space::Normal) => out.push(' '),
                // How many digits it has shows only when a fill takes their place.
                Piece::Integers {
                    fill: Fill::Nothing,
                    separator,
                    ..
                } => out += &format!("\t{separator}\t"),
                piece => out += &format!("\t{piece:?}\t"),
            }
        }
    }
    out
}

/// The number format of Desk that a pattern is.
fn number_format(pattern: &Pattern, locale: &Locale) -> Option<Format> {
    let written = key(pattern);
    let pieces = &pattern.sections.first()?.pieces;
    let (mut decimals, mut thousands, mut symbol) = (Some(0), false, None);
    let mut fraction = None;
    for piece in pieces {
        match piece {
            Piece::Decimals { digits, .. } => decimals = u8::try_from(*digits).ok(),
            Piece::Integers { separator, .. } => thousands = *separator,
            Piece::Currency(sign) => symbol = Some(sign.clone()),
            Piece::Fraction(precision) => fraction = Some(*precision),
            _ => {}
        }
    }
    let accounting = pieces.contains(&Piece::Space(Space::Flexible));
    let of = |negative: Negative| {
        if let Some(symbol) = &symbol {
            Format::Currency {
                symbol: symbol.clone(),
                decimals,
                thousands,
                negative,
                accounting,
            }
        } else if let Some(precision) = fraction {
            Format::Fraction { precision }
        } else if pieces.contains(&Piece::Scale(Scale::PercentSign)) {
            Format::Percent {
                decimals,
                thousands,
                negative,
            }
        } else if pieces.contains(&Piece::Scale(Scale::Scientific)) {
            Format::Scientific { decimals }
        } else {
            Format::Number {
                decimals,
                thousands,
                negative,
            }
        }
    };
    [
        Negative::Minus,
        Negative::Red,
        Negative::Parentheses,
        Negative::RedParentheses,
    ]
    .map(of)
    .into_iter()
    .find(|format| {
        let own = format.pattern(&Value::Empty, locale);
        own.is_some_and(|own| key(&own) == written)
    })
}

/// The forms of the date and time of Desk, by what their patterns have in
/// common with those that write the same.
pub(crate) type DateForms = HashMap<String, Format>;

fn date_forms(locale: &Locale) -> DateForms {
    let dates = [DateStyle::Short, DateStyle::None]
        .into_iter()
        .chain(DateStyle::FORMS);
    let mut forms = DateForms::new();
    for date in dates {
        for time in [TimeStyle::None].into_iter().chain(TimeStyle::FORMS) {
            let format = Format::DateTime { date, time };
            // Two forms that a language writes alike are the first.
            if let Some(own) = format.pattern(&Value::Empty, locale) {
                forms.entry(key(&own)).or_insert(format);
            }
        }
    }
    forms
}

/// The format of a data style. A time without its half of the day is a
/// length, as those of LibreOffice are both, unless `of_dates` says that
/// the value has a date and the style writes no more than its time. `forms`
/// keeps the forms of the date from one style to the next.
pub(super) fn import<'a>(
    style: &odf::DataStyle,
    named: &dyn Fn(&str) -> Option<&'a odf::DataStyle>,
    of_dates: bool,
    forms: &OnceCell<DateForms>,
    locale: &Locale,
) -> Option<Format> {
    // Numbers as they are typed: the General format of LibreOffice.
    if let [
        DataPart::Number {
            decimals: None,
            grouping: false,
            texts,
            ..
        },
    ] = &style.parts[..]
        && style.kind == DataKind::Number
        && style.maps.is_empty()
        && texts.is_empty()
    {
        return Some(Format::Automatic);
    }
    let has = |wanted: DateUnit| {
        let is = |part: &DataPart| matches!(part, DataPart::Date { unit, .. } if *unit == wanted);
        style.parts.iter().any(is)
    };
    if style.kind == DataKind::Time && (style.overflows || !of_dates) && !has(DateUnit::HalfOfDay) {
        let units = match (has(DateUnit::Hours), has(DateUnit::Seconds)) {
            (true, false) => Some((DurationUnit::Hours, DurationUnit::Minutes)),
            (false, true) => Some((DurationUnit::Minutes, DurationUnit::Seconds)),
            _ => None,
        };
        return Some(Format::Duration {
            style: DurationStyle::Clock,
            units,
        });
    }
    let pattern = read_pattern(style, named)?;
    format_of(&pattern, style.title.as_deref(), forms, locale)
}

/// The format of Desk that a pattern of a file is: one of its own, or a custom
/// one with a name, or with the pattern for its name.
pub(crate) fn format_of(
    pattern: &Pattern,
    name: Option<&str>,
    forms: &OnceCell<DateForms>,
    locale: &Locale,
) -> Option<Format> {
    let written = pattern.write();
    if written.is_empty() || written.len() > MAX_PATTERN {
        return None;
    }
    let own = match pattern.kind {
        PatternKind::Number => number_format(pattern, locale),
        PatternKind::Date => {
            let forms = forms.get_or_init(|| date_forms(locale));
            forms.get(&key(pattern)).cloned()
        }
        PatternKind::Text => (key(pattern) == key(&Pattern::read("@"))).then_some(Format::Text),
    };
    own.or_else(|| {
        let name = name.unwrap_or(&written);
        Some(Format::Custom(CustomFormat {
            name: name.chars().take(MAX_NAME).collect(),
            pattern: written.as_str().into(),
        }))
    })
}
