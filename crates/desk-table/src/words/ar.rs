// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Arabic, with the Gregorian calendar and the Latin digits.

use super::{Words, arabic};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "ar",
    name: "Arabic",
    regions: &["EG", "AE", "BH", "DJ", "DZ", "EH", "ER", "IL", "IQ", "JO", "KM", "KW", "LB", "LY", "MA", "MR", "OM", "PS", "QA", "SA", "SD", "SO", "SY", "TD", "TN", "YE"],
    months: ["يناير", "فبراير", "مارس", "أبريل", "مايو", "يونيو", "يوليو", "أغسطس", "سبتمبر", "أكتوبر", "نوفمبر", "ديسمبر"],
    months_of: ["يناير", "فبراير", "مارس", "أبريل", "مايو", "يونيو", "يوليو", "أغسطس", "سبتمبر", "أكتوبر", "نوفمبر", "ديسمبر"],
    short_months: ["يناير", "فبراير", "مارس", "أبريل", "مايو", "يونيو", "يوليو", "أغسطس", "سبتمبر", "أكتوبر", "نوفمبر", "ديسمبر"],
    weekdays: ["الأحد", "الاثنين", "الثلاثاء", "الأربعاء", "الخميس", "الجمعة", "السبت"],
    short_weekdays: ["الأحد", "الاثنين", "الثلاثاء", "الأربعاء", "الخميس", "الجمعة", "السبت"],
    long: "{d} {month} {y}",
    medium: "{d} {mon} {y}",
    full: "{weekday}، {d} {month} {y}",
    month_year: "{month} {y}",
    mon_year: "{mon} {y}",
    day_month: "{d} {month}",
    day_mon: "{d} {mon}",
    weekday_day: "{wd}، {d} {mon}",
    weekday_date: "{wd}، {d} {mon} {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["ص", "م"],
    eras: ["ق.م", "م"],
    true_word: "TRUE",
    false_word: "FALSE",
    plural: arabic,
    units: [
        ("أسبوع", &["أسبوع", "أسبوع", "أسبوع", "أسابيع", "أسبوعًا", "أسبوع"]),
        ("يوم", &["يوم", "يوم", "يوم", "أيام", "يومًا", "يوم"]),
        ("س", &["ساعة", "ساعة", "ساعة", "ساعات", "ساعة", "ساعة"]),
        ("د", &["دقيقة", "دقيقة", "دقيقة", "دقائق", "دقيقة", "دقيقة"]),
        ("ث", &["ثانية", "ثانية", "ثانية", "ثوان", "ثانية", "ثانية"]),
        ("ملي ث", &["ملي ثانية", "ملي ثانية", "ملي ثانية", "ملي ثانية", "ملي ثانية", "ملي ثانية"]),
    ],
    currency_after: true,
    currency_space: true,
};
