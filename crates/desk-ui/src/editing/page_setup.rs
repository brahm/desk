// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The layout, the section and the page at the cursor (EST-08, EST-09).

use std::sync::Arc;

use desk_model::{
    Columns, Layout, Length, NodeId, PageSetup, ParaAttrs, Section, Start, Story, TextBox,
};

use super::{State, TextEditor, at_spot};

impl State {
    /// The box whose text has the cursor, of those that a text goes
    /// through, or the first selected object that holds text.
    pub(super) fn text_object(&self) -> Option<NodeId> {
        let document = TextEditor::main_document(self);
        let Some(mode) = &self.story else {
            let holds = |id: &&NodeId| document.objects().get(**id).is_some_and(|o| o.holds_text());
            return self.objects.iter().find(holds).copied();
        };
        let Story::TextBox(head) = mode.story else {
            return None;
        };
        let at = self.selection.focus;
        let has_cursor = |id: &NodeId| {
            super::objects::find(&mode.main_layout, *id).is_some_and(|(_, placed)| {
                placed.lines.iter().any(|line| {
                    let range = &line.line.range;
                    line.paragraph == at.paragraph && (range.start..=range.end).contains(&at.offset)
                })
            })
        };
        let threads = document.text_box_threads();
        let thread = threads.into_iter().find(|boxes| boxes[0] == head);
        let of_cursor = thread.and_then(|boxes| boxes.into_iter().find(has_cursor));
        Some(of_cursor.unwrap_or(head))
    }
}

/// The text of a text box or a shape, set up for a shape that has none
/// yet, to change how it is laid out.
pub(crate) fn text_of(object: &mut desk_model::Object) -> Option<&mut TextBox> {
    if object.text_box().is_none() && object.holds_text() {
        object.text = Some(TextBox::in_shape(Arc::from([])));
    }
    object.text_box_mut()
}

impl TextEditor {
    /// Changes the layout that the cursor is in, as one action of the
    /// history.
    pub fn set_layout(&self, name: &str, layout: Layout) {
        if self.story().is_some() {
            self.set_edited_box(name, |text| text.columns = layout.columns);
            return;
        }
        let (start, _) = self.selection().ordered();
        self.format_edit(name, move |edit| {
            let document = edit.document();
            match document.layout_at(start.paragraph) {
                (None, _) => {
                    let setup = PageSetup {
                        layout,
                        ..*document.page_setup()
                    };
                    edit.set_page_setup(setup)
                }
                (Some(index), _) => {
                    let paragraph = document.body().get(index).expect("the paragraph is there");
                    let held = paragraph.attrs().start.clone().flatten();
                    let start = match held.as_deref() {
                        Some(Start::Section(section, _)) => Start::Section(*section, layout),
                        _ => Start::Layout(layout),
                    };
                    let at = desk_model::Position::new(paragraph.id(), 0);
                    edit.set_paragraph_attrs(
                        at,
                        at,
                        &ParaAttrs {
                            start: Some(Some(Arc::new(start))),
                            ..ParaAttrs::default()
                        },
                    )
                }
            }
        });
    }

    /// Changes how the box whose text is being edited lays it out, as one
    /// action of the history, with the cursor back in its text.
    fn set_edited_box(&self, name: &str, change: impl Fn(&mut TextBox)) {
        let Some((story, page, id)) = ({
            let state = self.state.borrow();
            let mode = state.story.as_ref().map(|mode| (mode.story, mode.page));
            mode.and_then(|(story, page)| Some((story, page, state.text_object()?)))
        }) else {
            return;
        };
        let selection = self.selection();
        // The window sees only the end, and not the box selected on the way,
        // which would change the tabs of the Inspector.
        let (on_change, on_select) = {
            let mut state = self.state.borrow_mut();
            let changes = std::mem::take(&mut state.on_change);
            (changes, std::mem::take(&mut state.on_select))
        };
        self.leave_story(None);
        self.select_objects(vec![id]);
        self.change_objects(name, &[id], |object, _| {
            if let Some(text) = object.text_box_mut() {
                change(text);
            }
        });
        self.select_objects(Vec::new());
        self.enter_story(story, page, Some(selection.focus));
        {
            let mut state = self.state.borrow_mut();
            state.on_change = on_change;
            state.on_select = on_select;
        }
        self.select(selection);
        self.changed();
    }

    /// Sets the room between the box whose text is being edited and its
    /// text.
    pub fn set_box_inset(&self, inset: Length) {
        self.set_edited_box("Inset", |text| text.inset = inset);
    }

    /// Sets the lines of the text of the selected boxes and shapes, and of
    /// the boxes linked with them, from top to bottom or across (PXV-41). A
    /// box as tall as its text stands on its side, for its lines to keep
    /// their length (D-196), and keeps that length from then on.
    pub fn set_vertical_text(&self, on: bool) {
        let (ids, growing) = {
            let state = self.state.borrow();
            let document = state.editor.document();
            let mut ids = Vec::new();
            for &id in &state.objects {
                for id in document.text_box_chain(document.text_box_head(id)) {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
            }
            let growing = ids.iter().filter(|id| {
                let object = document.objects().shown(**id);
                object.is_some_and(|object| document.grows(&object))
            });
            let growing: Vec<NodeId> = growing.copied().collect();
            (ids, growing)
        };
        self.change_objects("Vertical Text", &ids, |object, _| {
            if object.text_box().is_some_and(|text| text.top_to_bottom) == on {
                return;
            }
            if let Some(text) = text_of(object) {
                text.top_to_bottom = on;
                text.widens = false;
                if growing.contains(&object.id) {
                    let (width, height) = (object.frame.width, object.frame.height);
                    object.frame = super::growing::resized(
                        object,
                        height.to_pt(),
                        width.to_pt(),
                        (-1.0, -1.0),
                    );
                }
            }
        });
    }

    /// Gives the text a number of columns with the gap that it has: the
    /// text of the selected objects or of the box being edited, or the
    /// layout at the cursor.
    pub fn set_column_count(&self, count: u8) {
        use crate::layout_pane::{gap, with_columns};
        if self.story().is_none() && self.has_selected_objects() {
            self.set_each_object("Columns", |object, _| {
                let width = object.text_width();
                if let Some(text) = text_of(object)
                    && text.columns.count != count
                {
                    let held = text.columns;
                    text.columns = with_columns(&held, count, gap(&held, width), width);
                }
            });
            return;
        }
        let format = self.format();
        let Some(width) = format.columns_width else {
            return;
        };
        let held = &format.layout.columns;
        let columns = with_columns(held, count, gap(held, width), width);
        if count != format.layout.columns.count || !self.selection().is_empty() {
            let layout = Layout {
                columns,
                ..format.layout
            };
            self.set_columns("Columns", layout);
        }
    }

    /// Makes the text go through its columns the other way (PXV-60), in
    /// the selected objects, in the box being edited or in the layout at the
    /// cursor.
    pub fn reverse_columns(&self) {
        let name = "Reverse Column Order";
        if self.story().is_none() && self.has_selected_objects() {
            // They all go the way that the first one takes.
            let to = !self.columns_at_selection().reversed;
            self.set_each_object(name, |object, _| {
                if let Some(text) = object.text_box_mut() {
                    text.columns.reversed = to;
                }
            });
            return;
        }
        let mut layout = self.format().layout;
        layout.columns.reversed = !layout.columns.reversed;
        self.set_layout(name, layout);
    }

    /// The columns, side by side, that the text at the selection goes through,
    /// or that of the first of the selected objects that holds text. Those of
    /// vertical text are one below the other, and count as one.
    fn columns_at_selection(&self) -> Columns {
        let state = self.state.borrow();
        let document = Self::main_document(&state);
        if document.page_setup().turns_text() {
            return Columns::ONE;
        }
        let object = state
            .text_object()
            .and_then(|id| document.objects().get(id));
        if let Some(object) = object {
            let text = object.text_box().filter(|text| !text.top_to_bottom);
            return text.map(|text| text.columns).unwrap_or_default();
        }
        if state.story.is_some() || !state.objects.is_empty() {
            return Columns::ONE;
        }
        let (start, _) = state.selection.ordered();
        document.layout_at(start.paragraph).1.columns
    }

    /// Whether the text at the selection goes through columns that can go
    /// the other way: more than one, side by side.
    pub fn can_reverse_columns(&self) -> bool {
        self.columns_at_selection().count > 1
    }

    /// Gives the columns of a layout to the selected paragraphs of the
    /// body, between layout breaks, as Pages 15 does (PXV-12), or to the
    /// layout at the cursor when nothing is selected.
    pub fn set_columns(&self, name: &str, layout: Layout) {
        let (start, end) = self.selection().ordered();
        if start == end || self.story().is_some() {
            self.set_layout(name, layout);
            return;
        }
        // A selection that ends at the start of a paragraph stops before it.
        let last = if end.offset == 0 && end.paragraph > start.paragraph {
            end.paragraph - 1
        } else {
            end.paragraph
        };
        let columns = layout.columns;
        self.format_edit(name, move |edit| {
            edit.set_columns_between(start.paragraph, last, columns)
        });
    }

    /// Sets what fills the pages of the section at the cursor, as one
    /// action of the history (W098).
    pub fn set_section_background(&self, fill: Option<desk_model::Fill>) {
        // While the page templates are edited, that of the template of
        // the page in sight (B-091).
        if self.editing_page_templates() {
            // A page without a template has no background to keep.
            if let Some(name) = self.edited_page_template() {
                self.format_edit("Background", move |edit| {
                    edit.set_page_template_background(&name, fill)
                });
            }
            return;
        }
        let (start, _) = self.selection().ordered();
        self.format_edit("Background", move |edit| {
            let section = edit.document().section_key(start.paragraph);
            edit.set_section_background(section, fill)
        });
    }

    /// Changes the section that the cursor is in, as one action of the
    /// history.
    pub fn set_section(&self, name: &str, section: Section) {
        let (start, _) = self.selection().ordered();
        self.format_edit(name, move |edit| {
            let document = edit.document();
            match document.section_at(start.paragraph) {
                (None, _) => {
                    let setup = PageSetup {
                        section,
                        ..*document.page_setup()
                    };
                    edit.set_page_setup(setup)
                }
                (Some(index), _) => {
                    let paragraph = document.body().get(index).expect("the paragraph is there");
                    let layout = *paragraph
                        .attrs()
                        .start
                        .clone()
                        .flatten()
                        .expect("a section starts there")
                        .layout();
                    let at = desk_model::Position::new(paragraph.id(), 0);
                    edit.set_paragraph_attrs(
                        at,
                        at,
                        &ParaAttrs {
                            start: Some(Some(Arc::new(Start::Section(section, layout)))),
                            ..ParaAttrs::default()
                        },
                    )
                }
            }
        });
    }

    /// Changes the page setup, as one action of the history.
    pub fn set_page_setup(&self, name: &str, setup: PageSetup) {
        self.format_edit(name, move |edit| edit.set_page_setup(setup));
    }

    /// Changes the margins of the page, as one action of the history
    /// (FMT-18). With `keep_indents`, how far each edge of the text moved
    /// in, in points, the paragraphs of the selection change their indents
    /// so that they stay where they are on the page.
    pub fn set_margins(
        &self,
        name: &str,
        setup: desk_model::PageSetup,
        keep_indents: Option<(f64, f64)>,
    ) {
        let ranges = self.ranges();
        self.format_edit(name, move |edit| {
            edit.set_page_setup(setup)?;
            let Some((left, right)) = keep_indents else {
                return Ok(());
            };
            for (start, end) in ranges {
                let document = edit.document();
                let from = at_spot(document, start)?;
                let to = at_spot(document, end)?;
                for (id, _) in document.paragraph_ranges(from, to)? {
                    let paragraph = edit.document().paragraph(id)?;
                    let format = edit
                        .document()
                        .styles()
                        .resolve_paragraph(paragraph.style(), paragraph.attrs());
                    let indent = |value: Length, shift: f64| {
                        Length::from_pt((value.to_pt() - shift).max(0.0))
                    };
                    let at = desk_model::Position::new(id, 0);
                    edit.set_paragraph_attrs(
                        at,
                        at,
                        &ParaAttrs {
                            left_indent: Some(indent(format.left_indent, left)),
                            right_indent: Some(indent(format.right_indent, right)),
                            ..ParaAttrs::default()
                        },
                    )?;
                }
            }
            Ok(())
        });
    }
}
