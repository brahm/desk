// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The buttons that choose lines around and between paragraphs and cells: a
//! small square with its own lines thick.

use adw::prelude::*;

use crate::formatting::labelled;

/// A line of the square, across or down it: the first, the one in the
/// middle or the last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// From left to right.
    Across(u8),
    /// From top to bottom.
    Down(u8),
}

/// A button named `name`, with the thick lines that it chooses. The square of
/// cells has the lines between them too.
pub fn line_button(name: &str, lines: &'static [Line], cells: bool) -> gtk::ToggleButton {
    const SIDE: i32 = 18;
    let picture = gtk::DrawingArea::builder()
        .content_width(SIDE)
        .content_height(SIDE)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    picture.set_draw_func(move |area, cr, width, height| {
        let (first, last) = (3.5, f64::from(width.min(height)) - 3.5);
        let color = area.color();
        let draw = |lines: &[Line], width: f64, alpha: f32| {
            cr.set_source_rgba(
                f64::from(color.red()),
                f64::from(color.green()),
                f64::from(color.blue()),
                f64::from(color.alpha() * alpha),
            );
            cr.set_line_width(width);
            cr.set_line_cap(gtk::cairo::LineCap::Square);
            for line in lines {
                let at = |place: u8| first + f64::from(place) * (last - first) / 2.0;
                match *line {
                    Line::Across(place) => {
                        cr.move_to(first, at(place));
                        cr.line_to(last, at(place));
                    }
                    Line::Down(place) => {
                        cr.move_to(at(place), first);
                        cr.line_to(at(place), last);
                    }
                }
            }
            // A context that failed draws nothing more.
            let _ = cr.stroke();
        };
        draw(&AROUND, 1.0, 0.4);
        if cells {
            draw(&INSIDE, 1.0, 0.4);
        }
        draw(lines, 2.4, 1.0);
    });
    let button = gtk::ToggleButton::builder()
        .child(&picture)
        .tooltip_text(name)
        .valign(gtk::Align::Center)
        .build();
    labelled(&button, name);
    button
}

/// The four sides of the square.
pub const AROUND: [Line; 4] = [
    Line::Across(0),
    Line::Across(2),
    Line::Down(0),
    Line::Down(2),
];

/// The two lines between the cells of the square.
pub const INSIDE: [Line; 2] = [Line::Across(1), Line::Down(1)];
