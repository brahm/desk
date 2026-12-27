// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Lithuanian.

use super::{Words, lithuanian};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "lt",
    name: "Lithuanian",
    regions: &["LT"],
    months: ["sausis", "vasaris", "kovas", "balandis", "gegužė", "birželis", "liepa", "rugpjūtis", "rugsėjis", "spalis", "lapkritis", "gruodis"],
    months_of: ["sausio", "vasario", "kovo", "balandžio", "gegužės", "birželio", "liepos", "rugpjūčio", "rugsėjo", "spalio", "lapkričio", "gruodžio"],
    short_months: ["saus", "vas", "kov", "bal", "geg", "birž", "liep", "rugp", "rugs", "spal", "lapkr", "gruod"],
    weekdays: ["sekmadienis", "pirmadienis", "antradienis", "trečiadienis", "ketvirtadienis", "penktadienis", "šeštadienis"],
    short_weekdays: ["sk", "pr", "an", "tr", "kt", "pn", "št"],
    long: "{y} m. {month} {d} d.",
    medium: "{y} {mon} {d}",
    full: "{y} m. {month} {d} d., {weekday}",
    month_year: "{y} m. {alone}",
    mon_year: "{y}-{mm}",
    day_month: "{month} {d} d.",
    day_mon: "{mm}-{dd}",
    weekday_day: "{mm}-{dd}, {wd}",
    weekday_date: "{y}-{mm}-{dd}, {wd}",
    clock: "{h}:{min} {ap}",
    day_periods: ["priešpiet", "popiet"],
    eras: ["pr. Kr.", "po Kr."],
    true_word: "TIESA",
    false_word: "NETIESA",
    plural: lithuanian,
    units: [
        ("sav", &["savaitė", "savaitės", "savaičių"]),
        ("d", &["diena", "dienos", "dienų"]),
        ("val", &["valanda", "valandos", "valandų"]),
        ("min", &["minutė", "minutės", "minučių"]),
        ("s", &["sekundė", "sekundės", "sekundžių"]),
        ("ms", &["milisekundė", "milisekundės", "milisekundžių"]),
    ],
    currency_after: true,
    currency_space: true,
};
