// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The fills of a shape or of a text as the display list paints them: colors,
//! gradients and pictures (OBJ-13).

use desk_layout::PlacedLine;
use desk_model::{Fill, Gradient, ImageFill, Picture, Rgba};

use crate::display::Paint;

/// How a gradient fills a frame (OBJ-09, OBJ-41).
fn gradient_paint(gradient: &Gradient, frame: (f32, f32, f32, f32)) -> Paint {
    let (x, y, w, h) = frame;
    let stops = gradient
        .color_stops()
        .into_iter()
        .map(|(at, color)| (at as f32, color))
        .collect();
    if let Some((cx, cy)) = gradient.center {
        // Out from the point, as far as the farthest corner.
        let cx = x + w * f32::from(cx.min(1000)) / 1000.0;
        let cy = y + h * f32::from(cy.min(1000)) / 1000.0;
        let radius = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)]
            .into_iter()
            .map(|(px, py)| (px - cx).hypot(py - cy))
            .fold(0.0_f32, f32::max);
        return Paint::Radial {
            center: (cx, cy),
            radius: radius.max(0.5),
            stops,
        };
    }
    // Across the frame, through its center, as far as its corners reach
    // along the way it goes.
    let a = (gradient.angle as f32 / 100.0).to_radians();
    let (dx, dy) = (a.cos(), -a.sin());
    let half = (w * dx.abs() + h * dy.abs()) / 2.0;
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    Paint::Linear {
        start: (cx - dx * half, cy - dy * half),
        end: (cx + dx * half, cy + dy * half),
        stops,
    }
}

/// What paints a fill over a frame: left, top, width and height.
pub(crate) fn fill_paint(fill: Fill, frame: (f32, f32, f32, f32)) -> Paint {
    match fill {
        Fill::Color(color) => Paint::Color(color),
        Fill::Gradient { from, to, angle } => {
            gradient_paint(&Gradient::linear(from, to, angle), frame)
        }
        Fill::Advanced(gradient) => gradient_paint(&gradient, frame),
        Fill::Image {
            picture,
            mode,
            tint,
        } => match image_paint(picture, mode, frame) {
            Paint::Image {
                picture,
                rect,
                tile,
                ..
            } => Paint::Image {
                picture,
                rect,
                tile,
                tint,
            },
            other => other,
        },
        _ => Paint::Color(Rgba::BLACK),
    }
}

/// The frames that the fills of the runs of a line span: each run with a
/// fill takes the stretch of the line from the first to the last of the
/// runs beside it that share its fill, over the height of the line, so
/// that a gradient goes once across a word whatever its formatting
/// (PXV-04).
pub(crate) fn fill_frames(
    runs: &[desk_text::GlyphRun],
    top: f32,
    bottom: f32,
) -> Vec<Option<(f32, f32, f32, f32)>> {
    let mut frames = vec![None; runs.len()];
    let mut i = 0;
    while i < runs.len() {
        let Some(fill) = &runs[i].fill else {
            i += 1;
            continue;
        };
        let mut j = i + 1;
        while j < runs.len() && runs[j].fill.as_ref() == Some(fill) {
            j += 1;
        }
        let left = runs[i..j].iter().map(|r| r.x).fold(f32::INFINITY, f32::min);
        let right = runs[i..j]
            .iter()
            .map(|r| r.x + r.advance)
            .fold(f32::NEG_INFINITY, f32::max);
        let frame = (left, top, (right - left).max(0.5), (bottom - top).max(0.5));
        for slot in &mut frames[i..j] {
            *slot = Some(frame);
        }
        i = j;
    }
    frames
}

/// A frame of a fill: left, top, width and height.
type FillFrame = (f32, f32, f32, f32);

/// Spreads the frames of fills that go on from one line of a paragraph
/// to the next over all those lines: Pages 15.4 runs one gradient once
/// from the top line to the bottom line of the text that has it, and
/// across the widest of them, whether that text is a word or the lines
/// of a paragraph (PXV-04, W052).
pub(crate) fn spread_fills(lines: &[&PlacedLine], fills: &mut [Vec<Option<FillFrame>>]) {
    // The lines and runs of the fill being followed, and their frame.
    let mut chain: Vec<(usize, usize)> = Vec::new();
    let mut union: Option<FillFrame> = None;
    let close = |chain: &mut Vec<(usize, usize)>,
                 union: &mut Option<FillFrame>,
                 fills: &mut [Vec<Option<FillFrame>>]| {
        if let Some(frame) = union.take()
            && chain
                .iter()
                .map(|&(l, _)| l)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                > 1
        {
            for &(l, r) in chain.iter() {
                fills[l][r] = Some(frame);
            }
        }
        chain.clear();
    };
    for k in 0..lines.len() {
        let runs = &lines[k].line.runs;
        let first = runs.first().and_then(|r| r.fill.as_ref());
        let goes_on = k > 0
            && !chain.is_empty()
            && lines[k - 1].paragraph == lines[k].paragraph
            && lines[k - 1].origin == lines[k].origin
            && lines[k - 1].line.runs.last().and_then(|r| r.fill.as_ref()) == first
            && first.is_some();
        if goes_on {
            // The runs at the start of the line that share the fill.
            let lead = fills[k][0];
            for (r, frame) in fills[k].iter().enumerate() {
                if *frame != lead {
                    break;
                }
                chain.push((k, r));
            }
            if let (Some(u), Some(f)) = (union, lead) {
                let left = u.0.min(f.0);
                let right = (u.0 + u.2).max(f.0 + f.2);
                let bottom = (u.1 + u.3).max(f.1 + f.3);
                union = Some((left, u.1, right - left, bottom - u.1));
            }
        } else {
            close(&mut chain, &mut union, fills);
        }
        // The runs at the end of the line that share the fill go on.
        let ends_filled = runs.last().is_some_and(|r| r.fill.is_some());
        if !ends_filled {
            close(&mut chain, &mut union, fills);
            continue;
        }
        let tail = fills[k][runs.len() - 1];
        if chain.last().is_none_or(|&(l, _)| l != k) {
            // A new chain from the runs at the end of this line.
            close(&mut chain, &mut union, fills);
            union = tail;
            for (r, frame) in fills[k].iter().enumerate().rev() {
                if *frame != tail {
                    break;
                }
                chain.push((k, r));
            }
        } else if fills[k].iter().any(|f| *f != tail) {
            // The fill stops in this line and another one ends it.
            close(&mut chain, &mut union, fills);
            union = tail;
            for (r, frame) in fills[k].iter().enumerate().rev() {
                if *frame != tail {
                    break;
                }
                chain.push((k, r));
            }
        }
    }
    close(&mut chain, &mut union, fills);
}

/// Where a picture that fills a frame lies, as the mode sizes it, a pixel
/// to a point at its own size (OBJ-09).
fn image_paint(picture: Picture, mode: ImageFill, frame: (f32, f32, f32, f32)) -> Paint {
    let (x, y, w, h) = frame;
    let (pw, ph) = (picture.width() as f32, picture.height() as f32);
    let centered =
        |width: f32, height: f32| (x + (w - width) / 2.0, y + (h - height) / 2.0, width, height);
    let (rect, tile) = match mode {
        ImageFill::Stretch => ((x, y, w, h), false),
        ImageFill::ScaleToFill | ImageFill::ScaleToFit => {
            let (sx, sy) = (w / pw, h / ph);
            let scale = if mode == ImageFill::ScaleToFill {
                sx.max(sy)
            } else {
                sx.min(sy)
            };
            (centered(pw * scale, ph * scale), false)
        }
        ImageFill::OriginalSize => (centered(pw, ph), false),
        ImageFill::Tile(percent) => {
            let scale = f32::from(percent.max(1)) / 100.0;
            ((x, y, pw * scale, ph * scale), true)
        }
    };
    Paint::Image {
        picture,
        rect,
        tile,
        tint: None,
    }
}

/// A colour with its opacity taken down to a share of it.
pub(crate) fn faded(color: Rgba, share: f32) -> Rgba {
    Rgba {
        a: (f32::from(color.a) * share).round() as u8,
        ..color
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b124_shapes_ac52_a_picture_repeats_at_the_scale_of_its_fill() {
        let picture = {
            let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 10, 20).unwrap();
            let mut png = Vec::new();
            surface.write_to_png(&mut png).unwrap();
            Picture::from_png(png).unwrap()
        };
        let size = |percent| {
            let fill = Fill::Image {
                picture: picture.clone(),
                mode: ImageFill::Tile(percent),
                tint: None,
            };
            match fill_paint(fill, (5.0, 6.0, 100.0, 40.0)) {
                Paint::Image { rect, tile, .. } => (rect, tile),
                other => panic!("a picture, not {other:?}"),
            }
        };
        assert_eq!(size(100), ((5.0, 6.0, 10.0, 20.0), true));
        assert_eq!(size(250), ((5.0, 6.0, 25.0, 50.0), true));
        assert_eq!(size(50), ((5.0, 6.0, 5.0, 10.0), true));
    }
}
