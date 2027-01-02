// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The text of a cell of a table: plain, or paragraphs with looks of their
//! own (B-317).

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::{Arc, LazyLock};

use desk_table::{Area, Cell, CellText, Content, HAlign, Region, Rgba, TableStyle};

use crate::text::is_paragraph_separator;
use crate::{
    Alignment, CharAttrs, CharFormat, Direction, Document, Edit, FontWeight, Length, LineSpacing,
    LineStyle, ModelError, NodeId, ObjectKind, ParaAttrs, ParaFormat, Paragraph, Position, Run,
    StyleId, Styles, Table, TextStyling, Tracking,
};

/// The paragraph style that a paragraph of a cell has while it looks as the
/// cell does. No document lists it: the layout of a cell puts the look of
/// the cell in its place.
pub const CELL_STYLE: StyleId = NodeId::new(u64::MAX - 1).expect("not zero");

/// The identifier of every paragraph of a cell: nothing refers to one, and a
/// cell that is copied or sorted takes its paragraphs along.
const CELL_PARAGRAPH: NodeId = NodeId::new(u64::MAX).expect("not zero");

/// The text of a cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RichText {
    /// Text that looks as the cell does, with a line feed between
    /// paragraphs.
    Plain(String),
    /// Paragraphs, one of them at least with a look of its own.
    Paragraphs(Arc<[Paragraph]>),
}

impl RichText {
    /// The text of some paragraphs, plain when all of them look as the cell.
    pub fn from_paragraphs(paragraphs: impl IntoIterator<Item = Paragraph>) -> Self {
        let mut plain = true;
        let paragraphs: Arc<[Paragraph]> = paragraphs
            .into_iter()
            .map(|paragraph| {
                plain &= paragraph.style() == CELL_STYLE
                    && paragraph.attrs().is_empty()
                    && (paragraph.runs()).all(|run| run.style.is_none() && run.attrs.is_empty());
                paragraph.with_id(CELL_PARAGRAPH)
            })
            .collect();
        let rich = Self::Paragraphs(paragraphs);
        if plain {
            Self::Plain(rich.plain())
        } else {
            rich
        }
    }

    /// The paragraphs of the text. Those of plain text look as the cell.
    pub fn paragraphs(&self) -> Arc<[Paragraph]> {
        match self {
            Self::Plain(text) => (text.replace("\r\n", "\n"))
                .split(is_paragraph_separator)
                .map(|line| {
                    let runs = [Run::new(line)];
                    Paragraph::from_runs(CELL_PARAGRAPH, CELL_STYLE, ParaAttrs::default(), runs)
                        .unwrap_or_else(|_| Paragraph::new(CELL_PARAGRAPH, CELL_STYLE))
                })
                .collect(),
            Self::Paragraphs(paragraphs) => paragraphs.clone(),
        }
    }

    /// Whether every letter looks as the cell does.
    pub fn is_plain(&self) -> bool {
        matches!(self, Self::Plain(_))
    }
}

/// The look of the text of a whole cell, over that of the table: that of a
/// paragraph of one letter, with its paragraph style, the style of the letter
/// and what is set over both. Where the text sits across is that of the
/// [`CellStyle`], and here only when the text goes by what the cell holds and
/// its paragraph style says otherwise.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CellLook(Option<Arc<Paragraph>>);

/// How a cell of a table of a document looks.
pub type CellStyle = desk_table::CellStyle<CellLook>;

/// The look of a cell with none of its own.
static AS_TABLE: LazyLock<Paragraph> =
    LazyLock::new(|| one_letter(CELL_STYLE, ParaAttrs::default(), None, CharAttrs::default()));

fn one_letter(
    style: StyleId,
    paragraph: ParaAttrs,
    letter_style: Option<StyleId>,
    letters: CharAttrs,
) -> Paragraph {
    let letter = Run::with_attrs("A", letter_style, letters);
    Paragraph::from_runs(CELL_PARAGRAPH, style, paragraph, [letter])
        .expect("a letter ends no paragraph")
}

impl CellLook {
    /// The look of a paragraph and of its first letters, with nothing of
    /// their text.
    pub fn of(paragraph: &Paragraph) -> Self {
        let run = paragraph.runs().next();
        let look = one_letter(
            paragraph.style(),
            paragraph.attrs().without_structure(),
            run.and_then(|run| run.style),
            run.map(|run| run.attrs.without_field()).unwrap_or_default(),
        );
        Self((look != *AS_TABLE).then(|| Arc::new(look)))
    }

    /// The paragraph of one letter that has the look.
    pub fn paragraph(&self) -> &Paragraph {
        self.0.as_deref().unwrap_or(&AS_TABLE)
    }

    /// What is set over the letters of the cell.
    pub fn letters(&self) -> &CharAttrs {
        static NONE: LazyLock<CharAttrs> = LazyLock::new(CharAttrs::default);
        let run = self.paragraph().runs().next();
        run.map_or(&NONE, |run| &run.attrs)
    }

    /// Whether it sets nothing but the letters, over those of the table.
    pub fn is_of_letters(&self) -> bool {
        let look = self.paragraph();
        let letter = look.runs().next().and_then(|run| run.style);
        look.style() == CELL_STYLE && look.attrs().is_empty() && letter.is_none()
    }

    /// Whether it is all in what Desk writes with the table for itself, and
    /// nothing in the styles of the cell.
    pub fn is_basic(&self) -> bool {
        *self == Letters::of(self).into()
    }

    /// Changes what is set over the letters of the cell.
    pub fn change_letters(&mut self, change: impl FnOnce(&mut CharAttrs)) {
        let look = self.paragraph();
        let mut letters = self.letters().clone();
        change(&mut letters);
        let style = look.runs().next().and_then(|run| run.style);
        *self = Self::of(&one_letter(
            look.style(),
            look.attrs().clone(),
            style,
            letters,
        ));
    }
}

/// The look of a cell as a paragraph of one letter, with where it sits.
pub fn cell_sample(style: &CellStyle) -> Paragraph {
    let look = style.text.paragraph();
    let alignment = match style.h_align {
        HAlign::Auto => return look.clone(),
        HAlign::Left => Alignment::Left,
        HAlign::Center => Alignment::Center,
        HAlign::Right => Alignment::Right,
        HAlign::Justify => Alignment::Justify,
    };
    look.clone().with_attrs(&ParaAttrs {
        alignment: Some(alignment),
        ..ParaAttrs::default()
    })
}

/// Gives a cell the look of such a paragraph.
pub fn set_cell_sample(style: &mut CellStyle, sample: &Paragraph) {
    let mut attrs = sample.attrs().clone();
    style.h_align = match attrs.alignment {
        None | Some(Alignment::Auto) => HAlign::Auto,
        Some(Alignment::Left) => HAlign::Left,
        Some(Alignment::Center) => HAlign::Center,
        Some(Alignment::Right) => HAlign::Right,
        Some(Alignment::Justify) => HAlign::Justify,
    };
    // Auto over a paragraph style that says otherwise.
    attrs.alignment =
        (attrs.alignment).filter(|a| *a == Alignment::Auto && sample.style() != CELL_STYLE);
    let runs = sample.runs().cloned();
    let look = Paragraph::from_runs(CELL_PARAGRAPH, sample.style(), attrs, runs);
    style.text = look.map(|look| CellLook::of(&look)).unwrap_or_default();
}

/// What a table sets for the text of its cells, whatever the default
/// paragraph style of the document says.
pub fn table_look(style: &TableStyle, right_to_left: bool) -> (ParaAttrs, CharAttrs) {
    let zero = Some(Length::ZERO);
    let direction = if right_to_left {
        Direction::RightToLeft
    } else {
        Direction::LeftToRight
    };
    let body = style.texts.body;
    let paragraph = ParaAttrs {
        alignment: Some(Alignment::Auto),
        direction: Some(direction),
        space_before: zero,
        space_after: zero,
        first_line_indent: zero,
        left_indent: zero,
        right_indent: zero,
        line_spacing: Some(LineSpacing::SINGLE),
        ..ParaAttrs::default()
    };
    let letters = CharAttrs {
        font_family: Some(style.font.as_str().into()),
        font_size: Some(Length::from_millipoints(
            i32::try_from(style.font_size).unwrap_or(i32::MAX),
        )),
        weight: Some(weight(body.bold)),
        italic: Some(false),
        underline: Some(LineStyle::None),
        strikethrough: Some(LineStyle::None),
        color: Some(body.color),
        ..CharAttrs::default()
    };
    (paragraph, letters)
}

fn weight(bold: bool) -> FontWeight {
    match bold {
        true => FontWeight::BOLD,
        false => FontWeight::NORMAL,
    }
}

/// What the look of a table sets for the letters of the header and the footer
/// cells, over [`table_look`] (NEST-01).
fn part_letters(style: &TableStyle, part: Region) -> CharAttrs {
    let (own, body) = (style.texts.of(part), style.texts.body);
    CharAttrs {
        weight: (own.bold != body.bold).then_some(weight(own.bold)),
        color: (own.color != body.color).then_some(own.color),
        ..CharAttrs::default()
    }
}

/// What the letters of a cell have of their own, of the look they show over
/// what the table sets for a part and `base`, that of [`table_look`].
pub(crate) fn without_part(
    style: &TableStyle,
    part: Region,
    shown: &CharAttrs,
    base: &CharAttrs,
) -> CharAttrs {
    let mut of_table = base.clone();
    of_table.merge(&part_letters(style, part));
    shown.without(&of_table)
}

/// The look of the text of a cell over [`table_look`]: that of `style`, over
/// what the table sets for its part. A paragraph style leaves nothing of it,
/// and a character style what it does not set.
pub fn look_in(table: &Table, part: Region, style: &CellStyle, styles: &Styles) -> CellLook {
    let look = style.text.paragraph();
    let mut letters = part_letters(&table.style, part);
    if letters.is_empty() || look.style() != CELL_STYLE {
        return style.text.clone();
    }
    if let Some(id) = look.runs().next().and_then(|run| run.style) {
        letters = styles.beside(id, &letters);
    }
    let mut look = style.text.clone();
    look.change_letters(|own| {
        letters.merge(own);
        *own = letters;
    });
    look
}

/// The look of a cell of a table as a paragraph of one letter, as
/// [`cell_sample`] has that of its own.
pub fn sample_in(table: &Table, part: Region, style: &CellStyle, styles: &Styles) -> Paragraph {
    cell_sample(&CellStyle {
        text: look_in(table, part, style, styles),
        h_align: style.h_align,
        ..CellStyle::default()
    })
}

/// The look of the cell at a place, with that of its part of the table.
pub fn sample_at(table: &Table, row: u32, col: u32, styles: &Styles) -> Paragraph {
    let style = &table.cell(row, col).style;
    sample_in(table, table.region(row, col), style, styles)
}

/// The paragraphs of a cell with its look, that of `sample`, set on those
/// that look as the cell. A letter with a character style keeps what the
/// style sets, by `styles`; with none, it takes nothing of the cell.
pub fn spread(
    sample: &Paragraph,
    paragraphs: &[Paragraph],
    styles: Option<&Styles>,
) -> Vec<Paragraph> {
    let letter = sample.runs().next().cloned().unwrap_or(Run::new(""));
    let spread = |paragraph: &Paragraph| {
        if paragraph.style() != CELL_STYLE {
            return paragraph.clone();
        }
        let runs = paragraph.runs().map(|run| {
            let mut attrs = match (run.style, styles) {
                (None, _) => letter.attrs.clone(),
                (Some(id), Some(styles)) => styles.beside(id, &letter.attrs),
                (Some(_), None) => CharAttrs::default(),
            };
            attrs.merge(&run.attrs);
            Run::with_attrs(run.text(), run.style.or(letter.style), attrs)
        });
        let mut attrs = sample.attrs().clone();
        attrs.merge(paragraph.attrs());
        Paragraph::from_runs(paragraph.id(), sample.style(), attrs, runs)
            .unwrap_or_else(|_| paragraph.clone())
    };
    paragraphs.iter().map(spread).collect()
}

/// The text of a cell with the look of `sample` from such paragraphs: those
/// that are as the cell name nothing of its look. `table` is what
/// [`table_look`] gives.
pub fn gather(
    sample: &Paragraph,
    paragraphs: &[Paragraph],
    table: &(ParaAttrs, CharAttrs),
) -> RichText {
    let letter = sample.runs().next().cloned().unwrap_or(Run::new(""));
    let (mut lines, mut letters) = (ParaFormat::default(), CharFormat::default());
    table.0.apply_to(&mut lines);
    table.1.apply_to(&mut letters);
    let gather = |paragraph: &Paragraph| {
        if paragraph.style() != sample.style() {
            return paragraph.clone();
        }
        let filled = paragraph.attrs().filled(sample.attrs(), &lines);
        let mut whole = filled == *paragraph.attrs();
        let attrs = filled.without(sample.attrs());
        let runs: Vec<Run> = (paragraph.runs())
            .map(|run| {
                let mut run = run.clone();
                if run.style == letter.style {
                    let filled = run.attrs.filled(&letter.attrs, &letters);
                    whole &= filled == run.attrs;
                    (run.style, run.attrs) = (None, filled.without(&letter.attrs));
                }
                run
            })
            .collect();
        // Only its paragraph style knows what one leaves open that the look
        // of the cell sets over that style.
        if sample.style() != CELL_STYLE && !whole {
            return paragraph.clone();
        }
        Paragraph::from_runs(paragraph.id(), CELL_STYLE, attrs, runs)
            .unwrap_or_else(|_| paragraph.clone())
    };
    RichText::from_paragraphs(paragraphs.iter().map(gather))
}

/// The look that all of some paragraphs share, for a cell to have it; none
/// when they differ, or when a part of them is more than letters.
pub fn shared_look(paragraphs: &[Paragraph]) -> Option<CellLook> {
    let look = CellLook::of(paragraphs.first()?);
    let sample = look.paragraph();
    let letter = sample.runs().next()?;
    let same = |paragraph: &Paragraph| {
        paragraph.style() == sample.style()
            && paragraph.attrs() == sample.attrs()
            && paragraph.attrs().list_style.is_none()
            && paragraph.runs().all(|run| run.same_format(letter))
    };
    paragraphs.iter().all(same).then_some(look)
}

/// The looks of some cells of a table, and the paragraphs in them that have
/// looks of their own, as the body of a copy of their document.
struct CellsCopy {
    document: Document,
    /// The paragraph of the body that has each look, in each part.
    looks: HashMap<(CellLook, HAlign, Region), usize>,
    /// The cells whose text has looks of its own, with their paragraphs of
    /// the body.
    rich: Vec<((u32, u32), Range<usize>)>,
}

/// What a [`CellsCopy`] is made for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CopyFor {
    /// To read the looks of the cells that show, and not of those hidden
    /// under merged ones.
    Reading,
    /// To change the looks of all of them.
    Looks,
    /// To change the letters, with the paragraphs of plain texts too.
    Letters,
}

impl Document {
    /// The text of some cells of a table for the tools of the body: a copy of
    /// the document with a paragraph of one letter for each look that the
    /// cells have, the first being that of the first cell, and then the
    /// paragraphs that have looks of their own (B-317-text-of-cells AC-13).
    /// None when `id` is no table with those cells.
    pub fn with_cells(&self, id: NodeId, area: Area) -> Option<Document> {
        Some(self.cells_copy(id, area, CopyFor::Reading)?.document)
    }

    fn cells_copy(&self, id: NodeId, area: Area, purpose: CopyFor) -> Option<CellsCopy> {
        let ObjectKind::Table(table) = &self.objects().get(id)?.kind else {
            return None;
        };
        table.get(
            area.row_end().checked_sub(1)?,
            area.col_end().checked_sub(1)?,
        )?;
        let (mut samples, mut looks) = (Vec::new(), HashMap::new());
        let (mut texts, mut rich_cells) = (Vec::new(), Vec::new());
        for (row, col) in area.cells() {
            if purpose == CopyFor::Reading && table.is_covered(row, col) {
                continue;
            }
            let cell = table.cell(row, col);
            let part = table.region(row, col);
            let look = (cell.style.text.clone(), cell.style.h_align, part);
            looks.entry(look).or_insert_with(|| {
                samples.push(sample_in(table, part, &cell.style, self.styles()));
                samples.len() - 1
            });
            let own = match &cell.content {
                Content::Text(text) if purpose == CopyFor::Letters || !text.is_plain() => {
                    Some(text.paragraphs())
                }
                _ => None,
            };
            if let Some(paragraphs) = own {
                let sample = sample_in(table, part, &cell.style, self.styles());
                let from = texts.len();
                texts.extend(spread(&sample, &paragraphs, Some(self.styles())));
                rich_cells.push(((row, col), from..texts.len()));
            }
        }
        for (_, range) in &mut rich_cells {
            *range = range.start + samples.len()..range.end + samples.len();
        }
        samples.extend(texts);
        let mut document = self.clone();
        let paragraphs = (samples.into_iter()).map(|p| p.with_id(document.new_id()));
        let paragraphs = paragraphs.collect();
        document = document.with_body(paragraphs);
        let (lines, letters) = table_look(&table.style, table.options.right_to_left);
        document.styles = document.styles.with_cell_look(lines, letters);
        Some(CellsCopy {
            document,
            looks,
            rich: rich_cells,
        })
    }
}

/// Paragraphs with a change made to the look of each of their runs.
pub(crate) fn with_letters(
    paragraphs: &[Paragraph],
    change: impl Fn(&mut CharAttrs),
) -> Vec<Paragraph> {
    (paragraphs.iter())
        .map(|p| {
            let runs = p.runs().map(|run| {
                let mut run = run.clone();
                change(&mut run.attrs);
                run
            });
            Paragraph::from_runs(p.id(), p.style(), p.attrs().clone(), runs)
                .expect("runs keep their text")
        })
        .collect()
}

/// Where all of the text of some paragraphs links to, when it is one place.
fn whole_link(paragraphs: &[Paragraph]) -> Option<Arc<str>> {
    let runs = paragraphs.iter().flat_map(Paragraph::runs);
    let mut links = runs.map(|run| run.attrs.link.as_ref()?.as_ref());
    let first = links.next()??;
    links.all(|link| link == Some(first)).then(|| first.clone())
}

impl Document {
    /// The paragraphs of the text of a cell. A number, a date and the like
    /// are the text that would be typed for them, and a formula, which is
    /// edited by itself, none.
    pub(crate) fn cell_paragraphs(&self, id: NodeId, row: u32, col: u32) -> Vec<Paragraph> {
        let Some(ObjectKind::Table(table)) = self.objects().get(id).map(|object| &object.kind)
        else {
            return Vec::new();
        };
        match table.get(row, col).map(|cell| &cell.content) {
            Some(Content::Text(text)) => text.paragraphs().to_vec(),
            None | Some(Content::Empty | Content::Formula(_)) => Vec::new(),
            Some(_) => {
                let typed = table.source_text(row, col, &self.locale());
                RichText::Plain(typed).paragraphs().to_vec()
            }
        }
    }

    /// A copy of the document whose body is the text of a cell of a table in
    /// its look, to type in it with the tools of the body, and which
    /// [`Edit::type_cell`] writes back. None when `id` is no table with that
    /// cell.
    pub fn with_cell_text(&self, id: NodeId, row: u32, col: u32) -> Option<Document> {
        let ObjectKind::Table(table) = &self.objects().get(id)?.kind else {
            return None;
        };
        table.get(row, col)?;
        let sample = sample_at(table, row, col, self.styles());
        let mut paragraphs = self.cell_paragraphs(id, row, col);
        if paragraphs.is_empty() {
            paragraphs = RichText::Plain(String::new()).paragraphs().to_vec();
        }
        if let Some(link) = table.get(row, col)?.linked() {
            let whole = CharAttrs {
                link: Some(Some(link.clone())),
                ..CharAttrs::default()
            };
            paragraphs = with_letters(&paragraphs, |attrs| attrs.merge(&whole));
        }
        let mut document = self.clone();
        let text = spread(&sample, &paragraphs, Some(self.styles()));
        let text = text.into_iter().map(|p| p.with_id(document.new_id()));
        let text = text.collect();
        document = document.with_body(text);
        document.cell_letter = sample.runs().next().cloned();
        let (lines, letters) = table_look(&table.style, table.options.right_to_left);
        document.styles = document.styles.with_cell_look(lines, letters);
        // The change that is tracked is that of the cell.
        document.text_settings.tracking = Tracking::Off;
        Some(document)
    }
}

impl Edit {
    /// Changes a cell of a table.
    pub(crate) fn change_cell(
        &mut self,
        id: NodeId,
        row: u32,
        col: u32,
        change: impl FnOnce(&mut Cell<RichText>),
    ) -> Result<(), ModelError> {
        let unknown = ModelError::UnknownObject(id);
        let mut object = self.document().objects().get(id).cloned().ok_or(unknown)?;
        match &mut object.kind {
            ObjectKind::Table(table) if table.get(row, col).is_some() => {
                change(Arc::make_mut(table).cell_mut(row, col));
            }
            _ => return Err(ModelError::UnknownObject(id)),
        }
        if self.document().objects().get(id) == Some(&object) {
            return Ok(());
        }
        self.replace_object(object)
    }

    /// Writes the text of a cell as `copy`, made by
    /// [`Document::with_cell_text`], has it now, and gives it. `was` is the
    /// cell before anything was typed in it: a text that is what it held
    /// leaves the cell with that, and another that reads as a number, a date
    /// or a formula makes the cell one, by the format that it had
    /// (B-317-text-of-cells AC-11). A text that links whole to one place
    /// makes the cell link there, and `address` says where one with no link
    /// links to, when all that it holds is an address, and whether it then
    /// takes the character style Link. `formula` gives a formula that the
    /// person wrote as a cell has it.
    pub fn type_cell(
        &mut self,
        id: NodeId,
        (row, col): (u32, u32),
        was: &Cell<RichText>,
        copy: &Document,
        address: impl FnOnce(&str) -> Option<(Arc<str>, bool)>,
        formula: impl FnOnce(&str) -> String,
    ) -> Result<RichText, ModelError> {
        let linked: Vec<Paragraph> = copy.body().iter().cloned().collect();
        if crate::captions::holds_marks(&linked) {
            return Err(ModelError::InvalidText);
        }
        let mut settings = copy.clone();
        settings.styles.remove(CELL_STYLE);
        settings.text_settings = self.document().text_settings().clone();
        self.adopt_document_settings(&settings)?;
        let locale = self.document().locale();
        let typed = |table: &Table, paragraphs: &[Paragraph]| {
            let look = table_look(&table.style, table.options.right_to_left);
            let part = table.region(row, col);
            let sample = sample_in(table, part, &was.style, self.document().styles());
            gather(&sample, paragraphs, &look)
        };
        let object = self.document().objects().get(id);
        let Some(ObjectKind::Table(table)) = object.map(|object| &object.kind) else {
            return Err(ModelError::UnknownObject(id));
        };
        let mut link = whole_link(&linked);
        let mut text = match &link {
            Some(_) => typed(table, &with_letters(&linked, |attrs| attrs.link = None)),
            None => typed(table, &linked),
        };
        let mut plain = text.plain();
        if plain.trim_start().starts_with('=') {
            plain = self.document().typed_formula(id, &formula(&plain));
        }
        // What the cell held, typed in a table of its own.
        let mut one = Table::new(1, 1);
        *one.cell_mut(0, 0) = was.clone();
        let before = one.source_text(0, 0, &locale);
        if one.cell(0, 0).format.is_control() {
            // A control takes a value of its own, with no look, and keeps
            // the one that it has when no text is left.
            one.type_text(0, 0, &plain, &locale);
        } else if plain.is_empty() {
            one.cell_mut(0, 0).content = Content::Empty;
        } else if !text.is_plain() {
            one.cell_mut(0, 0).content = Content::Text(text.clone());
        } else if one.source_text(0, 0, &locale) != plain {
            one.type_text(0, 0, &plain, &locale);
        } else if matches!(&was.content, Content::Text(was) if !was.is_plain()) {
            // The same letters, whose looks were taken off.
            one.cell_mut(0, 0).content = Content::Text(text.clone());
        }
        if link.is_some() && !matches!(one.cell(0, 0).content, Content::Text(_)) {
            // A number that links is a text, as one with a look of its own.
            text = typed(table, &linked);
            one.cell_mut(0, 0).content = Content::Text(text.clone());
            link = None;
        } else if link.is_none() && text.is_plain() && one.source_text(0, 0, &locale) != before {
            let found = address(&plain);
            if let Some((_, true)) = found
                && matches!(one.cell(0, 0).content, Content::Text(_))
            {
                // The text being typed shows it when the cursor leaves.
                let style = Some(self.link_style()?);
                let whole = text.paragraphs();
                let linked = whole.iter().map(|p| {
                    let runs = p.runs().cloned().map(|mut run| {
                        run.style = style;
                        run
                    });
                    Paragraph::from_runs(p.id(), p.style(), p.attrs().clone(), runs)
                });
                let linked = linked.collect::<Result<Vec<_>, _>>()?;
                one.cell_mut(0, 0).content = Content::Text(RichText::from_paragraphs(linked));
            }
            link = found.map(|(link, _)| link);
        }
        let now = one.cell(0, 0).clone();
        self.change_cell(id, row, col, |cell| {
            (cell.content, cell.format, cell.link) = (now.content, now.format, link);
        })?;
        Ok(text)
    }

    /// Changes the looks of some cells of a table with the tools of the body,
    /// given the start and the end of [`Document::with_cells`]: what is set on
    /// the text of a cell goes to the look of the cell, and to the letters
    /// inside that have a look of their own (B-317-text-of-cells AC-13). The
    /// change makes, joins and takes away no paragraph.
    pub fn format_cells<T>(
        &mut self,
        id: NodeId,
        area: Area,
        change: impl FnOnce(&mut Edit, Position, Position) -> Result<T, ModelError>,
    ) -> Result<T, ModelError> {
        self.change_cells(id, area, CopyFor::Looks, change)
    }

    /// Changes the letters themselves of the text of some cells, as
    /// [`Self::format_cells`] does their looks. A value that is no text stays
    /// as it is.
    pub fn change_cell_texts<T>(
        &mut self,
        id: NodeId,
        area: Area,
        change: impl FnOnce(&mut Edit, Position, Position) -> Result<T, ModelError>,
    ) -> Result<T, ModelError> {
        self.change_cells(id, area, CopyFor::Letters, change)
    }

    fn change_cells<T>(
        &mut self,
        id: NodeId,
        area: Area,
        purpose: CopyFor,
        change: impl FnOnce(&mut Edit, Position, Position) -> Result<T, ModelError>,
    ) -> Result<T, ModelError> {
        let unknown = ModelError::UnknownObject(id);
        let Some(CellsCopy {
            document: mut copy,
            looks,
            rich,
        }) = self.document().cells_copy(id, area, purpose)
        else {
            return Err(unknown);
        };
        let paragraphs = copy.body().len();
        let (from, to) = (copy.start(), copy.end());
        let (value, _) = copy.transact("Format", |edit| change(edit, from, to))?;
        if copy.body().len() != paragraphs {
            return Err(ModelError::InvalidText);
        }
        copy.styles.remove(CELL_STYLE);
        self.adopt_document_settings(&copy)?;
        let mut object = self.document().objects().get(id).cloned().ok_or(unknown)?;
        let ObjectKind::Table(table) = &mut object.kind else {
            return Ok(value);
        };
        let body: Vec<Paragraph> = copy.body().iter().cloned().collect();
        let look = |table: &Table, row, col| {
            let (style, part) = (&table.cell(row, col).style, table.region(row, col));
            let at = looks.get(&(style.text.clone(), style.h_align, part))?;
            let mut style = style.clone();
            set_cell_sample(&mut style, &body[*at]);
            // What the table sets for the part is not of the cell.
            if style.text.paragraph().style() == CELL_STYLE {
                let of_part = part_letters(&table.style, part);
                (style.text).change_letters(|letters| *letters = letters.without(&of_part));
            }
            Some((style, &body[*at]))
        };
        let base = table_look(&table.style, table.options.right_to_left);
        for ((row, col), range) in rich {
            let Some((_, sample)) = look(table, row, col) else {
                continue;
            };
            let text = Content::Text(gather(sample, &body[range], &base));
            if table.cell(row, col).content != text {
                Arc::make_mut(table).cell_mut(row, col).content = text;
            }
        }
        for (row, col) in area.cells() {
            let was = &table.cell(row, col).style;
            if let Some((style, _)) = look(table, row, col)
                && style != *was
            {
                Arc::make_mut(table).cell_mut(row, col).style = style;
            }
        }
        if self.document().objects().get(id) != Some(&object) {
            self.replace_object(object)?;
        }
        Ok(value)
    }

    /// Gives some cells of a table a style of the text. A paragraph style
    /// sets the whole look of a cell, and where its text sits.
    pub fn style_cells(
        &mut self,
        id: NodeId,
        area: Area,
        styling: TextStyling,
    ) -> Result<(), ModelError> {
        self.format_cells(id, area, |edit, from, to| match styling {
            TextStyling::Paragraph { style, .. } => edit.set_paragraph_style_clean(from, to, style),
            TextStyling::Character { style, clean } => {
                edit.set_character_style(from, to, style)?;
                if clean {
                    edit.clear_character_attrs(from, to)?;
                }
                Ok(())
            }
        })
    }
}

/// The paragraphs of the cells of a table that have looks of their own, and
/// the looks of whole cells.
pub(crate) fn paragraphs(table: &Table) -> impl Iterator<Item = &Paragraph> {
    all(table).flat_map(|(row, col)| {
        let cell = table.cell(row, col);
        let was = cell.tracked.as_deref();
        let contents = [Some(&cell.content), was.map(|was| &was.content)];
        let texts = contents.into_iter().flatten().filter_map(rich);
        let looks = [Some(&cell.style), was.map(|was| &was.style)];
        let looks = looks.into_iter().flatten();
        let looks = looks.filter_map(|style| style.text.0.as_deref());
        texts.flat_map(|text| text.iter()).chain(looks)
    })
}

/// Makes those paragraphs as `f` does.
pub(crate) fn map_paragraphs(table: &mut Arc<Table>, f: &dyn Fn(&Paragraph) -> Paragraph) {
    let content = |content: &mut Content<RichText>| {
        if let Some(paragraphs) = rich(content) {
            *content = Content::Text(RichText::from_paragraphs(paragraphs.iter().map(f)));
        }
    };
    let look = |look: &mut CellLook| {
        if let Some(own) = &look.0 {
            *look = CellLook::of(&f(own));
        }
    };
    for (row, col) in all(table) {
        let cell = table.cell(row, col);
        if cell.tracked.is_none() && cell.style.text.0.is_none() && rich(&cell.content).is_none() {
            continue;
        }
        let cell = Arc::make_mut(table).cell_mut(row, col);
        content(&mut cell.content);
        look(&mut cell.style.text);
        if let Some(was) = &mut cell.tracked {
            let was = Arc::make_mut(was);
            content(&mut was.content);
            look(&mut was.style.text);
        }
    }
}

/// Every cell of a table.
fn all(table: &Table) -> impl Iterator<Item = (u32, u32)> + use<> {
    let (rows, cols) = (table.rows(), table.cols());
    (0..rows).flat_map(move |row| (0..cols).map(move |col| (row, col)))
}

/// The paragraphs of a text that is not plain.
fn rich(content: &Content<RichText>) -> Option<&Arc<[Paragraph]>> {
    match content {
        Content::Text(RichText::Paragraphs(paragraphs)) => Some(paragraphs),
        _ => None,
    }
}

impl CellText for RichText {
    type Look = CellLook;

    fn plain(&self) -> String {
        match self {
            Self::Plain(text) => text.clone(),
            Self::Paragraphs(paragraphs) => {
                let texts: Vec<String> = paragraphs.iter().map(Paragraph::text).collect();
                texts.join("\n")
            }
        }
    }

    fn from_plain(text: &str) -> Self {
        Self::Plain(text.to_owned())
    }

    /// The last paragraph of each text goes on with the first of the next,
    /// and every part keeps its look, as in Numbers 16.0.
    fn join(parts: &[Self], across: bool) -> Self {
        let between = if across { '\t' } else { crate::LINE_BREAK };
        if parts.iter().all(Self::is_plain) {
            let texts: Vec<String> = parts.iter().map(Self::plain).collect();
            return Self::Plain(texts.join(between.encode_utf8(&mut [0; 4])));
        }
        let mut joined: Vec<Paragraph> = Vec::new();
        for part in parts {
            let paragraphs = part.paragraphs();
            let mut rest = paragraphs.iter();
            if let (Some(last), Some(first)) = (joined.last_mut(), rest.clone().next()) {
                rest.next();
                let runs = (last.runs().cloned())
                    .chain([Run::new(between.encode_utf8(&mut [0; 4]))])
                    .chain(first.runs().cloned());
                let runs: Vec<Run> = runs.collect();
                let (style, attrs) = (last.style(), last.attrs().clone());
                if let Ok(both) = Paragraph::from_runs(CELL_PARAGRAPH, style, attrs, runs) {
                    *last = both;
                }
            }
            joined.extend(rest.cloned());
        }
        Self::from_paragraphs(joined)
    }

    fn in_look(self, from: &CellStyle, to: &CellStyle, table: &Table) -> Self {
        if from.text == to.text && from.h_align == to.h_align {
            return self;
        }
        let paragraphs = spread(&cell_sample(from), &self.paragraphs(), None);
        let table = table_look(&table.style, table.options.right_to_left);
        gather(&cell_sample(to), &paragraphs, &table)
    }
}

/// Equal looks have the same styles and the same attributes.
impl Hash for CellLook {
    fn hash<H: Hasher>(&self, state: &mut H) {
        if let Some(look) = &self.0 {
            look.style().hash(state);
            look.attrs().hash(state);
            for run in look.runs() {
                run.style.hash(state);
                run.attrs.hash(state);
            }
        }
    }
}

/// The part of the look of a cell that Desk writes with the table for
/// itself: the rest is in the styles of the cell.
#[derive(serde::Serialize, serde::Deserialize)]
struct Letters {
    /// The font family; none for that of the table.
    font: Option<String>,
    /// The size, in thousandths of a point; none for that of the table.
    size: Option<u32>,
    bold: bool,
    /// Whether it is not bold where the look of the table has bold text.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    regular: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    /// The color; none for black.
    color: Option<Rgba>,
}

impl Letters {
    fn of(look: &CellLook) -> Self {
        let letters = look.letters();
        let line = |line: Option<LineStyle>| line.is_some_and(|line| line != LineStyle::None);
        Self {
            font: letters.font_family.as_deref().map(Into::into),
            size: letters
                .font_size
                .map(|size| size.millipoints().max(0) as u32),
            bold: letters.weight.is_some_and(FontWeight::is_bold),
            regular: letters.weight == Some(FontWeight::NORMAL),
            italic: letters.italic == Some(true),
            underline: line(letters.underline),
            strike: line(letters.strikethrough),
            color: letters.color,
        }
    }
}

impl serde::Serialize for CellLook {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Letters::of(self).serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for CellLook {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <Letters as serde::Deserialize>::deserialize(deserializer).map(Into::into)
    }
}

impl From<Letters> for CellLook {
    fn from(read: Letters) -> Self {
        let line = |on: bool| on.then_some(LineStyle::Single);
        let mut look = Self::default();
        look.change_letters(|letters| {
            letters.font_family = read.font.map(Into::into);
            letters.font_size = (read.size)
                .map(|size| Length::from_millipoints(i32::try_from(size).unwrap_or(i32::MAX)));
            letters.weight = (read.bold || read.regular).then(|| weight(read.bold));
            letters.italic = read.italic.then_some(true);
            letters.underline = line(read.underline);
            letters.strikethrough = line(read.strike);
            letters.color = read.color;
        });
        look
    }
}

/// Equal texts have the same letters.
impl Hash for RichText {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.plain().hash(state);
    }
}

impl From<&str> for RichText {
    fn from(text: &str) -> Self {
        Self::from_plain(text)
    }
}

impl From<String> for RichText {
    fn from(text: String) -> Self {
        Self::Plain(text)
    }
}

/// What Desk writes of a table for itself has the letters alone: the looks
/// are in the paragraphs of the cells.
impl serde::Serialize for RichText {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.plain())
    }
}

impl<'de> serde::Deserialize<'de> for RichText {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer).map(Self::Plain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CharAttrs, FontWeight};

    fn words(parts: &[(&str, bool)]) -> RichText {
        let runs = parts.iter().map(|&(text, bold)| {
            let weight = bold.then_some(FontWeight::BOLD);
            let attrs = CharAttrs {
                weight,
                ..CharAttrs::default()
            };
            Run::with_attrs(text, None, attrs)
        });
        let attrs = ParaAttrs::default();
        let paragraph = Paragraph::from_runs(CELL_PARAGRAPH, CELL_STYLE, attrs, runs);
        RichText::from_paragraphs([paragraph.unwrap()])
    }

    #[test]
    fn b317_text_that_looks_as_the_cell_is_plain() {
        assert_eq!(words(&[("Rice", false)]), RichText::from("Rice"));
        let rich = words(&[("Brown ", true), ("rice", false)]);
        assert!(!rich.is_plain());
        assert_eq!(rich.plain(), "Brown rice");
        let two = RichText::from("One\nTwo");
        assert_eq!(two.paragraphs().len(), 2);
        assert_eq!(RichText::from_paragraphs(two.paragraphs().to_vec()), two);
        // A cell of another program may break its lines in other ways.
        let other = RichText::from("One\r\nTwo\u{2029}Three\u{b}Four");
        let lines: Vec<String> = other.paragraphs().iter().map(Paragraph::text).collect();
        assert_eq!(lines, ["One", "Two", "Three", "Four"]);
    }

    #[test]
    fn b317_joined_cells_keep_the_look_of_each_part() {
        let parts = [words(&[("Brown", true)]), "rice\nand beans".into()];
        let joined = RichText::join(&parts, true);
        assert_eq!(joined.plain(), "Brown\trice\nand beans");
        let paragraphs = joined.paragraphs();
        let bold = |run: &Run| (run.text().to_owned(), run.attrs.weight.is_some());
        let runs: Vec<_> = paragraphs[0].runs().map(bold).collect();
        assert_eq!(runs, [("Brown".into(), true), ("\trice".into(), false)]);
        assert_eq!(paragraphs.len(), 2);
        assert_eq!(
            RichText::join(&["a".into(), "b".into()], false),
            RichText::from("a\u{2028}b")
        );
    }

    #[test]
    fn b317_a_stored_text_has_its_letters() {
        let rich = words(&[("Brown ", true), ("rice", false)]);
        let stored = serde_json::to_string(&rich).unwrap();
        assert_eq!(stored, "\"Brown rice\"");
        let read: RichText = serde_json::from_str(&stored).unwrap();
        assert_eq!(read, RichText::from("Brown rice"));
    }

    /// A document with a table of two rows and three columns, whose first
    /// cell has a word in italic, with the identifier of the table.
    fn with_table() -> (crate::Editor, NodeId) {
        let mut editor = crate::Editor::new(Document::new_word_processing());
        let id = editor
            .edit("Table", |edit| {
                let mut table = Table::new(2, 3);
                let runs = [
                    Run::with_attrs(
                        "Brown ",
                        None,
                        CharAttrs {
                            italic: Some(true),
                            ..CharAttrs::default()
                        },
                    ),
                    Run::new("rice"),
                ];
                let attrs = ParaAttrs::default();
                let text = Paragraph::from_runs(CELL_PARAGRAPH, CELL_STYLE, attrs, runs)?;
                table.cell_mut(0, 0).content = Content::Text(RichText::from_paragraphs([text]));
                table.cell_mut(0, 1).content = Content::Text("Beans".into());
                let id = edit.new_id();
                let frame = crate::Frame::from_pt(0.0, 0.0, 300.0, 100.0);
                edit.add_object(crate::Object::new(
                    id,
                    ObjectKind::Table(table.into()),
                    frame,
                ))?;
                Ok(id)
            })
            .unwrap();
        (editor, id)
    }

    fn table(editor: &crate::Editor, id: NodeId) -> &Table {
        match &editor.document().objects().get(id).unwrap().kind {
            ObjectKind::Table(table) => table,
            _ => unreachable!(),
        }
    }

    const FIRST_ROW: Area = Area {
        row: 0,
        col: 0,
        rows: 1,
        cols: 3,
    };

    #[test]
    fn b317_ac13_a_look_set_on_cells_is_theirs_and_that_of_their_letters() {
        let (mut editor, id) = with_table();
        let underlined = CharAttrs {
            underline: Some(LineStyle::Single),
            italic: Some(false),
            ..CharAttrs::default()
        };
        let set = |editor: &mut crate::Editor, attrs: &CharAttrs| {
            editor
                .edit("Look", |edit| {
                    edit.format_cells(id, FIRST_ROW, |edit, from, to| {
                        edit.set_character_attrs(from, to, attrs)
                    })
                })
                .unwrap();
        };
        let bold = CharAttrs {
            weight: Some(FontWeight::BOLD),
            ..CharAttrs::default()
        };
        set(&mut editor, &bold);
        let now = table(&editor, id);
        for col in 0..3 {
            assert_eq!(*now.cell(0, col).style.text.letters(), bold, "column {col}");
            assert_eq!(
                now.cell(1, col).style,
                desk_table::Cell::<RichText>::default().style
            );
        }
        // The word in italic is still there, and takes the bold of the cell.
        let Content::Text(text) = &now.cell(0, 0).content else {
            panic!("a text");
        };
        let first = text.paragraphs()[0].runs().next().cloned().unwrap();
        assert_eq!((first.text(), first.attrs.weight), ("Brown ", None));
        assert_eq!(first.attrs.italic, Some(true));
        // With what a letter had of its own set too, the text is plain.
        set(&mut editor, &underlined);
        let now = table(&editor, id);
        assert_eq!(now.cell(0, 0).content, Content::Text("Brown rice".into()));
        // No style of the document is that of the cells.
        assert!(editor.document().styles().get(CELL_STYLE).is_none());
        editor.undo().unwrap();
        editor.undo().unwrap();
        assert!(table(&editor, id).cell(0, 0).style.text.is_basic());
        assert_eq!(
            table(&editor, id).cell(0, 1).style,
            desk_table::Cell::<RichText>::default().style
        );
    }

    #[test]
    fn b317_ac13_a_paragraph_style_sets_the_look_of_a_cell_and_its_alignment() {
        let (mut editor, id) = with_table();
        let body = editor.document().styles().default_paragraph();
        editor
            .edit("Look", |edit| {
                edit.format_cells(id, FIRST_ROW, |edit, from, to| {
                    edit.set_paragraph_attrs(
                        from,
                        to,
                        &ParaAttrs {
                            alignment: Some(Alignment::Right),
                            space_before: Some(Length::from_points(3)),
                            ..ParaAttrs::default()
                        },
                    )
                })
            })
            .unwrap();
        let style = &table(&editor, id).cell(0, 1).style;
        assert_eq!(style.h_align, HAlign::Right);
        assert_eq!(style.text.paragraph().attrs().alignment, None);
        assert!(!style.text.is_of_letters());
        let styling = TextStyling::Paragraph {
            style: body,
            clean: false,
        };
        editor
            .edit("Style", |edit| edit.style_cells(id, FIRST_ROW, styling))
            .unwrap();
        let now = table(&editor, id);
        assert_eq!(now.cell(0, 1).style.h_align, HAlign::Auto);
        assert_eq!(now.cell(0, 1).style.text.paragraph().style(), body);
        // Its letters lose theirs, as those of a text do.
        assert_eq!(now.cell(0, 0).content, Content::Text("Brown rice".into()));
        // By what the cell holds, against the style.
        let auto = ParaAttrs {
            alignment: Some(Alignment::Auto),
            ..ParaAttrs::default()
        };
        editor
            .edit("Look", |edit| {
                edit.format_cells(id, FIRST_ROW, |edit, from, to| {
                    edit.set_paragraph_attrs(from, to, &auto)
                })
            })
            .unwrap();
        let style = &table(&editor, id).cell(0, 1).style;
        assert_eq!(cell_sample(style).attrs().alignment, Some(Alignment::Auto));
        assert!(editor.document().styles_in_use().contains(&body));
    }

    #[test]
    fn b317_ac4_merged_cells_keep_the_looks_that_were_of_the_cells() {
        let mut table = Table::new(2, 2);
        for (col, text) in [(0, "One"), (1, "Two")] {
            table.cell_mut(0, col).content = Content::Text(text.into());
        }
        let bold = |letters: &mut CharAttrs| letters.weight = Some(FontWeight::BOLD);
        table.cell_mut(0, 0).style.text.change_letters(bold);
        let area = Area {
            cols: 2,
            ..FIRST_ROW
        };
        table.merge(area, &desk_table::Locale::en_us()).unwrap();
        let Content::Text(text) = &table.cell(0, 0).content else {
            panic!("a text");
        };
        let paragraphs = text.paragraphs();
        let runs: Vec<_> = (paragraphs[0].runs())
            .map(|run| (run.text(), run.attrs.weight))
            .collect();
        let plain = Some(FontWeight::NORMAL);
        assert_eq!(runs, [("One\t", None), ("Two", plain)]);
    }

    /// Types `text` in the only cell of a table that held `cell`, over all of
    /// it, and gives the cell after it.
    fn typed(cell: Cell<RichText>, text: &str, link: Option<(usize, usize)>) -> Cell<RichText> {
        let (typed, document, id) = type_over(cell, text, link);
        assert_eq!(typed.plain(), text);
        // Whatever it holds, the cell gives back the text typed.
        let again = document.with_cell_text(id, 0, 0).unwrap();
        assert_eq!(again.body().get(0).unwrap().text(), text);
        first_cell(&document, id)
    }

    /// The first cell of a table.
    fn first_cell(document: &Document, id: NodeId) -> Cell<RichText> {
        let ObjectKind::Table(table) = &document.objects().get(id).unwrap().kind else {
            panic!()
        };
        table.cell(0, 0).clone()
    }

    /// Types a text over the one of a cell, and gives what was typed and the
    /// document with its table.
    fn type_over(
        cell: Cell<RichText>,
        text: &str,
        link: Option<(usize, usize)>,
    ) -> (RichText, Document, NodeId) {
        let mut table = Table::new(1, 1);
        *table.cell_mut(0, 0) = cell.clone();
        let mut document = Document::new_spreadsheet("Sheet", "Table");
        let id = document.objects().iter().next().unwrap().id;
        let mut editor = crate::Editor::new(document.clone());
        editor
            .edit("Table", |edit| {
                let mut object = edit.document().objects().get(id).unwrap().clone();
                object.kind = ObjectKind::Table(Arc::new(table));
                edit.replace_object(object)
            })
            .unwrap();
        document = editor.document().clone();
        let mut copy = crate::Editor::new(document.with_cell_text(id, 0, 0).unwrap());
        copy.edit("Typing", |edit| {
            let first = edit.document().body().get(0).unwrap();
            let (start, end) = (
                Position::new(first.id(), 0),
                Position::new(first.id(), first.len()),
            );
            edit.insert_text(end, text)?;
            edit.delete(start, end)?;
            if let Some((from, to)) = link {
                let at = |offset| Position::new(start.paragraph, offset);
                edit.set_link(at(from), at(to), Some("https://a.org".into()))?;
            }
            Ok(())
        })
        .unwrap();
        let address = |text: &str| (text == "b.org").then(|| ("https://b.org".into(), false));
        let typed = editor.edit("Typing", |edit| {
            edit.type_cell(id, (0, 0), &cell, copy.document(), address, str::to_owned)
        });
        (typed.unwrap(), editor.document().clone(), id)
    }

    /// T088, T089: a slider and a stepper whose text is all deleted keep
    /// their number, as they do for a text that is no number.
    #[test]
    fn t088_a_control_with_no_text_keeps_its_value() {
        let dial = Arc::new(desk_table::Dial::default());
        for format in [
            desk_table::Format::Slider(dial.clone()),
            desk_table::Format::Stepper(dial),
        ] {
            let cell = Cell {
                content: Content::Number(desk_table::Num(7.0)),
                format,
                ..Cell::default()
            };
            for text in ["", "tea"] {
                let (_, document, id) = type_over(cell.clone(), text, None);
                let kept = first_cell(&document, id).content;
                assert_eq!(kept, Content::Number(desk_table::Num(7.0)), "{text:?}");
            }
        }
    }

    /// B-317-text-of-cells AC-11, AC-16.
    #[test]
    fn b317_a_text_typed_in_a_cell_is_what_it_reads_as() {
        let empty = Cell::default;
        let content = |text: &str, link| typed(empty(), text, link).content;
        assert!(matches!(content("12", None), Content::Number(n) if n.0 == 12.0));
        assert_eq!(content("Rice", None), Content::Text("Rice".into()));
        assert_eq!(content("", None), Content::Empty);
        // A text that is what the cell held leaves it as it was, as a text
        // that reads as a number.
        let digits = Cell {
            content: Content::Text("12".into()),
            ..empty()
        };
        assert_eq!(typed(digits.clone(), "12", None), digits);
        // An address links, and so does a part of the text or all of it.
        let site = typed(empty(), "b.org", None);
        assert_eq!(site.link.as_deref(), Some("https://b.org"));
        let whole = typed(empty(), "Site", Some((0, 4)));
        assert_eq!(whole.link.as_deref(), Some("https://a.org"));
        assert_eq!(whole.content, Content::Text("Site".into()));
        let part = typed(empty(), "The site", Some((4, 8)));
        assert_eq!(part.link, None);
        assert!(matches!(part.content, Content::Text(text) if !text.is_plain()));
        // Figures that link are a text.
        let figures = typed(empty(), "12", Some((0, 2)));
        assert!(matches!(figures.content, Content::Text(text) if text.plain() == "12"));
        // The look of the cell stays its own.
        let mut bold = Cell {
            content: Content::Text("Old".into()),
            ..empty()
        };
        let look = CharAttrs {
            weight: Some(FontWeight::BOLD),
            ..CharAttrs::default()
        };
        bold.style
            .text
            .change_letters(|letters| letters.merge(&look));
        assert_eq!(typed(bold.clone(), "Rice", None).style, bold.style);
        assert_eq!(
            typed(bold, "Rice", None).content,
            Content::Text("Rice".into())
        );
    }

    #[test]
    fn b317_actions_discarded_are_gone_for_undo_and_redo() {
        let mut editor = crate::Editor::new(Document::new_word_processing());
        let start = Position::new(editor.document().body().get(0).unwrap().id(), 0);
        let write = |editor: &mut crate::Editor, text: &str| {
            editor
                .edit("Typing", |edit| edit.insert_text(start, text))
                .unwrap();
        };
        write(&mut editor, "One");
        let recorded = editor.recorded();
        write(&mut editor, "Two");
        write(&mut editor, "Three");
        editor.discard_since(recorded).unwrap();
        assert_eq!(editor.document().body().get(0).unwrap().text(), "One");
        assert_eq!(
            (editor.undo_name(), editor.redo_name()),
            (Some("Typing"), None)
        );
    }
}
