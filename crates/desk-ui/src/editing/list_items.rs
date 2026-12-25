// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The items of a list that are dragged and that change their level (LST-02).

use desk_layout::Turn;
use desk_model::table::Area;
use desk_model::{Document, Length, NodeId, ObjectKind, Story};
use gtk::glib;

use crate::layout_pane::layout_width;
use crate::text_nav::{self, Spot};

use super::objects::find;
use super::{TextEditor, at_spot};

/// What an indent leaves of the column at least, as in Pages 15.4.
const MIN_COLUMN: Length = Length::from_points(18);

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

/// Whether a paragraph is an item of a list.
pub(super) fn in_list(document: &Document, paragraph: desk_model::NodeId) -> bool {
    let Ok(paragraph) = document.paragraph(paragraph) else {
        return false;
    };
    let styles = document.styles();
    styles.in_list(&styles.resolve_paragraph(paragraph.style(), paragraph.attrs()))
}

/// The room for the text in each column of some cells, in points.
fn columns_of(document: &Document, cells: &[(NodeId, Area)]) -> Vec<f64> {
    let objects = document.objects();
    let widths = |&(id, area): &(NodeId, Area)| {
        let table = match &objects.get(id)?.kind {
            ObjectKind::Table(table) => table.clone(),
            _ => return None,
        };
        let width = move |(row, col)| {
            let sides = table.inset(row, col) * 2;
            f64::from(table.width(col).saturating_sub(sides)) / 1000.0
        };
        Some(area.cells().map(width).collect::<Vec<_>>())
    };
    cells.iter().filter_map(widths).flatten().collect()
}

impl TextEditor {
    /// Selects the text of the list item whose label is at a point of the
    /// window, from where a drag moves it to another place or level
    /// (LST-02). False when no label is there.
    pub(super) fn press_list_label(&self, x: f64, y: f64) -> bool {
        let Some((page, px, py)) = self.view.page_at(x, y) else {
            return false;
        };
        let found = text_nav::label_at(&self.state.borrow().layout, page, px, py);
        let Some(paragraph) = found else {
            return false;
        };
        let snapshot = self.state.borrow().editor.snapshot();
        self.select(text_nav::paragraph_at(&snapshot, Spot::new(paragraph, 0)));
        let (_, from, _) = self.along_lines(page, px, py);
        let mut state = self.state.borrow_mut();
        let label = state
            .layout
            .pages
            .get(page)
            .and_then(|p| p.lines.iter().find(|l| l.paragraph == paragraph))
            .and_then(|l| l.line.label.as_ref())
            .map_or(0.0, |label| f64::from(label.start));
        let level = state.editor.document().list_level(paragraph).unwrap_or(0);
        state.typing = false;
        state.drag_from = None;
        state.item_drag = Some(ItemDrag {
            paragraph,
            from,
            label,
            level,
            target: None,
        });
        true
    }

    /// A point of a page as the lines nearest to it are laid out, and how
    /// they are turned on the page (PXV-41).
    fn along_lines(&self, page: usize, x: f64, y: f64) -> (Option<Turn>, f64, f64) {
        let turn = text_nav::turn_at(&self.state.borrow().layout, page, x, y);
        let (x, y) = turn.map_or((x, y), |turn| {
            let (x, y) = turn.laid_out(x as f32, y as f32);
            (f64::from(x), f64::from(y))
        });
        (turn, x, y)
    }

    /// Shows where a list item dragged by its label to a point of the
    /// window would go, and at which level: a level for each step of the
    /// indent of a level that the pointer moved sideways, at most one
    /// deeper than the item it would follow (PXV-11).
    pub(super) fn drag_list_item(&self, drag: ItemDrag, x: f64, y: f64) {
        const STEP: f64 = 18.0;
        let Some((page, px, py)) = self.view.page_at(x, y) else {
            return;
        };
        let (turn, px, py) = self.along_lines(page, px, py);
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
            text_nav::list_drop_at(&state.layout, page, turn, py).map(|drop| {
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
            turn,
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

    /// Moves the selected paragraphs, or the texts of the selected objects,
    /// one step in, or out when `out`: Increase and Decrease Indent (FMT-18,
    /// LST-02).
    pub fn indent(&self, out: bool) {
        let widest = self.column_width() - MIN_COLUMN;
        self.format_ranges("Indent", |edit, from, to| {
            edit.indent_paragraphs(from, to, out, widest)
        });
    }

    /// The width of the narrowest column of the text that a command of
    /// paragraphs changes: that of the box being edited, those of the
    /// selected objects and cells, or that of the body. A box as wide as its text
    /// counts as it can get.
    fn column_width(&self) -> Length {
        let format = self.format();
        let across = layout_width(&format.setup, &format.layout);
        let columns = format.layout.columns.spans(across);
        let cells = match self.shown_cells().zip(self.table_shown(true)) {
            Some((cells, (_, area))) if self.types_in_cell() => vec![(cells.id, area)],
            _ => self.formatted_cells(),
        };
        let state = self.state.borrow();
        let layout = Self::main_layout(&state);
        let objects = match state.story.as_ref().map(|mode| mode.story) {
            Some(Story::TextBox(id) | Story::Caption { object: id, .. }) => vec![id],
            Some(Story::Note(_) | Story::Margin { .. } | Story::Cell { .. }) => Vec::new(),
            None => state.objects.clone(),
        };
        let boxes = objects
            .iter()
            .filter_map(|&id| find(layout, id))
            .flat_map(|(_, placed)| desk_layout::text_columns(&placed.into_owned().widened()))
            .map(|(_, width)| f64::from(width))
            .chain(columns_of(Self::main_document(&state), &cells))
            .reduce(f64::min);
        let body = columns
            .iter()
            .map(|(_, width)| *width)
            .fold(across, f64::min);
        Length::from_pt(boxes.unwrap_or(body))
    }

    /// Whether Decrease Indent has something to move.
    pub fn can_outdent(&self) -> bool {
        let styles = self.styles();
        // The window asks at each change of the selection, and the whole
        // format is made only for the texts of objects.
        if !self.state.borrow().objects.is_empty() {
            let format = self.format();
            let mut paragraphs = format.texts.iter().map(|text| &text.paragraph);
            return styles.can_outdent(&format.paragraph)
                || paragraphs.any(|p| styles.can_outdent(p));
        }
        let ranges = self.ranges();
        let state = self.state.borrow();
        let document = state.editor.document();
        ranges.into_iter().any(|(start, end)| {
            let (Ok(from), Ok(to)) = (at_spot(document, start), at_spot(document, end)) else {
                return false;
            };
            let paragraphs = document.paragraph_ranges(from, to).unwrap_or_default();
            // Paragraphs that look like the one before are not resolved again.
            let mut last = None;
            paragraphs.iter().any(|(id, _)| {
                document.paragraph(*id).is_ok_and(|p| {
                    let look = (p.style(), p.attrs());
                    last != Some(look) && {
                        last = Some(look);
                        styles.can_outdent(&styles.resolve_paragraph(look.0, look.1))
                    }
                })
            })
        })
    }
}
