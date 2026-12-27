// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Data styles (`number:number-style` and the others): how the value of a
//! cell is written.

use crate::ns::{FO, NUMBER, STYLE};
use crate::units::Color;
use crate::xml::{Element, Writer};

/// The most digits that a count of digits gives: a file may ask for
/// millions, and no number has them.
const MAX_DIGITS: u32 = 30;

/// What a data style writes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DataKind {
    /// `number:number-style`.
    #[default]
    Number,
    /// `number:currency-style`.
    Currency,
    /// `number:percentage-style`.
    Percentage,
    /// `number:date-style`.
    Date,
    /// `number:time-style`.
    Time,
    /// `number:text-style`.
    Text,
    /// `number:boolean-style`.
    Boolean,
}

impl DataKind {
    const ELEMENTS: [(Self, &'static str); 7] = [
        (Self::Number, "number:number-style"),
        (Self::Currency, "number:currency-style"),
        (Self::Percentage, "number:percentage-style"),
        (Self::Date, "number:date-style"),
        (Self::Time, "number:time-style"),
        (Self::Text, "number:text-style"),
        (Self::Boolean, "number:boolean-style"),
    ];
}

/// A part of a date or of a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateUnit {
    /// `number:era`.
    Era,
    /// `number:year`.
    Year,
    /// `number:quarter`.
    Quarter,
    /// `number:month`.
    Month,
    /// `number:week-of-year`.
    Week,
    /// `number:day-of-week`.
    Weekday,
    /// `number:day`.
    Day,
    /// `number:hours`.
    Hours,
    /// `number:minutes`.
    Minutes,
    /// `number:seconds`.
    Seconds,
    /// `number:am-pm`, with which the hours go from 1 to 12.
    HalfOfDay,
}

impl DateUnit {
    const ELEMENTS: [(Self, &'static str); 11] = [
        (Self::Era, "number:era"),
        (Self::Year, "number:year"),
        (Self::Quarter, "number:quarter"),
        (Self::Month, "number:month"),
        (Self::Week, "number:week-of-year"),
        (Self::Weekday, "number:day-of-week"),
        (Self::Day, "number:day"),
        (Self::Hours, "number:hours"),
        (Self::Minutes, "number:minutes"),
        (Self::Seconds, "number:seconds"),
        (Self::HalfOfDay, "number:am-pm"),
    ];
}

/// One thing that a data style writes, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum DataPart {
    /// `number:text`.
    Text(String),
    /// `number:fill-character`, which fills what is left of the cell.
    Fill(String),
    /// `number:currency-symbol`.
    Currency(String),
    /// `number:number`.
    Number {
        /// `number:decimal-places`: none for as many as the number has.
        decimals: Option<u32>,
        /// `number:min-decimal-places`: none for all of them.
        least_decimals: Option<u32>,
        /// `number:min-integer-digits`.
        least_integers: u32,
        /// `number:grouping`: thousands apart.
        grouping: bool,
        /// `number:display-factor`: what the number is divided by.
        factor: f64,
        /// `number:embedded-text`: text among the digits, by how many of
        /// them come after it.
        texts: Vec<(u32, String)>,
    },
    /// `number:scientific-number`.
    Scientific {
        /// `number:decimal-places`.
        decimals: Option<u32>,
        /// `number:min-decimal-places`: none for all of them.
        least_decimals: Option<u32>,
        /// `number:min-integer-digits`.
        least_integers: u32,
        /// `number:min-exponent-digits`.
        least_exponent: u32,
    },
    /// `number:fraction`.
    Fraction {
        /// `number:min-integer-digits`: none for a fraction that has the
        /// whole number in it.
        least_integers: Option<u32>,
        /// `number:min-numerator-digits`.
        numerator: u32,
        /// `number:min-denominator-digits`.
        denominator: u32,
        /// `number:denominator-value`: the only denominator.
        value: Option<u32>,
    },
    /// A part of a date or of a time.
    Date {
        /// Which.
        unit: DateUnit,
        /// `number:style` is `long`: `05`, `2009` or `Tuesday`.
        long: bool,
        /// `number:textual`: the name of the month.
        textual: bool,
        /// `number:decimal-places` of the seconds.
        decimals: u32,
    },
    /// `number:text-content`: the text of the cell.
    TextContent,
    /// `number:boolean`: true or false in words.
    Boolean,
}

/// `style:map`: the data style that takes the place of another for the
/// values that meet a condition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataMap {
    /// `style:condition`, as `value()>=0`.
    pub condition: String,
    /// `style:apply-style-name`.
    pub style: String,
}

/// A data style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DataStyle {
    /// `style:name`.
    pub name: String,
    /// The element.
    pub kind: DataKind,
    /// `number:title`, the name that a person gave.
    pub title: Option<String>,
    /// `number:language`, of the names of months and days.
    pub language: Option<String>,
    /// `number:country`.
    pub country: Option<String>,
    /// Whether the largest unit of a time has all of it, as in 51:04:05
    /// (`number:truncate-on-overflow` is false).
    pub overflows: bool,
    /// `fo:color`.
    pub color: Option<Color>,
    /// What it writes.
    pub parts: Vec<DataPart>,
    /// The styles for some of the values.
    pub maps: Vec<DataMap>,
}

fn digits(e: &Element, name: &str) -> Option<u32> {
    let count: u32 = e.attr(NUMBER, name)?.trim().parse().ok()?;
    Some(count.min(MAX_DIGITS))
}

fn part(e: &Element) -> Option<DataPart> {
    if e.name.ns != NUMBER {
        return None;
    }
    let local = e.name.local.as_str();
    let of_date = |(_, name): &&(DateUnit, &str)| name.strip_prefix("number:") == Some(local);
    if let Some((unit, _)) = DateUnit::ELEMENTS.iter().find(of_date) {
        return Some(DataPart::Date {
            unit: *unit,
            long: e.attr(NUMBER, "style") == Some("long"),
            textual: e.attr(NUMBER, "textual") == Some("true"),
            decimals: digits(e, "decimal-places").unwrap_or(0),
        });
    }
    let decimals = digits(e, "decimal-places");
    let least_decimals = digits(e, "min-decimal-places");
    let least_integers = digits(e, "min-integer-digits");
    Some(match local {
        "text" => DataPart::Text(e.text()),
        "fill-character" => DataPart::Fill(e.text()),
        "currency-symbol" => DataPart::Currency(e.text()),
        "number" => DataPart::Number {
            decimals,
            least_decimals,
            least_integers: least_integers.unwrap_or(0),
            grouping: e.attr(NUMBER, "grouping") == Some("true"),
            factor: e
                .attr(NUMBER, "display-factor")
                .and_then(|f| f.trim().parse().ok())
                .filter(|f: &f64| f.is_finite() && *f > 0.0)
                .unwrap_or(1.0),
            texts: e
                .children_named(NUMBER, "embedded-text")
                .filter_map(|t| Some((digits(t, "position")?, t.text())))
                .collect(),
        },
        "scientific-number" => DataPart::Scientific {
            decimals,
            least_decimals,
            least_integers: least_integers.unwrap_or(0),
            least_exponent: digits(e, "min-exponent-digits").unwrap_or(1),
        },
        "fraction" => DataPart::Fraction {
            least_integers,
            numerator: digits(e, "min-numerator-digits").unwrap_or(1),
            denominator: digits(e, "min-denominator-digits").unwrap_or(1),
            value: e
                .attr(NUMBER, "denominator-value")
                .and_then(|v| v.trim().parse().ok()),
        },
        "text-content" => DataPart::TextContent,
        "boolean" => DataPart::Boolean,
        _ => return None,
    })
}

/// The data style of an element, when it is one.
pub(crate) fn read(e: &Element) -> Option<DataStyle> {
    if e.name.ns != NUMBER {
        return None;
    }
    let local = e.name.local.as_str();
    let (kind, _) = DataKind::ELEMENTS
        .iter()
        .find(|(_, name)| name.strip_prefix("number:") == Some(local))?;
    let own = |name: &str| e.attr(NUMBER, name).map(str::to_owned);
    let maps = e.children_named(STYLE, "map").filter_map(|map| {
        Some(DataMap {
            condition: map.attr(STYLE, "condition")?.to_owned(),
            style: map.attr(STYLE, "apply-style-name")?.to_owned(),
        })
    });
    Some(DataStyle {
        name: e.attr(STYLE, "name")?.to_owned(),
        kind: *kind,
        title: own("title"),
        language: own("language"),
        country: own("country"),
        overflows: e.attr(NUMBER, "truncate-on-overflow") == Some("false"),
        color: e
            .child(STYLE, "text-properties")
            .and_then(|t| t.attr(FO, "color"))
            .and_then(Color::parse),
        parts: e.elements().filter_map(part).collect(),
        maps: maps.collect(),
    })
}

/// An attribute with a count of digits, when there is one.
fn count(w: &mut Writer, name: &str, digits: Option<u32>) {
    w.attr_opt(name, digits.map(|d| d.to_string()).as_deref());
}

fn write_part(w: &mut Writer, part: &DataPart) {
    match part {
        DataPart::Text(text) => {
            w.text_element("number:text", text);
        }
        DataPart::Fill(text) => {
            w.text_element("number:fill-character", text);
        }
        DataPart::Currency(symbol) => {
            w.text_element("number:currency-symbol", symbol);
        }
        DataPart::Number {
            decimals,
            least_decimals,
            least_integers,
            grouping,
            factor,
            texts,
        } => {
            w.start("number:number");
            count(w, "number:decimal-places", *decimals);
            count(w, "number:min-decimal-places", *least_decimals);
            count(w, "number:min-integer-digits", Some(*least_integers));
            if *grouping {
                w.attr("number:grouping", "true");
            }
            if *factor != 1.0 {
                w.attr("number:display-factor", &factor.to_string());
            }
            for (position, text) in texts {
                w.start("number:embedded-text")
                    .attr("number:position", &position.to_string())
                    .text(text)
                    .end();
            }
            w.end();
        }
        DataPart::Scientific {
            decimals,
            least_decimals,
            least_integers,
            least_exponent,
        } => {
            w.start("number:scientific-number");
            count(w, "number:decimal-places", *decimals);
            count(w, "number:min-decimal-places", *least_decimals);
            count(w, "number:min-integer-digits", Some(*least_integers));
            count(w, "number:min-exponent-digits", Some(*least_exponent));
            w.end();
        }
        DataPart::Fraction {
            least_integers,
            numerator,
            denominator,
            value,
        } => {
            w.start("number:fraction");
            count(w, "number:min-integer-digits", *least_integers);
            count(w, "number:min-numerator-digits", Some(*numerator));
            count(w, "number:min-denominator-digits", Some(*denominator));
            count(w, "number:denominator-value", *value);
            w.end();
        }
        DataPart::Date {
            unit,
            long,
            textual,
            decimals,
        } => {
            let named = DateUnit::ELEMENTS.iter().find(|(of, _)| of == unit);
            let Some((_, name)) = named else { return };
            w.start(name);
            if *long {
                w.attr("number:style", "long");
            }
            if *textual {
                w.attr("number:textual", "true");
            }
            if *decimals > 0 {
                w.attr("number:decimal-places", &decimals.to_string());
            }
            w.end();
        }
        DataPart::TextContent => {
            w.start("number:text-content").end();
        }
        DataPart::Boolean => {
            w.start("number:boolean").end();
        }
    }
}

pub(crate) fn write(w: &mut Writer, style: &DataStyle) {
    let named = DataKind::ELEMENTS.iter().find(|(of, _)| *of == style.kind);
    let Some((_, name)) = named else { return };
    w.start(name)
        .attr("style:name", &style.name)
        .attr_opt("number:language", style.language.as_deref())
        .attr_opt("number:country", style.country.as_deref())
        .attr_opt("number:title", style.title.as_deref());
    if style.overflows {
        w.attr("number:truncate-on-overflow", "false");
    }
    if let Some(color) = style.color {
        w.start("style:text-properties")
            .attr("fo:color", &color.to_string())
            .end();
    }
    for part in &style.parts {
        write_part(w, part);
    }
    for map in &style.maps {
        w.start("style:map")
            .attr("style:condition", &map.condition)
            .attr("style:apply-style-name", &map.style)
            .end();
    }
    w.end();
}
