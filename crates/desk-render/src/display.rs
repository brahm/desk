// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The display list: what a page draws, in page coordinates.

use desk_layout::{DocumentLayout, Page, PlacedBlock, PlacedLine, PlacedObject};
pub use desk_model::chart::PathOp;
use desk_model::{
    BorderSides, Fill, FrameStyle, Gradient, ImageFill, LineEnd, LineStyle, NodeId, ObjectKind,
    Picture, PictureFrame, Rgba, ShadowKind, Shape, Wrap,
};
use desk_text::FontData;

use crate::tags::{self, Around, Path, Tagging};

/// One glyph, placed on the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedGlyph {
    /// The glyph ID in the font.
    pub id: u32,
    /// The left of the glyph origin, in points from the left of the page.
    pub x: f32,
    /// The baseline, in points from the top of the page.
    pub y: f32,
}

/// Something to draw.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// Glyphs of one font, size and color.
    Glyphs {
        /// The font.
        font: FontData,
        /// The size, in points.
        size: f32,
        /// The color.
        color: Rgba,
        /// The glyphs.
        glyphs: Vec<PlacedGlyph>,
        /// The text that the glyphs draw, for the text of a PDF.
        text: String,
        /// How many bytes of `text` each cluster draws with how many glyphs,
        /// in order. Empty when they are not known.
        clusters: Vec<(u32, u32)>,
        /// The width of the line of outlined glyphs, which are not filled
        /// (FMT-04).
        outline: Option<f32>,
        /// A gradient or picture that fills the glyphs in place of the
        /// color, which stays for the text of a PDF (PXV-04).
        paint: Option<Paint>,
    },
    /// The blurred shadow of glyphs (FMT-03).
    Shadow {
        /// The font.
        font: FontData,
        /// The size, in points.
        size: f32,
        /// The color, with the opacity of the shadow.
        color: Rgba,
        /// The glyphs that cast the shadow, where they are drawn.
        glyphs: Vec<PlacedGlyph>,
        /// How far the shadow falls right and down from the glyphs.
        offset: (f32, f32),
        /// The radius of the blur.
        blur: f32,
    },
    /// A line along points, as for the rules and borders of paragraphs.
    Stroke {
        /// The points.
        points: Vec<(f32, f32)>,
        /// Whether the line goes back to the first point.
        closed: bool,
        /// The width.
        width: f32,
        /// The color.
        color: Rgba,
        /// The lengths of the dashes and the gaps between them; empty for
        /// a solid line.
        dashes: Vec<f32>,
    },
    /// A picture with a color taken out or adjusted, scaled into a
    /// rectangle (OBJ-06, OBJ-07).
    AdjustedImage {
        /// The picture.
        picture: desk_model::Picture,
        /// The color taken out of it.
        alpha: std::sync::Arc<[desk_model::AlphaSeed]>,
        /// The part of it that Instant Alpha keeps, as Pages saved it.
        kept: Option<desk_model::AlphaOutline>,
        /// The changes of its colors.
        adjust: desk_model::Adjustments,
        /// The left edge, top edge, width and height.
        rect: (f32, f32, f32, f32),
    },
    /// Items drawn only inside a rectangle, as a picture inside its mask
    /// (OBJ-04).
    Clipped {
        /// The left edge, top edge, width and height.
        rect: (f32, f32, f32, f32),
        /// The items.
        items: Vec<Item>,
    },
    /// Items drawn only inside a path, as a picture inside a mask of
    /// another shape (OBJ-04).
    ClippedTo {
        /// The path.
        path: Vec<PathOp>,
        /// The items.
        items: Vec<Item>,
    },
    /// A picture, as an image bullet (LST-03), scaled into a rectangle.
    Image {
        /// The picture.
        picture: desk_model::Picture,
        /// The left edge.
        x: f32,
        /// The top edge.
        y: f32,
        /// The width.
        width: f32,
        /// The height.
        height: f32,
    },
    /// A 3D model, drawn turned as it says, scaled into a rectangle
    /// (W116).
    Model {
        /// The model.
        model: desk_model::Model3d,
        /// The left edge, top edge, width and height.
        rect: (f32, f32, f32, f32),
    },
    /// A path, filled, outlined or both, as for shapes (OBJ-08).
    Path {
        /// The path.
        path: Vec<PathOp>,
        /// What fills it; none when it is not filled.
        fill: Option<Paint>,
        /// The line along it; none when it is not outlined.
        stroke: Option<PathStroke>,
    },
    /// Items drawn moved, rotated or flipped together, and faded as one,
    /// as an object is (OBJ-01).
    Group {
        /// The affine transform from the group to the page, as Cairo
        /// takes it: `xx, yx, xy, yy, x0, y0`.
        transform: [f32; 6],
        /// How opaque the group is, from 0 to 1.
        opacity: f32,
        /// The items, from back to front.
        items: Vec<Item>,
    },
    /// Items that are part of an element of the structure of a tagged PDF
    /// (SF-15 AC-10).
    Tagged {
        /// The elements that they are in, from the outermost.
        path: Path,
        /// When it is read on its page: first those of the lowest.
        order: u32,
        /// The items.
        items: Vec<Item>,
    },
    /// The blurred shadow that items cast, offset from them, without the
    /// items themselves (OBJ-11).
    CastShadow {
        /// The items that cast it.
        items: Vec<Item>,
        /// How far it falls right and down.
        offset: (f32, f32),
        /// The radius of the blur.
        blur: f32,
        /// The color, with the opacity of the shadow.
        color: Rgba,
    },
    /// Items reflected upside down below where they draw, fading from an
    /// opacity at their foot to nothing (OBJ-38).
    Reflection {
        /// The items reflected.
        items: Vec<Item>,
        /// How opaque the reflection is at the foot of the items, from 0
        /// to 1.
        opacity: f32,
    },
    /// A filled rectangle, as for underlines and strikethroughs.
    Rect {
        /// The left edge.
        x: f32,
        /// The top edge.
        y: f32,
        /// The width.
        width: f32,
        /// The height.
        height: f32,
        /// The color.
        color: Rgba,
    },
}

/// What fills a path.
#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    /// One color.
    Color(Rgba),
    /// A color that turns into another along a line, from its start to
    /// its end, and stays the same across it (OBJ-09).
    Linear {
        /// Where the first color is.
        start: (f32, f32),
        /// Where the last color is.
        end: (f32, f32),
        /// The colors, by where they are from 0 at the start to 1 at the
        /// end (OBJ-41).
        stops: Vec<(f32, Rgba)>,
    },
    /// Colors that turn into each other in circles out from a point
    /// (OBJ-41).
    Radial {
        /// The point.
        center: (f32, f32),
        /// How far the last color is from it.
        radius: f32,
        /// The colors, by where they are from 0 at the point to 1 at the
        /// radius.
        stops: Vec<(f32, Rgba)>,
    },
    /// A picture, at a place and size, and over and over from there when
    /// it tiles (OBJ-09).
    Image {
        /// The picture.
        picture: Picture,
        /// Where one copy of it is: left, top, width and height.
        rect: (f32, f32, f32, f32),
        /// Whether it repeats beyond that rectangle.
        tile: bool,
        /// A color laid over it, with its opacity (OBJ-42).
        tint: Option<Rgba>,
    },
}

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
fn fill_paint(fill: Fill, frame: (f32, f32, f32, f32)) -> Paint {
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
fn fill_frames(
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
fn spread_fills(lines: &[&PlacedLine], fills: &mut [Vec<Option<FillFrame>>]) {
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

/// The line along a path.
#[derive(Clone, Debug, PartialEq)]
pub struct PathStroke {
    /// The width.
    pub width: f32,
    /// The color.
    pub color: Rgba,
    /// The lengths of the dashes and the gaps between them; empty for a
    /// solid line.
    pub dashes: Vec<f32>,
    /// The pen or brush that draws the line, for an artistic one, whose
    /// dashes are empty (B-044).
    pub brush: Option<desk_model::Brush>,
    /// Whether its ends and corners are round, as the line of a pen of a
    /// drawing is (W117); they are square otherwise.
    pub round: bool,
}

/// What one page, slide or sheet draws, in points from its top left
/// corner, in drawing order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DisplayList {
    /// The width of the page.
    pub width: f32,
    /// The height of the page.
    pub height: f32,
    /// The items, from back to front.
    pub items: Vec<Item>,
    /// The links of a PDF on the page (W173).
    pub links: Vec<PageLink>,
    /// The places on the page that links of the PDF and its outline go
    /// to, by name, each at its left and top.
    pub destinations: Vec<(String, (f32, f32))>,
    /// Whether its text runs from top to bottom: the page was laid out
    /// turned, and its items are turned back onto the paper (W071). The
    /// marks of the editor, laid on the page as the text is, turn with
    /// it.
    pub vertical: bool,
}

/// A link of a PDF on a page (W173).
#[derive(Clone, Debug, PartialEq)]
pub struct PageLink {
    /// Its left, top, width and height.
    pub rect: (f32, f32, f32, f32),
    /// Where it goes.
    pub target: LinkTarget,
    /// The elements of its text, in a tagged PDF.
    pub path: Option<Path>,
}

/// Where a link of a PDF goes (W173).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    /// An address outside the document: a web page, an e-mail message,
    /// a phone number or another file.
    Uri(String),
    /// A place of the document, by the name of its destination.
    Destination(String),
}

impl DisplayList {
    /// The display list of a page of a laid out document.
    pub fn from_page(layout: &DocumentLayout, page: &Page) -> Self {
        let mut list = Self::laid_out(layout, page, None);
        if layout.setup.turns_text() {
            list.turn();
        }
        list
    }

    /// The display list of a page as it is laid out, before a page of
    /// vertical text is turned onto its paper (W071), with the elements of
    /// a tagged PDF when it is for one.
    pub(crate) fn laid_out(
        layout: &DocumentLayout,
        page: &Page,
        tagging: Option<&Tagging>,
    ) -> Self {
        let (width, height) = layout.size_of(page);
        let mut list = Self {
            width,
            height,
            ..Self::default()
        };
        let tagging_order = tagging.map(|tagging| (tagging, reading_orders(page)));
        let object = |object: &PlacedObject| {
            let around = tagging_order.as_ref().and_then(|(tagging, orders)| {
                let order = orders.get(&object.object.id).copied().unwrap_or_default();
                Around::on_page(tagging, &object.object, order)
            });
            object_item(object, around)
        };
        // The background of the section, behind all else (W098).
        if let Some(fill) = &page.background {
            let (w, h) = (list.width, list.height);
            list.items.push(Item::Path {
                path: vec![
                    PathOp::Move(0.0, 0.0),
                    PathOp::Line(w, 0.0),
                    PathOp::Line(w, h),
                    PathOp::Line(0.0, h),
                    PathOp::Close,
                ],
                fill: Some(fill_paint(fill.clone(), (0.0, 0.0, w, h))),
                stroke: None,
            });
        }
        // The objects of the master of the section, behind them
        // (INT-05).
        for placed in page.objects.iter().filter(|o| o.object.anchor.is_master()) {
            list.items.push(object(placed));
        }
        for block in &page.blocks {
            list.block_background(block);
        }
        // Objects behind the text (OBJ-17).
        for placed in page
            .objects
            .iter()
            .filter(|o| o.object.wrap == Wrap::Behind && !o.object.anchor.is_master())
        {
            list.items.push(object(placed));
        }
        // The short rule above the notes (EST-13).
        if let Some((x, y)) = page.note_rule {
            list.items.push(Item::Stroke {
                points: vec![(x, y), (x + desk_layout::NOTE_RULE_LENGTH, y)],
                closed: false,
                width: desk_layout::NOTE_RULE_WIDTH,
                color: Rgba::BLACK,
                dashes: Vec::new(),
            });
        }
        // The header and footer are drawn as the body is (EST-12).
        let body = page
            .lines
            .iter()
            .map(|line| (line, tagging.and_then(|t| t.body_line(line.paragraph))));
        let notes = page.note_lines.iter().enumerate().map(|(i, line)| {
            let part = page.note_parts.get(i).copied().unwrap_or_default();
            (line, tagging.map(|t| t.note(line.paragraph, part)))
        });
        list.lines(body.chain(untagged(&page.margin_lines)).chain(notes));
        for block in &page.blocks {
            list.block_border(block);
        }
        // The other objects, in front of the text.
        for placed in page
            .objects
            .iter()
            .filter(|o| o.object.wrap != Wrap::Behind && !o.object.anchor.is_master())
        {
            list.items.push(object(placed));
        }
        list
    }

    /// What a page draws over the object `id`, and the line around it: a
    /// movie that plays on the page is between the page and this
    /// (B-124-media AC-10). None when the page does not have the object.
    pub fn over(layout: &DocumentLayout, page: &Page, id: NodeId) -> Option<Self> {
        fn holds(placed: &PlacedObject, id: NodeId) -> bool {
            placed.object.id == id || placed.children.iter().any(|child| holds(child, id))
        }
        // A page draws the objects of its master, those behind the text,
        // the text and the others.
        let layer = |placed: &PlacedObject| match &placed.object {
            object if object.anchor.is_master() => 0,
            object if object.wrap == Wrap::Behind => 1,
            _ => 2,
        };
        let at = page.objects.iter().position(|o| holds(o, id))?;
        let own = &page.objects[at];
        let (mut placed, mut over) = (own.clone(), Vec::new());
        // In a group, the objects of the group that come after it too.
        while placed.object.id != id {
            let mut members = placed.members();
            let at = members.iter().position(|o| holds(o, id))?;
            over.splice(0..0, members.drain(at + 1..));
            placed = members.pop()?;
        }
        // The line around it is that of a rectangle with nothing in it.
        placed.object.kind = ObjectKind::Shape(Shape::Rectangle);
        let style = &mut placed.object.style;
        (style.fill, style.shadow, style.reflection) = (None, None, None);
        (placed.title, placed.caption) = (Vec::new(), Vec::new());
        over.insert(0, placed);
        for placed in &mut over {
            (placed.object.anchor, placed.object.wrap) = (own.object.anchor, own.object.wrap);
        }
        let others = page.objects.iter().enumerate();
        let after =
            others.filter(|(i, o)| layer(o) > layer(own) || layer(o) == layer(own) && *i > at);
        over.extend(after.map(|(_, o)| o.clone()));
        let mut rest = Page {
            background: None,
            objects: over,
            ..page.clone()
        };
        if layer(own) == 1 {
            rest.blocks.iter_mut().for_each(|b| b.background = None);
        }
        if layer(own) == 2 {
            rest.blocks.clear();
            rest.lines.clear();
            rest.margin_lines.clear();
            rest.note_lines.clear();
            rest.note_rule = None;
        }
        Some(Self::from_page(layout, &rest))
    }

    /// Turns a page laid out for vertical text a quarter turn clockwise
    /// onto its paper: the lines laid out from left to right run from top
    /// to bottom, and from the right of the paper to the left. The letters
    /// of Chinese, Japanese and Korean stand upright in them; the others
    /// turn with the line (W071).
    pub(crate) fn turn(&mut self) {
        let paper_width = self.height;
        let items = upright_items(std::mem::take(&mut self.items));
        self.items = vec![Item::Group {
            transform: [0.0, 1.0, -1.0, 0.0, paper_width, 0.0],
            opacity: 1.0,
            items,
        }];
        for link in &mut self.links {
            let (x, y, width, height) = &mut link.rect;
            (*x, *y, *width, *height) = (paper_width - *y - *height, *x, *height, *width);
        }
        for (_, (x, y)) in &mut self.destinations {
            (*x, *y) = (paper_width - *y, *x);
        }
        (self.width, self.height) = (self.height, self.width);
        self.vertical = true;
    }

    /// The items of lines placed on the page: their backgrounds, glyphs,
    /// pictures and lines, each with the elements of its paragraph in a
    /// tagged PDF and when it is read.
    pub(crate) fn lines<'a>(
        &mut self,
        lines: impl Iterator<Item = (&'a PlacedLine, Option<(Path, u32)>)>,
    ) {
        let list = self;
        let (lines, paths): (Vec<&PlacedLine>, Vec<_>) = lines.unzip();
        let mut fills: Vec<_> = lines
            .iter()
            .map(|p| {
                let dy = p.origin.1;
                fill_frames(&p.line.runs, p.top() - dy, p.bottom() - dy)
            })
            .collect();
        spread_fills(&lines, &mut fills);
        // A gradient applied to the entire page runs across the page,
        // whatever text has it (W052).
        if list.width > 0.0 && list.height > 0.0 {
            for (placed, frames) in lines.iter().zip(&mut fills) {
                let (dx, dy) = placed.origin;
                for (run, frame) in placed.line.runs.iter().zip(frames.iter_mut()) {
                    if run.fill_page && frame.is_some() {
                        *frame = Some((-dx, -dy, list.width, list.height));
                    }
                }
            }
        }
        for ((placed, path), frames) in lines.into_iter().zip(paths).zip(fills) {
            let (dx, dy) = placed.origin;
            let start = list.items.len();
            // The backgrounds of runs span the height of the line, as
            // Pages 15.4 draws them (FMT-20, B-020).
            let top = placed.top();
            let bottom = placed.bottom();
            for run in &placed.line.runs {
                if let Some(color) = run.background {
                    list.items.push(Item::Rect {
                        x: run.x + dx,
                        y: top,
                        width: run.advance,
                        height: bottom - top,
                        color,
                    });
                }
            }
            // The shape behind the letters of a drop cap (PXV-06).
            if let Some(cap) = &placed.line.drop_cap_shape {
                let border = cap.shape.border_width.to_pt() as f32;
                list.items.push(Item::Path {
                    path: shape_path(
                        &Shape::RoundedRectangle {
                            radius: desk_model::Length::from_pt(f64::from(cap.radius)),
                        },
                        cap.x + dx,
                        cap.y + dy,
                        cap.width,
                        cap.height,
                    ),
                    fill: Some(Paint::Color(cap.shape.fill)),
                    stroke: (border > 0.0).then(|| PathStroke {
                        width: border,
                        color: cap.shape.border_color,
                        dashes: cap
                            .shape
                            .border_style
                            .dashes(f64::from(border))
                            .into_iter()
                            .map(|d| d as f32)
                            .collect(),
                        brush: cap.shape.border_style.brush(),
                        round: cap.shape.border_style.is_round(),
                    }),
                });
            }
            for (run, frame) in placed.line.runs.iter().zip(frames) {
                if run.glyphs.is_empty() {
                    continue;
                }
                let glyphs: Vec<PlacedGlyph> = run
                    .glyphs
                    .iter()
                    .map(|g| PlacedGlyph {
                        id: g.id,
                        x: g.x + dx,
                        // To a 64th of a point, so that the runs of a line
                        // share one baseline whatever their sums of floats,
                        // and a PDF reads them as one line (OBJ-02).
                        y: ((g.y + dy) * 64.0).round() / 64.0,
                    })
                    .collect();
                if let Some(shadow) = run.shadow {
                    let (sx, sy) = shadow.displacement();
                    let mut color = shadow.color;
                    color.a = (f32::from(color.a) * f32::from(shadow.opacity.min(100)) / 100.0)
                        .round() as u8;
                    list.items.push(Item::Shadow {
                        font: run.font.clone(),
                        size: run.size,
                        color,
                        glyphs: glyphs.clone(),
                        offset: (sx as f32, sy as f32),
                        blur: shadow.blur.to_pt() as f32,
                    });
                }
                list.items.push(Item::Glyphs {
                    font: run.font.clone(),
                    size: run.size,
                    color: run.color,
                    text: run.text.clone(),
                    clusters: run.clusters.clone(),
                    glyphs,
                    // As Pages strokes outlined text, at a hundredth of
                    // its size.
                    outline: run.outline.then_some(run.size / 100.0),
                    paint: run
                        .fill
                        .clone()
                        .zip(frame)
                        .map(|(fill, (x, y, w, h))| fill_paint(fill, (x + dx, y + dy, w, h))),
                });
            }
            if let Some(image) = &placed.line.label_image {
                list.items.push(Item::Image {
                    picture: image.picture.clone(),
                    x: image.x + dx,
                    y: image.y + dy,
                    width: image.width,
                    height: image.height,
                });
            }
            for decoration in &placed.line.decorations {
                let lines = match decoration.style {
                    LineStyle::None => 0,
                    LineStyle::Single => 1,
                    LineStyle::Double => 2,
                };
                for i in 0..lines {
                    list.items.push(Item::Rect {
                        x: decoration.x0 + dx,
                        y: decoration.y + dy + i as f32 * 2.0 * decoration.thickness,
                        width: decoration.x1 - decoration.x0,
                        height: decoration.thickness,
                        color: decoration.color,
                    });
                }
            }
            if let Some((path, order)) = path {
                let drawn = list.items.split_off(start);
                match list.items.last_mut() {
                    // The lines of a paragraph are one piece.
                    Some(Item::Tagged {
                        path: last, items, ..
                    }) if *last == path => {
                        items.extend(drawn);
                    }
                    _ if drawn.is_empty() => {}
                    _ => list.items.push(tagged(Some(path), order, drawn)),
                }
            }
        }
    }

    /// The background of a paragraph: behind its lines, from margin to
    /// margin, and up to the line of a border around it (FMT-20).
    fn block_background(&mut self, block: &PlacedBlock) {
        let Some(color) = block.background else {
            return;
        };
        let border = &block.border;
        let inset = if border.sides == BorderSides::Box {
            border.offset.to_pt() as f32
        } else {
            0.0
        };
        let top = block.text_top - if block.first { inset } else { 0.0 };
        let bottom = block.text_bottom + if block.last { inset } else { 0.0 };
        self.items.push(Item::Rect {
            x: block.left - inset,
            y: top,
            width: block.right - block.left + 2.0 * inset,
            height: bottom - top,
            color,
        });
    }

    /// The rules and border of a paragraph (FMT-21). As Pages draws them, a
    /// rule spans the text column, its edge nearer the text on a whole
    /// point, and a border stands out of the column by the offset.
    fn block_border(&mut self, block: &PlacedBlock) {
        let border = &block.border;
        if border.sides == BorderSides::None {
            return;
        }
        let width = border.width.to_pt() as f32;
        let offset = border.offset.to_pt() as f32;
        let dashes: Vec<f32> = border
            .style
            .dashes(f64::from(width))
            .into_iter()
            .map(|d| d as f32)
            .collect();
        let above = block.first && border.sides.above();
        let below = block.last && border.sides.below();
        let top = block.top.round() + width / 2.0;
        let bottom = (block.text_bottom + offset).round() + width / 2.0;
        let mut stroke = |points: Vec<(f32, f32)>, closed: bool| {
            self.items.push(Item::Stroke {
                points,
                closed,
                width,
                color: border.color,
                dashes: dashes.clone(),
            });
        };
        if border.sides != BorderSides::Box {
            if above {
                stroke(vec![(block.left, top), (block.right, top)], false);
            }
            if below {
                stroke(vec![(block.left, bottom), (block.right, bottom)], false);
            }
            return;
        }
        let x0 = block.left - offset - width / 2.0;
        let x1 = block.right + offset + width / 2.0;
        let y0 = if above { top } else { block.top };
        let y1 = if below { bottom } else { block.bottom };
        match (above, below) {
            (true, true) => stroke(vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)], true),
            (true, false) => stroke(vec![(x0, y1), (x0, y0), (x1, y0), (x1, y1)], false),
            (false, true) => stroke(vec![(x0, y0), (x0, y1), (x1, y1), (x1, y0)], false),
            (false, false) => {
                stroke(vec![(x0, y0), (x0, y1)], false);
                stroke(vec![(x1, y0), (x1, y1)], false);
            }
        }
    }

    /// The display lists of every page of a laid out document.
    pub fn pages(layout: &DocumentLayout) -> Vec<Self> {
        layout
            .pages
            .iter()
            .map(|page| Self::from_page(layout, page))
            .collect()
    }
}

/// The items as part of the elements of `path`, or as they are when there
/// is none, as one item.
fn tagged(path: Option<Path>, order: u32, items: Vec<Item>) -> Item {
    match path {
        Some(path) => Item::Tagged { path, order, items },
        None => Item::Group {
            transform: IDENTITY_TRANSFORM,
            opacity: 1.0,
            items,
        },
    }
}

/// Lines that are in no element, as those of a header.
fn untagged(lines: &[PlacedLine]) -> impl Iterator<Item = (&PlacedLine, Option<(Path, u32)>)> {
    lines.iter().map(|line| (line, None))
}

/// When each object of a page is read among them: from top to bottom, and
/// then from left to right.
fn reading_orders(page: &Page) -> std::collections::HashMap<desk_model::NodeId, u32> {
    let mut objects: Vec<&PlacedObject> = page.objects.iter().collect();
    objects.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    let ids = objects.into_iter().map(|placed| placed.object.id);
    ids.zip(1..).collect()
}

/// How far the middle of the em box of an upright letter is above the
/// baseline, in ems: the ideographic em box runs from 0.12 em below the
/// baseline to 0.88 em above it (W071).
const EM_BOX_MIDDLE: f32 = 0.38;

/// Clusters of glyphs that stand or turn alike: whether they stand, their
/// bytes in the text, their glyphs and the clusters themselves.
type Part = (
    bool,
    std::ops::Range<usize>,
    std::ops::Range<usize>,
    Vec<(u32, u32)>,
);

/// The items of a page of vertical text, with the upright glyphs apart:
/// each stands in its em box, turned a quarter turn counterclockwise
/// against the page, which turns clockwise, with its shadow. The glyphs of
/// objects, inside groups and clips, stand as those of the body (W071).
fn upright_items(items: Vec<Item>) -> Vec<Item> {
    let mut out = Vec::with_capacity(items.len());
    let mut items = items.into_iter().peekable();
    while let Some(item) = items.next() {
        match item {
            // The shadow of glyphs comes just before them, with the same
            // glyphs, and stands with them.
            Item::Shadow { ref glyphs, .. } if matches!(items.peek(), Some(Item::Glyphs { glyphs: next, .. }) if next == glyphs) => {
                if let Some(next) = items.next() {
                    out.extend(upright_glyphs(next, Some(item)));
                }
            }
            Item::Glyphs { .. } => out.extend(upright_glyphs(item, None)),
            Item::Group {
                transform,
                opacity,
                items,
            } => out.push(Item::Group {
                transform,
                opacity,
                items: upright_items(items),
            }),
            Item::Clipped { rect, items } => out.push(Item::Clipped {
                rect,
                items: upright_items(items),
            }),
            Item::Tagged { path, order, items } => {
                out.push(tagged(Some(path), order, upright_items(items)));
            }
            Item::ClippedTo { path, items } => out.push(Item::ClippedTo {
                path,
                items: upright_items(items),
            }),
            other => out.push(other),
        }
    }
    out
}

/// A point turned into a group of upright glyphs, whose transform is
/// `(x, y) -> (y, -x)` (W071).
fn into_upright((x, y): (f32, f32)) -> (f32, f32) {
    (-y, x)
}

/// A paint of upright glyphs, where it was on the page (W071).
fn upright_paint(paint: Paint) -> Paint {
    match paint {
        Paint::Linear { start, end, stops } => Paint::Linear {
            start: into_upright(start),
            end: into_upright(end),
            stops,
        },
        Paint::Radial {
            center,
            radius,
            stops,
        } => Paint::Radial {
            center: into_upright(center),
            radius,
            stops,
        },
        Paint::Image {
            picture,
            rect: (x, y, w, h),
            tile,
            tint,
        } => Paint::Image {
            picture,
            rect: (-y - h, x, h, w),
            tile,
            tint,
        },
        paint @ Paint::Color(_) => paint,
    }
}

/// The glyphs of an item of a page of vertical text, the upright ones
/// apart, each with its part of the shadow of the item when it has one
/// (W071).
fn upright_glyphs(item: Item, shadow: Option<Item>) -> Vec<Item> {
    let Item::Glyphs {
        font,
        size,
        color,
        glyphs,
        text,
        clusters,
        outline,
        paint,
    } = item
    else {
        return shadow.into_iter().chain([item]).collect();
    };
    let upright_cluster = |start: usize| {
        text.get(start..)
            .and_then(|t| t.chars().next())
            .is_some_and(desk_text::upright_in_vertical)
    };
    let mut parts: Vec<Part> = Vec::new();
    let (mut byte, mut glyph) = (0usize, 0usize);
    for &(bytes, count) in &clusters {
        let upright = upright_cluster(byte);
        let (bytes, count) = (bytes as usize, count as usize);
        match parts.last_mut() {
            Some((u, b, g, c)) if *u == upright => {
                b.end = byte + bytes;
                g.end = glyph + count;
                c.push((bytes as u32, count as u32));
            }
            _ => parts.push((
                upright,
                byte..byte + bytes,
                glyph..glyph + count,
                vec![(bytes as u32, count as u32)],
            )),
        }
        byte += bytes;
        glyph += count;
    }
    if parts.iter().all(|(upright, ..)| !upright) || glyph != glyphs.len() {
        return shadow
            .into_iter()
            .chain([Item::Glyphs {
                font,
                size,
                color,
                glyphs,
                text,
                clusters,
                outline,
                paint,
            }])
            .collect();
    }
    let shadow = shadow.and_then(|s| match s {
        Item::Shadow {
            color,
            offset,
            blur,
            ..
        } => Some((color, offset, blur)),
        _ => None,
    });
    let mut out = Vec::new();
    for (upright, bytes, range, clusters) in parts {
        let mut placed = glyphs.get(range).unwrap_or_default().to_vec();
        let part = text.get(bytes).unwrap_or_default().to_owned();
        if upright {
            // Each glyph is placed where the turn puts the middle of its
            // em box on the middle of its cell, a full-width cell of one
            // em.
            for g in &mut placed {
                let middle = (g.x + 0.5 * size, g.y - EM_BOX_MIDDLE * size);
                g.x = -middle.1 - 0.5 * size;
                g.y = middle.0 + EM_BOX_MIDDLE * size;
            }
        }
        let mut items: Vec<Item> = Vec::with_capacity(2);
        if let Some((shadow_color, offset, blur)) = shadow {
            items.push(Item::Shadow {
                font: font.clone(),
                size,
                color: shadow_color,
                glyphs: placed.clone(),
                // Upright glyphs are as they would be across, on the
                // paper: their shadow falls the same way.
                offset,
                blur,
            });
        }
        items.push(Item::Glyphs {
            font: font.clone(),
            size,
            color,
            glyphs: placed,
            text: part,
            clusters,
            outline,
            paint: if upright {
                paint.clone().map(upright_paint)
            } else {
                paint.clone()
            },
        });
        if upright {
            out.push(Item::Group {
                transform: [0.0, -1.0, 1.0, 0.0, 0.0, 0.0],
                opacity: 1.0,
                items,
            });
        } else {
            out.extend(items);
        }
    }
    out
}

impl DisplayList {
    /// An equation alone, as large as it is laid out, for a preview of it
    /// (W104).
    pub fn of_equation(laid: &desk_layout::EquationLayout) -> Self {
        let (width, height) = (laid.drawing.width.max(1.0), laid.drawing.height.max(1.0));
        Self {
            width,
            height,
            items: equation_items(laid, 0.0, 0.0, width, height),
            ..Self::default()
        }
    }

    /// The display list of an object alone, as large as its frame, as the
    /// outline shows it in miniature (TXT-14).
    pub fn of_object(placed: &PlacedObject) -> Self {
        let mut alone = placed.clone();
        alone.x = 0.0;
        alone.y = 0.0;
        Self {
            width: placed.width.max(1.0),
            height: placed.height.max(1.0),
            items: vec![object_item(&alone, None)],
            ..Self::default()
        }
    }
}

/// The items that draw an object, and its title and caption upright
/// above and below it (W122), with the elements they are `around` in a
/// tagged PDF.
fn object_item(placed: &PlacedObject, around: Option<Around>) -> Item {
    let path = around.and_then(|around| around.object(&placed.object));
    let body = object_body_item(placed, around, path.as_ref());
    if placed.title.is_empty() && placed.caption.is_empty() {
        return body;
    }
    let mut list = DisplayList::default();
    list.items.push(body);
    let order = around.map_or(0, |around| around.order);
    let [title, caption] = [0, 1].map(|which| Some((tags::caption(path.as_ref()?, which), order)));
    let title = placed.title.iter().map(|line| (line, title.clone()));
    let caption = placed.caption.iter().map(|line| (line, caption.clone()));
    list.lines(title.chain(caption));
    tagged(None, 0, list.items)
}

/// The items that draw an object: its shape, picture or text, with its
/// rotation, flips and opacity (OBJ-01, OBJ-08, OBJ-13). `path` has its
/// own elements in a tagged PDF.
fn object_body_item(placed: &PlacedObject, around: Option<Around>, path: Option<&Path>) -> Item {
    let object = &placed.object;
    let (x, y, w, h) = (placed.x, placed.y, placed.width, placed.height);
    let mut list = DisplayList::default();
    let style = &object.style;
    let fill = style
        .fill
        .clone()
        .map(|fill| fill_paint(fill, (x, y, w, h)));
    // A picture frame takes the place of the line (OBJ-36).
    let stroke = style
        .stroke
        .filter(|_| style.frame.is_none())
        .map(|stroke| {
            let width = stroke.width.to_pt() as f32;
            PathStroke {
                width,
                color: stroke.color,
                dashes: stroke
                    .style
                    .dashes(f64::from(width))
                    .into_iter()
                    .map(|d| d as f32)
                    .collect(),
                brush: stroke.style.brush(),
                round: stroke.style.is_round(),
            }
        });
    let mut flips = true;
    let order = around.map_or(0, |around| around.order);
    // The elements of the paragraphs of its text.
    let text = around
        .zip(path)
        .and_then(|(around, path)| around.text(object, path));
    let text = text.as_deref();
    let cells = path.filter(|_| match &object.kind {
        ObjectKind::Table(table) => around.is_some_and(|around| around.cells(table)),
        _ => false,
    });
    // What has neither text nor cells is one piece, with all it draws.
    let whole = path.filter(|_| text.is_none() && cells.is_none());
    let line = |line: &PlacedLine| Some((text?.get(line.paragraph)?.1.clone(), order));
    let inline = |placed: &PlacedObject| {
        let around = around
            .zip(text)
            .and_then(|(a, text)| a.line(&placed.object, text));
        object_item(placed, around)
    };
    match &object.kind {
        ObjectKind::Shape(Shape::Line { rising }) => {
            let (y0, y1) = if *rising { (y + h, y) } else { (y, y + h) };
            if let (Some(stroke), Some(model)) = (stroke, style.stroke) {
                list.items.extend(line_items(
                    vec![PathOp::Move(x, y0), PathOp::Line(x + w, y1)],
                    stroke,
                    model.start,
                    model.end,
                ));
            }
        }
        ObjectKind::Shape(shape @ Shape::Connection(_)) => {
            if let (Some(stroke), Some(model)) = (stroke, style.stroke) {
                list.items.extend(line_items(
                    shape_path(shape, x, y, w, h),
                    stroke,
                    model.start,
                    model.end,
                ));
            }
        }
        ObjectKind::Shape(shape) => {
            let path = Item::Path {
                path: shape_path(shape, x, y, w, h),
                fill,
                stroke,
            };
            if placed.lines.is_empty() {
                list.items.push(path);
            } else {
                // The shape is flipped around its center, and its text
                // is not (OBJ-08).
                flips = false;
                let (cx, cy) = placed.center();
                let sx = if object.flip_horizontal { -1.0 } else { 1.0 };
                let sy = if object.flip_vertical { -1.0 } else { 1.0 };
                list.items.push(Item::Group {
                    transform: [sx, 0.0, 0.0, sy, cx - sx * cx, cy - sy * cy],
                    opacity: 1.0,
                    items: vec![path],
                });
                list.lines(placed.lines.iter().map(|l| (l, line(l))));
                // And the objects in its lines (W106).
                list.items.extend(placed.inline.iter().map(inline));
            }
        }
        ObjectKind::Image(picture) => {
            let settings = &object.picture;
            // Where the whole picture lies; the frame shows a part of it
            // when it masks it.
            let rect = settings.mask.map_or((x, y, w, h), |m| {
                (
                    x + m.x.to_pt() as f32,
                    y + m.y.to_pt() as f32,
                    m.width.to_pt() as f32,
                    m.height.to_pt() as f32,
                )
            });
            let image = if !settings.alpha.is_empty()
                || settings.alpha_kept.is_some()
                || !settings.adjust.is_none()
            {
                Item::AdjustedImage {
                    picture: picture.clone(),
                    alpha: settings.alpha.clone(),
                    kept: settings.alpha_kept.clone(),
                    adjust: settings.adjust,
                    rect,
                }
            } else {
                Item::Image {
                    picture: picture.clone(),
                    x: rect.0,
                    y: rect.1,
                    width: rect.2,
                    height: rect.3,
                }
            };
            // The outline of the mask: a rectangle, or the shape of Mask
            // with Shape (OBJ-04).
            let outline = settings
                .mask_shape
                .as_ref()
                .filter(|_| settings.mask.is_some())
                .map(|shape| shape_path(shape, x, y, w, h));
            list.items.push(match (&outline, settings.mask.is_some()) {
                (Some(path), _) => Item::ClippedTo {
                    path: path.clone(),
                    items: vec![image],
                },
                (None, true) => Item::Clipped {
                    rect: (x, y, w, h),
                    items: vec![image],
                },
                (None, false) => image,
            });
            if stroke.is_some() {
                list.items.push(Item::Path {
                    path: outline.unwrap_or_else(|| shape_path(&Shape::Rectangle, x, y, w, h)),
                    fill: None,
                    stroke,
                });
            }
        }
        ObjectKind::TextBox(_) => {
            // Text is never drawn mirrored.
            flips = false;
            if fill.is_some() || stroke.is_some() {
                list.items.push(Item::Path {
                    path: shape_path(&Shape::Rectangle, x, y, w, h),
                    fill,
                    stroke,
                });
            }
            list.lines(
                placed
                    .lines
                    .iter()
                    .filter(|line| placed.shows_line(line))
                    .map(|l| (l, line(l))),
            );
            // And the objects in those lines (W106).
            list.items.extend(
                placed
                    .inline
                    .iter()
                    .filter(|o| o.y + o.height <= y + h + 0.5)
                    .map(inline),
            );
        }
        ObjectKind::Group(_) if object.flip_horizontal || object.flip_vertical => {
            // Each object is flipped, and not its text, as in a shape
            // flipped by itself (OBJ-08, D-154). The turn is that of the
            // whole.
            flips = false;
            let mut upright = placed.clone();
            upright.object.rotation = 0;
            let members = upright.members();
            list.items
                .extend(members.iter().map(|child| object_item(child, around)));
        }
        ObjectKind::Group(_) => {
            let children = placed.children.iter();
            list.items
                .extend(children.map(|child| object_item(child, around)));
        }
        ObjectKind::Table(table) => {
            flips = false;
            if let Some(laid) = &placed.table {
                list.items
                    .extend(table_items(table, laid, x, y, cells, order));
            }
            // And the objects in the lines of its cells (W106).
            let of_cell = |object: &PlacedObject| {
                let (laid, path) = placed.table.as_ref().zip(cells)?;
                let has = |cell: &&desk_layout::CellLayout| {
                    cell.objects.iter().any(|(id, _)| *id == object.object.id)
                };
                let cell = laid.cells.iter().find(has)?;
                Some(tags::cell(path, table, cell.row, cell.col))
            };
            list.items.extend(placed.inline.iter().map(|object| {
                let path = of_cell(object);
                let around = around.zip(path.as_deref());
                object_item(object, around.map(|(a, path)| Around { path, ..a }))
            }));
        }
        ObjectKind::Chart(_) => {
            if fill.is_some() || stroke.is_some() {
                list.items.push(Item::Path {
                    path: shape_path(&Shape::Rectangle, x, y, w, h),
                    fill: fill.clone(),
                    stroke: stroke.clone(),
                });
            }
            if let Some(laid) = &placed.chart {
                list.items.extend(chart_items(laid, x, y));
            }
        }
        ObjectKind::Equation(_) => {
            // Text is never drawn mirrored.
            flips = false;
            if fill.is_some() || stroke.is_some() {
                list.items.push(Item::Path {
                    path: shape_path(&Shape::Rectangle, x, y, w, h),
                    fill: fill.clone(),
                    stroke: stroke.clone(),
                });
            }
            if let Some(laid) = &placed.equation {
                list.items.extend(equation_items(laid, x, y, w, h));
            }
        }
        ObjectKind::Media(media) => {
            match &media.poster {
                Some(poster) if !media.is_sound() => list.items.push(Item::Image {
                    picture: poster.clone(),
                    x,
                    y,
                    width: w,
                    height: h,
                }),
                _ => list.items.extend(media_icon(media.is_sound(), x, y, w, h)),
            }
            if stroke.is_some() {
                list.items.push(Item::Path {
                    path: shape_path(&Shape::Rectangle, x, y, w, h),
                    fill: None,
                    stroke,
                });
            }
        }
        ObjectKind::Model(model) => {
            if fill.is_some() {
                list.items.push(Item::Path {
                    path: shape_path(&Shape::Rectangle, x, y, w, h),
                    fill,
                    stroke: None,
                });
            }
            list.items.push(Item::Model {
                model: model.clone(),
                rect: (x, y, w, h),
            });
            if stroke.is_some() {
                list.items.push(Item::Path {
                    path: shape_path(&Shape::Rectangle, x, y, w, h),
                    fill: None,
                    stroke,
                });
            }
        }
        ObjectKind::Drawing(drawing) => {
            if fill.is_some() {
                list.items.push(Item::Path {
                    path: shape_path(&Shape::Rectangle, x, y, w, h),
                    fill,
                    stroke: None,
                });
            }
            list.items.extend(drawing_items(drawing, (x, y, w, h)));
            if stroke.is_some() {
                list.items.push(Item::Path {
                    path: shape_path(&Shape::Rectangle, x, y, w, h),
                    fill: None,
                    stroke,
                });
            }
        }
        ObjectKind::Gallery(gallery) => {
            list.items
                .extend(gallery_items(gallery, fill, (x, y, w, h)));
            if stroke.is_some() {
                list.items.push(Item::Path {
                    path: shape_path(&Shape::Rectangle, x, y, w, h),
                    fill: None,
                    stroke,
                });
            }
        }
        _ => {}
    }
    if let Some(frame) = style.frame
        && !matches!(&object.kind, ObjectKind::Shape(shape) if shape.is_line())
    {
        list.items.extend(frame_items(frame, (x, y, w, h)));
    }
    // Rotated counterclockwise around the center, and flipped, on a page
    // whose heights go down.
    let (cx, cy) = placed.center();
    let (sin, cos) = (-placed.angle()).sin_cos();
    let sx = if flips && object.flip_horizontal {
        -1.0
    } else {
        1.0
    };
    let sy = if flips && object.flip_vertical {
        -1.0
    } else {
        1.0
    };
    let (xx, yx, xy, yy) = (cos * sx, sin * sx, -sin * sy, cos * sy);
    let transform = [
        xx,
        yx,
        xy,
        yy,
        cx - (xx * cx + xy * cy),
        cy - (yx * cx + yy * cy),
    ];
    let opacity = f32::from(style.opacity.min(100)) / 100.0;
    if let Some(path) = whole {
        list.items = vec![tagged(Some(path.clone()), order, list.items)];
    }
    let object = Item::Group {
        transform,
        opacity: 1.0,
        items: list.items,
    };
    let mut items = Vec::new();
    // The shadow falls on the page the same way however the object is
    // turned, and fades with it.
    if let Some(shadow) = style.shadow {
        let (dx, dy) = shadow.offset_xy();
        let mut color = shadow.color;
        color.a = (u16::from(color.a) * u16::from(shadow.opacity.min(100)) / 100) as u8;
        let upside_down = sy < 0.0;
        let caster = shadow_caster(shadow.kind, &object, transform, (x, y, w, h), upside_down);
        // A curved shadow is softer, and falls as far as it is blurred, so
        // that it shows under the edges that face down and not over the
        // others, as measured in Pages 16.0 (B-115, D-171).
        let (blur, fall) = match (shadow.kind, shadow.blur.to_pt() as f32) {
            (ShadowKind::Curved { .. }, blur) => (blur * 1.3, blur * 1.3),
            (ShadowKind::Drop | ShadowKind::Contact { .. }, blur) => (blur, 0.0),
        };
        items.push(Item::CastShadow {
            items: vec![caster],
            offset: (dx as f32, dy as f32 + fall),
            blur,
            color,
        });
    }
    // The reflection, below the object as it stands on the page.
    if let Some(reflection) = style.reflection.filter(|r| *r > 0) {
        items.push(Item::Reflection {
            items: vec![object.clone()],
            opacity: f32::from(reflection.min(100)) / 100.0,
        });
    }
    if items.is_empty() {
        let Item::Group { items, .. } = object else {
            unreachable!("the object is a group")
        };
        return Item::Group {
            transform,
            opacity,
            items,
        };
    }
    items.push(object);
    Item::Group {
        transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        opacity,
        items,
    }
}

/// What casts the shadow of a kind (B-098): the object itself for a drop
/// shadow; for a contact shadow, the object as it stands on the page laid
/// flat on the ground, its height times the sine of the angle it is seen
/// from, its middle at its foot; for a curved shadow, the object with its
/// foot bent by the curvature, turned as the object is.
fn shadow_caster(
    kind: ShadowKind,
    object: &Item,
    transform: [f32; 6],
    (x, y, w, h): (f32, f32, f32, f32),
    upside_down: bool,
) -> Item {
    match kind.clamped() {
        ShadowKind::Drop => object.clone(),
        ShadowKind::Contact { perspective } => {
            // The top and the foot of the object as it stands.
            let ys = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)]
                .map(|(px, py)| transform[1] * px + transform[3] * py + transform[5]);
            let top = ys.iter().copied().fold(f32::INFINITY, f32::min);
            let foot = ys.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let middle = (top + foot) / 2.0;
            // Seen from the ground itself the shadow would have no height, and
            // a transform with none has no inverse: a sliver at least.
            let k = (perspective as f32 / 100.0).to_radians().sin().max(1e-3);
            Item::Group {
                transform: [1.0, 0.0, 0.0, k, 0.0, foot - middle * k],
                opacity: 1.0,
                items: vec![object.clone()],
            }
        }
        ShadowKind::Curved { curvature } => {
            // The middle of the foot moves down by up to half the height,
            // less towards the sides and none in the upper third, so that the
            // shadow keeps the outline of the object (a star casts a
            // star) with its foot bent.
            // Flipped upside down, the foot on the page is the top of
            // the object, and down on the page is up in the object.
            let mut bend = curvature as f32 / 100.0 * h / 2.0;
            if upside_down {
                bend = -bend;
            }
            let warp = |px: f32, py: f32| {
                let t = ((px - x) / w).clamp(0.0, 1.0);
                let mut s = ((py - y) / h).clamp(0.0, 1.0);
                if upside_down {
                    s = 1.0 - s;
                }
                // None in the upper third and all of it in the lower half, as
                // measured on a star (D-171).
                let low = ((s - 0.3) * 4.0).clamp(0.0, 1.0);
                if t.is_finite() && s.is_finite() {
                    (
                        px,
                        py + bend * 4.0 * t * (1.0 - t) * low * low * (3.0 - 2.0 * low),
                    )
                } else {
                    (px, py)
                }
            };
            let Item::Group { items, .. } = object else {
                unreachable!("the object is a group")
            };
            Item::Group {
                transform,
                opacity: 1.0,
                items: bent_items(items, IDENTITY_TRANSFORM, &warp),
            }
        }
    }
}

const IDENTITY_TRANSFORM: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// How many straight pieces a line or a curve is cut into before it is
/// bent, so that a straight foot curves.
const BEND_PIECES: usize = 16;

/// Items bent by a warp of the points of the object, `m` taking them
/// from where they are drawn to the object (OBJ-37): paths, strokes,
/// pictures and clips are bent; glyphs and 3D objects, whose outlines
/// cannot be, stay as they are.
fn bent_items(items: &[Item], m: [f32; 6], warp: &impl Fn(f32, f32) -> (f32, f32)) -> Vec<Item> {
    let at = |px: f32, py: f32| warp(m[0] * px + m[2] * py + m[4], m[1] * px + m[3] * py + m[5]);
    let solid = |path: Vec<PathOp>| Item::Path {
        path,
        fill: Some(Paint::Color(Rgba::BLACK)),
        stroke: None,
    };
    let rect = |(x, y, w, h): (f32, f32, f32, f32)| {
        bent_path(&shape_path(&Shape::Rectangle, x, y, w, h), &at)
    };
    items
        .iter()
        .map(|item| match item {
            Item::Path { path, fill, stroke } => Item::Path {
                path: bent_path(path, &at),
                fill: fill.clone(),
                stroke: stroke.clone(),
            },
            Item::Stroke {
                points,
                closed,
                width,
                color,
                dashes,
            } => Item::Stroke {
                points: bent_points(points, *closed, &at),
                closed: *closed,
                width: *width,
                color: *color,
                dashes: dashes.clone(),
            },
            Item::Rect {
                x,
                y,
                width,
                height,
                color,
            } => Item::Path {
                path: rect((*x, *y, *width, *height)),
                fill: Some(Paint::Color(*color)),
                stroke: None,
            },
            Item::Image {
                x,
                y,
                width,
                height,
                ..
            } => solid(rect((*x, *y, *width, *height))),
            Item::AdjustedImage { rect: r, .. } => solid(rect(*r)),
            Item::Clipped { rect: r, items } => Item::ClippedTo {
                path: rect(*r),
                items: bent_items(items, m, warp),
            },
            Item::ClippedTo { path, items } => Item::ClippedTo {
                path: bent_path(path, &at),
                items: bent_items(items, m, warp),
            },
            Item::Group {
                transform,
                opacity,
                items,
            } => Item::Group {
                transform: IDENTITY_TRANSFORM,
                opacity: *opacity,
                items: bent_items(items, compose(m, *transform), warp),
            },
            Item::Tagged { items, .. } => tagged(None, 0, bent_items(items, m, warp)),
            other => Item::Group {
                transform: m,
                opacity: 1.0,
                items: vec![other.clone()],
            },
        })
        .collect()
}

/// The points of a stroke bent by `at`, each segment cut into pieces
/// first, as `bent_path` cuts lines; the last point of a closed one goes
/// back to the first.
fn bent_points(
    points: &[(f32, f32)],
    closed: bool,
    at: &impl Fn(f32, f32) -> (f32, f32),
) -> Vec<(f32, f32)> {
    let Some(&first) = points.first() else {
        return Vec::new();
    };
    let mut out = vec![at(first.0, first.1)];
    let back = closed.then_some(first);
    for pair in points.windows(2).map(|p| (p[0], p[1])).chain(
        back.zip(points.last().copied())
            .map(|(first, last)| (last, first)),
    ) {
        let ((ax, ay), (bx, by)) = pair;
        for i in 1..=BEND_PIECES {
            let t = i as f32 / BEND_PIECES as f32;
            out.push(at(ax + (bx - ax) * t, ay + (by - ay) * t));
        }
    }
    if closed {
        // The stroke closes itself: the copy of the first point goes.
        out.pop();
    }
    out
}

/// The affine transform that applies `inner` and then `outer`.
fn compose(outer: [f32; 6], inner: [f32; 6]) -> [f32; 6] {
    let [a, b, c, d, e, f] = outer;
    let [g, h, i, j, k, l] = inner;
    [
        a * g + c * h,
        b * g + d * h,
        a * i + c * j,
        b * i + d * j,
        a * k + c * l + e,
        b * k + d * l + f,
    ]
}

/// A path bent point by point by `at`, its lines and curves cut into
/// pieces first.
fn bent_path(path: &[PathOp], at: &impl Fn(f32, f32) -> (f32, f32)) -> Vec<PathOp> {
    let mut out = Vec::with_capacity(path.len() * BEND_PIECES);
    let (mut start, mut pen) = ((0.0, 0.0), (0.0, 0.0));
    let lerp = |(ax, ay): (f32, f32), (bx, by): (f32, f32), t: f32| {
        (ax + (bx - ax) * t, ay + (by - ay) * t)
    };
    let line = |out: &mut Vec<PathOp>, from: (f32, f32), to: (f32, f32)| {
        for i in 1..=BEND_PIECES {
            let (px, py) = lerp(from, to, i as f32 / BEND_PIECES as f32);
            let (qx, qy) = at(px, py);
            out.push(PathOp::Line(qx, qy));
        }
    };
    for op in path {
        match *op {
            PathOp::Move(px, py) => {
                let (qx, qy) = at(px, py);
                out.push(PathOp::Move(qx, qy));
                (start, pen) = ((px, py), (px, py));
            }
            PathOp::Line(px, py) => {
                line(&mut out, pen, (px, py));
                pen = (px, py);
            }
            PathOp::Curve(x1, y1, x2, y2, px, py) => {
                // Each piece of the curve, cut by de Casteljau, keeps its
                // own control points, bent with it.
                let mut rest = [pen, (x1, y1), (x2, y2), (px, py)];
                for i in 0..BEND_PIECES {
                    let t = 1.0 / (BEND_PIECES - i) as f32;
                    let [p0, p1, p2, p3] = rest;
                    let (a, b, c) = (lerp(p0, p1, t), lerp(p1, p2, t), lerp(p2, p3, t));
                    let (d, e) = (lerp(a, b, t), lerp(b, c, t));
                    let f = lerp(d, e, t);
                    let ((ax, ay), (dx, dy), (fx, fy)) = (at(a.0, a.1), at(d.0, d.1), at(f.0, f.1));
                    out.push(PathOp::Curve(ax, ay, dx, dy, fx, fy));
                    rest = [f, e, c, p3];
                }
                pen = (px, py);
            }
            PathOp::Close => {
                line(&mut out, pen, start);
                out.push(PathOp::Close);
                pen = start;
            }
        }
    }
    out
}

/// A band between two rectangles, the outer one `out` beyond the frame
/// and the inner one `inside` within it: the outer clockwise and the inner
/// the other way, so that the inner one is a hole.
fn band(frame: (f32, f32, f32, f32), out: f32, inside: f32) -> Vec<PathOp> {
    let (x, y, w, h) = frame;
    let (x0, y0, x1, y1) = (x - out, y - out, x + w + out, y + h + out);
    let (i0, j0) = (x + inside, y + inside);
    let (i1, j1) = ((x + w - inside).max(i0), (y + h - inside).max(j0));
    vec![
        PathOp::Move(x0, y0),
        PathOp::Line(x1, y0),
        PathOp::Line(x1, y1),
        PathOp::Line(x0, y1),
        PathOp::Close,
        PathOp::Move(i0, j0),
        PathOp::Line(i0, j1),
        PathOp::Line(i1, j1),
        PathOp::Line(i1, j0),
        PathOp::Close,
    ]
}

/// The color of the frames that are only lines.
const DARK_FRAME: Rgba = Rgba::rgb(0x4d, 0x4d, 0x52);

/// The holes of a stamp or a film above and below a frame, in a border as
/// thick as `d`: as many as fit, spread from side to side.
fn holes(frame: (f32, f32, f32, f32), d: f32) -> Vec<PathOp> {
    /// As the frame of a very long object still has only so many.
    const MOST: f32 = 500.0;
    let (x, y, w, h) = frame;
    let count = (w / d.max(0.1)).floor().clamp(1.0, MOST);
    let step = (w + d) / count;
    let (width, height) = (step * 0.45, d * 0.35);
    let mut path = Vec::new();
    for i in 0..count as u16 {
        let left = x - d / 2.0 + step * f32::from(i) + (step - width) / 2.0;
        for top in [y - d / 2.0, y + h + d / 2.0] {
            let top = top - height / 2.0;
            path.extend(shape_path(&Shape::Rectangle, left, top, width, height));
        }
    }
    path
}

/// The items that draw a picture frame of the library around a frame
/// (OBJ-36), out from its edges.
fn frame_items(frame: PictureFrame, rect: (f32, f32, f32, f32)) -> Vec<Item> {
    let (x, y, w, h) = rect;
    let d = frame.width().to_pt() as f32;
    let fill = |path: Vec<PathOp>, paint: Paint| Item::Path {
        path,
        fill: Some(paint),
        stroke: None,
    };
    let line = |at: f32, width: f32, color: Rgba| Item::Path {
        path: shape_path(
            &Shape::Rectangle,
            x - at,
            y - at,
            w + 2.0 * at,
            h + 2.0 * at,
        ),
        fill: None,
        stroke: Some(PathStroke {
            width,
            color,
            dashes: Vec::new(),
            brush: None,
            round: false,
        }),
    };
    // Lit from the top left, across the band.
    let across = |stops: &[(f32, Rgba)]| Paint::Linear {
        start: (x - d, y - d),
        end: (x + w + d, y + h + d),
        stops: stops.to_vec(),
    };
    let mut items = Vec::new();
    match frame.style {
        FrameStyle::Photo | FrameStyle::Tape => {
            // A soft shadow below and right of the print.
            let s = (d / 4.0).max(1.0);
            // Only beyond the print, which it falls from.
            let mut shadow = band((x + s, y + s, w, h), d, 0.0);
            shadow.truncate(5);
            shadow.extend(
                band((x - d, y - d, w + 2.0 * d, h + 2.0 * d), 0.0, 0.0)[5..]
                    .iter()
                    .copied(),
            );
            items.push(fill(
                shadow,
                Paint::Color(Rgba {
                    a: 40,
                    ..Rgba::BLACK
                }),
            ));
            items.push(fill(band(rect, d, 0.0), Paint::Color(Rgba::WHITE)));
            items.push(line(d, 0.5, Rgba::rgb(0xb0, 0xb0, 0xb0)));
            items.push(line(0.0, 0.5, Rgba::rgb(0xd0, 0xd0, 0xd0)));
            if frame.style == FrameStyle::Tape {
                // A strip across each top corner, along its diagonal.
                let tape = Rgba {
                    a: 170,
                    ..Rgba::rgb(0xf3, 0xe9, 0xc6)
                };
                let (half_long, half_wide) = (d * 2.0, d * 0.8);
                let r = std::f32::consts::FRAC_1_SQRT_2;
                for (cx, cy, dir) in [
                    (x - d / 2.0, y - d / 2.0, 1.0),
                    (x + w + d / 2.0, y - d / 2.0, -1.0),
                ] {
                    let (ax, ay) = (dir * r, -r);
                    let (nx, ny) = (-ay, ax);
                    let corner = |a: f32, b: f32| (cx + ax * a + nx * b, cy + ay * a + ny * b);
                    let points = [
                        corner(-half_long, -half_wide),
                        corner(half_long, -half_wide),
                        corner(half_long, half_wide),
                        corner(-half_long, half_wide),
                    ];
                    let mut path = vec![PathOp::Move(points[0].0, points[0].1)];
                    path.extend(points[1..].iter().map(|p| PathOp::Line(p.0, p.1)));
                    path.push(PathOp::Close);
                    items.push(fill(path, Paint::Color(tape)));
                }
            }
        }
        FrameStyle::Gallery => {
            let edge = (d * 0.15).max(1.0);
            items.push(fill(band(rect, d, 0.0), Paint::Color(Rgba::WHITE)));
            items.push(fill(
                band(rect, d, -(d - edge)),
                Paint::Color(Rgba::rgb(0x1a, 0x1a, 0x1a)),
            ));
            items.push(line(0.0, 0.75, Rgba::rgb(0xc8, 0xc8, 0xc8)));
        }
        FrameStyle::Classic => {
            let gold = (d * 0.18).max(1.0);
            items.push(fill(
                band(rect, d, -gold),
                across(&[
                    (0.0, Rgba::rgb(0x7a, 0x4a, 0x24)),
                    (0.45, Rgba::rgb(0x4a, 0x2a, 0x12)),
                    (1.0, Rgba::rgb(0x2e, 0x18, 0x0a)),
                ]),
            ));
            items.push(fill(
                band(rect, gold, 0.0),
                across(&[
                    (0.0, Rgba::rgb(0xf0, 0xd0, 0x7a)),
                    (1.0, Rgba::rgb(0xa8, 0x80, 0x30)),
                ]),
            ));
            items.push(line(d, 0.75, Rgba::rgb(0x1e, 0x0e, 0x04)));
        }
        FrameStyle::Metal => {
            items.push(fill(
                band(rect, d, 0.0),
                across(&[
                    (0.0, Rgba::rgb(0xf4, 0xf4, 0xf4)),
                    (0.35, Rgba::rgb(0xa8, 0xa8, 0xa8)),
                    (0.6, Rgba::rgb(0xe0, 0xe0, 0xe0)),
                    (1.0, Rgba::rgb(0x80, 0x80, 0x80)),
                ]),
            ));
            items.push(line(d, 0.75, Rgba::rgb(0x60, 0x60, 0x60)));
            items.push(line(0.0, 0.75, Rgba::rgb(0x50, 0x50, 0x50)));
        }
        FrameStyle::Thin => items.push(fill(band(rect, d, 0.0), Paint::Color(DARK_FRAME))),
        FrameStyle::Double => {
            items.push(fill(band(rect, d, 0.0), Paint::Color(Rgba::WHITE)));
            items.push(fill(band(rect, d, -d * 0.65), Paint::Color(DARK_FRAME)));
            items.push(fill(band(rect, d * 0.25, 0.0), Paint::Color(DARK_FRAME)));
        }
        FrameStyle::Oak => {
            items.push(fill(
                band(rect, d, 0.0),
                across(&[
                    (0.0, Rgba::rgb(0xcb, 0xa0, 0x6c)),
                    (0.5, Rgba::rgb(0xb8, 0x8c, 0x5c)),
                    (1.0, Rgba::rgb(0x98, 0x6f, 0x43)),
                ]),
            ));
            items.push(line(d, 0.75, Rgba::rgb(0x80, 0x5b, 0x34)));
            items.push(line(0.0, 0.75, Rgba::rgb(0x80, 0x5b, 0x34)));
        }
        FrameStyle::Walnut => {
            let mat = d * 0.35;
            items.push(fill(
                band(rect, d, -mat),
                across(&[
                    (0.0, Rgba::rgb(0x66, 0x45, 0x32)),
                    (0.5, Rgba::rgb(0x54, 0x38, 0x29)),
                    (1.0, Rgba::rgb(0x3c, 0x26, 0x1b)),
                ]),
            ));
            items.push(fill(band(rect, mat, 0.0), Paint::Color(Rgba::WHITE)));
            items.push(line(0.0, 0.5, Rgba::rgb(0xc8, 0xc8, 0xc8)));
        }
        FrameStyle::Linen => {
            let edge = d * 0.15;
            items.push(fill(
                band(rect, d, -edge),
                Paint::Color(Rgba::rgb(0xeb, 0xe3, 0xd4)),
            ));
            items.push(fill(band(rect, edge, 0.0), Paint::Color(Rgba::WHITE)));
            items.push(line(d, 0.5, Rgba::rgb(0xcf, 0xc5, 0xb2)));
        }
        FrameStyle::Stamp => {
            items.push(fill(band(rect, d, 0.0), Paint::Color(Rgba::WHITE)));
            items.push(line(d, 0.5, Rgba::rgb(0xd0, 0xd0, 0xd0)));
            let holes = holes(rect, d);
            items.push(fill(holes, Paint::Color(Rgba::rgb(0xbf, 0xc4, 0xcc))));
        }
        FrameStyle::Film => {
            let film = Paint::Color(Rgba::rgb(0x21, 0x21, 0x24));
            items.push(fill(band(rect, d, 0.0), film));
            let holes = holes(rect, d);
            items.push(fill(holes, Paint::Color(Rgba::rgb(0xed, 0xed, 0xf0))));
        }
        FrameStyle::Corners => {
            items.push(fill(
                band(rect, d, 0.0),
                Paint::Color(Rgba::rgb(0xdb, 0xde, 0xe3)),
            ));
            let size = d * 1.6;
            for left in [x - d, x + w + d - size] {
                for top in [y - d, y + h + d - size] {
                    items.push(fill(
                        shape_path(&Shape::Ellipse, left, top, size, size),
                        Paint::Color(Rgba::rgb(0x40, 0x40, 0x47)),
                    ));
                }
            }
        }
        FrameStyle::Rounded => {
            // Round outside and square around the object.
            let radius = desk_model::Length::from_pt(f64::from(d) * 1.75);
            let (width, height) = (w + 2.0 * d, h + 2.0 * d);
            let round = Shape::RoundedRectangle { radius };
            let mut path = shape_path(&round, x - d, y - d, width, height);
            path.extend(band(rect, d, 0.0).drain(5..));
            items.push(fill(path, Paint::Color(Rgba::rgb(0x35, 0x84, 0xe4))));
        }
    }
    items
}

/// The items that draw a line along an open path with its ends (OBJ-10):
/// the line stops short of a filled arrowhead, which ends where the line
/// would, and at the outline of an open one.
fn line_items(
    mut path: Vec<PathOp>,
    stroke: PathStroke,
    start: LineEnd,
    end: LineEnd,
) -> Vec<Item> {
    // The way out of each end, along the curve when it is bent.
    let unit = |from: (f32, f32), to: (f32, f32)| {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let length = (dx * dx + dy * dy).sqrt();
        if length > 0.0 {
            (dx / length, dy / length)
        } else {
            (1.0, 0.0)
        }
    };
    // The points of a piece: the first after its start, the last before
    // its end, and its end.
    let points = |op: &PathOp| match *op {
        PathOp::Move(x, y) | PathOp::Line(x, y) => Some((None, (x, y))),
        PathOp::Curve(ax, ay, bx, by, x, y) => Some((Some(((ax, ay), (bx, by))), (x, y))),
        PathOp::Close => None,
    };
    let [Some(first), Some(second), Some(before), Some(last)] = [
        path.first(),
        path.get(1),
        path.len().checked_sub(2).and_then(|i| path.get(i)),
        path.last(),
    ]
    .map(|op| op.and_then(points)) else {
        return Vec::new();
    };
    let (from, to) = (first.1, last.1);
    let start_way = unit(from, second.0.map_or(second.1, |(c, _)| c));
    let end_way = unit(last.0.map_or(before.1, |(_, c)| c), to);
    // As large as Pages draws them beside a line of a width.
    let size = (stroke.width * 3.0).max(6.0);
    let mut items = Vec::new();
    let mut ends = |at: (f32, f32), dir: (f32, f32), kind: LineEnd| -> (f32, f32) {
        use PathOp::{Close, Curve, Line, Move};
        let (px, py) = (-dir.1, dir.0);
        let back = |d: f32| (at.0 - dir.0 * d, at.1 - dir.1 * d);
        let filled = |path| Item::Path {
            path,
            fill: Some(Paint::Color(stroke.color)),
            stroke: None,
        };
        // An outline that the line stops at, so that nothing shows in it.
        let outlined = |path, stroke| Item::Path {
            path,
            fill: None,
            stroke: Some(stroke),
        };
        // Points along the way out of the end and aside from it, in halves
        // of its size.
        let polygon = |points: &[(f32, f32)]| {
            let half = size / 2.0;
            let corner = |&(along, aside): &(f32, f32)| {
                (
                    at.0 + (dir.0 * along + px * aside) * half,
                    at.1 + (dir.1 * along + py * aside) * half,
                )
            };
            let corners = points.iter().map(corner).enumerate();
            corners
                .map(|(i, (x, y))| if i == 0 { Move(x, y) } else { Line(x, y) })
                .chain([Close])
                .collect::<Vec<_>>()
        };
        let plain = PathStroke {
            dashes: Vec::new(),
            brush: None,
            round: false,
            ..stroke.clone()
        };
        match kind {
            LineEnd::None => at,
            LineEnd::Arrow => {
                items.push(filled(polygon(&[(0.0, 0.0), (-3.0, 1.0), (-3.0, -1.0)])));
                back(size * 1.5 - stroke.width / 2.0)
            }
            LineEnd::NotchedArrow => {
                items.push(filled(polygon(&[
                    (0.0, 0.0),
                    (-3.0, 1.0),
                    (-2.1, 0.0),
                    (-3.0, -1.0),
                ])));
                back(size - stroke.width / 2.0)
            }
            LineEnd::ReversedArrow => {
                items.push(filled(polygon(&[(-3.0, 0.0), (0.0, 1.0), (0.0, -1.0)])));
                // Where the arrow is as wide as the line.
                back(size)
            }
            LineEnd::Diamond => {
                items.push(filled(polygon(&[
                    (1.0, 0.0),
                    (0.0, 1.0),
                    (-1.0, 0.0),
                    (0.0, -1.0),
                ])));
                at
            }
            LineEnd::OpenArrow => {
                let base = back(size * 1.5);
                items.push(Item::Path {
                    path: vec![
                        Move(base.0 + px * size / 2.0, base.1 + py * size / 2.0),
                        Line(at.0, at.1),
                        Line(base.0 - px * size / 2.0, base.1 - py * size / 2.0),
                    ],
                    fill: None,
                    stroke: Some(plain),
                });
                at
            }
            LineEnd::Circle | LineEnd::OpenCircle => {
                let r = size / 2.0;
                let k = r * KAPPA;
                let (cx, cy) = at;
                let circle = vec![
                    Move(cx + r, cy),
                    Curve(cx + r, cy + k, cx + k, cy + r, cx, cy + r),
                    Curve(cx - k, cy + r, cx - r, cy + k, cx - r, cy),
                    Curve(cx - r, cy - k, cx - k, cy - r, cx, cy - r),
                    Curve(cx + k, cy - r, cx + r, cy - k, cx + r, cy),
                    Close,
                ];
                if kind == LineEnd::Circle {
                    items.push(filled(circle));
                    at
                } else {
                    items.push(outlined(circle, plain));
                    back(r)
                }
            }
            LineEnd::Square | LineEnd::OpenSquare => {
                let square = polygon(&[(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]);
                if kind == LineEnd::Square {
                    items.push(filled(square));
                    at
                } else {
                    items.push(outlined(square, plain));
                    back(size / 2.0)
                }
            }
            LineEnd::Bar => {
                items.push(Item::Path {
                    path: vec![
                        Move(at.0 + px * size / 2.0, at.1 + py * size / 2.0),
                        Line(at.0 - px * size / 2.0, at.1 - py * size / 2.0),
                    ],
                    fill: None,
                    stroke: Some(plain),
                });
                at
            }
        }
    };
    let a = ends(from, (-start_way.0, -start_way.1), start);
    let b = ends(to, end_way, end);
    path[0] = PathOp::Move(a.0, a.1);
    if let Some(PathOp::Line(x, y) | PathOp::Curve(_, _, _, _, x, y)) = path.last_mut() {
        (*x, *y) = b;
    }
    let mut out = vec![Item::Path {
        path,
        fill: None,
        stroke: Some(stroke),
    }];
    out.extend(items);
    out
}

/// The path of a line drawn freehand through points, smoothed: a curve
/// through the middles of its pieces, with each point as its handle.
fn smooth_path(points: &[(f32, f32)]) -> Vec<PathOp> {
    let mut path = Vec::with_capacity(points.len() + 2);
    let Some(&(x0, y0)) = points.first() else {
        return path;
    };
    path.push(PathOp::Move(x0, y0));
    if points.len() < 3 {
        path.extend(points[1..].iter().map(|&(x, y)| PathOp::Line(x, y)));
        if points.len() == 1 {
            // A dot: a line as long as nothing, drawn with its round ends.
            path.push(PathOp::Line(x0 + 0.01, y0));
        }
        return path;
    }
    let mut from = (x0, y0);
    for pair in points[1..].windows(2) {
        let (p, next) = (pair[0], pair[1]);
        let to = ((p.0 + next.0) / 2.0, (p.1 + next.1) / 2.0);
        // The quadratic curve from `from` to `to` round `p`, as a cubic.
        path.push(PathOp::Curve(
            from.0 + 2.0 / 3.0 * (p.0 - from.0),
            from.1 + 2.0 / 3.0 * (p.1 - from.1),
            to.0 + 2.0 / 3.0 * (p.0 - to.0),
            to.1 + 2.0 / 3.0 * (p.1 - to.1),
            to.0,
            to.1,
        ));
        from = to;
    }
    let &(xn, yn) = points.last().unwrap_or(&(x0, y0));
    path.push(PathOp::Line(xn, yn));
    path
}

/// A colour with its opacity taken down to a share of it.
fn faded(color: Rgba, share: f32) -> Rgba {
    Rgba {
        a: (f32::from(color.a) * share).round() as u8,
        ..color
    }
}

/// A drawing (W117): its lines and fills from the first to the last, in
/// its frame. A pen draws a smooth line with round ends; a pencil a
/// thinner, lighter line with the grain of chalk over it; a crayon a
/// light, waxy line with the grain of chalk at its full width, as the
/// brushes of the artistic lines draw it (B-044); a fill fills the area
/// of its points, along the curve its line takes.
pub fn drawing_items(
    drawing: &desk_model::Drawing,
    (x, y, w, h): (f32, f32, f32, f32),
) -> Vec<Item> {
    use desk_model::{Brush, DrawingTool};
    let mut items = Vec::new();
    for stroke in drawing.strokes.iter() {
        let points: Vec<(f32, f32)> = stroke
            .points_in(f64::from(w), f64::from(h))
            .into_iter()
            .map(|(px, py)| (x + px as f32, y + py as f32))
            .collect();
        if points.is_empty() {
            continue;
        }
        let width = stroke.width.to_pt() as f32;
        let path = smooth_path(&points);
        let line = |width: f32, color: Rgba, brush: Option<Brush>| Item::Path {
            path: path.clone(),
            fill: None,
            stroke: Some(PathStroke {
                width,
                color,
                dashes: Vec::new(),
                brush,
                round: brush.is_none(),
            }),
        };
        match stroke.tool {
            DrawingTool::Pen => items.push(line(width, stroke.color, None)),
            DrawingTool::Pencil => {
                items.push(line(width * 0.6, faded(stroke.color, 0.55), None));
                items.push(line(width, faded(stroke.color, 0.8), Some(Brush::Chalk)));
            }
            DrawingTool::Crayon => {
                items.push(line(width * 0.85, faded(stroke.color, 0.35), None));
                items.push(line(width, stroke.color, Some(Brush::Chalk)));
            }
            DrawingTool::Fill => {
                let mut path = path;
                path.push(PathOp::Close);
                items.push(Item::Path {
                    path,
                    fill: Some(Paint::Color(stroke.color)),
                    stroke: None,
                });
            }
        }
    }
    items
}

/// An image gallery (W111): the picture shown, at its size and its place
/// in the frame, over the fill of the object; a light gray frame while it
/// has no pictures yet.
fn gallery_items(
    gallery: &desk_model::Gallery,
    fill: Option<Paint>,
    (x, y, w, h): (f32, f32, f32, f32),
) -> Vec<Item> {
    let mut items = Vec::new();
    let back = match (&fill, gallery.shown_image()) {
        (Some(fill), _) => Some(fill.clone()),
        (None, None) => Some(Paint::Color(Rgba::rgb(0xde, 0xe0, 0xe3))),
        (None, Some(_)) => None,
    };
    if let Some(back) = back {
        items.push(Item::Path {
            path: shape_path(&Shape::Rectangle, x, y, w, h),
            fill: Some(back),
            stroke: None,
        });
    }
    if let Some(image) = gallery.shown_image() {
        let (ix, iy, iw, ih) = image
            .place
            .area(&image.picture, (f64::from(w), f64::from(h)));
        items.push(Item::Clipped {
            rect: (x, y, w, h),
            items: vec![Item::Image {
                picture: image.picture.clone(),
                x: x + ix as f32,
                y: y + iy as f32,
                width: iw as f32,
                height: ih as f32,
            }],
        });
    }
    items
}

/// The part of half the side of a sound that its round button takes: the
/// ring of a selected one is around it, in the frame.
pub const SOUND_BUTTON: f32 = 0.8;

/// What stands for a movie without a poster frame, or for a sound: a dark
/// frame with a triangle, or a round dark button with a speaker (OBJ-18, B-124-media AC-13).
fn media_icon(sound: bool, x: f32, y: f32, w: f32, h: f32) -> Vec<Item> {
    use PathOp::{Close, Curve, Line, Move};
    let filled = |path, color| Item::Path {
        path,
        fill: Some(Paint::Color(color)),
        stroke: None,
    };
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    if !sound {
        let r = w.min(h) * 0.18;
        return vec![
            filled(
                shape_path(&Shape::Rectangle, x, y, w, h),
                Rgba::rgb(0x2b, 0x2b, 0x2b),
            ),
            filled(
                vec![
                    Move(cx - r * 0.6, cy - r),
                    Line(cx + r, cy),
                    Line(cx - r * 0.6, cy + r),
                    Close,
                ],
                Rgba::rgb(0xee, 0xee, 0xee),
            ),
        ];
    }
    let r = w.min(h) / 2.0 * SOUND_BUTTON;
    let at = |dx: f32, dy: f32| (cx + dx * r, cy + dy * r);
    let line = |dx, dy| {
        let (x, y) = at(dx, dy);
        Line(x, y)
    };
    let wave = |dx: f32, dy: f32| {
        let ((x0, y0), (x1, y1), (x2, y2)) =
            (at(dx, -dy), at(dx + dy * 0.6, -dy * 0.4), at(dx, dy));
        Item::Path {
            path: vec![Move(x0, y0), Curve(x1, y1, x1, 2.0 * cy - y1, x2, y2)],
            fill: None,
            stroke: Some(PathStroke {
                width: r * 0.09,
                color: Rgba::WHITE,
                dashes: Vec::new(),
                brush: None,
                round: false,
            }),
        }
    };
    let (sx, sy) = at(-0.5, -0.18);
    vec![
        filled(
            shape_path(&Shape::Ellipse, cx - r, cy - r, 2.0 * r, 2.0 * r),
            Rgba::rgb(0x46, 0x46, 0x48),
        ),
        filled(
            vec![
                Move(sx, sy),
                line(-0.24, -0.18),
                line(0.08, -0.44),
                line(0.08, 0.44),
                line(-0.24, 0.18),
                line(-0.5, 0.18),
                Close,
            ],
            Rgba::WHITE,
        ),
        wave(0.24, 0.2),
        wave(0.36, 0.34),
    ]
}

/// How far the control points of a Bézier curve that draws a quarter of a
/// circle are from its ends, for a radius of one.
const KAPPA: f32 = 0.552_284_8;

/// The path of a shape in a frame.
pub fn shape_path(shape: &Shape, x: f32, y: f32, w: f32, h: f32) -> Vec<PathOp> {
    shape
        .outline(f64::from(w), f64::from(h))
        .into_iter()
        .map(|segment| segment.moved(|px, py| (x + px as f32, y + py as f32)))
        .collect()
}

/// The lines of text of a table or a chart, moved from its frame onto the
/// page.
fn moved_lines(lines: &[PlacedLine], dx: f32, dy: f32) -> Vec<PlacedLine> {
    lines
        .iter()
        .map(|l| PlacedLine {
            origin: (l.origin.0 + dx, l.origin.1 + dy),
            ..l.clone()
        })
        .collect()
}

/// What a table draws: the fills of its cells, their borders and their
/// text, at a place on the page (TAB-04, TAB-14, TAB-20, TAB-25), each
/// cell an element of the table of `path` in a tagged PDF.
fn table_items(
    table: &desk_model::Table,
    laid: &desk_layout::TableLayout,
    x: f32,
    y: f32,
    path: Option<&Path>,
    order: u32,
) -> Vec<Item> {
    let mut list = DisplayList::default();
    for cell in &laid.cells {
        if let Some(color) = cell.fill {
            let (cx, cy, cw, ch) = cell.rect;
            list.items.push(Item::Rect {
                x: x + cx,
                y: y + cy,
                width: cw,
                height: ch,
                color,
            });
        }
    }
    // The borders, by segment, but those inside merged cells.
    let inside = |r: u32, c: u32, horizontal: bool| {
        table.merges().iter().any(|m| {
            if horizontal {
                r > m.row && r < m.row_end() && c >= m.col && c < m.col_end()
            } else {
                c > m.col && c < m.col_end() && r >= m.row && r < m.row_end()
            }
        })
    };
    let stroke = |b: desk_model::table::Border, a: (f32, f32), z: (f32, f32)| {
        let width = b.width as f32 / 1000.0;
        Item::Stroke {
            points: vec![a, z],
            closed: false,
            width,
            color: b.color,
            dashes: match b.style {
                desk_model::table::LineStyle::Solid => Vec::new(),
                desk_model::table::LineStyle::Dashed => {
                    vec![2.0 * width.max(0.5), 2.0 * width.max(0.5)]
                }
                desk_model::table::LineStyle::Dotted => vec![width.max(0.5), width.max(0.5)],
            },
        }
    };
    for r in 0..=table.rows() {
        for c in 0..table.cols() {
            if let Some(b) = table.h_border(r, c)
                && !inside(r, c, true)
                && b.width > 0
            {
                let yy = y + laid.rows[r as usize];
                list.items.push(stroke(
                    b,
                    (x + laid.col_x(c as usize), yy),
                    (x + laid.col_x(c as usize + 1), yy),
                ));
            }
        }
    }
    for r in 0..table.rows() {
        for c in 0..=table.cols() {
            if let Some(b) = table.v_border(r, c)
                && !inside(r, c, false)
                && b.width > 0
            {
                let xx = x + laid.col_x(c as usize);
                list.items.push(stroke(
                    b,
                    (xx, y + laid.rows[r as usize]),
                    (xx, y + laid.rows[r as usize + 1]),
                ));
            }
        }
    }
    for cell in &laid.cells {
        let (cx, cy, cw, ch) = cell.rect;
        let lines = moved_lines(&cell.lines, x, y);
        let path = path.map(|path| tags::cell(path, table, cell.row, cell.col));
        // An empty cell is one too, so that those after it keep their
        // columns.
        if lines.is_empty() && path.is_some() {
            list.items.push(tagged(path.clone(), order, Vec::new()));
        }
        let path = path.map(|path| (path, order));
        let lines = lines.iter().map(|line| (line, path.clone()));
        if cell.overflow {
            list.items.push(Item::Clipped {
                rect: (x + cx, y + cy, cw, ch),
                items: {
                    let mut inner = DisplayList::default();
                    inner.lines(lines);
                    inner.items
                },
            });
            // The + mark of text that does not fit (TAB-20).
            let (mx, my) = (x + cx + cw - 7.0, y + cy + ch - 7.0);
            let mark = Rgba::rgb(0x77, 0x76, 0x7b);
            list.items.push(Item::Rect {
                x: mx,
                y: my,
                width: 6.0,
                height: 6.0,
                color: Rgba::WHITE,
            });
            list.items.push(Item::Stroke {
                points: vec![
                    (mx, my),
                    (mx + 6.0, my),
                    (mx + 6.0, my + 6.0),
                    (mx, my + 6.0),
                ],
                closed: true,
                width: 0.5,
                color: mark,
                dashes: Vec::new(),
            });
            list.items.push(Item::Rect {
                x: mx + 1.5,
                y: my + 2.75,
                width: 3.0,
                height: 0.5,
                color: mark,
            });
            list.items.push(Item::Rect {
                x: mx + 2.75,
                y: my + 1.5,
                width: 0.5,
                height: 3.0,
                color: mark,
            });
        } else {
            list.lines(lines);
        }
    }
    let name = moved_lines(&laid.name, x, y);
    let path = path.map(|path| (tags::caption(path, 2), order));
    list.lines(name.iter().map(|line| (line, path.clone())));
    // Outline Table Title: a thin line around the name (PXV-15).
    if let Some((nx, ny, nw, nh)) = laid.name_outline {
        let (left, top) = (x + nx + 0.5, y + ny + 0.5);
        let (right, bottom) = (x + nx + nw - 0.5, y + ny + nh - 0.5);
        list.items.push(Item::Stroke {
            points: vec![(left, top), (right, top), (right, bottom), (left, bottom)],
            closed: true,
            width: 1.0,
            color: Rgba::rgb(0, 0, 0),
            dashes: Vec::new(),
        });
    }
    list.items
}

fn chart_paint(paint: &desk_model::chart::SeriesFill, bounds: (f32, f32, f32, f32)) -> Paint {
    match paint {
        desk_model::chart::SeriesFill::Color(c) => Paint::Color(*c),
        desk_model::chart::SeriesFill::Gradient(a, b) => Paint::Linear {
            start: (bounds.0, bounds.1),
            end: (bounds.0, bounds.3),
            stops: vec![(0.0, *a), (1.0, *b)],
        },
        desk_model::chart::SeriesFill::Texture(t) => Paint::Linear {
            // The grain of a texture, as bands of its two colors.
            start: (bounds.0, bounds.1),
            end: (bounds.2, bounds.3),
            stops: (0..=8)
                .map(|i| {
                    let c = if i % 2 == 0 { t.base() } else { t.grain() };
                    (i as f32 / 8.0, c)
                })
                .collect(),
        },
    }
}

/// What an equation draws, scaled into its frame at a place on the page
/// (W104).
fn equation_items(laid: &desk_layout::EquationLayout, x: f32, y: f32, w: f32, h: f32) -> Vec<Item> {
    let (scale, dx, dy) = laid.fit(w, h);
    let mut items = Vec::new();
    let mut labels = laid.labels.iter();
    for mark in &laid.drawing.marks {
        match mark {
            desk_math::Mark::Text { .. } => {
                let Some(label) = labels.next() else { continue };
                let mut list = DisplayList::default();
                list.lines(untagged(&moved_lines(&label.lines, label.at.0, label.at.1)));
                items.extend(list.items);
            }
            desk_math::Mark::Rule {
                x,
                y,
                width,
                height,
                color,
            } => items.push(Item::Path {
                path: shape_path(&Shape::Rectangle, *x, *y, *width, *height),
                fill: Some(Paint::Color(Rgba::rgb(color[0], color[1], color[2]))),
                stroke: None,
            }),
            desk_math::Mark::Stroke {
                points,
                width,
                color,
            } => items.push(Item::Stroke {
                points: points.clone(),
                closed: false,
                width: *width,
                color: Rgba::rgb(color[0], color[1], color[2]),
                dashes: Vec::new(),
            }),
        }
    }
    vec![Item::Group {
        transform: [scale, 0.0, 0.0, scale, x + dx, y + dy],
        opacity: 1.0,
        items,
    }]
}

/// What a chart draws, at a place on the page (GRF-01).
fn chart_items(laid: &desk_layout::ChartLayout, x: f32, y: f32) -> Vec<Item> {
    use desk_model::chart::Mark;
    let mut items = Vec::new();
    let mut labels = laid.labels.iter();
    for mark in &laid.drawing.marks {
        match mark {
            Mark::Shape {
                path,
                fill,
                stroke,
                opacity,
                shadow,
            } => {
                let ops: Vec<PathOp> = path
                    .iter()
                    .map(|op| op.moved(|a, b| (x + a, y + b)))
                    .collect();
                let points: Vec<(f32, f32)> = ops
                    .iter()
                    .filter_map(|op| match *op {
                        PathOp::Move(a, b)
                        | PathOp::Line(a, b)
                        | PathOp::Curve(_, _, _, _, a, b) => Some((a, b)),
                        PathOp::Close => None,
                    })
                    .collect();
                let bounds = points
                    .iter()
                    .fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| {
                        (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))
                    });
                let item = Item::Path {
                    path: ops,
                    fill: fill.as_ref().map(|f| chart_paint(f, bounds)),
                    stroke: stroke.as_ref().map(|(w, c, d)| PathStroke {
                        width: *w,
                        color: *c,
                        dashes: d.clone(),
                        brush: None,
                        round: false,
                    }),
                };
                if *shadow {
                    items.push(Item::CastShadow {
                        items: vec![item.clone()],
                        offset: (2.0, 2.0),
                        blur: 3.0,
                        color: Rgba {
                            a: 96,
                            ..Rgba::BLACK
                        },
                    });
                }
                if *opacity < 1.0 {
                    items.push(Item::Group {
                        transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                        opacity: *opacity,
                        items: vec![item],
                    });
                } else {
                    items.push(item);
                }
            }
            Mark::Text { .. } => {
                let Some(label) = labels.next() else { continue };
                let (ax, ay) = (x + label.at.0, y + label.at.1);
                let lines = moved_lines(&label.lines, ax, ay);
                let mut list = DisplayList::default();
                list.lines(untagged(&lines));
                if label.angle == 0.0 {
                    items.extend(list.items);
                } else {
                    // Turned counterclockwise around its point.
                    let (sin, cos) = (-label.angle.to_radians()).sin_cos();
                    items.push(Item::Group {
                        transform: [
                            cos,
                            sin,
                            -sin,
                            cos,
                            ax - (cos * ax - sin * ay),
                            ay - (sin * ax + cos * ay),
                        ],
                        opacity: 1.0,
                        items: list.items,
                    });
                }
            }
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDENTITY: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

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

    #[test]
    fn b098_a_contact_shadow_lies_flat_at_the_foot_of_the_object() {
        let object = Item::Group {
            transform: IDENTITY,
            opacity: 1.0,
            items: Vec::new(),
        };
        let frame = (10.0, 20.0, 40.0, 60.0);
        // Seen from 30 degrees, half as tall, its middle at the foot.
        let caster = shadow_caster(
            ShadowKind::Contact { perspective: 3000 },
            &object,
            IDENTITY,
            frame,
            false,
        );
        let Item::Group { transform, .. } = caster else {
            panic!("{caster:?}")
        };
        let y = |y: f32| transform[3] * y + transform[5];
        assert!((transform[3] - 0.5).abs() < 1e-6, "{transform:?}");
        assert!((y(20.0) - 65.0).abs() < 1e-4 && (y(80.0) - 95.0).abs() < 1e-4);
        // Seen from the ground, still a sliver, which can be undone.
        let Item::Group { transform, .. } = shadow_caster(
            ShadowKind::Contact { perspective: 0 },
            &object,
            IDENTITY,
            frame,
            false,
        ) else {
            unreachable!()
        };
        assert!(transform[3] > 0.0, "{transform:?}");
        // The drop shadow is cast by the object itself.
        assert_eq!(
            shadow_caster(ShadowKind::Drop, &object, IDENTITY, frame, false),
            object
        );
    }

    /// The points of the paths an item draws, where they fall on the page.
    fn path_points(item: &Item, m: [f32; 6], out: &mut Vec<(f32, f32)>) {
        let at = |x: f32, y: f32| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
        match item {
            Item::Group {
                transform, items, ..
            } => items
                .iter()
                .for_each(|i| path_points(i, compose(m, *transform), out)),
            Item::Path { path, .. } => out.extend(path.iter().filter_map(|op| match *op {
                PathOp::Move(x, y) | PathOp::Line(x, y) | PathOp::Curve(.., x, y) => Some(at(x, y)),
                PathOp::Close => None,
            })),
            _ => {}
        }
    }

    fn shape_object(shape: &Shape, (x, y, w, h): (f32, f32, f32, f32)) -> Item {
        Item::Group {
            transform: IDENTITY,
            opacity: 1.0,
            items: vec![Item::Path {
                path: shape_path(shape, x, y, w, h),
                fill: Some(Paint::Color(Rgba::BLACK)),
                stroke: None,
            }],
        }
    }

    #[test]
    fn b098_a_curved_shadow_bends_its_foot() {
        let frame = (10.0, 20.0, 40.0, 60.0);
        let caster = shadow_caster(
            ShadowKind::Curved { curvature: -50 },
            &shape_object(&Shape::Rectangle, frame),
            IDENTITY,
            frame,
            false,
        );
        let mut points = Vec::new();
        path_points(&caster, IDENTITY, &mut points);
        // Its middle rises by a quarter of the height, its corners stay
        // and its top stays straight.
        let foot = |x: f32| {
            points
                .iter()
                .filter(|p| (p.0 - x).abs() < 1e-3)
                .map(|p| p.1)
                .fold(f32::NEG_INFINITY, f32::max)
        };
        assert!((foot(30.0) - 65.0).abs() < 1e-3, "{points:?}");
        assert!((foot(10.0) - 80.0).abs() < 1e-3 && (foot(50.0) - 80.0).abs() < 1e-3);
        assert!(points.iter().all(|p| p.1 >= 20.0 - 1e-3), "{points:?}");
    }

    #[test]
    fn a_curved_shadow_keeps_the_outline_of_the_shape() {
        // An oval casts an oval with its foot bent, not its frame: no
        // point of the shadow reaches the corners of the frame.
        let frame = (10.0, 20.0, 40.0, 60.0);
        let caster = shadow_caster(
            ShadowKind::Curved { curvature: 50 },
            &shape_object(&Shape::Ellipse, frame),
            IDENTITY,
            frame,
            false,
        );
        let mut points = Vec::new();
        path_points(&caster, IDENTITY, &mut points);
        assert!(!points.is_empty());
        for (cx, cy) in [(10.0, 20.0), (50.0, 20.0), (10.0, 80.0), (50.0, 80.0)] {
            assert!(
                points
                    .iter()
                    .all(|&(x, y)| (x - cx).abs() > 2.0 || (y - cy).abs() > 2.0),
                "a corner of the frame at {cx}, {cy}: {points:?}"
            );
        }
        // The middle of its foot falls by a quarter of the height.
        let lowest = points.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        assert!((lowest - 95.0).abs() < 0.5, "{lowest}");
    }

    #[test]
    fn a_curved_shadow_bends_the_foot_of_an_object_flipped_upside_down() {
        // Flipped, the top of the frame is the foot on the page: it bends
        // up in the frame, which is down on the page.
        let frame = (10.0, 20.0, 40.0, 60.0);
        let caster = shadow_caster(
            ShadowKind::Curved { curvature: 50 },
            &shape_object(&Shape::Rectangle, frame),
            IDENTITY,
            frame,
            true,
        );
        let mut points = Vec::new();
        path_points(&caster, IDENTITY, &mut points);
        let highest = points.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let lowest = points.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        assert!((highest - 5.0).abs() < 1e-3, "{highest}");
        assert!((lowest - 80.0).abs() < 1e-3, "{lowest}");
    }

    #[test]
    fn a_curved_shadow_bends_the_strokes_along_the_foot() {
        let bend = |x: f32, y: f32| (x, y + 10.0 * (x / 40.0) * (1.0 - x / 40.0));
        let points = bent_points(&[(0.0, 0.0), (40.0, 0.0)], false, &bend);
        assert_eq!(points.len(), BEND_PIECES + 1);
        let middle = points[BEND_PIECES / 2];
        assert!((middle.0 - 20.0).abs() < 1e-4 && (middle.1 - 2.5).abs() < 1e-4);
        // Closed, it comes back to the first point without repeating it.
        let closed = bent_points(&[(0.0, 0.0), (40.0, 0.0), (20.0, 20.0)], true, &bend);
        assert_eq!(closed.len(), 3 * BEND_PIECES);
    }
}
