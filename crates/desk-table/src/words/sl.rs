// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Slovenian. True and false are not settled in the spreadsheets of the language; a native speaker should check them.

use super::{Words, slovenian};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "sl",
    name: "Slovenian",
    regions: &["SI"],
    months: ["januar", "februar", "marec", "april", "maj", "junij", "julij", "avgust", "september", "oktober", "november", "december"],
    months_of: ["januar", "februar", "marec", "april", "maj", "junij", "julij", "avgust", "september", "oktober", "november", "december"],
    short_months: ["jan", "feb", "mar", "apr", "maj", "jun", "jul", "avg", "sep", "okt", "nov", "dec"],
    weekdays: ["nedelja", "ponedeljek", "torek", "sreda", "četrtek", "petek", "sobota"],
    short_weekdays: ["ned", "pon", "tor", "sre", "čet", "pet", "sob"],
    long: "{d}. {month} {y}",
    medium: "{d}. {mon} {y}",
    full: "{weekday}, {d}. {month} {y}",
    month_year: "{month} {y}",
    mon_year: "{mon} {y}",
    day_month: "{d}. {month}",
    day_mon: "{d}. {mon}",
    weekday_day: "{wd}, {d}. {mon}",
    weekday_date: "{wd}, {d}. {mon} {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["dop.", "pop."],
    eras: ["pr. Kr.", "po Kr."],
    true_word: "RESNIČNO",
    false_word: "NERESNIČNO",
    plural: slovenian,
    units: [
        ("ted", &["teden", "tedna", "tedni", "tednov"]),
        ("d", &["dan", "dneva", "dnevi", "dni"]),
        ("h", &["ura", "uri", "ure", "ur"]),
        ("min", &["minuta", "minuti", "minute", "minut"]),
        ("s", &["sekunda", "sekundi", "sekunde", "sekund"]),
        ("ms", &["milisekunda", "milisekundi", "milisekunde", "milisekund"]),
    ],
    currency_after: true,
    currency_space: true,
};
