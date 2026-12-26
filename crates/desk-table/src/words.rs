// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The words of each language that Desk writes dates, durations and true
//! and false in, one file per language in `words/`, and how its dates are
//! put together (PXV-09, B-043, GNM-09). They follow the Unicode CLDR for
//! the Gregorian calendar and the Latin digits.

use crate::format::{Place, REGIONS};

mod ar;
mod be;
mod bg;
mod ca;
mod cs;
mod da;
mod de;
mod el;
mod en;
mod eo;
mod es;
mod eu;
mod fa;
mod fi;
mod fr;
mod gl;
mod he;
mod hi;
mod hr;
mod hu;
mod id;
mod it;
mod ja;
mod kk;
mod ko;
mod lt;
mod lv;
mod ms;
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
mod th;
mod tr;
mod uk;
mod vi;
mod zh_hans;
mod zh_hant;

/// The words of a language.
#[derive(Debug)]
pub struct Words {
    /// The code of the language, as in a tag such as `de-AT`: ISO 639,
    /// with the script when one language has two, as `sr-Latn`.
    pub code: &'static str,
    /// The name of the language in English, which the interface
    /// translates.
    pub name: &'static str,
    /// The regions where it is official, ISO 3166. The first is the one it
    /// takes when a tag names none, and the others are in order.
    pub regions: &'static [&'static str],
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
    /// A month and its year, with `{alone}` a month of `months`.
    pub month_year: &'static str,
    /// The same with the short month.
    pub mon_year: &'static str,
    /// A day and its month.
    pub day_month: &'static str,
    /// The same with the short month.
    pub day_mon: &'static str,
    /// That with `{wd}`, the short day of the week.
    pub weekday_day: &'static str,
    /// A medium date with the short day of the week.
    pub weekday_date: &'static str,
    /// A time of twelve hours, with `{ap}` one of `day_periods`. `{h0}`
    /// counts them from 0.
    pub clock: &'static str,
    /// What says that a time is before or after noon.
    pub day_periods: [&'static str; 2],
    /// The words of the era before and since the year 1.
    pub eras: [&'static str; 2],
    /// True and false, as cells show them, in capitals.
    pub true_word: &'static str,
    /// See `true_word`.
    pub false_word: &'static str,
    /// The plural form of a number: an index into the forms of the units.
    pub plural: fn(u64) -> usize,
    /// The units of a duration, from weeks to milliseconds: the
    /// abbreviation, and the word in each plural form.
    pub units: [(&'static str, &'static [&'static str]); 6],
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

/// The plural of Arabic: 0; 1; 2; 3 to 10, 103 to 110; 11 to 99, 111 to
/// 199; and the hundreds with the two numbers after each.
pub fn arabic(n: u64) -> usize {
    match n {
        0..=2 => n as usize,
        _ => match n % 100 {
            3..=10 => 3,
            11..=99 => 4,
            _ => 5,
        },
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
    &ar::WORDS,
    &be::WORDS,
    &bg::WORDS,
    &ca::WORDS,
    &cs::WORDS,
    &da::WORDS,
    &de::WORDS,
    &el::WORDS,
    &eo::WORDS,
    &es::WORDS,
    &eu::WORDS,
    &fa::WORDS,
    &fi::WORDS,
    &fr::WORDS,
    &gl::WORDS,
    &he::WORDS,
    &hi::WORDS,
    &hr::WORDS,
    &hu::WORDS,
    &id::WORDS,
    &it::WORDS,
    &ja::WORDS,
    &kk::WORDS,
    &ko::WORDS,
    &lt::WORDS,
    &lv::WORDS,
    &ms::WORDS,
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
    &th::WORDS,
    &tr::WORDS,
    &uk::WORDS,
    &vi::WORDS,
    &zh_hans::WORDS,
    &zh_hant::WORDS,
];

/// The words of a language by its code, with its script when it has one,
/// such as `de` or `sr-Latn`; none when Desk does not have them.
pub fn words_of(code: &str) -> Option<&'static Words> {
    WORDS
        .iter()
        .copied()
        .find(|w| w.code.eq_ignore_ascii_case(code))
}

/// The words of the language of a tag such as `pt-BR`, `sr-Latn-RS` or
/// `sr_RS.UTF-8@latin`, and the region that the tag names; none for what Desk
/// does not know.
pub fn of_tag(tag: &str) -> (Option<&'static Words>, Option<&'static Place>) {
    let latin = tag.contains("@latin").then_some("Latn");
    let tag = tag.split(['.', '@']).next().unwrap_or_default();
    let mut parts = tag.split(['-', '_']);
    let language = parts.next().unwrap_or_default();
    let rest: Vec<&str> = parts.collect();
    let region = rest
        .iter()
        .find_map(|p| REGIONS.iter().find(|r| r.code.eq_ignore_ascii_case(p)));
    // Serbian has words for each of its two scripts (B-043), and so has
    // Chinese, whose region tells the script when the tag does not.
    let script = rest
        .iter()
        .find(|p| p.len() == 4 && p.chars().all(|c| c.is_ascii_alphabetic()))
        .copied()
        .or(latin)
        .unwrap_or(match region.map(|r| r.code) {
            Some("TW" | "HK" | "MO") => "Hant",
            _ => "Hans",
        });
    let words = words_of(&format!("{language}-{script}")).or_else(|| words_of(language));
    (words, region)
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
            for code in words.regions {
                let known = REGIONS.iter().any(|r| r.code == *code);
                assert!(known, "{} {code}", words.code);
            }
            assert!(words.clock.contains("{min}") && words.clock.contains("{ap}"));
            assert_ne!(words.day_periods[0], words.day_periods[1], "{}", words.code);
            assert_ne!(words.true_word, words.false_word);
            assert_eq!(words.true_word, words.true_word.to_uppercase());
        }
        let codes: Vec<&str> = WORDS.iter().map(|w| w.code).collect();
        let mut sorted = codes.clone();
        sorted.dedup();
        assert_eq!(codes.len(), sorted.len());
    }

    /// PS-2003: the tags of the ten languages of Pages that came last.
    #[test]
    fn t149_a_tag_gives_the_words_of_its_script() {
        let of = |tag| {
            let (words, region) = of_tag(tag);
            (words.map(|w| w.code), region.map(|r| r.code))
        };
        assert_eq!(of("zh_CN.UTF-8"), (Some("zh-Hans"), Some("CN")));
        assert_eq!(of("zh"), (Some("zh-Hans"), None));
        assert_eq!(of("zh-HK"), (Some("zh-Hant"), Some("HK")));
        assert_eq!(of("zh-Hant-CN"), (Some("zh-Hant"), Some("CN")));
        assert_eq!(of("sr_RS.UTF-8@latin"), (Some("sr-Latn"), Some("RS")));
        assert_eq!(of("sr-RS"), (Some("sr"), Some("RS")));
        assert_eq!(of("da"), (Some("da"), None));
        assert_eq!(of("xx-FR"), (None, Some("FR")));
    }

    #[test]
    fn t149_arabic_counts_in_six_forms() {
        let forms = [0, 1, 2, 5, 10, 11, 99, 100, 102, 103, 111].map(arabic);
        assert_eq!(forms, [0, 1, 2, 3, 3, 4, 4, 5, 5, 3, 4]);
    }
}
