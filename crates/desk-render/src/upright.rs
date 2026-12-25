// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Vertical text whose Latin letters stand upright (W071).

use crate::display::{Item, Paint, tagged};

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
pub(crate) fn upright_items(items: Vec<Item>) -> Vec<Item> {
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
