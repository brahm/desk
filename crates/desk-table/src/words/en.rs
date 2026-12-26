// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! English.

use super::{Words, one_and_many};

pub static WORDS: Words = Words {
    code: "en",
    name: "English",
    regions: &[
        "US", "AG", "AI", "AS", "AU", "BB", "BI", "BM", "BS", "BW", "BZ", "CA", "CC", "CK", "CM",
        "CX", "DM", "ER", "FJ", "FK", "FM", "GB", "GD", "GG", "GH", "GI", "GM", "GU", "GY", "HK",
        "IE", "IM", "IN", "IO", "JE", "JM", "KE", "KI", "KN", "KY", "LC", "LR", "LS", "MG", "MH",
        "MP", "MS", "MT", "MU", "MW", "NA", "NF", "NG", "NR", "NU", "NZ", "PG", "PH", "PK", "PN",
        "PR", "PW", "RW", "SB", "SC", "SD", "SG", "SH", "SL", "SS", "SX", "SZ", "TC", "TK", "TO",
        "TT", "TV", "TZ", "UG", "VC", "VG", "VI", "VU", "WS", "ZA", "ZM", "ZW",
    ],
    months: [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
    months_of: [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
    short_months: [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ],
    weekdays: [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ],
    short_weekdays: ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
    long: "{month} {d}, {y}",
    medium: "{mon} {d}, {y}",
    full: "{weekday}, {month} {d}, {y}",
    true_word: "TRUE",
    false_word: "FALSE",
    plural: one_and_many,
    units: [
        ("w", &["week", "weeks"]),
        ("d", &["day", "days"]),
        ("h", &["hour", "hours"]),
        ("m", &["minute", "minutes"]),
        ("s", &["second", "seconds"]),
    ],
    currency_after: false,
    currency_space: false,
};
