// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the layout measures once of each font: the width of a digit, the
//! kerning before a space and the metrics that Screen View needs (PXV-01).

use desk_model::{Baseline, CharFormat};
use parley::PositionedLayoutItem;

use crate::input::ParagraphText;
use crate::layout::{LABEL_ROOM, TextSystem};
use crate::metrics::screen_line;

impl TextSystem {
    /// Sets the space before and after a paragraph as Screen View of
    /// Pages 15.4 shows it, while the styles resolve formatting as it
    /// does, and leaves it as it is otherwise. The space between two
    /// paragraphs is the larger of the two, in steps of a quarter of the
    /// line of the font and size of the paragraph style without its
    /// leading, on the screen: as many as the space holds quarters of that
    /// line in print, rounded half down, at most four (step 19i of W1,
    /// 1,426 gaps exact).
    pub fn screen_spacing(&mut self, text: &mut ParagraphText) {
        let Some(screen) = text.screen().cloned() else {
            return;
        };
        let size = screen.style.font_size.to_pt() as f32;
        let Some(metrics) = self.unit_metrics(&screen.style) else {
            return;
        };
        let line = |size: f32| {
            let scaled = parley::FontMetrics {
                ascent: metrics.ascent * size,
                descent: metrics.descent * size,
                leading: metrics.leading * size,
                ..metrics
            };
            screen_line(&screen.style, size, &scaled, 1.0).height()
        };
        let printed = line(size);
        let shown =
            line(desk_model::screen_font_size(f64::from(size)) as f32 * screen.zoom) / screen.zoom;
        let steps = |space: desk_model::Length| {
            let space = space.to_pt() as f32;
            if space <= 0.0 || printed <= 0.0 {
                return 0.0;
            }
            (4.0 * space / printed - 0.5).ceil().clamp(0.0, 4.0)
        };
        let format = text.paragraph_mut();
        let step = shown / 4.0;
        format.space_before =
            desk_model::Length::from_pt(f64::from(steps(format.space_before) * step));
        format.space_after =
            desk_model::Length::from_pt(f64::from(steps(format.space_after) * step));
    }

    /// The width of the digit 2 in the font of a format, at its size: the
    /// room a list label needs before its text (step 19k of W1).
    pub(crate) fn digit_width(&mut self, format: &CharFormat) -> f32 {
        let key = (
            format.font_family.clone(),
            format.weight.value(),
            format.italic,
        );
        let size = format.font_size.to_pt() as f32;
        if let Some(em) = self.digit_widths.get(&key) {
            return em * size;
        }
        let mut sized = format.clone();
        sized.font_size = desk_model::Length::from_pt(100.0);
        let probe = ParagraphText::from_runs(
            desk_model::ParaFormat::default(),
            sized.clone(),
            [("2", sized)],
        );
        let em = self
            .layout(&probe, &crate::space::Column::new(LABEL_ROOM), 0.0)
            .lines
            .first()
            .map_or(0.0, |line| line.advance / 100.0);
        self.digit_widths.insert(key, em);
        em * size
    }

    /// How a character in the font of a format kerns with a space after
    /// it, at `size` (step 19n of W1).
    pub(crate) fn space_kern(&mut self, format: &CharFormat, c: char, size: f32) -> f32 {
        let key = (
            format.font_family.clone(),
            format.weight.value(),
            format.italic,
            c,
        );
        if let Some(em) = self.space_kerns.get(&key) {
            return em * size;
        }
        let mut sized = format.clone();
        sized.font_size = desk_model::Length::from_pt(100.0);
        sized.tracking = 0;
        sized.baseline = Baseline::Normal;
        // The letter itself, and not the value of its field again.
        sized.field = None;
        let mut width = |s: &str| {
            let probe = ParagraphText::from_runs(
                desk_model::ParaFormat::default(),
                sized.clone(),
                [(s, sized.clone())],
            );
            self.layout(&probe, &crate::space::Column::new(LABEL_ROOM), 0.0)
                .lines
                .first()
                .map_or(0.0, |line| line.advance)
        };
        let mut pair = String::from(c);
        let alone = width(&pair);
        pair.push(' ');
        let em = (width(&pair) - alone - width(" ")) / 100.0;
        self.space_kerns.insert(key, em);
        em * size
    }

    /// The metrics of the font of a format at a size of one point.
    pub(crate) fn unit_metrics(&mut self, format: &CharFormat) -> Option<parley::FontMetrics> {
        let key = (
            format.font_family.clone(),
            format.weight.value(),
            format.italic,
        );
        if let Some(metrics) = self.unit_metrics.get(&key) {
            return Some(*metrics);
        }
        let mut sized = format.clone();
        sized.font_size = desk_model::Length::from_pt(100.0);
        let probe = ParagraphText::from_runs(
            desk_model::ParaFormat::default(),
            sized.clone(),
            [("x", sized)],
        );
        let mut layout = self.build(&probe);
        layout.break_all_lines(None);
        let mut metrics = None;
        for line in layout.lines() {
            for item in line.items() {
                if let PositionedLayoutItem::GlyphRun(glyph_run) = item {
                    metrics.get_or_insert(*glyph_run.run().font_metrics());
                }
            }
        }
        let metrics = metrics.map(|m| parley::FontMetrics {
            ascent: m.ascent / 100.0,
            descent: m.descent / 100.0,
            leading: m.leading / 100.0,
            ..m
        })?;
        self.unit_metrics.insert(key, metrics);
        Some(metrics)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_measured_of_a_missing_font_is_measured_again_once_it_is_added() {
        // Review RV, batch 4: the widths of digits, the metrics and the
        // kerning of spaces kept those of the font that stood for the
        // family before it was added.
        let name = "DeskSansSpace60";
        let fonts =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/fixtures/fonts");
        let data = std::fs::read(fonts.join(format!("{name}.ttf"))).unwrap();
        let format = CharFormat {
            font_family: name.into(),
            ..CharFormat::default()
        };
        let mut system = TextSystem::new();
        system.digit_width(&format);
        system.unit_metrics(&format);
        assert!(!system.digit_widths.is_empty() && !system.unit_metrics.is_empty());
        system.add_fonts(data);
        assert!(system.digit_widths.is_empty());
        assert!(system.unit_metrics.is_empty());
        assert!(system.space_kerns.is_empty());
    }
}
