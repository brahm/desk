// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The codes of the formats of numbers in the files of Office (B-366), as
//! `#,##0.00` and `d/m/yyyy`. Those of numbers are the patterns of Desk, but
//! for a few signs; those of dates have letters of their own.

use std::cell::OnceCell;

use desk_table::{Format, Locale, Pattern, PatternKind, Piece, Section};

use crate::odt::data_styles::{DateForms, format_of};

/// The longest code that is read.
const MAX_CODE: usize = 1024;

/// The code of a format, for numbers as large as `like`, with a text before and
/// one after them; none for one that Office has no code for.
pub(crate) fn code(
    format: &Format,
    like: f64,
    (before, after): (&str, &str),
    locale: &Locale,
) -> Option<String> {
    let mut pattern = format.pattern(&format.value_of(like), locale)?;
    for section in &mut pattern.sections {
        // Between the signs that the section writes.
        let sign = |piece: &Piece| matches!(piece, Piece::Text(text) if ["-", "(", ")"].contains(&text.as_str()));
        let pieces = &mut section.pieces;
        let end = pieces.len() - pieces.iter().rev().take_while(|p| sign(p)).count();
        let start = pieces.iter().take_while(|p| sign(p)).count().min(end);
        let text = |text: &str| (!text.is_empty()).then(|| Piece::Text(text.to_owned()));
        pieces.splice(end..end, text(after));
        pieces.splice(start..start, text(before));
    }
    match pattern.kind {
        PatternKind::Number => number_code(&pattern),
        PatternKind::Date => date_code(pattern.sections.first()?),
        PatternKind::Text => Some("@".to_owned()),
    }
}

/// What Desk writes in a pattern for each scale, which in Office is a comma after
/// the digits for each thousand that a number leaves out.
const SCALES: [(&str, &str); 4] = [
    ("[Thousands]", ","),
    ("[Millions]", ",,"),
    ("[Billions]", ",,,"),
    ("[Trillions]", ",,,,"),
];

/// A pattern of numbers as a code; none with a scale that Office does not have.
fn number_code(pattern: &Pattern) -> Option<String> {
    let mut out = pattern.write();
    for (tag, commas) in SCALES {
        while let Some(at) = out.find(tag) {
            // They count only right after the digits.
            if !out[..at].ends_with(['0', '#', '?']) {
                return None;
            }
            out.replace_range(at..at + tag.len(), commas);
        }
    }
    let other = ["[Percent]", "[Hundreds]"]
        .iter()
        .any(|tag| out.contains(tag));
    (!other).then_some(out)
}

/// The code of the pieces of a date.
fn date_code(section: &Section) -> Option<String> {
    let mut out = String::new();
    for piece in &section.pieces {
        let (letter, count) = match piece {
            Piece::Date('y', 2) => ("y", 2),
            Piece::Date('y', _) => ("y", 4),
            Piece::Date('M', n) => ("m", *n),
            Piece::Date('d', n) => ("d", *n),
            Piece::Date('E', n) => ("d", (*n).max(3)),
            Piece::Date('H' | 'h' | 'K' | 'k', n) => ("h", *n),
            Piece::Date('m', n) => ("m", *n),
            Piece::Date('s', n) => ("s", *n),
            Piece::Date('S', n) => ("0", *n),
            Piece::Date('a', _) => ("AM/PM", 1),
            Piece::Text(text) => {
                // The parts of a second follow a point.
                match text.as_str() {
                    "." | "/" | ":" | "-" | " " | ", " => out += text,
                    text => out += &format!("\"{}\"", text.replace('"', "\"\\\"\"")),
                }
                continue;
            }
            Piece::Space(_) => (" ", 1),
            _ => return None,
        };
        out += &letter.repeat(count as usize);
    }
    Some(out)
}

/// The format of a code; none for that of the numbers as they are.
pub(crate) fn read(code: &str, forms: &OnceCell<DateForms>, locale: &Locale) -> Option<Format> {
    let code = code.trim();
    if code.is_empty() || code.len() > MAX_CODE || code.eq_ignore_ascii_case("general") {
        return None;
    }
    let pattern = match read_date(code) {
        Some(pieces) => Pattern {
            kind: PatternKind::Date,
            sections: vec![Section {
                pieces,
                ..Section::default()
            }],
        },
        None => Pattern::read(&without_room(code)),
    };
    format_of(&pattern, None, forms, locale)
}

/// The characters of a code, each with whether it is one of its signs and not
/// text.
fn signs(code: &str) -> impl Iterator<Item = (char, bool)> {
    let (mut quoted, mut escaped) = (false, false);
    code.chars().map(move |c| {
        let text = quoted || std::mem::take(&mut escaped);
        match c {
            '"' if !text || quoted => quoted = !quoted,
            '\\' if !text => escaped = true,
            _ => {}
        }
        (c, !text && c != '"')
    })
}

/// A code without the room that it leaves for a character, as `_-`.
fn without_room(code: &str) -> String {
    let mut skip = false;
    signs(code)
        .filter(|(c, sign)| {
            let room = !skip && *sign && *c == '_';
            !std::mem::replace(&mut skip, room) && !room
        })
        .map(|(c, _)| c)
        .collect()
}

/// The pieces of the code of a date; none for that of a number.
fn read_date(code: &str) -> Option<Vec<Piece>> {
    let mut out: Vec<Piece> = Vec::new();
    let halves = code.to_ascii_uppercase().contains("AM/PM") || code.contains("A/P");
    let mut rest = code;
    let text = |out: &mut Vec<Piece>, text: &str| match out.last_mut() {
        _ if text.is_empty() => {}
        Some(Piece::Text(before)) => before.push_str(text),
        _ => out.push(Piece::Text(text.to_owned())),
    };
    while let Some(c) = rest.chars().next() {
        let upper = rest.get(..5).map(str::to_ascii_uppercase);
        if upper.as_deref() == Some("AM/PM") {
            out.push(Piece::Date('a', 1));
            rest = &rest[5..];
            continue;
        }
        if rest.starts_with("A/P") {
            out.push(Piece::Date('a', 1));
            rest = &rest[3..];
            continue;
        }
        let run = rest.find(|other| other != c).unwrap_or(rest.len());
        let count = run as u32;
        let last = |out: &[Piece]| {
            let dates = out.iter().rev().filter_map(|piece| match piece {
                Piece::Date(symbol, _) => Some(*symbol),
                _ => None,
            });
            dates.into_iter().find(|symbol| *symbol != 'a')
        };
        let mut taken = run;
        match c.to_ascii_lowercase() {
            'y' => out.push(Piece::Date('y', if count <= 2 { 2 } else { 4 })),
            // The minutes are after the hours, or before the seconds.
            'm' if count <= 2 && matches!(last(&out), Some('h' | 'H')) => {
                out.push(Piece::Date('m', count));
            }
            'm' => out.push(Piece::Date('M', count.min(5))),
            'd' if count <= 2 => out.push(Piece::Date('d', count)),
            'd' => out.push(Piece::Date('E', count.min(4))),
            'h' => out.push(Piece::Date(if halves { 'h' } else { 'H' }, count.min(2))),
            's' => {
                let minutes = out.iter_mut().rev().find(|p| matches!(p, Piece::Date(..)));
                if let Some(Piece::Date(symbol @ 'M', 1..=2)) = minutes {
                    *symbol = 'm';
                }
                out.push(Piece::Date('s', count.min(2)));
            }
            '0' if last(&out) == Some('s') => out.push(Piece::Date('S', count.min(3))),
            // Those of a number.
            '0' | '#' | '?' | '@' | '%' => return None,
            '"' => {
                let after = &rest[1..];
                let (own, _) = after.split_once('"').unwrap_or((after, ""));
                text(&mut out, own);
                taken = (own.len() + 2).min(rest.len());
            }
            '\\' | '_' | '*' => {
                let next = rest[1..].chars().next();
                if let Some(next) = next.filter(|_| c == '\\') {
                    text(&mut out, next.encode_utf8(&mut [0; 4]));
                }
                taken = 1 + next.map_or(0, char::len_utf8);
            }
            '[' => {
                let after = &rest[1..];
                let (own, _) = after.split_once(']').unwrap_or((after, ""));
                // The hours that go on past a day.
                let symbol = match own.to_ascii_lowercase().as_str() {
                    "h" | "hh" => Some('H'),
                    "m" | "mm" => Some('m'),
                    "s" | "ss" => Some('s'),
                    _ => None,
                };
                out.extend(symbol.map(|symbol| Piece::Date(symbol, own.len() as u32)));
                taken = (own.len() + 2).min(rest.len());
            }
            // The other forms are for numbers under zero, zero and text.
            ';' => break,
            _ => text(&mut out, &rest[..run]),
        }
        rest = &rest[taken..];
    }
    let date = |piece: &Piece| matches!(piece, Piece::Date(..));
    out.iter().any(date).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_table::{DateStyle, Negative, TimeStyle};

    /// B-366: the formats of Desk have a code of Office, and come back from it.
    #[test]
    fn b_366_formats_go_to_office_and_come_back() {
        let locale = Locale::en_us();
        let number = |decimals, thousands, negative| Format::Number {
            decimals: Some(decimals),
            thousands,
            negative,
        };
        let percent = Format::Percent {
            decimals: Some(1),
            thousands: false,
            negative: Negative::Minus,
        };
        let money = Format::Currency {
            symbol: "R$".into(),
            decimals: Some(2),
            thousands: true,
            negative: Negative::Parentheses,
            accounting: false,
        };
        let short = Format::DateTime {
            date: DateStyle::Short,
            time: TimeStyle::None,
        };
        for (format, expected) in [
            (number(2, true, Negative::Minus), "#,##0.00"),
            (number(0, false, Negative::Parentheses), "0;\"(\"0\")\""),
            (number(1, true, Negative::Red), "#,##0.0;[Red]#,##0.0"),
            (percent, "0.0%"),
            (money, "[$R$]#,##0.00;\"(\"[$R$]#,##0.00\")\""),
            (short, "m/d/yyyy"),
        ] {
            let code = code(&format, 1.0, ("", ""), &locale).unwrap();
            assert_eq!(code, expected);
            assert_eq!(read(&code, &OnceCell::new(), &locale), Some(format));
        }
        let framed = code(&number(0, true, Negative::Red), 1.0, ("~", " kg"), &locale);
        let framed = framed.unwrap();
        assert_eq!(framed, "\"~\"#,##0\" kg\";[Red]\"~\"#,##0\" kg\"");
    }

    /// B-366: the codes that Excel writes for its own formats.
    #[test]
    fn b_366_the_codes_of_excel_are_read() {
        let locale = Locale::en_us();
        let shown = |code: &str, value: f64| {
            let format = read(code, &OnceCell::new(), &locale)?;
            Some(format.show(&format.value_of(value), &locale).text)
        };
        // Those that end before they should are read as far as they go.
        for code in [
            "[", "[é", "d[", "d[hé", "d\"", "d\\", "d_", "d*", "d\"é", "dA/", "dé",
        ] {
            read(code, &OnceCell::new(), &locale);
        }
        for code in ["General", "", " general "] {
            assert_eq!(shown(code, 1.0), None);
        }
        for (code, value, expected) in [
            ("0", 12.4, "12"),
            ("#,##0,", 12_345.0, "12"),
            ("#,##0.0,,\"M\"", 1_250_000.0, "1.3M"),
            ("_-* #,##0.00_-;-* #,##0.00_-", 1234.5, "1,234.50"),
            ("dd/mm/yyyy", 40_000.0, "06/07/2009"),
            ("mmm\\-yy", 40_000.0, "Jul-09"),
            ("dddd, d \"de\" mmmm", 40_000.0, "Monday, 6 de July"),
            ("h:mm AM/PM", 0.75, "6:00 PM"),
            ("[$-409]hh:mm:ss;@", 0.75, "18:00:00"),
            ("mm:ss", 0.5 / 24.0, "30:00"),
        ] {
            assert_eq!(shown(code, value).as_deref(), Some(expected), "{code}");
        }
    }
}
