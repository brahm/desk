// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The items of a list that are dragged and that change their level (LST-02).

use desk_model::Document;
use gtk::glib;

use crate::text_nav::{self, Spot};

use super::{TextEditor, at_spot};

/// A drag of a list item by its label (LST-02, PXV-11).
#[derive(Clone, Copy, Debug)]
pub(super) struct ItemDrag {
    /// The paragraph of the item.
    pub(super) paragraph: usize,
    /// Where the drag started across its page.
    pub(super) from: f64,
    /// Where its label starts, from the left of its column.
    pub(super) label: f64,
    /// Its level when the drag started.
    pub(super) level: u8,
    /// The paragraph it goes before, and its level there, once the drag
    /// has moved.
    pub(super) target: Option<(usize, u8)>,
}

/// Whether a paragraph is an item of a list: its list style has a label at
/// its level.
pub(super) fn in_list(document: &Document, paragraph: desk_model::NodeId) -> bool {
    let Ok(paragraph) = document.paragraph(paragraph) else {
        return false;
    };
    let styles = document.styles();
    let format = styles.resolve_paragraph(paragraph.style(), paragraph.attrs());
    format
        .list_style
        .and_then(|id| styles.list(id))
        .is_some_and(|list| list.level(format.list_level).label.is_some())
}

impl TextEditor {
    /// Shows where a list item dragged by its label to a point of the
    /// window would go, and at which level: a level for each step of the
    /// indent of a level that the pointer moved sideways, at most one
    /// deeper than the item it would follow (PXV-11).
    pub(super) fn drag_list_item(&self, drag: ItemDrag, x: f64, y: f64) {
        const STEP: f64 = 18.0;
        let Some((page, px, py)) = self.view.page_at(x, y) else {
            return;
        };
        let found = {
            let state = self.state.borrow();
            let document = state.editor.document();
            // From right to left, deeper levels are further left (W071).
            let rtl = document.body().get(drag.paragraph).is_some_and(|p| {
                document
                    .styles()
                    .resolve_paragraph(p.style(), p.attrs())
                    .direction
                    .is_rtl()
            });
            let sideways = if rtl { drag.from - px } else { px - drag.from };
            text_nav::list_drop_at(&state.layout, page, py).map(|drop| {
                let wanted = i32::from(drag.level) + (sideways / STEP).round() as i32;
                let level =
                    text_nav::list_drop_level(document, drag.paragraph, drop.before, wanted);
                let indent = |level: u8| {
                    let p = document.body().get(drag.paragraph)?;
                    let styles = document.styles();
                    let format = styles.resolve_paragraph(p.style(), p.attrs());
                    let style = styles.list(format.list_style?)?;
                    Some(style.level(level).label_indent.to_pt())
                };
                let shift = indent(level).zip(indent(drag.level)).map_or(
                    f64::from(i32::from(level) - i32::from(drag.level)) * STEP,
                    |(to, from)| to - from,
                );
                let shift = if rtl { -shift } else { shift };
                (drop, level, drop.left + drag.label + shift)
            })
        };
        let Some((drop, level, at)) = found else {
            return;
        };
        self.state.borrow_mut().item_drag = Some(ItemDrag {
            target: Some((drop.before, level)),
            ..drag
        });
        self.view.set_list_drop(Some(crate::view::ListDropMark {
            page,
            at: (at, drop.y),
            right: drop.right,
        }));
    }

    /// Puts a list item dragged by its label where the drag showed, and
    /// keeps its text selected (PXV-11).
    pub(super) fn end_item_drag(&self) {
        let Some(drag) = self.state.borrow_mut().item_drag.take() else {
            return;
        };
        self.view.set_list_drop(None);
        if let Some((before, level)) = drag.target {
            self.move_list_item(drag.paragraph, before, level);
        }
    }

    /// Moves a list item, with the items under it, before paragraph
    /// `before` and to `level`, as one action, and selects its text
    /// (PXV-11).
    pub fn move_list_item(&self, index: usize, before: usize, level: u8) {
        let selection = self.selection();
        let depth = self.state.borrow().editor.recorded();
        let result = self
            .state
            .borrow_mut()
            .editor
            .edit("Move", |edit| edit.move_list_item(index, before, level));
        self.state.borrow_mut().typing = false;
        match result {
            // A drop where the item was, at its level, changes nothing.
            Ok(_) if self.state.borrow().editor.recorded() == depth => {}
            Ok(moved) => {
                let after = text_nav::paragraph_at(
                    self.state.borrow().editor.document(),
                    Spot::new(moved.start, 0),
                );
                self.state.borrow_mut().record(selection, after);
                self.after_change(after);
            }
            Err(error) => glib::g_warning!("desk", "cannot move: {error}"),
        }
    }

    /// Moves the selected items of lists `by` levels, with the items
    /// under them when `children` is true (LST-02). Returns false when
    /// the selection is not in a list, for Tab to insert a tab.
    pub fn change_list_level(&self, by: i32, children: bool) -> bool {
        let (start, _) = self.selection().ordered();
        let listed = {
            let state = self.state.borrow();
            let document = state.editor.document();
            at_spot(document, start).is_ok_and(|at| in_list(document, at.paragraph))
        };
        if listed {
            self.format_ranges("List Level", |edit, from, to| {
                edit.change_list_level(from, to, by, children)
            });
        }
        listed
    }
}
