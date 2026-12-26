// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! List styles and the numbering of list items (LST-02 to LST-05).
//!
//! A list style sets, for each of its nine levels, the label that starts
//! an item, a bullet or a number, and where the label and the text go. It
//! sets nothing about the look of the text, which comes from the
//! paragraph (STY-01). A paragraph is an item of a list when it resolves
//! to a list style whose level has a label; its level and where it starts
//! counting are attributes of the paragraph.
//!
//! Numbers count per list style: an item takes the number after the last
//! item of its style and level, and an item at a level resets the levels
//! below it, so that 1, 1.1, 1.2, 2 counts as an outline does. Paragraphs
//! outside the list do not break the count, as in Pages, where the next
//! list continues from the previous one unless it is set to start again.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use crate::Rgba;
use crate::document::Document;
use crate::error::ModelError;
use crate::format::{ParaAttrs, ParaFormat};
use crate::id::NodeId;
use crate::op::Op;
use crate::picture::Picture;
use crate::style::{Style, StyleFamily, StyleId, Styles};
use crate::text::{Paragraph, Position};
use crate::transaction::Edit;
use crate::units::Length;

/// How many levels a list has, as in Pages.
pub const LIST_LEVELS: usize = 9;

/// How a number is written (LST-04).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NumberFormat {
    /// 1, 2, 3.
    #[default]
    Decimal,
    /// I, II, III.
    UpperRoman,
    /// i, ii, iii.
    LowerRoman,
    /// A, B, C.
    UpperAlpha,
    /// a, b, c.
    LowerAlpha,
    /// ①, ②, ③, to 50 (PXV-45).
    Circled,
    /// 一, 二, 三: the numbers of Chinese and Japanese.
    Counting,
    /// 壹, 贰, 叁: the numbers of simplified Chinese for amounts.
    SimplifiedFormal,
    /// 壹, 貳, 參: the numbers of traditional Chinese for amounts.
    TraditionalFormal,
    /// 壱, 弐, 参: the numbers of Japanese for amounts.
    JapaneseFormal,
    /// 甲, 乙, 丙: the ten heavenly stems.
    Stems,
    /// 子, 丑, 寅: the twelve earthly branches.
    Branches,
    /// ア, イ, ウ: the katakana in the order of the dictionary.
    Katakana,
    /// イ, ロ, ハ: the katakana in the order of the Iroha.
    Iroha,
    /// 가, 나, 다: syllables of Korean.
    Hangul,
    /// ㄱ, ㄴ, ㄷ: consonants of Korean.
    Consonants,
    /// 일, 이, 삼: the numbers of Korean.
    Korean,
}

impl NumberFormat {
    /// Writes a number. One that a format has no way to write, as zero in
    /// all but the decimal, is written in decimal. Letters go on after z as
    /// aa, ab.
    pub fn write(self, n: u32) -> String {
        let written = match self {
            Self::Decimal => None,
            Self::UpperRoman => roman(n),
            Self::LowerRoman => roman(n).map(|r| r.to_lowercase()),
            Self::UpperAlpha => letters(n, "ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
            Self::LowerAlpha => letters(n, "abcdefghijklmnopqrstuvwxyz"),
            Self::Circled => circled(n),
            Self::Counting => COUNTING.write(n),
            Self::SimplifiedFormal => SIMPLIFIED.write(n),
            Self::TraditionalFormal => TRADITIONAL.write(n),
            Self::JapaneseFormal => JAPANESE.write(n),
            Self::Stems => one_of(n, "甲乙丙丁戊己庚辛壬癸"),
            Self::Branches => one_of(n, "子丑寅卯辰巳午未申酉戌亥"),
            Self::Katakana => letters(
                n,
                "アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワヲン",
            ),
            Self::Iroha => letters(
                n,
                "イロハニホヘトチリヌルヲワカヨタレソツネナラムウヰノオクヤマケフコエテアサキユメミシヱヒモセスン",
            ),
            Self::Hangul => letters(n, "가나다라마바사아자차카타파하"),
            Self::Consonants => letters(n, "ㄱㄴㄷㄹㅁㅂㅅㅇㅈㅊㅋㅌㅍㅎ"),
            Self::Korean => KOREAN.write(n),
        };
        written.unwrap_or_else(|| n.to_string())
    }
}

/// How a language writes numbers with a sign for each digit and one for
/// its place, as 三百二十.
struct Places {
    /// The signs of 0 to 9. That of 0 is a space in a language that says
    /// nothing for the places without a digit.
    digits: &'static str,
    /// The signs of ten, a hundred, a thousand and ten thousand.
    places: &'static str,
    /// Where 1 is not said before its place.
    one: SilentOne,
}

/// Where the digit 1 is not said before its place.
#[derive(PartialEq)]
enum SilentOne {
    Never,
    /// Before the ten that starts a number, as in 十二.
    FirstTen,
    /// Before every place, as in 백십.
    Always,
}

const COUNTING: Places = Places {
    digits: "零一二三四五六七八九",
    places: "十百千万",
    one: SilentOne::FirstTen,
};
const SIMPLIFIED: Places = Places {
    digits: "零壹贰叁肆伍陆柒捌玖",
    places: "拾佰仟万",
    one: SilentOne::Never,
};
const TRADITIONAL: Places = Places {
    digits: "零壹貳參肆伍陸柒捌玖",
    places: "拾佰仟萬",
    one: SilentOne::Never,
};
const JAPANESE: Places = Places {
    digits: " 壱弐参四伍六七八九",
    places: "拾百阡萬",
    one: SilentOne::Never,
};
const KOREAN: Places = Places {
    digits: " 일이삼사오육칠팔구",
    places: "십백천만",
    one: SilentOne::Always,
};

impl Places {
    /// A number from 1 to 99,999,999.
    fn write(&self, n: u32) -> Option<String> {
        if n == 0 || n > 99_999_999 {
            return None;
        }
        let mut out = String::new();
        // Whether there are places without a digit since the last one.
        let mut gap = false;
        for power in (0..8).rev() {
            let digit = n / 10_u32.pow(power) % 10;
            let place = power as usize % 4;
            if digit == 0 {
                gap = !out.is_empty();
            } else {
                if gap {
                    out.extend(self.digits.chars().next().filter(|c| *c != ' '));
                    gap = false;
                }
                let silent = digit == 1
                    && match self.one {
                        SilentOne::Never => false,
                        SilentOne::FirstTen => place == 1 && out.is_empty(),
                        SilentOne::Always => place > 0 || power == 4 && out.is_empty(),
                    };
                if !silent {
                    out.extend(self.digits.chars().nth(digit as usize));
                }
                if place > 0 {
                    out.extend(self.places.chars().nth(place - 1));
                }
            }
            if power == 4 && n >= 10_000 {
                out.extend(self.places.chars().nth(3));
                gap = false;
            }
        }
        Some(out)
    }
}

/// A number in a circle, which Unicode has to 50.
fn circled(n: u32) -> Option<String> {
    let code = match n {
        1..=20 => 0x2460 + n - 1,
        21..=35 => 0x3251 + n - 21,
        36..=50 => 0x32B1 + n - 36,
        _ => return None,
    };
    char::from_u32(code).map(String::from)
}

/// The sign of a place in a sequence that ends.
fn one_of(n: u32, signs: &str) -> Option<String> {
    let at = n.checked_sub(1)? as usize;
    signs.chars().nth(at).map(String::from)
}

fn roman(mut n: u32) -> Option<String> {
    if n == 0 || n > 3999 {
        return None;
    }
    const DIGITS: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut out = String::new();
    for (value, digits) in DIGITS {
        while n >= value {
            out.push_str(digits);
            n -= value;
        }
    }
    Some(out)
}

/// A number in the letters of an alphabet, which go on after the last one
/// as aa, ab.
fn letters(mut n: u32, alphabet: &str) -> Option<String> {
    if n == 0 {
        return None;
    }
    let count = alphabet.chars().count() as u32;
    let mut out = Vec::new();
    while n > 0 {
        n -= 1;
        out.extend(alphabet.chars().nth((n % count) as usize));
        n /= count;
    }
    Some(out.into_iter().rev().collect())
}

/// What starts an item of a list.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum ListLabel {
    /// Nothing: the level is not a list.
    #[default]
    None,
    /// A bullet: any text, such as "•" or "+" (LST-03).
    Bullet(Arc<str>),
    /// An image bullet (LST-03), as high as the text at the size of the
    /// level.
    Image(Picture),
    /// A number (LST-04), between a prefix and a suffix, as "(" and ")".
    /// A tiered number starts with the label of the item above it, as
    /// 1.1 under 1. does in Legal (LST-05).
    Number {
        /// How the number is written.
        format: NumberFormat,
        /// The text before the number.
        prefix: Arc<str>,
        /// The text after the number.
        suffix: Arc<str>,
        /// Whether the label of the level above comes first.
        tiered: bool,
    },
}

impl ListLabel {
    /// A bullet.
    pub fn bullet(text: &str) -> Self {
        Self::Bullet(text.into())
    }

    /// A number with a suffix, as "1.".
    pub fn number(format: NumberFormat, suffix: &str) -> Self {
        Self::Number {
            format,
            prefix: "".into(),
            suffix: suffix.into(),
            tiered: false,
        }
    }

    /// Whether the level has a label.
    pub fn is_some(&self) -> bool {
        !matches!(self, Self::None)
    }

    /// Whether two labels are of one kind: both none, both text, both
    /// pictures, or numbers written in one way.
    fn same_kind(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Number {
                    format, tiered: t, ..
                },
                Self::Number {
                    format: g,
                    tiered: u,
                    ..
                },
            ) => format == g && t == u,
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }
}

/// A level of a list style.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ListLevel {
    /// The label.
    pub label: ListLabel,
    /// The number of the first item (LST-04), 1 for a level without
    /// numbers.
    pub start: u32,
    /// The distance from the left indent of the paragraph to the label.
    pub label_indent: Length,
    /// The distance from the label to the text, or the width of the label
    /// when it is wider. Every line of the item starts with the text.
    pub text_indent: Length,
    /// The size of the label, in percent (LST-03): of the size of the text
    /// when it scales with the text, and of 12 points otherwise.
    pub size: u16,
    /// Whether the label scales with the text.
    pub scale_with_text: bool,
    /// How far the label is raised above the baseline, lowered when
    /// negative (LST-03).
    pub raise: Length,
    /// The color of the label, or the color of the text when `None`.
    pub color: Option<Rgba>,
    /// What follows the label: a tab, as in the lists of Pages, or a
    /// space or nothing, as a list from Word or ODF may have.
    pub followed_by: LabelFollow,
}

/// What follows the label of a list item (`text:label-followed-by` of
/// ODF, `w:suff` of Word).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LabelFollow {
    /// A tab: the text starts at the indent of the list, or at a tab stop
    /// when the label leaves no room (step 19k of W1).
    #[default]
    Tab,
    /// A space.
    Space,
    /// Nothing.
    Nothing,
}

impl ListLevel {
    /// A level with a label at the indents of Pages for a level, from 0:
    /// the label 18 points further in at each level.
    pub fn new(label: ListLabel, level: usize, text_indent: Length) -> Self {
        Self {
            start: 1,
            label,
            label_indent: Length::from_points(18 * level as i32),
            text_indent,
            size: 100,
            scale_with_text: true,
            raise: Length::ZERO,
            color: None,
            followed_by: LabelFollow::Tab,
        }
    }

    /// Whether the level does nothing to a paragraph: it has no label, and
    /// no indents of its own, which a level with no label keeps (LST-02).
    pub fn is_plain(&self) -> bool {
        !self.label.is_some()
            && self.label_indent == Length::ZERO
            && self.text_indent == Length::ZERO
    }
}

impl Default for ListLevel {
    fn default() -> Self {
        Self::new(ListLabel::None, 0, Length::ZERO)
    }
}

/// A list style (STY-01).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListStyle {
    /// The identifier.
    pub id: StyleId,
    /// The name shown to the user.
    pub name: Arc<str>,
    /// The shortcut that applies the style, from 1 for Ctrl+1 to 8 for Ctrl+8
    /// (STY-04).
    pub shortcut: Option<u8>,
    /// The levels, from the first.
    pub levels: Arc<[ListLevel; LIST_LEVELS]>,
}

impl ListStyle {
    /// A list style from a level for each depth.
    pub fn from_levels(id: StyleId, name: &str, level: impl Fn(usize) -> ListLevel) -> Self {
        Self {
            id,
            name: name.into(),
            shortcut: None,
            levels: Arc::new(std::array::from_fn(level)),
        }
    }

    /// Bullets, as the Bullet style of Pages: "•" a point low, with the
    /// text 9 points after it.
    pub fn bullet(id: StyleId, name: &str) -> Self {
        Self::from_levels(id, name, |level| ListLevel {
            raise: Length::from_points(-1),
            ..ListLevel::new(ListLabel::bullet("\u{2022}"), level, Length::from_points(9))
        })
    }

    /// No label at any level, for a paragraph that has the indents of a
    /// list and no label (LST-02).
    pub fn none(id: StyleId, name: &str) -> Self {
        Self::from_levels(id, name, |level| {
            ListLevel::new(ListLabel::None, level, Length::ZERO)
        })
    }

    /// Bullets half as large again, a little lower to stay on the middle
    /// of the letters.
    pub fn big_bullet(id: StyleId, name: &str) -> Self {
        Self::from_levels(id, name, |level| ListLevel {
            raise: Length::from_points(-2),
            size: 150,
            ..ListLevel::new(
                ListLabel::bullet("\u{2022}"),
                level,
                Length::from_points(12),
            )
        })
    }

    /// Dashes.
    pub fn dash(id: StyleId, name: &str) -> Self {
        Self::from_levels(id, name, |level| {
            ListLevel::new(
                ListLabel::bullet("\u{2013}"),
                level,
                Length::from_points(12),
            )
        })
    }

    /// Image bullets of one picture.
    pub fn image(id: StyleId, name: &str, picture: &Picture) -> Self {
        Self::from_levels(id, name, |level| {
            ListLevel::new(
                ListLabel::Image(picture.clone()),
                level,
                Length::from_points(18),
            )
        })
    }

    /// Capital letters: A. at every level.
    pub fn lettered(id: StyleId, name: &str) -> Self {
        Self::from_levels(id, name, |level| {
            ListLevel::new(
                ListLabel::number(NumberFormat::UpperAlpha, "."),
                level,
                Length::from_points(18),
            )
        })
    }

    /// Notes: a triangle, a dash and a bullet, and the same again deeper.
    pub fn note_taking(id: StyleId, name: &str) -> Self {
        const LABELS: [&str; 3] = ["\u{25B8}", "\u{2013}", "\u{2022}"];
        Self::from_levels(id, name, |level| {
            ListLevel::new(
                ListLabel::bullet(LABELS[level % LABELS.len()]),
                level,
                Length::from_points(14),
            )
        })
    }

    /// Numbers, as the Numbered style of Pages: 1. at every level.
    pub fn numbered(id: StyleId, name: &str) -> Self {
        Self::from_levels(id, name, |level| {
            ListLevel::new(
                ListLabel::number(NumberFormat::Decimal, "."),
                level,
                Length::from_points(18),
            )
        })
    }

    /// The Harvard style of Pages (LST-05): I., A., 1., a), (1), (a), i),
    /// (i) and i.
    pub fn harvard(id: StyleId, name: &str) -> Self {
        use NumberFormat::*;
        let labels: [(NumberFormat, &str, &str); LIST_LEVELS] = [
            (UpperRoman, "", "."),
            (UpperAlpha, "", "."),
            (Decimal, "", "."),
            (LowerAlpha, "", ")"),
            (Decimal, "(", ")"),
            (LowerAlpha, "(", ")"),
            (LowerRoman, "", ")"),
            (LowerRoman, "(", ")"),
            (LowerRoman, "", "."),
        ];
        Self::from_levels(id, name, |level| {
            let (format, prefix, suffix) = labels[level];
            let label = ListLabel::Number {
                format,
                prefix: prefix.into(),
                suffix: suffix.into(),
                tiered: false,
            };
            let indent = if level == 0 { 23.4 } else { 18.0 };
            ListLevel::new(label, level, Length::from_pt(indent))
        })
    }

    /// The Legal style of Pages (LST-05): 1., 1.1., 1.1.1., with the text
    /// further from deeper labels.
    pub fn legal(id: StyleId, name: &str) -> Self {
        const INDENTS: [f64; LIST_LEVELS] =
            [18.0, 32.4, 43.2, 52.56, 62.64, 72.0, 82.8, 92.16, 102.96];
        Self::from_levels(id, name, |level| {
            let label = ListLabel::Number {
                format: NumberFormat::Decimal,
                prefix: "".into(),
                suffix: ".".into(),
                // The first level has no level above it.
                tiered: level > 0,
            };
            ListLevel::new(label, level, Length::from_pt(INDENTS[level]))
        })
    }

    /// A level, the last one past the end.
    pub fn level(&self, level: u8) -> &ListLevel {
        &self.levels[usize::from(level).min(LIST_LEVELS - 1)]
    }

    /// The levels, with the one that an item of this formatting has of its
    /// own in its place.
    fn levels_with(&self, format: &ParaFormat) -> Arc<[ListLevel; LIST_LEVELS]> {
        let mut levels = self.levels.clone();
        if let Some(own) = &format.list_override {
            let level = usize::from(format.list_level).min(LIST_LEVELS - 1);
            Arc::make_mut(&mut levels)[level] = (**own).clone();
        }
        levels
    }

    /// Whether any level has a label.
    pub fn has_labels(&self) -> bool {
        self.levels.iter().any(|l| l.label.is_some())
    }
}

/// An item of a list: a paragraph with a label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListItem {
    /// The list style.
    pub style: StyleId,
    /// The level, from 0.
    pub level: u8,
    /// The number, for a numbered level.
    pub number: Option<u32>,
    /// The text of the label, as "1.1." or "•".
    pub label: String,
    /// The definition of the level.
    pub definition: ListLevel,
}

/// Counts the items of the lists of a sequence of paragraphs, as they
/// follow each other in a text flow.
#[derive(Default)]
pub struct Numbering {
    counters: HashMap<StyleId, [Option<(u32, String)>; LIST_LEVELS]>,
}

impl Numbering {
    /// A numbering with nothing counted yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The item that the next paragraph is, with its resolved format, or
    /// `None` when it is not in a list.
    pub fn next(&mut self, styles: &Styles, format: &ParaFormat) -> Option<ListItem> {
        let id = format.list_style?;
        let style = styles.list(id)?;
        let level = usize::from(format.list_level).min(LIST_LEVELS - 1);
        let mut definition = format
            .list_override
            .as_deref()
            .unwrap_or(&style.levels[level])
            .clone();
        if definition.is_plain() {
            return None;
        }
        // A header, or an item with no label, takes no number: its text
        // starts where the text of the items starts (B-052, LST-02).
        if format.list_header || !definition.label.is_some() {
            definition.label = ListLabel::None;
            return Some(ListItem {
                style: id,
                level: level as u8,
                number: None,
                label: String::new(),
                definition,
            });
        }
        let counters = self.counters.entry(id).or_default();
        let number = format.list_start.unwrap_or(match &counters[level] {
            Some((n, _)) => n.saturating_add(1),
            None => definition.start,
        });
        let label = match &definition.label {
            ListLabel::None => String::new(),
            ListLabel::Bullet(text) => text.to_string(),
            ListLabel::Image(_) => String::new(),
            ListLabel::Number {
                format,
                prefix,
                suffix,
                tiered,
            } => {
                let above = if *tiered && level > 0 {
                    counters[level - 1]
                        .as_ref()
                        .map_or("", |(_, label)| label.as_str())
                } else {
                    ""
                };
                format!("{above}{prefix}{}{suffix}", format.write(number))
            }
        };
        counters[level] = Some((number, label.clone()));
        for below in &mut counters[level + 1..] {
            *below = None;
        }
        Some(ListItem {
            style: id,
            level: level as u8,
            number: matches!(definition.label, ListLabel::Number { .. }).then_some(number),
            label,
            definition,
        })
    }
}

impl Styles {
    /// The list items of a sequence of paragraphs, one entry for each.
    pub fn list_items<'a>(
        &self,
        paragraphs: impl IntoIterator<Item = &'a Paragraph>,
    ) -> Vec<Option<ListItem>> {
        let mut numbering = Numbering::new();
        paragraphs
            .into_iter()
            .map(|paragraph| {
                let format = self.resolve_paragraph(paragraph.style(), paragraph.attrs());
                numbering.next(self, &format)
            })
            .collect()
    }
}

/// A list that the start of a paragraph asks for, as "1. " does when
/// automatic lists are on (LST-01).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marker {
    /// The bytes of the text that the marker takes, its space included.
    pub len: usize,
    /// The kind of list.
    pub kind: MarkerKind,
}

/// The kind of list a marker asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkerKind {
    /// Bullets of this text: "•", "-", "*" or "+".
    Bullet(char),
    /// Numbers of this format and a point, starting at this number.
    Number(NumberFormat, u32),
    /// Numbers and a parenthesis, as "1)", starting at this number.
    Parenthesized(u32),
}

impl MarkerKind {
    /// The name of the list style that the marker makes.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Bullet('\u{2022}') => "Bullet",
            Self::Bullet('-') => "Dash",
            Self::Bullet('+') => "Plus",
            Self::Bullet(_) => "Asterisk",
            Self::Number(NumberFormat::UpperRoman, _) => "Roman",
            Self::Number(NumberFormat::LowerRoman, _) => "Lower Roman",
            Self::Number(NumberFormat::UpperAlpha, _) => "Lettered",
            Self::Number(NumberFormat::LowerAlpha, _) => "Lower Lettered",
            // 1, 2, 3: no marker asks for the sequences of East Asia.
            Self::Number(..) => "Numbered",
            Self::Parenthesized(_) => "Numbered Parenthesis",
        }
    }

    /// The list style that the marker makes.
    pub fn style(&self, id: StyleId) -> ListStyle {
        let name = self.name();
        match self {
            Self::Bullet('\u{2022}') => ListStyle::bullet(id, name),
            Self::Bullet(c) => {
                let mut style = ListStyle::bullet(id, name);
                let label = ListLabel::Bullet(c.to_string().into());
                style.levels = Arc::new(std::array::from_fn(|level| ListLevel {
                    label: label.clone(),
                    ..style.levels[level].clone()
                }));
                style
            }
            Self::Number(NumberFormat::Decimal, _) => ListStyle::numbered(id, name),
            Self::Number(format, _) => ListStyle::from_levels(id, name, |level| {
                ListLevel::new(
                    ListLabel::number(*format, "."),
                    level,
                    Length::from_points(18),
                )
            }),
            Self::Parenthesized(_) => ListStyle::from_levels(id, name, |level| {
                ListLevel::new(
                    ListLabel::number(NumberFormat::Decimal, ")"),
                    level,
                    Length::from_points(18),
                )
            }),
        }
    }
}

/// The marker at the start of a paragraph's text, if it starts with
/// "•", "-", "*" or "+", a number, "a", "A", "i" or "I" and a point, or a
/// number and a parenthesis, followed by a space and more text (LST-01).
pub fn detect_marker(text: &str) -> Option<Marker> {
    let (head, rest) = text.split_once(' ')?;
    if rest.trim().is_empty() {
        return None;
    }
    let len = head.len() + 1;
    let mut chars = head.chars();
    let kind = match (chars.next()?, chars.as_str()) {
        (c @ ('\u{2022}' | '-' | '*' | '+'), "") => MarkerKind::Bullet(c),
        (_, _) if head.ends_with(')') => {
            let digits = &head[..head.len() - 1];
            if digits.is_empty() || digits.len() > 6 || !digits.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            MarkerKind::Parenthesized(digits.parse().ok()?)
        }
        (_, _) => {
            let number = head.strip_suffix('.')?;
            match number {
                "a" => MarkerKind::Number(NumberFormat::LowerAlpha, 1),
                "A" => MarkerKind::Number(NumberFormat::UpperAlpha, 1),
                "i" => MarkerKind::Number(NumberFormat::LowerRoman, 1),
                "I" => MarkerKind::Number(NumberFormat::UpperRoman, 1),
                digits if !digits.is_empty() && digits.len() <= 6 => {
                    if !digits.bytes().all(|b| b.is_ascii_digit()) {
                        return None;
                    }
                    MarkerKind::Number(NumberFormat::Decimal, digits.parse().ok()?)
                }
                _ => return None,
            }
        }
    };
    Some(Marker { len, kind })
}

impl Styles {
    /// Whether a paragraph of this formatting is an item of a list.
    pub fn in_list(&self, format: &ParaFormat) -> bool {
        let own = format.list_override.as_ref();
        format
            .list_style
            .and_then(|id| self.list(id))
            .is_some_and(|list| list.has_labels() || own.is_some_and(|l| l.label.is_some()))
    }

    /// Whether a paragraph of this formatting can go a step out: an item
    /// of a list that is not at its first level, or another paragraph that
    /// has an indent to lose.
    pub fn can_outdent(&self, format: &ParaFormat) -> bool {
        if self.in_list(format) {
            format.list_level > 0
        } else {
            format.start_indent() > format.least_indent()
        }
    }
}

impl ParaFormat {
    /// The indent of the side that its lines start at.
    fn start_indent(&self) -> Length {
        if self.direction.is_rtl() {
            self.right_indent
        } else {
            self.left_indent
        }
    }

    /// The least that indent can be with a first line that hangs from it.
    fn least_indent(&self) -> Length {
        (-self.first_line_indent).max(Length::ZERO)
    }
}

impl Document {
    /// The level of the paragraph at `index` in its list, or none when it
    /// is not a list item.
    pub fn list_level(&self, index: usize) -> Option<u8> {
        let styles = self.styles();
        let p = self.body().get(index)?;
        let format = styles.resolve_paragraph(p.style(), p.attrs());
        styles.in_list(&format).then_some(format.list_level)
    }

    /// The paragraphs of the list item at `index` and of the items under
    /// it: the list items right after it that are deeper (PXV-11). A
    /// paragraph outside a list is alone.
    pub fn list_item_range(&self, index: usize) -> Range<usize> {
        let Some(top) = self.list_level(index) else {
            return index..index + 1;
        };
        let mut end = index + 1;
        while self.list_level(end).is_some_and(|level| level > top) {
            end += 1;
        }
        index..end
    }
}

impl Edit {
    /// Sets the attributes of a paragraph itself.
    fn set_list_attrs(
        &mut self,
        id: NodeId,
        change: impl FnOnce(&mut ParaAttrs),
    ) -> Result<(), ModelError> {
        let paragraph = self.document().paragraph(id)?;
        let mut attrs = paragraph.attrs().clone();
        change(&mut attrs);
        if &attrs != paragraph.attrs() {
            let style = paragraph.style();
            self.apply(Op::SetParagraphFormat {
                paragraph: id,
                style,
                attrs,
            })?;
        }
        Ok(())
    }

    fn paragraph_ids(&self, start: Position, end: Position) -> Result<Vec<NodeId>, ModelError> {
        Ok(self
            .document()
            .paragraph_ranges(start, end)?
            .into_iter()
            .map(|(id, _)| id)
            .collect())
    }

    /// Makes the paragraphs between two positions items of a list style,
    /// or takes them out of their list with `None` (LST-02). The items
    /// lose the level of their own that they had over the style before.
    pub fn set_list_style(
        &mut self,
        start: Position,
        end: Position,
        style: Option<StyleId>,
    ) -> Result<(), ModelError> {
        if let Some(style) = style {
            self.document()
                .styles()
                .check_family(style, StyleFamily::List)?;
        }
        for id in self.paragraph_ids(start, end)? {
            let document = self.document();
            let paragraph = document.paragraph(id)?;
            let inherited = document
                .styles()
                .resolve_paragraph(paragraph.style(), &ParaAttrs::default())
                .list_style;
            self.set_list_attrs(id, |attrs| {
                attrs.list_style = (inherited != style).then_some(style);
                attrs.list_override = None;
                // Made an item, or taken out, it is no header (B-052).
                attrs.list_header = None;
                if style.is_none() {
                    attrs.list_level = None;
                    attrs.list_start = None;
                }
            })?;
        }
        Ok(())
    }

    /// The list style that a new list gets, as Bullet: the style of the
    /// document with that name, while its first level still has a label of
    /// that kind, or else one with labels like them, or else the style
    /// added with a new identifier.
    pub fn list_style_or_add(
        &mut self,
        name: &str,
        make: impl FnOnce(StyleId, &str) -> ListStyle,
    ) -> Result<StyleId, ModelError> {
        let id = self.new_id();
        let made = make(id, name);
        let styles = self.document().styles();
        let named = styles
            .by_name(StyleFamily::List, name)
            .and_then(|style| styles.list(style.id()))
            .filter(|list| list.levels[0].label.same_kind(&made.levels[0].label));
        let labels = |list: &ListStyle| list.levels.each_ref().map(|l| (l.label.clone(), l.size));
        let alike = || {
            let wanted = labels(&made);
            styles.iter().find_map(|style| match style {
                Style::List(list) if labels(list) == wanted => Some(list),
                _ => None,
            })
        };
        if let Some(found) = named.or_else(alike) {
            return Ok(found.id);
        }
        let name = styles.unique_name(StyleFamily::List, name);
        self.apply(Op::PutStyle {
            style: Style::List(ListStyle {
                name: name.as_str().into(),
                ..made
            }),
        })?;
        Ok(id)
    }

    /// Moves the items between two positions `by` levels deeper, or out
    /// when negative, between the first level and the ninth (LST-02).
    /// With `children`, the items after them that are deeper than the
    /// first move too, as Tab does; without, only the items themselves
    /// move, as Option-Tab does in Pages and Alt+Shift+Right in Desk. Paragraphs outside a list stay.
    pub fn change_list_level(
        &mut self,
        start: Position,
        end: Position,
        by: i32,
        children: bool,
    ) -> Result<(), ModelError> {
        let document = self.document();
        let styles = document.styles();
        let body = document.body();
        let format = |p: &Paragraph| styles.resolve_paragraph(p.style(), p.attrs());
        let in_list = |f: &ParaFormat| styles.in_list(f);
        let mut ids = Vec::new();
        let mut top = None;
        for id in self.paragraph_ids(start, end)? {
            let f = format(document.paragraph(id)?);
            if in_list(&f) {
                top = Some(top.map_or(f.list_level, |t: u8| t.min(f.list_level)));
                ids.push(id);
            }
        }
        if children
            && let Some(top) = top
            && let Some(mut index) = body.index_of(end.paragraph)
        {
            index += 1;
            while let Some(p) = body.get(index) {
                let f = format(p);
                if !in_list(&f) || f.list_level <= top {
                    break;
                }
                ids.push(p.id());
                index += 1;
            }
        }
        let levels: Vec<(NodeId, u8, Option<Arc<ListLevel>>)> = ids
            .iter()
            .filter_map(|&id| {
                let f = format(document.paragraph(id).expect("found above"));
                let new = (i32::from(f.list_level) + by).clamp(0, LIST_LEVELS as i32 - 1) as u8;
                if new == f.list_level {
                    return None;
                }
                // An item with a level of its own keeps its label, at the
                // indents of the level it goes to.
                let moved = f.list_override.as_ref().and_then(|own| {
                    let style = styles.list(f.list_style?)?;
                    let to = style.level(new);
                    Some(Arc::new(ListLevel {
                        label_indent: to.label_indent,
                        text_indent: to.text_indent,
                        ..(**own).clone()
                    }))
                });
                Some((id, new, moved))
            })
            .collect();
        for (id, level, moved) in levels {
            self.set_list_attrs(id, |attrs| {
                attrs.list_level = Some(level);
                if let Some(moved) = moved {
                    attrs.list_override = Some(Some(moved));
                }
            })?;
        }
        Ok(())
    }

    /// Moves the paragraphs between two positions one step in, or out when
    /// `out`, as Increase and Decrease Indent Level of iWork do: an item of
    /// a list goes a level deeper or back, with the items under it, and
    /// another paragraph moves by one default tab from the side it starts
    /// at, its first line with it (D-180). It stops at that side, and where
    /// `widest` is the widest indent.
    pub fn indent_paragraphs(
        &mut self,
        start: Position,
        end: Position,
        out: bool,
        widest: Length,
    ) -> Result<(), ModelError> {
        self.change_list_level(start, end, if out { -1 } else { 1 }, true)?;
        for id in self.paragraph_ids(start, end)? {
            let styles = self.document().styles();
            let paragraph = self.document().paragraph(id)?;
            let format = styles.resolve_paragraph(paragraph.style(), paragraph.attrs());
            if styles.in_list(&format) {
                continue;
            }
            let side = format.start_indent();
            let new = if out {
                (side - format.default_tab_interval)
                    .max(format.least_indent())
                    .min(side)
            } else {
                (side + format.default_tab_interval).min(widest).max(side)
            };
            if new != side {
                let mut attrs = ParaAttrs::default();
                if format.direction.is_rtl() {
                    attrs.right_indent = Some(new);
                } else {
                    attrs.left_indent = Some(new);
                }
                self.merge_paragraph_attrs(id, &attrs)?;
            }
        }
        Ok(())
    }

    /// Moves the list item at `index`, with the items under it, before
    /// paragraph `before`, as counted before the move, and to `level`;
    /// the items under it keep their depth below it (PXV-11). A drop at
    /// its own place only changes its level. Gives where the paragraphs
    /// are after the move.
    pub fn move_list_item(
        &mut self,
        index: usize,
        before: usize,
        level: u8,
    ) -> Result<Range<usize>, ModelError> {
        let document = self.document();
        let Some(old) = document.list_level(index) else {
            return Err(ModelError::IndexOutOfBounds {
                index,
                len: document.body().len(),
            });
        };
        let range = document.list_item_range(index);
        let moved = self.move_paragraphs(range, before)?;
        let by = i32::from(level.min(LIST_LEVELS as u8 - 1)) - i32::from(old);
        if by != 0 {
            let body = self.document().body();
            let id = |i: usize| body.get(i).map(Paragraph::id);
            if let (Some(first), Some(last)) = (id(moved.start), id(moved.end - 1)) {
                self.change_list_level(Position::new(first, 0), Position::new(last, 0), by, false)?;
            }
        }
        Ok(moved)
    }

    /// Sets the number that an item starts its list again at, or lets it
    /// count on from the item before it with `None` (LST-04).
    pub fn set_list_start(
        &mut self,
        paragraph: NodeId,
        start: Option<u32>,
    ) -> Result<(), ModelError> {
        self.set_list_attrs(paragraph, |attrs| attrs.list_start = start.map(Some))
    }

    /// Changes the levels of the items between two positions, each from the
    /// level it has, as the bullets and numbering of the Inspector do
    /// (LST-03 to LST-05): the items get levels of their own over their
    /// list style, which [`Edit::redefine_list_style`] takes into it. An
    /// item whose level comes back to the one of its style loses its own.
    /// A paragraph with no list style stays as it is.
    pub fn change_list_items(
        &mut self,
        start: Position,
        end: Position,
        change: impl Fn(&mut ListLevel),
    ) -> Result<(), ModelError> {
        for id in self.paragraph_ids(start, end)? {
            let document = self.document();
            let styles = document.styles();
            let p = document.paragraph(id)?;
            let format = styles.resolve_paragraph(p.style(), p.attrs());
            let Some(style) = format.list_style.and_then(|id| styles.list(id)) else {
                continue;
            };
            let defined = style.level(format.list_level).clone();
            let mut level = format.list_override.as_deref().unwrap_or(&defined).clone();
            change(&mut level);
            let own = (level != defined).then(|| Arc::new(level));
            self.set_list_attrs(id, |attrs| {
                attrs.list_override = own.map(Some);
            })?;
        }
        Ok(())
    }

    /// Gives a list style the look of the list at a position: Redefine List
    /// Style from Selection (STY-06). The style of the item takes the level
    /// that the item has of its own, which the items between the positions
    /// with that style and level lose, and another style takes all the
    /// levels of the list.
    pub fn redefine_list_style(
        &mut self,
        id: StyleId,
        start: Position,
        end: Position,
    ) -> Result<(), ModelError> {
        let document = self.document();
        let styles = document.styles();
        let p = document.paragraph(start.paragraph)?;
        let format = styles.resolve_paragraph(p.style(), p.attrs());
        let Some(list) = format.list_style.and_then(|id| styles.list(id)) else {
            return Ok(());
        };
        if list.id != id {
            let mut redefined = styles.list(id).ok_or(ModelError::UnknownStyle(id))?.clone();
            redefined.levels = list.levels_with(&format);
            return self.apply(Op::PutStyle {
                style: Style::List(redefined),
            });
        }
        let (style, Some(own)) = (id, format.list_override.clone()) else {
            return Ok(());
        };
        let level = format.list_level;
        self.set_list_level(style, usize::from(level), (*own).clone())?;
        for id in self.paragraph_ids(start, end)? {
            let document = self.document();
            let p = document.paragraph(id)?;
            let f = document.styles().resolve_paragraph(p.style(), p.attrs());
            if f.list_style == Some(style) && f.list_level == level {
                self.set_list_attrs(id, |attrs| attrs.list_override = None)?;
            }
        }
        Ok(())
    }

    /// Takes the levels of their own from the items between two positions:
    /// Revert to Defined Style for a list style (STY-06).
    pub fn revert_to_list_style(
        &mut self,
        start: Position,
        end: Position,
    ) -> Result<(), ModelError> {
        for id in self.paragraph_ids(start, end)? {
            self.set_list_attrs(id, |attrs| attrs.list_override = None)?;
        }
        Ok(())
    }

    /// Changes a level of a list style, for every list with the style
    /// (LST-03 to LST-05).
    pub fn set_list_level(
        &mut self,
        style: StyleId,
        level: usize,
        definition: ListLevel,
    ) -> Result<(), ModelError> {
        let mut list = self
            .document()
            .styles()
            .list(style)
            .cloned()
            .ok_or(ModelError::UnknownStyle(style))?;
        if level >= LIST_LEVELS || list.levels[level] == definition {
            return Ok(());
        }
        Arc::make_mut(&mut list.levels)[level] = definition;
        self.apply(Op::PutStyle {
            style: Style::List(list),
        })
    }

    /// Makes a list style named `name` from the list at a position, with
    /// the level that its item has of its own, or from Bullet outside a
    /// list (STY-02, STY-03).
    pub fn new_list_style(&mut self, name: &str, from: Position) -> Result<StyleId, ModelError> {
        let styles = self.document().styles();
        if styles.by_name(StyleFamily::List, name).is_some() {
            return Err(ModelError::DuplicateStyleName(name.to_owned()));
        }
        let paragraph = self.document().paragraph(from.paragraph)?;
        let format = styles.resolve_paragraph(paragraph.style(), paragraph.attrs());
        let levels = match format.list_style.and_then(|id| styles.list(id)) {
            Some(list) => list.levels_with(&format),
            None => {
                let bullet = self.list_style_or_add("Bullet", ListStyle::bullet)?;
                let styles = self.document().styles();
                let list = styles.list(bullet);
                list.ok_or(ModelError::UnknownStyle(bullet))?.levels.clone()
            }
        };
        let id = self.new_id();
        self.apply(Op::PutStyle {
            style: Style::List(ListStyle {
                id,
                name: name.into(),
                shortcut: None,
                levels,
            }),
        })?;
        Ok(id)
    }

    /// Turns a paragraph that starts with a marker, as "1. ", into an item
    /// of a list without the marker (LST-01). Returns the length of the
    /// marker that was removed, or `None` when there was none.
    pub fn list_from_marker(&mut self, paragraph: NodeId) -> Result<Option<usize>, ModelError> {
        let document = self.document();
        let p = document.paragraph(paragraph)?;
        let format = document.styles().resolve_paragraph(p.style(), p.attrs());
        if document.styles().in_list(&format) {
            return Ok(None);
        }
        let Some(marker) = detect_marker(&p.text()) else {
            return Ok(None);
        };
        self.delete(
            Position::new(paragraph, 0),
            Position::new(paragraph, marker.len),
        )?;
        let kind = marker.kind.clone();
        let style = self.list_style_or_add(kind.name(), |id, _| kind.style(id))?;
        let at = Position::new(paragraph, 0);
        self.set_list_style(at, at, Some(style))?;
        if let MarkerKind::Number(_, n) | MarkerKind::Parenthesized(n) = marker.kind {
            self.set_list_start(paragraph, Some(n))?;
        }
        Ok(Some(marker.len))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_as_their_format_says() {
        assert_eq!(NumberFormat::UpperRoman.write(1994), "MCMXCIV");
        assert_eq!(NumberFormat::LowerRoman.write(4), "iv");
        assert_eq!(NumberFormat::UpperRoman.write(0), "0");
        assert_eq!(NumberFormat::LowerAlpha.write(1), "a");
        assert_eq!(NumberFormat::LowerAlpha.write(26), "z");
        assert_eq!(NumberFormat::UpperAlpha.write(27), "AA");
        assert_eq!(NumberFormat::UpperAlpha.write(28), "AB");
        assert_eq!(NumberFormat::Decimal.write(12), "12");
    }

    #[test]
    fn lst_01_markers_are_found_at_the_start() {
        let kind = |text: &str| detect_marker(text).map(|m| (m.kind, m.len));
        assert_eq!(kind("- item"), Some((MarkerKind::Bullet('-'), 2)));
        assert_eq!(
            kind("\u{2022} item"),
            Some((MarkerKind::Bullet('\u{2022}'), 4))
        );
        assert_eq!(kind("* item"), Some((MarkerKind::Bullet('*'), 2)));
        // Pages also takes "+" and a number with a parenthesis.
        assert_eq!(kind("+ item"), Some((MarkerKind::Bullet('+'), 2)));
        assert_eq!(kind("3) item"), Some((MarkerKind::Parenthesized(3), 3)));
        assert_eq!(kind(") item"), None);
        assert_eq!(kind("a) item"), None);
        assert_eq!(
            kind("12. item"),
            Some((MarkerKind::Number(NumberFormat::Decimal, 12), 4))
        );
        assert_eq!(
            kind("a. item"),
            Some((MarkerKind::Number(NumberFormat::LowerAlpha, 1), 3))
        );
        assert_eq!(
            kind("I. item"),
            Some((MarkerKind::Number(NumberFormat::UpperRoman, 1), 3))
        );
        assert_eq!(kind("- "), None);
        assert_eq!(kind("b. item"), None);
        assert_eq!(kind("1.5 item"), None);
        assert_eq!(kind("word item"), None);
    }
}
