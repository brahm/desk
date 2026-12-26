// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The cells of a spreadsheet that a chart shows (T117).

use std::borrow::Cow;

use crate::model::{Chart, NumberStyle};

/// The cells that a chart of a spreadsheet shows. Each reference is written as
/// in a formula, `Sales::B2:B9` or `Sheet 2::Sales::B`: the document finds the
/// cells, and puts what they show in the data of the chart.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ChartCells {
    /// The names of the categories.
    pub categories: Vec<String>,
    /// The series, in order.
    pub series: Vec<SeriesCells>,
}

/// The cells of a series of a chart.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SeriesCells {
    /// The cell with its name, if it has one.
    pub name: Option<String>,
    /// The cells with its values.
    pub values: Vec<String>,
}

impl Chart {
    /// Leaves its cells, where they cannot be read: it keeps what it shows as
    /// data of its own, and their formats as its own.
    pub fn leave_cells(&mut self) {
        *self = self.formatted().into_owned();
        self.data.formats.clear();
        self.cells = None;
    }

    /// The chart with the formats of the cells that its numbers come from,
    /// where it says no other: the value axis has that of the first series
    /// that goes by it.
    pub fn formatted(&self) -> Cow<'_, Self> {
        if self.data.formats.iter().all(Option::is_none) {
            return Cow::Borrowed(self);
        }
        let mut chart = self.clone();
        let format = |s: usize| self.data.formats.get(s).cloned().flatten();
        let give = |style: &mut NumberStyle, s: Option<usize>| {
            if style.format.is_none() {
                style.format = s.and_then(format);
            }
        };
        let first =
            |second: bool| (0..self.series_count()).find(|s| self.on_second_axis(*s) == second);
        if self.kind.has_x_values() {
            let points = self.point_series();
            give(&mut chart.x_axis.number, points.first().map(|p| p.x));
            give(&mut chart.value_axis.number, points.first().map(|p| p.y));
        } else {
            give(&mut chart.value_axis.number, first(false));
            give(&mut chart.value_axis2.number, first(true));
        }
        if let Some(sums) = &mut chart.summary {
            give(&mut sums.number, Some(0));
        }
        for s in 0..self.series_count() {
            let mut style = self.style(s);
            give(&mut style.labels.number, Some(s));
            if let Some(own) = chart.series.get_mut(s) {
                *own = style;
            } else {
                chart.series.push(style);
            }
        }
        Cow::Owned(chart)
    }
}
