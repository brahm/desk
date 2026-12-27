// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The titles and the captions of objects.

use desk_model::Object;
use desk_odf as odf;

use super::looks::{FRAME, odf_wrap};
use super::places::corner;
use super::write::Exporter;
use crate::odt::formats::odf_length;

/// An object in the frame or the group that Desk wrote around it for its
/// title and its caption (W122).
pub(super) struct Captioned<'a> {
    /// The object as written there.
    pub(super) inner: &'a odf::DrawObject,
    /// The title (`true`) and the caption (`false`), each with whether it
    /// shows and its text, in their order.
    pub(super) captions: Vec<(bool, bool, &'a [odf::Paragraph])>,
}

impl Captioned<'_> {
    /// The object standing where what is around it stands.
    pub(super) fn placed(&self, around: &odf::DrawObject) -> odf::DrawObject {
        let mut inner = self.inner.clone();
        inner.anchor.clone_from(&around.anchor);
        inner.anchor_page = around.anchor_page;
        inner.z_index = around.z_index;
        if inner.transform.is_none() && (inner.x.is_none() || inner.y.is_none()) {
            inner.x = around.x;
            inner.y = around.y;
        }
        inner
    }
}

/// The object and its title and caption, by `desk:captions`: in the text of
/// a frame, or beside each other in a group. None for anything else, and for
/// parts that do not match what the frame or the group holds.
pub(super) fn captioned_held(object: &odf::DrawObject) -> Option<Captioned<'_>> {
    let value = object.captions.as_deref()?;
    // The paragraphs still to take of a frame, or the objects of a group.
    let (mut text, mut members) = match &object.kind {
        odf::DrawKind::TextBox { paragraphs, .. } => (Some(&paragraphs[..]), [].iter()),
        odf::DrawKind::Group(members) => (None, members.iter()),
        _ => return None,
    };
    let mut inner = None;
    let mut captions: Vec<(bool, bool, &[odf::Paragraph])> = Vec::new();
    for token in value.split_whitespace() {
        if token == "title-below" {
            continue;
        }
        if token == "object" {
            if inner.is_some() {
                return None;
            }
            inner = Some(match &mut text {
                Some(text) => only_object(text.split_off_first()?)?,
                None => members.next()?,
            });
            continue;
        }
        let (name, count) = token.split_once('=')?;
        let count: usize = count.parse().ok()?;
        // One turned off keeps its text after the others (B-081).
        let (title, shown) = match name {
            "title" | "title-off" => (true, name == "title"),
            "caption" | "caption-off" => (false, name == "caption"),
            _ => return None,
        };
        if captions.iter().any(|(other, ..)| *other == title) {
            return None;
        }
        let paragraphs = match &mut text {
            Some(text) => text.split_off(..count)?,
            None => match &members.next()?.kind {
                odf::DrawKind::TextBox { paragraphs, .. } if paragraphs.len() == count => {
                    paragraphs
                }
                _ => return None,
            },
        };
        // It holds text only: one with an object or a note makes the
        // frame an ordinary text box.
        let mut spans = paragraphs.iter().flat_map(|p| &p.spans);
        if spans.any(|s| matches!(s.field, Some(odf::Field::Object(_) | odf::Field::Note(_)))) {
            return None;
        }
        captions.push((title, shown, paragraphs));
    }
    if text.is_some_and(|rest| !rest.is_empty()) || members.next().is_some() {
        return None;
    }
    let inner = inner?;
    Some(Captioned { inner, captions })
}

/// The object of a paragraph that has one.
fn only_object(paragraph: &odf::Paragraph) -> Option<&odf::DrawObject> {
    let mut objects = paragraph.spans.iter().filter_map(|s| match &s.field {
        Some(odf::Field::Object(o)) => Some(&**o),
        _ => None,
    });
    let object = objects.next()?;
    objects.next().is_none().then_some(object)
}

/// The object in a frame that Desk wrote around it for its title and
/// caption, as written there (W122).
pub(super) fn captioned_inner(object: &odf::DrawObject) -> Option<&odf::DrawObject> {
    captioned_held(object).map(|held| held.inner)
}

/// Whether the title is below the object, by the parts of a captioned
/// frame (W122).
pub(super) fn title_after_object(object: &odf::DrawObject) -> bool {
    let value = object.captions.as_deref().unwrap_or_default();
    let object_at = value.split_whitespace().position(|t| t == "object");
    let title_at = value
        .split_whitespace()
        .position(|t| t.starts_with("title="));
    value.split_whitespace().any(|t| t == "title-below")
        || matches!((object_at, title_at), (Some(o), Some(t)) if t > o)
}

/// A title or a caption as it is written: its part of `desk:captions`, and
/// its paragraphs.
struct CaptionPart {
    name: String,
    text: Vec<odf::Paragraph>,
}

/// About the height of a line of a caption, in points.
const CAPTION_LINE: f64 = 14.0;

fn lines_of(parts: &[CaptionPart]) -> usize {
    parts.iter().map(|part| part.text.len()).sum()
}

/// About the height of the lines of a caption with the space beside the
/// object, in points.
pub(super) fn room(lines: usize) -> f64 {
    if lines == 0 {
        0.0
    } else {
        lines as f64 * CAPTION_LINE + 4.0
    }
}

/// The look of the frame of a title or a caption: none.
fn frame_of_text() -> odf::GraphicProperties {
    odf::GraphicProperties {
        fill: Some("none".into()),
        stroke: Some("none".into()),
        padding: Some(odf::Length(0.0)),
        ..odf::GraphicProperties::default()
    }
}

impl Exporter<'_> {
    /// An object with a title or a caption that shows, each where
    /// LibreOffice shows it (W122). On a page it is as LibreOffice writes a
    /// caption: in a frame of text, with the paragraphs of its title before
    /// the object, as a character, and those of its caption after. On a slide,
    /// on a sheet and in a group (`member`), where a text holds no object, a
    /// group has the object with a text box for each. `desk:captions` says
    /// which part is which; the object keeps its place, size and rotation.
    pub(in crate::odt) fn captioned(
        &mut self,
        object: &Object,
        inner: odf::DrawObject,
        member: bool,
    ) -> odf::DrawObject {
        let Some(captions) = object.captions.as_deref() else {
            return inner;
        };
        let (above, below) = captions.shown();
        // A title or a caption turned off keeps its text, hidden at the
        // end (B-081).
        let hidden: Vec<(bool, &desk_model::Caption)> = [true, false]
            .into_iter()
            .map(|title| (title, captions.get(title)))
            .filter(|(_, c)| !c.shown && c.paragraphs.iter().any(|p| !p.is_empty()))
            .collect();
        if above.is_none() && below.is_empty() && hidden.is_empty() {
            return inner;
        }
        let mut track = crate::odt::tracked::Track::new(self.stories.document);
        let mut part = |name: &str, caption: &desk_model::Caption| CaptionPart {
            name: format!("{name}={}", caption.paragraphs.len()),
            text: self.stories.story(&caption.paragraphs, &mut track),
        };
        let above: Vec<CaptionPart> = above
            .map(|title| part("title", title))
            .into_iter()
            .collect();
        let below: Vec<CaptionPart> = below
            .into_iter()
            .map(|caption| {
                let title = std::ptr::eq(caption, &captions.title);
                part(if title { "title" } else { "caption" }, caption)
            })
            .collect();
        let mut hidden: Vec<CaptionPart> = hidden
            .into_iter()
            .map(|(title, caption)| part(if title { "title-off" } else { "caption-off" }, caption))
            .collect();
        for written in hidden.iter_mut().flat_map(|part| &mut part.text) {
            self.hide_text(written);
        }
        let names = |parts: &[CaptionPart]| -> Vec<String> {
            parts.iter().map(|part| part.name.clone()).collect()
        };
        let mut value = [
            names(&above),
            vec!["object".into()],
            names(&below),
            names(&hidden),
        ]
        .concat();
        // A title below that is turned off keeps its place.
        if captions.title_below && !captions.title.shown {
            value.push("title-below".into());
        }
        let has_pages =
            !self.stories.document.is_presentation() && self.stories.document.sheets().is_none();
        let in_text = inner.anchor.as_deref() == Some("as-char");
        let mut outer = if in_text || (has_pages && !member) {
            self.captioned_frame(object, inner, above, below, hidden)
        } else {
            self.captioned_group(object, inner, above, below, hidden)
        };
        outer.captions = Some(value.join(" "));
        outer
    }

    /// Hides a paragraph with a style of its own.
    fn hide_text(&mut self, written: &mut odf::Paragraph) {
        // An automatic style cannot be a parent: its own parent and
        // properties are taken, with the text hidden.
        let named = written.style.take();
        let own = named
            .as_deref()
            .and_then(|name| self.stories.automatic.get(odf::Family::Paragraph, name));
        let (parent, list, mut properties) = match own {
            Some(s) => (s.parent.clone(), s.list_style.clone(), s.properties.clone()),
            None => (named, None, odf::Properties::default()),
        };
        properties.text.hidden = true;
        let [prefix, _] = self.stories.prefixes;
        written.style = Some(self.style(prefix, odf::Family::Paragraph, parent, list, properties));
    }

    /// The object with its title and caption in the text of a frame, which
    /// stands where the object does, as it moves.
    fn captioned_frame(
        &mut self,
        object: &Object,
        mut inner: odf::DrawObject,
        above: Vec<CaptionPart>,
        below: Vec<CaptionPart>,
        hidden: Vec<CaptionPart>,
    ) -> odf::DrawObject {
        let anchor = inner.anchor.take();
        let anchor_page = inner.anchor_page.take();
        let z_index = inner.z_index.take();
        // The object keeps its place in its own attributes, which a
        // program that reads it as a character leaves aside; the frame
        // starts higher by about the title, which other programs show
        // above the object.
        let (x, y) = corner(object, &inner);
        let above_lines = lines_of(&above);
        let y = y.map(|y| odf::Length(y.0 - room(above_lines)));
        let width = inner.width;
        inner.anchor = Some("as-char".into());
        inner.style = inner.style.map(|name| self.in_a_line(name));
        let shown = above_lines + lines_of(&below);
        let mut paragraphs: Vec<odf::Paragraph> = above.into_iter().flat_map(|p| p.text).collect();
        let style = paragraphs.first().and_then(|p| p.style.clone());
        paragraphs.push(odf::Paragraph {
            style,
            spans: vec![odf::Span {
                field: Some(odf::Field::Object(Box::new(inner))),
                ..odf::Span::default()
            }],
            ..odf::Paragraph::default()
        });
        paragraphs.extend(below.into_iter().chain(hidden).flat_map(|p| p.text));
        let mut g = frame_of_text();
        let (wrap, through) = odf_wrap(object.wrap);
        g.wrap = Some(wrap.into());
        g.run_through = through.map(Into::into);
        g.margin = Some(odf_length(object.wrap_margin));
        if anchor.as_deref() == Some("as-char") {
            g.vertical_pos = Some("top".into());
            g.vertical_rel = Some("baseline".into());
        } else {
            let rel = if anchor.as_deref() == Some("page") {
                "page"
            } else {
                "paragraph"
            };
            g.horizontal_pos = Some("from-left".into());
            g.horizontal_rel = Some(rel.into());
            g.vertical_pos = Some("from-top".into());
            g.vertical_rel = Some(rel.into());
        }
        let parent = (!self.stories.document.is_presentation()).then(|| FRAME.to_owned());
        let mut outer = self.text_frame(paragraphs, g, parent);
        outer.anchor = anchor;
        outer.anchor_page = anchor_page;
        outer.z_index = z_index;
        outer.x = x;
        outer.y = y;
        outer.width = width;
        // As high as the object and a line of each paragraph at the least.
        let height = object.frame.height.to_pt() + room(shown);
        outer.height = Some(odf::Length(height));
        outer.grows = true;
        outer
    }

    /// The object and a text box for its title and its caption, in a group.
    fn captioned_group(
        &mut self,
        object: &Object,
        mut inner: odf::DrawObject,
        above: Vec<CaptionPart>,
        below: Vec<CaptionPart>,
        hidden: Vec<CaptionPart>,
    ) -> odf::DrawObject {
        let (x, y) = corner(object, &inner);
        let y = y.map_or(0.0, |y| y.0);
        let bottom = y + object.frame.height.to_pt();
        let width = Some(odf_length(object.frame.width));
        let mut boxed = |part: CaptionPart, y: f64| {
            let height = part.text.len() as f64 * CAPTION_LINE;
            let mut drawn = self.text_frame(part.text, frame_of_text(), None);
            drawn.anchor.clone_from(&inner.anchor);
            drawn.anchor_page = inner.anchor_page;
            (drawn.x, drawn.y) = (x, Some(odf::Length(y)));
            (drawn.width, drawn.height) = (width, Some(odf::Length(height)));
            (drawn, y + height)
        };
        let mut members = Vec::new();
        let top = y - room(lines_of(&above));
        members.extend(above.into_iter().map(|part| boxed(part, top).0));
        let at = members.len();
        let mut next = bottom;
        for part in below {
            let (drawn, end) = boxed(part, next);
            next = end;
            members.push(drawn);
        }
        for part in hidden {
            let (mut drawn, _) = boxed(part, bottom);
            drawn.hidden = true;
            members.push(drawn);
        }
        let mut outer = odf::DrawObject::new(odf::DrawKind::Group(Vec::new()));
        outer.anchor.clone_from(&inner.anchor);
        outer.anchor_page = inner.anchor_page;
        outer.z_index = inner.z_index.take();
        members.insert(at, inner);
        outer.kind = odf::DrawKind::Group(members);
        outer
    }

    /// A frame of text with a style of its own.
    fn text_frame(
        &mut self,
        paragraphs: Vec<odf::Paragraph>,
        graphic: odf::GraphicProperties,
        parent: Option<String>,
    ) -> odf::DrawObject {
        let properties = odf::Properties {
            graphic,
            ..Default::default()
        };
        let mut frame = odf::DrawObject::new(odf::DrawKind::TextBox {
            paragraphs,
            chain_next: None,
            thread: false,
        });
        frame.style = Some(self.style("gr", odf::Family::Graphic, parent, None, properties));
        frame
    }

    /// The style of an object, by its name, for the same object as a
    /// character of a frame: on the line, with no room around it, and over
    /// the frame.
    fn in_a_line(&mut self, name: String) -> String {
        let Some(own) = self.stories.automatic.get(odf::Family::Graphic, &name) else {
            return name;
        };
        let (parent, mut properties) = (own.parent.clone(), own.properties.clone());
        let g = &mut properties.graphic;
        g.margin = None;
        (g.horizontal_pos, g.horizontal_rel) = (None, None);
        g.vertical_pos = Some("top".into());
        g.vertical_rel = Some("baseline".into());
        g.run_through = Some("foreground".into());
        self.style("gr", odf::Family::Graphic, parent, None, properties)
    }
}
