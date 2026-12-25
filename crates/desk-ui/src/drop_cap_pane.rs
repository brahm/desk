// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Drop Cap of the Style tab of text, as in Pages 15.4 (PXV-06): the
//! switch, how many lines tall and how many characters the drop cap of
//! the selected paragraphs is, and its options: the lines it rises above
//! the text, whether the text follows the shape of the letters, whether
//! they stand in the margin, the space beside them, and the shape behind
//! them.

use adw::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

use desk_model::{BorderStyle, DropCap, DropCapShape, Length, ParaAttrs};

use crate::editing::{Format, differ};
use crate::effects::{ColorRow, style_name};
use crate::formatting::EditorOf;
use crate::i18n::tr;
use crate::rows;
use crate::tab_stops::string_list;

/// Sets a part of a drop cap to that of the rows.
type SetPart = fn(&mut DropCap, DropCap);

/// Changes the shape behind a drop cap by that of the rows, when it has one.
fn with(cap: &mut DropCap, rows: DropCap, change: impl FnOnce(&mut DropCapShape, DropCapShape)) {
    if let (Some(own), Some(to)) = (&mut cap.background, rows.background) {
        change(own, to);
    }
}

/// The Drop Cap group.
pub struct DropCapGroup {
    group: rows::Group,
    on: rows::SwitchRow,
    lines: rows::SpinRow,
    characters: rows::SpinRow,
    raised: rows::SpinRow,
    follow_shape: rows::SwitchRow,
    outdent: rows::SpinRow,
    spacing: rows::SpinRow,
    shape: ColorRow,
    border: ColorRow,
    border_width: rows::SpinRow,
    border_style: rows::ComboRow,
    scale: rows::SpinRow,
    radius: rows::SpinRow,
    _styles: Rc<crate::drop_cap_styles::StylesButton>,
    /// Whether the rows are being set from the selection.
    updating: Cell<bool>,
}

impl DropCapGroup {
    /// The group, which sets the drop cap of the paragraphs of an editor.
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let on = rows::SwitchRow::builder()
            .title(tr("Drop Cap"))
            .subtitle(tr("The first letters as tall as several lines"))
            .build();
        let spin = |title: &str, min: f64, max: f64| {
            let row = rows::SpinRow::with_range(min, max, 1.0);
            row.set_title(title);
            row.set_digits(0);
            row
        };
        let lines = spin(&tr("Lines"), 2.0, 20.0);
        let characters = spin(&tr("Characters"), 1.0, 20.0);
        let raised = spin(&tr("Raised Lines"), 0.0, 19.0);
        raised.set_subtitle(&tr("Above the first line of the text"));
        let follow_shape = rows::SwitchRow::builder()
            .title(tr("Follow the Shape"))
            .subtitle(tr("The text beside the letters follows their outline"))
            .build();
        let outdent = spin(&tr("Outdent"), 0.0, 200.0);
        outdent.set_unit(
            rows::Unit::Percent,
            &tr("Percent of the width of the letters, in the margin"),
        );
        let spacing = spin(&tr("Spacing"), 0.0, 1000.0);
        spacing.set_unit(rows::Unit::Points, &tr("Points"));
        let start = DropCapShape::default();
        let shape = ColorRow::new(&tr("Background Shape"), start.fill);
        let border = ColorRow::new(&tr("Border"), start.border_color);
        let border_width = spin(&tr("Border Width"), 0.0, 20.0);
        border_width.set_unit(rows::Unit::Points, &tr("Points"));
        let border_style = rows::ComboRow::builder()
            .title(tr("Border Style"))
            .model(&string_list(BorderStyle::ALL.map(style_name)))
            .build();
        crate::ready::draw_patterns(&border_style, |i| BorderStyle::ALL.get(i as usize).copied());
        let scale = spin(&tr("Letter Size"), 10.0, 100.0);
        scale.set_unit(rows::Unit::Percent, &tr("Percent of the shape"));
        let radius = spin(&tr("Corner Radius"), 0.0, 100.0);
        radius.set_unit(rows::Unit::Percent, &tr("Percent"));
        // The styles of drop caps, in the header (PXV-06).
        let styles = crate::drop_cap_styles::StylesButton::new(editor.clone());
        let group = rows::Group::builder()
            .title(tr("Drop Cap"))
            .header_suffix(styles.widget())
            .build();
        group.add(&on);
        group.add(&lines);
        group.add(&characters);
        group.add(&raised);
        group.add(&follow_shape);
        group.add(&outdent);
        group.add(&spacing);
        group.add(&shape.row);
        group.add(&scale);
        group.add(&radius);
        group.add(&border.row);
        group.add(&border_width);
        group.add(&border_style);
        let this = Rc::new(Self {
            group,
            on,
            lines,
            characters,
            raised,
            follow_shape,
            outdent,
            spacing,
            shape,
            border,
            border_width,
            border_style,
            scale,
            radius,
            _styles: styles,
            updating: Cell::new(false),
        });
        // Each row changes its own part of the drop cap of each paragraph,
        // and leaves the others as they are.
        let part = |set: SetPart| {
            let (weak, editor) = (Rc::downgrade(&this), editor.clone());
            move || {
                let Some(this) = weak.upgrade().filter(|this| !this.updating.get()) else {
                    return;
                };
                let (on, rows) = (this.on.is_active(), this.cap());
                this.sensitive(on);
                if let Some(editor) = editor() {
                    editor.change_paragraphs("Drop Cap", |paragraph| {
                        let own = paragraph.drop_cap;
                        let drop_cap = own.filter(|_| on).map(|mut cap| {
                            set(&mut cap, rows);
                            cap.raised = cap.raised.min(cap.lines.saturating_sub(1));
                            cap
                        });
                        (drop_cap != own).then(|| ParaAttrs {
                            drop_cap: Some(drop_cap),
                            ..ParaAttrs::default()
                        })
                    });
                }
            }
        };
        let (weak, of) = (Rc::downgrade(&this), editor.clone());
        this.on.connect_active_notify(move |row| {
            let Some(this) = weak.upgrade().filter(|this| !this.updating.get()) else {
                return;
            };
            let cap = row.is_active().then(|| this.cap());
            this.sensitive(cap.is_some());
            if let Some(editor) = of() {
                editor.change_paragraphs("Drop Cap", |paragraph| {
                    (paragraph.drop_cap.is_some() != cap.is_some()).then(|| ParaAttrs {
                        drop_cap: Some(cap),
                        ..ParaAttrs::default()
                    })
                });
            }
        });
        let changed = part(|cap, rows| cap.follow_shape = rows.follow_shape);
        this.follow_shape.connect_active_notify(move |_| changed());
        let changed = part(|cap, rows| {
            with(cap, rows, |own, to| own.border_style = to.border_style);
        });
        this.border_style
            .connect_selected_notify(move |_| changed());
        let numbers: [(&rows::SpinRow, SetPart); 8] = [
            (&this.lines, |cap, rows| cap.lines = rows.lines),
            (&this.characters, |cap, rows| {
                cap.characters = rows.characters;
            }),
            (&this.raised, |cap, rows| cap.raised = rows.raised),
            (&this.spacing, |cap, rows| cap.distance = rows.distance),
            (&this.outdent, |cap, rows| cap.outdent = rows.outdent),
            (&this.border_width, |cap, rows| {
                with(cap, rows, |own, to| own.border_width = to.border_width);
            }),
            (&this.scale, |cap, rows| {
                with(cap, rows, |own, to| own.scale = to.scale);
            }),
            (&this.radius, |cap, rows| {
                with(cap, rows, |own, to| own.radius = to.radius);
            }),
        ];
        for (row, set) in numbers {
            let changed = part(set);
            row.connect_value_notify(move |_| changed());
        }
        this.shape.connect_changed(part(|cap, rows| {
            cap.background = rows.background.map(|to| DropCapShape {
                fill: to.fill,
                ..cap.background.unwrap_or(to)
            });
        }));
        this.border.connect_changed(part(|cap, rows| {
            with(cap, rows, |own, to| {
                own.border_color = to.border_color;
                if (own.border_width > Length::ZERO) != (to.border_width > Length::ZERO) {
                    own.border_width = to.border_width;
                }
            });
        }));
        this
    }

    /// The drop cap that the rows set.
    fn cap(&self) -> DropCap {
        let lines = self.lines.value().round().clamp(2.0, 255.0) as u8;
        DropCap {
            lines,
            characters: self.characters.value().round().clamp(1.0, 255.0) as u8,
            distance: Length::from_pt(self.spacing.value().max(0.0)),
            raised: (self.raised.value().round().max(0.0) as u8).min(lines - 1),
            follow_shape: self.follow_shape.is_active(),
            outdent: self.outdent.value().round().clamp(0.0, 200.0) as u8,
            background: self.shape.value().map(|fill| {
                let border = self.border.value();
                DropCapShape {
                    fill,
                    border_width: Length::from_pt(match border {
                        Some(_) => self.border_width.value().max(0.0),
                        None => 0.0,
                    }),
                    border_color: border.unwrap_or(DropCapShape::default().border_color),
                    // The plain lines and the artistic ones (B-044).
                    border_style: BorderStyle::ALL
                        [(self.border_style.selected() as usize).min(BorderStyle::ALL.len() - 1)],
                    scale: self.scale.value().round().clamp(10.0, 100.0) as u8,
                    radius: self.radius.value().round().clamp(0.0, 100.0) as u8,
                }
            }),
        }
    }

    /// Makes the rows of a drop cap usable when there is one.
    fn sensitive(&self, on: bool) {
        for row in [
            &self.lines,
            &self.characters,
            &self.raised,
            &self.spacing,
            &self.outdent,
        ] {
            row.set_sensitive(on);
        }
        self.follow_shape.set_sensitive(on);
        self.shape.row.set_sensitive(on);
        let shape = on && self.shape.value().is_some();
        for row in [&self.scale, &self.radius] {
            row.set_sensitive(shape);
        }
        self.border.row.set_sensitive(shape);
        let line = shape && self.border.value().is_some();
        self.border_width.set_sensitive(line);
        self.border_style.set_sensitive(line);
    }

    /// The group, to put in the Style tab.
    pub fn group(&self) -> &rows::Group {
        &self.group
    }

    /// Shows the drop cap of the paragraph at the selection.
    pub fn show(&self, format: &Format) {
        self.updating.set(true);
        let cap = format.paragraph.drop_cap;
        if self.on.is_active() != cap.is_some() {
            self.on.set_active(cap.is_some());
        }
        let shown = cap.unwrap_or_default();
        let set = |row: &rows::SpinRow, value: f64| {
            if (row.value() - value).abs() > 0.001 {
                row.set_value(value);
            }
        };
        set(&self.lines, f64::from(shown.lines));
        set(&self.characters, f64::from(shown.characters));
        set(&self.raised, f64::from(shown.raised));
        set(&self.spacing, shown.distance.to_pt());
        set(&self.outdent, f64::from(shown.outdent));
        let background = shown.background;
        let start = background.unwrap_or_default();
        self.shape.show(background.map(|b| b.fill));
        let border = background.filter(|b| b.border_width > Length::ZERO);
        self.border.show(border.map(|b| b.border_color));
        set(
            &self.border_width,
            border.map_or(2.0, |b| b.border_width.to_pt()),
        );
        let style = BorderStyle::ALL
            .iter()
            .position(|s| *s == start.border_style)
            .unwrap_or_default() as u32;
        if self.border_style.selected() != style {
            self.border_style.set_selected(style);
        }
        set(&self.scale, f64::from(start.scale));
        set(&self.radius, f64::from(start.radius));
        if self.follow_shape.is_active() != shown.follow_shape {
            self.follow_shape.set_active(shown.follow_shape);
        }
        self.show_different(format);
        self.sensitive(cap.is_some());
        self.updating.set(false);
    }

    /// Says in each row whether the selected paragraphs do not share it.
    fn show_different(&self, format: &Format) {
        self.on
            .set_different(format.paragraphs_differ(|t| t.paragraph.drop_cap.is_some()));
        // The rest is of the drop caps there are, and of their shapes.
        let caps = format.texts.iter().filter_map(|t| t.paragraph.drop_cap);
        let shapes = caps.clone().filter_map(|cap| cap.background);
        self.lines
            .set_different(differ(caps.clone().map(|c| c.lines)));
        self.characters
            .set_different(differ(caps.clone().map(|c| c.characters)));
        self.raised
            .set_different(differ(caps.clone().map(|c| c.raised)));
        self.follow_shape
            .set_different(differ(caps.clone().map(|c| c.follow_shape)));
        self.outdent
            .set_different(differ(caps.clone().map(|c| c.outdent)));
        self.spacing
            .set_different(differ(caps.clone().map(|c| c.distance)));
        self.shape
            .set_different(differ(caps.map(|c| c.background.map(|b| b.fill))));
        self.scale
            .set_different(differ(shapes.clone().map(|b| b.scale)));
        self.radius
            .set_different(differ(shapes.clone().map(|b| b.radius)));
        self.border_style
            .set_different(differ(shapes.clone().map(|b| b.border_style)));
        self.border_width
            .set_different(differ(shapes.clone().map(|b| b.border_width)));
        self.border.set_different(differ(
            shapes.map(|b| (b.border_width > Length::ZERO).then_some(b.border_color)),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editing::surfaces_test::{pick, with_words};

    /// B-125-text-panes AC-25 and AC-26 (W106): the rows say what the drop
    /// caps of the selected paragraphs do not share, and each changes its own
    /// part of them.
    #[test]
    fn pxv_06_the_rows_change_a_part_of_each_drop_cap() {
        crate::with_gtk(|| {
            let words = "One\nTwo\nThree";
            with_words(words, |editor, surface, _| {
                let held = editor.clone();
                let pane = DropCapGroup::new(Rc::new(move || Some(held.clone())));
                let cap = |lines, background| DropCap {
                    lines,
                    background,
                    ..DropCap::default()
                };
                let gray = DropCapShape::default();
                let shape = DropCapShape {
                    border_width: Length::from_points(4),
                    scale: 60,
                    ..gray
                };
                let set = [Some(cap(3, Some(gray))), None, Some(cap(5, Some(shape)))];
                for (paragraph, drop_cap) in set.into_iter().enumerate() {
                    pick(editor, (paragraph, 0), (paragraph, 0));
                    let attrs = ParaAttrs {
                        drop_cap: Some(drop_cap),
                        ..ParaAttrs::default()
                    };
                    editor.set_paragraph_attrs("Drop Cap", &attrs);
                }
                editor.select_all();
                let caps = || {
                    let format = editor.format();
                    pane.show(&format);
                    let caps = format.texts.iter().map(|t| t.paragraph.drop_cap);
                    caps.collect::<Vec<_>>()
                };
                assert_eq!(caps(), set, "on a {surface}");
                assert!(!pane.on.get_visible() && !pane.lines.get_visible());
                assert!(pane.characters.get_visible() && !pane.scale.get_visible());

                // The lines of each stay, and so do its shape and its size.
                pane.characters.set_value(2.0);
                pane.radius.set_value(50.0);
                let changed = |cap: DropCap| DropCap {
                    characters: 2,
                    background: cap.background.map(|own| DropCapShape { radius: 50, ..own }),
                    ..cap
                };
                let each = set.map(|cap| cap.map(changed));
                assert_eq!(caps(), each, "on a {surface}");
                pane.lines.type_different("4");
                let four = each.map(|cap| cap.map(|cap| DropCap { lines: 4, ..cap }));
                assert_eq!(caps(), four, "on a {surface}");
                // On for all: the one with none gets that of the rows.
                pane.on.choose_different(1);
                assert_eq!(caps(), [four[0], four[2]], "on a {surface}");
                assert!(pane.on.get_visible());
                pane.on.set_active(false);
                assert_eq!(caps(), [None], "on a {surface}");
            });
        });
    }

    /// B-261, the survey of Pages (PS-1366 to PS-1376): each row changes its
    /// own part of the drop cap.
    #[test]
    fn b261_each_row_of_a_drop_cap_changes_its_part() {
        crate::with_gtk(|| {
            with_words("Words", |editor, surface, _| {
                let held = editor.clone();
                let pane = DropCapGroup::new(Rc::new(move || Some(held.clone())));
                let cap = || {
                    pane.show(&editor.format());
                    editor.format().paragraph.drop_cap
                };
                assert_eq!(cap(), None, "on a {surface}");
                pane.on.set_active(true);
                let mut set = DropCap::default();
                assert_eq!(cap(), Some(set), "on a {surface}");
                pane.lines.set_value(5.0);
                cap();
                pane.characters.set_value(2.0);
                cap();
                pane.raised.set_value(1.0);
                cap();
                pane.spacing.set_value(7.0);
                cap();
                pane.outdent.set_value(20.0);
                cap();
                pane.follow_shape.set_active(!set.follow_shape);
                (set.lines, set.characters, set.raised) = (5, 2, 1);
                (set.distance, set.outdent) = (Length::from_points(7), 20);
                set.follow_shape = !set.follow_shape;
                assert_eq!(cap(), Some(set), "on a {surface}");

                let (red, blue) = (
                    desk_model::Rgba::rgb(200, 0, 0),
                    desk_model::Rgba::rgb(0, 0, 200),
                );
                pane.shape.button.set_rgba(&crate::formatting::to_gdk(red));
                cap();
                pane.scale.set_value(60.0);
                cap();
                pane.radius.set_value(40.0);
                cap();
                pane.border
                    .button
                    .set_rgba(&crate::formatting::to_gdk(blue));
                cap();
                pane.border_width.set_value(4.0);
                let shape = cap().and_then(|cap| cap.background).unwrap();
                assert_eq!((shape.fill, shape.border_color), (red, blue));
                assert_eq!(shape.border_width, Length::from_points(4));
                assert_eq!((shape.scale, shape.radius), (60, 40), "on a {surface}");
                pane.shape.switch.set_active(false);
                assert_eq!(cap(), Some(set), "on a {surface}");
            });
        });
    }
}
