// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The colors of DrawingML, as the shapes and text boxes of Word give
//! them (W170): a color of its own (`a:srgbClr`), a color of the theme
//! of the document (`a:schemeClr`) or of the system (`a:sysClr`), each
//! made lighter or darker by the changes inside it.

use std::collections::HashMap;

use crate::chart::{Fill, GradientWay, OPAQUE, Paint};
use crate::tree::Element;
use crate::wml::Rgb;
use crate::xml::Xml;

/// The most stops of a gradient.
const MAX_STOPS: usize = 100;

/// The most stops that Word lets a gradient of letters have.
const MAX_WORD_STOPS: usize = 10;

/// The colors of a theme, by their names in `a:clrScheme`.
#[derive(Clone, Debug, Default)]
pub(crate) struct Theme {
    colors: HashMap<String, Rgb>,
    /// The widths of the lines of the theme, in EMU, that a style names
    /// from 1.
    lines: Vec<i64>,
}

/// The widths of the lines of the theme of Office, in EMU.
const OFFICE_LINES: [i64; 3] = [6_350, 12_700, 19_050];

/// The colors of the theme of Office that Word 2013 to 2021 gives a new
/// document, for a document without a theme of its own.
const OFFICE: &[(&str, Rgb)] = &[
    ("dk1", Rgb(0x00, 0x00, 0x00)),
    ("lt1", Rgb(0xFF, 0xFF, 0xFF)),
    ("dk2", Rgb(0x44, 0x54, 0x6A)),
    ("lt2", Rgb(0xE7, 0xE6, 0xE6)),
    ("accent1", Rgb(0x44, 0x72, 0xC4)),
    ("accent2", Rgb(0xED, 0x7D, 0x31)),
    ("accent3", Rgb(0xA5, 0xA5, 0xA5)),
    ("accent4", Rgb(0xFF, 0xC0, 0x00)),
    ("accent5", Rgb(0x5B, 0x9B, 0xD5)),
    ("accent6", Rgb(0x70, 0xAD, 0x47)),
    ("hlink", Rgb(0x05, 0x63, 0xC1)),
    ("folHlink", Rgb(0x95, 0x4F, 0x72)),
];

impl Theme {
    /// The theme of a `theme1.xml`, over the colors of Office.
    pub(crate) fn of(root: Option<&Element>) -> Self {
        let mut colors: HashMap<String, Rgb> =
            OFFICE.iter().map(|(n, c)| ((*n).to_owned(), *c)).collect();
        let scheme = root
            .and_then(|t| t.child("a:themeElements"))
            .and_then(|e| e.child("a:clrScheme"));
        for entry in scheme.into_iter().flat_map(Element::elements) {
            let Some(name) = entry.name.strip_prefix("a:") else {
                continue;
            };
            if let Some(color) = entry.elements().find_map(plain) {
                colors.insert(name.to_owned(), color);
            }
        }
        let lines: Vec<i64> = root
            .and_then(|t| t.child("a:themeElements"))
            .and_then(|e| e.child("a:fmtScheme"))
            .and_then(|f| f.child("a:lnStyleLst"))
            .into_iter()
            .flat_map(|l| l.children_named("a:ln"))
            .map(|ln| {
                ln.attr("w")
                    .and_then(|w| w.trim().parse::<i64>().ok())
                    .unwrap_or(9_525)
                    .clamp(0, 1 << 30)
            })
            .take(16)
            .collect();
        Self {
            colors,
            lines: if lines.is_empty() {
                OFFICE_LINES.to_vec()
            } else {
                lines
            },
        }
    }

    /// The colors of the series of a chart, in order.
    pub(crate) fn accents(&self) -> Vec<Rgb> {
        let color = |n| self.colors.get(&*format!("accent{n}")).copied();
        (1..=6).filter_map(color).collect()
    }

    /// The width of the line that a style names by its place from 1.
    pub(crate) fn line_width(&self, index: usize) -> i64 {
        let at = index.max(1) - 1;
        self.lines
            .get(at)
            .or(self.lines.last())
            .or(OFFICE_LINES.get(at))
            .copied()
            .unwrap_or(12_700)
    }

    /// The color that an element holding one names, as `a:solidFill`.
    pub(crate) fn color_in(&self, e: &Element) -> Option<Rgb> {
        e.elements().find_map(|c| self.color(c))
    }

    /// The color that fills a shape, a line or letters, by the fill among the
    /// children of `e`: none inside for no fill or a picture, the first color
    /// of a gradient, and none at all when no child says it.
    pub(crate) fn fill_in(&self, e: &Element) -> Option<Option<Rgb>> {
        e.elements().find_map(|f| {
            Some(match f.name.as_str() {
                "a:solidFill" => self.color_in(f),
                "a:gradFill" => f
                    .child("a:gsLst")
                    .and_then(|stops| stops.child("a:gs"))
                    .and_then(|stop| self.color_in(stop)),
                "a:noFill" | "a:blipFill" | "a:pattFill" | "a:grpFill" => None,
                _ => return None,
            })
        })
    }

    /// A color element with how opaque it is.
    pub(crate) fn paint(&self, e: &Element) -> Option<Paint> {
        let alpha = e.child("a:alpha").and_then(|alpha| share(alpha, "val"));
        Some((self.color(e)?, alpha.unwrap_or(OPAQUE).min(OPAQUE)))
    }

    /// The fill among the children of an element, with all the colors of a
    /// gradient: none when no child says it, and for a picture.
    pub(crate) fn paint_in(&self, e: &Element) -> Option<Fill> {
        let first = |e: &Element| e.elements().find_map(|color| self.paint(color));
        e.elements().find_map(|fill| match fill.name.as_str() {
            "a:noFill" => Some(Fill::None),
            "a:solidFill" => first(fill).map(Fill::Solid),
            // The color behind a pattern is lost.
            "a:pattFill" => first(fill.child("a:fgClr")?).map(Fill::Solid),
            "a:gradFill" => {
                let stops = fill.child("a:gsLst")?.children_named("a:gs");
                let place = |stop| share(stop, "pos").unwrap_or(0).min(OPAQUE);
                let mut stops: Vec<_> = stops
                    .take(MAX_STOPS)
                    .filter_map(|stop| Some((place(stop), first(stop)?)))
                    .collect();
                stops.sort_by_key(|(at, _)| *at);
                match &stops[..] {
                    [] => None,
                    [(_, color)] => Some(Fill::Solid(*color)),
                    _ => Some(Fill::Gradient {
                        stops,
                        way: way(fill),
                    }),
                }
            }
            _ => None,
        })
    }

    /// A color element, with the changes inside it.
    pub(crate) fn color(&self, e: &Element) -> Option<Rgb> {
        let base = match e.name.as_str() {
            "a:schemeClr" => {
                let name = match e.attr("val")? {
                    "tx1" => "dk1",
                    "bg1" => "lt1",
                    "tx2" => "dk2",
                    "bg2" => "lt2",
                    other => other,
                };
                *self.colors.get(name)?
            }
            _ => plain(e)?,
        };
        Some(changed(base, e))
    }
}

/// A color of its own, of the system, or one of the preset ones that
/// Word writes.
fn plain(e: &Element) -> Option<Rgb> {
    match e.name.as_str() {
        "a:srgbClr" => hex(e.attr("val")?),
        "a:sysClr" => e.attr("lastClr").and_then(hex).or(match e.attr("val")? {
            "window" => Some(Rgb(0xFF, 0xFF, 0xFF)),
            "windowText" => Some(Rgb(0, 0, 0)),
            _ => None,
        }),
        "a:prstClr" => match e.attr("val")? {
            "black" => Some(Rgb(0, 0, 0)),
            "white" => Some(Rgb(0xFF, 0xFF, 0xFF)),
            "red" => Some(Rgb(0xFF, 0, 0)),
            "green" => Some(Rgb(0, 0x80, 0)),
            "blue" => Some(Rgb(0, 0, 0xFF)),
            "yellow" => Some(Rgb(0xFF, 0xFF, 0)),
            "gray" => Some(Rgb(0x80, 0x80, 0x80)),
            _ => None,
        },
        _ => None,
    }
}

fn hex(value: &str) -> Option<Rgb> {
    if value.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(value, 16).ok()?;
    Some(Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

/// A color made lighter or darker by the changes inside its element, in
/// thousandths of a percent: `a:shade` and `a:tint` toward black and
/// white in linear light, as Office makes them, and `a:lumMod` and
/// `a:lumOff` on its lightness.
fn changed(color: Rgb, e: &Element) -> Rgb {
    let mut rgb = [color.0, color.1, color.2].map(|c| f64::from(c) / 255.0);
    for change in e.elements() {
        let Some(value) = change
            .attr("val")
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
        else {
            continue;
        };
        let v = (value / 100_000.0).clamp(-10.0, 10.0);
        let linear = |c: f64| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let gamma = |c: f64| {
            if c <= 0.003_130_8 {
                c * 12.92
            } else {
                1.055 * c.powf(1.0 / 2.4) - 0.055
            }
        };
        match change.name.as_str() {
            "a:shade" => rgb = rgb.map(|c| gamma(linear(c) * v.clamp(0.0, 1.0))),
            "a:tint" => {
                rgb = rgb.map(|c| gamma(1.0 - (1.0 - linear(c)) * v.clamp(0.0, 1.0)));
            }
            "a:lumMod" | "a:lumOff" => {
                let (h, s, l) = hsl(rgb);
                let l = if change.name == "a:lumMod" {
                    l * v
                } else {
                    l + v
                };
                rgb = from_hsl(h, s, l.clamp(0.0, 1.0));
            }
            _ => {}
        }
    }
    let [r, g, b] = rgb.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
    Rgb(r, g, b)
}

fn hsl([r, g, b]: [f64; 3]) -> (f64, f64, f64) {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    if (max - min).abs() < f64::EPSILON {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

fn from_hsl(h: f64, s: f64, l: f64) -> [f64; 3] {
    if s == 0.0 {
        return [l; 3];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let channel = |t: f64| {
        let t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    [channel(h + 1.0 / 3.0), channel(h), channel(h - 1.0 / 3.0)]
}

/// The way that the colors of a gradient go.
fn way(gradient: &Element) -> GradientWay {
    let Some(path) = gradient.child("a:path") else {
        let line = gradient.child("a:lin");
        let angle = line.and_then(|line| attribute(line, "ang")).unwrap_or(0);
        return GradientWay::Line(angle.rem_euclid(21_600_000));
    };
    let to = path.child("a:fillToRect");
    // A side that is not said is at the edge.
    let side = |name| to.map_or(OPAQUE / 2, |to| share(to, name).unwrap_or(0).min(OPAQUE));
    GradientWay::Point(side("l"), side("t"))
}

/// Writes a color, with the names of DrawingML or, for letters, with those of
/// Word.
pub(crate) fn write_color(x: &mut Xml, (color, opacity): Paint, of_letters: bool) {
    let (name, alpha, val) = match of_letters {
        true => ("w14:srgbClr", "w14:alpha", "w14:val"),
        false => ("a:srgbClr", "a:alpha", "val"),
    };
    let hex = color.hex();
    if opacity >= OPAQUE {
        return x.empty(name, &[(val, &hex)]);
    }
    // Word says how clear a color of letters is.
    let share = if of_letters {
        OPAQUE - opacity
    } else {
        opacity
    };
    x.open(name, &[(val, &hex)]);
    x.empty(alpha, &[(val, &share.to_string())]);
    x.close(name);
}

/// Writes a fill that is not a picture, with the names of DrawingML or, for
/// letters, with those of Word.
pub(crate) fn write_fill(x: &mut Xml, fill: &Fill, of_letters: bool) {
    let tag = |name: &str| format!("{}{name}", if of_letters { "w14:" } else { "a:" });
    let key = |name: &str| format!("{}{name}", if of_letters { "w14:" } else { "" });
    let solid = |x: &mut Xml, paint| {
        x.open(&tag("solidFill"), &[]);
        write_color(x, paint, of_letters);
        x.close(&tag("solidFill"));
    };
    let (stops, way) = match fill {
        Fill::None | Fill::Picture { .. } => return x.empty(&tag("noFill"), &[]),
        Fill::Solid(paint) => return solid(x, *paint),
        Fill::Gradient { stops, way } => match &stops[..] {
            [] => return x.empty(&tag("noFill"), &[]),
            [(_, paint)] => return solid(x, *paint),
            _ => (stops, way),
        },
    };
    let turned = [("rotWithShape", "1")];
    x.open(&tag("gradFill"), if of_letters { &[] } else { &turned });
    x.open(&tag("gsLst"), &[]);
    let last = stops.len() - 1;
    let most = if of_letters {
        MAX_WORD_STOPS
    } else {
        MAX_STOPS
    };
    let written = stops.len().min(most);
    // Both ends stay, and those between them that are left stand evenly.
    for n in 0..written {
        let Some((at, paint)) = stops.get(n * last / (written - 1)) else {
            continue;
        };
        let at = (*at).min(OPAQUE).to_string();
        x.open(&tag("gs"), &[(&key("pos"), &at)]);
        write_color(x, *paint, of_letters);
        x.close(&tag("gs"));
    }
    x.close(&tag("gsLst"));
    match way {
        GradientWay::Line(angle) => {
            let angle = angle.rem_euclid(21_600_000).to_string();
            let attributes = [(&*key("ang"), &*angle), (&*key("scaled"), "0")];
            x.empty(&tag("lin"), &attributes);
        }
        GradientWay::Point(left, top) => {
            let (left, top) = ((*left).min(OPAQUE), (*top).min(OPAQUE));
            let sides = [
                ("l", left),
                ("t", top),
                ("r", OPAQUE - left),
                ("b", OPAQUE - top),
            ];
            let sides = sides.map(|(name, side)| (key(name), side.to_string()));
            let sides: Vec<_> = sides.iter().map(|(k, v)| (&**k, &**v)).collect();
            x.open(&tag("path"), &[(&key("path"), "circle")]);
            x.empty(&tag("fillToRect"), &sides);
            x.close(&tag("path"));
        }
    }
    x.close(&tag("gradFill"));
}

/// A number that is one, without the sign of a percentage of the Strict form.
pub(crate) fn finite(value: &str) -> Option<f64> {
    let value = value.trim();
    // Those of the Strict form are percentages, as `50%`.
    let value = value.strip_suffix('%').unwrap_or(value);
    value.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// A measure, within those the format allows, so that it can be counted
/// with.
pub(crate) fn attribute(e: &Element, name: &str) -> Option<i64> {
    (e.attr(name).and_then(finite)).map(|value| value.clamp(-3e13, 3e13) as i64)
}

/// A share of an attribute, in thousandths of a percent.
pub(crate) fn share(e: &Element, name: &str) -> Option<u32> {
    let value = e.attr(name)?;
    let of_strict = if value.ends_with('%') { 1000.0 } else { 1.0 };
    finite(value).map(|value| (value * of_strict).round() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::parse;

    fn color(xml: &str) -> Option<Rgb> {
        let e = parse(&format!(
            r#"<a:solidFill xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{xml}</a:solidFill>"#
        ))
        .unwrap();
        Theme::of(None).color_in(&e)
    }

    #[test]
    fn w170_colors_of_the_theme_and_their_changes() {
        assert_eq!(
            color(r#"<a:srgbClr val="1F2E3D"/>"#),
            Some(Rgb(0x1F, 0x2E, 0x3D))
        );
        assert_eq!(
            color(r#"<a:schemeClr val="accent1"/>"#),
            Some(Rgb(0x44, 0x72, 0xC4))
        );
        // The outline of a new shape of Word: the accent made darker.
        assert_eq!(
            color(r#"<a:schemeClr val="accent1"><a:shade val="50000"/></a:schemeClr>"#),
            Some(Rgb(0x2F, 0x52, 0x8F))
        );
        assert_eq!(
            color(r#"<a:schemeClr val="bg1"><a:lumMod val="85000"/></a:schemeClr>"#),
            Some(Rgb(0xD9, 0xD9, 0xD9))
        );
        assert_eq!(
            color(r#"<a:sysClr val="window" lastClr="FFFFFF"/>"#),
            Some(Rgb(0xFF, 0xFF, 0xFF))
        );
        assert_eq!(
            color(
                r#"<a:schemeClr val="bg1"><a:lumMod val="50000"/><a:lumOff val="-10000"/></a:schemeClr>"#
            ),
            Some(Rgb(0x66, 0x66, 0x66))
        );
        assert_eq!(color(r#"<a:schemeClr val="nothing"/>"#), None);
        assert_eq!(Theme::of(None).line_width(2), 12_700);
        assert_eq!(Theme::of(None).line_width(9), 19_050);
    }
}
