// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Belarusian. True and false are not settled in the spreadsheets of the language; a native speaker should check them.

use super::{Words, east_slavic};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "be",
    name: "Belarusian",
    regions: &["BY"],
    months: ["студзень", "люты", "сакавік", "красавік", "май", "чэрвень", "ліпень", "жнівень", "верасень", "кастрычнік", "лістапад", "снежань"],
    months_of: ["студзеня", "лютага", "сакавіка", "красавіка", "мая", "чэрвеня", "ліпеня", "жніўня", "верасня", "кастрычніка", "лістапада", "снежня"],
    short_months: ["сту", "лют", "сак", "кра", "май", "чэр", "ліп", "жні", "вер", "кас", "ліс", "сне"],
    weekdays: ["нядзеля", "панядзелак", "аўторак", "серада", "чацвер", "пятніца", "субота"],
    short_weekdays: ["нд", "пн", "аў", "ср", "чц", "пт", "сб"],
    long: "{d} {month} {y} г.",
    medium: "{d} {mon} {y} г.",
    full: "{weekday}, {d} {month} {y} г.",
    month_year: "{alone} {y}",
    mon_year: "{mon} {y}",
    day_month: "{d} {month}",
    day_mon: "{d} {mon}",
    weekday_day: "{wd}, {d} {mon}",
    weekday_date: "{wd}, {d} {mon} {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["AM", "PM"],
    eras: ["да н.э.", "н.э."],
    true_word: "ПРАЎДА",
    false_word: "ХЛУСНЯ",
    plural: east_slavic,
    units: [
        ("тыдз", &["тыдзень", "тыдні", "тыдняў"]),
        ("д", &["дзень", "дні", "дзён"]),
        ("гадз", &["гадзіна", "гадзіны", "гадзін"]),
        ("хв", &["хвіліна", "хвіліны", "хвілін"]),
        ("с", &["секунда", "секунды", "секунд"]),
        ("мс", &["мілісекунда", "мілісекунды", "мілісекунд"]),
    ],
    currency_after: true,
    currency_space: true,
};
