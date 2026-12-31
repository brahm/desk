// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Chart, Axis and Series tabs of the Inspector for a selected chart
//! (GRF-01 to GRF-20): the kind, 3D, title, legend, colors and data of
//! the chart; the scale, gridlines, labels and reference lines of its
//! axes; and the colors, value labels, trendlines and error bars of each
//! series.

#[cfg(test)]
mod lists_test;

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::chart::{
    BarShape, Chart, ChartKind, ChartLine, ChartPart, ChartText, Collection, DataSetName,
    ErrorAmount, ErrorBars, LabelPosition, Lighting, NumberStyle, ReferenceKind, ReferenceLine,
    Scale, SeriesFill, Symbol, TrendKind, Trendline, ValueAxis,
};
use desk_model::table::{Format, Negative, Num};

use crate::editing::TextEditor;
use crate::formatting::EditorOf;
use crate::formatting::{from_gdk, to_gdk};
use crate::i18n::{n_, tr};
use crate::rows;
use crate::table_pane::toggle;

/// The kinds of the menu, in the order of [`ChartKind::ALL`].
pub(crate) const KINDS: [&str; 14] = [
    n_("Column"),
    n_("Stacked Column"),
    n_("Bar"),
    n_("Stacked Bar"),
    n_("Line"),
    n_("Area"),
    n_("Stacked Area"),
    n_("Pie"),
    n_("Donut"),
    n_("Scatter"),
    n_("Bubble"),
    n_("Radar"),
    n_("Mixed"),
    n_("2-Axis"),
];

/// The parts of Chart Font before the series, in the order of
/// [`ChartGroups::text_part`] (B-013).
const TEXT_PARTS: [&str; 5] = [
    n_("Whole Chart"),
    n_("Title"),
    n_("Legend"),
    n_("Value Axis"),
    n_("Category Axis"),
];

const COLLECTIONS: [&str; 5] = [
    n_("Default"),
    n_("Pastel"),
    n_("Gray"),
    n_("Gradients"),
    n_("Textures"),
];

const TRENDS: [&str; 7] = [
    n_("None"),
    n_("Linear"),
    n_("Logarithmic"),
    n_("Polynomial"),
    n_("Power"),
    n_("Exponential"),
    n_("Moving Average"),
];

/// The kinds of reference lines, in the order of [`reference_kind`]
/// (W144).
const REFERENCES: [&str; 5] = [
    n_("Average"),
    n_("Median"),
    n_("Minimum"),
    n_("Maximum"),
    n_("Custom"),
];

/// The kind of reference line at a place of the menu, with the value of
/// a custom one.
fn reference_kind(index: u32, value: f64) -> ReferenceKind {
    match index {
        1 => ReferenceKind::Median,
        2 => ReferenceKind::Minimum,
        3 => ReferenceKind::Maximum,
        4 => ReferenceKind::Custom(Num(value)),
        _ => ReferenceKind::Average,
    }
}

/// The place of a kind of reference line in the menu.
fn reference_index(kind: ReferenceKind) -> u32 {
    match kind {
        ReferenceKind::Average => 0,
        ReferenceKind::Median => 1,
        ReferenceKind::Minimum => 2,
        ReferenceKind::Maximum => 3,
        ReferenceKind::Custom(_) => 4,
    }
}

const ERRORS: [&str; 5] = [
    n_("None"),
    n_("Fixed Value"),
    n_("Percentage"),
    n_("Standard Deviation"),
    n_("Standard Error"),
];

fn trend_index(trend: Option<&Trendline>) -> u32 {
    match trend.map(|t| t.kind) {
        None => 0,
        Some(TrendKind::Linear) => 1,
        Some(TrendKind::Logarithmic) => 2,
        Some(TrendKind::Polynomial(_)) => 3,
        Some(TrendKind::Power) => 4,
        Some(TrendKind::Exponential) => 5,
        Some(TrendKind::MovingAverage(_)) => 6,
    }
}

fn trend_kind(index: u32, order: u8) -> Option<TrendKind> {
    Some(match index {
        1 => TrendKind::Linear,
        2 => TrendKind::Logarithmic,
        3 => TrendKind::Polynomial(order.clamp(2, 6)),
        4 => TrendKind::Power,
        5 => TrendKind::Exponential,
        6 => TrendKind::MovingAverage(order.max(2)),
        _ => return None,
    })
}

fn error_index(errors: Option<&ErrorBars>) -> (u32, f64) {
    match errors.map(|e| &e.amount) {
        None => (0, 1.0),
        Some(ErrorAmount::Fixed(n)) => (1, n.0),
        Some(ErrorAmount::Percent(n)) => (2, n.0),
        Some(ErrorAmount::StandardDeviation(n)) => (3, n.0),
        Some(ErrorAmount::StandardError) => (4, 1.0),
        Some(ErrorAmount::Custom(_)) => (1, 1.0),
    }
}

fn error_amount(index: u32, value: f64) -> Option<ErrorAmount> {
    Some(match index {
        1 => ErrorAmount::Fixed(Num(value)),
        2 => ErrorAmount::Percent(Num(value)),
        3 => ErrorAmount::StandardDeviation(Num(value)),
        4 => ErrorAmount::StandardError,
        _ => return None,
    })
}

/// The groups of the tabs of a selected chart.
pub struct ChartGroups {
    /// The chart styles in view, with Copy, Paste and Create (W080).
    styles: rows::Group,
    /// Where the pictures of the styles go.
    style_holder: gtk::Box,
    /// What the pictures show: the styles and the chosen one.
    shown_styles: std::cell::RefCell<Option<(Vec<desk_model::ChartStyle>, Option<usize>)>>,
    paste_style: gtk::Button,
    editor: EditorOf,
    chart: rows::Group,
    scene: rows::Group,
    /// Chart Font of the Chart tab: the text of the whole chart or of one
    /// of its parts (GRF-08, B-013).
    font_group: rows::Group,
    text_part: rows::ComboRow,
    font: gtk::FontDialogButton,
    text_bold: gtk::ToggleButton,
    text_italic: gtk::ToggleButton,
    text_color: gtk::ColorDialogButton,
    text_size: rows::SpinRow,
    text_reset: gtk::Button,
    /// The parts that Text Of lists, in its order.
    text_parts: std::cell::RefCell<Vec<ChartPart>>,
    /// Interactive Chart of the Chart tab (W141).
    interactive: rows::Group,
    interactive_on: rows::SwitchRow,
    controls: rows::ComboRow,
    data_set_name: rows::ComboRow,
    data_set: rows::ComboRow,
    value_axis: rows::Group,
    /// Which value axis the Value Axis group shows, as Value (Y) and
    /// Value (X) of a scatter chart in the Axis tab of Pages 15.4 (W143).
    axis_which: rows::ComboRow,
    axis_at: Cell<u32>,
    /// The chart and the names of its value axes that `axis_at` is of.
    axes_of: std::cell::RefCell<Option<(Vec<desk_model::NodeId>, &'static [&'static str])>>,
    axis_line: rows::SwitchRow,
    min_label: rows::SwitchRow,
    minor_gridlines: rows::SwitchRow,
    /// Minor Steps and Label Angle of the Axis tab of Pages 15.4 (B-087).
    minor_steps: rows::SpinRow,
    label_angle: rows::SpinRow,
    ticks: rows::SwitchRow,
    prefix: rows::EntryRow,
    suffix: rows::EntryRow,
    category_axis: rows::Group,
    category_line: rows::SwitchRow,
    category_ticks: rows::SwitchRow,
    category_angle: rows::SpinRow,
    references: rows::Group,
    series: rows::Group,
    kind: rows::ComboRow,
    three_d: rows::SwitchRow,
    title_on: rows::SwitchRow,
    title: rows::EntryRow,
    pub(crate) caption: rows::SwitchRow,
    legend: rows::SwitchRow,
    colors: rows::ComboRow,
    gap: rows::SpinRow,
    percentages: rows::SwitchRow,
    inner_radius: rows::SpinRow,
    corners: rows::SpinRow,
    outside_corners: rows::SwitchRow,
    share_x: rows::SwitchRow,
    radar_circular: rows::SwitchRow,
    bubble_scale: rows::SpinRow,
    by_diameter: rows::SwitchRow,
    /// The button that opens the data, off for a chart of cells.
    data: rows::ActionRow,
    negative_bubbles: rows::SwitchRow,
    depth: rows::SpinRow,
    /// Rotation X and Y of the 3D Scene of Pages 15.4 (W146).
    rotation_x: rows::SpinRow,
    rotation_y: rows::SpinRow,
    lighting: rows::ComboRow,
    bevel: rows::SwitchRow,
    /// Bar Shape of the 3D Scene of Pages 15.4 (B-086).
    bar_shape: rows::ComboRow,
    min_on: rows::SwitchRow,
    min: rows::SpinRow,
    max_on: rows::SwitchRow,
    max: rows::SpinRow,
    steps: rows::SpinRow,
    scale: rows::ComboRow,
    gridlines: rows::SwitchRow,
    value_labels: rows::SwitchRow,
    decimals: rows::SpinRow,
    axis_title: rows::EntryRow,
    category_labels: rows::SwitchRow,
    category_gridlines: rows::SwitchRow,
    category_title: rows::EntryRow,
    reference_which: rows::ComboRow,
    reference_remove: gtk::Button,
    reference_kind: rows::ComboRow,
    reference_value: rows::SpinRow,
    reference_name: rows::EntryRow,
    reference_show_name: rows::SwitchRow,
    reference_show_value: rows::SwitchRow,
    /// The reference line the group shows, by its place on the value
    /// axis, and the chart it is of: another chart shows its first.
    reference: Cell<usize>,
    reference_of: std::cell::RefCell<Vec<desk_model::NodeId>>,
    which: rows::ComboRow,
    color: gtk::ColorDialogButton,
    labels: rows::SwitchRow,
    position: rows::ComboRow,
    symbol: rows::ComboRow,
    trend: rows::ComboRow,
    order: rows::SpinRow,
    equation: rows::SwitchRow,
    r_squared: rows::SwitchRow,
    errors: rows::ComboRow,
    error_value: rows::SpinRow,
    updating: Cell<bool>,
}

/// The value axis that Axis of the Value Axis group chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AxisChoice {
    /// The value axis, of y.
    Y,
    /// The axis of x of a scatter or a bubble chart.
    X,
    /// The second value axis of a 2-axis chart.
    Y2,
}

/// The names of the value axes of a chart, as the Axis tab of Pages 15.4
/// names them; one alone for a chart of one value axis.
fn axis_names(chart: &Chart) -> &'static [&'static str] {
    const XY: &[&str] = &[n_("Value (Y)"), n_("Value (X)")];
    const TWO: &[&str] = &[n_("Value (Y1)"), n_("Value (Y2)")];
    const ONE: &[&str] = &[n_("Value (Y)")];
    if chart.kind.has_x_values() {
        XY
    } else if chart.kind == ChartKind::TwoAxis {
        TWO
    } else {
        ONE
    }
}

/// The value axis of a chart at a place of [`axis_names`]; the first
/// beyond them.
fn axis_choice(chart: &Chart, at: u32) -> AxisChoice {
    match at {
        1 if chart.kind.has_x_values() => AxisChoice::X,
        1 if chart.kind == ChartKind::TwoAxis => AxisChoice::Y2,
        _ => AxisChoice::Y,
    }
}

impl ChartGroups {
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let switch = |title: &str| rows::SwitchRow::builder().title(tr(title)).build();
        let spin = |title: &str, min: f64, max: f64, step: f64| {
            let row = rows::SpinRow::with_range(min, max, step);
            row.set_title(&tr(title));
            row
        };
        let combo = |title: &str, items: &[&str]| {
            let names: Vec<String> = items.iter().map(|s| tr(s)).collect();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            rows::ComboRow::builder()
                .title(tr(title))
                .model(&gtk::StringList::new(&names))
                .build()
        };
        let kind = combo(n_("Chart Type"), &KINDS);
        let three_d = switch(n_("3D"));
        let title_on = switch(n_("Title"));
        let title = rows::EntryRow::builder().title(tr("Title Text")).build();
        // A line of text below the chart (PXV-24).
        let caption = switch(n_("Caption"));
        let legend = switch(n_("Legend"));
        let colors = combo(n_("Chart Colors"), &COLLECTIONS);
        let gap = spin(n_("Gap Between Bars"), 0.0, 500.0, 5.0);
        gap.set_unit(rows::Unit::Percent, &tr("Percent"));
        let percentages = switch(n_("Values as Percentages"));
        // The shapes of Pages 15.4 (W141, W142, W145).
        let inner_radius = spin(n_("Inner Radius"), 0.0, 95.0, 5.0);
        inner_radius.set_unit(rows::Unit::Percent, &tr("Percent"));
        let corners = spin(n_("Rounded Corners"), 0.0, 50.0, 5.0);
        corners.set_unit(rows::Unit::Percent, &tr("Percent"));
        let outside_corners = switch(n_("Outside Corners Only"));
        let share_x = switch(n_("Share X Values"));
        let radar_circular = switch(n_("Circular Grid"));
        let bubble_scale = spin(n_("Bubble Size"), 10.0, 300.0, 10.0);
        bubble_scale.set_unit(rows::Unit::Percent, &tr("Percent"));
        let by_diameter = switch(n_("Size by Diameter"));
        let negative_bubbles = switch(n_("Show Negative Bubbles"));
        let edit = gtk::Button::builder()
            .label(tr("Edit Data"))
            .action_name("win.edit-chart-data")
            .valign(gtk::Align::Center)
            .build();
        let data = rows::ActionRow::builder()
            .title(tr("Chart Data"))
            .activatable_widget(&edit)
            .build();
        data.add_suffix(&edit);
        let chart = rows::Group::builder().title(tr("Chart")).build();
        chart.add(&kind);
        chart.add(&data);
        chart.add(&title_on);
        chart.add(&title);
        chart.add(&caption);
        chart.add(&legend);
        chart.add(&colors);
        chart.add(&gap);
        chart.add(&corners);
        chart.add(&outside_corners);
        chart.add(&inner_radius);
        chart.add(&percentages);
        chart.add(&share_x);
        chart.add(&bubble_scale);
        chart.add(&by_diameter);
        chart.add(&negative_bubbles);
        chart.add(&radar_circular);
        chart.add(&three_d);
        let depth = spin(n_("Depth"), 10.0, 400.0, 10.0);
        depth.set_unit(rows::Unit::Percent, &tr("Percent"));
        let lighting = combo(n_("Lighting"), &[n_("Soft"), n_("Strong"), n_("Flat")]);
        let bevel = switch(n_("Bevel Edges"));
        let bar_shape = combo(n_("Bar Shape"), &[n_("Rectangle"), n_("Cylinder")]);
        // The angles the chart is seen from, as Rotation X and Y of Pages
        // 15.4, within those that Desk draws.
        let rotation_x = spin(n_("Rotation X"), 0.0, 45.0, 1.0);
        rotation_x.set_unit(rows::Unit::Degrees, &tr("Degrees, seen from above"));
        let rotation_y = spin(n_("Rotation Y"), -45.0, 45.0, 1.0);
        rotation_y.set_unit(rows::Unit::Degrees, &tr("Degrees, seen from the side"));
        let scene = rows::Group::builder().title(tr("3D Scene")).build();
        scene.add(&depth);
        scene.add(&rotation_x);
        scene.add(&rotation_y);
        scene.add(&lighting);
        scene.add(&bevel);
        scene.add(&bar_shape);

        // Chart Font (GRF-08): the font, style, color and size of the
        // text of the whole chart, or of its title, legend, axes or the
        // labels of one series apart (B-013).
        let text_part = rows::ComboRow::builder()
            .title(tr("Text Of"))
            .model(&gtk::StringList::new(&[]))
            .build();
        let font = gtk::FontDialogButton::builder()
            .dialog(&gtk::FontDialog::new())
            .level(gtk::FontLevel::Family)
            .valign(gtk::Align::Center)
            .build();
        let text_bold = toggle("format-text-bold-symbolic", n_("Bold"));
        let text_italic = toggle("format-text-italic-symbolic", n_("Italic"));
        let text_color = gtk::ColorDialogButton::builder()
            .dialog(&gtk::ColorDialog::new())
            .valign(gtk::Align::Center)
            .build();
        let font_row = rows::ActionRow::builder().title(tr("Font")).build();
        font_row.add_suffix(&font);
        font_row.add_suffix(&text_bold);
        font_row.add_suffix(&text_italic);
        font_row.add_suffix(&text_color);
        let text_size = spin(n_("Size"), 1.0, 400.0, 1.0);
        text_size.set_unit(rows::Unit::Points, &tr("Points"));
        let text_reset = gtk::Button::builder()
            .label(tr("Use Chart Font"))
            .margin_top(6)
            .build();
        let font_group = rows::Group::builder().title(tr("Chart Font")).build();
        font_group.add(&text_part);
        font_group.add(&font_row);
        font_group.add(&text_size);
        font_group.add(&text_reset);

        // Interactive Chart of Pages 15.4 (W141): the controls, where the
        // name of the data set shows, and the data set shown, which the
        // slider on the page also chooses.
        let interactive_on = switch(n_("Interactive Chart"));
        let controls = combo(
            n_("Controls"),
            &[n_("Slider and Buttons"), n_("Buttons Only")],
        );
        let data_set_name = combo(n_("Data Set Name"), &[n_("Below"), n_("Above"), n_("None")]);
        let data_set = rows::ComboRow::builder()
            .title(tr("Data Set"))
            .model(&gtk::StringList::new(&[]))
            .build();
        let interactive = rows::Group::builder()
            .title(tr("Interactive Chart"))
            .build();
        interactive.add(&interactive_on);
        interactive.add(&controls);
        interactive.add(&data_set_name);
        interactive.add(&data_set);

        let min_on = switch(n_("Fixed Minimum"));
        let min = spin(n_("Minimum"), -1e12, 1e12, 1.0);
        let max_on = switch(n_("Fixed Maximum"));
        let max = spin(n_("Maximum"), -1e12, 1e12, 1.0);
        let steps = spin(n_("Steps"), 0.0, 50.0, 1.0);
        steps.set_subtitle(&tr("0 for automatic"));
        let scale = combo(
            n_("Scale"),
            &[n_("Linear"), n_("Logarithmic"), n_("Percentage")],
        );
        let gridlines = switch(n_("Gridlines"));
        let value_labels = switch(n_("Value Labels"));
        let decimals = spin(n_("Decimals"), -1.0, 10.0, 1.0);
        decimals.set_subtitle(&tr("-1 for automatic"));
        let axis_title = rows::EntryRow::builder().title(tr("Axis Title")).build();
        let axis_which = rows::ComboRow::builder()
            .title(tr("Axis"))
            .model(&gtk::StringList::new(&[]))
            .build();
        let axis_line = switch(n_("Axis Line"));
        let min_label = switch(n_("Show Minimum Value"));
        let minor_gridlines = switch(n_("Minor Gridlines"));
        let minor_steps = spin(n_("Minor Steps"), 1.0, 9.0, 1.0);
        let label_angle = spin(n_("Label Angle"), -90.0, 90.0, 15.0);
        label_angle.set_unit(rows::Unit::Degrees, &tr("Degrees, counterclockwise"));
        let ticks = switch(n_("Tick Marks"));
        let prefix = rows::EntryRow::builder().title(tr("Prefix")).build();
        let suffix = rows::EntryRow::builder().title(tr("Suffix")).build();
        let value_axis = rows::Group::builder().title(tr("Value Axis")).build();
        value_axis.add(&axis_which);
        value_axis.add(&axis_title);
        value_axis.add(&axis_line);
        for row in [&min_on, &max_on] {
            value_axis.add(row);
        }
        value_axis.add(&min);
        value_axis.add(&max);
        value_axis.add(&steps);
        value_axis.add(&scale);
        value_axis.add(&value_labels);
        value_axis.add(&label_angle);
        value_axis.add(&decimals);
        value_axis.add(&prefix);
        value_axis.add(&suffix);
        value_axis.add(&min_label);
        value_axis.add(&gridlines);
        value_axis.add(&minor_gridlines);
        value_axis.add(&minor_steps);
        value_axis.add(&ticks);
        let category_labels = switch(n_("Category Labels"));
        let category_gridlines = switch(n_("Gridlines"));
        let category_title = rows::EntryRow::builder().title(tr("Axis Title")).build();
        let category_line = switch(n_("Axis Line"));
        let category_ticks = switch(n_("Tick Marks"));
        let category_angle = spin(n_("Label Angle"), -90.0, 90.0, 15.0);
        category_angle.set_unit(rows::Unit::Degrees, &tr("Degrees, counterclockwise"));
        let category_axis = rows::Group::builder().title(tr("Category Axis")).build();
        category_axis.add(&category_title);
        category_axis.add(&category_line);
        category_axis.add(&category_labels);
        category_axis.add(&category_angle);
        category_axis.add(&category_gridlines);
        category_axis.add(&category_ticks);

        // Reference Lines of the Axis tab of Pages 15.4 (W144): a line
        // chosen from those of the value axis, with Add and Remove.
        let reference_which = rows::ComboRow::builder()
            .title(tr("Reference Line"))
            .model(&gtk::StringList::new(&[]))
            .build();
        let icon_button = |icon: &str, tip: &str| {
            gtk::Button::builder()
                .icon_name(icon)
                .tooltip_text(tr(tip))
                .valign(gtk::Align::Center)
                .css_classes(["flat"])
                .build()
        };
        let reference_remove = icon_button("list-remove-symbolic", n_("Remove Reference Line"));
        reference_which.add_suffix(&reference_remove);
        let reference_kind = combo(n_("Type"), &REFERENCES);
        let reference_value = spin(n_("Value"), -1e12, 1e12, 1.0);
        reference_value.set_digits(2);
        let reference_name = rows::EntryRow::builder().title(tr("Name")).build();
        let reference_show_name = switch(n_("Show Name"));
        let reference_show_value = switch(n_("Show Value"));
        let add_reference = gtk::Button::builder()
            .label(tr("Add Reference Line"))
            .margin_top(6)
            .build();
        let references = rows::Group::builder().title(tr("Reference Lines")).build();
        references.add(&reference_which);
        references.add(&reference_kind);
        references.add(&reference_value);
        references.add(&reference_name);
        references.add(&reference_show_name);
        references.add(&reference_show_value);
        references.add(&add_reference);

        let which = rows::ComboRow::builder()
            .title(tr("Series"))
            .model(&gtk::StringList::new(&[]))
            .build();
        let color = gtk::ColorDialogButton::builder()
            .dialog(&gtk::ColorDialog::new())
            .valign(gtk::Align::Center)
            .build();
        which.add_suffix(&color);
        let labels = switch(n_("Value Labels"));
        let position = combo(
            n_("Label Position"),
            &[
                n_("Outside"),
                n_("Inside End"),
                n_("Middle"),
                n_("Inside Base"),
            ],
        );
        let symbol = combo(
            n_("Data Symbol"),
            &[
                n_("None"),
                n_("Circle"),
                n_("Triangle"),
                n_("Inverted Triangle"),
                n_("Square"),
                n_("Diamond"),
            ],
        );
        let trend = combo(n_("Trendline"), &TRENDS);
        let order = spin(n_("Order or Period"), 2.0, 6.0, 1.0);
        let equation = switch(n_("Show Equation"));
        let r_squared = switch(n_("Show R²"));
        let errors = combo(n_("Error Bars"), &ERRORS);
        let error_value = spin(n_("Amount"), 0.0, 1e9, 1.0);
        error_value.set_digits(2);
        let series = rows::Group::builder().title(tr("Series")).build();
        series.add(&which);
        series.add(&labels);
        series.add(&position);
        series.add(&symbol);
        series.add(&trend);
        series.add(&order);
        series.add(&equation);
        series.add(&r_squared);
        series.add(&errors);
        series.add(&error_value);

        let style_holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
        // One under the other, as the mockup of the pane draws them: side
        // by side they made the Inspector wider than its 404 px (AC-17 of
        // B-165).
        let style_buttons = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["linked"])
            .margin_top(6)
            .build();
        let style_button = |label: &str| {
            let button = gtk::Button::with_label(&tr(label));
            style_buttons.append(&button);
            button
        };
        let copy_style = style_button(n_("Copy Style"));
        let paste_style = style_button(n_("Paste Style"));
        let create_style = style_button(n_("Create Style"));
        copy_style.set_tooltip_text(Some(&tr("Copy Chart Style")));
        paste_style.set_tooltip_text(Some(&tr("Paste Chart Style")));
        create_style.set_tooltip_text(Some(&tr("Create Chart Style")));
        let styles_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        styles_box.append(&style_holder);
        styles_box.append(&style_buttons);
        let styles = rows::Group::builder().title(tr("Chart Styles")).build();
        styles.add(&styles_box);
        for (button, run) in [
            (&copy_style, TextEditor::copy_style as fn(&TextEditor)),
            (&paste_style, TextEditor::paste_chart_style),
            (&create_style, TextEditor::create_chart_style),
        ] {
            let editor = editor.clone();
            button.connect_clicked(move |_| {
                if let Some(editor) = editor() {
                    run(&editor);
                }
            });
        }

        let this = Rc::new(Self {
            styles,
            style_holder,
            shown_styles: std::cell::RefCell::new(None),
            paste_style,
            editor: editor.clone(),
            chart,
            scene,
            font_group,
            text_part,
            font,
            text_bold,
            text_italic,
            text_color,
            text_size,
            text_reset,
            text_parts: std::cell::RefCell::new(vec![ChartPart::Chart]),
            interactive,
            interactive_on,
            controls,
            data_set_name,
            data_set,
            value_axis,
            axis_which,
            axis_at: Cell::new(0),
            axes_of: std::cell::RefCell::new(None),
            axis_line,
            min_label,
            minor_gridlines,
            minor_steps,
            label_angle,
            ticks,
            prefix,
            suffix,
            category_axis,
            category_line,
            category_ticks,
            category_angle,
            references,
            series,
            kind,
            three_d,
            title_on,
            title,
            caption,
            legend,
            colors,
            gap,
            percentages,
            inner_radius,
            corners,
            outside_corners,
            share_x,
            radar_circular,
            bubble_scale,
            by_diameter,
            data,
            negative_bubbles,
            depth,
            rotation_x,
            rotation_y,
            lighting,
            bevel,
            bar_shape,
            min_on,
            min,
            max_on,
            max,
            steps,
            scale,
            gridlines,
            value_labels,
            decimals,
            axis_title,
            category_labels,
            category_gridlines,
            category_title,
            reference_which,
            reference_remove,
            reference_kind,
            reference_value,
            reference_name,
            reference_show_name,
            reference_show_value,
            reference: Cell::new(0),
            reference_of: std::cell::RefCell::new(Vec::new()),
            which,
            color,
            labels,
            position,
            symbol,
            trend,
            order,
            equation,
            r_squared,
            errors,
            error_value,
            updating: Cell::new(false),
        });
        this.connect(&editor);
        this.connect_references(&editor, &add_reference);
        this.connect_text(&editor);
        this
    }

    /// The groups: Chart Styles, Chart, Chart Font, 3D Scene and Interactive Chart
    /// for the Chart tab, the axes and their reference lines for the Axis
    /// tab and Series for the Series tab.
    pub fn groups(&self) -> [&rows::Group; 9] {
        [
            &self.styles,
            &self.chart,
            &self.font_group,
            &self.scene,
            &self.interactive,
            &self.value_axis,
            &self.references,
            &self.category_axis,
            &self.series,
        ]
    }

    /// The reference lines: adding and removing one, choosing one, and
    /// its settings (W144).
    fn connect_references(self: &Rc<Self>, editor: &EditorOf, add: &gtk::Button) {
        type Change = fn(&ChartGroups, &mut Chart);
        let make = |this: &Rc<Self>, f: Change| {
            let weak = Rc::downgrade(this);
            let editor = editor.clone();
            move || {
                let Some(this) = weak.upgrade() else { return };
                if this.updating.get() {
                    return;
                }
                if let Some(editor) = editor() {
                    editor.change_chart("Reference Line", |chart| f(&this, chart));
                    this.show(&editor);
                }
            }
        };
        let f = make(self, |this, c| {
            let lines = &mut c.value_axis.reference_lines;
            this.reference.set(lines.len());
            lines.push(ReferenceLine {
                kind: ReferenceKind::Average,
                name: tr("Average"),
                show_name: true,
                show_value: true,
                line: ChartLine::REFERENCE,
            });
        });
        add.connect_clicked(move |_| f());
        let f = make(self, |this, c| {
            let lines = &mut c.value_axis.reference_lines;
            let at = this.reference.get();
            if at < lines.len() {
                lines.remove(at);
                this.reference.set(at.saturating_sub(1));
            }
        });
        self.reference_remove.connect_clicked(move |_| f());
        let f = make(self, |this, c| {
            let shown = desk_model::chart::value_axis_values(c);
            let spin = this.reference_value.value();
            if let Some(line) = this.reference_line(c) {
                // A line made custom keeps the value it marked.
                let value = match line.kind {
                    ReferenceKind::Custom(v) => v.0,
                    old => old.value(&shown).unwrap_or(spin),
                };
                let kind = reference_kind(this.reference_kind.selected(), value);
                // A name that was that of its kind, in this language or
                // in English, follows the new kind.
                let old = REFERENCES.get(reference_index(line.kind) as usize);
                if old.is_some_and(|n| line.name == *n || line.name == tr(n))
                    && let Some(new) = REFERENCES.get(reference_index(kind) as usize)
                {
                    line.name = tr(new);
                }
                line.kind = kind;
            }
        });
        self.reference_kind.connect_selected_notify(move |_| f());
        let f = make(self, |this, c| {
            let value = this.reference_value.value();
            if let Some(line) = this.reference_line(c)
                && matches!(line.kind, ReferenceKind::Custom(_))
            {
                line.kind = ReferenceKind::Custom(Num(value));
            }
        });
        self.reference_value.connect_value_notify(move |_| f());
        let f = make(self, |this, c| {
            let name = this.reference_name.text().to_string();
            if let Some(line) = this.reference_line(c) {
                line.name = name;
            }
        });
        self.reference_name.connect_apply(move |_| f());
        let switches: [(&rows::SwitchRow, Change); 2] = [
            (&self.reference_show_name, |this, c| {
                let on = this.reference_show_name.is_active();
                if let Some(line) = this.reference_line(c) {
                    line.show_name = on;
                }
            }),
            (&self.reference_show_value, |this, c| {
                let on = this.reference_show_value.is_active();
                if let Some(line) = this.reference_line(c) {
                    line.show_value = on;
                }
            }),
        ];
        for (row, f) in switches {
            let f = make(self, f);
            row.connect_active_notify(move |_| f());
        }
        // Another line shows its settings.
        let weak = Rc::downgrade(self);
        let editor = editor.clone();
        self.reference_which.connect_selected_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() || row.selected() == gtk::INVALID_LIST_POSITION {
                return;
            }
            this.reference.set(row.selected() as usize);
            if let Some(editor) = editor() {
                this.show(&editor);
            }
        });
    }

    /// The part whose text Chart Font shows (B-013).
    fn text_part(&self) -> ChartPart {
        let at = self.text_part.selected();
        self.text_parts
            .borrow()
            .get(at as usize)
            .copied()
            .unwrap_or(ChartPart::Chart)
    }

    /// Chart Font: each control changes the text of the part chosen, and
    /// Use Chart Font gives it that of the chart again (B-013).
    fn connect_text(self: &Rc<Self>, editor: &EditorOf) {
        type Change = fn(&ChartGroups, &mut ChartText);
        let make = |this: &Rc<Self>, f: Change| {
            let weak = Rc::downgrade(this);
            let editor = editor.clone();
            move || {
                let Some(this) = weak.upgrade() else { return };
                if this.updating.get() {
                    return;
                }
                if let Some(editor) = editor() {
                    let part = this.text_part();
                    editor.change_chart("Chart Font", |chart| {
                        chart.change_text(part, |t| f(&this, t));
                    });
                    this.show(&editor);
                }
            }
        };
        let f = make(self, |this, t| {
            if let Some(family) = this.font.font_desc().and_then(|d| d.family()) {
                t.font = family.to_string();
            }
        });
        self.font.connect_font_desc_notify(move |_| f());
        let f = make(self, |this, t| t.bold = this.text_bold.is_active());
        self.text_bold.connect_toggled(move |_| f());
        let f = make(self, |this, t| t.italic = this.text_italic.is_active());
        self.text_italic.connect_toggled(move |_| f());
        let f = make(self, |this, t| t.color = from_gdk(&this.text_color.rgba()));
        self.text_color.connect_rgba_notify(move |_| f());
        // The caption is of the object, and not of its chart.
        let weak = Rc::downgrade(self);
        let editor_of = editor.clone();
        self.caption.connect_active_notify(move |row| {
            if weak.upgrade().is_some_and(|this| !this.updating.get())
                && let Some(editor) = editor_of()
            {
                editor.show_captions(false, row.is_active());
            }
        });
        // The size of the whole chart scales the parts of their own.
        let weak = Rc::downgrade(self);
        let editor_of = editor.clone();
        self.text_size.connect_value_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            if let Some(editor) = editor_of() {
                let part = this.text_part();
                let size = (row.value() * 1000.0).round().clamp(1.0, 400_000.0) as u32;
                editor.change_chart("Chart Font", |chart| chart.set_text_size(part, size));
                this.show(&editor);
            }
        });
        let weak = Rc::downgrade(self);
        let editor_of = editor.clone();
        self.text_reset.connect_clicked(move |_| {
            let Some(this) = weak.upgrade() else { return };
            if let Some(editor) = editor_of() {
                let part = this.text_part();
                editor.change_chart("Chart Font", |chart| chart.clear_text(part));
                this.show(&editor);
            }
        });
        let weak = Rc::downgrade(self);
        let editor = editor.clone();
        self.text_part.connect_selected_notify(move |_| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            if let Some(editor) = editor() {
                this.show(&editor);
            }
        });
    }

    /// Chart Font: the parts, and the text of the one chosen. A chart
    /// with no axes lists none; a scatter or a bubble chart lists the
    /// series it plots, by their y values, as its legend does.
    fn show_text(&self, chart: &Chart) {
        let mut parts = vec![(ChartPart::Chart, tr(TEXT_PARTS[0]))];
        let named = [
            ChartPart::Title,
            ChartPart::Legend,
            ChartPart::ValueAxis,
            ChartPart::CategoryAxis,
        ];
        for (part, name) in named.into_iter().zip(&TEXT_PARTS[1..]) {
            let axis = matches!(part, ChartPart::ValueAxis | ChartPart::CategoryAxis);
            if !(axis && chart.kind.is_round()) {
                parts.push((part, tr(name)));
            }
        }
        if chart.kind.has_x_values() {
            for ps in chart.point_series() {
                parts.push((ChartPart::Series(ps.y), chart.series_name(ps.y).to_owned()));
            }
        } else {
            for s in 0..chart.series_count() {
                parts.push((ChartPart::Series(s), chart.series_name(s).to_owned()));
            }
        }
        let was = self.text_part();
        let names: Vec<&str> = parts.iter().map(|(_, n)| n.as_str()).collect();
        self.text_part.set_names(&names);
        let at = parts.iter().position(|(p, _)| *p == was).unwrap_or(0);
        *self.text_parts.borrow_mut() = parts.into_iter().map(|(p, _)| p).collect();
        self.text_part.set_selected(at as u32);
        let part = self.text_part();
        let text = chart.text_of(part);
        let family = self.font.font_desc().and_then(|d| d.family());
        if family.as_deref() != Some(text.font.as_str()) {
            let mut desc = gtk::pango::FontDescription::new();
            desc.set_family(&text.font);
            self.font.set_font_desc(&desc);
        }
        // A title is bold until its own text says otherwise.
        let bold = if part == ChartPart::Title {
            chart.title_bold()
        } else {
            text.bold
        };
        if self.text_bold.is_active() != bold {
            self.text_bold.set_active(bold);
        }
        if self.text_italic.is_active() != text.italic {
            self.text_italic.set_active(text.italic);
        }
        self.text_color.set_rgba(&to_gdk(text.color));
        let size = f64::from(text.size) / 1000.0;
        if (self.text_size.value() - size).abs() > 1e-9 {
            self.text_size.set_value(size);
        }
        self.text_reset.set_visible(chart.has_own_text(part));
    }

    /// Interactive Chart: shown for the kinds that can be, in 2D (W141).
    fn show_interactive(&self, chart: &Chart) {
        self.interactive
            .set_visible(chart.kind.can_be_interactive() && !chart.three_d);
        let on = chart.interactive.is_some();
        if self.interactive_on.is_active() != on {
            self.interactive_on.set_active(on);
        }
        for row in [&self.controls, &self.data_set_name, &self.data_set] {
            row.set_visible(on);
        }
        let interactive = chart.interactive.unwrap_or_default();
        self.controls
            .set_selected(u32::from(interactive.buttons_only));
        self.data_set_name.set_selected(match interactive.name {
            DataSetName::Below => 0,
            DataSetName::Above => 1,
            DataSetName::None => 2,
        });
        let names: Vec<&str> = (0..chart.category_count())
            .map(|c| chart.category_name(c))
            .collect();
        self.data_set.set_names(&names);
        if let Some(shown) = chart.shown_data_set() {
            self.data_set.set_selected(shown as u32);
        }
    }

    /// The reference line the group shows, in a chart being changed.
    fn reference_line<'a>(&self, chart: &'a mut Chart) -> Option<&'a mut ReferenceLine> {
        chart
            .value_axis
            .reference_lines
            .get_mut(self.reference.get())
    }

    /// The value axis that the Value Axis group shows of a chart: the
    /// second one of a scatter, a bubble or a 2-axis chart when Axis
    /// chooses it, else the first (W143).
    fn axis_of<'a>(&self, chart: &'a mut Chart) -> &'a mut ValueAxis {
        match axis_choice(chart, self.axis_at.get()) {
            AxisChoice::X => &mut chart.x_axis,
            AxisChoice::Y2 => &mut chart.value_axis2,
            AxisChoice::Y => &mut chart.value_axis,
        }
    }

    /// The series the Series group shows.
    fn series_index(&self) -> usize {
        let i = self.which.selected();
        if i == gtk::INVALID_LIST_POSITION {
            0
        } else {
            i as usize
        }
    }

    fn connect(self: &Rc<Self>, editor: &EditorOf) {
        type Change = fn(&ChartGroups, &mut Chart);
        let make = |this: &Rc<Self>, name: &'static str, f: Change| {
            let weak = Rc::downgrade(this);
            let editor = editor.clone();
            move || {
                let Some(this) = weak.upgrade() else { return };
                if this.updating.get() {
                    return;
                }
                if let Some(editor) = editor() {
                    editor.change_chart(name, |chart| f(&this, chart));
                    this.show(&editor);
                }
            }
        };
        let combos: [(&rows::ComboRow, &'static str, Change); 12] = [
            (&self.controls, "Interactive Chart", |this, c| {
                if let Some(i) = c.interactive.as_mut() {
                    i.buttons_only = this.controls.selected() == 1;
                }
            }),
            (&self.data_set_name, "Interactive Chart", |this, c| {
                if let Some(i) = c.interactive.as_mut() {
                    i.name = match this.data_set_name.selected() {
                        1 => DataSetName::Above,
                        2 => DataSetName::None,
                        _ => DataSetName::Below,
                    };
                }
            }),
            (&self.data_set, "Data Set", |this, c| {
                let at = this.data_set.selected();
                if let Some(i) = c.interactive.as_mut()
                    && at != gtk::INVALID_LIST_POSITION
                {
                    i.shown = at;
                }
            }),
            (&self.kind, "Chart Type", |this, c| {
                if let Some(kind) = ChartKind::ALL.get(this.kind.selected() as usize) {
                    c.set_kind(*kind, &tr("Size"));
                }
            }),
            (&self.colors, "Chart Colors", |this, c| {
                if let Some(collection) = Collection::ALL.get(this.colors.selected() as usize) {
                    c.apply_collection(*collection);
                }
            }),
            (&self.bar_shape, "Bar Shape", |this, c| {
                c.scene.bar_shape = match this.bar_shape.selected() {
                    1 => BarShape::Cylinder,
                    _ => BarShape::Rectangle,
                };
            }),
            (&self.lighting, "Lighting", |this, c| {
                c.scene.lighting = match this.lighting.selected() {
                    1 => Lighting::CenterLeft,
                    2 => Lighting::Center,
                    _ => Lighting::Default,
                };
            }),
            (&self.scale, "Scale", |this, c| {
                this.axis_of(c).scale = match this.scale.selected() {
                    1 => Scale::Logarithmic,
                    2 => Scale::Percent,
                    _ => Scale::Linear,
                };
            }),
            (&self.position, "Value Labels", |this, c| {
                let s = this.series_index();
                series_style(c, s).labels.position = match this.position.selected() {
                    1 => LabelPosition::InsideEnd,
                    2 => LabelPosition::Middle,
                    3 => LabelPosition::InsideBase,
                    _ => LabelPosition::Outside,
                };
            }),
            (&self.symbol, "Data Symbol", |this, c| {
                let s = this.series_index();
                series_style(c, s).symbol = match this.symbol.selected() {
                    1 => Symbol::Circle,
                    2 => Symbol::Triangle,
                    3 => Symbol::InvertedTriangle,
                    4 => Symbol::Square,
                    5 => Symbol::Diamond,
                    _ => Symbol::None,
                };
            }),
            (&self.trend, "Trendline", set_trend),
            (&self.errors, "Error Bars", set_errors),
        ];
        for (row, name, f) in combos {
            let f = make(self, name, f);
            row.connect_selected_notify(move |_| f());
        }
        let switches: [(&rows::SwitchRow, &'static str, Change); 26] = [
            (&self.interactive_on, "Interactive Chart", |this, c| {
                c.interactive = this
                    .interactive_on
                    .is_active()
                    .then(|| c.interactive.unwrap_or_default());
            }),
            (&self.outside_corners, "Rounded Corners", |this, c| {
                c.outside_corners_only = this.outside_corners.is_active();
            }),
            (&self.share_x, "Share X Values", |this, c| {
                c.share_x = this.share_x.is_active();
            }),
            (&self.radar_circular, "Circular Grid", |this, c| {
                c.radar_circular = this.radar_circular.is_active();
            }),
            (&self.by_diameter, "Bubble Size", |this, c| {
                c.bubble.by_diameter = this.by_diameter.is_active();
            }),
            (&self.negative_bubbles, "Bubble Size", |this, c| {
                c.bubble.negative = this.negative_bubbles.is_active();
            }),
            (&self.three_d, "3D", |this, c| {
                c.three_d = this.three_d.is_active()
            }),
            (&self.title_on, "Title", |this, c| {
                c.title = this.title_on.is_active().then(|| {
                    let t = this.title.text().to_string();
                    if t.is_empty() { tr("Title") } else { t }
                });
            }),
            (&self.legend, "Legend", |this, c| {
                c.legend = this.legend.is_active()
            }),
            (&self.percentages, "Percentages", |this, c| {
                c.pie.percentages = this.percentages.is_active();
            }),
            (&self.bevel, "Bevel Edges", |this, c| {
                c.scene.bevel = this.bevel.is_active()
            }),
            (&self.min_on, "Axis Scale", |this, c| {
                this.axis_of(c).min = this.min_on.is_active().then(|| Num(this.min.value()));
            }),
            (&self.max_on, "Axis Scale", |this, c| {
                this.axis_of(c).max = this.max_on.is_active().then(|| Num(this.max.value()));
            }),
            (&self.gridlines, "Gridlines", |this, c| {
                this.axis_of(c).gridlines = this.gridlines.is_active();
            }),
            (&self.value_labels, "Axis Labels", |this, c| {
                this.axis_of(c).labels = this.value_labels.is_active();
            }),
            (&self.category_labels, "Axis Labels", |this, c| {
                c.category_axis.labels = this.category_labels.is_active();
            }),
            (&self.category_gridlines, "Gridlines", |this, c| {
                c.category_axis.gridlines = this.category_gridlines.is_active();
            }),
            (&self.axis_line, "Axis Line", |this, c| {
                this.axis_of(c).line = this.axis_line.is_active();
            }),
            (&self.min_label, "Axis Labels", |this, c| {
                this.axis_of(c).min_label = this.min_label.is_active();
            }),
            (&self.minor_gridlines, "Gridlines", |this, c| {
                this.axis_of(c).minor_gridlines = this.minor_gridlines.is_active();
            }),
            (&self.ticks, "Tick Marks", |this, c| {
                this.axis_of(c).ticks = this.ticks.is_active();
            }),
            (&self.category_line, "Axis Line", |this, c| {
                c.category_axis.line = this.category_line.is_active();
            }),
            (&self.category_ticks, "Tick Marks", |this, c| {
                c.category_axis.ticks = this.category_ticks.is_active();
            }),
            (&self.labels, "Value Labels", |this, c| {
                let s = this.series_index();
                series_style(c, s).labels.show = this.labels.is_active();
            }),
            (&self.equation, "Trendline", set_trend),
            (&self.r_squared, "Trendline", set_trend),
        ];
        for (row, name, f) in switches {
            let f = make(self, name, f);
            row.connect_active_notify(move |_| f());
        }
        let spins: [(&rows::SpinRow, &'static str, Change); 16] = [
            (&self.inner_radius, "Inner Radius", |this, c| {
                c.inner_radius = this.inner_radius.value() as u8;
            }),
            (&self.corners, "Rounded Corners", |this, c| {
                c.corner_radius = this.corners.value() as u8;
            }),
            (&self.bubble_scale, "Bubble Size", |this, c| {
                c.bubble.scale = this.bubble_scale.value() as u16;
            }),
            (&self.gap, "Gap Between Bars", |this, c| {
                c.bar_gap = this.gap.value() as u16
            }),
            (&self.depth, "Depth", |this, c| {
                c.scene.depth = this.depth.value() as u16
            }),
            (&self.rotation_x, "Rotate", |this, c| {
                c.scene.pitch = this.rotation_x.value().round().clamp(0.0, 45.0) as i8;
            }),
            (&self.rotation_y, "Rotate", |this, c| {
                c.scene.yaw = this.rotation_y.value().round().clamp(-45.0, 45.0) as i8;
            }),
            (&self.min, "Axis Scale", |this, c| {
                if this.min_on.is_active() {
                    this.axis_of(c).min = Some(Num(this.min.value()));
                }
            }),
            (&self.max, "Axis Scale", |this, c| {
                if this.max_on.is_active() {
                    this.axis_of(c).max = Some(Num(this.max.value()));
                }
            }),
            (&self.steps, "Axis Scale", |this, c| {
                let n = this.steps.value() as u8;
                this.axis_of(c).steps = (n > 0).then_some(n);
            }),
            (&self.decimals, "Number Format", |this, c| {
                let d = this.decimals.value();
                set_decimals(&mut this.axis_of(c).number, (d >= 0.0).then_some(d as u8));
            }),
            (&self.minor_steps, "Gridlines", |this, c| {
                this.axis_of(c).minor_steps =
                    this.minor_steps.value().round().clamp(1.0, 9.0) as u8;
            }),
            (&self.label_angle, "Axis Labels", |this, c| {
                let a = this.label_angle.value().round().clamp(-90.0, 90.0);
                this.axis_of(c).label_angle = a as i16;
            }),
            (&self.category_angle, "Axis Labels", |this, c| {
                let a = this.category_angle.value().round().clamp(-90.0, 90.0);
                c.category_axis.label_angle = a as i16;
            }),
            (&self.order, "Trendline", set_trend),
            (&self.error_value, "Error Bars", set_errors),
        ];
        for (row, name, f) in spins {
            let f = make(self, name, f);
            row.connect_value_notify(move |_| f());
        }
        let entries: [(&rows::EntryRow, &'static str, Change); 5] = [
            (&self.title, "Title", |this, c| {
                let t = this.title.text().to_string();
                c.title = (!t.is_empty()).then_some(t);
            }),
            (&self.axis_title, "Axis Title", |this, c| {
                let t = this.axis_title.text().to_string();
                this.axis_of(c).title = (!t.is_empty()).then_some(t);
            }),
            (&self.category_title, "Axis Title", |this, c| {
                let t = this.category_title.text().to_string();
                c.category_axis.title = (!t.is_empty()).then_some(t);
            }),
            (&self.prefix, "Number Format", |this, c| {
                this.axis_of(c).number.prefix = this.prefix.text().to_string();
            }),
            (&self.suffix, "Number Format", |this, c| {
                this.axis_of(c).number.suffix = this.suffix.text().to_string();
            }),
        ];
        for (row, name, f) in entries {
            let f = make(self, name, f);
            row.connect_apply(move |_| f());
        }
        {
            let f = make(self, "Series Color", |this, c| {
                let s = this.series_index();
                series_style(c, s).fill = SeriesFill::Color(from_gdk(&this.color.rgba()));
            });
            self.color.connect_rgba_notify(move |_| f());
        }
        // Another value axis shows its settings.
        {
            let weak = Rc::downgrade(self);
            let editor = editor.clone();
            self.axis_which.connect_selected_notify(move |row| {
                let Some(this) = weak.upgrade() else { return };
                if this.updating.get() || row.selected() == gtk::INVALID_LIST_POSITION {
                    return;
                }
                this.axis_at.set(row.selected());
                if let Some(editor) = editor() {
                    this.show(&editor);
                }
            });
        }
        // Another series shows its settings.
        let weak = Rc::downgrade(self);
        let editor = editor.clone();
        self.which.connect_selected_notify(move |_| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            if let Some(editor) = editor() {
                this.show(&editor);
            }
        });
    }

    /// The pictures of the chart styles, with the one the chart looks
    /// like chosen; drawn again only when they change.
    fn show_styles(&self, editor: &TextEditor) {
        self.paste_style
            .set_sensitive(editor.can_paste_chart_style());
        let shown = (editor.chart_styles(), editor.current_chart_style());
        if self.shown_styles.borrow().as_ref() == Some(&shown) {
            return;
        }
        while let Some(child) = self.style_holder.first_child() {
            self.style_holder.remove(&child);
        }
        let editor_of = self.editor.clone();
        let grid = crate::chart_styles::grid(&shown.0, shown.1, move |style| {
            if let Some(editor) = editor_of() {
                editor.apply_chart_style(style);
            }
        });
        self.style_holder.append(&grid);
        *self.shown_styles.borrow_mut() = Some(shown);
    }

    /// Shows the selected chart.
    pub fn show(&self, editor: &TextEditor) {
        let Some(chart) = editor.selected_chart() else {
            return;
        };
        self.updating.set(true);
        // A locked chart is not edited either (PXV-16).
        let editable = !editor.selection_locked();
        for group in self.groups() {
            group.set_sensitive(editable);
        }
        self.show_styles(editor);
        let set_spin = |row: &rows::SpinRow, v: f64| {
            if (row.value() - v).abs() > 1e-9 {
                row.set_value(v);
            }
        };
        let set_switch = |row: &rows::SwitchRow, on: bool| {
            if row.is_active() != on {
                row.set_active(on);
            }
        };
        let set_entry = |row: &rows::EntryRow, text: &str| {
            if row.text() != text {
                row.set_text(text);
            }
        };
        let kind = ChartKind::ALL
            .iter()
            .position(|k| *k == chart.kind)
            .unwrap_or(0);
        self.kind.set_selected(kind as u32);
        set_switch(&self.three_d, chart.three_d);
        self.three_d.set_sensitive(chart.kind.has_3d());
        self.scene.set_visible(chart.three_d);
        set_switch(&self.title_on, chart.title.is_some());
        set_entry(&self.title, chart.title.as_deref().unwrap_or_default());
        set_switch(&self.caption, editor.caption_shown());
        set_switch(&self.legend, chart.legend);
        self.gap.set_visible(chart.kind.has_bars());
        set_spin(&self.gap, f64::from(chart.bar_gap));
        let pie = chart.kind.is_round();
        self.percentages.set_visible(pie);
        set_switch(&self.percentages, chart.pie.percentages);
        self.corners.set_visible(chart.kind.has_bars());
        set_spin(&self.corners, f64::from(chart.corner_radius));
        self.outside_corners
            .set_visible(chart.kind.has_bars() && chart.corner_radius > 0);
        set_switch(&self.outside_corners, chart.outside_corners_only);
        self.inner_radius
            .set_visible(chart.kind == ChartKind::Donut);
        set_spin(&self.inner_radius, f64::from(chart.inner_radius));
        self.share_x.set_visible(chart.kind.has_x_values());
        set_switch(&self.share_x, chart.share_x);
        let bubble = chart.kind == ChartKind::Bubble;
        for row in [&self.by_diameter, &self.negative_bubbles] {
            row.set_visible(bubble);
        }
        self.bubble_scale.set_visible(bubble);
        set_spin(&self.bubble_scale, f64::from(chart.bubble.scale));
        self.data.set_sensitive(chart.cells.is_none());
        set_switch(&self.by_diameter, chart.bubble.by_diameter);
        set_switch(&self.negative_bubbles, chart.bubble.negative);
        self.radar_circular
            .set_visible(chart.kind == ChartKind::Radar);
        set_switch(&self.radar_circular, chart.radar_circular);
        set_spin(&self.depth, f64::from(chart.scene.depth));
        set_spin(&self.rotation_x, f64::from(chart.scene.pitch));
        set_spin(&self.rotation_y, f64::from(chart.scene.yaw));
        self.lighting.set_selected(match chart.scene.lighting {
            Lighting::CenterLeft => 1,
            Lighting::Center => 2,
            _ => 0,
        });
        set_switch(&self.bevel, chart.scene.bevel);
        // Columns and bars take a shape; pies, lines and areas none.
        let bars = chart.kind.has_bars();
        self.bar_shape.set_visible(bars);
        // A cylinder has no edges to bevel.
        self.bevel
            .set_visible(!(bars && chart.scene.bar_shape == BarShape::Cylinder));
        self.bar_shape.set_selected(match chart.scene.bar_shape {
            BarShape::Rectangle => 0,
            BarShape::Cylinder => 1,
        });
        self.show_interactive(&chart);
        self.show_text(&chart);
        self.value_axis.set_visible(!pie);
        let selected = editor.selected_objects();
        if *self.reference_of.borrow() != selected {
            self.reference.set(0);
            *self.reference_of.borrow_mut() = selected;
        }
        // Another chart, or a kind whose second axis is another, shows
        // its first value axis.
        let axes_of = (self.reference_of.borrow().clone(), axis_names(&chart));
        if *self.axes_of.borrow() != Some(axes_of.clone()) {
            self.axis_at.set(0);
            *self.axes_of.borrow_mut() = Some(axes_of);
        }
        self.show_references(&chart);
        // The value axis chosen, of those the chart has (W143).
        let names: Vec<String> = axis_names(&chart).iter().map(|n| tr(n)).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        if self.axis_at.get() as usize >= names.len() {
            self.axis_at.set(0);
        }
        self.axis_which.set_names(&names);
        self.axis_which.set_selected(self.axis_at.get());
        self.axis_which.set_visible(names.len() > 1);
        let choice = axis_choice(&chart, self.axis_at.get());
        let axis = match choice {
            AxisChoice::X => &chart.x_axis,
            AxisChoice::Y2 => &chart.value_axis2,
            AxisChoice::Y => &chart.value_axis,
        };
        // Percentages and a log scale are of the values of y.
        self.scale.set_visible(choice != AxisChoice::X);
        // The gridlines across the plot are those of the first axis.
        for row in [&self.gridlines, &self.minor_gridlines] {
            row.set_visible(choice != AxisChoice::Y2);
        }
        self.minor_steps.set_visible(choice != AxisChoice::Y2);
        // A logarithmic scale has no minor gridlines.
        self.minor_steps
            .set_sensitive(axis.minor_gridlines && axis.scale != Scale::Logarithmic);
        // The labels of a radar chart go round it, level.
        let radar = chart.kind == ChartKind::Radar;
        self.label_angle.set_visible(!radar);
        self.category_angle.set_visible(!radar);
        // The references of W144 are on the value axis of y.
        self.references
            .set_visible(self.references.is_visible() && choice == AxisChoice::Y);
        set_switch(&self.axis_line, axis.line);
        set_switch(&self.min_label, axis.min_label);
        set_switch(&self.minor_gridlines, axis.minor_gridlines);
        set_spin(&self.minor_steps, f64::from(axis.minor_steps));
        set_spin(&self.label_angle, f64::from(axis.label_angle));
        set_switch(&self.ticks, axis.ticks);
        set_entry(&self.prefix, &axis.number.prefix);
        set_entry(&self.suffix, &axis.number.suffix);
        set_switch(&self.min_on, axis.min.is_some());
        set_switch(&self.max_on, axis.max.is_some());
        if let Some(min) = axis.min {
            set_spin(&self.min, min.0);
        }
        if let Some(max) = axis.max {
            set_spin(&self.max, max.0);
        }
        self.min.set_sensitive(axis.min.is_some());
        self.max.set_sensitive(axis.max.is_some());
        set_spin(&self.steps, f64::from(axis.steps.unwrap_or(0)));
        self.scale.set_selected(match axis.scale {
            Scale::Linear => 0,
            Scale::Logarithmic => 1,
            Scale::Percent => 2,
        });
        set_switch(&self.gridlines, axis.gridlines);
        set_switch(&self.value_labels, axis.labels);
        set_spin(
            &self.decimals,
            decimals_of(&axis.number).map_or(-1.0, f64::from),
        );
        set_entry(&self.axis_title, axis.title.as_deref().unwrap_or_default());
        let category = &chart.category_axis;
        // A scatter or a bubble chart has no categories along x, but a
        // value axis, chosen above.
        self.category_axis
            .set_visible(!pie && !chart.kind.has_x_values());
        set_switch(&self.category_line, category.line);
        set_switch(&self.category_ticks, category.ticks);
        set_switch(&self.category_labels, category.labels);
        set_spin(&self.category_angle, f64::from(category.label_angle));
        set_switch(&self.category_gridlines, category.gridlines);
        set_entry(
            &self.category_title,
            category.title.as_deref().unwrap_or_default(),
        );
        // The series, by name: of a scatter or a bubble chart, those of
        // the y values that it plots (W142).
        let names: Vec<String> = if chart.kind.has_x_values() {
            chart
                .point_series()
                .iter()
                .map(|ps| chart.series_name(ps.y).to_owned())
                .collect()
        } else {
            (0..chart.series_count())
                .map(|s| chart.series_name(s).to_owned())
                .collect()
        };
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let shown = self.series_index().min(names.len().saturating_sub(1));
        self.which.set_names(&names);
        self.which.set_selected(shown as u32);
        let style = chart.style(look_of(&chart, shown));
        self.color.set_rgba(&to_gdk(style.color()));
        set_switch(&self.labels, style.labels.show);
        self.position.set_selected(match style.labels.position {
            LabelPosition::Outside => 0,
            LabelPosition::InsideEnd => 1,
            LabelPosition::Middle => 2,
            LabelPosition::InsideBase => 3,
        });
        let lines = matches!(
            chart.kind,
            ChartKind::Line
                | ChartKind::Scatter
                | ChartKind::Radar
                | ChartKind::Mixed
                | ChartKind::TwoAxis
        );
        self.symbol.set_visible(lines);
        self.symbol.set_selected(match style.symbol {
            Symbol::None => 0,
            Symbol::Circle => 1,
            Symbol::Triangle => 2,
            Symbol::InvertedTriangle => 3,
            Symbol::Square => 4,
            Symbol::Diamond => 5,
        });
        // An interactive chart shows one value of a series at a time,
        // which no trendline fits (W141).
        let trends =
            chart.kind.has_trendlines() && !chart.three_d && chart.shown_data_set().is_none();
        self.trend.set_visible(trends);
        self.trend.set_selected(trend_index(style.trend.as_ref()));
        let order = match style.trend.as_ref().map(|t| t.kind) {
            Some(TrendKind::Polynomial(n) | TrendKind::MovingAverage(n)) => f64::from(n),
            _ => 2.0,
        };
        set_spin(&self.order, order);
        let has_order = matches!(
            style.trend.as_ref().map(|t| t.kind),
            Some(TrendKind::Polynomial(_) | TrendKind::MovingAverage(_))
        );
        self.order.set_visible(trends && has_order);
        let has_trend = trends && style.trend.is_some();
        self.equation.set_visible(has_trend);
        self.r_squared.set_visible(has_trend);
        set_switch(
            &self.equation,
            style.trend.as_ref().is_some_and(|t| t.show_equation),
        );
        set_switch(
            &self.r_squared,
            style.trend.as_ref().is_some_and(|t| t.show_r_squared),
        );
        // Pages 15.4 offers no error bars on an interactive chart, which
        // shows one value of a series at a time.
        let errors =
            chart.kind.has_error_bars() && !chart.three_d && chart.shown_data_set().is_none();
        self.errors.set_visible(errors);
        let (error, value) = error_index(style.errors.as_ref());
        self.errors.set_selected(error);
        set_spin(&self.error_value, value);
        self.error_value
            .set_visible(errors && matches!(error, 1..=3));
        self.updating.set(false);
    }
}

impl ChartGroups {
    /// The reference lines of the value axis, and the settings of the one
    /// chosen (W144): only charts with a plot across have them.
    fn show_references(&self, chart: &Chart) {
        self.references
            .set_visible(!chart.kind.is_round() && chart.kind != ChartKind::Radar);
        let lines = &chart.value_axis.reference_lines;
        let at = self.reference.get().min(lines.len().saturating_sub(1));
        self.reference.set(at);
        let names: Vec<String> = lines
            .iter()
            .enumerate()
            .map(|(i, l)| {
                if l.name.is_empty() {
                    tr("Line {number}").replace("{number}", &(i + 1).to_string())
                } else {
                    l.name.clone()
                }
            })
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        self.reference_which.set_names(&names);
        let line = lines.get(at);
        let shown = line.is_some();
        self.reference_which.set_visible(shown);
        self.reference_kind.set_visible(shown);
        self.reference_name.set_visible(shown);
        self.reference_show_name.set_visible(shown);
        self.reference_show_value.set_visible(shown);
        let Some(line) = line else {
            self.reference_value.set_visible(false);
            return;
        };
        self.reference_which.set_selected(at as u32);
        self.reference_kind.set_selected(reference_index(line.kind));
        let custom = match line.kind {
            ReferenceKind::Custom(v) => Some(v.0),
            _ => None,
        };
        self.reference_value.set_visible(custom.is_some());
        if let Some(v) = custom
            && (self.reference_value.value() - v).abs() > 1e-9
        {
            self.reference_value.set_value(v);
        }
        if self.reference_name.text() != line.name {
            self.reference_name.set_text(&line.name);
        }
        if self.reference_show_name.is_active() != line.show_name {
            self.reference_show_name.set_active(line.show_name);
        }
        if self.reference_show_value.is_active() != line.show_value {
            self.reference_show_value.set_active(line.show_value);
        }
    }
}

/// The series whose look the nth series of the Series group shows: of a
/// scatter or a bubble chart, that of its y values (W142).
fn look_of(chart: &Chart, shown: usize) -> usize {
    if chart.kind.has_x_values() {
        chart.point_series().get(shown).map_or(shown, |ps| ps.y)
    } else {
        shown
    }
}

/// How many decimals the numbers of an axis have; none for as many as they
/// need.
fn decimals_of(style: &NumberStyle) -> Option<u8> {
    match style.format {
        Some(Format::Number { decimals, .. }) => decimals,
        _ => None,
    }
}

/// Gives the numbers of an axis so many decimals.
fn set_decimals(style: &mut NumberStyle, count: Option<u8>) {
    match &mut style.format {
        Some(Format::Number { decimals, .. }) => *decimals = count,
        format => {
            *format = count.map(|_| Format::Number {
                decimals: count,
                thousands: true,
                negative: Negative::Minus,
            });
        }
    }
}

/// The style of a series, made when the chart has none of its own yet.
fn series_style(chart: &mut Chart, s: usize) -> &mut desk_model::chart::SeriesStyle {
    let s = look_of(chart, s);
    while chart.series.len() <= s {
        let n = chart.series.len();
        chart.series.push(chart.style(n));
    }
    &mut chart.series[s]
}

fn set_trend(this: &ChartGroups, chart: &mut Chart) {
    let s = this.series_index();
    let order = this.order.value() as u8;
    let kind = trend_kind(this.trend.selected(), order);
    let equation = this.equation.is_active();
    let r_squared = this.r_squared.is_active();
    let style = series_style(chart, s);
    style.trend = kind.map(|kind| Trendline {
        kind,
        show_equation: equation,
        show_r_squared: r_squared,
        ..style.trend.take().unwrap_or_else(|| Trendline::new(kind))
    });
}

fn set_errors(this: &ChartGroups, chart: &mut Chart) {
    let s = this.series_index();
    let amount = error_amount(this.errors.selected(), this.error_value.value());
    let style = series_style(chart, s);
    style.errors = amount.map(|amount| match style.errors.take() {
        Some(errors) => ErrorBars { amount, ..errors },
        None => ErrorBars::new(amount),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grf_13_grf_14_the_menus_come_back_to_their_place() {
        for i in 0..TRENDS.len() as u32 {
            let kind = trend_kind(i, 3);
            let line = kind.map(Trendline::new);
            assert_eq!(trend_index(line.as_ref()), i);
        }
        for i in 0..ERRORS.len() as u32 {
            let bars = error_amount(i, 2.0).map(ErrorBars::new);
            assert_eq!(error_index(bars.as_ref()).0, i);
        }
        assert_eq!(KINDS.len(), ChartKind::ALL.len());
    }

    #[test]
    fn w144_the_kinds_of_reference_lines_come_back_to_their_place() {
        for i in 0..REFERENCES.len() as u32 {
            assert_eq!(reference_index(reference_kind(i, 7.0)), i);
        }
        assert_eq!(reference_kind(4, 7.0), ReferenceKind::Custom(Num(7.0)));
    }

    #[test]
    fn w143_axis_chooses_among_the_value_axes_of_the_chart() {
        let scatter = Chart::new(ChartKind::Bubble);
        assert_eq!(axis_names(&scatter), ["Value (Y)", "Value (X)"]);
        assert_eq!(axis_choice(&scatter, 0), AxisChoice::Y);
        assert_eq!(axis_choice(&scatter, 1), AxisChoice::X);
        let two = Chart::new(ChartKind::TwoAxis);
        assert_eq!(axis_names(&two), ["Value (Y1)", "Value (Y2)"]);
        assert_eq!(axis_choice(&two, 1), AxisChoice::Y2);
        // One value axis: whatever was chosen on another chart is its own.
        let column = Chart::new(ChartKind::Column);
        assert_eq!(axis_names(&column).len(), 1);
        assert_eq!(axis_choice(&column, 1), AxisChoice::Y);
    }
}
