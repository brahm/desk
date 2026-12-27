// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Hindi, with Latin digits.

use super::{Words, zero_one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "hi",
    name: "Hindi",
    regions: &["IN"],
    months: ["जनवरी", "फ़रवरी", "मार्च", "अप्रैल", "मई", "जून", "जुलाई", "अगस्त", "सितंबर", "अक्तूबर", "नवंबर", "दिसंबर"],
    months_of: ["जनवरी", "फ़रवरी", "मार्च", "अप्रैल", "मई", "जून", "जुलाई", "अगस्त", "सितंबर", "अक्तूबर", "नवंबर", "दिसंबर"],
    short_months: ["जन॰", "फ़र॰", "मार्च", "अप्रैल", "मई", "जून", "जुल॰", "अग॰", "सित॰", "अक्तू॰", "नव॰", "दिस॰"],
    weekdays: ["रविवार", "सोमवार", "मंगलवार", "बुधवार", "गुरुवार", "शुक्रवार", "शनिवार"],
    short_weekdays: ["रवि", "सोम", "मंगल", "बुध", "गुरु", "शुक्र", "शनि"],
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
    day_periods: ["am", "pm"],
    eras: ["ईसा-पूर्व", "ईस्वी"],
    true_word: "TRUE",
    false_word: "FALSE",
    plural: zero_one_and_many,
    units: [
        ("सप्ताह", &["सप्ताह", "सप्ताह"]),
        ("दिन", &["दिन", "दिन"]),
        ("घं", &["घंटा", "घंटे"]),
        ("मि", &["मिनट", "मिनट"]),
        ("से", &["सेकंड", "सेकंड"]),
        ("मि॰से॰", &["मिलीसेकंड", "मिलीसेकंड"]),
    ],
    currency_after: false,
    currency_space: false,
};
