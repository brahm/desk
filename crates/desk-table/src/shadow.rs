// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The shadow that a text or a part of a chart casts.

use serde::{Deserialize, Serialize};

use crate::cell::Rgba;
use crate::units::Length;

/// The shadow of a text (FMT-03) and of the parts of a chart (T131).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Shadow {
    /// The direction the shadow falls in, in degrees counterclockwise
    /// from the right, as Pages measures it: 315 falls down and right.
    pub angle: i32,
    /// How far the shadow falls from what casts it.
    pub offset: Length,
    /// The radius of the blur.
    pub blur: Length,
    /// The opacity, in percent.
    pub opacity: u8,
    /// The color.
    pub color: Rgba,
}

impl Shadow {
    /// How far the shadow moves right and down, in points.
    pub fn displacement(&self) -> (f64, f64) {
        let angle = f64::from(self.angle).to_radians();
        let offset = self.offset.to_pt();
        (offset * angle.cos(), -offset * angle.sin())
    }
}

impl Default for Shadow {
    /// The shadow that the Fonts window turns on in Pages.
    fn default() -> Self {
        Self {
            angle: 315,
            offset: Length::from_points(4),
            blur: Length::from_points(4),
            opacity: 75,
            color: Rgba::BLACK,
        }
    }
}
