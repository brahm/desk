// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Norwegian Nynorsk.

use super::{Words, one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "nn",
    name: "Norwegian Nynorsk",
    regions: &["NO"],
    months: ["januar", "februar", "mars", "april", "mai", "juni", "juli", "august", "september", "oktober", "november", "desember"],
    months_of: ["januar", "februar", "mars", "april", "mai", "juni", "juli", "august", "september", "oktober", "november", "desember"],
    short_months: ["jan", "feb", "mar", "apr", "mai", "jun", "jul", "aug", "sep", "okt", "nov", "des"],
    weekdays: ["sundag", "måndag", "tysdag", "onsdag", "torsdag", "fredag", "laurdag"],
    short_weekdays: ["sø", "må", "ty", "on", "to", "fr", "la"],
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
    day_periods: ["f.m.", "e.m."],
    eras: ["f.Kr.", "e.Kr."],
    true_word: "SANN",
    false_word: "USANN",
    plural: one_and_many,
    units: [
        ("v", &["veke", "veker"]),
        ("d", &["dag", "dagar"]),
        ("t", &["time", "timar"]),
        ("min", &["minutt", "minutt"]),
        ("s", &["sekund", "sekund"]),
        ("ms", &["millisekund", "millisekund"]),
    ],
    currency_after: true,
    currency_space: true,
};
