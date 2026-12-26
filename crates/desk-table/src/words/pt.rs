// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Portuguese, of Brazil and of Portugal.

use super::{Words, zero_one_and_many};

pub static WORDS: Words = Words {
    code: "pt",
    name: "Portuguese",
    regions: &["BR", "AO", "CV", "GQ", "GW", "MO", "MZ", "PT", "ST", "TL"],
    months: [
        "janeiro",
        "fevereiro",
        "março",
        "abril",
        "maio",
        "junho",
        "julho",
        "agosto",
        "setembro",
        "outubro",
        "novembro",
        "dezembro",
    ],
    months_of: [
        "janeiro",
        "fevereiro",
        "março",
        "abril",
        "maio",
        "junho",
        "julho",
        "agosto",
        "setembro",
        "outubro",
        "novembro",
        "dezembro",
    ],
    short_months: [
        "jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez",
    ],
    weekdays: [
        "domingo",
        "segunda-feira",
        "terça-feira",
        "quarta-feira",
        "quinta-feira",
        "sexta-feira",
        "sábado",
    ],
    short_weekdays: ["dom", "seg", "ter", "qua", "qui", "sex", "sáb"],
    long: "{d} de {month} de {y}",
    medium: "{d} de {mon}. de {y}",
    full: "{weekday}, {d} de {month} de {y}",
    true_word: "VERDADEIRO",
    false_word: "FALSO",
    plural: zero_one_and_many,
    units: [
        ("sem", &["semana", "semanas"]),
        ("d", &["dia", "dias"]),
        ("h", &["hora", "horas"]),
        ("min", &["minuto", "minutos"]),
        ("s", &["segundo", "segundos"]),
    ],
    currency_after: false,
    currency_space: true,
};
