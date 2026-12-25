// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The label of a list item: its text or image, and where it leaves the text
//! to start (LST-02).

use desk_model::{ParaFormat, Picture, TabStops};

use crate::input::ParagraphText;
use crate::layout::{LABEL_ROOM, LabelImage, Line, ParagraphLayout, TextSystem};
use crate::metrics::millipoints;
use crate::space::LineSpace;

/// The label of a list item, laid out on its own: the text of the item
/// starts after it, on every line (LST-02).
pub(crate) struct PlacedLabel {
    pub(crate) laid: ParagraphLayout,
    /// Where it starts, from the left edge of the column, or from the right
    /// one in text from right to left.
    pub(crate) x: f32,
    pub(crate) format: u32,
    pub(crate) raise: f32,
    pub(crate) image: Option<(Picture, f32)>,
    /// Whether it has the first line to itself.
    pub(crate) alone: bool,
    /// The hidden tab stop of the paragraph (step 19n of W1).
    pub(crate) hidden_stop: Option<f32>,
}

impl TextSystem {
    /// The label of a list item, when it has one. The indents of `format`
    /// become those of the text beside it.
    pub(crate) fn lay_label(
        &mut self,
        text: &ParagraphText,
        space: &dyn LineSpace,
        format: &mut ParaFormat,
    ) -> Option<PlacedLabel> {
        // The right edge of the text: the column less a right indent,
        // which counts only to the right (step 19m of W1).
        let right = space.width() - (format.right_indent.to_pt() as f32).max(0.0);
        let mut alone = false;
        let mut hidden_stop = None;
        let label = text.label()?.clone();
        let mut label_format = text.formats()[label.format as usize].clone();
        // Pages spaces no letters of a label apart (step 19o of W1).
        label_format.tracking = 0;
        // The label reads as its item does: "1." is ".1" from right
        // to left (W071).
        let label_text = ParagraphText::from_runs(
            desk_model::ParaFormat {
                direction: format.direction,
                ..desk_model::ParaFormat::default()
            },
            label_format.clone(),
            [(label.text.as_str(), label_format.clone())],
        );
        let laid = self.layout(&label_text, &crate::space::Column::new(LABEL_ROOM), 0.0);
        let width = match &label.image {
            Some((picture, height)) => *height * picture.aspect() as f32,
            None => laid.lines.first().map_or(0.0, |l| l.advance),
        };
        let mut x = format.left_indent.to_pt() as f32 + label.indent;
        let digit = |system: &mut Self, size: f32| {
            let mut sized = label_format.clone();
            sized.font_size = desk_model::Length::from_pt(f64::from(size));
            system.digit_width(&sized)
        };
        let (first, rest) = match (label.continuation, &label.printed) {
            (Some(rest), printed) => {
                let mut first = label.text_indent.max(width);
                // Screen View moves the label and the text of the first
                // line 36 points on the screen when the text is pushed
                // to a tab stop in print and the label is not at the
                // edge (step 19k of W1, 1,849 items exact).
                if let (Some(p), Some(screen)) = (printed, text.screen())
                    && p.position > 0.0
                {
                    let need = p.position + digit(self, p.size);
                    let stop = list_text_stop(
                        label.followed_by,
                        p.position,
                        p.text_indent,
                        need,
                        &p.tab_stops,
                        p.default_tab_interval,
                    );
                    // Whatever M / T is, the move is 36 points (step 19l).
                    if stop > p.position + p.text_indent {
                        let shift = 36.0 / screen.zoom;
                        x += shift;
                        first += shift;
                    }
                }
                (first, rest)
            }
            (None, _) => {
                // In print, the text goes to a tab stop when the room
                // after the label is no wider than the digit 2 of its
                // font at the size of the paragraph mark, M. The
                // distance to the stop then scales by M over the size
                // of the text, T; the other lines start at the larger of
                // that distance and the indent, scaled alike (steps 19k
                // and 19l of W1, 13,907 items exact).
                let need = x + digit(self, label.mark_size);
                let stop = list_text_stop(
                    label.followed_by,
                    x,
                    label.text_indent,
                    need,
                    &format.tab_stops,
                    format.default_tab_interval.to_pt() as f32,
                );
                let k = label.mark_size / label.text_size.max(f32::MIN_POSITIVE);
                // Pages works the first line out in single precision:
                // the distance to the stop, then that over T, each
                // rounded to a float, times M in double. A first line
                // that ends up exactly 10 points before the edge keeps
                // its text (step 19n of W1, 2,638 items and the 5,478
                // of 19m exact).
                let s = if label.followed_by == desk_model::LabelFollow::Tab {
                    millipoints(stop)
                } else {
                    // Where a digit ends, which is no length of the
                    // document.
                    f64::from(stop)
                };
                let d = (s - millipoints(x)) as f32;
                let q = d / millipoints(label.text_size).max(0.001) as f32;
                // The end of the label is its position as a float plus
                // its width at its own size, kerned inside but not
                // with the tab; the edge is the column less the right
                // indent as a float (step 19o of W1, 2,164 items
                // exact).
                let label_end = f64::from(millipoints(x) as f32) + f64::from(width);
                let x1 =
                    (millipoints(x) + f64::from(q) * millipoints(label.mark_size)).max(label_end);
                // Each margin of the page counts as a float where
                // that rounds it up, exactly otherwise (6,530 items).
                let (left_margin, right_margin) = text.page_margins();
                let up = |m: f64| (f64::from(m as f32) - m).max(0.0);
                let edge = millipoints(space.width())
                    - up(left_margin)
                    - up(right_margin)
                    - f64::from(format.right_indent.to_pt().max(0.0) as f32);
                let first = x1 as f32;
                // Near the right edge (step 19m of W1, 5,325 items
                // exact): the other lines start 18 points before it at
                // most, and the first keeps its text only while it
                // starts more than 10 points before it, or else holds
                // the label alone. The label is drawn 20 points before
                // it at most, its stop measured from where it would be.
                let rest = ((stop - x).max(x + label.text_indent) + (k - 1.0) * (stop - x))
                    .min(right - 18.0);
                let first = if x1 <= edge - 10.0 {
                    first
                } else {
                    alone = true;
                    rest
                };
                // Later tabs are not scaled. Past the custom stops,
                // one goes to a hidden stop at the indent L less the
                // stop of the label, S, before the default ones (step
                // 19n of W1, 1,881 items exact).
                hidden_stop = Some(x + label.text_indent - stop);
                let drawn = x.min(right - 20.0);
                let (first, rest) = (first - drawn, rest - drawn);
                x = drawn;
                (first, rest)
            }
        };
        format.left_indent = desk_model::Length::from_pt(f64::from(x + rest));
        format.first_line_indent = desk_model::Length::from_pt(f64::from(first - rest));
        Some(PlacedLabel {
            laid,
            x,
            format: label.format,
            raise: label.raise,
            image: label.image,
            alone,
            hidden_stop,
        })
    }
}

impl PlacedLabel {
    /// Puts the label on the first of the lines of its item.
    pub(crate) fn put(self, lines: &mut [Line], column: f32, rtl: bool) {
        if self.alone
            && let Some(pitch) = lines.first().map(|l| l.height)
        {
            // The label has the first line to itself: the text starts on
            // the next, and the first line holds both.
            for line in &mut *lines {
                line.top += pitch;
                line.baseline += pitch;
                line.text_bottom += pitch;
                for run in &mut line.runs {
                    run.baseline += pitch;
                    for glyph in &mut run.glyphs {
                        glyph.y += pitch;
                    }
                }
                for decoration in &mut line.decorations {
                    decoration.y += pitch;
                }
            }
            if let Some(first) = lines.first_mut() {
                first.top -= pitch;
                first.height += pitch;
            }
        }
        let label_lift = if self.alone {
            lines.first().map_or(0.0, |l| l.height / 2.0)
        } else {
            0.0
        };
        // From right to left, the label is as far from the right edge as
        // it was worked out from the left (W071).
        let mirrored = |x: f32, width: f32| if rtl { column - x - width } else { x };
        let Some(first) = lines.first_mut() else {
            return;
        };
        let baseline = first.baseline - self.raise - label_lift;
        if let Some((picture, height)) = self.image {
            // As Pages draws it: a third of the picture below the
            // baseline of the line, which the offset of the label
            // does not move (LST-03).
            let width = height * picture.aspect() as f32;
            let x = mirrored(self.x, width);
            first.label = Some(x..x + width);
            first.label_image = Some(LabelImage {
                picture,
                x,
                y: first.baseline - label_lift - height * 2.0 / 3.0,
                width,
                height,
            });
            return;
        }
        let width = self.laid.lines.first().map_or(0.0, |l| l.advance);
        let x = mirrored(self.x, width);
        first.label = Some(x..x + width);
        let runs = self.laid.lines.into_iter().take(1).flat_map(|line| {
            let shift = baseline - line.baseline;
            line.runs.into_iter().map(move |mut run| {
                for glyph in &mut run.glyphs {
                    glyph.x += x;
                    glyph.y += shift;
                }
                run.x += x;
                run.baseline += shift;
                run.format = self.format;
                run
            })
        });
        first.runs.splice(0..0, runs);
    }
}

/// Where Pages 15.4 starts the text of a list item after its label at
/// `label`, `text_indent` after it by the indents of the list, when the
/// label needs the room up to `need`, its position plus the width of the
/// digit 2 of its font at the size of the text: at the indent when it is
/// further than that, or a custom tab stop before it, otherwise at the
/// first tab stop from there, custom or default (step 19k of W1, 1,849
/// items exact). Positions are from the edge of the text.
fn list_text_stop(
    followed_by: desk_model::LabelFollow,
    label: f32,
    text_indent: f32,
    need: f32,
    tabs: &TabStops,
    interval: f32,
) -> f32 {
    // After a space or nothing, the text starts where the label needs it
    // to, or after the label when it is wider (step 19k of W1).
    if followed_by != desk_model::LabelFollow::Tab {
        return need;
    }
    let indent = label + text_indent;
    let custom = |from: f32| {
        tabs.stops()
            .iter()
            .map(|stop| stop.position.to_pt() as f32)
            .find(|&position| position >= from)
    };
    if indent > need {
        return custom(need).filter(|&c| c < indent).unwrap_or(indent);
    }
    custom(need).unwrap_or_else(|| {
        let interval = interval.max(1.0);
        (need / interval).ceil().max(1.0) * interval
    })
}
