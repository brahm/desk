// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Vietnamese.

use super::{Words, one_form};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "vi",
    name: "Vietnamese",
    regions: &["VN"],
    months: ["Tháng 1", "Tháng 2", "Tháng 3", "Tháng 4", "Tháng 5", "Tháng 6", "Tháng 7", "Tháng 8", "Tháng 9", "Tháng 10", "Tháng 11", "Tháng 12"],
    months_of: ["tháng 1", "tháng 2", "tháng 3", "tháng 4", "tháng 5", "tháng 6", "tháng 7", "tháng 8", "tháng 9", "tháng 10", "tháng 11", "tháng 12"],
    short_months: ["thg 1", "thg 2", "thg 3", "thg 4", "thg 5", "thg 6", "thg 7", "thg 8", "thg 9", "thg 10", "thg 11", "thg 12"],
    weekdays: ["Chủ Nhật", "Thứ Hai", "Thứ Ba", "Thứ Tư", "Thứ Năm", "Thứ Sáu", "Thứ Bảy"],
    short_weekdays: ["CN", "Thứ 2", "Thứ 3", "Thứ 4", "Thứ 5", "Thứ 6", "Thứ 7"],
    long: "{d} {month}, {y}",
    medium: "{d} {mon}, {y}",
    full: "{weekday}, {d} {month}, {y}",
    month_year: "{month} năm {y}",
    mon_year: "{mon} {y}",
    day_month: "{d} {month}",
    day_mon: "{d} {mon}",
    weekday_day: "{wd}, {d} {mon}",
    weekday_date: "{wd}, {d} {mon}, {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["SA", "CH"],
    eras: ["TCN", "SCN"],
    true_word: "TRUE",
    false_word: "FALSE",
    plural: one_form,
    units: [
        ("tuần", &["tuần"]),
        ("ngày", &["ngày"]),
        ("tiếng", &["tiếng"]),
        ("phút", &["phút"]),
        ("giây", &["giây"]),
        ("mili giây", &["mili giây"]),
    ],
    currency_after: true,
    currency_space: true,
};
