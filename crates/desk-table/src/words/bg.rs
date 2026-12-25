// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Bulgarian.

use super::{Words, one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "bg",
    name: "Bulgarian",
    regions: &["BG"],
    months: ["януари", "февруари", "март", "април", "май", "юни", "юли", "август", "септември", "октомври", "ноември", "декември"],
    months_of: ["януари", "февруари", "март", "април", "май", "юни", "юли", "август", "септември", "октомври", "ноември", "декември"],
    short_months: ["яну", "фев", "мар", "апр", "май", "юни", "юли", "авг", "сеп", "окт", "ное", "дек"],
    weekdays: ["неделя", "понеделник", "вторник", "сряда", "четвъртък", "петък", "събота"],
    short_weekdays: ["нд", "пн", "вт", "ср", "чт", "пт", "сб"],
    long: "{d} {month} {y} г.",
    medium: "{d} {mon} {y} г.",
    full: "{weekday}, {d} {month} {y} г.",
    true_word: "ИСТИНА",
    false_word: "НЕИСТИНА",
    plural: one_and_many,
    units: [
        ("седм", &["седмица", "седмици"]),
        ("д", &["ден", "дни"]),
        ("ч", &["час", "часа"]),
        ("мин", &["минута", "минути"]),
        ("с", &["секунда", "секунди"]),
    ],
    currency_after: true,
    currency_space: true,
};
