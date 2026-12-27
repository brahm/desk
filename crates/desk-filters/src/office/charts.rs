// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The charts of the files of Office (B-366). What Office has no place for stays
//! out of the file: reference lines, sums of stacks, round corners, the lights
//! of a chart in 3D and an interactive chart, which goes with all of its data.

use desk_model::Object;
use desk_ooxml::chart::{Chart, Drawn, Group, Series};

mod read;
mod write;

pub(crate) use read::read;
pub(crate) use write::write;

/// Whether a chart goes to Office as a chart. One that is turned, flipped, seen
/// through or empty goes as a picture.
pub(crate) fn fits(object: &Object, chart: &desk_chart::Chart) -> bool {
    let turned = object.rotation != 0 || object.flip_horizontal || object.flip_vertical;
    !turned && object.style.opacity == 100 && chart.series_count() > 0
}

/// What a chart of a file takes of the room for them all: its values, as many for
/// each series as the longest has, its texts, the amounts of its error bars, and
/// the look of each series or slice.
pub(crate) fn cost(source: &Chart) -> usize {
    let series = || source.groups.iter().flat_map(|group| &group.series);
    let longest = |s: &Series| s.values.len().max(s.categories.len());
    let longest = series().map(longest).max().unwrap_or(0);
    let round = (source.groups.first())
        .is_some_and(|group| matches!(group.drawn, Drawn::Pie | Drawn::Ring(_)));
    let looks = if round { longest } else { series().count() };
    let texts = series().map(|s| {
        let names = s.categories.iter().map(String::len).sum::<usize>();
        names + s.name.as_ref().map_or(0, String::len)
    });
    // The numbers of a point.
    let numbers = |group: &Group| match group.drawn {
        Drawn::Points => 2,
        Drawn::Bubbles => 3,
        _ => 1,
    };
    let numbers = source.groups.iter().map(numbers).max().unwrap_or(1);
    // Error bars may have amounts for more points than the chart has.
    let amounts = series().flat_map(|s| &s.errors).map(|bars| {
        let desk_ooxml::chart::ErrorAmount::Each(over, under) = &bars.amount else {
            return 0;
        };
        over.len().max(under.len())
    });
    let columns = series().count().saturating_mul(numbers);
    (longest.saturating_mul(columns))
        .saturating_add(looks.saturating_mul(64))
        .saturating_add(texts.sum::<usize>() / 16)
        .saturating_add(amounts.sum())
}

/// The size of a bubble in Office for the same one in Desk: at 100% the largest
/// is a quarter of the plot across in Office, and a third in Desk.
const BUBBLES: f64 = 4.0 / 3.0;

/// How many degrees a unit of an angle of DrawingML has in one degree.
const DEGREE: i64 = 60_000;

/// How much larger than the text of the chart its title is.
const TITLE: f64 = 1.4;

/// And the labels of its values.
const LABELS: f64 = 0.9;
