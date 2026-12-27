// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The charts of a Pages document (`sf:chart-info`), as the documents that
//! the project made with Pages '09 save them (B-365).
//!
//! The model (`sf:chart-model`) has the table of the chart, one array of
//! numbers for each column (`sf:chart-data`), the names of the columns and
//! of the rows, and what each series has of its own: its error bars, its
//! trendline and what a mixed chart draws for it. The look is in a style
//! (`sf:chart-style`), which has a style for each series in its properties
//! `Series_0` and on.

use std::collections::HashMap;

use crate::ns::{SF, SFA};
use crate::sf::{Ids, MAX_PARENTS, Properties, Value};
use crate::tables::{self, Styles, pairs};
use crate::xml::Element;

/// The most numbers of the table of a chart.
const MAX_NUMBERS: usize = 1 << 20;

/// The most series of a chart whose look is read.
const MAX_SERIES: usize = u16::MAX as usize;

/// How many styles of series a chart of Pages starts with: the seventh
/// series looks like the first.
const OWN_STYLES: usize = 6;

/// A chart (`sf:chart-info`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chart {
    /// `sf:chart-type`, by its code.
    pub kind: u32,
    /// Whether each column of the table is a series, and not each row
    /// (`sf:chart-direction`).
    pub series_in_columns: bool,
    /// The names of the columns.
    pub columns: Vec<String>,
    /// The names of the rows.
    pub rows: Vec<String>,
    /// The numbers of each column, from the first row.
    pub numbers: Vec<Vec<Option<f64>>>,
    /// The text of its parts, by the property that names each, as
    /// `SFCLegendParagraphStyleProperty`.
    pub texts: Vec<(String, Properties)>,
    /// The series, in order. The rest of a table of many has no look.
    pub series: Vec<Series>,
    /// The looks of the series, each once.
    pub looks: Vec<Look>,
}

/// A series of a chart.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    /// What the model says of it, as `SFCTrendLineTypeProperty`.
    pub settings: Properties,
    /// Its look, by its place in [`Chart::looks`]: the seventh series shares
    /// that of the first.
    pub look: usize,
}

/// The look of a series of a chart (`sf:chart-series-style`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// Its properties, with those that it takes from its parents.
    pub style: Properties,
    /// The text of its value labels, by the property that names each.
    pub texts: Vec<(String, Properties)>,
}

/// The names of `sf:chart-column_names` or `sf:chart-row_names`.
fn names(model: &Element, list: &str) -> Vec<String> {
    let names = model
        .child(SF, list)
        .into_iter()
        .flat_map(Element::elements);
    names
        .take(MAX_NUMBERS)
        .map(|name| name.attr(SFA, "string").unwrap_or_default().to_owned())
        .collect()
}

/// A number of the table, if there is one.
fn number(element: &Element) -> Option<f64> {
    let number = element.attr(SFA, "number")?.trim().parse::<f64>().ok()?;
    number.is_finite().then_some(number)
}

/// Whether a style leaves the size of its text to the part of the chart, with
/// a size that is there and empty.
fn no_size(ids: &Ids<'_>, styles: &Styles<'_>, style: &Element) -> bool {
    let mut current = Some(ids.deref(style));
    for _ in 0..MAX_PARENTS {
        let Some(style) = current else { break };
        let map = style.child(SF, "property-map");
        if let Some(size) = map.and_then(|map| map.child(SF, "fontSize")) {
            return size.elements().next().is_none();
        }
        current = tables::parent(styles, style);
    }
    true
}

/// The text of the parts whose paragraph styles a style names. One that says
/// no size has none here: the 12 points of other text are not those of each
/// part.
fn texts(
    ids: &Ids<'_>,
    styles: &Styles<'_>,
    style: &Properties,
    takes: impl Fn(&str) -> bool,
) -> Vec<(String, Properties)> {
    let mut out = Vec::new();
    for (name, value) in style.0.iter().filter(|(name, _)| takes(name)) {
        let Value::StyleRef(text) = value else {
            continue;
        };
        let named = styles.get(&("paragraphstyle", text)).copied();
        if let Some(text) = named.or_else(|| ids.get(text)) {
            let mut look = tables::properties(ids, styles, text);
            if no_size(ids, styles, text) {
                look.0.retain(|(name, _)| name != "fontSize");
            }
            out.push((name.clone(), look));
        }
    }
    out
}

/// The styles of the series of a chart by their number, from its style and the
/// parents of that.
fn series_styles<'a>(
    ids: &Ids<'a>,
    styles: &Styles<'a>,
    style: &'a Element,
) -> HashMap<usize, &'a Element> {
    let mut out = HashMap::new();
    let mut current = Some(ids.deref(style));
    for _ in 0..MAX_PARENTS {
        let Some(style) = current else { break };
        let map = style.child(SF, "property-map");
        let map = map.into_iter().flat_map(Element::elements);
        for property in map.take(Properties::MAX) {
            if !ids.take_looks(1) {
                return out;
            }
            let number = property.name.local.strip_prefix("Series_");
            let number = number.and_then(|number| number.parse().ok());
            if let (Some(number), Some(style)) = (number, property.elements().next()) {
                out.entry(number).or_insert(style);
            }
        }
        current = tables::parent(styles, style);
    }
    out
}

/// The types of the charts in two dimensions. Those in 3D stay with the objects
/// that the reader does not read, which the document lists.
const FLAT: [u32; 11] = [1, 2, 3, 4, 5, 11, 12, 13, 21, 23, 24];

/// Reads a chart, or nothing for one without a table, or with one larger than
/// the document may have.
pub(crate) fn read<'a>(
    ids: &Ids<'a>,
    styles: &Styles<'a>,
    element: &'a Element,
    look: &Properties,
) -> Option<Chart> {
    let model = ids.deref(element.child(SF, "chart-model")?);
    let arrays: Vec<&Element> = model
        .child(SF, "chart-data")?
        .children_named(SF, "mutable-array")
        .collect();
    let mut chart = Chart {
        kind: element.attr(SF, "chart-type")?.trim().parse().ok()?,
        series_in_columns: model.attr(SF, "chart-direction") == Some("1"),
        columns: names(model, "chart-column_names"),
        rows: names(model, "chart-row_names"),
        ..Chart::default()
    };
    let longest = arrays.iter().map(|array| array.elements().count()).max();
    let rows = longest?.max(chart.rows.len());
    let columns = arrays.len().max(chart.columns.len());
    let size = rows.saturating_mul(columns);
    if !FLAT.contains(&chart.kind) || size == 0 || size > MAX_NUMBERS || !ids.take_cells(size) {
        return None;
    }
    chart.rows.resize(rows, String::new());
    chart.columns.resize(columns, String::new());
    let read = |array: &&Element| array.elements().map(number).collect();
    chart.numbers = arrays.iter().map(read).collect();

    let style = element.child(SF, "style").and_then(|s| s.elements().next());
    let own_styles = style.map(|style| series_styles(ids, styles, style));
    let own_styles = own_styles.unwrap_or_default();
    chart.texts = texts(ids, styles, look, |_| true);
    let bag = model.child(SF, "model-property-bag");
    let mut settings = bag
        .into_iter()
        .flat_map(pairs)
        .filter(|(key, _)| *key == "SFCChartModelSeriesStorageKey")
        .flat_map(|(_, series)| series.elements());
    let label = match chart.kind {
        1 => "Pie",
        2..=5 => "Bar",
        11 | 12 => "Area",
        13 | 21 => "Line",
        _ => "Mixed",
    };
    let label = format!("SFC{label}SeriesValueParagraphStyleProperty");
    let count = match chart.series_in_columns {
        true => columns,
        false => rows,
    };
    let mut read = HashMap::new();
    for s in 0..count.min(MAX_SERIES) {
        let own = settings.next();
        let from = if own_styles.contains_key(&s) {
            s
        } else {
            s % OWN_STYLES
        };
        let Some(style) = own_styles.get(&from) else {
            break;
        };
        let look = *read.entry(from).or_insert_with(|| {
            let style = tables::properties(ids, styles, style);
            let texts = texts(ids, styles, &style, |name| name == label);
            chart.looks.push(Look { style, texts });
            chart.looks.len() - 1
        });
        let mut series = Series {
            settings: Properties::default(),
            look,
        };
        if let Some(own) = own {
            let values = pairs(own).map(|(key, value)| {
                let text = || Value::String(value.attr(SFA, "string").unwrap_or_default().into());
                (
                    key.to_owned(),
                    number(value).map_or_else(text, Value::Number),
                )
            });
            series.settings.0.extend(values.take(Properties::MAX));
            if !ids.take_looks(series.settings.0.len()) {
                break;
            }
        }
        chart.series.push(series);
    }
    Some(chart)
}
