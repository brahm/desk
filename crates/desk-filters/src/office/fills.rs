// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The colors and the gradients of the charts and of the letters in the files of
//! Office.

use desk_model::{Fill, Gradient, GradientStop, Rgba};
use desk_ooxml::chart as c;

use super::units::rgb;

/// How many degrees a unit of an angle of DrawingML has in one degree.
pub(crate) const DEGREE: i64 = 60_000;

/// A color, of an opacity in percent.
pub(crate) fn paint(color: Rgba, opacity: f64) -> c::Paint {
    let opacity = f64::from(color.a) / 255.0 * opacity / 100.0;
    let opacity = opacity.clamp(0.0, 1.0) * f64::from(c::OPAQUE);
    (rgb(color), opacity.round() as u32)
}

/// A color of Office with its opacity.
pub(crate) fn color((color, opacity): c::Paint) -> Rgba {
    let alpha = f64::from(opacity.min(c::OPAQUE)) / f64::from(c::OPAQUE) * 255.0;
    Rgba {
        a: alpha.round() as u8,
        ..Rgba::rgb(color.0, color.1, color.2)
    }
}

/// A gradient, of an opacity in percent; none for any other fill.
pub(crate) fn gradient(fill: &Fill, opacity: f64) -> Option<c::Fill> {
    // Angles go clockwise in Office, and counterclockwise in Desk.
    let line = |angle: i32| c::GradientWay::Line((36_000 - i64::from(angle)) * DEGREE / 100);
    Some(match fill {
        Fill::Gradient { from, to, angle } => c::Fill::Gradient {
            stops: vec![(0, paint(*from, opacity)), (c::OPAQUE, paint(*to, opacity))],
            way: line(*angle),
        },
        Fill::Advanced(gradient) => {
            let stop = |stop: &GradientStop| (u32::from(stop.at) * 100, paint(stop.color, opacity));
            c::Fill::Gradient {
                stops: gradient.stops.iter().map(stop).collect(),
                way: match gradient.center {
                    Some((x, y)) => c::GradientWay::Point(u32::from(x) * 100, u32::from(y) * 100),
                    None => line(gradient.angle),
                },
            }
        }
        _ => return None,
    })
}

/// The fill of a gradient of Office.
pub(crate) fn read_gradient(stops: &[(u32, c::Paint)], way: c::GradientWay) -> Fill {
    let turned = |angle: i64| (36_000 - angle * 100 / DEGREE).rem_euclid(36_000) as i32;
    let part = |share: u32| (share / 100).min(1000) as u16;
    if let ([(0, from), (c::OPAQUE, to)], c::GradientWay::Line(angle)) = (stops, way) {
        return Fill::Gradient {
            from: color(*from),
            to: color(*to),
            angle: turned(angle),
        };
    }
    let (angle, center) = match way {
        c::GradientWay::Line(angle) => (turned(angle), None),
        c::GradientWay::Point(x, y) => (0, Some((part(x), part(y)))),
    };
    let stop = |(at, own): &(u32, c::Paint)| GradientStop::new(part(*at), color(*own));
    Fill::Advanced(Gradient {
        stops: stops.iter().map(stop).collect(),
        angle,
        center,
    })
}
