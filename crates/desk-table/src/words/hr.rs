// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Croatian.

use super::{Words, east_slavic};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "hr",
    name: "Croatian",
    regions: &["HR", "BA"],
    months: ["siječanj", "veljača", "ožujak", "travanj", "svibanj", "lipanj", "srpanj", "kolovoz", "rujan", "listopad", "studeni", "prosinac"],
    months_of: ["siječnja", "veljače", "ožujka", "travnja", "svibnja", "lipnja", "srpnja", "kolovoza", "rujna", "listopada", "studenoga", "prosinca"],
    short_months: ["sij", "velj", "ožu", "tra", "svi", "lip", "srp", "kol", "ruj", "lis", "stu", "pro"],
    weekdays: ["nedjelja", "ponedjeljak", "utorak", "srijeda", "četvrtak", "petak", "subota"],
    short_weekdays: ["ned", "pon", "uto", "sri", "čet", "pet", "sub"],
    long: "{d}. {month} {y}.",
    medium: "{d}. {mon} {y}.",
    full: "{weekday}, {d}. {month} {y}.",
    month_year: "{alone} {y}.",
    mon_year: "{mon} {y}.",
    day_month: "{d}. {month}",
    day_mon: "{d}. {mon}",
    weekday_day: "{wd}, {d}. {mon}",
    weekday_date: "{wd}, {d}. {mon} {y}.",
    clock: "{h}:{min} {ap}",
    day_periods: ["AM", "PM"],
    eras: ["pr. Kr.", "po. Kr."],
    true_word: "TOČNO",
    false_word: "NETOČNO",
    plural: east_slavic,
    units: [
        ("tj", &["tjedan", "tjedna", "tjedana"]),
        ("d", &["dan", "dana", "dana"]),
        ("h", &["sat", "sata", "sati"]),
        ("min", &["minuta", "minute", "minuta"]),
        ("s", &["sekunda", "sekunde", "sekundi"]),
        ("ms", &["milisekunda", "milisekunde", "milisekundi"]),
    ],
    currency_after: true,
    currency_space: true,
};
