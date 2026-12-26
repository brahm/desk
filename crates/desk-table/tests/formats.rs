// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The formats of cells with numbers and patterns that a file can hold and
//! nobody types (T084, T086). A build for tests stops at an overflow.

use desk_table::{
    CustomFormat, Format, FractionPrecision, Locale, Negative, Pattern, PatternKind, Value,
};

const NUMBERS: [f64; 18] = [
    0.0,
    0.5,
    -1.5,
    0.9999999,
    -59.999999,
    45_000.99999999,
    1e15,
    9.3e18,
    -9.3e18,
    1.9e19,
    1e22,
    1e300,
    -1e300,
    f64::MAX,
    f64::MIN,
    f64::MIN_POSITIVE,
    f64::INFINITY,
    f64::NAN,
];

fn show_all(format: &Format) {
    for n in NUMBERS {
        for value in [Value::Number(n), Value::Date(n), Value::Duration(n)] {
            for locale in [Locale::en_us(), Locale::pt_br()] {
                format.show(&value, &locale);
            }
        }
    }
}

/// T084: each data format, with the ends of what it can have.
#[test]
fn t084_no_number_is_too_much_for_a_format() {
    for decimals in [None, Some(0), Some(30), Some(255)] {
        for negative in [Negative::Minus, Negative::Parentheses] {
            show_all(&Format::Number {
                decimals,
                thousands: true,
                negative,
            });
            show_all(&Format::Percent {
                decimals,
                thousands: true,
                negative,
            });
        }
        show_all(&Format::Scientific { decimals });
    }
    for precision in [
        FractionPrecision::UpTo(255),
        FractionPrecision::Exactly(1),
        FractionPrecision::Exactly(65_535),
    ] {
        show_all(&Format::Fraction { precision });
    }
    for (base, places) in [(0, 0), (2, 255), (36, 32), (255, 1)] {
        for twos_complement in [false, true] {
            show_all(&Format::Base {
                base,
                places,
                twos_complement,
            });
        }
    }
}

/// T086: patterns of parts put together at random are written as they are
/// read, and show any number.
#[test]
fn t086_patterns_at_random_are_kept_and_show_any_number() {
    const PARTS: [&str; 44] = [
        "0",
        "#",
        "?",
        "0.0",
        "#,##0",
        "/",
        "4",
        "16",
        "?/?",
        "# ?/8",
        "E+00",
        "%",
        "[Thousands]",
        "[Red]",
        "[<0]",
        "[>=1e300]",
        "[=0]",
        ";",
        "\"a\"",
        "@",
        "y",
        "M",
        "d",
        "h",
        "m",
        "s",
        "S",
        "a",
        "EEE",
        "G",
        "w",
        "D",
        "K",
        "F",
        "* ",
        " ",
        "-",
        "'",
        "\\x",
        "[$R$]",
        ".",
        ".0??",
        "[h]",
        ",",
    ];
    let mut seed: u64 = 88_172_645_463_325_252;
    let mut below = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for _ in 0..3_000 {
        let pattern: String = (0..=below(6)).map(|_| PARTS[below(PARTS.len())]).collect();
        let written = Pattern::read(&pattern).write();
        assert_eq!(Pattern::read(&written).write(), written, "{pattern}");
        show_all(&Format::Custom(CustomFormat {
            name: String::new(),
            pattern: written.into(),
        }));
    }
    // Two parts with digits stay two.
    let sides = Pattern::read("?/8\"\"0\"\"0.0\"\"0");
    assert_eq!(sides.kind, PatternKind::Number);
    assert_eq!(sides.sections[0].pieces.len(), 5);
    assert_eq!(sides.write(), "?/8\"\"0\"\"0.0\"\"0");
}
