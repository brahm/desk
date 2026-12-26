// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The names that each format of file gives to the ways a list writes its
//! numbers (LST-04, PXV-45).

use desk_model::NumberFormat::{self, *};
use desk_ooxml as w;

/// The names of a way of writing numbers.
struct Names {
    format: NumberFormat,
    /// `style:num-format` of ODF. Those of East Asia are the ones of
    /// LibreOffice, as ODF leaves them to each program.
    odf: &'static str,
    /// `list-style-type` of CSS, which has none for numbers in circles.
    css: &'static str,
    /// `w:numFmt` of Word.
    word: w::NumFormat,
}

const fn names(
    format: NumberFormat,
    odf: &'static str,
    css: &'static str,
    word: w::NumFormat,
) -> Names {
    Names {
        format,
        odf,
        css,
        word,
    }
}

static NAMES: [Names; 17] = [
    names(Decimal, "1", "decimal", w::NumFormat::Decimal),
    names(UpperRoman, "I", "upper-roman", w::NumFormat::UpperRoman),
    names(LowerRoman, "i", "lower-roman", w::NumFormat::LowerRoman),
    names(UpperAlpha, "A", "upper-alpha", w::NumFormat::UpperLetter),
    names(LowerAlpha, "a", "lower-alpha", w::NumFormat::LowerLetter),
    names(
        Circled,
        "①, ②, ③, ...",
        "decimal",
        w::NumFormat::CircledDecimal,
    ),
    names(
        Counting,
        "一, 二, 三, ...",
        "simp-chinese-informal",
        w::NumFormat::Counting,
    ),
    names(
        SimplifiedFormal,
        "壹, 贰, 叁, ...",
        "simp-chinese-formal",
        w::NumFormat::LegalSimplified,
    ),
    names(
        TraditionalFormal,
        "壹, 貳, 參, ...",
        "trad-chinese-formal",
        w::NumFormat::LegalTraditional,
    ),
    names(
        JapaneseFormal,
        "壱, 弐, 参, ...",
        "japanese-formal",
        w::NumFormat::LegalJapanese,
    ),
    names(
        Stems,
        "甲, 乙, 丙, ...",
        "cjk-heavenly-stem",
        w::NumFormat::Stems,
    ),
    names(
        Branches,
        "子, 丑, 寅, ...",
        "cjk-earthly-branch",
        w::NumFormat::Branches,
    ),
    names(Katakana, "ア, イ, ウ, ...", "katakana", w::NumFormat::Aiueo),
    names(
        Iroha,
        "イ, ロ, ハ, ...",
        "katakana-iroha",
        w::NumFormat::Iroha,
    ),
    names(Hangul, "가, 나, 다, ...", "hangul", w::NumFormat::Ganada),
    names(
        Consonants,
        "ㄱ, ㄴ, ㄷ, ...",
        "hangul-consonant",
        w::NumFormat::Chosung,
    ),
    names(
        Korean,
        "일, 이, 삼, ...",
        "korean-hangul-formal",
        w::NumFormat::KoreanCounting,
    ),
];

fn of(format: NumberFormat) -> &'static Names {
    let found = NAMES.iter().find(|names| names.format == format);
    found.unwrap_or(&NAMES[0])
}

/// The `style:num-format` of ODF.
pub fn odf(format: NumberFormat) -> &'static str {
    of(format).odf
}

/// The way that a `style:num-format` with something in it writes numbers:
/// 1, 2, 3 for one that is not known.
pub fn from_odf(name: &str) -> NumberFormat {
    let found = NAMES.iter().find(|names| names.odf == name);
    found.map_or(Decimal, |names| names.format)
}

/// The `list-style-type` of CSS.
pub fn css(format: NumberFormat) -> &'static str {
    of(format).css
}

/// The `w:numFmt` of Word.
pub fn word(format: NumberFormat) -> w::NumFormat {
    of(format).word
}

/// The way that a `w:numFmt` of Word writes numbers.
pub fn from_word(format: w::NumFormat) -> NumberFormat {
    let found = NAMES.iter().find(|names| names.word == format);
    found.map_or(Decimal, |names| names.format)
}
