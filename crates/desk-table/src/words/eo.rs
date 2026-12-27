// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Esperanto.

use super::{Words, one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "eo",
    name: "Esperanto",
    regions: &["001"],
    months: ["januaro", "februaro", "marto", "aprilo", "majo", "junio", "julio", "aŭgusto", "septembro", "oktobro", "novembro", "decembro"],
    months_of: ["januaro", "februaro", "marto", "aprilo", "majo", "junio", "julio", "aŭgusto", "septembro", "oktobro", "novembro", "decembro"],
    short_months: ["jan", "feb", "mar", "apr", "maj", "jun", "jul", "aŭg", "sep", "okt", "nov", "dec"],
    weekdays: ["dimanĉo", "lundo", "mardo", "merkredo", "ĵaŭdo", "vendredo", "sabato"],
    short_weekdays: ["di", "lu", "ma", "me", "ĵa", "ve", "sa"],
    long: "{d}-a de {month} {y}",
    medium: "{d}-a de {mon} {y}",
    full: "{weekday}, la {d}-a de {month} {y}",
    month_year: "{month} {y}",
    mon_year: "{mon} {y}",
    day_month: "{d} {month}",
    day_mon: "{d} {mon}",
    weekday_day: "{wd}, {d} {mon}",
    weekday_date: "{wd}, {d} {mon} {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["atm", "ptm"],
    eras: ["a.n.e.", "n.e."],
    true_word: "VERA",
    false_word: "MALVERA",
    plural: one_and_many,
    units: [
        ("sem", &["semajno", "semajnoj"]),
        ("t", &["tago", "tagoj"]),
        ("h", &["horo", "horoj"]),
        ("min", &["minuto", "minutoj"]),
        ("s", &["sekundo", "sekundoj"]),
        ("ms", &["milisekundo", "milisekundoj"]),
    ],
    currency_after: true,
    currency_space: true,
};
