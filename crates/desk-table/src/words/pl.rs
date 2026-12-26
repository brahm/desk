// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Polish.

use super::{Words, polish};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "pl",
    name: "Polish",
    regions: &["PL"],
    months: ["styczeń", "luty", "marzec", "kwiecień", "maj", "czerwiec", "lipiec", "sierpień", "wrzesień", "październik", "listopad", "grudzień"],
    months_of: ["stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada", "grudnia"],
    short_months: ["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"],
    weekdays: ["niedziela", "poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota"],
    short_weekdays: ["niedz", "pon", "wt", "śr", "czw", "pt", "sob"],
    long: "{d} {month} {y}",
    medium: "{d} {mon} {y}",
    full: "{weekday}, {d} {month} {y}",
    month_year: "{alone} {y}",
    mon_year: "{mon} {y}",
    day_month: "{d} {month}",
    day_mon: "{d} {mon}",
    weekday_day: "{wd}, {d} {mon}",
    weekday_date: "{wd}, {d} {mon} {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["AM", "PM"],
    eras: ["p.n.e.", "n.e."],
    true_word: "PRAWDA",
    false_word: "FAŁSZ",
    plural: polish,
    units: [
        ("tydz", &["tydzień", "tygodnie", "tygodni"]),
        ("d", &["dzień", "dni", "dni"]),
        ("godz", &["godzina", "godziny", "godzin"]),
        ("min", &["minuta", "minuty", "minut"]),
        ("s", &["sekunda", "sekundy", "sekund"]),
        ("ms", &["milisekunda", "milisekundy", "milisekund"]),
    ],
    currency_after: true,
    currency_space: true,
};
