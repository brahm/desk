// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The page, layouts and sections in the Inspector, as the Document and
//! Layout inspectors of Pages have them (EST-01, EST-07, EST-10, EST-16,
//! EST-18): the paper, its orientation and margins, the columns of the
//! layout the cursor is in and the space around it, and the page its
//! section starts on, how its pages are numbered and whether its first
//! and left pages have headers and footers of their own (EST-19).
//!
//! The layout or section changed is the one that holds the cursor: the
//! one that started at a break before it, or the first one of the
//! document.

use crate::rows;
use adw::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use desk_model::{Columns, Layout, Length, MAX_COLUMNS, PARTS, PageSetup, Section, SectionStart};

use crate::editing::Format;
use crate::fill_rows::{FillRows, Kind};
use crate::formatting::EditorOf;
use crate::i18n::tr;
use crate::preferences::Units;
use crate::tab_stops::{self, string_list};

/// The formats of page numbers, in the order of the Format of Page
/// Numbering of Pages 15.4 (W094).
const NUMBER_FORMATS: [desk_model::NumberFormat; 5] = [
    desk_model::NumberFormat::Decimal,
    desk_model::NumberFormat::LowerRoman,
    desk_model::NumberFormat::UpperRoman,
    desk_model::NumberFormat::LowerAlpha,
    desk_model::NumberFormat::UpperAlpha,
];

/// The pages a section may start on, in the order of their menu.
const STARTS: [SectionStart; 3] = [
    SectionStart::AnyPage,
    SectionStart::LeftPage,
    SectionStart::RightPage,
];

/// The sizes of paper of the Paper menu, in points, portrait: the
/// common ones of the page setup of macOS.
const PAPERS: [(i32, i32); 7] = [
    (612, 792),
    (612, 1008),
    (792, 1224),
    (842, 1191),
    (595, 842),
    (420, 595),
    (516, 729),
];

fn paper_names() -> Vec<String> {
    vec![
        tr("US Letter"),
        tr("US Legal"),
        tr("Tabloid"),
        tr("A3"),
        tr("A4"),
        tr("A5"),
        tr("JIS B5"),
        tr("Other Size"),
    ]
}

/// The paper of the menu that a page has, in either orientation, or the
/// index of Other Size.
fn paper_of(setup: &PageSetup) -> usize {
    let (w, h) = (setup.width.to_pt(), setup.height.to_pt());
    let (short, long) = (w.min(h), w.max(h));
    PAPERS
        .iter()
        .position(|&(a, b)| (f64::from(a) - short).abs() < 0.5 && (f64::from(b) - long).abs() < 0.5)
        .unwrap_or(PAPERS.len())
}

/// A page of a paper of the menu, keeping its orientation and margins.
pub fn with_paper(setup: &PageSetup, paper: usize) -> PageSetup {
    let Some(&(w, h)) = PAPERS.get(paper) else {
        return *setup;
    };
    let (w, h) = (Length::from_points(w), Length::from_points(h));
    let (width, height) = if setup.is_landscape() { (h, w) } else { (w, h) };
    PageSetup {
        width,
        height,
        ..*setup
    }
}

/// The width of the text of a layout, in points.
pub(crate) fn layout_width(setup: &PageSetup, layout: &Layout) -> f64 {
    (setup.width - setup.margin_left - setup.margin_right - layout.left - layout.right)
        .to_pt()
        .max(1.0)
}

/// The gap between columns in text `width` points wide, in points.
pub fn gap(columns: &Columns, width: f64) -> f64 {
    f64::from(columns.gaps[0]) / f64::from(PARTS) * width
}

/// `count` columns as wide as each other, `gap` points apart, in text
/// `width` points wide, in the order of the columns it had.
pub fn with_columns(columns: &Columns, count: u8, gap: f64, width: f64) -> Columns {
    let parts = (gap / width).clamp(0.0, 0.5) * f64::from(PARTS);
    Columns {
        reversed: columns.reversed,
        ..Columns::equal(count, parts.round() as u32)
    }
}

/// The width of a column, or the gap after it, set to `points`, as the
/// table of columns of Pages' Layout inspector sets them, in text `width`
/// points wide: the columns stop being as wide as each other, and the
/// column after it, or the one before the last, takes up the difference,
/// keeping at least [`MIN_COLUMN`] points.
pub fn set_column(columns: &Columns, width: f64, index: usize, gap: bool, points: f64) -> Columns {
    let columns = *columns;
    let count = usize::from(columns.count.clamp(1, MAX_COLUMNS as u8));
    if index >= count || (gap && index + 1 >= count) || count < 2 {
        return columns;
    }
    // Uneven, from what the columns are now.
    let spans = columns.from_left().spans(width);
    let mut widths: Vec<f64> = spans.iter().map(|(_, w)| *w).collect();
    let mut gaps: Vec<f64> = (0..count)
        .map(|i| match spans.get(i + 1) {
            Some((next, _)) => next - spans[i].0 - spans[i].1,
            None => 0.0,
        })
        .collect();
    let other = if gap || index + 1 < count {
        index + 1
    } else {
        index - 1
    };
    let old = if gap { gaps[index] } else { widths[index] };
    let floor = if gap { 0.0 } else { MIN_COLUMN };
    let most = old + widths[other] - MIN_COLUMN;
    let new = points.clamp(floor, most.max(floor));
    let change = new - old;
    if gap {
        gaps[index] = new;
    } else {
        widths[index] = new;
    }
    widths[other] -= change;
    let part = |points: f64| (points / width * f64::from(PARTS)).round().max(0.0) as u32;
    let mut out = Columns {
        equal: false,
        ..columns
    };
    for i in 0..count {
        out.widths[i] = part(widths[i]);
        out.gaps[i] = part(gaps[i]);
    }
    out
}

/// The narrowest a column gets, in points.
pub const MIN_COLUMN: f64 = 18.0;

/// The Page, Layout and Section groups of the Inspector.
pub struct LayoutGroups {
    page_group: rows::Group,
    paper: rows::ComboRow,
    landscape: rows::SwitchRow,
    /// Whether the text runs from top to bottom (W071).
    vertical: rows::SwitchRow,
    margin_top: rows::SpinRow,
    margin_bottom: rows::SpinRow,
    margin_left: rows::SpinRow,
    margin_right: rows::SpinRow,
    layout_group: rows::Group,
    section_group: rows::Group,
    /// New Section, which a page layout document does not have.
    new_section: rows::ActionRow,
    columns: rows::SpinRow,
    gap: rows::SpinRow,
    /// Whether the columns are as wide as each other (EST-07).
    equal: rows::SwitchRow,
    /// The width of each column and the gap after it, which uneven
    /// columns have.
    widths: Vec<rows::SpinRow>,
    gaps: Vec<rows::SpinRow>,
    before: rows::SpinRow,
    after: rows::SpinRow,
    left: rows::SpinRow,
    right: rows::SpinRow,
    start: rows::ComboRow,
    continues: rows::SwitchRow,
    first_number: rows::SpinRow,
    /// How the numbers of the pages are written (W094).
    number_format: rows::ComboRow,
    /// Whether the first page shows no header and footer (W094).
    hide_first: rows::SwitchRow,
    /// Whether the first page has a header and footer of its own (EST-19).
    first_different: rows::SwitchRow,
    /// Whether left pages have a header and footer of their own (EST-19).
    left_right_different: rows::SwitchRow,
    /// Whether the section shows the headers and footers of the one
    /// before (EST-12).
    previous_margins: rows::SwitchRow,
    /// What fills the pages of the section (W098).
    background: Rc<FillRows>,
    units: Cell<Units>,
    /// The page setup, layout and section shown.
    shown: RefCell<(PageSetup, Layout, Section)>,
    /// The width of the text that the columns share, in points.
    width: Cell<f64>,
    /// The room between a box and its text, for the text of one.
    inset: rows::SpinRow,
    updating: Cell<bool>,
    editor: EditorOf,
}

impl LayoutGroups {
    /// The groups for the editor of a window.
    pub fn new(editor: EditorOf, units: Units) -> Rc<Self> {
        let spin = |title: String, min: f64, max: f64| {
            let row = rows::SpinRow::with_range(min, max, 1.0);
            row.set_title(&title);
            row
        };
        let paper = rows::ComboRow::builder()
            .title(tr("Paper"))
            .model(&string_list(paper_names()))
            .build();
        let landscape = rows::SwitchRow::builder().title(tr("Landscape")).build();
        // Under the orientation, as Pages has it in the Document tab: lines
        // from top to bottom, from the right of the page (W071).
        let vertical = rows::SwitchRow::builder()
            .title(tr("Vertical Text"))
            .build();
        let margin_top = spin(tr("Top Margin"), 0.0, 1.0);
        let margin_bottom = spin(tr("Bottom Margin"), 0.0, 1.0);
        let margin_left = spin(tr("Left Page Margin"), 0.0, 1.0);
        let margin_right = spin(tr("Right Page Margin"), 0.0, 1.0);
        let page_group = rows::Group::builder().title(tr("Page")).build();
        for row in [&margin_top, &margin_bottom, &margin_left, &margin_right] {
            page_group.add(row);
        }
        page_group.add(&paper);
        page_group.add(&landscape);
        page_group.add(&vertical);
        let columns = spin(tr("Columns"), 1.0, MAX_COLUMNS as f64);
        let gap = spin(tr("Gap Between Columns"), 0.0, 1.0);
        let equal = rows::SwitchRow::builder()
            .title(tr("Equal Column Width"))
            .active(true)
            .build();
        let mut widths = Vec::new();
        let mut gaps = Vec::new();
        for i in 0..MAX_COLUMNS {
            let n = (i + 1).to_string();
            let width = spin(tr("Column {n}").replace("{n}", &n), 0.0, 1.0);
            widths.push(width);
            if i + 1 < MAX_COLUMNS {
                let gap = spin(tr("Gap {n}").replace("{n}", &n), 0.0, 1.0);
                gaps.push(gap);
            }
        }
        let before = spin(tr("Before Layout"), 0.0, 1.0);
        let after = spin(tr("After Layout"), 0.0, 1.0);
        let left = spin(tr("Left Margin"), 0.0, 1.0);
        let right = spin(tr("Right Margin"), 0.0, 1.0);
        let layout_group = rows::Group::builder().title(tr("Layout")).build();
        layout_group.add(&columns);
        layout_group.add(&gap);
        layout_group.add(&equal);
        for (i, width) in widths.iter().enumerate() {
            layout_group.add(width);
            if let Some(gap) = gaps.get(i) {
                layout_group.add(gap);
            }
        }
        let inset = spin(tr("Inside Margin"), 0.0, 1.0);
        for row in [&before, &after, &left, &right, &inset] {
            layout_group.add(row);
        }
        let start = rows::ComboRow::builder()
            .title(tr("Section Starts On"))
            .model(&string_list([
                tr("Any Page"),
                tr("Left Page"),
                tr("Right Page"),
            ]))
            .build();
        let continues = rows::SwitchRow::builder()
            .title(tr("Continue Page Numbers"))
            .subtitle(tr("From the section before"))
            .build();
        let first_number = spin(tr("Start Page Numbers At"), 1.0, 9999.0);
        let number_format = rows::ComboRow::builder()
            .title(tr("Page Number Format"))
            .model(&string_list([
                "1, 2, 3".to_owned(),
                "i, ii, iii".to_owned(),
                "I, II, III".to_owned(),
                "a, b, c".to_owned(),
                "A, B, C".to_owned(),
            ]))
            .build();
        let hide_first = rows::SwitchRow::builder()
            .title(tr("Hide on First Page"))
            .subtitle(tr("No header and footer on the first page of the section"))
            .build();
        let first_different = rows::SwitchRow::builder()
            .title(tr("Different First Page"))
            .subtitle(tr("With a header and footer of its own"))
            .build();
        let left_right_different = rows::SwitchRow::builder()
            .title(tr("Different Left and Right Pages"))
            .subtitle(tr("Left pages have a header and footer of their own"))
            .build();
        let previous_margins = rows::SwitchRow::builder()
            .title(tr("Use Previous Headers and Footers"))
            .subtitle(tr("Those of the section before, rather than its own"))
            .active(true)
            .build();
        // The background of its pages, first, as in Pages 15.4 (W098).
        let background = FillRows::new(
            &[
                Kind::Plain,
                Kind::Color,
                Kind::Gradient,
                Kind::Image,
                Kind::TintedImage,
                Kind::Advanced,
            ],
            &tr("No Fill"),
        );
        // Create a new section, as the Section tab of Pages 15.4 offers
        // (W094): a section break at the cursor.
        let new_section = rows::ActionRow::builder()
            .title(tr("New Section"))
            .subtitle(tr("A section break at the cursor"))
            .build();
        let new_section_button = gtk::Button::builder()
            .label(tr("Create"))
            .valign(gtk::Align::Center)
            .action_name("win.insert-section-break")
            .build();
        new_section.add_suffix(&new_section_button);
        let section_group = rows::Group::builder().build();
        section_group.add(&new_section);
        for row in background.rows() {
            section_group.add(row);
        }
        section_group.add(&start);
        section_group.add(&continues);
        section_group.add(&first_number);
        section_group.add(&number_format);
        section_group.add(&hide_first);
        section_group.add(&first_different);
        section_group.add(&left_right_different);
        section_group.add(&previous_margins);

        let this = Rc::new(Self {
            page_group,
            paper,
            landscape,
            vertical,
            margin_top,
            margin_bottom,
            margin_left,
            margin_right,
            layout_group,
            section_group,
            new_section,
            columns,
            gap,
            equal,
            widths,
            gaps,
            before,
            after,
            left,
            right,
            start,
            continues,
            first_number,
            number_format,
            hide_first,
            first_different,
            left_right_different,
            previous_margins,
            background,
            units: Cell::new(units),
            shown: RefCell::new(Default::default()),
            width: Cell::new(1.0),
            inset,
            updating: Cell::new(false),
            editor,
        });
        this.set_units(units);
        this.connect();
        this
    }

    fn connect(self: &Rc<Self>) {
        for row in [
            &self.margin_top,
            &self.margin_bottom,
            &self.margin_left,
            &self.margin_right,
        ] {
            let weak = Rc::downgrade(self);
            row.connect_value_notify(move |_| {
                if let Some(this) = weak.upgrade()
                    && !this.updating.get()
                {
                    this.page_changed();
                }
            });
        }
        let weak = Rc::downgrade(self);
        self.paper.connect_selected_notify(move |_| {
            if let Some(this) = weak.upgrade()
                && !this.updating.get()
            {
                this.page_changed();
            }
        });
        for row in [&self.landscape, &self.vertical] {
            let weak = Rc::downgrade(self);
            row.connect_active_notify(move |_| {
                if let Some(this) = weak.upgrade()
                    && !this.updating.get()
                {
                    this.page_changed();
                }
            });
        }
        for row in [
            &self.columns,
            &self.gap,
            &self.before,
            &self.after,
            &self.left,
            &self.right,
        ] {
            let weak = Rc::downgrade(self);
            row.connect_value_notify(move |_| {
                if let Some(this) = weak.upgrade()
                    && !this.updating.get()
                {
                    this.layout_changed();
                }
            });
        }
        let weak = Rc::downgrade(self);
        self.inset.connect_value_notify(move |row| {
            if let Some(this) = weak.upgrade()
                && !this.updating.get()
                && let Some(editor) = (this.editor)()
            {
                editor.set_box_inset(tab_stops::from_units(row.value(), this.units.get()));
            }
        });
        for (gap, rows) in [(false, &self.widths), (true, &self.gaps)] {
            for (index, row) in rows.iter().enumerate() {
                let weak = Rc::downgrade(self);
                row.connect_value_notify(move |row| {
                    if let Some(this) = weak.upgrade()
                        && !this.updating.get()
                    {
                        this.column_changed(index, gap, row.value());
                    }
                });
            }
        }
        let weak = Rc::downgrade(self);
        self.equal.connect_active_notify(move |row| {
            if let Some(this) = weak.upgrade()
                && !this.updating.get()
            {
                let (_, shown, _) = *this.shown.borrow();
                let (columns, width) = (shown.columns, this.width.get());
                let columns = if row.is_active() {
                    // Equal again, with the gap shown.
                    with_columns(&columns, columns.count, gap(&columns, width), width)
                } else {
                    // Uneven, but as wide as before until a width changes.
                    let first = columns.spans(width).first().map_or(0.0, |s| s.1);
                    set_column(&columns, width, 0, false, first)
                };
                if let Some(editor) = (this.editor)() {
                    editor.set_layout("Layout", Layout { columns, ..shown });
                }
            }
        });
        let weak = Rc::downgrade(self);
        self.start.connect_selected_notify(move |_| {
            if let Some(this) = weak.upgrade()
                && !this.updating.get()
            {
                this.section_changed();
            }
        });
        let weak = Rc::downgrade(self);
        self.number_format.connect_selected_notify(move |_| {
            if let Some(this) = weak.upgrade()
                && !this.updating.get()
            {
                this.section_changed();
            }
        });
        for row in [
            &self.hide_first,
            &self.first_different,
            &self.left_right_different,
            &self.previous_margins,
        ] {
            let weak = Rc::downgrade(self);
            row.connect_active_notify(move |_| {
                if let Some(this) = weak.upgrade()
                    && !this.updating.get()
                {
                    this.section_changed();
                }
            });
        }
        let weak = Rc::downgrade(self);
        self.background.connect_changed(move || {
            if let Some(this) = weak.upgrade()
                && !this.updating.get()
                && let Some(editor) = (this.editor)()
            {
                editor.set_section_background(this.background.value());
            }
        });
        let weak = Rc::downgrade(self);
        self.continues.connect_active_notify(move |_| {
            if let Some(this) = weak.upgrade()
                && !this.updating.get()
            {
                this.section_changed();
            }
        });
        let weak = Rc::downgrade(self);
        self.first_number.connect_value_notify(move |_| {
            if let Some(this) = weak.upgrade()
                && !this.updating.get()
            {
                this.section_changed();
            }
        });
    }

    /// The groups, in order.
    pub fn groups(&self) -> [&rows::Group; 3] {
        [&self.page_group, &self.layout_group, &self.section_group]
    }

    /// Measures the lengths in other units.
    pub fn set_units(&self, units: Units) {
        self.updating.set(true);
        self.units.set(units);
        for row in self.widths.iter().chain(&self.gaps) {
            tab_stops::set_units(row, units, 0.0, 1584.0);
        }
        let width = tr("Width, {unit}").replace("{unit}", &units.symbol());
        for row in &self.widths {
            row.set_subtitle(&width);
        }
        for row in [
            &self.gap,
            &self.before,
            &self.after,
            &self.left,
            &self.right,
            &self.margin_top,
            &self.margin_bottom,
            &self.margin_left,
            &self.margin_right,
            &self.inset,
        ] {
            tab_stops::set_units(row, units, 0.0, 1584.0);
        }
        self.updating.set(false);
        let (setup, layout, section) = *self.shown.borrow();
        self.show_structure(setup, layout, section);
    }

    /// Shows the layout and section at the selection.
    pub fn show(&self, format: &Format) {
        // The first section has headers and footers of its own (EST-12).
        self.updating.set(true);
        self.previous_margins.set_visible(!format.first_section);
        // A page of a page layout document stands alone: it has no first
        // page nor left and right pages, and Add Page makes the next one
        // (INT-03).
        let words = !format.setup.is_page_layout();
        self.section_group
            .set_title(&if words { tr("Section") } else { tr("Page") });
        self.new_section.set_visible(words);
        self.start.set_visible(words);
        for row in [
            &self.hide_first,
            &self.first_different,
            &self.left_right_different,
        ] {
            row.set_visible(words);
        }
        self.background
            .show(format.background.as_ref(), desk_model::Rgba::WHITE);
        // A box has columns and an inside margin. A header, a note and a
        // cell have neither.
        self.layout_group
            .set_visible(format.columns_width.is_some());
        self.width.set(format.columns_width.unwrap_or(1.0));
        for row in [&self.before, &self.after, &self.left, &self.right] {
            row.set_visible(format.inset.is_none());
        }
        self.inset.set_visible(format.inset.is_some());
        let inset = tab_stops::in_units(format.inset.unwrap_or_default(), self.units.get());
        if (self.inset.value() - inset).abs() > 0.001 {
            self.inset.set_value(inset);
        }
        self.updating.set(false);
        self.show_structure(format.setup, format.layout, format.section);
    }

    fn show_structure(&self, setup: PageSetup, layout: Layout, section: Section) {
        *self.shown.borrow_mut() = (setup, layout, section);
        self.updating.set(true);
        let units = self.units.get();
        let width = self.width.get();
        let set = |row: &rows::SpinRow, value: f64| {
            if (row.value() - value).abs() > 0.001 {
                row.set_value(value);
            }
        };
        let paper = paper_of(&setup) as u32;
        if self.paper.selected() != paper {
            self.paper.set_selected(paper);
        }
        if self.landscape.is_active() != setup.is_landscape() {
            self.landscape.set_active(setup.is_landscape());
        }
        if self.vertical.is_active() != setup.vertical {
            self.vertical.set_active(setup.vertical);
        }
        // With facing pages, the left margin is the inside one.
        let (left, right) = if setup.facing_pages {
            (tr("Inside Margin"), tr("Outside Margin"))
        } else {
            (tr("Left Page Margin"), tr("Right Page Margin"))
        };
        self.margin_left.set_title(&left);
        self.margin_right.set_title(&right);
        set(
            &self.margin_top,
            tab_stops::in_units(setup.margin_top, units),
        );
        set(
            &self.margin_bottom,
            tab_stops::in_units(setup.margin_bottom, units),
        );
        set(
            &self.margin_left,
            tab_stops::in_units(setup.margin_left, units),
        );
        set(
            &self.margin_right,
            tab_stops::in_units(setup.margin_right, units),
        );
        set(&self.columns, f64::from(layout.columns.count));
        set(
            &self.gap,
            tab_stops::in_units(Length::from_pt(gap(&layout.columns, width)), units),
        );
        let count = usize::from(layout.columns.count.max(1));
        let uneven = count > 1 && !layout.columns.equal;
        if self.equal.is_active() == uneven {
            self.equal.set_active(!uneven);
        }
        self.equal.set_sensitive(count > 1);
        self.gap.set_sensitive(count > 1);
        rows::Row::show(&self.gap, !uneven);
        let spans = layout.columns.from_left().spans(width);
        for (i, row) in self.widths.iter().enumerate() {
            rows::Row::show(row, uneven && i < count);
            if let Some((_, w)) = spans.get(i) {
                set(row, tab_stops::in_units(Length::from_pt(*w), units));
            }
        }
        for (i, row) in self.gaps.iter().enumerate() {
            rows::Row::show(row, uneven && i + 1 < count);
            if let (Some(this), Some(next)) = (spans.get(i), spans.get(i + 1)) {
                let gap = next.0 - this.0 - this.1;
                set(row, tab_stops::in_units(Length::from_pt(gap), units));
            }
        }
        set(&self.before, tab_stops::in_units(layout.before, units));
        set(&self.after, tab_stops::in_units(layout.after, units));
        set(&self.left, tab_stops::in_units(layout.left, units));
        set(&self.right, tab_stops::in_units(layout.right, units));
        let start = STARTS.iter().position(|s| *s == section.start).unwrap_or(0) as u32;
        if self.start.selected() != start {
            self.start.set_selected(start);
        }
        let continues = section.first_number.is_none();
        if self.continues.is_active() != continues {
            self.continues.set_active(continues);
        }
        self.first_number.set_sensitive(!continues);
        let format = NUMBER_FORMATS
            .iter()
            .position(|f| *f == section.number_format)
            .unwrap_or(0) as u32;
        if self.number_format.selected() != format {
            self.number_format.set_selected(format);
        }
        if self.hide_first.is_active() != section.hide_first {
            self.hide_first.set_active(section.hide_first);
        }
        if self.first_different.is_active() != section.first_page_different {
            self.first_different
                .set_active(section.first_page_different);
        }
        if self.left_right_different.is_active() != section.left_right_different {
            self.left_right_different
                .set_active(section.left_right_different);
        }
        if self.previous_margins.is_active() == section.own_margins {
            self.previous_margins.set_active(!section.own_margins);
        }
        set(
            &self.first_number,
            f64::from(section.first_number.unwrap_or(1)),
        );
        self.updating.set(false);
    }

    fn page_changed(&self) {
        let (shown, _, _) = *self.shown.borrow();
        let units = self.units.get();
        let length = |row: &rows::SpinRow| tab_stops::from_units(row.value(), units);
        let mut setup = PageSetup {
            margin_top: length(&self.margin_top),
            margin_bottom: length(&self.margin_bottom),
            margin_left: length(&self.margin_left),
            margin_right: length(&self.margin_right),
            vertical: self.vertical.is_active(),
            ..shown
        };
        if self.landscape.is_active() != setup.is_landscape() {
            setup = setup.rotated();
        }
        setup = with_paper(&setup, self.paper.selected() as usize);
        // The body keeps some room, as the ruler keeps it.
        let room = Length::from_points(36);
        if setup.body_width() < room || setup.body_height() < room {
            self.show_structure(shown, self.shown.borrow().1, self.shown.borrow().2);
            return;
        }
        if setup != shown
            && let Some(editor) = (self.editor)()
        {
            editor.set_page_setup("Page Setup", setup);
        }
    }

    fn layout_changed(&self) {
        let (setup, shown, _) = *self.shown.borrow();
        let units = self.units.get();
        let width = self.width.get();
        let length = |row: &rows::SpinRow| tab_stops::from_units(row.value(), units);
        let margins = Layout {
            before: length(&self.before),
            after: length(&self.after),
            left: length(&self.left),
            right: length(&self.right),
            ..shown
        };
        let count = self.columns.value().round() as u8;
        let new_gap = length(&self.gap).to_pt();
        let gap_changed = (new_gap - gap(&shown.columns, width)).abs() > 0.01;
        // Uneven columns stay as they are until their number or gap
        // changes.
        let layout = if count != shown.columns.count || gap_changed {
            // New margins change the width that the gap is a part of.
            let width = if margins == shown {
                width
            } else {
                layout_width(&setup, &margins)
            };
            Layout {
                columns: with_columns(&shown.columns, count, new_gap, width),
                ..margins
            }
        } else {
            margins
        };
        if layout != shown
            && let Some(editor) = (self.editor)()
        {
            // A new number of columns goes to the selected text, between
            // layout breaks, as in Pages 15 (PXV-12).
            if count != shown.columns.count {
                editor.set_columns("Columns", layout);
            } else {
                editor.set_layout("Layout", layout);
            }
        }
    }

    /// A column or the gap after it changed width in the table of
    /// columns.
    fn column_changed(&self, index: usize, gap: bool, value: f64) {
        let (_, shown, _) = *self.shown.borrow();
        let points = tab_stops::from_units(value, self.units.get()).to_pt();
        let layout = Layout {
            columns: set_column(&shown.columns, self.width.get(), index, gap, points),
            ..shown
        };
        if layout != shown
            && let Some(editor) = (self.editor)()
        {
            editor.set_layout("Column Width", layout);
        }
    }

    fn section_changed(&self) {
        let (_, _, shown) = *self.shown.borrow();
        let section = Section {
            start: STARTS
                .get(self.start.selected() as usize)
                .copied()
                .unwrap_or_default(),
            first_number: (!self.continues.is_active())
                .then(|| self.first_number.value().round() as u32),
            first_page_different: self.first_different.is_active(),
            left_right_different: self.left_right_different.is_active(),
            own_margins: !self.previous_margins.is_active() && self.previous_margins.is_visible(),
            number_format: NUMBER_FORMATS
                .get(self.number_format.selected() as usize)
                .copied()
                .unwrap_or_default(),
            hide_first: self.hide_first.is_active(),
        };
        if section != shown
            && let Some(editor) = (self.editor)()
        {
            editor.set_section("Section", section);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn est_07_a_column_wider_makes_the_next_one_narrower() {
        let width = 451.0;
        let three = with_columns(&Columns::ONE, 3, 12.0, width);
        let before = three.spans(width);
        let wider = set_column(&three, width, 0, false, before[0].1 + 30.0);
        assert!(!wider.equal);
        let after = wider.spans(width);
        assert!((after[0].1 - before[0].1 - 30.0).abs() < 0.01);
        assert!((after[1].1 - before[1].1 + 30.0).abs() < 0.01);
        assert!((after[2].1 - before[2].1).abs() < 0.01);
        // The last column takes from the one before it.
        let last = set_column(&three, width, 2, false, before[2].1 + 10.0);
        let spans = last.spans(width);
        assert!((spans[1].1 - before[1].1 + 10.0).abs() < 0.01);
        // A wider gap makes the next column narrower, and no column gets
        // narrower than the least.
        let gap = set_column(&three, width, 0, true, 10_000.0);
        let spans = gap.spans(width);
        assert!((spans[1].1 - MIN_COLUMN).abs() < 0.01);
        assert!((spans[2].0 + spans[2].1 - width).abs() < 0.01);
    }

    #[test]
    fn est_01_paper_keeps_its_orientation() {
        let a4 = PageSetup::a4();
        assert_eq!(paper_of(&a4), 4);
        assert_eq!(paper_of(&a4.rotated()), 4);
        let letter = with_paper(&a4.rotated(), 0);
        assert!(letter.is_landscape());
        assert_eq!(letter.width, Length::from_points(792));
        assert_eq!(letter.margin_top, a4.rotated().margin_top);
        let custom = PageSetup::with_size(Length::from_points(500), Length::from_points(500));
        assert_eq!(paper_of(&custom), PAPERS.len());
        assert_eq!(with_paper(&custom, PAPERS.len()), custom);
    }

    #[test]
    fn est_07_columns_keep_the_gap_in_points() {
        let width = 451.0;
        let columns = with_columns(&Columns::ONE, 3, 18.0, width);
        assert_eq!(columns.count, 3);
        assert!((gap(&columns, width) - 18.0).abs() < 0.01);
        let spans = columns.spans(width);
        assert!((spans[1].0 - spans[0].1 - 18.0).abs() < 0.01);
    }

    /// B-125-text-panes AC-12 (PS-0389): columns of their own widths have a
    /// row for each width and each gap, in place of the one gap.
    #[test]
    fn est_07_uneven_columns_have_their_rows() {
        crate::with_gtk(|| {
            let view = crate::DocumentView::new();
            let document = desk_model::Document::new_word_processing();
            let editor = crate::editing::TextEditor::new(&view, document);
            let held = editor.clone();
            let groups = LayoutGroups::new(Rc::new(move || Some(held.clone())), Units::Points);
            let show = || groups.show(&editor.format());
            let shown = || {
                let shown = |row: &rows::SpinRow| row.is_visible();
                let widths = groups.widths.iter().filter(|row| shown(row)).count();
                let gaps = groups.gaps.iter().filter(|row| shown(row)).count();
                (shown(&groups.gap), widths, gaps)
            };
            show();
            assert_eq!(shown(), (true, 0, 0));
            groups.columns.set_value(3.0);
            show();
            assert_eq!(shown(), (true, 0, 0));
            groups.equal.set_active(false);
            show();
            assert_eq!(shown(), (false, 3, 2));
            let second = groups.widths[1].value();
            groups.widths[0].set_value(groups.widths[0].value() + 10.0);
            show();
            assert!((groups.widths[1].value() - second + 10.0).abs() < 0.1);
            groups.equal.set_active(true);
            show();
            assert_eq!(shown(), (true, 0, 0));
        });
    }

    /// B-261, the survey of Pages (PS-0431, PS-0432): the numbers of the
    /// pages of a section have the five formats of Pages, and go on from
    /// the section before or start where the field says.
    #[test]
    fn b261_the_page_numbers_of_a_section_are_set_in_its_rows() {
        crate::with_gtk(|| {
            let view = crate::DocumentView::new();
            let document = desk_model::Document::new_word_processing();
            let editor = crate::editing::TextEditor::new(&view, document);
            let shown = editor.clone();
            let groups = LayoutGroups::new(Rc::new(move || Some(shown.clone())), Units::Points);
            let now = || {
                groups.show(&editor.format());
                editor.format().section
            };
            assert_eq!(now().first_number, None);
            assert!(!groups.first_number.is_sensitive());
            groups.continues.set_active(false);
            assert_eq!(now().first_number, Some(1));
            assert!(groups.first_number.is_sensitive());
            groups.first_number.set_value(7.0);
            assert_eq!(now().first_number, Some(7));
            let model = groups.number_format.model().unwrap();
            let names: Vec<String> = (0..model.n_items())
                .filter_map(|i| model.item(i).and_downcast::<gtk::StringObject>())
                .map(|name| name.string().to_string())
                .collect();
            assert_eq!(
                names,
                ["1, 2, 3", "i, ii, iii", "I, II, III", "a, b, c", "A, B, C"]
            );
            for at in [1, 2, 3, 4, 0] {
                groups.number_format.set_selected(at as u32);
                assert_eq!(now().number_format, NUMBER_FORMATS[at]);
            }
            groups.continues.set_active(true);
            assert_eq!(now().first_number, None);
            // The room before and after a layout and its margins, which
            // Pages '09 has (PS-0401).
            for (at, row) in [&groups.before, &groups.after, &groups.left, &groups.right]
                .into_iter()
                .enumerate()
            {
                now();
                row.set_value(10.0 + at as f64);
            }
            let layout = editor.format().layout;
            let sides = [layout.before, layout.after, layout.left, layout.right];
            assert_eq!(sides.map(|side| side.to_pt()), [10.0, 11.0, 12.0, 13.0]);
        });
    }
}
