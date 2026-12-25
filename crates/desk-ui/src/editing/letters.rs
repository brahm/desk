// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the keys of the text do to what is selected: the marks of the
//! letters and the alignment, of text or of the cells of a table.

use desk_model::table::{CellStyle, HAlign, TextStyle};
use desk_model::{CharAttrs, CharFormat, LineStyle, ParaAttrs};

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

    fn is_on_in_cell(self, text: &TextStyle) -> bool {
        match self {
            Self::Bold => text.bold,
            Self::Italic => text.italic,
            Self::Underline => text.underline,
            Self::Strikethrough => text.strike,
        }
    }

    fn set_in_cell(self, text: &mut TextStyle, on: bool) {
        match self {
            Self::Bold => text.bold = on,
            Self::Italic => text.italic = on,
            Self::Underline => text.underline = on,
            Self::Strikethrough => text.strike = on,
        }
    }
}

/// The alignment of cells as the target of the `win.align` action.
fn cell_alignment_name(alignment: HAlign) -> &'static str {
    match alignment {
        HAlign::Auto => "auto",
        HAlign::Left => "left",
        HAlign::Center => "center",
        HAlign::Right => "right",
        HAlign::Justify => "justify",
    }
}

/// The alignment of cells that a target of the `win.align` action names.
fn cell_alignment_of(name: &str) -> Option<HAlign> {
    Some(match name {
        "auto" => HAlign::Auto,
        "left" => HAlign::Left,
        "center" => HAlign::Center,
        "right" => HAlign::Right,
        "justify" => HAlign::Justify,
        _ => return None,
    })
}

impl TextEditor {
    /// Turns a mark on or off in the selected cells, in all those of the
    /// selected table, or in the selected text.
    pub fn set_mark(&self, mark: LetterMark, on: bool) {
        if self.table_selection().is_some() {
            self.set_cell_text(mark.name(), |text| mark.set_in_cell(text, on));
        } else {
            self.change_characters(mark.name(), |held| Some(mark.attrs(held, on)));
        }
    }

    /// Whether all the selected cells, or all the text that `format` is
    /// of, have a mark.
    pub fn has_mark(&self, mark: LetterMark, format: &Format) -> bool {
        if self.table_selection().is_some() {
            return self.shared_by_cells(|style| mark.is_on_in_cell(&style.text)) == Some(true);
        }
        mark.is_on(&format.character) && !format.characters_differ(|c| mark.is_on(c))
    }

    /// Aligns the selected cells or the selected paragraphs as a target of
    /// the `win.align` action says. Only cells align by what they hold.
    pub fn align(&self, target: &str) {
        if self.table_selection().is_some() {
            if let Some(alignment) = cell_alignment_of(target) {
                self.set_cell_style("Alignment", |style| style.h_align = alignment);
            }
        } else if let Some(alignment) = formatting::alignment_of(target) {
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
        if self.table_selection().is_some() {
            return self
                .shared_by_cells(|style| style.h_align)
                .map_or("", cell_alignment_name);
        }
        if format.paragraphs_differ(|look| look.paragraph.alignment) {
            return "";
        }
        formatting::alignment_name(format.paragraph.alignment)
    }

    /// What `read` finds in every selected cell, or in every cell of the
    /// selected table when none is; none when they differ. The cells hidden
    /// under merged ones do not count.
    pub fn shared_by_cells<T: PartialEq>(&self, read: impl Fn(&CellStyle) -> T) -> Option<T> {
        let (table, area) = self.table_selection()?;
        let first = read(&table.cell(area.row, area.col).style);
        area.cells()
            .all(|(row, col)| {
                read(&table.cell(row, col).style) == first || table.is_covered(row, col)
            })
            .then_some(first)
    }
}
