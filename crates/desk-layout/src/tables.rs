// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tables and charts on the pages: where the rows, columns and the text
//! of the cells go, and what a chart draws, with its text laid out
//! (TAB-01, TAB-04, TAB-14, TAB-20, TAB-21, GRF-01, GRF-08).

use std::cell::RefCell;
use std::sync::Arc;

use desk_model::table::{
    CellFill, CellText, Content, ErrorKind, Format, HAlign, Locale, VAlign, Value, Values,
};
use desk_model::{
    Alignment, CellStyle, CharAttrs, Document, FontWeight, LineStyle, NodeId, ParaAttrs, Paragraph,
    Rgba, RichText, Run, Styles, Table, cell_sample, look_in, spread,
};
use desk_text::{Column, FieldValues, ParagraphText, TextSystem};

use crate::pages::{PlacedLine, column_block};
use crate::table_reuse::{Made, OldRow, keep, keep_measured};

/// A cell of a table, laid out.
#[derive(Clone, Debug)]
pub struct CellLayout {
    /// The row of the cell, or of the first cell of merged cells.
    pub row: u32,
    /// The column.
    pub col: u32,
    /// Its box, from the top left corner of the table's frame: left,
    /// top, width and height.
    pub rect: (f32, f32, f32, f32),
    /// Its fill: of the cell, of its rules, of alternating rows or of its
    /// part of the table.
    pub fill: Option<CellFill>,
    /// Its text, from the top left corner of the frame.
    pub lines: Vec<PlacedLine>,
    /// Where its text links to.
    pub link: Option<Arc<str>>,
    /// How tall its text and its objects are, which its rows make room for.
    content: f32,
    /// What its rules change in it.
    rule: desk_model::table::RuleStyle,
    /// Whether its text does not fit and is cut, with the + mark shown
    /// in the corner (TAB-20).
    pub overflow: bool,
    /// The objects in its lines after its text, each on a line of its
    /// own, no wider than the cell, as Pages 15.4 shows a picture pasted
    /// into a cell (W106): the object and its box from the top left
    /// corner of the frame.
    pub objects: Vec<(desk_model::NodeId, (f32, f32, f32, f32))>,
    /// What it shows in place of its text.
    pub mark: Option<PlacedMark>,
    /// Whether its formula warns of something, which its corner shows (T109).
    pub warns: bool,
}

/// The side of the mark of a warning, in points.
pub const WARNING_SIDE: f32 = 7.0;

/// What a cell shows in place of its text (T088, T089, T109).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CellMark {
    /// A checkbox, and whether it is checked.
    Checkbox(bool),
    /// So many of the five stars.
    Stars(f32),
    /// The error that its formula gives.
    Error(ErrorKind),
}

/// The mark of a cell in its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedMark {
    /// What it is.
    pub mark: CellMark,
    /// Its box from the top left corner of the cell: left, top, width and
    /// height.
    pub rect: (f32, f32, f32, f32),
    /// The color of the letters of the cell.
    pub color: Rgba,
}

/// The sides of the checkboxes and of the stars, for letters of size one.
const MARK_SIDE: f32 = 1.1;

impl CellMark {
    /// Its width for a height of one.
    fn width(self) -> f32 {
        match self {
            Self::Checkbox(_) | Self::Error(_) => 1.0,
            Self::Stars(_) => desk_model::table::MOST_STARS as f32,
        }
    }
}

impl CellLayout {
    /// Whether a point of the frame is on the mark of the cell, and how far
    /// along it, from 0 to 1.
    pub fn along_mark(&self, x: f32, y: f32) -> Option<f32> {
        let (left, top, width, height) = self.mark?.rect;
        let (x, y) = (x - self.rect.0 - left, y - self.rect.1 - top);
        let on = (0.0..width).contains(&x) && (0.0..height).contains(&y);
        on.then_some(x / width)
    }

    /// Whether a point of the frame is on the mark of its error or of its
    /// warning, which show a message.
    pub fn on_message(&self, x: f32, y: f32) -> bool {
        let (x0, y0) = (x - self.rect.0, y - self.rect.1);
        let corner = x0 >= 0.0 && y0 >= 0.0 && x0 + y0 < WARNING_SIDE;
        (self.warns && corner) || (self.has_error() && self.along_mark(x, y).is_some())
    }

    fn has_error(&self) -> bool {
        let error = |placed: PlacedMark| matches!(placed.mark, CellMark::Error(_));
        self.mark.is_some_and(error)
    }

    /// Whether it shows an error or a warning.
    pub fn has_message(&self) -> bool {
        self.warns || self.has_error()
    }

    /// Its lines where a page shows them, with the top left corner of the
    /// frame of the table at a point.
    pub fn lines_from(&self, x: f32, y: f32) -> Vec<PlacedLine> {
        let mut lines = self.lines.clone();
        shift(&mut lines, x, y);
        lines
    }
}

/// The room between the text of a cell and the objects after it, and
/// between those objects, in points (W106).
const CELL_OBJECT_GAP: f32 = 2.0;

/// The sizes of the objects in the lines of a cell, made no wider than
/// `width` and keeping their proportions (W106): those the document has
/// in the lines of text.
fn cell_objects(
    document: &Document,
    cell: &desk_model::table::Cell<RichText>,
    width: f32,
) -> Vec<(desk_model::NodeId, f32, f32)> {
    cell.objects
        .iter()
        .filter_map(|id| {
            let id = desk_model::NodeId::from_nonzero(*id);
            let object = document.objects().get(id)?;
            if object.anchor != desk_model::Anchor::InText {
                return None;
            }
            let (w, h) = (
                object.frame.width.to_pt() as f32,
                object.frame.height.to_pt() as f32,
            );
            let scale = if w > width && w > 0.0 { width / w } else { 1.0 };
            Some((id, (w * scale).max(1.0), (h * scale).max(1.0)))
        })
        .collect()
}

/// How tall the objects of a cell are, with the room before and between
/// them.
fn objects_height(objects: &[(desk_model::NodeId, f32, f32)], after_text: bool) -> f32 {
    if objects.is_empty() {
        return 0.0;
    }
    let gaps = objects.len() as f32 - if after_text { 0.0 } else { 1.0 };
    objects.iter().map(|o| o.2).sum::<f32>() + gaps * CELL_OBJECT_GAP
}

/// A table laid out: the edges of its columns and rows and its cells.
#[derive(Clone, Debug, Default)]
pub struct TableLayout {
    /// The start edge of each column and the end edge of the last, from
    /// the start of the table: from the left of the frame, or from its
    /// right when the table goes from right to left (W139); the place on
    /// the frame of an edge is [`TableLayout::col_x`].
    pub cols: Vec<f32>,
    /// Whether the columns go from right to left (W139).
    pub rtl: bool,
    /// The top edge of each row and the bottom edge of the last, from the
    /// top of the frame, below the name.
    pub rows: Vec<f32>,
    /// The visible cells: those not hidden under merged cells.
    pub cells: Vec<Arc<CellLayout>>,
    /// The name above the table, when it shows.
    pub name: Vec<PlacedLine>,
    /// The line around the name, when Outline Table Title is on: its
    /// left, top, width and height from the top left of the frame
    /// (PXV-15).
    pub name_outline: Option<(f32, f32, f32, f32)>,
    /// What it was laid out by, when the next layout may take its rows.
    pub(crate) made: Option<Arc<Made>>,
}

impl TableLayout {
    /// Where an edge of the columns is, from the left of the frame: the
    /// start edge of column `edge`, or the end edge of the last.
    pub fn col_x(&self, edge: usize) -> f32 {
        let x = self.cols.get(edge).copied().unwrap_or(0.0);
        if self.rtl { self.width() - x } else { x }
    }

    /// The values that it shows, for a large table, whose formulas take long
    /// to compute again.
    pub fn values(&self) -> Option<&Arc<Values>> {
        self.made.as_ref().map(|made| &made.values)
    }

    /// The width of the table.
    pub fn width(&self) -> f32 {
        self.cols.last().copied().unwrap_or(0.0)
    }

    /// The height of the table, with its name.
    pub fn height(&self) -> f32 {
        self.rows.last().copied().unwrap_or(0.0)
    }

    /// The cell at a point of the frame, as the first cell of merged
    /// cells; none outside the grid.
    pub fn cell_at(&self, x: f32, y: f32) -> Option<(u32, u32)> {
        self.cells
            .iter()
            .find(|c| {
                x >= c.rect.0 && x < c.rect.0 + c.rect.2 && y >= c.rect.1 && y < c.rect.1 + c.rect.3
            })
            .map(|c| (c.row, c.col))
    }

    /// The box of a cell, or of the merged cells it is part of.
    pub fn cell_rect(&self, row: u32, col: u32) -> Option<(f32, f32, f32, f32)> {
        let r = row as usize;
        let c = col as usize;
        if r + 1 >= self.rows.len() || c + 1 >= self.cols.len() {
            return None;
        }
        self.cells
            .iter()
            .find(|cell| cell.row == row && cell.col == col)
            .map(|cell| cell.rect)
            .or(Some((
                self.col_x(if self.rtl { c + 1 } else { c }),
                self.rows[r],
                self.cols[c + 1] - self.cols[c],
                self.rows[r + 1] - self.rows[r],
            )))
    }
}

/// What the rules of a cell, and its negative number in red, set over its
/// letters.
fn rule_attrs(rule: &desk_model::table::RuleStyle, red: bool) -> CharAttrs {
    let line = |on: bool| {
        if on {
            LineStyle::Single
        } else {
            LineStyle::None
        }
    };
    CharAttrs {
        weight: rule.bold.map(|bold| FontWeight::NORMAL.with_bold(bold)),
        italic: rule.italic,
        underline: rule.underline.map(line),
        strikethrough: rule.strike.map(line),
        color: (rule.text_color).or(red.then_some(Rgba::rgb(0xe0, 0x1b, 0x24))),
        ..CharAttrs::default()
    }
}

/// The lines of text laid out in a column of a width, from its top left
/// corner: one paragraph for each line of the text.
pub(crate) fn text_lines(
    document: &Document,
    text: &str,
    attrs: &CharAttrs,
    alignment: Alignment,
    width: f32,
    system: &mut TextSystem,
) -> Vec<PlacedLine> {
    let ltr = desk_model::Direction::LeftToRight;
    text_lines_in(document, text, attrs, alignment, ltr, width, system)
}

/// How the paragraphs of a cell stand in its look: with no space around
/// them, nor of their style.
fn para_attrs(alignment: Alignment, direction: desk_model::Direction) -> ParaAttrs {
    ParaAttrs {
        alignment: Some(alignment),
        direction: Some(direction),
        space_before: Some(desk_model::Length::ZERO),
        space_after: Some(desk_model::Length::ZERO),
        first_line_indent: Some(desk_model::Length::ZERO),
        left_indent: Some(desk_model::Length::ZERO),
        right_indent: Some(desk_model::Length::ZERO),
        line_spacing: Some(desk_model::LineSpacing::SINGLE),
        ..ParaAttrs::default()
    }
}

/// The same, from right to left or from left to right (W139).
fn text_lines_in(
    document: &Document,
    text: &str,
    attrs: &CharAttrs,
    alignment: Alignment,
    direction: desk_model::Direction,
    width: f32,
    system: &mut TextSystem,
) -> Vec<PlacedLine> {
    let styles = document.styles();
    let settings = document.text_settings();
    let mut out = Vec::new();
    let mut y = 0.0;
    let id = NodeId::new(u64::MAX).expect("not zero");
    for (i, line_text) in text.split('\n').enumerate() {
        let paragraph = Paragraph::from_runs(
            id,
            styles.default_paragraph(),
            para_attrs(alignment, direction),
            [Run::with_attrs(line_text, None, attrs.clone())],
        );
        let Ok(paragraph) = paragraph else { continue };
        let prepared = ParagraphText::new_in_document_with(
            styles,
            settings,
            &paragraph,
            None,
            Default::default(),
        );
        let laid = system.layout(&prepared, &Column::new(width.max(1.0)), 0.0);
        let first_top = laid.lines.first().map_or(0.0, |l| l.top);
        let mut bottom = y;
        for (n, line) in laid.lines.into_iter().enumerate() {
            bottom = y + line.top - first_top + line.height;
            out.push(PlacedLine {
                paragraph: i,
                index: n,
                origin: (0.0, y - first_top),
                line,
                around: None,
                turn: None,
            });
        }
        y = bottom;
    }
    out
}

fn lines_height(lines: &[PlacedLine]) -> f32 {
    lines.iter().map(PlacedLine::bottom).fold(0.0, f32::max)
}

/// A paragraph of a cell whose text does not wrap, which has no other side
/// to stand at.
fn starts_at_side(paragraph: &Paragraph) -> Paragraph {
    let left = ParaAttrs {
        alignment: Some(Alignment::Left),
        ..ParaAttrs::default()
    };
    paragraph.clone().with_attrs(&left)
}

pub(crate) fn lines_width(lines: &[PlacedLine]) -> f32 {
    lines
        .iter()
        .map(|l| l.line.x + l.line.advance)
        .fold(0.0, f32::max)
}

pub(crate) fn shift(lines: &mut [PlacedLine], dx: f32, dy: f32) {
    for l in lines {
        l.origin.0 += dx;
        l.origin.1 += dy;
        l.turn = l.turn.map(|turn| turn.moved(dx, dy));
    }
}

/// The text of a cell while it is typed. The rest of the table shows the
/// values from before, as in Numbers 16.0, where a formula changes when the
/// cursor leaves the cell it reads (B-317-text-of-cells AC-3).
#[derive(Clone, Debug)]
pub struct EditedCell {
    /// The table.
    pub table: NodeId,
    /// The cell: its row and its column.
    pub cell: (u32, u32),
    /// Its text.
    pub text: RichText,
    /// The values of the table when the cursor went in.
    pub values: Arc<Values>,
    /// Whether the cell held a number then, which says where text aligned by
    /// what it holds stands.
    pub numeric: bool,
}

thread_local! {
    static EDITED: RefCell<Option<Arc<EditedCell>>> = const { RefCell::new(None) };
}

/// Lays out a document with `layout` while the text of a cell is typed.
pub fn with_edited_cell<T>(cell: Arc<EditedCell>, layout: impl FnOnce() -> T) -> T {
    let was = EDITED.replace(Some(cell));
    let out = layout();
    EDITED.set(was);
    out
}

/// The cell of a table whose text is typed, inside [`with_edited_cell`].
pub(crate) fn edited_cell(table: NodeId) -> Option<Arc<EditedCell>> {
    EDITED.with_borrow(|cell| cell.clone().filter(|cell| cell.table == table))
}

/// What the cells of a table are laid out by.
struct Cells<'a> {
    document: &'a Document,
    table: &'a Table,
    locale: &'a Locale,
    values: &'a Values,
    numbers: &'a FieldValues,
    edited: Option<&'a EditedCell>,
    /// The start edge of each column, and the end edge of the last.
    cols: &'a [f32],
    /// What the table sets for the letters of its cells.
    letters: CharAttrs,
    /// The styles of the document, with the look of the cells of the table.
    styles: Styles,
}

/// The content of a cell laid out at its width, before the height of its
/// rows is known.
struct Prepared {
    row: u32,
    col: u32,
    rows: u32,
    lines: Vec<PlacedLine>,
    depth: f32,
    align: HAlign,
    fill: Option<CellFill>,
    symbol: Vec<PlacedLine>,
    objects: Vec<(NodeId, f32, f32)>,
    /// What shows in place of the text, with the width and the height that
    /// it has where there is room.
    mark: Option<(CellMark, f32, f32, Rgba)>,
    /// The room between the borders and the text.
    pad: f32,
    rule: desk_model::table::RuleStyle,
}

impl Prepared {
    /// How tall the text and the objects are.
    fn height(&self) -> f32 {
        self.depth + objects_height(&self.objects, !self.lines.is_empty())
    }
}

/// A cell that waits for the height of its rows.
enum Waiting {
    New(Prepared),
    /// One of the layout made before, now at a row and with a fill.
    Kept(Arc<CellLayout>, u32, Option<CellFill>),
}

impl<'a> Cells<'a> {
    fn new(
        (document, table): (&'a Document, &'a Table),
        locale: &'a Locale,
        values: &'a Values,
        numbers: &'a FieldValues,
        edited: Option<&'a EditedCell>,
        cols: &'a [f32],
    ) -> Self {
        let rtl = table.options.right_to_left;
        let (lines, letters) = desk_model::table_look(&table.style, rtl);
        Self {
            document,
            table,
            locale,
            values,
            numbers,
            edited,
            cols,
            styles: document.styles().with_cell_look(lines, letters.clone()),
            letters,
        }
    }

    /// The text being typed in a cell, if any is.
    fn typed(&self, row: u32, col: u32) -> Option<&EditedCell> {
        self.edited.filter(|edited| edited.cell == (row, col))
    }

    /// The width of a cell, or of the merged cells it is the first of.
    fn width(&self, row: u32, col: u32) -> f32 {
        let span = self.table.span(row, col);
        self.cols[span.col_end() as usize] - self.cols[span.col as usize]
    }

    fn prepare(&self, r: u32, c: u32, system: &mut TextSystem) -> Prepared {
        let Self {
            document,
            table,
            styles,
            ..
        } = self;
        let span = table.span(r, c);
        let cell = table.cell(r, c);
        let width = self.width(r, c);
        let typed = self.typed(r, c);
        let shown = table.shown(self.values, r, c, self.locale);
        let rule = table.rule_style(self.values, r, c);
        // Its look, with the rules over it.
        let rule_attrs = rule_attrs(&rule, shown.red);
        let mut look = look_in(table, table.region(r, c), &cell.style, styles);
        if !rule_attrs.is_empty() {
            look.change_letters(|letters| letters.merge(&rule_attrs));
        }
        let sample = cell_sample(&CellStyle {
            text: look.clone(),
            ..cell.style.clone()
        });
        let letter = sample.runs().next().and_then(|run| run.style);
        // Most cells set nothing but letters over the table.
        let simple = look.is_of_letters();
        let attrs = if simple {
            let mut attrs = self.letters.clone();
            attrs.merge(look.letters());
            attrs
        } else {
            (styles.resolve_character(sample.style(), letter, look.letters())).into()
        };
        let mark = match (&cell.format, self.values.get(r, c)) {
            _ if typed.is_some() => None,
            (_, Value::Error(error)) => Some(CellMark::Error(*error)),
            (Format::Checkbox, Value::Bool(on)) => Some(CellMark::Checkbox(*on)),
            (Format::Rating, Value::Number(n)) => Some(CellMark::Stars(*n as f32)),
            _ => None,
        };
        let mark = mark.map(|mark| {
            let look = styles.resolve_character(sample.style(), letter, look.letters());
            let side = look.font_size.to_pt() as f32 * MARK_SIDE;
            (mark, side * mark.width(), side, look.color)
        });
        let text = match (typed, &cell.content) {
            _ if mark.is_some() => "".into(),
            (Some(typed), _) => typed.text.clone(),
            (None, Content::Text(text)) => text.clone(),
            _ => shown.text.as_str().into(),
        };
        let numeric = typed.map_or(shown.numeric, |typed| typed.numeric);
        // From right to left, the cells read from right to left, and
        // text starts on the right and numbers end on the left
        // (W139): those of the table, or the cell by its own look.
        let stands = styles.resolve_paragraph(sample.style(), sample.attrs());
        let direction = if table.options.right_to_left && sample.attrs().direction.is_none() {
            desk_model::Direction::RightToLeft
        } else {
            stands.direction
        };
        let turned = direction == desk_model::Direction::RightToLeft;
        let alignment = match (stands.alignment, numeric != turned) {
            _ if matches!(mark, Some((CellMark::Error(_), ..))) => Alignment::Center,
            (Alignment::Auto, _) if matches!(mark, Some((CellMark::Checkbox(_), ..))) => {
                Alignment::Center
            }
            (Alignment::Auto, _) if mark.is_some() && turned => Alignment::Right,
            (Alignment::Auto, _) if mark.is_some() => Alignment::Left,
            (Alignment::Auto, false) => Alignment::Left,
            (Alignment::Auto, true) => Alignment::Right,
            (alignment, _) => alignment,
        };
        let pad = table.inset(r, c) as f32 / 1000.0;
        let inner = (width - 2.0 * pad).max(1.0);
        let wrap = cell.style.wrap;
        // Text that does not wrap has all the room it needs.
        let (across, room) = if wrap {
            (alignment, inner)
        } else {
            (Alignment::Left, 100_000.0)
        };
        let plain = text.plain();
        let (lines, depth) = if plain.is_empty() && typed.is_none() {
            (Vec::new(), 0.0)
        } else if !(simple && text.is_plain()) {
            // Paragraphs with looks of their own, or a cell with more
            // than letters set (B-317).
            let stands = ParaAttrs {
                alignment: Some(across),
                direction: Some(direction),
                ..ParaAttrs::default()
            };
            let sample = sample.with_attrs(&stands);
            let mut paragraphs = spread(&sample, &text.paragraphs(), Some(styles));
            if !wrap {
                paragraphs = paragraphs.iter().map(starts_at_side).collect();
            }
            let look = (styles, document.text_settings());
            column_block(look, &paragraphs, room, self.numbers, system)
        } else {
            let lines = text_lines_in(document, &plain, &attrs, across, direction, room, system);
            let depth = lines_height(&lines);
            (lines, depth)
        };
        let depth = mark.map_or(depth, |(_, _, height, _)| height);
        let symbol = match &shown.left_symbol {
            Some(s) if typed.is_none() => {
                text_lines(document, s, &attrs, Alignment::Left, inner, system)
            }
            _ => Vec::new(),
        };
        // The fill: the cell's own, its rules', alternating rows, or
        // that of its part of the table (TAB-14, TAB-21, TAB-22).
        let fill = rule
            .fill
            .map(CellFill::Color)
            .or_else(|| table.cell_fill(r, c));
        let objects = cell_objects(document, cell, inner);
        Prepared {
            row: r,
            col: c,
            rows: span.rows,
            objects,
            lines,
            depth,
            align: match alignment {
                Alignment::Center => HAlign::Center,
                Alignment::Right => HAlign::Right,
                _ => HAlign::Left,
            },
            fill,
            symbol,
            mark,
            pad,
            rule,
        }
    }

    /// A cell as it was laid out in a row before, when nothing that it shows
    /// changed but its fill.
    fn keep(&self, made: &Made, row: u32, old: &OldRow, cell: &Arc<CellLayout>) -> Option<Waiting> {
        let at = (row, cell.col);
        let rule = self.table.rule_style(self.values, row, cell.col);
        let own = self.table.cell(row, cell.col);
        // The objects in the lines are of the document.
        if rule != cell.rule || !own.objects.is_empty() {
            return None;
        }
        if let Some(was) = old.changed {
            // Text that does not wrap goes over the cell beside it when that
            // one is empty.
            let beside = (row, self.table.span(row, cell.col).col_end());
            let alone = own.style.wrap || beside.1 >= self.table.cols();
            let shows = made.shows_as(at, was, old.row);
            if !shows || !(alone || made.shows_as(beside, was, old.row)) {
                return None;
            }
        }
        let fill = rule.fill.map(CellFill::Color);
        let fill = fill.or_else(|| self.table.cell_fill(row, cell.col));
        Some(Waiting::Kept(cell.clone(), row, fill))
    }

    /// The row and the column of a cell, how many rows it takes, and the height
    /// that it needs.
    fn needs(&self, cell: &Waiting) -> (u32, u32, f32) {
        match cell {
            Waiting::New(p) => (p.row, p.rows, p.height() + 2.0 * p.pad),
            Waiting::Kept(cell, row, _) => {
                let pad = self.table.inset(*row, cell.col) as f32 / 1000.0;
                let rows = self.table.span(*row, cell.col).rows;
                (*row, rows, cell.content + 2.0 * pad)
            }
        }
    }

    /// Puts a cell in its place, whose top and height are given.
    fn settle(&self, cell: Waiting, y: f32, h: f32, system: &mut TextSystem) -> Arc<CellLayout> {
        let (cell, row, fill) = match cell {
            Waiting::New(prepared) => return Arc::new(self.place(prepared, y, h)),
            Waiting::Kept(cell, row, fill) => (cell, row, fill),
        };
        if (cell.rect.3 - h).abs() > 0.001 {
            let prepared = self.prepare(row, cell.col, system);
            return Arc::new(self.place(prepared, y, h));
        }
        let down = y - cell.rect.1;
        if (cell.row, &cell.fill) == (row, &fill) && down == 0.0 {
            return cell;
        }
        let mut cell = CellLayout::clone(&cell);
        shift(&mut cell.lines, 0.0, down);
        cell.rect.1 = y;
        cell.row = row;
        cell.fill = fill;
        Arc::new(cell)
    }

    /// Whether a cell holds something.
    fn is_filled(&self, row: u32, col: u32) -> bool {
        if let Some(edited) = self.typed(row, col) {
            return !edited.text.plain().is_empty();
        }
        !self.table.cell(row, col).content.is_empty()
            || *self.values.get(row, col) != desk_model::table::Value::Empty
    }

    /// Puts the content of a cell in its place, whose top and height are
    /// given.
    fn place(&self, mut p: Prepared, y: f32, h: f32) -> CellLayout {
        let table = self.table;
        let span = table.span(p.row, p.col);
        let style = &table.cell(p.row, p.col).style;
        let width = self.width(p.row, p.col);
        // From right to left, each cell goes as far from the right edge as
        // it would be from the left, with its text and objects (W139).
        let mut x = self.cols[span.col as usize];
        if table.options.right_to_left {
            x = self.cols[self.cols.len() - 1] - x - width;
        }
        let pad = p.pad;
        let inner_w = (width - 2.0 * pad).max(1.0);
        let text_h = p.height();
        // Text taller than its cell shows from its first line.
        let v_align = match p.mark {
            Some((CellMark::Error(_), ..)) => VAlign::Middle,
            _ => style.v_align,
        };
        let dy = match v_align {
            VAlign::Top => pad,
            VAlign::Middle => ((h - text_h) / 2.0).max(pad),
            VAlign::Bottom => (h - pad - text_h).max(pad),
        };
        let mut overflow = false;
        if style.wrap {
            shift(&mut p.lines, x + pad, y + dy);
        } else {
            // Text that does not wrap runs into the empty cells beside
            // it, or is cut with the + mark when they are not empty
            // (TAB-20).
            let natural = lines_width(&p.lines);
            let dx = match p.align {
                HAlign::Center => (inner_w - natural) / 2.0,
                HAlign::Right => inner_w - natural,
                _ => 0.0,
            };
            shift(&mut p.lines, x + pad + dx, y + dy);
            if natural > inner_w {
                let next = span.col_end() as usize;
                let blocked =
                    next >= table.cols() as usize || self.is_filled(span.row, next as u32);
                // From right to left, text that starts on the right runs
                // on to the left, into the next cell, and the cell before
                // it is on the right (W139).
                let back = if table.options.right_to_left {
                    HAlign::Left
                } else {
                    HAlign::Right
                };
                overflow = blocked || p.align == back;
            }
        }
        if text_h > h - pad {
            overflow = true;
        }
        let symbol_h = lines_height(&p.symbol);
        shift(&mut p.symbol, x + pad, y + (h - symbol_h).max(0.0) / 2.0);
        let mark = p.mark.map(|(mark, w, h, color)| {
            let scale = (inner_w / w).min(1.0);
            let (w, room) = (w * scale, inner_w - w * scale);
            let across = match p.align {
                HAlign::Center => room / 2.0,
                HAlign::Right => room,
                _ => 0.0,
            };
            // Smaller than its room, it stays in the middle of it.
            let down = dy + (h - h * scale) / 2.0;
            PlacedMark {
                mark,
                rect: (pad + across, down, w, h * scale),
                color,
            }
        });
        // The objects under the text, each on its own line, set across
        // as the text is.
        let mut objects = Vec::with_capacity(p.objects.len());
        let mut oy = y + dy + p.depth;
        for (i, (id, w, oh)) in p.objects.iter().enumerate() {
            if i > 0 || !p.lines.is_empty() {
                oy += CELL_OBJECT_GAP;
            }
            let dx = match p.align {
                HAlign::Center => (inner_w - w) / 2.0,
                HAlign::Right => inner_w - w,
                _ => 0.0,
            };
            objects.push((*id, (x + pad + dx.max(0.0), oy, *w, *oh)));
            oy += oh;
        }
        let mut lines = p.lines;
        lines.extend(p.symbol);
        CellLayout {
            row: p.row,
            col: p.col,
            rect: (x, y, width, h),
            content: text_h,
            rule: p.rule,
            fill: p.fill,
            lines,
            link: table.link(self.values, p.row, p.col).map(Into::into),
            overflow,
            objects,
            mark,
            warns: self.typed(p.row, p.col).is_none() && self.values.warns(p.row, p.col),
        }
    }
}

/// Lays out a table: the heights of its rows, which grow to fit the text
/// of their cells, and the text of each cell, with the values of its
/// formulas, in its format and the locale.
pub fn lay_out_table(
    document: &Document,
    table: &Table,
    system: &mut TextSystem,
    locale: &Locale,
    now: f64,
    numbers: &FieldValues,
) -> TableLayout {
    let values = document.table_values(table, now, locale);
    lay_out_typed(document, table, system, (locale, &values), numbers, None)
}

/// The same, with the values of the cells, and the text being typed in one
/// of them.
pub(crate) fn lay_out_typed(
    document: &Document,
    table: &Table,
    system: &mut TextSystem,
    (locale, values): (&Locale, &Arc<Values>),
    numbers: &FieldValues,
    edited: Option<&EditedCell>,
) -> TableLayout {
    let mut cols = vec![0.0f32];
    for c in 0..table.cols() {
        let last = *cols.last().unwrap_or(&0.0);
        cols.push(last + table.width(c) as f32 / 1000.0);
    }
    // The name above the table.
    let mut name = Vec::new();
    let mut name_outline = None;
    let mut top = 0.0;
    if table.options.show_name && !table.name.is_empty() {
        let attrs = CharAttrs {
            font_family: Some(table.style.font.as_str().into()),
            font_size: Some(desk_model::Length::from_millipoints(
                (table.style.font_size + 2_000) as i32,
            )),
            weight: Some(FontWeight::BOLD),
            ..CharAttrs::default()
        };
        let width = cols[cols.len() - 1];
        let align = if table.options.name_centered {
            Alignment::Center
        } else if table.options.right_to_left {
            // Over the first column (W139).
            Alignment::Right
        } else {
            Alignment::Left
        };
        name = text_lines(document, &table.name, &attrs, align, width, system);
        top = lines_height(&name) + 4.0;
        if table.options.name_outline {
            name_outline = Some((0.0, 0.0, width, top - 2.0));
        }
    }
    let look = Cells::new((document, table), locale, values, numbers, edited, &cols);
    let made = Made::new(
        document,
        (table, &look.styles),
        locale,
        values,
        numbers,
        system,
        edited.map(|edited| edited.cell.0),
    );
    let reused = made.as_ref().and_then(Made::reused);
    let mut waiting = Vec::new();
    for r in 0..table.rows() {
        let old = reused.as_ref().and_then(|reused| reused.row(r));
        if let Some((made, old)) = made.as_ref().zip(old) {
            for cell in old.cells {
                let kept = look.keep(made, r, &old, cell);
                waiting
                    .push(kept.unwrap_or_else(|| Waiting::New(look.prepare(r, cell.col, system))));
            }
            continue;
        }
        for c in 0..table.cols() {
            if !table.is_covered(r, c) {
                waiting.push(Waiting::New(look.prepare(r, c, system)));
            }
        }
    }
    // Row heights: at least the height set, and enough for the text of
    // the cells that start in the row and take one row; merged cells
    // taller than their rows make the last of them grow. Where the rows
    // keep their height, only the text being typed makes them grow.
    let mut heights: Vec<f32> = (0..table.rows())
        .map(|r| table.height(r) as f32 / 1000.0)
        .collect();
    let grows = |row| !table.options.fixed_rows || edited.is_some_and(|e| e.cell.0 == row);
    let needs: Vec<(u32, u32, f32)> = waiting
        .iter()
        .map(|cell| look.needs(cell))
        .map(|(row, count, need)| (row, count, if grows(row) { need } else { 0.0 }))
        .collect();
    for (row, _, need) in needs.iter().filter(|(_, rows, _)| *rows == 1) {
        let h = &mut heights[*row as usize];
        *h = h.max(*need);
    }
    for (row, count, need) in needs.iter().filter(|(_, rows, _)| *rows > 1) {
        let span: f32 = heights[*row as usize..(row + count) as usize].iter().sum();
        if *need > span {
            heights[(row + count - 1) as usize] += need - span;
        }
    }
    let mut rows = vec![top];
    for h in &heights {
        let last = *rows.last().unwrap_or(&top);
        rows.push(last + h);
    }
    let cells = (waiting.into_iter().zip(needs))
        .map(|(cell, (row, count, _))| {
            let y = rows[row as usize];
            let h = rows[(row + count) as usize] - y;
            look.settle(cell, y, h, system)
        })
        .collect();
    TableLayout {
        cols,
        rtl: table.options.right_to_left,
        rows,
        cells,
        name,
        name_outline,
        made: made.map(Arc::new),
    }
}

impl TableLayout {
    /// Lays out again only the cell being typed in, when no other cell looks
    /// different for it: a letter then costs the same in any table.
    /// Whether it could.
    pub fn retype(
        self: &mut Arc<Self>,
        document: &Document,
        table: &Table,
        edited: &EditedCell,
        numbers: &FieldValues,
        system: &mut TextSystem,
    ) -> bool {
        let (row, col) = edited.cell;
        let mut cells = self.cells.iter();
        let Some(at) = cells.position(|cell| (cell.row, cell.col) == (row, col)) else {
            return false;
        };
        let locale = document.locale();
        let values = &edited.values;
        let look = Cells::new(
            (document, table),
            &locale,
            values,
            numbers,
            Some(edited),
            &self.cols,
        );
        let was = &self.cells[at];
        let prepared =
            crate::with_vertical(document, system, |system| look.prepare(row, col, system));
        // The text beside a cell runs into it only while it is empty (TAB-20).
        let filled = |lines: &[PlacedLine]| lines.iter().any(|l| !l.line.range.is_empty());
        if (prepared.height() - was.content).abs() > 0.001
            || filled(&prepared.lines) != filled(&was.lines)
        {
            return false;
        }
        let cell = look.place(prepared, was.rect.1, was.rect.3);
        let laid = Arc::make_mut(self);
        laid.cells[at] = Arc::new(cell);
        if let Some(made) = &mut laid.made {
            let typed = &mut Arc::make_mut(made).typed;
            if !typed.contains(&row) {
                typed.push(row);
            }
        }
        keep(self);
        true
    }
}

/// The size of a table laid out: its width and its height with its name,
/// which its frame takes.
pub fn table_size(document: &Document, table: &Table, system: &mut TextSystem) -> (f32, f32) {
    crate::with_vertical(document, system, |system| {
        let layout = lay_out_table(
            document,
            table,
            system,
            &document.locale(),
            desk_model::table::now(),
            &FieldValues::default(),
        );
        let size = (layout.width(), layout.height());
        keep_measured(layout);
        size
    })
}

/// The heights that the rows of a table take when they grow with their text,
/// and are no higher than it needs, in points.
pub fn row_needs(document: &Document, table: &Table, system: &mut TextSystem) -> Vec<f32> {
    let mut open = table.clone();
    open.options.fixed_rows = false;
    for row in 0..open.rows() {
        open.set_height(row, 0);
    }
    crate::with_vertical(document, system, |system| {
        let locale = document.locale();
        let values = document.table_values(table, desk_model::table::now(), &locale);
        let known = (&locale, &values);
        let laid = lay_out_typed(
            document,
            &open,
            system,
            known,
            &FieldValues::default(),
            None,
        );
        laid.rows
            .windows(2)
            .map(|edges| edges[1] - edges[0])
            .collect()
    })
}

/// The width that a column needs for the text of each of its cells to stay
/// in one line, in points. None when nothing in them shows. The cells merged
/// with those of other columns do not count.
pub fn column_need(
    document: &Document,
    table: &Table,
    col: u32,
    system: &mut TextSystem,
) -> Option<f32> {
    crate::with_vertical(document, system, |system| {
        let mut open = table.clone();
        let alone = |row: &u32| {
            let span = table.span(*row, col);
            (span.row, span.col, span.cols) == (*row, col, 1)
        };
        let rows: Vec<u32> = (0..table.rows()).filter(alone).collect();
        for row in &rows {
            if open.cell(*row, col).style.wrap {
                open.cell_mut(*row, col).style.wrap = false;
            }
        }
        let locale = document.locale();
        let values = document.table_values(table, desk_model::table::now(), &locale);
        let numbers = FieldValues::default();
        let cols: Vec<f32> = (0..=table.cols()).map(|col| col as f32).collect();
        let look = Cells::new((document, &open), &locale, &values, &numbers, None, &cols);
        let needs = rows.iter().map(|row| {
            let cell = look.prepare(*row, col, system);
            let own = cell_objects(document, table.cell(*row, col), f32::MAX);
            let objects = own.into_iter().map(|(_, width, _)| width);
            let text = lines_width(&cell.lines) + lines_width(&cell.symbol);
            let text = cell.mark.map_or(text, |(_, width, ..)| width);
            let content = objects.fold(text, f32::max);
            (content, content + 2.0 * cell.pad)
        });
        (needs.filter(|(content, _)| *content > 0.0))
            .map(|(_, need)| need)
            .reduce(f32::max)
    })
}

/// A line of text of a chart, laid out.
#[derive(Clone, Debug)]
pub struct ChartLabel {
    /// The lines, placed so that the point of the label is at (0, 0).
    pub lines: Vec<PlacedLine>,
    /// The point of the label, from the top left corner of the frame.
    pub at: (f32, f32),
    /// The angle, counterclockwise in degrees.
    pub angle: f32,
    /// The left, the top, the width and the height of the lines, from the
    /// point of the label.
    pub frame: (f32, f32, f32, f32),
}

impl ChartLabel {
    pub(crate) fn new(lines: Vec<PlacedLine>, at: (f32, f32), angle: f32) -> Self {
        let top = |l: &PlacedLine| l.origin.1 + l.line.top;
        let left = lines.first().map_or(0.0, |l| l.origin.0);
        let first = lines.first().map_or(0.0, top);
        let foot = lines.last().map_or(0.0, |l| top(l) + l.line.height);
        Self {
            frame: (left, first, lines_width(&lines), foot - first),
            lines,
            at,
            angle,
        }
    }
}

/// A chart laid out: its shapes, and its text as lines.
#[derive(Clone, Debug, Default)]
pub struct ChartLayout {
    /// What the chart draws; its text marks are also in `labels`.
    pub drawing: desk_model::chart::Drawing,
    /// The text, laid out, in the order of the text marks.
    pub labels: Vec<ChartLabel>,
}

/// Lays out a chart in a frame of a size, measuring its text with the
/// fonts of the document.
pub fn lay_out_chart(
    document: &Document,
    chart: &desk_model::Chart,
    width: f32,
    height: f32,
    system: &mut TextSystem,
    locale: &Locale,
) -> ChartLayout {
    let attrs = |font: &str, size: f32, weight: u16, italic: bool| CharAttrs {
        font_family: Some(font.into()),
        font_size: Some(desk_model::Length::from_pt(f64::from(size))),
        weight: Some(FontWeight::new(weight)),
        italic: Some(italic),
        ..CharAttrs::default()
    };
    let cell = RefCell::new(&mut *system);
    let measure = |text: &str, size: f32| -> f32 {
        let lines = text_lines(
            document,
            text,
            &attrs(&chart.text.font, size, chart.text.face(), chart.text.italic),
            Alignment::Left,
            100_000.0,
            &mut cell.borrow_mut(),
        );
        lines_width(&lines)
    };
    let drawing = desk_model::chart::draw(chart, width, height, &measure, locale);
    let system = cell.into_inner();
    let mut labels = Vec::new();
    for mark in &drawing.marks {
        let desk_model::chart::Mark::Text {
            x,
            y,
            text,
            font,
            size,
            color,
            weight,
            italic,
            underline,
            strikethrough,
            background: _,
            shadow,
            align,
            angle,
            element: _,
            line: _,
        } = mark
        else {
            continue;
        };
        let line = |on: bool| match on {
            true => desk_model::LineStyle::Single,
            false => desk_model::LineStyle::None,
        };
        let mut lines = text_lines(
            document,
            text,
            &CharAttrs {
                color: Some(*color),
                underline: Some(line(*underline)),
                strikethrough: Some(line(*strikethrough)),
                shadow: Some(*shadow),
                ..attrs(font, *size, *weight, *italic)
            },
            Alignment::Left,
            100_000.0,
            system,
        );
        let w = lines_width(&lines);
        let baseline = lines.first().map_or(0.0, PlacedLine::baseline);
        let dx = match align {
            desk_model::chart::Align::Start => 0.0,
            desk_model::chart::Align::Middle => -w / 2.0,
            desk_model::chart::Align::End => -w,
        };
        shift(&mut lines, dx, -baseline);
        labels.push(ChartLabel::new(lines, (*x, *y), *angle));
    }
    ChartLayout { drawing, labels }
}
