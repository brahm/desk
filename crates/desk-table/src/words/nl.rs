// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Dutch, of the Netherlands and Belgium.

use super::{Words, one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "nl",
    name: "Dutch",
    regions: &["NL", "AW", "BE", "BQ", "CW", "SR", "SX"],
    months: ["januari", "februari", "maart", "april", "mei", "juni", "juli", "augustus", "september", "oktober", "november", "december"],
    months_of: ["januari", "februari", "maart", "april", "mei", "juni", "juli", "augustus", "september", "oktober", "november", "december"],
    short_months: ["jan", "feb", "mrt", "apr", "mei", "jun", "jul", "aug", "sep", "okt", "nov", "dec"],
    weekdays: ["zondag", "maandag", "dinsdag", "woensdag", "donderdag", "vrijdag", "zaterdag"],
    short_weekdays: ["zo", "ma", "di", "wo", "do", "vr", "za"],
    long: "{d} {month} {y}",
    medium: "{d} {mon} {y}",
    full: "{weekday} {d} {month} {y}",
    month_year: "{month} {y}",
    mon_year: "{mon} {y}",
    day_month: "{d} {month}",
    day_mon: "{d} {mon}",
    weekday_day: "{wd} {d} {mon}",
    weekday_date: "{wd} {d} {mon} {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["a.m.", "p.m."],
    eras: ["v.Chr.", "n.Chr."],
    true_word: "WAAR",
    false_word: "ONWAAR",
    plural: one_and_many,
    units: [
        ("w", &["week", "weken"]),
        ("d", &["dag", "dagen"]),
        ("u", &["uur", "uur"]),
        ("min", &["minuut", "minuten"]),
        ("s", &["seconde", "seconden"]),
        ("ms", &["milliseconde", "milliseconden"]),
    ],
    currency_after: false,
    currency_space: true,
};
