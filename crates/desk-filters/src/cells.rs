// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The text of the cells of a table for the formats that give each paragraph
//! a look of its own (B-317).

use desk_model::table::{CellText, Content, HAlign, Values};
use desk_model::{
    Alignment, CELL_STYLE, CharAttrs, Direction, FontWeight, Length, LineStyle, ParaAttrs,
    Paragraph, RichText, Styles, Table,
};

/// What a cell and its table set for its text.
pub(crate) fn cell_look(table: &Table, row: u32, col: u32) -> (ParaAttrs, CharAttrs) {
    let style = &table.cell(row, col).style;
    let zero = Some(Length::ZERO);
    let paragraph = ParaAttrs {
        alignment: match style.h_align {
            HAlign::Auto => None,
            HAlign::Left => Some(Alignment::Left),
            HAlign::Center => Some(Alignment::Center),
            HAlign::Right => Some(Alignment::Right),
            HAlign::Justify => Some(Alignment::Justify),
        },
        direction: (table.options.right_to_left).then_some(Direction::RightToLeft),
        space_before: zero,
        space_after: zero,
        ..ParaAttrs::default()
    };
    let text = &style.text;
    let font = text.font.as_deref().unwrap_or(&table.style.font);
    let size = text.size.unwrap_or(table.style.font_size);
    let line = |on: bool| on.then_some(LineStyle::Single);
    let character = CharAttrs {
        font_family: Some(font.into()),
        font_size: Some(Length::from_millipoints(size as i32)),
        weight: text.bold.then_some(FontWeight::BOLD),
        italic: text.italic.then_some(true),
        underline: line(text.underline),
        strikethrough: line(text.strike),
        color: text.color,
        ..CharAttrs::default()
    };
    (paragraph, character)
}

/// The paragraphs that a cell shows, each with the look of the cell set on
/// it, for a format whose cells have no look of their own for their text.
pub(crate) fn cell_paragraphs(
    styles: &Styles,
    table: &Table,
    values: &Values,
    (row, col): (u32, u32),
    shown: &str,
) -> Vec<Paragraph> {
    let (para, mut chars) = cell_look(table, row, col);
    if let Some(link) = table.link(values, row, col) {
        chars.link = Some(Some(link.into()));
    }
    let text = match &table.cell(row, col).content {
        Content::Text(text) if !text.is_plain() => text.clone(),
        _ => RichText::from_plain(shown),
    };
    (text.paragraphs().iter())
        .map(|paragraph| paragraph.looking_as(styles, &para, &chars))
        .collect()
}

/// Whether a paragraph looks as its cell does, but for its letters.
pub(crate) fn is_as_cell(paragraph: &Paragraph) -> bool {
    paragraph.style() == CELL_STYLE && paragraph.attrs().is_empty()
}
