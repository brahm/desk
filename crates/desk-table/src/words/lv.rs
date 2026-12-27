// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Latvian.

use super::{Words, latvian};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "lv",
    name: "Latvian",
    regions: &["LV"],
    months: ["janvāris", "februāris", "marts", "aprīlis", "maijs", "jūnijs", "jūlijs", "augusts", "septembris", "oktobris", "novembris", "decembris"],
    months_of: ["janvāris", "februāris", "marts", "aprīlis", "maijs", "jūnijs", "jūlijs", "augusts", "septembris", "oktobris", "novembris", "decembris"],
    short_months: ["janv", "febr", "marts", "apr", "maijs", "jūn", "jūl", "aug", "sept", "okt", "nov", "dec"],
    weekdays: ["svētdiena", "pirmdiena", "otrdiena", "trešdiena", "ceturtdiena", "piektdiena", "sestdiena"],
    short_weekdays: ["sv", "pr", "ot", "tr", "ce", "pk", "se"],
    long: "{y}. gada {d}. {month}",
    medium: "{y}. gada {d}. {mon}",
    full: "{weekday}, {y}. gada {d}. {month}",
    month_year: "{y}. gada {alone}",
    mon_year: "{y}. g. {mon}",
    day_month: "{d}. {month}",
    day_mon: "{d}. {mon}",
    weekday_day: "{wd}, {d}. {mon}",
    weekday_date: "{wd}, {y}. g. {d}. {mon}",
    clock: "{h}:{min} {ap}",
    day_periods: ["priekšp.", "pēcp."],
    eras: ["p.m.ē.", "m.ē."],
    true_word: "PATIESS",
    false_word: "APLAMS",
    plural: latvian,
    units: [
        ("ned", &["nedēļu", "nedēļa", "nedēļas"]),
        ("d", &["dienu", "diena", "dienas"]),
        ("h", &["stundu", "stunda", "stundas"]),
        ("min", &["minūšu", "minūte", "minūtes"]),
        ("s", &["sekunžu", "sekunde", "sekundes"]),
        ("ms", &["milisekunžu", "milisekunde", "milisekundes"]),
    ],
    currency_after: true,
    currency_space: true,
};
