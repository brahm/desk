// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Cell formats: how a value is written (TAB-28 to TAB-30), and how typed
//! text becomes a value (TAB-18).

use std::sync::Arc;

use desk_formula::{Value, date_from_days, days_from_date};

use crate::cell::{Content, Num};
use crate::words::{Words, of_tag, words_of};

/// How negative numbers are written.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Negative {
    /// With a minus sign: -100.
    #[default]
    Minus,
    /// In red: 100.
    Red,
    /// Between parentheses: (100).
    Parentheses,
    /// In red, between parentheses.
    RedParentheses,
}

/// How a date is written: each form in the order and the words of the
/// document.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum DateStyle {
    /// Not written.
    None,
    /// 06/01/2009 or 1/6/2009, as the region writes it: what a date takes
    /// when it is typed.
    #[default]
    Short,
    /// Jan 6, 2009.
    Medium,
    /// January 6, 2009.
    Long,
    /// Tuesday, January 6, 2009.
    Full,
    /// 2009-01-06.
    Iso,
    /// Tue, Jan 6, 2009.
    WeekdayDate,
    /// January 6.
    MonthDay,
    /// Jan 6.
    MediumDay,
    /// Tue, Jan 6.
    WeekdayDay,
    /// January 2009.
    MonthYear,
    /// Jan 2009.
    MediumMonth,
    /// January.
    Month,
    /// Tuesday.
    Weekday,
    /// 2009.
    Year,
    /// 1/6/2009.
    Digits,
    /// 01/06/2009.
    Padded,
    /// 1/6/09.
    DigitsShortYear,
    /// 01/06/09.
    PaddedShortYear,
    /// 1/6.
    DigitsDay,
    /// 01/06.
    PaddedDay,
    /// 1/2009.
    DigitsMonth,
    /// 01/2009.
    PaddedMonth,
}

impl DateStyle {
    /// The forms that the menu of a date offers, after None: as many as
    /// iWork has (NS-0372).
    pub const FORMS: [Self; 21] = [
        Self::Full,
        Self::WeekdayDate,
        Self::Long,
        Self::Medium,
        Self::MonthDay,
        Self::MediumDay,
        Self::WeekdayDay,
        Self::MonthYear,
        Self::MediumMonth,
        Self::Month,
        Self::Weekday,
        Self::Year,
        Self::Digits,
        Self::Padded,
        Self::DigitsShortYear,
        Self::PaddedShortYear,
        Self::DigitsDay,
        Self::PaddedDay,
        Self::DigitsMonth,
        Self::PaddedMonth,
        Self::Iso,
    ];

    /// The form with its parts between braces, such as `{d}/{m}/{y}`.
    fn template(self, locale: &Locale) -> String {
        let words = locale.words;
        let digits = |day: &str, month: &str, year: &str| {
            let parts = if locale.year_first {
                [year, month, day]
            } else if locale.day_first {
                [day, month, year]
            } else {
                [month, day, year]
            };
            let parts: Vec<&str> = parts.into_iter().filter(|p| !p.is_empty()).collect();
            parts.join(&locale.date_separator.to_string())
        };
        match self {
            Self::None => String::new(),
            Self::Short if locale.year_first || locale.day_first => digits("{dd}", "{mm}", "{y}"),
            Self::Short | Self::Digits => digits("{d}", "{m}", "{y}"),
            Self::Padded => digits("{dd}", "{mm}", "{y}"),
            Self::DigitsShortYear => digits("{d}", "{m}", "{yy}"),
            Self::PaddedShortYear => digits("{dd}", "{mm}", "{yy}"),
            Self::DigitsDay => digits("{d}", "{m}", ""),
            Self::PaddedDay => digits("{dd}", "{mm}", ""),
            Self::DigitsMonth => digits("", "{m}", "{y}"),
            Self::PaddedMonth => digits("", "{mm}", "{y}"),
            Self::Iso => "{y}-{mm}-{dd}".to_owned(),
            Self::Medium => words.medium.to_owned(),
            Self::Long => words.long.to_owned(),
            Self::Full => words.full.to_owned(),
            Self::WeekdayDate => words.weekday_date.to_owned(),
            Self::MonthDay => words.day_month.to_owned(),
            Self::MediumDay => words.day_mon.to_owned(),
            Self::WeekdayDay => words.weekday_day.to_owned(),
            Self::MonthYear => words.month_year.to_owned(),
            Self::MediumMonth => words.mon_year.to_owned(),
            Self::Month => "{alone}".to_owned(),
            Self::Weekday => "{weekday}".to_owned(),
            Self::Year => "{y}".to_owned(),
        }
    }
}

/// How a time of day is written.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum TimeStyle {
    /// Not written.
    #[default]
    None,
    /// 13:30.
    Short,
    /// 13:30:05.
    Seconds,
    /// 1 PM.
    Hour12,
    /// 1:30 PM.
    Short12,
    /// 1:30:05 PM.
    Seconds12,
}

impl TimeStyle {
    /// The forms that the menu of a time offers, after None (NS-0372).
    pub const FORMS: [Self; 5] = [
        Self::Hour12,
        Self::Short12,
        Self::Seconds12,
        Self::Short,
        Self::Seconds,
    ];

    /// The form with its parts between braces, such as `{h}:{min} {ap}`.
    fn template(self, locale: &Locale) -> String {
        let clock = locale.words.clock;
        // What the language has between the hour and the minutes.
        let between = clock
            .find("{min}")
            .and_then(|end| clock[..end].rsplit('}').next())
            .unwrap_or(":");
        match self {
            Self::None => String::new(),
            Self::Short => "{hh}:{min}".to_owned(),
            Self::Seconds => "{hh}:{min}:{s}".to_owned(),
            Self::Hour12 => clock.replace(&format!("{between}{{min}}"), ""),
            Self::Short12 => clock.to_owned(),
            Self::Seconds12 => {
                let mark = if between == "." { "." } else { ":" };
                clock.replace("{min}", &format!("{{min}}{mark}{{s}}"))
            }
        }
    }
}

/// How a duration is written.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum DurationStyle {
    /// 1w 2d 3h 4m 5s.
    #[default]
    Compact,
    /// 1 week 2 days 3 hours.
    Full,
    /// 51:04:05, with no names.
    Clock,
}

/// A unit of a duration, from the largest.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum DurationUnit {
    /// Of seven days.
    Weeks,
    /// Of 24 hours.
    Days,
    /// Of 60 minutes.
    Hours,
    /// Of 60 seconds.
    Minutes,
    /// Of 1000 milliseconds.
    Seconds,
    /// The smallest.
    Milliseconds,
}

impl DurationUnit {
    /// Every unit, in order.
    pub const ALL: [Self; 6] = [
        Self::Weeks,
        Self::Days,
        Self::Hours,
        Self::Minutes,
        Self::Seconds,
        Self::Milliseconds,
    ];

    /// How many milliseconds it has.
    pub fn milliseconds(self) -> i64 {
        match self {
            Self::Weeks => 604_800_000,
            Self::Days => 86_400_000,
            Self::Hours => 3_600_000,
            Self::Minutes => 60_000,
            Self::Seconds => 1_000,
            Self::Milliseconds => 1,
        }
    }
}

/// How exact a fraction is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum FractionPrecision {
    /// The closest fraction with a denominator of up to this many digits,
    /// from 1 to 3.
    UpTo(u8),
    /// In halves, quarters, eighths, sixteenths, tenths or hundredths.
    Exactly(u16),
}

impl Default for FractionPrecision {
    fn default() -> Self {
        Self::UpTo(1)
    }
}

/// A format of numbers, dates or text that a person made, with a name
/// (TAB-29 to TAB-31).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct CustomFormat {
    /// The name that the format menu shows.
    pub name: String,
    /// The pattern, in the syntax of spreadsheets: `#,##0.00 "kg"` for
    /// numbers, with sections for negatives and zero after semicolons and
    /// conditions such as `[>1000]`; `dd/MM/yyyy HH:mm` for dates; and
    /// `@` for the text of a text format.
    pub pattern: Arc<str>,
}

/// How a cell writes its value (TAB-28).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Format {
    /// As it was typed: numbers in their shortest form, and dates,
    /// percentages and currency as they were entered.
    #[default]
    Automatic,
    /// A number.
    Number {
        /// The decimal places; none for as many as the number has.
        decimals: Option<u8>,
        /// Whether thousands are separated.
        thousands: bool,
        /// How negatives are written.
        negative: Negative,
    },
    /// Money.
    Currency {
        /// The symbol, such as `R$` or `US$`.
        symbol: String,
        /// The decimal places; none for as many as the number has.
        decimals: Option<u8>,
        /// Whether thousands are separated.
        thousands: bool,
        /// How negatives are written.
        negative: Negative,
        /// Whether the symbol sits at the left edge of the cell and the
        /// negatives between parentheses, as in accounting.
        accounting: bool,
    },
    /// A percentage: 0.03 is written 3%.
    Percent {
        /// The decimal places; none for as many as the number has.
        decimals: Option<u8>,
        /// Whether thousands are separated.
        thousands: bool,
        /// How negatives are written.
        negative: Negative,
    },
    /// A date and time.
    DateTime {
        /// How the date is written.
        date: DateStyle,
        /// How the time is written.
        time: TimeStyle,
    },
    /// A length of time.
    Duration {
        /// How it is written.
        style: DurationStyle,
        /// The largest and the smallest unit written; none for those that
        /// the duration has.
        #[serde(default)]
        units: Option<(DurationUnit, DurationUnit)>,
    },
    /// A fraction: 0.5 is written 1/2.
    Fraction {
        /// How exact it is.
        precision: FractionPrecision,
    },
    /// A number in a base from 2 to 36 (Sistema Numérico).
    Base {
        /// The base.
        base: u8,
        /// The least digits written, filled with zeros.
        places: u8,
        /// Whether negatives are written as two's complement, in bases 2, 8
        /// and 16.
        twos_complement: bool,
    },
    /// Scientific notation: 1.23E+04.
    Scientific {
        /// The decimal places; none for as many as the number has.
        decimals: Option<u8>,
    },
    /// Text: what is typed stays text, even a number.
    Text,
    /// A format that a person made (TAB-29, TAB-30).
    Custom(CustomFormat),
}

/// How numbers and dates are written: those of the document, or where the
/// app runs (PXV-09). The language gives the words, as the names of the
/// months, and where the currency symbol goes; the region gives the
/// separators, the order of the short date and the currency.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locale {
    /// The decimal separator.
    pub decimal: char,
    /// The thousands separator.
    pub group: char,
    /// The currency symbol of new currency cells.
    pub currency: String,
    /// The code of that currency, in ISO 4217.
    pub money: &'static str,
    /// Whether dates are written day first, as 06/01/2009, rather than
    /// month first.
    pub day_first: bool,
    /// What separates the day, the month and the year of a short date.
    pub date_separator: char,
    /// Whether short dates start with the year, as 2009-01-06.
    pub year_first: bool,
    /// The words of the language: months, days, durations, true and
    /// false (B-043).
    pub words: &'static Words,
}

/// A part of the world, which the list of regions of Language and Region
/// goes by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Continent {
    /// Africa.
    Africa,
    /// The Americas and the Caribbean.
    Americas,
    /// Asia.
    Asia,
    /// Europe.
    Europe,
    /// Oceania.
    Oceania,
}

/// A region: how its numbers, short dates and money are written (PXV-09).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// The ISO 3166 code, or the UN M49 code of a region of the world.
    pub code: &'static str,
    /// The name in English, which the interface translates.
    pub name: &'static str,
    /// Where it is.
    pub continent: Continent,
    /// The decimal separator.
    pub decimal: char,
    /// The thousands separator.
    pub group: char,
    /// Whether a short date has the day before the month.
    pub day_first: bool,
    /// Whether a short date starts with the year.
    pub year_first: bool,
    /// What parts the day, the month and the year of a short date.
    pub separator: char,
    /// The currency symbol of new currency cells.
    pub currency: &'static str,
    /// The code of its currency, in ISO 4217.
    pub money: &'static str,
}

/// The regions Desk knows, by code (PXV-09, B-043, T149): those of ISO
/// 3166 where somebody lives, Kosovo, and one for Esperanto. How each writes
/// its numbers, short dates and money follows the Unicode CLDR.
#[rustfmt::skip]
pub const REGIONS: &[Place] = &[
    Place { code: "001", name: "Esperanto speakers", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: false, year_first: true, separator: '-', currency: "€", money: "EUR" },
    Place { code: "AD", name: "Andorra", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "AE", name: "United Arab Emirates", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "د.إ.", money: "AED" },
    Place { code: "AF", name: "Afghanistan", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '/', currency: "؋", money: "AFN" },
    Place { code: "AG", name: "Antigua and Barbuda", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "XCD" },
    Place { code: "AI", name: "Anguilla", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "XCD" },
    Place { code: "AL", name: "Albania", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "Lekë", money: "ALL" },
    Place { code: "AM", name: "Armenia", continent: Continent::Asia, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "֏", money: "AMD" },
    Place { code: "AO", name: "Angola", continent: Continent::Africa, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "Kz", money: "AOA" },
    Place { code: "AR", name: "Argentina", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "$", money: "ARS" },
    Place { code: "AS", name: "American Samoa", continent: Continent::Oceania, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "$", money: "USD" },
    Place { code: "AT", name: "Austria", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "€", money: "EUR" },
    Place { code: "AU", name: "Australia", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "AUD" },
    Place { code: "AW", name: "Aruba", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '-', currency: "Afl.", money: "AWG" },
    Place { code: "AX", name: "Åland Islands", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "€", money: "EUR" },
    Place { code: "AZ", name: "Azerbaijan", continent: Continent::Asia, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "₼", money: "AZN" },
    Place { code: "BA", name: "Bosnia and Herzegovina", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "KM", money: "BAM" },
    Place { code: "BB", name: "Barbados", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "BBD" },
    Place { code: "BD", name: "Bangladesh", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "৳", money: "BDT" },
    Place { code: "BE", name: "Belgium", continent: Continent::Europe, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "BF", name: "Burkina Faso", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "F CFA", money: "XOF" },
    Place { code: "BG", name: "Bulgaria", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "€", money: "EUR" },
    Place { code: "BH", name: "Bahrain", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "د.ب.", money: "BHD" },
    Place { code: "BI", name: "Burundi", continent: Continent::Africa, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "FBu", money: "BIF" },
    Place { code: "BJ", name: "Benin", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "F CFA", money: "XOF" },
    Place { code: "BL", name: "Saint Barthélemy", continent: Continent::Americas, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "BM", name: "Bermuda", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "BMD" },
    Place { code: "BN", name: "Brunei Darussalam", continent: Continent::Asia, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "$", money: "BND" },
    Place { code: "BO", name: "Bolivia", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "Bs", money: "BOB" },
    Place { code: "BQ", name: "Bonaire, Sint Eustatius and Saba", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '-', currency: "$", money: "USD" },
    Place { code: "BR", name: "Brazil", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "R$", money: "BRL" },
    Place { code: "BS", name: "Bahamas", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "BSD" },
    Place { code: "BT", name: "Bhutan", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '-', currency: "Nu.", money: "BTN" },
    Place { code: "BW", name: "Botswana", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "P", money: "BWP" },
    Place { code: "BY", name: "Belarus", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "Br", money: "BYN" },
    Place { code: "BZ", name: "Belize", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "BZD" },
    Place { code: "CA", name: "Canada", continent: Continent::Americas, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "$", money: "CAD" },
    Place { code: "CC", name: "Cocos (Keeling) Islands", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "AUD" },
    Place { code: "CD", name: "Congo, The Democratic Republic of the", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "FC", money: "CDF" },
    Place { code: "CF", name: "Central African Republic", continent: Continent::Africa, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "FCFA", money: "XAF" },
    Place { code: "CG", name: "Congo", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "FCFA", money: "XAF" },
    Place { code: "CH", name: "Switzerland", continent: Continent::Europe, decimal: '.', group: '’', day_first: true, year_first: false, separator: '.', currency: "CHF", money: "CHF" },
    Place { code: "CI", name: "Côte d'Ivoire", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "F CFA", money: "XOF" },
    Place { code: "CK", name: "Cook Islands", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "NZD" },
    Place { code: "CL", name: "Chile", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '-', currency: "$", money: "CLP" },
    Place { code: "CM", name: "Cameroon", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "FCFA", money: "XAF" },
    Place { code: "CN", name: "China", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '/', currency: "¥", money: "CNY" },
    Place { code: "CO", name: "Colombia", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "$", money: "COP" },
    Place { code: "CR", name: "Costa Rica", continent: Continent::Americas, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "₡", money: "CRC" },
    Place { code: "CU", name: "Cuba", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "CUP" },
    Place { code: "CV", name: "Cabo Verde", continent: Continent::Africa, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "CVE", money: "CVE" },
    Place { code: "CW", name: "Curaçao", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '-', currency: "Cg", money: "XCG" },
    Place { code: "CX", name: "Christmas Island", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "AUD" },
    Place { code: "CY", name: "Cyprus", continent: Continent::Asia, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "CZ", name: "Czechia", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "Kč", money: "CZK" },
    Place { code: "DE", name: "Germany", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "€", money: "EUR" },
    Place { code: "DJ", name: "Djibouti", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "Fdj", money: "DJF" },
    Place { code: "DK", name: "Denmark", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "kr.", money: "DKK" },
    Place { code: "DM", name: "Dominica", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "XCD" },
    Place { code: "DO", name: "Dominican Republic", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "DOP" },
    Place { code: "DZ", name: "Algeria", continent: Continent::Africa, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "د.ج.", money: "DZD" },
    Place { code: "EC", name: "Ecuador", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "$", money: "USD" },
    Place { code: "EE", name: "Estonia", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "€", money: "EUR" },
    Place { code: "EG", name: "Egypt", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "E£", money: "EGP" },
    Place { code: "EH", name: "Western Sahara", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "د.م.", money: "MAD" },
    Place { code: "ER", name: "Eritrea", continent: Continent::Africa, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "Nfk", money: "ERN" },
    Place { code: "ES", name: "Spain", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "ET", name: "Ethiopia", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "ብር", money: "ETB" },
    Place { code: "FI", name: "Finland", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "€", money: "EUR" },
    Place { code: "FJ", name: "Fiji", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "FJD" },
    Place { code: "FK", name: "Falkland Islands (Malvinas)", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "£", money: "FKP" },
    Place { code: "FM", name: "Micronesia, Federated States of", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "USD" },
    Place { code: "FO", name: "Faroe Islands", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "kr", money: "DKK" },
    Place { code: "FR", name: "France", continent: Continent::Europe, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "GA", name: "Gabon", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "FCFA", money: "XAF" },
    Place { code: "GB", name: "United Kingdom", continent: Continent::Europe, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "£", money: "GBP" },
    Place { code: "GD", name: "Grenada", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "XCD" },
    Place { code: "GE", name: "Georgia", continent: Continent::Asia, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "₾", money: "GEL" },
    Place { code: "GF", name: "French Guiana", continent: Continent::Americas, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "GG", name: "Guernsey", continent: Continent::Europe, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "£", money: "GBP" },
    Place { code: "GH", name: "Ghana", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "GH₵", money: "GHS" },
    Place { code: "GI", name: "Gibraltar", continent: Continent::Europe, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "£", money: "GIP" },
    Place { code: "GL", name: "Greenland", continent: Continent::Americas, decimal: ',', group: '.', day_first: false, year_first: true, separator: '-', currency: "kr", money: "DKK" },
    Place { code: "GM", name: "Gambia", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "D", money: "GMD" },
    Place { code: "GN", name: "Guinea", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "FG", money: "GNF" },
    Place { code: "GP", name: "Guadeloupe", continent: Continent::Americas, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "GQ", name: "Equatorial Guinea", continent: Continent::Africa, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "FCFA", money: "XAF" },
    Place { code: "GR", name: "Greece", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "GT", name: "Guatemala", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "Q", money: "GTQ" },
    Place { code: "GU", name: "Guam", continent: Continent::Oceania, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "$", money: "USD" },
    Place { code: "GW", name: "Guinea-Bissau", continent: Continent::Africa, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "F CFA", money: "XOF" },
    Place { code: "GY", name: "Guyana", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "GYD" },
    Place { code: "HK", name: "Hong Kong", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "HKD" },
    Place { code: "HN", name: "Honduras", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "L", money: "HNL" },
    Place { code: "HR", name: "Croatia", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "€", money: "EUR" },
    Place { code: "HT", name: "Haiti", continent: Continent::Americas, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "G", money: "HTG" },
    Place { code: "HU", name: "Hungary", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: false, year_first: true, separator: '.', currency: "Ft", money: "HUF" },
    Place { code: "ID", name: "Indonesia", continent: Continent::Asia, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "Rp", money: "IDR" },
    Place { code: "IE", name: "Ireland", continent: Continent::Europe, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "IL", name: "Israel", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '.', currency: "₪", money: "ILS" },
    Place { code: "IM", name: "Isle of Man", continent: Continent::Europe, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "£", money: "GBP" },
    Place { code: "IN", name: "India", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "₹", money: "INR" },
    Place { code: "IO", name: "British Indian Ocean Territory", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "USD" },
    Place { code: "IQ", name: "Iraq", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "د.ع.", money: "IQD" },
    Place { code: "IR", name: "Iran", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '/', currency: "ریال", money: "IRR" },
    Place { code: "IS", name: "Iceland", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "kr.", money: "ISK" },
    Place { code: "IT", name: "Italy", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "JE", name: "Jersey", continent: Continent::Europe, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "£", money: "GBP" },
    Place { code: "JM", name: "Jamaica", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "JMD" },
    Place { code: "JO", name: "Jordan", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "د.أ.", money: "JOD" },
    Place { code: "JP", name: "Japan", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '/', currency: "¥", money: "JPY" },
    Place { code: "KE", name: "Kenya", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "Ksh", money: "KES" },
    Place { code: "KG", name: "Kyrgyzstan", continent: Continent::Asia, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "⃀", money: "KGS" },
    Place { code: "KH", name: "Cambodia", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "៛", money: "KHR" },
    Place { code: "KI", name: "Kiribati", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "AUD" },
    Place { code: "KM", name: "Comoros", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "CF", money: "KMF" },
    Place { code: "KN", name: "Saint Kitts and Nevis", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "XCD" },
    Place { code: "KP", name: "North Korea", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '.', currency: "₩", money: "KPW" },
    Place { code: "KR", name: "South Korea", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '.', currency: "₩", money: "KRW" },
    Place { code: "KW", name: "Kuwait", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "د.ك.", money: "KWD" },
    Place { code: "KY", name: "Cayman Islands", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "KYD" },
    Place { code: "KZ", name: "Kazakhstan", continent: Continent::Asia, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "₸", money: "KZT" },
    Place { code: "LA", name: "Laos", continent: Continent::Asia, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "₭", money: "LAK" },
    Place { code: "LB", name: "Lebanon", continent: Continent::Asia, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "L£", money: "LBP" },
    Place { code: "LC", name: "Saint Lucia", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "XCD" },
    Place { code: "LI", name: "Liechtenstein", continent: Continent::Europe, decimal: '.', group: '’', day_first: true, year_first: false, separator: '.', currency: "Fr.", money: "CHF" },
    Place { code: "LK", name: "Sri Lanka", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '-', currency: "රු.", money: "LKR" },
    Place { code: "LR", name: "Liberia", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "LRD" },
    Place { code: "LS", name: "Lesotho", continent: Continent::Africa, decimal: '.', group: ',', day_first: false, year_first: true, separator: '-', currency: "M", money: "LSL" },
    Place { code: "LT", name: "Lithuania", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: false, year_first: true, separator: '-', currency: "€", money: "EUR" },
    Place { code: "LU", name: "Luxembourg", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "LV", name: "Latvia", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "€", money: "EUR" },
    Place { code: "LY", name: "Libya", continent: Continent::Africa, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "د.ل.", money: "LYD" },
    Place { code: "MA", name: "Morocco", continent: Continent::Africa, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "د.م.", money: "MAD" },
    Place { code: "MC", name: "Monaco", continent: Continent::Europe, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "MD", name: "Moldova", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "L", money: "MDL" },
    Place { code: "ME", name: "Montenegro", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "€", money: "EUR" },
    Place { code: "MF", name: "Saint Martin (French part)", continent: Continent::Americas, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "MG", name: "Madagascar", continent: Continent::Africa, decimal: '.', group: ',', day_first: false, year_first: true, separator: '-', currency: "Ar", money: "MGA" },
    Place { code: "MH", name: "Marshall Islands", continent: Continent::Oceania, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "$", money: "USD" },
    Place { code: "MK", name: "North Macedonia", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "ден.", money: "MKD" },
    Place { code: "ML", name: "Mali", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "F CFA", money: "XOF" },
    Place { code: "MM", name: "Myanmar", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "K", money: "MMK" },
    Place { code: "MN", name: "Mongolia", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '.', currency: "₮", money: "MNT" },
    Place { code: "MO", name: "Macao", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "MOP$", money: "MOP" },
    Place { code: "MP", name: "Northern Mariana Islands", continent: Continent::Oceania, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "$", money: "USD" },
    Place { code: "MQ", name: "Martinique", continent: Continent::Americas, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "MR", name: "Mauritania", continent: Continent::Africa, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "أ.م.", money: "MRU" },
    Place { code: "MS", name: "Montserrat", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "XCD" },
    Place { code: "MT", name: "Malta", continent: Continent::Europe, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "MU", name: "Mauritius", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "Rs", money: "MUR" },
    Place { code: "MV", name: "Maldives", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "MVR", money: "MVR" },
    Place { code: "MW", name: "Malawi", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "MK", money: "MWK" },
    Place { code: "MX", name: "Mexico", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "MXN" },
    Place { code: "MY", name: "Malaysia", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "RM", money: "MYR" },
    Place { code: "MZ", name: "Mozambique", continent: Continent::Africa, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "MTn", money: "MZN" },
    Place { code: "NA", name: "Namibia", continent: Continent::Africa, decimal: ',', group: '\u{a0}', day_first: false, year_first: true, separator: '-', currency: "$", money: "NAD" },
    Place { code: "NC", name: "New Caledonia", continent: Continent::Oceania, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "FCFP", money: "XPF" },
    Place { code: "NE", name: "Niger", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "F CFA", money: "XOF" },
    Place { code: "NF", name: "Norfolk Island", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "AUD" },
    Place { code: "NG", name: "Nigeria", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "₦", money: "NGN" },
    Place { code: "NI", name: "Nicaragua", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "C$", money: "NIO" },
    Place { code: "NL", name: "Netherlands", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '-', currency: "€", money: "EUR" },
    Place { code: "NO", name: "Norway", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "kr", money: "NOK" },
    Place { code: "NP", name: "Nepal", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '/', currency: "रू", money: "NPR" },
    Place { code: "NR", name: "Nauru", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "AUD" },
    Place { code: "NU", name: "Niue", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "NZD" },
    Place { code: "NZ", name: "New Zealand", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "NZD" },
    Place { code: "OM", name: "Oman", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "ر.ع.", money: "OMR" },
    Place { code: "PA", name: "Panama", continent: Continent::Americas, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "B/.", money: "PAB" },
    Place { code: "PE", name: "Peru", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "S/", money: "PEN" },
    Place { code: "PF", name: "French Polynesia", continent: Continent::Oceania, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "FCFP", money: "XPF" },
    Place { code: "PG", name: "Papua New Guinea", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "K", money: "PGK" },
    Place { code: "PH", name: "Philippines", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "₱", money: "PHP" },
    Place { code: "PK", name: "Pakistan", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "Rs", money: "PKR" },
    Place { code: "PL", name: "Poland", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "zł", money: "PLN" },
    Place { code: "PM", name: "Saint Pierre and Miquelon", continent: Continent::Americas, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "PN", name: "Pitcairn", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "NZD" },
    Place { code: "PR", name: "Puerto Rico", continent: Continent::Americas, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "$", money: "USD" },
    Place { code: "PS", name: "Palestine, State of", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "₪", money: "ILS" },
    Place { code: "PT", name: "Portugal", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "PW", name: "Palau", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "USD" },
    Place { code: "PY", name: "Paraguay", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "₲", money: "PYG" },
    Place { code: "QA", name: "Qatar", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "ر.ق.", money: "QAR" },
    Place { code: "RE", name: "Réunion", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "RO", name: "Romania", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "RON", money: "RON" },
    Place { code: "RS", name: "Serbia", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "RSD", money: "RSD" },
    Place { code: "RU", name: "Russia", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "₽", money: "RUB" },
    Place { code: "RW", name: "Rwanda", continent: Continent::Africa, decimal: ',', group: '.', day_first: false, year_first: true, separator: '-', currency: "RF", money: "RWF" },
    Place { code: "SA", name: "Saudi Arabia", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "ر.س.", money: "SAR" },
    Place { code: "SB", name: "Solomon Islands", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "SBD" },
    Place { code: "SC", name: "Seychelles", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "SR", money: "SCR" },
    Place { code: "SD", name: "Sudan", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "ج.س.", money: "SDG" },
    Place { code: "SE", name: "Sweden", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: false, year_first: true, separator: '-', currency: "kr", money: "SEK" },
    Place { code: "SG", name: "Singapore", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "SGD" },
    Place { code: "SH", name: "Saint Helena, Ascension and Tristan da Cunha", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "£", money: "SHP" },
    Place { code: "SI", name: "Slovenia", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "€", money: "EUR" },
    Place { code: "SJ", name: "Svalbard and Jan Mayen", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "kr", money: "NOK" },
    Place { code: "SK", name: "Slovakia", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "€", money: "EUR" },
    Place { code: "SL", name: "Sierra Leone", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "Le", money: "SLE" },
    Place { code: "SM", name: "San Marino", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "SN", name: "Senegal", continent: Continent::Africa, decimal: ',', group: '.', day_first: true, year_first: false, separator: '-', currency: "F CFA", money: "XOF" },
    Place { code: "SO", name: "Somalia", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "S", money: "SOS" },
    Place { code: "SR", name: "Suriname", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '-', currency: "$", money: "SRD" },
    Place { code: "SS", name: "South Sudan", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "£", money: "SSP" },
    Place { code: "ST", name: "Sao Tome and Principe", continent: Continent::Africa, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "Db", money: "STN" },
    Place { code: "SV", name: "El Salvador", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "USD" },
    Place { code: "SX", name: "Sint Maarten (Dutch part)", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "Cg.", money: "XCG" },
    Place { code: "SY", name: "Syria", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "£", money: "SYP" },
    Place { code: "SZ", name: "Eswatini", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "E", money: "SZL" },
    Place { code: "TC", name: "Turks and Caicos Islands", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "USD" },
    Place { code: "TD", name: "Chad", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "FCFA", money: "XAF" },
    Place { code: "TG", name: "Togo", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "F CFA", money: "XOF" },
    Place { code: "TH", name: "Thailand", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "฿", money: "THB" },
    Place { code: "TJ", name: "Tajikistan", continent: Continent::Asia, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "сом.", money: "TJS" },
    Place { code: "TK", name: "Tokelau", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "NZD" },
    Place { code: "TL", name: "Timor-Leste", continent: Continent::Asia, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "$", money: "USD" },
    Place { code: "TM", name: "Turkmenistan", continent: Continent::Asia, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "TMT", money: "TMT" },
    Place { code: "TN", name: "Tunisia", continent: Continent::Africa, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "د.ت.", money: "TND" },
    Place { code: "TO", name: "Tonga", continent: Continent::Oceania, decimal: '.', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "T$", money: "TOP" },
    Place { code: "TR", name: "Türkiye", continent: Continent::Asia, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "₺", money: "TRY" },
    Place { code: "TT", name: "Trinidad and Tobago", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "TTD" },
    Place { code: "TV", name: "Tuvalu", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "AUD" },
    Place { code: "TW", name: "Taiwan", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '/', currency: "$", money: "TWD" },
    Place { code: "TZ", name: "Tanzania", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "TSh", money: "TZS" },
    Place { code: "UA", name: "Ukraine", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "₴", money: "UAH" },
    Place { code: "UG", name: "Uganda", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "USh", money: "UGX" },
    Place { code: "US", name: "United States", continent: Continent::Americas, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "$", money: "USD" },
    Place { code: "UY", name: "Uruguay", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "$", money: "UYU" },
    Place { code: "UZ", name: "Uzbekistan", continent: Continent::Asia, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "soʻm", money: "UZS" },
    Place { code: "VA", name: "Holy See (Vatican City State)", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "VC", name: "Saint Vincent and the Grenadines", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "XCD" },
    Place { code: "VE", name: "Venezuela", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "Bs.S", money: "VES" },
    Place { code: "VG", name: "Virgin Islands, British", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$", money: "USD" },
    Place { code: "VI", name: "Virgin Islands, U.S.", continent: Continent::Americas, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "$", money: "USD" },
    Place { code: "VN", name: "Vietnam", continent: Continent::Asia, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "₫", money: "VND" },
    Place { code: "VU", name: "Vanuatu", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "VT", money: "VUV" },
    Place { code: "WF", name: "Wallis and Futuna", continent: Continent::Oceania, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "FCFP", money: "XPF" },
    Place { code: "WS", name: "Samoa", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "WS$", money: "WST" },
    Place { code: "XK", name: "Kosovo", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "€", money: "EUR" },
    Place { code: "YE", name: "Yemen", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "ر.ي.", money: "YER" },
    Place { code: "YT", name: "Mayotte", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€", money: "EUR" },
    Place { code: "ZA", name: "South Africa", continent: Continent::Africa, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "R", money: "ZAR" },
    Place { code: "ZM", name: "Zambia", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "ZK", money: "ZMW" },
    Place { code: "ZW", name: "Zimbabwe", continent: Continent::Africa, decimal: '.', group: ',', day_first: false, year_first: true, separator: '-', currency: "ZWG", money: "ZWG" },
];

impl Locale {
    /// Brazilian Portuguese.
    pub fn pt_br() -> Self {
        Self::of("pt", Some("BR"))
    }

    /// American English.
    pub fn en_us() -> Self {
        Self::of("en", Some("US"))
    }

    /// The words of a language and the numbers and dates of a region. A
    /// language Desk has no words for writes English; a region Desk does
    /// not know, or none, takes the one of the language.
    pub fn of(language: &str, region: Option<&str>) -> Self {
        let words = words_of(language).unwrap_or(crate::words::WORDS[0]);
        // A language Desk has no words for keeps its region.
        let fallback = words_of(language).map_or("US", |w| w.regions[0]);
        let region = region
            .and_then(|r| REGIONS.iter().find(|g| g.code.eq_ignore_ascii_case(r)))
            .or_else(|| REGIONS.iter().find(|g| g.code == fallback))
            .or_else(|| REGIONS.iter().find(|g| g.code == "US"))
            .expect("the United States are a region");
        Self {
            decimal: region.decimal,
            group: region.group,
            currency: region.currency.to_owned(),
            money: region.money,
            day_first: region.day_first,
            date_separator: region.separator,
            year_first: region.year_first,
            words,
        }
    }

    /// A date and time, in days from 30 December 1899, written in a
    /// pattern of the symbols of Unicode (LDML) such as `d MMMM y`, as the
    /// date fields of the text are (EST-27, PXV-09). Unlike the patterns of
    /// cells, a lone `y` is the whole year.
    pub fn date(&self, days: f64, pattern: &str) -> String {
        let with_day = has_day(pattern);
        let chars: Vec<char> = pattern.chars().collect();
        let mut out = String::new();
        // The symbols since the last quoted text.
        let mut symbols = String::new();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if c == '\'' {
                out += &custom_date(days, &std::mem::take(&mut symbols), self, with_day);
                // Quoted text, where '' is a quote, inside quotes or out.
                if chars.get(i + 1) == Some(&'\'') {
                    out.push('\'');
                    i += 2;
                    continue;
                }
                let mut j = i + 1;
                while j < chars.len() {
                    if chars[j] == '\'' {
                        if chars.get(j + 1) == Some(&'\'') {
                            out.push('\'');
                            j += 2;
                            continue;
                        }
                        break;
                    }
                    out.push(chars[j]);
                    j += 1;
                }
                i = j + 1;
                continue;
            }
            let lone =
                c == 'y' && (i == 0 || chars[i - 1] != 'y') && chars.get(i + 1) != Some(&'y');
            if lone {
                symbols.push_str("yyyy");
            } else {
                symbols.push(c);
            }
            i += 1;
        }
        out += &custom_date(days, &symbols, self, with_day);
        out
    }

    /// The locale of the system: the words of its language, and the numbers,
    /// the dates and the money of the region its settings give them.
    pub fn system() -> Self {
        Self::of_variables(|name| std::env::var(name).ok())
    }

    /// The locale that the variables of the system name, in the order the C
    /// library takes them.
    fn of_variables(variable: impl Fn(&str) -> Option<String>) -> Self {
        let of = |names: &[&str]| {
            let set = names
                .iter()
                .find_map(|name| variable(name).filter(|v| !v.is_empty()));
            Self::from_tag(&set.unwrap_or_default())
        };
        Self {
            words: of(&["LC_ALL", "LANG"]).words,
            ..of(&["LC_ALL", "LC_NUMERIC", "LANG"])
        }
    }

    /// The locale of a tag such as `pt-BR`, `en-GB` or `pt_BR.UTF-8`: its
    /// language and its region.
    pub fn from_tag(tag: &str) -> Self {
        let (words, region) = of_tag(tag);
        Self::of(words.map_or("", |w| w.code), region.map(|r| r.code))
    }
}

impl Default for Locale {
    fn default() -> Self {
        Self::en_us()
    }
}

/// A value written as a cell shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// The text.
    pub text: String,
    /// Whether it is red, as a negative number of some formats.
    pub red: bool,
    /// Whether it is a number, which sits on the right of the cell when
    /// the alignment is automatic.
    pub numeric: bool,
    /// The currency symbol that sits at the left edge, in the accounting
    /// style.
    pub left_symbol: Option<String>,
}

fn digits_with_groups(int_part: &str, group: Option<char>) -> String {
    let Some(g) = group else {
        return int_part.to_owned();
    };
    let mut out = String::new();
    let n = int_part.len();
    for (i, c) in int_part.chars().enumerate() {
        if i > 0 && (n - i).is_multiple_of(3) {
            out.push(g);
        }
        out.push(c);
    }
    out
}

/// A number with a fixed or the shortest number of decimals, without its
/// sign.
fn plain_number(n: f64, decimals: Option<u8>, thousands: bool, locale: &Locale) -> String {
    let n = n.abs();
    let s = match decimals {
        Some(d) => {
            // A number has about 15 digits: those past them would be of
            // how it is stored, and are zeros instead.
            let whole = if n < 1.0 { 0 } else { n.log10() as usize + 1 };
            let known = usize::from(d).min(15_usize.saturating_sub(whole));
            let mut s = format!("{n:.known$}");
            if known < usize::from(d) {
                if known == 0 {
                    s.push('.');
                }
                s.extend(std::iter::repeat_n('0', usize::from(d) - known));
            }
            s
        }
        None => {
            // Up to 10 decimals, as iWork rounds long decimals (TAB-18).
            let s = format!("{:.10}", n);
            let s = s.trim_end_matches('0').trim_end_matches('.').to_owned();
            if n >= 1e15 {
                return scientific(n, Some(5), locale);
            }
            s
        }
    };
    let (int_part, frac) = s
        .split_once('.')
        .map_or((s.as_str(), None), |(a, b)| (a, Some(b)));
    let mut out = digits_with_groups(int_part, thousands.then_some(locale.group));
    if let Some(f) = frac {
        out.push(locale.decimal);
        out.push_str(f);
    }
    out
}

fn scientific(n: f64, decimals: Option<u8>, locale: &Locale) -> String {
    let s = format!("{:.*E}", decimals.map_or(14, usize::from), n);
    let (mut mantissa, exp) = s.split_once('E').unwrap_or((&s, "0"));
    if decimals.is_none() && mantissa.contains('.') {
        mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
    }
    let exp: i32 = exp.parse().unwrap_or(0);
    let mantissa = mantissa.replace('.', &locale.decimal.to_string());
    format!(
        "{mantissa}E{}{:02}",
        if exp < 0 { '-' } else { '+' },
        exp.abs()
    )
}

fn signed(body: String, negative: bool, style: Negative) -> (String, bool) {
    if !negative {
        return (body, false);
    }
    match style {
        Negative::Minus => (format!("-{body}"), false),
        Negative::Red => (body, true),
        Negative::Parentheses => (format!("({body})"), false),
        Negative::RedParentheses => (format!("({body})"), true),
    }
}

fn fraction(n: f64, precision: FractionPrecision) -> String {
    let negative = n < 0.0;
    let n = n.abs();
    let whole = n.trunc();
    let frac = n - whole;
    let (num, den) = match precision {
        FractionPrecision::Exactly(den) => ((frac * f64::from(den)).round() as u64, u64::from(den)),
        FractionPrecision::UpTo(digits) => {
            let max = 10u64.pow(u32::from(digits.clamp(1, 3))) - 1;
            let mut best = (0, 1, f64::INFINITY);
            for den in 1..=max {
                let num = (frac * den as f64).round() as u64;
                let err = (frac - num as f64 / den as f64).abs();
                if err < best.2 - 1e-12 {
                    best = (num, den, err);
                }
            }
            (best.0, best.1)
        }
    };
    let (mut whole, mut num) = (whole as u64, num);
    if num == den {
        whole += 1;
        num = 0;
    }
    // Halves, quarters and the rest keep their name: 2/4, and not 1/2.
    let g = match precision {
        FractionPrecision::Exactly(_) => 1,
        FractionPrecision::UpTo(_) => gcd(num, den).max(1),
    };
    let sign = if negative { "-" } else { "" };
    match (whole, num) {
        (w, 0) => format!("{sign}{w}"),
        (0, n) => format!("{sign}{}/{}", n / g, den / g),
        (w, n) => format!("{sign}{w} {}/{}", n / g, den / g),
    }
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

fn in_base(n: f64, base: u8, places: u8, twos: bool) -> String {
    let twos = twos && matches!(base, 2 | 8 | 16);
    let base = u32::from(base.clamp(2, 36));
    let mut v = n.trunc() as i64;
    let negative = v < 0;
    if negative && twos {
        // Two's complement in 32 bits, as iWork writes it.
        v = i64::from(v as i32 as u32);
    }
    let mut u = v.unsigned_abs();
    let mut digits = Vec::new();
    while u > 0 {
        digits.push(std::char::from_digit((u % u64::from(base)) as u32, base).unwrap_or('0'));
        u /= u64::from(base);
    }
    while digits.len() < usize::from(places.max(1)) {
        digits.push('0');
    }
    let s: String = digits.iter().rev().collect::<String>().to_uppercase();
    if negative && !twos {
        format!("-{s}")
    } else {
        s
    }
}

/// A date and time written in a form with its parts between braces.
fn date_by_template(days: f64, template: &str, locale: &Locale) -> String {
    let day = days.floor();
    let (y, m, d) = date_from_days(day as i64);
    let words = locale.words;
    let month = (m as usize).saturating_sub(1).min(11);
    let weekday = ((day as i64 + 6).rem_euclid(7)) as usize;
    let seconds = ((days - day) * 86_400.0).round() as i64;
    let (h, min, s) = (seconds / 3600 % 24, seconds / 60 % 60, seconds % 60);
    let mut out = String::new();
    let mut rest = template;
    while let Some((before, after)) = rest.split_once('{') {
        out += before;
        let (part, after) = after.split_once('}').unwrap_or((after, ""));
        rest = after;
        out += &match part {
            "weekday" => words.weekdays[weekday].to_owned(),
            "wd" => words.short_weekdays[weekday].to_owned(),
            "month" => words.months_of[month].to_owned(),
            "alone" => words.months[month].to_owned(),
            "mon" => words.short_months[month].to_owned(),
            "d" => d.to_string(),
            "dd" => format!("{d:02}"),
            "m" => m.to_string(),
            "mm" => format!("{m:02}"),
            "y" => format!("{y:04}"),
            "yy" => format!("{:02}", y.rem_euclid(100)),
            "hh" => format!("{h:02}"),
            "h" => (if h % 12 == 0 { 12 } else { h % 12 }).to_string(),
            "h0" => (h % 12).to_string(),
            "min" => format!("{min:02}"),
            "s" => format!("{s:02}"),
            "ap" => words.day_periods[usize::from(h >= 12)].to_owned(),
            _ => String::new(),
        };
    }
    out + rest
}

fn date_text(days: f64, date: DateStyle, time: TimeStyle, locale: &Locale) -> String {
    let (date, time) = (date.template(locale), time.template(locale));
    let space = if date.is_empty() || time.is_empty() {
        ""
    } else {
        " "
    };
    date_by_template(days, &format!("{date}{space}{time}"), locale)
}

/// A length of time in days, written in the units chosen, or in those it
/// has, with the words of a language (B-043, NS-0373).
fn duration_text(
    days: f64,
    style: DurationStyle,
    units: Option<(DurationUnit, DurationUnit)>,
    words: &Words,
) -> String {
    let smallest = units.map_or(DurationUnit::Milliseconds, |(_, smallest)| smallest);
    let step = smallest.milliseconds();
    let total = ((days.abs() * 86_400_000.0 / step as f64).round() as i64).saturating_mul(step);
    let clock = style == DurationStyle::Clock;
    let (first, last) = units.unwrap_or(if clock {
        let whole = total % 1000 == 0;
        let last = if whole {
            DurationUnit::Seconds
        } else {
            DurationUnit::Milliseconds
        };
        (DurationUnit::Hours, last)
    } else {
        (DurationUnit::Weeks, DurationUnit::Milliseconds)
    });
    let mut rest = total;
    let mut out = String::new();
    for (unit, (short, forms)) in DurationUnit::ALL.into_iter().zip(words.units) {
        if unit < first || unit > last {
            continue;
        }
        let n = rest / unit.milliseconds();
        rest %= unit.milliseconds();
        if clock {
            out += &match unit {
                _ if out.is_empty() => n.to_string(),
                DurationUnit::Milliseconds => format!(".{n:03}"),
                DurationUnit::Weeks | DurationUnit::Days => format!(":{n}"),
                _ => format!(":{n:02}"),
            };
            continue;
        }
        // With no units chosen, those that are zero are left out, and a
        // duration of zero has seconds.
        let shown = n > 0 || units.is_some() || (total == 0 && unit == DurationUnit::Seconds);
        if !shown {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out += &if style == DurationStyle::Compact {
            format!("{n}{short}")
        } else {
            let form = (words.plural)(n.unsigned_abs()).min(forms.len() - 1);
            format!("{n} {}", forms[form])
        };
    }
    if days < 0.0 && total > 0 {
        out.insert(0, '-');
    }
    out
}

/// The tag of a custom pattern that shows a number in hundreds.
pub const HUNDREDS: &str = "[Hundreds]";

/// The tag of a custom pattern that shows a number in percent, without
/// the sign that `%` adds.
pub const PERCENT: &str = "[Percent]";

/// A number written by a custom pattern (TAB-29).
fn custom_number(n: f64, pattern: &str, locale: &Locale) -> (String, bool) {
    let sections: Vec<&str> = split_sections(pattern);
    // Conditions such as [>1000] pick a section; otherwise the second
    // section is for negatives and the third for zero.
    let mut chosen = None;
    for s in &sections {
        if let Some(rest) = s.strip_prefix('[')
            && let Some((cond, body)) = rest.split_once(']')
            && let Some(ok) = condition(cond, n)
        {
            if ok {
                chosen = Some((body, false));
                break;
            }
            continue;
        }
    }
    let (section, abs) = chosen.unwrap_or_else(|| {
        let plain: Vec<&str> = sections
            .iter()
            .copied()
            .filter(|s| !has_condition(s))
            .collect();
        match (plain.len(), n) {
            (0, _) => ("General", false),
            (3.., 0.0) => (plain[2], true),
            (2.., x) if x < 0.0 => (plain[1], true),
            _ => (plain[0], false),
        }
    });
    let red = section.contains("[Red]") || section.contains("[Vermelho]");
    let section = section.replace("[Red]", "").replace("[Vermelho]", "");
    let mut value = if abs { n.abs() } else { n };
    // The scales of Pages 15.4 that have no symbol of their own in the
    // pattern: hundreds, and percent without the sign (PXV-18).
    let mut section = section.as_str().to_owned();
    for (tag, by) in [(HUNDREDS, 0.01), (PERCENT, 100.0)] {
        if section.contains(tag) {
            section = section.replace(tag, "");
            value *= by;
        }
    }
    (number_by_pattern(value, &section, locale), red)
}

fn split_sections(pattern: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    for (i, c) in pattern.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => {
                out.push(&pattern[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&pattern[start..]);
    out
}

fn has_condition(section: &str) -> bool {
    section
        .strip_prefix('[')
        .and_then(|rest| rest.split_once(']'))
        .is_some_and(|(cond, _)| condition(cond, 0.0).is_some())
}

fn condition(cond: &str, n: f64) -> Option<bool> {
    let ops = [">=", "<=", "<>", ">", "<", "="];
    let op = ops.iter().find(|op| cond.starts_with(**op))?;
    let v: f64 = cond[op.len()..].trim().replace(',', ".").parse().ok()?;
    Some(match *op {
        ">=" => n >= v,
        "<=" => n <= v,
        "<>" => n != v,
        ">" => n > v,
        "<" => n < v,
        _ => n == v,
    })
}

fn number_by_pattern(n: f64, pattern: &str, locale: &Locale) -> String {
    if pattern.trim().eq_ignore_ascii_case("general") {
        return plain_number(n, None, false, locale);
    }
    // Literal text before and after the digits.
    let mut prefix = String::new();
    let mut suffix = String::new();
    let mut digits = String::new();
    let mut chars = pattern.chars().peekable();
    let mut seen_digits = false;
    let mut scientific_at = false;
    while let Some(c) = chars.next() {
        let lit = |s: &mut String, prefix: &mut String, suffix: &mut String, seen: bool| {
            if seen {
                suffix.push_str(s);
            } else {
                prefix.push_str(s);
            }
        };
        match c {
            '"' => {
                let mut s = String::new();
                for d in chars.by_ref() {
                    if d == '"' {
                        break;
                    }
                    s.push(d);
                }
                lit(&mut s, &mut prefix, &mut suffix, seen_digits);
            }
            '\\' => {
                let mut s = chars.next().map(String::from).unwrap_or_default();
                lit(&mut s, &mut prefix, &mut suffix, seen_digits);
            }
            '#' | '0' | '?' | ',' | '.' if !seen_digits || suffix.is_empty() => {
                seen_digits = true;
                digits.push(c);
            }
            // E+00 after the digits writes the number in scientific
            // notation (PXV-18).
            'E' if seen_digits
                && suffix.is_empty()
                && !scientific_at
                && matches!(chars.peek(), Some('+' | '-')) =>
            {
                chars.next();
                while chars.next_if(|d| matches!(d, '0' | '#')).is_some() {}
                scientific_at = true;
            }
            c => {
                let mut s = c.to_string();
                lit(&mut s, &mut prefix, &mut suffix, seen_digits);
            }
        }
    }
    if digits.is_empty() {
        return format!("{prefix}{suffix}");
    }
    let mut value = n;
    if prefix.contains('%') || suffix.contains('%') {
        value *= 100.0;
    }
    // Commas after the last digit scale by thousands (TAB-29).
    let trailing = digits.len() - digits.trim_end_matches(',').len();
    let digits = digits.trim_end_matches(',');
    value /= 1000f64.powi(trailing as i32);
    let (int_pat, frac_pat) = digits.split_once('.').unwrap_or((digits, ""));
    let decimals = frac_pat
        .chars()
        .filter(|c| matches!(c, '0' | '#' | '?'))
        .count();
    if scientific_at {
        let sign = if value < 0.0 { "-" } else { "" };
        let s = scientific(value.abs(), Some(decimals.min(15) as u8), locale);
        return format!("{prefix}{sign}{s}{suffix}");
    }
    let min_decimals = frac_pat.chars().filter(|c| *c == '0').count();
    let grouped = int_pat.contains(',');
    let min_int = int_pat.chars().filter(|c| *c == '0').count();
    let s = format!("{:.*}", decimals, value.abs());
    let (ip, fp) = s.split_once('.').unwrap_or((&s, ""));
    let mut fp = fp.to_owned();
    while fp.len() > min_decimals && fp.ends_with('0') {
        fp.pop();
    }
    // The zeros the pattern asks for, put at once: one at a time, a long
    // pattern from a file took quadratic time.
    let ip = ip.trim_start_matches('0');
    let ip = "0".repeat(min_int.saturating_sub(ip.len())) + ip;
    let mut out = digits_with_groups(&ip, grouped.then_some(locale.group));
    if !fp.is_empty() {
        out.push(locale.decimal);
        out.push_str(&fp);
    }
    let sign = if value < 0.0 && !out.chars().all(|c| c == '0' || c == locale.decimal) {
        "-"
    } else {
        ""
    };
    format!("{prefix}{sign}{out}{suffix}")
}

/// Whether a pattern of a date has its day, outside quoted text: a month
/// beside a day is declined in some languages.
fn has_day(pattern: &str) -> bool {
    let mut quoted = false;
    pattern.chars().any(|c| {
        if c == '\'' {
            quoted = !quoted;
        }
        !quoted && c == 'd'
    })
}

/// A date written by a custom pattern such as `dd/MM/yyyy HH:mm`
/// (TAB-30), with the months declined when `with_day`.
fn custom_date(days: f64, pattern: &str, locale: &Locale, with_day: bool) -> String {
    let day = days.floor();
    let (y, m, d) = date_from_days(day as i64);
    let seconds = ((days - day) * 86_400.0).round() as i64;
    let (h, mi, s) = (seconds / 3600 % 24, seconds / 60 % 60, seconds % 60);
    let words = locale.words;
    let weekday = ((day as i64 + 6).rem_euclid(7)) as usize;
    let month = (m as usize).saturating_sub(1).min(11);
    let mut out = String::new();
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let mut n = 1;
        while i + n < chars.len() && chars[i + n] == c {
            n += 1;
        }
        match c {
            'y' => {
                out += &if n <= 2 {
                    format!("{:02}", y % 100)
                } else {
                    format!("{y:04}")
                }
            }
            'M' => {
                out += &match n {
                    1 => m.to_string(),
                    2 => format!("{m:02}"),
                    3 => words.short_months[month].to_owned(),
                    // The month declined, or with its preposition, only
                    // beside a day: "18 ноября", but "ноябрь 2026".
                    _ if with_day => words.months_of[month].to_owned(),
                    _ => words.months[month].to_owned(),
                }
            }
            'd' => {
                out += &if n == 1 {
                    d.to_string()
                } else {
                    format!("{d:02}")
                }
            }
            'E' => {
                out += if n <= 3 {
                    words.short_weekdays[weekday]
                } else {
                    words.weekdays[weekday]
                }
            }
            'H' => {
                out += &if n == 1 {
                    h.to_string()
                } else {
                    format!("{h:02}")
                }
            }
            'h' => {
                let h12 = if h % 12 == 0 { 12 } else { h % 12 };
                out += &if n == 1 {
                    h12.to_string()
                } else {
                    format!("{h12:02}")
                }
            }
            'm' => {
                out += &if n == 1 {
                    mi.to_string()
                } else {
                    format!("{mi:02}")
                }
            }
            's' => {
                out += &if n == 1 {
                    s.to_string()
                } else {
                    format!("{s:02}")
                }
            }
            'a' => out += words.day_periods[usize::from(h >= 12)],
            '\'' => {
                let mut j = i + 1;
                while j < chars.len() && chars[j] != '\'' {
                    out.push(chars[j]);
                    j += 1;
                }
                i = j + 1;
                continue;
            }
            _ => {
                for _ in 0..n {
                    out.push(c);
                }
            }
        }
        i += n;
    }
    out
}

/// Whether a custom pattern writes dates: letters of dates outside
/// quotes and brackets. E+00 is the scientific notation of a number.
pub fn is_date_pattern(pattern: &str) -> bool {
    let mut quoted = false;
    let mut bracket = false;
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' | '"' => quoted = !quoted,
            'E' if matches!(chars.peek(), Some('+' | '-')) => {}
            '[' if !quoted => bracket = true,
            ']' if !quoted => bracket = false,
            'y' | 'd' | 'M' | 'H' | 'E' if !quoted && !bracket => return true,
            _ => {}
        }
    }
    false
}

impl Format {
    /// Whether the format writes numbers, so that typed numbers stay
    /// numbers.
    pub fn is_text(&self) -> bool {
        matches!(self, Self::Text)
    }

    /// A value written in this format.
    pub fn show(&self, value: &Value, locale: &Locale) -> Shown {
        let words = locale.words;
        let numeric = |text: String, red: bool| Shown {
            text,
            red,
            numeric: true,
            left_symbol: None,
        };
        let n = match value {
            Value::Empty => return Shown::default(),
            Value::Error(e) => {
                return Shown {
                    text: e.code().to_owned(),
                    ..Shown::default()
                };
            }
            Value::Text(t) => {
                let text = match self {
                    Self::Custom(c) if c.pattern.contains('@') => c.pattern.replace('@', t),
                    _ => t.clone(),
                };
                return Shown {
                    text,
                    ..Shown::default()
                };
            }
            Value::Bool(b) => {
                return Shown {
                    text: if *b {
                        words.true_word
                    } else {
                        words.false_word
                    }
                    .to_owned(),
                    ..Shown::default()
                };
            }
            Value::Number(n) => *n,
            Value::Date(d) => {
                return numeric(
                    match self {
                        Self::DateTime { date, time } => date_text(*d, *date, *time, locale),
                        Self::Custom(c) if is_date_pattern(&c.pattern) => {
                            custom_date(*d, &c.pattern, locale, has_day(&c.pattern))
                        }
                        _ => {
                            let time = if d.fract() == 0.0 {
                                TimeStyle::None
                            } else {
                                TimeStyle::Short
                            };
                            let date = if *d < 1.0 {
                                DateStyle::None
                            } else {
                                DateStyle::Short
                            };
                            date_text(*d, date, time, locale)
                        }
                    },
                    false,
                );
            }
            Value::Duration(d) => {
                return numeric(
                    match self {
                        Self::Duration { style, units } => duration_text(*d, *style, *units, words),
                        _ => duration_text(*d, DurationStyle::Compact, None, words),
                    },
                    false,
                );
            }
        };
        match self {
            Self::Automatic | Self::Text | Self::DateTime { .. } | Self::Duration { .. } => {
                let (text, red) = signed(
                    plain_number(n, None, false, locale),
                    n < 0.0,
                    Negative::Minus,
                );
                numeric(text, red)
            }
            Self::Number {
                decimals,
                thousands,
                negative,
            } => {
                let (text, red) = signed(
                    plain_number(n, *decimals, *thousands, locale),
                    n < 0.0 && round_nonzero(n, *decimals),
                    *negative,
                );
                numeric(text, red)
            }
            Self::Currency {
                symbol,
                decimals,
                thousands,
                negative,
                accounting,
            } => {
                let body = plain_number(n, *decimals, *thousands, locale);
                let neg = n < 0.0 && round_nonzero(n, *decimals);
                if *accounting {
                    let negative = match negative {
                        Negative::Minus | Negative::Parentheses => Negative::Parentheses,
                        Negative::Red | Negative::RedParentheses => Negative::RedParentheses,
                    };
                    let (text, red) = signed(body, neg, negative);
                    Shown {
                        text,
                        red,
                        numeric: true,
                        left_symbol: Some(symbol.clone()),
                    }
                } else {
                    let space = if words.currency_space { "\u{a0}" } else { "" };
                    let amount = if words.currency_after {
                        format!("{body}{space}{symbol}")
                    } else {
                        format!("{symbol}{space}{body}")
                    };
                    let (text, red) = signed(amount, neg, *negative);
                    numeric(text, red)
                }
            }
            Self::Percent {
                decimals,
                thousands,
                negative,
            } => {
                let p = n * 100.0;
                let (text, red) = signed(
                    plain_number(p, *decimals, *thousands, locale),
                    p < 0.0 && round_nonzero(p, *decimals),
                    *negative,
                );
                numeric(format!("{text}%"), red)
            }
            Self::Fraction { precision } => numeric(fraction(n, *precision), false),
            Self::Base {
                base,
                places,
                twos_complement,
            } => numeric(in_base(n, *base, *places, *twos_complement), false),
            Self::Scientific { decimals } => {
                let s = scientific(n.abs(), *decimals, locale);
                numeric(if n < 0.0 { format!("-{s}") } else { s }, false)
            }
            Self::Custom(c) => {
                if is_date_pattern(&c.pattern) {
                    return numeric(
                        custom_date(n, &c.pattern, locale, has_day(&c.pattern)),
                        false,
                    );
                }
                let (text, red) = custom_number(n, &c.pattern, locale);
                numeric(text, red)
            }
        }
    }
}

fn round_nonzero(n: f64, decimals: Option<u8>) -> bool {
    match decimals {
        Some(d) => (n.abs() * 10f64.powi(i32::from(d))).round() != 0.0,
        None => n != 0.0,
    }
}

/// What typed text becomes: the content of the cell and, for Automatic
/// cells, the format that it was typed in, as a percentage or an amount
/// of money keeps its look (TAB-18).
pub fn parse_input<T: crate::CellText>(
    text: &str,
    format: &Format,
    locale: &Locale,
) -> (Content<T>, Option<Format>) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return (Content::Empty, None);
    }
    if trimmed.starts_with('=') && trimmed.len() > 1 {
        return (Content::Formula(trimmed.to_owned()), None);
    }
    if format.is_text() {
        return (Content::Text(T::from_plain(text)), None);
    }
    // True and false in English, as formulas write them, in Portuguese,
    // as Desk read them before its other languages, and in the language
    // of the document (B-043).
    let upper = trimmed.to_uppercase();
    if matches!(upper.as_str(), "TRUE" | "VERDADEIRO") || upper == locale.words.true_word {
        return (Content::Bool(true), None);
    }
    if matches!(upper.as_str(), "FALSE" | "FALSO") || upper == locale.words.false_word {
        return (Content::Bool(false), None);
    }
    if let Some((n, typed)) = parse_number(trimmed, locale) {
        let new_format = match (format, typed) {
            (Format::Automatic, Some(f)) => Some(f),
            _ => None,
        };
        return (Content::Number(Num(n)), new_format);
    }
    if let Some(d) = parse_date(trimmed, locale) {
        let new_format = match format {
            Format::Automatic => Some(Format::DateTime {
                date: if d >= 1.0 {
                    DateStyle::Short
                } else {
                    DateStyle::None
                },
                time: if d.fract() != 0.0 || trimmed.contains(':') {
                    TimeStyle::Short
                } else {
                    TimeStyle::None
                },
            }),
            _ => None,
        };
        return (Content::Date(Num(d)), new_format);
    }
    (Content::Text(T::from_plain(text)), None)
}

/// A number typed with digits, + − ( ) / currency % . , E and e (TAB-18),
/// with the format it implies.
pub fn parse_number(text: &str, locale: &Locale) -> Option<(f64, Option<Format>)> {
    let mut s = text.trim().replace('\u{a0}', " ");
    let mut negative = false;
    if s.starts_with('(') && s.ends_with(')') {
        negative = true;
        s = s[1..s.len() - 1].trim().to_owned();
    }
    for minus in ['-', '−'] {
        if let Some(rest) = s.strip_prefix(minus) {
            negative = !negative;
            s = rest.trim().to_owned();
        }
    }
    if let Some(rest) = s.strip_prefix('+') {
        s = rest.trim().to_owned();
    }
    let mut format = None;
    if let Some(rest) = s.strip_suffix('%') {
        s = rest.trim().to_owned();
        format = Some(Format::Percent {
            decimals: None,
            thousands: false,
            negative: Negative::Minus,
        });
    }
    let symbols = [locale.currency.as_str(), "R$", "US$", "$", "€", "£", "¥"];
    // A symbol after the amount, as many languages write it: "12,50 €"
    // (B-043).
    for symbol in symbols {
        if let Some(rest) = s.strip_suffix(symbol)
            && rest.trim_end().ends_with(|c: char| c.is_ascii_digit())
        {
            s = rest.trim().to_owned();
            format = Some(Format::Currency {
                symbol: symbol.to_owned(),
                decimals: Some(2),
                thousands: true,
                negative: Negative::Minus,
                accounting: false,
            });
            break;
        }
    }
    for symbol in symbols {
        if format.is_some() {
            break;
        }
        if let Some(rest) = s.strip_prefix(symbol) {
            let rest = rest.trim().to_owned();
            match rest.strip_prefix(['-', '−']) {
                Some(r) => {
                    negative = !negative;
                    s = r.trim().to_owned();
                }
                None => s = rest,
            }
            format = Some(Format::Currency {
                symbol: symbol.to_owned(),
                decimals: Some(2),
                thousands: true,
                negative: Negative::Minus,
                accounting: false,
            });
            break;
        }
    }
    if s.is_empty() {
        return None;
    }
    // Fractions such as 1/2 or 1 1/2.
    if let Some((whole, frac)) = s.rsplit_once(' ').map_or(Some(("", s.as_str())), Some)
        && let Some((a, b)) = frac.split_once('/')
        && a.chars().all(|c| c.is_ascii_digit())
        && b.chars().all(|c| c.is_ascii_digit())
        && !a.is_empty()
        && !b.is_empty()
        && whole.chars().all(|c| c.is_ascii_digit())
        && format.is_none()
    {
        let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
        if b == 0.0 {
            return None;
        }
        // Without a whole part, 6/1 could be a date: dates win.
        if whole.is_empty() && parse_date(frac, locale).is_some() {
            return None;
        }
        let w: f64 = if whole.is_empty() {
            0.0
        } else {
            whole.parse().ok()?
        };
        let n = w + a / b;
        return Some((
            if negative { -n } else { n },
            Some(Format::Fraction {
                precision: FractionPrecision::UpTo(1),
            }),
        ));
    }
    // A date with dots, as 18.11.2026, is a date, not a number with
    // groups (B-043).
    if format.is_none() && s.matches('.').count() >= 2 && parse_date(&s, locale).is_some() {
        return None;
    }
    // Groups of three digits parted by a space, as many regions write
    // them, or by an apostrophe, as Switzerland does: "1 234,50".
    if s.contains([' ', '\u{202f}', '’', '\'']) {
        let mut parts = s.split([' ', '\u{202f}', '’', '\'']);
        let head = parts.next().unwrap_or_default();
        let grouped = !head.is_empty()
            && head.len() <= 3
            && head.chars().all(|c| c.is_ascii_digit())
            && parts.all(|p| {
                p.get(..3)
                    .is_some_and(|d| d.chars().all(|c| c.is_ascii_digit()))
                    && !p[3..].starts_with(|c: char| c.is_ascii_digit())
            });
        if !grouped {
            return None;
        }
        s.retain(|c| !matches!(c, ' ' | '\u{202f}' | '’' | '\''));
    }
    // Digits, with the separators of the locale or of plain numbers.
    let has_exp = s.contains(['e', 'E']);
    let normalized: String = if locale.decimal == ',' {
        if s.contains(',') || !s.contains('.') || s.matches('.').count() > 1 || grouped_by(&s, '.')
        {
            s.replace('.', "").replace(',', ".")
        } else {
            s.clone()
        }
    } else {
        s.replace(',', "")
    };
    if !normalized
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'))
        || !normalized
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || c == '.')
    {
        return None;
    }
    // 1E999 is past the largest number.
    let n: f64 = normalized.parse().ok().filter(|n: &f64| n.is_finite())?;
    if has_exp && format.is_none() {
        format = Some(Format::Scientific { decimals: Some(2) });
    }
    let n = if negative { -n } else { n };
    let n = match format {
        Some(Format::Percent { .. }) => n / 100.0,
        _ => n,
    };
    Some((n, format))
}

/// Whether text is digits in groups of three after its first group, as
/// 1.234.567 with dots.
fn grouped_by(s: &str, sep: char) -> bool {
    let parts: Vec<&str> = s.split(sep).collect();
    parts.len() > 1
        && parts[0].len() <= 3
        && parts[1..]
            .iter()
            .all(|p| p.len() == 3 && p.chars().all(|c| c.is_ascii_digit()))
}

/// The year it is now.
fn this_year() -> i32 {
    date_from_days(crate::now().floor() as i64).0
}

/// The day of a date typed with the name of its month, in the language of
/// the document or in English: `Apr 6, 1988`, `6 de abril de 1988`.
fn parse_named_date(text: &str, locale: &Locale) -> Option<f64> {
    let words = text.split([' ', ',', '.', '\u{a0}']);
    let words = words.filter(|w| !w.is_empty() && !matches!(*w, "de" | "do" | "del"));
    let words: Vec<&str> = words.take(4).collect();
    let [a, b, year] = words[..] else {
        return None;
    };
    let english = Locale::en_us();
    let is_month = |word: &str| {
        let word = word.to_lowercase();
        let words = [locale.words, english.words];
        let names = words.iter().flat_map(|w| [&w.months, &w.months_of]);
        names.into_iter().find_map(|months| {
            months.iter().position(|month| {
                let month = month.to_lowercase();
                month == word || (word.chars().count() >= 3 && month.starts_with(&word))
            })
        })
    };
    let (month, day) = is_month(a).map_or_else(|| Some((is_month(b)?, a)), |m| Some((m, b)))?;
    let digits = |s: &str, most: usize| {
        let all = !s.is_empty() && s.len() <= most && s.bytes().all(|c| c.is_ascii_digit());
        all.then(|| s.parse::<i32>().ok()).flatten()
    };
    let (day, year) = (
        digits(day, 2)?,
        digits(year, 4).filter(|_| year.len() == 4)?,
    );
    let days = days_from_date(year, month as i32 + 1, day);
    // A day past the end of the month is no date.
    (date_from_days(days).2 as i32 == day).then_some(days as f64)
}

/// A date or a time typed with slashes, hyphens or colons, or with the
/// name of the month, in days from 30 December 1899.
pub fn parse_date(text: &str, locale: &Locale) -> Option<f64> {
    if text.contains(char::is_alphabetic) {
        // The time is what follows the last space before its colon.
        let time = text.find(':').and_then(|i| text[..i].rfind(' '));
        let (date, time) = time.map_or((text, None), |i| (&text[..i], Some(&text[i + 1..])));
        if let Some(day) = parse_named_date(date, locale) {
            return match time {
                Some(time) => Some(day + parse_date(time, locale)?),
                None => Some(day),
            };
        }
    }
    let (date, time) = match text.split_once(' ') {
        Some((d, t)) if t.contains(':') => (Some(d), Some(t)),
        _ if text.contains(':') && !text.contains(['/', '-']) => (None, Some(text)),
        _ => (Some(text), None),
    };
    let mut days = 0.0;
    if let Some(d) = date {
        let parts: Vec<&str> = d.split(['/', '-', '.']).collect();
        if parts.len() < 2
            || parts.len() > 3
            || !parts
                .iter()
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        {
            return None;
        }
        let nums: Vec<i32> = parts.iter().map(|p| p.parse().unwrap_or(0)).collect();
        let (y, m, day) = if parts[0].len() == 4 {
            (nums[0], nums[1], *nums.get(2)?)
        } else {
            let (m, day) = if locale.day_first {
                (nums[1], nums[0])
            } else {
                (nums[0], nums[1])
            };
            let y = match nums.get(2) {
                Some(y) if parts[2].len() <= 2 => 2000 + y - if *y > 50 { 100 } else { 0 },
                Some(y) => *y,
                // A date without a year is of this year, as in Numbers.
                None => this_year(),
            };
            (y, m, day)
        };
        if !(1..=12).contains(&m) || day < 1 {
            return None;
        }
        let last = date_from_days(days_from_date(y, m + 1, 1) - 1).2 as i32;
        if day > last {
            return None;
        }
        days = days_from_date(y, m, day) as f64;
    }
    if let Some(t) = time {
        let (t, pm) = if let Some(r) = t.strip_suffix("PM").or_else(|| t.strip_suffix("pm")) {
            (r.trim(), Some(true))
        } else if let Some(r) = t.strip_suffix("AM").or_else(|| t.strip_suffix("am")) {
            (r.trim(), Some(false))
        } else {
            (t, None)
        };
        let parts: Vec<&str> = t.split(':').collect();
        if parts.len() < 2 || parts.len() > 3 {
            return None;
        }
        let mut h: i64 = parts[0].parse().ok()?;
        let m: i64 = parts[1].parse().ok()?;
        let s: i64 = parts.get(2).map_or(Some(0), |s| s.parse().ok())?;
        if let Some(pm) = pm {
            h = h % 12 + if pm { 12 } else { 0 };
        }
        if !(0..24).contains(&h) || !(0..60).contains(&m) || !(0..60).contains(&s) {
            return None;
        }
        days += (h * 3600 + m * 60 + s) as f64 / 86_400.0;
    }
    Some(days)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(f: &Format, v: Value) -> String {
        f.show(&v, &Locale::pt_br()).text
    }

    #[test]
    fn b208_the_locale_of_the_system_is_that_of_its_variables() {
        let locale = |set: &[(&str, &str)]| {
            Locale::of_variables(|name| {
                let found = set.iter().find(|(n, _)| *n == name);
                found.map(|(_, value)| (*value).to_owned())
            })
        };
        assert_eq!(locale(&[("LANG", "pt_BR.UTF-8")]), Locale::pt_br());
        assert_eq!(locale(&[]), Locale::en_us());
        // The settings give the formats a region apart from the language.
        let mixed = locale(&[("LANG", "en_US.UTF-8"), ("LC_NUMERIC", "pt_BR.UTF-8")]);
        assert_eq!(mixed, Locale::of("en", Some("BR")));
        // LC_ALL wins, and an empty variable is not set.
        let all = [
            ("LC_ALL", "pt_BR"),
            ("LC_NUMERIC", "de_DE"),
            ("LANG", "fr_FR"),
        ];
        assert_eq!(locale(&all), Locale::pt_br());
        assert_eq!(
            locale(&[("LC_ALL", ""), ("LANG", "pt_BR")]),
            Locale::pt_br()
        );
    }

    #[test]
    fn a_date_typed_without_a_year_is_of_this_year() {
        let pt = Locale::pt_br();
        let typed = parse_date("15/03", &pt).unwrap();
        let (year, month, day) = date_from_days(typed as i64);
        assert_eq!((year, month, day), (this_year(), 3, 15));
        assert!(this_year() >= 2026);
        let full = parse_date("15/03/2001", &pt).unwrap();
        assert_eq!(date_from_days(full as i64), (2001, 3, 15));
    }

    #[test]
    fn pxv_09_the_language_gives_the_words_and_the_region_the_numbers() {
        let money = Format::Currency {
            symbol: "R$".into(),
            decimals: Some(2),
            thousands: true,
            negative: Negative::Minus,
            accounting: false,
        };
        let long = Format::DateTime {
            date: DateStyle::Long,
            time: TimeStyle::None,
        };
        let short = Format::DateTime {
            date: DateStyle::Short,
            time: TimeStyle::None,
        };
        // 18 November 2026.
        let day = Value::Date(46_344.0);
        // English words with the numbers of Brazil.
        let en_br = Locale::from_tag("en-BR");
        assert_eq!(en_br.currency, "R$");
        assert_eq!(
            money.show(&Value::Number(1234.5), &en_br).text,
            "R$1.234,50"
        );
        assert_eq!(long.show(&day, &en_br).text, "November 18, 2026");
        assert_eq!(short.show(&day, &en_br).text, "18/11/2026");
        // Portuguese words with the numbers of the United States.
        let pt_us = Locale::from_tag("pt-US");
        assert_eq!(
            money.show(&Value::Number(1234.5), &pt_us).text,
            "R$\u{a0}1,234.50"
        );
        assert_eq!(long.show(&day, &pt_us).text, "18 de novembro de 2026");
        assert_eq!(short.show(&day, &pt_us).text, "11/18/2026");
        // A region of its own separator of dates, and one from the system.
        assert_eq!(
            short.show(&day, &Locale::from_tag("en-DE")).text,
            "18.11.2026"
        );
        assert_eq!(Locale::from_tag("pt_PT.UTF-8").currency, "€");
        // No region takes the one of the language.
        assert_eq!(Locale::from_tag("pt"), Locale::pt_br());
        assert_eq!(Locale::from_tag("und"), Locale::en_us());
        // The date fields of the text, in patterns of Unicode.
        assert_eq!(
            Locale::pt_br().date(46_344.5, "EEEE, d MMMM y"),
            "quarta-feira, 18 novembro 2026"
        );
        assert_eq!(
            Locale::en_us().date(46_344.5, "d/M/yy HH:mm"),
            "18/11/26 12:00"
        );
    }

    #[test]
    fn b_043_each_language_writes_dates_durations_and_money_in_its_words() {
        let long = Format::DateTime {
            date: DateStyle::Long,
            time: TimeStyle::None,
        };
        let short = Format::DateTime {
            date: DateStyle::Short,
            time: TimeStyle::None,
        };
        let day = Value::Date(46_344.0);
        let shown = |format: &Format, value: &Value, tag: &str| {
            format.show(value, &Locale::from_tag(tag)).text
        };
        assert_eq!(shown(&long, &day, "de-DE"), "18. November 2026");
        // The month of a date with a day is declined.
        assert_eq!(shown(&long, &day, "ru-RU"), "18 ноября 2026 г.");
        assert_eq!(shown(&long, &day, "hu-HU"), "2026. november 18.");
        assert_eq!(shown(&short, &day, "hu-HU"), "2026.11.18");
        assert_eq!(shown(&short, &day, "sv-SE"), "2026-11-18");
        assert_eq!(shown(&long, &day, "sr@latin"), "18. novembar 2026.");
        assert_eq!(shown(&long, &day, "sr-Latn-RS"), "18. novembar 2026.");
        assert_eq!(shown(&long, &day, "sr-RS"), "18. новембар 2026.");
        // A length of time in the plural forms of the language.
        let words = Format::Duration {
            style: DurationStyle::Full,
            units: None,
        };
        let days = |n: f64| Value::Duration(n);
        assert_eq!(shown(&words, &days(2.0), "pl"), "2 dni");
        assert_eq!(shown(&words, &days(22.0 / 24.0), "pl"), "22 godziny");
        assert_eq!(shown(&words, &days(5.0 / 24.0), "pl"), "5 godzin");
        assert_eq!(shown(&words, &days(1.0 / 24.0), "ru"), "1 час");
        assert_eq!(shown(&words, &days(3.0 / 24.0), "ru"), "3 часа");
        assert_eq!(shown(&words, &days(20.0 / 1440.0), "ro"), "20 de minute");
        // The currency symbol after the amount, and true and false.
        let money = Format::Currency {
            symbol: "€".into(),
            decimals: Some(2),
            thousands: true,
            negative: Negative::Minus,
            accounting: false,
        };
        assert_eq!(
            shown(&money, &Value::Number(1234.5), "de-DE"),
            "1.234,50\u{a0}€"
        );
        assert_eq!(shown(&Format::Automatic, &Value::Bool(true), "fr"), "VRAI");
        let read = |text: &str, tag: &str| {
            parse_input::<String>(text, &Format::Automatic, &Locale::from_tag(tag)).0
        };
        assert_eq!(read("wahr", "de"), Content::Bool(true));
        assert_eq!(read("FALSE", "de"), Content::Bool(false));
        // Another language's words stay text, but Portuguese ones are read
        // everywhere, as before.
        assert!(matches!(read("wahr", "fr"), Content::Text(_)));
        assert_eq!(read("Verdadeiro", "en"), Content::Bool(true));
        // A date with dots stays a date when it is typed again.
        let ru = Locale::from_tag("ru-RU");
        let shown_day = short.show(&day, &ru).text;
        assert_eq!(shown_day, "18.11.2026");
        assert_eq!(read(&shown_day, "ru-RU"), Content::Date(Num(46_344.0)));
        assert_eq!(read("2026.11.18", "hu-HU"), Content::Date(Num(46_344.0)));
        assert_eq!(
            read("1.234.567", "de-DE"),
            Content::Number(Num(1_234_567.0))
        );
        // Numbers and amounts typed as they are shown.
        assert_eq!(read("1\u{a0}234,50", "pl-PL"), Content::Number(Num(1234.5)));
        assert_eq!(read("1 234,50", "pl-PL"), Content::Number(Num(1234.5)));
        assert_eq!(read("1’234.50", "de-CH"), Content::Number(Num(1234.5)));
        assert!(matches!(read("12 34", "pl-PL"), Content::Text(_)));
        let typed =
            parse_input::<String>("12,50 €", &Format::Automatic, &Locale::from_tag("de-DE"));
        assert_eq!(typed.0, Content::Number(Num(12.5)));
        assert!(matches!(typed.1, Some(Format::Currency { .. })));
        let shown_money = money
            .show(&Value::Number(-1234.5), &Locale::from_tag("fr-FR"))
            .text;
        assert_eq!(read(&shown_money, "fr-FR"), Content::Number(Num(-1234.5)));
        // A month without a day stands alone.
        assert_eq!(
            Locale::from_tag("ru").date(46_344.0, "MMMM y"),
            "ноябрь 2026"
        );
        assert_eq!(Locale::from_tag("ru").date(46_344.0, "d MMMM"), "18 ноября");
        assert_eq!(
            Locale::from_tag("ca").date(46_344.0, "MMMM 'de' y"),
            "novembre de 2026"
        );
    }

    #[test]
    fn tab_28_formats_write_values() {
        let pt = Locale::pt_br();
        let n = Format::Number {
            decimals: Some(2),
            thousands: true,
            negative: Negative::Parentheses,
        };
        assert_eq!(show(&n, Value::Number(-1234.5)), "(1.234,50)");
        let c = Format::Currency {
            symbol: "R$".into(),
            decimals: Some(2),
            thousands: true,
            negative: Negative::Minus,
            accounting: false,
        };
        assert_eq!(show(&c, Value::Number(1234.5)), "R$\u{a0}1.234,50");
        let p = Format::Percent {
            decimals: Some(0),
            thousands: false,
            negative: Negative::Minus,
        };
        assert_eq!(show(&p, Value::Number(3.0)), "300%");
        let d = Format::DateTime {
            date: DateStyle::Long,
            time: TimeStyle::None,
        };
        assert_eq!(show(&d, Value::Date(39_819.0)), "6 de janeiro de 2009");
        let full = Format::DateTime {
            date: DateStyle::Full,
            time: TimeStyle::Short,
        };
        assert_eq!(
            Format::show(&full, &Value::Date(39_819.562_5), &Locale::en_us()).text,
            "Tuesday, January 6, 2009 13:30"
        );
        assert_eq!(
            show(
                &Format::Duration {
                    style: DurationStyle::Compact,
                    units: None,
                },
                Value::Duration(1.5)
            ),
            "1d 12h"
        );
        assert_eq!(
            show(
                &Format::Duration {
                    style: DurationStyle::Clock,
                    units: None,
                },
                Value::Duration(1.5)
            ),
            "36:00:00"
        );
        assert_eq!(
            show(
                &Format::Fraction {
                    precision: FractionPrecision::UpTo(1)
                },
                Value::Number(1.5)
            ),
            "1 1/2"
        );
        assert_eq!(
            show(
                &Format::Fraction {
                    precision: FractionPrecision::Exactly(8)
                },
                Value::Number(0.3)
            ),
            "2/8"
        );
        assert_eq!(
            show(
                &Format::Base {
                    base: 2,
                    places: 8,
                    twos_complement: false
                },
                Value::Number(5.0)
            ),
            "00000101"
        );
        assert_eq!(
            show(
                &Format::Base {
                    base: 16,
                    places: 1,
                    twos_complement: true
                },
                Value::Number(-1.0)
            ),
            "FFFFFFFF"
        );
        assert_eq!(
            show(
                &Format::Scientific { decimals: Some(2) },
                Value::Number(12345.0)
            ),
            "1,23E+04"
        );
        assert_eq!(show(&Format::Automatic, Value::Number(0.1 + 0.2)), "0,3");
        assert!(n.show(&Value::Number(-1.0), &pt).numeric);
    }

    /// AC-2 and AC-3 of docs/specs/B-122-cell-formats.md (NS-0362, NS-0363,
    /// NS-0365, NS-0370).
    #[test]
    fn t084_the_decimals_are_automatic_or_as_many_as_asked() {
        let us = Locale::en_us();
        let number = |decimals, negative| Format::Number {
            decimals,
            thousands: true,
            negative,
        };
        let shown = |format: &Format, n: f64| {
            let shown = format.show(&Value::Number(n), &us);
            (shown.text, shown.red)
        };
        assert_eq!(shown(&number(None, Negative::Minus), -1234.5).0, "-1,234.5");
        assert_eq!(
            shown(&number(Some(1), Negative::Red), -100.0),
            ("100.0".to_owned(), true)
        );
        assert_eq!(
            shown(&number(Some(0), Negative::RedParentheses), -100.0),
            ("(100)".to_owned(), true)
        );
        // The digits past those that a number has are zeros.
        let many = shown(&number(Some(30), Negative::Minus), 0.1).0;
        assert_eq!(many, format!("0.1{}", "0".repeat(29)));
        assert_eq!(
            shown(&number(Some(2), Negative::Minus), 123_456_789_012_345_680.0).0,
            "123,456,789,012,345,680.00"
        );
        let money = |decimals, accounting| Format::Currency {
            symbol: "$".into(),
            decimals,
            thousands: true,
            negative: Negative::Minus,
            accounting,
        };
        assert_eq!(shown(&money(None, false), 1234.5).0, "$1,234.5");
        let accounted = money(Some(2), true).show(&Value::Number(-1234.5), &us);
        assert_eq!(accounted.text, "(1,234.50)");
        assert_eq!(accounted.left_symbol.as_deref(), Some("$"));
        let scientific = |decimals| Format::Scientific { decimals };
        assert_eq!(shown(&scientific(None), 12_340.0).0, "1.234E+04");
        assert_eq!(shown(&scientific(None), 20_000.0).0, "2E+04");
        assert_eq!(shown(&scientific(Some(3)), 20_000.0).0, "2.000E+04");
    }

    /// AC-6 (NS-0369): only the bases of computers have two's complement.
    #[test]
    fn t085_two_s_complement_is_of_bases_2_8_and_16() {
        let shown = |base, twos_complement| {
            let format = Format::Base {
                base,
                places: 4,
                twos_complement,
            };
            show(&format, Value::Number(-2.0))
        };
        assert_eq!(shown(8, true), "37777777776");
        assert_eq!(shown(10, true), "-0002");
        assert_eq!(shown(36, false), "-0002");
    }

    /// AC-7 (NS-0372).
    #[test]
    fn t084_a_date_has_21_forms_and_a_time_five() {
        let day = Value::Date(39_818.5 + 0.297_326_388_9);
        let forms = |tag: &str| -> Vec<String> {
            let locale = Locale::from_tag(tag);
            DateStyle::FORMS
                .iter()
                .map(|date| {
                    let time = TimeStyle::None;
                    Format::DateTime { date: *date, time }
                        .show(&day, &locale)
                        .text
                })
                .collect()
        };
        assert_eq!(
            forms("en-US"),
            [
                "Monday, January 5, 2009",
                "Mon, Jan 5, 2009",
                "January 5, 2009",
                "Jan 5, 2009",
                "January 5",
                "Jan 5",
                "Mon, Jan 5",
                "January 2009",
                "Jan 2009",
                "January",
                "Monday",
                "2009",
                "1/5/2009",
                "01/05/2009",
                "1/5/09",
                "01/05/09",
                "1/5",
                "01/05",
                "1/2009",
                "01/2009",
                "2009-01-05",
            ]
        );
        let pt = forms("pt-BR");
        assert_eq!(pt[1], "seg., 5 de jan. de 2009");
        assert_eq!(pt[4], "5 de janeiro");
        assert_eq!(pt[7], "janeiro de 2009");
        assert_eq!(pt[15], "05/01/09");
        assert_eq!(forms("ja-JP")[6], "1月5日(月)");
        assert_eq!(forms("hu-HU")[16], "1.5");
        let times = |tag: &str| -> Vec<String> {
            let locale = Locale::from_tag(tag);
            TimeStyle::FORMS
                .iter()
                .map(|time| {
                    let date = DateStyle::None;
                    Format::DateTime { date, time: *time }
                        .show(&day, &locale)
                        .text
                })
                .collect()
        };
        assert_eq!(
            times("en-US"),
            ["7 PM", "7:08 PM", "7:08:09 PM", "19:08", "19:08:09"]
        );
        assert_eq!(times("ko-KR")[..3], ["오후 7", "오후 7:08", "오후 7:08:09"]);
        assert_eq!(times("fi-FI")[2], "7.08.09 ip.");
        for words in crate::WORDS {
            for text in forms(words.code).into_iter().chain(times(words.code)) {
                assert!(!text.is_empty() && !text.contains(['{', '}']), "{text}");
            }
        }
    }

    /// AC-8 (NS-0373, NS-0374).
    #[test]
    fn t084_a_duration_shows_the_units_it_has_or_those_chosen() {
        use DurationUnit::*;
        let us = Locale::en_us();
        let shown = |style, units, milliseconds: f64| {
            Format::Duration { style, units }
                .show(&Value::Duration(milliseconds / 86_400_000.0), &us)
                .text
        };
        let hour = 3_600_000.0;
        let (short, full, clock) = (
            DurationStyle::Compact,
            DurationStyle::Full,
            DurationStyle::Clock,
        );
        assert_eq!(shown(short, None, 1.5 * hour), "1h 30m");
        assert_eq!(shown(full, None, 1.5 * hour), "1 hour 30 minutes");
        assert_eq!(shown(short, None, 1_250.0), "1s 250ms");
        assert_eq!(shown(clock, None, hour + 1_250.0), "1:00:01.250");
        assert_eq!(shown(short, None, 0.0), "0s");
        assert_eq!(shown(full, None, 0.0), "0 seconds");
        // The units chosen show also when they are zero, and the largest
        // has what the units above it would.
        assert_eq!(shown(short, Some((Hours, Minutes)), 0.0), "0h 0m");
        assert_eq!(shown(short, Some((Hours, Minutes)), 50.0 * hour), "50h 0m");
        assert_eq!(
            shown(clock, Some((Weeks, Milliseconds)), 200.0 * hour + 5_007.0),
            "1:1:08:00:05.007"
        );
        assert_eq!(shown(clock, Some((Minutes, Seconds)), hour), "60:00");
        // The smallest unit is rounded, as decimals are.
        assert_eq!(shown(short, Some((Hours, Hours)), 1.6 * hour), "2h");
        assert_eq!(shown(short, Some((Hours, Hours)), -1.6 * hour), "-2h");
        assert_eq!(shown(short, Some((Hours, Hours)), -0.1 * hour), "0h");
        let old = r#"{"Duration":{"style":"Clock"}}"#;
        let old: Format = serde_json::from_str(old).expect("a format of an older Desk");
        assert_eq!(
            old,
            Format::Duration {
                style: DurationStyle::Clock,
                units: None
            }
        );
    }

    #[test]
    fn a_long_pattern_of_zeros_is_shown_in_linear_time() {
        let zeros = Format::Custom(CustomFormat {
            name: "Zeros".into(),
            pattern: "0".repeat(200_000).into(),
        });
        let text = show(&zeros, Value::Number(12.0));
        assert_eq!(text.len(), 200_000);
        assert!(text.ends_with("012"));
    }

    #[test]
    fn tab_29_tab_30_custom_formats() {
        let kg = Format::Custom(CustomFormat {
            name: "Quilos".into(),
            pattern: "#,##0.0 \"kg\";[Red]-#,##0.0 \"kg\";\"zero\"".into(),
        });
        assert_eq!(show(&kg, Value::Number(1234.56)), "1.234,6 kg");
        let neg = kg.show(&Value::Number(-2.0), &Locale::pt_br());
        assert_eq!((neg.text.as_str(), neg.red), ("-2,0 kg", true));
        assert_eq!(show(&kg, Value::Number(0.0)), "zero");
        let thousands = Format::Custom(CustomFormat {
            name: "Milhares".into(),
            pattern: "#,##0, \"mil\"".into(),
        });
        assert_eq!(show(&thousands, Value::Number(1_500_000.0)), "1.500 mil");
        // The scales of the pieces of Pages 15.4 (PXV-18).
        let scaled = |pattern: &str, n: f64| {
            let format = Format::Custom(CustomFormat {
                name: "Escala".into(),
                pattern: pattern.into(),
            });
            show(&format, Value::Number(n))
        };
        assert_eq!(scaled("#,##0.##,\"K\" \"kg\"", 1234.5), "1,23K kg");
        assert_eq!(scaled("#,##0.##,\"K\" \"kg\"", 0.25), "0K kg");
        assert_eq!(scaled("#,##0,,\"M\"", 25_000_000.0), "25M");
        assert_eq!(scaled("#,##0[Hundreds]\"C\"", 1234.0), "12C");
        assert_eq!(scaled("#,##0.0[Percent]", 0.25), "25,0");
        assert_eq!(scaled("#,##0.0%", 0.25), "25,0%");
        assert_eq!(scaled("#,##0.00E+00", 12345.0), "1,23E+04");
        assert_eq!(scaled("0.0E+00 \"m\"", -0.00012), "-1,2E-04 m");
        let cond = Format::Custom(CustomFormat {
            name: "Grande".into(),
            pattern: "[>1000]\"muito\";0".into(),
        });
        assert_eq!(show(&cond, Value::Number(2000.0)), "muito");
        assert_eq!(show(&cond, Value::Number(20.0)), "20");
        let date = Format::Custom(CustomFormat {
            name: "Dia".into(),
            pattern: "EEEE, d 'de' MMMM".into(),
        });
        assert_eq!(
            show(&date, Value::Date(39_819.0)),
            "terça-feira, 6 de janeiro"
        );
    }

    #[test]
    fn tab_18_typed_text_becomes_values() {
        let pt = Locale::pt_br();
        let en = Locale::en_us();
        let read = |t: &str, l: &Locale| parse_input::<String>(t, &Format::Automatic, l);
        assert_eq!(read("1.234,5", &pt).0, Content::Number(Num(1234.5)));
        assert_eq!(read("1,234.5", &en).0, Content::Number(Num(1234.5)));
        assert_eq!(read("(12)", &en).0, Content::Number(Num(-12.0)));
        assert_eq!(read("3%", &pt).0, Content::Number(Num(0.03)));
        assert!(matches!(read("3%", &pt).1, Some(Format::Percent { .. })));
        assert_eq!(read("R$ 10,50", &pt).0, Content::Number(Num(10.5)));
        assert!(matches!(
            read("R$ 10,50", &pt).1,
            Some(Format::Currency { .. })
        ));
        assert_eq!(read("1E3", &en).0, Content::Number(Num(1000.0)));
        assert_eq!(read("06/01/2009", &pt).0, Content::Date(Num(39_819.0)));
        assert_eq!(read("1/6/2009", &en).0, Content::Date(Num(39_819.0)));
        assert_eq!(read("2009-01-06", &en).0, Content::Date(Num(39_819.0)));
        assert_eq!(read("1 1/2", &en).0, Content::Number(Num(1.5)));
        assert_eq!(read("=A1+1", &en).0, Content::Formula("=A1+1".into()));
        assert_eq!(read("Verdadeiro", &pt).0, Content::Bool(true));
        assert_eq!(read("abc", &en).0, Content::Text("abc".into()));
        let as_text = parse_input::<String>("12", &Format::Text, &en).0;
        assert_eq!(as_text, Content::Text("12".into()));
    }
}
