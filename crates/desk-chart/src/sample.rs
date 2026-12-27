// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The sample of the points of a large chart that is drawn (T119).

use std::collections::BTreeSet;

use crate::model::{Chart, ChartData, ChartKind};

/// How many categories a chart draws at most: more than there are pixels
/// across it on most screens.
const MOST_CATEGORIES: usize = 2_000;

/// How many points of all its series a chart draws, unless they are so many
/// that each has [`LEAST_CATEGORIES`].
const MOST_POINTS: usize = 20_000;

/// How many categories the sample of a chart of many series has at least.
const LEAST_CATEGORIES: usize = 100;

impl Chart {
    /// Whether it is a column, bar, line or area chart with so many points that
    /// a sample of them is drawn.
    pub fn is_sampled(&self) -> bool {
        self.sample_size().is_some()
    }

    fn sample_size(&self) -> Option<usize> {
        let kind = self.kind;
        let of_these = !(kind.is_round() || kind.has_x_values() || kind == ChartKind::Radar);
        if !of_these || self.shown_data_set().is_some() {
            return None;
        }
        let of_each = MOST_POINTS / self.series_count().max(1);
        let size = of_each.clamp(LEAST_CATEGORIES, MOST_CATEGORIES);
        (self.category_count() > size).then_some(size)
    }

    /// The categories that are drawn, in order, when they are a sample: the
    /// first, the last, and some of the parts that the chart is cut in, which
    /// have as many categories each. A part gives those
    /// with the lowest and the highest value of each series, or of each stack,
    /// and others at even steps, as many as any other part. When the series are
    /// so many that not even one part has room for that, a part gives the lowest
    /// and the highest value of all of them.
    pub(crate) fn sample(&self) -> Option<Vec<usize>> {
        let size = self.sample_size()?;
        let count = self.category_count();
        let mut tracks = self.tracks();
        if tracks.len() * 2 > size - 2 {
            tracks = envelope(&tracks, count);
        }
        let of_part = tracks.len() * 2;
        let last = count - 1;
        if of_part == 0 {
            return Some((0..size).map(|i| i * last / (size - 1)).collect());
        }
        let parts = (size - 2) / of_part;
        let mut kept = BTreeSet::from([0, last]);
        for part in 0..parts {
            let (from, to) = (part * count / parts, (part + 1) * count / parts);
            let mut own = BTreeSet::new();
            for track in &tracks {
                let values = (from..to).filter_map(|c| Some((c, (*track.get(c)?)?)));
                let by_value = |a: &(usize, f64), b: &(usize, f64)| a.1.total_cmp(&b.1);
                own.extend(values.clone().min_by(by_value).map(|(c, _)| c));
                own.extend(values.max_by(by_value).map(|(c, _)| c));
            }
            let even = (0..of_part).map(|i| from + i * (to - from) / of_part);
            for c in even.chain(from..to) {
                if own.len() >= of_part {
                    break;
                }
                own.insert(c);
            }
            kept.extend(own);
        }
        Some(kept.into_iter().collect())
    }

    /// The values whose ends a sample keeps, by category: those of each series,
    /// or how far each stack goes up and down.
    fn tracks(&self) -> Vec<Vec<Option<f64>>> {
        let (series, count) = (self.series_count(), self.category_count());
        if !self.kind.is_stacked() {
            let values = |s| (0..count).map(|c| self.value(s, c)).collect();
            return (0..series).map(values).collect();
        }
        let ends = |up: bool| {
            let end = |c| {
                let own = (0..series).filter_map(|s| self.value(s, c));
                Some(own.filter(|v| (*v >= 0.0) == up).sum())
            };
            (0..count).map(end).collect()
        };
        vec![ends(true), ends(false)]
    }

    /// The chart with some of its categories alone.
    pub(crate) fn with_categories(&self, kept: &[usize]) -> Self {
        let data = &self.data;
        let rows = |c: &usize| data.values.get(*c).cloned().unwrap_or_default();
        let part = |names: &[String]| -> Vec<String> {
            let name = |c: &usize| names.get(*c).cloned().unwrap_or_default();
            kept.iter().map(name).collect()
        };
        let own = if self.series_in_rows {
            let row = |row: &Vec<_>| {
                let value = |c: &usize| row.get(*c).copied().flatten();
                kept.iter().map(value).collect()
            };
            ChartData {
                rows: data.rows.clone(),
                cols: part(&data.cols),
                values: data.values.iter().map(row).collect(),
                formats: data.formats.clone(),
            }
        } else {
            ChartData {
                rows: part(&data.rows),
                cols: data.cols.clone(),
                values: kept.iter().map(rows).collect(),
                formats: data.formats.clone(),
            }
        };
        let mut chart = self.clone();
        chart.data = own;
        chart
    }
}

/// The lowest and the highest value of all the tracks in each category.
fn envelope(tracks: &[Vec<Option<f64>>], count: usize) -> Vec<Vec<Option<f64>>> {
    let ends = |pick: fn(f64, f64) -> f64| {
        let end = |c| tracks.iter().filter_map(|t| *t.get(c)?).reduce(pick);
        (0..count).map(end).collect()
    };
    vec![ends(f64::min), ends(f64::max)]
}

#[cfg(test)]
mod tests {
    use desk_table::{Locale, Num};

    use super::*;
    use crate::model::{
        ErrorAmount, ErrorBars, ReferenceKind, ReferenceLine, TrendKind, Trendline,
    };
    use crate::{Drawing, Mark, draw, rough_width, stats};

    /// A chart of some series in columns, whose value in each category is
    /// given.
    fn large(
        kind: ChartKind,
        series: usize,
        count: usize,
        value: fn(usize, usize) -> f64,
    ) -> Chart {
        let mut chart = Chart::new(kind);
        chart.series_in_rows = false;
        chart.data = ChartData {
            rows: (0..count).map(|c| format!("c{c}")).collect(),
            cols: (0..series).map(|s| format!("s{s}")).collect(),
            values: (0..count)
                .map(|c| (0..series).map(|s| Some(Num(value(s, c)))).collect())
                .collect(),
            formats: Vec::new(),
        };
        chart
    }

    /// Small waves, with one peak and one valley in each of two series.
    fn waves(s: usize, c: usize) -> f64 {
        match (s, c) {
            (0, 7_001) => 90.0,
            (1, 7_002) => -80.0,
            (1, 3_333) => 70.0,
            _ => ((c * 7 + s) % 10) as f64,
        }
    }

    fn drawing(chart: &Chart) -> Drawing {
        draw(chart, 400.0, 300.0, &rough_width, &Locale::en_us())
    }

    /// T119 AC-1, T119 AC-3: which charts draw a sample, and how large it is.
    #[test]
    fn t119_a_large_chart_draws_a_sample() {
        let kinds = [
            ChartKind::Column,
            ChartKind::Bar,
            ChartKind::Line,
            ChartKind::Area,
            ChartKind::StackedColumn,
            ChartKind::StackedArea,
            ChartKind::Mixed,
            ChartKind::TwoAxis,
        ];
        for kind in kinds {
            assert!(!large(kind, 2, 2_000, waves).is_sampled());
            let chart = large(kind, 2, 10_000, waves);
            let kept = chart.sample().unwrap();
            assert!((1_990..=2_000).contains(&kept.len()), "{kind:?}");
            assert!(kept.is_sorted_by(|a, b| a < b));
            assert_eq!((kept[0], kept.last()), (0, Some(&9_999)));
            let hits = drawing(&chart).hits;
            // The legend has one for each series too.
            assert!((1..=4_002).contains(&hits.len()), "{kind:?} {}", hits.len());
            assert_eq!(chart.category_count(), 10_000);
        }
        for (series, size) in [(20, 1_000), (100, 200), (400, 100)] {
            let chart = large(ChartKind::Column, series, 2_500, waves);
            let kept = chart.sample().unwrap().len();
            assert!(kept <= size && kept * 10 > size * 9, "{series} {kept}");
        }
        for kind in [ChartKind::Scatter, ChartKind::Pie, ChartKind::Radar] {
            assert!(!large(kind, 2, 10_000, waves).is_sampled());
        }
        let mut one = large(ChartKind::Column, 2, 10_000, waves);
        one.interactive = Some(crate::Interactive::default());
        assert!(!one.is_sampled());
        // The same with the series in rows.
        let mut rows = large(ChartKind::Line, 10_000, 2, |s, c| waves(c, s));
        rows.series_in_rows = true;
        let columns = large(ChartKind::Line, 2, 10_000, waves);
        assert_eq!(rows.sample(), columns.sample());
        assert_eq!(drawing(&rows).hits.len(), drawing(&columns).hits.len());
    }

    /// T119 AC-2: no peak is lost, of a series or of a stack.
    #[test]
    fn t119_a_sample_keeps_the_peaks() {
        let kept = large(ChartKind::Line, 2, 10_000, waves).sample().unwrap();
        for peak in [7_001, 7_002, 3_333] {
            assert!(kept.contains(&peak), "{peak}");
        }
        // With more series than a part has room for, those of all of them.
        for series in [98, 99, 100, 400] {
            let chart = large(ChartKind::Line, series, 10_000, waves);
            let kept = chart.sample().unwrap();
            for peak in [7_001, 7_002, 3_333] {
                assert!(kept.contains(&peak), "{peak} of {series}");
            }
        }
        // In this stack the highest sum is of no highest value.
        let stack = large(ChartKind::StackedColumn, 2, 10_000, |s, c| match (s, c) {
            (_, 5_005) => 9.0,
            (s, c) if s == c % 2 => 10.0,
            _ => 0.0,
        });
        assert!(stack.sample().unwrap().contains(&5_005));
    }

    /// T119 AC-4: lines and bars that are computed are of all the values.
    #[test]
    fn t119_what_is_computed_is_of_all_the_values() {
        let mut chart = large(ChartKind::Column, 1, 10_000, |_, c| {
            c as f64 / 100.0 + if c == 77 { 500.0 } else { 0.0 }
        });
        chart.series = vec![chart.style(0)];
        chart.series[0].trend = Some(Trendline {
            show_equation: true,
            ..Trendline::new(TrendKind::Linear)
        });
        let deviation = ErrorAmount::StandardDeviation(Num(1.0));
        chart.series[0].errors = Some(ErrorBars::new(deviation.clone()));
        chart.value_axis.reference_lines = vec![ReferenceLine {
            kind: ReferenceKind::Average,
            name: String::new(),
            show_name: false,
            show_value: true,
            line: chart.value_axis.grid,
            text: None,
        }];
        let drawn = drawing(&chart);
        let texts: Vec<&str> = (drawn.marks.iter())
            .filter_map(|mark| match mark {
                Mark::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        let xs: Vec<f64> = (1..=10_000).map(f64::from).collect();
        let ys: Vec<f64> = (0..10_000).filter_map(|c| chart.value(0, c)).collect();
        let fit = stats::fit(TrendKind::Linear, &xs, &ys).unwrap();
        assert!(texts.contains(&fit.equation('.').as_str()), "{texts:?}");
        let average = ys.iter().sum::<f64>() / 10_000.0;
        let average = chart.value_axis.number.write(average, &Locale::en_us());
        assert!(
            texts.iter().any(|text| text.contains(&average)),
            "{average}"
        );
        // The axis is the one that all the points have.
        assert!(texts.contains(&"600"));
        // So are the error bars.
        let ys: Vec<_> = ys.into_iter().map(Some).collect();
        let (length, _) = stats::error_lengths(&deviation, &ys)[0];
        let mut fixed = chart.clone();
        fixed.series[0].errors = Some(ErrorBars::new(ErrorAmount::Fixed(Num(length))));
        assert_eq!(format!("{drawn:?}"), format!("{:?}", drawing(&fixed)));
    }

    /// T119 AC-6: an interval of the labels is of the categories of the whole
    /// chart.
    #[test]
    fn t119_labels_go_by_the_categories_of_the_whole_chart() {
        let mut chart = large(ChartKind::Column, 2, 10_000, waves);
        (chart.category_axis.every, chart.category_axis.fit) = (1_000, false);
        let drawn = drawing(&chart);
        let names = drawn.marks.iter().filter(|mark| match mark {
            Mark::Text { text, .. } => text.starts_with('c'),
            _ => false,
        });
        assert!((10..=11).contains(&names.count()));
    }

    /// T119 AC-5: a part is of the category that the chart has.
    #[test]
    fn t119_a_part_is_of_its_own_category() {
        let chart = large(ChartKind::Column, 2, 10_000, waves);
        let hits = drawing(&chart).hits;
        let tallest = hits.iter().max_by(|a, b| a.rect.3.total_cmp(&b.rect.3));
        assert_eq!(tallest.unwrap().category, Some(7_001));
    }

    #[test]
    fn t119_a_category_has_its_place_among_those_kept() {
        let place = |category| crate::draw::place_among(&[2, 4, 10], category);
        assert_eq!(place(4.0), 1.0);
        assert_eq!(place(7.0), 1.5);
        assert_eq!(place(0.0), 0.0);
        assert_eq!(place(11.0), 2.5);
    }
}
