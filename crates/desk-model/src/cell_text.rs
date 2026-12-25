// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The text of a cell of a table: plain, or paragraphs with looks of their
//! own (B-317).

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use desk_table::{CellText, Content};

use crate::text::is_paragraph_separator;
use crate::{NodeId, ParaAttrs, Paragraph, Run, StyleId};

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

/// The paragraphs of the cells of a table that have looks of their own.
pub(crate) fn paragraphs(table: &crate::Table) -> impl Iterator<Item = &Paragraph> {
    let texts = all(table).filter_map(|(row, col)| rich(table, row, col));
    texts.flat_map(|paragraphs| paragraphs.iter())
}

/// Makes those paragraphs as `f` does.
pub(crate) fn map_paragraphs(table: &mut Arc<crate::Table>, f: &dyn Fn(&Paragraph) -> Paragraph) {
    let texts: Vec<_> = all(table)
        .filter_map(|at| Some((at, rich(table, at.0, at.1)?.clone())))
        .collect();
    for ((row, col), paragraphs) in texts {
        let text = RichText::from_paragraphs(paragraphs.iter().map(f));
        Arc::make_mut(table).cell_mut(row, col).content = Content::Text(text);
    }
}

/// Every cell of a table.
fn all(table: &crate::Table) -> impl Iterator<Item = (u32, u32)> + use<> {
    let (rows, cols) = (table.rows(), table.cols());
    (0..rows).flat_map(move |row| (0..cols).map(move |col| (row, col)))
}

/// The paragraphs of a cell whose text is not plain.
fn rich(table: &crate::Table, row: u32, col: u32) -> Option<&Arc<[Paragraph]>> {
    match &table.cell(row, col).content {
        Content::Text(RichText::Paragraphs(paragraphs)) => Some(paragraphs),
        _ => None,
    }
}

impl CellText for RichText {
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
}
