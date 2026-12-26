// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Japanese.

use super::{Words, one_form};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "ja",
    name: "Japanese",
    regions: &["JP"],
    months: ["1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月"],
    months_of: ["1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月"],
    short_months: ["1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月"],
    weekdays: ["日曜日", "月曜日", "火曜日", "水曜日", "木曜日", "金曜日", "土曜日"],
    short_weekdays: ["日", "月", "火", "水", "木", "金", "土"],
    long: "{y}年{month}{d}日",
    medium: "{y}年{mon}{d}日",
    full: "{y}年{month}{d}日{weekday}",
    month_year: "{y}年{m}月",
    mon_year: "{y}年{m}月",
    day_month: "{m}月{d}日",
    day_mon: "{m}月{d}日",
    weekday_day: "{m}月{d}日({wd})",
    weekday_date: "{y}年{m}月{d}日({wd})",
    clock: "{ap}{h0}:{min}",
    day_periods: ["午前", "午後"],
    eras: ["紀元前", "西暦"],
    true_word: "TRUE",
    false_word: "FALSE",
    plural: one_form,
    units: [
        ("週間", &["週間"]),
        ("日", &["日"]),
        ("時間", &["時間"]),
        ("分", &["分"]),
        ("秒", &["秒"]),
        ("ms", &["ミリ秒"]),
    ],
    currency_after: false,
    currency_space: false,
};
