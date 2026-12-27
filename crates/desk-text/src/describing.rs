// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A broken line as what is drawn and what the caret asks for: the glyph
//! runs, their decorations and the places between letters.

use std::collections::HashMap;
use std::ops::Range;

use desk_model::{Alignment, CharFormat, LineStyle};
use parley::PositionedLayoutItem;
use parley::layout::BreakReason;

use crate::annotations::{Annotation, MARK_SCALE, RUBY_SCALE, Reading, join_readings};
use crate::breaking::Placed;
use crate::font::Font;
use crate::input::{FF, FFI, FFL, FI, FL, ParagraphText};
use crate::justify::{LETTERS_READ_TOGETHER, letter_spread};
use crate::layout::{Decoration, Glyph, GlyphRun, Line, SOFT_HYPHEN};
use crate::line_tabs::{LineTab, leader_run, line_tabs};
use crate::measured::{Cluster, Hyphen, Measured};
use crate::metrics::{run_box, script_shift, vertical_metrics};
use crate::tabs::{TabPlace, TabRuler};

/// What the lines of a paragraph are described with, once they are broken.
pub(crate) struct Describing<'a> {
    pub(crate) text: &'a ParagraphText,
    pub(crate) measured: &'a Measured<'a>,
    pub(crate) ruler: &'a TabRuler,
    pub(crate) alignment: Alignment,
}

/// How far the text of a line moves from where Parley put it.
struct Moves {
    /// Where the tabs of the line go, and how far each moves what comes
    /// after it.
    tabs: Vec<LineTab>,
    /// How far justification moves each cluster, from where it starts, as
    /// Pages spreads the spaces and the letters.
    spread: Vec<(usize, f32)>,
    /// How much the gap between two letters grew, in ems of the letter.
    between: f32,
}

impl Moves {
    /// How far the text at an offset moves.
    pub(crate) fn at(&self, offset: usize) -> f32 {
        let i = self.tabs.partition_point(|t| t.offset < offset);
        let tab = if i == 0 { 0.0 } else { self.tabs[i - 1].moved };
        let j = self.spread.partition_point(|s| s.0 <= offset);
        tab + if j == 0 { 0.0 } else { self.spread[j - 1].1 }
    }
}

/// What a line is described with as its glyph runs are met.
pub(crate) struct Drawn {
    pub(crate) runs: Vec<GlyphRun>,
    pub(crate) decorations: Vec<Decoration>,
    /// The runs with a reading over them (W071).
    pub(crate) readings: Vec<Reading>,
    /// The emphasis marks (W071).
    pub(crate) marks: Vec<Annotation>,
    /// The tabs with a leader, with the font, the size and the format of
    /// each.
    pub(crate) leaders: Vec<(TabPlace, Font, f32, u32)>,
    pub(crate) carets: Vec<(usize, f32)>,
    end_x: f32,
    pub(crate) descent: Option<f32>,
}

impl Describing<'_> {
    /// A line as Parley laid it out, where Pages puts it, and the marks and
    /// readings of its text.
    pub(crate) fn line(
        &self,
        line: &parley::Line<'_, u32>,
        place: &Placed,
    ) -> (Line, Vec<Annotation>) {
        let text = self.text;
        let source = self.measured.source;
        let metrics = line.metrics();
        // Where Pages puts the baseline: the rounded box of the line
        // plus the part of the ascent the rounding took off, as Pages
        // 15.4 does (B-020); and how far that moves what Parley laid
        // out.
        let baseline = place
            .line_box
            .map_or(metrics.baseline, |b| place.text_top + b.over + b.rise);
        let delta = baseline - metrics.baseline;
        let moves = self.moves(line, place);
        let mut drawn = Drawn {
            runs: Vec::new(),
            decorations: Vec::new(),
            readings: Vec::new(),
            marks: Vec::new(),
            leaders: Vec::new(),
            carets: Vec::new(),
            end_x: place.x,
            descent: None,
        };
        let mut runs = GlyphRuns::default();
        for item in line.items() {
            if let PositionedLayoutItem::GlyphRun(glyph_run) = item {
                let spans = runs.spans(&glyph_run);
                self.run(&glyph_run, &spans, &moves, delta, &mut drawn);
            }
        }
        let mut annotations = drawn.marks;
        for reading in join_readings(drawn.readings) {
            annotations.push(Annotation::Reading {
                center: (reading.x0 + reading.x1) / 2.0,
                y: reading.top - reading.size * 0.2,
                text: reading.text,
                size: reading.size,
                format: reading.format,
            });
        }
        let mut glyph_runs = drawn.runs;
        for (place, font, size, index) in drawn.leaders {
            let format = &text.formats()[index as usize];
            let baseline = glyph_runs
                .iter()
                .find(|r| r.format == index)
                .map_or(metrics.baseline + delta, |r| r.baseline);
            glyph_runs.extend(leader_run(place, &font, size, index, format, baseline));
        }
        let mut advance =
            metrics.advance - metrics.hanging_advance + moves.tabs.last().map_or(0.0, |t| t.moved);
        if let Some(hyphen) = &place.hyphen {
            let run = hyphen_run(
                hyphen,
                glyph_runs.last(),
                &text.formats()[0],
                drawn.end_x,
                baseline,
            );
            glyph_runs.push(run);
            advance += hyphen.advance;
        }
        // An empty paragraph has a line over a placeholder past its end.
        let range = line.text_range();
        let range = range.start.min(source.len())..range.end.min(source.len());
        let model_range = text.to_model(range.start)..text.to_model(range.end);
        // Each offset once: where two clusters meet, the start of the
        // later one, and a line without text has its start only.
        let mut carets = drawn.carets;
        carets.retain(|c| model_range.contains(&c.0) || c.0 == model_range.end);
        carets.sort_by_key(|c| c.0);
        carets.dedup_by_key(|c| c.0);
        if carets.is_empty() {
            let x = match self.alignment {
                Alignment::Center => place.x + place.width / 2.0,
                Alignment::Right => place.x + place.width,
                _ => place.x,
            };
            carets.push((model_range.start, x));
        }
        let line = Line {
            range: text.to_model(range.start)..text.to_model(range.end),
            x: place.x,
            width: place.width,
            advance,
            top: place.top,
            height: place.height,
            baseline,
            // On whole points, where the rounded box puts it, so that
            // what fits on a page stays as it was (B-020).
            text_bottom: drawn.descent.map_or(place.top + place.height, |d| {
                baseline - place.line_box.map_or(0.0, |b| b.rise) + d
            }),
            runs: glyph_runs,
            decorations: drawn.decorations,
            hyphenated: place.hyphenated,
            carets,
            label: None,
            label_image: None,
            drop_cap_shape: None,
        };
        (line, annotations)
    }

    /// How far the tabs and the justification of a line move its text.
    fn moves(&self, line: &parley::Line<'_, u32>, place: &Placed) -> Moves {
        let Measured {
            source, clusters, ..
        } = self.measured;
        let tabs = if self.measured.has_tabs {
            line_tabs(line, source, self.ruler, clusters, place.x + place.width)
        } else {
            Vec::new()
        };
        // In a line with tabs, only the text after a last left tab is
        // justified, from its stop.
        let last_tab = tabs.last();
        let justified = self.alignment == Alignment::Justify
            && last_tab.is_none_or(|t| t.place.stop.alignment == desk_model::TabAlignment::Left)
            && !matches!(
                line.break_reason(),
                BreakReason::None | BreakReason::Explicit
            );
        let (spread, between) = if justified {
            self.spread(line, place, last_tab)
        } else {
            (Vec::new(), 0.0)
        };
        Moves {
            tabs,
            spread,
            between,
        }
    }

    /// How Pages spreads the spaces and the letters of a justified line, as
    /// [`letter_spread`] gives it, after its last tab.
    fn spread(
        &self,
        line: &parley::Line<'_, u32>,
        place: &Placed,
        last_tab: Option<&LineTab>,
    ) -> (Vec<(usize, f32)>, f32) {
        let Measured {
            source,
            runs,
            tracking,
            ..
        } = self.measured;
        let metrics = line.metrics();
        let range = line.text_range();
        let from = last_tab.map_or(range.start, |t| t.offset + '\t'.len_utf8());
        let clusters = self
            .measured
            .span(from, self.measured.trim(range.start, range.end));
        // Pages tracks no letter after the last of the line.
        let last = clusters
            .last()
            .filter(|c| !source[c.start..].starts_with([' ', '\u{a0}']))
            .and_then(|c| tracking.get(c.run))
            .copied()
            .unwrap_or(0.0);
        let hyphen = place.hyphen.as_ref().map_or(0.0, |h| h.advance);
        let (given, extra) = match last_tab {
            None => {
                let given = place.width - hyphen - (metrics.advance - metrics.hanging_advance);
                (given, given + last)
            }
            Some(tab) => {
                // Where Parley put the text after the tab, and how
                // much it widened its spaces.
                let mut met = GlyphRuns::default();
                let spans: Vec<ClusterSpan> = line
                    .items()
                    .filter_map(|item| match item {
                        PositionedLayoutItem::GlyphRun(g) => Some(met.spans(&g)),
                        _ => None,
                    })
                    .flatten()
                    .collect();
                let x = |c: &Cluster| spans.iter().find(|s| s.range.start == c.start).map(|s| s.x);
                let (first, end) = (clusters.first(), clusters.last());
                match (first.and_then(x), end.and_then(x), end) {
                    (Some(start), Some(stop), Some(end)) if clusters.len() > 1 => {
                        let widths: f32 = clusters.iter().map(|c| c.advance).sum();
                        let given = stop - start - (widths - end.advance);
                        let extra =
                            place.x + place.width - hyphen - (start + tab.moved) - widths + last;
                        (given, extra)
                    }
                    _ => (0.0, 0.0),
                }
            }
        };
        letter_spread(clusters, source, given, extra, |c| {
            runs.get(c.run).map_or(0.0, |r| r.1)
        })
    }

    /// Adds a glyph run of a line to what is drawn. `delta` is how far the
    /// baseline moves from where Parley put it.
    fn run(
        &self,
        glyph_run: &parley::GlyphRun<'_, u32>,
        spans: &[ClusterSpan],
        moves: &Moves,
        delta: f32,
        drawn: &mut Drawn,
    ) {
        let (text, source) = (self.text, self.measured.source);
        let run = glyph_run.run();
        let format_index = glyph_run.style().brush;
        let format = &text.formats()[format_index as usize];
        let shift =
            script_shift(format, run.font_size(), run.font_metrics(), &Font::of(run)) - delta;
        let positioned: Vec<_> = glyph_run.positioned_glyphs().collect();
        let mut glyphs: Vec<Glyph> = Vec::with_capacity(positioned.len());
        let mut next_glyph = 0;
        for span in spans {
            let dx = moves.at(span.range.start);
            let count = span.glyphs.min(positioned.len() - next_glyph);
            // A tab draws no glyph of its own, only its leader.
            if !source[span.range.start..].starts_with('\t') {
                glyphs.extend(
                    positioned[next_glyph..next_glyph + count]
                        .iter()
                        .map(|g| Glyph {
                            id: g.id,
                            x: g.x + dx,
                            y: g.y - shift,
                        }),
                );
            } else if let Some(tab) = moves.tabs.iter().find(|t| t.offset == span.range.start) {
                drawn
                    .leaders
                    .push((tab.place, Font::of(run), run.font_size(), format_index));
            }
            next_glyph += count;
        }
        let range = match (
            spans.iter().map(|s| s.range.start).min(),
            spans.iter().map(|s| s.range.end).max(),
        ) {
            (Some(start), Some(end)) => start..end,
            _ => run.text_range(),
        };
        let x0 = glyph_run.offset() + moves.at(range.start);
        let x1 = glyph_run.offset() + glyph_run.advance() + moves.at(range.end);
        drawn.end_x = drawn.end_x.max(x1);
        // A cursor stops before each cluster, at its first glyph;
        // in right to left text the start of a cluster is on its
        // right.
        for span in spans {
            let left = span.x + moves.at(span.range.start);
            let right = span.right + moves.at(span.range.end);
            if run.is_rtl() {
                drawn
                    .carets
                    .push((text.to_model(span.range.start), span.right));
                drawn.carets.push((text.to_model(span.range.end), span.x));
            } else {
                drawn.carets.push((text.to_model(span.range.start), left));
                drawn.carets.push((text.to_model(span.range.end), right));
            }
        }
        let baseline = glyphs.first().map_or(glyph_run.baseline() - shift, |g| g.y);
        let m = run.font_metrics();
        let run_descent = run_box(format, run.font_size(), m).descent;
        drawn.descent = Some(drawn.descent.map_or(run_descent, |d| d.max(run_descent)));
        for (style, own, offset, thickness) in [
            (
                format.underline,
                format.underline_color,
                m.underline_offset,
                m.underline_size,
            ),
            (
                format.strikethrough,
                format.strikethrough_color,
                m.strikethrough_offset,
                m.strikethrough_size,
            ),
        ] {
            if style != LineStyle::None {
                drawn.decorations.push(Decoration {
                    x0,
                    x1,
                    y: baseline - offset,
                    thickness,
                    style,
                    color: match own {
                        desk_model::LineColor::Text => format.color,
                        desk_model::LineColor::Custom(color) => color,
                    },
                });
            }
        }
        // A mark over or under each character but spaces (W071).
        if let Some(c) = format.emphasis.mark.character() {
            let size = run.font_size() * MARK_SCALE;
            let (ascent, descent, ..) = vertical_metrics(format, run.font_size(), m);
            let y = if format.emphasis.below {
                baseline + descent + size * 0.9
            } else {
                baseline - ascent + size * 0.1
            };
            let centers = spans.iter().filter_map(|span| {
                let text = source.get(span.range.clone())?;
                if text.chars().all(|c| c.is_whitespace() || c.is_control()) {
                    return None;
                }
                let left = span.x + moves.at(span.range.start);
                let right = span.right + moves.at(span.range.end);
                Some((left + right) / 2.0)
            });
            let centers: Vec<f32> = centers.collect();
            if !centers.is_empty() {
                drawn.marks.push(Annotation::Marks {
                    mark: c,
                    size,
                    centers,
                    y,
                    format: format_index,
                });
            }
        }
        if let Some(ruby) = &format.ruby {
            let (ascent, ..) = vertical_metrics(format, run.font_size(), m);
            drawn.readings.push(Reading {
                text: ruby.clone(),
                range: text.to_model(range.start)..text.to_model(range.end),
                x0,
                x1,
                top: baseline - ascent,
                size: run.font_size() * RUBY_SCALE,
                format: format_index,
            });
        }
        // Pages spreads the letters with the spacing of its characters,
        // which a reader of the PDF takes as part of each letter while
        // it is under a tenth of an em; Desk places each letter, so
        // there it joins the letters of a word to read as one (B-023).
        let whole_words = moves.between > 0.0 && moves.between <= LETTERS_READ_TOGETHER;
        let (run_text, clusters) = run_text(source, spans, glyphs.len(), whole_words);
        drawn.runs.push(GlyphRun {
            font: Font::of(run),
            size: run.font_size(),
            format: format_index,
            color: format.color,
            text: run_text,
            clusters,
            glyphs,
            x: x0,
            advance: x1 - x0,
            baseline,
            outline: format.outline,
            shadow: format.shadow,
            background: format.background,
            fill: format.fill.clone(),
            fill_page: format.fill_page,
        });
    }
}

/// The run of the hyphen at the end of a line, which looks as the `last`
/// run before it, or as `format` on a line with none.
fn hyphen_run(
    hyphen: &Hyphen,
    last: Option<&GlyphRun>,
    format: &CharFormat,
    x: f32,
    baseline: f32,
) -> GlyphRun {
    let (outline, shadow, background, fill) = last.map_or((None, None, None, None), |r| {
        (r.outline, r.shadow, r.background, r.fill.clone())
    });
    GlyphRun {
        font: hyphen.font.clone(),
        size: hyphen.size,
        format: last.map_or(0, |r| r.format),
        color: last.map_or(format.color, |r| r.color),
        text: "-".into(),
        clusters: vec![(1, 1)],
        glyphs: vec![Glyph {
            id: hyphen.glyph,
            x,
            y: baseline,
        }],
        x,
        advance: hyphen.advance,
        baseline,
        outline,
        shadow,
        background,
        fill,
        fill_page: last.is_some_and(|r| r.fill_page),
    }
}

/// A cluster of a glyph run, in visual order: its text, where it starts
/// and ends, and how many glyphs draw it.
pub(crate) struct ClusterSpan {
    pub(crate) range: Range<usize>,
    pub(crate) x: f32,
    pub(crate) right: f32,
    pub(crate) glyphs: usize,
    /// Whether it is a letter that a ligature of the font joins to the one
    /// before it, which draws no glyph of its own.
    joined: bool,
}

/// The glyph runs of a line met so far, to tell apart those of one run
/// and one format: a run of one font can hold glyph runs of several
/// formats, and a format can come back after another, as text under a
/// comment does in the middle of text that is not, each time with a glyph
/// run of its own.
#[derive(Default)]
pub(crate) struct GlyphRuns {
    /// How many glyph runs were met of each run and format.
    met: HashMap<(usize, u16), usize>,
    /// The clusters of each run, read once: a line of tiny letters holds
    /// thousands of glyph runs of one run (S-037).
    clusters: HashMap<usize, Stretches>,
}

/// The clusters of a run by their format and the stretch of it that they
/// are in, in visual order, with no place yet.
type Stretches = HashMap<(u16, usize), Vec<ClusterSpan>>;

impl GlyphRuns {
    /// The clusters of the next glyph run of the line: those of its format,
    /// in the first stretch of them not met yet.
    pub(crate) fn spans(&mut self, glyph_run: &parley::GlyphRun<'_, u32>) -> Vec<ClusterSpan> {
        let run = glyph_run.run();
        let style = glyph_run.style_index();
        let met = self.met.entry((run.index(), style)).or_default();
        let block = (style, *met);
        *met += 1;
        let mut spans = self
            .clusters
            .entry(run.index())
            .or_insert_with(|| stretches(run))
            .remove(&block)
            .unwrap_or_default();
        let xs: Vec<f32> = glyph_run.positioned_glyphs().map(|g| g.x).collect();
        let end = glyph_run.offset() + glyph_run.advance();
        let mut next = 0;
        let mut left = end;
        for span in &mut spans {
            span.x = xs.get(next).copied().unwrap_or(end);
            next += span.glyphs;
        }
        for span in spans.iter_mut().rev() {
            span.right = std::mem::replace(&mut left, span.x);
        }
        spans
    }
}

/// The clusters of a run by format and stretch.
fn stretches(run: &parley::Run<'_, u32>) -> Stretches {
    let mut out = Stretches::new();
    let mut counts: HashMap<u16, usize> = HashMap::new();
    let mut last = None;
    for cluster in run.visual_clusters() {
        let style = cluster.style_index();
        let count = counts.entry(style).or_default();
        if last != Some(style) {
            *count += 1;
            last = Some(style);
        }
        out.entry((style, *count - 1))
            .or_default()
            .push(ClusterSpan {
                range: cluster.text_range(),
                x: 0.0,
                right: 0.0,
                glyphs: cluster.glyphs().count(),
                joined: cluster.is_ligature_continuation(),
            });
    }
    out
}

/// Adds a character of the laid-out text as the letters it stands for: a
/// ligature that Pages joins as its letters, so that a PDF reads and finds
/// them, and a place where the word may break as nothing.
fn push_letters(text: &mut String, c: char) {
    match c {
        FI => text.push_str("fi"),
        FL => text.push_str("fl"),
        FF => text.push_str("ff"),
        FFI => text.push_str("ffi"),
        FFL => text.push_str("ffl"),
        SOFT_HYPHEN => {}
        c => text.push(c),
    }
}

/// The text that a run draws and its clusters, as [`GlyphRun::text`] and
/// [`GlyphRun::clusters`] describe them, given the clusters that it draws
/// and how many glyphs it has, tabs left out.
fn run_text(
    source: &str,
    spans: &[ClusterSpan],
    glyphs: usize,
    whole_words: bool,
) -> (String, Vec<(u32, u32)>) {
    let mut text = String::new();
    let mut clusters: Vec<(u32, u32)> = Vec::new();
    let mut count = 0;
    // Whether the last cluster is a letter that the next one may join.
    let mut in_word = false;
    // The text of clusters without glyphs before the first with any.
    let mut pending = 0;
    for span in spans {
        // A tab draws no glyph, and its leader is a run of its own.
        let letters = &source[span.range.clone()];
        if letters.starts_with('\t') {
            in_word = false;
            continue;
        }
        let start = text.len();
        for c in letters.chars() {
            push_letters(&mut text, c);
        }
        let n = span.glyphs;
        count += n;
        let bytes = (text.len() - start) as u32;
        if n == 0 && span.joined {
            // A letter that a ligature of the font joins to the one before
            // it draws no glyph of its own: it goes with that ligature, so
            // that the ligature reads as all its letters.
            match clusters.last_mut() {
                Some(last) => last.0 += bytes,
                None => pending += bytes,
            }
        } else if n > 0 {
            let letter = !letters.contains(char::is_whitespace);
            match clusters.last_mut() {
                // With its letters spread, a word is one cluster, so that
                // a PDF reads it whole (B-023).
                Some(last) if whole_words && letter && in_word => {
                    last.0 += bytes;
                    last.1 += n as u32;
                }
                _ => clusters.push((bytes + std::mem::take(&mut pending), n as u32)),
            }
            in_word = letter;
        } else if bytes > 0 {
            clusters.push((bytes, 0));
            in_word = false;
        }
    }
    if pending > 0
        && let Some(last) = clusters.last_mut()
    {
        last.0 += pending;
    }
    if count != glyphs {
        clusters.clear();
    }
    (text, clusters)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ligatures_are_their_letters_in_the_text_of_a_run() {
        // Review RV, batch 4: the ffl of Hoefler Text was left as U+FB04
        // in PDFs, where a search for "baffle" did not find it.
        let mut text = String::new();
        for c in ['b', 'a', FFL, 'e', ' ', FI, FL, FF, FFI, SOFT_HYPHEN] {
            push_letters(&mut text, c);
        }
        assert_eq!(text, "baffle fiflffffi");
    }
}
