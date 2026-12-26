// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Hebrew, with the Gregorian calendar.

use super::{Words, one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "he",
    name: "Hebrew",
    regions: &["IL"],
    months: ["ינואר", "פברואר", "מרץ", "אפריל", "מאי", "יוני", "יולי", "אוגוסט", "ספטמבר", "אוקטובר", "נובמבר", "דצמבר"],
    months_of: ["בינואר", "בפברואר", "במרץ", "באפריל", "במאי", "ביוני", "ביולי", "באוגוסט", "בספטמבר", "באוקטובר", "בנובמבר", "בדצמבר"],
    short_months: ["ינו׳", "פבר׳", "מרץ", "אפר׳", "מאי", "יוני", "יולי", "אוג׳", "ספט׳", "אוק׳", "נוב׳", "דצמ׳"],
    weekdays: ["יום ראשון", "יום שני", "יום שלישי", "יום רביעי", "יום חמישי", "יום שישי", "יום שבת"],
    short_weekdays: ["א׳", "ב׳", "ג׳", "ד׳", "ה׳", "ו׳", "ש׳"],
    long: "{d} {month} {y}",
    medium: "{d} ב{mon} {y}",
    full: "{weekday}, {d} {month} {y}",
    month_year: "{month} {y}",
    mon_year: "{mon} {y}",
    day_month: "{d} ב{month}",
    day_mon: "{d} ב{mon}",
    weekday_day: "{wd}, {d} ב{mon}",
    weekday_date: "{wd}, {d} ב{mon} {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["AM", "PM"],
    eras: ["לפנה״ס", "לספירה"],
    true_word: "TRUE",
    false_word: "FALSE",
    plural: one_and_many,
    units: [
        ("שב׳", &["שבוע", "שבועות"]),
        ("י׳", &["יום", "ימים"]),
        ("שע׳", &["שעה", "שעות"]),
        ("דק׳", &["דקה", "דקות"]),
        ("שנ׳", &["שנייה", "שניות"]),
        ("ms", &["אלפית שנייה", "אלפיות שנייה"]),
    ],
    currency_after: true,
    currency_space: true,
};
