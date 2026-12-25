// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Chinese in traditional characters.

use super::{Words, one_form};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "zh-Hant",
    name: "Chinese (Traditional)",
    regions: &["TW", "HK", "MO"],
    months: ["1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月"],
    months_of: ["1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月"],
    short_months: ["1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月"],
    weekdays: ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"],
    short_weekdays: ["週日", "週一", "週二", "週三", "週四", "週五", "週六"],
    long: "{y}年{month}{d}日",
    medium: "{y}年{mon}{d}日",
    full: "{y}年{month}{d}日 {weekday}",
    true_word: "TRUE",
    false_word: "FALSE",
    plural: one_form,
    units: [
        ("週", &["週"]),
        ("天", &["天"]),
        ("小時", &["小時"]),
        ("分鐘", &["分鐘"]),
        ("秒", &["秒"]),
    ],
    currency_after: false,
    currency_space: false,
};
