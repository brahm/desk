// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Series tab: the rows of all the series of the chart, or of the one that
//! the list at its top chooses. While the series do not share a value, its row
//! says so, and a new one goes to each of them.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::chart::{
    Chart, ChartKind, ErrorAmount, ErrorBars, ErrorDirection, LabelPosition, PointPlace,
    PointValue, SeriesKind, SeriesStyle, Symbol, TrendKind, Trendline,
};
use desk_model::table::Num;

use super::controls::{Controls, Numbers};
use crate::editing::chart_series::drawn_series;
use crate::i18n::{n_, tr};
use crate::rows;

/// Where the label of a bar is. In a stack there is no outside.
const BAR_PLACES: [(LabelPosition, &str); 4] = [
    (LabelPosition::Outside, n_("Outside")),
    (LabelPosition::InsideEnd, n_("Inside End")),
    (LabelPosition::Middle, n_("Middle")),
    (LabelPosition::InsideBase, n_("Inside Base")),
];

const POINT_PLACES: [(PointPlace, &str); 9] = [
    (PointPlace::TopLeft, n_("Top Left")),
    (PointPlace::Top, n_("Top")),
    (PointPlace::TopRight, n_("Top Right")),
    (PointPlace::Left, n_("Left")),
    (PointPlace::Middle, n_("Middle")),
    (PointPlace::Right, n_("Right")),
    (PointPlace::BottomLeft, n_("Bottom Left")),
    (PointPlace::Bottom, n_("Bottom")),
    (PointPlace::BottomRight, n_("Bottom Right")),
];

/// The values of a point, by their names; only a bubble has the last.
const POINT_VALUES: [(PointValue, &str); 3] = [
    (PointValue::X, "X"),
    (PointValue::Y, "Y"),
    (PointValue::Size, n_("Size")),
];

const SYMBOLS: [(Symbol, &str); 6] = [
    (Symbol::None, n_("None")),
    (Symbol::Circle, n_("Circle")),
    (Symbol::Triangle, n_("Triangle")),
    (Symbol::InvertedTriangle, n_("Inverted Triangle")),
    (Symbol::Square, n_("Square")),
    (Symbol::Diamond, n_("Diamond")),
];

/// The kinds of trendline, in the order of [`trend_kind`].
const TRENDS: [&str; 7] = [
    n_("None"),
    n_("Linear"),
    n_("Logarithmic"),
    n_("Polynomial"),
    n_("Power"),
    n_("Exponential"),
    n_("Moving Average"),
];

const DIRECTIONS: [ErrorDirection; 3] = [
    ErrorDirection::Both,
    ErrorDirection::Positive,
    ErrorDirection::Negative,
];

/// How the length of error bars is known, in the order of [`error_index`].
const AMOUNTS: [&str; 4] = [
    n_("Fixed Value"),
    n_("Percentage"),
    n_("Standard Deviation"),
    n_("Standard Error"),
];

/// How far new error bars go, in percent of each value.
const FIRST_RANGE: f64 = 5.0;

/// The order of a new polynomial, and the period of a new moving average.
const FIRST_ORDER: u8 = 2;

fn trend_index(kind: TrendKind) -> usize {
    match kind {
        TrendKind::Linear => 1,
        TrendKind::Logarithmic => 2,
        TrendKind::Polynomial(_) => 3,
        TrendKind::Power => 4,
        TrendKind::Exponential => 5,
        TrendKind::MovingAverage(_) => 6,
    }
}

fn trend_kind(index: usize) -> Option<TrendKind> {
    Some(match index {
        1 => TrendKind::Linear,
        2 => TrendKind::Logarithmic,
        3 => TrendKind::Polynomial(FIRST_ORDER),
        4 => TrendKind::Power,
        5 => TrendKind::Exponential,
        6 => TrendKind::MovingAverage(FIRST_ORDER),
        _ => return None,
    })
}

/// The place of an amount in the menu; none for amounts of their own, which
/// come from a file.
fn error_index(amount: &ErrorAmount) -> Option<usize> {
    match amount {
        ErrorAmount::Fixed(_) => Some(0),
        ErrorAmount::Percent(_) => Some(1),
        ErrorAmount::StandardDeviation(_) => Some(2),
        ErrorAmount::StandardError => Some(3),
        ErrorAmount::Custom(_) => None,
    }
}

/// The amount at a place of the menu, of a range.
fn error_amount(index: usize, range: f64) -> ErrorAmount {
    match index {
        1 => ErrorAmount::Percent(Num(range)),
        2 => ErrorAmount::StandardDeviation(Num(range)),
        3 => ErrorAmount::StandardError,
        _ => ErrorAmount::Fixed(Num(range)),
    }
}

/// The range of an amount; none for one that has no number.
fn range(amount: &ErrorAmount) -> Option<f64> {
    match amount {
        ErrorAmount::Fixed(n) | ErrorAmount::Percent(n) | ErrorAmount::StandardDeviation(n) => {
            Some(n.0)
        }
        ErrorAmount::StandardError | ErrorAmount::Custom(_) => None,
    }
}

/// Whether trendlines, error bars and lines that join the points can be: an
/// interactive chart shows one value of a series at a time (W141).
fn is_plain(chart: &Chart) -> bool {
    !chart.three_d && chart.shown_data_set().is_none()
}

/// Whether a chart draws each series as its own look says.
fn has_kinds(chart: &Chart) -> bool {
    matches!(chart.kind, ChartKind::Mixed | ChartKind::TwoAxis)
}

fn has_bar(chart: &Chart, s: usize) -> bool {
    let flat = !chart.kind.has_x_values() && chart.kind != ChartKind::Radar;
    flat && chart.drawn_as(s) == SeriesKind::Column
}

/// Whether the points of a series are joined by a line of its own.
pub(super) fn has_line(chart: &Chart, s: usize) -> bool {
    match chart.kind {
        ChartKind::Scatter | ChartKind::Radar => true,
        _ => chart.drawn_as(s) == SeriesKind::Line,
    }
}

/// Whether the points of a series can have marks.
pub(super) fn has_marks(chart: &Chart, s: usize) -> bool {
    !chart.three_d && (has_line(chart, s) || chart.drawn_as(s) == SeriesKind::Area)
}

/// The mark of a series, which an area has apart.
fn mark_of(chart: &Chart, style: &SeriesStyle, s: usize) -> Symbol {
    match chart.drawn_as(s) {
        SeriesKind::Area => style.area_symbol,
        _ => style.symbol,
    }
}

/// The rows that can show that the series differ.
trait Differs: rows::Row + Clone + 'static {
    fn differ(&self, differ: bool);
}

impl Differs for rows::SwitchRow {
    fn differ(&self, differ: bool) {
        self.set_different(differ);
    }
}

impl Differs for rows::ComboRow {
    fn differ(&self, differ: bool) {
        self.set_different(differ);
    }
}

impl Differs for rows::SpinRow {
    fn differ(&self, differ: bool) {
        self.set_different(differ);
    }
}

/// What changes a chart by the value of a row.
type Set<T> = Box<dyn Fn(&mut Chart, T)>;

/// The series that the rows show, none for all: those chosen in the document.
#[derive(Clone, Default)]
pub(super) struct Chosen(Rc<RefCell<Vec<usize>>>);

impl Chosen {
    /// Shows the series chosen now.
    pub(super) fn follow(&self, series: Vec<usize>) {
        self.0.replace(series);
    }

    /// The series chosen, of those that the chart draws; none for all.
    pub(super) fn own(&self, chart: &Chart) -> Vec<usize> {
        let mut own = drawn_series(chart);
        own.retain(|s| self.0.borrow().contains(s));
        own
    }

    /// The series that the rows show.
    pub(super) fn of(&self, chart: &Chart) -> Vec<usize> {
        let own = self.own(chart);
        match own.is_empty() {
            true => drawn_series(chart),
            false => own,
        }
    }

    /// Whether all the series are chosen, as the whole chart.
    pub(super) fn is_all(&self, chart: &Chart) -> bool {
        self.own(chart).is_empty()
    }
}

/// The rows of the tab, and the series that they show.
pub(super) struct Series {
    pub(super) controls: Rc<Controls>,
    pub(super) chosen: Chosen,
}

impl Series {
    /// What a row shows of each series that has it.
    pub(super) fn all<T, F>(&self, get: F) -> impl Fn(&Chart) -> Vec<T> + Clone + use<T, F>
    where
        F: Fn(&Chart, usize, &SeriesStyle) -> Option<T> + Clone,
    {
        let own = self.chosen.clone();
        move |chart| {
            let chosen = own.of(chart).into_iter();
            chosen
                .filter_map(|s| get(chart, s, &chart.style(s)))
                .collect()
        }
    }

    /// What a row changes in each of the series that have it.
    fn each<T: 'static, U: Clone + 'static>(
        &self,
        get: impl Fn(&Chart, usize, &SeriesStyle) -> Option<T> + 'static,
        set: impl Fn(&mut Chart, usize, U) + 'static,
    ) -> Set<U> {
        let own = self.chosen.clone();
        Box::new(move |chart, value| {
            for s in own.of(chart) {
                if get(chart, s, &chart.style(s)).is_some() {
                    set(chart, s, value.clone());
                }
            }
        })
    }

    /// Has a row say when the series have different values.
    fn shared<T: PartialEq + 'static, R: Differs>(
        &self,
        row: R,
        get: impl Fn(&Chart, usize, &SeriesStyle) -> Option<T> + Clone + 'static,
    ) -> R {
        let (all, shown) = (self.all(get), row.clone());
        self.controls.on_show(move |chart| {
            let values = all(chart);
            shown.differ(values.iter().any(|value| Some(value) != values.first()));
        });
        row
    }

    pub(super) fn switch(
        &self,
        title: &str,
        name: &'static str,
        get: impl Fn(&Chart, usize, &SeriesStyle) -> Option<bool> + Clone + 'static,
        set: impl Fn(&mut SeriesStyle, bool) + 'static,
    ) -> rows::SwitchRow {
        self.switch_of(title, name, get, move |chart, s, on| {
            set(style_of(chart, s), on);
        })
    }

    /// A switch of more than the look of each series.
    pub(super) fn switch_of(
        &self,
        title: &str,
        name: &'static str,
        get: impl Fn(&Chart, usize, &SeriesStyle) -> Option<bool> + Clone + 'static,
        set: impl Fn(&mut Chart, usize, bool) + 'static,
    ) -> rows::SwitchRow {
        let all = self.all(get.clone());
        let set = self.each(get.clone(), set);
        let row = self
            .controls
            .switch(title, name, move |chart| first(all(chart)), set);
        self.shared(row, get)
    }

    fn combo(
        &self,
        title: &str,
        items: &[&str],
        name: &'static str,
        get: impl Fn(&Chart, usize, &SeriesStyle) -> Option<usize> + Clone + 'static,
        set: impl Fn(&mut Chart, usize, usize) + 'static,
    ) -> rows::ComboRow {
        let all = self.all(get.clone());
        let set = self.each(get.clone(), set);
        let row = self
            .controls
            .combo(title, items, name, move |chart| first(all(chart)), set);
        self.shared(row, get)
    }

    fn spin(
        &self,
        title: &str,
        numbers: &Numbers,
        name: &'static str,
        get: impl Fn(&Chart, usize, &SeriesStyle) -> Option<f64> + Clone + 'static,
        set: impl Fn(&mut SeriesStyle, f64) + 'static,
    ) -> rows::SpinRow {
        let (all, each) = (self.all(get.clone()), get.clone());
        let set = self.each(each, move |chart, s, value| set(style_of(chart, s), value));
        let row = self
            .controls
            .spin(title, numbers, name, move |chart| first(all(chart)), set);
        self.shared(row, get)
    }

    pub(super) fn slider(
        &self,
        title: &str,
        reach: (f64, f64),
        name: &'static str,
        get: impl Fn(&Chart, usize, &SeriesStyle) -> Option<f64> + Clone + 'static,
        set: impl Fn(&mut SeriesStyle, f64) + 'static,
    ) -> Rc<rows::SliderRow> {
        let all = self.all(get.clone());
        let set = self.each(get, move |chart, s, value| set(style_of(chart, s), value));
        let read = all.clone();
        let row = self
            .controls
            .slider(title, reach, name, move |chart| first(read(chart)), set);
        let shown = row.clone();
        self.controls.on_show(move |chart| {
            let values = all(chart);
            if let Some(first) = values.first() {
                shown.show_shared(*first, values.iter().all(|value| value == first));
            }
        });
        row
    }
}

fn first<T>(all: Vec<T>) -> Option<T> {
    all.into_iter().next()
}

pub(super) fn style_of(chart: &mut Chart, s: usize) -> &mut SeriesStyle {
    &mut chart.styles_mut()[s]
}

/// The groups of the tab, after the list of the series and their cells.
pub(super) fn groups(series: &Series) -> [rows::Group; 10] {
    let controls = &series.controls;
    let bubble = |chart: &Chart| chart.kind == ChartKind::Bubble;
    let points = |chart: &Chart| chart.kind.has_x_values();
    [
        value_labels(series, n_("Bubble Labels"), true, true),
        controls_of_bubbles(controls, bubble),
        value_labels(series, n_("Value Labels"), false, true),
        summary_labels(controls, true),
        data_symbols(series),
        connection_lines(series),
        trendlines(series),
        error_bars(series, n_("X Axis Error Bars"), true, points),
        error_bars(series, n_("Y Axis Error Bars"), false, points),
        error_bars(series, n_("Error Bars"), false, move |chart| !points(chart)),
    ]
}

/// What a series is called in a chart of a kind: one, all of them, and many.
pub(super) fn called(kind: ChartKind) -> [&'static str; 3] {
    match kind {
        ChartKind::Pie => [n_("Wedge"), n_("All Wedges"), n_("Wedges")],
        ChartKind::Donut => [n_("Segment"), n_("All Segments"), n_("Segments")],
        _ => [n_("Series"), n_("All Series"), n_("Series")],
    }
}

/// The list of the series, and what only one of them has: the first group of
/// this tab and of that of the slices of a pie.
pub(super) fn choice(series: &Series) -> rows::Group {
    let controls = &series.controls;
    let which = rows::ComboRow::builder()
        .model(&gtk::StringList::new(&[]))
        .build();
    let names = RefCell::new(Vec::new());
    let (own, shown) = (series.chosen.clone(), which.clone());
    controls.on_show(move |chart| {
        let all = drawn_series(chart);
        let [name, every, _] = called(chart.kind);
        shown.set_title(&tr(name));
        let mut new = vec![tr(every)];
        new.extend(all.iter().map(|s| chart.series_name(*s).to_owned()));
        if *names.borrow() != new {
            shown.set_names(&new);
            names.replace(new);
        }
        let own = own.own(chart);
        let place = all.iter().position(|s| Some(s) == own.first());
        shown.set_selected(place.map_or(0, |place| place as u32 + 1));
        shown.set_different(own.len() > 1);
    });
    let chosen = series.chosen.clone();
    let editor = controls.editor();
    let choose = controls.looks(move |chart, place: u32| {
        let Some(editor) = editor() else { return };
        let before = (place as usize).checked_sub(1);
        let own = before.and_then(|place| drawn_series(chart).get(place).copied());
        editor.choose_series(own.into_iter().collect());
        chosen.follow(editor.chosen_series());
    });
    which.connect_selected_notify(move |row| choose(row.selected()));

    let group = rows::Group::new();
    let widget = group.widget().clone();
    controls.on_show(move |chart| widget.set_title(&tr(called(chart.kind)[2])));
    group.add(&which);
    const KINDS: [SeriesKind; 3] = [SeriesKind::Column, SeriesKind::Line, SeriesKind::Area];
    let one = |has: fn(&Chart) -> bool| {
        let own = series.chosen.clone();
        move |chart: &Chart| own.own(chart).first().copied().filter(|_| has(chart))
    };
    let (kind, own) = (one(has_kinds), one(has_kinds));
    group.add(&controls.buttons(
        n_("Show Series As"),
        &[
            (n_("Columns"), n_("Columns")),
            (n_("Lines"), n_("Lines")),
            (n_("Area"), n_("Area")),
        ],
        n_("Show Series As"),
        move |chart| {
            let drawn = chart.drawn_as(kind(chart)?);
            KINDS.iter().position(|kind| *kind == drawn)
        },
        move |chart, at| {
            if let (Some(s), Some(kind)) = (own(chart), KINDS.get(at)) {
                style_of(chart, s).kind = *kind;
            }
        },
    ));
    let two_axes = |chart: &Chart| chart.kind == ChartKind::TwoAxis;
    let (axis, own) = (one(two_axes), one(two_axes));
    group.add(&controls.buttons(
        n_("Plot On"),
        &[("Y1", n_("Value (Y1)")), ("Y2", n_("Value (Y2)"))],
        n_("Plot On"),
        move |chart| Some(usize::from(chart.on_second_axis(axis(chart)?))),
        move |chart, at| {
            if let Some(s) = own(chart) {
                style_of(chart, s).second_axis = Some(at == 1);
            }
        },
    ));
    group
}

/// The groups of the labels of a series, for the Labels tab.
pub(super) fn label_groups(series: &Series) -> [rows::Group; 2] {
    [
        value_labels(series, n_("Bubble Labels"), true, false),
        value_labels(series, n_("Value Labels"), false, false),
    ]
}

/// The value labels of the series, or those of bubbles, with the row that shows
/// them or not.
fn value_labels(
    series: &Series,
    title: &'static str,
    of_bubbles: bool,
    switch: bool,
) -> rows::Group {
    const NAME: &str = n_("Value Labels");
    let controls = &series.controls;
    let group = controls.group(title, move |chart| {
        (chart.kind == ChartKind::Bubble) == of_bubbles
    });
    group.add(&series.switch(
        n_("Show Series Names"),
        NAME,
        |chart, _, style| {
            let points = chart.kind.has_x_values();
            points.then_some(style.labels.series_name)
        },
        |style, on| style.labels.series_name = on,
    ));
    // In a chart of points it is one of the two lines of a label.
    let show = |title, points: bool| {
        series.switch(
            title,
            NAME,
            move |chart, _, style| {
                (chart.kind.has_x_values() == points).then_some(style.labels.show)
            },
            |style, on| style.labels.show = on,
        )
    };
    group.add(&show(n_("Values"), true));
    if switch {
        group.add(&show(NAME, false));
    }
    let values = &POINT_VALUES[..if of_bubbles { 3 } else { 2 }];
    group.add(&series.combo(
        n_("Value Shown"),
        &values.iter().map(|(_, name)| *name).collect::<Vec<_>>(),
        NAME,
        |chart, _, style| {
            let bubble = chart.kind == ChartKind::Bubble;
            let first = if bubble {
                PointValue::Size
            } else {
                PointValue::Y
            };
            let shown = style.labels.value.unwrap_or(first);
            let at = POINT_VALUES.iter().position(|(own, _)| *own == shown);
            at.filter(|_| chart.kind.has_x_values() && style.labels.show)
        },
        |chart, s, at| style_of(chart, s).labels.value = Some(POINT_VALUES[at].0),
    ));
    let own = series.chosen.clone();
    controls.numbers(
        &group,
        series.all(move |chart, _, style| {
            let group = (chart.kind == ChartKind::Bubble) == of_bubbles;
            (group && style.labels.show).then(|| style.labels.number.clone())
        }),
        move |chart| {
            let chosen = own.of(chart);
            let styles = chart.styles_mut().iter_mut().enumerate();
            styles
                .filter(|(s, style)| chosen.contains(s) && style.labels.show)
                .map(|(_, style)| &mut style.labels.number)
                .collect()
        },
    );
    positions(series, &group);
    group.add(&series.switch(
        n_("Fit Automatically"),
        NAME,
        |chart, _, style| {
            let labels = &style.labels;
            let shows = labels.show || chart.kind.has_x_values() && labels.series_name;
            (shows && chart.kind != ChartKind::Bubble).then_some(labels.fit)
        },
        |style, on| style.labels.fit = on,
    ));
    group
}

/// Where the labels are. The places of a bar are not those of a point, so the
/// row is there while the series are of one sort.
fn positions(series: &Series, group: &rows::Group) {
    const TITLE: &str = n_("Position");
    const NAME: &str = n_("Label Position");
    let all_bars = |bars: bool| {
        let own = series.chosen.clone();
        move |chart: &Chart| {
            let mut chosen = own.of(chart).into_iter();
            chosen.all(|s| has_bar(chart, s) == bars)
        }
    };
    for stacked in [false, true] {
        let places = &BAR_PLACES[usize::from(stacked)..];
        let bars = all_bars(true);
        group.add(&series.combo(
            TITLE,
            &places.iter().map(|(_, name)| *name).collect::<Vec<_>>(),
            NAME,
            move |chart, _, style| {
                let there = style.labels.show && chart.kind.is_stacked() == stacked && bars(chart);
                let own = style.labels.position;
                // In a stack, a label outside its part is inside its end.
                let at = places.iter().position(|(place, _)| *place == own);
                there.then(|| at.unwrap_or(0))
            },
            |chart, s, at| style_of(chart, s).labels.position = places[at].0,
        ));
    }
    let points = all_bars(false);
    group.add(&series.combo(
        TITLE,
        &POINT_PLACES.map(|(_, name)| name),
        NAME,
        move |chart, _, style| {
            let middle = matches!(chart.kind, ChartKind::Bubble | ChartKind::StackedArea);
            let first = if middle {
                PointPlace::Middle
            } else {
                PointPlace::Top
            };
            let labels = &style.labels;
            let shows = labels.show || chart.kind.has_x_values() && labels.series_name;
            let own = labels.place.unwrap_or(first);
            let at = POINT_PLACES.iter().position(|(place, _)| *place == own);
            at.filter(|_| shows && points(chart))
        },
        |chart, s, at| style_of(chart, s).labels.place = Some(POINT_PLACES[at].0),
    ));
}

fn controls_of_bubbles(
    controls: &Rc<Controls>,
    has: impl Fn(&Chart) -> bool + 'static,
) -> rows::Group {
    const NAME: &str = n_("Bubble Data");
    let group = controls.group(NAME, has);
    group.add(&controls.combo(
        n_("Size Values As"),
        &[n_("Bubble Area"), n_("Bubble Diameter")],
        NAME,
        |chart| Some(usize::from(chart.bubble.by_diameter)),
        |chart, at| chart.bubble.by_diameter = at == 1,
    ));
    group.add(&controls.switch(
        n_("Show Negative Bubbles"),
        NAME,
        |chart| Some(chart.bubble.negative),
        |chart, on| chart.bubble.negative = on,
    ));
    let scale = Numbers {
        range: (10.0, 300.0),
        step: 10.0,
        unit: Some((rows::Unit::Percent, n_("Percent"))),
    };
    group.add(&controls.spin(
        n_("Bubble Size"),
        &scale,
        NAME,
        |chart| Some(f64::from(chart.bubble.scale)),
        |chart, scale| chart.bubble.scale = scale.round() as u16,
    ));
    group
}

/// The sums past the end of the stacks, with the row that shows them or not.
pub(super) fn summary_labels(controls: &Rc<Controls>, switch: bool) -> rows::Group {
    const NAME: &str = n_("Summary Labels");
    let group = controls.group(NAME, |chart| {
        chart.kind.is_stacked() && (!chart.three_d || chart.summary.is_some())
    });
    if switch {
        group.add(&controls.switch(
            NAME,
            NAME,
            |chart| Some(chart.summary.is_some()),
            |chart, on| chart.summary = on.then(Default::default),
        ));
    }
    controls.numbers(
        &group,
        |chart| chart.summary.iter().map(|own| own.number.clone()).collect(),
        |chart| {
            chart
                .summary
                .iter_mut()
                .map(|own| &mut own.number)
                .collect()
        },
    );
    let points = Numbers {
        range: (-100.0, 100.0),
        step: 1.0,
        unit: Some((rows::Unit::Points, n_("Points"))),
    };
    group.add(&controls.spin(
        n_("Offset"),
        &points,
        NAME,
        |chart| Some(f64::from(chart.summary.as_ref()?.offset)),
        |chart, offset| {
            if let Some(own) = &mut chart.summary {
                own.offset = offset.round() as i16;
            }
        },
    ));
    group
}

/// Whether a series that is chosen has something.
fn any(
    series: &Series,
    has: impl Fn(&Chart, usize) -> bool + 'static,
) -> impl Fn(&Chart) -> bool + 'static {
    let own = series.chosen.clone();
    move |chart| own.of(chart).into_iter().any(|s| has(chart, s))
}

fn data_symbols(series: &Series) -> rows::Group {
    let group = (series.controls).group(n_("Data Symbols"), any(series, has_marks));
    symbol_rows(series, &group);
    group
}

/// The mark of the points of the series, and its size.
pub(super) fn symbol_rows(series: &Series, group: &rows::Group) {
    const NAME: &str = n_("Data Symbol");
    group.add(&series.combo(
        NAME,
        &SYMBOLS.map(|(_, name)| name),
        NAME,
        |chart, s, style| {
            let own = mark_of(chart, style, s);
            let at = SYMBOLS.iter().position(|(symbol, _)| *symbol == own);
            at.filter(|_| has_marks(chart, s))
        },
        |chart, s, at| {
            let area = chart.drawn_as(s) == SeriesKind::Area;
            let style = style_of(chart, s);
            let symbol = if area {
                &mut style.area_symbol
            } else {
                &mut style.symbol
            };
            *symbol = SYMBOLS[at].0;
        },
    ));
    let points = Numbers {
        range: (0.0, 72.0),
        step: 1.0,
        unit: Some((rows::Unit::Points, n_("Points"))),
    };
    let size = series.spin(
        n_("Symbol Size"),
        &points,
        NAME,
        |chart, s, style| is_marked(chart, s, style).then_some(f64::from(style.symbol_size)),
        |style, size| style.symbol_size = size.round() as u8,
    );
    size.set_nothing(&tr("Auto"));
    group.add(&size);
}

/// Whether the points of a series have marks.
pub(super) fn is_marked(chart: &Chart, s: usize, style: &SeriesStyle) -> bool {
    has_marks(chart, s) && mark_of(chart, style, s) != Symbol::None
}

/// Whether a line of a series can join its points.
pub(super) fn is_joined(chart: &Chart, s: usize) -> bool {
    is_plain(chart) && has_line(chart, s)
}

fn connection_lines(series: &Series) -> rows::Group {
    let group = (series.controls).group(LINES, any(series, is_joined));
    line_rows(series, &group);
    group
}

const LINES: &str = n_("Connection Lines");

/// How the points of the series are joined.
pub(super) fn line_rows(series: &Series, group: &rows::Group) {
    const NAME: &str = LINES;
    group.add(&series.combo(
        NAME,
        &[n_("No Line"), n_("Straight"), n_("Curved")],
        NAME,
        |chart, _, style| {
            let at = usize::from(style.connect) * (1 + usize::from(style.curved));
            (chart.kind == ChartKind::Scatter && is_plain(chart)).then_some(at)
        },
        |chart, s, at| {
            let style = style_of(chart, s);
            (style.connect, style.curved) = (at > 0, at > 1);
        },
    ));
    group.add(&series.combo(
        NAME,
        &[n_("Straight"), n_("Curved")],
        NAME,
        move |chart, s, style| {
            let own = chart.kind != ChartKind::Scatter && is_joined(chart, s);
            own.then_some(usize::from(style.curved))
        },
        |chart, s, at| style_of(chart, s).curved = at == 1,
    ));
}

fn trendlines(series: &Series) -> rows::Group {
    const NAME: &str = n_("Trendline");
    let controls = &series.controls;
    let has = |chart: &Chart| chart.kind.has_trendlines() && is_plain(chart);
    let group = controls.group(n_("Trendlines"), has);
    group.add(&series.combo(
        NAME,
        &TRENDS,
        NAME,
        |_, _, style| Some(style.trend.as_ref().map_or(0, |own| trend_index(own.kind))),
        |chart, s, at| {
            // They have one name in a chart.
            let named = chart.series.iter().find_map(|own| own.trend.as_ref());
            let label = named.map(|own| own.label.clone());
            let style = style_of(chart, s);
            let old = style.trend.take();
            style.trend = trend_kind(at).map(|kind| match old {
                Some(own) if trend_index(own.kind) == at => own,
                Some(own) => Trendline { kind, ..own },
                None => Trendline {
                    label: label.unwrap_or_default(),
                    ..Trendline::new(kind)
                },
            });
        },
    ));
    let count = |most| Numbers {
        range: (f64::from(FIRST_ORDER), most),
        step: 1.0,
        unit: None,
    };
    group.add(&series.spin(
        n_("Order"),
        &count(6.0),
        NAME,
        |_, _, style| match style.trend.as_ref()?.kind {
            TrendKind::Polynomial(order) => Some(f64::from(order)),
            _ => None,
        },
        |style, order| set_kind(style, TrendKind::Polynomial(order as u8)),
    ));
    group.add(&series.spin(
        n_("Period"),
        &count(99.0),
        NAME,
        |_, _, style| match style.trend.as_ref()?.kind {
            TrendKind::MovingAverage(period) => Some(f64::from(period)),
            _ => None,
        },
        |style, period| set_kind(style, TrendKind::MovingAverage(period as u8)),
    ));
    let name = series.all(|_, _, style| Some(style.trend.as_ref()?.label.clone()));
    group.add(&controls.entry(
        n_("Name"),
        NAME,
        move |chart| first(name(chart)),
        |chart, name| {
            let trends = chart.series.iter_mut().filter_map(|own| own.trend.as_mut());
            trends.for_each(|own| own.label.clone_from(&name));
        },
    ));
    // An average that moves is no curve with an equation.
    type Part = fn(&mut Trendline) -> &mut bool;
    let parts: [(&str, Part); 2] = [
        (n_("Show Equation"), |own| &mut own.show_equation),
        (n_("Show R² Value"), |own| &mut own.show_r_squared),
    ];
    for (title, part) in parts {
        group.add(&series.switch(
            title,
            NAME,
            move |_, _, style| {
                let curve = |own: &Trendline| !matches!(own.kind, TrendKind::MovingAverage(_));
                let mut own = style.trend.clone().filter(curve)?;
                Some(*part(&mut own))
            },
            move |style, on| {
                if let Some(own) = &mut style.trend {
                    *part(own) = on;
                }
            },
        ));
    }
    group
}

fn set_kind(style: &mut SeriesStyle, kind: TrendKind) {
    if let Some(own) = &mut style.trend {
        own.kind = kind;
    }
}

/// The error bars along x or along the values, of the charts that `has` says.
fn error_bars(
    series: &Series,
    title: &'static str,
    along_x: bool,
    has: impl Fn(&Chart) -> bool + 'static,
) -> rows::Group {
    const NAME: &str = n_("Error Bars");
    let bars = move |style: &SeriesStyle| match along_x {
        true => style.x_errors.clone(),
        false => style.errors.clone(),
    };
    let bars_mut = move |style: &mut SeriesStyle, set: &dyn Fn(&mut Option<ErrorBars>)| {
        set(if along_x {
            &mut style.x_errors
        } else {
            &mut style.errors
        });
    };
    let group = series.controls.group(title, move |chart| {
        chart.kind.has_error_bars() && is_plain(chart) && has(chart)
    });
    group.add(&series.combo(
        title,
        &[
            n_("None"),
            n_("Positive and Negative"),
            n_("Positive Only"),
            n_("Negative Only"),
        ],
        NAME,
        move |_, _, style| {
            let own = bars(style).map(|own| own.direction);
            Some(
                DIRECTIONS
                    .iter()
                    .position(|way| Some(*way) == own)
                    .map_or(0, |at| at + 1),
            )
        },
        move |chart, s, at| {
            let way = at.checked_sub(1).and_then(|at| DIRECTIONS.get(at));
            bars_mut(style_of(chart, s), &|own| {
                *own = way.map(|way| {
                    let new = || ErrorBars::new(ErrorAmount::Percent(Num(FIRST_RANGE)));
                    ErrorBars {
                        direction: *way,
                        ..own.take().unwrap_or_else(new)
                    }
                });
            });
        },
    ));
    group.add(&series.combo(
        n_("Use"),
        &AMOUNTS,
        NAME,
        move |_, _, style| error_index(&bars(style)?.amount),
        move |chart, s, at| {
            bars_mut(style_of(chart, s), &|own| {
                if let Some(own) = own {
                    let range = range(&own.amount).unwrap_or(FIRST_RANGE);
                    own.amount = error_amount(at, range);
                }
            });
        },
    ));
    let set_range = move |style: &mut SeriesStyle, value: f64| {
        bars_mut(style, &|own| {
            if let Some(own) = own
                && let Some(at) = error_index(&own.amount)
            {
                own.amount = error_amount(at, value);
            }
        });
    };
    let amount = move |style: &SeriesStyle, percent: bool| {
        let own = bars(style)?.amount;
        range(&own).filter(|_| matches!(own, ErrorAmount::Percent(_)) == percent)
    };
    let percent = Numbers {
        range: (0.0, 1000.0),
        step: 1.0,
        unit: Some((rows::Unit::Percent, n_("Percent"))),
    };
    group.add(&series.spin(
        n_("Range"),
        &percent,
        NAME,
        move |_, _, style| amount(style, true),
        set_range,
    ));
    let get = move |_: &Chart, _: usize, style: &SeriesStyle| amount(style, false);
    let all = series.all(get);
    let set = series.each(get, move |chart, s, value| {
        set_range(style_of(chart, s), value)
    });
    let least = Some(0.0);
    let row = (series.controls).number(
        n_("Range"),
        least,
        NAME,
        move |chart| first(all(chart)),
        set,
    );
    group.add(&series.shared(row, get));
    group.add(&series.switch(
        n_("Fit Automatically"),
        NAME,
        move |_, _, style| Some(bars(style)?.fit),
        move |style, on| {
            bars_mut(style, &|own| {
                if let Some(own) = own {
                    own.fit = on;
                }
            });
        },
    ));
    group
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grf_13_grf_14_the_menus_come_back_to_their_place() {
        assert_eq!(trend_kind(0), None);
        for at in 1..TRENDS.len() {
            assert_eq!(trend_kind(at).map(trend_index), Some(at));
        }
        for at in 0..AMOUNTS.len() {
            assert_eq!(error_index(&error_amount(at, 2.0)), Some(at));
        }
    }
}
