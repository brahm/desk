// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Style tab, which is there while series or slices are chosen: their
//! fill, their outline, their symbols, the line that joins their points and
//! their shadow.

use desk_model::Fill;
use desk_model::chart::{Chart, ChartKind, RadarStyle, SeriesFill, SeriesKind};
use desk_model::table::{Border, Rgba};

use super::controls::NO_FILL;
use super::series_tab::{
    Series, has_marks, is_joined, is_marked, line_rows, style_of, symbol_rows,
};
use super::shadow::{self, Cast, Shown};
use crate::i18n::n_;
use crate::rows;

/// The outline that a series or a symbol gets when it is turned on.
const OUTLINE: Border = Border::solid(1_000, Rgba::BLACK);

/// What takes the outline away.
const NONE: &str = n_("None");

/// The groups of the tab.
pub(super) fn groups(series: &Series) -> [rows::Group; 5] {
    [
        fill(series),
        outline(series),
        symbol(series),
        connection(series),
        cast(series),
    ]
}

/// A group of what each of the chosen series has.
fn of_each(
    series: &Series,
    title: &str,
    has: impl Fn(&Chart, usize) -> bool + 'static,
) -> rows::Group {
    let chosen = series.chosen.clone();
    series.controls.group(title, move |chart| {
        let own = chosen.own(chart);
        !own.is_empty() && own.into_iter().all(|s| has(chart, s))
    })
}

/// What a row shows of the chosen series: of the first, when they are several.
fn get<T>(
    series: &Series,
    of: impl Fn(&Chart, usize) -> T + 'static,
) -> impl Fn(&Chart) -> Option<T> + 'static {
    let chosen = series.chosen.clone();
    move |chart| Some(of(chart, *chosen.own(chart).first()?))
}

/// What a row changes in the chosen series.
fn set<T: Clone>(
    series: &Series,
    of: impl Fn(&mut Chart, usize, T) + 'static,
) -> impl Fn(&mut Chart, T) + 'static {
    let chosen = series.chosen.clone();
    move |chart, value| {
        for s in chosen.own(chart) {
            of(chart, s, value.clone());
        }
    }
}

/// Whether a series is a surface: a bar, an area, a slice, a bubble, or the
/// ribbon of a line in 3D.
fn is_filled(chart: &Chart, s: usize) -> bool {
    match chart.kind {
        ChartKind::Radar => chart.radar.style != RadarStyle::Line,
        ChartKind::Scatter => false,
        _ => chart.three_d || chart.drawn_as(s) != SeriesKind::Line,
    }
}

/// Whether a series has an outline: in 3D, only one that it got in 2D.
fn is_outlined(chart: &Chart, s: usize) -> bool {
    let flat = !chart.three_d || chart.outline(&chart.style(s)).is_some();
    flat && is_filled(chart, s) && chart.kind != ChartKind::Radar
}

/// Whether a line joins the points of a series, which a radar has with its
/// areas or without them.
fn is_lined(chart: &Chart, s: usize) -> bool {
    is_joined(chart, s) && (chart.kind != ChartKind::Radar || chart.radar.style != RadarStyle::Area)
}

fn fill(series: &Series) -> rows::Group {
    const NAME: &str = n_("Fill");
    let group = of_each(series, NAME, is_filled);
    series.controls.fill(
        &group,
        [NAME, NO_FILL],
        NAME,
        get(series, |chart, s| chart.style(s).fill.as_fill()),
        set(series, |chart, s, fill: Option<Fill>| {
            style_of(chart, s).fill = SeriesFill::from(fill);
        }),
    );
    // Of iWork '09, where that of iWork 16.0 is only in a color.
    const OPACITY: &str = n_("Opacity");
    let own = get(series, |chart, s| {
        is_filled(chart, s).then(|| f64::from(chart.style(s).opacity))
    });
    let opacity = series.controls.slider(
        OPACITY,
        (0.0, 100.0),
        OPACITY,
        move |chart| own(chart)?,
        set(series, |chart, s, share: f64| {
            style_of(chart, s).opacity = share.round() as u8;
        }),
    );
    group.add(opacity.row());
    group
}

fn outline(series: &Series) -> rows::Group {
    const NAME: &str = n_("Stroke");
    let group = of_each(series, NAME, is_outlined);
    series.controls.line(
        &group,
        [NAME, n_("Stroke Color"), n_("Stroke Width")],
        Some(NONE),
        NAME,
        get(series, |chart, s| chart.outline(&chart.style(s))),
        set(series, |chart, s, change: crate::table_lines::Change| {
            let line = chart.outline(&chart.style(s));
            chart.set_outline(s, change.of(line, OUTLINE));
        }),
    );
    group
}

fn symbol(series: &Series) -> rows::Group {
    const NAME: &str = n_("Data Symbol");
    let group = of_each(series, NAME, has_marks);
    symbol_rows(series, &group);
    let marked = |chart: &Chart, s: usize| is_marked(chart, s, &chart.style(s));
    let own = get(series, move |chart, s| {
        let fill = chart.style(s).symbol_fill;
        let fill = fill.map(|fill| fill.as_fill().unwrap_or(Fill::NOTHING));
        marked(chart, s).then_some(fill)
    });
    series.controls.fill(
        &group,
        [n_("Symbol Fill"), n_("Color of the Series")],
        NAME,
        move |chart| own(chart)?,
        set(series, |chart, s, fill: Option<Fill>| {
            style_of(chart, s).symbol_fill = fill.map(|fill| SeriesFill::from(Some(fill)));
        }),
    );
    let own = get(series, move |chart, s| {
        marked(chart, s).then_some(chart.style(s).symbol_stroke)
    });
    series.controls.line(
        &group,
        [
            n_("Symbol Stroke"),
            n_("Symbol Stroke Color"),
            n_("Symbol Stroke Width"),
        ],
        Some(NONE),
        NAME,
        move |chart| own(chart)?,
        set(series, |chart, s, change: crate::table_lines::Change| {
            let line = &mut style_of(chart, s).symbol_stroke;
            *line = change.of(*line, OUTLINE);
        }),
    );
    group
}

fn connection(series: &Series) -> rows::Group {
    const NAME: &str = n_("Connection Lines");
    let group = of_each(series, n_("Connection Line"), is_lined);
    line_rows(series, &group);
    let own = get(series, |chart, s| {
        // A scatter chart says No Line in the row above.
        let line = chart.line(&chart.style(s));
        (chart.kind != ChartKind::Scatter || line.is_some()).then_some(line)
    });
    series.controls.line(
        &group,
        [n_("Line"), n_("Line Color"), n_("Line Width")],
        Some(NONE),
        NAME,
        move |chart| own(chart)?,
        set(series, |chart, s, change: crate::table_lines::Change| {
            let mut style = chart.style(s);
            (style.no_line, style.connect) = (false, true);
            // The line that comes back looks as it did.
            let was = chart.line(&style).unwrap_or(OUTLINE);
            let line = chart.line(&chart.style(s));
            chart.set_line(s, change.of(line, was));
        }),
    );
    group
}

fn cast(series: &Series) -> rows::Group {
    let group = of_each(series, n_("Shadow"), |chart, _| {
        !(chart.three_d && chart.kind == ChartKind::Pie)
    });
    let shown = get(series, |chart, s| {
        let style = chart.style(s);
        Shown {
            cast: if style.shadow { Cast::Each } else { Cast::None },
            together: false,
            look: style.shadow_look,
            differs: false,
        }
    });
    let change = set(series, |chart, s, change: shadow::Change| {
        // A series with a shadow of its own leaves the one they cast together.
        (chart.group_shadow, chart.pie.group_shadow) = (false, false);
        let style = style_of(chart, s);
        if let shadow::Change::Cast(cast) = change {
            style.shadow = cast != Cast::None;
        }
        change.of(&mut style.shadow_look);
    });
    shadow::add_rows(&series.controls, &group, shown, change);
    group
}
