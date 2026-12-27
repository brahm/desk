// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Russian.

use super::{Words, east_slavic};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "ru",
    name: "Russian",
    regions: &["RU", "BY", "KG", "KZ", "UA"],
    months: ["январь", "февраль", "март", "апрель", "май", "июнь", "июль", "август", "сентябрь", "октябрь", "ноябрь", "декабрь"],
    months_of: ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"],
    short_months: ["янв", "фев", "мар", "апр", "май", "июн", "июл", "авг", "сен", "окт", "ноя", "дек"],
    weekdays: ["воскресенье", "понедельник", "вторник", "среда", "четверг", "пятница", "суббота"],
    short_weekdays: ["вс", "пн", "вт", "ср", "чт", "пт", "сб"],
    long: "{d} {month} {y} г.",
    medium: "{d} {mon} {y} г.",
    full: "{weekday}, {d} {month} {y} г.",
    month_year: "{alone} {y} г.",
    mon_year: "{mon} {y} г.",
    day_month: "{d} {month}",
    day_mon: "{d} {mon}",
    weekday_day: "{wd}, {d} {mon}",
    weekday_date: "{wd}, {d} {mon} {y} г.",
    clock: "{h}:{min} {ap}",
    day_periods: ["AM", "PM"],
    eras: ["до н. э.", "н. э."],
    true_word: "ИСТИНА",
    false_word: "ЛОЖЬ",
    plural: east_slavic,
    units: [
        ("нед", &["неделя", "недели", "недель"]),
        ("д", &["день", "дня", "дней"]),
        ("ч", &["час", "часа", "часов"]),
        ("мин", &["минута", "минуты", "минут"]),
        ("с", &["секунда", "секунды", "секунд"]),
        ("мс", &["миллисекунда", "миллисекунды", "миллисекунд"]),
    ],
    currency_after: true,
    currency_space: true,
};
