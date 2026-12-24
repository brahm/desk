// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The text of a document as assistive technologies read it: the
//! paragraphs one after the other, each ending with a new line, with
//! offsets counted in characters, as the accessibility interfaces of GTK
//! count them. A field reads as what it shows, such as the number of its
//! page, rather than as the character that holds its place (EST-27).

use desk_layout::DocumentLayout;
use desk_model::Document;
use unicode_segmentation::UnicodeSegmentation;

use crate::text_nav::Spot;

/// An object of a document by its identifier, inside groups too.
pub(crate) fn find_object(
    document: &Document,
    id: desk_model::NodeId,
) -> Option<&desk_model::Object> {
    fn find(o: &desk_model::Object, id: desk_model::NodeId) -> Option<&desk_model::Object> {
        if o.id == id {
            return Some(o);
        }
        match &o.kind {
            desk_model::ObjectKind::Group(members) => members.iter().find_map(|m| find(m, id)),
            _ => None,
        }
    }
    document.objects().iter().find_map(|o| find(o, id))
}

/// The name of a kind of object, as the cards of comments and screen
/// readers say it.
pub(crate) fn object_kind_name(kind: Option<&desk_model::ObjectKind>) -> String {
    use desk_model::ObjectKind;
    if let Some(ObjectKind::Group(_)) = kind {
        return crate::i18n::trc("inspector title", "Group");
    }
    crate::i18n::tr(match kind {
        Some(ObjectKind::TextBox(_)) => "Text Box",
        Some(ObjectKind::Image(_)) => "Image",
        Some(ObjectKind::Media(media)) if media.is_sound() => "Sound",
        Some(ObjectKind::Media(_)) => "Movie",
        Some(ObjectKind::Table(_)) => "Table",
        Some(ObjectKind::Chart(_)) => "Chart",
        Some(ObjectKind::Equation(_)) => "Equation",
        Some(ObjectKind::Gallery(_)) => "Image Gallery",
        Some(ObjectKind::Drawing(_)) => "Drawing",
        Some(ObjectKind::Model(_)) => "3D Object",
        _ => "Shape",
    })
}

/// What it says of an object, as a screen reader reads it: its kind, and
/// its description when it has one (W163).
pub(crate) fn object_description(object: &desk_model::Object) -> Option<&str> {
    use desk_model::ObjectKind;
    let described = match &object.kind {
        ObjectKind::Media(media) => media.description.as_deref(),
        ObjectKind::Model(model) => model.description.as_deref(),
        ObjectKind::Gallery(gallery) => gallery
            .images
            .get(gallery.shown_index())
            .map(|image| image.description.as_str()),
        // What was typed says the equation better than its kind alone.
        ObjectKind::Equation(equation) => {
            let described = object.picture.description.as_deref();
            described.or(equation.latex.as_deref())
        }
        _ => object.picture.description.as_deref(),
    };
    described.map(str::trim).filter(|d| !d.is_empty())
}

/// An object as a screen reader reads it: its kind, then what it shows
/// (W163).
pub(crate) fn spoken_object(document: &Document, id: desk_model::NodeId) -> String {
    use desk_model::ObjectKind;
    let Some(object) = find_object(document, id) else {
        return object_kind_name(None);
    };
    let (name, description) = object_name(object);
    if description.is_empty() {
        return name;
    }
    let numbers = matches!(object.kind, ObjectKind::Table(_) | ObjectKind::Chart(_));
    let between = if numbers { ", " } else { ": " };
    name + between + &description.replace('\n', " ")
}

/// The name and the description of an object of the canvas (GNM-04): those
/// of a table are its name and its size, those of a chart its kind with its
/// title and its series, and those of another object its kind with its
/// description, or its text.
pub(crate) fn object_name(object: &desk_model::Object) -> (String, String) {
    use crate::i18n::tr;
    use desk_model::ObjectKind;
    let kind = object_kind_name(Some(&object.kind));
    let described = object_description(object).map(str::to_owned);
    match &object.kind {
        ObjectKind::Table(table) => {
            let size = tr("%r rows, %c columns")
                .replace("%r", &table.rows().to_string())
                .replace("%c", &table.cols().to_string());
            let name = Some(table.name.to_string()).filter(|name| !name.is_empty());
            (name.unwrap_or(kind), size)
        }
        ObjectKind::Chart(chart) => {
            let series = tr("%d series").replace("%d", &chart.series_count().to_string());
            let title = chart.title.as_deref().filter(|title| !title.is_empty());
            let title = title.map(|title| format!("{title}, "));
            (kind, title.unwrap_or_default() + &series)
        }
        _ => {
            let text = || {
                let text = object.text_box()?;
                let lines: Vec<_> = text.paragraphs.iter().map(|p| p.text()).collect();
                Some(lines.join("\n").trim().to_owned())
            };
            (kind, described.or_else(text).unwrap_or_default())
        }
    }
}

/// How much text an offset of the text names, as screen readers ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// One character.
    Character,
    /// A word and the spaces after it.
    Word,
    /// A sentence.
    Sentence,
    /// A line as laid out.
    Line,
    /// A paragraph and its new line.
    Paragraph,
}

/// The text of a document, with where its paragraphs and lines start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccessText {
    text: String,
    /// The character offset where each paragraph starts.
    paragraphs: Vec<u32>,
    /// The character ranges of the lines, in order.
    lines: Vec<(u32, u32)>,
    /// For each paragraph, its fields: where each is in the paragraph, in
    /// bytes, and how many characters its text has.
    fields: Vec<Vec<(usize, u32)>>,
}

impl AccessText {
    /// The text of a document as laid out.
    pub fn new(document: &Document, layout: &DocumentLayout) -> Self {
        let mut text = String::new();
        let mut paragraphs = Vec::new();
        let mut fields = Vec::new();
        let mut chars = 0u32;
        let mut texts = Vec::new();
        for (index, paragraph) in document.body().iter().enumerate() {
            let values = layout.field_values.get(index).cloned().unwrap_or_default();
            let t = paragraph.text();
            paragraphs.push(chars);
            let mut own = Vec::new();
            let mut at = 0;
            let start = text.len();
            for run in paragraph.runs() {
                match run.attrs.field.clone().flatten() {
                    Some(field) => {
                        for c in run.text().chars() {
                            let mut shown = values.text(&field);
                            // An object in the text reads as what it is
                            // and what it shows (W163).
                            if let desk_model::Field::ObjectMark { object } = field
                                && !shown.is_empty()
                            {
                                shown = spoken_object(document, object);
                            }
                            own.push((at, shown.chars().count() as u32));
                            text.push_str(&shown);
                            at += c.len_utf8();
                        }
                    }
                    None => {
                        text.push_str(run.text());
                        at += run.len();
                    }
                }
            }
            chars += text[start..].chars().count() as u32 + 1;
            text.push('\n');
            texts.push(t);
            fields.push(own);
        }
        let mut lines = Vec::new();
        for page in &layout.pages {
            for line in &page.lines {
                let (Some(start), Some(t)) =
                    (paragraphs.get(line.paragraph), texts.get(line.paragraph))
                else {
                    continue;
                };
                let own = &fields[line.paragraph];
                let count = |bytes: usize| characters(t, own, bytes);
                let range = &line.line.range;
                let mut end = start + count(range.end);
                // The last line of a paragraph takes its new line.
                if range.end >= t.len() {
                    end += 1;
                }
                lines.push((start + count(range.start), end));
            }
        }
        Self {
            text,
            paragraphs,
            lines,
            fields,
        }
    }

    /// The whole text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The number of characters.
    pub fn len(&self) -> u32 {
        self.text.chars().count() as u32
    }

    /// Whether there is no text, not even a paragraph.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// The character offset of a spot.
    pub fn offset_of(&self, document: &Document, spot: Spot) -> u32 {
        let Some(start) = self.paragraphs.get(spot.paragraph) else {
            return self.len();
        };
        let text = document
            .body()
            .get(spot.paragraph)
            .map(|p| p.text())
            .unwrap_or_default();
        let fields = self
            .fields
            .get(spot.paragraph)
            .map_or(&[][..], Vec::as_slice);
        start + characters(&text, fields, spot.offset)
    }

    /// The spot at a character offset, the inverse of
    /// [`Self::offset_of`]: inside what a field shows, the spot before it.
    pub fn spot_at(&self, document: &Document, offset: u32) -> Spot {
        let paragraph = self
            .paragraphs
            .partition_point(|&start| start <= offset)
            .max(1)
            - 1;
        let start = self.paragraphs.get(paragraph).copied().unwrap_or(0);
        let text = document
            .body()
            .get(paragraph)
            .map(|p| p.text())
            .unwrap_or_default();
        let fields = self.fields.get(paragraph).map_or(&[][..], Vec::as_slice);
        let mut left = offset - start.min(offset);
        for (at, _) in text.char_indices() {
            let shown = fields
                .iter()
                .find(|(field, _)| *field == at)
                .map_or(1, |&(_, shown)| shown);
            if left < shown {
                return Spot::new(paragraph, at);
            }
            left -= shown;
        }
        Spot::new(paragraph, text.len())
    }

    /// The text between two character offsets.
    pub fn slice(&self, start: u32, end: u32) -> &str {
        let byte = |offset: u32| {
            self.text
                .char_indices()
                .nth(offset as usize)
                .map_or(self.text.len(), |(i, _)| i)
        };
        let (start, end) = (start.min(end), end.max(start));
        &self.text[byte(start)..byte(end)]
    }

    /// The unit of text around a character offset, as character offsets.
    pub fn range_at(&self, offset: u32, unit: Unit) -> (u32, u32) {
        let len = self.len();
        let offset = offset.min(len);
        match unit {
            Unit::Character => (offset, (offset + 1).min(len)),
            Unit::Line => self
                .lines
                .iter()
                .copied()
                .find(|&(start, end)| offset >= start && offset < end)
                .unwrap_or_else(|| self.range_at(offset, Unit::Paragraph)),
            Unit::Paragraph => {
                let index = self.paragraphs.partition_point(|&p| p <= offset).max(1) - 1;
                let start = self.paragraphs.get(index).copied().unwrap_or(0);
                let end = self.paragraphs.get(index + 1).copied().unwrap_or(len);
                (start, end)
            }
            Unit::Sentence => self
                .pieces(self.text.split_sentence_bounds())
                .into_iter()
                .find(|&(_, end)| offset < end)
                .unwrap_or((len, len)),
            Unit::Word => {
                // A word takes the spaces after it, as ATK did; a new line
                // stands alone.
                let mut words: Vec<(u32, u32)> = Vec::new();
                let mut start = 0;
                for piece in self.text.split_word_bounds() {
                    let end = start + piece.chars().count() as u32;
                    let blank = piece.chars().all(char::is_whitespace);
                    let joins = blank && !piece.contains('\n');
                    if start > offset && !joins {
                        break;
                    }
                    match words.last_mut() {
                        Some(last) if joins => last.1 = end,
                        _ => words.push((start, end)),
                    }
                    start = end;
                }
                words
                    .into_iter()
                    .find(|&(_, end)| offset < end)
                    .unwrap_or((len, len))
            }
        }
    }

    /// The character ranges of pieces of the text.
    fn pieces<'a>(&self, pieces: impl Iterator<Item = &'a str>) -> Vec<(u32, u32)> {
        let mut start = 0;
        pieces
            .map(|piece| {
                let end = start + piece.chars().count() as u32;
                let range = (start, end);
                start = end;
                range
            })
            .collect()
    }
}

/// How many characters of the text read come before a byte of a
/// paragraph, each field counting as the characters it shows.
fn characters(text: &str, fields: &[(usize, u32)], bytes: usize) -> u32 {
    let before = text.get(..bytes).map_or(0, |s| s.chars().count()) as u32;
    fields
        .iter()
        .filter(|(at, _)| *at < bytes)
        .map(|&(_, shown)| i64::from(shown) - 1)
        .sum::<i64>()
        .saturating_add(i64::from(before))
        .max(0) as u32
}

/// What changed between two texts: where the change starts, how many
/// characters it removed, and how many it inserted.
pub fn change(old: &str, new: &str) -> (u32, u32, u32) {
    let old: Vec<char> = old.chars().collect();
    let new: Vec<char> = new.chars().collect();
    let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    (
        prefix as u32,
        (old.len() - prefix - suffix) as u32,
        (new.len() - prefix - suffix) as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::{Editor, Position};
    use desk_text::TextSystem;

    fn text(paragraphs: &[&str]) -> (Document, AccessText) {
        let mut editor = Editor::new(Document::new_word_processing());
        editor
            .edit("Type", |edit| {
                let first = edit.document().body().get(0).unwrap().id();
                edit.insert_text(Position::new(first, 0), &paragraphs.join("\n"))
            })
            .unwrap();
        let document = editor.into_document();
        let layout = desk_layout::paginate(&document, &mut TextSystem::new());
        let access = AccessText::new(&document, &layout);
        (document, access)
    }

    #[test]
    fn the_text_is_the_paragraphs_with_new_lines() {
        let (document, access) = text(&["Café crème", "Second"]);
        assert_eq!(access.text(), "Café crème\nSecond\n");
        assert_eq!(access.len(), 18);
        // Offsets count characters, not bytes: "é" is one.
        assert_eq!(access.offset_of(&document, Spot::new(0, 5)), 4);
        assert_eq!(access.offset_of(&document, Spot::new(1, 2)), 13);
        assert_eq!(access.slice(5, 10), "crème");
        // Each offset names its spot, the end of the text the last one.
        assert_eq!(access.spot_at(&document, 4), Spot::new(0, 5));
        assert_eq!(access.spot_at(&document, 10), Spot::new(0, 12));
        assert_eq!(access.spot_at(&document, 13), Spot::new(1, 2));
        assert_eq!(access.spot_at(&document, 99), Spot::new(1, 6));
    }

    #[test]
    fn units_around_an_offset() {
        let (_, access) = text(&["One two. Three", "Last"]);
        assert_eq!(access.range_at(1, Unit::Character), (1, 2));
        // A word takes the space after it.
        assert_eq!(access.range_at(1, Unit::Word), (0, 4));
        assert_eq!(access.range_at(5, Unit::Word), (4, 7));
        assert_eq!(access.range_at(2, Unit::Sentence), (0, 9));
        assert_eq!(access.range_at(3, Unit::Paragraph), (0, 15));
        assert_eq!(access.range_at(16, Unit::Paragraph), (15, 20));
        // One line each, with its new line.
        assert_eq!(access.range_at(3, Unit::Line), (0, 15));
        assert_eq!(access.range_at(17, Unit::Line), (15, 20));
    }

    #[test]
    fn est_27_fields_read_as_what_they_show() {
        use desk_model::{CharAttrs, FIELD_CHARACTER, Field};
        let mut editor = Editor::new(Document::new_word_processing());
        let start = editor.document().start();
        editor
            .edit("Field", |edit| {
                let at = edit.insert_text(start, "Page ")?;
                let after = edit.insert_text(at, &FIELD_CHARACTER.to_string())?;
                edit.set_character_attrs(
                    at,
                    after,
                    &CharAttrs {
                        field: Some(Some(Field::PageCount {
                            format: desk_model::NumberFormat::UpperRoman,
                        })),
                        ..CharAttrs::default()
                    },
                )?;
                edit.insert_text(after, " end")
            })
            .unwrap();
        let mut document = editor.into_document();
        // Four pages, so the count reads IV.
        let mut editor = Editor::new(document);
        editor
            .edit("Pages", |edit| {
                let id = edit.document().body().get(0).unwrap().id();
                let mut at = Position::new(id, edit.document().body().get(0).unwrap().len());
                for _ in 0..3 {
                    at = edit.split_paragraph(at)?;
                    edit.set_paragraph_attrs(
                        at,
                        at,
                        &desk_model::ParaAttrs {
                            page_break_before: Some(true),
                            ..Default::default()
                        },
                    )?;
                }
                Ok(())
            })
            .unwrap();
        document = editor.into_document();
        let layout = desk_layout::paginate(&document, &mut TextSystem::new());
        let access = AccessText::new(&document, &layout);
        assert!(
            access.text().starts_with("Page IV end\n"),
            "{:?}",
            access.text()
        );
        // After the field, offsets count its two letters.
        let after = "Page ".len() + FIELD_CHARACTER.len_utf8();
        assert_eq!(access.offset_of(&document, Spot::new(0, after)), 7);
        assert_eq!(access.offset_of(&document, Spot::new(0, 5)), 5);
        // And back, from the start of the field, inside it and after it.
        assert_eq!(access.spot_at(&document, 5), Spot::new(0, 5));
        assert_eq!(access.spot_at(&document, 6), Spot::new(0, 5));
        assert_eq!(access.spot_at(&document, 7), Spot::new(0, after));
        assert_eq!(access.range_at(0, Unit::Line), (0, 12));
    }

    #[test]
    fn a_change_is_what_differs_between_the_texts() {
        assert_eq!(change("abc\n", "abXc\n"), (2, 0, 1));
        assert_eq!(change("abc\n", "ac\n"), (1, 1, 0));
        assert_eq!(change("ação\n", "acção\n"), (1, 0, 1));
        assert_eq!(change("same", "same"), (4, 0, 0));
    }
}
