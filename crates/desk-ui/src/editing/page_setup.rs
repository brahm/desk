// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The layout, the section and the page at the cursor (EST-08, EST-09).

use std::sync::Arc;

use desk_model::{Layout, Length, PageSetup, ParaAttrs, Section, Start};

use super::{TextEditor, at_spot};

impl TextEditor {
    /// Changes the layout that the cursor is in, as one action of the
    /// history.
    pub fn set_layout(&self, name: &str, layout: Layout) {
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
