// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Serbian in the Latin script, of Serbia and Montenegro.

use super::{Words, east_slavic};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "sr-Latn",
    name: "Serbian (Latin)",
    regions: &["RS", "BA", "ME", "XK"],
    months: ["januar", "februar", "mart", "april", "maj", "jun", "jul", "avgust", "septembar", "oktobar", "novembar", "decembar"],
    months_of: ["januar", "februar", "mart", "april", "maj", "jun", "jul", "avgust", "septembar", "oktobar", "novembar", "decembar"],
    short_months: ["jan", "feb", "mar", "apr", "maj", "jun", "jul", "avg", "sep", "okt", "nov", "dec"],
    weekdays: ["nedelja", "ponedeljak", "utorak", "sreda", "četvrtak", "petak", "subota"],
    short_weekdays: ["ned", "pon", "uto", "sre", "čet", "pet", "sub"],
    long: "{d}. {month} {y}.",
    medium: "{d}. {mon} {y}.",
    full: "{weekday}, {d}. {month} {y}.",
    month_year: "{month} {y}.",
    mon_year: "{mon} {y}.",
    day_month: "{d}. {month}",
    day_mon: "{d}. {mon}",
    weekday_day: "{wd} {d}. {mon}",
    weekday_date: "{wd}, {d}. {mon} {y}.",
    clock: "{h}:{min} {ap}",
    day_periods: ["AM", "PM"],
    eras: ["p. n. e.", "n. e."],
    true_word: "TAČNO",
    false_word: "NETAČNO",
    plural: east_slavic,
    units: [
        ("ned", &["nedelja", "nedelje", "nedelja"]),
        ("d", &["dan", "dana", "dana"]),
        ("č", &["sat", "sata", "sati"]),
        ("min", &["minut", "minuta", "minuta"]),
        ("s", &["sekunda", "sekunde", "sekundi"]),
        ("ms", &["milisekunda", "milisekunde", "milisekundi"]),
    ],
    currency_after: true,
    currency_space: true,
};
