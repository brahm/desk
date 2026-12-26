// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Norwegian Bokmål.

use super::{Words, one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "nb",
    name: "Norwegian Bokmål",
    regions: &["NO", "SJ"],
    months: ["januar", "februar", "mars", "april", "mai", "juni", "juli", "august", "september", "oktober", "november", "desember"],
    months_of: ["januar", "februar", "mars", "april", "mai", "juni", "juli", "august", "september", "oktober", "november", "desember"],
    short_months: ["jan", "feb", "mar", "apr", "mai", "jun", "jul", "aug", "sep", "okt", "nov", "des"],
    weekdays: ["søndag", "mandag", "tirsdag", "onsdag", "torsdag", "fredag", "lørdag"],
    short_weekdays: ["søn", "man", "tir", "ons", "tor", "fre", "lør"],
    long: "{d}. {month} {y}",
    medium: "{d}. {mon} {y}",
    full: "{weekday} {d}. {month} {y}",
    month_year: "{month} {y}",
    mon_year: "{mon} {y}",
    day_month: "{d}. {month}",
    day_mon: "{d}. {mon}",
    weekday_day: "{wd} {d}. {mon}",
    weekday_date: "{wd} {d}. {mon} {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["a.m.", "p.m."],
    eras: ["f.Kr.", "e.Kr."],
    true_word: "SANN",
    false_word: "USANN",
    plural: one_and_many,
    units: [
        ("u", &["uke", "uker"]),
        ("d", &["dag", "dager"]),
        ("t", &["time", "timer"]),
        ("min", &["minutt", "minutter"]),
        ("s", &["sekund", "sekunder"]),
        ("ms", &["millisekund", "millisekunder"]),
    ],
    currency_after: true,
    currency_space: true,
};
