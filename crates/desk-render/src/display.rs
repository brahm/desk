// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The display list: what a page draws, in page coordinates.

use desk_layout::{DocumentLayout, Page, PlacedBlock, PlacedLine, PlacedObject};
pub use desk_model::chart::PathOp;
use desk_model::{
    BorderStyle, LineColor, LineStyle, NodeId, ObjectKind, Picture, Rgba, Shape, Wrap,
};
use desk_text::FontData;

use crate::fills::{fill_frames, fill_paint, spread_fills};
use crate::object_items::{equation_items, object_item, shape_path};
use crate::shadow_shape::IDENTITY_TRANSFORM;
use crate::tags::{Around, Path, Tagging};
use crate::upright::upright_items;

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

/// The line around the glyphs of outlined text (FMT-04).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphOutline {
    /// Its width, in points.
    pub width: f32,
    /// Its color; none for what fills the glyphs.
    pub color: Option<Rgba>,
    /// How it is drawn.
    pub style: BorderStyle,
    /// Whether the glyphs are filled under it.
    pub filled: bool,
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
        /// The line around the glyphs (FMT-04).
        outline: Option<GlyphOutline>,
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
    /// tagged PDF and when it is read. Those of the vertical text of an
    /// object are turned together (PXV-41).
    pub(crate) fn lines<'a>(
        &mut self,
        lines: impl Iterator<Item = (&'a PlacedLine, Option<(Path, u32)>)>,
    ) {
        let (lines, paths): (Vec<&PlacedLine>, Vec<_>) = lines.unzip();
        let Some(turn) = lines.first().and_then(|line| line.turn) else {
            return self.lines_across(lines, paths);
        };
        let mut inner = Self::default();
        inner.lines_across(lines, paths);
        self.items.push(Item::Group {
            transform: turn.matrix(),
            opacity: 1.0,
            items: upright_items(inner.items),
        });
    }

    /// The items of lines as they are laid out, across.
    fn lines_across(&mut self, lines: Vec<&PlacedLine>, paths: Vec<Option<(Path, u32)>>) {
        let list = self;
        let blocks = PlacedBlock::of_lines(&lines);
        for block in &blocks {
            list.block_background(block);
        }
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
                    outline: run.outline.map(|outline| GlyphOutline {
                        width: outline.width_of(f64::from(run.size)) as f32,
                        color: match outline.color {
                            LineColor::Text => None,
                            LineColor::Custom(color) => Some(color),
                        },
                        style: outline.style,
                        filled: outline.filled,
                    }),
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
        for block in &blocks {
            list.block_border(block);
        }
    }

    /// The background of a paragraph: behind its lines, from margin to
    /// margin, and up to the lines of a border that has one on a side
    /// (FMT-20).
    fn block_background(&mut self, block: &PlacedBlock) {
        let Some(color) = block.background else {
            return;
        };
        let border = &block.border;
        let sides = border.sides;
        let inset = |on: bool| {
            if on && (sides.left || sides.right) {
                border.offset.to_pt() as f32
            } else {
                0.0
            }
        };
        let x = block.left - inset(sides.left);
        let y = block.text_top - inset(sides.above && block.first);
        let width = block.right + inset(sides.right) - x;
        let height = block.text_bottom + inset(sides.below && block.last) - y;
        // Under the inner side of the line.
        let radius = (border.radius() - border.width.to_pt() as f32 / 2.0).max(0.0);
        if radius <= 0.0 {
            self.items.push(Item::Rect {
                x,
                y,
                width,
                height,
                color,
            });
            return;
        }
        let round = |on: bool| if on { radius } else { 0.0 };
        let (top, bottom) = (round(block.first), round(block.last));
        self.items.push(Item::Path {
            path: rounded(
                &[
                    (x, y, top),
                    (x + width, y, top),
                    (x + width, y + height, bottom),
                    (x, y + height, bottom),
                ],
                true,
            ),
            fill: Some(Paint::Color(color)),
            stroke: None,
        });
    }

    /// The lines around a paragraph (FMT-21). As Pages draws them, a rule
    /// spans the text column, its edge nearer the text on a whole point,
    /// and a line on a side stands out of the column by the offset. Lines
    /// that meet are drawn as one.
    fn block_border(&mut self, block: &PlacedBlock) {
        let border = &block.border;
        let sides = border.sides;
        let width = border.width.to_pt() as f32;
        let offset = border.offset.to_pt() as f32;
        let above = block.first && sides.above;
        let below = block.last && sides.below;
        let out = |on: bool| if on { offset + width / 2.0 } else { 0.0 };
        let x0 = block.left - out(sides.left);
        let x1 = block.right + out(sides.right);
        let y0 = if above {
            block.top.round() + width / 2.0
        } else {
            block.top
        };
        let y1 = if below {
            (block.text_bottom + offset).round() + width / 2.0
        } else {
            block.bottom
        };
        let radius = border.radius();
        // Clockwise, each from its first corner to that of the next.
        let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
        let drawn = [above, sides.right, below, sides.left];
        let closed = drawn == [true; 4];
        for first in 0..4 {
            if !drawn[first] || (closed && first > 0) || (!closed && drawn[(first + 3) % 4]) {
                continue;
            }
            let count = (0..4).take_while(|side| drawn[(first + side) % 4]).count();
            let ends = if closed { 4 } else { count + 1 };
            let mut points: Vec<_> = (0..ends)
                .map(|corner| corners[(first + corner) % 4])
                .collect();
            // The dashes of a rule start at the left, or at the top.
            if points[0] > points[1] && count == 1 {
                points.reverse();
            }
            let dashes: Vec<f32> = border
                .style
                .dashes(f64::from(width))
                .into_iter()
                .map(|d| d as f32)
                .collect();
            self.items.push(if radius > 0.0 {
                let points: Vec<_> = points.into_iter().map(|(x, y)| (x, y, radius)).collect();
                Item::Path {
                    path: rounded(&points, closed),
                    fill: None,
                    stroke: Some(PathStroke {
                        width,
                        color: border.color,
                        dashes,
                        brush: None,
                        round: false,
                    }),
                }
            } else {
                Item::Stroke {
                    points,
                    closed,
                    width,
                    color: border.color,
                    dashes,
                }
            });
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

/// A line through upright or level points, each a corner as round as its
/// radius, or as half of the shorter side at it. The ends of an open line
/// are no corners.
fn rounded(points: &[(f32, f32, f32)], closed: bool) -> Vec<PathOp> {
    // How far from its corner a quarter of a circle has its control points.
    const QUARTER: f32 = 1.0 - 0.552_284_8;
    let count = points.len();
    let mut path = Vec::with_capacity(2 * count + 1);
    for (i, &(x, y, radius)) in points.iter().enumerate() {
        let end = !closed && (i == 0 || i + 1 == count);
        let (before, after) = (points[(i + count - 1) % count], points[(i + 1) % count]);
        let toward = |(to_x, to_y, _): (f32, f32, f32), far: f32| {
            let length = (to_x - x).hypot(to_y - y).max(f32::EPSILON);
            let part = radius.min(length / 2.0) * far / length;
            (x + (to_x - x) * part, y + (to_y - y) * part)
        };
        let line = |x, y| {
            if i == 0 {
                PathOp::Move(x, y)
            } else {
                PathOp::Line(x, y)
            }
        };
        if end || radius <= 0.0 {
            path.push(line(x, y));
            continue;
        }
        let (from, to) = (toward(before, 1.0), toward(after, 1.0));
        let (a, b) = (toward(before, QUARTER), toward(after, QUARTER));
        path.push(line(from.0, from.1));
        path.push(PathOp::Curve(a.0, a.1, b.0, b.1, to.0, to.1));
    }
    if closed {
        path.push(PathOp::Close);
    }
    path
}

/// The items as part of the elements of `path`, or as they are when there
/// is none, as one item.
pub(crate) fn tagged(path: Option<Path>, order: u32, items: Vec<Item>) -> Item {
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
pub(crate) fn untagged(
    lines: &[PlacedLine],
) -> impl Iterator<Item = (&PlacedLine, Option<(Path, u32)>)> {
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
