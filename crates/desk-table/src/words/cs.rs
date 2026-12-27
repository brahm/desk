// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Czech.

use super::{Words, czech};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "cs",
    name: "Czech",
    regions: &["CZ"],
    months: ["leden", "únor", "březen", "duben", "květen", "červen", "červenec", "srpen", "září", "říjen", "listopad", "prosinec"],
    months_of: ["ledna", "února", "března", "dubna", "května", "června", "července", "srpna", "září", "října", "listopadu", "prosince"],
    short_months: ["led", "úno", "bře", "dub", "kvě", "čvn", "čvc", "srp", "zář", "říj", "lis", "pro"],
    weekdays: ["neděle", "pondělí", "úterý", "středa", "čtvrtek", "pátek", "sobota"],
    short_weekdays: ["ne", "po", "út", "st", "čt", "pá", "so"],
    long: "{d}. {month} {y}",
    medium: "{d}. {mon} {y}",
    full: "{weekday} {d}. {month} {y}",
    month_year: "{alone} {y}",
    mon_year: "{alone} {y}",
    day_month: "{d}. {month}",
    day_mon: "{d}. {m}.",
    weekday_day: "{wd} {d}. {m}.",
    weekday_date: "{wd} {d}. {m}. {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["dop.", "odp."],
    eras: ["př. n. l.", "n. l."],
    true_word: "PRAVDA",
    false_word: "NEPRAVDA",
    plural: czech,
    units: [
        ("týd", &["týden", "týdny", "týdnů"]),
        ("d", &["den", "dny", "dní"]),
        ("h", &["hodina", "hodiny", "hodin"]),
        ("min", &["minuta", "minuty", "minut"]),
        ("s", &["sekunda", "sekundy", "sekund"]),
        ("ms", &["milisekunda", "milisekundy", "milisekund"]),
    ],
    currency_after: true,
    currency_space: true,
};
