// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Turkish.

use super::{Words, one_form};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "tr",
    name: "Turkish",
    regions: &["TR", "CY"],
    months: ["Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim", "Kasım", "Aralık"],
    months_of: ["Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim", "Kasım", "Aralık"],
    short_months: ["Oca", "Şub", "Mar", "Nis", "May", "Haz", "Tem", "Ağu", "Eyl", "Eki", "Kas", "Ara"],
    weekdays: ["Pazar", "Pazartesi", "Salı", "Çarşamba", "Perşembe", "Cuma", "Cumartesi"],
    short_weekdays: ["Paz", "Pzt", "Sal", "Çar", "Per", "Cum", "Cmt"],
    long: "{d} {month} {y}",
    medium: "{d} {mon} {y}",
    full: "{d} {month} {y} {weekday}",
    month_year: "{month} {y}",
    mon_year: "{mon} {y}",
    day_month: "{d} {month}",
    day_mon: "{d} {mon}",
    weekday_day: "{d} {mon} {wd}",
    weekday_date: "{d} {mon} {y} {wd}",
    clock: "{ap} {h}:{min}",
    day_periods: ["ÖÖ", "ÖS"],
    eras: ["MÖ", "MS"],
    true_word: "DOĞRU",
    false_word: "YANLIŞ",
    plural: one_form,
    units: [
        ("hf.", &["hafta"]),
        ("gün", &["gün"]),
        ("sa.", &["saat"]),
        ("dk.", &["dakika"]),
        ("sn.", &["saniye"]),
        ("msn", &["milisaniye"]),
    ],
    currency_after: false,
    currency_space: false,
};
