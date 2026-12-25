// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Serbian in the Cyrillic script, of Serbia and Montenegro.

use super::{Words, east_slavic};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "sr",
    name: "Serbian",
    regions: &["RS", "BA", "ME", "XK"],
    months: ["јануар", "фебруар", "март", "април", "мај", "јун", "јул", "август", "септембар", "октобар", "новембар", "децембар"],
    months_of: ["јануар", "фебруар", "март", "април", "мај", "јун", "јул", "август", "септембар", "октобар", "новембар", "децембар"],
    short_months: ["јан", "феб", "мар", "апр", "мај", "јун", "јул", "авг", "сеп", "окт", "нов", "дец"],
    weekdays: ["недеља", "понедељак", "уторак", "среда", "четвртак", "петак", "субота"],
    short_weekdays: ["нед", "пон", "уто", "сре", "чет", "пет", "суб"],
    long: "{d}. {month} {y}.",
    medium: "{d}. {mon} {y}.",
    full: "{weekday}, {d}. {month} {y}.",
    true_word: "ТАЧНО",
    false_word: "НЕТАЧНО",
    plural: east_slavic,
    units: [
        ("нед", &["недеља", "недеље", "недеља"]),
        ("д", &["дан", "дана", "дана"]),
        ("ч", &["сат", "сата", "сати"]),
        ("мин", &["минут", "минута", "минута"]),
        ("с", &["секунда", "секунде", "секунди"]),
    ],
    currency_after: true,
    currency_space: true,
};
