// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the keys of the text do to what is selected: the marks of the
//! letters, their size, spacing and height, and the alignment, of text or
//! of the cells of a table.

use desk_model::table::Area;
use desk_model::{
    Alignment, Baseline, CellStyle, CharAttrs, CharFormat, Length, LineStyle, ParaAttrs,
};

use super::{Format, TextEditor};
use crate::formatting;

/// A mark that letters have or do not have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LetterMark {
    /// Bold.
    Bold,
    /// Italic.
    Italic,
    /// Underlined.
    Underline,
    /// Struck through.
    Strikethrough,
}

impl LetterMark {
    /// Every mark.
    pub const ALL: [Self; 4] = [
        Self::Bold,
        Self::Italic,
        Self::Underline,
        Self::Strikethrough,
    ];

    /// The action of the window that turns it on and off.
    pub fn action(self) -> &'static str {
        match self {
            Self::Bold => "bold",
            Self::Italic => "italic",
            Self::Underline => "underline",
            Self::Strikethrough => "strikethrough",
        }
    }

    /// Its name in the history.
    fn name(self) -> &'static str {
        match self {
            Self::Bold => "Bold",
            Self::Italic => "Italic",
            Self::Underline => "Underline",
            Self::Strikethrough => "Strikethrough",
        }
    }

    fn is_on(self, character: &CharFormat) -> bool {
        match self {
            Self::Bold => character.weight.is_bold(),
            Self::Italic => character.italic,
            Self::Underline => character.underline != LineStyle::None,
            Self::Strikethrough => character.strikethrough != LineStyle::None,
        }
    }

    /// The change that turns it on or off in letters that look like
    /// `character`.
    fn attrs(self, character: &CharFormat, on: bool) -> CharAttrs {
        let line = Some(if on {
            LineStyle::Single
        } else {
            LineStyle::None
        });
        let mut attrs = CharAttrs::default();
        match self {
            // A light face turned bold is bold, and a black face stays as
            // it is.
            Self::Bold => attrs.weight = Some(character.weight.with_bold(on)),
            Self::Italic => attrs.italic = Some(on),
            Self::Underline => attrs.underline = line,
            Self::Strikethrough => attrs.strikethrough = line,
        }
        attrs
    }
}

/// A command of Format > Font that changes the letters by a step or gives
/// back what they start with (FMT-05, FMT-06, FMT-10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LetterStep {
    /// A point larger.
    Bigger,
    /// A point smaller.
    Smaller,
    /// Closer by 1 percent of their size.
    Tighten,
    /// Further apart by as much.
    Loosen,
    /// With no space added or taken: Use None.
    NoSpacing,
    /// On the line and at their size: Use Default.
    OnTheLine,
    /// Superscript, or no longer when they all are.
    Superscript,
    /// Subscript, or no longer when they all are.
    Subscript,
    /// A point higher.
    Raise,
    /// A point lower.
    Lower,
}

/// The limits of the size, in thousandths of a point.
const SIZES: std::ops::RangeInclusive<i32> = 1_000..=1_638_000;

impl LetterStep {
    /// Every step.
    pub const ALL: [Self; 10] = [
        Self::Bigger,
        Self::Smaller,
        Self::Tighten,
        Self::Loosen,
        Self::NoSpacing,
        Self::OnTheLine,
        Self::Superscript,
        Self::Subscript,
        Self::Raise,
        Self::Lower,
    ];

    /// The action of the window that takes it.
    pub fn action(self) -> &'static str {
        match self {
            Self::Bigger => "font-bigger",
            Self::Smaller => "font-smaller",
            Self::Tighten => "tighten-spacing",
            Self::Loosen => "loosen-spacing",
            Self::NoSpacing => "no-spacing",
            Self::OnTheLine => "default-baseline",
            Self::Superscript => "superscript",
            Self::Subscript => "subscript",
            Self::Raise => "raise-baseline",
            Self::Lower => "lower-baseline",
        }
    }

    /// Its name in the history, that of the control of the Inspector.
    fn name(self) -> &'static str {
        match self {
            Self::Bigger | Self::Smaller => "Font Size",
            Self::Tighten | Self::Loosen | Self::NoSpacing => "Character Spacing",
            Self::OnTheLine | Self::Superscript | Self::Subscript => "Baseline",
            Self::Raise | Self::Lower => "Baseline Shift",
        }
    }

    /// The change it makes in letters that look like `held`, within what
    /// the rows of the Inspector take.
    fn attrs(self, held: &CharFormat) -> CharAttrs {
        let mut attrs = CharAttrs::default();
        let shift = held.baseline_shift.to_pt();
        let sized = |by: i32| {
            let size = held.font_size.millipoints() + by;
            let size = size.clamp(*SIZES.start(), *SIZES.end());
            Some(Length::from_millipoints(size))
        };
        let shifted = |by: f64| Some(Length::from_pt((shift + by).clamp(-1000.0, 1000.0)));
        match self {
            Self::Bigger => attrs.font_size = sized(1_000),
            Self::Smaller => attrs.font_size = sized(-1_000),
            Self::Tighten => attrs.tracking = Some((held.tracking - 10).max(-500)),
            Self::Loosen => attrs.tracking = Some((held.tracking + 10).min(5_000)),
            Self::NoSpacing => attrs.tracking = Some(0),
            Self::OnTheLine => {
                attrs.baseline = Some(Baseline::Normal);
                attrs.baseline_shift = Some(Length::ZERO);
            }
            Self::Superscript => attrs.baseline = Some(Baseline::Superscript),
            Self::Subscript => attrs.baseline = Some(Baseline::Subscript),
            Self::Raise => attrs.baseline_shift = shifted(1.0),
            Self::Lower => attrs.baseline_shift = shifted(-1.0),
        }
        attrs
    }
}

impl TextEditor {
    /// Turns a mark on or off in the selected cells, in all those of the
    /// selected table, or in the selected text.
    pub fn set_mark(&self, mark: LetterMark, on: bool) {
        self.change_characters(mark.name(), |held| Some(mark.attrs(held, on)));
    }

    /// Takes a step in the selected text, or in that of the selected cells,
    /// each part from what it has.
    pub fn step_letters(&self, step: LetterStep) {
        let format = self.format();
        // Superscript of superscript text puts it back on the line.
        let undoes = !format.characters_differ(|c| c.baseline)
            && step.attrs(&format.character).baseline == Some(format.character.baseline);
        self.change_characters(step.name(), |held| {
            let mut attrs = step.attrs(held);
            if undoes {
                attrs.baseline = Some(Baseline::Normal);
            }
            Some(attrs)
        });
    }

    /// Whether all the selected cells, or all the text that `format` is
    /// of, have a mark.
    pub fn has_mark(&self, mark: LetterMark, format: &Format) -> bool {
        mark.is_on(&format.character) && !format.characters_differ(|c| mark.is_on(c))
    }

    /// Aligns the selected cells or the selected paragraphs as a target of
    /// the `win.align` action says. Only cells align by what they hold.
    pub fn align(&self, target: &str) {
        let alignment = match target {
            "auto" => self.formats_cells().then_some(Alignment::Auto),
            _ => formatting::alignment_of(target),
        };
        if let Some(alignment) = alignment {
            self.set_paragraph_attrs(
                "Alignment",
                &ParaAttrs {
                    alignment: Some(alignment),
                    ..ParaAttrs::default()
                },
            );
        }
    }

    /// The target of the `win.align` action that says how the selected
    /// cells, or the text that `format` is of, are aligned: empty when they
    /// differ.
    pub fn alignment(&self, format: &Format) -> &'static str {
        if format.paragraphs_differ(|look| look.paragraph.alignment) {
            return "";
        }
        if format.paragraph.alignment == Alignment::Auto && self.table_shown(true).is_some() {
            return "auto";
        }
        formatting::alignment_name(format.paragraph.alignment)
    }

    /// What `read` finds in every selected cell, or in every cell of the
    /// selected table when none is; none when they differ. The cells hidden
    /// under merged ones do not count.
    pub fn shared_by_cells<T: PartialEq>(&self, read: impl Fn(&CellStyle) -> T) -> Option<T> {
        let (table, areas) = self.table_areas(true)?;
        let area = areas.first()?;
        let first = read(&table.cell(area.row, area.col).style);
        areas
            .iter()
            .flat_map(Area::cells)
            .all(|(row, col)| {
                read(&table.cell(row, col).style) == first || table.is_covered(row, col)
            })
            .then_some(first)
    }
}
