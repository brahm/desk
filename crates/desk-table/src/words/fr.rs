// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! French, of France, Belgium, Switzerland and Canada.

use super::{Words, zero_one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "fr",
    name: "French",
    region: "FR",
    months: ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
    months_of: ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
    short_months: ["janv", "févr", "mars", "avr", "mai", "juin", "juil", "août", "sept", "oct", "nov", "déc"],
    weekdays: ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"],
    short_weekdays: ["dim", "lun", "mar", "mer", "jeu", "ven", "sam"],
    long: "{d} {month} {y}",
    medium: "{d} {mon} {y}",
    full: "{weekday} {d} {month} {y}",
    true_word: "VRAI",
    false_word: "FAUX",
    plural: zero_one_and_many,
    units: [
        ("sem", &["semaine", "semaines"]),
        ("j", &["jour", "jours"]),
        ("h", &["heure", "heures"]),
        ("min", &["minute", "minutes"]),
        ("s", &["seconde", "secondes"]),
    ],
    currency_after: true,
    currency_space: true,
};
