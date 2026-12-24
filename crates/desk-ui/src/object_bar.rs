// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The bar under an object while something in it is edited over the page,
//! and at the foot of the document while the pen draws (B-283): what the
//! pointer does there, or the modes of the mask of an image, the
//! size of the image, also in the frame of a gallery, Reset and Done, as the
//! mockups draw it (W114, B-124-images). It follows the object as the
//! document scrolls and stays in sight.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gdk;

use crate::editing::{PICTURE_SIZES, TextEditor};
use crate::formatting::EditorOf;
use crate::i18n::tr;
use crate::view::DocumentView;

/// The space between the object and the bar, between the bar and the
/// sides, and under it, where the controls over the document are.
const UNDER: i32 = 14;
const SIDE: i32 = 12;
const FOOT: i32 = 60;

/// What is being edited over the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// A shape drawn with the pen: whether it has a point yet.
    Pen(bool),
    /// The points of shapes.
    Points,
    /// The colors that Instant Alpha takes out.
    Alpha,
    /// The mask of an image: whether the handles are those of the image, and
    /// its size in percent of the one that shows it whole.
    Mask(bool, f64),
    /// The image of a gallery, its size in percent of the one that covers the
    /// frame, and the least, which shows it whole.
    Gallery(f64, f64),
}

impl Mode {
    /// What an editor is editing; none when it is in no mode of the bar.
    pub fn of(editor: &TextEditor) -> Option<Self> {
        if let Some(started) = editor.pen_started() {
            return Some(Self::Pen(started));
        }
        if editor.editing_points() {
            return Some(Self::Points);
        }
        if editor.instant_alpha_on() {
            return Some(Self::Alpha);
        }
        if let Some((scale, least)) = editor.gallery_scale() {
            return Some(Self::Gallery(scale, least));
        }
        let (picture, size) = editor.mask_state()?;
        Some(Self::Mask(picture, size))
    }
}

pub struct ObjectBar {
    bar: gtk::Box,
    hint: gtk::Label,
    /// Move the Mask and Move the Image.
    held: adw::ToggleGroup,
    /// The size of the image under a mask, in percent of the one that shows it
    /// whole, and of the one of a gallery, of the one that covers the frame.
    size: gtk::Scale,
    scale: gtk::Scale,
    /// Reset of the mask, and of Instant Alpha.
    unmask: gtk::Button,
    restore: gtk::Button,
    /// Whether the bar is being set from the editor.
    updating: Rc<Cell<bool>>,
}

impl ObjectBar {
    /// The bar, over the document of `view` in `overlay`.
    pub fn new(overlay: &gtk::Overlay, view: &DocumentView, editor: EditorOf) -> Self {
        let bar = gtk::Box::builder()
            .spacing(8)
            .css_classes(["osd", "toolbar", "desk-object-bar"])
            .visible(false)
            .build();
        let hint = gtk::Label::builder()
            .margin_start(6)
            .wrap(true)
            .natural_wrap_mode(gtk::NaturalWrapMode::None)
            .xalign(0.0)
            .build();
        let done = gtk::Button::builder()
            .label(tr("_Done"))
            .use_underline(true)
            .valign(gtk::Align::Center)
            .action_name("win.finish-mode")
            .css_classes(["suggested-action"])
            .build();
        let updating = Rc::new(Cell::new(false));
        let held = adw::ToggleGroup::builder()
            .valign(gtk::Align::Center)
            .build();
        for (name, icon, label) in [
            ("mask", "desk-crop-symbolic", tr("Move the Mask")),
            ("image", "image-x-generic-symbolic", tr("Move the Image")),
        ] {
            held.add(
                adw::Toggle::builder()
                    .name(name)
                    .icon_name(icon)
                    .tooltip(label)
                    .build(),
            );
        }
        let (setting, of) = (updating.clone(), editor.clone());
        held.connect_active_name_notify(move |held| {
            if let Some(editor) = of().filter(|_| !setting.get()) {
                editor.hold_masked_picture(held.active_name().as_deref() == Some("image"));
            }
        });
        let slider = |(least, most): (f64, f64), resize: fn(&TextEditor, f64)| {
            let size = gtk::Scale::with_range(gtk::Orientation::Horizontal, least, most, 5.0);
            size.set_width_request(110);
            size.set_tooltip_text(Some(&tr("Size of the Image")));
            size.update_property(&[gtk::accessible::Property::Label(&tr("Size of the Image"))]);
            let (setting, of) = (updating.clone(), editor.clone());
            size.connect_value_changed(move |size| {
                if let Some(editor) = of().filter(|_| !setting.get()) {
                    resize(&editor, size.value());
                }
            });
            size
        };
        let size = slider(PICTURE_SIZES, TextEditor::scale_masked_picture);
        let sizes = (0.0, f64::from(desk_model::ImagePlace::MOST));
        let scale = slider(sizes, TextEditor::scale_gallery_image);
        let reset = |action: &str| {
            gtk::Button::builder()
                .label(tr("_Reset"))
                .use_underline(true)
                .valign(gtk::Align::Center)
                .action_name(action)
                .build()
        };
        let (unmask, restore) = (reset("win.unmask"), reset("win.restore-colors"));
        bar.append(&hint);
        bar.append(&held);
        bar.append(&size);
        bar.append(&scale);
        bar.append(&unmask);
        bar.append(&restore);
        bar.append(&done);
        overlay.add_overlay(&bar);
        let (placed, document) = (bar.clone(), view.clone());
        overlay.connect_get_child_position(move |overlay, child| {
            (child == &placed).then(|| place(overlay, child, &document))
        });
        for side in [view.widget().hadjustment(), view.widget().vadjustment()] {
            // The overlay places the bar: asking the bar alone would give it
            // the place it has.
            let overlay = overlay.downgrade();
            side.connect_value_changed(move |_| {
                if let Some(overlay) = overlay.upgrade() {
                    overlay.queue_allocate();
                }
            });
        }
        Self {
            bar,
            hint,
            held,
            size,
            scale,
            unmask,
            restore,
            updating,
        }
    }

    /// Shows the bar of a mode, or hides it.
    pub fn show(&self, mode: Option<Mode>) {
        self.bar.set_visible(mode.is_some());
        let Some(mode) = mode else { return };
        let hint = match mode {
            Mode::Pen(false) => tr("Click to draw straight lines. Drag to draw curves."),
            Mode::Pen(true) => {
                tr("Click the first point to close the shape. Press Return to leave it open.")
            }
            Mode::Points => {
                tr("Double-click a point to change its line. Drag a small point to add one.")
            }
            Mode::Alpha => tr("Click a color, and drag to take out more or less"),
            Mode::Mask(..) | Mode::Gallery(..) => String::new(),
        };
        self.hint.set_label(&hint);
        self.hint.set_visible(!hint.is_empty());
        self.restore.set_visible(mode == Mode::Alpha);
        let masking = matches!(mode, Mode::Mask(..));
        self.held.set_visible(masking);
        self.size.set_visible(masking);
        self.unmask.set_visible(masking);
        self.scale.set_visible(matches!(mode, Mode::Gallery(..)));
        self.updating.set(true);
        match mode {
            Mode::Mask(picture, size) => {
                let held = if picture { "image" } else { "mask" };
                self.held.set_active_name(Some(held));
                show_size(&self.size, size);
            }
            Mode::Gallery(scale, least) => {
                self.scale.adjustment().set_lower(least);
                show_size(&self.scale, scale);
            }
            Mode::Pen(_) | Mode::Points | Mode::Alpha => {}
        }
        self.updating.set(false);
        // The object may have moved or changed its size.
        if let Some(overlay) = self.bar.parent() {
            overlay.queue_allocate();
        }
    }
}

/// Shows a size, in percent, on a slider of the bar.
fn show_size(slider: &gtk::Scale, size: f64) {
    // A size past an end of the slider leaves it at the end.
    let at = size.clamp(slider.adjustment().lower(), slider.adjustment().upper());
    if (slider.value() - at).abs() > 0.01 {
        slider.set_value(at);
    }
    let percent = format!("{size:.0}\u{a0}%");
    slider.update_property(&[gtk::accessible::Property::ValueText(&percent)]);
}

/// The middle of the foot of what is selected, in the overlay.
fn foot(overlay: &gtk::Overlay, view: &DocumentView) -> Option<(i32, i32)> {
    let (page, (x0, y0, x1, y1)) = view.selection_bounds()?;
    let corner = |x, y| {
        let (x, y) = view.to_area(page, x, y)?;
        let at = gtk::graphene::Point::new(x as f32, y as f32);
        view.area().compute_point(overlay, &at)
    };
    let (a, b) = (corner(x0, y0)?, corner(x1, y1)?);
    let middle = f32::midpoint(a.x(), b.x()) as i32;
    Some((middle, a.y().max(b.y()) as i32))
}

/// Where the bar goes: under what is selected, or at the foot of the
/// document with nothing selected.
fn place(overlay: &gtk::Overlay, bar: &gtk::Widget, view: &DocumentView) -> gdk::Rectangle {
    let at = foot(overlay, view).unwrap_or((overlay.width() / 2, overlay.height()));
    let room = (overlay.width() - 2 * SIDE).max(bar.measure(gtk::Orientation::Horizontal, -1).0);
    let width = bar.measure(gtk::Orientation::Horizontal, -1).1.min(room);
    let height = bar.measure(gtk::Orientation::Vertical, width).1;
    let (x, y) = under(at, (width, height), (overlay.width(), overlay.height()));
    gdk::Rectangle::new(x, y, width, height)
}

/// The corner of a bar under the foot of an object, inside the document.
fn under(
    (middle, bottom): (i32, i32),
    (w, h): (i32, i32),
    (width, height): (i32, i32),
) -> (i32, i32) {
    let x = (middle - w / 2).min(width - w - SIDE).max(SIDE);
    let y = (bottom + UNDER).min(height - h - FOOT).max(SIDE);
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w114_t161_s102_the_bar_stays_under_the_object_and_in_sight() {
        let area = (800, 600);
        assert_eq!(under((400, 200), (300, 40), area), (250, 214));
        // Near a side, and with the object past the foot or the top.
        assert_eq!(under((50, 200), (300, 40), area), (12, 214));
        assert_eq!(under((790, 200), (300, 40), area), (488, 214));
        assert_eq!(under((400, 900), (300, 40), area), (250, 500));
        assert_eq!(under((400, -90), (300, 40), area), (250, 12));
    }
}
