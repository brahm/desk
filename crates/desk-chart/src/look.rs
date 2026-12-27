// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The look of a chart, apart from what it draws: what a chart style keeps
//! (T127) and what Copy Style passes on.

use crate::model::{Chart, ChartData, ChartKind, LegendLook, SeriesFill, SeriesStyle, ValueLabels};

/// How many series of a chart have a look in the least, drawn or not.
const LOOKS: usize = 6;

/// The look of a chart: the fills, the strokes, the shadows and the marks of
/// its series in order, its text and that of its parts, its gridlines, the
/// frame of its legend, its background and its border. The series past the
/// last take the looks again from the first.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "Chart", into = "Chart")]
pub struct ChartLook(
    /// A chart that has nothing but the look.
    Box<Chart>,
);

impl TryFrom<Chart> for ChartLook {
    type Error = &'static str;

    fn try_from(chart: Chart) -> Result<Self, Self::Error> {
        match chart.series.is_empty() {
            true => Err("a look has a series"),
            false => Ok(Self::first(&chart, chart.series.len())),
        }
    }
}

impl From<ChartLook> for Chart {
    fn from(look: ChartLook) -> Self {
        *look.0
    }
}

impl ChartLook {
    /// The look of a new chart, with fills of its own; none without one.
    pub fn of_fills(fills: Vec<SeriesFill>) -> Option<Self> {
        let mut chart = bare();
        for (n, fill) in fills.into_iter().enumerate() {
            let own = SeriesStyle::nth(n);
            chart.series.push(SeriesStyle { fill, ..own });
        }
        chart.try_into().ok()
    }

    /// The look of a chart with those of all its series, also of the ones that
    /// it would have with more data.
    pub fn of(chart: &Chart) -> Self {
        let count = chart.series_count().max(chart.series.len());
        Self::first(chart, count.max(LOOKS))
    }

    /// The look of a chart with those of the series that it draws.
    pub fn of_shown(chart: &Chart) -> Self {
        Self::first(chart, chart.series_count().max(1))
    }

    /// The look of a chart with those of its first series.
    fn first(chart: &Chart, count: usize) -> Self {
        let mut look = bare();
        look.series = (0..count).map(|s| chart.style(s)).collect();
        wear(&mut look, chart);
        for style in &mut look.series {
            *style = SeriesStyle::nth(0).in_look_of(style);
        }
        Self(Box::new(look))
    }

    /// The pictures that fill its parts, in the order of [`Chart::pictures`].
    pub fn pictures(&self) -> impl Iterator<Item = &desk_table::Picture> {
        self.0.pictures()
    }

    /// The fill of the nth series.
    pub fn fill(&self, n: usize) -> &SeriesFill {
        &self.series(n).fill
    }

    /// Gives the series other fills, which they take in order.
    pub fn set_fills(&mut self, fills: &[SeriesFill]) {
        for (style, fill) in self.0.series.iter_mut().zip(fills.iter().cycle()) {
            style.fill = fill.clone();
        }
    }

    /// The look of the nth series.
    fn series(&self, n: usize) -> &SeriesStyle {
        &self.0.series[n % self.0.series.len()]
    }

    /// Gives a chart this look, and keeps the rest of it. The series that it
    /// may get later have theirs too.
    pub fn apply_to(&self, chart: &mut Chart) {
        wear(chart, &self.0);
        let count = chart.series_count().max(chart.series.len());
        chart.series = (0..count.max(self.0.series.len()))
            .map(|n| chart.style(n).in_look_of(self.series(n)))
            .collect();
    }

    /// Whether a chart looks so.
    pub fn fits(&self, chart: &Chart) -> bool {
        let own = Self::of_shown(chart);
        let mut same = Self::first(&self.0, 1);
        same.0.series = (0..own.0.series.len())
            .map(|n| self.series(n).clone())
            .collect();
        same == own
    }
}

/// A chart that shows nothing.
fn bare() -> Chart {
    let mut bare = Chart::new(ChartKind::Column);
    bare.data = ChartData::default();
    bare.series.clear();
    bare
}

impl SeriesStyle {
    /// This series in the look of another. What it draws stays: its labels, its
    /// error bars, its trendline, whether a line joins its points and how, its
    /// axis and how far a slice is out.
    fn in_look_of(&self, look: &Self) -> Self {
        let own = self.clone();
        Self {
            curved: own.curved,
            no_line: own.no_line,
            second_axis: own.second_axis,
            connect: own.connect,
            labels: ValueLabels {
                text: look.labels.text.clone(),
                ..own.labels
            },
            errors: own.errors,
            x_errors: own.x_errors,
            trend: own.trend,
            kind: own.kind,
            explode: own.explode,
            ..look.clone()
        }
    }
}

/// Gives a chart the look of another, but for that of its series. Every part of
/// it takes a text from there (B-013).
fn wear(chart: &mut Chart, look: &Chart) {
    chart.clear_part_text();
    chart.text = look.text.clone();
    chart.part_text = look.part_text.clone();
    chart.background = look.background.clone();
    chart.border = look.border;
    chart.group_shadow = look.group_shadow;
    chart.pie.group_shadow = look.pie.group_shadow;
    chart.corner_radius = look.corner_radius;
    chart.outside_corners_only = look.outside_corners_only;
    chart.legend_look = LegendLook {
        place: chart.legend_look.place,
        ..look.legend_look.clone()
    };
    for (own, new) in [
        (&mut chart.value_axis, &look.value_axis),
        (&mut chart.value_axis2, &look.value_axis2),
        (&mut chart.x_axis, &look.x_axis),
    ] {
        own.grid = new.grid;
        own.minor_grid = new.minor_grid;
    }
    chart.category_axis.grid = look.category_axis.grid;
    chart.category_axis.radial = look.category_axis.radial;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ChartPart, Collection, ErrorBars, Symbol};
    use desk_table::{Border, Rgba};

    /// A column chart with a look of its own.
    fn dressed() -> Chart {
        let mut chart = Chart::new(ChartKind::Column);
        let red = Border::solid(2_000, Rgba::rgb(0xe0, 0x1b, 0x24));
        chart.border = Some(red);
        chart.value_axis.grid.line = red;
        chart.corner_radius = 20;
        chart.legend_look.stroke = Some(red);
        chart.change_text(ChartPart::Title, |text| text.bold = true);
        let styles = chart.styles_mut();
        styles[0].shadow = true;
        styles[1].opacity = 40;
        styles[1].labels.show = true;
        chart
    }

    /// T127, C5-chart-styles AC-1 and AC-2.
    #[test]
    fn t127_a_look_goes_from_a_chart_to_another() {
        let from = dressed();
        let look = ChartLook::of(&from);
        for kind in ChartKind::ALL {
            let mut to = Chart::new(kind);
            to.title = Some("Sales".into());
            to.legend_look.place = Some([desk_table::Num(0.5); 3]);
            to.styles_mut()[0].errors = Some(ErrorBars::new(crate::ErrorAmount::StandardError));
            let before = to.clone();
            assert!(!look.fits(&to), "{kind:?}");
            look.apply_to(&mut to);
            assert!(look.fits(&to), "{kind:?}");
            assert_eq!(to.border, from.border);
            assert_eq!(to.value_axis.grid, from.value_axis.grid);
            assert_eq!((to.corner_radius, to.style(1).opacity), (20, 40));
            assert!(to.style(0).shadow && to.part_text.title.is_some());
            // What it draws stays.
            assert_eq!((&to.data, &to.title), (&before.data, &before.title));
            assert_eq!(to.legend_look.place, before.legend_look.place);
            assert_eq!(to.style(0).errors, before.style(0).errors);
            assert!(!to.style(1).labels.show, "{kind:?}");
        }
    }

    /// T127, C5-chart-styles AC-3 and AC-4.
    #[test]
    fn t127_a_look_has_all_the_series_or_those_shown() {
        let mut chart = dressed();
        // A look for a series that it does not draw.
        let mut hidden = SeriesStyle::nth(2);
        hidden.symbol = Symbol::Diamond;
        chart.series.push(hidden);
        let (all, shown) = (ChartLook::of(&chart), ChartLook::of_shown(&chart));
        assert_eq!(all.fill(3), &Collection::Default.fill(3));
        assert_eq!(shown.fill(3), shown.fill(1), "from the first again");
        let mut more = Chart::new(ChartKind::Column);
        all.apply_to(&mut more);
        more.data.insert_row(2, "Region 3".into());
        assert_eq!(more.style(2).symbol, Symbol::Diamond);
        assert!(all.fits(&more));
        let mut more = Chart::new(ChartKind::Column);
        more.data.insert_row(2, "Region 3".into());
        shown.apply_to(&mut more);
        assert!(more.style(2).shadow, "as the first");
    }

    /// T127, C5-chart-styles AC-1.
    #[test]
    fn t127_a_look_is_kept_as_a_chart_without_data() {
        let look = ChartLook::of(&dressed());
        let text = serde_json::to_string(&look).unwrap();
        assert!(!text.contains("Region"));
        assert_eq!(serde_json::from_str::<ChartLook>(&text).unwrap(), look);
        let mut none: serde_json::Value = serde_json::from_str(&text).unwrap();
        none["series"] = serde_json::json!([]);
        assert!(serde_json::from_value::<ChartLook>(none).is_err());
        assert!(ChartLook::of_fills(Vec::new()).is_none());
    }
}
