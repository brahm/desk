// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The page templates of a page layout document in the window (W095,
//! PXV-20): a page added from one, the template of the page in sight
//! changed or applied again, a template made from a page, and the
//! placeholders of the selected objects with their tags.

use std::cell::Cell;
use std::sync::Arc;

use desk_layout::DocumentLayout;
use desk_model::{Document, Editor, ObjectKind, Placeholder, PlaceholderKind};

use super::{Selection, Selections, Spot, TextEditor};

/// The document while Edit Page Templates edits its page templates as
/// the pages of a copy of it, which the editor of the window edits
/// (B-078).
pub(super) struct TemplatePages {
    /// The editor of the document itself.
    main: Editor,
    /// The document laid out.
    main_layout: DocumentLayout,
    /// The selection to go back to, and the history of the selections.
    selection: Selection,
    undo: Selections,
    redo: Selections,
}

impl TemplatePages {
    /// Locks the document itself, or unlocks it (W027).
    pub(super) fn set_locked(&mut self, locked: bool) {
        self.main.set_locked(locked);
    }

    /// The document with the templates as the pages of the copy have
    /// them.
    pub(super) fn document_with(&self, pages: &Document) -> Document {
        let mut editor = Editor::new(self.main.snapshot());
        match editor.edit("Edit Page Templates", |edit| {
            edit.put_page_templates_from_pages(pages)
        }) {
            Ok(()) => editor.snapshot(),
            Err(error) => {
                gtk::glib::g_warning!("desk", "cannot take the page templates back: {error}");
                self.main.snapshot()
            }
        }
    }
}

impl TextEditor {
    /// Whether the document has page templates: a page layout document,
    /// not a presentation.
    pub fn has_page_templates(&self) -> bool {
        self.is_page_layout() && !self.is_presentation() && !self.is_spreadsheet()
    }

    /// The names of the page templates of the document, in order.
    pub fn page_template_names(&self) -> Vec<Arc<str>> {
        let state = self.state.borrow();
        Self::main_document(&state)
            .page_templates()
            .templates
            .iter()
            .map(|t| t.name.clone())
            .collect()
    }

    /// The template of the page of the selected object, or of the page
    /// in sight.
    pub fn current_page_template(&self) -> Option<Arc<str>> {
        let page = u32::try_from(self.cursor_page()?).ok()?;
        let state = self.state.borrow();
        Self::main_document(&state)
            .page_templates()
            .of_page(page)
            .cloned()
    }

    fn template_page(&self) -> u32 {
        self.cursor_page()
            .and_then(|p| u32::try_from(p).ok())
            .unwrap_or(0)
    }

    /// The template of the page in sight while the page templates are
    /// edited as pages (B-091); none otherwise.
    pub(super) fn edited_page_template(&self) -> Option<Arc<str>> {
        if !self.editing_page_templates() {
            return None;
        }
        let page = self.template_page();
        self.state
            .borrow()
            .editor
            .document()
            .page_templates()
            .of_page(page)
            .cloned()
    }

    /// Whether the page templates are being edited as pages (B-078).
    pub fn editing_page_templates(&self) -> bool {
        self.state.borrow().template_pages.is_some()
    }

    /// Edit Page Templates of Pages 15.4 (B-078): the pages show the page
    /// templates, one a page, to edit as pages until
    /// [`Self::finish_page_templates`]. Whether it started: not without
    /// templates.
    pub fn edit_page_templates(&self) -> bool {
        if self.editing_page_templates()
            || !self.has_page_templates()
            || self.page_template_names().is_empty()
        {
            return false;
        }
        self.leave_story(None);
        self.select_objects(Vec::new());
        let pages = match self
            .state
            .borrow()
            .editor
            .document()
            .page_templates_as_pages()
        {
            Ok(pages) => pages,
            Err(error) => {
                gtk::glib::g_warning!("desk", "cannot edit the page templates: {error}");
                return false;
            }
        };
        let selection = self.selection();
        {
            let mut guard = self.state.borrow_mut();
            let state = &mut *guard;
            let layout = state.lay_out(&pages);
            let main = std::mem::replace(&mut state.editor, Editor::new(pages));
            let main_layout = std::mem::replace(&mut state.layout, layout);
            state.template_pages = Some(TemplatePages {
                main,
                main_layout,
                selection,
                undo: std::mem::take(&mut state.undo),
                redo: std::mem::take(&mut state.redo),
            });
            state.typing = false;
        }
        self.show_pages();
        self.select(Selection::cursor(Spot::new(0, 0)));
        self.view.scroll_to_page(0);
        self.changed();
        true
    }

    /// Done of Edit Page Templates (B-078): the templates take what their
    /// pages have, as one action, and the pages that have them take them
    /// again, keeping the content of their placeholders.
    pub fn finish_page_templates(&self) {
        if !self.editing_page_templates() {
            return;
        }
        self.leave_story(None);
        self.select_objects(Vec::new());
        let (pages, edited, selection) = {
            let mut guard = self.state.borrow_mut();
            let state = &mut *guard;
            let Some(visit) = state.template_pages.take() else {
                return;
            };
            let edited = state.editor.recorded() > 0;
            let pages = std::mem::replace(&mut state.editor, visit.main);
            state.layout = visit.main_layout;
            state.undo = visit.undo;
            state.redo = visit.redo;
            state.typing = false;
            (pages.snapshot(), edited, visit.selection)
        };
        self.select(selection);
        if edited {
            self.layout_page_edit("Edit Page Templates", |edit| {
                edit.put_page_templates_from_pages(&pages)
            });
        } else {
            self.show_pages();
            self.changed();
        }
    }

    /// Adds a page from a template after the current page, and shows it:
    /// Add Page of Pages 15.4.
    pub fn add_page_from_template(&self, name: &str) {
        if self.editing_page_templates() {
            return;
        }
        self.leave_story(None);
        let after = self.template_page();
        let name = name.to_owned();
        let added = Cell::new(None);
        self.layout_page_edit("Add Page", |edit| {
            if edit.document().page_templates().get(&name).is_some() {
                added.set(Some(edit.add_page_from_template(after, &name)?));
            }
            Ok(())
        });
        if let Some(page) = added.get() {
            self.view.scroll_to_page(page as usize);
        }
    }

    /// Gives the page in sight a template, or the same one again: the
    /// Page Template of the Format pane and Reapply Page Template.
    pub fn apply_page_template(&self, name: &str) {
        if self.editing_page_templates() {
            return;
        }
        self.leave_story(None);
        let page = self.template_page();
        let again = self.current_page_template().as_deref() == Some(name);
        let undo = if again {
            "Reapply Page Template"
        } else {
            "Change Page Template"
        };
        let name = name.to_owned();
        self.layout_page_edit(undo, |edit| edit.apply_page_template(page, &name));
    }

    /// Whether the page in sight is no longer as its template has it,
    /// which Reapply Page Template puts right (PS-3273).
    pub fn page_left_its_template(&self) -> bool {
        let page = self.template_page();
        let state = self.state.borrow();
        state.template_pages.is_none() && state.editor.document().page_left_its_template(page)
    }

    /// Applies the template of the page in sight again, when it has one.
    pub fn reapply_page_template(&self) {
        if let Some(name) = self.current_page_template() {
            self.apply_page_template(&name);
        }
    }

    /// Makes a page template of the page in sight, or replaces the one
    /// of the name: Create Page Template From This Page.
    pub fn create_page_template(&self, name: &str) {
        let name = name.trim().to_owned();
        if name.is_empty() || self.editing_page_templates() {
            return;
        }
        self.leave_story(None);
        let page = self.template_page();
        self.layout_page_edit("Create Page Template", |edit| {
            edit.add_page_template_from_page(page, &name)
        });
    }

    /// Takes a page template away; its pages keep their objects.
    pub fn delete_page_template(&self, name: &str) {
        if self.editing_page_templates() {
            return;
        }
        self.leave_story(None);
        let name = name.to_owned();
        self.layout_page_edit("Delete Page Template", |edit| {
            edit.remove_page_template(&name)
        });
    }

    /// Makes the selected objects, or the one whose text is being edited,
    /// placeholders of a kind, or plain objects again when all of them are.
    pub fn toggle_placeholder(&self, kind: PlaceholderKind) {
        if let Some(desk_model::Story::TextBox(id)) = self.story() {
            self.leave_story(None);
            self.select_objects(vec![id]);
        }
        let there = {
            let state = self.state.borrow();
            let objects = state.editor.document().objects();
            state.objects.iter().all(|&id| {
                let placeholder = objects.get(id).and_then(|o| o.placeholder.as_ref());
                placeholder.is_some_and(|p| p.kind == kind)
            })
        };
        self.set_placeholder_kind((!there).then_some(kind));
    }

    /// Makes the selected objects that can hold it placeholders of a
    /// kind, each keeping its tag, or plain objects: Define as
    /// Placeholder Text and Define as Media Placeholder. Text goes in
    /// objects with text, media in pictures, movies and sounds. Whether
    /// any selected object took it.
    pub fn set_placeholder_kind(&self, kind: Option<PlaceholderKind>) -> bool {
        let changes: Vec<_> = {
            let state = self.state.borrow();
            let objects = state.editor.document().objects();
            self.selected_objects()
                .into_iter()
                .filter_map(|id| objects.get(id))
                .filter(|o| match kind {
                    None => o.placeholder.is_some(),
                    Some(PlaceholderKind::Text) => {
                        matches!(o.kind, ObjectKind::TextBox(_)) || o.holds_text()
                    }
                    Some(PlaceholderKind::Media) => {
                        matches!(o.kind, ObjectKind::Image(_) | ObjectKind::Media(_))
                    }
                })
                .map(|o| {
                    let tag = o.placeholder.as_ref().and_then(|p| p.tag.clone());
                    (
                        o.id,
                        kind.map(|kind| Placeholder {
                            kind,
                            tag,
                            filled: false,
                        }),
                    )
                })
                .collect()
        };
        if changes.is_empty() {
            return false;
        }
        let name = if kind.is_some() {
            "Define as Placeholder"
        } else {
            "Remove Placeholder"
        };
        self.format_edit(name, move |edit| {
            for (id, placeholder) in changes {
                edit.set_placeholders(&[id], placeholder)?;
            }
            Ok(())
        });
        true
    }

    /// Gives the selected placeholders a tag, or none when it is empty.
    pub fn set_placeholder_tag(&self, tag: &str) {
        let tag = tag.trim();
        let tag: Option<Arc<str>> = (!tag.is_empty()).then(|| Arc::from(tag));
        let changes: Vec<_> = {
            let state = self.state.borrow();
            let objects = state.editor.document().objects();
            self.selected_objects()
                .into_iter()
                .filter_map(|id| objects.get(id))
                .filter_map(|o| {
                    let placeholder = o.placeholder.as_ref()?;
                    (placeholder.tag != tag).then(|| {
                        (
                            o.id,
                            Placeholder {
                                kind: placeholder.kind,
                                tag: tag.clone(),
                                filled: placeholder.filled,
                            },
                        )
                    })
                })
                .collect()
        };
        if changes.is_empty() {
            return;
        }
        self.format_edit("Placeholder Tag", move |edit| {
            for (id, placeholder) in changes {
                edit.set_placeholders(&[id], Some(placeholder))?;
            }
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use desk_model::{Anchor, Document, Frame, Object, ObjectKind, Op, PlaceholderKind, Shape};

    use super::TextEditor;

    #[test]
    fn w095_the_window_makes_templates_adds_pages_and_defines_placeholders() {
        crate::with_gtk(|| {
            let mut document = Document::new_page_layout();
            let id = document.new_id();
            let mut shape = Object::new(
                id,
                ObjectKind::Shape(Shape::Rectangle),
                Frame::from_pt(72.0, 72.0, 100.0, 50.0),
            );
            shape.anchor = Anchor::Page(0);
            document
                .apply(Op::InsertObject {
                    index: 0,
                    object: shape,
                })
                .unwrap();
            let view = crate::view::DocumentView::new();
            let editor = TextEditor::new(&view, document);
            editor.select_objects(vec![id]);
            // A shape holds no media, and text only with text in it.
            assert!(!editor.set_placeholder_kind(Some(PlaceholderKind::Media)));
            assert!(
                editor
                    .document()
                    .objects()
                    .get(id)
                    .unwrap()
                    .placeholder
                    .is_none()
            );
            assert!(editor.set_placeholder_kind(Some(PlaceholderKind::Text)));
            editor.set_placeholder_tag(" picture ");
            let placeholder = editor
                .document()
                .objects()
                .get(id)
                .unwrap()
                .placeholder
                .clone();
            assert_eq!(
                placeholder.map(|p| (p.kind, p.tag.as_deref().map(str::to_owned))),
                Some((PlaceholderKind::Text, Some("picture".to_owned())))
            );

            // The command takes its own mark away, and gives it again to
            // the shape whose text is being edited (B-254).
            let kind = |editor: &TextEditor| {
                let document = editor.document();
                let placeholder = document.objects().get(id).unwrap().placeholder.clone();
                placeholder.map(|p| p.kind)
            };
            editor.toggle_placeholder(PlaceholderKind::Text);
            assert_eq!(kind(&editor), None);
            editor.enter_story(desk_model::Story::TextBox(id), 0, None);
            editor.toggle_placeholder(PlaceholderKind::Text);
            assert_eq!(kind(&editor), Some(PlaceholderKind::Text));
            assert_eq!(editor.selected_objects(), [id]);
            editor.set_placeholder_tag("picture");

            editor.create_page_template("  Photo  ");
            assert_eq!(
                editor.page_template_names(),
                [std::sync::Arc::from("Photo")]
            );
            editor.add_page_from_template("Photo");
            let document = editor.document();
            assert_eq!(document.page_setup().layout_pages, Some(2));
            assert_eq!(
                document.page_templates().of_page(1).map(|n| &**n),
                Some("Photo")
            );
            assert!(editor.format().page_templates.is_some());

            editor.delete_page_template("Photo");
            assert!(editor.page_template_names().is_empty());
            // Undo brings it back.
            editor.undo();
            assert_eq!(editor.page_template_names().len(), 1);
        });
    }

    #[test]
    fn b078_page_templates_are_edited_as_pages_until_done() {
        crate::with_gtk(|| {
            let mut document = Document::new_page_layout();
            let id = document.new_id();
            let mut shape = Object::new(
                id,
                ObjectKind::Shape(Shape::Rectangle),
                Frame::from_pt(72.0, 72.0, 100.0, 50.0),
            );
            shape.anchor = Anchor::Page(0);
            document
                .apply(Op::InsertObject {
                    index: 0,
                    object: shape,
                })
                .unwrap();
            let view = crate::view::DocumentView::new();
            let editor = TextEditor::new(&view, document);
            // Without templates there is nothing to edit.
            assert!(!editor.edit_page_templates());
            editor.create_page_template("Photo");
            editor.add_page_from_template("Photo");
            editor.add_page_from_template("Photo");
            assert!(editor.edit_page_templates());
            assert!(editor.editing_page_templates());
            // The pages are the templates: one, with the shape of Photo.
            let pages = {
                let state = editor.state.borrow();
                TextEditor::main_document(&state).clone()
            };
            assert_eq!(pages.page_setup().layout_pages, Some(1));
            let mut moved = pages.objects().iter().next().unwrap().clone();
            moved.frame.y = desk_model::Length::from_points(300);
            editor.layout_page_edit("Move", |edit| edit.replace_object(moved));
            // Saved now, the document has the template as it is now.
            let saved = editor.document();
            assert_eq!(saved.page_setup().layout_pages, Some(3));
            let y = |document: &Document, page: u32| {
                document
                    .objects()
                    .iter()
                    .find(|o| o.anchor == Anchor::Page(page))
                    .map(|o| o.frame.y.to_pt())
            };
            assert_eq!(y(&saved, 2), Some(300.0));
            // Nothing else changes the templates while they are edited.
            editor.delete_page_template("Photo");
            assert!(editor.editing_page_templates());
            editor.finish_page_templates();
            assert!(!editor.editing_page_templates());
            let done = editor.document();
            assert_eq!(done.page_setup().layout_pages, Some(3));
            assert_eq!(y(&done, 0), Some(72.0));
            assert_eq!(y(&done, 1), Some(300.0));
            assert_eq!(y(&done, 2), Some(300.0));
            assert_eq!(
                done.page_templates().templates[0].objects[0]
                    .frame
                    .y
                    .to_pt(),
                300.0
            );
            // One action undoes it all.
            editor.undo();
            assert_eq!(y(&editor.document(), 2), Some(72.0));
        });
    }
    #[test]
    fn b_091_a_page_template_has_a_background_of_its_own() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                Document::new_page_layout(),
            );
            editor.create_page_template("Cover");
            editor.add_page_from_template("Cover");
            let red = desk_model::Fill::Color(desk_model::Rgba::rgb(200, 0, 0));
            // While the templates are edited, Background is the template's.
            assert!(editor.edit_page_templates());
            editor.set_section_background(Some(red.clone()));
            assert_eq!(editor.format().background, Some(red.clone()));
            {
                let state = editor.state.borrow();
                assert_eq!(state.layout.pages[0].background, Some(red.clone()));
            }
            editor.finish_page_templates();
            let done = editor.document();
            assert_eq!(
                done.page_templates().templates[0].background,
                Some(red.clone())
            );
            // The document keeps its own, and the page of the template
            // shows the template's.
            assert_eq!(done.section_background(None), None);
            let backgrounds: Vec<_> = {
                let state = editor.state.borrow();
                state
                    .layout
                    .pages
                    .iter()
                    .map(|p| p.background.clone())
                    .collect()
            };
            assert_eq!(backgrounds, [None, Some(red)]);
        });
    }
}
