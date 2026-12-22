// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Page templates of page layout documents (W095, PXV-20).
//!
//! As in Pages 15.4, a page of a page layout document can come from a
//! page template: the objects of the template are copied onto it, each
//! remembering the object of the template it copies. Some of them are
//! placeholders, for text or for media, which take the content of the
//! page; a tag carries that content to the placeholder of the same tag
//! when the page takes another template, and Reapply Page Template puts
//! the objects of the template back, keeping the content of its
//! placeholders.

use std::sync::Arc;

use crate::document::Document;
use crate::error::ModelError;
use crate::id::NodeId;
use crate::object::{Anchor, Object, ObjectKind};
use crate::op::Op;
use crate::transaction::Edit;

/// A page template: a name, the objects of a page, and what fills its
/// pages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageTemplate {
    /// The name it goes by.
    pub name: Arc<str>,
    /// Its objects, from back to front, on page 0.
    pub objects: Vec<Object>,
    /// What fills the pages that have it, over the background of the
    /// document, as the Background of a template in Edit Page Templates
    /// of Pages 15.4 (B-091); none for that of the document.
    pub background: Option<crate::object::Fill>,
    /// The guides that its pages show (OBJ-28), on no page of their own.
    pub guides: Vec<crate::FixedGuide>,
}

/// What a placeholder holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlaceholderKind {
    /// Text: a text box or a shape with text.
    Text,
    /// A picture, a movie or a sound.
    Media,
}

/// That an object is a placeholder (W095): Define as Placeholder Text
/// or as Media Placeholder of Pages 15.4.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Placeholder {
    /// What it holds.
    pub kind: PlaceholderKind,
    /// Its tag, which carries its content to the placeholder of the same
    /// tag of another template.
    pub tag: Option<Arc<str>>,
    /// Whether its text was typed over, after which a click on it no
    /// longer selects all of it (INT-04); a page that takes its template
    /// again keeps the mark with the text.
    pub filled: bool,
}

/// The page templates of a document, and the template of each page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageTemplates {
    /// The templates, in the order of their list.
    pub templates: imbl::Vector<PageTemplate>,
    /// The name of the template of each page, by index; none for a page
    /// that has none. Pages after the end have none.
    pub pages: imbl::Vector<Option<Arc<str>>>,
}

impl PageTemplates {
    /// A template by name.
    pub fn get(&self, name: &str) -> Option<&PageTemplate> {
        self.templates.iter().find(|t| &*t.name == name)
    }

    /// The name of the template of a page.
    pub fn of_page(&self, page: u32) -> Option<&Arc<str>> {
        self.pages.get(page as usize)?.as_ref()
    }

    /// The template of each page, as long as the pages are.
    pub(crate) fn fitted(&self, count: u32) -> imbl::Vector<Option<Arc<str>>> {
        let mut pages = self.pages.clone();
        while pages.len() < count as usize {
            pages.push_back(None);
        }
        pages.truncate(count as usize);
        pages
    }
}

impl Document {
    /// The page templates and the template of each page (W095).
    pub fn page_templates(&self) -> &PageTemplates {
        &self.flow().page_templates
    }

    /// A copy of a page layout document whose pages are its page
    /// templates, for Edit Page Templates (B-078): page `i` holds the
    /// objects of template `i`, with their ids, and the objects of the
    /// pages are gone. [`Edit::put_page_templates_from_pages`] takes the
    /// templates back from it.
    pub fn page_templates_as_pages(&self) -> Result<Document, ModelError> {
        let mut editor = crate::Editor::new(self.clone());
        editor.edit("Edit Page Templates", |edit| {
            let old: Vec<Object> = edit
                .document()
                .objects()
                .iter()
                .filter(|o| matches!(o.anchor, Anchor::Page(_)))
                .cloned()
                .collect();
            // The objects of the masters show behind the templates, as
            // on the pages, locked: they are not the templates'.
            let masters: Vec<Object> = edit
                .document()
                .objects()
                .iter()
                .filter(|o| !matches!(o.anchor, Anchor::Page(_) | Anchor::InText) && !o.locked)
                .cloned()
                .collect();
            for mut object in masters {
                object.locked = true;
                edit.replace_object(object)?;
            }
            for object in &old {
                if let ObjectKind::TextBox(text) = &object.kind {
                    edit.unlink_text_box(object.id, text)?;
                }
                edit.remove_object(object.id)?;
            }
            // Their guides are those of the pages of the copy, and the
            // guides of the document are not theirs.
            let mut templates = edit.document().page_templates().clone();
            let mut guides = Vec::new();
            for (page, template) in (0..).zip(templates.templates.iter_mut()) {
                let of_template = std::mem::take(&mut template.guides);
                guides.extend(crate::guides::on_page(&of_template, page));
            }
            edit.set_guides(guides)?;
            let count = u32::try_from(templates.templates.len().max(1)).unwrap_or(1);
            let mut setup = *edit.document().page_setup();
            setup.layout_pages = Some(count);
            edit.set_page_setup(setup)?;
            let mut copies = Vec::new();
            for (page, template) in (0..count).zip(templates.templates.iter()) {
                for object in &template.objects {
                    let mut copy = object.clone();
                    copy.anchor = Anchor::Page(page);
                    copies.push(copy);
                }
            }
            for object in copies {
                let index = edit.document().objects().len();
                edit.apply(Op::InsertObject { index, object })?;
            }
            templates.pages = templates
                .templates
                .iter()
                .map(|t| Some(t.name.clone()))
                .collect();
            edit.set_page_templates(templates)
        })?;
        Ok(editor.document().clone())
    }

    /// The template of a page, when it has one that exists.
    pub fn page_template_of(&self, page: u32) -> Option<&PageTemplate> {
        let templates = self.page_templates();
        templates.get(templates.of_page(page)?)
    }

    /// Whether Reapply Page Template would change a page: an object of
    /// its template is gone from it, or is no longer as the template has
    /// it. The content of the placeholders is the page's.
    pub fn page_left_its_template(&self, page: u32) -> bool {
        let Some(template) = self.page_template_of(page) else {
            return false;
        };
        let on_page: Vec<&Object> = self
            .objects()
            .iter()
            .filter(|o| o.anchor == Anchor::Page(page) && o.template_object.is_some())
            .collect();
        on_page.len() != template.objects.len()
            || on_page.iter().zip(&template.objects).any(|(o, t)| {
                o.template_object != Some(t.id) || as_placed(o, t.id) != as_placed(t, t.id)
            })
    }
}

/// An object without what tells a copy from the object it copies: its
/// identifiers, its anchor, what the document keeps about it, and the
/// content of a placeholder.
fn as_placed(object: &Object, id: NodeId) -> Object {
    // A page whose template has a table or a gallery always offers
    // Reapply, as their cells and pictures keep their identifiers here.
    // shortcut: compares no cells, compare them once templates have tables.
    let mut placed = object.map_paragraphs(&|p| {
        crate::Paragraph::from_runs(id, p.style(), p.attrs().clone(), p.runs().cloned())
            .unwrap_or_else(|_| p.clone())
    });
    placed.untrack();
    placed.id = id;
    placed.anchor = Anchor::Page(0);
    placed.origin = None;
    placed.comments = crate::CommentIds::none();
    placed.template_object = None;
    match &mut placed.kind {
        ObjectKind::Shape(crate::Shape::Connection(line)) => {
            line.start = None;
            line.end = None;
        }
        ObjectKind::TextBox(text) => text.next = None,
        ObjectKind::Group(members) => {
            *members = members.iter().map(|m| as_placed(m, id)).collect();
        }
        _ => {}
    }
    match placed.placeholder.as_mut().map(|p| {
        p.filled = false;
        p.kind
    }) {
        Some(PlaceholderKind::Text) => {
            if let Some(text) = placed.text_box_mut() {
                text.paragraphs = Arc::from([]);
            }
        }
        Some(PlaceholderKind::Media) => {
            placed.kind = ObjectKind::Shape(crate::Shape::Rectangle);
            placed.contour = None;
            placed.contour_parts = Default::default();
        }
        None => {}
    }
    placed
}

/// The content that a placeholder holds, to carry to another one.
#[derive(Clone)]
enum Content {
    /// The paragraphs, and whether they were typed over.
    Text(Arc<[crate::Paragraph]>, bool),
    Media(ObjectKind),
}

fn content(object: &Object) -> Option<Content> {
    let placeholder = object.placeholder.as_ref()?;
    match placeholder.kind {
        PlaceholderKind::Text => object
            .text_box()
            .map(|t| Content::Text(t.paragraphs.clone(), placeholder.filled)),
        PlaceholderKind::Media => match &object.kind {
            ObjectKind::Image(_) | ObjectKind::Media(_) => {
                Some(Content::Media(object.kind.clone()))
            }
            _ => None,
        },
    }
}

fn fill(object: &mut Object, content: Content) {
    match content {
        Content::Text(paragraphs, filled) => {
            if let Some(text) = object.text_box_mut() {
                text.paragraphs = paragraphs;
            }
            if let Some(placeholder) = object.placeholder.as_mut() {
                placeholder.filled |= filled;
            }
        }
        Content::Media(kind) => {
            if matches!(object.kind, ObjectKind::Image(_) | ObjectKind::Media(_)) {
                object.kind = kind;
            }
        }
    }
}

/// The text of an object as it shows with its tracked changes accepted,
/// and out of them, as a template holds no changes: the text deleted
/// goes, and the rest stays as it is; paragraphs stay apart.
fn shown_text(document: &Document, object: &mut Object) -> Result<(), ModelError> {
    let deleted = |id: Option<NodeId>| {
        id.and_then(|id| document.changes().get(id))
            .is_some_and(|c| c.kind == crate::ChangeKind::Deletion)
    };
    if let Some(text) = object.text_box_mut() {
        let paragraphs = text
            .paragraphs
            .iter()
            .map(|p| {
                let mut attrs = p.attrs().clone();
                attrs.break_change = None;
                attrs.break_former = None;
                attrs.format_change = None;
                attrs.formatted = None;
                let runs = p
                    .runs()
                    .filter(|r| !deleted(r.attrs.change.flatten()))
                    .map(|r| {
                        let mut run = r.clone();
                        run.attrs.change = None;
                        run.attrs.formatted = None;
                        run.attrs.former = None;
                        run
                    });
                crate::Paragraph::from_runs(p.id(), p.style(), attrs, runs)
            })
            .collect::<Result<Vec<_>, _>>()?;
        text.paragraphs = paragraphs.into();
    }
    if let ObjectKind::Group(members) = &object.kind {
        let mut members = members.to_vec();
        for member in &mut members {
            shown_text(document, member)?;
        }
        object.kind = ObjectKind::Group(members.into());
    }
    Ok(())
}

impl Edit {
    /// Sets the page templates and the template of each page.
    pub fn set_page_templates(&mut self, templates: PageTemplates) -> Result<(), ModelError> {
        if *self.document().page_templates() == templates {
            return Ok(());
        }
        self.apply(Op::SetPageTemplates { templates })
    }

    /// Changes the template of each page with `f`, as long as the pages.
    pub(crate) fn change_page_template_pages(
        &mut self,
        f: impl FnOnce(&mut imbl::Vector<Option<Arc<str>>>),
    ) -> Result<(), ModelError> {
        let mut templates = self.document().page_templates().clone();
        if templates.templates.is_empty() && templates.pages.iter().all(Option::is_none) {
            return Ok(());
        }
        let count = self.document().page_setup().layout_pages.unwrap_or(0);
        let mut pages = templates.fitted(count);
        f(&mut pages);
        templates.pages = pages;
        self.set_page_templates(templates)
    }

    /// Adds a page template, or replaces the one of the same name, made
    /// of copies of the objects of a page: Create Page Template From This
    /// Page (W095). The objects of the page stay as they are.
    pub fn add_page_template_from_page(&mut self, page: u32, name: &str) -> Result<(), ModelError> {
        let sources: Vec<Object> = self
            .document()
            .objects()
            .iter()
            .filter(|o| o.anchor == Anchor::Page(page))
            .cloned()
            .collect();
        self.add_page_template_from_objects(name, &sources)
    }

    /// Adds a page template, or replaces the one of the name, made of
    /// copies of objects; one that copies an object of the template it
    /// replaces keeps its id.
    fn add_page_template_from_objects(
        &mut self,
        name: &str,
        sources: &[Object],
    ) -> Result<(), ModelError> {
        // The objects that copy those of the template being replaced keep
        // their ids, so that its pages keep the content of their
        // placeholders when it is applied again.
        let old: Vec<NodeId> = self
            .document()
            .page_templates()
            .get(name)
            .map(|t| t.objects.iter().map(|o| o.id).collect())
            .unwrap_or_default();
        let mut objects = Vec::with_capacity(sources.len());
        for source in sources {
            // New ids for it, its paragraphs and the objects of a group,
            // out of its comments and tracked changes.
            let mut object = self.renumbered_object(source)?;
            shown_text(self.document(), &mut object)?;
            if let Some(id) = source.template_object.filter(|id| old.contains(id))
                && !objects.iter().any(|o: &Object| o.id == id)
            {
                object.id = id;
            }
            object.anchor = Anchor::Page(0);
            object.template_object = None;
            // Its text is the prompt of the template's placeholder.
            if let Some(placeholder) = object.placeholder.as_mut() {
                placeholder.filled = false;
            }
            objects.push(object);
        }
        // Connectors join the copies of the shapes they joined.
        let copy = |id: Option<NodeId>| {
            let at = sources.iter().position(|o| Some(o.id) == id)?;
            Some(objects[at].id)
        };
        let joined: Vec<Option<(Option<NodeId>, Option<NodeId>)>> = sources
            .iter()
            .map(|o| match &o.kind {
                ObjectKind::Shape(crate::Shape::Connection(line)) => {
                    Some((copy(line.start), copy(line.end)))
                }
                _ => None,
            })
            .collect();
        for (object, joined) in objects.iter_mut().zip(joined) {
            if let (Some((start, end)), ObjectKind::Shape(crate::Shape::Connection(line))) =
                (joined, &mut object.kind)
            {
                line.start = start;
                line.end = end;
            }
        }
        // A template made again keeps its background and its guides.
        let (background, guides) = self
            .document()
            .page_templates()
            .get(name)
            .map(|t| (t.background.clone(), t.guides.clone()))
            .unwrap_or_default();
        self.put_page_template(PageTemplate {
            name: name.into(),
            objects,
            background,
            guides,
        })
    }

    /// Adds a page template, or replaces the one of the same name.
    pub fn put_page_template(&mut self, template: PageTemplate) -> Result<(), ModelError> {
        let mut templates = self.document().page_templates().clone();
        match templates
            .templates
            .iter_mut()
            .find(|t| t.name == template.name)
        {
            Some(old) => *old = template,
            None => templates.templates.push_back(template),
        }
        self.set_page_templates(templates)
    }

    /// Sets what fills the pages of a template (B-091); none leaves them
    /// the background of the document.
    pub fn set_page_template_background(
        &mut self,
        name: &str,
        background: Option<crate::object::Fill>,
    ) -> Result<(), ModelError> {
        let mut templates = self.document().page_templates().clone();
        let Some(template) = templates.templates.iter_mut().find(|t| &*t.name == name) else {
            return Ok(());
        };
        if template.background == background {
            return Ok(());
        }
        template.background = background;
        self.set_page_templates(templates)
    }

    /// Sets the guides that the pages of a template show (OBJ-28).
    fn set_page_template_guides(
        &mut self,
        name: &str,
        guides: Vec<crate::FixedGuide>,
    ) -> Result<(), ModelError> {
        let mut templates = self.document().page_templates().clone();
        match templates.templates.iter_mut().find(|t| &*t.name == name) {
            Some(template) if template.guides != guides => template.guides = guides,
            _ => return Ok(()),
        }
        self.set_page_templates(templates)
    }

    /// Takes a page template away; its pages keep their objects, which
    /// copy no object of a template any more but stay placeholders, and
    /// have no template.
    pub fn remove_page_template(&mut self, name: &str) -> Result<(), ModelError> {
        let mut templates = self.document().page_templates().clone();
        let Some(removed) = templates.get(name).cloned() else {
            return Ok(());
        };
        templates.templates.retain(|t| &*t.name != name);
        for page in templates.pages.iter_mut() {
            if page.as_deref() == Some(name) {
                *page = None;
            }
        }
        // Its copies become plain objects of their pages.
        let ids: Vec<NodeId> = removed.objects.iter().map(|o| o.id).collect();
        let copies: Vec<Object> = self
            .document()
            .objects()
            .iter()
            .filter(|o| o.template_object.is_some_and(|t| ids.contains(&t)))
            .cloned()
            .collect();
        for mut object in copies {
            object.template_object = None;
            self.replace_object(object)?;
        }
        self.set_page_templates(templates)
    }

    /// Adds a page from a template after page `after` of a page layout
    /// document: Add Page of Pages 15.4 (W095). Gives back its index.
    /// Does nothing, giving back `after`, without the template or outside
    /// a page layout document.
    pub fn add_page_from_template(&mut self, after: u32, name: &str) -> Result<u32, ModelError> {
        let Some(count) = self.document().page_setup().layout_pages else {
            return Ok(after);
        };
        if self.document().page_templates().get(name).is_none() {
            return Ok(after);
        }
        let after = after.min(count.saturating_sub(1));
        self.add_layout_page(after)?;
        // The page added: the first of a document that had none.
        let page = if count == 0 { 0 } else { after + 1 };
        self.apply_page_template(page, name)?;
        Ok(page)
    }

    /// Gives a page a template: the objects that came from a template go,
    /// the objects of the new one are copied onto it, and its
    /// placeholders take the content of the old ones, by tag, or by the
    /// object they copy when the template is the same. Applying the
    /// template of the page again is Reapply Page Template.
    pub fn apply_page_template(&mut self, page: u32, name: &str) -> Result<(), ModelError> {
        let count = self.document().page_setup().layout_pages.unwrap_or(0);
        if page >= count {
            return Ok(());
        }
        let Some(template) = self.document().page_templates().get(name).cloned() else {
            return Ok(());
        };
        let same = self.document().page_templates().of_page(page).map(|n| &**n) == Some(name);
        let old: Vec<Object> = self
            .document()
            .objects()
            .iter()
            .filter(|o| o.anchor == Anchor::Page(page) && o.template_object.is_some())
            .cloned()
            .collect();
        // The content of the old placeholders, by the object they copy
        // and by tag.
        let by_object: Vec<(NodeId, Content)> = old
            .iter()
            .filter_map(|o| Some((o.template_object?, content(o)?)))
            .collect();
        let by_tag: Vec<(Arc<str>, Content)> = old
            .iter()
            .filter_map(|o| Some((o.placeholder.as_ref()?.tag.clone()?, content(o)?)))
            .collect();
        // Locked ones too: they are the template's.
        for object in &old {
            if let ObjectKind::TextBox(text) = &object.kind {
                self.unlink_text_box(object.id, text)?;
            }
            self.remove_object(object.id)?;
        }
        let copies: Vec<Object> = template
            .objects
            .iter()
            .map(|t| {
                let mut copy = t.clone();
                copy.anchor = Anchor::Page(page);
                copy.template_object = Some(t.id);
                let carried = same
                    .then(|| by_object.iter().find(|(id, _)| *id == t.id))
                    .flatten()
                    .map(|(_, c)| c.clone())
                    .or_else(|| {
                        let tag = t.placeholder.as_ref()?.tag.as_ref()?;
                        by_tag
                            .iter()
                            .find(|(n, _)| n == tag)
                            .map(|(_, c)| c.clone())
                    });
                if let Some(carried) = carried {
                    fill(&mut copy, carried);
                }
                copy
            })
            .collect();
        self.add_copies_of_template(&copies)?;
        let name: Arc<str> = template.name.clone();
        let mut templates = self.document().page_templates().clone();
        let mut pages = templates.fitted(count);
        if let Some(slot) = pages.get_mut(page as usize) {
            *slot = Some(name);
        }
        templates.pages = pages;
        self.set_page_templates(templates)
    }

    /// Takes back the page templates from the pages of a copy made by
    /// [`Document::page_templates_as_pages`] and edited, as Done of Edit
    /// Page Templates (B-078): each template that changed is made again
    /// from the first page of the copy that has it, and applied again to
    /// the pages that have it, which keep the content of their
    /// placeholders. The styles of the copy come too; a template whose
    /// page is gone stays as it was.
    pub fn put_page_templates_from_pages(&mut self, pages: &Document) -> Result<(), ModelError> {
        // The ids handed out in the copy, and the styles made or changed
        // there, which its objects may use.
        self.follow_ids(pages);
        for style in pages.styles().iter() {
            if self.document().styles().get(style.id()) != Some(style) {
                self.apply(Op::PutStyle {
                    style: style.clone(),
                })?;
            }
        }
        if self.document().object_styles() != pages.object_styles() {
            self.set_object_styles(pages.object_styles().clone())?;
        }
        let templates = self.document().page_templates().clone();
        let mut changed: Vec<Arc<str>> = Vec::new();
        for template in templates.templates.iter() {
            // The page of the template, by its name: pages of the copy
            // may have been added, moved or taken away.
            let count = pages.page_setup().layout_pages.unwrap_or(0);
            let Some(page) =
                (0..count).find(|&p| pages.page_templates().of_page(p) == Some(&template.name))
            else {
                continue;
            };
            let mut sources = Vec::new();
            for object in pages
                .objects()
                .iter()
                .filter(|o| o.anchor == Anchor::Page(page))
            {
                // Its text as it shows, out of the changes tracked in
                // the copy.
                let mut object = object.clone();
                shown_text(pages, &mut object)?;
                sources.push(object);
            }
            let unchanged = sources.len() == template.objects.len()
                && sources.iter().zip(&template.objects).all(|(s, t)| {
                    let mut s = s.clone();
                    s.anchor = Anchor::Page(0);
                    s.template_object = None;
                    if let Some(p) = s.placeholder.as_mut() {
                        p.filled = false;
                    }
                    s == *t
                });
            if unchanged {
                continue;
            }
            // Each object of the copy is its object of the template.
            let sources: Vec<Object> = sources
                .into_iter()
                .map(|mut o| {
                    o.template_object = Some(o.id);
                    o
                })
                .collect();
            self.add_page_template_from_objects(&template.name, &sources)?;
            changed.push(template.name.clone());
        }
        let count = self.document().page_setup().layout_pages.unwrap_or(0);
        for page in 0..count {
            let name = self.document().page_templates().of_page(page).cloned();
            if let Some(name) = name.filter(|n| changed.contains(n)) {
                self.apply_page_template(page, &name)?;
            }
        }
        // The backgrounds the templates were given in the copy (B-091),
        // and the guides on their pages, of those whose page is still
        // there.
        let count = pages.page_setup().layout_pages.unwrap_or(0);
        for template in templates.templates.iter() {
            let page =
                (0..count).find(|&p| pages.page_templates().of_page(p) == Some(&template.name));
            if let Some((page, edited)) = page.zip(pages.page_templates().get(&template.name)) {
                self.set_page_template_background(&template.name, edited.background.clone())?;
                let guides = pages.guides_on(page);
                let guides = guides.map(|g| crate::FixedGuide { page: None, ..g });
                self.set_page_template_guides(&template.name, guides.collect())?;
            }
        }
        Ok(())
    }

    /// Makes objects placeholders, or plain objects again (W095).
    pub fn set_placeholders(
        &mut self,
        ids: &[NodeId],
        placeholder: Option<Placeholder>,
    ) -> Result<(), ModelError> {
        for &id in ids {
            let mut object = self.object(id)?.clone();
            if object.placeholder != placeholder {
                object.placeholder.clone_from(&placeholder);
                self.replace_object(object)?;
            }
        }
        Ok(())
    }
}
