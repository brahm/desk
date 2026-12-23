// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The image tools of Pages, for a selected picture: its mask (OBJ-04),
//! Instant Alpha (OBJ-06), the adjustments of Pages 15.4 with Enhance
//! and Adjust Image behind them (OBJ-07, W110) and Reduce File Size
//! (OBJ-05).

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use adw::prelude::*;
use desk_model::{Frame, ObjectKind};

use crate::editing::{NewShape, ObjectInfo, TextEditor};
use crate::formatting::EditorOf;
use crate::i18n::tr;
use crate::rows::{self, SliderRow};
use crate::{adjust_dialog, replace_file};

/// The shapes of Mask with Shape, in the order of their list (OBJ-04).
const MASK_SHAPES: [NewShape; 12] = [
    NewShape::Rectangle,
    NewShape::RoundedRectangle,
    NewShape::Ellipse,
    NewShape::Triangle,
    NewShape::RightTriangle,
    NewShape::Diamond,
    NewShape::Arrow,
    NewShape::DoubleArrow,
    NewShape::Star,
    NewShape::Polygon,
    NewShape::QuoteBubble,
    NewShape::Callout,
];

/// A mask that shows all of a picture in its frame.
pub(crate) fn whole_mask(frame: Frame) -> Frame {
    Frame {
        x: desk_model::Length::ZERO,
        y: desk_model::Length::ZERO,
        width: frame.width,
        height: frame.height,
    }
}

/// The groups of the Image tab of the Inspector, as the mockup
/// `format-image-image` draws them.
pub struct PictureGroup {
    groups: [adw::PreferencesGroup; 5],
    /// The shape of the mask: Mask with Shape (OBJ-04).
    mask_shape: adw::ComboRow,
    /// Exposure and Saturation, as the Image tab of Pages 15.4 shows
    /// them (W110).
    exposure: Rc<SliderRow>,
    saturation: Rc<SliderRow>,
    /// Takes the adjustments off, once there is one.
    reset: adw::ButtonRow,
    /// What the window Adjust Image shows, while it is open.
    window: RefCell<Weak<adjust_dialog::Content>>,
    /// What the picture shows, for those who cannot see it (W163).
    description: adw::EntryRow,
    updating: Cell<bool>,
}

impl PictureGroup {
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let group = |title: String, rows: &[&gtk::Widget]| {
            let group = adw::PreferencesGroup::builder().title(title).build();
            for row in rows {
                group.add(*row);
            }
            group
        };
        let edit = rows::command(&tr("Edit Mask"), &tr("Edit"));
        edit.set_subtitle(&tr("Shows only a part of the picture"));
        edit.set_action_name(Some("win.edit-mask"));
        let names = [
            tr("Rectangle"),
            tr("Rounded Rectangle"),
            tr("Oval"),
            tr("Triangle"),
            tr("Right Triangle"),
            tr("Diamond"),
            tr("Arrow"),
            tr("Double Arrow"),
            tr("Star"),
            tr("Polygon"),
            tr("Quote Bubble"),
            tr("Callout"),
            // A shape of another program, which none of these is.
            tr("Other Shape"),
        ];
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mask_shape = adw::ComboRow::builder()
            .title(tr("Mask Shape"))
            .model(&gtk::StringList::new(&names))
            .build();
        let alpha = rows::command(&tr("Instant Alpha"), &tr("Take Out a Color"));
        alpha.set_action_name(Some("win.instant-alpha"));
        let exposure = adjust_dialog::EXPOSURE.row(editor.clone());
        let saturation = adjust_dialog::SATURATION.row(editor.clone());
        let enhance = adjust_dialog::button(&tr("Enhance"), &editor, adjust_dialog::enhance);
        let more = adw::ButtonRow::builder().title(tr("Adjust Image…")).build();
        let reset = adjust_dialog::button(&tr("Reset Image"), &editor, adjust_dialog::reset);
        // As the Image tab of Pages 15.4 has it, under the picture.
        let description = adw::EntryRow::builder()
            .title(tr("Description"))
            .tooltip_text(tr(
                "Says what the picture shows, for those who cannot see it",
            ))
            .build();
        let reduce = rows::command(&tr("Reduce File Size"), &tr("Reduce"));
        reduce.set_subtitle(&tr("Removes what the mask hides"));
        reduce.set_tooltip_text(Some(&tr(
            "Keeps only the part of the picture that shows, at the size it is shown",
        )));
        let file = replace_file::row(editor.clone(), replace_file::Replaced::Picture);
        let this = Rc::new(Self {
            groups: [
                group(tr("Image"), &[file.upcast_ref()]),
                group(
                    tr("Mask and Transparency"),
                    &[
                        edit.upcast_ref(),
                        mask_shape.upcast_ref(),
                        alpha.upcast_ref(),
                    ],
                ),
                group(
                    tr("Adjustments"),
                    &[
                        exposure.row().upcast_ref(),
                        saturation.row().upcast_ref(),
                        enhance.upcast_ref(),
                        more.upcast_ref(),
                        reset.upcast_ref(),
                    ],
                ),
                group(tr("Description"), &[description.upcast_ref()]),
                group(tr("File Size"), &[reduce.upcast_ref()]),
            ],
            mask_shape,
            exposure,
            saturation,
            reset,
            window: RefCell::default(),
            description,
            updating: Cell::new(false),
        });

        let weak = Rc::downgrade(&this);
        let of = editor.clone();
        rows::connect_text(&this.description, move |text| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            let Some(editor) = of() else { return };
            let text = text.trim();
            let new = (!text.is_empty()).then(|| Arc::<str>::from(text));
            // Only a picture takes the description of this row: the
            // selection may have moved on before the row lost the focus.
            let old = editor
                .object_info()
                .filter(|i| matches!(i.object.kind, ObjectKind::Image(_)))
                .map(|i| i.object.picture.description);
            if old.is_some_and(|old| old != new) {
                editor.set_object("Description", move |object| {
                    object.picture.description = new;
                });
            }
        });
        let weak = Rc::downgrade(&this);
        let of = editor.clone();
        this.mask_shape.connect_selected_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            let chosen = MASK_SHAPES.get(row.selected() as usize);
            if let (Some(chosen), Some(editor)) = (chosen, of()) {
                editor.mask_picture(*chosen);
            }
        });
        let weak = Rc::downgrade(&this);
        let of = editor.clone();
        more.connect_activated(move |row| {
            if let Some(this) = weak.upgrade() {
                this.window.replace(adjust_dialog::open(row, &of));
            }
        });
        reduce.connect_activated(move |_| {
            if let Some(editor) = editor() {
                reduce_picture(&editor);
            }
        });
        this
    }

    /// The groups, to put in the Inspector.
    pub fn groups(&self) -> Vec<gtk::Widget> {
        self.groups.iter().map(|g| g.clone().upcast()).collect()
    }

    /// Shows the selected picture, or hides the groups when no picture is
    /// selected.
    pub fn show(&self, info: Option<&ObjectInfo>) {
        let info = info.filter(|i| matches!(i.object.kind, ObjectKind::Image(_)));
        for group in &self.groups {
            group.set_visible(info.is_some());
        }
        let Some(info) = info else { return };
        let editable = info.count == 1 && !info.object.locked;
        for group in &self.groups {
            group.set_sensitive(editable);
        }
        self.updating.set(true);
        let settings = &info.object.picture;
        let description = settings.description.as_deref().unwrap_or_default();
        if self.description.text() != description {
            self.description.set_text(description);
        }
        let shape = settings
            .mask_shape
            .clone()
            .unwrap_or(desk_model::Shape::Rectangle);
        let index = MASK_SHAPES
            .iter()
            .position(|s| s.shape().as_ref() == Some(&shape))
            .unwrap_or(MASK_SHAPES.len());
        if self.mask_shape.selected() != index as u32 {
            self.mask_shape.set_selected(index as u32);
        }
        let adjust = &settings.adjust;
        adjust_dialog::EXPOSURE.show(&self.exposure, adjust);
        adjust_dialog::SATURATION.show(&self.saturation, adjust);
        self.reset.set_sensitive(!adjust.is_none());
        self.updating.set(false);
        let window = self.window.borrow().upgrade();
        if let Some(window) = window {
            window.show(adjust);
        }
    }
}

/// Reduce File Size of the selected picture: keeps the part that shows, at
/// the size it is shown (OBJ-05).
fn reduce_picture(editor: &TextEditor) {
    editor.set_object("Reduce File Size", |object| {
        let ObjectKind::Image(picture) = &object.kind else {
            return;
        };
        let size = (object.frame.width.to_pt(), object.frame.height.to_pt());
        if let Some(reduced) = desk_render::reduced_picture(picture, object.picture.mask, size) {
            object.kind = ObjectKind::Image(reduced);
            // What shows is all of the picture now, still in the shape of
            // its mask.
            object.picture.mask = object
                .picture
                .mask_shape
                .is_some()
                .then(|| whole_mask(object.frame));
        }
    });
}
