// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Persian, with the Gregorian calendar and Latin digits for now: the solar calendar of Iran and Persian digits are for a native speaker to ask for.

use super::{Words, one_form};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "fa",
    name: "Persian",
    regions: &["IR", "AF"],
    months: ["ژانویه", "فوریه", "مارس", "آوریل", "مه", "ژوئن", "ژوئیه", "اوت", "سپتامبر", "اکتبر", "نوامبر", "دسامبر"],
    months_of: ["ژانویه", "فوریه", "مارس", "آوریل", "مه", "ژوئن", "ژوئیه", "اوت", "سپتامبر", "اکتبر", "نوامبر", "دسامبر"],
    short_months: ["ژانویه", "فوریه", "مارس", "آوریل", "مه", "ژوئن", "ژوئیه", "اوت", "سپتامبر", "اکتبر", "نوامبر", "دسامبر"],
    weekdays: ["یکشنبه", "دوشنبه", "سه‌شنبه", "چهارشنبه", "پنجشنبه", "جمعه", "شنبه"],
    short_weekdays: ["یکشنبه", "دوشنبه", "سه‌شنبه", "چهارشنبه", "پنجشنبه", "جمعه", "شنبه"],
    long: "{d} {month} {y}",
    medium: "{d} {mon} {y}",
    full: "{weekday} {d} {month} {y}",
    month_year: "{month} {y}",
    mon_year: "{mon} {y}",
    day_month: "{d} {alone}",
    day_mon: "{d} {mon}",
    weekday_day: "{wd} {d} {mon}",
    weekday_date: "{wd} {d} {mon} {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["ق.ظ.", "ب.ظ."],
    eras: ["ق.م.", "م."],
    true_word: "TRUE",
    false_word: "FALSE",
    plural: one_form,
    units: [
        ("هفته", &["هفته"]),
        ("روز", &["روز"]),
        ("ساعت", &["ساعت"]),
        ("دقیقه", &["دقیقه"]),
        ("ثانیه", &["ثانیه"]),
        ("میلی‌ثانیه", &["میلی‌ثانیه"]),
    ],
    currency_after: true,
    currency_space: true,
};
