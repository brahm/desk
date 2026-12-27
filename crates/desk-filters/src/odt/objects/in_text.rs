// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The objects in the lines of a text, each where its mark is.

use std::collections::HashMap;

use desk_model::table::Content;
use desk_model::{
    Anchor, Document, FIELD_CHARACTER, Field, Length, NodeId, Op, PageSetup, Paragraph, RichText,
    Wrap,
};
use desk_odf as odf;

use super::read::import_one;
use super::write::Exporter;
use crate::FilterError;
use crate::odt::source::Source;

/// Reads a paragraph of the text of an object, whose lists start again as
/// the restarts of its text say.
pub(in crate::odt) type ReadParagraph<'a> = dyn FnMut(
        &mut Document,
        &odf::Paragraph,
        &mut crate::odt::lists::ListRestarts,
    ) -> Result<Paragraph, FilterError>
    + 'a;

/// The paragraphs of a text of an object, with its lists (S092).
pub(super) fn story(
    document: &mut Document,
    text: &[odf::Paragraph],
    paragraph: &mut ReadParagraph<'_>,
) -> Result<Vec<Paragraph>, FilterError> {
    let mut restarts = crate::odt::lists::ListRestarts::default();
    text.iter()
        .map(|p| paragraph(document, p, &mut restarts))
        .collect()
}

/// Adds the objects in the text of the body, each with the identifier
/// that its mark names, and takes out the marks of those that Desk cannot
/// hold (OBJ-01).
pub(super) fn import_inline_objects(
    source: &Source<'_>,
    document: &mut Document,
    setup: &PageSetup,
    paragraph: &mut ReadParagraph<'_>,
) -> Result<(), FilterError> {
    for (index, p) in source.body.iter().enumerate() {
        let inline: Vec<&odf::DrawObject> = p
            .spans
            .iter()
            .filter_map(|s| match &s.field {
                Some(odf::Field::Object(o)) => Some(&**o),
                _ => None,
            })
            .collect();
        if inline.is_empty() {
            continue;
        }
        let Some(model) = document.body().get(index).cloned() else {
            continue;
        };
        // The marks of the paragraph, in order, as the spans were read.
        let mut marks = Vec::new();
        let mut offset = 0;
        for run in model.runs() {
            if let Some(Some(Field::ObjectMark { object })) = &run.attrs.field {
                marks.push((offset, *object));
            }
            offset += run.len();
        }
        let mut gone = Vec::new();
        for (object, &(offset, id)) in inline.into_iter().zip(&marks) {
            match import_one(source, document, object, None, setup, paragraph, 0)? {
                Some(mut built) => {
                    built.id = id;
                    built.anchor = Anchor::InText;
                    built.frame.x = Length::ZERO;
                    built.frame.y = Length::ZERO;
                    built.rotation = 0;
                    built.wrap = Wrap::Both;
                    let index = document.objects().len();
                    document.apply(Op::InsertObject {
                        index,
                        object: built,
                    })?;
                }
                None => gone.push(offset),
            }
        }
        for offset in gone.into_iter().rev() {
            document.apply(Op::ReplaceText {
                paragraph: model.id(),
                range: offset..offset + FIELD_CHARACTER.len_utf8(),
                runs: Vec::new(),
            })?;
        }
    }
    Ok(())
}

/// Adds the objects in the lines of a header, a footer or a note, each
/// with the identifier that its mark in `model` names, and takes out of
/// `model` the marks of those that Desk cannot hold (EST-12, EST-13).
/// `odf` are the paragraphs that `model` was read from, in order.
pub(in crate::odt) fn import_story_inline_objects(
    source: &Source<'_>,
    document: &mut Document,
    odf: &[odf::Paragraph],
    model: &mut [Paragraph],
    paragraph: &mut ReadParagraph<'_>,
) -> Result<(), FilterError> {
    import_text_objects(source, document, odf, model, paragraph, 0)
}

/// How deep objects in the texts of objects are read, each in the text of
/// the one before (W106): those deeper are left out.
pub(super) const NESTED_TEXT_DEPTH: usize = 16;

/// Adds the objects in the lines of a text as
/// [`import_story_inline_objects`] does, those of a text inside `depth`
/// objects, which leaves out those too deep (W106).
pub(super) fn import_text_objects(
    source: &Source<'_>,
    document: &mut Document,
    odf: &[odf::Paragraph],
    model: &mut [Paragraph],
    paragraph: &mut ReadParagraph<'_>,
    depth: usize,
) -> Result<(), FilterError> {
    let setup = *document.page_setup();
    for (p, built) in odf.iter().zip(model.iter_mut()) {
        let inline: Vec<&odf::DrawObject> = p
            .spans
            .iter()
            .filter_map(|s| match &s.field {
                Some(odf::Field::Object(o)) => Some(&**o),
                _ => None,
            })
            .collect();
        let marks = desk_model::marks_in(std::slice::from_ref(built));
        let mut gone = Vec::new();
        for (i, &(id, at)) in marks.iter().enumerate() {
            let object = match inline.get(i) {
                Some(object) if depth < NESTED_TEXT_DEPTH => {
                    import_one(source, document, object, None, &setup, paragraph, depth)?
                }
                _ => None,
            };
            match object {
                Some(mut object) => {
                    object.id = id;
                    object.anchor = Anchor::InText;
                    object.frame.x = Length::ZERO;
                    object.frame.y = Length::ZERO;
                    object.rotation = 0;
                    object.wrap = Wrap::Both;
                    let index = document.objects().len();
                    document.apply(Op::InsertObject { index, object })?;
                }
                None => gone.push(at.offset),
            }
        }
        if gone.is_empty() {
            continue;
        }
        let mut runs = Vec::new();
        let mut from = 0;
        for offset in gone {
            runs.extend(built.slice(from..offset)?);
            from = offset + FIELD_CHARACTER.len_utf8();
        }
        runs.extend(built.slice(from..built.len())?);
        *built = Paragraph::from_runs(built.id(), built.style(), built.attrs().clone(), runs)?;
    }
    Ok(())
}

/// Gives the cells of a table the looks of their text, and the paragraphs
/// that have looks of their own (B-317).
pub(super) fn import_cell_texts(
    source: &Source<'_>,
    document: &mut Document,
    table: &mut desk_model::Table,
    odf_table: &odf::Table,
    paragraph: &mut ReadParagraph<'_>,
) -> Result<(), FilterError> {
    let by_desk = odf_table.desk.is_some();
    let base = desk_model::table_look(&table.style, table.options.right_to_left);
    let mut read = |document: &mut Document, text: &[odf::Paragraph]| {
        let mut restarts = crate::odt::lists::ListRestarts::default();
        let mut built = Vec::with_capacity(text.len());
        for p in text {
            let read = paragraph(document, p, &mut restarts)?;
            // With no style of its own, it looks as the cell.
            let style = if names_style(source, p) {
                read.style()
            } else {
                desk_model::CELL_STYLE
            };
            let runs = read.runs().cloned();
            let attrs = read.attrs().clone();
            built.push(Paragraph::from_runs(read.id(), style, attrs, runs)?);
        }
        Ok::<_, FilterError>(built)
    };
    for (r, row) in odf_table.rows.iter().enumerate() {
        for (c, cell) in row.cells.iter().enumerate() {
            let (r, c) = (r as u32, c as u32);
            if cell.covered || r >= table.rows() || c >= table.cols() {
                continue;
            }
            if let Some((paragraph, letters)) = cell.look.as_ref().filter(|_| by_desk) {
                let letter = odf::Span {
                    text: "A".into(),
                    style: letters.clone(),
                    ..odf::Span::default()
                };
                let sample = odf::Paragraph {
                    style: paragraph.clone(),
                    spans: vec![letter],
                    ..odf::Paragraph::default()
                };
                if let [sample] = &read(document, &[sample])?[..] {
                    let style = &mut table.cell_mut(r, c).style;
                    // Where it sits is in the table: here is only Auto over
                    // a paragraph style that says otherwise.
                    let mut attrs = sample.attrs().clone();
                    attrs.alignment =
                        (attrs.alignment).filter(|a| *a == desk_model::Alignment::Auto);
                    let runs = sample.runs().cloned();
                    let sample = Paragraph::from_runs(sample.id(), sample.style(), attrs, runs)?;
                    style.text = desk_model::CellLook::of(&sample);
                }
            }
            // The objects of a cell come after its text (W106).
            let text: Vec<odf::Paragraph> = (cell.paragraphs.iter())
                .filter(|p| !crate::odt::tables::holds_objects_only(p))
                .map(|p| {
                    let mut text = p.clone();
                    text.spans
                        .retain(|s| !matches!(s.field, Some(odf::Field::Object(_))));
                    text
                })
                .collect();
            let is_text = matches!(table.cell(r, c).content, Content::Text(_));
            if is_text && has_looks(&text, by_desk) {
                let mut built = read(document, &text)?;
                let sample = desk_model::sample_at(table, r, c, document.styles());
                let target = table.cell_mut(r, c);
                // The link of the whole cell is that of the table of Desk.
                let link = target.link.take().filter(|_| by_desk);
                if link.is_some() {
                    built = built.iter().map(without_links).collect::<Result<_, _>>()?;
                }
                // Desk names the look of the cell in its paragraphs when it
                // is more than letters.
                target.content = Content::Text(if target.style.text.is_of_letters() {
                    RichText::from_paragraphs(built)
                } else {
                    desk_model::gather(&sample, &built, &base)
                });
                target.link = link;
            } else if !by_desk
                && (text.iter())
                    .any(|p| p.style.is_some() || p.spans.iter().any(|span| span.style.is_some()))
            {
                // One look for all of the text is that of the cell.
                let built = read(document, &text)?;
                let built = built.iter().map(without_links);
                let built = built.collect::<Result<Vec<_>, _>>()?;
                if let Some(shared) = desk_model::shared_look(&built) {
                    let style = &mut table.cell_mut(r, c).style;
                    let (aligned, under) = (style.h_align, style.text.letters().clone());
                    desk_model::set_cell_sample(style, shared.paragraph());
                    if shared.paragraph().attrs().alignment.is_none() {
                        style.h_align = aligned;
                    }
                    style.text.change_letters(|letters| {
                        let own = std::mem::replace(letters, under);
                        letters.merge(&own);
                    });
                }
            }
        }
    }
    Ok(())
}

/// A paragraph with no links.
fn without_links(paragraph: &Paragraph) -> Result<Paragraph, FilterError> {
    let runs = paragraph.runs().cloned().map(|mut run| {
        run.attrs.link = None;
        run
    });
    let attrs = paragraph.attrs().clone();
    Ok(Paragraph::from_runs(
        paragraph.id(),
        paragraph.style(),
        attrs,
        runs,
    )?)
}

/// Whether a paragraph of a cell has a paragraph style of the document.
fn names_style(source: &Source<'_>, paragraph: &odf::Paragraph) -> bool {
    paragraph.style.as_deref().is_some_and(|name| {
        let automatic = source.automatic(odf::Family::Paragraph, name);
        automatic.is_none_or(|style| style.parent.is_some())
    })
}

/// Whether the text of a cell has looks of its own. Other programs name the
/// styles of the text of every cell, which are its looks where they change
/// inside the cell; Desk names only those that are (`by_desk`).
fn has_looks(text: &[odf::Paragraph], by_desk: bool) -> bool {
    let spans = || text.iter().flat_map(|p| &p.spans);
    let paragraph = text.first().and_then(|p| p.style.as_ref());
    let first = spans().next();
    let letters = first.and_then(|span| span.style.as_ref());
    // A link over all of the text is that of the cell.
    let link = first.and_then(|span| span.link.as_ref());
    let named = by_desk && (paragraph.is_some() || letters.is_some());
    named
        || (text.iter()).any(|p| p.list.is_some() || p.style.as_ref() != paragraph)
        || spans().any(|span| {
            span.style.as_ref() != letters
                || span.link.as_ref() != link
                || span.field.is_some()
                || span.ruby.is_some()
                || span.bookmark.is_some()
        })
}

/// Adds the objects in the paragraphs of the cells of a table, as
/// characters, and puts them in their cells, in their order (W106).
/// Identifiers that a table kept from another document are left aside.
pub(super) fn import_cell_objects(
    source: &Source<'_>,
    document: &mut Document,
    table: &mut desk_model::Table,
    odf_table: &odf::Table,
    paragraph: &mut ReadParagraph<'_>,
    depth: usize,
) -> Result<(), FilterError> {
    for ((r, c), _) in table.cell_objects() {
        table.cell_mut(r, c).objects = Default::default();
    }
    if depth >= NESTED_TEXT_DEPTH {
        return Ok(());
    }
    let setup = *document.page_setup();
    for (r, row) in odf_table.rows.iter().enumerate() {
        for (c, cell) in row.cells.iter().enumerate() {
            let (r, c) = (r as u32, c as u32);
            if cell.covered || r >= table.rows() || c >= table.cols() {
                continue;
            }
            let mut held = Vec::new();
            for object in cell
                .paragraphs
                .iter()
                .flat_map(|p| &p.spans)
                .filter_map(|s| match &s.field {
                    Some(odf::Field::Object(o)) => Some(&**o),
                    _ => None,
                })
            {
                // An empty group is the place of an object that was not
                // written, as in a page template.
                if matches!(&object.kind, odf::DrawKind::Group(members) if members.is_empty()) {
                    continue;
                }
                let Some(mut built) =
                    import_one(source, document, object, None, &setup, paragraph, depth + 1)?
                else {
                    continue;
                };
                built.id = document.new_id();
                built.anchor = Anchor::InText;
                built.frame.x = Length::ZERO;
                built.frame.y = Length::ZERO;
                built.rotation = 0;
                built.wrap = Wrap::Both;
                let id = built.id;
                let index = document.objects().len();
                document.apply(Op::InsertObject {
                    index,
                    object: built,
                })?;
                held.push(id.nonzero());
            }
            if !held.is_empty() {
                let at = table.span(r, c);
                table.cell_mut(at.row, at.col).objects = held.into();
            }
        }
    }
    Ok(())
}

/// The name that holds the place of an object in the text while the
/// objects are written.
pub(in crate::odt) fn inline_placeholder(id: NodeId) -> String {
    format!("{INLINE_PLACEHOLDER}{id}")
}

/// What the names of such places start with.
const INLINE_PLACEHOLDER: &str = "desk-inline-";

/// Whether an object only holds the place of another in the text.
fn is_placeholder(name: &str) -> bool {
    name.starts_with(INLINE_PLACEHOLDER)
}

/// Whether an object or an object in it has comments.
pub(super) fn has_annotations(object: &odf::DrawObject) -> bool {
    !object.annotations.is_empty()
        || matches!(&object.kind, odf::DrawKind::Group(members) if members.iter().any(has_annotations))
}

/// Takes the comments off an object and the objects in it.
pub(super) fn drop_annotations(object: &mut odf::DrawObject) {
    object.annotations.clear();
    if let odf::DrawKind::Group(members) = &mut object.kind {
        members.iter_mut().for_each(drop_annotations);
    }
}

/// The spans that hold the places of objects in paragraphs and in the
/// notes in them, by the names of the places: more than one where a
/// master page copies the headers of another (W098).
pub(super) fn collect_placeholders<'a>(
    paragraphs: impl Iterator<Item = &'a mut odf::Paragraph>,
    out: &mut HashMap<String, Vec<&'a mut odf::Span>>,
) {
    for paragraph in paragraphs {
        for span in paragraph.spans.iter_mut() {
            let name = match &span.field {
                Some(odf::Field::Object(o)) => o.name.clone(),
                _ => None,
            };
            if let Some(name) = name {
                out.entry(name).or_default().push(span);
                continue;
            }
            if let Some(odf::Field::Note(note)) = &mut span.field {
                collect_placeholders(note.body.iter_mut(), out);
            }
        }
    }
}

/// Takes out the places of objects that were not written, in paragraphs
/// and in the notes in them.
pub(super) fn drop_placeholders<'a>(
    paragraphs: impl Iterator<Item = &'a mut odf::Paragraph>,
    stray: &[String],
) {
    for paragraph in paragraphs {
        paragraph.spans.retain(|span| match &span.field {
            Some(odf::Field::Object(o)) => o.name.as_ref().is_none_or(|n| !stray.contains(n)),
            _ => true,
        });
        for span in &mut paragraph.spans {
            if let Some(odf::Field::Note(note)) = &mut span.field {
                drop_placeholders(note.body.iter_mut(), stray);
            }
        }
    }
}

/// The objects in the texts of the objects written (W106), each written
/// as a character once, when a text first marks it.
pub(super) struct Nested {
    /// The object in the text that each place names, and where it is
    /// among the objects, from the back.
    names: HashMap<String, (NodeId, usize)>,
    /// Those written already, by the names of their places.
    drawn: HashMap<String, odf::DrawObject>,
    /// The names of the objects whose texts are being written, each in
    /// the text of the one before.
    within: Vec<String>,
}

impl Nested {
    pub(super) fn new(document: &Document) -> Self {
        let names = document
            .objects()
            .iter()
            .enumerate()
            .filter(|(_, o)| o.anchor == Anchor::InText)
            .map(|(z, o)| (inline_placeholder(o.id), (o.id, z)))
            .collect();
        Self {
            names,
            drawn: HashMap::new(),
            within: Vec::new(),
        }
    }

    /// The object in the text that a place names, written as a character
    /// with the objects in its own text; none for one not in the
    /// document, for one whose text is being written, and deeper than
    /// [`NESTED_TEXT_DEPTH`].
    pub(super) fn object(
        &mut self,
        exporter: &mut Exporter<'_>,
        name: &str,
    ) -> Option<odf::DrawObject> {
        if self.within.iter().any(|w| w == name) || self.within.len() >= NESTED_TEXT_DEPTH {
            return None;
        }
        if let Some(drawn) = self.drawn.get(name) {
            return Some(drawn.clone());
        }
        let &(id, z) = self.names.get(name)?;
        let document = exporter.stories.document;
        let object = document.objects().get(id)?;
        let mut drawn = exporter.object(object, "as-char", None, 0.0);
        drawn.x = None;
        drawn.y = None;
        drawn.z_index = Some(z as u32);
        self.within.push(name.to_owned());
        self.fill(exporter, &mut drawn);
        self.within.pop();
        let drawn = exporter.captioned(object, drawn, false);
        self.drawn.insert(name.to_owned(), drawn.clone());
        Some(drawn)
    }

    /// Writes in the places of the marks in the text of a drawn object,
    /// and in those of the objects of a group, the objects they hold, and
    /// takes out the places of the others.
    pub(super) fn fill(&mut self, exporter: &mut Exporter<'_>, drawn: &mut odf::DrawObject) {
        self.fill_paragraphs(exporter, &mut drawn.text);
        match &mut drawn.kind {
            odf::DrawKind::TextBox { paragraphs, .. } => self.fill_paragraphs(exporter, paragraphs),
            odf::DrawKind::Table(table) => {
                for cell in table.rows.iter_mut().flat_map(|r| r.cells.iter_mut()) {
                    self.fill_paragraphs(exporter, &mut cell.paragraphs);
                }
            }
            odf::DrawKind::Group(members) => {
                for member in members {
                    self.fill(exporter, member);
                }
            }
            _ => {}
        }
    }

    fn fill_paragraphs(&mut self, exporter: &mut Exporter<'_>, paragraphs: &mut [odf::Paragraph]) {
        for paragraph in paragraphs {
            paragraph.spans.retain_mut(|span| {
                let Some(odf::Field::Object(object)) = &mut span.field else {
                    return true;
                };
                let place = object.name.clone().filter(|name| is_placeholder(name));
                let Some(name) = place else {
                    // An object of a group, in the frame of its title and
                    // caption.
                    self.fill(exporter, object);
                    return true;
                };
                match self.object(exporter, &name) {
                    Some(drawn) => {
                        span.field = Some(odf::Field::Object(Box::new(drawn)));
                        true
                    }
                    None => false,
                }
            });
        }
    }
}
