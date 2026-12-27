// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Ukrainian.

use super::{Words, east_slavic};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "uk",
    name: "Ukrainian",
    regions: &["UA"],
    months: ["січень", "лютий", "березень", "квітень", "травень", "червень", "липень", "серпень", "вересень", "жовтень", "листопад", "грудень"],
    months_of: ["січня", "лютого", "березня", "квітня", "травня", "червня", "липня", "серпня", "вересня", "жовтня", "листопада", "грудня"],
    short_months: ["січ", "лют", "бер", "кві", "тра", "чер", "лип", "сер", "вер", "жов", "лис", "гру"],
    weekdays: ["неділя", "понеділок", "вівторок", "середа", "четвер", "пʼятниця", "субота"],
    short_weekdays: ["нд", "пн", "вт", "ср", "чт", "пт", "сб"],
    long: "{d} {month} {y} р.",
    medium: "{d} {mon} {y} р.",
    full: "{weekday}, {d} {month} {y} р.",
    month_year: "{alone} {y} р.",
    mon_year: "{mon} {y} р.",
    day_month: "{d} {month}",
    day_mon: "{d} {mon}",
    weekday_day: "{wd}, {d} {mon}",
    weekday_date: "{wd}, {d} {mon} {y} р.",
    clock: "{h}:{min} {ap}",
    day_periods: ["дп", "пп"],
    eras: ["до н. е.", "н. е."],
    true_word: "ІСТИНА",
    false_word: "ХИБНІСТЬ",
    plural: east_slavic,
    units: [
        ("тиж", &["тиждень", "тижні", "тижнів"]),
        ("д", &["день", "дні", "днів"]),
        ("год", &["година", "години", "годин"]),
        ("хв", &["хвилина", "хвилини", "хвилин"]),
        ("с", &["секунда", "секунди", "секунд"]),
        ("мс", &["мілісекунда", "мілісекунди", "мілісекунд"]),
    ],
    currency_after: true,
    currency_space: true,
};
