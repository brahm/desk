// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The pointer of the document area, which shows what a press under it
//! does. GTK names all of them but the one that turns an object, which is
//! drawn here (B-112).

use std::f64::consts::PI;

use gtk::prelude::*;
use gtk::{cairo, gdk, glib};

/// The name of the pointer that turns an object, among those of GTK.
pub(super) const TURN: &str = "desk-turn";

/// The size it is drawn at when the scale is one, and its half.
const SIZE: f64 = 24.0;
const HALF: f64 = SIZE / 2.0;

thread_local! {
    static TURNING: Option<gdk::Cursor> = gdk::Cursor::from_callback(
        |_, size, scale, width, height, hot_x, hot_y| {
            let size = if size > 0 { size } else { SIZE as i32 };
            (*width, *height, *hot_x, *hot_y) = (size, size, size / 2, size / 2);
            let pixels = (f64::from(size) * scale).ceil() as i32;
            turning(pixels).unwrap_or_else(|_| {
                // No room for a picture: a point that shows nothing.
                let empty = glib::Bytes::from_static(&[0; 4]);
                gdk::MemoryTexture::new(1, 1, gdk::MemoryFormat::R8g8b8a8, &empty, 4).upcast()
            })
        },
        gdk::Cursor::from_name("grab", None).as_ref(),
    );
}

/// Shows a pointer of GTK, or `TURN`, over a widget.
pub(super) fn show(area: &impl IsA<gtk::Widget>, name: &str) {
    let area = area.as_ref();
    if name == TURN {
        TURNING.with(|cursor| {
            if area.cursor() != *cursor {
                area.set_cursor(cursor.as_ref());
            }
        });
    } else if area.cursor().and_then(|c| c.name()).as_deref() != Some(name) {
        area.set_cursor_from_name(Some(name));
    }
}

/// An arrow with two ends bent over the top, black with a white edge as
/// the pointers of Adwaita are, `pixels` wide.
fn turning(pixels: i32) -> Result<gdk::Texture, cairo::Error> {
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, pixels, pixels)?;
    let cr = cairo::Context::new(&surface)?;
    let scale = f64::from(pixels) / SIZE;
    cr.scale(scale, scale);
    let radius = 7.0;
    let (from, to) = (PI * 1.05, PI * 1.95);
    cr.set_line_join(cairo::LineJoin::Round);
    for (color, edge) in [(1.0, 2.0), (0.0, 0.0)] {
        cr.set_source_rgb(color, color, color);
        cr.arc(HALF, HALF + 2.0, radius, from, to);
        cr.set_line_width(2.0 + edge);
        cr.stroke()?;
        for (angle, way) in [(from, -1.0), (to, 1.0)] {
            cr.save()?;
            cr.translate(
                HALF + radius * angle.cos(),
                HALF + 2.0 + radius * angle.sin(),
            );
            cr.rotate(angle + way * PI / 2.0);
            cr.move_to(4.5, 0.0);
            cr.line_to(-1.0, -4.0);
            cr.line_to(-1.0, 4.0);
            cr.close_path();
            cr.set_line_width(edge);
            if edge > 0.0 {
                cr.stroke_preserve()?;
            }
            cr.fill()?;
            cr.restore()?;
        }
    }
    drop(cr);
    let stride = surface.stride() as usize;
    let data = surface
        .data()
        .map_err(|_| cairo::Error::SurfaceFinished)?
        .to_vec();
    let bytes = glib::Bytes::from_owned(data);
    let format = gdk::MemoryFormat::B8g8r8a8Premultiplied;
    Ok(gdk::MemoryTexture::new(pixels, pixels, format, &bytes, stride).upcast())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b112_the_pointer_that_turns_is_drawn_at_the_scale_of_the_screen() {
        crate::with_gtk(|| {
            for pixels in [24, 48] {
                let texture = turning(pixels).unwrap();
                assert_eq!((texture.width(), texture.height()), (pixels, pixels));
                let stride = pixels as usize * 4;
                let mut data = vec![0; stride * pixels as usize];
                texture.download(&mut data, stride);
                let alpha = |x: i32, y: i32| data[y as usize * stride + x as usize * 4 + 3];
                // The top of the arc is drawn, and what it turns shows.
                assert_eq!(alpha(pixels / 2, pixels * 7 / 24), 255);
                assert_eq!(alpha(pixels / 2, pixels * 14 / 24), 0);
            }
            let label = gtk::Label::new(None);
            show(&label, TURN);
            let turn = label.cursor().unwrap();
            assert!(turn.name().is_none());
            show(&label, "move");
            assert_eq!(label.cursor().unwrap().name().as_deref(), Some("move"));
        });
    }
}
