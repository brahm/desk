// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Galician.

use super::{Words, one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "gl",
    name: "Galician",
    regions: &["ES"],
    months: ["xaneiro", "febreiro", "marzo", "abril", "maio", "xuño", "xullo", "agosto", "setembro", "outubro", "novembro", "decembro"],
    months_of: ["xaneiro", "febreiro", "marzo", "abril", "maio", "xuño", "xullo", "agosto", "setembro", "outubro", "novembro", "decembro"],
    short_months: ["xan", "feb", "mar", "abr", "mai", "xuñ", "xul", "ago", "set", "out", "nov", "dec"],
    weekdays: ["domingo", "luns", "martes", "mércores", "xoves", "venres", "sábado"],
    short_weekdays: ["dom", "lun", "mar", "mér", "xov", "ven", "sáb"],
    long: "{d} de {month} de {y}",
    medium: "{d} de {mon} de {y}",
    full: "{weekday}, {d} de {month} de {y}",
    true_word: "VERDADEIRO",
    false_word: "FALSO",
    plural: one_and_many,
    units: [
        ("sem", &["semana", "semanas"]),
        ("d", &["día", "días"]),
        ("h", &["hora", "horas"]),
        ("min", &["minuto", "minutos"]),
        ("s", &["segundo", "segundos"]),
    ],
    currency_after: true,
    currency_space: true,
};
