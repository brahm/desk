// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Malay.

use super::{Words, one_form};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "ms",
    name: "Malay",
    regions: &["MY", "BN", "SG"],
    months: ["Januari", "Februari", "Mac", "April", "Mei", "Jun", "Julai", "Ogos", "September", "Oktober", "November", "Disember"],
    months_of: ["Januari", "Februari", "Mac", "April", "Mei", "Jun", "Julai", "Ogos", "September", "Oktober", "November", "Disember"],
    short_months: ["Jan", "Feb", "Mac", "Apr", "Mei", "Jun", "Jul", "Ogo", "Sep", "Okt", "Nov", "Dis"],
    weekdays: ["Ahad", "Isnin", "Selasa", "Rabu", "Khamis", "Jumaat", "Sabtu"],
    short_weekdays: ["Ahd", "Isn", "Sel", "Rab", "Kha", "Jum", "Sab"],
    long: "{d} {month} {y}",
    medium: "{d} {mon} {y}",
    full: "{weekday}, {d} {month} {y}",
    month_year: "{month} {y}",
    mon_year: "{mon} {y}",
    day_month: "{d} {month}",
    day_mon: "{d} {mon}",
    weekday_day: "{wd}, {d} {mon}",
    weekday_date: "{wd}, {d} {mon} {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["PG", "PTG"],
    eras: ["S.M.", "TM"],
    true_word: "BENAR",
    false_word: "PALSU",
    plural: one_form,
    units: [
        ("mgu", &["minggu"]),
        ("hari", &["hari"]),
        ("j", &["jam"]),
        ("min", &["minit"]),
        ("saat", &["saat"]),
        ("ms", &["milisaat"]),
    ],
    currency_after: false,
    currency_space: false,
};
