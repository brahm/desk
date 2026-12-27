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
mod cells_groups;
#[cfg(test)]
mod cells_groups_test;
mod chart_tab;
#[cfg(test)]
mod chart_tab_test;
mod colors;
#[cfg(test)]
mod colors_test;
mod controls;
mod labels_tab;
#[cfg(test)]
mod labels_tab_test;
mod line_tabs;
#[cfg(test)]
mod line_tabs_test;
#[cfg(test)]
mod lists_test;
#[cfg(test)]
mod pane_test;
mod part_tabs;
#[cfg(test)]
mod part_tabs_test;
mod series_tab;
#[cfg(test)]
mod series_tab_test;
mod shadow;
mod style_tab;
#[cfg(test)]
mod style_tab_test;
mod text_rows;
#[cfg(test)]
mod text_rows_test;
#[cfg(test)]
mod types_test;
mod wedges_tab;
#[cfg(test)]
mod wedges_tab_test;

use std::cell::{Cell, OnceCell};
use std::rc::Rc;

use adw::prelude::*;
use desk_model::chart::{Chart, ChartKind, ChartPart, DataSetName, Element};

use crate::editing::TextEditor;
use crate::formatting::EditorOf;
use crate::i18n::{n_, tr};
use crate::inspector::Context;
use crate::rows;
use controls::Controls;
use labels_tab::Label;
use part_tabs::PartTabs;
use series_tab::{Chosen, Series};
pub(crate) use text_rows::part_name;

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
    kind_groups: [rows::Group; 7],
    /// The rows of one axis at a time.
    axis_groups: [rows::Group; 10],
    /// The list of the series, or of the slices of a pie, first in the tab of
    /// each.
    choice: rows::Group,
    /// The cells of the series and its place, after the list.
    cells: rows::Group,
    /// The rows of all the series, or of one of them.
    series_groups: [rows::Group; 10],
    /// The rows of all the slices of a pie or a donut, or of one of them.
    wedge_groups: [rows::Group; 6],
    /// The look of the series or the slice that is chosen.
    style_groups: [rows::Group; 5],
    chosen: Chosen,
    /// The tabs of the title and of the legend, made when one is chosen.
    parts: OnceCell<PartTabs>,
    /// The labels chosen, and their tab, made when some are.
    label: Label,
    labels: OnceCell<Vec<rows::Group>>,
    line: line_tabs::Line,
    lines: OnceCell<[rows::Group; 3]>,
    rows: Rc<Controls>,
    /// Chart Font of the Chart tab: the text of the whole chart or of one
    /// of its parts (GRF-08, B-013).
    font_group: rows::Group,
    /// Interactive Chart of the Chart tab (W141).
    interactive: rows::Group,
    controls: rows::ComboRow,
    data_set_name: rows::ComboRow,
    data_set: rows::ComboRow,
    title_on: rows::SwitchRow,
    title: rows::EntryRow,
    pub(crate) caption: rows::SwitchRow,
    legend: rows::SwitchRow,
    share_x: rows::SwitchRow,
    updating: Cell<bool>,
}

impl ChartGroups {
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let switch = |title: &str| rows::SwitchRow::builder().title(tr(title)).build();
        let combo = |title: &str, items: &[&str]| {
            let names: Vec<String> = items.iter().map(|s| tr(s)).collect();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            rows::ComboRow::builder()
                .title(tr(title))
                .model(&gtk::StringList::new(&names))
                .build()
        };
        let controls_of = Controls::new(editor.clone());
        let title_on = switch(n_("Title"));
        let title = rows::EntryRow::builder().title(tr("Title Text")).build();
        // A line of text below the chart (PXV-24).
        let caption = switch(n_("Caption"));
        let legend = switch(n_("Legend"));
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
        chart.add(&chart_tab::chart_type(&controls_of));
        chart.add(&data);
        chart.add(&chart_tab::large_data_set(&controls_of));
        chart.add(&title_on);
        chart.add(&title);
        chart.add(&chart_tab::title_position(&controls_of));
        chart.add(&legend);
        chart.add(&caption);
        chart.add(&chart_tab::border(&controls_of));
        chart.add(&share_x);
        // Interactive Chart of Pages 15.4 (W141): the controls, where the
        // name of the data set shows, and the data set shown, which the
        // slider on the page also chooses.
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
            font_group: text_rows::chart_font(&controls_of),
            kind_groups: chart_tab::groups(&controls_of),
            axis_groups: axis_tab::groups(&controls_of),
            choice: series_tab::choice(&series),
            cells: cells_groups::data(&series),
            series_groups: series_tab::groups(&series),
            wedge_groups: wedges_tab::groups(&series),
            style_groups: style_tab::groups(&series),
            chosen: series.chosen,
            parts: OnceCell::new(),
            label: Label::default(),
            labels: OnceCell::new(),
            line: Rc::new(Cell::new(Element::Legend)),
            lines: OnceCell::new(),
            rows: controls_of,
            interactive,
            controls,
            data_set_name,
            data_set,
            title_on,
            title,
            caption,
            legend,
            share_x,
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
        this
    }

    /// Has the rows show the part of the chart that is chosen.
    fn follow(&self, editor: &TextEditor) {
        self.chosen.follow(editor.chosen_series());
        match editor.chosen_elements()[..] {
            [Element::Text(part)] => self.label.follow(part),
            [part] => self.line.set(part),
            _ => {}
        }
    }

    /// The tabs to show for a chart that is not locked, by what is chosen of
    /// it.
    pub fn context(&self, editor: &TextEditor) -> Option<Context> {
        let chart = editor.selected_chart()?;
        self.follow(editor);
        let one = !self.chosen.is_all(&chart);
        match editor.chosen_elements()[..] {
            [Element::Text(ChartPart::Title)] => return Some(Context::ChartTitle),
            [Element::Text(_)] => return Some(Context::ChartLabels),
            [Element::Legend] => return Some(Context::Legend),
            [Element::ErrorBars(..)] => return Some(Context::ErrorBars),
            [Element::Trendline(_)] => return Some(Context::Trendline),
            [Element::Reference(..)] => return Some(Context::ReferenceLine),
            _ => {}
        }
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
            [&self.choice, &self.cells]
                .into_iter()
                .chain(&self.series_groups)
                .collect(),
            [&self.choice, &self.cells]
                .into_iter()
                .chain(&self.wedge_groups)
                .collect(),
            self.style_groups.iter().collect(),
        ]
    }

    /// The groups of the Title tab, and of the Style and the Arrange tab of the
    /// legend.
    pub fn part_tabs(&self) -> [Vec<&rows::Group>; 3] {
        let parts = self.parts.get_or_init(|| PartTabs::new(&self.rows));
        [
            parts.title.iter().collect(),
            parts.legend.iter().collect(),
            vec![&parts.place],
        ]
    }

    /// The groups of the Labels tab.
    pub fn labels_tab(&self) -> Vec<&rows::Group> {
        let groups = || labels_tab::groups(&self.rows, &self.label);
        self.labels.get_or_init(groups).iter().collect()
    }

    /// The groups of the tab of error bars, and those of the tab of a trendline
    /// or of a reference line.
    pub fn line_tabs(&self) -> [Vec<&rows::Group>; 2] {
        let groups = || line_tabs::groups(&self.rows, &self.line);
        let [bars, stroke, shadow] = self.lines.get_or_init(groups);
        [vec![bars, shadow], vec![stroke, shadow]]
    }

    /// Interactive Chart, of the interactive types (W141).
    fn show_interactive(&self, chart: &Chart) {
        self.interactive.set_visible(chart.interactive.is_some());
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
        let combos: [(&rows::ComboRow, &'static str, Change); 3] = [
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
        ];
        for (row, name, f) in combos {
            let f = make(self, name, f);
            row.connect_selected_notify(move |_| f());
        }
        let switches: [(&rows::SwitchRow, &'static str, Change); 3] = [
            (&self.share_x, "Share X Values", |this, c| {
                c.share_x = this.share_x.is_active();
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
        // The caption is of the object, and not of its chart.
        let weak = Rc::downgrade(self);
        let editor = editor.clone();
        self.caption.connect_active_notify(move |row| {
            if weak.upgrade().is_some_and(|this| !this.updating.get())
                && let Some(editor) = editor()
            {
                editor.show_captions(false, row.is_active());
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
        self.follow(editor);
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
        self.rows.show(&chart);
        set_switch(&self.title_on, chart.title.is_some());
        set_entry(&self.title, chart.title.as_deref().unwrap_or_default());
        set_switch(&self.caption, editor.caption_shown());
        set_switch(&self.legend, chart.legend);
        self.share_x.set_visible(chart.kind.has_x_values());
        set_switch(&self.share_x, chart.share_x);
        self.show_interactive(&chart);
        self.updating.set(false);
    }
}
