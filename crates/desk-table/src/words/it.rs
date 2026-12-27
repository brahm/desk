// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Italian, of Italy and Switzerland.

use super::{Words, one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "it",
    name: "Italian",
    regions: &["IT", "CH", "SM", "VA"],
    months: ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"],
    months_of: ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"],
    short_months: ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"],
    weekdays: ["domenica", "lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato"],
    short_weekdays: ["dom", "lun", "mar", "mer", "gio", "ven", "sab"],
    long: "{d} {month} {y}",
    medium: "{d} {mon} {y}",
    full: "{weekday} {d} {month} {y}",
    month_year: "{month} {y}",
    mon_year: "{mon} {y}",
    day_month: "{d} {month}",
    day_mon: "{d} {mon}",
    weekday_day: "{wd} {d} {mon}",
    weekday_date: "{wd} {d} {mon} {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["AM", "PM"],
    eras: ["a.C.", "d.C."],
    true_word: "VERO",
    false_word: "FALSO",
    plural: one_and_many,
    units: [
        ("sett", &["settimana", "settimane"]),
        ("g", &["giorno", "giorni"]),
        ("h", &["ora", "ore"]),
        ("min", &["minuto", "minuti"]),
        ("s", &["secondo", "secondi"]),
        ("ms", &["millisecondo", "millisecondi"]),
    ],
    currency_after: true,
    currency_space: true,
};
