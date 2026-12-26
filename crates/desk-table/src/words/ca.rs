// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Catalan, of Catalonia, Valencia and Andorra.

use super::{Words, one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "ca",
    name: "Catalan",
    regions: &["ES", "AD"],
    months: ["gener", "febrer", "març", "abril", "maig", "juny", "juliol", "agost", "setembre", "octubre", "novembre", "desembre"],
    months_of: ["de gener", "de febrer", "de març", "d’abril", "de maig", "de juny", "de juliol", "d’agost", "de setembre", "d’octubre", "de novembre", "de desembre"],
    short_months: ["gen", "febr", "març", "abr", "maig", "juny", "jul", "ag", "set", "oct", "nov", "des"],
    weekdays: ["diumenge", "dilluns", "dimarts", "dimecres", "dijous", "divendres", "dissabte"],
    short_weekdays: ["dg", "dl", "dt", "dc", "dj", "dv", "ds"],
    long: "{d} {month} de {y}",
    medium: "{d} {mon} {y}",
    full: "{weekday}, {d} {month} de {y}",
    month_year: "{alone} del {y}",
    mon_year: "{mon} del {y}",
    day_month: "{d} {month}",
    day_mon: "{d} {mon}",
    weekday_day: "{wd}, {d} {mon}",
    weekday_date: "{wd}, {d} {mon} {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["a. m.", "p. m."],
    eras: ["aC", "dC"],
    true_word: "VERTADER",
    false_word: "FALS",
    plural: one_and_many,
    units: [
        ("setm", &["setmana", "setmanes"]),
        ("d", &["dia", "dies"]),
        ("h", &["hora", "hores"]),
        ("min", &["minut", "minuts"]),
        ("s", &["segon", "segons"]),
        ("ms", &["mil·lisegon", "mil·lisegons"]),
    ],
    currency_after: true,
    currency_space: true,
};
