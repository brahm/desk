// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Romanian.

use super::{Words, romanian};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "ro",
    name: "Romanian",
    regions: &["RO", "MD"],
    months: ["ianuarie", "februarie", "martie", "aprilie", "mai", "iunie", "iulie", "august", "septembrie", "octombrie", "noiembrie", "decembrie"],
    months_of: ["ianuarie", "februarie", "martie", "aprilie", "mai", "iunie", "iulie", "august", "septembrie", "octombrie", "noiembrie", "decembrie"],
    short_months: ["ian", "feb", "mar", "apr", "mai", "iun", "iul", "aug", "sept", "oct", "nov", "dec"],
    weekdays: ["duminică", "luni", "marți", "miercuri", "joi", "vineri", "sâmbătă"],
    short_weekdays: ["dum", "lun", "mar", "mie", "joi", "vin", "sâm"],
    long: "{d} {month} {y}",
    medium: "{d} {mon} {y}",
    full: "{weekday}, {d} {month} {y}",
    month_year: "{month} {y}",
    mon_year: "{mon} {y}",
    day_month: "{d} {month}",
    day_mon: "{d} {mon}",
    weekday_day: "{wd}, {d} {mon}",
    weekday_date: "{wd}, {d} {mon} {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["a.m.", "p.m."],
    eras: ["î.Hr.", "d.Hr."],
    true_word: "ADEVĂRAT",
    false_word: "FALS",
    plural: romanian,
    units: [
        ("săpt", &["săptămână", "săptămâni", "de săptămâni"]),
        ("z", &["zi", "zile", "de zile"]),
        ("h", &["oră", "ore", "de ore"]),
        ("min", &["minut", "minute", "de minute"]),
        ("s", &["secundă", "secunde", "de secunde"]),
        ("ms", &["milisecundă", "milisecunde", "de milisecunde"]),
    ],
    currency_after: true,
    currency_space: true,
};
