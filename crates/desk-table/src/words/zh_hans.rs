// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Chinese in simplified characters.

use super::{Words, one_form};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "zh-Hans",
    name: "Chinese (Simplified)",
    regions: &["CN", "MY", "SG"],
    months: ["一月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月", "十一月", "十二月"],
    months_of: ["1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月"],
    short_months: ["1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月"],
    weekdays: ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"],
    short_weekdays: ["周日", "周一", "周二", "周三", "周四", "周五", "周六"],
    long: "{y}年{month}{d}日",
    medium: "{y}年{mon}{d}日",
    full: "{y}年{month}{d}日{weekday}",
    month_year: "{y}年{m}月",
    mon_year: "{y}年{m}月",
    day_month: "{m}月{d}日",
    day_mon: "{m}月{d}日",
    weekday_day: "{m}月{d}日{wd}",
    weekday_date: "{y}年{m}月{d}日{wd}",
    clock: "{ap}{h}:{min}",
    day_periods: ["上午", "下午"],
    eras: ["公元前", "公元"],
    true_word: "TRUE",
    false_word: "FALSE",
    plural: one_form,
    units: [
        ("周", &["周"]),
        ("天", &["天"]),
        ("小时", &["小时"]),
        ("分钟", &["分钟"]),
        ("秒", &["秒钟"]),
        ("毫秒", &["毫秒"]),
    ],
    currency_after: false,
    currency_space: false,
};
