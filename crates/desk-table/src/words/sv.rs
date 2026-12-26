// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Swedish.

use super::{Words, one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "sv",
    name: "Swedish",
    regions: &["SE", "AX", "FI"],
    months: ["januari", "februari", "mars", "april", "maj", "juni", "juli", "augusti", "september", "oktober", "november", "december"],
    months_of: ["januari", "februari", "mars", "april", "maj", "juni", "juli", "augusti", "september", "oktober", "november", "december"],
    short_months: ["jan", "feb", "mars", "apr", "maj", "juni", "juli", "aug", "sep", "okt", "nov", "dec"],
    weekdays: ["söndag", "måndag", "tisdag", "onsdag", "torsdag", "fredag", "lördag"],
    short_weekdays: ["sön", "mån", "tis", "ons", "tors", "fre", "lör"],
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
    day_periods: ["fm", "em"],
    eras: ["f.Kr.", "e.Kr."],
    true_word: "SANT",
    false_word: "FALSKT",
    plural: one_and_many,
    units: [
        ("v", &["vecka", "veckor"]),
        ("d", &["dag", "dagar"]),
        ("h", &["timme", "timmar"]),
        ("min", &["minut", "minuter"]),
        ("s", &["sekund", "sekunder"]),
        ("ms", &["millisekund", "millisekunder"]),
    ],
    currency_after: true,
    currency_space: true,
};
