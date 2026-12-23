// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The bar under an object while something in it is edited over the page:
//! what the pointer does there, and Done, as the mockups draw it (W114).
//! It follows the object as the document scrolls and stays in sight.

use adw::prelude::*;
use gtk::gdk;

use crate::i18n::tr;
use crate::view::DocumentView;

/// The space between the object and the bar, between the bar and the
/// sides, and under it, where the controls over the document are.
const UNDER: i32 = 14;
const SIDE: i32 = 12;
const FOOT: i32 = 60;

pub struct ObjectBar {
    bar: gtk::Box,
    hint: gtk::Label,
    done: gtk::Button,
}

impl ObjectBar {
    /// The bar, over the document of `view` in `overlay`.
    pub fn new(overlay: &gtk::Overlay, view: &DocumentView) -> Self {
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
            .css_classes(["suggested-action"])
            .build();
        bar.append(&hint);
        bar.append(&done);
        overlay.add_overlay(&bar);
        let (placed, document) = (bar.clone(), view.clone());
        overlay.connect_get_child_position(move |overlay, child| {
            (child == &placed)
                .then(|| place(overlay, child, &document))
                .flatten()
        });
        for side in [view.widget().hadjustment(), view.widget().vadjustment()] {
            let moved = bar.downgrade();
            side.connect_value_changed(move |_| {
                if let Some(bar) = moved.upgrade() {
                    bar.queue_allocate();
                }
            });
        }
        Self { bar, hint, done }
    }

    /// Shows the bar with a hint, and the action of its Done, or hides it.
    pub fn show(&self, content: Option<(&str, &str)>) {
        if let Some((hint, done)) = content {
            self.hint.set_label(hint);
            self.done.set_action_name(Some(done));
            // The object may have moved or changed its size.
            self.bar.queue_allocate();
        }
        self.bar.set_visible(content.is_some());
    }
}

/// Where the bar goes: under the middle of what is selected.
fn place(overlay: &gtk::Overlay, bar: &gtk::Widget, view: &DocumentView) -> Option<gdk::Rectangle> {
    let (page, (x0, y0, x1, y1)) = view.selection_bounds()?;
    let corner = |x, y| {
        let (x, y) = view.to_area(page, x, y)?;
        let at = gtk::graphene::Point::new(x as f32, y as f32);
        view.area().compute_point(overlay, &at)
    };
    let (a, b) = (corner(x0, y0)?, corner(x1, y1)?);
    let middle = f32::midpoint(a.x(), b.x()) as i32;
    let bottom = a.y().max(b.y()) as i32;
    let room = (overlay.width() - 2 * SIDE).max(bar.measure(gtk::Orientation::Horizontal, -1).0);
    let width = bar.measure(gtk::Orientation::Horizontal, -1).1.min(room);
    let height = bar.measure(gtk::Orientation::Vertical, width).1;
    let (x, y) = under(
        (middle, bottom),
        (width, height),
        (overlay.width(), overlay.height()),
    );
    Some(gdk::Rectangle::new(x, y, width, height))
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
