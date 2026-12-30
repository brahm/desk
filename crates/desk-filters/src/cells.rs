// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The text of the cells of a table for the formats that give each paragraph
//! a look of its own (B-317).

use desk_model::table::{CellText, Content, Shown, Values};
use desk_model::{Alignment, CELL_STYLE, Direction, ParaAttrs, Paragraph, RichText, Styles, Table};

/// The look of a cell as a paragraph of one letter, for a format that knows
/// nothing of the table where the cell is: with a paragraph style, it still
/// runs as the cells of the table do.
pub(crate) fn cell_look(styles: &Styles, table: &Table, row: u32, col: u32) -> Paragraph {
    let sample = desk_model::sample_at(table, row, col, styles);
    let turned = table.options.right_to_left && sample.attrs().direction.is_none();
    if !turned || sample.style() == CELL_STYLE {
        return sample;
    }
    sample.with_attrs(&ParaAttrs {
        direction: Some(Direction::RightToLeft),
        ..ParaAttrs::default()
    })
}

/// The paragraphs that a cell shows, each with the look of the cell and of
/// the table set on it, for a format whose cells have no look of their own
/// for their text.
pub(crate) fn cell_paragraphs(
    styles: &Styles,
    table: &Table,
    values: &Values,
    (row, col): (u32, u32),
    shown: &Shown,
) -> Vec<Paragraph> {
    let look = cell_look(styles, table, row, col);
    let turned = match look.attrs().direction {
        None if look.style() == CELL_STYLE => table.options.right_to_left,
        _ => {
            let stands = styles.resolve_paragraph(look.style(), look.attrs());
            stands.direction == Direction::RightToLeft
        }
    };
    let rtl = table.options.right_to_left;
    let (mut lines, letters) = desk_model::table_look(&table.style, rtl);
    // A number ends where text would end.
    lines.alignment = Some(if shown.numeric == turned {
        Alignment::Left
    } else {
        Alignment::Right
    });
    let text = match &table.cell(row, col).content {
        Content::Text(text) if !text.is_plain() => text.clone(),
        _ => RichText::from_plain(&shown.text),
    };
    let link = table.link(values, row, col);
    (desk_model::spread(&look, &text.paragraphs(), Some(styles)).iter())
        .map(|paragraph| {
            let paragraph = paragraph.looking_as(styles, &lines, &letters);
            let Some(link) = &link else {
                return paragraph;
            };
            let runs = paragraph.runs().cloned().map(|mut run| {
                run.attrs.link = Some(Some((*link).into()));
                run
            });
            let (style, attrs) = (paragraph.style(), paragraph.attrs().clone());
            Paragraph::from_runs(paragraph.id(), style, attrs, runs).unwrap_or(paragraph)
        })
        .collect()
}

/// Whether a paragraph looks as its cell does, but for its letters.
pub(crate) fn is_as_cell(paragraph: &Paragraph) -> bool {
    paragraph.style() == CELL_STYLE && paragraph.attrs().is_empty()
}
