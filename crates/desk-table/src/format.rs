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

/// How a date is written.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum DateStyle {
    /// Not written.
    None,
    /// 06/01/2009.
    #[default]
    Short,
    /// 6 de jan. de 2009.
    Medium,
    /// 6 de janeiro de 2009.
    Long,
    /// terça-feira, 6 de janeiro de 2009.
    Full,
    /// 2009-01-06.
    Iso,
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
}

/// How a duration is written.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum DurationStyle {
    /// 1sem 2d 3h 4min 5s, with the units that are not zero.
    #[default]
    Compact,
    /// 1 semana 2 dias 3 horas.
    Full,
    /// 51:04:05, as hours, minutes and seconds.
    Clock,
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
        /// The decimal places.
        decimals: u8,
        /// Whether thousands are separated.
        thousands: bool,
        /// How negatives are written.
        negative: Negative,
        /// Whether the symbol sits at the left edge of the cell, as in
        /// accounting.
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
        /// Whether negatives are written as two's complement.
        twos_complement: bool,
    },
    /// Scientific notation: 1.23E+04.
    Scientific {
        /// The decimal places.
        decimals: u8,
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
}

/// The regions Desk knows, by code (PXV-09, B-043, T149): those of ISO
/// 3166 where somebody lives, Kosovo, and one for Esperanto. How each writes
/// its numbers, short dates and money follows the Unicode CLDR.
#[rustfmt::skip]
pub const REGIONS: &[Place] = &[
    Place { code: "001", name: "Esperanto speakers", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: false, year_first: true, separator: '-', currency: "€" },
    Place { code: "AD", name: "Andorra", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "AE", name: "United Arab Emirates", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "د.إ." },
    Place { code: "AF", name: "Afghanistan", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '/', currency: "؋" },
    Place { code: "AG", name: "Antigua and Barbuda", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "AI", name: "Anguilla", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "AL", name: "Albania", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "Lekë" },
    Place { code: "AM", name: "Armenia", continent: Continent::Asia, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "֏" },
    Place { code: "AO", name: "Angola", continent: Continent::Africa, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "Kz" },
    Place { code: "AR", name: "Argentina", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "AS", name: "American Samoa", continent: Continent::Oceania, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "$" },
    Place { code: "AT", name: "Austria", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "€" },
    Place { code: "AU", name: "Australia", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "AW", name: "Aruba", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '-', currency: "Afl." },
    Place { code: "AX", name: "Åland Islands", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "€" },
    Place { code: "AZ", name: "Azerbaijan", continent: Continent::Asia, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "₼" },
    Place { code: "BA", name: "Bosnia and Herzegovina", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "KM" },
    Place { code: "BB", name: "Barbados", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "BD", name: "Bangladesh", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "৳" },
    Place { code: "BE", name: "Belgium", continent: Continent::Europe, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "BF", name: "Burkina Faso", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "F CFA" },
    Place { code: "BG", name: "Bulgaria", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "€" },
    Place { code: "BH", name: "Bahrain", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "د.ب." },
    Place { code: "BI", name: "Burundi", continent: Continent::Africa, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "FBu" },
    Place { code: "BJ", name: "Benin", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "F CFA" },
    Place { code: "BL", name: "Saint Barthélemy", continent: Continent::Americas, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "BM", name: "Bermuda", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "BN", name: "Brunei Darussalam", continent: Continent::Asia, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "BO", name: "Bolivia", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "Bs" },
    Place { code: "BQ", name: "Bonaire, Sint Eustatius and Saba", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '-', currency: "$" },
    Place { code: "BR", name: "Brazil", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "R$" },
    Place { code: "BS", name: "Bahamas", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "BT", name: "Bhutan", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '-', currency: "Nu." },
    Place { code: "BW", name: "Botswana", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "P" },
    Place { code: "BY", name: "Belarus", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "Br" },
    Place { code: "BZ", name: "Belize", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "CA", name: "Canada", continent: Continent::Americas, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "$" },
    Place { code: "CC", name: "Cocos (Keeling) Islands", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "CD", name: "Congo, The Democratic Republic of the", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "FC" },
    Place { code: "CF", name: "Central African Republic", continent: Continent::Africa, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "FCFA" },
    Place { code: "CG", name: "Congo", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "FCFA" },
    Place { code: "CH", name: "Switzerland", continent: Continent::Europe, decimal: '.', group: '’', day_first: true, year_first: false, separator: '.', currency: "CHF" },
    Place { code: "CI", name: "Côte d'Ivoire", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "F CFA" },
    Place { code: "CK", name: "Cook Islands", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "CL", name: "Chile", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '-', currency: "$" },
    Place { code: "CM", name: "Cameroon", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "FCFA" },
    Place { code: "CN", name: "China", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '/', currency: "¥" },
    Place { code: "CO", name: "Colombia", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "CR", name: "Costa Rica", continent: Continent::Americas, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "₡" },
    Place { code: "CU", name: "Cuba", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "CV", name: "Cabo Verde", continent: Continent::Africa, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "CVE" },
    Place { code: "CW", name: "Curaçao", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '-', currency: "Cg" },
    Place { code: "CX", name: "Christmas Island", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "CY", name: "Cyprus", continent: Continent::Asia, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "CZ", name: "Czechia", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "Kč" },
    Place { code: "DE", name: "Germany", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "€" },
    Place { code: "DJ", name: "Djibouti", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "Fdj" },
    Place { code: "DK", name: "Denmark", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "kr." },
    Place { code: "DM", name: "Dominica", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "DO", name: "Dominican Republic", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "DZ", name: "Algeria", continent: Continent::Africa, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "د.ج." },
    Place { code: "EC", name: "Ecuador", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "EE", name: "Estonia", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "€" },
    Place { code: "EG", name: "Egypt", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "E£" },
    Place { code: "EH", name: "Western Sahara", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "د.م." },
    Place { code: "ER", name: "Eritrea", continent: Continent::Africa, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "Nfk" },
    Place { code: "ES", name: "Spain", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "ET", name: "Ethiopia", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "ብር" },
    Place { code: "FI", name: "Finland", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "€" },
    Place { code: "FJ", name: "Fiji", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "FK", name: "Falkland Islands (Malvinas)", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "£" },
    Place { code: "FM", name: "Micronesia, Federated States of", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "FO", name: "Faroe Islands", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "kr" },
    Place { code: "FR", name: "France", continent: Continent::Europe, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "GA", name: "Gabon", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "FCFA" },
    Place { code: "GB", name: "United Kingdom", continent: Continent::Europe, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "£" },
    Place { code: "GD", name: "Grenada", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "GE", name: "Georgia", continent: Continent::Asia, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "₾" },
    Place { code: "GF", name: "French Guiana", continent: Continent::Americas, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "GG", name: "Guernsey", continent: Continent::Europe, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "£" },
    Place { code: "GH", name: "Ghana", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "GH₵" },
    Place { code: "GI", name: "Gibraltar", continent: Continent::Europe, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "£" },
    Place { code: "GL", name: "Greenland", continent: Continent::Americas, decimal: ',', group: '.', day_first: false, year_first: true, separator: '-', currency: "kr" },
    Place { code: "GM", name: "Gambia", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "D" },
    Place { code: "GN", name: "Guinea", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "FG" },
    Place { code: "GP", name: "Guadeloupe", continent: Continent::Americas, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "GQ", name: "Equatorial Guinea", continent: Continent::Africa, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "FCFA" },
    Place { code: "GR", name: "Greece", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "GT", name: "Guatemala", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "Q" },
    Place { code: "GU", name: "Guam", continent: Continent::Oceania, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "$" },
    Place { code: "GW", name: "Guinea-Bissau", continent: Continent::Africa, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "F CFA" },
    Place { code: "GY", name: "Guyana", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "HK", name: "Hong Kong", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "HN", name: "Honduras", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "L" },
    Place { code: "HR", name: "Croatia", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "€" },
    Place { code: "HT", name: "Haiti", continent: Continent::Americas, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "G" },
    Place { code: "HU", name: "Hungary", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: false, year_first: true, separator: '.', currency: "Ft" },
    Place { code: "ID", name: "Indonesia", continent: Continent::Asia, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "Rp" },
    Place { code: "IE", name: "Ireland", continent: Continent::Europe, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "IL", name: "Israel", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '.', currency: "₪" },
    Place { code: "IM", name: "Isle of Man", continent: Continent::Europe, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "£" },
    Place { code: "IN", name: "India", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "₹" },
    Place { code: "IO", name: "British Indian Ocean Territory", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "IQ", name: "Iraq", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "د.ع." },
    Place { code: "IR", name: "Iran", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '/', currency: "ریال" },
    Place { code: "IS", name: "Iceland", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "kr." },
    Place { code: "IT", name: "Italy", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "JE", name: "Jersey", continent: Continent::Europe, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "£" },
    Place { code: "JM", name: "Jamaica", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "JO", name: "Jordan", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "د.أ." },
    Place { code: "JP", name: "Japan", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '/', currency: "¥" },
    Place { code: "KE", name: "Kenya", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "Ksh" },
    Place { code: "KG", name: "Kyrgyzstan", continent: Continent::Asia, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "⃀" },
    Place { code: "KH", name: "Cambodia", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "៛" },
    Place { code: "KI", name: "Kiribati", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "KM", name: "Comoros", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "CF" },
    Place { code: "KN", name: "Saint Kitts and Nevis", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "KP", name: "North Korea", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '.', currency: "₩" },
    Place { code: "KR", name: "South Korea", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '.', currency: "₩" },
    Place { code: "KW", name: "Kuwait", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "د.ك." },
    Place { code: "KY", name: "Cayman Islands", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "KZ", name: "Kazakhstan", continent: Continent::Asia, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "₸" },
    Place { code: "LA", name: "Laos", continent: Continent::Asia, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "₭" },
    Place { code: "LB", name: "Lebanon", continent: Continent::Asia, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "L£" },
    Place { code: "LC", name: "Saint Lucia", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "LI", name: "Liechtenstein", continent: Continent::Europe, decimal: '.', group: '’', day_first: true, year_first: false, separator: '.', currency: "Fr." },
    Place { code: "LK", name: "Sri Lanka", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '-', currency: "රු." },
    Place { code: "LR", name: "Liberia", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "LS", name: "Lesotho", continent: Continent::Africa, decimal: '.', group: ',', day_first: false, year_first: true, separator: '-', currency: "M" },
    Place { code: "LT", name: "Lithuania", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: false, year_first: true, separator: '-', currency: "€" },
    Place { code: "LU", name: "Luxembourg", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "LV", name: "Latvia", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "€" },
    Place { code: "LY", name: "Libya", continent: Continent::Africa, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "د.ل." },
    Place { code: "MA", name: "Morocco", continent: Continent::Africa, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "د.م." },
    Place { code: "MC", name: "Monaco", continent: Continent::Europe, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "MD", name: "Moldova", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "L" },
    Place { code: "ME", name: "Montenegro", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "€" },
    Place { code: "MF", name: "Saint Martin (French part)", continent: Continent::Americas, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "MG", name: "Madagascar", continent: Continent::Africa, decimal: '.', group: ',', day_first: false, year_first: true, separator: '-', currency: "Ar" },
    Place { code: "MH", name: "Marshall Islands", continent: Continent::Oceania, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "$" },
    Place { code: "MK", name: "North Macedonia", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "ден." },
    Place { code: "ML", name: "Mali", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "F CFA" },
    Place { code: "MM", name: "Myanmar", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "K" },
    Place { code: "MN", name: "Mongolia", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '.', currency: "₮" },
    Place { code: "MO", name: "Macao", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "MOP$" },
    Place { code: "MP", name: "Northern Mariana Islands", continent: Continent::Oceania, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "$" },
    Place { code: "MQ", name: "Martinique", continent: Continent::Americas, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "MR", name: "Mauritania", continent: Continent::Africa, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "أ.م." },
    Place { code: "MS", name: "Montserrat", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "MT", name: "Malta", continent: Continent::Europe, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "MU", name: "Mauritius", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "Rs" },
    Place { code: "MV", name: "Maldives", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "MVR" },
    Place { code: "MW", name: "Malawi", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "MK" },
    Place { code: "MX", name: "Mexico", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "MY", name: "Malaysia", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "RM" },
    Place { code: "MZ", name: "Mozambique", continent: Continent::Africa, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "MTn" },
    Place { code: "NA", name: "Namibia", continent: Continent::Africa, decimal: ',', group: '\u{a0}', day_first: false, year_first: true, separator: '-', currency: "$" },
    Place { code: "NC", name: "New Caledonia", continent: Continent::Oceania, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "FCFP" },
    Place { code: "NE", name: "Niger", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "F CFA" },
    Place { code: "NF", name: "Norfolk Island", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "NG", name: "Nigeria", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "₦" },
    Place { code: "NI", name: "Nicaragua", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "C$" },
    Place { code: "NL", name: "Netherlands", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '-', currency: "€" },
    Place { code: "NO", name: "Norway", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "kr" },
    Place { code: "NP", name: "Nepal", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '/', currency: "रू" },
    Place { code: "NR", name: "Nauru", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "NU", name: "Niue", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "NZ", name: "New Zealand", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "OM", name: "Oman", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "ر.ع." },
    Place { code: "PA", name: "Panama", continent: Continent::Americas, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "B/." },
    Place { code: "PE", name: "Peru", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "S/" },
    Place { code: "PF", name: "French Polynesia", continent: Continent::Oceania, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "FCFP" },
    Place { code: "PG", name: "Papua New Guinea", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "K" },
    Place { code: "PH", name: "Philippines", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "₱" },
    Place { code: "PK", name: "Pakistan", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "Rs" },
    Place { code: "PL", name: "Poland", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "zł" },
    Place { code: "PM", name: "Saint Pierre and Miquelon", continent: Continent::Americas, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "PN", name: "Pitcairn", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "PR", name: "Puerto Rico", continent: Continent::Americas, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "$" },
    Place { code: "PS", name: "Palestine, State of", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "₪" },
    Place { code: "PT", name: "Portugal", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "PW", name: "Palau", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "PY", name: "Paraguay", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "₲" },
    Place { code: "QA", name: "Qatar", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "ر.ق." },
    Place { code: "RE", name: "Réunion", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "RO", name: "Romania", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "RON" },
    Place { code: "RS", name: "Serbia", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "RSD" },
    Place { code: "RU", name: "Russia", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "₽" },
    Place { code: "RW", name: "Rwanda", continent: Continent::Africa, decimal: ',', group: '.', day_first: false, year_first: true, separator: '-', currency: "RF" },
    Place { code: "SA", name: "Saudi Arabia", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "ر.س." },
    Place { code: "SB", name: "Solomon Islands", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "SC", name: "Seychelles", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "SR" },
    Place { code: "SD", name: "Sudan", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "ج.س." },
    Place { code: "SE", name: "Sweden", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: false, year_first: true, separator: '-', currency: "kr" },
    Place { code: "SG", name: "Singapore", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "SH", name: "Saint Helena, Ascension and Tristan da Cunha", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "£" },
    Place { code: "SI", name: "Slovenia", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "€" },
    Place { code: "SJ", name: "Svalbard and Jan Mayen", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "kr" },
    Place { code: "SK", name: "Slovakia", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "€" },
    Place { code: "SL", name: "Sierra Leone", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "Le" },
    Place { code: "SM", name: "San Marino", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "SN", name: "Senegal", continent: Continent::Africa, decimal: ',', group: '.', day_first: true, year_first: false, separator: '-', currency: "F CFA" },
    Place { code: "SO", name: "Somalia", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "S" },
    Place { code: "SR", name: "Suriname", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '-', currency: "$" },
    Place { code: "SS", name: "South Sudan", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "£" },
    Place { code: "ST", name: "Sao Tome and Principe", continent: Continent::Africa, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "Db" },
    Place { code: "SV", name: "El Salvador", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "SX", name: "Sint Maarten (Dutch part)", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "Cg." },
    Place { code: "SY", name: "Syria", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "£" },
    Place { code: "SZ", name: "Eswatini", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "E" },
    Place { code: "TC", name: "Turks and Caicos Islands", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "TD", name: "Chad", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "FCFA" },
    Place { code: "TG", name: "Togo", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "F CFA" },
    Place { code: "TH", name: "Thailand", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "฿" },
    Place { code: "TJ", name: "Tajikistan", continent: Continent::Asia, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "сом." },
    Place { code: "TK", name: "Tokelau", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "TL", name: "Timor-Leste", continent: Continent::Asia, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "TM", name: "Turkmenistan", continent: Continent::Asia, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "TMT" },
    Place { code: "TN", name: "Tunisia", continent: Continent::Africa, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "د.ت." },
    Place { code: "TO", name: "Tonga", continent: Continent::Oceania, decimal: '.', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "T$" },
    Place { code: "TR", name: "Türkiye", continent: Continent::Asia, decimal: ',', group: '.', day_first: true, year_first: false, separator: '.', currency: "₺" },
    Place { code: "TT", name: "Trinidad and Tobago", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "TV", name: "Tuvalu", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "TW", name: "Taiwan", continent: Continent::Asia, decimal: '.', group: ',', day_first: false, year_first: true, separator: '/', currency: "$" },
    Place { code: "TZ", name: "Tanzania", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "TSh" },
    Place { code: "UA", name: "Ukraine", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "₴" },
    Place { code: "UG", name: "Uganda", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "USh" },
    Place { code: "US", name: "United States", continent: Continent::Americas, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "$" },
    Place { code: "UY", name: "Uruguay", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "UZ", name: "Uzbekistan", continent: Continent::Asia, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "soʻm" },
    Place { code: "VA", name: "Holy See (Vatican City State)", continent: Continent::Europe, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "VC", name: "Saint Vincent and the Grenadines", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "VE", name: "Venezuela", continent: Continent::Americas, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "Bs.S" },
    Place { code: "VG", name: "Virgin Islands, British", continent: Continent::Americas, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "$" },
    Place { code: "VI", name: "Virgin Islands, U.S.", continent: Continent::Americas, decimal: '.', group: ',', day_first: false, year_first: false, separator: '/', currency: "$" },
    Place { code: "VN", name: "Vietnam", continent: Continent::Asia, decimal: ',', group: '.', day_first: true, year_first: false, separator: '/', currency: "₫" },
    Place { code: "VU", name: "Vanuatu", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "VT" },
    Place { code: "WF", name: "Wallis and Futuna", continent: Continent::Oceania, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "FCFP" },
    Place { code: "WS", name: "Samoa", continent: Continent::Oceania, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "WS$" },
    Place { code: "XK", name: "Kosovo", continent: Continent::Europe, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '.', currency: "€" },
    Place { code: "YE", name: "Yemen", continent: Continent::Asia, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "ر.ي." },
    Place { code: "YT", name: "Mayotte", continent: Continent::Africa, decimal: ',', group: '\u{202f}', day_first: true, year_first: false, separator: '/', currency: "€" },
    Place { code: "ZA", name: "South Africa", continent: Continent::Africa, decimal: ',', group: '\u{a0}', day_first: true, year_first: false, separator: '/', currency: "R" },
    Place { code: "ZM", name: "Zambia", continent: Continent::Africa, decimal: '.', group: ',', day_first: true, year_first: false, separator: '/', currency: "ZK" },
    Place { code: "ZW", name: "Zimbabwe", continent: Continent::Africa, decimal: '.', group: ',', day_first: false, year_first: true, separator: '-', currency: "ZWG" },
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
        Some(d) => format!("{:.*}", usize::from(d), n),
        None => {
            // Up to 10 decimals, as iWork rounds long decimals (TAB-18).
            let s = format!("{:.10}", n);
            let s = s.trim_end_matches('0').trim_end_matches('.').to_owned();
            if n >= 1e15 {
                return scientific(n, 5, locale);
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

fn scientific(n: f64, decimals: u8, locale: &Locale) -> String {
    let s = format!("{:.*E}", usize::from(decimals), n);
    let (mantissa, exp) = s.split_once('E').unwrap_or((&s, "0"));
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
    let g = gcd(num, den).max(1);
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

fn date_text(days: f64, date: DateStyle, time: TimeStyle, locale: &Locale) -> String {
    let day = days.floor();
    let (y, m, d) = date_from_days(day as i64);
    let words = locale.words;
    let month = (m as usize).saturating_sub(1).min(11);
    let weekday = words.weekdays[((day as i64 + 6).rem_euclid(7)) as usize];
    let pattern = |pattern: &str| {
        pattern
            .replace("{weekday}", weekday)
            .replace("{month}", words.months_of[month])
            .replace("{mon}", words.short_months[month])
            .replace("{d}", &d.to_string())
            .replace("{y}", &y.to_string())
    };
    let sep = locale.date_separator;
    let date_part = match date {
        DateStyle::None => String::new(),
        DateStyle::Short if locale.year_first => format!("{y:04}{sep}{m:02}{sep}{d:02}"),
        DateStyle::Short if locale.day_first => format!("{d:02}{sep}{m:02}{sep}{y:04}"),
        DateStyle::Short => format!("{m}{sep}{d}{sep}{y:04}"),
        DateStyle::Medium => pattern(words.medium),
        DateStyle::Long => pattern(words.long),
        DateStyle::Full => pattern(words.full),
        DateStyle::Iso => format!("{y:04}-{m:02}-{d:02}"),
    };
    let seconds = ((days - day) * 86_400.0).round() as i64;
    let (h, mi, s) = (seconds / 3600 % 24, seconds / 60 % 60, seconds % 60);
    let time_part = match time {
        TimeStyle::None => String::new(),
        TimeStyle::Short => format!("{h:02}:{mi:02}"),
        TimeStyle::Seconds => format!("{h:02}:{mi:02}:{s:02}"),
    };
    match (date_part.is_empty(), time_part.is_empty()) {
        (false, false) => format!("{date_part} {time_part}"),
        (true, _) => time_part,
        (_, true) => date_part,
    }
}

/// A length of time in days, in weeks, days, hours, minutes and seconds
/// with the words of a language (B-043).
fn duration_text(days: f64, style: DurationStyle, words: &Words) -> String {
    let negative = days < 0.0;
    let total = (days.abs() * 86_400.0).round() as i64;
    let sign = if negative { "-" } else { "" };
    if style == DurationStyle::Clock {
        return format!(
            "{sign}{}:{:02}:{:02}",
            total / 3600,
            total / 60 % 60,
            total % 60
        );
    }
    let counts = [
        total / 604_800,
        total / 86_400 % 7,
        total / 3600 % 24,
        total / 60 % 60,
        total % 60,
    ];
    let mut out = Vec::new();
    for (n, (short, forms)) in counts.into_iter().zip(words.units) {
        if n == 0 {
            continue;
        }
        out.push(if style == DurationStyle::Compact {
            format!("{n}{short}")
        } else {
            let form = (words.plural)(n.unsigned_abs()).min(forms.len() - 1);
            format!("{n} {}", forms[form])
        });
    }
    if out.is_empty() {
        return format!("0{}", words.units[4].0);
    }
    format!("{sign}{}", out.join(" "))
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
        let s = scientific(value.abs(), decimals.min(15) as u8, locale);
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
            'a' => out += if h < 12 { "AM" } else { "PM" },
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
                        Self::Duration { style } => duration_text(*d, *style, words),
                        _ => duration_text(*d, DurationStyle::Compact, words),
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
                let body = plain_number(n, Some(*decimals), *thousands, locale);
                let neg = n < 0.0 && round_nonzero(n, Some(*decimals));
                if *accounting {
                    let (text, red) = signed(body, neg, *negative);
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
                decimals: 2,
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
                decimals: 2,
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
        format = Some(Format::Scientific { decimals: 2 });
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
            decimals: 2,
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
            decimals: 2,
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
            decimals: 2,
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
                    style: DurationStyle::Compact
                },
                Value::Duration(1.5)
            ),
            "1d 12h"
        );
        assert_eq!(
            show(
                &Format::Duration {
                    style: DurationStyle::Clock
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
            "1/4"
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
            show(&Format::Scientific { decimals: 2 }, Value::Number(12345.0)),
            "1,23E+04"
        );
        assert_eq!(show(&Format::Automatic, Value::Number(0.1 + 0.2)), "0,3");
        assert!(n.show(&Value::Number(-1.0), &pt).numeric);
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
