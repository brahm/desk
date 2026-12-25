// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the panes of the selected objects have by their kind: the graphic,
//! the picture, the shape, the media and the text of a box. Where they are
//! and how the text goes around them is in `arrange_pane`.

use crate::rows;
use adw::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

use desk_model::VerticalAlignment;

use crate::editing::{Format, ObjectInfo, differ, text_of};
use crate::formatting::EditorOf;
use crate::i18n::tr;
use crate::preferences::Units;
use crate::tab_stops;

/// The groups of the Inspector for what the kinds of objects have.
pub struct ObjectGroups {
    /// The room between the frame of a text box and its text (OBJ-13).
    inset: rows::SpinRow,
    /// Where the text of a text box sits, and its columns.
    text_group: rows::Group,
    vertical: rows::ComboRow,
    columns: rows::SpinRow,
    /// Whether the lines run from top to bottom (PXV-41).
    top_to_bottom: rows::SwitchRow,
    /// What fills the objects, their lines and their shadows.
    graphic: Rc<crate::graphic_pane::GraphicGroup>,
    /// The mask, Instant Alpha and adjustments of a picture.
    picture: Rc<crate::picture_pane::PictureGroup>,
    /// The corners, points, sides, heads and tails of a shape.
    shape: Rc<crate::shape_pane::ShapeGroup>,
    /// How a movie or a sound plays (OBJ-19).
    media: Rc<crate::media_pane::MediaGroup>,
    gallery: Rc<crate::gallery_pane::GalleryGroup>,
    equation: Rc<crate::equation_pane::EquationGroup>,
    drawing: Rc<crate::drawing_pane::DrawingGroup>,
    /// The turn and description of a 3D object (W116).
    model: Rc<crate::model_pane::ModelGroup>,
    units: Cell<Units>,
    updating: Cell<bool>,
}

impl ObjectGroups {
    pub fn new(editor: EditorOf, units: Units) -> Rc<Self> {
        let spin = |title: &str, min: f64, max: f64| {
            let row = rows::SpinRow::with_range(min, max, 1.0);
            row.set_title(title);
            row
        };
        let inset = spin(&tr("Inside Margin"), 0.0, 1584.0);
        let vertical_names = [tr("Top"), tr("Middle"), tr("Bottom")];
        let vertical_names: Vec<&str> = vertical_names.iter().map(String::as_str).collect();
        let vertical = rows::ComboRow::builder()
            .title(tr("Vertical Alignment"))
            .model(&gtk::StringList::new(&vertical_names))
            .build();
        let columns = rows::SpinRow::with_range(1.0, desk_model::MAX_COLUMNS as f64, 1.0);
        columns.set_title(&tr("Columns"));
        let text_group = rows::Group::builder().title(tr("Text Box")).build();
        text_group.add(&inset);
        text_group.add(&vertical);
        text_group.add(&columns);
        let top_to_bottom = rows::SwitchRow::builder()
            .title(tr("Vertical Text"))
            .build();
        text_group.add(&top_to_bottom);

        let this = Rc::new(Self {
            inset,
            text_group,
            vertical,
            columns,
            top_to_bottom,
            graphic: crate::graphic_pane::GraphicGroup::new(editor.clone()),
            picture: crate::picture_pane::PictureGroup::new(editor.clone()),
            shape: crate::shape_pane::ShapeGroup::new(editor.clone()),
            media: crate::media_pane::MediaGroup::new(editor.clone()),
            gallery: crate::gallery_pane::GalleryGroup::new(editor.clone()),
            equation: crate::equation_pane::EquationGroup::new(editor.clone()),
            drawing: crate::drawing_pane::DrawingGroup::new(editor.clone()),
            model: crate::model_pane::ModelGroup::new(editor.clone()),
            units: Cell::new(units),
            updating: Cell::new(false),
        });
        this.set_units(units);
        this.show(None);
        let weak = Rc::downgrade(&this);
        let inset_editor = editor.clone();
        this.inset.connect_value_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            let inset = tab_stops::from_units(row.value(), this.units.get());
            if let Some(editor) = inset_editor() {
                editor.set_each_object("Inset", |object, _| {
                    if let Some(text) = text_of(object) {
                        text.inset = inset;
                    }
                });
            }
        });
        let weak = Rc::downgrade(&this);
        let vertical_editor = editor.clone();
        this.vertical.connect_selected_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            let vertical = match row.selected() {
                1 => VerticalAlignment::Middle,
                2 => VerticalAlignment::Bottom,
                _ => VerticalAlignment::Top,
            };
            if let Some(editor) = vertical_editor() {
                editor.set_each_object("Vertical Alignment", |object, _| {
                    if let Some(text) = text_of(object) {
                        text.vertical = vertical;
                    }
                });
            }
        });
        let weak = Rc::downgrade(&this);
        let columns_editor = editor.clone();
        this.columns.connect_value_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            if let Some(editor) = columns_editor() {
                editor.set_column_count(row.value().round() as u8);
            }
        });
        let weak = Rc::downgrade(&this);
        let turned_editor = editor.clone();
        this.top_to_bottom.connect_active_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            if let Some(editor) = turned_editor() {
                editor.set_vertical_text(row.is_active());
            }
        });
        this
    }

    /// The groups, to put at the top of the Inspector.
    pub fn groups(&self) -> [&rows::Group; 6] {
        let [model, description] = self.model.groups();
        [
            self.shape.group(),
            self.drawing.group(),
            model,
            description,
            self.graphic.group(),
            &self.text_group,
        ]
    }

    /// The groups of the Image tab.
    pub fn picture_groups(&self) -> Vec<gtk::Widget> {
        self.picture.groups()
    }

    /// The groups of the Movie tab and of the Sound tab.
    pub fn media_groups(&self) -> Vec<gtk::Widget> {
        self.media.groups()
    }

    /// The Equation group of the Style tab.
    pub fn equation_group(&self) -> gtk::Widget {
        self.equation.widget().clone()
    }

    /// The groups of the Gallery tab.
    pub fn gallery_groups(&self) -> Vec<gtk::Widget> {
        self.gallery.groups()
    }

    /// Measures the rows in other units.
    pub fn set_units(&self, units: Units) {
        self.updating.set(true);
        self.units.set(units);
        tab_stops::set_units(&self.inset, units, 0.0, 1584.0);
        self.updating.set(false);
    }

    /// Shows the selected objects, or hides the groups when none is.
    pub fn show(&self, info: Option<&ObjectInfo>) {
        self.text_group.set_visible(false);
        self.graphic.show(info);
        self.picture.show(info);
        self.shape.show(info);
        self.media.show(info);
        self.gallery.show(info);
        self.equation.show(info);
        self.drawing.show(info);
        self.model.show(info);
        let Some(info) = info else {
            return;
        };
        self.updating.set(true);
        let units = self.units.get();
        let set = |row: &rows::SpinRow, value: f64| {
            if (row.value() - value).abs() > 0.001 {
                row.set_value(value);
            }
        };
        let editable = !info.all_locked;
        let shape_text = desk_model::TextBox::in_shape(std::sync::Arc::from([]));
        let text = info
            .objects
            .iter()
            .find(|o| o.holds_text())
            .map(|o| o.text_box().unwrap_or(&shape_text));
        match text {
            Some(text) => {
                self.text_group.set_visible(true);
                self.text_group.set_sensitive(editable);
                set(&self.inset, tab_stops::in_units(text.inset, units));
                let index = match text.vertical {
                    VerticalAlignment::Top => 0,
                    VerticalAlignment::Middle => 1,
                    VerticalAlignment::Bottom => 2,
                };
                if self.vertical.selected() != index {
                    self.vertical.set_selected(index);
                }
                set(&self.columns, f64::from(text.columns.count));
                let texts = || {
                    let texts = info.objects.iter().filter(|o| o.holds_text());
                    texts.map(|o| o.text_box().unwrap_or(&shape_text))
                };
                self.inset.set_different(differ(texts().map(|t| t.inset)));
                self.vertical
                    .set_different(differ(texts().map(|t| t.vertical)));
                self.columns
                    .set_different(differ(texts().map(|t| t.columns.count)));
                // The whole of a page of vertical text is turned.
                self.top_to_bottom
                    .set_active(text.top_to_bottom || info.on_vertical_pages);
                self.top_to_bottom.set_sensitive(!info.on_vertical_pages);
                self.top_to_bottom
                    .set_different(differ(texts().map(|t| t.top_to_bottom)));
            }
            None => self.text_group.set_visible(false),
        }
        self.updating.set(false);
    }

    /// Shows what the selection has.
    pub fn show_format(&self, format: &Format) {
        self.show(format.object.as_ref());
    }

    /// The switch of Vertical Text.
    #[cfg(test)]
    pub fn vertical_text(&self) -> &rows::SwitchRow {
        &self.top_to_bottom
    }

    /// Types a number of columns for text boxes with different ones.
    #[cfg(test)]
    pub fn type_columns(&self, text: &str) {
        self.columns.type_different(text);
    }
}
