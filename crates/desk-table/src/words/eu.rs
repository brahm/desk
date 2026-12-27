// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Basque. A year takes -ko or -eko by how it sounds; the long date writes -ko for every year, which a native speaker should check.

use super::{Words, one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "eu",
    name: "Basque",
    regions: &["ES"],
    months: ["urtarrila", "otsaila", "martxoa", "apirila", "maiatza", "ekaina", "uztaila", "abuztua", "iraila", "urria", "azaroa", "abendua"],
    months_of: ["urtarrilaren", "otsailaren", "martxoaren", "apirilaren", "maiatzaren", "ekainaren", "uztailaren", "abuztuaren", "irailaren", "urriaren", "azaroaren", "abenduaren"],
    short_months: ["urt", "ots", "mar", "api", "mai", "eka", "uzt", "abu", "ira", "urr", "aza", "abe"],
    weekdays: ["igandea", "astelehena", "asteartea", "asteazkena", "osteguna", "ostirala", "larunbata"],
    short_weekdays: ["ig", "al", "ar", "az", "og", "or", "lr"],
    long: "{y}ko {month} {d}a",
    medium: "{y} {mon} {d}",
    full: "{y}ko {month} {d}a, {weekday}",
    month_year: "{y}(e)ko {month}",
    mon_year: "{y} {mon}",
    day_month: "{month}ren {d}(a)",
    day_mon: "{mon} {d}(a)",
    weekday_day: "{mon} {d}(a), {wd}",
    weekday_date: "{y} {mon} {d}(a), {wd}",
    clock: "{h}:{min} {ap}",
    day_periods: ["AM", "PM"],
    eras: ["K.a.", "K.o."],
    true_word: "EGIA",
    false_word: "GEZURRA",
    plural: one_and_many,
    units: [
        ("aste", &["aste", "aste"]),
        ("e", &["egun", "egun"]),
        ("h", &["ordu", "ordu"]),
        ("min", &["minutu", "minutu"]),
        ("s", &["segundo", "segundo"]),
        ("ms", &["milisegundo", "milisegundo"]),
    ],
    currency_after: true,
    currency_space: true,
};
