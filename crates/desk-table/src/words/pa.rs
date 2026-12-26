// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Punjabi in the Gurmukhi script, with Latin digits.

use super::{Words, zero_one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "pa",
    name: "Punjabi",
    regions: &["IN"],
    months: ["ਜਨਵਰੀ", "ਫ਼ਰਵਰੀ", "ਮਾਰਚ", "ਅਪ੍ਰੈਲ", "ਮਈ", "ਜੂਨ", "ਜੁਲਾਈ", "ਅਗਸਤ", "ਸਤੰਬਰ", "ਅਕਤੂਬਰ", "ਨਵੰਬਰ", "ਦਸੰਬਰ"],
    months_of: ["ਜਨਵਰੀ", "ਫ਼ਰਵਰੀ", "ਮਾਰਚ", "ਅਪ੍ਰੈਲ", "ਮਈ", "ਜੂਨ", "ਜੁਲਾਈ", "ਅਗਸਤ", "ਸਤੰਬਰ", "ਅਕਤੂਬਰ", "ਨਵੰਬਰ", "ਦਸੰਬਰ"],
    short_months: ["ਜਨ", "ਫ਼ਰ", "ਮਾਰਚ", "ਅਪ੍ਰੈ", "ਮਈ", "ਜੂਨ", "ਜੁਲਾ", "ਅਗ", "ਸਤੰ", "ਅਕਤੂ", "ਨਵੰ", "ਦਸੰ"],
    weekdays: ["ਐਤਵਾਰ", "ਸੋਮਵਾਰ", "ਮੰਗਲਵਾਰ", "ਬੁੱਧਵਾਰ", "ਵੀਰਵਾਰ", "ਸ਼ੁੱਕਰਵਾਰ", "ਸ਼ਨਿੱਚਰਵਾਰ"],
    short_weekdays: ["ਐਤ", "ਸੋਮ", "ਮੰਗਲ", "ਬੁੱਧ", "ਵੀਰ", "ਸ਼ੁੱਕਰ", "ਸ਼ਨਿੱਚਰ"],
    long: "{d} {month} {y}",
    medium: "{d} {mon} {y}",
    full: "{weekday}, {d} {month} {y}",
    month_year: "{month} {y}",
    mon_year: "{mon} {y}",
    day_month: "{month} {d}",
    day_mon: "{d} {mon}",
    weekday_day: "{wd}, {d} {mon}",
    weekday_date: "{wd}, {d} {mon} {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["AM", "PM"],
    eras: ["ਈ. ਪੂ.", "ਸੰਨ"],
    true_word: "TRUE",
    false_word: "FALSE",
    plural: zero_one_and_many,
    units: [
        ("ਹਫ਼ਤਾ", &["ਹਫ਼ਤਾ", "ਹਫ਼ਤੇ"]),
        ("ਦਿਨ", &["ਦਿਨ", "ਦਿਨ"]),
        ("ਘੰਟਾ", &["ਘੰਟਾ", "ਘੰਟੇ"]),
        ("ਮਿੰਟ", &["ਮਿੰਟ", "ਮਿੰਟ"]),
        ("ਸਕਿੰਟ", &["ਸਕਿੰਟ", "ਸਕਿੰਟ"]),
        ("ਮਿਲੀਸਕਿੰਟ", &["ਮਿਲੀਸਕਿੰਟ", "ਮਿਲੀਸਕਿੰਟ"]),
    ],
    currency_after: false,
    currency_space: false,
};
