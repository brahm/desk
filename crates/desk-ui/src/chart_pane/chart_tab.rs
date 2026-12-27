// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Chart tab, from the 3D scene down: what the kind of chart has.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::chart::{BarShape, Chart, ChartKind, ChartLook, Lighting, RadarStyle};
use desk_model::table::{Border, Rgba};

use super::colors;
use super::controls::{Controls, NO_FILL, Numbers};
use super::shadow::{self, Cast, Shown};
use crate::chart_types::{ChartType, all_types};
use crate::document_controls::grouped;
use crate::editing::chart_turn::{PITCH, YAW};
use crate::i18n::{n_, tr};
use crate::rows;

/// The lights of a chart in 3D, in the order of Keynote 16.0 (PS-1552).
const LIGHTS: [(Lighting, &str); 7] = [
    (Lighting::SoftLight, n_("Soft Light")),
    (Lighting::SoftFill, n_("Soft Fill")),
    (Lighting::Center, n_("Center")),
    (Lighting::Default, n_("Default")),
    (Lighting::CenterRight, n_("Center-Right")),
    (Lighting::CenterLeft, n_("Center-Left")),
    (Lighting::Glossy, n_("Glossy")),
];

const RADARS: [RadarStyle; 3] = [RadarStyle::Area, RadarStyle::Line, RadarStyle::AreaAndLine];

/// The border that a chart gets when it is turned on.
const BORDER: Border = Border::solid(1_000, Rgba::BLACK);

const PERCENT: Option<(rows::Unit, &str)> = Some((rows::Unit::Percent, n_("Percent")));

/// What a gap takes, in parts of the width of a bar.
const GAP: Numbers = Numbers {
    range: (0.0, 500.0),
    step: 5.0,
    unit: PERCENT,
};

fn degrees(range: (f64, f64), hint: &'static str) -> Numbers {
    Numbers {
        range,
        step: 1.0,
        unit: Some((rows::Unit::Degrees, hint)),
    }
}

/// The row Chart Type: a picture and the name of the type, and a button that
/// opens them all, in the look of the chart (GRF-04).
pub(super) fn chart_type(controls: &Rc<Controls>) -> rows::ActionRow {
    const NAME: &str = n_("Chart Type");
    let looks = |chart: &Chart| (ChartType::of(chart), ChartLook::of_shown(chart));
    let picture = gtk::DrawingArea::builder()
        .content_width(38)
        .content_height(26)
        .valign(gtk::Align::Center)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    // As tall as the types, or as there is room for.
    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(640)
        .child(&content)
        .build();
    let popover = gtk::Popover::builder().child(&scroller).build();
    let button = gtk::MenuButton::builder()
        .popover(&popover)
        .always_show_arrow(true)
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    let row = rows::ActionRow::builder()
        .title(tr(NAME))
        .activatable_widget(&button)
        .build();
    row.add_suffix(&picture);
    row.add_suffix(&button);

    let shown = RefCell::new(None);
    controls.on_show(move |chart| {
        let now = looks(chart);
        if shown.borrow().as_ref() != Some(&now) {
            button.set_label(&now.0.name());
            picture.set_draw_func(now.0.drawing(&now.1));
            shown.replace(Some(now));
        }
    });
    let pick = Rc::new(controls.changes(NAME, |chart, of: ChartType| of.give(chart)));
    let current = controls.asks(looks);
    popover.connect_show(move |popover| {
        while let Some(child) = content.first_child() {
            content.remove(&child);
        }
        if let Some((of, look)) = current() {
            let (pick, popover) = (pick.clone(), popover.downgrade());
            content.append(&all_types(&look, of, move |of| {
                if let Some(popover) = popover.upgrade() {
                    popover.popdown();
                }
                pick(of);
            }));
        }
    });
    row
}

/// The row Large Data Set, there for a chart that draws a sample of its points
/// (T119).
pub(super) fn large_data_set(controls: &Rc<Controls>) -> rows::ActionRow {
    let row = rows::ActionRow::builder()
        .title(tr("Large Data Set"))
        .build();
    row.add_suffix(&gtk::Image::from_icon_name("dialog-information-symbolic"));
    let shown = row.clone();
    controls.on_show(move |chart| {
        shown.set_visible(chart.is_sampled());
        let points = grouped(chart.series_count() * chart.category_count());
        let text = tr("The chart shows a sample of its {count} points");
        shown.set_subtitle(&text.replace("{count}", &points));
    });
    row
}

/// Where the title of a donut goes.
pub(super) fn title_position(controls: &Rc<Controls>) -> rows::ComboRow {
    controls.combo(
        n_("Title Position"),
        &[n_("Top"), n_("Center")],
        n_("Title Position"),
        |chart| {
            let donut = chart.kind == ChartKind::Donut && chart.title.is_some();
            donut.then_some(usize::from(chart.pie.title_in_middle))
        },
        |chart, at| chart.pie.title_in_middle = at == 1,
    )
}

/// Whether a chart has a border round its plot: in 2D, and not a round one.
fn has_border(chart: &Chart) -> bool {
    !chart.three_d && !chart.kind.is_round()
}

/// Whether the border shows; none for a chart that has none.
pub(crate) fn border_shown(chart: &Chart) -> Option<bool> {
    has_border(chart).then_some(chart.border.is_some())
}

pub(crate) fn show_border(chart: &mut Chart, on: bool) {
    chart.border = on.then(|| chart.border.unwrap_or(BORDER));
}

pub(super) fn border(controls: &Rc<Controls>) -> rows::SwitchRow {
    controls.switch(n_("Border"), n_("Borders"), border_shown, show_border)
}

/// The groups that follow Chart, Chart Font and Interactive Chart.
pub(super) fn groups(controls: &Rc<Controls>) -> [rows::Group; 7] {
    [
        colors::group(controls),
        scene(controls),
        radar(controls),
        corners(controls),
        gaps(controls),
        background(controls),
        cast(controls),
    ]
}

fn scene(controls: &Rc<Controls>) -> rows::Group {
    const NAME: &str = n_("3D Scene");
    let group = controls.group(n_("3D Scene"), |chart| chart.three_d);
    let depth = Numbers {
        range: (10.0, 400.0),
        step: 10.0,
        unit: PERCENT,
    };
    group.add(&controls.spin(
        n_("Depth"),
        &depth,
        NAME,
        |chart| Some(f64::from(chart.scene.depth)),
        |chart, depth| chart.scene.depth = depth.round() as u16,
    ));
    group.add(&controls.combo(
        n_("Lighting Style"),
        &LIGHTS.map(|(_, name)| name),
        NAME,
        |chart| LIGHTS.iter().position(|l| l.0 == chart.scene.lighting),
        |chart, at| {
            if let Some((light, _)) = LIGHTS.get(at) {
                chart.scene.lighting = *light;
            }
        },
    ));
    group.add(&controls.combo(
        n_("Bar Shape"),
        &[n_("Rectangle"), n_("Cylinder")],
        NAME,
        |chart| {
            let cylinder = chart.scene.bar_shape == BarShape::Cylinder;
            chart.kind.has_bars().then_some(usize::from(cylinder))
        },
        |chart, at| {
            chart.scene.bar_shape = if at == 1 {
                BarShape::Cylinder
            } else {
                BarShape::Rectangle
            };
        },
    ));
    group.add(&controls.switch(
        n_("Show Bevels"),
        NAME,
        |chart| {
            // Those of iWork, and any that has them from an earlier Desk. A
            // cylinder has no edges to bevel.
            let stacks = matches!(
                chart.kind,
                ChartKind::StackedColumn | ChartKind::StackedBar | ChartKind::Pie
            );
            let cylinders = chart.kind.has_bars() && chart.scene.bar_shape == BarShape::Cylinder;
            let bevels = chart.scene.bevel;
            ((stacks || bevels) && !cylinders).then_some(bevels)
        },
        |chart, on| chart.scene.bevel = on,
    ));
    // The angles that the chart is seen from, within those that Desk draws.
    group.add(&controls.spin(
        n_("Rotation X"),
        &degrees(PITCH, n_("Degrees, seen from above")),
        n_("Rotate"),
        |chart| Some(f64::from(chart.scene.pitch)),
        |chart, angle| chart.scene.pitch = angle.round() as i8,
    ));
    group.add(&controls.spin(
        n_("Rotation Y"),
        &degrees(YAW, n_("Degrees, seen from the side")),
        n_("Rotate"),
        |chart| Some(f64::from(chart.scene.yaw)),
        |chart, angle| chart.scene.yaw = angle.round() as i8,
    ));
    group
}

fn radar(controls: &Rc<Controls>) -> rows::Group {
    const NAME: &str = n_("Radar Chart");
    let group = controls.group(n_("Radar Chart"), |chart| chart.kind == ChartKind::Radar);
    group.add(&controls.buttons(
        n_("Grid Shape"),
        &[
            (n_("Straight"), n_("Straight")),
            (n_("Curved"), n_("Curved")),
        ],
        NAME,
        |chart| Some(usize::from(chart.radar_circular)),
        |chart, at| chart.radar_circular = at == 1,
    ));
    group.add(&controls.buttons(
        n_("Style"),
        &[
            (n_("Area"), n_("Filled Area")),
            (n_("Line"), n_("Line")),
            (n_("Both"), n_("Area with Its Line")),
        ],
        NAME,
        |chart| RADARS.iter().position(|style| *style == chart.radar.style),
        |chart, at| {
            if let Some(style) = RADARS.get(at) {
                chart.radar.style = *style;
            }
        },
    ));
    group.add(&controls.spin(
        n_("Rotation Angle"),
        &degrees((0.0, 359.0), n_("Degrees, clockwise")),
        n_("Rotate"),
        |chart| Some(f64::from(chart.radar.rotation)),
        |chart, angle| chart.radar.rotation = angle.round() as u16,
    ));
    group
}

/// Whether a chart draws bars in 2D.
fn has_flat_bars(chart: &Chart) -> bool {
    chart.kind.has_bars() && !chart.three_d
}

fn corners(controls: &Rc<Controls>) -> rows::Group {
    const NAME: &str = n_("Rounded Corners");
    let group = controls.group(n_("Rounded Corners"), has_flat_bars);
    let radius = controls.slider(
        n_("Rounded Corners"),
        (0.0, 50.0),
        NAME,
        |chart| Some(f64::from(chart.corner_radius)),
        |chart, radius| chart.corner_radius = radius.round() as u8,
    );
    group.add(radius.row());
    group.add(&controls.switch(
        n_("Outer Corners Only"),
        NAME,
        |chart| Some(chart.outside_corners_only),
        |chart, on| chart.outside_corners_only = on,
    ));
    group
}

/// Whether a chart draws its series one behind the other in 3D.
fn has_ribbons(chart: &Chart) -> bool {
    chart.three_d && matches!(chart.kind, ChartKind::Line | ChartKind::Area)
}

/// The gap between the bars of a chart, if it has bars as `horizontal` says.
/// With one bar in each set, it is the one between the sets.
fn gap_between(chart: &Chart, horizontal: bool) -> Option<f64> {
    let these = chart.kind.has_bars() && chart.kind.is_horizontal() == horizontal;
    let gap = if chart.bars_side_by_side() > 1 {
        chart.bar_gap
    } else {
        chart.set_gap
    };
    these.then_some(f64::from(gap))
}

fn set_gap_between(chart: &mut Chart, gap: f64) {
    let gap = gap.round() as u16;
    if chart.bars_side_by_side() > 1 {
        chart.bar_gap = gap;
    } else {
        chart.set_gap = gap;
    }
}

fn gaps(controls: &Rc<Controls>) -> rows::Group {
    const NAME: &str = n_("Gaps");
    let group = controls.group(n_("Gaps"), |chart| {
        chart.kind.has_bars() || has_ribbons(chart)
    });
    for (title, horizontal) in [(n_("Between Columns"), false), (n_("Between Bars"), true)] {
        group.add(&controls.spin(
            title,
            &GAP,
            NAME,
            move |chart| gap_between(chart, horizontal),
            set_gap_between,
        ));
    }
    group.add(&controls.spin(
        n_("Between Sets"),
        &GAP,
        NAME,
        |chart| {
            let sets = chart.kind.has_bars() && chart.bars_side_by_side() > 1;
            sets.then_some(f64::from(chart.set_gap))
        },
        |chart, gap| chart.set_gap = gap.round() as u16,
    ));
    group.add(&controls.spin(
        n_("Between Series"),
        &GAP,
        NAME,
        |chart| has_ribbons(chart).then_some(f64::from(chart.series_gap)),
        |chart, gap| chart.series_gap = gap.round() as u16,
    ));
    group
}

fn background(controls: &Rc<Controls>) -> rows::Group {
    let group = controls.group(n_("Background and Border"), |chart| !chart.three_d);
    controls.fill(
        &group,
        [n_("Background"), NO_FILL],
        n_("Background"),
        |chart| Some(chart.background.clone()),
        |chart, fill| chart.background = fill,
    );
    controls.line(
        &group,
        [n_("Border Line"), n_("Border Color"), n_("Border Width")],
        Some(n_("None")),
        n_("Borders"),
        |chart| has_border(chart).then_some(chart.border),
        |chart, change| chart.border = change.of(chart.border, BORDER),
    );
    group
}

fn cast(controls: &Rc<Controls>) -> rows::Group {
    let group = controls.group(n_("Shadow"), |chart| {
        !(chart.three_d && chart.kind == ChartKind::Pie)
    });
    shadow::add_rows(
        controls,
        &group,
        |chart| Some(shown_shadow(chart)),
        set_shadow,
    );
    group
}

fn shown_shadow(chart: &Chart) -> Shown {
    let looks: Vec<_> = (0..chart.series_count()).map(|s| chart.style(s)).collect();
    let cast = match looks.iter().any(|look| look.shadow) {
        true if chart.casts_one_shadow() => Cast::Group,
        true => Cast::Each,
        false => Cast::None,
    };
    // What the rows show is that of the series that cast one.
    let mut shadows = looks.iter().filter(|look| look.shadow);
    let look = shadows.next().map(|look| look.shadow_look);
    Shown {
        cast,
        together: chart.can_cast_one_shadow(),
        differs: shadows.any(|other| Some(other.shadow_look) != look),
        look: look.unwrap_or_default(),
    }
}

fn set_shadow(chart: &mut Chart, change: shadow::Change) {
    if let shadow::Change::Cast(cast) = change {
        if chart.can_cast_one_shadow() && cast != Cast::None {
            let together = cast == Cast::Group;
            if chart.kind.is_round() {
                chart.pie.group_shadow = together;
            } else {
                chart.group_shadow = together;
            }
        }
        for style in chart.styles_mut() {
            style.shadow = cast != Cast::None;
        }
    }
    for style in chart.styles_mut() {
        change.of(&mut style.shadow_look);
    }
}
