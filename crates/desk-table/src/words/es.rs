// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Spanish, of Spain and the Americas.

use super::{Words, one_and_many};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "es",
    name: "Spanish",
    regions: &["ES", "AR", "BO", "CL", "CO", "CR", "CU", "DO", "EC", "GQ", "GT", "HN", "MX", "NI", "PA", "PE", "PR", "PY", "SV", "UY", "VE"],
    months: ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
    months_of: ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
    short_months: ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"],
    weekdays: ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"],
    short_weekdays: ["dom", "lun", "mar", "mié", "jue", "vie", "sáb"],
    long: "{d} de {month} de {y}",
    medium: "{d} {mon} {y}",
    full: "{weekday}, {d} de {month} de {y}",
    month_year: "{month} de {y}",
    mon_year: "{mon} {y}",
    day_month: "{d} de {month}",
    day_mon: "{d} {mon}",
    weekday_day: "{wd}, {d} {mon}",
    weekday_date: "{wd}, {d} {mon} {y}",
    clock: "{h}:{min} {ap}",
    day_periods: ["a. m.", "p. m."],
    eras: ["a. C.", "d. C."],
    true_word: "VERDADERO",
    false_word: "FALSO",
    plural: one_and_many,
    units: [
        ("sem", &["semana", "semanas"]),
        ("d", &["día", "días"]),
        ("h", &["hora", "horas"]),
        ("min", &["minuto", "minutos"]),
        ("s", &["segundo", "segundos"]),
        ("ms", &["milisegundo", "milisegundos"]),
    ],
    currency_after: true,
    currency_space: true,
};
