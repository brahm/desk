// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The look of the objects of a document of the current Pages: their
//! graphic styles (type 2025) and the styles of their pictures (type
//! 3016).
//!
//! A graphic style has its name and parent (field 1 → 1: the name, 2,
//! and the parent, 3) and its properties (1 → 11): the fill (1), the
//! line (2), the opacity (3), the shadow (4) and the ends of a line (6
//! its head and 7 its tail). The style of a picture
//! has its name and parent in field 1 and its properties in 11: the line
//! (1), the opacity (2) and the shadow (3). A style without a property
//! takes it from its parent. The field numbers are those that the import
//! filter of LibreOffice reads (D-011).

use super::text::{Reader, color};
use crate::drawables::{ObjectShadow, ShadowKind};
use crate::iwa::proto::Message;
use crate::sf::{Color, Properties, Stroke, StrokePattern, Value};

/// The types of the styles of objects.
pub mod style {
    /// A graphic style: of shapes and text boxes.
    pub const GRAPHIC: u32 = 2025;
    /// The style of a picture.
    pub const MEDIA: u32 = 3016;
}

/// How many parents of a style are followed.
const MAX_PARENTS: usize = 16;

/// Black, the color of a line or shadow that gives none.
const BLACK: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

/// A float of a message, when it is a number.
fn float(message: Message<'_>, number: u32) -> Option<f64> {
    message
        .float(number)
        .map(f64::from)
        .filter(|v| v.is_finite())
}

/// A line (`TSD.StrokeArchive`): its color (1), width (2, 1 point when
/// it says none, as in Pages '09) and pattern (6: of type 1, 0 dashed or
/// 2 none, with how many lengths it has, 3, and the lengths, 4).
pub(super) fn stroke(message: Message<'_>) -> Value {
    let pattern = match message.message(6) {
        Some(p) => match p.uint(1) {
            Some(2) => StrokePattern::Empty,
            Some(0) => StrokePattern::Dashes(
                p.floats(4)
                    .into_iter()
                    // As many as the pattern says it has.
                    .take(p.uint(3).map_or(16, |n| n.min(16) as usize))
                    .map(f64::from)
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .take(16)
                    .collect(),
            ),
            _ => StrokePattern::Solid,
        },
        None => StrokePattern::Solid,
    };
    Value::Stroke(Stroke {
        width: float(message, 2).unwrap_or(1.0).max(0.0),
        color: message.message(1).and_then(color).unwrap_or(BLACK),
        pattern,
    })
}

/// What an end of a line ends in (`TSD.LineEndArchive`): its name (5),
/// as `Filled Arrow`, when it has a path (1); none without a path.
fn line_end(message: Message<'_>) -> Option<Value> {
    message.message(1)?;
    let name = message.string(5).filter(|n| !n.is_empty());
    Some(Value::LineEnd(name.unwrap_or("filled arrow").to_owned()))
}

/// A shadow (`TSD.ShadowArchive`): its color (1), angle (2), distance
/// (3), blur (4, a whole number), opacity (5), whether it shows (6) and its kind (7: 0
/// drop, 1 contact, 2 curved), with the sine of the angle a contact
/// shadow is seen from (9 → 2) and how far a curved one bends (10 → 1),
/// as Pages 15.4 saves them (B-098).
fn shadow(message: Message<'_>) -> Option<ObjectShadow> {
    if message.bool(6) == Some(false) {
        return None;
    }
    let default = ObjectShadow::default();
    let kind = match message.uint(7) {
        Some(1) => ShadowKind::Contact {
            perspective: message
                .message(9)
                .and_then(|m| float(m, 2))
                .map_or(10.0, |s| s.clamp(0.0, 1.0).asin().to_degrees()),
        },
        Some(2) => ShadowKind::Curved {
            curvature: message
                .message(10)
                .and_then(|m| float(m, 1))
                .map_or(-0.12, |c| c.clamp(-1.0, 1.0)),
        },
        _ => ShadowKind::Drop,
    };
    Some(ObjectShadow {
        kind,
        color: message.message(1).and_then(color).unwrap_or(default.color),
        angle: float(message, 2).unwrap_or(default.angle),
        distance: float(message, 3).unwrap_or(default.distance).max(0.0),
        // Pages 15.4 saves the blur as a whole number of points.
        radius: message
            .uint(4)
            .map(|b| b.min(1000) as f64)
            .or_else(|| float(message, 4))
            .unwrap_or(default.radius)
            .max(0.0),
        opacity: float(message, 5).unwrap_or(default.opacity).clamp(0.0, 1.0),
    })
}

impl Reader<'_> {
    /// A fill (`TSD.FillArchive`): a color (1), a gradient (2) or a
    /// picture (3); none when it holds none of them.
    pub(super) fn fill(&self, message: Message<'_>) -> Value {
        if let Some(color) = message.message(1).and_then(color) {
            return Value::Color(color);
        }
        if let Some(gradient) = message.message(2) {
            let mut stops = Vec::new();
            let mut inflections = Vec::new();
            for stop in gradient.messages(2).take(64) {
                let Some(color) = stop.message(1).and_then(color) else {
                    continue;
                };
                stops.push((float(stop, 2).unwrap_or(0.0).clamp(0.0, 1.0), color));
                inflections.push(float(stop, 3).unwrap_or(0.5).clamp(0.0, 1.0));
            }
            if stops.is_empty() {
                return Value::Null;
            }
            return Value::Gradient {
                angle: gradient.message(5).and_then(|a| float(a, 2)).unwrap_or(0.0),
                stops,
                inflections,
                center: (gradient.uint(1) == Some(1)).then_some((0.5, 0.5)),
            };
        }
        if let Some(image) = message.message(3)
            && let Some(path) = image
                .reference(6)
                .and_then(|data| self.files.get(&data).cloned())
        {
            let technique = match image.uint(2) {
                Some(0) => "natural",
                Some(1) => "stretch",
                Some(2) => "tile",
                Some(4) => "fit",
                _ => "fill",
            };
            return Value::TexturedFill {
                technique: technique.into(),
                path,
                tint: image
                    .message(3)
                    .or_else(|| image.message(9))
                    .and_then(color),
            };
        }
        Value::Null
    }

    /// The properties of a style of an object and of its parents, its
    /// own first, as the reader of Pages '09 gives them, and its shadow.
    pub(super) fn look(&self, id: Option<u64>) -> (Properties, Option<ObjectShadow>) {
        let mut properties = Vec::new();
        let mut shadows = None;
        let mut next = id;
        for _ in 0..MAX_PARENTS {
            let Some(id) = next else { break };
            let Some((kind, message)) = self.archive.get(id) else {
                break;
            };
            let (info, props, fields) = match kind {
                style::GRAPHIC => {
                    let base = message.message(1).unwrap_or_default();
                    (base.message(1), base.message(11), (Some(1), 2, 3, 4))
                }
                style::MEDIA => (message.message(1), message.message(11), (None, 1, 2, 3)),
                _ => break,
            };
            if let Some(props) = props {
                let (fill, line, opacity, shade) = fields;
                if let Some(fill) = fill.and_then(|n| props.message(n)) {
                    properties.push(("fill".to_owned(), self.fill(fill)));
                }
                if let Some(line) = props.message(line) {
                    properties.push(("stroke".to_owned(), stroke(line)));
                }
                if let Some(opacity) = float(props, opacity) {
                    properties.push(("opacity".to_owned(), Value::Number(opacity.clamp(0.0, 1.0))));
                }
                if kind == style::GRAPHIC {
                    for (number, name) in [(6, "headLineEnd"), (7, "tailLineEnd")] {
                        if let Some(end) = props.message(number) {
                            let value = line_end(end).unwrap_or(Value::Null);
                            properties.push((name.to_owned(), value));
                        }
                    }
                }
                if shadows.is_none()
                    && let Some(shade) = props.message(shade)
                {
                    shadows = Some(shadow(shade));
                }
            }
            next = info.and_then(|i| i.reference(3)).filter(|p| *p != id);
        }
        (Properties(properties), shadows.flatten())
    }
}
