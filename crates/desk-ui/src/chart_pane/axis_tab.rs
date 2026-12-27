// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Axis tab: the rows of one of the axes of the chart, which the buttons
//! at its top choose.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use desk_model::chart::{
    AxisId, AxisSide, CategoryAxis, Chart, ChartKind, ChartLine, ReferenceKind, ReferenceLine,
    Scale, TickPlace, ValueAxis, axis_limits, axis_values,
};
use desk_model::table::Num;

use super::cells_groups;
use super::controls::{Controls, LineChange, Numbers};
use crate::i18n::{n_, tr};
use crate::rows;

/// The angles of the menu, counterclockwise in degrees, before Custom.
const ANGLES: [(i16, &str); 5] = [
    (90, n_("Left Vertical")),
    (45, n_("Left Diagonal")),
    (0, n_("Horizontal")),
    (-45, n_("Right Diagonal")),
    (-90, n_("Right Vertical")),
];

/// The kinds of reference lines, in the order of [`reference_kind`] (W144).
const REFERENCES: [&str; 5] = [
    n_("Average"),
    n_("Median"),
    n_("Minimum"),
    n_("Maximum"),
    n_("Custom"),
];

/// How many reference lines an axis can have, as in Numbers 16.0.
const MOST_REFERENCES: usize = 5;

/// How many of them have a row. A file can hold more than the button adds, and
/// one after these takes the row of one deleted.
const REFERENCE_ROWS: usize = 50;

const REFERENCE: &str = n_("Reference Line");

/// The kind of reference line at a place of the menu, with the value of a
/// custom one.
fn reference_kind(index: usize, value: f64) -> ReferenceKind {
    match index {
        1 => ReferenceKind::Median,
        2 => ReferenceKind::Minimum,
        3 => ReferenceKind::Maximum,
        4 => ReferenceKind::Custom(Num(value)),
        _ => ReferenceKind::Average,
    }
}

/// The place of a kind of reference line in the menu.
fn reference_index(kind: ReferenceKind) -> usize {
    match kind {
        ReferenceKind::Average => 0,
        ReferenceKind::Median => 1,
        ReferenceKind::Minimum => 2,
        ReferenceKind::Maximum => 3,
        ReferenceKind::Custom(_) => 4,
    }
}

/// The name of an axis on its button, which says how it lies.
pub(super) fn name_of(chart: &Chart, axis: AxisId) -> &'static str {
    let lying = chart.kind.is_horizontal();
    match axis {
        _ if chart.kind == ChartKind::Radar => match axis {
            AxisId::Category => n_("Category"),
            _ => n_("Value"),
        },
        AxisId::Value if chart.kind == ChartKind::TwoAxis => n_("Value (Y1)"),
        AxisId::Value if lying => n_("Value (X)"),
        AxisId::Value => n_("Value (Y)"),
        AxisId::Second => n_("Value (Y2)"),
        AxisId::X => n_("Value (X)"),
        AxisId::Category if lying => n_("Category (Y)"),
        AxisId::Category => n_("Category (X)"),
    }
}

/// What an axis of any kind has.
#[derive(Clone)]
struct Common {
    title: Option<String>,
    line: bool,
    gridlines: bool,
    grid: ChartLine,
    ticks: bool,
    tick_place: TickPlace,
}

/// Reads and writes what the two kinds of axes have, by the same names.
macro_rules! common {
    ($axis:expr) => {
        Common {
            title: $axis.title.clone(),
            line: $axis.line,
            gridlines: $axis.gridlines,
            grid: $axis.grid,
            ticks: $axis.ticks,
            tick_place: $axis.tick_place,
        }
    };
    ($axis:expr, $new:expr) => {{
        $axis.title = $new.title;
        $axis.line = $new.line;
        $axis.gridlines = $new.gridlines;
        $axis.grid = $new.grid;
        $axis.ticks = $new.ticks;
        $axis.tick_place = $new.tick_place;
    }};
}

impl Common {
    fn of(chart: &Chart, axis: AxisId) -> Self {
        match chart.values_on(axis) {
            Some(values) => common!(values),
            None => common!(chart.category_axis),
        }
    }

    fn put(self, chart: &mut Chart, axis: AxisId) {
        match chart.values_on_mut(axis) {
            Some(values) => common!(values, self),
            None => common!(chart.category_axis, self),
        }
    }
}

/// The rows of the tab, and the axis that they show.
struct Axis {
    controls: Rc<Controls>,
    at: Rc<Cell<AxisId>>,
}

impl Axis {
    /// What a row shows of an axis of values.
    fn values<T, F>(&self, get: F) -> impl Fn(&Chart) -> Option<T> + Clone + use<T, F>
    where
        F: Fn(&Chart, &ValueAxis) -> Option<T> + Clone,
    {
        let at = self.at.clone();
        move |chart| get(chart, chart.values_on(at.get())?)
    }

    /// What a row changes in it.
    fn set_values<T, F>(&self, set: F) -> impl Fn(&mut Chart, T) + Clone + use<T, F>
    where
        F: Fn(&mut ValueAxis, T) + Clone,
    {
        let at = self.at.clone();
        move |chart, value| {
            if let Some(axis) = chart.values_on_mut(at.get()) {
                set(axis, value);
            }
        }
    }

    /// What a row shows of the axis of the categories.
    fn categories<T, F>(&self, get: F) -> impl Fn(&Chart) -> Option<T> + Clone + use<T, F>
    where
        F: Fn(&Chart, &CategoryAxis) -> Option<T> + Clone,
    {
        let at = self.at.clone();
        move |chart| (at.get() == AxisId::Category).then(|| get(chart, &chart.category_axis))?
    }

    /// What a row shows of an axis of any kind.
    fn any<T, F>(&self, get: F) -> impl Fn(&Chart) -> Option<T> + Clone + use<T, F>
    where
        F: Fn(&Chart, AxisId, Common) -> Option<T> + Clone,
    {
        let at = self.at.clone();
        move |chart| get(chart, at.get(), Common::of(chart, at.get()))
    }

    /// What a row changes in it.
    fn set_any<T, F>(&self, set: F) -> impl Fn(&mut Chart, T) + Clone + use<T, F>
    where
        F: Fn(&mut Common, T) + Clone,
    {
        let at = self.at.clone();
        move |chart, value| {
            let mut axis = Common::of(chart, at.get());
            set(&mut axis, value);
            axis.put(chart, at.get());
        }
    }

    /// A group, there for the axes that `has` says.
    fn group(&self, title: &str, has: impl Fn(&Chart, AxisId) -> bool + 'static) -> rows::Group {
        let at = self.at.clone();
        self.controls.group(title, move |chart| {
            !chart.axes().is_empty() && has(chart, at.get())
        })
    }

    /// The menu of the angle of the labels, with the field of another angle.
    fn angle(
        &self,
        group: &rows::Group,
        get: impl Fn(&Chart) -> Option<i16> + Clone + 'static,
        set: impl Fn(&mut Chart, i16) + Clone + 'static,
    ) {
        const NAME: &str = n_("Label Angle");
        let place = |angle: i16| ANGLES.iter().position(|(own, _)| *own == angle);
        // Custom is chosen before the angle is another than those of the menu,
        // for one axis of one chart.
        let custom = Rc::new(Cell::new(None));
        let (chart, at) = (self.controls.chart(), self.at.clone());
        let shown = move || Some((chart.get()?, at.get()));
        let is_custom = {
            let (custom, shown) = (custom.clone(), shown.clone());
            move || custom.get().is_some() && custom.get() == shown()
        };
        let mut names = ANGLES.map(|(_, name)| name).to_vec();
        names.push(n_("Custom"));
        let (chosen, angle) = (is_custom.clone(), get.clone());
        let turn = set.clone();
        group.add(&self.controls.combo(
            NAME,
            &names,
            NAME,
            move |chart| {
                let at = place(angle(chart)?).filter(|_| !chosen());
                Some(at.unwrap_or(ANGLES.len()))
            },
            move |chart, at| {
                custom.set(shown().filter(|_| at == ANGLES.len()));
                if let Some((angle, _)) = ANGLES.get(at) {
                    turn(chart, *angle);
                }
            },
        ));
        let degrees = Numbers {
            range: (-90.0, 90.0),
            step: 5.0,
            unit: Some((rows::Unit::Degrees, n_("Degrees, counterclockwise"))),
        };
        group.add(&self.controls.spin(
            n_("Angle"),
            &degrees,
            NAME,
            move |chart| {
                let angle = get(chart)?;
                (is_custom() || place(angle).is_none()).then_some(f64::from(angle))
            },
            move |chart, angle| set(chart, angle.round() as i16),
        ));
    }
}

/// The groups of the tab.
pub(super) fn groups(controls: &Rc<Controls>) -> [rows::Group; 10] {
    let axis = Axis {
        controls: controls.clone(),
        // Of a chart of points it is the first, and the others have none.
        at: Rc::new(Cell::new(AxisId::X)),
    };
    [
        choice(&axis),
        options(&axis),
        scale(&axis),
        value_labels(&axis, true),
        category_labels(&axis),
        cells_groups::categories(controls, {
            let at = axis.at.clone();
            move |_| at.get() == AxisId::Category
        }),
        references(&axis),
        gridlines(&axis),
        radial_lines(&axis),
        tick_marks(&axis),
    ]
}

/// The groups of the labels of an axis, for the Labels tab.
pub(super) fn label_groups(controls: &Rc<Controls>, at: &Rc<Cell<AxisId>>) -> [rows::Group; 2] {
    let axis = Axis {
        controls: controls.clone(),
        at: at.clone(),
    };
    [value_labels(&axis, false), category_labels(&axis)]
}

/// The buttons of the axes of the chart. Another chart keeps the one chosen, or
/// shows its first.
fn choice(axis: &Axis) -> rows::Group {
    let buttons = adw::ToggleGroup::builder().homogeneous(true).build();
    let names = RefCell::new(Vec::new());
    let (at, shown) = (axis.at.clone(), buttons.clone());
    // The first of the tab, so that the other rows show the axis it leaves.
    axis.controls.on_show(move |chart| {
        let axes = chart.axes();
        let Some(first) = axes.first() else { return };
        if !axes.contains(&at.get()) {
            at.set(*first);
        }
        let new: Vec<&str> = axes.iter().map(|axis| name_of(chart, *axis)).collect();
        if *names.borrow() != new {
            shown.remove_all();
            for name in &new {
                shown.add(adw::Toggle::builder().label(tr(name)).build());
            }
            names.replace(new);
        }
        let place = axes.iter().position(|axis| *axis == at.get());
        shown.set_active(place.unwrap_or(0) as u32);
    });
    let at = axis.at.clone();
    let choose = axis.controls.looks(move |chart, place: usize| {
        if let Some(axis) = chart.axes().get(place) {
            at.set(*axis);
        }
    });
    buttons.connect_active_notify(move |buttons| choose(buttons.active() as usize));
    let group = rows::Group::builder().build();
    group.add(&buttons);
    let widget = group.widget().clone();
    axis.controls
        .on_show(move |chart| widget.set_visible(!chart.axes().is_empty()));
    group
}

/// Whether an axis has a name; none for those of a radar chart, which have
/// none.
pub(crate) fn name_shown(chart: &Chart, axis: AxisId) -> Option<bool> {
    let named = Common::of(chart, axis).title.is_some();
    (chart.kind != ChartKind::Radar).then_some(named)
}

pub(crate) fn show_name(chart: &mut Chart, at: AxisId, on: bool) {
    let mut axis = Common::of(chart, at);
    let first = match at {
        AxisId::Category => n_("Category Axis"),
        _ => n_("Value Axis"),
    };
    axis.title = on.then(|| axis.title.take().unwrap_or_else(|| tr(first)));
    axis.put(chart, at);
}

/// Whether an axis has labels.
pub(crate) fn labels_shown(chart: &Chart, axis: AxisId) -> bool {
    match chart.values_on(axis) {
        Some(values) => values.labels,
        None => chart.category_axis.labels,
    }
}

pub(crate) fn show_labels(chart: &mut Chart, axis: AxisId, on: bool) {
    match chart.values_on_mut(axis) {
        Some(values) => values.labels = on,
        None => chart.category_axis.labels = on,
    }
}

/// Whether the names of the series stand at the foot of their bars; none for a
/// chart without bars side by side.
pub(crate) fn series_names_shown(chart: &Chart) -> Option<bool> {
    let bars = matches!(
        chart.kind,
        ChartKind::Column | ChartKind::Bar | ChartKind::Mixed | ChartKind::TwoAxis
    );
    bars.then_some(chart.category_axis.series_names)
}

fn options(axis: &Axis) -> rows::Group {
    const NAME: &str = n_("Axis Name");
    let controls = &axis.controls;
    let radar = |chart: &Chart| chart.kind == ChartKind::Radar;
    // The axis of the categories of a radar chart has radial lines in their
    // place.
    let group = axis.group(n_("Axis Options"), move |chart, at| {
        !(radar(chart) && at == AxisId::Category)
    });
    let at = axis.at.clone();
    group.add(&controls.switch(
        NAME,
        NAME,
        axis.any(|chart, at, _| name_shown(chart, at)),
        move |chart, on| show_name(chart, at.get(), on),
    ));
    group.add(&controls.entry(
        n_("Name"),
        NAME,
        axis.any(move |chart, _, axis| axis.title.filter(|_| !radar(chart))),
        axis.set_any(|axis, name: String| axis.title = (!name.is_empty()).then_some(name)),
    ));
    group.add(&controls.switch(
        n_("Axis Line"),
        n_("Axis Line"),
        axis.any(|chart, at, axis| (at == AxisId::Category || !chart.three_d).then_some(axis.line)),
        axis.set_any(|axis, on| axis.line = on),
    ));
    group.add(&controls.switch(
        n_("Series Names"),
        n_("Series Names"),
        axis.categories(|chart, _| series_names_shown(chart)),
        |chart, on| chart.category_axis.series_names = on,
    ));
    group
}

fn scale(axis: &Axis) -> rows::Group {
    const NAME: &str = n_("Axis Scale");
    let controls = &axis.controls;
    let group = axis.group(NAME, |_, at| at != AxisId::Category);
    const SCALES: [(Scale, &str); 3] = [
        (Scale::Linear, n_("Linear")),
        (Scale::Logarithmic, n_("Logarithmic")),
        (Scale::Percent, n_("Percentage")),
    ];
    // Only the values of a stack are parts of a whole (NS-1775), and those of a
    // radar go by even steps (PS-1529), but for one of an earlier Desk.
    for stacked in [false, true] {
        let scales = &SCALES[..if stacked { 3 } else { 2 }];
        group.add(&controls.combo(
            n_("Scale"),
            &scales.iter().map(|(_, name)| *name).collect::<Vec<_>>(),
            NAME,
            axis.values(move |chart, axis| {
                let at = scales.iter().position(|(scale, _)| *scale == axis.scale);
                let even = chart.kind == ChartKind::Radar && axis.scale == Scale::Linear;
                (chart.kind.is_stacked() == stacked && !even).then_some(at.unwrap_or(0))
            }),
            axis.set_values(|axis, at: usize| axis.scale = SCALES[at.min(2)].0),
        ));
    }
    // An automatic end shows where the axis goes, and becomes the fixed one.
    type End = fn(&mut ValueAxis) -> &mut Option<Num>;
    let ends: [(&str, &str, bool, End); 2] = [
        (n_("Fixed Minimum"), n_("Minimum"), false, |axis| {
            &mut axis.min
        }),
        (n_("Fixed Maximum"), n_("Maximum"), true, |axis| {
            &mut axis.max
        }),
    ];
    for (fixed, title, greatest, end) in ends {
        let at = axis.at.clone();
        let limit = move |chart: &Chart| {
            let (least, most) = axis_limits(chart, at.get())?;
            Some(if greatest { most } else { least })
        };
        let computed = limit.clone();
        let at = axis.at.clone();
        group.add(&controls.switch(
            fixed,
            NAME,
            axis.values(move |_, axis| Some(end(&mut axis.clone()).is_some())),
            move |chart, on| {
                let value = computed(chart).filter(|_| on);
                if let Some(axis) = chart.values_on_mut(at.get()) {
                    *end(axis) = value.map(Num);
                }
            },
        ));
        let row = controls.number(
            title,
            None,
            NAME,
            axis.values(move |chart, _| limit(chart)),
            axis.set_values(move |axis, value| *end(axis) = Some(Num(value))),
        );
        let is_fixed = axis.values(move |_, axis| Some(end(&mut axis.clone()).is_some()));
        let shown = row.clone();
        controls.on_show(move |chart| shown.set_sensitive(is_fixed(chart).unwrap_or_default()));
        group.add(&row);
    }
    let steps = |most: f64, least: f64| Numbers {
        range: (least, most),
        step: 1.0,
        unit: None,
    };
    // The steps of a logarithmic scale are the powers of ten.
    let linear = |axis: &ValueAxis| axis.scale != Scale::Logarithmic;
    let major = controls.spin(
        n_("Major Steps"),
        &steps(50.0, 0.0),
        NAME,
        axis.values(move |_, axis| linear(axis).then(|| axis.steps.map_or(0.0, f64::from))),
        axis.set_values(|axis, steps: f64| {
            axis.steps = Some(steps as u8).filter(|steps| *steps > 0);
        }),
    );
    major.set_nothing(&tr("Auto"));
    group.add(&major);
    group.add(&controls.spin(
        n_("Minor Steps"),
        &steps(9.0, 1.0),
        NAME,
        axis.values(move |chart, axis| {
            (linear(axis) && !chart.three_d).then(|| f64::from(axis.minor_steps))
        }),
        axis.set_values(|axis, steps: f64| axis.minor_steps = steps as u8),
    ));
    group
}

/// The labels of an axis of values, with the row that shows them or not.
fn value_labels(axis: &Axis, switch: bool) -> rows::Group {
    const NAME: &str = n_("Value Labels");
    let controls = &axis.controls;
    let group = axis.group(NAME, |_, at| at != AxisId::Category);
    if switch {
        group.add(&controls.switch(
            NAME,
            NAME,
            axis.values(|_, axis| Some(axis.labels)),
            axis.set_values(|axis, on| axis.labels = on),
        ));
    }
    let at = axis.at.clone();
    let number = axis.values(|_, axis| axis.labels.then(|| axis.number.clone()));
    controls.numbers(
        &group,
        move |chart| number(chart).into_iter().collect(),
        move |chart| {
            let axis = chart.values_on_mut(at.get());
            axis.map(|axis| &mut axis.number).into_iter().collect()
        },
    );
    group.add(&controls.switch(
        n_("Show Minimum Value"),
        NAME,
        axis.values(|_, axis| axis.labels.then_some(axis.min_label)),
        axis.set_values(|axis, on| axis.min_label = on),
    ));
    axis.angle(
        &group,
        axis.values(|chart, axis| (axis.labels && !chart.three_d).then_some(axis.label_angle)),
        axis.set_values(|axis, angle| axis.label_angle = angle),
    );
    const SIDES: [AxisSide; 3] = [AxisSide::Automatic, AxisSide::Left, AxisSide::Right];
    group.add(&controls.combo(
        n_("Label Position"),
        &[n_("Automatic"), n_("Left"), n_("Right")],
        NAME,
        axis.values(|chart, axis| {
            let up = chart.three_d && !chart.kind.is_horizontal();
            let at = SIDES.iter().position(|side| *side == axis.side);
            (axis.labels && up).then_some(at.unwrap_or(0))
        }),
        axis.set_values(|axis, at: usize| axis.side = SIDES[at.min(2)]),
    ));
    group
}

/// Which of the categories have a label, in the order of the menu.
#[derive(Clone, Copy, PartialEq)]
enum Labels {
    None,
    Fit,
    All,
    Intervals,
}

impl Labels {
    fn of(axis: &CategoryAxis) -> Self {
        match axis {
            CategoryAxis { labels: false, .. } => Self::None,
            CategoryAxis { fit: true, .. } => Self::Fit,
            CategoryAxis { every: 0 | 1, .. } => Self::All,
            _ => Self::Intervals,
        }
    }
}

fn category_labels(axis: &Axis) -> rows::Group {
    const NAME: &str = n_("Category Labels");
    let controls = &axis.controls;
    let group = axis.group(NAME, |_, at| at == AxisId::Category);
    group.add(&controls.combo(
        NAME,
        &[
            n_("None"),
            n_("Auto-Fit"),
            n_("Show All"),
            n_("Custom Intervals"),
        ],
        NAME,
        axis.categories(|_, axis| Some(Labels::of(axis) as usize)),
        |chart, at| {
            let axis = &mut chart.category_axis;
            (axis.labels, axis.fit) = (at != Labels::None as usize, at == Labels::Fit as usize);
            if at == Labels::All as usize {
                axis.every = 1;
            } else if at == Labels::Intervals as usize {
                axis.every = axis.every.max(2);
            }
        },
    ));
    let every = Numbers {
        range: (2.0, 10_000.0),
        step: 1.0,
        unit: None,
    };
    let every = controls.spin(
        n_("Show Every"),
        &every,
        NAME,
        axis.categories(|_, axis| {
            (Labels::of(axis) == Labels::Intervals).then(|| f64::from(axis.every))
        }),
        |chart, every| chart.category_axis.every = every as u16,
    );
    every.set_subtitle(&tr("Categories"));
    group.add(&every);
    group.add(&controls.switch(
        n_("Show Last Category"),
        NAME,
        axis.categories(|_, axis| {
            matches!(Labels::of(axis), Labels::Fit | Labels::Intervals).then_some(axis.last)
        }),
        |chart, on| chart.category_axis.last = on,
    ));
    axis.angle(
        &group,
        axis.categories(|_, axis| axis.labels.then_some(axis.label_angle)),
        |chart, angle| chart.category_axis.label_angle = angle,
    );
    let distance = Numbers {
        range: (0.0, 100.0),
        step: 5.0,
        unit: Some((rows::Unit::Percent, n_("Percent"))),
    };
    group.add(&controls.spin(
        n_("Distance from Edge"),
        &distance,
        NAME,
        axis.categories(|chart, axis| {
            let round = axis.labels && chart.kind == ChartKind::Radar;
            round.then(|| f64::from(chart.radar.label_distance))
        }),
        |chart, distance| chart.radar.label_distance = distance as u16,
    ));
    group
}

/// The reference lines of the axis, a row for each, which opens to show what it
/// has (W144).
fn references(axis: &Axis) -> rows::Group {
    let controls = &axis.controls;
    let lines = axis.values(|_, axis| Some(axis.reference_lines.len()));
    let count = lines.clone();
    // A chart made of one that had them keeps them, to be taken out.
    let group = axis.group(n_("Reference Lines"), move |chart, at| {
        at != AxisId::Category && (chart.takes_reference_lines() || count(chart).unwrap_or(0) > 0)
    });
    let add = adw::ButtonRow::builder()
        .title(tr("Add Reference Line"))
        .start_icon_name("list-add-symbolic")
        .build();
    let new = controls.changes(
        REFERENCE,
        axis.set_values(|axis, ()| {
            axis.reference_lines.push(ReferenceLine {
                kind: ReferenceKind::Average,
                name: tr("Average"),
                show_name: true,
                show_value: true,
                line: ChartLine::REFERENCE,
                text: None,
            });
        }),
    );
    add.connect_activated(move |_| new(()));
    group.add(&add);
    let made = Cell::new(0);
    let (weak, at, list) = (Rc::downgrade(controls), axis.at.clone(), group.clone());
    controls.on_show(move |chart| {
        let count = lines(chart).unwrap_or(0);
        add.set_visible(count < MOST_REFERENCES && chart.takes_reference_lines());
        let Some(controls) = weak.upgrade() else {
            return;
        };
        let at = at.clone();
        let axis = Axis { controls, at };
        while made.get() < count.min(REFERENCE_ROWS) {
            // The button stays under the rows.
            list.remove(&add);
            list.add(&reference(&axis, made.get()));
            list.add(&add);
            made.set(made.get() + 1);
        }
    });
    group
}

/// The row of the reference line at a place of the axis.
fn reference(axis: &Axis, i: usize) -> rows::ExpanderRow {
    let controls = &axis.controls;
    let expander = rows::ExpanderRow::new();
    let delete = gtk::Button::builder()
        .icon_name("user-trash-symbolic")
        .tooltip_text(tr("Delete Reference Line"))
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    crate::formatting::labelled(&delete, &tr("Delete Reference Line"));
    expander.add_suffix(&delete);
    let gone = controls.changes(
        REFERENCE,
        axis.set_values(move |axis, ()| {
            if i < axis.reference_lines.len() {
                axis.reference_lines.remove(i);
            }
        }),
    );
    delete.connect_clicked(move |_| gone(()));
    let shown = expander.clone();
    let at = axis.at.clone();
    let line = axis.values(move |_, axis| axis.reference_lines.get(i).cloned());
    let look = line.clone();
    let locale = controls.locale();
    controls.on_show(move |chart| {
        let line = line(chart);
        shown.set_visible(line.is_some());
        let Some(line) = line else { return };
        let name = if line.name.is_empty() {
            tr("Line {number}").replace("{number}", &(i + 1).to_string())
        } else {
            line.name.clone()
        };
        shown.set_title(&gtk::glib::markup_escape_text(&name));
        let value = line.kind.value(&axis_values(chart, at.get()));
        let number = chart.values_on(at.get()).map(|axis| &axis.number);
        let text = number.zip(value).map(|(n, v)| n.write(v, &locale.borrow()));
        shown.set_subtitle(&gtk::glib::markup_escape_text(&text.unwrap_or_default()));
    });

    fn of(axis: &mut ValueAxis, i: usize) -> Option<&mut ReferenceLine> {
        axis.reference_lines.get_mut(i)
    }
    let at = axis.at.clone();
    let get = look.clone();
    expander.add_row(&controls.combo(
        n_("Kind"),
        &REFERENCES,
        REFERENCE,
        move |chart| get(chart).map(|line| reference_index(line.kind)),
        move |chart, new| {
            let values = axis_values(chart, at.get());
            let axis = chart.values_on_mut(at.get());
            let Some(line) = axis.and_then(|axis| of(axis, i)) else {
                return;
            };
            // A line made custom keeps the value that it marked.
            let kind = reference_kind(new, line.kind.value(&values).unwrap_or(0.0));
            // A name that was that of its kind, in this language or in English,
            // follows the new kind.
            let old = REFERENCES[reference_index(line.kind)];
            if line.name == old || line.name == tr(old) {
                line.name = tr(REFERENCES[reference_index(kind)]);
            }
            line.kind = kind;
        },
    ));
    let get = look.clone();
    let value = controls.number(
        n_("Value"),
        None,
        REFERENCE,
        move |chart| match get(chart)?.kind {
            ReferenceKind::Custom(value) => Some(value.0),
            _ => None,
        },
        axis.set_values(move |axis, value| {
            if let Some(line) = of(axis, i) {
                line.kind = ReferenceKind::Custom(Num(value));
            }
        }),
    );
    expander.add_row(&value);
    let get = look.clone();
    let name = controls.entry(
        n_("Name"),
        REFERENCE,
        move |chart| get(chart).map(|line| line.name),
        axis.set_values(move |axis, name| {
            if let Some(line) = of(axis, i) {
                line.name = name;
            }
        }),
    );
    expander.add_row(&name);
    type Part = fn(&mut ReferenceLine) -> &mut bool;
    let switches: [(&str, Part); 2] = [
        (n_("Show Name"), |line| &mut line.show_name),
        (n_("Show Value"), |line| &mut line.show_value),
    ];
    for (title, part) in switches {
        let get = look.clone();
        let row = controls.switch(
            title,
            REFERENCE,
            move |chart| get(chart).map(|mut line| *part(&mut line)),
            axis.set_values(move |axis, on| {
                if let Some(line) = of(axis, i) {
                    *part(line) = on;
                }
            }),
        );
        expander.add_row(&row);
    }
    expander
}

fn gridlines(axis: &Axis) -> rows::Group {
    const NAME: &str = n_("Gridlines");
    let controls = &axis.controls;
    // Those of a 2-axis chart are of its first axis.
    let group = axis.group(NAME, |chart, at| {
        at != AxisId::Second && !(chart.kind == ChartKind::Radar && at == AxisId::Category)
    });
    let line = |axis: Common| axis.gridlines.then_some(axis.grid);
    let change = |axis: &mut Common, change: LineChange| {
        change.apply(&mut axis.gridlines, &mut axis.grid);
    };
    controls.chart_line(
        &group,
        [
            n_("Major Gridlines"),
            n_("Major Gridlines Color"),
            n_("Major Gridlines Width"),
            n_("Major Gridlines Shadow"),
        ],
        NAME,
        axis.any(move |_, at, axis| (at != AxisId::Category).then(|| line(axis))),
        axis.set_any(change),
    );
    controls.chart_line(
        &group,
        [
            NAME,
            n_("Gridlines Color"),
            n_("Gridlines Width"),
            n_("Gridlines Shadow"),
        ],
        NAME,
        axis.any(move |_, at, axis| (at == AxisId::Category).then(|| line(axis))),
        axis.set_any(change),
    );
    controls.chart_line(
        &group,
        [
            n_("Minor Gridlines"),
            n_("Minor Gridlines Color"),
            n_("Minor Gridlines Width"),
            n_("Minor Gridlines Shadow"),
        ],
        NAME,
        axis.values(move |chart, axis| {
            // The steps of a logarithmic scale have none between them.
            let has = !chart.three_d && axis.scale != Scale::Logarithmic;
            has.then(|| axis.minor_gridlines.then_some(axis.minor_grid))
        }),
        axis.set_values(|axis, change: LineChange| {
            change.apply(&mut axis.minor_gridlines, &mut axis.minor_grid);
        }),
    );
    group
}

/// The lines from the center of a radar chart to its categories.
fn radial_lines(axis: &Axis) -> rows::Group {
    const NAME: &str = n_("Radial Lines");
    let controls = &axis.controls;
    let group = axis.group(NAME, |chart, at| {
        chart.kind == ChartKind::Radar && at == AxisId::Category
    });
    controls.chart_line(
        &group,
        [
            NAME,
            n_("Radial Lines Color"),
            n_("Radial Lines Width"),
            n_("Radial Lines Shadow"),
        ],
        NAME,
        axis.categories(|_, axis| Some((axis.line || axis.gridlines).then_some(axis.radial))),
        |chart, change| {
            let axis = &mut chart.category_axis;
            let mut on = axis.line || axis.gridlines;
            change.apply(&mut on, &mut axis.radial);
            (axis.line, axis.gridlines) = (on, false);
        },
    );
    group.add(&controls.switch(
        n_("Extend Radial Lines"),
        NAME,
        |chart| Some(chart.radar.extend),
        |chart, on| chart.radar.extend = on,
    ));
    group
}

fn tick_marks(axis: &Axis) -> rows::Group {
    const NAME: &str = n_("Tick Marks");
    const PLACES: [TickPlace; 3] = [TickPlace::Inside, TickPlace::Centered, TickPlace::Outside];
    let group = axis.group(NAME, |chart, at| at == AxisId::Category || !chart.three_d);
    group.add(&axis.controls.combo(
        NAME,
        &[n_("None"), n_("Inside"), n_("Centered"), n_("Outside")],
        NAME,
        axis.any(|_, _, axis| {
            let at = PLACES.iter().position(|place| *place == axis.tick_place);
            Some(at.filter(|_| axis.ticks).map_or(0, |at| at + 1))
        }),
        axis.set_any(|axis, at: usize| {
            axis.ticks = at > 0;
            if let Some(place) = at.checked_sub(1).and_then(|at| PLACES.get(at)) {
                axis.tick_place = *place;
            }
        }),
    ));
    // Of iWork '09 alone (NS-1775).
    group.add(&axis.controls.switch(
        n_("Minor Tick Marks"),
        NAME,
        axis.values(|_, axis| (axis.scale != Scale::Logarithmic).then_some(axis.minor_ticks)),
        axis.set_values(|axis, on| axis.minor_ticks = on),
    ));
    group
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w144_the_kinds_of_reference_lines_come_back_to_their_place() {
        for i in 0..REFERENCES.len() {
            assert_eq!(reference_index(reference_kind(i, 7.0)), i);
        }
        assert_eq!(reference_kind(4, 7.0), ReferenceKind::Custom(Num(7.0)));
    }

    #[test]
    fn w143_the_axes_have_the_names_of_how_they_lie() {
        let names = |kind| {
            let chart = Chart::new(kind);
            let axes = chart.axes().iter();
            axes.map(|axis| name_of(&chart, *axis)).collect::<Vec<_>>()
        };
        assert_eq!(names(ChartKind::Bubble), ["Value (X)", "Value (Y)"]);
        assert_eq!(
            names(ChartKind::TwoAxis),
            ["Value (Y1)", "Value (Y2)", "Category (X)"]
        );
        assert_eq!(names(ChartKind::Bar), ["Value (X)", "Category (Y)"]);
        assert_eq!(names(ChartKind::StackedArea), ["Value (Y)", "Category (X)"]);
        assert_eq!(names(ChartKind::Radar), ["Value", "Category"]);
        assert!(names(ChartKind::Donut).is_empty());
    }
}
