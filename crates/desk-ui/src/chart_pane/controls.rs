// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The rows of the panes of a chart, each made of what it shows of a chart
//! and of what it changes in it. A row that has nothing to show of a chart
//! is not there for it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use desk_model::chart::{Chart, ChartLine, DEFAULT_SHADOW, NumberStyle};
use desk_model::table::{Border, Format, Locale, Negative};
use desk_model::{Fill, NodeId};

use crate::cell_format_pane::{FormatRows, Formatted, free_number, show_free_number};
use crate::editing::TextEditor;
use crate::fill_rows::{FillRows, Kind};
use crate::formatting::EditorOf;
use crate::graphic_pane::BLUE;
use crate::i18n::{n_, tr};
use crate::rows;
use crate::table_lines::{Change, LineRows};

/// What the lack of a fill is called.
pub(super) const NO_FILL: &str = n_("No Fill");

/// What shows a chart in a row.
type Show = Rc<dyn Fn(&Chart)>;

/// What a change does after it.
type After = Box<dyn Fn(&TextEditor)>;

/// The rows of the panes, with the editor whose chart they change.
pub(super) struct Controls {
    editor: EditorOf,
    updating: Cell<bool>,
    shows: RefCell<Vec<Show>>,
    after: RefCell<Option<After>>,
    /// How the numbers of the rows are written.
    locale: Rc<RefCell<Locale>>,
    /// The chart that the rows show.
    chart: Rc<Cell<Option<NodeId>>>,
}

/// A change of one of the rows of a line of a chart.
#[derive(Clone, Copy)]
pub(super) enum LineChange {
    Line(Change),
    Shadow(bool),
}

impl LineChange {
    /// Changes a line and whether it shows. One that shows again looks as it
    /// did.
    pub(super) fn apply(self, on: &mut bool, line: &mut ChartLine) {
        match self {
            Self::Line(change) => {
                let new = change.of(on.then_some(line.line), line.line);
                *on = new.is_some();
                line.line = new.unwrap_or(line.line);
            }
            Self::Shadow(on) => line.shadow = on.then_some(DEFAULT_SHADOW),
        }
    }
}

/// The places in the menu of formats of those that a label can have (NS-0463).
const LABEL_FORMATS: [usize; 7] = [1, 2, 3, 4, 6, 8, 9];

/// The format that the rows show for a label that has none of its own: in a
/// spreadsheet that of its cells, elsewhere a number as it is.
fn format_of(editor: &TextEditor, style: &NumberStyle) -> Format {
    match &style.format {
        Some(format) => format.clone(),
        None if editor.document().sheets().is_some() => Format::Automatic,
        None => Format::Number {
            decimals: None,
            thousands: true,
            negative: Negative::Minus,
        },
    }
}

/// What a spin row takes: the least and the most, the step, and the unit with
/// what it means.
pub(super) struct Numbers {
    pub(super) range: (f64, f64),
    pub(super) step: f64,
    pub(super) unit: Option<(rows::Unit, &'static str)>,
}

impl Controls {
    pub(super) fn new(editor: EditorOf) -> Rc<Self> {
        Rc::new(Self {
            editor,
            updating: Cell::new(false),
            shows: RefCell::new(Vec::new()),
            after: RefCell::new(None),
            locale: Rc::default(),
            chart: Rc::default(),
        })
    }

    /// Calls `after` when a row has changed the chart.
    pub(super) fn connect_changed(&self, after: impl Fn(&TextEditor) + 'static) {
        *self.after.borrow_mut() = Some(Box::new(after));
    }

    /// Shows a chart in every row.
    pub(super) fn show(&self, chart: &Chart) {
        let was = self.updating.replace(true);
        if let Some(editor) = (self.editor)() {
            self.locale.replace(editor.locale());
            self.chart.set(editor.selected_objects().first().copied());
        }
        // A row can add others, which show the chart after it.
        for i in 0.. {
            let Some(show) = self.shows.borrow().get(i).cloned() else {
                break;
            };
            show(chart);
        }
        self.updating.set(was);
    }

    pub(super) fn on_show(&self, show: impl Fn(&Chart) + 'static) {
        self.shows.borrow_mut().push(Rc::new(show));
    }

    /// What a row calls with its new value: a step of the history that changes
    /// the chart, but not while the rows show one.
    pub(super) fn changes<T: 'static>(
        self: &Rc<Self>,
        name: &'static str,
        set: impl Fn(&mut Chart, T) + 'static,
    ) -> impl Fn(T) + 'static {
        self.does(move |editor, value| {
            editor.change_chart(name, |chart| set(chart, value));
        })
    }

    /// What a control calls to have the editor do something to the chart, but
    /// not while the rows show one.
    pub(super) fn does<T: 'static>(
        self: &Rc<Self>,
        act: impl Fn(&TextEditor, T) + 'static,
    ) -> impl Fn(T) + 'static {
        let weak = Rc::downgrade(self);
        move |value| {
            let Some(this) = weak.upgrade().filter(|this| !this.updating.get()) else {
                return;
            };
            if let Some(editor) = (this.editor)() {
                act(&editor, value);
                this.changed(&editor);
            }
        }
    }

    fn change(&self, editor: &TextEditor, name: &str, change: impl FnOnce(&mut Chart)) {
        editor.change_chart(name, change);
        self.changed(editor);
    }

    /// Shows what a row or a control has changed.
    fn changed(&self, editor: &TextEditor) {
        if let Some(after) = self.after.borrow().as_ref() {
            after(editor);
        }
    }

    /// What a control calls to show the chart as a change would leave it, and
    /// with none to show it again as it is.
    pub(super) fn previews<T: 'static>(
        self: &Rc<Self>,
        set: impl Fn(&mut Chart, T) + 'static,
    ) -> impl Fn(Option<T>) + 'static {
        let weak = Rc::downgrade(self);
        move |value| {
            if let Some(editor) = weak.upgrade().and_then(|this| (this.editor)()) {
                editor.preview_chart(|chart| {
                    if let Some(value) = value {
                        set(chart, value);
                    }
                });
            }
        }
    }

    /// What asks something of the chart that is selected.
    pub(super) fn asks<T>(
        self: &Rc<Self>,
        ask: impl Fn(&Chart) -> T + 'static,
    ) -> impl Fn() -> Option<T> + 'static {
        let weak = Rc::downgrade(self);
        move || {
            let editor = (weak.upgrade()?.editor)()?;
            Some(ask(editor.selected_chart()?.as_ref()))
        }
    }

    /// What a control calls that chooses what the rows show of the chart, and
    /// does not change it.
    pub(super) fn looks<T: 'static>(
        self: &Rc<Self>,
        choose: impl Fn(&Chart, T) + 'static,
    ) -> impl Fn(T) + 'static {
        let weak = Rc::downgrade(self);
        move |value| {
            let Some(this) = weak.upgrade().filter(|this| !this.updating.get()) else {
                return;
            };
            if let Some(chart) = (this.editor)().and_then(|editor| editor.selected_chart()) {
                choose(&chart, value);
                this.show(&chart);
            }
        }
    }

    /// How the numbers of the rows are written, of the chart that shows.
    pub(super) fn locale(&self) -> Rc<RefCell<Locale>> {
        self.locale.clone()
    }

    /// The editor of the chart.
    pub(super) fn editor(&self) -> EditorOf {
        self.editor.clone()
    }

    /// The chart that the rows show.
    pub(super) fn chart(&self) -> Rc<Cell<Option<NodeId>>> {
        self.chart.clone()
    }

    /// A group, there for the charts that `has` says.
    pub(super) fn group(&self, title: &str, has: impl Fn(&Chart) -> bool + 'static) -> rows::Group {
        let group = rows::Group::builder().title(tr(title)).build();
        let widget = group.widget().downgrade();
        self.on_show(move |chart| {
            if let Some(group) = widget.upgrade() {
                group.set_visible(has(chart));
            }
        });
        group
    }

    pub(super) fn switch(
        self: &Rc<Self>,
        title: &str,
        name: &'static str,
        get: impl Fn(&Chart) -> Option<bool> + 'static,
        set: impl Fn(&mut Chart, bool) + 'static,
    ) -> rows::SwitchRow {
        let row = rows::SwitchRow::builder().title(tr(title)).build();
        let change = self.changes(name, set);
        row.connect_active_notify(move |row| change(row.is_active()));
        let shown = row.clone();
        self.on_show(move |chart| {
            let on = get(chart);
            shown.set_visible(on.is_some());
            if let Some(on) = on.filter(|on| *on != shown.is_active()) {
                shown.set_active(on);
            }
        });
        row
    }

    pub(super) fn combo(
        self: &Rc<Self>,
        title: &str,
        items: &[&str],
        name: &'static str,
        get: impl Fn(&Chart) -> Option<usize> + 'static,
        set: impl Fn(&mut Chart, usize) + 'static,
    ) -> rows::ComboRow {
        let names: Vec<String> = items.iter().map(|item| tr(item)).collect();
        let row = crate::fill_rows::combo(&tr(title), &names);
        let change = self.changes(name, set);
        row.connect_selected_notify(move |row| change(row.selected() as usize));
        let shown = row.clone();
        self.on_show(move |chart| {
            let at = get(chart);
            shown.set_visible(at.is_some());
            if let Some(at) = at.filter(|at| *at != shown.selected() as usize) {
                shown.set_selected(at as u32);
            }
        });
        row
    }

    pub(super) fn spin(
        self: &Rc<Self>,
        title: &str,
        numbers: &Numbers,
        name: &'static str,
        get: impl Fn(&Chart) -> Option<f64> + 'static,
        set: impl Fn(&mut Chart, f64) + 'static,
    ) -> rows::SpinRow {
        let (least, most) = numbers.range;
        let row = crate::fill_rows::spin(&tr(title), least, most, numbers.step);
        if let Some((unit, hint)) = numbers.unit {
            row.set_unit(unit, &tr(hint));
        }
        let change = self.changes(name, set);
        row.connect_value_notify(move |row| change(row.value()));
        let shown = row.clone();
        self.on_show(move |chart| {
            let value = get(chart);
            shown.set_visible(value.is_some());
            if let Some(value) = value {
                rows::set_value(&shown, value);
            }
        });
        row
    }

    /// A number of any size from `least` up, with the decimals it has.
    pub(super) fn number(
        self: &Rc<Self>,
        title: &str,
        least: Option<f64>,
        name: &'static str,
        get: impl Fn(&Chart) -> Option<f64> + 'static,
        set: impl Fn(&mut Chart, f64) + 'static,
    ) -> rows::SpinRow {
        let row = free_number(&tr(title), least, &self.locale);
        let change = self.changes(name, set);
        row.connect_value_notify(move |row| change(row.value()));
        let (shown, locale) = (row.clone(), self.locale.clone());
        self.on_show(move |chart| {
            let value = get(chart);
            shown.set_visible(value.is_some());
            if let Some(value) = value {
                show_free_number(&shown, value, &locale.borrow());
            }
        });
        row
    }

    /// A line of text.
    pub(super) fn entry(
        self: &Rc<Self>,
        title: &str,
        name: &'static str,
        get: impl Fn(&Chart) -> Option<String> + 'static,
        set: impl Fn(&mut Chart, String) + 'static,
    ) -> rows::EntryRow {
        let row = rows::EntryRow::builder().title(tr(title)).build();
        let get = Rc::new(get);
        let was = get.clone();
        // The line is left many times with no new text.
        let change = self.changes(name, move |chart, text| {
            if was(chart).as_ref() != Some(&text) {
                set(chart, text);
            }
        });
        row.connect_apply(move |row| change(row.text().to_string()));
        let shown = row.clone();
        self.on_show(move |chart| {
            let text = get(chart);
            shown.set_visible(text.is_some());
            if let Some(text) = text.filter(|text| *text != shown.text()) {
                shown.set_text(&text);
            }
        });
        row
    }

    /// A line of text of several parts of the chart: while they do not share
    /// it, it is empty, and leaving it so changes none.
    pub(super) fn shared_entry(
        self: &Rc<Self>,
        title: &str,
        name: &'static str,
        get: impl Fn(&Chart) -> Vec<String> + Clone + 'static,
        set: impl Fn(&mut Chart, String) + 'static,
    ) -> rows::EntryRow {
        let same = |all: &[String]| all.iter().all(|text| Some(text) == all.first());
        let read = get.clone();
        let row = self.entry(
            title,
            name,
            move |chart| {
                let all = read(chart);
                let one = same(&all);
                all.into_iter()
                    .next()
                    .map(|text| if one { text } else { String::new() })
            },
            set,
        );
        let shown = row.clone();
        self.on_show(move |chart| {
            let differs = !same(&get(chart));
            shown.set_subtitle(&if differs {
                tr("Different Values")
            } else {
                String::new()
            });
        });
        row
    }

    /// The rows of how labels write their numbers: their format, and the text
    /// before and after them. The rows go away when no label shows.
    pub(super) fn numbers(
        self: &Rc<Self>,
        group: &rows::Group,
        get: impl Fn(&Chart) -> Vec<NumberStyle> + Clone + 'static,
        styles: impl Fn(&mut Chart) -> Vec<&mut NumberStyle> + Clone + 'static,
    ) {
        const NAME: &str = n_("Number Format");
        let (read, change, save) = (get.clone(), styles.clone(), styles.clone());
        let weak = Rc::downgrade(self);
        let formatted = Formatted {
            formats: Box::new(move |editor| {
                let styles = editor.selected_chart().map(|chart| read(&chart));
                let mut formats: Vec<Format> = Vec::new();
                for own in styles.unwrap_or_default() {
                    let format = format_of(editor, &own);
                    if !formats.contains(&format) {
                        formats.push(format);
                    }
                }
                formats
            }),
            change: Box::new(move |editor, edit| {
                let Some(this) = weak.upgrade() else { return };
                this.change(editor, NAME, |chart| {
                    for style in change(chart) {
                        let mut format = format_of(editor, style);
                        edit(&mut format);
                        style.format = (format != Format::Automatic).then_some(format);
                    }
                });
            }),
            save: Rc::new(move |editor, index, format| {
                editor.save_chart_format(index, format, |chart, format| {
                    for style in save(chart) {
                        style.format = Some(format.clone());
                    }
                });
            }),
            automatic: Box::new(|editor| {
                let sheets = editor.document().sheets().is_some();
                sheets.then(|| tr("Same as Source Data"))
            }),
            offered: LABEL_FORMATS.to_vec(),
        };
        let rows = FormatRows::of(self.editor.clone(), formatted, &tr("Format"), group);
        let (editor, shown) = (self.editor.clone(), get.clone());
        self.on_show(move |chart| match editor() {
            Some(editor) if !shown(chart).is_empty() => rows.show(&editor),
            _ => rows.hide(),
        });
        type Part = fn(&mut NumberStyle) -> &mut String;
        let parts: [(&str, Part); 2] = [
            (n_("Prefix"), |style| &mut style.prefix),
            (n_("Suffix"), |style| &mut style.suffix),
        ];
        for (title, part) in parts {
            let (get, styles) = (get.clone(), styles.clone());
            let texts = move |chart: &Chart| -> Vec<String> {
                let own = |mut style: NumberStyle| std::mem::take(part(&mut style));
                get(chart).into_iter().map(own).collect()
            };
            group.add(&self.shared_entry(title, NAME, texts, move |chart, text| {
                for style in styles(chart) {
                    part(style).clone_from(&text);
                }
            }));
        }
    }

    /// The rows of a line of a chart: its kind, its color and its width, and
    /// whether it casts a shadow, named in this order.
    pub(super) fn chart_line(
        self: &Rc<Self>,
        group: &rows::Group,
        [style, color, width, shadow]: [&str; 4],
        name: &'static str,
        get: impl Fn(&Chart) -> Option<Option<ChartLine>> + Clone + 'static,
        set: impl Fn(&mut Chart, LineChange) + Clone + 'static,
    ) {
        let (line, change) = (get.clone(), set.clone());
        self.line(
            group,
            [style, color, width],
            Some(n_("None")),
            name,
            move |chart| Some(line(chart)?.map(|line| line.line)),
            move |chart, new| change(chart, LineChange::Line(new)),
        );
        group.add(&self.switch(
            shadow,
            name,
            move |chart| Some(get(chart)??.shadow.is_some()),
            move |chart, on| set(chart, LineChange::Shadow(on)),
        ));
    }

    /// A few choices side by side, each with its name and what it does.
    pub(super) fn buttons(
        self: &Rc<Self>,
        title: &str,
        items: &[(&str, &str)],
        name: &'static str,
        get: impl Fn(&Chart) -> Option<usize> + 'static,
        set: impl Fn(&mut Chart, usize) + 'static,
    ) -> rows::ActionRow {
        let toggle = |(item, tip): &(&str, &str)| {
            let toggle = adw::Toggle::builder().label(tr(item)).tooltip(tr(tip));
            toggle.build()
        };
        let all: Vec<adw::Toggle> = items.iter().map(toggle).collect();
        self.toggles(title, &all, name, get, set)
    }

    /// The same, of buttons made with a picture or a name.
    pub(super) fn toggles(
        self: &Rc<Self>,
        title: &str,
        items: &[adw::Toggle],
        name: &'static str,
        get: impl Fn(&Chart) -> Option<usize> + 'static,
        set: impl Fn(&mut Chart, usize) + 'static,
    ) -> rows::ActionRow {
        let group = adw::ToggleGroup::builder()
            .valign(gtk::Align::Center)
            .can_shrink(false)
            .build();
        for item in items {
            group.add(item.clone());
        }
        let row = rows::ActionRow::builder().title(tr(title)).build();
        row.add_suffix(&group);
        let change = self.changes(name, set);
        group.connect_active_notify(move |group| change(group.active() as usize));
        let shown = row.clone();
        self.on_show(move |chart| {
            let at = get(chart);
            shown.set_visible(at.is_some());
            if let Some(at) = at.filter(|at| *at != group.active() as usize) {
                group.set_active(at as u32);
            }
        });
        row
    }

    /// A share in percent, with a slider and its field.
    pub(super) fn slider(
        self: &Rc<Self>,
        title: &str,
        (least, most): (f64, f64),
        name: &'static str,
        get: impl Fn(&Chart) -> Option<f64> + 'static,
        set: impl Fn(&mut Chart, f64) + 'static,
    ) -> Rc<rows::SliderRow> {
        let row = rows::SliderRow::written(&tr(title), least, most, rows::PERCENT);
        row.connect_changed(self.changes(name, set));
        let shown = row.clone();
        self.on_show(move |chart| {
            let value = get(chart);
            shown.set_visible(value.is_some());
            if let Some(value) = value {
                shown.show(value);
            }
        });
        row
    }

    /// The rows of a line: its kind, its color and its width, named in this
    /// order, and then what no line is called.
    pub(super) fn line(
        self: &Rc<Self>,
        group: &rows::Group,
        [style, color, width]: [&str; 3],
        none: Option<&str>,
        name: &'static str,
        get: impl Fn(&Chart) -> Option<Option<Border>> + 'static,
        set: impl Fn(&mut Chart, Change) + 'static,
    ) {
        let line = Rc::new(LineRows::new([style, color, width], none));
        for row in line.rows() {
            group.add(row);
        }
        let change = Rc::new(self.changes(name, set));
        LineRows::connect(&line, |line| line, move |_, new| change(new));
        self.on_show(move |chart| match get(chart) {
            Some(shown) => {
                line.set_visible(true);
                line.show([shown]);
            }
            None => line.set_visible(false),
        });
    }

    /// The rows of a fill, named by `title`, and where there is none by
    /// `plain`. With another name than No Fill, that is one more choice, a
    /// fill of [`Fill::NOTHING`].
    pub(super) fn fill(
        self: &Rc<Self>,
        group: &rows::Group,
        [title, plain]: [&str; 2],
        name: &'static str,
        get: impl Fn(&Chart) -> Option<Option<Fill>> + 'static,
        set: impl Fn(&mut Chart, Option<Fill>) + 'static,
    ) {
        // In the order of Numbers 16.0 (NS-0453).
        let mut kinds = vec![
            Kind::Plain,
            Kind::Color,
            Kind::Gradient,
            Kind::Advanced,
            Kind::Image,
            Kind::TintedImage,
        ];
        let own = plain != NO_FILL;
        if own {
            kinds.push(Kind::Hollow);
        }
        let fill = FillRows::new(&kinds, &tr(plain));
        fill.offer_hollow(own);
        fill.set_title(&tr(title));
        for row in fill.rows() {
            group.add(row);
        }
        if let Some(row) = fill.ready_row() {
            group.add(row);
        }
        let change = self.changes(name, set);
        let weak = Rc::downgrade(&fill);
        fill.connect_changed(move || {
            if let Some(fill) = weak.upgrade() {
                let nothing = fill.kind() == Kind::Hollow;
                change(fill.value().or(nothing.then_some(Fill::NOTHING)));
            }
        });
        self.on_show(move |chart| {
            let own = get(chart);
            fill.set_shown(own.is_some());
            if let Some(row) = fill.ready_row() {
                row.set_visible(own.is_some());
            }
            match own.flatten() {
                Some(Fill::NOTHING) => fill.show_hollow(),
                own => fill.show(own.as_ref(), BLUE),
            }
        });
    }
}
