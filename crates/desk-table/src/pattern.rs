// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The pattern of a custom format (TAB-29, TAB-30, NS-0380 to NS-0391):
//! the pieces that iWork calls tokens, with free text between them, and
//! the rules that choose one format or another for a number.
//!
//! A document keeps the pattern as text, in the syntax of spreadsheets:
//! `[<0]"(" #,##0.00 ")";#,##0.00 "kg"` for numbers, the symbols of
//! Unicode (LDML) such as `d 'de' MMMM` for dates, and `@` for the text of
//! the cell. What that syntax has no sign for has a tag, as `[Hundreds]`.

use desk_formula::{date_from_days, days_from_date};

use crate::format::{
    FractionPrecision, Locale, digits_with_groups, fraction_parts, plain_number, rounded,
    scientific,
};

/// What a custom format writes (NS-0379).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternKind {
    /// Numbers.
    Number,
    /// Dates and times.
    Date,
    /// Text.
    Text,
}

/// What the places of a number that has no digit for them show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fill {
    /// Nothing.
    #[default]
    Nothing,
    /// Zeros.
    Zeros,
    /// Spaces as wide as a digit.
    Spaces,
}

/// What a number is divided or multiplied by before it is written, and
/// whether a letter says so (NS-0386).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    /// 0.25 is written 25.
    Percent,
    /// 0.25 is written 25%.
    PercentSign,
    /// In hundreds.
    Hundreds,
    /// In hundreds, with a C.
    HundredsC,
    /// In thousands.
    Thousands,
    /// In thousands, with a K.
    ThousandsK,
    /// In millions.
    Millions,
    /// In millions, with an M.
    MillionsM,
    /// In billions.
    Billions,
    /// In billions, with a B.
    BillionsB,
    /// In trillions.
    Trillions,
    /// In trillions, with a T.
    TrillionsT,
    /// As 1.23E+04.
    Scientific,
}

impl Scale {
    /// Every scale, in the order of the menu.
    pub const ALL: [Self; 13] = [
        Self::Percent,
        Self::PercentSign,
        Self::Hundreds,
        Self::HundredsC,
        Self::Thousands,
        Self::ThousandsK,
        Self::Millions,
        Self::MillionsM,
        Self::Billions,
        Self::BillionsB,
        Self::Trillions,
        Self::TrillionsT,
        Self::Scientific,
    ];

    /// How it is written in a pattern, what a number is multiplied by, and
    /// what it shows.
    fn parts(self) -> (&'static str, f64, &'static str) {
        match self {
            Self::Percent => ("[Percent]", 100.0, ""),
            Self::PercentSign => ("%", 100.0, "%"),
            Self::Hundreds => ("[Hundreds]", 1e-2, ""),
            Self::HundredsC => ("[Hundreds]\"C\"", 1e-2, "C"),
            Self::Thousands => ("[Thousands]", 1e-3, ""),
            Self::ThousandsK => ("[Thousands]\"K\"", 1e-3, "K"),
            Self::Millions => ("[Millions]", 1e-6, ""),
            Self::MillionsM => ("[Millions]\"M\"", 1e-6, "M"),
            Self::Billions => ("[Billions]", 1e-9, ""),
            Self::BillionsB => ("[Billions]\"B\"", 1e-9, "B"),
            Self::Trillions => ("[Trillions]", 1e-12, ""),
            Self::TrillionsT => ("[Trillions]\"T\"", 1e-12, "T"),
            Self::Scientific => ("E+00", 1.0, ""),
        }
    }

    /// The letter or the sign that says it, when it has one.
    pub fn sign(self) -> &'static str {
        self.parts().2
    }

    /// What a number is multiplied by.
    pub fn factor(self) -> f64 {
        self.parts().1
    }
}

/// How wide a space is (NS-0388).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    /// A thin one.
    Narrow,
    /// That of the text.
    Normal,
    /// As wide as the letters are high.
    Wide,
    /// All that is left in the cell: what is before it goes to the left
    /// edge.
    Flexible,
}

/// A piece of a custom format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    /// Text written as it is.
    Text(String),
    /// The text of the cell.
    CellText,
    /// The whole part of a number. Several share its digits: each after
    /// the first takes as many as it has.
    Integers {
        /// How many digits it has at least, when a fill shows them.
        digits: u32,
        /// What the digits that a number lacks show.
        fill: Fill,
        /// Whether thousands are separated.
        separator: bool,
    },
    /// The decimals of a number.
    Decimals {
        /// How many it has at most.
        digits: u32,
        /// How many it always has, with zeros.
        least: u32,
        /// Whether spaces take the place of the others.
        spaces: bool,
    },
    /// The decimals of a number as a fraction.
    Fraction(FractionPrecision),
    /// The scale of a number.
    Scale(Scale),
    /// The sign of a currency.
    Currency(String),
    /// A space.
    Space(Space),
    /// A part of a date, by its symbol in Unicode (LDML) and how many
    /// times it is there: `y` year, `M` month, `d` day, `E` weekday, `G`
    /// era, `D` day of the year, `w` week of the year, `W` week of the
    /// month, `F` which of its weekday in the month, `H` hour from 0 to 23,
    /// `h` from 1 to 12, `K` from 0 to 11, `k` from 1 to 24, `m` minute,
    /// `s` second, `S` parts of a second and `a` half of the day.
    Date(char, u32),
}

impl Piece {
    /// Whether it writes digits of a number.
    fn has_digits(&self) -> bool {
        matches!(
            self,
            Self::Integers { .. } | Self::Decimals { .. } | Self::Fraction(_)
        )
    }
}

/// The symbols of a date.
const SYMBOLS: &str = "yMdEGDwWFHhKkmsSa";

/// The test of a rule (NS-0381).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Test {
    /// Less than the value.
    Less,
    /// Less than or equal to it.
    LessOrEqual,
    /// Greater than it.
    Greater,
    /// Greater than or equal to it.
    GreaterOrEqual,
    /// Equal to it.
    Equal,
    /// Any other number: LibreOffice has it, and iWork does not.
    Different,
}

impl Test {
    /// Every test with its sign, those of two characters first.
    const SIGNS: [(&str, Self); 6] = [
        ("<=", Self::LessOrEqual),
        (">=", Self::GreaterOrEqual),
        ("<>", Self::Different),
        ("<", Self::Less),
        (">", Self::Greater),
        ("=", Self::Equal),
    ];

    /// Its sign, as `>=`.
    pub fn sign(self) -> &'static str {
        Self::SIGNS
            .iter()
            .find(|(_, test)| *test == self)
            .map_or("", |(sign, _)| sign)
    }

    /// Whether a number passes the test.
    pub fn holds(self, n: f64, value: f64) -> bool {
        match self {
            Self::Less => n < value,
            Self::LessOrEqual => n <= value,
            Self::Greater => n > value,
            Self::GreaterOrEqual => n >= value,
            Self::Equal => n == value,
            Self::Different => n != value,
        }
    }
}

/// One of the formats of a pattern, with the rule that chooses it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    /// The test and its value. None for the format of the other numbers.
    pub rule: Option<(Test, f64)>,
    /// Whether it is written in red.
    pub red: bool,
    /// What it writes.
    pub pieces: Vec<Piece>,
}

impl Section {
    /// Whether its rule takes only numbers under zero and its text has a
    /// minus sign or a parenthesis before the digits, so that the number
    /// needs no sign of its own: (5), and not (-5).
    pub fn has_own_sign(&self) -> bool {
        let under_zero = match self.rule {
            Some((Test::Less, value)) => value <= 0.0,
            Some((Test::LessOrEqual | Test::Equal, value)) => value < 0.0,
            _ => false,
        };
        let before = self.pieces.iter().take_while(|piece| !piece.has_digits());
        under_zero
            && before
                .into_iter()
                .any(|piece| matches!(piece, Piece::Text(text) if text.contains(['-', '−', '('])))
    }
}

/// A pattern read in its parts.
#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    /// What it writes.
    pub kind: PatternKind,
    /// Its formats: with no rules, the second is that of the numbers under
    /// zero and the third that of zero, as in every spreadsheet.
    pub sections: Vec<Section>,
}

/// The tag of a pattern of text that does not show the text of the cell.
const TEXT_TAG: &str = "[Text]";

/// The kind of a pattern: a date with symbols of dates outside quotes and
/// brackets, text with `@`, and a number otherwise.
pub(crate) fn kind_of(pattern: &str) -> PatternKind {
    if pattern.starts_with(TEXT_TAG) {
        return PatternKind::Text;
    }
    let mut quote = None;
    let mut bracket = false;
    let (mut date, mut time, mut number) = (false, false, false);
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            _ if quote == Some(c) => quote = None,
            _ if quote.is_some() => {}
            '\'' | '"' => quote = Some(c),
            '\\' => {
                chars.next();
            }
            '[' => bracket = true,
            ']' => bracket = false,
            _ if bracket => {}
            '@' => return PatternKind::Text,
            // E+00 is the scientific notation of a number.
            'E' if matches!(chars.peek(), Some('+' | '-')) => number = true,
            'y' | 'd' | 'M' | 'H' | 'E' => date = true,
            '0' | '#' | '?' => number = true,
            _ => time |= SYMBOLS.contains(c),
        }
    }
    if date || (time && !number) && !pattern.trim().eq_ignore_ascii_case("general") {
        PatternKind::Date
    } else {
        PatternKind::Number
    }
}

impl Pattern {
    /// The parts of a pattern.
    pub fn read(pattern: &str) -> Self {
        let kind = kind_of(pattern);
        let sections = match kind {
            PatternKind::Number => split_sections(pattern).map(read_section).collect(),
            PatternKind::Date => vec![Section {
                pieces: read_date(pattern),
                ..Section::default()
            }],
            PatternKind::Text => vec![Section {
                pieces: read_text(pattern.strip_prefix(TEXT_TAG).unwrap_or(pattern)),
                ..Section::default()
            }],
        };
        Self { kind, sections }
    }

    /// The pattern as the document keeps it.
    pub fn write(&self) -> String {
        let mut out = String::new();
        let pieces = || self.sections.iter().flat_map(|section| &section.pieces);
        if self.kind == PatternKind::Text && !pieces().any(|piece| *piece == Piece::CellText) {
            out += TEXT_TAG;
        }
        for (i, section) in self.sections.iter().enumerate() {
            if i > 0 {
                out.push(';');
            }
            if let Some((test, value)) = section.rule {
                out += &format!("[{}{value}]", test.sign());
            }
            if section.red {
                out += "[Red]";
            }
            let mut before: Option<&Piece> = None;
            for piece in &section.pieces {
                // Digits side by side would be read as those of one piece,
                // but the whole part and its decimals are.
                let parts = match (before, piece) {
                    (Some(Piece::Integers { .. }), Piece::Decimals { .. }) => false,
                    (Some(before), piece) => before.has_digits() && piece.has_digits(),
                    (None, _) => false,
                };
                if parts {
                    out += "\"\"";
                }
                write_piece(piece, self.kind, &mut out);
                before = Some(piece);
            }
        }
        out
    }

    /// The format of a number: that of the first rule that holds. With no
    /// rule, the second and the third are those of the numbers under zero
    /// and of zero; the flag says that the number goes without its sign,
    /// which that format or its own text gives.
    fn section(&self, n: f64) -> (Option<&Section>, bool) {
        let holds = |section: &&Section| section.rule.is_some_and(|(test, v)| test.holds(n, v));
        if let Some(section) = self.sections.iter().find(holds) {
            return (Some(section), section.has_own_sign());
        }
        let plain: Vec<&Section> = self.sections.iter().filter(|s| s.rule.is_none()).collect();
        match plain[..] {
            [_, _, zero, ..] if n == 0.0 => (Some(zero), true),
            [_, negative, ..] if n < 0.0 => (Some(negative), true),
            [first, ..] => (Some(first), false),
            [] => (None, false),
        }
    }

    /// A number written by the pattern: the text at the left edge of the
    /// cell, the rest, and whether it is red.
    pub(crate) fn number(&self, n: f64, locale: &Locale) -> (Option<String>, String, bool) {
        match self.section(n) {
            (Some(section), bare) => {
                let n = if bare { n.abs() } else { n };
                let (left, text) = write_number(n, &section.pieces, locale);
                (left, text, section.red)
            }
            // Rules that leave a number out write it as it is.
            (None, _) => {
                let sign = if n < 0.0 { "-" } else { "" };
                let text = sign.to_owned() + &plain_number(n, None, false, locale);
                (None, text, false)
            }
        }
    }

    /// A date, in days from 30 December 1899, written by the pattern.
    pub(crate) fn date(&self, days: f64, locale: &Locale) -> String {
        let pieces = self.sections.first().map_or(&[][..], |s| &s.pieces);
        write_date(days, pieces, locale)
    }

    /// The text of a cell written by the pattern.
    pub(crate) fn text(&self, text: &str) -> String {
        let pieces = self.sections.first().map_or(&[][..], |s| &s.pieces);
        let part = |piece: &Piece| match piece {
            Piece::Text(own) => own.clone(),
            Piece::CellText => text.to_owned(),
            Piece::Space(space) => space_text(*space).to_owned(),
            _ => String::new(),
        };
        pieces.iter().map(part).collect()
    }
}

/// The formats of a pattern of numbers, which semicolons part.
fn split_sections(pattern: &str) -> impl Iterator<Item = &str> {
    let (mut quoted, mut escaped) = (false, false);
    pattern.split(move |c| {
        if std::mem::take(&mut escaped) {
            return false;
        }
        match c {
            '"' => quoted = !quoted,
            '\\' if !quoted => escaped = true,
            _ => {}
        }
        c == ';' && !quoted
    })
}

/// The test and the value of a tag such as `>=1000`.
fn read_rule(tag: &str) -> Option<(Test, f64)> {
    let (sign, test) = Test::SIGNS.iter().find(|(sign, _)| tag.starts_with(sign))?;
    let value: f64 = tag[sign.len()..].trim().replace(',', ".").parse().ok()?;
    value.is_finite().then_some((*test, value))
}

/// Adds text, to the text before it when there is some.
pub(crate) fn push_text(pieces: &mut Vec<Piece>, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(Piece::Text(before)) = pieces.last_mut() {
        before.push_str(text);
    } else {
        pieces.push(Piece::Text(text.to_owned()));
    }
}

/// The text up to a closing quote, which goes away too.
fn quoted<'a>(rest: &mut &'a str, quote: char) -> &'a str {
    let (text, after) = rest.split_once(quote).unwrap_or((rest, ""));
    *rest = after;
    text
}

fn read_section(section: &str) -> Section {
    let mut out = Section::default();
    let mut rest = section;
    while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
        if out.rule.is_none()
            && let Some(rule) = read_rule(tag)
        {
            out.rule = Some(rule);
        } else if matches!(tag, "Red" | "RED" | "Vermelho") {
            out.red = true;
        } else if !tag.starts_with(['<', '>', '=']) {
            break;
        }
        rest = after;
    }
    if rest.trim().eq_ignore_ascii_case("general") {
        rest = "0.##########";
    }
    let pieces = &mut out.pieces;
    while let Some(c) = rest.chars().next() {
        let run = rest.find(|c| !"#0?,.".contains(c)).unwrap_or(rest.len());
        let (digits, after) = rest.split_at(run);
        // The numerator is the question marks just before the slash.
        let above = digits.len() - digits.trim_end_matches('?').len();
        if above > 0
            && after.starts_with('/')
            && let Some((precision, after)) = read_denominator(&after[1..])
        {
            read_digits(&digits[..digits.len() - above], pieces);
            pieces.push(Piece::Fraction(precision));
            rest = after;
            continue;
        }
        if digits.contains(['#', '0', '?']) {
            read_digits(digits, pieces);
            rest = after;
            // The letter of the scale is the text just after the commas.
            if let Some(Piece::Scale(scale)) = pieces.last_mut() {
                rest = with_letter(scale, rest);
            }
            continue;
        }
        rest = &rest[c.len_utf8()..];
        match c {
            '"' => {
                let text = quoted(&mut rest, '"');
                push_text(pieces, text);
            }
            '\\' => {
                let next = rest.chars().next().map_or(0, char::len_utf8);
                push_text(pieces, &rest[..next]);
                rest = &rest[next..];
            }
            '*' => {
                let next = rest.chars().next().map_or(0, char::len_utf8);
                rest = &rest[next..];
                pieces.push(Piece::Space(Space::Flexible));
            }
            ' ' => pieces.push(Piece::Space(Space::Normal)),
            '\u{2009}' => pieces.push(Piece::Space(Space::Narrow)),
            '\u{2003}' => pieces.push(Piece::Space(Space::Wide)),
            '%' => pieces.push(Piece::Scale(Scale::PercentSign)),
            'E' if rest.starts_with(['+', '-']) => {
                rest = rest[1..].trim_start_matches(['0', '#']);
                pieces.push(Piece::Scale(Scale::Scientific));
            }
            '[' => {
                // No tag is long: a file of open brackets takes no long time.
                let close = rest.bytes().take(64).position(|b| b == b']');
                let known = close.and_then(|at| {
                    let (tag, after) = (&rest[..at], &rest[at + 1..]);
                    let scale = Scale::ALL.into_iter().find(|s| {
                        s.parts().0.strip_prefix('[').map(|t| &t[..t.len() - 1]) == Some(tag)
                    });
                    let sign = tag.strip_prefix('$').map(|sign| {
                        let sign = sign.rsplit_once('-').map_or(sign, |(sign, _)| sign);
                        Piece::Currency(sign.to_owned())
                    });
                    Some((scale.map(Piece::Scale).or(sign)?, after))
                });
                match known {
                    Some((mut piece, after)) => {
                        rest = after;
                        if let Piece::Scale(scale) = &mut piece {
                            rest = with_letter(scale, rest);
                        }
                        pieces.push(piece);
                    }
                    None => push_text(pieces, "["),
                }
            }
            c => push_text(pieces, c.encode_utf8(&mut [0; 4])),
        }
    }
    out
}

/// What is under the slash of a fraction, and the rest.
fn read_denominator(rest: &str) -> Option<(FractionPrecision, &str)> {
    let marks = rest.len() - rest.trim_start_matches('?').len();
    if marks > 0 {
        let digits = marks.min(3) as u8;
        return Some((FractionPrecision::UpTo(digits), &rest[marks..]));
    }
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let under: u16 = rest[..end].parse().ok()?;
    (under > 0).then_some((FractionPrecision::Exactly(under), &rest[end..]))
}

/// The scale with its letter, when it is the text that comes next.
fn with_letter<'a>(scale: &mut Scale, rest: &'a str) -> &'a str {
    for lettered in Scale::ALL {
        let letter = format!("\"{}\"", lettered.sign());
        if lettered != Scale::PercentSign
            && *scale != lettered
            && lettered.factor() == scale.factor()
            && letter.len() > 2
            && let Some(after) = rest.strip_prefix(&letter)
        {
            *scale = lettered;
            return after;
        }
    }
    rest
}

/// The pieces of a run of `#`, `0`, `?`, `,` and `.`: commas after the
/// last digit are thousands left out.
fn read_digits(run: &str, pieces: &mut Vec<Piece>) {
    let digits = run.trim_end_matches(',');
    let commas = run.len() - digits.len();
    let (whole, decimals) = digits.split_once('.').unwrap_or((digits, ""));
    let count = |text: &str, signs: &[char]| text.chars().filter(|c| signs.contains(c)).count();
    let any = ['#', '0', '?'];
    if count(whole, &any) > 0 {
        let zeros = count(whole, &['0']);
        let (digits, fill) = if whole.contains('?') {
            (count(whole, &['?', '0']), Fill::Spaces)
        } else if zeros > 1 {
            (zeros, Fill::Zeros)
        } else {
            (count(whole, &any), Fill::Nothing)
        };
        pieces.push(Piece::Integers {
            digits: digits as u32,
            fill,
            separator: whole.contains(','),
        });
    }
    if count(decimals, &any) > 0 {
        pieces.push(Piece::Decimals {
            digits: count(decimals, &any) as u32,
            least: count(decimals, &['0']) as u32,
            spaces: decimals.contains('?'),
        });
    } else if digits.ends_with('.') {
        push_text(pieces, ".");
    }
    let scale = match commas {
        0 => return,
        1 => Scale::Thousands,
        2 => Scale::Millions,
        3 => Scale::Billions,
        _ => Scale::Trillions,
    };
    pieces.push(Piece::Scale(scale));
}

fn read_text(pattern: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut rest = pattern;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match c {
            '"' => {
                let text = quoted(&mut rest, '"');
                push_text(&mut pieces, text);
            }
            '\\' => {
                let next = rest.chars().next().map_or(0, char::len_utf8);
                push_text(&mut pieces, &rest[..next]);
                rest = &rest[next..];
            }
            '@' => pieces.push(Piece::CellText),
            c => push_text(&mut pieces, c.encode_utf8(&mut [0; 4])),
        }
    }
    pieces
}

pub(crate) fn read_date(pattern: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut rest = pattern;
    while let Some(c) = rest.chars().next() {
        // Two quotes together are one, inside quoted text or out of it.
        if let Some(after) = rest.strip_prefix("''") {
            push_text(&mut pieces, "'");
            rest = after;
        } else if c == '\'' {
            rest = &rest[1..];
            loop {
                let text = quoted(&mut rest, '\'');
                push_text(&mut pieces, text);
                let Some(after) = rest.strip_prefix('\'') else {
                    break;
                };
                push_text(&mut pieces, "'");
                rest = after;
            }
        } else if SYMBOLS.contains(c) {
            let after = rest.trim_start_matches(c);
            pieces.push(Piece::Date(c, (rest.len() - after.len()) as u32));
            rest = after;
        } else {
            push_text(&mut pieces, c.encode_utf8(&mut [0; 4]));
            rest = &rest[c.len_utf8()..];
        }
    }
    pieces
}

fn space_text(space: Space) -> &'static str {
    match space {
        Space::Narrow => "\u{2009}",
        Space::Normal | Space::Flexible => " ",
        Space::Wide => "\u{2003}",
    }
}

/// Writes a piece in the syntax of its pattern.
fn write_piece(piece: &Piece, kind: PatternKind, out: &mut String) {
    let repeat = |c: &str, n: u32| c.repeat(n as usize);
    match piece {
        Piece::Text(text) if kind == PatternKind::Date => {
            // Two quotes are one, but the first of quoted text would close it.
            let words = text.trim_start_matches('\'');
            *out += &"''".repeat(text.len() - words.len());
            // Only what the syntax of patterns has a use for needs quotes.
            if words.contains(|c: char| c.is_ascii_alphanumeric() || "'\"\\@#?[]".contains(c)) {
                *out += &format!("'{}'", words.replace('\'', "''"));
            } else {
                *out += words;
            }
        }
        Piece::Text(text) => *out += &format!("\"{}\"", text.replace('"', "\"\\\"\"")),
        Piece::CellText => out.push('@'),
        Piece::Integers {
            digits,
            fill,
            separator,
        } => {
            let digits = (*digits).max(1);
            let sign = match fill {
                Fill::Nothing => '#',
                Fill::Zeros => '0',
                Fill::Spaces => '?',
            };
            // A separator needs four digits to stand between.
            let all = if *separator { digits.max(4) } else { digits };
            for left in (1..=all).rev() {
                out.push(match fill {
                    _ if left > digits => '#',
                    Fill::Nothing if left == 1 => '0',
                    _ => sign,
                });
                if *separator && left > 1 && left % 3 == 1 {
                    out.push(',');
                }
            }
        }
        Piece::Decimals {
            digits,
            least,
            spaces,
        } => {
            let rest = if *spaces { "?" } else { "#" };
            *out += &format!(
                ".{}{}",
                repeat("0", *least),
                repeat(rest, digits.saturating_sub(*least))
            );
        }
        Piece::Fraction(FractionPrecision::UpTo(digits)) => {
            let marks = repeat("?", u32::from(*digits));
            *out += &format!("{marks}/{marks}");
        }
        Piece::Fraction(FractionPrecision::Exactly(under)) => {
            let marks = under.saturating_sub(1).max(1).ilog10() + 1;
            *out += &format!("{}/{under}", repeat("?", marks));
        }
        Piece::Scale(scale) => *out += scale.parts().0,
        Piece::Currency(sign) => *out += &format!("[${sign}]"),
        Piece::Space(Space::Flexible) => *out += "* ",
        Piece::Space(space) => *out += space_text(*space),
        Piece::Date(symbol, n) => out.extend(std::iter::repeat_n(*symbol, *n as usize)),
    }
}

/// The digits before and after the decimal point of a number that is not
/// negative, with `places` decimals. A number has about 17 digits: the
/// places past them are zeros, written at once, so that a long pattern of
/// a file takes no long time.
fn digits_of(n: f64, places: u32) -> (String, String) {
    let known = places.min(20);
    let text = rounded(n, known as usize);
    let (whole, decimals) = text.split_once('.').unwrap_or((&text, ""));
    (
        whole.trim_start_matches('0').to_owned(),
        decimals.to_owned() + &"0".repeat((places - known) as usize),
    )
}

/// A number written by pieces: what goes to the left edge of the cell, and
/// the rest.
fn write_number(n: f64, pieces: &[Piece], locale: &Locale) -> (Option<String>, String) {
    let mut value = n.abs();
    let (mut places, mut wholes) = (0, 0);
    let (mut exponent, mut parted) = (None, None);
    for piece in pieces {
        match piece {
            Piece::Scale(scale) => value *= scale.factor(),
            Piece::Decimals { digits, .. } => places = *digits,
            Piece::Integers { .. } => wholes += 1,
            Piece::Fraction(precision) => parted = Some(*precision),
            _ => {}
        }
    }
    let (mut whole, decimals, mut above) = if pieces.contains(&Piece::Scale(Scale::Scientific)) {
        let places = places.min(15);
        let text = scientific(value, Some(places as u8), locale);
        let (mantissa, power) = text.split_once('E').unwrap_or((&text, "+00"));
        exponent = Some(format!("E{power}"));
        let (whole, decimals) = mantissa
            .split_once(locale.decimal)
            .unwrap_or((mantissa, ""));
        (whole.to_owned(), decimals.to_owned(), None)
    } else if let Some(precision) = parted {
        let (whole, above, under) = fraction_parts(value, precision);
        // With no place for the whole part, the fraction has it all.
        let (whole, above) = if wholes > 0 {
            (whole, above as f64)
        } else {
            (0.0, whole * under as f64 + above as f64)
        };
        let whole = if whole == 0.0 {
            String::new()
        } else {
            whole.to_string()
        };
        let above = (above > 0.0 || wholes == 0).then(|| format!("{above}/{under}"));
        (whole, String::new(), above)
    } else {
        let (whole, decimals) = digits_of(value, places);
        (whole, decimals, None)
    };
    let zero = whole.chars().chain(decimals.chars()).all(|c| c == '0')
        && above.as_deref().is_none_or(|a| a.starts_with("0/"));
    let mut sign = (n < 0.0 && !zero).then_some('-');
    let fraction = above.is_some();
    // The digits that each place for the whole part takes, from the last.
    let mut shares = Vec::new();
    for piece in pieces.iter().rev() {
        if let Piece::Integers { digits, .. } = piece {
            let first = shares.len() + 1 == wholes;
            let from = if first {
                0
            } else {
                whole.len().saturating_sub(*digits as usize)
            };
            shares.push(whole.split_off(from));
        }
    }
    let mut left = None;
    let mut out = String::new();
    for piece in pieces {
        if piece.has_digits() {
            out.extend(sign.take());
        }
        match piece {
            Piece::Text(text) | Piece::Currency(text) => out += text,
            Piece::Integers {
                digits,
                fill,
                separator,
            } => {
                let own = shares.pop().unwrap_or_default();
                let missing = (*digits as usize).saturating_sub(own.len());
                let own = match fill {
                    Fill::Zeros => "0".repeat(missing) + &own,
                    // A lone fraction has no zero before it.
                    Fill::Nothing if own.is_empty() && !fraction => "0".to_owned(),
                    Fill::Spaces if own.is_empty() && !fraction => {
                        "\u{2007}".repeat(missing.saturating_sub(1)) + "0"
                    }
                    Fill::Spaces => "\u{2007}".repeat(missing) + &own,
                    Fill::Nothing => own,
                };
                let blank = own.len() - own.trim_start_matches('\u{2007}').len();
                out += &own[..blank];
                out += &digits_with_groups(&own[blank..], separator.then_some(locale.group));
            }
            Piece::Decimals {
                digits,
                least,
                spaces,
            } => {
                if wholes == 0 {
                    out += &whole;
                }
                let kept = decimals.trim_end_matches('0').len().max(*least as usize);
                let kept = kept.min(decimals.len());
                if kept > 0 {
                    out.push(locale.decimal);
                    out += &decimals[..kept];
                }
                // One place writes the spaces of its own digits, however many
                // the last one has.
                if *spaces {
                    let own = decimals.len().min(*digits as usize);
                    out += &"\u{2007}".repeat(own.saturating_sub(kept));
                }
            }
            Piece::Fraction(_) => match above.take() {
                Some(above) => {
                    if out.ends_with(|c: char| c.is_ascii_digit()) {
                        out.push(' ');
                    }
                    out += &above;
                }
                None if out.ends_with(' ') => {
                    out.pop();
                }
                None => {}
            },
            Piece::Scale(Scale::Scientific) => out += exponent.as_deref().unwrap_or_default(),
            Piece::Scale(scale) => out += scale.sign(),
            Piece::Space(Space::Flexible) if left.is_none() => {
                left = Some(std::mem::take(&mut out))
            }
            // The space of a whole part that a fraction left out.
            Piece::Space(Space::Normal) if fraction && (out.is_empty() || out == "-") => {}
            Piece::Space(space) => out += space_text(*space),
            Piece::CellText | Piece::Date(..) => {}
        }
    }
    (left, out)
}

/// A date and time written by pieces.
pub(crate) fn write_date(days: f64, pieces: &[Piece], locale: &Locale) -> String {
    let symbols = |wanted: char| {
        pieces
            .iter()
            .any(|p| matches!(p, Piece::Date(c, _) if *c == wanted))
    };
    // A month beside a day is declined in some languages: "18 ноября",
    // but "ноябрь 2026".
    let with_day = symbols('d');
    // In hundred thousandths of a second, or in seconds when the pattern
    // has none of its parts.
    let step = if symbols('S') { 1 } else { 100_000 };
    let day = days.floor();
    let rounded = ((days - day) * 86_400.0 * 100_000.0 / f64::from(step)).round() as i64;
    let ticks = rounded * i64::from(step);
    // The last half second of a day is written as the next day.
    let day = day + (ticks / (86_400 * 100_000)) as f64;
    let ticks = ticks % (86_400 * 100_000);
    let (seconds, parts) = (ticks / 100_000, ticks % 100_000);
    let (h, minute, second) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    // Any year that a date can have, and short of overflow below.
    let day = (day as i64).clamp(-(1 << 39), 1 << 39);
    let (y, m, d) = date_from_days(day);
    let words = locale.words;
    let weekday = (day + 6).rem_euclid(7);
    let month = (m as usize).saturating_sub(1).min(11);
    // How many days passed since the first one of the week, and the week
    // of the year or month that starts at `first`.
    let (starts, least) = locale.week;
    let into = |day: i64| (day + 6 - i64::from(starts)).rem_euclid(7);
    let week = |first: i64| {
        let whole = 7 - into(first) >= i64::from(least);
        (day - first + into(first)) / 7 + i64::from(whole)
    };
    let mut out = String::new();
    for piece in pieces {
        let Piece::Date(symbol, n) = piece else {
            if let Piece::Text(text) = piece {
                out += text;
            }
            continue;
        };
        let n = *n as usize;
        let number = |value: i64| {
            // No part of a date has more than ten digits.
            format!("{value:0width$}", width = n.min(10))
        };
        out += &match symbol {
            'y' if n <= 2 => format!("{:02}", y.rem_euclid(100)),
            'y' => format!("{y:04}"),
            'M' if n <= 2 => number(i64::from(m)),
            'M' if n == 3 => words.short_months[month].to_owned(),
            'M' if with_day => words.months_of[month].to_owned(),
            'M' => words.months[month].to_owned(),
            'd' => number(i64::from(d)),
            'E' if n <= 3 => words.short_weekdays[weekday as usize].to_owned(),
            'E' => words.weekdays[weekday as usize].to_owned(),
            'G' => words.eras[usize::from(y > 0)].to_owned(),
            'D' => number(day - days_from_date(y, 1, 1) + 1),
            'w' => number(match week(days_from_date(y, 1, 1)) {
                // Days that belong to the last week of the year before.
                0 => {
                    let first = days_from_date(y - 1, 1, 1);
                    week(first)
                }
                w if w > 52 => {
                    let next = days_from_date(y + 1, 1, 1);
                    let started = day >= next - into(next) && 7 - into(next) >= i64::from(least);
                    if started { 1 } else { w }
                }
                w => w,
            }),
            'W' => number(week(days_from_date(y, m as i32, 1))),
            'F' => number((i64::from(d) - 1) / 7 + 1),
            'H' => number(h),
            'k' => number(if h == 0 { 24 } else { h }),
            'K' => number(h % 12),
            'h' => number(if h % 12 == 0 { 12 } else { h % 12 }),
            'm' => number(minute),
            's' => number(second),
            'S' => {
                let digits = format!("{parts:05}");
                digits[..n.min(5)].to_owned() + &"0".repeat(n.min(10).saturating_sub(5))
            }
            'a' => words.day_periods[usize::from(h >= 12)].to_owned(),
            _ => String::new(),
        };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(pattern: &str, n: f64) -> String {
        let (left, text, red) = Pattern::read(pattern).number(n, &Locale::en_us());
        let left = left.map(|l| l + "|").unwrap_or_default();
        format!("{left}{text}{}", if red { " in red" } else { "" })
    }

    fn date(pattern: &str, days: f64) -> String {
        Pattern::read(pattern).date(days, &Locale::en_us())
    }

    /// T086 (B-122-cell-formats AC-14; NS-0384, NS-0385): the menus of the
    /// integers and of the decimals.
    #[test]
    fn b122_t086_the_digits_of_a_number() {
        assert_eq!(number("#,##0.00", 1234.5), "1,234.50");
        assert_eq!(number("###0.##", 1234.5), "1234.5");
        assert_eq!(number("0,000", 7.0), "0,007");
        assert_eq!(number("00", 7.0), "07");
        assert_eq!(number("??0.0??", 7.25), "\u{2007}\u{2007}7.25\u{2007}");
        assert_eq!(number("#,##0", -0.2), "0");
        assert_eq!(number(".00", 12.5), "12.50");
        assert_eq!(number("General", 0.25), "0.25");
        // Several places share the digits, from the last.
        assert_eq!(number("(00) 0000-0000", 1_133_445_566.0), "(11) 3344-5566");
        assert_eq!(number("0000-0000", 12.0), "0000-0012");
    }

    /// The text of a date can have the signs of the other patterns, and the
    /// end of a day is the day after.
    #[test]
    fn b122_t086_a_date_keeps_its_text_and_its_day() {
        for text in ["5", "@", "#", "[", "\"", "'", "''", "'a'", "\\"] {
            let pieces = vec![Piece::Date('m', 1), Piece::Text(text.to_owned())];
            let section = Section {
                pieces,
                ..Section::default()
            };
            let pattern = Pattern {
                kind: PatternKind::Date,
                sections: vec![section],
            };
            assert_eq!(Pattern::read(&pattern.write()), pattern, "{text}");
        }
        let night = days_from_date(2026, 12, 31) as f64 + 86_399.7 / 86_400.0;
        assert_eq!(date("d/M/yyyy H:mm:ss", night), "1/1/2027 0:00:00");
        assert_eq!(date("d H:mm:ss.S", night), "31 23:59:59.7");
    }

    /// T086 (AC-14; NS-0385, NS-0368): decimals as a fraction.
    #[test]
    fn b122_t086_decimals_as_a_fraction() {
        assert_eq!(number("#,##0 ?/?", 1.5), "1 1/2");
        assert_eq!(number("#,##0\"\"?/?", 1.5), "1 1/2");
        assert_eq!(number("#,##0 ?/?", 0.5), "1/2");
        assert_eq!(number("#,##0 ?/?", 3.0), "3");
        assert_eq!(number("#,##0 ?/?", 0.0), "0");
        assert_eq!(number("#,##0 ???/???", -2.375), "-2 3/8");
        assert_eq!(number("?/4", 1.5), "6/4");
        assert_eq!(number("#,##0 ??/16 \"in\"", 2.25), "2 4/16 in");
    }

    /// T086 (AC-14; NS-0386 to NS-0388): scales, currencies and spaces.
    #[test]
    fn b122_t086_scales_currencies_and_spaces() {
        for (scale, shown) in [
            (Scale::Percent, "123,456"),
            (Scale::PercentSign, "123,456%"),
            (Scale::Hundreds, "12"),
            (Scale::HundredsC, "12C"),
            (Scale::Thousands, "1"),
            (Scale::ThousandsK, "1K"),
            (Scale::Millions, "0"),
            (Scale::TrillionsT, "0T"),
            (Scale::Scientific, "1E+03"),
        ] {
            let pattern = format!("#,##0{}", scale.parts().0);
            assert_eq!(number(&pattern, 1234.56), shown, "{scale:?}");
        }
        // The commas of the spreadsheets, with their letter or without it.
        assert_eq!(number("#,##0.0,,\"M\"", 2_500_000.0), "2.5M");
        assert_eq!(number("#,##0, \"thousand\"", 2_500.0), "3 thousand");
        assert_eq!(number("[$€] #,##0.00", 5.0), "€ 5.00");
        assert_eq!(number("[$R$-416] 0", 5.0), "R$ 5");
        assert_eq!(number("[$US$]* #,##0.00", -5.0), "US$|-5.00");
        assert_eq!(
            number("0\u{2009}\"m\"\u{2003}\"x\"", 5.0),
            "5\u{2009}m\u{2003}x"
        );
    }

    /// T086 (AC-15; PS-2607): the first rule that holds writes the number.
    #[test]
    fn b122_t086_rules_choose_the_format() {
        let grades = "[<5][Red]0.0\" failed\";[>=9]0.0\" with honours\";0.0";
        assert_eq!(number(grades, 4.0), "4.0 failed in red");
        assert_eq!(number(grades, 9.0), "9.0 with honours");
        assert_eq!(number(grades, 7.0), "7.0");
        assert_eq!(number("[<0]\"debt\"", 3.0), "3");
        assert_eq!(number("[<0]\"debt\"", -3.0), "debt");
        assert_eq!(number("[=1]0\" day\";0\" days\"", 1.0), "1 day");
        assert_eq!(number("[>nan]\"x\";0", 1.0), "x");
        // A minus sign or a parenthesis of its own is the sign.
        assert_eq!(number("[<0](0);0", -5.0), "(5)");
        assert_eq!(number("[<0]\"▼ \"0;0", -5.0), "▼ -5");
        assert_eq!(number("[<100](0);0", -5.0), "(-5)");
        // With no rules, as in every spreadsheet.
        assert_eq!(number("0;(0);\"none\"", -3.0), "(3)");
        assert_eq!(number("0;(0);\"none\"", 0.0), "none");
        assert_eq!(number("0\";\"", 1.0), "1;");
    }

    /// T086 (AC-14; NS-0382, NS-0389, NS-0390): every piece of a date with
    /// its forms, on 5 January 2014, a Sunday, at 19:08:09.
    #[test]
    fn b122_t086_the_pieces_of_a_date() {
        let at = days_from_date(2014, 1, 5) as f64 + (19.0 * 3600.0 + 8.0 * 60.0 + 9.25) / 86_400.0;
        for (pattern, shown) in [
            ("E|EEEE", "Sun|Sunday"),
            ("M|MM|MMM|MMMM", "1|01|Jan|January"),
            ("d|dd", "5|05"),
            ("yy|yyyy", "14|2014"),
            ("G", "AD"),
            ("D|DD|DDD", "5|05|005"),
            ("w|ww", "2|02"),
            ("W", "2"),
            ("F", "1"),
            ("h|hh|H|HH", "7|07|19|19"),
            ("K|KK|k|kk", "7|07|19|19"),
            ("m|mm", "8|08"),
            ("s|ss", "9|09"),
            ("a", "PM"),
            ("S|SS|SSS|SSSS|SSSSS", "2|25|250|2500|25000"),
            ("D' days into the year'", "5 days into the year"),
            ("d 'o''clock'", "5 o'clock"),
        ] {
            assert_eq!(date(pattern, at), shown, "{pattern}");
        }
        let midnight = at.floor();
        assert_eq!(date("h|H|K|k|a", midnight), "12|0|0|24|AM");
        assert_eq!(date("G yyyy", days_from_date(-43, 3, 15) as f64), "BC -043");
    }

    /// NS-0389: weeks start and count as in the region.
    #[test]
    fn b122_t086_weeks_are_those_of_the_region() {
        let week = |region: &str, (y, m, d): (i32, i32, i32)| {
            let locale = Locale::of("en", Some(region));
            Pattern::read("w W").date(days_from_date(y, m, d) as f64, &locale)
        };
        // By ISO 8601, 1 January 2021 is in week 53 of 2020 and 30
        // December 2024 in week 1 of 2025.
        assert_eq!(week("DE", (2021, 1, 1)), "53 0");
        assert_eq!(week("DE", (2021, 1, 4)), "1 1");
        assert_eq!(week("DE", (2024, 12, 30)), "1 5");
        assert_eq!(week("US", (2021, 1, 1)), "1 1");
        assert_eq!(week("US", (2021, 1, 3)), "2 2");
        assert_eq!(week("US", (2024, 12, 29)), "1 5");
        assert_eq!(week("EG", (2021, 1, 2)), "2 2");
    }

    /// T086 (AC-13): what is written is read the same.
    #[test]
    fn b122_t086_a_pattern_is_read_as_it_was_written() {
        for pattern in [
            "#,##0.00",
            "0",
            "#0",
            "0,000.0##",
            "#,#00",
            "?,???.??",
            "#,##0 ?/?;[Red]0",
            "[<0][Red]\"(\"#,##0.00\")\";[>=1000.5]#,##0[Thousands]\"K\";0%",
            "[$R$] #,##0\u{2009}\"kg\"* [Percent]",
            "\"say \"\\\"\"hi\"\\\"\"\"",
            "0.00E+00",
            "??/16\" in\"",
            "EEEE, d 'de' MMMM 'de' yyyy HH:mm:ss.SSS",
            "[Text]\"none\"",
            "\"To: \"@",
        ] {
            let read = Pattern::read(pattern);
            assert_eq!(
                Pattern::read(&read.write()),
                read,
                "{pattern}: {}",
                read.write()
            );
        }
        let own = Pattern {
            kind: PatternKind::Number,
            sections: vec![Section {
                pieces: vec![
                    Piece::Integers {
                        digits: 4,
                        fill: Fill::Zeros,
                        separator: true,
                    },
                    Piece::Fraction(FractionPrecision::Exactly(8)),
                    Piece::Text("a\"b;c".into()),
                    Piece::Scale(Scale::MillionsM),
                ],
                ..Section::default()
            }],
        };
        assert_eq!(Pattern::read(&own.write()), own);
    }

    /// T086 (NS-0383, NS-0391): text before and after that of the cell.
    #[test]
    fn b122_t086_a_format_of_text() {
        let text = |pattern: &str| Pattern::read(pattern).text("Need an address");
        assert_eq!(text("\"Notify: \"@"), "Notify: Need an address");
        assert_eq!(text("[Text]\"Hidden\""), "Hidden");
        assert_eq!(text("@ m"), "Need an address m");
    }

    #[test]
    fn pxv_18_the_kind_of_a_pattern() {
        for (pattern, kind) in [
            ("#,##0.00 \"kg\"", PatternKind::Number),
            ("dd/MM/yyyy", PatternKind::Date),
            ("h:mm a", PatternKind::Date),
            ("@ \"m\"", PatternKind::Text),
            ("[Text]\"d\"", PatternKind::Text),
            ("0.00E+00", PatternKind::Number),
            ("#,##0[Hundreds]\"C\"", PatternKind::Number),
            ("General", PatternKind::Number),
            ("\"@ day\"", PatternKind::Number),
            ("[$kr] 0", PatternKind::Number),
        ] {
            assert_eq!(kind_of(pattern), kind, "{pattern}");
        }
    }

    /// Patterns of a damaged file take no long time and stop nothing.
    #[test]
    fn long_and_broken_patterns_are_read() {
        for pattern in [
            "0.".to_owned() + &"0".repeat(100_000),
            "?".repeat(100_000) + "/" + &"?".repeat(100_000),
            "0-".repeat(50_000),
            "[".repeat(100_000),
            "\"".repeat(99_999),
            "0;".repeat(50_000),
            "y".repeat(100_000),
            "S".repeat(100_000),
            "[$".to_owned(),
            "\\".to_owned(),
            "*".to_owned(),
            "?/0".to_owned(),
            "?/99999".to_owned(),
            "?/4".to_owned(),
            "???/???".to_owned(),
        ] {
            let read = Pattern::read(&pattern);
            for n in [0.0, -1.5, 1e300, f64::MIN_POSITIVE] {
                read.number(n, &Locale::en_us());
                read.date(n, &Locale::en_us());
            }
        }
        // A fraction of a number of any size is right.
        for (n, shown) in [(2.25, "9/4"), (1e20, "400000000000000000000/4")] {
            assert_eq!(Pattern::read("?/4").number(n, &Locale::en_us()).1, shown);
        }
        let mixed = Pattern::read("# ?/4").number(1e20, &Locale::en_us()).1;
        assert_eq!(mixed.trim_end(), "100000000000000000000");
        // Many places for decimals do not write the spaces of a long one each.
        let many = "0.? ".repeat(3_000) + "0." + &"0".repeat(10_000);
        let (_, text, _) = Pattern::read(&many).number(1.5, &Locale::en_us());
        assert!(text.len() < 2 * many.len(), "{}", text.len());
    }
}
