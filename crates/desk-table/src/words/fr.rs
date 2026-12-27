// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! French, of France, Belgium, Switzerland and Canada.

use super::{Words, zero_one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "fr",
    name: "French",
    regions: &["FR", "BE", "BF", "BI", "BJ", "BL", "CA", "CD", "CF", "CG", "CH", "CI", "CM", "DJ", "DZ", "GA", "GF", "GN", "GP", "GQ", "HT", "KM", "LU", "MA", "MC", "MF", "MG", "ML", "MQ", "MU", "NC", "NE", "PF", "PM", "RE", "RW", "SC", "SN", "TD", "TG", "TN", "VU", "WF", "YT"],
    months: ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
    months_of: ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
    short_months: ["janv", "févr", "mars", "avr", "mai", "juin", "juil", "août", "sept", "oct", "nov", "déc"],
    weekdays: ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"],
    short_weekdays: ["dim", "lun", "mar", "mer", "jeu", "ven", "sam"],
    long: "{d} {month} {y}",
    medium: "{d} {mon} {y}",
    full: "{weekday} {d} {month} {y}",
    month_year: "{month} {y}",
    mon_year: "{mon} {y}",
    day_month: "{d} {month}",
    day_mon: "{d} {mon}",
    weekday_day: "{wd} {d} {mon}",
    weekday_date: "{wd} {d} {mon} {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["AM", "PM"],
    eras: ["av. J.-C.", "ap. J.-C."],
    true_word: "VRAI",
    false_word: "FAUX",
    plural: zero_one_and_many,
    units: [
        ("sem", &["semaine", "semaines"]),
        ("j", &["jour", "jours"]),
        ("h", &["heure", "heures"]),
        ("min", &["minute", "minutes"]),
        ("s", &["seconde", "secondes"]),
        ("ms", &["milliseconde", "millisecondes"]),
    ],
    currency_after: true,
    currency_space: true,
};
