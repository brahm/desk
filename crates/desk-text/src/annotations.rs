// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The marks of emphasis and the readings over the text (W071).

use std::ops::Range;
use std::sync::Arc;

use desk_model::{CharFormat, LineStyle};

use crate::input::ParagraphText;
use crate::layout::{Glyph, GlyphRun, TextSystem};

/// A run with a reading over it, on a line (W071).
pub(crate) struct Reading {
    pub(crate) text: Arc<str>,
    pub(crate) range: Range<usize>,
    pub(crate) x0: f32,
    pub(crate) x1: f32,
    pub(crate) top: f32,
    pub(crate) size: f32,
    pub(crate) format: u32,
}

/// The runs of a line with a reading, those next to each other with the
/// same reading joined: it goes over all of them (W071).
pub(crate) fn join_readings(mut readings: Vec<Reading>) -> Vec<Reading> {
    readings.sort_by_key(|r| r.range.start);
    let mut out: Vec<Reading> = Vec::with_capacity(readings.len());
    for reading in readings {
        match out.last_mut() {
            Some(last) if last.text == reading.text && last.range.end == reading.range.start => {
                last.range.end = reading.range.end;
                last.x0 = last.x0.min(reading.x0);
                last.x1 = last.x1.max(reading.x1);
                last.top = last.top.min(reading.top);
            }
            _ => out.push(reading),
        }
    }
    out
}

/// What is drawn over or under the text of a line (W071).
pub(crate) enum Annotation {
    /// The emphasis mark `mark` centered on each of `centers`.
    Marks {
        mark: char,
        size: f32,
        centers: Vec<f32>,
        y: f32,
        format: u32,
    },
    /// A reading centered on `center`.
    Reading {
        text: Arc<str>,
        size: f32,
        center: f32,
        y: f32,
        format: u32,
    },
}

impl TextSystem {
    /// The glyphs of a mark or a reading, in the format of the text under
    /// it at its own size, in the fonts that have its characters. They
    /// are no text of their own: a PDF reads the text under them.
    pub(crate) fn annotation_runs(
        &mut self,
        annotation: &Annotation,
        text: &ParagraphText,
    ) -> Vec<GlyphRun> {
        let (shown, size, format, y) = match annotation {
            Annotation::Marks {
                mark,
                size,
                format,
                y,
                ..
            } => (mark.to_string(), *size, *format, *y),
            Annotation::Reading {
                text,
                size,
                format,
                y,
                ..
            } => (text.to_string(), *size, *format, *y),
        };
        let Some(base) = text.formats().get(format as usize) else {
            return Vec::new();
        };
        let look = CharFormat {
            font_size: desk_model::Length::from_pt(f64::from(size)),
            emphasis: desk_model::Emphasis::NONE,
            ruby: None,
            baseline: desk_model::Baseline::Normal,
            baseline_shift: desk_model::Length::ZERO,
            tracking: 0,
            underline: LineStyle::None,
            strikethrough: LineStyle::None,
            background: None,
            field: None,
            link: None,
            ..base.clone()
        };
        let paragraph = ParagraphText::from_runs(
            desk_model::ParaFormat::default(),
            look.clone(),
            [(shown.as_str(), look)],
        );
        let laid = self.layout(&paragraph, &crate::Column::new(100_000.0), 0.0);
        let Some(line) = laid.lines.into_iter().next() else {
            return Vec::new();
        };
        let left = line.runs.iter().map(|r| r.x).fold(f32::MAX, f32::min);
        let right = line
            .runs
            .iter()
            .map(|r| r.x + r.advance)
            .fold(f32::MIN, f32::max);
        if left > right {
            return Vec::new();
        }
        let place = |mut run: GlyphRun, dx: f32| {
            let dy = y - line.baseline;
            for glyph in &mut run.glyphs {
                glyph.x += dx;
                glyph.y += dy;
            }
            run.x += dx;
            run.baseline += dy;
            run.format = format;
            run.text.clear();
            run.clusters.clear();
            run.background = None;
            run
        };
        match annotation {
            Annotation::Reading { center, .. } => {
                let dx = center - (left + right) / 2.0;
                line.runs.into_iter().map(|r| place(r, dx)).collect()
            }
            Annotation::Marks { centers, .. } => {
                // The mark once, then at each place.
                let Some(mark) = line.runs.into_iter().find(|r| !r.glyphs.is_empty()) else {
                    return Vec::new();
                };
                let width = right - left;
                let first = mark.glyphs[0];
                let mut run = place(mark, 0.0);
                run.glyphs = centers
                    .iter()
                    .map(|c| Glyph {
                        id: first.id,
                        x: c - width / 2.0,
                        y,
                    })
                    .collect();
                let lo = centers.iter().copied().fold(f32::MAX, f32::min);
                let hi = centers.iter().copied().fold(f32::MIN, f32::max);
                run.x = lo - width / 2.0;
                run.advance = hi - lo + width;
                vec![run]
            }
        }
    }
}

/// How large an emphasis mark is beside its text (W071).
pub(crate) const MARK_SCALE: f32 = 0.5;

/// How large a reading is beside the text under it (W071).
pub(crate) const RUBY_SCALE: f32 = 0.5;

/// The room above a run for its reading, and above or below it for its
/// marks, which the line grows by (W071).
pub(crate) fn annotation_room(format: &CharFormat, size: f32) -> (f32, f32) {
    let mut above = 0.0;
    let mut below = 0.0;
    if format.ruby.is_some() {
        above += (size * RUBY_SCALE * 1.2).round();
    }
    if format.emphasis.is_some() {
        let room = (size * MARK_SCALE * 0.6).round();
        if format.emphasis.below {
            below += room;
        } else {
            above += room;
        }
    }
    (above, below)
}
