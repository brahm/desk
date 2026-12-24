// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The values of CSS, written once for the HTML of the clipboard and for
//! EPUB (B-209).

use desk_model::{Length, Rgba};

/// A property set to a color. One that lets what is under it show is
/// written twice: a program that does not know `rgba` takes the first.
pub(crate) fn color(property: &str, color: Rgba) -> String {
    let Rgba { r, g, b, a } = color;
    let mut css = format!("{property}:#{r:02x}{g:02x}{b:02x}");
    if a < 255 {
        let alpha = f64::from(a) / 255.0;
        css.push_str(&format!(";{property}:rgba({r},{g},{b},{alpha:.3})"));
    }
    css
}

/// A length in points, without the zeros at its end.
pub(crate) fn points(length: Length) -> String {
    let text = format!("{:.3}", length.to_pt());
    let text = text.trim_end_matches('0').trim_end_matches('.');
    match text {
        "0" | "-0" => "0".to_owned(),
        _ => format!("{text}pt"),
    }
}

/// The name of a font family, in quotes, without what would end the quotes,
/// the rule or the element it is in.
pub(crate) fn family(name: &str) -> String {
    const ENDS: &[char] = &['\'', '"', '\\', ';', '{', '}', '<', '>', '&'];
    format!("'{}'", name.replace(ENDS, ""))
}
