// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Kazakh in the Cyrillic script, where a noun after a number stays singular.

use super::{Words, one_form};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "kk",
    name: "Kazakh",
    regions: &["KZ"],
    months: ["қаңтар", "ақпан", "наурыз", "сәуір", "мамыр", "маусым", "шілде", "тамыз", "қыркүйек", "қазан", "қараша", "желтоқсан"],
    months_of: ["қаңтар", "ақпан", "наурыз", "сәуір", "мамыр", "маусым", "шілде", "тамыз", "қыркүйек", "қазан", "қараша", "желтоқсан"],
    short_months: ["қаң", "ақп", "нау", "сәу", "мам", "мау", "шіл", "там", "қыр", "қаз", "қар", "жел"],
    weekdays: ["жексенбі", "дүйсенбі", "сейсенбі", "сәрсенбі", "бейсенбі", "жұма", "сенбі"],
    short_weekdays: ["жс", "дс", "сс", "ср", "бс", "жм", "сб"],
    long: "{y} ж. {d} {month}",
    medium: "{y} ж. {d} {mon}",
    full: "{y} ж. {d} {month}, {weekday}",
    month_year: "{y} ж. {month}",
    mon_year: "{y} ж. {mon}",
    day_month: "{d} {month}",
    day_mon: "{d} {mon}",
    weekday_day: "{d} {mon}, {wd}",
    weekday_date: "{y} ж. {d} {mon}, {wd}",
    clock: "{h}:{min} {ap}",
    day_periods: ["AM", "PM"],
    eras: ["б.з.д.", "б.з."],
    true_word: "АҚИҚАТ",
    false_word: "ЖАЛҒАН",
    plural: one_form,
    units: [
        ("апт", &["апта"]),
        ("к", &["күн"]),
        ("сағ", &["сағат"]),
        ("мин", &["минут"]),
        ("с", &["секунд"]),
        ("мс", &["миллисекунд"]),
    ],
    currency_after: true,
    currency_space: true,
};
