// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where each line of a paragraph ends and how far it is from the next, by
//! the rules of Pages.

use std::ops::Range;

use desk_model::{Alignment, LineSpacing, ParaFormat};
use parley::layout::BreakerState;
use parley::{AlignmentOptions, Layout};

use crate::input::ParagraphText;
use crate::layout::MIN_SEGMENT_WIDTH;
use crate::measured::{Hyphen, Measured};
use crate::metrics::{RunBox, ScreenLine, screen_multiple};
use crate::space::LineSpace;
use crate::tabs::TabRuler;

/// How far down a line looks for a free piece before it gives up and
/// overflows, in steps of a point: counted, as far down a point added to
/// a position may change nothing.
const MAX_SEARCH: u32 = 10_000;

/// What a line was committed with, kept to describe it afterwards.
pub(crate) struct Placed {
    pub(crate) x: f32,
    pub(crate) width: f32,
    pub(crate) top: f32,
    pub(crate) height: f32,
    /// Where the text of the line was committed, and its box: the
    /// baseline is `text_top + over`. No box for a line without text.
    pub(crate) text_top: f32,
    pub(crate) line_box: Option<RunBox>,
    pub(crate) hyphenated: bool,
    pub(crate) hyphen: Option<Hyphen>,
}

/// What the lines of a paragraph are broken with.
pub(crate) struct Breaking<'a> {
    pub(crate) text: &'a ParagraphText,
    pub(crate) format: &'a ParaFormat,
    pub(crate) space: &'a dyn LineSpace,
    pub(crate) measured: &'a Measured<'a>,
    pub(crate) ruler: &'a TabRuler,
    pub(crate) breaks: Vec<usize>,
}

impl Breaking<'_> {
    /// Breaks the paragraph into lines, from `top` down, and aligns them.
    pub(crate) fn lines(&self, layout: &mut Layout<u32>, top: f32) -> Vec<Placed> {
        let (space, measured, breaks) = (self.space, self.measured, &self.breaks);
        let source = measured.source;
        let mut placed: Vec<Placed> = Vec::new();
        let mut breaker = layout.break_lines();
        breaker.state_mut().set_layout_max_advance(f32::INFINITY);
        let (mut pos, mut next_break) = (0, 0);
        let mut y = top;
        let mut guess = self.text.formats()[0].font_size.to_pt() as f32 * 1.2;
        let mut first_line = true;
        // Asked once: it goes through all that takes room (S-034).
        let uniform_below = space.uniform_below();
        // The steps of a point down that the next line took looking for
        // room, and those it took looking for room wide enough for its
        // next word: a budget each, so that a line that went a long way
        // down past an object may still go lower to where its word fits,
        // and the two together stay bounded however they take turns.
        let (mut searched, mut widened): (u32, u32) = (0, 0);
        // Whether the band was measured again with a shorter line.
        let mut shortened = false;
        'band: loop {
            let (indent, edge) = self.indent_and_edge(first_line);
            let measure = edge - indent;
            let mut segments = self.room(y, guess, indent, edge);
            if segments.is_empty() {
                if space.is_exhausted(y) {
                    break;
                }
                // A space the same all the way down has no room lower.
                if searched < MAX_SEARCH && !uniform_below.is_some_and(|u| y >= u) {
                    searched += 1;
                    y += 1.0;
                    continue;
                }
                // Nothing fits for a long way down, as when the indents are
                // wider than the column: overflow rather than loop forever.
                segments.push((indent, measure.max(MIN_SEGMENT_WIDTH)));
            }
            let saved: BreakerState = breaker.state().clone();
            let (saved_pos, saved_next, saved_placed) = (pos, next_break, placed.len());
            let mut tallest = 0.0_f32;
            let count = segments.len();
            for (index, (x, width)) in segments.into_iter().enumerate() {
                let end = self.last_break(pos, next_break, x, width);
                // A piece beside an object that the next word does not fit
                // stays empty when another piece follows it, as in Pages
                // (OBJ-17).
                if end.is_none() && index + 1 < count && next_break < breaks.len() {
                    continue;
                }
                // A word that does not fit a line narrowed by the room
                // around it, as in a triangle or beside an object, goes
                // lower, where the line may be wider, as in Pages '09 and
                // 15.4 (B-046); a piece after text of the line stays empty.
                if end.is_none()
                    && next_break < breaks.len()
                    && width + 0.001 < measure
                    && widened < MAX_SEARCH
                    && !uniform_below.is_some_and(|u| y >= u)
                {
                    if placed.len() > saved_placed {
                        break;
                    }
                    widened += 1;
                    y += 1.0;
                    continue 'band;
                }
                let (mut line_end, mut chosen) =
                    match end.or((next_break < breaks.len()).then_some(next_break)) {
                        Some(i) => (breaks[i], i + 1),
                        None => (source.len(), next_break),
                    };
                // A word wider than the whole line breaks after its last
                // letter that fits, as in Pages '09 and 15.4, and the rest
                // of it starts the next line (B-023). Indents wider than
                // the column leave no line to fit, and the text overflows.
                if end.is_none()
                    && next_break < breaks.len()
                    && measure >= MIN_SEGMENT_WIDTH
                    && width >= measure
                    && let Some(cut) = self.cut_word(pos, breaks[next_break], x, width)
                {
                    (line_end, chosen) = (cut, next_break);
                }
                let hyphen = measured.hyphen_at(line_end);
                let chars = source[pos..line_end].chars().count() as u32;
                // Parley aligns the line as shaped, with narrow tabs, in
                // the width that the tabs leave; they widen afterwards.
                let tabs_wider = measured
                    .natural(self.ruler, (pos, line_end), x, x + width)
                    .1;

                let commit = |breaker: &mut parley::layout::BreakLines<'_, u32>, line_y: f32| {
                    let state = breaker.state_mut();
                    state.set_line_y(f64::from(line_y));
                    state.set_line_x(x);
                    // Justify to the width less the hyphen, drawn after it.
                    state.set_line_max_advance(
                        width - hyphen.as_ref().map_or(0.0, |h| h.advance) - tabs_wider,
                    );
                    breaker.break_next_with_length(chars);
                    (breaker.committed_y() as f32) - line_y
                };
                let before_line = breaker.state().clone();
                let laid_out = commit(&mut breaker, y);
                let line = pos..line_end;
                let line_box = measured.line_box(line.clone(), false);
                let height = self.height(line.clone(), line_box, laid_out);
                let mut text_top = y;
                let screen_pitch = self.screen_pitch(line.clone());
                if let (Some((_, over)), Some(b)) = (screen_pitch, line_box)
                    && (over - b.over - b.rise).abs() > 0.0001
                {
                    // The baseline where Screen View puts it, which is
                    // `text_top + over + rise` as the line is described.
                    breaker.revert_to(before_line.clone());
                    text_top = y + over - b.over - b.rise;
                    commit(&mut breaker, text_top);
                }
                let spacing = self.format.line_spacing;
                let pitch = match screen_pitch {
                    Some((pitch, _)) => pitch,
                    None => self.pitch(spacing, line, line_box, height),
                };
                if screen_pitch.is_none() && matches!(spacing, LineSpacing::Exactly(_)) {
                    // The text sits on the bottom less its descent and
                    // leading.
                    breaker.revert_to(before_line);
                    text_top = y + (pitch - height);
                    commit(&mut breaker, text_top);
                }
                if pitch > guess + 0.001 {
                    // Taller than the band was measured for: measure the
                    // free space again with the real height.
                    breaker.revert_to(saved);
                    (pos, next_break) = (saved_pos, saved_next);
                    placed.truncate(saved_placed);
                    guess = pitch;
                    continue 'band;
                }
                if pitch + 0.001 < guess
                    && !shortened
                    && space.segments(y, pitch) != space.segments(y, guess)
                {
                    // Shorter than the band was measured for, next to an
                    // object: the line takes only its own height from it,
                    // as in Pages (OBJ-17).
                    breaker.revert_to(saved);
                    (pos, next_break) = (saved_pos, saved_next);
                    placed.truncate(saved_placed);
                    guess = pitch;
                    shortened = true;
                    continue 'band;
                }
                tallest = tallest.max(pitch);
                placed.push(Placed {
                    x,
                    width,
                    // The line box; exact spacing moves only the text in it.
                    top: y,
                    height: pitch,
                    text_top,
                    line_box,
                    hyphenated: hyphen.is_some(),
                    hyphen,
                });
                pos = line_end;
                next_break = chosen;
                first_line = false;
                (searched, widened) = (0, 0);
                if pos >= source.len() {
                    break 'band;
                }
            }
            y += tallest;
            shortened = false;
        }
        breaker.finish();
        layout.align(
            alignment(self.format.alignment),
            AlignmentOptions::default(),
        );
        placed
    }

    /// Where a line starts, by its indents, and the edge it ends at.
    fn indent_and_edge(&self, first_line: bool) -> (f32, f32) {
        let left = self.format.left_indent.to_pt() as f32;
        let right = self.format.right_indent.to_pt() as f32;
        let start = if first_line {
            self.format.first_line_indent.to_pt() as f32
        } else {
            0.0
        };
        // The first-line indent is at the start of the line: on the left
        // from left to right, on the right from right to left (W071).
        let (indent, end) = if self.format.direction.is_rtl() {
            (left, right + start)
        } else {
            (left + start, right)
        };
        let column = self.space.width();
        // In print, the right indent of a paragraph outside a list gives
        // way to leave each line 18 points, up to the edge of the column
        // (step 19o of W1).
        let gives_way = self.text.screen().is_none() && self.text.label().is_none();
        let edge = if gives_way {
            (column - end).max(indent + 18.0).min(column)
        } else {
            column - end
        };
        (indent, edge)
    }

    /// The free pieces of a line from `indent` to `edge`, whose top is at
    /// `y` and that is `height` tall, as `(x, width)`.
    pub(crate) fn room(&self, y: f32, height: f32, indent: f32, edge: f32) -> Vec<(f32, f32)> {
        let min_piece = self.space.min_piece();
        self.space
            .segments(y, height)
            .into_iter()
            .filter_map(|(x, w)| {
                let x0 = x.max(indent);
                let x1 = (x + w).min(edge);
                (x1 - x0 >= min_piece).then_some((x0, x1 - x0))
            })
            .collect()
    }

    /// The last break that fits a line of the text from `pos`, by its index
    /// from `next` on, stopping at a manual line break; none when not even
    /// the first fits.
    fn last_break(&self, pos: usize, next: usize, x: f32, width: f32) -> Option<usize> {
        let measured = self.measured;
        let mut end = None;
        let mut width_to = measured.growing(self.ruler, pos, x, x + width);
        for (i, &at) in self.breaks.iter().enumerate().skip(next) {
            let wide = width_to(at);
            if wide > width + 0.001 {
                break;
            }
            // Pages 15.4 hyphenates a word only before the first
            // letter that does not fit: the letter after the
            // hyphen has to fit in place of the hyphen too (B-023).
            if let Some(hyphen) = measured.hyphen_at(at) {
                let clusters = &measured.clusters;
                let next = clusters
                    .get(clusters.partition_point(|c| c.start < at))
                    .map_or(0.0, |c| c.advance);
                if wide - hyphen.advance + next > width + 0.001 {
                    break;
                }
            }
            end = Some(i);
            if measured.mandatory(at) {
                break;
            }
        }
        end
    }

    /// Where a word from `pos` to `end` that is wider than a line ends
    /// there: after its last letter that fits.
    fn cut_word(&self, pos: usize, end: usize, x: f32, width: f32) -> Option<usize> {
        let word = self.measured.trim(pos, end);
        let mut width_to = self.measured.growing(self.ruler, pos, x, x + width);
        self.measured
            .span(pos, word)
            .iter()
            .skip(1)
            .map(|c| c.start)
            .take_while(|&c| width_to(c) <= width + 0.001)
            .last()
    }

    /// How tall a line is by the boxes of its runs, as in Pages, which also
    /// measures some fonts otherwise than they say (DOC-05). A line without
    /// text keeps the height that Parley gave it.
    pub(crate) fn height(
        &self,
        line: Range<usize>,
        line_box: Option<RunBox>,
        laid_out: f32,
    ) -> f32 {
        let measured = self.measured;
        // An object stands on the baseline of the text it is in, so
        // the line keeps the part of that text below the baseline,
        // whatever the spacing (DOC-05).
        line_box.map_or(laid_out, |b| {
            let under = measured
                .span(line.start, line.end)
                .iter()
                .filter(|c| measured.objects[c.run])
                .map(|c| measured.text_boxes[c.run].under)
                .fold(b.under, f32::max);
            b.over + under
        })
    }

    /// In Screen View, how far a line is from the next, and how far its
    /// baseline is from its top.
    fn screen_pitch(&self, line: Range<usize>) -> Option<(f32, f32)> {
        let zoom = self.text.screen()?.zoom;
        let Measured {
            boxes,
            objects,
            screen_lines,
            ..
        } = self.measured;
        let runs = self.measured.span(line.start, line.end);
        // The tallest text on the line sets it; a line without
        // text takes the first run of the paragraph.
        let line = runs
            .iter()
            .filter_map(|c| screen_lines[c.run])
            .chain(
                screen_lines
                    .first()
                    .copied()
                    .flatten()
                    .filter(|_| runs.is_empty()),
            )
            .reduce(ScreenLine::max)?;
        let multiple = screen_multiple(self.format.line_spacing, line.natural * zoom);
        // What the level adds goes under the text: the first
        // baseline is the part over it down from the top
        // (step 19j, 423 documents).
        let pitch = multiple * line.height() + line.leading;
        // An object taller than the text over the baseline makes
        // the line taller by as much.
        let object_over = runs
            .iter()
            .filter(|c| objects[c.run])
            .map(|c| boxes[c.run].over)
            .fold(line.over, f32::max);
        let object_under = runs
            .iter()
            .filter(|c| objects[c.run])
            .map(|c| boxes[c.run].under)
            .fold(line.descent, f32::max);
        let taller = object_over - line.over + object_under - line.descent;
        Some((pitch + taller, object_over))
    }

    /// How far a line `height` tall is from the next, by the spacing of the
    /// paragraph.
    ///
    /// As Pages measured on the reference machine (FMT-14): the text sits at
    /// the top of the line and any extra space goes below it. A multiple
    /// scales the line with the leading over the text, as 1.5 makes the 14
    /// points of Helvetica at 12 points 21, and without the leading under
    /// it, unrounded: Pages 15.4 makes the 15 points of Liberation Serif at
    /// 12 points, with 0.51 of leading under the text, 29.49 when doubled,
    /// where Pages '09 rounded the leading and the line to 29 (FMT-14).
    fn pitch(
        &self,
        spacing: LineSpacing,
        line: Range<usize>,
        line_box: Option<RunBox>,
        height: f32,
    ) -> f32 {
        let measured = self.measured;
        match spacing {
            // An object in the text is not scaled: the multiple
            // scales the text of the line, and the object only
            // makes it taller, as Pages lays out a picture as
            // tall as the page (DOC-05).
            LineSpacing::Multiple { percent } => {
                // The height and what the multiple adds to it, so
                // that single spacing keeps the height as it is.
                let scale = |h: f32, fixed: f32| h + (h - fixed) * (percent as f32 - 100.0) / 100.0;
                let object = measured.line_box(line.clone(), true);
                let text_box = measured
                    .span(line.start, line.end)
                    .iter()
                    .map(|c| measured.text_boxes[c.run])
                    .reduce(RunBox::max);
                match (object, text_box) {
                    (Some(object), Some(b)) if object.over > b.over || object.under > b.under => {
                        scale(b.over + b.under, b.fixed)
                            + (object.over - b.over).max(0.0)
                            + (object.under - b.under).max(0.0)
                    }
                    _ => {
                        let first = measured.boxes.first().copied();
                        scale(height, line_box.or(first).map_or(0.0, |b| b.fixed))
                    }
                }
            }
            LineSpacing::AtLeast(min) => height.max(min.to_pt() as f32),
            LineSpacing::Exactly(exact) => exact.to_pt() as f32,
            // Pages 15.4 adds at least a point (step 19k of W1): its
            // inspector makes less than one point one.
            LineSpacing::Between(extra) => height + (extra.to_pt() as f32).max(1.0),
        }
    }
}

pub(crate) fn alignment(alignment: Alignment) -> parley::Alignment {
    match alignment {
        Alignment::Left | Alignment::Auto => parley::Alignment::Left,
        Alignment::Center => parley::Alignment::Center,
        Alignment::Right => parley::Alignment::Right,
        Alignment::Justify => parley::Alignment::Justify,
    }
}
