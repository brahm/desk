// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the More tab of the text has beside the link and the hyphens:
//! Pagination and Breaks, where a paragraph may be cut by the end of a
//! page (EST-05), and Following Paragraph, the style of the paragraph that
//! Return starts (STY-07).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use desk_model::{ParaAttrs, ParaFormat, StyleFamily, StyleId, Styles};

use crate::editing::Format;
use crate::fill_rows::combo;
use crate::formatting::EditorOf;
use crate::i18n::tr;
use crate::rows;

/// A switch of Pagination and Breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Break {
    KeepLines,
    KeepWithNext,
    NewPage,
    Widows,
}

impl Break {
    const ALL: [Self; 4] = [
        Self::KeepLines,
        Self::KeepWithNext,
        Self::NewPage,
        Self::Widows,
    ];

    fn name(self) -> String {
        match self {
            Self::KeepLines => tr("Keep Lines on the Same Page"),
            Self::KeepWithNext => tr("Keep with Next Paragraph"),
            Self::NewPage => tr("Start Paragraph on a New Page"),
            Self::Widows => tr("Prevent Widow and Orphan Lines"),
        }
    }

    fn is_on(self, paragraph: &ParaFormat) -> bool {
        match self {
            Self::KeepLines => paragraph.keep_lines_together,
            Self::KeepWithNext => paragraph.keep_with_next,
            Self::NewPage => paragraph.page_break_before,
            Self::Widows => paragraph.widow_control,
        }
    }

    fn set(self, on: bool) -> ParaAttrs {
        let (on, attrs) = (Some(on), ParaAttrs::default());
        match self {
            Self::KeepLines => ParaAttrs {
                keep_lines_together: on,
                ..attrs
            },
            Self::KeepWithNext => ParaAttrs {
                keep_with_next: on,
                ..attrs
            },
            Self::NewPage => ParaAttrs {
                page_break_before: on,
                ..attrs
            },
            Self::Widows => ParaAttrs {
                widow_control: on,
                ..attrs
            },
        }
    }
}

/// The styles that may follow a paragraph style, none for the same one,
/// with their names; and the place of the one that does.
pub fn following(styles: &Styles, id: StyleId) -> (Vec<Option<StyleId>>, Vec<String>, u32) {
    let next = styles.paragraph(id).and_then(|style| style.next);
    let mut choices = vec![None];
    let mut names = vec![tr("Same Style")];
    for other in crate::style_looks::sorted(styles, StyleFamily::Paragraph) {
        if other.id() != id {
            choices.push(Some(other.id()));
            names.push(crate::style_looks::shown(&other));
        }
    }
    let place = next.and_then(|next| choices.iter().position(|c| *c == Some(next)));
    (choices, names, place.unwrap_or(0) as u32)
}

/// The two groups.
pub struct MoreGroups {
    breaks: rows::Group,
    switches: [rows::SwitchRow; 4],
    following: rows::Group,
    next: rows::ComboRow,
    /// The names in the menu, the styles they are of, and the style of the
    /// paragraph.
    names: RefCell<Vec<String>>,
    choices: RefCell<Vec<Option<StyleId>>>,
    style: Cell<Option<StyleId>>,
    editor: EditorOf,
    updating: Cell<bool>,
}

impl MoreGroups {
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let breaks = rows::Group::builder()
            .title(tr("Pagination and Breaks"))
            .build();
        let switches = Break::ALL.map(|kind| {
            let row = rows::SwitchRow::builder().title(kind.name()).build();
            breaks.add(&row);
            row
        });
        let following = rows::Group::builder()
            .title(tr("Following Paragraph"))
            .build();
        let next = combo(&tr("Paragraph Style"), &[]);
        following.add(&next);
        let this = Rc::new(Self {
            breaks,
            switches,
            following,
            next,
            names: RefCell::new(Vec::new()),
            choices: RefCell::new(Vec::new()),
            style: Cell::new(None),
            editor,
            updating: Cell::new(false),
        });
        for (kind, row) in Break::ALL.into_iter().zip(&this.switches) {
            let weak = Rc::downgrade(&this);
            row.connect_active_notify(move |row| {
                if let Some(this) = weak.upgrade().filter(|this| !this.updating.get())
                    && let Some(editor) = (this.editor)()
                {
                    editor.set_paragraph_attrs("Pagination and Breaks", &kind.set(row.is_active()));
                }
            });
        }
        let weak = Rc::downgrade(&this);
        this.next.connect_selected_notify(move |row| {
            if let Some(this) = weak.upgrade().filter(|this| !this.updating.get()) {
                this.set_next(row.selected());
            }
        });
        this
    }

    /// Pagination and Breaks, then Following Paragraph.
    pub fn groups(&self) -> [&rows::Group; 2] {
        [&self.breaks, &self.following]
    }

    fn set_next(&self, place: u32) {
        let next = self.choices.borrow().get(place as usize).copied();
        if let (Some(editor), Some(id), Some(next)) = ((self.editor)(), self.style.get(), next) {
            let set = editor.style_edit(&tr("Following Paragraph Style"), |edit, _, _| {
                edit.set_next_style(id, next)
            });
            if set.is_err() {
                self.next.error_bell();
                self.show(&editor.format());
            }
        }
    }

    /// Shows the paragraph at the selection.
    pub fn show(&self, format: &Format) {
        self.updating.set(true);
        for (kind, row) in Break::ALL.into_iter().zip(&self.switches) {
            row.set_active(kind.is_on(&format.paragraph));
            row.set_different(format.paragraphs_differ(|t| kind.is_on(&t.paragraph)));
        }
        self.style.set(format.style);
        self.next.set_sensitive(format.style.is_some());
        if let (Some(editor), Some(id)) = ((self.editor)(), format.style) {
            let (choices, names, place) = following(&editor.styles(), id);
            *self.choices.borrow_mut() = choices;
            if *self.names.borrow() != names {
                let items: Vec<&str> = names.iter().map(String::as_str).collect();
                self.next.set_model(Some(&gtk::StringList::new(&items)));
                *self.names.borrow_mut() = names;
            }
            self.next.set_selected(place);
        }
        self.updating.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::Document;

    /// B-125-text-panes AC-17 (PS-0402 to PS-0405): each switch sets the
    /// paragraph and shows what it has, and Undo brings it back.
    #[test]
    fn est_05_the_switches_set_where_a_paragraph_is_cut() {
        crate::with_gtk(|| {
            let view = crate::DocumentView::new();
            let editor = crate::editing::TextEditor::new(&view, Document::new_word_processing());
            let held = editor.clone();
            let pane = MoreGroups::new(Rc::new(move || Some(held.clone())));
            let states = || {
                pane.show(&editor.format());
                pane.switches.each_ref().map(|row| row.is_active())
            };
            let first = states();
            for (i, kind) in Break::ALL.into_iter().enumerate() {
                pane.switches[i].set_active(!first[i]);
                assert_eq!(
                    kind.is_on(&editor.format().paragraph),
                    !first[i],
                    "{kind:?}"
                );
                let mut turned = first;
                turned[i] = !first[i];
                assert_eq!(states(), turned, "{kind:?}");
                editor.undo();
                assert_eq!(states(), first, "{kind:?}");
            }
        });
    }

    /// B-125-text-panes AC-18 (PS-0408): the menu has the other styles, and
    /// Return starts a paragraph of the one chosen.
    #[test]
    fn sty_07_the_style_of_the_next_paragraph_is_chosen() {
        crate::with_gtk(|| {
            let view = crate::DocumentView::new();
            let mut document = Document::new_word_processing();
            document.add_basic_styles();
            let editor = crate::editing::TextEditor::new(&view, document);
            editor.replace_selection("Typing", "Text");
            let held = editor.clone();
            let pane = MoreGroups::new(Rc::new(move || Some(held.clone())));
            pane.show(&editor.format());
            let own = editor.format().style.unwrap();
            assert_eq!(pane.next.selected(), 0);
            assert_eq!(pane.names.borrow()[0], tr("Same Style"));
            assert!(!pane.choices.borrow().contains(&Some(own)));
            let other = pane.choices.borrow()[2].unwrap();
            pane.next.set_selected(2);
            pane.show(&editor.format());
            assert_eq!(pane.next.selected(), 2);
            editor.split();
            assert_eq!(editor.format().style, Some(other));
            // The menu is of the style at the cursor.
            pane.show(&editor.format());
            assert_eq!(pane.style.get(), Some(other));
            editor.undo();
            pane.show(&editor.format());
            pane.next.set_selected(0);
            assert_eq!(editor.styles().paragraph(own).unwrap().next, None);
        });
    }
}
