// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The image tools of Pages, for a selected picture: its mask (OBJ-04),
//! Instant Alpha (OBJ-06), the adjustments of Pages 15.4 with Enhance
//! and Adjust Image behind them (OBJ-07, W110) and Reduce File Size
//! (OBJ-05).

use crate::compact;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use desk_model::{Adjustments, Frame, ObjectKind};

use crate::editing::{NewShape, ObjectInfo};
use crate::formatting::EditorOf;
use crate::i18n::tr;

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
    file: compact::Group,
    masking: compact::Group,
    adjustments: compact::Group,
    description_group: compact::Group,
    size: compact::Group,
    /// The shape of the mask: Mask with Shape (OBJ-04).
    mask_shape: compact::ComboRow,
    /// Exposure and Saturation, as the Image tab of Pages 15.4 shows
    /// them (W110).
    exposure: compact::SpinRow,
    saturation: compact::SpinRow,
    /// Sets them from the picture.
    enhance: gtk::Button,
    /// Opens the full Adjust Image.
    more: gtk::Button,
    /// The selected picture and its adjustments.
    current: RefCell<Option<(desk_model::Picture, Adjustments)>>,
    reset: gtk::Button,
    reduce: gtk::Button,
    /// What the picture shows, for those who cannot see it (W163).
    description: compact::EntryRow,
    updating: Cell<bool>,
}

/// A button of a row that runs an action of the window.
fn runs(label: &str, action: &str) -> gtk::Button {
    gtk::Button::builder()
        .label(label)
        .valign(gtk::Align::Center)
        .action_name(action)
        .build()
}

impl PictureGroup {
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let edit = compact::ActionRow::builder()
            .title(tr("Edit Mask"))
            .subtitle(tr("Shows only a part of the picture"))
            .build();
        edit.add_suffix(&runs(&tr("Edit"), "win.edit-mask"));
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
        let mask_shape = compact::ComboRow::builder()
            .title(tr("Mask Shape"))
            .model(&gtk::StringList::new(&names))
            .build();
        let alpha = compact::ActionRow::builder()
            .title(tr("Instant Alpha"))
            .build();
        alpha.add_suffix(&runs(&tr("Take Out a Color"), "win.instant-alpha"));
        let enhance = gtk::Button::builder()
            .label(tr("Enhance"))
            .valign(gtk::Align::Center)
            .tooltip_text(tr("Sets the exposure and the saturation from the picture"))
            .build();
        let more = gtk::Button::builder()
            .label(tr("Adjust Image…"))
            .valign(gtk::Align::Center)
            .tooltip_text(tr("The levels, the sharpness and all the adjustments"))
            .build();
        let reset = gtk::Button::builder()
            .label(tr("Reset Image"))
            .valign(gtk::Align::Center)
            .build();
        let reduce = gtk::Button::builder()
            .label(tr("Reduce"))
            .valign(gtk::Align::Center)
            .tooltip_text(tr(
                "Keeps only the part of the picture that shows, at the size it is shown",
            ))
            .build();
        let reduce_row = compact::ActionRow::builder()
            .title(tr("Reduce File Size"))
            .subtitle(tr("Removes what the mask hides"))
            .build();
        reduce_row.add_suffix(&reduce);
        let reset_row = compact::ActionRow::new();
        reset_row.add_suffix(&reset);
        let titled = |title: String| compact::Group::builder().title(title).build();
        let file = titled(tr("Image"));
        file.add(&crate::replace_file::row(
            editor.clone(),
            crate::replace_file::Replaced::Picture,
        ));
        let masking = titled(tr("Mask and Transparency"));
        masking.add(&edit);
        masking.add(&mask_shape);
        masking.add(&alpha);
        let adjustments = titled(tr("Adjustments"));
        let exposure =
            crate::adjust_dialog::slider_row(&adjustments, &tr("Exposure"), -100.0, 100.0);
        let saturation =
            crate::adjust_dialog::slider_row(&adjustments, &tr("Saturation"), -100.0, 100.0);
        let enhance_row = compact::ActionRow::new();
        enhance_row.add_suffix(&enhance);
        adjustments.add(&enhance_row);
        let more_row = compact::ActionRow::new();
        more_row.add_suffix(&more);
        adjustments.add(&more_row);
        adjustments.add(&reset_row);
        // As the Image tab of Pages 15.4 has it, under the picture.
        let description = compact::EntryRow::builder()
            .title(tr("Description"))
            .build();
        description.set_subtitle(&tr(
            "Says what the picture shows, for those who cannot see it",
        ));
        let description_group = titled(tr("Description"));
        description_group.add(&description);
        let size = titled(tr("File Size"));
        size.add(&reduce_row);
        let this = Rc::new(Self {
            file,
            masking,
            adjustments,
            description_group,
            size,
            mask_shape,
            exposure,
            saturation,
            enhance,
            more,
            current: RefCell::new(None),
            reset,
            reduce,
            description,
            updating: Cell::new(false),
        });
        this.show(None);

        let weak = Rc::downgrade(&this);
        let described_editor = editor.clone();
        this.description.connect_apply(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            let Some(editor) = described_editor() else {
                return;
            };
            let text = row.text();
            let text = text.trim();
            let new = (!text.is_empty()).then(|| Arc::<str>::from(text));
            // Only a picture takes the description of this row: the
            // selection may have moved on before the row lost the focus.
            let old = editor
                .object_info()
                .filter(|i| matches!(i.object.kind, desk_model::ObjectKind::Image(_)))
                .map(|i| i.object.picture.description);
            if old.is_some_and(|old| old != new) {
                editor.set_object("Description", move |object| {
                    object.picture.description = new;
                });
            }
        });

        let weak = Rc::downgrade(&this);
        let shape_editor = editor.clone();
        this.mask_shape.connect_selected_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            let Some(chosen) = MASK_SHAPES.get(row.selected() as usize) else {
                return;
            };
            if let Some(editor) = shape_editor() {
                editor.mask_picture(*chosen);
            }
        });
        for row in [&this.exposure, &this.saturation] {
            let weak = Rc::downgrade(&this);
            let editor = editor.clone();
            row.connect_value_notify(move |_| {
                let Some(this) = weak.upgrade() else { return };
                if this.updating.get() {
                    return;
                }
                let unit = |row: &compact::SpinRow| row.value().round().clamp(-100.0, 100.0) as i8;
                let (exposure, saturation) = (unit(&this.exposure), unit(&this.saturation));
                if let Some(editor) = editor() {
                    editor.set_object("Adjust Image", |object| {
                        object.picture.adjust.exposure = exposure;
                        object.picture.adjust.saturation = saturation;
                    });
                }
            });
        }
        let weak = Rc::downgrade(&this);
        let enhance_editor = editor.clone();
        this.enhance.connect_clicked(move |_| {
            let Some(this) = weak.upgrade() else { return };
            let Some((picture, adjust)) = this.current.borrow().clone() else {
                return;
            };
            // The picture as the other adjustments leave it, so that
            // Enhance adds to the levels, brightness and contrast set.
            let others = Adjustments {
                exposure: 0,
                saturation: 0,
                ..adjust
            };
            let Some(histogram) = desk_render::histogram(&picture, others) else {
                return;
            };
            if let Some(editor) = enhance_editor() {
                editor.set_object("Enhance", |object| {
                    object.picture.adjust = object.picture.adjust.enhanced(&histogram);
                });
            }
        });
        let weak = Rc::downgrade(&this);
        let more_editor = editor.clone();
        this.more.connect_clicked(move |button| {
            let Some(this) = weak.upgrade() else { return };
            let Some((picture, adjust)) = this.current.borrow().clone() else {
                return;
            };
            let editor = more_editor.clone();
            crate::adjust_dialog::open(button, &picture, adjust, move |adjust| {
                if let Some(editor) = editor() {
                    editor.set_object("Adjust Image", |object| object.picture.adjust = adjust);
                }
            });
        });
        let reset_editor = editor.clone();
        this.reset.connect_clicked(move |_| {
            if let Some(editor) = reset_editor() {
                editor.set_object("Reset Image", |object| {
                    object.picture.adjust = Adjustments::default();
                    object.picture.alpha = std::sync::Arc::from([]);
                    object.picture.alpha_kept = None;
                });
            }
        });
        this.reduce.connect_clicked(move |_| {
            if let Some(editor) = editor() {
                editor.set_object("Reduce File Size", |object| {
                    let ObjectKind::Image(picture) = &object.kind else {
                        return;
                    };
                    let size = (object.frame.width.to_pt(), object.frame.height.to_pt());
                    if let Some(reduced) =
                        desk_render::reduced_picture(picture, object.picture.mask, size)
                    {
                        object.kind = ObjectKind::Image(reduced);
                        // What shows is all of the picture now, still in
                        // the shape of its mask.
                        object.picture.mask = object
                            .picture
                            .mask_shape
                            .is_some()
                            .then(|| whole_mask(object.frame));
                    }
                });
            }
        });
        this
    }

    /// The groups, to put in the Inspector.
    pub fn groups(&self) -> [&compact::Group; 5] {
        [
            &self.file,
            &self.masking,
            &self.adjustments,
            &self.description_group,
            &self.size,
        ]
    }

    /// Shows the selected picture, or hides the groups when no picture is
    /// selected.
    pub fn show(&self, info: Option<&ObjectInfo>) {
        let Some(info) = info.filter(|i| matches!(i.object.kind, ObjectKind::Image(_))) else {
            for group in self.groups() {
                group.set_visible(false);
            }
            self.current.replace(None);
            return;
        };
        let editable = info.count == 1 && !info.object.locked;
        for group in self.groups() {
            group.set_visible(true);
            group.set_sensitive(editable);
        }
        self.updating.set(true);
        let set = |row: &compact::SpinRow, value: f64| {
            if (row.value() - value).abs() > 0.001 {
                row.set_value(value);
            }
        };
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
        let a = settings.adjust;
        set(&self.exposure, f64::from(a.exposure));
        set(&self.saturation, f64::from(a.saturation));
        if let ObjectKind::Image(picture) = &info.object.kind {
            self.current.replace(Some((picture.clone(), a)));
        }
        self.updating.set(false);
    }
}
