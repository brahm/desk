// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The comments of the body and of the stories to and from ODF
//! annotations (W149, REV-08, PXV-19).
//!
//! A comment is an `office:annotation` where the text it is on starts,
//! named, and an `office:annotation-end` of its name where that text ends.
//! Each reply is an annotation of its own on the same text, which names
//! the comment in `desk:parent-name`, as LibreOffice names it in
//! `loext:parent-name` (odf-extensions.md); a reader without the extension
//! sees the replies as comments one after the other. An annotation
//! without an end, as other programs write a comment at a point, is on the
//! word there, as Pages 15.4 puts a comment made at the cursor.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::Arc;

use desk_model::{
    Comment, CommentSurface, Document, Edit, Frame, ModelError, NEW_COMMENT_AT, NEW_COMMENT_SIZE,
    NodeId, Position, Reply, Story,
};
use desk_odf as odf;

use crate::FilterError;

/// The comments and their ends met in some text, by paragraph and offset.
pub(super) type Events = Vec<(NodeId, usize, odf::Field)>;

/// Puts the comments found in a text of the document on the text they
/// are on: by paragraph and offset, in the order of the text, each
/// comment and each end met. The text is the body, a note, a header or a
/// footer, or the text of a text box or a shape, whichever holds the
/// paragraphs (W149).
pub(super) fn import(document: &mut Document, events: Events) -> Result<(), FilterError> {
    if events.is_empty() {
        return Ok(());
    }
    let texts = by_text(document, events);
    document.transact("Comments", |edit| {
        for (story, events) in texts {
            match story {
                None => add(edit, events)?,
                Some(story) => edit.edit_story(story, |edit| add(edit, events))?,
            }
        }
        Ok(())
    })?;
    Ok(())
}

/// Some events of the texts of a document, by the text they are in: the
/// body, a note, a header or footer, or a text box or shape, which ever
/// holds their paragraphs. Those of no text are left out.
pub(super) fn by_text(document: &Document, events: Events) -> Vec<(Option<Story>, Events)> {
    let body: HashSet<NodeId> = document.body().iter().map(|p| p.id()).collect();
    // The story of each paragraph, the first that has it.
    let mut stories: HashMap<NodeId, Story> = HashMap::new();
    let notes = document.notes().iter().map(|n| Story::Note(n.id));
    for story in document.stories().into_iter().chain(notes) {
        for paragraph in document.story_paragraphs(story) {
            stories.entry(paragraph.id()).or_insert(story);
        }
    }
    let mut texts: Vec<(Option<Story>, Events)> = Vec::new();
    // Where each text is among them.
    let mut places: HashMap<Option<Story>, usize> = HashMap::new();
    for event in events {
        let story = if body.contains(&event.0) {
            None
        } else {
            match stories.get(&event.0) {
                Some(story) => Some(*story),
                None => continue,
            }
        };
        let place = *places.entry(story).or_insert(texts.len());
        match texts.get_mut(place) {
            Some((_, list)) => list.push(event),
            None => texts.push((story, vec![event])),
        }
    }
    texts
}

/// Puts the comments found in the body on the text they are on.
fn add(edit: &mut Edit, events: Events) -> Result<(), ModelError> {
    // Each annotation with the text it is on, in the order of the file.
    let mut open: Vec<Option<(Position, odf::Annotation)>> = Vec::new();
    // The places of those of each name there, the first one first.
    let mut names: HashMap<String, VecDeque<usize>> = HashMap::new();
    let mut found: Vec<(Position, Position, odf::Annotation)> = Vec::new();
    for (paragraph, offset, field) in events {
        let at = Position::new(paragraph, offset);
        match field {
            odf::Field::Annotation(annotation) => match annotation.name.clone() {
                Some(name) => {
                    names.entry(name).or_default().push_back(open.len());
                    open.push(Some((at, *annotation)));
                }
                None => found.push((at, at, *annotation)),
            },
            odf::Field::AnnotationEnd { name } => {
                let place = names.get_mut(&name).and_then(VecDeque::pop_front);
                if let Some((start, annotation)) = place.and_then(|i| open[i].take()) {
                    found.push((start, at, annotation));
                }
            }
            _ => {}
        }
    }
    // One whose end never comes is at its point.
    found.extend(open.into_iter().flatten().map(|(at, a)| (at, at, a)));
    if found.is_empty() {
        return Ok(());
    }
    let annotations: Vec<&odf::Annotation> = found.iter().map(|(_, _, a)| a).collect();
    for (first, replies) in threads(&annotations) {
        let (start, end, _) = &found[first];
        let Some((start, end)) = (if start == end {
            edit.document().word_at(*start)
        } else {
            Some((*start, *end))
        }) else {
            continue;
        };
        let comment = thread_comment(annotations[first], replies.iter().map(|i| annotations[*i]));
        edit.add_comment(start, end, comment)?;
    }
    Ok(())
}

/// The threads of some annotations, in order: the place of each comment
/// with the places of its replies. A reply names the comment it answers,
/// or another reply of its thread.
fn threads(annotations: &[&odf::Annotation]) -> Vec<(usize, Vec<usize>)> {
    let names: HashMap<&str, usize> = annotations
        .iter()
        .enumerate()
        .filter_map(|(i, a)| a.name.as_deref().map(|n| (n, i)))
        .collect();
    // The first comment of the thread of each, once it is known, so that a
    // long chain of answers is walked once.
    let mut roots: Vec<Option<usize>> = vec![None; annotations.len()];
    let mut threads: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..annotations.len() {
        let mut path = Vec::new();
        let mut at = i;
        let root = loop {
            if let Some(root) = roots[at] {
                break root;
            }
            // Its own until the end of the path says otherwise: comments
            // that answer in a circle are the thread of the one it closes at.
            roots[at] = Some(at);
            path.push(at);
            match annotations[at].parent.as_deref().and_then(|p| names.get(p)) {
                Some(&parent) => at = parent,
                None => break at,
            }
        };
        for step in path {
            roots[step] = Some(root);
        }
        let replies = threads.entry(root).or_default();
        if root != i {
            replies.push(i);
        }
    }
    threads.into_iter().collect()
}

/// A comment with its replies, from their annotations.
fn thread_comment<'a>(
    first: &odf::Annotation,
    replies: impl Iterator<Item = &'a odf::Annotation>,
) -> Comment {
    Comment {
        id: NodeId::new(1).expect("not zero"),
        author: first.creator.as_deref().unwrap_or_default().into(),
        date: date(first.date.as_deref()),
        text: first.text.as_str().into(),
        replies: replies
            .map(|reply| Reply {
                author: reply.creator.as_deref().unwrap_or_default().into(),
                date: date(reply.date.as_deref()),
                text: reply.text.as_str().into(),
            })
            .collect(),
        surface: None,
    }
}

/// The comments on a drawing object, from its `desk:annotation`s
/// (odf-extensions.md), each with its replies.
pub(super) fn object_comments(annotations: &[odf::Annotation]) -> Vec<Comment> {
    let refs: Vec<&odf::Annotation> = annotations.iter().collect();
    threads(&refs)
        .into_iter()
        .map(|(first, replies)| thread_comment(refs[first], replies.iter().map(|i| refs[*i])))
        .collect()
}

/// The `desk:annotation`s of an object: each of its comments, named after
/// the object, and its replies, which name it.
pub(super) fn object_annotations(
    document: &Document,
    object: &desk_model::Object,
) -> Vec<odf::Annotation> {
    let mut out = Vec::new();
    for (n, id) in object.comments.ids().iter().enumerate() {
        let Some(comment) = document.comments().get(*id) else {
            continue;
        };
        let name = format!("o{}c{}", object.id, n + 1);
        out.push(odf::Annotation {
            name: Some(name.clone()),
            parent: None,
            creator: Some(comment.author.to_string()),
            date: comment.date.as_deref().map(str::to_owned),
            text: comment.text.to_string(),
        });
        for (k, reply) in comment.replies.iter().enumerate() {
            out.push(odf::Annotation {
                name: Some(format!("{name}r{}", k + 1)),
                parent: Some(name.clone()),
                creator: Some(reply.author.to_string()),
                date: reply.date.as_deref().map(str::to_owned),
                text: reply.text.to_string(),
            });
        }
    }
    out
}

/// Puts the comments of the cells of a table, from their annotations, in
/// the document, and on the cells of the table read from it (W149,
/// TAB-27). The identifiers that a table that Desk wrote keeps on its
/// cells are those of the document it was in, and give way.
pub(super) fn import_cell_comments(
    document: &mut Document,
    table: &mut desk_model::Table,
    odf_table: &odf::Table,
) -> Result<(), FilterError> {
    for ((r, c), _) in table.comments() {
        table.cell_mut(r, c).comment = None;
    }
    for (r, row) in odf_table.rows.iter().enumerate() {
        for (c, cell) in row.cells.iter().enumerate() {
            let (r, c) = (r as u32, c as u32);
            if cell.covered || cell.annotations.is_empty() || r >= table.rows() || c >= table.cols()
            {
                continue;
            }
            let refs: Vec<&odf::Annotation> = cell.annotations.iter().collect();
            // A cell has one comment: the first, with every other
            // annotation of the cell as its replies.
            let comment = thread_comment(refs[0], refs[1..].iter().copied());
            let id = document.new_id();
            document.apply(desk_model::Op::SetComment {
                id,
                comment: Some(Comment { id, ..comment }),
            })?;
            table.cell_mut(r, c).comment = std::num::NonZeroU64::new(id.get());
        }
    }
    Ok(())
}

/// The annotations of a cell: its comment, named after it, and its
/// replies, which name it.
pub(super) fn cell_annotations(
    document: &Document,
    comment: Option<std::num::NonZeroU64>,
) -> Vec<odf::Annotation> {
    let Some(comment) = comment
        .and_then(|id| NodeId::new(id.get()))
        .and_then(|id| document.comments().get(id))
    else {
        return Vec::new();
    };
    let name = format!("k{}", comment.id.get());
    let mut out = vec![odf::Annotation {
        name: Some(name.clone()),
        parent: None,
        creator: Some(comment.author.to_string()),
        date: comment.date.as_deref().map(str::to_owned),
        text: comment.text.to_string(),
    }];
    for (k, reply) in comment.replies.iter().enumerate() {
        out.push(odf::Annotation {
            name: Some(format!("{name}r{}", k + 1)),
            parent: Some(name.clone()),
            creator: Some(reply.author.to_string()),
            date: reply.date.as_deref().map(str::to_owned),
            text: reply.text.to_string(),
        });
    }
    out
}

/// The comments on the sheets or the slides themselves, by the place of
/// the sheet or the slide.
pub(super) fn on_surfaces(document: &Document) -> HashMap<usize, Vec<odf::PlacedAnnotation>> {
    let mut out: HashMap<usize, Vec<odf::PlacedAnnotation>> = HashMap::new();
    for (id, index) in document.surface_comments() {
        let Some(comment) = document.comments().get(id) else {
            continue;
        };
        let Some(CommentSurface { frame, .. }) = comment.surface else {
            continue;
        };
        out.entry(index).or_default().push(odf::PlacedAnnotation {
            annotation: odf::Annotation {
                name: None,
                parent: None,
                creator: Some(comment.author.to_string()),
                date: comment.date.as_deref().map(str::to_owned),
                text: comment.text.to_string(),
            },
            at: Some((odf::Length(frame.x.to_pt()), odf::Length(frame.y.to_pt()))),
            size: Some((
                odf::Length(frame.width.to_pt()),
                odf::Length(frame.height.to_pt()),
            )),
        });
    }
    out
}

/// How far from the corner of a sheet or a slide a comment of a file goes,
/// and how large it is, in points at most: the farthest that Desk Tables
/// takes one, and well inside what a length holds.
const FARTHEST_COMMENT: f64 = 100_000.0;

/// Puts the comments on the sheets or the slides themselves, given for
/// each in order, in the document. One without a place or a size takes
/// those of a new comment, as a file of LibreOffice may have it.
pub(super) fn import_on_surfaces<'a>(
    document: &mut Document,
    surfaces: impl Iterator<Item = &'a [odf::PlacedAnnotation]>,
) -> Result<(), FilterError> {
    for (index, annotations) in surfaces.enumerate() {
        let Some(surface) = document.surface_at(index) else {
            break;
        };
        for placed in annotations {
            let near = |at: f64| at.clamp(0.0, FARTHEST_COMMENT);
            let (x, y) = placed
                .at
                .map_or(NEW_COMMENT_AT, |(x, y)| (near(x.0), near(y.0)));
            let (width, height) = placed
                .size
                .filter(|(w, h)| w.0 > 0.0 && h.0 > 0.0)
                .map_or(NEW_COMMENT_SIZE, |(w, h)| (near(w.0), near(h.0)));
            let comment = thread_comment(&placed.annotation, std::iter::empty());
            let id = document.new_id();
            document.apply(desk_model::Op::SetComment {
                id,
                comment: Some(Comment {
                    id,
                    surface: Some(CommentSurface {
                        id: surface,
                        frame: Frame::from_pt(x, y, width, height),
                    }),
                    ..comment
                }),
            })?;
        }
    }
    Ok(())
}

/// A date of ODF as the model keeps it: none for the empty date that
/// LibreOffice writes when it has none.
pub(super) fn date(date: Option<&str>) -> Option<Arc<str>> {
    date.filter(|d| !d.is_empty() && !d.starts_with("0000"))
        .map(Into::into)
}

/// The annotations to write in the body and the stories, by the
/// paragraph and the offset where they go: at the start of the text of each comment, the comment
/// and its replies; at its end, the end of each.
pub(super) fn export(document: &Document) -> HashMap<(NodeId, usize), Vec<odf::Span>> {
    let mut ends: HashMap<(NodeId, usize), Vec<odf::Span>> = HashMap::new();
    let mut starts: HashMap<(NodeId, usize), Vec<odf::Span>> = HashMap::new();
    let span = |field: odf::Field| odf::Span {
        field: Some(field),
        ..odf::Span::default()
    };
    for (n, place) in document.comment_places().into_iter().enumerate() {
        let (id, start, end) = (place.id, place.start, place.end);
        let Some(comment) = document.comments().get(id) else {
            continue;
        };
        let name = format!("c{}", n + 1);
        let mut names = vec![name.clone()];
        let here = starts.entry((start.paragraph, start.offset)).or_default();
        here.push(span(odf::Field::Annotation(Box::new(odf::Annotation {
            name: Some(name.clone()),
            parent: None,
            creator: Some(comment.author.to_string()),
            date: comment.date.as_deref().map(str::to_owned),
            text: comment.text.to_string(),
        }))));
        for (k, reply) in comment.replies.iter().enumerate() {
            let reply_name = format!("{name}r{}", k + 1);
            here.push(span(odf::Field::Annotation(Box::new(odf::Annotation {
                name: Some(reply_name.clone()),
                parent: Some(name.clone()),
                creator: Some(reply.author.to_string()),
                date: reply.date.as_deref().map(str::to_owned),
                text: reply.text.to_string(),
            }))));
            names.push(reply_name);
        }
        ends.entry((end.paragraph, end.offset)).or_default().extend(
            names
                .into_iter()
                .map(|name| span(odf::Field::AnnotationEnd { name })),
        );
    }
    // Where one comment ends and another starts, the first ends first.
    for (key, spans) in starts {
        ends.entry(key).or_default().extend(spans);
    }
    ends
}
