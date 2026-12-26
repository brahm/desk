// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! German, of Germany, Austria and Switzerland.

use super::{Words, one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "de",
    name: "German",
    regions: &["DE", "AT", "BE", "CH", "LI", "LU"],
    months: ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
    months_of: ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
    short_months: ["Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez"],
    weekdays: ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"],
    short_weekdays: ["So", "Mo", "Di", "Mi", "Do", "Fr", "Sa"],
    long: "{d}. {month} {y}",
    medium: "{d}. {mon} {y}",
    full: "{weekday}, {d}. {month} {y}",
    month_year: "{month} {y}",
    mon_year: "{mon} {y}",
    day_month: "{d}. {month}",
    day_mon: "{d}. {mon}",
    weekday_day: "{wd}, {d}. {mon}",
    weekday_date: "{wd}, {d}. {mon} {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["AM", "PM"],
    eras: ["v. Chr.", "n. Chr."],
    true_word: "WAHR",
    false_word: "FALSCH",
    plural: one_and_many,
    units: [
        ("Wo", &["Woche", "Wochen"]),
        ("T", &["Tag", "Tage"]),
        ("h", &["Stunde", "Stunden"]),
        ("min", &["Minute", "Minuten"]),
        ("s", &["Sekunde", "Sekunden"]),
        ("ms", &["Millisekunde", "Millisekunden"]),
    ],
    currency_after: true,
    currency_space: true,
};
