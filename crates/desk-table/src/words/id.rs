// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Indonesian.

use super::{Words, one_form};

#[rustfmt::skip]
pub static WORDS: Words = Words {
    code: "id",
    name: "Indonesian",
    regions: &["ID"],
    months: ["Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September", "Oktober", "November", "Desember"],
    months_of: ["Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September", "Oktober", "November", "Desember"],
    short_months: ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"],
    weekdays: ["Minggu", "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu"],
    short_weekdays: ["Min", "Sen", "Sel", "Rab", "Kam", "Jum", "Sab"],
    long: "{d} {month} {y}",
    medium: "{d} {mon} {y}",
    full: "{weekday}, {d} {month} {y}",
    true_word: "TRUE",
    false_word: "FALSE",
    plural: one_form,
    units: [
        ("mgg", &["minggu"]),
        ("h", &["hari"]),
        ("j", &["jam"]),
        ("mnt", &["menit"]),
        ("dtk", &["detik"]),
    ],
    currency_after: false,
    currency_space: false,
};
