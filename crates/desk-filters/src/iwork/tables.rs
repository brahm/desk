// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tables of a document of iWork in the model: what their cells hold and
//! show, the rules and the comments on them (TAB-01, TAB-27).

use std::sync::Arc;

use desk_iwork::drawables::{Drawable, DrawableKind};
use desk_iwork::pages::PagesDocument;
use desk_iwork::sf::{Stroke, StrokePattern, Value};
use desk_iwork::tables;
use desk_model::table::{Border, LineStyle, Negative};
use desk_model::{Fill, FontWeight, Length, Object, ObjectKind, Op};

use super::objects::model_fill;
use super::rgba;
use super::text::{Importer, font_face};
use crate::FilterError;

/// Whether the engine reads a formula and has each function it calls.
fn computable(formula: &str) -> bool {
    use desk_formula::Expr;
    fn known(expr: &Expr) -> bool {
        match expr {
            Expr::Call(name, args) => {
                desk_formula::function(name).is_some() && args.iter().all(known)
            }
            Expr::Unary(_, e) => known(e),
            Expr::Binary(_, a, b) | Expr::Between(a, b) => known(a) && known(b),
            Expr::List(parts) => parts.iter().all(known),
            _ => true,
        }
    }
    desk_formula::Formula::parse(formula).is_ok_and(|f| known(&f.expr))
}

/// A table of Pages '09 as a table of the model: its grid, the sizes of
/// its rows and columns, its headers and footers, what its cells hold, its
/// merged cells (B-048, TAB-01), and its look (B-049): the fills of its
/// parts and of its cells, the font, color, alignment and wrapping of
/// their text, every other row filled, and its lines.
pub(super) fn table_of(
    source: &tables::Table,
    picture: impl Fn(&str) -> Option<desk_model::Picture>,
) -> desk_model::Table {
    use desk_model::table::{Area, Content, Num};
    let mut table = desk_model::Table::new(source.rows(), source.cols());
    table.name = source.name.clone();
    table.options.show_name = source.name_shown;
    table.options.right_to_left = source.right_to_left;
    let thousandths = |pt: f64| (pt * 1000.0).round().clamp(1000.0, f64::from(u32::MAX)) as u32;
    for (c, width) in source.widths.iter().enumerate() {
        table.set_width(c as u32, thousandths(*width));
    }
    for (r, height) in source.heights.iter().enumerate() {
        table.set_height(r as u32, thousandths(*height));
    }
    let _ = table.set_header_rows(source.header_rows.min(5));
    let _ = table.set_header_cols(source.header_cols.min(5));
    let _ = table.set_footer_rows(source.footer_rows.min(5));
    for cell in &source.cells {
        let content = match &cell.content {
            tables::CellContent::Empty => Content::Empty,
            tables::CellContent::Text(text) => Content::Text(text.as_str().into()),
            tables::CellContent::Number(n) => Content::Number(Num(*n)),
            tables::CellContent::Date(d) => Content::Date(Num(*d)),
            tables::CellContent::Duration(d) => Content::Duration(Num(*d)),
            tables::CellContent::Formula(f) => match (computable(f), &cell.value) {
                // A formula of a function the engine does not have keeps
                // the value Pages showed (W169).
                (false, tables::CellContent::Number(n)) => Content::Number(Num(*n)),
                (false, tables::CellContent::Date(d)) => Content::Date(Num(*d)),
                (false, tables::CellContent::Duration(d)) => Content::Duration(Num(*d)),
                (false, tables::CellContent::Text(text)) => Content::Text(text.as_str().into()),
                _ => Content::Formula(f.clone()),
            },
        };
        table.set_content(cell.row, cell.col, content);
    }
    table_look(source, &mut table, picture);
    // Pages '09 writes numbers in the format of the system, as it shows
    // them, whatever the language of the document.
    let locale = desk_model::table::Locale::system();
    for cell in source.cells.iter().filter(|c| c.rows > 1 || c.cols > 1) {
        let area = Area {
            row: cell.row,
            col: cell.col,
            rows: cell.rows,
            cols: cell.cols,
        };
        let _ = table.merge(area, &locale);
    }
    table
}

/// How a number format of Pages '09 writes negatives.
pub(super) fn negative(format: &tables::NumberFormat) -> Negative {
    match format.negative {
        1 => Negative::Red,
        2 => Negative::Parentheses,
        3 => Negative::RedParentheses,
        _ => Negative::Minus,
    }
}

/// The format of a cell of Pages '09 as a format of tables (TAB-28).
pub(super) fn cell_format(format: &tables::CellFormat) -> desk_model::table::Format {
    use desk_model::table::{CustomFormat, DurationStyle, Format};
    let custom = |name: &str, pattern: &str| {
        if pattern.is_empty() {
            Format::Automatic
        } else {
            Format::Custom(CustomFormat {
                name: name.to_owned(),
                pattern: pattern.into(),
            })
        }
    };
    match format {
        tables::CellFormat::Automatic | tables::CellFormat::Other(_) => Format::Automatic,
        tables::CellFormat::Currency(n) => Format::Currency {
            symbol: match n.currency.as_str() {
                "BRL" | "" => "R$".to_owned(),
                "USD" => "US$".to_owned(),
                "EUR" => "€".to_owned(),
                "GBP" => "£".to_owned(),
                "JPY" => "¥".to_owned(),
                code => code.to_owned(),
            },
            decimals: n.decimals.map(|d| d.min(30)),
            thousands: n.thousands,
            negative: negative(n),
            accounting: n.accounting,
        },
        tables::CellFormat::Percent(n) => Format::Percent {
            decimals: n.decimals.map(|d| d.min(30)),
            thousands: n.thousands,
            negative: negative(n),
        },
        tables::CellFormat::Scientific(n) => Format::Scientific {
            decimals: n.decimals.map(|d| d.min(30)),
        },
        tables::CellFormat::Text => Format::Text,
        // The pattern of a date of Pages '09, as `dd/MM/yy HH:mm`, is in
        // the syntax of the custom formats of tables.
        tables::CellFormat::DateTime(pattern) => custom(pattern, pattern),
        tables::CellFormat::Duration(pattern) => Format::Duration {
            style: if pattern.contains(':') {
                DurationStyle::Clock
            } else {
                DurationStyle::Compact
            },
            units: duration_units(pattern),
        },
        tables::CellFormat::Base(n) => Format::Base {
            base: n.base.filter(|b| (2..=36).contains(b)).unwrap_or(10),
            places: n.base_places.unwrap_or(0).min(32),
            twos_complement: n.base_minus == Some(false),
        },
        tables::CellFormat::Custom(n) => {
            custom(n.name.as_deref().unwrap_or(&n.pattern), &n.pattern)
        }
    }
}

/// The units of a pattern of durations of Pages '09, such as
/// `hhh mmm sss`: the first and the last one named.
fn duration_units(
    pattern: &str,
) -> Option<(
    desk_model::table::DurationUnit,
    desk_model::table::DurationUnit,
)> {
    use desk_model::table::DurationUnit;
    let mut units = pattern.chars().filter_map(|c| match c {
        'w' => Some(DurationUnit::Weeks),
        'd' => Some(DurationUnit::Days),
        'h' => Some(DurationUnit::Hours),
        'm' => Some(DurationUnit::Minutes),
        's' => Some(DurationUnit::Seconds),
        'f' | 'S' => Some(DurationUnit::Milliseconds),
        _ => None,
    });
    let first = units.next()?;
    let last = units.next_back().unwrap_or(first);
    Some((first.min(last), first.max(last)))
}

/// A rule of conditional formatting of Pages '09 as one of tables
/// (TAB-21): none for a kind of condition whose code the project's files
/// do not show (B-050).
fn cell_rule(rule: &tables::CellRule) -> Option<desk_model::table::Rule> {
    use desk_model::table::{Condition, Num, Operand, Rule, RuleKind, RuleStyle};
    let operand = |i: usize| match rule.operands.get(i)? {
        tables::RuleOperand::Number(n) => Some(Operand::Number(Num(*n))),
        tables::RuleOperand::Text(t) => Some(Operand::Text(t.clone())),
    };
    let condition = match rule.kind {
        // tab-21: the rule that Pages saved as not equal to 50.
        6 => Condition::NotEqual(operand(0)?),
        _ => return None,
    };
    Some(Rule {
        kind: RuleKind::Number,
        condition,
        style: RuleStyle {
            text_color: rule.font_color.map(rgba),
            bold: rule.bold,
            italic: rule.italic,
            underline: rule.underline,
            strike: rule.strike,
            fill: rule.fill.map(rgba),
        },
    })
}

/// The look of a table of Pages '09 on a table of the model (B-049).
fn table_look(
    source: &tables::Table,
    table: &mut desk_model::Table,
    picture: impl Fn(&str) -> Option<desk_model::Picture>,
) {
    use desk_model::table::{HAlign, VAlign};
    let look = |i: Option<usize>| i.and_then(|i| source.looks.get(i));
    let fill_of = |look: &tables::CellLook| model_fill(look.cell.get("fill"), &picture);
    let color_of = |i: Option<usize>| match look(i).and_then(fill_of) {
        Some(Fill::Color(color)) => Some(color),
        _ => None,
    };
    // The parts of the table, from its table style.
    let [header_row, header_column, footer, body] = source.part_looks;
    if source.part_looks.iter().any(Option::is_some) {
        table.style.header_row_fill = color_of(header_row);
        table.style.header_column_fill = color_of(header_column);
        table.style.footer_fill = color_of(footer);
        table.style.body_fill = color_of(body);
    }
    table.style.alternating = source.banded.map(rgba);
    let body_look = look(body);
    let (font, size) = match body_look {
        Some(l) => (
            l.text
                .string("fontName")
                .filter(|n| !n.is_empty())
                .map(|n| font_face(n).0),
            l.text.number("fontSize").filter(|s| *s > 0.0),
        ),
        None => (None, None),
    };
    if let Some(font) = &font {
        table.style.font = font.clone();
    }
    if let Some(size) = size {
        table.style.font_size = (size * 1000.0).round() as u32;
    }
    if let Some(Value::Padding { left, .. }) = body_look.and_then(|l| l.layout.get("padding")) {
        table.style.padding = (left.max(0.0) * 1000.0).round() as u32;
    }
    let of_table = table.style.padding;
    let (rows, cols) = (source.rows(), source.cols());
    for r in 0..rows {
        for c in 0..cols {
            let index = source
                .cell_looks
                .get((r * cols + c) as usize)
                .copied()
                .flatten();
            let Some(look) = look(index) else { continue };
            let area_fill = match table.region(r, c) {
                desk_table::Region::HeaderRow => table.style.header_row_fill,
                desk_table::Region::HeaderColumn => table.style.header_column_fill,
                desk_table::Region::Footer => table.style.footer_fill,
                desk_table::Region::Body => table.style.body_fill,
            };
            let style = &mut table.cell_mut(r, c).style;
            let fill = fill_of(look);
            if fill != area_fill.map(Fill::Color) {
                // A cell without a fill in a part that has one shows the
                // page through it.
                style.fill = Some(fill.unwrap_or(Fill::NOTHING));
            }
            let text = &look.text;
            let bold = |on: bool| on.then_some(FontWeight::BOLD);
            style.text.change_letters(|letters| {
                if let Some(name) = text.string("fontName").filter(|n| !n.is_empty()) {
                    let (family, weight, italic) = font_face(name);
                    letters.weight = bold(weight.is_bold());
                    letters.italic = italic.then_some(true);
                    if Some(&family) != font.as_ref() {
                        letters.font_family = Some(family.into());
                    }
                }
                if let Some(on) = text.number("bold") {
                    letters.weight = bold(on != 0.0);
                }
                if let Some(on) = text.number("italic") {
                    letters.italic = (on != 0.0).then_some(true);
                }
                if let Some(s) = text.number("fontSize").filter(|s| *s > 0.0)
                    && Some(s) != size
                {
                    letters.font_size = Some(Length::from_pt(s));
                }
                if let Some(Value::Color(color)) = text.get("fontColor") {
                    let color = rgba(*color);
                    letters.color = Some(color).filter(|color| *color != desk_model::Rgba::BLACK);
                }
            });
            style.h_align = match text.number("alignment").map(|a| a as i64) {
                Some(0) => HAlign::Left,
                Some(1) => HAlign::Right,
                Some(2) => HAlign::Center,
                Some(3) => HAlign::Justify,
                // Natural, by the kind of the value.
                Some(4) => HAlign::Auto,
                // A style that does not say is left aligned, as Pages
                // shows the numbers of tab-14.
                _ => HAlign::Left,
            };
            style.v_align = match look.layout.number("verticalAlignment").map(|a| a as i64) {
                Some(1) => VAlign::Middle,
                Some(2) => VAlign::Bottom,
                _ => VAlign::Top,
            };
            if let Some(Value::Padding { left, .. }) = look.layout.get("padding") {
                let inset = (left.max(0.0) * 1000.0).round() as u32;
                style.inset = Some(inset).filter(|inset| *inset != of_table);
            }
            if let Some(wrap) = look.cell.number("SFTCellTextWrapProperty") {
                style.wrap = wrap != 0.0;
            }
            let format = cell_format(&look.format);
            let rules: Vec<_> = look.rules.iter().filter_map(cell_rule).collect();
            let cell = table.cell_mut(r, c);
            cell.format = format;
            if !rules.is_empty() {
                cell.rules = rules.into();
            }
        }
    }
    // The lines.
    let border = |stroke: &Option<Stroke>| stroke.as_ref().and_then(border);
    if source.h_lines.len() == ((rows + 1) * cols) as usize {
        for i in 0..=rows {
            for c in 0..cols {
                table.set_h_border(i, c, border(&source.h_lines[(i * cols + c) as usize]));
            }
        }
    }
    if source.v_lines.len() == (rows * (cols + 1)) as usize {
        for r in 0..rows {
            for j in 0..=cols {
                table.set_v_border(r, j, border(&source.v_lines[(r * (cols + 1) + j) as usize]));
            }
        }
    }
    table.settle_lines();
}

/// A line of a table or of a chart; none for an empty one.
pub(super) fn border(stroke: &Stroke) -> Option<Border> {
    let style = match &stroke.pattern {
        StrokePattern::Empty => return None,
        StrokePattern::Solid => LineStyle::Solid,
        StrokePattern::Dashes(d) if d.first().is_some_and(|d| *d < 1.5) => LineStyle::Dotted,
        StrokePattern::Dashes(_) => LineStyle::Dashed,
    };
    Some(Border {
        width: (stroke.width * 1000.0).round().clamp(1.0, 100_000.0) as u32,
        color: rgba(stroke.color),
        style,
    })
}

/// Puts on the cells of a table the comments of Pages '09 on them, which
/// name the object ID of the cell in `sl:cell-annotations` (W149,
/// TAB-27).
pub(super) fn comment_cells(
    importer: &mut Importer<'_>,
    source: &PagesDocument,
    drawable: &Drawable,
    object: &mut Object,
) -> Result<(), FilterError> {
    let (DrawableKind::Table(cells), ObjectKind::Table(table)) = (&drawable.kind, &mut object.kind)
    else {
        return Ok(());
    };
    for (row, col, target) in &cells.comments {
        let Some(annotation) = source.annotations.iter().find(|a| &a.target == target) else {
            continue;
        };
        let (row, col) = (table.span(*row, *col).row, table.span(*row, *col).col);
        if Arc::make_mut(table).cell(row, col).comment.is_some() {
            continue;
        }
        let id = importer.document.new_id();
        importer.document.apply(Op::SetComment {
            id,
            comment: Some(desk_model::Comment {
                id,
                author: "".into(),
                date: None,
                text: annotation.text.as_str().into(),
                replies: std::sync::Arc::new([]),
                surface: None,
            }),
        })?;
        Arc::make_mut(table).cell_mut(row, col).comment = std::num::NonZeroU64::new(id.get());
        importer.comments_on_objects.insert(target.clone());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_formula_of_an_unknown_function_keeps_its_value() {
        assert!(computable("=SUM(A1:B1)*2"));
        assert!(!computable("=STOCK(\"AAPL\",0)"));
        assert!(!computable("=SUM(STOCK(\"AAPL\",0))"));
        let cell = |content, value| tables::TableCell {
            content,
            value,
            rows: 1,
            cols: 1,
            ..tables::TableCell::default()
        };
        let source = tables::Table {
            widths: vec![50.0],
            heights: vec![20.0],
            cells: vec![cell(
                tables::CellContent::Formula("=STOCK(\"AAPL\",0)".into()),
                tables::CellContent::Number(3.0),
            )],
            ..tables::Table::default()
        };
        let table = table_of(&source, |_| None);
        assert_eq!(
            table.cell(0, 0).content,
            desk_model::table::Content::Number(desk_model::table::Num(3.0))
        );
    }
}
