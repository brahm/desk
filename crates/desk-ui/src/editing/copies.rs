// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Copying objects, as Pages does (OBJ-21, OBJ-22): Copy, Cut and Paste
//! of the selected objects, Duplicate, which puts a copy a little lower
//! and to the right, a drag with Alt that leaves a copy where it drops,
//! and selecting the floating objects, all of them or those a drag draws
//! a rectangle over. Other apps of Desk get the objects too, in the format
//! of the app, and paste them with the styles of their text (IOP-27,
//! IOP-28).

use std::cell::RefCell;
use std::cmp::Ordering;

use desk_layout::PlacedObject;
use desk_model::{Anchor, Edit, Length, ModelError, NodeId, Object, ObjectKind, Story};
use gtk::gdk;
use gtk::prelude::*;

use super::TextEditor;
use super::objects::{find, on_text};
use super::player::is_sound;
use crate::view::Marquee;

/// How far Duplicate puts the copy from the object, across and down, in
/// points.
pub(super) const COPY_OFFSET: f64 = 10.0;

/// How far that of a sound goes, which is a small round button: as far as
/// Pages 16.0 puts it (D-153).
const SOUND_OFFSET: f64 = 30.0;

/// The objects last copied in Desk, fixed on the page they were on, by
/// its index, while the clipboard still holds what Desk put there.
#[derive(Clone, Debug)]
pub(super) struct CopiedObjects {
    pub(super) page: usize,
    pub(super) objects: Vec<Object>,
    /// Those that moved with the text, as those of another app do in a
    /// document with body text.
    pub(super) moving: Vec<NodeId>,
    /// The objects in their texts, and in the texts of those, which
    /// their copies take copies of (W106).
    pub(super) nested: Vec<Object>,
    /// The document they are from, whose styles their text names.
    pub(super) document: desk_model::Document,
}

impl CopiedObjects {
    /// The objects of a document, those in the texts of others apart.
    fn of(page: usize, document: desk_model::Document) -> Self {
        let all: Vec<Object> = document.objects().iter().cloned().collect();
        let marked: std::collections::HashSet<NodeId> = desk_model::objects_in_texts(all.iter())
            .into_iter()
            .collect();
        let (nested, objects): (Vec<Object>, Vec<Object>) = all
            .into_iter()
            .partition(|o| o.anchor == Anchor::InText && marked.contains(&o.id));
        Self {
            page,
            moving: objects.iter().map(|o| o.id).collect(),
            objects,
            nested,
            document,
        }
    }

    /// The objects with those in their texts, to copy them together.
    fn with_nested(&self) -> Vec<Object> {
        self.objects.iter().chain(&self.nested).cloned().collect()
    }
}

/// A drag that draws a rectangle on a page and selects the objects it
/// touches (OBJ-21).
#[derive(Clone, Debug)]
pub(super) struct MarqueeDrag {
    page: usize,
    /// Where it started, in points on the page.
    start: (f32, f32),
    /// The objects selected before, which it adds to when Shift or Ctrl
    /// was held.
    before: Vec<NodeId>,
}

thread_local! {
    static COPIED_OBJECTS: RefCell<Option<CopiedObjects>> = const { RefCell::new(None) };
}

/// The table copied alone, with the document it is from, while the clipboard
/// of the app still holds it.
pub(super) fn copied_table(editor: &TextEditor) -> Option<(desk_model::Document, NodeId)> {
    if !editor.view.area().clipboard().is_local() {
        return None;
    }
    COPIED_OBJECTS.with(|c| match c.borrow().as_ref() {
        Some(copied) => match &copied.objects[..] {
            [table] if matches!(table.kind, ObjectKind::Table(_)) => {
                Some((copied.document.clone(), table.id))
            }
            _ => None,
        },
        None => None,
    })
}

/// Forgets the objects copied, as text was copied after them.
pub(super) fn forget_copied_objects() {
    COPIED_OBJECTS.with(|c| *c.borrow_mut() = None);
}

impl TextEditor {
    /// The selected objects as they stand on their page: an object that
    /// moves with a paragraph is fixed where it is, and one of a master
    /// stays on the master. The page is that of the first.
    fn selected_on_page(&self) -> Option<CopiedObjects> {
        let state = self.state.borrow();
        let mut page = None;
        let mut moving = Vec::new();
        let objects: Vec<Object> = state
            .objects
            .iter()
            .filter_map(|&id| find(&state.layout, id))
            .map(|(on, placed)| {
                page.get_or_insert(on);
                let object = &placed.object;
                match object.anchor {
                    Anchor::Paragraph(..) => {
                        moving.push(object.id);
                        let dx = Length::from_pt(f64::from(placed.x)) - object.frame.x;
                        let dy = Length::from_pt(f64::from(placed.y)) - object.frame.y;
                        let mut fixed = desk_model::translated(object, dx, dy);
                        fixed.anchor = state.editor.document().anchor_on(on);
                        fixed
                    }
                    anchor => {
                        if anchor == Anchor::InText {
                            moving.push(object.id);
                        }
                        object.clone()
                    }
                }
            })
            .collect();
        let document = state.editor.document();
        Some(CopiedObjects {
            page: page?,
            nested: document.objects_in_texts_of(&objects),
            objects,
            moving,
            document: document.clone(),
        })
    }

    /// Copies the selected objects for Paste, and gives other apps their
    /// text, or the picture when one picture is selected (OBJ-22).
    pub(super) fn copy_objects(&self) -> bool {
        let Some(copied) = self.selected_on_page() else {
            return false;
        };
        let text: Vec<String> = copied
            .objects
            .iter()
            .filter_map(Object::text_box)
            .map(|text| {
                text.paragraphs
                    .iter()
                    .map(|p| p.text())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .collect();
        let text = text.join("\n");
        let clipboard = self.view.area().clipboard();
        let picture = match &copied.objects[..] {
            [
                Object {
                    kind: ObjectKind::Image(picture),
                    ..
                },
            ] => crate::bullet_pictures::texture(picture),
            _ => None,
        };
        let mut content = vec![match picture {
            Some(texture) => gdk::ContentProvider::for_value(&texture.to_value()),
            None => gdk::ContentProvider::for_value(&text.to_value()),
        }];
        // For the other apps of Desk.
        if let Some(format) = crate::objects_format() {
            match (format.write)(&copied.document, &copied.with_nested()) {
                Ok(bytes) => content.push(gdk::ContentProvider::for_bytes(
                    format.media_type,
                    &gtk::glib::Bytes::from_owned(bytes),
                )),
                Err(error) => gtk::glib::g_warning!("desk", "cannot copy the objects: {error}"),
            }
        }
        if let Err(error) = clipboard.set_content(Some(&gdk::ContentProvider::new_union(&content)))
        {
            gtk::glib::g_warning!("desk", "cannot copy: {error}");
        }
        super::forget_copied_text();
        COPIED_OBJECTS.with(|c| *c.borrow_mut() = Some(copied));
        true
    }

    /// Copies the selected objects and deletes them (OBJ-22).
    pub(super) fn cut_objects(&self) -> bool {
        if !self.copy_objects() {
            return false;
        }
        self.delete_objects();
        true
    }

    /// Pastes the objects last copied in Desk, if the clipboard still
    /// holds them: on the page in sight, where they were on theirs, or a
    /// little lower and to the right when copies already stand there. One
    /// that was in the line of the text goes in at the cursor (OBJ-22). Tables
    /// `keep` their style, or take that of new tables (NEST-04).
    pub(super) fn paste_objects(&self, keep: bool) -> bool {
        let clipboard = self.view.area().clipboard();
        if !clipboard.is_local() {
            return self.paste_objects_of_other_apps(&clipboard, keep);
        }
        let Some(copied) = COPIED_OBJECTS.with(|c| c.borrow().clone()) else {
            return false;
        };
        self.paste_copied(&copied, keep);
        true
    }

    /// Whether the clipboard holds objects of Desk, or the picture of another
    /// program with no text.
    pub(super) fn objects_to_paste(&self) -> bool {
        let clipboard = self.view.area().clipboard();
        if clipboard.is_local() {
            return COPIED_OBJECTS.with(|c| c.borrow().is_some());
        }
        let formats = clipboard.formats();
        let types: Vec<_> = formats.mime_types();
        crate::objects_format().is_some_and(|f| formats.contain_mime_type(f.media_type))
            || (formats.contains_type(gdk::Texture::static_type())
                && super::clipboard::text_type(types.iter().map(|t| t.as_str())).is_none())
    }

    /// Pastes copied objects that go in a line of text, the picture, the
    /// shape and the equation, into the focused cell of the selected
    /// table, after its text (W106). False when the clipboard holds no
    /// such objects, and the cells take its text.
    pub(super) fn paste_objects_in_cell(&self) -> bool {
        let clipboard = self.view.area().clipboard();
        if clipboard.is_local() {
            let Some(copied) = COPIED_OBJECTS.with(|c| c.borrow().clone()) else {
                return false;
            };
            if !in_cell(&copied) {
                return false;
            }
            self.paste_in_cell(&copied);
            return true;
        }
        let Some(format) = crate::objects_format() else {
            return false;
        };
        if !clipboard.formats().contain_mime_type(format.media_type) {
            return false;
        }
        let weak = self.downgrade();
        gtk::glib::spawn_future_local(async move {
            let read = async {
                let bytes = super::clipboard_bytes(&clipboard, format.media_type).await?;
                (format.read)(&bytes)
            };
            let document = match read.await {
                Ok(document) => document,
                Err(error) => {
                    gtk::glib::g_warning!("desk", "cannot paste the objects: {error}");
                    return;
                }
            };
            let Some(this) = weak.upgrade() else { return };
            let copied = CopiedObjects::of(0, document);
            if in_cell(&copied) {
                this.paste_in_cell(&copied);
                return;
            }
            // The cells take the text, as before there were objects.
            if let Some(text) = super::clipboard_text(&clipboard).await {
                this.paste_in_cells(&text);
            }
        });
        true
    }

    /// Adds copies of objects to the focused cell of the selected table,
    /// after those it holds, and makes the frame of the table as big as
    /// the table with them (W106).
    fn paste_in_cell(&self, copied: &CopiedObjects) {
        let Some(cells) = self.selected_cells() else {
            return;
        };
        let objects = for_a_text(copied);
        let table = cells.id;
        let at = cells.focus;
        self.arrange_objects("Paste", |edit, _| {
            let objects = edit.adopt_object_styles(&copied.document, &objects)?;
            let marks: Vec<NodeId> = copied.objects.iter().map(|o| o.id).collect();
            let copies = edit.copy_marked_objects(&marks, &objects)?;
            for id in marks.iter().filter_map(|id| copies.get(id)) {
                edit.put_object_in_cell(*id, table, at)?;
            }
            let Some(mut object) = edit.document().objects().get(table).cloned() else {
                return Ok(None);
            };
            let ObjectKind::Table(cells) = &object.kind else {
                return Ok(None);
            };
            let (w, h) = crate::with_text_system(|system| {
                desk_layout::table_size(edit.document(), cells, system)
            });
            object.frame.width = Length::from_pt(f64::from(w));
            object.frame.height = Length::from_pt(f64::from(h));
            edit.replace_object(object)?;
            Ok(None)
        });
        self.show_cells();
        self.selection_changed();
    }

    /// Pastes the objects that another app of Desk put on the clipboard,
    /// when it holds some (IOP-27, IOP-28).
    fn paste_objects_of_other_apps(&self, clipboard: &gdk::Clipboard, keep: bool) -> bool {
        let Some(format) = crate::objects_format() else {
            return false;
        };
        if !clipboard.formats().contain_mime_type(format.media_type) {
            return false;
        }
        let weak = self.downgrade();
        let clipboard = clipboard.clone();
        gtk::glib::spawn_future_local(async move {
            let read = async {
                let bytes = super::clipboard_bytes(&clipboard, format.media_type).await?;
                (format.read)(&bytes)
            };
            let document = match read.await {
                Ok(document) => document,
                Err(error) => {
                    gtk::glib::g_warning!("desk", "cannot paste the objects: {error}");
                    return;
                }
            };
            let Some(this) = weak.upgrade() else { return };
            let page = this.view.current_page().unwrap_or(0);
            this.paste_copied(&CopiedObjects::of(page, document), keep);
        });
        true
    }

    /// Pastes copied objects: on the page in sight, where they were on
    /// theirs, or a little lower and to the right when copies already
    /// stand there. One that was in the line of the text goes in at the
    /// cursor (OBJ-22).
    pub(super) fn paste_copied(&self, copied: &CopiedObjects, keep: bool) {
        if !self.has_selected_objects()
            && matches!(self.story(), Some(Story::TextBox(_)))
            && copied.objects.iter().all(nests_in_text)
        {
            self.paste_in_story(copied);
            return;
        }
        // Without body text there is no cursor, and what is pasted goes on
        // the slide, the sheet or the page shown.
        let in_body =
            !self.is_page_layout() && !self.has_selected_objects() && self.story().is_none();
        let cursor = in_body
            .then(|| {
                let state = self.state.borrow();
                super::at_spot(state.editor.document(), state.selection.ordered().0).ok()
            })
            .flatten();
        let beside = self.copies_stay_beside();
        let selected = self.selected_objects();
        self.leave_story(None);
        let page = match cursor {
            Some(_) => self.caret_page(),
            None if let Some(id) = beside => self.page_with(id),
            None => self.view.current_page(),
        }
        .unwrap_or(copied.page);
        // Copies that move with the text go by the selected objects or in
        // the middle of what is in sight, as in Pages 16.0, and those that
        // stay on the page by where the objects are (D-171, D-206).
        let (page, dx, dy) = beside
            .is_none()
            .then(|| self.way_in_sight(copied, &selected))
            .flatten()
            .unwrap_or((page, Length::ZERO, Length::ZERO));
        let there: Vec<Object> = (copied.objects.iter())
            .map(|object| desk_model::translated(object, dx, dy))
            .collect();
        let offset = self.free_offset(&there, page);
        let mut objects: Vec<Object> = there
            .iter()
            .map(|object| {
                let mut placed = desk_model::translated(object, offset, offset);
                if let Anchor::Page(_) | Anchor::Sheet(_) | Anchor::InText = object.anchor {
                    placed.anchor = self.state.borrow().editor.document().anchor_on(page);
                }
                placed
            })
            .collect();
        objects.extend(copied.nested.iter().cloned());
        let in_text: Vec<bool> = copied
            .objects
            .iter()
            .map(|o| o.anchor == Anchor::InText)
            .collect();
        let selection = self.selection();
        let depth = self.state.borrow().editor.recorded();
        let result = self.state.borrow_mut().editor.edit("Paste", |edit| {
            let objects = edit.adopt_object_styles(&copied.document, &objects)?;
            let ids = match beside {
                Some(id) => edit.add_copies_beside(&objects, id)?,
                None => edit.add_copies(&objects)?,
            };
            let styles = edit.document().table_styles();
            if let Some(style) = styles.of_new_tables().map(|s| s.id)
                && !keep
            {
                edit.apply_table_style(&ids, style, true)?;
            }
            if let Some(at) = cursor {
                // Those from the text go back in it, one after another.
                for (&id, _) in ids.iter().zip(&in_text).filter(|(_, t)| **t).rev() {
                    edit.put_object_in_text(id, at)?;
                }
            }
            // The copies of those that moved with the text do too.
            let moving: Vec<NodeId> = (ids.iter().zip(&copied.objects))
                .filter(|(_, o)| copied.moving.contains(&o.id))
                .map(|(&id, _)| id)
                .collect();
            edit.untracked(|edit| super::placement::let_move(edit, &moving))?;
            Ok(ids)
        });
        match result {
            Ok(ids) if self.state.borrow().editor.recorded() > depth => {
                {
                    let mut state = self.state.borrow_mut();
                    state.record(selection, selection);
                    state.objects = ids;
                }
                self.after_change(selection);
            }
            Ok(_) => {}
            Err(error) => gtk::glib::g_warning!("desk", "cannot paste: {error}"),
        }
    }

    /// Where copied objects that all move with the text go: the page, and
    /// how far they are from their place on it, across and down. With
    /// objects selected they go beside those, and in the middle of what is
    /// in sight otherwise. None for others, and in a document with no body
    /// text.
    fn way_in_sight(
        &self,
        copied: &CopiedObjects,
        selected: &[NodeId],
    ) -> Option<(usize, Length, Length)> {
        let moves = |o: &Object| o.anchor != Anchor::InText && copied.moving.contains(&o.id);
        if self.is_page_layout() || !copied.objects.iter().all(moves) {
            return None;
        }
        if let Some(way) = self.way_beside(copied, selected) {
            return Some(way);
        }
        let page = self.view.current_page()?;
        let (left, top, right, bottom) = self.view.in_sight()?;
        let (width, height) = self.view.page_size(page)?;
        let around = desk_model::frame_of_group(&copied.objects)?;
        let way = |from: f64, to: f64, side: f64, at: Length, size: Length| {
            // What is in sight may go past the edges of the page.
            let middle = f64::midpoint(from.max(0.0), to.min(side));
            Length::from_pt(middle - at.to_pt() - size.to_pt() / 2.0)
        };
        Some((
            page,
            way(left, right, width, around.x, around.width),
            way(top, bottom, height, around.y, around.height),
        ))
    }

    /// The way of copies to 10 points across and down from the selected
    /// objects, on the first page in sight: no higher than what is in sight
    /// of it, and no lower than its foot (D-206).
    fn way_beside(
        &self,
        copied: &CopiedObjects,
        selected: &[NodeId],
    ) -> Option<(usize, Length, Length)> {
        let state = self.state.borrow();
        let places = selected.iter().filter_map(|&id| find(&state.layout, id));
        let (from, left, top) = places
            .map(|(page, placed)| (page, f64::from(placed.x), f64::from(placed.y)))
            .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.min(b.2)))?;
        let page = self.view.pages_in_sight().first().copied()?;
        let (_, sight_top, _, sight_bottom) = self.view.in_sight_of(page)?;
        let (_, foot) = self.view.page_size(page)?;
        let around = desk_model::frame_of_group(&copied.objects)?;
        let height = around.height.to_pt();
        let down = match page.cmp(&from) {
            Ordering::Equal => top + COPY_OFFSET,
            Ordering::Greater => 0.0,
            Ordering::Less => sight_bottom.min(foot) - height,
        };
        let down = down.max(sight_top).min(foot - height).max(0.0);
        Some((
            page,
            Length::from_pt(left + COPY_OFFSET) - around.x,
            Length::from_pt(down) - around.y,
        ))
    }

    /// An object selected inside a group, when its copies stay in the
    /// group: on a sheet and on a slide, as in Keynote 16.0. In a document
    /// of pages they go on the page (D-154).
    fn copies_stay_beside(&self) -> Option<NodeId> {
        if !self.is_spreadsheet() && !self.is_presentation() {
            return None;
        }
        let first = self.selected_objects().first().copied();
        first.filter(|&id| self.in_group(id))
    }

    /// The page an object is on.
    fn page_with(&self, id: NodeId) -> Option<usize> {
        find(&self.state.borrow().layout, id).map(|(page, _)| page)
    }

    /// The page the cursor is on.
    fn caret_page(&self) -> Option<usize> {
        let state = self.state.borrow();
        crate::text_nav::caret(&state.layout, state.selection.focus).map(|caret| caret.page)
    }

    /// How far to move copies so that they do not stand on objects just
    /// like them on a page: none, or steps of [`COPY_OFFSET`].
    fn free_offset(&self, objects: &[Object], page: usize) -> Length {
        let state = self.state.borrow();
        let Some(on_page) = state.layout.pages.get(page) else {
            return Length::ZERO;
        };
        let taken = |offset: Length| {
            let stands = |object: &Object| {
                let mut placed = on_page.objects.iter();
                placed.any(|placed| stands_at(placed, object, offset))
            };
            objects.iter().all(stands)
        };
        let step = Length::from_pt(COPY_OFFSET);
        let mut offset = Length::ZERO;
        for _ in 0..50 {
            if !taken(offset) {
                break;
            }
            offset = offset + step;
        }
        offset
    }

    /// Puts copies of the selected objects a little lower and to the
    /// right, in front of the others, and selects them (Edit ▸ Duplicate,
    /// OBJ-22). The copy of one in the line of the text stands after it.
    pub fn duplicate_objects(&self) {
        let inside = self.copies_stay_beside().is_some();
        self.arrange_objects("Duplicate", |edit, ids| {
            let sound = |id: &NodeId| edit.document().objects().get(*id).is_some_and(is_sound);
            let offset = Length::from_pt(if ids.iter().all(sound) {
                SOUND_OFFSET
            } else {
                COPY_OFFSET
            });
            duplicated(edit, ids, (offset, offset), inside)
        });
    }

    /// Leaves copies of the selected objects at a distance from them, as an
    /// arrow with Alt does (OBJ-22). Those in the line of the text stay, as
    /// an arrow does not move them.
    pub(super) fn nudge_copies(&self, dx: Length, dy: Length) {
        let floating = |edit: &Edit, id: &NodeId| {
            let object = edit.document().objects().get(*id);
            object.is_some_and(|o| o.anchor != Anchor::InText)
        };
        let inside = self.copies_stay_beside().is_some();
        self.arrange_objects("Nudge", |edit, ids| {
            let ids: Vec<NodeId> = (ids.iter().copied())
                .filter(|id| floating(edit, id))
                .collect();
            duplicated(edit, &ids, (dx, dy), inside)
        });
    }

    /// Pastes copied objects in the lines of the text of the text box or
    /// the shape being edited, one after another at the cursor or in
    /// place of the selection, as Pages 15.4 puts objects inside a box
    /// (W106).
    fn paste_in_story(&self, copied: &CopiedObjects) {
        let before = self.selection();
        let (start, end) = before.ordered();
        let objects = for_a_text(copied);
        let result = self.state.borrow_mut().editor.edit("Paste", |edit| {
            let from = super::at_spot(edit.document(), start)?;
            let to = super::at_spot(edit.document(), end)?;
            let mut at = if start == end {
                from
            } else {
                edit.delete(from, to)?
            };
            let objects = edit.adopt_object_styles(&copied.document, &objects)?;
            let marks: Vec<NodeId> = copied.objects.iter().map(|o| o.id).collect();
            let copies = edit.copy_marked_objects(&marks, &objects)?;
            for id in marks.iter().filter_map(|id| copies.get(id)) {
                edit.put_object_in_text(*id, at)?;
                at.offset += desk_model::FIELD_CHARACTER.len_utf8();
            }
            Ok(crate::text_nav::Spot::of(edit.document(), at))
        });
        self.finish_edit(before, result);
    }

    /// Adds copies of objects, as a drag with Alt leaves them, and
    /// selects them; the objects stay where they were (OBJ-22).
    pub(super) fn add_dragged_copies(&self, copies: Vec<Object>) {
        let copies: Vec<Object> = copies
            .into_iter()
            .filter(|o| o.anchor != Anchor::InText)
            .collect();
        if copies.is_empty() {
            return;
        }
        let moving = self.moving(&copies.iter().map(|o| o.id).collect::<Vec<_>>());
        let beside = self.copies_stay_beside();
        self.arrange_objects("Duplicate", |edit, _| {
            let ids = match beside {
                Some(id) => edit.add_copies_beside(&copies, id)?,
                None => edit.add_copies(&copies)?,
            };
            // Those left on another page take a paragraph there.
            let moving: Vec<NodeId> = (ids.iter().zip(&copies))
                .filter(|(_, o)| moving.iter().any(|m| m.id == o.id))
                .map(|(&id, _)| id)
                .collect();
            edit.untracked(|edit| super::placement::let_move(edit, &moving))?;
            Ok(Some(ids))
        });
    }

    /// Selects every floating object that a click can select, as Select
    /// All does when no text is being typed in (OBJ-21).
    pub(super) fn select_all_objects(&self) {
        // Where one page shows at a time, those on it alone.
        let shown = self
            .view
            .shows_alone()
            .then(|| self.view.current_page())
            .flatten();
        let ids: Vec<NodeId> = {
            let state = self.state.borrow();
            let selectable = state.selectable;
            state
                .editor
                .document()
                .objects()
                .iter()
                .filter(|o| o.anchor != Anchor::InText && selectable.allows(o))
                .filter(|o| {
                    shown.is_none_or(|page| {
                        super::objects::find(&state.layout, o.id).is_some_and(|(on, _)| on == page)
                    })
                })
                .map(|o| o.id)
                .collect()
        };
        self.leave_story(None);
        self.select_objects(ids);
    }

    /// Whether a press on nothing at a point of a page starts a drag that
    /// selects objects: anywhere off text in a page layout document, and
    /// in a word processing one only off the body, the headers, the
    /// footers and the notes (OBJ-21).
    pub(super) fn marquee_starts(&self, page: usize, x: f32, y: f32) -> bool {
        let layout = self.is_page_layout();
        let state = self.state.borrow();
        let Some(on) = state.layout.pages.get(page) else {
            return false;
        };
        if on_text(&state.layout, page, x, y) {
            return false;
        }
        if layout {
            return true;
        }
        let width = state.layout.setup.width.to_pt() as f32;
        let in_body =
            x >= on.margins.0 && x <= width - on.margins.1 && y >= on.body.0 && y <= on.body.1;
        let in_margin_text = on
            .margin_lines
            .iter()
            .chain(&on.note_lines)
            .any(|l| y >= l.top() && y <= l.bottom());
        !in_body && !in_margin_text
    }

    /// Starts a drag that selects objects, from a point of a page. It
    /// takes the press in a page layout document; in a word processing
    /// one the press still puts the cursor in the text, until the drag
    /// moves.
    pub(super) fn start_marquee(&self, page: usize, start: (f32, f32)) -> bool {
        let layout = self.is_page_layout();
        if layout {
            self.leave_story(None);
        }
        let before = self.selected_objects();
        self.state.borrow_mut().marquee = Some(MarqueeDrag {
            page,
            start,
            before,
        });
        layout
    }

    /// Follows the pointer in a drag that selects objects, to a point of
    /// the area, and selects those the rectangle touches. With `outward`,
    /// while Alt is held, the rectangle grows both ways from where the drag
    /// started (B-124 AC-15). Whether such a drag is going on.
    pub(super) fn drag_marquee(&self, x: f64, y: f64, outward: bool) -> bool {
        let Some(drag) = self.state.borrow().marquee.clone() else {
            return false;
        };
        let Some((px, py)) = self.view.from_area(drag.page, x, y) else {
            return true;
        };
        let to = (px as f32, py as f32);
        let from = if outward {
            (2.0 * drag.start.0 - to.0, 2.0 * drag.start.1 - to.1)
        } else {
            drag.start
        };
        let (x0, x1) = (from.0.min(to.0), from.0.max(to.0));
        let (y0, y1) = (from.1.min(to.1), from.1.max(to.1));
        let mut ids = drag.before.clone();
        {
            let state = self.state.borrow();
            if let Some(page) = state.layout.pages.get(drag.page) {
                ids.extend(
                    page.objects
                        .iter()
                        .filter(|o| {
                            o.object.anchor != Anchor::InText && state.selectable.allows(&o.object)
                        })
                        .filter(|o| {
                            let (bx0, by0, bx1, by1) = o.bounds();
                            bx0 <= x1 && bx1 >= x0 && by0 <= y1 && by1 >= y0
                        })
                        .map(|o| o.object.id),
                );
            }
        }
        if !ids.is_empty() {
            // The cursor that the press put in a text gives way.
            if self.story().is_some() {
                self.leave_story(None);
            }
            self.select_objects(ids);
        } else if self.has_selected_objects() {
            self.select_objects(Vec::new());
        }
        let point = |(x, y): (f32, f32)| (f64::from(x), f64::from(y));
        self.view.set_marquee(Some(Marquee {
            page: drag.page,
            from: point(from),
            to: point(to),
        }));
        true
    }

    /// Ends a drag that selects objects.
    pub(super) fn end_marquee(&self) {
        if self.state.borrow_mut().marquee.take().is_some() {
            self.view.set_marquee(None);
        }
    }
}

/// Copies objects at a distance from them, `inside` their group or on the
/// page.
fn duplicated(
    edit: &mut Edit,
    ids: &[NodeId],
    (dx, dy): (Length, Length),
    inside: bool,
) -> Result<Option<Vec<NodeId>>, ModelError> {
    let copies = if inside {
        edit.duplicate_in_group(ids, dx, dy)
    } else {
        edit.duplicate_objects(ids, dx, dy)
    };
    copies.map(Some)
}

/// Whether an object like `object` shows `offset` from it, on the page or
/// inside a group, whatever it moves with.
fn stands_at(placed: &PlacedObject, object: &Object, offset: Length) -> bool {
    let at = |shown: f32, own: Length| (f64::from(shown) - (own + offset).to_pt()).abs() < 0.01;
    let (shown, own) = (placed.object.frame, object.frame);
    placed.object.kind == object.kind
        && at(placed.x, own.x)
        && at(placed.y, own.y)
        && shown.width == own.width
        && shown.height == own.height
        || (placed.members().iter()).any(|member| stands_at(member, object, offset))
}

/// Whether copied objects go in a cell: some, and each one that goes in
/// a line of text (W106).
fn in_cell(copied: &CopiedObjects) -> bool {
    !copied.objects.is_empty() && copied.objects.iter().all(nests_in_text)
}

/// Copied objects, to put in a text. A locked one would not go there.
fn for_a_text(copied: &CopiedObjects) -> Vec<Object> {
    let placed = copied.objects.iter().map(|o| Object {
        anchor: Anchor::InText,
        locked: false,
        ..o.clone()
    });
    placed.chain(copied.nested.iter().cloned()).collect()
}

/// Whether an object goes in the lines of the text of a text box or a
/// shape when it is pasted there: a picture, a shape or an equation, as
/// Pages 15.4 nests them (W106).
fn nests_in_text(object: &Object) -> bool {
    matches!(
        object.kind,
        ObjectKind::Image(_) | ObjectKind::Shape(_) | ObjectKind::Equation(_)
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use desk_model::{
        Anchor, Document, Editor, Frame, Object, ObjectKind, Paragraph, Shape, Story, TextBox,
    };

    use gtk::prelude::AdjustmentExt;

    use super::{CopiedObjects, TextEditor};

    #[test]
    fn b124_ac35_copies_move_with_the_text_as_their_objects_do() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                desk_model::Document::new_word_processing(),
            );
            editor.insert_shape(super::super::object_inserts::NewShape::Rectangle);
            let anchor = || {
                let id = editor.selected_objects()[0];
                editor.document().objects().get(id).unwrap().anchor
            };
            let place = || editor.object_info().unwrap().frame;
            let shape = editor.selected_objects()[0];
            let own = place();
            let copied = editor.selected_on_page().unwrap();
            editor.duplicate_objects();
            assert!(matches!(anchor(), Anchor::Paragraph(..)));
            // Pasted, it goes beside the selected one (AC-46 of
            // docs/specs/B-124-arrange.md), and no higher than what is in
            // sight.
            let beside = |of: (f64, f64, f64, f64), across: f64, down: f64| {
                editor.paste_copied(&copied, true);
                let (dx, dy) = (place().0 - of.0, place().1 - of.1);
                assert!((dx - across).abs() < 0.01, "{dx}");
                assert!((dy - down).abs() < 0.01, "{dy}");
                editor.undo();
            };
            let selected = place();
            beside(selected, 10.0, 10.0);
            editor.select_objects(vec![shape]);
            let sight = editor.view.widget().vadjustment();
            let scroll = |to: f64| sight.configure(to, 0.0, 9_999.0, 1.0, 1.0, 300.0);
            scroll(0.0);
            let scale = editor.view.scale();
            scroll((own.1 + own.3 / 2.0) * scale);
            let top = editor.view.in_sight().unwrap().1;
            assert!(top > own.1 + 10.0);
            beside(own, 10.0, top - own.1);
            // On the page that starts to show, and never past its foot.
            let (_, foot) = editor.view.page_size(0).unwrap();
            editor.select_objects(vec![shape]);
            scroll((foot - 5.0) * scale);
            beside(own, 10.0, foot - own.3 - own.1);
            scroll(0.0);
            // With nothing selected it goes in the middle of what is in
            // sight, and the next one beside it.
            editor.select_objects(Vec::new());
            editor.paste_copied(&copied, true);
            assert!(matches!(anchor(), Anchor::Paragraph(..)));
            let there = place();
            let (left, top, right, bottom) = editor.view.in_sight().unwrap();
            let (width, height) = editor.view.page_size(0).unwrap();
            let middle = (
                f64::midpoint(left.max(0.0), right.min(width)),
                f64::midpoint(top.max(0.0), bottom.min(height)),
            );
            assert!((there.0 + own.2 / 2.0 - middle.0).abs() < 0.01, "{there:?}");
            assert!((there.1 + own.3 / 2.0 - middle.1).abs() < 0.01, "{there:?}");
            editor.paste_copied(&copied, true);
            let (dx, dy) = (place().0 - there.0, place().1 - there.1);
            assert!((dx - 10.0).abs() < 0.01 && (dy - 10.0).abs() < 0.01);
            // The copy of one that stays on the page stays there.
            editor.select_objects(vec![shape]);
            editor.set_move_with_text(false);
            let copied = editor.selected_on_page().unwrap();
            editor.duplicate_objects();
            assert_eq!(anchor(), Anchor::Page(0));
            let own = place();
            editor.paste_copied(&copied, true);
            assert_eq!(anchor(), Anchor::Page(0));
            let (dx, dy) = (place().0 - own.0, place().1 - own.1);
            assert!((dx - 10.0).abs() < 0.01 && (dy - 10.0).abs() < 0.01);
        });
    }

    #[test]
    fn w106_objects_pasted_in_a_text_box_go_in_its_lines() {
        crate::with_gtk(|| {
            let mut editor = Editor::new(Document::new_word_processing());
            let boxed = editor
                .edit("Box", |edit| {
                    let style = edit.document().styles().default_paragraph();
                    let paragraph = Paragraph::new(edit.new_id(), style);
                    let mut text_box = Object::new(
                        edit.new_id(),
                        ObjectKind::TextBox(TextBox::new(
                            Arc::from([paragraph]),
                            desk_model::Length::from_points(4),
                        )),
                        Frame::from_pt(100.0, 100.0, 200.0, 100.0),
                    );
                    text_box.anchor = Anchor::Page(0);
                    let id = text_box.id;
                    edit.add_object(text_box)?;
                    Ok(id)
                })
                .unwrap();
            let view = crate::view::DocumentView::new();
            let text = TextEditor::new(&view, editor.document().clone());
            text.enter_story(Story::TextBox(boxed), 0, None);
            let [square, other] = [9_998, 9_999].map(|id| {
                Object::new(
                    desk_model::NodeId::new(id).unwrap(),
                    ObjectKind::Shape(Shape::Rectangle),
                    Frame::from_pt(10.0, 10.0, 20.0, 20.0),
                )
            });
            let copied = CopiedObjects {
                page: 0,
                moving: Vec::new(),
                objects: vec![square, other],
                nested: Vec::new(),
                document: editor.document().clone(),
            };
            text.paste_copied(&copied, true);
            text.leave_story(None);
            let document = text.document();
            let marks = document.story_object_marks();
            assert_eq!(marks.len(), 2, "{marks:?}");
            for (id, (story, _)) in &marks {
                assert_eq!(*story, Story::TextBox(boxed));
                assert_eq!(document.objects().get(*id).unwrap().anchor, Anchor::InText);
            }
            // One after the other, at the cursor.
            let text = &document.story_paragraphs(Story::TextBox(boxed))[0];
            assert_eq!(text.text().chars().count(), 2);
        });
    }

    #[test]
    fn b124_media_ac23_ctrl_d_copies_an_object_that_moves_with_the_text() {
        crate::with_gtk(|| {
            let mut editor = Editor::new(Document::new_word_processing());
            let first = editor
                .edit("Movie", |edit| {
                    let at =
                        desk_model::Position::new(edit.document().body().get(0).unwrap().id(), 0);
                    let at = edit.insert_text(at, "aé")?;
                    let id = edit.new_id();
                    let kind = ObjectKind::Shape(Shape::Rectangle);
                    let object = Object::new(id, kind, Frame::from_pt(0.0, 0.0, 20.0, 20.0));
                    let before = desk_model::Position::new(at.paragraph, 1);
                    edit.insert_object_in_text(before, object)?;
                    Ok(id)
                })
                .unwrap();
            let view = crate::view::DocumentView::new();
            let text = TextEditor::new(&view, editor.document().clone());
            text.select_objects(vec![first]);
            text.duplicate_objects();
            let copy = text.selected_objects();
            assert!(copy.len() == 1 && copy != [first]);
            let marks = |text: &TextEditor| {
                let marks = desk_model::marks_in(
                    &text.document().body().iter().cloned().collect::<Vec<_>>(),
                );
                marks.iter().map(|(id, _)| *id).collect::<Vec<_>>()
            };
            assert_eq!(marks(&text), [first, copy[0]]);
            text.undo();
            assert_eq!(marks(&text), [first]);
            // An arrow with Alt moves nothing in the text, nor copies it.
            text.select_objects(vec![first]);
            text.nudge_copies(desk_model::Length::ZERO, desk_model::Length::ZERO);
            assert_eq!(marks(&text), [first]);
        });
    }

    #[test]
    fn w106_objects_pasted_with_a_cell_selected_go_in_the_cell() {
        crate::with_gtk(|| {
            let mut editor = Editor::new(Document::new_word_processing());
            let table = editor
                .edit("Table", |edit| {
                    let mut table = Object::new(
                        edit.new_id(),
                        ObjectKind::Table(Arc::new(desk_model::Table::new(2, 2))),
                        Frame::from_pt(100.0, 100.0, 144.0, 40.0),
                    );
                    table.anchor = Anchor::Page(0);
                    let id = table.id;
                    edit.add_object(table)?;
                    Ok(id)
                })
                .unwrap();
            let view = crate::view::DocumentView::new();
            let text = TextEditor::new(&view, editor.document().clone());
            {
                let mut state = text.state.borrow_mut();
                state.objects = vec![table];
                state.cells = Some(super::super::tables::CellSelection {
                    id: table,
                    anchor: (1, 1),
                    focus: (1, 1),
                });
            }
            let mut square = Object::new(
                desk_model::NodeId::new(9_999).unwrap(),
                ObjectKind::Shape(Shape::Rectangle),
                Frame::from_pt(10.0, 10.0, 30.0, 30.0),
            );
            // A locked one goes in too, and nothing stays on the page.
            square.locked = true;
            let copied = CopiedObjects {
                page: 0,
                moving: Vec::new(),
                objects: vec![square],
                nested: Vec::new(),
                document: editor.document().clone(),
            };
            assert!(super::in_cell(&copied));
            text.paste_in_cell(&copied);
            let document = text.document();
            let marks = document.cell_object_marks();
            assert_eq!(marks.len(), 1, "{marks:?}");
            let (id, (holder, at)) = marks.iter().next().unwrap();
            assert_eq!((*holder, *at), (table, (1, 1)));
            assert_eq!(document.objects().get(*id).unwrap().anchor, Anchor::InText);
            assert_eq!(document.objects().len(), 2);
            // The frame of the table grows to hold the square.
            let frame = document.objects().get(table).unwrap().frame;
            assert!(frame.height.to_pt() >= 20.0 + 30.0, "{frame:?}");
            // A table does not go in a cell.
            let mut other = copied.clone();
            other.objects[0].kind = ObjectKind::Table(Arc::new(desk_model::Table::new(1, 1)));
            assert!(!super::in_cell(&other));
            // Undone in one step.
            text.undo();
            assert!(text.document().cell_object_marks().is_empty());
        });
    }
}
