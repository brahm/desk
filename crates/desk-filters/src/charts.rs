// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the charts of the files of other programs have in common, in ODF, in
//! Office and in iWork.

use desk_chart::{Chart, ChartData, ChartKind};
use desk_table::{Num, Rgba};

/// The color of the lines of the axes.
pub(crate) const AXIS: Rgba = Rgba::rgb(0x77, 0x76, 0x7b);

/// How much larger than the text of the chart its title is.
pub(crate) const TITLE: f64 = 1.4;

/// And the labels of its values.
pub(crate) const LABELS: f64 = 0.9;

type Values = [Option<f64>];

/// A series of a file.
pub(crate) struct FileSeries<'a> {
    pub(crate) name: &'a str,
    pub(crate) values: &'a Values,
    /// The values along x, and the sizes of the bubbles.
    pub(crate) x: Option<&'a Values>,
    pub(crate) sizes: Option<&'a Values>,
}

/// Gives a chart its data, with a series in each column.
pub(crate) fn give_data(chart: &mut Chart, names: &[String], series: &[FileSeries<'_>]) {
    let longest = series.iter().map(|s| s.values.len()).max().unwrap_or(0);
    let categories = longest.max(names.len());
    let category = |i: usize| {
        let own = names.get(i).cloned();
        own.unwrap_or_else(|| (i + 1).to_string())
    };
    let mut data = ChartData {
        rows: (0..categories).map(category).collect(),
        cols: Vec::new(),
        values: vec![Vec::new(); categories],
        formats: Vec::new(),
    };
    let mut push = |name: String, values: &Values| {
        data.cols.push(name);
        for (i, row) in data.values.iter_mut().enumerate() {
            row.push(values.get(i).copied().flatten().map(Num));
        }
    };
    // One column with the values along x is of all the series.
    let x = series.first().and_then(|s| s.x);
    chart.share_x = chart.kind.has_x_values()
        && x.is_some()
        && series.len() > 1
        && series.iter().all(|s| s.x == x);
    for (i, s) in series.iter().enumerate() {
        if chart.kind.has_x_values() && (i == 0 || !chart.share_x) {
            let name = format!("{} X", s.name);
            match s.x {
                Some(x) => push(name, x),
                None => {
                    let counted: Vec<_> = (1..=s.values.len()).map(|i| Some(i as f64)).collect();
                    push(name, &counted);
                }
            }
        }
        push(s.name.to_owned(), s.values);
        if chart.kind == ChartKind::Bubble {
            push(s.name.to_owned(), s.sizes.unwrap_or(s.values));
        }
    }
    chart.data = data;
    // Each slice is a series of Desk, and a category of the file.
    chart.series_in_rows = chart.kind.is_round();
    chart.series.clear();
}
