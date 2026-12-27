// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The functions of engineering of Numbers 16.0 (B-042): bases, bits,
//! units, and the error and Bessel functions.

use super::*;

/// A base, and how it writes a negative number: in 32 bits, as two's
/// complement.
#[derive(Clone, Copy)]
struct Base {
    radix: u32,
    /// The length of a negative number.
    negative: usize,
    /// The longest number that the length asked for may be.
    longest: f64,
}

const BINARY: Base = Base {
    radix: 2,
    negative: 32,
    longest: 32.0,
};
const OCTAL: Base = Base {
    radix: 8,
    negative: 11,
    longest: 16.0,
};
const HEXADECIMAL: Base = Base {
    radix: 16,
    negative: 8,
    longest: 12.0,
};
const DECIMAL: Base = Base {
    radix: 10,
    negative: 0,
    longest: 32.0,
};

/// The largest number written in a base: a number holds no more digits.
const MAX_WHOLE: f64 = 9_007_199_254_740_992.0;

/// The digits of a number in a base from 1 to 36, padded with zeros. In
/// base 1 a number is as many marks as it counts.
fn digits(e: &Eval<'_>, n: u64, radix: u32, length: usize) -> Result<String> {
    if radix == 1 {
        let marks = usize::try_from(n).ok().filter(|n| *n <= MAX_TEXT);
        let marks = marks.ok_or(ErrorKind::Number)?;
        return if e.context.spend(marks as u64) {
            Ok("1".repeat(marks))
        } else {
            Err(ErrorKind::Value)
        };
    }
    let radix = u64::from(radix);
    let mut out = Vec::new();
    let mut n = n;
    while n > 0 || out.is_empty() {
        let digit = char::from_digit((n % radix) as u32, radix as u32);
        out.push(digit.ok_or(ErrorKind::Number)?.to_ascii_uppercase());
        n /= radix;
    }
    out.resize(out.len().max(length), '0');
    Ok(out.into_iter().rev().collect())
}

/// The number that digits in a base are. No sign is a digit.
fn from_digits(text: &str, radix: u32) -> Result<u64> {
    let text = text.trim();
    if text.is_empty() || !(1..=36).contains(&radix) {
        return Err(ErrorKind::Value);
    }
    let mut out: u64 = 0;
    for c in text.chars() {
        // Base 1 counts marks, whatever the digit is said to be.
        let digit = c.to_digit(radix.max(2)).ok_or(ErrorKind::Value)?;
        out = if radix == 1 {
            out + 1
        } else {
            out.checked_mul(u64::from(radix))
                .and_then(|n| n.checked_add(u64::from(digit)))
                .filter(|n| *n as f64 <= MAX_WHOLE)
                .ok_or(ErrorKind::Number)?
        };
    }
    Ok(out)
}

/// A whole number that an argument is, with its sign.
fn whole(e: &Eval<'_>, x: &Expr) -> Result<i64> {
    let n = num(e, x)?;
    if n.fract() != 0.0 {
        return Err(ErrorKind::Value);
    }
    if n.abs() > MAX_WHOLE {
        return Err(ErrorKind::Number);
    }
    Ok(n as i64)
}

/// The least length asked for, 1 when it is left out.
fn length(e: &Eval<'_>, a: &[Expr], i: usize, longest: f64) -> Result<usize> {
    let n = optional(e, a, i, 1.0)?.trunc();
    if (1.0..=longest).contains(&n) {
        Ok(n as usize)
    } else {
        Err(ErrorKind::Number)
    }
}

/// A number of one base in another, as BIN2HEX and the others give it.
/// The result is text, as it may start with zeros; a decimal number with
/// no length asked for is a number.
fn converted(e: &Eval<'_>, a: &[Expr], from: Base, to: Base) -> Result<Value> {
    count(a, 1, 2)?;
    let n = if from.radix == 10 {
        whole(e, at(a, 0)?)?
    } else {
        let digits = text(e, at(a, 0)?)?;
        let n = from_digits(&digits, from.radix)?;
        // As long as a negative number is, and past the largest positive
        // one: it is a negative number.
        match u32::try_from(n) {
            Ok(n) if digits.trim().len() == from.negative && n > i32::MAX as u32 => {
                i64::from(n as i32)
            }
            _ => n as i64,
        }
    };
    let length = length(e, a, 1, to.longest)?;
    if to.radix == 10 {
        if a.len() < 2 {
            return Ok(Value::Number(n as f64));
        }
        let sign = if n < 0 { "-" } else { "" };
        return Ok(Value::Text(
            sign.to_owned() + &digits(e, n.unsigned_abs(), 10, length)?,
        ));
    }
    let n = if n < 0 {
        let n = i32::try_from(n).map_err(|_| ErrorKind::Number)?;
        u64::from(n as u32)
    } else {
        n as u64
    };
    Ok(Value::Text(digits(e, n, to.radix, length)?))
}

/// Two whole numbers put together bit by bit.
fn bits(e: &Eval<'_>, a: &[Expr], of: fn(i64, i64) -> i64) -> Result<Value> {
    count(a, 2, 2)?;
    let n = of(whole(e, at(a, 0)?)?, whole(e, at(a, 1)?)?);
    Ok(Value::Number(n as f64))
}

/// A number shifted left, or right by a negative number of places.
fn shifted(value: i64, places: i64) -> Result<Value> {
    if value < 0 {
        return Err(ErrorKind::Number);
    }
    // The places that go out to the right are lost, as in a shift.
    let n = (value as f64 * 2f64.powi(places.clamp(-1_100, 1_100) as i32)).floor();
    if n > MAX_WHOLE {
        return Err(ErrorKind::Number);
    }
    Ok(Value::Number(n))
}

/// The error function between two numbers.
fn error_between(lower: f64, upper: f64) -> f64 {
    // Far from 0 on one side, the parts left out are subtracted: 1 less 1
    // would leave nothing of them.
    if lower > 0.0 && upper > 0.0 {
        libm::erfc(lower) - libm::erfc(upper)
    } else if lower < 0.0 && upper < 0.0 {
        libm::erfc(-upper) - libm::erfc(-lower)
    } else {
        libm::erf(upper) - libm::erf(lower)
    }
}

/// The order of a Bessel function.
fn order(e: &Eval<'_>, x: &Expr) -> Result<i32> {
    let n = num(e, x)?.trunc();
    // One step for each order.
    if !(0.0..=1_000_000.0).contains(&n) || !e.context.spend(n as u64) {
        return Err(ErrorKind::Number);
    }
    Ok(n as i32)
}

/// Which prefixes a unit takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Prefixes {
    None,
    Metric,
    /// Metric and binary.
    Binary,
}
use Prefixes::{Binary, Metric, None as Alone};

/// A unit: its names, how many of the first unit of its kind it is, and
/// the prefixes that it takes.
type Unit = (&'static [&'static str], f64, Prefixes);

const LIGHT_YEAR: f64 = 9_460_730_472_580_800.0;
const PICA: f64 = 0.0254 / 6.0;
const FOOT: f64 = 0.3048;

/// The units by kind, all but the temperatures.
const UNITS: &[&[Unit]] = &[
    // Mass, in grams.
    &[
        (&["g"], 1.0, Metric),
        (&["sg"], 14_593.902_937_206_364, Alone),
        (&["lbm", "lb"], 453.592_37, Alone),
        (&["u"], 1.660_539_066_60e-24, Metric),
        (&["ozm"], 28.349_523_125, Alone),
        (&["grain"], 0.064_798_91, Alone),
        (&["cwt", "shweight"], 45_359.237, Alone),
        (&["uk_cwt", "lcwt", "hweight"], 50_802.345_44, Alone),
        (&["stone"], 6_350.293_18, Alone),
        (&["ton"], 907_184.74, Alone),
        (&["uk_ton", "LTON", "brton"], 1_016_046.908_8, Alone),
    ],
    // Distance, in metres.
    &[
        (&["m"], 1.0, Metric),
        (&["mi"], 1_609.344, Alone),
        (&["Nmi"], 1_852.0, Alone),
        (&["in"], 0.0254, Alone),
        (&["ft"], FOOT, Alone),
        (&["yd"], 0.9144, Alone),
        (&["ang"], 1e-10, Metric),
        (&["Pica"], PICA, Alone),
        (&["ell"], 1.143, Alone),
        (&["ly"], LIGHT_YEAR, Alone),
        (&["parsec", "pc"], 3.085_677_581_491_367e16, Alone),
        (&["survey_mi"], 5_280.0 * 1_200.0 / 3_937.0, Alone),
    ],
    // Time, in seconds.
    &[
        (&["sec"], 1.0, Metric),
        (&["yr"], 31_557_600.0, Alone),
        (&["wk"], 604_800.0, Alone),
        (&["day"], 86_400.0, Alone),
        (&["hr"], 3_600.0, Alone),
        (&["mn"], 60.0, Alone),
    ],
    // Speed, in metres a second.
    &[
        (&["m/s", "m/sec"], 1.0, Metric),
        (&["mi/h", "mph"], 0.447_04, Alone),
        (&["mi/mn"], 26.822_4, Alone),
        (&["m/h", "m/hr"], 1.0 / 3_600.0, Metric),
        (&["m/mn"], 1.0 / 60.0, Metric),
        (&["ft/mn"], FOOT / 60.0, Alone),
        (&["ft/s"], FOOT, Alone),
        (&["kt", "kn"], 1_852.0 / 3_600.0, Alone),
        (&["admkn"], 1_853.184 / 3_600.0, Alone),
    ],
    // Pressure, in pascals.
    &[
        (&["Pa", "p"], 1.0, Metric),
        (&["atm", "at"], 101_325.0, Metric),
        (&["mmHg"], 133.322_387_415, Metric),
        (&["psi"], 6_894.757_293_168_361, Alone),
        (&["Torr"], 101_325.0 / 760.0, Alone),
    ],
    // Force, in newtons.
    &[
        (&["N"], 1.0, Metric),
        (&["dyn", "dy"], 1e-5, Metric),
        (&["lbf"], 4.448_221_615_260_5, Alone),
        (&["pond"], 0.009_806_65, Alone),
    ],
    // Energy, in joules.
    &[
        (&["J"], 1.0, Metric),
        (&["e"], 1e-7, Metric),
        (&["c"], 4.184, Metric),
        (&["cal"], 4.186_8, Metric),
        (&["eV", "ev"], 1.602_176_634e-19, Metric),
        (&["HPh", "hh"], 2_684_519.537_696_173, Alone),
        (&["Wh", "wh"], 3_600.0, Metric),
        (&["flb"], 1.355_817_948_331_400_4, Alone),
        (&["BTU", "btu"], 1_055.055_852_62, Alone),
    ],
    // Power, in watts.
    &[
        (&["W", "w"], 1.0, Metric),
        (&["HP", "h"], 745.699_871_582_270_2, Alone),
        (&["PS"], 735.498_75, Alone),
    ],
    // Magnetism, in teslas.
    &[(&["T"], 1.0, Metric), (&["ga"], 1e-4, Metric)],
    // Volume, in litres.
    &[
        (&["l", "L", "lt"], 1.0, Metric),
        (&["tsp"], 0.004_928_921_593_75, Alone),
        (&["tspm"], 0.005, Alone),
        (&["tbs", "tbsp"], 0.014_786_764_781_25, Alone),
        (&["oz", "fl oz"], 0.029_573_529_562_5, Alone),
        (&["cup"], 0.236_588_236_5, Alone),
        (&["pt"], 0.473_176_473, Alone),
        (&["uk_pt"], 0.568_261_25, Alone),
        (&["qt"], 0.946_352_946, Alone),
        (&["uk_qt"], 1.136_522_5, Alone),
        (&["gal"], 3.785_411_784, Alone),
        (&["uk_gal"], 4.546_09, Alone),
        (&["ang3", "ang^3"], 1e-27, Alone),
        (&["barrel"], 158.987_294_928, Alone),
        (&["bushel"], 35.239_070_166_88, Alone),
        (&["ft3", "ft^3"], 28.316_846_592, Alone),
        (&["in3", "in^3"], 0.016_387_064, Alone),
        (
            &["ly3", "ly^3"],
            LIGHT_YEAR * LIGHT_YEAR * LIGHT_YEAR * 1e3,
            Alone,
        ),
        (&["m3", "m^3"], 1_000.0, Alone),
        (&["yd3", "yd^3"], 764.554_857_984, Alone),
        (&["Nmi3", "Nmi^3"], 1_852.0 * 1_852.0 * 1_852.0 * 1e3, Alone),
        (
            &["Picapt3", "Picapt^3", "Pica3", "Pica^3"],
            PICA * PICA * PICA * 1e3,
            Alone,
        ),
        (&["GRT", "regton"], 2_831.684_659_2, Alone),
        (&["MTON"], 1_132.673_863_68, Alone),
    ],
    // Area, in square metres.
    &[
        (&["m2", "m^2"], 1.0, Alone),
        (&["uk_acre"], 4_046.856_422_4, Alone),
        (&["us_acre"], 4_046.872_609_874_252, Alone),
        (&["ang2", "ang^2"], 1e-20, Alone),
        (&["ar"], 100.0, Alone),
        (&["ft2", "ft^2"], 0.092_903_04, Alone),
        (&["ha"], 10_000.0, Alone),
        (&["in2", "in^2"], 0.000_645_16, Alone),
        (&["ly2", "ly^2"], LIGHT_YEAR * LIGHT_YEAR, Alone),
        (&["Morgen"], 2_500.0, Alone),
        (&["mi2", "mi^2"], 2_589_988.110_336, Alone),
        (&["Nmi2", "Nmi^2"], 1_852.0 * 1_852.0, Alone),
        (
            &["Picapt2", "Picapt^2", "Pica2", "Pica^2"],
            PICA * PICA,
            Alone,
        ),
        (&["yd2", "yd^2"], 0.836_127_36, Alone),
    ],
    // Information, in bits.
    &[(&["bit"], 1.0, Binary), (&["byte"], 8.0, Binary)],
];

const METRIC: [(&str, f64); 21] = [
    ("Y", 1e24),
    ("Z", 1e21),
    ("E", 1e18),
    ("P", 1e15),
    ("T", 1e12),
    ("G", 1e9),
    ("M", 1e6),
    ("k", 1e3),
    ("h", 1e2),
    ("e", 1e1),
    ("d", 1e-1),
    ("c", 1e-2),
    ("m", 1e-3),
    ("u", 1e-6),
    ("µ", 1e-6),
    ("n", 1e-9),
    ("p", 1e-12),
    ("f", 1e-15),
    ("a", 1e-18),
    ("z", 1e-21),
    ("y", 1e-24),
];

const BINARY_PREFIXES: [(&str, i32); 8] = [
    ("Yi", 80),
    ("Zi", 70),
    ("Ei", 60),
    ("Pi", 50),
    ("Ti", 40),
    ("Gi", 30),
    ("Mi", 20),
    ("ki", 10),
];

/// How many of the first unit of a kind a unit with this name is.
fn factor(kind: &[Unit], name: &str) -> Option<f64> {
    let find = |name: &str| kind.iter().find(|(names, ..)| names.contains(&name));
    if let Some((_, factor, _)) = find(name) {
        return Some(*factor);
    }
    // The longest prefix first, as Mi and not M of a unit named ibit.
    let binary = BINARY_PREFIXES.iter().find_map(|(prefix, power)| {
        let (_, factor, prefixes) = find(name.strip_prefix(prefix)?)?;
        (*prefixes == Binary).then(|| factor * 2f64.powi(*power))
    });
    binary.or_else(|| {
        METRIC.iter().find_map(|(prefix, times)| {
            let (_, factor, prefixes) = find(name.strip_prefix(prefix)?)?;
            (*prefixes != Alone).then_some(factor * times)
        })
    })
}

/// A temperature in kelvins, or one in kelvins in a unit.
fn temperature(unit: &str, to_kelvin: bool, n: f64) -> Option<f64> {
    // The size of a degree in kelvins, and the zero of the scale.
    let (size, zero) = match unit {
        "C" | "cel" => (1.0, 273.15),
        "F" | "fah" => (5.0 / 9.0, 459.67 * 5.0 / 9.0),
        "Rank" => (5.0 / 9.0, 0.0),
        "Reau" => (1.25, 273.15),
        "K" | "kel" => (1.0, 0.0),
        _ => {
            let (_, times) = METRIC
                .iter()
                .find(|(prefix, _)| matches!(unit.strip_prefix(prefix), Some("K" | "kel")))?;
            (*times, 0.0)
        }
    };
    Some(if to_kelvin {
        n * size + zero
    } else {
        (n - zero) / size
    })
}

/// A number of one unit in another.
fn in_unit(n: f64, from: &str, to: &str) -> Option<f64> {
    if let Some(kelvin) = temperature(from, true, n)
        && let Some(n) = temperature(to, false, kelvin)
    {
        return Some(n);
    }
    UNITS
        .iter()
        .find_map(|kind| Some(n * factor(kind, from)? / factor(kind, to)?))
}

macro_rules! convert {
    ($name:literal, $syntax:literal, $summary:literal, $from:expr, $to:expr) => {
        f!(
            $name,
            "engineering",
            $syntax,
            $summary,
            |e: &Eval<'_>, a: &[Expr]| converted(e, a, $from, $to)
        )
    };
}

/// The functions.
pub(super) static ENGINEERING: &[FunctionInfo] = &[
    f!(
        "BASETONUM",
        "engineering",
        "BASETONUM(convert-string, base)",
        "The number that digits in a base from 1 to 36 are.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let base = u32::try_from(int(e, at(a, 1)?)?).map_err(|_| ErrorKind::Number)?;
            let n = from_digits(&text(e, at(a, 0)?)?, base)?;
            Ok(Value::Number(n as f64))
        }
    ),
    f!(
        "NUMTOBASE",
        "engineering",
        "NUMTOBASE(decimal-string, base, [convert-length])",
        "A number written in a base from 1 to 36.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 3)?;
            let n = whole(e, at(a, 0)?)?;
            let base = u32::try_from(int(e, at(a, 1)?)?).ok();
            let base = base.filter(|b| (1..=36).contains(b));
            let base = base.ok_or(ErrorKind::Number)?;
            let digits = digits(e, n.unsigned_abs(), base, length(e, a, 2, 32.0)?)?;
            let sign = if n < 0 { "-" } else { "" };
            Ok(Value::Text(sign.to_owned() + &digits))
        }
    ),
    convert!(
        "BIN2DEC",
        "BIN2DEC(binary-string, [convert-length])",
        "A binary number as a decimal one.",
        BINARY,
        DECIMAL
    ),
    convert!(
        "BIN2HEX",
        "BIN2HEX(binary-string, [convert-length])",
        "A binary number as a hexadecimal one.",
        BINARY,
        HEXADECIMAL
    ),
    convert!(
        "BIN2OCT",
        "BIN2OCT(binary-string, [convert-length])",
        "A binary number as an octal one.",
        BINARY,
        OCTAL
    ),
    convert!(
        "DEC2BIN",
        "DEC2BIN(decimal-string, [convert-length])",
        "A decimal number as a binary one.",
        DECIMAL,
        BINARY
    ),
    convert!(
        "DEC2HEX",
        "DEC2HEX(decimal-string, [convert-length])",
        "A decimal number as a hexadecimal one.",
        DECIMAL,
        HEXADECIMAL
    ),
    convert!(
        "DEC2OCT",
        "DEC2OCT(decimal-string, [convert-length])",
        "A decimal number as an octal one.",
        DECIMAL,
        OCTAL
    ),
    convert!(
        "HEX2BIN",
        "HEX2BIN(hex-string, [convert-length])",
        "A hexadecimal number as a binary one.",
        HEXADECIMAL,
        BINARY
    ),
    convert!(
        "HEX2DEC",
        "HEX2DEC(hex-string, [convert-length])",
        "A hexadecimal number as a decimal one.",
        HEXADECIMAL,
        DECIMAL
    ),
    convert!(
        "HEX2OCT",
        "HEX2OCT(hex-string, [convert-length])",
        "A hexadecimal number as an octal one.",
        HEXADECIMAL,
        OCTAL
    ),
    convert!(
        "OCT2BIN",
        "OCT2BIN(octal-string, [convert-length])",
        "An octal number as a binary one.",
        OCTAL,
        BINARY
    ),
    convert!(
        "OCT2DEC",
        "OCT2DEC(octal-string, [convert-length])",
        "An octal number as a decimal one.",
        OCTAL,
        DECIMAL
    ),
    convert!(
        "OCT2HEX",
        "OCT2HEX(octal-string, [convert-length])",
        "An octal number as a hexadecimal one.",
        OCTAL,
        HEXADECIMAL
    ),
    f!(
        "BITAND",
        "engineering",
        "BITAND(value-1, value-2)",
        "The bits that two whole numbers both have.",
        |e: &Eval<'_>, a: &[Expr]| bits(e, a, |x, y| x & y)
    ),
    f!(
        "BITOR",
        "engineering",
        "BITOR(value-1, value-2)",
        "The bits that one or both of two whole numbers have.",
        |e: &Eval<'_>, a: &[Expr]| bits(e, a, |x, y| x | y)
    ),
    f!(
        "BITXOR",
        "engineering",
        "BITXOR(value-1, value-2)",
        "The bits that only one of two whole numbers has.",
        |e: &Eval<'_>, a: &[Expr]| bits(e, a, |x, y| x ^ y)
    ),
    f!(
        "BITLSHIFT",
        "engineering",
        "BITLSHIFT(value, shift-amount)",
        "A whole number with its bits some places to the left.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            shifted(whole(e, at(a, 0)?)?, int(e, at(a, 1)?)?)
        }
    ),
    f!(
        "BITRSHIFT",
        "engineering",
        "BITRSHIFT(value, shift-amount)",
        "A whole number with its bits some places to the right.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            shifted(whole(e, at(a, 0)?)?, int(e, at(a, 1)?)?.saturating_neg())
        }
    ),
    f!(
        "BESSELJ",
        "engineering",
        "BESSELJ(any-x-value, n-value)",
        "The Bessel function Jn(x).",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let x = num(e, at(a, 0)?)?;
            Ok(Value::Number(libm::jn(order(e, at(a, 1)?)?, x)))
        }
    ),
    f!(
        "BESSELY",
        "engineering",
        "BESSELY(pos-x-value, n-value)",
        "The Bessel function Yn(x), of a number above 0.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 2, 2)?;
            let x = num(e, at(a, 0)?)?;
            if x <= 0.0 {
                return Err(ErrorKind::Number);
            }
            Ok(Value::Number(libm::yn(order(e, at(a, 1)?)?, x)))
        }
    ),
    f!(
        "CONVERT",
        "engineering",
        "CONVERT(convert-num, from-unit, to-unit)",
        "A number of one unit of measure in another.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 3, 3)?;
            let n = num(e, at(a, 0)?)?;
            let (from, to) = (text(e, at(a, 1)?)?, text(e, at(a, 2)?)?);
            let n = in_unit(n, &from, &to).ok_or(ErrorKind::NotAvailable)?;
            Ok(Value::Number(significant(n)))
        }
    ),
    f!(
        "DELTA",
        "engineering",
        "DELTA(compare-from, [compare-to])",
        "1 when two numbers are the same, and 0 when they are not.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            let same = num(e, at(a, 0)?)? == optional(e, a, 1, 0.0)?;
            Ok(Value::Number(f64::from(u8::from(same))))
        }
    ),
    f!(
        "GESTEP",
        "engineering",
        "GESTEP(compare-num, [step-number])",
        "1 when a number is not below another, and 0 when it is.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            let reached = num(e, at(a, 0)?)? >= optional(e, a, 1, 0.0)?;
            Ok(Value::Number(f64::from(u8::from(reached))))
        }
    ),
    f!(
        "ERF",
        "engineering",
        "ERF(lower, [upper])",
        "The error function between two numbers, or from 0 to one.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 2)?;
            let first = num(e, at(a, 0)?)?;
            Ok(Value::Number(match a.get(1) {
                Some(upper) => error_between(first, num(e, upper)?),
                None => libm::erf(first),
            }))
        }
    ),
    f!(
        "ERFC",
        "engineering",
        "ERFC(lower)",
        "The error function from a number on.",
        |e: &Eval<'_>, a: &[Expr]| {
            count(a, 1, 1)?;
            Ok(Value::Number(libm::erfc(num(e, at(a, 0)?)?)))
        }
    ),
];
