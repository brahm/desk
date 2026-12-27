// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The lines of a table in the Inspector (T065, B-122-look-of-tables):
//! Appearance in the Table tab, with the outline and the gridlines of the
//! table, and Border in the Cell tab, with those of the selected cells.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use desk_model::Table;
use desk_model::table::{Border, BorderSet, LineStyle, Lines, Rgba};

use crate::effects::set_pattern;
use crate::fill_rows::{DIFFERENT, color_row, combo, say_different, spin};
use crate::formatting::{EditorOf, from_gdk, labelled, to_gdk};
use crate::i18n::{n_, tr};
use crate::line_button::{AROUND, INSIDE, Line, line_button};
use crate::rows;

/// How a line is drawn, in the order of the menus.
const STYLES: [(LineStyle, desk_model::BorderStyle, &str); 3] = [
    (
        LineStyle::Solid,
        desk_model::BorderStyle::Solid,
        n_("Solid"),
    ),
    (
        LineStyle::Dashed,
        desk_model::BorderStyle::Dashed,
        n_("Dashed"),
    ),
    (
        LineStyle::Dotted,
        desk_model::BorderStyle::Dotted,
        n_("Dotted"),
    ),
];

/// The choices of the row Sides, three in each row.
const SIDES: [(BorderSet, &str, &[Line]); 9] = [
    (
        BorderSet::All,
        n_("All Borders"),
        &[
            Line::Across(0),
            Line::Across(1),
            Line::Across(2),
            Line::Down(0),
            Line::Down(1),
            Line::Down(2),
        ],
    ),
    (BorderSet::Inside, n_("Inside Borders"), &INSIDE),
    (BorderSet::Outside, n_("Outside Borders"), &AROUND),
    (BorderSet::Left, n_("Left Border"), &[Line::Down(0)]),
    (
        BorderSet::InsideColumns,
        n_("Vertical Inside Borders"),
        &[Line::Down(1)],
    ),
    (BorderSet::Right, n_("Right Border"), &[Line::Down(2)]),
    (BorderSet::Top, n_("Top Border"), &[Line::Across(0)]),
    (
        BorderSet::InsideRows,
        n_("Horizontal Inside Borders"),
        &[Line::Across(1)],
    ),
    (BorderSet::Bottom, n_("Bottom Border"), &[Line::Across(2)]),
];

/// The least and the most width of a line, in points.
const WIDTHS: (f64, f64) = (0.25, 20.0);

/// How many borders Border Styles keeps of those used last.
const RECENT: usize = 4;

/// What the borders were last set for: the table, the cells and the side.
type Place = (
    Option<desk_model::NodeId>,
    Option<crate::editing::CellSelection>,
    usize,
);

thread_local! {
    /// The borders used last, the newest first.
    static USED: RefCell<Vec<Border>> = RefCell::new(
        [
            (1_000, LineStyle::Solid),
            (2_000, LineStyle::Solid),
            (1_000, LineStyle::Dashed),
            (1_000, LineStyle::Dotted),
        ]
        .map(|(width, style)| Border { style, ..Border::solid(width, Rgba::BLACK) })
        .to_vec(),
    );
    /// Where the newest of them was set.
    static USED_AT: Cell<Option<Place>> = const { Cell::new(None) };
}

/// The border used last, which a new one is drawn as.
pub(crate) fn last_border() -> Border {
    USED.with_borrow(|used| used[0])
}

/// Puts a border first among those used last. More changes at the same place
/// make one border.
fn used(border: Border, at: Place) {
    USED.with_borrow_mut(|used| {
        if USED_AT.replace(Some(at)) == Some(at) {
            used.remove(0);
        }
        used.retain(|known| *known != border);
        used.insert(0, border);
        used.truncate(RECENT);
    });
}

/// A change of one of the rows of a line.
#[derive(Clone, Copy)]
pub(crate) enum Change {
    Style(Option<LineStyle>),
    Color(Rgba),
    Width(u32),
}

impl Change {
    /// A line after the change; a new one is as `new`.
    pub(crate) fn of(self, line: Option<Border>, new: Border) -> Option<Border> {
        match self {
            Self::Style(style) => Some(Border {
                style: style?,
                ..line.unwrap_or(new)
            }),
            Self::Color(color) => line.map(|line| Border { color, ..line }),
            Self::Width(width) => line.map(|line| Border { width, ..line }),
        }
    }
}

/// The rows of a line: its style, or none, its color and its width.
pub(crate) struct LineRows {
    style: rows::ComboRow,
    color_row: rows::ActionRow,
    color: gtk::ColorDialogButton,
    width: rows::SpinRow,
    updating: Cell<bool>,
}

impl LineRows {
    /// Rows with these names. A line that is always there has no `none`.
    pub(crate) fn new([style, color, width]: [&str; 3], none: Option<&str>) -> Self {
        let names = STYLES.map(|(_, _, name)| tr(name));
        let names: Vec<String> = names.into_iter().chain(none.map(tr)).collect();
        let style = combo(&tr(style), &names);
        crate::ready::draw_patterns(&style, |i| STYLES.get(i as usize).map(|style| style.1));
        let (color_row, color, _) = color_row(&tr(color));
        let width = spin(&tr(width), WIDTHS.0, WIDTHS.1, 0.25);
        width.set_unit(rows::Unit::Points, &tr("Points"));
        width.set_digits(2);
        Self {
            style,
            color_row,
            color,
            width,
            updating: Cell::new(false),
        }
    }

    pub(crate) fn rows(&self) -> [&dyn rows::Row; 3] {
        [&self.style, &self.color_row, &self.width]
    }

    /// Has the rows there or not; [`Self::show`] then hides those of no line.
    pub(crate) fn set_visible(&self, visible: bool) {
        self.style.set_visible(visible);
        self.color_row.set_visible(visible);
        self.width.set_visible(visible);
    }

    /// Calls `f` with each change made in the rows of the line that `of`
    /// finds.
    pub(crate) fn connect<T: 'static>(
        this: &Rc<T>,
        of: fn(&T) -> &Self,
        f: impl Fn(&T, Change) + Clone + 'static,
    ) {
        let run = |change: fn(&Self) -> Change| {
            let (weak, f) = (Rc::downgrade(this), f.clone());
            move || {
                let Some(this) = weak.upgrade() else { return };
                if !of(&this).updating.get() {
                    f(&this, change(of(&this)));
                }
            }
        };
        let style = run(|line| {
            let style = STYLES.get(line.style.selected() as usize);
            Change::Style(style.map(|style| style.0))
        });
        let color = run(|line| Change::Color(from_gdk(&line.color.rgba())));
        let width = run(|line| Change::Width((line.width.value() * 1000.0).round() as u32));
        let line = of(this);
        line.style.connect_selected_notify(move |_| style());
        line.color.connect_rgba_notify(move |_| color());
        line.width.connect_value_notify(move |_| width());
    }

    /// Shows what some lines have, and Different Values where they differ.
    pub(crate) fn show(&self, lines: impl IntoIterator<Item = Option<Border>>) {
        let mut lines = lines.into_iter();
        let first = lines.next().flatten();
        // The values of the lines that show, which are the ones that the
        // color and the width change.
        let (mut style, mut color, mut width) = (true, true, true);
        let mut drawn = first;
        for line in lines {
            style &= line.map(|line| line.style) == first.map(|first| first.style);
            if let Some(line) = line {
                let known = *drawn.get_or_insert(line);
                color &= line.color == known.color;
                width &= line.width == known.width;
            }
        }
        self.updating.set(true);
        let place = first.and_then(|first| STYLES.iter().position(|s| s.0 == first.style));
        let place = place.unwrap_or(STYLES.len()) as u32;
        if self.style.selected() != place {
            self.style.set_selected(place);
        }
        self.style.set_different(!style);
        self.color_row.set_visible(drawn.is_some());
        self.width.set_visible(drawn.is_some());
        if let Some(drawn) = drawn {
            let shown = if color {
                to_gdk(drawn.color)
            } else {
                DIFFERENT
            };
            if self.color.rgba() != shown {
                self.color.set_rgba(&shown);
            }
            say_different(&self.color_row, !color);
            rows::set_value(&self.width, f64::from(drawn.width) / 1000.0);
            self.width.set_different(!width);
        }
        self.updating.set(false);
    }
}

/// Appearance, of the Table tab.
pub struct LookRows {
    group: rows::Group,
    font_size: rows::SpinRow,
    outline: LineRows,
    outline_name: rows::SwitchRow,
    /// The buttons of the rows of gridlines, by their line in [`Lines`].
    gridlines: [gtk::ToggleButton; 5],
    alternating: rows::SwitchRow,
    alternate_row: rows::ActionRow,
    alternate: gtk::ColorDialogButton,
    /// Reverse Table Direction of Pages 15.4 (W139).
    right_to_left: rows::SwitchRow,
    editor: EditorOf,
    updating: Cell<bool>,
}

/// The line of each button of the gridlines.
fn gridline(lines: &mut Lines, button: usize) -> &mut desk_model::table::Line {
    match button {
        0 => &mut lines.body_rows,
        1 => &mut lines.body_columns,
        2 => &mut lines.header_rows,
        3 => &mut lines.header_columns,
        _ => &mut lines.footer_rows,
    }
}

impl LookRows {
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let switch = |title: &str| rows::SwitchRow::builder().title(tr(title)).build();
        let font_size = spin(&tr("Table Font Size"), 1.0, 1638.0, 1.0);
        font_size.set_unit(rows::Unit::Points, &tr("Points"));
        let outline = LineRows::new(
            [n_("Outline"), n_("Outline Color"), n_("Outline Width")],
            Some(n_("None")),
        );
        let outline_name = switch(n_("Outline Table Title"));
        let (across, down): (&[Line], &[Line]) = (&[Line::Across(1)], &[Line::Down(1)]);
        let gridlines = [
            (n_("Horizontal Gridlines"), across),
            (n_("Vertical Gridlines"), down),
            (n_("Vertical Gridlines of the Header Rows"), down),
            (n_("Horizontal Gridlines of the Header Columns"), across),
            (n_("Vertical Gridlines of the Footer Rows"), down),
        ]
        .map(|(name, lines)| line_button(&tr(name), lines, true));
        let alternating = switch(n_("Alternating Row Color"));
        let (alternate_row, alternate, _) = color_row(&tr("Alternate Color"));
        // The first column on the right (W139).
        let right_to_left = switch(n_("Right to Left"));
        let group = rows::Group::builder().title(tr("Appearance")).build();
        group.add(&font_size);
        for row in outline.rows() {
            group.add(row);
        }
        group.add(&outline_name);
        for (title, buttons) in [
            (n_("Body Gridlines"), &gridlines[..2]),
            (n_("Header Gridlines"), &gridlines[2..4]),
            (n_("Footer Gridlines"), &gridlines[4..]),
        ] {
            let together = gtk::Box::builder().spacing(2).build();
            for button in buttons {
                together.append(button);
            }
            let row = rows::ActionRow::builder().title(tr(title)).build();
            row.add_suffix(&together);
            group.add(&row);
        }
        group.add(&alternating);
        group.add(&alternate_row);
        group.add(&right_to_left);
        let this = Rc::new(Self {
            group,
            font_size,
            outline,
            outline_name,
            gridlines,
            alternating,
            alternate_row,
            alternate,
            right_to_left,
            editor,
            updating: Cell::new(false),
        });
        this.connect();
        this
    }

    /// The group, to add to the Inspector.
    pub fn group(&self) -> &rows::Group {
        &self.group
    }

    /// Changes the look of the table, which is no change of its cells.
    fn change(&self, name: &str, change: impl FnOnce(&mut Table)) {
        if self.updating.get() {
            return;
        }
        if let Some(editor) = (self.editor)() {
            editor.rearrange_table(name, |table, _| change(table));
        }
    }

    fn connect(self: &Rc<Self>) {
        let run = |f: fn(&Self)| {
            let weak = Rc::downgrade(self);
            move || {
                if let Some(this) = weak.upgrade() {
                    f(&this);
                }
            }
        };
        let size = run(|this| {
            let size = (this.font_size.value() * 1000.0).round() as u32;
            this.change("Table Font Size", |table| {
                desk_model::set_table_font_size(table, size);
            });
        });
        self.font_size.connect_value_notify(move |_| size());
        LineRows::connect(
            self,
            |this| &this.outline,
            |this, change| {
                this.change("Table Outline", |table| {
                    let whole = desk_model::table::Area {
                        row: 0,
                        col: 0,
                        rows: table.rows(),
                        cols: table.cols(),
                    };
                    let line = &mut table.style.lines.outline;
                    let new = line.border;
                    line.draw(change.of(line.drawn(), new));
                    // The whole outline is as was asked, that of the cells with
                    // a border of their own too.
                    table.reset_borders(whole, BorderSet::Outside);
                });
            },
        );
        let name = run(|this| {
            let on = this.outline_name.is_active();
            this.change("Outline Table Title", |t| t.options.name_outline = on);
        });
        self.outline_name.connect_active_notify(move |_| name());
        for (at, button) in self.gridlines.iter().enumerate() {
            let weak = Rc::downgrade(self);
            button.connect_toggled(move |button| {
                if let Some(this) = weak.upgrade() {
                    this.change("Gridlines", |table| {
                        gridline(&mut table.style.lines, at).shown = button.is_active();
                    });
                }
            });
        }
        let alternating = run(|this| {
            let color = from_gdk(&this.alternate.rgba());
            let color = this.alternating.is_active().then_some(color);
            this.change("Alternating Row Color", |table| {
                table.style.alternating = color
            });
        });
        let color = alternating.clone();
        self.alternating
            .connect_active_notify(move |_| alternating());
        self.alternate.connect_rgba_notify(move |_| color());
        let direction = run(|this| {
            let on = this.right_to_left.is_active();
            this.change("Table Direction", |t| t.options.right_to_left = on);
        });
        self.right_to_left
            .connect_active_notify(move |_| direction());
    }

    /// Shows the look of a table.
    pub fn show(&self, table: &Table) {
        self.updating.set(true);
        rows::set_value(&self.font_size, f64::from(table.style.font_size) / 1000.0);
        let mut lines = table.style.lines;
        self.outline.show([lines.outline.drawn()]);
        self.outline_name.set_active(table.options.name_outline);
        self.outline_name.set_sensitive(table.options.show_name);
        let (top, left) = (table.header_rows() > 0, table.header_cols() > 0);
        let has = [true, true, top, left, table.footer_rows() > 0];
        for (at, button) in self.gridlines.iter().enumerate() {
            button.set_active(gridline(&mut lines, at).shown);
            button.set_sensitive(has[at]);
        }
        let color = table.style.alternating;
        self.alternating.set_active(color.is_some());
        self.alternate_row.set_visible(color.is_some());
        // The color of a table with none is that it gets when it has one.
        let color = color.unwrap_or(Rgba::rgb(0xf2, 0xf2, 0xf2));
        self.alternate.set_rgba(&to_gdk(color));
        self.right_to_left.set_active(table.options.right_to_left);
        self.updating.set(false);
    }
}

/// Border, of the Cell tab.
pub struct BorderRows {
    group: rows::Group,
    /// The buttons of [`SIDES`], one of them pressed.
    sides: [gtk::ToggleButton; 9],
    line: LineRows,
    /// The popover of Border Styles.
    styles: gtk::Box,
    styles_button: gtk::MenuButton,
    editor: EditorOf,
    updating: Cell<bool>,
}

impl BorderRows {
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let sides = SIDES.map(|(_, name, lines)| line_button(&tr(name), lines, true));
        let grid = gtk::Grid::builder()
            .row_spacing(4)
            .column_spacing(4)
            .margin_top(8)
            .margin_bottom(8)
            .build();
        for (at, button) in (0..).zip(&sides) {
            button.set_group((at > 0).then_some(&sides[0]));
            grid.attach(button, at % 3, at / 3, 1, 1);
        }
        sides[2].set_active(true);
        let sides_row = rows::ActionRow::builder().title(tr("Sides")).build();
        sides_row.add_suffix(&grid);
        let line = LineRows::new(
            [n_("Border Style"), n_("Border Color"), n_("Border Width")],
            Some(n_("No Border")),
        );
        let (styles_button, styles) = crate::ready::popover_button(&tr("Border Styles"));
        line.style.add_suffix(&styles_button);
        let group = rows::Group::builder().title(tr("Border")).build();
        group.add(&sides_row);
        for row in line.rows() {
            group.add(row);
        }
        let this = Rc::new(Self {
            group,
            sides,
            line,
            styles,
            styles_button,
            editor,
            updating: Cell::new(false),
        });
        for button in &this.sides {
            let weak = Rc::downgrade(&this);
            button.connect_toggled(move |button| {
                if let Some(this) = weak.upgrade()
                    && button.is_active()
                    && !this.updating.get()
                    && let Some(editor) = (this.editor)()
                {
                    this.show(&editor);
                }
            });
        }
        LineRows::connect(
            &this,
            |this| &this.line,
            |this, change| {
                let new = last_border();
                this.change(|line| change.of(line, new));
            },
        );
        let weak = Rc::downgrade(&this);
        this.styles_button.set_create_popup_func(move |_| {
            if let Some(this) = weak.upgrade() {
                this.fill_styles();
            }
        });
        this
    }

    /// The group, to add to the Inspector.
    pub fn group(&self) -> &rows::Group {
        &self.group
    }

    /// The place in [`SIDES`] of the button pressed.
    fn side(&self) -> usize {
        let pressed = self.sides.iter().position(gtk::ToggleButton::is_active);
        pressed.unwrap_or(2)
    }

    /// The borders that the button pressed chooses in a table.
    fn which(&self, table: &Table) -> BorderSet {
        SIDES[self.side()].0.seen_in(table)
    }

    /// Changes the borders that the sides choose, and keeps the one that they
    /// then have among those used last.
    fn change(&self, change: impl Fn(Option<Border>) -> Option<Border>) {
        let Some(editor) = (self.editor)() else {
            return;
        };
        let Some((table, _)) = editor.table_areas(true) else {
            return;
        };
        let which = self.which(&table);
        editor.change_cell_borders(which, change);
        let Some((table, areas)) = editor.table_areas(true) else {
            return;
        };
        let mut lines = areas.iter().flat_map(|area| table.borders(*area, which));
        if let Some(Some(border)) = lines.next()
            && lines.all(|line| line == Some(border))
        {
            let cells = editor.shown_cells();
            let table = editor.selected_objects().first().copied();
            used(border, (table, cells, self.side()));
        }
        self.show(&editor);
    }

    /// Shows the borders of the selected cells, or of all those of the
    /// selected table.
    pub fn show(&self, editor: &crate::editing::TextEditor) {
        let Some((table, areas)) = editor.table_areas(true) else {
            return;
        };
        let has = |which| {
            areas
                .iter()
                .any(|area| table.borders(*area, which).next().is_some())
        };
        self.updating.set(true);
        for ((which, _, _), button) in SIDES.iter().zip(&self.sides) {
            button.set_sensitive(has(which.seen_in(&table)));
        }
        // One cell has no borders inside.
        if !self.sides[self.side()].is_sensitive() {
            self.sides[2].set_active(true);
        }
        self.updating.set(false);
        let which = self.which(&table);
        self.line
            .show(areas.iter().flat_map(|area| table.borders(*area, which)));
    }

    /// Fills the popover: the borders used last, those of the look of the
    /// table, Default Style and No Border.
    fn fill_styles(self: &Rc<Self>) {
        while let Some(child) = self.styles.first_child() {
            self.styles.remove(&child);
        }
        let Some((table, _)) = (self.editor)().and_then(|editor| editor.table_areas(true)) else {
            return;
        };
        let mut of_table: Vec<Border> = Vec::new();
        for line in table.style.lines.each() {
            if !of_table.contains(&line.border) {
                of_table.push(line.border);
            }
        }
        for (title, borders) in [
            (tr("Recent"), USED.with_borrow(Clone::clone)),
            (tr("Table Style"), of_table),
        ] {
            self.styles.append(&crate::ready::heading(&title));
            let grid = gtk::Grid::new();
            for (at, border) in (0..).zip(borders) {
                let name = border_name(border);
                let choice = gtk::Button::builder()
                    .child(&border_picture(border))
                    .tooltip_text(&name)
                    .css_classes(["flat"])
                    .build();
                labelled(&choice, &name);
                self.on_click(&choice, move |this| this.change(|_| Some(border)));
                grid.attach(&choice, at % 4, at / 4, 1, 1);
            }
            self.styles.append(&grid);
        }
        let plain = |label: &str, run: fn(&Self)| {
            let button = gtk::Button::builder()
                .label(tr(label))
                .css_classes(["flat"])
                .build();
            self.on_click(&button, run);
            self.styles.append(&button);
        };
        plain(n_("Default Style"), |this| {
            if let Some(editor) = (this.editor)()
                && let Some((table, _)) = editor.table_areas(true)
            {
                editor.reset_cell_borders(this.which(&table));
                this.show(&editor);
            }
        });
        plain(n_("No Border"), |this| this.change(|_| None));
    }

    /// Closes the popover and calls `run` when a choice of it is clicked.
    fn on_click(self: &Rc<Self>, button: &gtk::Button, run: impl Fn(&Self) + 'static) {
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.styles_button.popdown();
                run(&this);
            }
        });
    }
}

/// The name of a border for a screen reader and a tooltip.
fn border_name(border: Border) -> String {
    let style = STYLES.iter().find(|style| style.0 == border.style);
    let width = f64::from(border.width) / 1000.0;
    let style = style.map_or_else(String::new, |style| tr(style.2));
    format!("{style}, {width} {}", tr("pt"))
}

/// A picture of a border, on white when the text of the window is light.
fn border_picture(border: Border) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(56)
        .content_height(20)
        .build();
    area.set_draw_func(move |area, cr, w, h| {
        let (w, h) = (f64::from(w), f64::from(h));
        if area.color().red() > 0.5 {
            cr.set_source_rgb(1.0, 1.0, 1.0);
            let _ = cr.paint();
        }
        let color = to_gdk(border.color);
        let part = f64::from;
        cr.set_source_rgba(
            part(color.red()),
            part(color.green()),
            part(color.blue()),
            1.0,
        );
        let width = f64::from(border.width) / 1000.0;
        cr.set_line_width(width.clamp(0.5, h / 2.0));
        if let Some(style) = STYLES.iter().find(|style| style.0 == border.style) {
            set_pattern(cr, style.1, width);
        }
        // A line one pixel wide is on one row of them.
        let odd = width.round() % 2.0 == 1.0;
        let y = h / 2.0 + if odd { 0.5 } else { 0.0 };
        cr.move_to(4.0, y);
        cr.line_to(w - 4.0, y);
        let _ = cr.stroke();
    });
    area
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editing::TextEditor;
    use crate::editing::surfaces_test::{changes, last, on_every_surface, select_cells};

    const RED: Rgba = Rgba::rgb(255, 0, 0);
    const BLUE: Rgba = Rgba::rgb(0, 0, 255);

    fn of(editor: &TextEditor) -> EditorOf {
        let editor = editor.clone();
        Rc::new(move || Some(editor.clone()))
    }

    fn table(editor: &TextEditor) -> Rc<Table> {
        Rc::new(Table::clone(&editor.table_selection().unwrap().0))
    }

    /// T065, T066, T067 (B-122-look-of-tables AC-13, AC-14, AC-20, NS-0347 to
    /// NS-0351, S123): Appearance sets the lines, the colors of the rows and
    /// the size of the text of a table.
    #[test]
    fn b122_ac14_the_table_tab_sets_the_look_of_a_table() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                let on = |what: &str| format!("{what} on a {surface}");
                editor.insert_table();
                let id = last(editor);
                editor.change_table("Test", |table, _| {
                    table.type_text(1, 1, "a", &desk_model::table::Locale::en_us());
                });
                let pane = LookRows::new(of(editor));
                let again = || {
                    editor.select_objects(vec![id]);
                    pane.show(&table(editor));
                };
                let change = |what: &str, change: &dyn Fn()| {
                    again();
                    changes(editor, &on(what), change);
                    again();
                };
                let lines = || table(editor).style.lines;

                // The outline: its style, its color, its width, and none.
                change("dashes", &|| pane.outline.style.set_selected(1));
                assert_eq!(lines().outline.border.style, LineStyle::Dashed);
                change("a color", &|| pane.outline.color.set_rgba(&to_gdk(RED)));
                change("a width", &|| pane.outline.width.set_value(3.5));
                let outline = Border {
                    width: 3_500,
                    color: RED,
                    style: LineStyle::Dashed,
                };
                assert_eq!(table(editor).h_border(0, 1), Some(outline), "{surface}");
                assert_eq!(table(editor).v_border(1, 0), Some(outline), "{surface}");
                assert_ne!(table(editor).h_border(2, 1), Some(outline), "{surface}");
                change("no outline", &|| pane.outline.style.set_selected(3));
                assert_eq!(table(editor).h_border(0, 1), None, "{surface}");
                assert!(!pane.outline.color_row.is_visible() && !pane.outline.width.is_visible());
                // The lines are as they were when they show again.
                change("the outline again", &|| pane.outline.style.set_selected(1));
                assert_eq!(table(editor).h_border(0, 1), Some(outline), "{surface}");

                // A cell with a border of its own takes the outline too.
                select_cells(editor, id, (0, 0), (0, 0));
                editor.change_cell_borders(BorderSet::Top, |_| None);
                assert_eq!(table(editor).h_border(0, 0), None, "{surface}");
                change("a color", &|| pane.outline.color.set_rgba(&to_gdk(BLUE)));
                let top = table(editor).h_border(0, 0).unwrap();
                assert_eq!((top.color, top.style), (BLUE, LineStyle::Dashed));

                // The five buttons of the gridlines.
                assert_eq!(pane.gridlines.clone().map(|b| b.is_active()), [true; 5]);
                let has = pane.gridlines.clone().map(|b| b.is_sensitive());
                assert!(has[0] && has[1] && !has[4], "{has:?} on a {surface}");
                editor.rearrange_table("Test", |table, _| {
                    table.set_header_rows(1).unwrap();
                    table.set_header_cols(1).unwrap();
                    table.set_footer_rows(1).unwrap();
                });
                let below = table(editor).rows() - 1;
                let sides: [(u32, u32, bool); 5] = [
                    (2, 1, true),
                    (1, 2, false),
                    (0, 1, false),
                    (2, 0, true),
                    (below, 2, false),
                ];
                for (at, (row, col, across)) in sides.into_iter().enumerate() {
                    let line = || {
                        let table = table(editor);
                        if across {
                            table.h_border(row, col)
                        } else {
                            table.v_border(row, col)
                        }
                    };
                    assert!(line().is_some(), "{at} on a {surface}");
                    change("a gridline", &|| pane.gridlines[at].set_active(false));
                    assert_eq!(line(), None, "{at} on a {surface}");
                    let shown = lines().each().map(|line| line.shown);
                    assert_eq!(shown.iter().filter(|shown| !**shown).count(), 1);
                    pane.gridlines[at].set_active(true);
                }

                // The color of every other row.
                assert!(!pane.alternate_row.is_visible(), "{surface}");
                change("alternating", &|| pane.alternating.set_active(true));
                assert!(pane.alternate_row.is_visible(), "{surface}");
                change("a color", &|| pane.alternate.set_rgba(&to_gdk(BLUE)));
                assert_eq!(table(editor).style.alternating, Some(BLUE), "{surface}");
                change("the size", &|| pane.font_size.set_value(20.0));
                assert_eq!(table(editor).style.font_size, 20_000, "{surface}");
            });
        });
    }

    /// T065 (AC-15, AC-16, AC-20, NS-0394, NS-0396, S125): Border sets the
    /// borders that the pressed button chooses, and says Different Values
    /// where they differ.
    #[test]
    fn b122_ac16_the_cell_tab_sets_the_borders_of_the_sides() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                let on = |what: &str| format!("{what} on a {surface}");
                editor.insert_table();
                let id = last(editor);
                let pane = BorderRows::new(of(editor));
                let select = |from, to| {
                    select_cells(editor, id, from, to);
                    pane.show(editor);
                };
                // One cell has no borders inside.
                select((1, 1), (1, 1));
                let off: Vec<_> = (0..9)
                    .filter(|at| !pane.sides[*at].is_sensitive())
                    .collect();
                assert_eq!(off, [1, 4, 7], "on a {surface}");
                assert_eq!(pane.side(), 2, "on a {surface}");

                select((1, 1), (3, 2));
                changes(editor, &on("a width"), || pane.line.width.set_value(4.0));
                select((1, 1), (3, 2));
                assert_eq!(pane.line.width.value(), 4.0, "on a {surface}");
                let width = |line: Option<Border>| line.map(|line| line.width);
                let wide = || {
                    let table = table(editor);
                    let across = [1, 2, 4].map(|row| width(table.h_border(row, 1)));
                    let down = [1, 2, 3].map(|col| width(table.v_border(2, col)));
                    (across, down)
                };
                let (w, n) = (Some(4_000), Some(1_000));
                assert_eq!(wide(), ([w, n, w], [w, n, w]), "on a {surface}");
                // All of them now differ, and take what is typed.
                pane.sides[0].set_active(true);
                assert!(!pane.line.width.get_visible(), "on a {surface}");
                assert!(pane.line.style.get_visible(), "on a {surface}");
                pane.line.width.type_different("2");
                let two = Some(2_000);
                assert_eq!(wide(), ([two; 3], [two; 3]), "on a {surface}");
                assert!(pane.line.width.get_visible(), "on a {surface}");

                // Each button chooses its own.
                pane.sides[4].set_active(true);
                pane.line.color.set_rgba(&to_gdk(RED));
                let colors = || [1, 2, 3].map(|col| table(editor).v_border(2, col).unwrap().color);
                assert_eq!(colors().map(|c| c == RED), [false, true, false]);
                assert_ne!(table(editor).h_border(2, 1).unwrap().color, RED);
                pane.sides[0].set_active(true);
                assert_eq!(pane.line.color.rgba(), DIFFERENT, "on a {surface}");

                // No Border, and a style again, as the last one used.
                pane.sides[7].set_active(true);
                pane.line.style.set_selected(3);
                assert_eq!(table(editor).h_border(2, 1), None, "on a {surface}");
                assert!(!pane.line.color_row.is_visible(), "on a {surface}");
                pane.sides[0].set_active(true);
                assert!(!pane.line.style.get_visible(), "on a {surface}");
                assert!(pane.line.color_row.is_visible(), "on a {surface}");
                pane.line.style.choose_different(3);
                let dotted = |line: Option<Border>| line.unwrap().style == LineStyle::Dotted;
                assert!(dotted(table(editor).h_border(2, 1)), "on a {surface}");
                assert!(dotted(table(editor).v_border(2, 1)), "on a {surface}");

                // The first column of a table from the right is at the right.
                editor.reverse_table();
                select((1, 1), (3, 2));
                pane.sides[5].set_active(true);
                pane.line.style.set_selected(1);
                let style = |col| table(editor).v_border(2, col).unwrap().style;
                assert_eq!((style(1), style(3)), (LineStyle::Dashed, LineStyle::Dotted));
            });
        });
    }

    /// T065 (AC-17, NS-0395, PS-1441): Border Styles has the borders used
    /// last, those of the table style, Default Style and No Border.
    #[test]
    fn b122_ac17_border_styles_gives_a_ready_border() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table();
                let id = last(editor);
                let pane = BorderRows::new(of(editor));
                select_cells(editor, id, (1, 1), (2, 2));
                pane.show(editor);
                let buttons = |at: usize| -> Vec<gtk::Button> {
                    pane.fill_styles();
                    let content = pane.styles.observe_children();
                    let part = content.item(at as u32).unwrap();
                    if let Some(button) = part.downcast_ref::<gtk::Button>() {
                        return vec![button.clone()];
                    }
                    let grid = part.downcast::<gtk::Grid>().unwrap().observe_children();
                    let all = (0..grid.n_items()).filter_map(|i| grid.item(i));
                    all.filter_map(|b| b.downcast().ok()).collect()
                };
                let top = || table(editor).h_border(1, 1);

                // What is set stands first, once.
                pane.line.style.set_selected(1);
                for width in [1.25, 1.5, 6.0] {
                    pane.line.width.set_value(width);
                }
                let recent = buttons(1);
                let names: Vec<_> = recent.iter().map(|b| b.tooltip_text().unwrap()).collect();
                assert_eq!(names.len(), RECENT, "{names:?} on a {surface}");
                assert_eq!(names[0], "Dashed, 6 pt", "on a {surface}");
                assert!(!names[1].contains("1.5"), "{names:?} on a {surface}");
                assert_eq!(top().unwrap().width, 6_000, "on a {surface}");

                // Those of the table style, once each.
                let of_style = buttons(3);
                assert_eq!(of_style.len(), 1, "on a {surface}");
                of_style[0].emit_clicked();
                assert_eq!(top(), Some(table(editor).style.lines.outline.border));
                buttons(5)[0].emit_clicked();
                assert_eq!(top(), None, "on a {surface}");
                buttons(4)[0].emit_clicked();
                assert_eq!(top(), Some(table(editor).style.lines.outline.border));
                // A border that is the default one follows the look.
                editor.rearrange_table("Test", |table, _| {
                    for line in table.style.lines.each_mut() {
                        line.border.width = 5_000;
                    }
                });
                assert_eq!(top().unwrap().width, 5_000, "on a {surface}");
            });
        });
    }

    /// T065 (AC-18, NS-1653 to NS-1656, PS-0993 to PS-0996, KS-1272 to
    /// KS-1275): the keys add a border, or take away one that all the cells
    /// have.
    #[test]
    fn b122_ac18_the_keys_add_and_remove_a_border() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table();
                let id = last(editor);
                select_cells(editor, id, (1, 1), (2, 2));
                let sides = || {
                    let table = table(editor);
                    [
                        (BorderSet::Top, table.h_border(1, 1), table.h_border(1, 2)),
                        (
                            BorderSet::Bottom,
                            table.h_border(3, 1),
                            table.h_border(3, 2),
                        ),
                        (BorderSet::Left, table.v_border(1, 1), table.v_border(2, 1)),
                        (BorderSet::Right, table.v_border(1, 3), table.v_border(2, 3)),
                    ]
                };
                for at in 0..4 {
                    let which = sides()[at].0;
                    changes(editor, &format!("{which:?} on a {surface}"), || {
                        editor.toggle_cell_border(which);
                    });
                    select_cells(editor, id, (1, 1), (2, 2));
                    let (_, first, second) = sides()[at];
                    assert_eq!((first, second), (None, None), "{which:?} on a {surface}");
                    // One that only a part of the cells has is added first.
                    editor.rearrange_table("Test", |table, _| {
                        let one = table.span(1, 1);
                        let one = if at == 1 { table.span(2, 1) } else { one };
                        let one = if at == 3 { table.span(1, 2) } else { one };
                        table.set_borders(one, which, Some(Border::solid(9_000, RED)));
                    });
                    editor.toggle_cell_border(which);
                    let (_, first, second) = sides()[at];
                    assert_eq!((first, second), (Some(last_border()), Some(last_border())));
                }
            });
        });
    }
}
