// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The words of each language that Desk writes dates, durations and true
//! and false in, one file per language in `words/`, and how its dates are
//! put together (PXV-09, B-043, GNM-09). They follow the Unicode CLDR for
//! the Gregorian calendar and the Latin digits.

mod be;
mod bg;
mod ca;
mod cs;
mod de;
mod el;
mod en;
mod eo;
mod es;
mod eu;
mod fa;
mod fr;
mod gl;
mod he;
mod hi;
mod hr;
mod hu;
mod id;
mod it;
mod kk;
mod ko;
mod lt;
mod lv;
mod nb;
mod nl;
mod nn;
mod oc;
mod pa;
mod pl;
mod pt;
mod ro;
mod ru;
mod sk;
mod sl;
mod sr;
mod sr_latn;
mod sv;
mod uk;

/// The words of a language.
#[derive(Debug)]
pub struct Words {
    /// The code of the language, as in a tag such as `de-AT`: ISO 639,
    /// with the script when one language has two, as `sr-Latn`.
    pub code: &'static str,
    /// The name of the language in English, which the interface
    /// translates.
    pub name: &'static str,
    /// The region it takes when a tag names none, ISO 3166.
    pub region: &'static str,
    /// The months, from January, as they stand alone.
    pub months: [&'static str; 12],
    /// The months as a date with a day names them (the format form of
    /// CLDR, `MMMM`), which some languages decline: "1 марта".
    pub months_of: [&'static str; 12],
    /// The months abbreviated (`MMM`).
    pub short_months: [&'static str; 12],
    /// The days of the week, from Sunday.
    pub weekdays: [&'static str; 7],
    /// The days of the week abbreviated (`EEE`).
    pub short_weekdays: [&'static str; 7],
    /// A long date, from `{d}` the day, `{month}` the month of
    /// `months_of`, `{y}` the year: "{d}. {month} {y}".
    pub long: &'static str,
    /// A medium date, with `{mon}` the short month.
    pub medium: &'static str,
    /// A full date, a long one with `{weekday}`.
    pub full: &'static str,
    /// True and false, as cells show them, in capitals.
    pub true_word: &'static str,
    /// See `true_word`.
    pub false_word: &'static str,
    /// The plural form of a number: an index into the forms of the units.
    pub plural: fn(u64) -> usize,
    /// The units of a duration, weeks, days, hours, minutes and seconds:
    /// the abbreviation, and the word in each plural form.
    pub units: [(&'static str, &'static [&'static str]); 5],
    /// Whether the currency symbol goes after the amount, as "12,50 €".
    pub currency_after: bool,
    /// Whether a space parts the currency symbol from the amount.
    pub currency_space: bool,
}

impl PartialEq for Words {
    fn eq(&self, other: &Self) -> bool {
        self.code == other.code
    }
}

impl Eq for Words {}

/// The plural of English and of most languages of Europe: one form for 1.
pub fn one_and_many(n: u64) -> usize {
    usize::from(n != 1)
}

/// The plural of French and Brazilian Portuguese: one form for 0 and 1.
pub fn zero_one_and_many(n: u64) -> usize {
    usize::from(n > 1)
}

/// The plural of Russian, Ukrainian, Belarusian, Serbian and Croatian:
/// 1, 21, 31; 2 to 4, 22 to 24; and the rest.
pub fn east_slavic(n: u64) -> usize {
    if n % 10 == 1 && n % 100 != 11 {
        0
    } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
        1
    } else {
        2
    }
}

/// The plural of languages with one form for every number.
pub fn one_form(_: u64) -> usize {
    0
}

/// The plural of Czech and Slovak: 1; 2 to 4; and the rest.
pub fn czech(n: u64) -> usize {
    match n {
        1 => 0,
        2..=4 => 1,
        _ => 2,
    }
}

/// The plural of Polish: 1; 2 to 4, 22 to 24 and so on; and the rest.
pub fn polish(n: u64) -> usize {
    if n == 1 {
        0
    } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
        1
    } else {
        2
    }
}

/// The plural of Lithuanian: 1, 21, 31; 2 to 9, 22 to 29; and the rest,
/// with 11 to 19.
pub fn lithuanian(n: u64) -> usize {
    let teen = (11..=19).contains(&(n % 100));
    if n % 10 == 1 && !teen {
        0
    } else if n % 10 >= 2 && !teen {
        1
    } else {
        2
    }
}

/// The plural of Latvian: 0, 10 to 20, 30; 1, 21, 31; and the rest.
pub fn latvian(n: u64) -> usize {
    if n.is_multiple_of(10) || (11..=19).contains(&(n % 100)) {
        0
    } else if n % 10 == 1 {
        1
    } else {
        2
    }
}

/// The plural of Slovenian: 1, 101; 2, 102; 3 and 4, 103 and 104; and the
/// rest.
pub fn slovenian(n: u64) -> usize {
    match n % 100 {
        1 => 0,
        2 => 1,
        3 | 4 => 2,
        _ => 3,
    }
}

/// The plural of Romanian: 1; 0 and 2 to 19, 101 to 119; and the rest,
/// which takes "de".
pub fn romanian(n: u64) -> usize {
    if n == 1 {
        0
    } else if n == 0 || (1..=19).contains(&(n % 100)) {
        1
    } else {
        2
    }
}

/// Every language Desk has the words of, English first, which a language
/// without words falls back to.
pub static WORDS: &[&Words] = &[
    &en::WORDS,
    &be::WORDS,
    &bg::WORDS,
    &ca::WORDS,
    &cs::WORDS,
    &de::WORDS,
    &el::WORDS,
    &eo::WORDS,
    &es::WORDS,
    &eu::WORDS,
    &fa::WORDS,
    &fr::WORDS,
    &gl::WORDS,
    &he::WORDS,
    &hi::WORDS,
    &hr::WORDS,
    &hu::WORDS,
    &id::WORDS,
    &it::WORDS,
    &kk::WORDS,
    &ko::WORDS,
    &lt::WORDS,
    &lv::WORDS,
    &nb::WORDS,
    &nl::WORDS,
    &nn::WORDS,
    &oc::WORDS,
    &pa::WORDS,
    &pl::WORDS,
    &pt::WORDS,
    &ro::WORDS,
    &ru::WORDS,
    &sk::WORDS,
    &sl::WORDS,
    &sr::WORDS,
    &sr_latn::WORDS,
    &sv::WORDS,
    &uk::WORDS,
];

/// The words of a language by its code, with its script when it has one,
/// such as `de` or `sr-Latn`; none when Desk does not have them.
pub fn words_of(code: &str) -> Option<&'static Words> {
    WORDS
        .iter()
        .copied()
        .find(|w| w.code.eq_ignore_ascii_case(code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b_043_every_language_has_whole_words() {
        for words in WORDS {
            let all = words
                .months
                .iter()
                .chain(&words.months_of)
                .chain(&words.short_months)
                .chain(&words.weekdays)
                .chain(&words.short_weekdays);
            for word in all {
                assert!(!word.trim().is_empty(), "{}", words.code);
            }
            for pattern in [words.long, words.medium, words.full] {
                assert!(
                    pattern.contains("{d}") && pattern.contains("{y}"),
                    "{}",
                    words.code
                );
            }
            assert!(words.long.contains("{month}") && words.full.contains("{weekday}"));
            assert!(words.medium.contains("{mon}"), "{}", words.code);
            for n in 0..200 {
                for (_, forms) in words.units {
                    assert!((words.plural)(n) < forms.len(), "{} {n}", words.code);
                }
            }
            assert_ne!(words.true_word, words.false_word);
            assert_eq!(words.true_word, words.true_word.to_uppercase());
        }
        let codes: Vec<&str> = WORDS.iter().map(|w| w.code).collect();
        let mut sorted = codes.clone();
        sorted.dedup();
        assert_eq!(codes.len(), sorted.len());
    }
}
