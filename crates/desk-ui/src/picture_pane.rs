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

/// The Image group of the Inspector.
pub struct PictureGroup {
    group: compact::Group,
    mask: compact::SwitchRow,
    /// The shape of the mask: Mask with Shape (OBJ-04).
    mask_shape: compact::ComboRow,
    scale: compact::SpinRow,
    left: compact::SpinRow,
    top: compact::SpinRow,
    /// Turns Instant Alpha on and off for clicks on the picture.
    alpha: gtk::ToggleButton,
    /// Puts back the colors that Instant Alpha took out.
    restore: gtk::Button,
    editor: EditorOf,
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
    /// How far the selected picture is placed on its page from its frame
    /// in the document, in points, as an object that moves with a
    /// paragraph is.
    shift: Cell<(f64, f64)>,
    /// What the picture shows, for those who cannot see it (W163).
    description: compact::EntryRow,
    updating: Cell<bool>,
}

fn spin(title: &str, min: f64, max: f64) -> compact::SpinRow {
    let row = compact::SpinRow::with_range(min, max, 1.0);
    row.set_title(title);
    row
}

impl PictureGroup {
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let mask = compact::SwitchRow::builder()
            .title(tr("Mask"))
            .subtitle(tr("Shows only the part of the picture inside its frame"))
            .build();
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
        let scale = spin(&tr("Picture Size"), 1.0, 1000.0);
        scale.set_unit(compact::Unit::Percent, &tr("Percent of the frame"));
        let left = spin(&tr("Picture Left"), -10_000.0, 10_000.0);
        left.set_unit(compact::Unit::Points, &tr("Points from the frame"));
        let top = spin(&tr("Picture Top"), -10_000.0, 10_000.0);
        top.set_unit(compact::Unit::Points, &tr("Points from the frame"));
        let alpha = gtk::ToggleButton::builder()
            .label(tr("Take Out a Color"))
            .valign(gtk::Align::Center)
            .tooltip_text(tr(
                "Click a color in the picture, and drag to take out more or less",
            ))
            .build();
        let restore = gtk::Button::builder()
            .label(tr("Restore Colors"))
            .valign(gtk::Align::Center)
            .build();
        let alpha_row = compact::ActionRow::builder()
            .title(tr("Instant Alpha"))
            .subtitle(tr(
                "Click a color in the picture, and drag to take out more or less",
            ))
            .build();
        alpha_row.add_suffix(&alpha);
        // The buttons go one to a row, so that the group keeps to the
        // width of the Inspector in every language.
        let restore_row = compact::ActionRow::new();
        restore_row.add_suffix(&restore);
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
            .label(tr("Reduce File Size"))
            .valign(gtk::Align::Center)
            .tooltip_text(tr(
                "Keeps only the part of the picture that shows, at the size it is shown",
            ))
            .build();
        let reduce_row = compact::ActionRow::new();
        reduce_row.add_suffix(&reduce);
        let reset_row = compact::ActionRow::new();
        reset_row.add_suffix(&reset);
        let group = compact::Group::builder().title(tr("Image")).build();
        group.add(&crate::replace_file::row(
            editor.clone(),
            crate::replace_file::Replaced::Picture,
        ));
        group.add(&mask);
        group.add(&mask_shape);
        group.add(&scale);
        group.add(&left);
        group.add(&top);
        group.add(&alpha_row);
        group.add(&restore_row);
        let exposure = crate::adjust_dialog::slider_row(&group, &tr("Exposure"), -100.0, 100.0);
        let saturation = crate::adjust_dialog::slider_row(&group, &tr("Saturation"), -100.0, 100.0);
        let enhance_row = compact::ActionRow::new();
        enhance_row.add_suffix(&enhance);
        group.add(&enhance_row);
        let more_row = compact::ActionRow::new();
        more_row.add_suffix(&more);
        group.add(&more_row);
        group.add(&reduce_row);
        group.add(&reset_row);
        // As the Image tab of Pages 15.4 has it, under the picture.
        let description = compact::EntryRow::builder()
            .title(tr("Description"))
            .build();
        description.set_subtitle(&tr(
            "Says what the picture shows, for those who cannot see it",
        ));
        group.add(&description);
        let this = Rc::new(Self {
            group,
            mask,
            mask_shape,
            scale,
            left,
            top,
            alpha,
            restore,
            editor: editor.clone(),
            exposure,
            saturation,
            enhance,
            more,
            current: RefCell::new(None),
            reset,
            reduce,
            shift: Cell::new((0.0, 0.0)),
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
        let mask_editor = editor.clone();
        this.mask.connect_active_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            let on = row.is_active();
            let (dx, dy) = this.shift.get();
            if let Some(editor) = mask_editor() {
                let name = if on { "Mask" } else { "Unmask" };
                editor.set_object(name, |object| match (on, object.picture.mask) {
                    // The frame begins by showing all of the picture.
                    (true, None) => object.picture.mask = Some(whole_mask(object.frame)),
                    // The frame grows to hold all of it again, given on the
                    // page as the Inspector gives frames.
                    (false, Some(m)) => {
                        let f = object.frame;
                        object.frame = Frame::from_pt(
                            (f.x + m.x).to_pt() + dx,
                            (f.y + m.y).to_pt() + dy,
                            m.width.to_pt(),
                            m.height.to_pt(),
                        );
                        object.picture.mask = None;
                        object.picture.mask_shape = None;
                    }
                    _ => {}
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
            let shape = chosen
                .shape()
                .filter(|s| *s != desk_model::Shape::Rectangle);
            if let Some(editor) = shape_editor() {
                editor.set_object("Mask with Shape", |object| {
                    // A shape masks a picture that shows whole at first.
                    if object.picture.mask.is_none() {
                        object.picture.mask = Some(whole_mask(object.frame));
                    }
                    object.picture.mask_shape = shape;
                });
            }
        });
        for row in [&this.scale, &this.left, &this.top] {
            let weak = Rc::downgrade(&this);
            let editor = editor.clone();
            row.connect_value_notify(move |_| {
                let Some(this) = weak.upgrade() else { return };
                if this.updating.get() {
                    return;
                }
                let (scale, left, top) = (
                    this.scale.value() / 100.0,
                    this.left.value(),
                    this.top.value(),
                );
                if let Some(editor) = editor() {
                    editor.set_object("Mask", |object| {
                        let Some(mask) = object.picture.mask else {
                            return;
                        };
                        // The size is of the width of the frame; the
                        // picture keeps its proportions.
                        let width = object.frame.width.to_pt() * scale;
                        let ratio = if mask.width.to_pt() > 0.0 {
                            mask.height.to_pt() / mask.width.to_pt()
                        } else {
                            1.0
                        };
                        object.picture.mask =
                            Some(Frame::from_pt(-left, -top, width, width * ratio));
                    });
                }
            });
        }
        let weak = Rc::downgrade(&this);
        let alpha_editor = editor.clone();
        this.alpha.connect_toggled(move |button| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            let Some(editor) = alpha_editor() else { return };
            if button.is_active() {
                if !editor.start_instant_alpha() {
                    button.set_active(false);
                }
            } else {
                editor.stop_instant_alpha();
            }
        });
        let restore_editor = editor.clone();
        this.restore.connect_clicked(move |_| {
            if let Some(editor) = restore_editor() {
                editor.set_object("Restore Colors", |object| {
                    object.picture.alpha = std::sync::Arc::from([]);
                    object.picture.alpha_kept = None;
                });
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

    /// The group, to put in the Inspector.
    pub fn group(&self) -> &compact::Group {
        &self.group
    }

    fn show_rows(&self) {
        let masked = self.mask.is_active();
        for row in [&self.scale, &self.left, &self.top] {
            row.set_visible(masked);
        }
        self.mask_shape.set_visible(masked);
    }

    /// Shows the selected picture, or hides the group when no picture is
    /// selected.
    pub fn show(&self, info: Option<&ObjectInfo>) {
        let Some(info) = info.filter(|i| matches!(i.object.kind, ObjectKind::Image(_))) else {
            self.group.set_visible(false);
            self.current.replace(None);
            if self.alpha.is_active() {
                self.updating.set(true);
                self.alpha.set_active(false);
                self.updating.set(false);
            }
            return;
        };
        self.group.set_visible(true);
        self.group
            .set_sensitive(info.count == 1 && !info.object.locked);
        self.updating.set(true);
        self.shift.set((
            info.frame.0 - info.object.frame.x.to_pt(),
            info.frame.1 - info.object.frame.y.to_pt(),
        ));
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
        if self.mask.is_active() != settings.mask.is_some() {
            self.mask.set_active(settings.mask.is_some());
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
        if let Some(mask) = settings.mask {
            let width = info.object.frame.width.to_pt();
            if width > 0.0 {
                set(&self.scale, mask.width.to_pt() / width * 100.0);
            }
            set(&self.left, -mask.x.to_pt());
            set(&self.top, -mask.y.to_pt());
        }
        let picking = (self.editor)().is_some_and(|e| e.instant_alpha_on());
        if self.alpha.is_active() != picking {
            self.alpha.set_active(picking);
        }
        self.restore
            .set_sensitive(!settings.alpha.is_empty() || settings.alpha_kept.is_some());
        let a = settings.adjust;
        set(&self.exposure, f64::from(a.exposure));
        set(&self.saturation, f64::from(a.saturation));
        if let ObjectKind::Image(picture) = &info.object.kind {
            self.current.replace(Some((picture.clone(), a)));
        }
        self.show_rows();
        self.updating.set(false);
    }
}
