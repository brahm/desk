// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Danish.

use super::{Words, one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "da",
    name: "Danish",
    regions: &["DK"],
    months: ["januar", "februar", "marts", "april", "maj", "juni", "juli", "august", "september", "oktober", "november", "december"],
    months_of: ["januar", "februar", "marts", "april", "maj", "juni", "juli", "august", "september", "oktober", "november", "december"],
    short_months: ["jan.", "feb.", "mar.", "apr.", "maj", "jun.", "jul.", "aug.", "sep.", "okt.", "nov.", "dec."],
    weekdays: ["søndag", "mandag", "tirsdag", "onsdag", "torsdag", "fredag", "lørdag"],
    short_weekdays: ["søn.", "man.", "tirs.", "ons.", "tors.", "fre.", "lør."],
    long: "{d}. {month} {y}",
    medium: "{d}. {mon} {y}",
    full: "{weekday} den {d}. {month} {y}",
    month_year: "{month} {y}",
    mon_year: "{mon} {y}",
    day_month: "{d}. {month}",
    day_mon: "{d}. {mon}",
    weekday_day: "{wd} {d}. {mon}",
    weekday_date: "{wd} {d}. {mon} {y}",
    clock: "{h}.{min} {ap}",
    day_periods: ["AM", "PM"],
    eras: ["f.Kr.", "e.Kr."],
    true_word: "SAND",
    false_word: "FALSK",
    plural: one_and_many,
    units: [
        ("uger", &["uge", "uger"]),
        ("dage", &["dag", "dage"]),
        ("t.", &["time", "timer"]),
        ("min.", &["minut", "minutter"]),
        ("sek.", &["sekund", "sekunder"]),
        ("ms", &["millisekund", "millisekunder"]),
    ],
    currency_after: true,
    currency_space: true,
};
