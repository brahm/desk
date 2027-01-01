// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The marks of tracked changes in the paragraphs of a text (W148).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use desk_model::{
    CharAttrs, Document, FIELD_CHARACTER, LIST_LEVELS, NodeId, ParaAttrs, Paragraph, StyleId,
};
use desk_odf as odf;

use super::body::placed_taken;
use super::changes;
use super::lists::{ListRestarts, list_levels};
use super::source::{Source, odf_default_size};
use super::text::Reader;
use crate::FilterError;

/// Puts the tracked changes whose marks some text has in the document:
/// those of the body, a note, a header or footer, or text boxes and
/// shapes (W148). The paragraphs that its deletions took are read as those
/// of the text, by `reader`, that of content.xml, where the regions are.
pub(super) fn import_tracked(
    reader: &Reader<'_, '_>,
    document: &mut Document,
    taken_ids: &TakenIds,
    events: changes::Events,
) -> Result<(), FilterError> {
    let source = reader.source;
    let regions = &source.tracked_changes;
    if events.is_empty() {
        return Ok(());
    }
    let mut met: HashSet<String> = changes::marked(&events)
        .into_iter()
        .map(str::to_owned)
        .collect();
    let mut deleted = HashMap::new();
    // The marks in the text that deletions took: the changes it was in
    // before, by paragraph (B-070).
    let mut formers: HashMap<String, Vec<Vec<(usize, odf::Field)>>> = HashMap::new();
    for region in regions {
        if region.kind != odf::ChangeKind::Deletion || !met.contains(&region.id) {
            continue;
        }
        let mut paragraphs = Vec::new();
        let mut inner = Vec::new();
        for (i, paragraph) in region.deleted.iter().enumerate() {
            let mut found = Vec::new();
            let mut restarts = ListRestarts::default();
            let read = reader.paragraph(document, paragraph, &mut restarts, Some(&mut found))?;
            found.retain(|(_, field)| changes::is_mark(field));
            inner.push(found);
            // The identifier its bookmarks were given (B-068).
            let id = taken_ids.get(&(region.id.clone(), i)).copied();
            let id = id.unwrap_or(read.id());
            paragraphs.push(placed_taken(source, document, paragraph, read, id)?);
        }
        // The objects in the lines it took (REV-01, OBJ-01). The marks of
        // those Desk cannot hold go, and the marks of changes after them
        // move back with the text (B-070).
        let before: Vec<Vec<(NodeId, usize)>> = paragraphs
            .iter()
            .map(|p| {
                desk_model::marks_in(std::slice::from_ref(p))
                    .into_iter()
                    .map(|(id, at)| (id, at.offset))
                    .collect()
            })
            .collect();
        reader.inline_objects(document, &region.deleted, &mut paragraphs)?;
        for ((paragraph, marks), found) in paragraphs.iter().zip(&before).zip(&mut inner) {
            let kept: HashSet<NodeId> = desk_model::marks_in(std::slice::from_ref(paragraph))
                .into_iter()
                .map(|(id, _)| id)
                .collect();
            for &(_, gone) in marks.iter().filter(|(id, _)| !kept.contains(id)).rev() {
                for (at, _) in found.iter_mut().filter(|(at, _)| *at > gone) {
                    *at -= FIELD_CHARACTER.len_utf8();
                }
            }
        }
        for (_, field) in inner.iter().flatten() {
            if let odf::Field::ChangeStart { id } = field {
                met.insert(id.clone());
            }
        }
        formers.insert(region.id.clone(), inner);
        deleted.insert(region.id.clone(), paragraphs);
    }
    // The formatting that text had before its changes of formatting.
    let previous: HashMap<String, Arc<desk_model::Formatting>> = regions
        .iter()
        .filter(|r| met.contains(&r.id))
        .filter_map(|r| {
            // Empty for text that had no formatting of its own; a name
            // the file does not have leaves it unknown.
            let name = r.previous_style.as_deref()?;
            let (style, attrs) = if name.is_empty() {
                (None, CharAttrs::default())
            } else {
                reader.span_format(name, odf_default_size(source))?
            };
            Some((
                r.id.clone(),
                Arc::new(desk_model::Formatting { style, attrs }),
            ))
        })
        .collect();
    // The style and formatting that paragraphs had before their changes
    // of formatting, unknown for an empty name or one the file does not
    // have.
    let paragraphs: HashMap<String, Option<Arc<desk_model::ParaFormatting>>> = regions
        .iter()
        .filter(|r| met.contains(&r.id))
        .filter_map(|r| {
            let name = r.previous_paragraph_style.as_deref()?;
            let before = reader
                .paragraph_format(name)
                .map(|(style, attrs)| Arc::new(desk_model::ParaFormatting { style, attrs }));
            Some((r.id.clone(), before))
        })
        .collect();
    changes::import(
        document,
        regions,
        changes::Taken { deleted, formers },
        &previous,
        &paragraphs,
        events,
    )
}

/// The marks of tracked changes among the events of some text, apart
/// from its comments.
pub(super) fn split_tracked(
    events: Vec<(NodeId, usize, odf::Field)>,
) -> (changes::Events, Vec<(NodeId, usize, odf::Field)>) {
    events
        .into_iter()
        .partition(|(_, _, field)| changes::is_mark(field))
}

/// The list that an item of an ODF list is in, on the attributes of its
/// paragraph of style `style`: its list style when the style does not
/// give it, its level, the level of its own that it overrides the list
/// with, and whether it is a header (LST-02, B-052). Its start is the
/// caller's, as where a list starts again depends on the lists before.
pub(super) fn member_attrs(
    source: &Source<'_>,
    document: &Document,
    list: StyleId,
    member: &odf::ListMember,
    style: StyleId,
    attrs: &mut ParaAttrs,
) {
    let styles = document.styles();
    if styles.resolve_paragraph(style, attrs).list_style != Some(list) {
        attrs.list_style = Some(Some(list));
    }
    if member.level > 0 {
        attrs.list_level = Some(member.level);
    }
    if member.header {
        attrs.list_header = Some(true);
    }
    if let Some(own) = member
        .style_override
        .as_deref()
        .and_then(|name| source.lists.get(name).copied())
        && let Some(defined) = styles.list(list)
    {
        let level = usize::from(member.level).min(LIST_LEVELS - 1);
        let given = own.levels.iter().any(|l| usize::from(l.level) == level + 1);
        let own = list_levels(own, source)[level].clone();
        if given && &own != defined.level(member.level) {
            attrs.list_override = Some(Some(std::sync::Arc::new(own)));
        }
    }
}

/// The identifiers of the paragraphs that deletions took, by the region and
/// their place in it, given ahead so that the page references to their
/// bookmarks find them (B-068).
pub(super) type TakenIds = HashMap<(String, usize), NodeId>;

/// The tracked changes open past the break of a paragraph, which go on in
/// the next (W148): the change, and the change that its deleted text was
/// in before, with the formatting before that the mark of that one names
/// (B-070); and the change that was open at the start of the paragraph
/// [`export_spans`] exported last, which [`paragraph_change`] reads for
/// that paragraph (B-069).
pub(super) struct Track {
    pub(super) change: Option<NodeId>,
    /// The change open at the start of the paragraph last exported.
    pub(super) came: Option<NodeId>,
    pub(super) former: Option<(NodeId, Option<Arc<desk_model::Formatting>>)>,
    /// The insertions of the document, the changes a break can be in
    /// before a deletion takes it (B-072).
    pub(super) insertions: std::collections::HashSet<NodeId>,
}

impl Track {
    /// No change open yet, in a text of a document.
    pub(super) fn new(document: &Document) -> Self {
        Self {
            change: None,
            came: None,
            former: None,
            insertions: document
                .changes()
                .iter()
                .filter(|c| c.kind == desk_model::ChangeKind::Insertion)
                .map(|c| c.id)
                .collect(),
        }
    }

    /// The deletion of the break before the paragraph last exported,
    /// which joins it to the one before: none for another change.
    pub(super) fn came_deleted(&self, document: &Document) -> Option<NodeId> {
        self.came.filter(|&id| {
            document
                .changes()
                .get(id)
                .is_some_and(|c| c.kind == desk_model::ChangeKind::Deletion)
        })
    }
}

/// Puts the marks of the change of the formatting of a paragraph around
/// the spans of its text, the first naming the paragraph style that
/// `name` gives for the formatting before, or none when it is unknown
/// (W148). Their names are `p` and the identifier of the change, apart
/// from those of the changes of the text, as `changes::export` reads
/// them. A paragraph that a deletion joins to another keeps them around
/// the text it shows, out of the deletion: after the end of the change
/// that `came` from the break before, and before the start of the one
/// that takes its own break (B-069).
pub(super) fn paragraph_change(
    paragraph: &Paragraph,
    came: Option<NodeId>,
    spans: &mut Vec<odf::Span>,
    mut name: impl FnMut(&desk_model::ParaFormatting) -> String,
) {
    let Some(id) = paragraph.attrs().format_change.flatten() else {
        return;
    };
    let is = |span: &odf::Span, end: bool, change: NodeId| {
        let change = change.get().to_string();
        match &span.field {
            Some(odf::Field::ChangeEnd { id }) => end && *id == change,
            Some(odf::Field::ChangeStart { id }) => !end && *id == change,
            _ => false,
        }
    };
    let start = came
        .and_then(|came| spans.iter().position(|s| is(s, true, came)))
        .map_or(0, |at| at + 1);
    let end = paragraph
        .attrs()
        .break_change
        .flatten()
        .and_then(|ends| spans.iter().rposition(|s| is(s, false, ends)))
        .filter(|&at| at >= start)
        .unwrap_or(spans.len());
    let before = paragraph.attrs().formatted.clone().flatten();
    let id = format!("p{}", id.get());
    // In the link and the bookmark of the text they are in, so as not to
    // break them.
    let around = |spans: &[odf::Span], at: usize| {
        spans
            .get(at)
            .map(|s| (s.link.clone(), s.bookmark.clone()))
            .unwrap_or_default()
    };
    let (link, bookmark) = around(spans, end);
    spans.insert(
        end,
        odf::Span {
            field: Some(odf::Field::ChangeEnd { id: id.clone() }),
            link,
            bookmark,
            ..odf::Span::default()
        },
    );
    let (link, bookmark) = around(spans, start);
    spans.insert(
        start,
        odf::Span {
            style: Some(before.as_deref().map(&mut name).unwrap_or_default()),
            field: Some(odf::Field::ChangeStart { id }),
            link,
            bookmark,
            ..odf::Span::default()
        },
    );
}
