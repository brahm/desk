// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Slovak.

use super::{Words, czech};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "sk",
    name: "Slovak",
    regions: &["SK"],
    months: ["január", "február", "marec", "apríl", "máj", "jún", "júl", "august", "september", "október", "november", "december"],
    months_of: ["januára", "februára", "marca", "apríla", "mája", "júna", "júla", "augusta", "septembra", "októbra", "novembra", "decembra"],
    short_months: ["jan", "feb", "mar", "apr", "máj", "jún", "júl", "aug", "sep", "okt", "nov", "dec"],
    weekdays: ["nedeľa", "pondelok", "utorok", "streda", "štvrtok", "piatok", "sobota"],
    short_weekdays: ["ne", "po", "ut", "st", "št", "pi", "so"],
    long: "{d}. {month} {y}",
    medium: "{d}. {mon} {y}",
    full: "{weekday} {d}. {month} {y}",
    month_year: "{alone} {y}",
    mon_year: "{m}/{y}",
    day_month: "{d}. {month}",
    day_mon: "{d}. {m}.",
    weekday_day: "{wd} {d}. {m}.",
    weekday_date: "{wd} {d}. {m}. {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["AM", "PM"],
    eras: ["pred Kr.", "po Kr."],
    true_word: "PRAVDA",
    false_word: "NEPRAVDA",
    plural: czech,
    units: [
        ("týž", &["týždeň", "týždne", "týždňov"]),
        ("d", &["deň", "dni", "dní"]),
        ("h", &["hodina", "hodiny", "hodín"]),
        ("min", &["minúta", "minúty", "minút"]),
        ("s", &["sekunda", "sekundy", "sekúnd"]),
        ("ms", &["milisekunda", "milisekundy", "milisekúnd"]),
    ],
    currency_after: true,
    currency_space: true,
};
