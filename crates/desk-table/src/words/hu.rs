// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Hungarian, where a noun after a number stays singular.

use super::{Words, one_form};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "hu",
    name: "Hungarian",
    regions: &["HU"],
    months: ["január", "február", "március", "április", "május", "június", "július", "augusztus", "szeptember", "október", "november", "december"],
    months_of: ["január", "február", "március", "április", "május", "június", "július", "augusztus", "szeptember", "október", "november", "december"],
    short_months: ["jan", "febr", "márc", "ápr", "máj", "jún", "júl", "aug", "szept", "okt", "nov", "dec"],
    weekdays: ["vasárnap", "hétfő", "kedd", "szerda", "csütörtök", "péntek", "szombat"],
    short_weekdays: ["v", "h", "k", "sze", "cs", "p", "szo"],
    long: "{y}. {month} {d}.",
    medium: "{y}. {mon} {d}.",
    full: "{y}. {month} {d}., {weekday}",
    month_year: "{y}. {month}",
    mon_year: "{y}. {mon}",
    day_month: "{month} {d}.",
    day_mon: "{mon} {d}.",
    weekday_day: "{mon} {d}., {wd}",
    weekday_date: "{y}. {mon} {d}., {wd}",
    clock: "{ap} {h}:{min}",
    day_periods: ["de.", "du."],
    eras: ["i. e.", "i. sz."],
    true_word: "IGAZ",
    false_word: "HAMIS",
    plural: one_form,
    units: [
        ("hét", &["hét"]),
        ("n", &["nap"]),
        ("ó", &["óra"]),
        ("p", &["perc"]),
        ("mp", &["másodperc"]),
        ("ms", &["ezredmásodperc"]),
    ],
    currency_after: true,
    currency_space: true,
};
