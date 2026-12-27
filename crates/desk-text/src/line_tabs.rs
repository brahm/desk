// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tabs of a line: the ruler of the paragraph, where each tab goes and
//! the leader drawn along it (FMT-15).

use desk_model::{CharFormat, ParaFormat};
use parley::PositionedLayoutItem;

use crate::describing::{ClusterSpan, GlyphRuns};
use crate::font::Font;
use crate::input::ParagraphText;
use crate::layout::{Glyph, GlyphRun};
use crate::measured::{Cluster, char_glyph};
use crate::tabs::{Piece, TabPlace, TabRuler};

/// Where the tabs of a paragraph go. In print, a paragraph starts its first
/// line 18 points before the edge of the column at most, and its other lines
/// 18 points before its right edge; tab stops stop short of the edge of the
/// column (step 19m of W1). Screen View has none of these limits.
pub(crate) fn tab_ruler(
    text: &ParagraphText,
    format: &mut ParaFormat,
    column: f32,
    hidden_stop: Option<f32>,
) -> TabRuler {
    if text.screen().is_some() {
        // Every tab goes to the next 36 points on the screen from the
        // edge of the column, whatever the indents (step 19n of W1).
        return TabRuler::new(format).listed(None);
    }
    if text.label().is_none() {
        // Whatever the right indent, which gives way instead
        // (step 19o of W1, 869 lines exact).
        let left = format.left_indent.to_pt() as f32;
        let first = left + format.first_line_indent.to_pt() as f32;
        let left = left.min(column - 18.0);
        format.left_indent = desk_model::Length::from_pt(f64::from(left));
        // From right to left the first-line indent is on the right,
        // where the right indent gives way instead (W071).
        if !format.direction.is_rtl() {
            format.first_line_indent =
                desk_model::Length::from_pt(f64::from(first.min(column - 18.0) - left));
        }
    }
    // A table of contents is an object of its own in Pages, whose
    // page numbers end at the edge (B-022).
    let ruler = if format.toc_entry.is_some() {
        TabRuler::new(format)
    } else {
        TabRuler::new(format).clamped(column)
    };
    if text.label().is_some() {
        ruler.listed(hidden_stop)
    } else {
        ruler
    }
}

/// A tab of a line: where it is in the text, where it went, and how far
/// it moves the text after it, the moves of the tabs before it included.
#[derive(Clone, Copy)]
pub(crate) struct LineTab {
    pub(crate) offset: usize,
    pub(crate) place: TabPlace,
    pub(crate) moved: f32,
}

/// Where the tabs of a laid out line go, given the right edge of the line.
/// Lines of right to left text are left as Parley laid them out.
pub(crate) fn line_tabs(
    line: &parley::Line<'_, u32>,
    source: &str,
    ruler: &TabRuler,
    clusters: &[Cluster],
    limit: f32,
) -> Vec<LineTab> {
    let mut spans = Vec::new();
    let mut runs = GlyphRuns::default();
    for item in line.items() {
        if let PositionedLayoutItem::GlyphRun(glyph_run) = item {
            if glyph_run.run().is_rtl() {
                return Vec::new();
            }
            spans.extend(runs.spans(&glyph_run));
        }
    }
    let first = |s: &ClusterSpan| source[s.range.start..].chars().next().unwrap_or(' ');
    if !spans.iter().any(|s| first(s) == '\t') {
        return Vec::new();
    }
    let pieces = spans.iter().map(|s| Piece {
        tab: first(s) == '\t',
        advance: s.right - s.x,
        first: first(s),
        kern: clusters
            .binary_search_by_key(&s.range.start, |c| c.start)
            .map_or(0.0, |i| clusters[i].kern),
    });
    let (places, _) = ruler.lay(pieces, spans[0].x, limit);
    let mut moved = 0.0;
    spans
        .iter()
        .filter(|s| first(s) == '\t')
        .zip(places)
        .map(|(span, place)| {
            // Where the tab starts once the tabs before it have moved.
            let place = TabPlace {
                start: place.start,
                ..place
            };
            moved += place.width - (span.right - span.x);
            LineTab {
                offset: span.range.start,
                place,
                moved,
            }
        })
        .collect()
}

/// The most dots, dashes or rules of the leader of a tab.
const MAX_LEADER_GLYPHS: usize = 10_000;

/// The leader of a tab: its character repeated across the space of the
/// tab, ending where the tab does.
pub(crate) fn leader_run(
    place: TabPlace,
    font: &Font,
    size: f32,
    index: u32,
    format: &CharFormat,
    baseline: f32,
) -> Option<GlyphRun> {
    let c = place.stop.leader.character()?;
    let (id, advance) = char_glyph(font, size, c)?;
    if advance <= 0.0 || place.width < advance {
        return None;
    }
    // As many as a wide page holds at a readable size: a file may set the
    // tab at a thousandth of a point, which would make millions.
    let count = (((place.width + 0.01) / advance).floor() as usize).min(MAX_LEADER_GLYPHS);
    let end = place.start + place.width;
    let x = end - count as f32 * advance;
    Some(GlyphRun {
        font: font.clone(),
        size,
        format: index,
        color: format.color,
        text: std::iter::repeat_n(c, count).collect(),
        clusters: vec![(c.len_utf8() as u32, 1); count],
        glyphs: (0..count)
            .map(|i| Glyph {
                id,
                x: x + i as f32 * advance,
                y: baseline,
            })
            .collect(),
        x,
        advance: count as f32 * advance,
        baseline,
        outline: format.outline,
        shadow: format.shadow,
        // The background of the tab, which spans the whole of it, is drawn
        // with the tab.
        background: None,
        fill: format.fill.clone(),
        fill_page: format.fill_page,
    })
}
