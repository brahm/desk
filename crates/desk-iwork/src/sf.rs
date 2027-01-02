// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The vocabulary that Pages, Numbers and Keynote '09 share, in the `sf`
//! namespace: values, property maps, styles and stylesheets.
//!
//! Objects in the index carry an `sfa:ID`, and a `...-ref` element with
//! an `sfa:IDREF` stands for the object it names, so the same style or
//! value can appear in many places. The reader follows those references
//! through an index of the objects by ID.

use std::collections::HashMap;

use base64::Engine;
use base64::engine::general_purpose::{GeneralPurpose, PAD_INDIFFERENT};

use crate::ns::{SF, SFA};
use crate::tables::NumberFormat;
use crate::xml::Element;

/// The objects of an index by their `sfa:ID`.
pub(crate) struct Ids<'a> {
    map: HashMap<&'a str, &'a Element>,
    /// What the readers of the text of the document have spent, its
    /// body, notes, headers and footers: one count for all of them.
    text: std::rc::Rc<Spent>,
    /// What the reader of the floating objects and their text has spent,
    /// apart, so that objects that spend it all leave the body whole.
    objects: std::rc::Rc<Spent>,
    /// The cells of the tables read so far, in the whole document: one
    /// model of a table that many objects name is read for each.
    cells: std::cell::Cell<usize>,
    /// The elements of the styles of objects read so far: a style that many
    /// objects share is read for each.
    looks: std::cell::Cell<usize>,
}

/// The most elements that the styles of the objects of a document may have
/// together, each counted wherever it is used. A long text counts as an
/// element for each [`TEXT_OF_AN_ELEMENT`] of it.
pub(crate) const MAX_DOCUMENT_LOOKS: usize = 1 << 22;

/// The bytes in the attributes of an element that count as one more element
/// of a style: its text is not read.
const TEXT_OF_AN_ELEMENT: usize = 64;

/// How much of [`MAX_DOCUMENT_LOOKS`] an element takes, with those inside it.
fn weight(element: &Element) -> usize {
    let one = |element: &Element| {
        let text: usize = element.attrs.iter().map(|(_, value)| value.len()).sum();
        1 + text / TEXT_OF_AN_ELEMENT
    };
    one(element) + element.descendants().map(one).sum::<usize>()
}

/// The most cells of all the tables of a document together.
pub(crate) const MAX_DOCUMENT_CELLS: usize = 1 << 20;

impl<'a> Ids<'a> {
    /// Indexes every element with an ID under `root`.
    pub fn new(root: &'a Element) -> Self {
        let mut ids = HashMap::new();
        let mut stack = vec![root];
        while let Some(element) = stack.pop() {
            if let Some(id) = element.attr(SFA, "ID") {
                ids.entry(id).or_insert(element);
            }
            // Reversed, so that the first child comes off the stack first
            // and, of two objects with the same ID, the first is kept.
            let start = stack.len();
            stack.extend(element.elements());
            if let Some(children) = stack.get_mut(start..) {
                children.reverse();
            }
        }
        Self {
            map: ids,
            text: std::rc::Rc::default(),
            objects: std::rc::Rc::default(),
            cells: std::cell::Cell::new(0),
            looks: std::cell::Cell::new(0),
        }
    }

    /// Takes `n` cells of tables from what the document may read. False
    /// when that would pass [`MAX_DOCUMENT_CELLS`], and the table is left
    /// out.
    pub fn take_cells(&self, n: usize) -> bool {
        let taken = self.cells.get().saturating_add(n);
        if taken > MAX_DOCUMENT_CELLS {
            return false;
        }
        self.cells.set(taken);
        true
    }

    /// Takes `n` elements of styles from what the document may read. False
    /// when that would pass [`MAX_DOCUMENT_LOOKS`], and what is left of the
    /// style is not read.
    pub fn take_looks(&self, n: usize) -> bool {
        let taken = self.looks.get().saturating_add(n);
        self.looks.set(taken);
        taken <= MAX_DOCUMENT_LOOKS
    }

    /// A guard for a reader of the text of this document. Every such
    /// guard shares its depth and its count of references.
    pub fn text_guard(&self) -> Guard {
        Guard {
            spent: std::rc::Rc::clone(&self.text),
        }
    }

    /// A guard for the reader of the floating objects of this document,
    /// with a count of its own.
    pub fn objects_guard(&self) -> Guard {
        Guard {
            spent: std::rc::Rc::clone(&self.objects),
        }
    }

    /// How many references the readers left unfollowed, the limit
    /// reached.
    pub fn references_refused(&self) -> u32 {
        self.text.refused.get() + self.objects.refused.get()
    }

    /// The element with an ID.
    pub fn get(&self, id: &str) -> Option<&'a Element> {
        self.map.get(id).copied()
    }

    /// The element itself, or the one it refers to when it is a
    /// reference. A reference to a missing object stays as it is.
    pub fn deref(&self, element: &'a Element) -> &'a Element {
        match element.attr(SFA, "IDREF") {
            Some(id) => self.get(id).unwrap_or(element),
            None => element,
        }
    }
}

/// How deep the readers of text and of groups go, references included.
/// The XML of an index is at most 256 elements deep, so a document that
/// goes deeper does it through a reference back to an element being read.
pub(crate) const MAX_READ_DEPTH: u32 = 320;

/// How many references a reader follows in one document. References that
/// point to references, each read in full wherever it is used, can double
/// the work at every level; this bounds the total.
pub(crate) const MAX_REFERENCES: u32 = 100_000;

/// Keeps a recursive reader from looping on a reference that leads back
/// to an element it is reading, and from following references without
/// end, which would overflow the stack or never finish.
#[derive(Clone)]
pub(crate) struct Guard {
    spent: std::rc::Rc<Spent>,
}

/// The depth and the references spent in reading one document.
#[derive(Default)]
pub(crate) struct Spent {
    depth: std::cell::Cell<u32>,
    references: std::cell::Cell<u32>,
    refused: std::cell::Cell<u32>,
}

impl Guard {
    /// Enters an element. False when it is too deep and must be skipped;
    /// otherwise [`Guard::leave`] is called once the element is read.
    pub fn enter(&mut self) -> bool {
        let depth = self.spent.depth.get();
        if depth >= MAX_READ_DEPTH {
            return false;
        }
        self.spent.depth.set(depth + 1);
        true
    }

    /// Leaves the element entered last.
    pub fn leave(&mut self) {
        let depth = &self.spent.depth;
        depth.set(depth.get().saturating_sub(1));
    }

    /// Counts a reference about to be followed. False when the document
    /// has used up the references allowed, and the reference is skipped.
    pub fn follow(&mut self) -> bool {
        let references = self.spent.references.get();
        if references >= MAX_REFERENCES {
            let refused = &self.spent.refused;
            refused.set(refused.get().saturating_add(1));
            return false;
        }
        self.spent.references.set(references + 1);
        true
    }

    /// The element a child stands for: itself, or the one it refers to.
    /// `None` when the reference must not be followed.
    pub fn deref<'a>(&mut self, ids: &Ids<'a>, element: &'a Element) -> Option<&'a Element> {
        let target = ids.deref(element);
        if std::ptr::eq(target, element) || self.follow() {
            Some(target)
        } else {
            None
        }
    }
}

/// A color, with components from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    /// Red.
    pub r: f64,
    /// Green.
    pub g: f64,
    /// Blue.
    pub b: f64,
    /// Opacity.
    pub a: f64,
}

/// How the spacing of the lines of a paragraph is measured.
#[derive(Clone, Debug, PartialEq)]
pub enum LineSpacingMode {
    /// A multiple of single spacing ("Lines").
    Relative,
    /// At least the amount, in points.
    Minimum,
    /// Exactly the amount, in points.
    Absolute,
    /// The amount added between lines ("Between", saved as `keynote`).
    Between,
    /// A mode the reader does not know.
    Other(String),
}

/// A value of a property.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Set to nothing, as for no list style or no fill.
    Null,
    /// A number, a flag (1 or 0) or an enumeration.
    Number(f64),
    /// A string.
    String(String),
    /// How a number is written (`sf:number-format`).
    NumberFormat(NumberFormat),
    /// A color.
    Color(Color),
    /// The spacing of lines.
    LineSpacing {
        /// The mode.
        mode: LineSpacingMode,
        /// The multiple or the length, depending on the mode.
        amount: f64,
    },
    /// A list style: its name, and whether any level draws a label, a
    /// bullet or a number. The style named None draws none. The style
    /// itself is in [`Stylesheet::list_styles`], by its object ID or its
    /// identifier.
    ListStyle {
        /// The name, as the Styles drawer shows it.
        name: Option<String>,
        /// Whether a level has a label.
        labels: bool,
        /// Whether a level has a picture as its label.
        images: bool,
        /// The object ID.
        id: Option<String>,
        /// The identifier.
        ident: Option<String>,
    },
    /// Tab stops, in the order saved.
    Tabs(Vec<Tab>),
    /// A shadow (`sf:shadow`).
    Shadow(Shadow),
    /// A line (`sf:stroke`).
    Stroke(Stroke),
    /// A paragraph or character style, by its identifier, as the
    /// following paragraph style refers to one.
    StyleRef(String),
    /// The columns of a layout (`sf:columns`): whether they are as wide
    /// as each other, and the width of each and the space after it, as
    /// parts of the width of the layout.
    Columns {
        /// `sf:equal-columns`.
        equal: bool,
        /// `sf:width` and `sf:spacing` of each `sf:column`, in order.
        columns: Vec<(f64, f64)>,
    },
    /// Space around a layout (`sf:padding`), in points.
    Padding {
        /// `sf:top`.
        top: f64,
        /// `sf:left`.
        left: f64,
        /// `sf:bottom`.
        bottom: f64,
        /// `sf:right`.
        right: f64,
    },
    /// A gradient of colors (`sf:angle-gradient`, or a radial
    /// `sf:transform-gradient`), as objects are filled with.
    Gradient {
        /// `sf:angle`, in radians counterclockwise from the right.
        angle: f64,
        /// The colors, by where they are from 0 to 1, in order.
        stops: Vec<(f64, Color)>,
        /// The `sf:inflection` of each color: where it is half blended
        /// into the next, from 0 to 1 of the way.
        inflections: Vec<f64>,
        /// The point a radial gradient (`sf:type="radial"`) goes out from,
        /// in parts of the width and height of the object; none along a
        /// line.
        center: Option<(f64, f64)>,
    },
    /// A picture that fills an object (`sf:textured-fill`): how it is
    /// sized to the object (`sf:technique`: `fit`, `fill`, `stretch`,
    /// `natural` or `tile`) and the path of its file in the package.
    TexturedFill {
        /// `sf:technique`.
        technique: String,
        /// The `sf:path` of its unfiltered data.
        path: String,
        /// The color of a tinted image fill (`sf:color`), with the opacity
        /// of the tint as its alpha.
        tint: Option<Color>,
    },
    /// What an end of a line ends in (`sf:line-end`), by its
    /// `sf:identifier`, as `filled arrow` or `open circle`.
    LineEnd(String),
    /// A picture frame of the library of Pages (`sf:frame`), by its
    /// `sf:name`, with its `sf:asset_scale`.
    Frame {
        /// `sf:name`, as `Headlines`.
        name: String,
        /// `sf:asset_scale`: how thick it is, where 1 is its own.
        scale: f64,
    },
    /// Bytes saved in the XML (`sf:mdata`, with `sl:b64data`), as the
    /// font features of a style are (`atsuFontFeatures`).
    Data(Vec<u8>),
    /// A value the reader does not interpret yet, by the local name of its
    /// element.
    Other(String),
}

/// A tab stop (`sf:tabstop`).
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    /// `sf:pos`, in points from the left edge of the text.
    pub position: f64,
    /// `sf:align`: `left`, `center`, `right` or `decimal`.
    pub align: String,
    /// `sf:leader`, the text that fills the space before the stop.
    pub leader: Option<String>,
}

/// A shadow (`sf:shadow`).
#[derive(Clone, Debug, PartialEq)]
pub struct Shadow {
    /// `sf:angle`, in degrees counterclockwise from the right.
    pub angle: f64,
    /// `sf:offset`, in points.
    pub offset: f64,
    /// `sf:radius`, the blur, in points.
    pub radius: f64,
    /// `sf:opacity`, from 0 to 1.
    pub opacity: f64,
    /// The color.
    pub color: Color,
}

/// How a line is drawn (`sf:pattern`).
#[derive(Clone, Debug, PartialEq)]
pub enum StrokePattern {
    /// `solid`.
    Solid,
    /// `empty`: no line.
    Empty,
    /// `pattern`: dashes and gaps, as multiples of the width.
    Dashes(Vec<f64>),
}

/// A line (`sf:stroke`).
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    /// `sf:width`, in points.
    pub width: f64,
    /// The color.
    pub color: Color,
    /// How it is drawn.
    pub pattern: StrokePattern,
}

impl Value {
    fn read(ids: &Ids<'_>, element: &Element) -> Self {
        let element = ids.deref(element);
        let number = |name| {
            element
                .attr(SFA, name)
                .and_then(|v| v.trim().parse::<f64>().ok())
        };
        match element.name.local.as_str() {
            "null" => Self::Null,
            "mdata" => element
                .attrs
                .iter()
                .find(|(name, _)| name.local == "b64data")
                .and_then(|(_, value)| base64(value))
                .map_or_else(|| Self::Other("mdata".into()), Self::Data),
            "number" | "decimal-number" => number("number").map_or(Self::Null, Self::Number),
            "number-format" => Self::NumberFormat(NumberFormat::read(element)),
            "string" => Self::String(element.attr(SFA, "string").unwrap_or_default().to_owned()),
            "color" => color(element).map_or_else(|| Self::Other("color".into()), Self::Color),
            "linespacing" => Self::LineSpacing {
                mode: match element.attr(SF, "mode").unwrap_or("relative") {
                    "relative" => LineSpacingMode::Relative,
                    "minimum" => LineSpacingMode::Minimum,
                    "absolute" => LineSpacingMode::Absolute,
                    "keynote" => LineSpacingMode::Between,
                    other => LineSpacingMode::Other(other.to_owned()),
                },
                amount: element
                    .attr(SF, "amt")
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(1.0),
            },
            "liststyle" => Self::ListStyle {
                name: element.attr(SF, "name").map(str::to_owned),
                labels: element.descendants().any(|e| {
                    e.name.is(SF, "list-label-typeinfo")
                        && e.attr(SF, "type").is_some_and(|t| t != "none")
                }),
                images: element.descendants().any(|e| {
                    e.name.is(SF, "list-label-typeinfo") && e.attr(SF, "type") == Some("image")
                }),
                id: element.attr(SFA, "ID").map(str::to_owned),
                ident: element.attr(SF, "ident").map(str::to_owned),
            },
            "tabs" => Self::Tabs(
                element
                    .children_named(SF, "tabstop")
                    .filter_map(|tab| {
                        Some(Tab {
                            position: tab.attr(SF, "pos")?.trim().parse().ok()?,
                            align: tab.attr(SF, "align").unwrap_or("left").to_owned(),
                            leader: tab
                                .attr(SF, "leader")
                                .filter(|l| !l.trim().is_empty())
                                .map(str::to_owned),
                        })
                    })
                    .collect(),
            ),
            "shadow" if element.attr(SF, "is-null") == Some("true") => Self::Null,
            "shadow" => {
                let get = |name, default| {
                    element
                        .attr(SF, name)
                        .and_then(|v| v.trim().parse::<f64>().ok())
                        .filter(|v| v.is_finite())
                        .unwrap_or(default)
                };
                Self::Shadow(Shadow {
                    angle: get("angle", 315.0),
                    offset: get("offset", 4.0),
                    radius: get("radius", 4.0),
                    opacity: get("opacity", 1.0).clamp(0.0, 1.0),
                    color: element
                        .children_named(SF, "color")
                        .next()
                        .and_then(color)
                        .unwrap_or(Color {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 1.0,
                        }),
                })
            }
            "stroke" => {
                // A pattern that lines share is in one of them.
                let pattern = element
                    .elements()
                    .find(|e| e.name.is(SF, "pattern") || e.name.is(SF, "pattern-ref"));
                let pattern = pattern.map(|pattern| ids.deref(pattern));
                Self::Stroke(Stroke {
                    width: element
                        .attr(SF, "width")
                        .and_then(|v| v.trim().parse::<f64>().ok())
                        .filter(|v| v.is_finite() && *v >= 0.0)
                        .unwrap_or(1.0),
                    color: element
                        .children_named(SF, "color")
                        .next()
                        .and_then(color)
                        .unwrap_or(Color {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 1.0,
                        }),
                    pattern: match pattern.and_then(|p| p.attr(SF, "type")) {
                        Some("empty") => StrokePattern::Empty,
                        Some("pattern") => StrokePattern::Dashes(
                            pattern
                                .into_iter()
                                .flat_map(|p| p.descendants())
                                .filter(|e| e.name.is(SF, "element"))
                                .filter_map(|e| e.attr(SF, "val")?.trim().parse().ok())
                                .collect(),
                        ),
                        _ => StrokePattern::Solid,
                    },
                })
            }
            "columns" => {
                let mut columns: Vec<(u32, f64, f64)> = element
                    .children_named(SF, "column")
                    .map(|column| {
                        let get = |name| {
                            column
                                .attr(SF, name)
                                .and_then(|v| v.trim().parse::<f64>().ok())
                                .filter(|v| v.is_finite() && *v >= 0.0)
                        };
                        let index = column
                            .attr(SF, "index")
                            .and_then(|v| v.trim().parse().ok())
                            .unwrap_or(u32::MAX);
                        (
                            index,
                            get("width").unwrap_or(0.0),
                            get("spacing").unwrap_or(0.0),
                        )
                    })
                    .collect();
                columns.sort_by_key(|c| c.0);
                Self::Columns {
                    equal: element.attr(SF, "equal-columns") != Some("false"),
                    columns: columns.into_iter().map(|(_, w, s)| (w, s)).collect(),
                }
            }
            "padding" => {
                let get = |name| {
                    element
                        .attr(SF, name)
                        .and_then(|v| v.trim().parse::<f64>().ok())
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.0)
                };
                Self::Padding {
                    top: get("top"),
                    left: get("left"),
                    bottom: get("bottom"),
                    right: get("right"),
                }
            }
            // A style of its own, without an identifier, is found by its
            // object ID, as the TOC Inspector saves the style of entries.
            "paragraphstyle" | "characterstyle" | "tocstyle" => element
                .attr(SF, "ident")
                .or_else(|| element.attr(SFA, "ID"))
                .map_or_else(|| Self::Other("style".into()), |i| Self::StyleRef(i.into())),
            "frame" => Self::Frame {
                name: element.attr(SF, "name").unwrap_or_default().to_owned(),
                scale: element
                    .attr(SF, "asset_scale")
                    .and_then(|v| v.trim().parse::<f64>().ok())
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(1.0),
            },
            "line-end" => Self::LineEnd(
                element
                    .attr(SF, "identifier")
                    .unwrap_or_default()
                    .to_owned(),
            ),
            "textured-fill" => {
                // The picture is saved once: the other fills that use it
                // refer to it (`sf:unfiltered-ref`).
                let data = |e: &Element| {
                    e.descendants()
                        .filter(|e| e.name.is(SF, "data"))
                        .find_map(|e| e.attr(SF, "path"))
                        .map(str::to_owned)
                };
                let path = data(element).or_else(|| {
                    element
                        .descendants()
                        .filter(|e| e.name.is(SF, "unfiltered-ref"))
                        .find_map(|e| data(ids.deref(e)))
                });
                match path {
                    Some(path) => Self::TexturedFill {
                        technique: element.attr(SF, "technique").unwrap_or("fill").to_owned(),
                        path,
                        // A tinted image fill (OBJ-42): the color over the
                        // picture, whose alpha is the opacity of the tint.
                        tint: element.child(SF, "color").and_then(color),
                    },
                    None => Self::Other("textured-fill".into()),
                }
            }
            "angle-gradient" | "transform-gradient" => {
                let number = |e: &Element, ns, name| {
                    e.attr(ns, name)
                        .and_then(|v| v.trim().parse::<f64>().ok())
                        .filter(|v| v.is_finite())
                };
                let mut stops: Vec<(f64, Color, f64)> = element
                    .descendants()
                    .filter(|e| e.name.is(SF, "gradient-stop"))
                    .filter_map(|stop| {
                        let at = number(stop, SF, "fraction")?;
                        let inflection = number(stop, SF, "inflection").unwrap_or(0.5);
                        Some((
                            at.clamp(0.0, 1.0),
                            color(stop.child(SF, "color")?)?,
                            inflection.clamp(0.0, 1.0),
                        ))
                    })
                    .collect();
                stops.sort_by(|a, b| a.0.total_cmp(&b.0));
                // The start of a transform gradient, in the natural size
                // of the object it was made for.
                let center = (element.attr(SF, "type") == Some("radial")).then(|| {
                    let pair = |name, x, y| {
                        let e = element.child(SF, name)?;
                        Some((number(e, SFA, x)?, number(e, SFA, y)?))
                    };
                    match (pair("start", "x", "y"), pair("baseNaturalSize", "w", "h")) {
                        (Some((x, y)), Some((w, h))) if w > 0.0 && h > 0.0 => {
                            ((x / w).clamp(0.0, 1.0), (y / h).clamp(0.0, 1.0))
                        }
                        _ => (0.5, 0.5),
                    }
                });
                Self::Gradient {
                    angle: number(element, SF, "angle").unwrap_or(0.0),
                    inflections: stops.iter().map(|s| s.2).collect(),
                    stops: stops
                        .into_iter()
                        .map(|(at, color, _)| (at, color))
                        .collect(),
                    center,
                }
            }
            other => Self::Other(other.to_owned()),
        }
    }
}

/// The bytes of base64 text, or `None` when it is not base64.
fn base64(text: &str) -> Option<Vec<u8>> {
    const ANY: GeneralPurpose = GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        PAD_INDIFFERENT.with_decode_allow_trailing_bits(true),
    );
    let mut bytes = text.as_bytes().to_vec();
    bytes.retain(|b| !b.is_ascii_whitespace());
    ANY.decode(bytes).ok()
}

/// A color element, in any of the color spaces that iWork saves.
///
/// iWork '09 gives a color with the curve of the screens of older Macs, a gamma
/// of 1.8, and its colors of red, green and blue are near those of sRGB. What
/// Pages prints of the documents of the project has the same colors in sRGB,
/// and [`TO_SRGB`] gives each to a part in two thousand (B-371).
pub(crate) fn color(element: &Element) -> Option<Color> {
    let get = |name| {
        element
            .attr(SFA, name)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(0.0, 1.0))
    };
    let a = get("a").unwrap_or(1.0);
    let kind = element
        .attrs
        .iter()
        .find(|(name, _)| name.local == "type")
        .map_or("", |(_, value)| value.as_str());
    let kind = kind.rsplit(':').next().unwrap_or(kind);
    Some(match kind {
        "calibrated-white-color-type" | "device-white-color-type" => {
            let w = match kind {
                "device-white-color-type" => get("w")?,
                _ => encoded(get("w")?.powf(OLD_GAMMA)),
            };
            Color {
                r: w,
                g: w,
                b: w,
                a,
            }
        }
        "device-cmyk-color-type" | "calibrated-cmyk-color-type" => {
            let k = get("k")?;
            let [c, m, y] = [get("c")?, get("m")?, get("y")?];
            Color {
                r: (1.0 - c) * (1.0 - k),
                g: (1.0 - m) * (1.0 - k),
                b: (1.0 - y) * (1.0 - k),
                a,
            }
        }
        "calibrated-rgb-color-type" => {
            let light = [get("r")?, get("g")?, get("b")?].map(|c| c.powf(OLD_GAMMA));
            let [r, g, b] = TO_SRGB.map(|row| {
                let sum: f64 = row.iter().zip(light).map(|(part, c)| part * c).sum();
                encoded(sum.clamp(0.0, 1.0))
            });
            Color { r, g, b, a }
        }
        _ => Color {
            r: get("r")?,
            g: get("g")?,
            b: get("b")?,
            a,
        },
    })
}

/// The gamma of the colors of iWork '09.
const OLD_GAMMA: f64 = 1.8;

/// The light of the colors of iWork '09 in that of sRGB, a row for each of
/// red, green and blue.
const TO_SRGB: [[f64; 3]; 3] = [
    [1.025_105, -0.026_350, 0.001_245],
    [0.019_333, 0.948_055, 0.032_612],
    [-0.001_696, -0.001_449, 1.003_145],
];

/// An amount of light as sRGB writes it.
fn encoded(light: f64) -> f64 {
    if light <= 0.003_130_8 {
        12.92 * light
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    }
}

/// What a property saved empty stands for: the value Pages starts from
/// before any style, which it saves empty instead of the number. A style
/// that takes its parent's space after a heading away keeps
/// `<sf:spaceAfter/>`, and the TOC styles keep `<sf:outlineLevel/>` under
/// the headings they list (DOC-05). Widow control and hyphenation are on
/// before any style says otherwise, as the default paragraph style saves
/// them empty and Pages keeps widows away in it (EST-05). A style that
/// saves its font size empty sets it to the 12 points Pages starts from,
/// whatever its parent's size, as Pages lays it out (FMT-12).
const EMPTY_MEANS: &[(&str, f64)] = &[
    ("fontSize", 12.0),
    ("spaceBefore", 0.0),
    ("spaceAfter", 0.0),
    ("leftIndent", 0.0),
    ("rightIndent", 0.0),
    ("firstLineIndent", 0.0),
    ("baselineShift", 0.0),
    ("tracking", 0.0),
    ("bold", 0.0),
    ("italic", 0.0),
    ("outline", 0.0),
    ("underline", 0.0),
    ("strikethru", 0.0),
    ("superscript", 0.0),
    ("capitalization", 0.0),
    ("keepWithNext", 0.0),
    ("keepLinesTogether", 0.0),
    ("pageBreakBefore", 0.0),
    ("outlineLevel", 0.0),
    ("widowControl", 1.0),
    ("hyphenate", 1.0),
];

/// The properties that a style sets, in the order of its property map.
/// A property saved with `sf:null` is set to [`Value::Null`]. One saved
/// empty is set to where Pages starts from, for those in `EMPTY_MEANS`;
/// the others are left out, as not set.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Properties(pub Vec<(String, Value)>);

impl Properties {
    /// The most properties that a style has. Those of a chart of Pages have
    /// under 300.
    pub(crate) const MAX: usize = 2_000;

    /// The properties of the style of an object and of its parents, its own
    /// first.
    pub(crate) fn of_style<'a>(
        ids: &Ids<'a>,
        style: &'a Element,
        parent: impl Fn(&Element) -> Option<&'a Element>,
    ) -> Self {
        let mut out = Self::default();
        let mut current = Some(ids.deref(style));
        for _ in 0..MAX_PARENTS {
            let Some(style) = current else { break };
            if !ids.take_looks(1) {
                break;
            }
            if let Some(map) = style.child(SF, "property-map") {
                let elements = map.elements().take(Self::MAX);
                let values = elements.flat_map(Element::elements);
                let size = values.map(|value| weight(ids.deref(value))).sum();
                if !ids.take_looks(size) {
                    break;
                }
                for (name, value) in Self::read(ids, map).0 {
                    if out.0.len() < Self::MAX && out.get(&name).is_none() {
                        out.0.push((name, value));
                    }
                }
            }
            current = parent(style);
        }
        out
    }

    pub(crate) fn read(ids: &Ids<'_>, map: &Element) -> Self {
        let mut properties = Vec::new();
        for property in map.elements().take(Self::MAX) {
            if let Some(value) = property.elements().next() {
                properties.push((property.name.local.clone(), Value::read(ids, value)));
            } else if let Some((name, value)) = EMPTY_MEANS
                .iter()
                .find(|(name, _)| *name == property.name.local.as_str())
            {
                properties.push(((*name).to_owned(), Value::Number(*value)));
            } else if property.name.local == "tabs" {
                // No tab stops of its own.
                properties.push((property.name.local.clone(), Value::Tabs(Vec::new())));
            }
        }
        Self(properties)
    }

    /// The value of a property, when set.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0.iter().find(|(n, _)| n == name).map(|(_, v)| v)
    }

    /// The value of a property that holds a number.
    pub fn number(&self, name: &str) -> Option<f64> {
        match self.get(name)? {
            Value::Number(n) if n.is_finite() => Some(*n),
            _ => None,
        }
    }

    /// The value of a property that holds a string.
    pub fn string(&self, name: &str) -> Option<&str> {
        match self.get(name)? {
            Value::String(s) => Some(s),
            _ => None,
        }
    }
}

/// The kind of a style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    /// A paragraph style, which also holds character properties.
    Paragraph,
    /// A character style.
    Character,
    /// A layout style: the columns and margins of a layout of the body.
    Layout,
    /// A section style: how a section starts and numbers its pages.
    Section,
}

/// A style of the stylesheet: of paragraphs, characters, layouts or
/// sections.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    /// The kind.
    pub family: Family,
    /// The object ID, unique in the index.
    pub id: Option<String>,
    /// The identifier, which the text and child styles refer to. Named
    /// styles have one; anonymous styles, which hold direct formatting,
    /// usually do not.
    pub ident: Option<String>,
    /// The name shown in the Styles drawer, for named styles.
    pub name: Option<String>,
    /// The identifier of the parent style.
    pub parent: Option<String>,
    /// The properties it sets.
    pub properties: Properties,
}

impl Style {
    fn read(ids: &Ids<'_>, element: &Element) -> Option<Self> {
        let family = match element.name.local.as_str() {
            // The styles of the entries of tables of contents are
            // paragraph styles.
            "paragraphstyle" | "tocstyle" => Family::Paragraph,
            "characterstyle" => Family::Character,
            "layoutstyle" => Family::Layout,
            "sectionstyle" => Family::Section,
            _ => return None,
        };
        let attr = |name| element.attr(SF, name).map(str::to_owned);
        Some(Self {
            family,
            id: element.attr(SFA, "ID").map(str::to_owned),
            ident: attr("ident"),
            name: attr("name"),
            parent: attr("parent-ident"),
            properties: element
                .child(SF, "property-map")
                .map(|map| Properties::read(ids, map))
                .unwrap_or_default(),
        })
    }
}

/// The label of a level of a list style (`sf:list-label-typeinfo`).
#[derive(Clone, Debug, PartialEq)]
pub enum ListLabel {
    /// `none`: no label.
    None,
    /// A text label (`sf:text-label`): a bullet or a number.
    Text {
        /// `sf:type`: `bullet`, `decimal`, `upper-roman`, `lower-roman`,
        /// `upper-alpha` or `lower-alpha`.
        kind: String,
        /// `sf:format`: the bullet, or the number with `%L` where it goes
        /// and `%P` where the label of the level above goes, as `%P%L.`.
        format: String,
        /// `sf:first`, the number of the first item.
        first: u32,
    },
    /// `image`: a picture, as the bullet of the application, with the
    /// path of its file in the package (`sf:data sf:path`).
    Image(Option<String>),
}

/// Where the label of a level goes (`sf:list-label-geometry`).
#[derive(Clone, Debug, PartialEq)]
pub struct ListLabelGeometry {
    /// `sf:scale`, the size relative to the text.
    pub scale: f64,
    /// `sf:offset`, how far the label is raised, in points.
    pub offset: f64,
    /// `sf:scale-with-text`.
    pub scale_with_text: bool,
}

/// A list style (`sf:liststyle`). Each property holds one entry for each
/// of the nine levels, and a property it does not set comes from its
/// parent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListStyle {
    /// The object ID.
    pub id: Option<String>,
    /// The identifier.
    pub ident: Option<String>,
    /// The name shown in the Styles drawer, for named styles.
    pub name: Option<String>,
    /// The identifier of the parent style.
    pub parent: Option<String>,
    /// `listLabelTypes`.
    pub labels: Option<Vec<ListLabel>>,
    /// `listLabelGeometries`.
    pub geometries: Option<Vec<ListLabelGeometry>>,
    /// `listLabelIndents`, from the left indent to the label, in points.
    pub label_indents: Option<Vec<f64>>,
    /// `listTextIndents`, from the label to the text, in points.
    pub text_indents: Option<Vec<f64>>,
}

impl ListStyle {
    fn read(ids: &Ids<'_>, element: &Element) -> Self {
        let attr = |name| element.attr(SF, name).map(str::to_owned);
        let map = element.child(SF, "property-map");
        let array = |name: &str| -> Option<Vec<&Element>> {
            let property = map?.child(SF, name)?;
            let array = ids.deref(property.elements().next()?);
            Some(array.elements().map(|e| ids.deref(e)).collect())
        };
        let numbers = |name: &str| {
            array(name).map(|items| {
                items
                    .iter()
                    .map(|e| {
                        e.attr(SFA, "number")
                            .and_then(|v| v.trim().parse::<f64>().ok())
                            .filter(|v| v.is_finite())
                            .unwrap_or(0.0)
                    })
                    .collect()
            })
        };
        Self {
            id: element.attr(SFA, "ID").map(str::to_owned),
            ident: attr("ident"),
            name: attr("name"),
            parent: attr("parent-ident"),
            labels: array("listLabelTypes").map(|items| {
                items
                    .iter()
                    .map(|e| match e.attr(SF, "type") {
                        Some("image") => ListLabel::Image(
                            e.descendants()
                                .find(|d| d.name.is(SF, "data"))
                                .and_then(|d| d.attr(SF, "path"))
                                .map(str::to_owned),
                        ),
                        Some("text") => match e.child(SF, "text-label") {
                            Some(label) => ListLabel::Text {
                                kind: label.attr(SF, "type").unwrap_or("bullet").to_owned(),
                                format: label.attr(SF, "format").unwrap_or_default().to_owned(),
                                first: label
                                    .attr(SF, "first")
                                    .and_then(|v| v.trim().parse().ok())
                                    .unwrap_or(1),
                            },
                            None => ListLabel::None,
                        },
                        _ => ListLabel::None,
                    })
                    .collect()
            }),
            geometries: array("listLabelGeometries").map(|items| {
                items
                    .iter()
                    .map(|e| {
                        let number = |name, default: f64| {
                            e.attr(SF, name)
                                .and_then(|v| v.trim().parse::<f64>().ok())
                                .filter(|v| v.is_finite())
                                .unwrap_or(default)
                        };
                        ListLabelGeometry {
                            scale: number("scale", 1.0),
                            offset: number("offset", 0.0),
                            scale_with_text: e.attr(SF, "scale-with-text") != Some("false"),
                        }
                    })
                    .collect()
            }),
            label_indents: numbers("listLabelIndents"),
            text_indents: numbers("listTextIndents"),
        }
    }
}

/// The styles of a document: the named ones and the anonymous ones that
/// hold direct formatting.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stylesheet {
    /// The styles, the stylesheet's own before those of its parents.
    pub styles: Vec<Style>,
    /// The list styles, named and anonymous, wherever they are: in the
    /// stylesheet or inside the styles that name them.
    pub list_styles: Vec<ListStyle>,
    /// Where each style is, made at the first look, so that each look
    /// takes one step and not a walk over every style (S-023, S-024).
    /// The styles do not change once a look was made.
    index: std::sync::OnceLock<Index>,
}

/// The first style of each key, by its place in the stylesheet.
#[derive(Clone, Debug, Default, PartialEq)]
struct Index {
    by_family: HashMap<(Family, String), usize>,
    by_ident: HashMap<String, usize>,
    by_id: HashMap<String, usize>,
    lists_by_id: HashMap<String, usize>,
    named_lists: HashMap<String, usize>,
    lists: HashMap<String, usize>,
}

/// How many styles a chain of styles holds at most, the style itself
/// and its ancestors: as many as the model keeps (D-076).
const MAX_ANCESTRY: usize = 64;

/// How many parent stylesheets are followed, so that a cycle ends.
pub(crate) const MAX_PARENTS: usize = 16;

impl Stylesheet {
    pub(crate) fn read(ids: &Ids<'_>, element: &Element) -> Self {
        let mut styles = Vec::new();
        let mut sheets = Vec::new();
        let mut sheet = Some(element);
        for _ in 0..MAX_PARENTS {
            let Some(current) = sheet else { break };
            sheets.push(current);
            for group in ["styles", "anon-styles"] {
                for group in current.children_named(SF, group) {
                    for style in group.elements() {
                        styles.extend(Style::read(ids, ids.deref(style)));
                    }
                }
            }
            sheet = current
                .child(SF, "parent-ref")
                .and_then(|r| r.attr(SFA, "IDREF").and_then(|id| ids.get(id)));
        }
        // List styles are wherever a style names one, besides the groups
        // of the stylesheet.
        // In document order, the stylesheet's own before its parents'.
        let mut list_styles: Vec<ListStyle> = Vec::new();
        // Those with an object ID met so far, in one look each (S-024).
        let mut seen: std::collections::HashSet<(String, Option<String>)> =
            std::collections::HashSet::new();
        let mut stack: Vec<&Element> = sheets.into_iter().rev().collect();
        while let Some(current) = stack.pop() {
            if current.name.is(SF, "liststyle") {
                let style = ListStyle::read(ids, current);
                let new = match &style.id {
                    Some(id) => seen.insert((id.clone(), style.ident.clone())),
                    None => true,
                };
                if new {
                    list_styles.push(style);
                }
            }
            let children: Vec<&Element> = current.elements().collect();
            stack.extend(children.into_iter().rev());
        }
        Self {
            styles,
            list_styles,
            index: std::sync::OnceLock::new(),
        }
    }

    /// A stylesheet of these styles and list styles.
    pub fn new(styles: Vec<Style>, list_styles: Vec<ListStyle>) -> Self {
        Self {
            styles,
            list_styles,
            index: std::sync::OnceLock::new(),
        }
    }

    fn index(&self) -> &Index {
        self.index.get_or_init(|| {
            let mut index = Index::default();
            for (i, style) in self.styles.iter().enumerate() {
                if let Some(ident) = &style.ident {
                    index
                        .by_family
                        .entry((style.family, ident.clone()))
                        .or_insert(i);
                    index.by_ident.entry(ident.clone()).or_insert(i);
                }
                if let Some(id) = &style.id {
                    index.by_id.entry(id.clone()).or_insert(i);
                }
            }
            for (i, style) in self.list_styles.iter().enumerate() {
                if let Some(id) = &style.id {
                    index.lists_by_id.entry(id.clone()).or_insert(i);
                }
                if let Some(ident) = &style.ident {
                    if style.name.is_some() {
                        index.named_lists.entry(ident.clone()).or_insert(i);
                    }
                    index.lists.entry(ident.clone()).or_insert(i);
                }
            }
            index
        })
    }

    /// A list style by object ID, or else by identifier: a named one
    /// first.
    pub fn list_style(&self, id: Option<&str>, ident: Option<&str>) -> Option<&ListStyle> {
        let index = self.index();
        id.and_then(|id| index.lists_by_id.get(id))
            .or_else(|| {
                let ident = ident?;
                index
                    .named_lists
                    .get(ident)
                    .or_else(|| index.lists.get(ident))
            })
            .and_then(|&i| self.list_styles.get(i))
    }

    /// A list style and its ancestors, nearest first.
    pub fn list_ancestry<'a>(&'a self, style: &'a ListStyle) -> Vec<&'a ListStyle> {
        let mut chain = vec![style];
        while let Some(parent) = chain
            .last()
            .and_then(|s| s.parent.as_deref())
            .and_then(|p| self.list_style(None, Some(p)))
        {
            if chain.iter().any(|s| std::ptr::eq(*s, parent)) || chain.len() > MAX_PARENTS {
                break;
            }
            chain.push(parent);
        }
        chain
    }

    /// The style that text refers to by `sf:style`: by identifier, or
    /// else by object ID.
    pub fn find(&self, reference: &str) -> Option<&Style> {
        let index = self.index();
        index
            .by_ident
            .get(reference)
            .or_else(|| index.by_id.get(reference))
            .and_then(|&i| self.styles.get(i))
    }

    /// The parent of a style, of the same family.
    pub fn parent(&self, style: &Style) -> Option<&Style> {
        let parent = style.parent.as_deref()?;
        self.index()
            .by_family
            .get(&(style.family, parent.to_owned()))
            .and_then(|&i| self.styles.get(i))
    }

    /// A style and its ancestors, nearest first, at most as many as the
    /// model keeps. A cycle ends the chain.
    pub fn ancestry<'a>(&'a self, style: &'a Style) -> Vec<&'a Style> {
        let mut chain = vec![style];
        while let Some(parent) = chain.last().and_then(|s| self.parent(s)) {
            if chain.len() >= MAX_ANCESTRY || chain.iter().any(|s| std::ptr::eq(*s, parent)) {
                break;
            }
            chain.push(parent);
        }
        chain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b_371_a_color_has_the_tone_that_pages_prints() {
        // What files of the project say, and what Pages '09 prints for each in
        // the PDF beside the file, in sRGB.
        let read = |kind: &str, parts: &str| {
            let element = format!(
                r#"<c xmlns:sfa="{SFA}" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="sfa:{kind}-color-type" {parts}/>"#
            );
            let color = color(&crate::xml::parse(&element).unwrap()).unwrap();
            [color.r, color.g, color.b]
        };
        for (said, printed) in [
            ([0.0, 0.0, 0.6104], [0.0069, 0.1199, 0.6745]),
            ([0.0, 0.6104, 0.0], [0.0, 0.6575, 0.0]),
            ([1.0, 0.4578, 0.0], [1.0, 0.5387, 0.0]),
            ([0.1765, 0.0, 0.2235], [0.2355, 0.0394, 0.2883]),
            ([0.4078, 0.6353, 0.1843], [0.4759, 0.6832, 0.2396]),
            ([0.8627, 0.8706, 0.8667], [0.8893, 0.8956, 0.8926]),
            ([1.0, 1.0, 1.0], [1.0, 1.0, 1.0]),
        ] {
            let [r, g, b] = said;
            let parts = format!(r#"sfa:r="{r}" sfa:g="{g}" sfa:b="{b}" sfa:a="1""#);
            let color = read("calibrated-rgb", &parts);
            for (is, expected) in color.into_iter().zip(printed) {
                assert!((is - expected).abs() < 0.0005, "{said:?}: {color:?}");
            }
            // A color of the screen is as the file says.
            assert_eq!(read("device-rgb", &parts), said);
        }
        let gray = read("calibrated-white", r#"sfa:w="0.6667" sfa:a="1""#);
        assert!((gray[0] - 0.7234).abs() < 0.0005, "{gray:?}");
        let gray = read("device-white", r#"sfa:w="0.6667" sfa:a="1""#);
        assert_eq!(gray, [0.6667; 3]);
    }

    #[test]
    fn of_two_objects_with_the_same_id_the_first_is_kept() {
        let root = crate::xml::parse(&format!(
            r#"<r xmlns:sfa="{SFA}"><a sfa:ID="x" n="1"/><b><a sfa:ID="x" n="2"/></b><a sfa:ID="x" n="3"/></r>"#
        ))
        .unwrap();
        let ids = Ids::new(&root);
        assert_eq!(ids.get("x").and_then(|e| e.attr("", "n")), Some("1"));
    }

    #[test]
    fn the_readers_of_a_document_share_one_count_of_references() {
        // Each text body had a guard of its own, so shapes in groups
        // that are referenced many times multiplied the references
        // followed (review of batch 1).
        let root = crate::xml::parse("<r/>").unwrap();
        let ids = Ids::new(&root);
        let (mut a, mut b) = (ids.text_guard(), ids.text_guard());
        for _ in 0..MAX_REFERENCES {
            assert!(a.follow());
        }
        assert!(!b.follow());
        assert_eq!(ids.references_refused(), 1);
        // The objects have a count of their own.
        assert!(ids.objects_guard().follow());
        for _ in 0..MAX_READ_DEPTH {
            assert!(a.enter());
        }
        assert!(!b.enter());
        b.leave();
        assert!(a.enter());
    }
}
