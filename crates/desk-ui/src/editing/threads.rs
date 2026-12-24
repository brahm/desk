// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The threads of linked text boxes, as Pages shows them (PXV-13,
//! docs/specs/B-124-threads.md).
//!
//! A selected text box in no thread has an empty circle above the middle
//! of its top edge, and a click on it puts the box in a thread. A box in a
//! thread has its place in it at its top left corner, in the color of the
//! thread, with an arrow while it is selected. A click on that opens the
//! menu of the thread. A mark on the bottom edge tells the text that does
//! not fit.

use desk_layout::{DocumentLayout, PlacedObject};
use desk_model::{Document, Edit, ModelError, NodeId, Object, ObjectKind, Paragraph, Rgba};
use gtk::gio;
use gtk::prelude::*;

use super::TextEditor;
use super::handles::Handle;
use super::object_drags::DragKind;
use super::objects::REACH;
use crate::commands;
use crate::i18n::tr;
use crate::view::{ClippedMark, ThreadMark};

/// How far above the top edge of a box its empty circle is, in points, so
/// that it leaves the handle of the edge free.
const ABOVE: f32 = 16.0;

/// The colors of the threads, by their number, again from the first after
/// the last. The first is the green of Pages.
const COLORS: [Rgba; 8] = [
    Rgba::rgb(0x26, 0xa2, 0x69),
    Rgba::rgb(0x1c, 0x71, 0xd8),
    Rgba::rgb(0xe0, 0x1b, 0x24),
    Rgba::rgb(0xe6, 0x61, 0x00),
    Rgba::rgb(0x91, 0x41, 0xac),
    Rgba::rgb(0xc6, 0x46, 0x00),
    Rgba::rgb(0x2e, 0xc2, 0x7e),
    Rgba::rgb(0x86, 0x5e, 0x3c),
];

/// The color of the thread at a place among those of the document.
pub(super) fn thread_color(index: usize) -> Rgba {
    COLORS[index % COLORS.len()]
}

/// The marks of the threads while `selected` is the one text box
/// selected, with the box each is on. Only a word processing document
/// starts a thread (AC-9).
pub(super) fn thread_marks(
    document: &Document,
    layout: &DocumentLayout,
    selected: NodeId,
) -> Vec<(NodeId, ThreadMark)> {
    if !matches!(
        document.objects().get(selected).map(|o| &o.kind),
        Some(ObjectKind::TextBox(_))
    ) {
        return Vec::new();
    }
    let threads = document.text_box_threads();
    let own = threads.iter().position(|t| t.contains(&selected));
    let words = !document.is_presentation() && !document.is_spreadsheet();
    let mut marks = Vec::new();
    for (page, page_layout) in layout.pages.iter().enumerate() {
        for placed in &page_layout.objects {
            let id = placed.object.id;
            if !matches!(placed.object.kind, ObjectKind::TextBox(_)) {
                continue;
            }
            let at = |x: f32, y: f32| {
                let (x, y) = placed.to_page(x, y);
                (f64::from(x), f64::from(y))
            };
            let place = threads
                .iter()
                .enumerate()
                .find_map(|(i, t)| Some((i, t.iter().position(|&b| b == id)?)));
            let mark = match place {
                Some((thread, n)) => ThreadMark {
                    page,
                    at: at(0.0, 0.0),
                    number: Some(n + 1),
                    selected: id == selected,
                    outline: (own == Some(thread) && id != selected).then(|| {
                        let (w, h) = (placed.width, placed.height);
                        [at(0.0, 0.0), at(w, 0.0), at(w, h), at(0.0, h)]
                    }),
                    color: thread_color(thread),
                },
                // A box in no thread shows its circle while it is selected.
                None if words && !placed.object.locked && id == selected => ThreadMark {
                    page,
                    at: at(placed.width / 2.0, -ABOVE),
                    number: None,
                    selected: true,
                    outline: None,
                    color: Rgba::rgb(0x35, 0x84, 0xe4),
                },
                None => continue,
            };
            marks.push((id, mark));
        }
    }
    marks
}

/// The marks of the text that does not fit in the objects, whatever is
/// selected (OBJ-12, PXV-13).
pub(super) fn clipped_marks(layout: &DocumentLayout, selected: &[NodeId]) -> Vec<ClippedMark> {
    fn add(marks: &mut Vec<ClippedMark>, page: usize, placed: &PlacedObject, selected: &[NodeId]) {
        if placed.clips_text() {
            let (x, y) = placed.to_page(placed.width / 2.0, placed.height);
            marks.push(ClippedMark {
                page,
                at: (f64::from(x), f64::from(y)),
                below: selected.contains(&placed.object.id),
            });
        }
        for child in placed.members() {
            add(marks, page, &child, selected);
        }
    }
    let mut marks = Vec::new();
    for (page, page_layout) in layout.pages.iter().enumerate() {
        for placed in &page_layout.objects {
            add(&mut marks, page, placed, selected);
        }
    }
    marks
}

/// Whether a text box has only the word that a new one is made with, or
/// nothing.
fn is_new(object: &Object) -> bool {
    // shortcut: takes that word when someone typed it too, until the model tells a word of its own from a typed one (B-275)
    object.text_box().is_some_and(
        |text| matches!(&text.paragraphs[..], [only] if only.is_empty() || only.text() == tr("Text")),
    )
}

/// Puts a text box at the end of another thread. A new box still has the
/// word it was made with, which does not go in the thread (PS-3249).
fn join(edit: &mut Edit, id: NodeId, thread: NodeId) -> Result<(), ModelError> {
    let document = edit.document();
    if document.text_box_head(id) == document.text_box_head(thread) {
        return Ok(());
    }
    let new = document.objects().get(id).filter(|object| is_new(object));
    if let Some(mut object) = new.cloned()
        && let Some(text) = object.text_box_mut()
    {
        let empty = Paragraph::new(edit.new_id(), text.paragraphs[0].style());
        text.paragraphs = [empty].into();
        edit.replace_object(object)?;
    }
    edit.move_to_text_box_thread(id, thread)
}

/// The places of the selected text box: the first box of its thread, its
/// place in it, from 1, and how many boxes the thread has.
pub struct ThreadPlace {
    /// The first box of the thread.
    pub head: NodeId,
    /// The place of the box, from 1.
    pub place: usize,
    /// The boxes of the thread.
    pub boxes: usize,
}

impl TextEditor {
    /// The one text box selected, if only one is.
    fn selected_text_box(&self) -> Option<NodeId> {
        let state = self.state.borrow();
        if state.object_drag.is_some() {
            return None;
        }
        match state.objects[..] {
            [id] => Some(id),
            _ => None,
        }
    }

    /// The one text box selected, when it is not locked: a locked one
    /// stays in its thread.
    fn unlocked_text_box(&self) -> Option<NodeId> {
        let selected = self.selected_text_box()?;
        let state = self.state.borrow();
        let object = state.editor.document().objects().get(selected)?;
        (!object.locked).then_some(selected)
    }

    /// Where the selected text box is in its thread, if it is in one.
    pub fn thread_place(&self) -> Option<ThreadPlace> {
        let selected = self.selected_text_box()?;
        let state = self.state.borrow();
        let threads = state.editor.document().text_box_threads();
        threads.iter().find_map(|t| {
            Some(ThreadPlace {
                head: t[0],
                place: t.iter().position(|&b| b == selected)? + 1,
                boxes: t.len(),
            })
        })
    }

    /// Shows the marks of the threads around the selected text box, and
    /// of the text that does not fit.
    pub(super) fn show_threads(&self) {
        let selected = self.selected_text_box();
        let state = self.state.borrow();
        let document = state.editor.document();
        let marks = selected.map_or(Vec::new(), |selected| {
            thread_marks(document, &state.layout, selected)
                .into_iter()
                .map(|(_, mark)| mark)
                .collect()
        });
        let clipped = match state.object_drag {
            Some(_) => Vec::new(),
            None => clipped_marks(&state.layout, &state.objects),
        };
        drop(state);
        self.view.set_thread_marks(marks, clipped);
    }

    /// Answers a press on the mark of a thread. The empty circle puts its
    /// box in a thread. The number of the selected box opens its menu when
    /// the button is let go, as a drag from it resizes the box by the
    /// corner under it, or moves the box. Whether nothing else takes the
    /// press.
    pub(super) fn press_thread(&self, x: f64, y: f64) -> bool {
        let Some(selected) = self.selected_text_box() else {
            return false;
        };
        let hit = {
            let state = self.state.borrow();
            thread_marks(state.editor.document(), &state.layout, selected)
                .into_iter()
                .rev()
                .find(|(_, mark)| {
                    self.view
                        .to_area(mark.page, mark.at.0, mark.at.1)
                        .is_some_and(|at| mark.holds((x - at.0, y - at.1)))
                })
        };
        match hit {
            Some((id, mark)) if id == selected && mark.number.is_some() => {
                let Some((_, px, py)) = self.view.page_at(x, y) else {
                    return false;
                };
                let reach = REACH / self.view.scale();
                let corner = (px - mark.at.0).abs() <= reach && (py - mark.at.1).abs() <= reach;
                let drag = match corner {
                    true => DragKind::Resize(Handle::TopLeft),
                    false => DragKind::Move,
                };
                self.start_object_drag(drag, mark.page, (px as f32, py as f32), vec![id]);
                if let Some(drag) = &mut self.state.borrow_mut().object_drag {
                    drag.mark = Some((mark.page, mark.at));
                }
                true
            }
            // Through its command, which also shows the Style tab.
            Some((id, mark)) if id == selected && mark.number.is_none() => {
                let run = self.view.area().activate_action("win.start-thread", None);
                if run.is_err() {
                    self.start_thread();
                }
                true
            }
            // The number of another box: a click selects that box.
            _ => false,
        }
    }

    /// Puts the selected text box in a thread: a new box at the end of the
    /// thread that changed last, or of the last one of the document. One
    /// that has text starts a thread of its own (PS-3248).
    pub fn start_thread(&self) {
        let Some(selected) = self.unlocked_text_box() else {
            return;
        };
        let last = {
            let state = self.state.borrow();
            let document = state.editor.document();
            let threads = document.text_box_threads();
            if threads.iter().any(|t| t.contains(&selected)) {
                return;
            }
            let changed = |t: &&Vec<NodeId>| state.changed_thread.is_some_and(|id| t.contains(&id));
            let thread = threads.iter().find(changed).or(threads.last());
            let new = document.objects().get(selected).is_some_and(is_new);
            thread.filter(|_| new).map(|t| t[0])
        };
        let name = match last {
            Some(_) => "Add to Thread",
            None => "Start Thread",
        };
        self.on_thread(name, |edit, id| match last {
            Some(thread) => join(edit, id, thread),
            None => edit.start_text_box_thread(id),
        });
    }

    /// Moves the selected text box out of its thread, to a new one.
    pub fn new_thread(&self) {
        self.on_thread("Create New Thread", |edit, id| edit.new_text_box_thread(id));
    }

    /// Takes the selected text box out of its thread.
    pub fn remove_from_thread(&self) {
        self.on_thread("Remove from Thread", |edit, id| {
            edit.remove_from_text_box_thread(id)
        });
    }

    /// Moves the selected text box to the end of the thread that starts
    /// with a box, by its number.
    pub fn join_thread(&self, head: &str) {
        let Some(head) = head.parse().ok().and_then(NodeId::new) else {
            return;
        };
        self.on_thread("Add to Thread", |edit, id| join(edit, id, head));
    }

    fn on_thread(&self, name: &str, run: impl FnOnce(&mut Edit, NodeId) -> Result<(), ModelError>) {
        let Some(selected) = self.unlocked_text_box() else {
            return;
        };
        // The thread that a box leaves is one that changed.
        let document = self.document();
        let mut thread = document.text_box_chain(document.text_box_head(selected));
        thread.retain(|&id| id != selected);
        self.arrange_objects(name, |edit, _| {
            run(edit, selected)?;
            Ok(None)
        });
        let of = self.thread_place().map(|_| selected);
        self.state.borrow_mut().changed_thread = of.or(thread.first().copied());
    }

    /// Gives the selected text box a place in its thread, from 1: Layout
    /// Order (PS-2585).
    pub fn set_thread_place(&self, place: usize) {
        let Some(now) = self.thread_place() else {
            return;
        };
        self.on_thread("Layout Order", |edit, id| {
            let mut order = edit.document().text_box_chain(now.head);
            order.retain(|&b| b != id);
            order.insert(place.saturating_sub(1).min(order.len()), id);
            edit.order_text_box_thread(&order)
        });
    }

    /// Selects the boxes of the thread of the selected one (PS-2587).
    pub fn select_thread(&self) {
        if let Some(place) = self.thread_place() {
            let chain = self.document().text_box_chain(place.head);
            self.select_objects(chain);
        }
    }

    /// Opens the menu of the thread of the selected text box at its
    /// number, a point of a page.
    pub(super) fn open_thread_menu(&self, (page, at): (usize, (f64, f64))) {
        if let Some(at) = self.view.to_area(page, at.0, at.1) {
            crate::item_menu::open(self.view.area(), &self.thread_menu(), Some(at));
        }
    }

    /// The menu of the thread of the selected text box, as mockup 268
    /// draws it: the threads of the document by their first words, then
    /// what the box does in its own.
    pub(crate) fn thread_menu(&self) -> gio::Menu {
        let document = self.document();
        let threads = gio::Menu::new();
        for (i, thread) in document.text_box_threads().iter().enumerate() {
            let name = document.text_box_thread_name(thread[0]);
            let label = if name.is_empty() {
                tr("Thread {number}").replace("{number}", &(i + 1).to_string())
            } else {
                // The words of the document hold no access key.
                name.replace('_', "__")
            };
            let item = gio::MenuItem::new(Some(&label), None);
            item.set_action_and_target_value(
                Some("win.join-thread"),
                Some(&thread[0].get().to_string().to_variant()),
            );
            threads.append_item(&item);
        }
        threads.append_item(&commands::item("win.new-thread"));
        let places = gio::Menu::new();
        for place in 1..=self.thread_place().map_or(0, |p| p.boxes) {
            let place = place.to_string();
            let item = gio::MenuItem::new(Some(&place), None);
            item.set_action_and_target_value(Some("win.thread-place"), Some(&place.to_variant()));
            places.append_item(&item);
        }
        let order = gio::Menu::new();
        order.append_submenu(Some(&commands::label("win.thread-place")), &places);
        order.append_item(&commands::item("win.select-thread"));
        let out = gio::Menu::new();
        out.append_item(&commands::item("win.remove-from-thread"));
        let menu = gio::Menu::new();
        for section in [&threads, &order, &out] {
            menu.append_section(None, section);
        }
        menu
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use desk_model::{Editor, Frame, Length, Object, Paragraph, Story, TextBox};

    use super::*;
    use crate::text_nav::{Selection, Spot};

    #[test]
    fn pxv_13_text_boxes_show_their_threads() {
        let mut editor = Editor::new(Document::new_page_layout());
        let mut add = |y: f64| {
            editor
                .edit("Add", |edit| {
                    let style = edit.document().styles().default_paragraph();
                    let empty = Paragraph::new(edit.new_id(), style);
                    let id = edit.new_id();
                    edit.add_object(Object::new(
                        id,
                        ObjectKind::TextBox(TextBox::new(
                            Arc::from([empty]),
                            Length::from_points(4),
                        )),
                        Frame::from_pt(100.0, y, 150.0, 60.0),
                    ))?;
                    Ok(id)
                })
                .unwrap()
        };
        let (a, _, c) = (add(400.0), add(300.0), add(200.0));
        let numbers = |editor: &Editor| -> Vec<(NodeId, Option<usize>)> {
            let layout = crate::lay_out(editor.document());
            thread_marks(editor.document(), &layout, a)
                .into_iter()
                .map(|(id, mark)| (id, mark.number))
                .collect()
        };
        // A box in no thread shows its empty circle, above its top edge.
        assert_eq!(numbers(&editor), vec![(a, None)]);
        let layout = crate::lay_out(editor.document());
        let (_, mark) = thread_marks(editor.document(), &layout, a)[0];
        assert_eq!(mark.at, (175.0, 400.0 - f64::from(ABOVE)));
        // In a thread, it shows its place, and a box in no thread nothing.
        editor
            .edit("Start Thread", |e| e.start_text_box_thread(a))
            .unwrap();
        editor
            .edit("Add to Thread", |e| e.move_to_text_box_thread(c, a))
            .unwrap();
        let mut shown = numbers(&editor);
        shown.sort();
        let mut expected = vec![(a, Some(1)), (c, Some(2))];
        expected.sort();
        assert_eq!(shown, expected);
        let layout = crate::lay_out(editor.document());
        let colors: Vec<Rgba> = thread_marks(editor.document(), &layout, a)
            .into_iter()
            .filter(|(_, m)| m.number.is_some())
            .map(|(_, m)| m.color)
            .collect();
        assert_eq!(colors, vec![thread_color(0); 2]);
        // Nothing shows for an object that is not a text box.
        assert!(thread_marks(editor.document(), &layout, NodeId::new(9999).unwrap()).is_empty());
    }

    /// An editor of a document with text boxes of these places down the
    /// page, each with a text, and the boxes.
    fn boxes(document: Document, texts: &[(f64, &str)]) -> (TextEditor, Vec<NodeId>) {
        let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
        let ids = texts
            .iter()
            .map(|&(y, text)| {
                editor.insert_shape(super::super::NewShape::TextBox);
                let Some(Story::TextBox(id)) = editor.story() else {
                    panic!("a new text box is edited");
                };
                if text != tr("Text") {
                    editor.replace_selection("Typing", text);
                }
                editor.leave_story(None);
                editor.select_objects(vec![id]);
                editor.set_object("Move", |object| {
                    object.frame = Frame::from_pt(100.0, y, 150.0, 40.0);
                });
                id
            })
            .collect();
        (editor, ids)
    }

    /// Puts boxes in a thread, by the menu where they have text.
    fn link(editor: &TextEditor, ids: &[NodeId]) {
        for (i, &id) in ids.iter().enumerate() {
            editor.select_objects(vec![id]);
            match i {
                0 => editor.start_thread(),
                _ => editor.join_thread(&ids[0].get().to_string()),
            }
        }
    }

    fn text(editor: &TextEditor, id: NodeId) -> String {
        let paragraphs = editor.document().story_paragraphs(Story::TextBox(id));
        let texts: Vec<String> = paragraphs.iter().map(Paragraph::text).collect();
        texts.join("|")
    }

    #[test]
    fn b124_threads_ac3_ac4_a_box_goes_in_the_thread_there_is_with_no_word_of_its_own() {
        crate::with_gtk(|| {
            let word = tr("Text");
            let texts = [(100.0, "One"), (200.0, word.as_str()), (300.0, "Three")];
            let (editor, ids) = boxes(Document::new_page_layout(), &texts);
            link(&editor, &ids);
            assert_eq!(editor.document().text_box_threads(), vec![ids.clone()]);
            assert_eq!(text(&editor, ids[0]), "One|Three");
            assert_eq!(editor.undo_name().as_deref(), Some("Add to Thread"));
        });
    }

    /// B-125-text-panes AC-23 (T142): while a text that goes through several
    /// boxes is edited, the Layout tab sets the box that has the cursor.
    #[test]
    fn t142_the_layout_tab_sets_the_box_of_a_thread_with_the_cursor() {
        crate::with_gtk(|| {
            let word = tr("Text");
            let texts = [(100.0, "One"), (400.0, word.as_str())];
            let (editor, ids) = boxes(Document::new_page_layout(), &texts);
            link(&editor, &ids);
            let of = |id: usize| {
                let document = editor.document();
                let object = document.objects().get(ids[id]).unwrap().clone();
                let text = object.text_box().unwrap();
                (text.inset, text.columns.count)
            };
            let (first, second) = (of(0), of(1));
            let inset = second.0 + Length::from_points(3);
            // At the end of the text, in the second box.
            editor.edit_text_box(ids[0], 0, None);
            editor.replace_selection("Typing", &"many words ".repeat(60));
            let cursor = editor.selection();
            editor.set_box_inset(inset);
            editor.set_column_count(2);
            assert_eq!((of(0), of(1)), (first, (inset, 2)));
            assert_eq!(editor.selection(), cursor);
            // At its start, in the first.
            editor.select(Selection::cursor(Spot::new(0, 0)));
            editor.set_box_inset(inset);
            assert_eq!((of(0), of(1)), ((inset, 1), (inset, 2)));
        });
    }

    #[test]
    fn b124_threads_ac3_a_new_box_goes_in_the_thread_that_changed_last() {
        crate::with_gtk(|| {
            let word = tr("Text");
            let new = word.as_str();
            let texts = [
                (100.0, "One"),
                (200.0, "Two"),
                (300.0, new),
                (400.0, ""),
                (500.0, new),
            ];
            let (editor, ids) = boxes(Document::new_page_layout(), &texts);
            let start = |id: usize| {
                editor.select_objects(vec![ids[id]]);
                editor.start_thread();
            };
            let threads = || editor.document().text_box_threads();
            // A box with text of its own starts a thread.
            start(0);
            start(1);
            assert_eq!(threads(), [vec![ids[0]], vec![ids[1]]]);
            start(2);
            assert_eq!(threads(), [vec![ids[0]], vec![ids[1], ids[2]]]);
            // The one changed last, and not the one selected before.
            editor.select_objects(vec![ids[2]]);
            editor.join_thread(&ids[0].get().to_string());
            editor.select_objects(vec![ids[1]]);
            start(3);
            assert_eq!(threads(), [vec![ids[0], ids[2], ids[3]], vec![ids[1]]]);
            // A box that leaves a thread changes it.
            editor.select_objects(vec![ids[1]]);
            editor.join_thread(&ids[0].get().to_string());
            editor.new_thread();
            editor.select_objects(vec![ids[3]]);
            editor.remove_from_thread();
            start(4);
            assert_eq!(threads()[0], [ids[0], ids[2], ids[4]]);
        });
    }

    #[test]
    fn b124_threads_ac3_ac5_the_thread_it_is_in_and_a_locked_box_change_nothing() {
        crate::with_gtk(|| {
            let word = tr("Text");
            let texts = [(100.0, word.as_str()), (200.0, "Two")];
            let (editor, ids) = boxes(Document::new_page_layout(), &texts);
            editor.select_objects(vec![ids[0]]);
            editor.start_thread();
            editor.join_thread(&ids[0].get().to_string());
            assert_eq!(text(&editor, ids[0]), word);
            editor.select_objects(vec![ids[1]]);
            editor.set_move_with_text(false);
            editor.lock_objects(true);
            let layout = editor.state.borrow().layout.clone();
            let marks = thread_marks(&editor.document(), &layout, ids[1]);
            assert!(marks.iter().all(|(id, _)| *id != ids[1]));
            editor.start_thread();
            editor.join_thread(&ids[0].get().to_string());
            assert!(editor.thread_place().is_none());
        });
    }

    #[test]
    fn b124_threads_ac5_ac6_the_menu_gives_the_box_a_thread_and_a_place() {
        crate::with_gtk(|| {
            let texts = [(100.0, "One_"), (200.0, "Two"), (300.0, "Three")];
            let (editor, ids) = boxes(Document::new_page_layout(), &texts);
            link(&editor, &ids);
            // The first place, the text of the thread staying as it was.
            editor.set_thread_place(1);
            let order = vec![ids[2], ids[0], ids[1]];
            assert_eq!(editor.document().text_box_threads(), vec![order]);
            assert_eq!(text(&editor, ids[2]), "One_|Two|Three");
            assert_eq!(editor.thread_place().unwrap().place, 1);
            // A thread of its own, and back.
            editor.new_thread();
            assert_eq!(editor.document().text_box_threads().len(), 2);
            assert_eq!(editor.thread_place().unwrap().boxes, 1);
            editor.join_thread(&ids[0].get().to_string());
            assert_eq!(editor.thread_place().unwrap().place, 3);
            let menu = editor.thread_menu();
            let threads = menu.item_link(0, "section").unwrap();
            let label = threads.item_attribute_value(0, "label", None).unwrap();
            assert_eq!(label.str(), Some("One__ Two Three"));
            assert_eq!(threads.n_items(), 2);
            let order = menu.item_link(1, "section").unwrap();
            assert_eq!(order.item_link(0, "submenu").unwrap().n_items(), 3);
            // All of the boxes, from any of them.
            editor.select_thread();
            assert_eq!(editor.selected_objects().len(), 3);
            editor.select_objects(vec![ids[1]]);
            editor.remove_from_thread();
            assert!(editor.thread_place().is_none());
            assert_eq!(editor.document().text_box_threads().len(), 1);
        });
    }

    #[test]
    fn b124_threads_ac1_ac2_the_marks_of_the_thread_of_the_selected_box() {
        crate::with_gtk(|| {
            let texts = [(100.0, "One"), (200.0, "Two"), (300.0, "Three")];
            let (editor, ids) = boxes(Document::new_page_layout(), &texts);
            link(&editor, &ids[..2]);
            let marks = |selected| {
                let layout = crate::lay_out(&editor.document());
                thread_marks(&editor.document(), &layout, selected)
            };
            let shown = marks(ids[1]);
            let one = &shown[0].1;
            assert_eq!((one.number, one.selected), (Some(1), false));
            assert_eq!(one.at, (100.0, 100.0));
            assert_eq!(one.outline.unwrap()[2], (250.0, 140.0));
            let two = &shown[1].1;
            assert_eq!(
                (two.number, two.selected, two.outline),
                (Some(2), true, None)
            );
            // The arrow is part of the mark of the selected box alone.
            assert!(two.holds((16.0, 0.0)) && !one.holds((16.0, 0.0)));
            // The circle of a box in no thread shows on the selected one alone.
            assert_eq!(shown.len(), 2);
            let shown = marks(ids[2]);
            assert_eq!(shown[2].1.number, None);
            // From there, the others show no outline.
            assert!(shown.iter().all(|(_, m)| m.outline.is_none()));
        });
    }

    #[test]
    fn b124_threads_ac7_a_mark_tells_the_text_that_does_not_fit() {
        crate::with_gtk(|| {
            let long = "Some words of a text that is much longer than its box. ".repeat(6);
            let texts = [(100.0, long.as_str()), (200.0, "Two")];
            let (editor, ids) = boxes(Document::new_page_layout(), &texts);
            let marks = |selected: &[NodeId]| {
                let layout = crate::lay_out(&editor.document());
                let marks = clipped_marks(&layout, selected);
                marks.iter().map(|m| (m.at, m.below)).collect::<Vec<_>>()
            };
            assert_eq!(marks(&ids[..1]), [((175.0, 140.0), true)]);
            // It shows with something else selected, and with nothing.
            assert_eq!(marks(&ids[1..]), [((175.0, 140.0), false)]);
            assert_eq!(marks(&[]), marks(&ids[1..]));
            // In a thread, it is on the last box.
            editor.select_objects(vec![ids[0]]);
            editor.start_thread();
            editor.select_objects(vec![ids[1]]);
            editor.join_thread(&ids[0].get().to_string());
            assert_eq!(marks(&ids[..1]), [((175.0, 240.0), false)]);
            editor.select_objects(ids.clone());
            editor.delete_objects();
            // A shape stops where no line fits.
            editor.insert_shape(super::super::NewShape::Rectangle);
            let shape = editor.selected_objects();
            editor.set_object("Resize", |object| {
                object.frame = Frame::from_pt(100.0, 400.0, 150.0, 40.0);
            });
            assert!(marks(&shape).is_empty());
            editor.edit_text_box(shape[0], 0, None);
            editor.replace_selection("Typing", &long);
            assert_eq!(marks(&shape), [((175.0, 440.0), true)]);
        });
    }

    #[test]
    fn b124_threads_ac8_a_drag_from_the_mark_resizes_and_a_click_opens_the_menu() {
        crate::with_gtk(|| {
            let (editor, ids) = boxes(Document::new_page_layout(), &[(100.0, "One")]);
            editor.start_thread();
            let (x, y) = editor.view.to_area(0, 100.0, 100.0).unwrap();
            let menu = || {
                let last = editor.view.area().last_child();
                last.and_downcast::<gtk::PopoverMenu>()
            };
            let scale = editor.view.scale();
            // With no guide to stop at.
            let free = gtk::gdk::ModifierType::CONTROL_MASK;
            assert!(editor.press_thread(x, y));
            editor.drag_objects(x + 20.0 * scale, y + 10.0 * scale, free);
            editor.end_object_drag();
            let frame = editor.document().objects().get(ids[0]).unwrap().frame;
            assert_eq!((frame.x.to_pt(), frame.width.to_pt()), (120.0, 130.0));
            // The arrow is off the handle.
            let (x, y) = editor.view.to_area(0, 120.0, 110.0).unwrap();
            assert!(editor.press_thread(x + 16.0, y));
            editor.drag_objects(x + 16.0 + 10.0 * scale, y, free);
            editor.end_object_drag();
            let frame = editor.document().objects().get(ids[0]).unwrap().frame;
            assert_eq!((frame.x.to_pt(), frame.width.to_pt()), (130.0, 130.0));
            assert!(menu().is_none());
            let (x, y) = editor.view.to_area(0, 130.0, 110.0).unwrap();
            let window = gtk::Window::builder().child(editor.view.widget()).build();
            window.present();
            // The second click of two opens the text, and not the menu later.
            assert!(editor.press_thread(x, y));
            editor.edit_text_box(ids[0], 0, None);
            editor.leave_story(None);
            editor.select_objects(ids.clone());
            editor.start_object_drag(DragKind::Move, 0, (200.0, 120.0), ids.clone());
            editor.end_object_drag();
            assert!(menu().is_none());
            assert!(editor.press_thread(x, y));
            editor.end_object_drag();
            menu().expect("the menu is open").unparent();
            window.destroy();
        });
    }

    #[test]
    fn b124_threads_ac9_a_sheet_and_a_slide_start_no_thread() {
        crate::with_gtk(|| {
            for document in [
                Document::new_spreadsheet("Sheet", "Table"),
                Document::new_presentation(),
            ] {
                let (editor, ids) = boxes(document, &[(100.0, "One")]);
                let layout = crate::lay_out(&editor.document());
                assert!(thread_marks(&editor.document(), &layout, ids[0]).is_empty());
            }
        });
    }
}
