// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Chart, Axis and Series tabs of the Inspector for a selected chart
//! (GRF-01 to GRF-20): the kind, 3D, title, legend, colors and data of
//! the chart; the scale, gridlines, labels and reference lines of its
//! axes; and the colors, value labels, trendlines and error bars of each
//! series. A pie has the Wedges tab in place of the last two, and a donut
//! the Segments tab. While one series or slice is chosen, the Style tab has
//! its look.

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
mod series_tab;
#[cfg(test)]
mod series_tab_test;
mod shadow;
mod style_tab;
#[cfg(test)]
mod style_tab_test;
mod wedges_tab;
#[cfg(test)]
mod wedges_tab_test;

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::chart::{Chart, ChartKind, ChartPart, ChartText, Collection, DataSetName};

use crate::editing::TextEditor;
use crate::formatting::EditorOf;
use crate::formatting::{from_gdk, to_gdk};
use crate::i18n::{n_, tr};
use crate::inspector::Context;
use crate::rows;
use crate::table_pane::toggle;
use controls::Controls;
use series_tab::{Chosen, Series};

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
    /// The list of the series, or of the slices of a pie, first in the tab of
    /// each.
    choice: rows::Group,
    /// The rows of all the series, or of one of them.
    series_groups: [rows::Group; 10],
    /// The rows of all the slices of a pie or a donut, or of one of them.
    wedge_groups: [rows::Group; 6],
    /// The look of the series or the slice that is chosen.
    style_groups: [rows::Group; 5],
    chosen: Chosen,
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
    kind: rows::ComboRow,
    three_d: rows::SwitchRow,
    title_on: rows::SwitchRow,
    title: rows::EntryRow,
    pub(crate) caption: rows::SwitchRow,
    legend: rows::SwitchRow,
    colors: rows::ComboRow,
    share_x: rows::SwitchRow,
    /// The button that opens the data, off for a chart of cells.
    data: rows::ActionRow,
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
        // The shapes of Pages 15.4 (W141, W142).
        let share_x = switch(n_("Share X Values"));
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
        chart.add(&share_x);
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

        let series = Series {
            controls: controls_of.clone(),
            chosen: Chosen::default(),
        };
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
            choice: series_tab::choice(&series),
            series_groups: series_tab::groups(&series),
            wedge_groups: wedges_tab::groups(&series),
            style_groups: style_tab::groups(&series),
            chosen: series.chosen,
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
            kind,
            three_d,
            title_on,
            title,
            caption,
            legend,
            colors,
            share_x,
            data,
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

    /// Calls `follow` when one series is chosen, or all of them.
    pub fn connect_chosen(&self, follow: impl Fn() + 'static) {
        self.chosen.connect_changed(follow);
    }

    /// The tabs to show for a chart that is not locked, by what is chosen of
    /// it.
    pub fn context(&self, editor: &TextEditor) -> Option<Context> {
        let chart = editor.selected_chart()?;
        let one = self.chosen.one(&chart).is_some();
        Some(match chart.kind {
            ChartKind::Pie if one => Context::Wedge,
            ChartKind::Pie => Context::Pie,
            ChartKind::Donut if one => Context::Segment,
            ChartKind::Donut => Context::Donut,
            _ if one => Context::Series,
            _ => Context::Chart,
        })
    }

    /// The list that chooses a series.
    #[cfg(test)]
    pub(crate) fn list_of_series(&self) -> gtk::DropDown {
        let rows = pane_test::descendants(self.choice.widget().upcast_ref());
        let mut lists = rows.into_iter().filter_map(|row| row.downcast().ok());
        lists.next().unwrap()
    }

    /// Leaves the series that was chosen, for all of them.
    pub fn choose_all(&self) {
        self.chosen.choose(None);
    }

    /// The groups of the Chart tab, of the Axis tab, of the Series tab, of the
    /// tab that a pie and a donut have in place of these two, and of the Style
    /// tab.
    pub fn tabs(&self) -> [Vec<&rows::Group>; 5] {
        let first = [
            &self.styles,
            &self.chart,
            &self.font_group,
            &self.interactive,
        ];
        [
            first.into_iter().chain(&self.kind_groups).collect(),
            self.axis_groups.iter().collect(),
            [&self.choice]
                .into_iter()
                .chain(&self.series_groups)
                .collect(),
            [&self.choice]
                .into_iter()
                .chain(&self.wedge_groups)
                .collect(),
            self.style_groups.iter().collect(),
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
        let combos: [(&rows::ComboRow, &'static str, Change); 5] = [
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
        ];
        for (row, name, f) in combos {
            let f = make(self, name, f);
            row.connect_selected_notify(move |_| f());
        }
        let switches: [(&rows::SwitchRow, &'static str, Change); 5] = [
            (&self.interactive_on, "Interactive Chart", |this, c| {
                c.interactive = this
                    .interactive_on
                    .is_active()
                    .then(|| c.interactive.unwrap_or_default());
            }),
            (&self.share_x, "Share X Values", |this, c| {
                c.share_x = this.share_x.is_active();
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
        ];
        for (row, name, f) in switches {
            let f = make(self, name, f);
            row.connect_active_notify(move |_| f());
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
        // Another chart starts with all of its series.
        let own = editor.selected_objects();
        if own.len() != 1 || own.first() != self.rows.chart().get().as_ref() {
            self.choose_all();
        }
        self.updating.set(true);
        // A locked chart is not edited either (PXV-16).
        let editable = !editor.selection_locked();
        for group in self.tabs().into_iter().flatten() {
            group.set_sensitive(editable);
        }
        self.show_styles(editor);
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
        self.share_x.set_visible(chart.kind.has_x_values());
        set_switch(&self.share_x, chart.share_x);
        self.data.set_sensitive(chart.cells.is_none());
        self.show_interactive(&chart);
        self.show_text(&chart);
        self.updating.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grf_01_each_kind_of_chart_has_its_name() {
        assert_eq!(KINDS.len(), ChartKind::ALL.len());
    }
}
