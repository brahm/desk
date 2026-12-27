// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Greek.

use super::{Words, one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "el",
    name: "Greek",
    regions: &["GR", "CY"],
    months: ["Ιανουάριος", "Φεβρουάριος", "Μάρτιος", "Απρίλιος", "Μάιος", "Ιούνιος", "Ιούλιος", "Αύγουστος", "Σεπτέμβριος", "Οκτώβριος", "Νοέμβριος", "Δεκέμβριος"],
    months_of: ["Ιανουαρίου", "Φεβρουαρίου", "Μαρτίου", "Απριλίου", "Μαΐου", "Ιουνίου", "Ιουλίου", "Αυγούστου", "Σεπτεμβρίου", "Οκτωβρίου", "Νοεμβρίου", "Δεκεμβρίου"],
    short_months: ["Ιαν", "Φεβ", "Μαρ", "Απρ", "Μαΐ", "Ιουν", "Ιουλ", "Αυγ", "Σεπ", "Οκτ", "Νοε", "Δεκ"],
    weekdays: ["Κυριακή", "Δευτέρα", "Τρίτη", "Τετάρτη", "Πέμπτη", "Παρασκευή", "Σάββατο"],
    short_weekdays: ["Κυρ", "Δευ", "Τρί", "Τετ", "Πέμ", "Παρ", "Σάβ"],
    long: "{d} {month} {y}",
    medium: "{d} {mon} {y}",
    full: "{weekday}, {d} {month} {y}",
    month_year: "{alone} {y}",
    mon_year: "{mon} {y}",
    day_month: "{d} {month}",
    day_mon: "{d} {mon}",
    weekday_day: "{wd} {d} {mon}",
    weekday_date: "{wd} {d} {mon} {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["π.μ.", "μ.μ."],
    eras: ["π.Χ.", "μ.Χ."],
    true_word: "ΑΛΗΘΕΣ",
    false_word: "ΨΕΥΔΕΣ",
    plural: one_and_many,
    units: [
        ("εβδ", &["εβδομάδα", "εβδομάδες"]),
        ("ημ", &["ημέρα", "ημέρες"]),
        ("ώ", &["ώρα", "ώρες"]),
        ("λ", &["λεπτό", "λεπτά"]),
        ("δ", &["δευτερόλεπτο", "δευτερόλεπτα"]),
        ("ms", &["χιλιοστό του δευτερολέπτου", "χιλιοστά του δευτερολέπτου"]),
    ],
    currency_after: true,
    currency_space: true,
};
