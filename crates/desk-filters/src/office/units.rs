// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The lengths and the colors of DrawingML.

use desk_model::{Length, Rgba};
use desk_odf as odf;
use desk_ooxml as w;

/// The EMU of a point, the unit of DrawingML.
const EMU: f64 = 12_700.0;

/// A length of DrawingML, in points.
pub(crate) fn length(emu: i64) -> odf::Length {
    odf::Length(emu as f64 / EMU)
}

/// A length in EMU.
pub(crate) fn emu(length: Length) -> i64 {
    (length.to_pt() * EMU).round() as i64
}

/// A color of Office in ODF.
pub(crate) fn color(rgb: w::Rgb) -> odf::Color {
    odf::Color {
        r: rgb.0,
        g: rgb.1,
        b: rgb.2,
    }
}

/// A color of the model in Office, without its opacity.
pub(crate) fn rgb(color: Rgba) -> w::Rgb {
    w::Rgb(color.r, color.g, color.b)
}
