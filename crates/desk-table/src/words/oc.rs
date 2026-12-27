// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Occitan.

use super::{Words, zero_one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "oc",
    name: "Occitan",
    regions: &["FR"],
    months: ["genièr", "febrièr", "març", "abril", "mai", "junh", "julhet", "agost", "setembre", "octòbre", "novembre", "decembre"],
    months_of: ["de genièr", "de febrièr", "de març", "d’abril", "de mai", "de junh", "de julhet", "d’agost", "de setembre", "d’octòbre", "de novembre", "de decembre"],
    short_months: ["gen", "feb", "març", "abr", "mai", "junh", "jul", "ago", "set", "oct", "nov", "dec"],
    weekdays: ["dimenge", "diluns", "dimars", "dimècres", "dijòus", "divendres", "dissabte"],
    short_weekdays: ["dg", "dl", "dm", "dc", "dj", "dv", "ds"],
    long: "{d} {month} de {y}",
    medium: "{d} {mon} {y}",
    full: "{weekday} {d} {month} de {y}",
    month_year: "{y} {month}",
    mon_year: "{y} {mon}",
    day_month: "{month} {d}",
    day_mon: "{mon} {d}",
    weekday_day: "{mon} {d}, {wd}",
    weekday_date: "{y} {mon} {d}, {wd}",
    clock: "{h}h{min} {ap}",
    day_periods: ["AM", "PM"],
    eras: ["BCE", "CE"],
    true_word: "VERTAT",
    false_word: "FALS",
    plural: zero_one_and_many,
    units: [
        ("setm", &["setmana", "setmanas"]),
        ("j", &["jorn", "jorns"]),
        ("h", &["ora", "oras"]),
        ("min", &["minuta", "minutas"]),
        ("s", &["segonda", "segondas"]),
        ("ms", &["millisegonda", "millisegondas"]),
    ],
    currency_after: true,
    currency_space: true,
};
