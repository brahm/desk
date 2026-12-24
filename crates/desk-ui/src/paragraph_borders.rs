// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Background and Borders in the Layout tab of the text: the color behind
//! a paragraph (FMT-20) and the lines on its sides (FMT-21), as the
//! Paragraph Borders of iWork 16.0 have them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use desk_model::{BorderSides, Length, ParaAttrs, ParaBorder, ParaFormat, Rgba};

use crate::effects::{ColorRow, STYLES, style_name};
use crate::fill_rows::{color_row, combo};
use crate::formatting::{EditorOf, from_gdk, labelled, to_gdk};
use crate::i18n::tr;
use crate::rows;

/// A button of the Sides row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Above,
    Below,
    Left,
    Right,
    Around,
}

impl Side {
    const ALL: [Self; 5] = [
        Self::Above,
        Self::Below,
        Self::Left,
        Self::Right,
        Self::Around,
    ];

    fn name(self) -> String {
        match self {
            Self::Above => tr("Above"),
            Self::Below => tr("Below"),
            Self::Left => tr("Left"),
            Self::Right => tr("Right"),
            Self::Around => tr("Around"),
        }
    }

    /// Whether its button is pressed. All around is no side of its own.
    fn is_on(self, sides: BorderSides) -> bool {
        let around = sides == BorderSides::AROUND;
        match self {
            Self::Above => sides.above && !around,
            Self::Below => sides.below && !around,
            Self::Left => sides.left && !around,
            Self::Right => sides.right && !around,
            Self::Around => around,
        }
    }

    /// The sides once its button is pressed or let go.
    fn turned(self, sides: BorderSides, on: bool) -> BorderSides {
        // From all around, a side is chosen anew.
        let mut sides = if sides == BorderSides::AROUND {
            BorderSides::NONE
        } else {
            sides
        };
        match self {
            Self::Above => sides.above = on,
            Self::Below => sides.below = on,
            Self::Left => sides.left = on,
            Self::Right => sides.right = on,
            Self::Around if on => sides = BorderSides::AROUND,
            Self::Around => sides = BorderSides::NONE,
        }
        sides
    }

    /// Its button, with a small square that has its line thick.
    fn button(self) -> gtk::ToggleButton {
        const SIDE: i32 = 18;
        let picture = gtk::DrawingArea::builder()
            .content_width(SIDE)
            .content_height(SIDE)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .build();
        picture.set_draw_func(move |area, cr, width, height| {
            let (a, b) = (3.5, f64::from(width.min(height)) - 3.5);
            let color = area.color();
            let line = |points: &[(f64, f64)], width: f64, alpha: f32| {
                cr.set_source_rgba(
                    f64::from(color.red()),
                    f64::from(color.green()),
                    f64::from(color.blue()),
                    f64::from(color.alpha() * alpha),
                );
                cr.set_line_width(width);
                for (x, y) in points {
                    cr.line_to(*x, *y);
                }
                if points.len() > 2 {
                    cr.close_path();
                }
                // A context that failed draws nothing more.
                let _ = cr.stroke();
            };
            let square = [(a, a), (b, a), (b, b), (a, b)];
            line(&square, 1.0, 0.4);
            match self {
                Self::Above => line(&square[..2], 2.4, 1.0),
                Self::Right => line(&square[1..3], 2.4, 1.0),
                Self::Below => line(&square[2..], 2.4, 1.0),
                Self::Left => line(&[(a, a), (a, b)], 2.4, 1.0),
                Self::Around => line(&square, 2.4, 1.0),
            }
        });
        let name = self.name();
        let button = gtk::ToggleButton::builder()
            .child(&picture)
            .tooltip_text(&name)
            .valign(gtk::Align::Center)
            .build();
        labelled(&button, &name);
        button
    }
}

/// The group.
pub struct ParagraphBorders {
    group: rows::Group,
    background: ColorRow,
    /// None, or how the lines are drawn.
    line: rows::ComboRow,
    sides_row: rows::ActionRow,
    sides: Vec<gtk::ToggleButton>,
    color_row: rows::ActionRow,
    color: gtk::ColorDialogButton,
    width: rows::SpinRow,
    offset: rows::SpinRow,
    rounded: rows::SwitchRow,
    /// The border shown, which a change of one of the rows changes.
    border: Cell<ParaBorder>,
    /// Whether the paragraph has lines, or had until its last side went
    /// off: the rows stay, for another side to be chosen.
    lined: Cell<bool>,
    shown: RefCell<Option<ParaFormat>>,
    editor: EditorOf,
    updating: Cell<bool>,
}

impl ParagraphBorders {
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let background = ColorRow::new(&tr("Paragraph Background"), Rgba::rgb(255, 255, 117));
        let names: Vec<String> = std::iter::once(tr("None"))
            .chain(STYLES.map(style_name))
            .collect();
        let line = combo(&tr("Border"), &names);
        crate::ready::draw_patterns(&line, |i| {
            i.checked_sub(1)
                .and_then(|i| STYLES.get(i as usize).copied())
        });
        let sides: Vec<_> = Side::ALL.into_iter().map(Side::button).collect();
        let buttons = gtk::Box::builder()
            .spacing(2)
            .valign(gtk::Align::Center)
            .build();
        for button in &sides {
            buttons.append(button);
        }
        let sides_row = rows::ActionRow::builder().title(tr("Sides")).build();
        sides_row.add_suffix(&buttons);
        let (color_row, color, _) = color_row(&tr("Line Color"));
        let width = rows::SpinRow::with_range(0.25, 20.0, 0.25);
        width.set_title(&tr("Line Width"));
        width.set_unit(rows::Unit::Points, &tr("Points"));
        width.set_digits(2);
        let offset = rows::SpinRow::with_range(0.0, 100.0, 1.0);
        offset.set_title(&tr("Offset"));
        offset.set_unit(rows::Unit::Points, &tr("Points from the text"));
        offset.set_digits(1);
        let rounded = rows::SwitchRow::builder()
            .title(tr("Rounded Corners"))
            .build();
        // In sight, as it says why the switch is off.
        rounded.widget().set_subtitle(&tr("With a border around"));
        let group = rows::Group::builder()
            .title(tr("Background and Borders"))
            .build();
        group.add(&background.row);
        group.add(&line);
        group.add(&sides_row);
        group.add(&color_row);
        group.add(&width);
        group.add(&offset);
        group.add(&rounded);
        let this = Rc::new(Self {
            group,
            background,
            line,
            sides_row,
            sides,
            color_row,
            color,
            width,
            offset,
            rounded,
            border: Cell::new(ParaBorder::default()),
            lined: Cell::new(false),
            shown: RefCell::new(None),
            editor,
            updating: Cell::new(false),
        });
        this.show_rows();
        this.connect();
        this
    }

    /// The group, to add to the Inspector.
    pub fn widget(&self) -> &rows::Group {
        &self.group
    }

    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.background.connect_changed(move || {
            let Some(this) = weak.upgrade().filter(|this| !this.updating.get()) else {
                return;
            };
            let on = this.background.switch.is_active();
            this.background.button.set_sensitive(on);
            this.set(
                "Paragraph Background",
                ParaAttrs {
                    background: Some(this.background.value()),
                    ..ParaAttrs::default()
                },
            );
        });
        let weak = Rc::downgrade(self);
        self.line.connect_selected_notify(move |row| {
            let line = row
                .selected()
                .checked_sub(1)
                .and_then(|i| STYLES.get(i as usize).copied());
            if let Some(this) = weak.upgrade() {
                this.change(|this, border| match line {
                    Some(style) => {
                        border.style = style;
                        // A first line is above, as in Pages 16.0.
                        if !this.lined.get() {
                            border.sides = BorderSides::ABOVE;
                        }
                    }
                    None => border.sides = BorderSides::NONE,
                });
            }
        });
        for (side, button) in Side::ALL.into_iter().zip(&self.sides) {
            let weak = Rc::downgrade(self);
            button.connect_toggled(move |button| {
                if let Some(this) = weak.upgrade() {
                    this.change(|_, border| {
                        border.sides = side.turned(border.sides, button.is_active());
                    });
                }
            });
        }
        let weak = Rc::downgrade(self);
        self.color.connect_rgba_notify(move |color| {
            if let Some(this) = weak.upgrade() {
                this.change(|_, border| border.color = from_gdk(&color.rgba()));
            }
        });
        let weak = Rc::downgrade(self);
        self.width.connect_value_notify(move |row| {
            if let Some(this) = weak.upgrade() {
                this.change(|_, border| border.width = Length::from_pt(row.value()));
            }
        });
        let weak = Rc::downgrade(self);
        self.offset.connect_value_notify(move |row| {
            if let Some(this) = weak.upgrade() {
                this.change(|_, border| border.offset = Length::from_pt(row.value()));
            }
        });
        let weak = Rc::downgrade(self);
        self.rounded.connect_active_notify(move |row| {
            if let Some(this) = weak.upgrade() {
                this.change(|_, border| border.rounded = row.is_active());
            }
        });
    }

    /// Changes the border at the selection by what `change` does to the one
    /// shown.
    fn change(&self, change: impl FnOnce(&Self, &mut ParaBorder)) {
        if self.updating.get() {
            return;
        }
        let mut border = self.border.get();
        change(self, &mut border);
        self.lined.set(self.line.selected() > 0);
        self.show_border(border);
        self.set(
            "Borders",
            ParaAttrs {
                border: Some(border),
                ..ParaAttrs::default()
            },
        );
    }

    fn set(&self, name: &str, attrs: ParaAttrs) {
        if let Some(editor) = (self.editor)() {
            editor.set_paragraph_attrs(name, &attrs);
        }
    }

    /// The details of the lines show while there are any, and the corners
    /// are for a border all around.
    fn show_rows(&self) {
        let lined = self.lined.get();
        for row in [
            &self.sides_row as &dyn rows::Row,
            &self.color_row,
            &self.width,
            &self.offset,
            &self.rounded,
        ] {
            row.show(lined);
        }
        self.rounded
            .set_sensitive(self.border.get().sides == BorderSides::AROUND);
    }

    fn show_border(&self, border: ParaBorder) {
        let updating = self.updating.replace(true);
        self.border.set(border);
        let style = STYLES.iter().position(|style| *style == border.style);
        self.line.set_selected(if self.lined.get() {
            style.unwrap_or(0) as u32 + 1
        } else {
            0
        });
        for (side, button) in Side::ALL.into_iter().zip(&self.sides) {
            button.set_active(side.is_on(border.sides));
        }
        self.color.set_rgba(&to_gdk(border.color));
        self.width.set_value(border.width.to_pt());
        self.offset.set_value(border.offset.to_pt());
        self.rounded.set_active(border.radius() > 0.0);
        self.show_rows();
        self.updating.set(updating);
    }

    /// Shows the formatting at the selection.
    pub fn show(&self, paragraph: &ParaFormat) {
        let before = self.shown.replace(Some(paragraph.clone()));
        if before.as_ref() == Some(paragraph) {
            return;
        }
        let same = before.is_some_and(|mut before| {
            before.border = paragraph.border;
            before == *paragraph
        });
        self.lined
            .set(paragraph.border.sides.any() || (same && self.lined.get()));
        self.updating.set(true);
        self.background.show(paragraph.background);
        self.show_border(paragraph.border);
        self.updating.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// B-125-text-panes AC-13 to AC-15 (T140, S090): the rows set the lines
    /// of the text being edited and of that of a selected box.
    #[test]
    fn s090_t140_the_rows_set_the_lines_of_a_paragraph() {
        crate::with_gtk(|| {
            crate::editing::surfaces_test::with_words("Words", |editor, surface, id| {
                let held = editor.clone();
                let pane = ParagraphBorders::new(Rc::new(move || Some(held.clone())));
                let border = || {
                    pane.show(&editor.format().paragraph);
                    editor.format().paragraph.border
                };
                let pressed = || {
                    let pressed = pane.sides.iter().map(|button| button.is_active());
                    pressed.collect::<Vec<_>>()
                };
                for selected in [false, true] {
                    if selected {
                        editor.leave_story(None);
                        editor.select_objects(vec![id]);
                    }
                    assert!(!border().sides.any(), "on a {surface}");
                    assert!(!pane.sides_row.is_visible() && !pane.rounded.is_visible());
                    pane.line.set_selected(2);
                    let first = border();
                    assert_eq!(first.sides, BorderSides::ABOVE, "on a {surface}");
                    assert_eq!(first.style, STYLES[1]);
                    assert!(pane.sides_row.is_visible() && pane.rounded.is_visible());
                    assert!(!pane.rounded.is_sensitive());
                    pane.sides[2].set_active(true);
                    let corner = BorderSides {
                        left: true,
                        ..BorderSides::ABOVE
                    };
                    assert_eq!(border().sides, corner, "on a {surface}");
                    assert_eq!(pressed(), [true, false, true, false, false]);
                    // With the last side off, another can still be chosen.
                    pane.sides[0].set_active(false);
                    pane.sides[2].set_active(false);
                    assert!(!border().sides.any());
                    assert!(pane.sides_row.is_visible());
                    pane.sides[4].set_active(true);
                    assert_eq!(border().sides, BorderSides::AROUND, "on a {surface}");
                    assert_eq!(pressed(), [false, false, false, false, true]);
                    pane.rounded.set_active(true);
                    pane.width.set_value(3.0);
                    pane.offset.set_value(4.0);
                    let red = Rgba::rgb(200, 0, 0);
                    pane.color.set_rgba(&to_gdk(red));
                    let around = ParaBorder {
                        sides: BorderSides::AROUND,
                        width: Length::from_points(3),
                        color: red,
                        style: STYLES[1],
                        offset: Length::from_points(4),
                        rounded: true,
                    };
                    assert_eq!(border(), around, "on a {surface}");
                    pane.line.set_selected(0);
                    assert!(!border().sides.any());
                    assert!(!pane.sides_row.is_visible());
                    pane.background.switch.set_active(true);
                    border();
                    assert!(editor.format().paragraph.background.is_some());
                    pane.background.switch.set_active(false);
                }
                // Another paragraph with no line has no rows of them.
                pane.line.set_selected(1);
                border();
                pane.sides[0].set_active(false);
                border();
                pane.show(&ParaFormat {
                    space_after: Length::from_points(7),
                    ..editor.format().paragraph
                });
                assert!(!pane.sides_row.is_visible());
            });
        });
    }
}
