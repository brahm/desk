// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Finnish.

use super::{Words, one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "fi",
    name: "Finnish",
    regions: &["FI"],
    months: ["tammikuu", "helmikuu", "maaliskuu", "huhtikuu", "toukokuu", "kesäkuu", "heinäkuu", "elokuu", "syyskuu", "lokakuu", "marraskuu", "joulukuu"],
    months_of: ["tammikuuta", "helmikuuta", "maaliskuuta", "huhtikuuta", "toukokuuta", "kesäkuuta", "heinäkuuta", "elokuuta", "syyskuuta", "lokakuuta", "marraskuuta", "joulukuuta"],
    short_months: ["tammi", "helmi", "maalis", "huhti", "touko", "kesä", "heinä", "elo", "syys", "loka", "marras", "joulu"],
    weekdays: ["sunnuntai", "maanantai", "tiistai", "keskiviikko", "torstai", "perjantai", "lauantai"],
    short_weekdays: ["su", "ma", "ti", "ke", "to", "pe", "la"],
    long: "{d}. {month} {y}",
    medium: "{d}. {mon}k. {y}",
    full: "{weekday} {d}. {month} {y}",
    month_year: "{alone} {y}",
    mon_year: "{mon} {y}",
    day_month: "{d}. {month}",
    day_mon: "{d}.{m}.",
    weekday_day: "{wd} {d}.{m}.",
    weekday_date: "{wd} {d}.{m}.{y}",
    clock: "{h}.{min} {ap}",
    day_periods: ["ap.", "ip."],
    eras: ["eKr.", "jKr."],
    true_word: "TOSI",
    false_word: "EPÄTOSI",
    plural: one_and_many,
    units: [
        ("vk", &["viikko", "viikkoa"]),
        ("pv", &["päivä", "päivää"]),
        ("t", &["tunti", "tuntia"]),
        ("min", &["minuutti", "minuuttia"]),
        ("s", &["sekunti", "sekuntia"]),
        ("ms", &["millisekunti", "millisekuntia"]),
    ],
    currency_after: true,
    currency_space: true,
};
