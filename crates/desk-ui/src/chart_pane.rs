// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Chart, Axis and Series tabs of the Inspector for a selected chart
//! (GRF-01 to GRF-20): the kind, 3D, title, legend, colors and data of
//! the chart; the scale, gridlines, labels and reference lines of its
//! axes; and the colors, value labels, trendlines and error bars of each
//! series.

mod axis_tab;
#[cfg(test)]
mod axis_tab_test;
mod chart_tab;
#[cfg(test)]
mod chart_tab_test;
mod controls;
#[cfg(test)]
mod lists_test;
#[cfg(test)]
mod pane_test;
mod shadow;

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::chart::{
    Chart, ChartKind, ChartPart, ChartText, Collection, DataSetName, ErrorAmount, ErrorBars,
    LabelPosition, SeriesFill, Symbol, TrendKind, Trendline,
};
use desk_model::table::Num;

use crate::editing::TextEditor;
use crate::formatting::EditorOf;
use crate::formatting::{from_gdk, to_gdk};
use crate::i18n::{n_, tr};
use crate::rows;
use crate::table_pane::toggle;
use controls::Controls;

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
    /// What the kind of chart has, from the 3D scene down.
    kind_groups: [rows::Group; 6],
    /// The rows of one axis at a time.
    axis_groups: [rows::Group; 9],
    rows: Rc<Controls>,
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
    series: rows::Group,
    kind: rows::ComboRow,
    three_d: rows::SwitchRow,
    title_on: rows::SwitchRow,
    title: rows::EntryRow,
    pub(crate) caption: rows::SwitchRow,
    legend: rows::SwitchRow,
    colors: rows::ComboRow,
    percentages: rows::SwitchRow,
    inner_radius: rows::SpinRow,
    share_x: rows::SwitchRow,
    bubble_scale: rows::SpinRow,
    by_diameter: rows::SwitchRow,
    /// The button that opens the data, off for a chart of cells.
    data: rows::ActionRow,
    negative_bubbles: rows::SwitchRow,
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
        let controls_of = Controls::new(editor.clone());
        let kind = combo(n_("Chart Type"), &KINDS);
        let three_d = switch(n_("3D"));
        let title_on = switch(n_("Title"));
        let title = rows::EntryRow::builder().title(tr("Title Text")).build();
        // A line of text below the chart (PXV-24).
        let caption = switch(n_("Caption"));
        let legend = switch(n_("Legend"));
        let colors = combo(n_("Chart Colors"), &COLLECTIONS);
        let percentages = switch(n_("Values as Percentages"));
        // The shapes of Pages 15.4 (W141, W142).
        let inner_radius = spin(n_("Inner Radius"), 0.0, 95.0, 5.0);
        inner_radius.set_unit(rows::Unit::Percent, &tr("Percent"));
        let share_x = switch(n_("Share X Values"));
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
        chart.add(&chart_tab::large_data_set(&controls_of));
        chart.add(&title_on);
        chart.add(&title);
        chart.add(&chart_tab::title_position(&controls_of));
        chart.add(&legend);
        chart.add(&caption);
        chart.add(&chart_tab::border(&controls_of));
        chart.add(&colors);
        chart.add(&inner_radius);
        chart.add(&percentages);
        chart.add(&share_x);
        chart.add(&bubble_scale);
        chart.add(&by_diameter);
        chart.add(&negative_bubbles);
        chart.add(&three_d);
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
            font_group,
            kind_groups: chart_tab::groups(&controls_of),
            axis_groups: axis_tab::groups(&controls_of),
            rows: controls_of,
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
            series,
            kind,
            three_d,
            title_on,
            title,
            caption,
            legend,
            colors,
            percentages,
            inner_radius,
            share_x,
            bubble_scale,
            by_diameter,
            data,
            negative_bubbles,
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
        // A row can have others come and go.
        let weak = Rc::downgrade(&this);
        this.rows.connect_changed(move |editor| {
            if let Some(this) = weak.upgrade() {
                this.show(editor);
            }
        });
        this.connect_text(&editor);
        this
    }

    /// The groups of the Chart tab, of the Axis tab and of the Series tab.
    pub fn tabs(&self) -> [Vec<&rows::Group>; 3] {
        let first = [
            &self.styles,
            &self.chart,
            &self.font_group,
            &self.interactive,
        ];
        [
            first.into_iter().chain(&self.kind_groups).collect(),
            self.axis_groups.iter().collect(),
            vec![&self.series],
        ]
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
        let combos: [(&rows::ComboRow, &'static str, Change); 9] = [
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
        let switches: [(&rows::SwitchRow, &'static str, Change); 11] = [
            (&self.interactive_on, "Interactive Chart", |this, c| {
                c.interactive = this
                    .interactive_on
                    .is_active()
                    .then(|| c.interactive.unwrap_or_default());
            }),
            (&self.share_x, "Share X Values", |this, c| {
                c.share_x = this.share_x.is_active();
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
        let spins: [(&rows::SpinRow, &'static str, Change); 4] = [
            (&self.inner_radius, "Inner Radius", |this, c| {
                c.inner_radius = this.inner_radius.value() as u8;
            }),
            (&self.bubble_scale, "Bubble Size", |this, c| {
                c.bubble.scale = this.bubble_scale.value() as u16;
            }),
            (&self.order, "Trendline", set_trend),
            (&self.error_value, "Error Bars", set_errors),
        ];
        for (row, name, f) in spins {
            let f = make(self, name, f);
            row.connect_value_notify(move |_| f());
        }
        let entries: [(&rows::EntryRow, &'static str, Change); 1] =
            [(&self.title, "Title", |this, c| {
                let t = this.title.text().to_string();
                c.title = (!t.is_empty()).then_some(t);
            })];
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
        for group in self.tabs().into_iter().flatten() {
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
        self.rows.show(&chart);
        set_switch(&self.title_on, chart.title.is_some());
        set_entry(&self.title, chart.title.as_deref().unwrap_or_default());
        set_switch(&self.caption, editor.caption_shown());
        set_switch(&self.legend, chart.legend);
        let pie = chart.kind.is_round();
        self.percentages.set_visible(pie);
        set_switch(&self.percentages, chart.pie.percentages);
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
        self.show_interactive(&chart);
        self.show_text(&chart);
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

/// The series whose look the nth series of the Series group shows: of a
/// scatter or a bubble chart, that of its y values (W142).
fn look_of(chart: &Chart, shown: usize) -> usize {
    if chart.kind.has_x_values() {
        chart.point_series().get(shown).map_or(shown, |ps| ps.y)
    } else {
        shown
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
}
