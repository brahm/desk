// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Typing in the text of a cell, on the page, in its look
//! (B-317-text-of-cells AC-8 to AC-12).
//!
//! The cell is a story: the editor edits a copy of the document whose body
//! is the text of the cell, with every tool of the text. Each change goes
//! to the cell in the document, where a save finds it, while the other
//! cells show the values from before until the cursor leaves. The table is
//! then selected again, with its cell.

use std::sync::Arc;

use desk_layout::{DocumentLayout, EditedCell};
use desk_model::table::{Area, Cell, Content, Step};
use desk_model::{Document, Editor, Length, NodeId, ObjectKind, RichText, Story, Table};
use gtk::gdk;

use super::objects::find;
use super::tables::{CellSelection, shows_cells, typed_link};
use super::{Selection, State, TextEditor};
use crate::text_nav;

/// The name of the visit to a cell in the history.
pub(super) const TYPING: &str = "Typing";

/// The cell whose text is being edited.
pub(super) struct CellVisit {
    /// The cell before anything was typed in it.
    was: Cell<RichText>,
    /// Whether what is typed takes the place of what it held: the arrows
    /// then leave the cell.
    over: bool,
    /// What the layout shows of it.
    shown: Arc<EditedCell>,
}

impl CellVisit {
    /// The visit to a cell of a table, before anything is typed.
    pub(super) fn new(document: &Document, id: NodeId, (row, col): (u32, u32)) -> Option<Self> {
        let table = table_in(document, id)?;
        let was = table.get(row, col)?.clone();
        let locale = document.locale();
        let values = document.table_values(table, desk_model::table::now(), &locale);
        let numeric = table.shown(&values, row, col, &locale).numeric;
        let text = match &was.content {
            Content::Text(text) => text.clone(),
            Content::Formula(_) => RichText::Plain(String::new()),
            _ => RichText::Plain(table.source_text(row, col, &locale)),
        };
        Some(Self {
            was,
            over: false,
            shown: Arc::new(EditedCell {
                table: id,
                cell: (row, col),
                text,
                values,
                numeric,
            }),
        })
    }

    /// The cell, as selected cells are.
    pub(super) fn cells(&self) -> CellSelection {
        CellSelection {
            id: self.shown.table,
            anchor: self.shown.cell,
            focus: self.shown.cell,
        }
    }

    /// Writes the text of the copy in the cell of the document, in place of
    /// what the visit, begun at `depth`, wrote before: the history keeps one
    /// table for it, and none when the text is again what it was.
    pub(super) fn write(
        &mut self,
        main: &mut Editor,
        depth: &mut u64,
        copy: &Document,
    ) -> Result<(), desk_model::ModelError> {
        main.discard_since(*depth)?;
        *depth = main.recorded();
        let (id, cell) = (self.shown.table, self.shown.cell);
        let was = &self.was;
        let text = main.edit(TYPING, |edit| {
            edit.type_cell(id, cell, was, copy, |text| {
                Some((typed_link(text)?, crate::preferences::get().link_style))
            })
        })?;
        self.shown = Arc::new(EditedCell {
            text,
            ..(*self.shown).clone()
        });
        Ok(())
    }

    /// Lays out the document with the text of the cell as it is typed: the
    /// cell alone, unless its row takes another height.
    pub(super) fn lay_out(
        &self,
        screen: Option<(f64, f64)>,
        main: &mut Editor,
        depth: u64,
        layout: &mut DocumentLayout,
    ) {
        let id = self.shown.table;
        if self.lay_out_cell(main.document(), layout) {
            fit(main, depth, layout, id);
            return;
        }
        let again = |document: &Document| {
            desk_layout::with_edited_cell(self.shown.clone(), || {
                super::lay_out_in(screen, document)
            })
        };
        *layout = again(main.document());
        if fit(main, depth, layout, id) {
            *layout = again(main.document());
        }
    }

    fn lay_out_cell(&self, document: &Document, layout: &mut DocumentLayout) -> bool {
        let id = self.shown.table;
        let Some(table) = table_in(document, id) else {
            return false;
        };
        let mut objects = layout.pages.iter_mut().flat_map(|page| &mut page.objects);
        let Some(placed) = objects.find_map(|object| object.inner_mut(id)) else {
            return false;
        };
        let numbers = placed.field_values();
        let Some(laid) = &mut placed.table else {
            return false;
        };
        let done = crate::with_text_system(|system| {
            laid.retype(document, table, &self.shown, &numbers, system)
        });
        if done {
            placed.object.kind = ObjectKind::Table(table.clone());
        }
        done
    }
}

fn table_in(document: &Document, id: NodeId) -> Option<&Arc<Table>> {
    match &document.objects().get(id)?.kind {
        ObjectKind::Table(table) => Some(table),
        _ => None,
    }
}

/// Gives a table the size that it is laid out with, as part of the step that
/// typed in it since `depth`, and moves the objects near it aside as every
/// edit of cells does. Whether it had another.
fn fit(main: &mut Editor, depth: u64, layout: &DocumentLayout, id: NodeId) -> bool {
    if main.recorded() == depth {
        return false;
    }
    let size = find(layout, id).and_then(|(_, placed)| {
        let table = placed.table.as_ref()?;
        Some((table.width(), table.height()))
    });
    let Some(((width, height), mut object)) = size.zip(main.document().objects().get(id).cloned())
    else {
        return false;
    };
    let old = object.frame;
    object.frame.width = Length::from_pt(width.into());
    object.frame.height = Length::from_pt(height.into());
    if object.frame == old {
        return false;
    }
    let done = main.edit_continuing(TYPING, |edit| {
        edit.untracked(|edit| edit.replace_object(object))?;
        if crate::preferences::get().move_objects_aside {
            edit.move_aside(id, old)?;
        }
        Ok(())
    });
    if let Err(error) = &done {
        gtk::glib::g_warning!("desk", "cannot fit the table: {error}");
    }
    done.is_ok()
}

/// The lines of a cell as a page shows them.
pub(super) fn lines(
    layout: &DocumentLayout,
    id: NodeId,
    cell: (u32, u32),
) -> Option<(usize, Vec<desk_layout::PlacedLine>)> {
    let (page, placed) = find(layout, id)?;
    Some((page, placed.cell_lines(cell)?))
}

impl State {
    /// The cell whose text is being edited.
    pub(super) fn typed_cell(&self) -> Option<&CellVisit> {
        self.story.as_ref()?.cell.as_ref()
    }
}

/// Where a key that leaves a cell goes, in a table that goes from right to
/// left or not.
pub(super) fn step_of(key: gdk::Key, shift: bool, rtl: bool) -> Option<Step> {
    let (left, right) = if rtl {
        (Step::Right, Step::Left)
    } else {
        (Step::Left, Step::Right)
    };
    Some(match key {
        gdk::Key::Up | gdk::Key::KP_Up => Step::Up,
        gdk::Key::Down | gdk::Key::KP_Down => Step::Down,
        gdk::Key::Left | gdk::Key::KP_Left => left,
        gdk::Key::Right | gdk::Key::KP_Right => right,
        gdk::Key::Return | gdk::Key::KP_Enter if shift => Step::Up,
        gdk::Key::Return | gdk::Key::KP_Enter => Step::Down,
        gdk::Key::Tab | gdk::Key::KP_Tab if shift => Step::Previous,
        gdk::Key::Tab | gdk::Key::KP_Tab => Step::Next,
        gdk::Key::ISO_Left_Tab => Step::Previous,
        _ => return None,
    })
}

/// The cell of a selection that takes what is typed: that of the keyboard,
/// or the first of its merged cells.
pub(super) fn cell_to_type_in(table: &Table, area: Area, cells: CellSelection) -> (u32, u32) {
    match table.merge_at(cells.focus.0, cells.focus.1) {
        Some(_) => (area.row, area.col),
        None => cells.focus,
    }
}

impl TextEditor {
    /// The cells selected, or the one whose text is being edited.
    pub fn shown_cells(&self) -> Option<CellSelection> {
        let typed = self.state.borrow().typed_cell().map(CellVisit::cells);
        typed.or_else(|| self.selected_cells())
    }

    /// Whether the text of a cell is being edited.
    pub fn types_in_cell(&self) -> bool {
        self.state.borrow().typed_cell().is_some()
    }

    /// Edits the text of the focused cell where it is: with the cursor at the
    /// end of it, or with `typed` in place of it. A formula has its own editor.
    pub fn edit_cell(&self, typed: Option<&str>) {
        self.close_cell_editor(true);
        let Some(cells) = self.selected_cells() else {
            return;
        };
        // The cells of a locked document are not edited (W027).
        if self.refuse_if_locked() {
            return;
        }
        let Some((table, area)) = self.table_selection() else {
            return;
        };
        let (row, col) = cell_to_type_in(&table, area, cells);
        let formula = match typed {
            Some(text) => text.starts_with('='),
            None => matches!(table.cell(row, col).content, Content::Formula(_)),
        };
        if formula {
            self.edit_formula((row, col), typed);
            return;
        }
        if self.has_controls() && table.cell(row, col).format.takes_no_text() {
            return;
        }
        let shown = find(&self.state.borrow().layout, cells.id)
            .and_then(|(page, placed)| shows_cells(&placed).then_some(page));
        let Some(page) = shown else {
            return;
        };
        self.state.borrow_mut().objects.clear();
        let story = Story::Cell {
            table: cells.id,
            row,
            col,
        };
        self.enter_story(story, page, None);
        if self.story() != Some(story) {
            self.select_objects(vec![cells.id]);
            return;
        }
        if let Some(text) = typed {
            if let Some(mode) = self.state.borrow_mut().story.as_mut()
                && let Some(cell) = mode.cell.as_mut()
            {
                cell.over = true;
            }
            self.select_all();
            self.type_in_text(text);
        }
    }

    /// Edits the text of the focused cell with nothing in it, for what is
    /// pasted there. Whether it could.
    pub(super) fn edit_emptied_cell(&self) -> bool {
        self.edit_cell(Some(""));
        if let Some(mode) = self.state.borrow_mut().story.as_mut()
            && let Some(cell) = mode.cell.as_mut()
        {
            cell.over = false;
        }
        self.types_in_cell()
    }

    /// Types in the text of the cell being edited, or of the document. The
    /// first letter of a formula takes the cell to the field of formulas, and
    /// at the end of the text the value of the column that starts with it
    /// completes it (TAB-17).
    pub(super) fn type_in_text(&self, text: &str) {
        let (all, cell) = {
            let state = self.state.borrow();
            let document = state.editor.document();
            let whole = (
                text_nav::document_edge(document, false),
                text_nav::document_edge(document, true),
            );
            (
                state.selection.ordered() == whole,
                state.typed_cell().map(|visit| visit.shown.clone()),
            )
        };
        let Some(cell) = cell else {
            self.replace_selection("Typing", text);
            return;
        };
        if all && text.starts_with('=') {
            self.leave_story(None);
            self.edit_cell(Some(text));
            return;
        }
        self.replace_selection("Typing", text);
        let rest = {
            let state = self.state.borrow();
            let document = state.editor.document();
            let end = text_nav::document_edge(document, true);
            let one = document.body().len() == 1 && state.selection == Selection::cursor(end);
            let main = Self::main_document(&state);
            table_in(main, cell.table)
                .zip(document.body().get(0))
                .filter(|_| one)
                .and_then(|(table, paragraph)| {
                    let typed = paragraph.text();
                    let (row, col) = cell.cell;
                    let suggests = crate::preferences::get().cell_suggestions;
                    let whole = suggests.then(|| table.suggestion(row, col, &typed))??;
                    let rest = whole.chars().skip(typed.chars().count());
                    Some((end, rest.collect::<String>()))
                })
                .filter(|(_, rest)| !rest.is_empty() && !rest.contains('\n'))
        };
        if let Some((from, rest)) = rest {
            self.replace_selection("Typing", &rest);
            let focus = self.selection().focus;
            self.select(Selection {
                anchor: from,
                focus,
            });
        }
    }

    /// Answers a key while the text of a cell is edited: those that leave the
    /// cell, the ones that break its text, and Up and Down at its ends. Whether
    /// it took it.
    pub(super) fn cell_text_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        let (over, rtl, returns) = {
            let state = self.state.borrow();
            let Some(visit) = state.typed_cell() else {
                return false;
            };
            let document = Self::main_document(&state);
            let options = table_in(document, visit.shown.table).map(|table| &table.options);
            let returns = options.and_then(|options| options.return_moves);
            (
                visit.over,
                options.is_some_and(|options| options.right_to_left),
                returns.unwrap_or(document.sheets().is_some()),
            )
        };
        let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
        let control = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
        let alt = modifiers.contains(gdk::ModifierType::ALT_MASK);
        let free = !shift && !control && !alt;
        match key {
            gdk::Key::Escape => self.close_cell_editor(false),
            gdk::Key::Return | gdk::Key::KP_Enter if alt && shift => {
                return self.handle_key(key, gdk::ModifierType::SHIFT_MASK);
            }
            gdk::Key::Return | gdk::Key::KP_Enter if alt || (control && shift) => {
                if !self.refuse_if_locked() {
                    self.split();
                }
            }
            gdk::Key::Return | gdk::Key::KP_Enter if control => self.close_cell_editor(true),
            gdk::Key::Tab | gdk::Key::KP_Tab if control && !shift => {
                self.replace_selection("Typing", "\t");
            }
            // A new line, as in the text of a page.
            gdk::Key::Return | gdk::Key::KP_Enter if !returns => return false,
            gdk::Key::Return
            | gdk::Key::KP_Enter
            | gdk::Key::Tab
            | gdk::Key::KP_Tab
            | gdk::Key::ISO_Left_Tab
                if !control && !alt =>
            {
                self.leave_cell(step_of(key, shift, rtl));
            }
            // Right accepts the word that completes the text, and the other
            // arrows leave with it.
            gdk::Key::Right | gdk::Key::KP_Right if !self.selection().is_empty() => return false,
            gdk::Key::Up
            | gdk::Key::KP_Up
            | gdk::Key::Down
            | gdk::Key::KP_Down
            | gdk::Key::Left
            | gdk::Key::KP_Left
            | gdk::Key::Right
            | gdk::Key::KP_Right
                if over && free =>
            {
                self.leave_cell(step_of(key, shift, rtl));
            }
            gdk::Key::Up | gdk::Key::KP_Up | gdk::Key::Down | gdk::Key::KP_Down if free => {
                let before = self.selection();
                self.handle_key(key, modifiers);
                if self.selection() == before {
                    let down = matches!(key, gdk::Key::Down | gdk::Key::KP_Down);
                    let edge = text_nav::document_edge(self.state.borrow().editor.document(), down);
                    self.select(Selection::cursor(edge));
                }
            }
            _ => return false,
        }
        true
    }

    /// Answers the keys of a new line and of a tab in the text of a cell that
    /// the window has for something else: Alt+Return opens Document Info and
    /// Ctrl+Tab goes to the next tab. Whether it took the key.
    pub(crate) fn breaks_cell_text(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        let held = modifiers & gtk::accelerator_get_default_mod_mask();
        let breaks = match key {
            gdk::Key::Return | gdk::Key::KP_Enter => held == gdk::ModifierType::ALT_MASK,
            gdk::Key::Tab | gdk::Key::KP_Tab => held == gdk::ModifierType::CONTROL_MASK,
            _ => false,
        };
        breaks && self.cell_text_key(key, modifiers)
    }

    /// Leaves the text of the cell, which is selected again, and goes on from
    /// it as a key says.
    fn leave_cell(&self, step: Option<Step>) {
        self.close_cell_editor(true);
        if let (Some(step), Some(cells)) = (step, self.selected_cells()) {
            self.move_cells(cells, step, false);
        }
    }

    /// Leaves the cell being edited, as [`Self::close_cell_editor`], for a
    /// change of its table that follows at once and says what it changed. The
    /// panes read the values of their rows for it first, so they show what is
    /// selected only after it.
    pub(crate) fn leave_cell_for_change(&self) {
        self.finish_formula();
        if !self.types_in_cell() {
            return;
        }
        if let Some(body) = self.leave_story_quietly() {
            self.state.borrow_mut().selection = body;
        }
        let weak = self.downgrade();
        gtk::glib::idle_add_local_once(move || {
            if let Some(this) = weak.upgrade() {
                this.show_pages();
                this.show_cells();
                this.selection_changed();
            }
        });
    }

    /// Puts the cell being edited back as it was before.
    pub(super) fn restore_cell(&self) {
        if let Some(mode) = self.state.borrow_mut().story.as_mut()
            && mode.cell.is_some()
        {
            if let Err(error) = mode.main.discard_since(mode.depth) {
                gtk::glib::g_warning!("desk", "cannot put the cell back: {error}");
            }
            mode.depth = mode.main.recorded();
        }
    }

    /// Whether a point of a page is in the cell being edited.
    pub(super) fn in_typed_cell(&self, page: usize, x: f32, y: f32) -> bool {
        let state = self.state.borrow();
        let Some(visit) = state.typed_cell() else {
            return false;
        };
        find(&state.layout, visit.shown.table).is_some_and(|(on, placed)| {
            let (x, y) = placed.to_frame(x, y);
            let cell = placed.table.as_ref().and_then(|table| table.cell_at(x, y));
            on == page && cell == Some(visit.shown.cell)
        })
    }
}

/// Lays out the document as it is once the cursor has left a cell, with the
/// table as tall as its formulas now make it.
pub(super) fn settle(
    screen: Option<(f64, f64)>,
    main: &mut Editor,
    depth: u64,
    id: NodeId,
) -> DocumentLayout {
    let mut layout = super::lay_out_in(screen, main.document());
    if fit(main, depth, &layout, id) {
        layout = super::lay_out_in(screen, main.document());
    }
    layout
}

#[cfg(test)]
pub(super) mod tests {
    use desk_model::table::CellText;
    use gtk::prelude::*;

    use desk_model::{CharAttrs, FontWeight, Position, Rgba, StyleFamily};

    use super::*;
    use crate::editing::surfaces_test::{last, on_every_surface};
    use crate::preferences::{Preferences, with_changed};

    pub(in crate::editing) const NONE: gdk::ModifierType = gdk::ModifierType::empty();
    const SHIFT: gdk::ModifierType = gdk::ModifierType::SHIFT_MASK;
    pub(in crate::editing) const CONTROL: gdk::ModifierType = gdk::ModifierType::CONTROL_MASK;

    /// Presses a key as the keyboard of the document does.
    pub(in crate::editing) fn press(editor: &TextEditor, key: gdk::Key, held: gdk::ModifierType) {
        let taken = editor.bar_key(key)
            || editor.cell_text_key(key, held)
            || editor.table_key(key, held)
            || editor.object_key(key, held)
            || editor.handle_key(key, held);
        assert!(taken, "{key:?}");
    }

    /// Goes from the cell to the one below or above it. Return does it on a
    /// sheet; elsewhere it writes a new line, and Ctrl+Return leaves the text.
    fn enter(editor: &TextEditor, arrow: gdk::Key) {
        if editor.is_spreadsheet() {
            let up = arrow == gdk::Key::Up;
            press(editor, gdk::Key::Return, if up { SHIFT } else { NONE });
            return;
        }
        if editor.types_in_cell() {
            press(editor, gdk::Key::Return, CONTROL);
        }
        press(editor, arrow, NONE);
    }

    pub(in crate::editing) fn write(editor: &TextEditor, text: &str) {
        for letter in text.chars() {
            editor.type_text(letter.encode_utf8(&mut [0; 4]));
        }
    }

    pub(in crate::editing) fn cell(
        editor: &TextEditor,
        id: NodeId,
        row: u32,
        col: u32,
    ) -> Cell<RichText> {
        editor.table_of(id).unwrap().cell(row, col).clone()
    }

    /// How long the text is that the page draws in a cell.
    fn drawn(editor: &TextEditor, id: NodeId, at: (u32, u32)) -> usize {
        let state = editor.state.borrow();
        let (_, lines) = lines(TextEditor::main_layout(&state), id, at).unwrap();
        lines.iter().map(|line| line.line.range.len()).sum()
    }

    pub(in crate::editing) fn with_table(
        test: impl Fn(&TextEditor, NodeId) + Send + std::panic::UnwindSafe + 'static,
    ) {
        crate::with_gtk(move || on_every_table(test));
    }

    fn on_every_table(test: impl Fn(&TextEditor, NodeId)) {
        on_every_surface(|editor, _| {
            // The field of a formula opens only in a window.
            let window = gtk::Window::builder().child(editor.view.widget()).build();
            window.present();
            editor.insert_table();
            let id = last(editor);
            editor.select_cell(id, (1, 1));
            test(editor, id);
            window.destroy();
        });
    }

    #[test]
    fn b317_ac8_ac10_a_letter_goes_in_the_text_of_the_cell() {
        with_table(|editor, id| {
            write(editor, "Rent");
            assert!(editor.types_in_cell());
            assert_eq!(drawn(editor, id, (1, 1)), 4);
            // A save in the middle finds the text.
            assert_eq!(cell(editor, id, 1, 1).content, Content::Text("Rent".into()));
            enter(editor, gdk::Key::Down);
            assert_eq!(editor.selected_cells().unwrap().focus, (2, 1));
            // Typed over a cell, an arrow leaves it.
            write(editor, "Food");
            press(editor, gdk::Key::Right, NONE);
            assert_eq!(editor.selected_cells().unwrap().focus, (2, 2));
            write(editor, "a");
            press(editor, gdk::Key::Tab, SHIFT);
            assert_eq!(editor.selected_cells().unwrap().focus, (2, 1));
            // Edited, the arrows stay in the text, and go to its ends.
            editor.edit_cell(None);
            assert_eq!(editor.selection().focus.offset, 4);
            press(editor, gdk::Key::Left, NONE);
            assert_eq!(editor.selection().focus.offset, 3);
            press(editor, gdk::Key::Up, NONE);
            assert_eq!(editor.selection().focus.offset, 0);
            press(editor, gdk::Key::Down, NONE);
            assert_eq!(editor.selection().focus.offset, 4);
            // Lines of its own and a tab.
            press(editor, gdk::Key::Return, gdk::ModifierType::ALT_MASK);
            write(editor, "b");
            press(
                editor,
                gdk::Key::Return,
                gdk::ModifierType::ALT_MASK | SHIFT,
            );
            write(editor, "d");
            press(editor, gdk::Key::Return, CONTROL | SHIFT);
            press(editor, gdk::Key::Tab, CONTROL);
            write(editor, "c");
            enter(editor, gdk::Key::Up);
            assert_eq!(editor.selected_cells().unwrap().focus, (1, 1));
            let text = Content::Text("Food\nb\u{2028}d\n\tc".into());
            assert_eq!(cell(editor, id, 2, 1).content, text);
            // Escape leaves the text as it was.
            write(editor, "Other");
            press(editor, gdk::Key::Escape, NONE);
            assert_eq!(cell(editor, id, 1, 1).content, Content::Text("Rent".into()));
            assert_eq!(editor.selected_cells().unwrap().focus, (1, 1));
            assert_eq!(editor.redo_name(), None);
        });
    }

    #[test]
    fn b317_ac10_t075_return_leaves_the_cell_on_a_sheet_and_makes_a_line_elsewhere() {
        with_table(|editor, id| {
            let text = |row: u32| cell(editor, id, row, 1).content;
            let leaves = |leave: bool| {
                editor.select_cell(id, (1, 1));
                write(editor, "One");
                press(editor, gdk::Key::Return, NONE);
                assert_eq!(editor.types_in_cell(), !leave);
                if leave {
                    assert_eq!(editor.selected_cells().unwrap().focus, (2, 1));
                    assert_eq!(text(1), Content::Text("One".into()));
                    return;
                }
                write(editor, "two");
                press(editor, gdk::Key::Return, SHIFT);
                write(editor, "three");
                press(editor, gdk::Key::Return, CONTROL);
                assert_eq!(editor.selected_cells().unwrap().focus, (1, 1));
                assert_eq!(text(1), Content::Text("One\ntwo\u{2028}three".into()));
            };
            let sheet = editor.is_spreadsheet();
            leaves(sheet);
            // Return Moves to Next Cell, in the Table tab.
            for moves in [!sheet, sheet] {
                editor.change_table("Table Options", |table, _| {
                    table.options.return_moves = Some(moves);
                });
                leaves(moves);
            }
        });
    }

    #[test]
    fn b317_ac11_ac3_what_is_typed_becomes_a_value_when_the_cursor_leaves() {
        with_table(|editor, id| {
            write(editor, "5");
            enter(editor, gdk::Key::Down);
            editor.change_table("Formula", |table, _| {
                table.type_text(3, 1, "=B2*2", &desk_model::table::Locale::default());
            });
            assert_eq!(drawn(editor, id, (3, 1)), 2);
            editor.select_cell(id, (1, 1));
            write(editor, "57");
            assert_eq!(drawn(editor, id, (1, 1)), 2);
            assert_eq!(drawn(editor, id, (3, 1)), 2);
            enter(editor, gdk::Key::Down);
            assert!(matches!(cell(editor, id, 1, 1).content, Content::Number(n) if n.0 == 57.0));
            assert_eq!(drawn(editor, id, (3, 1)), 3);
            // One figure in a color of its own makes the cell text (K7).
            editor.select_cell(id, (1, 1));
            editor.edit_cell(None);
            editor.move_to(text_nav::Spot::new(0, 1), true, false);
            let red = CharAttrs {
                color: Some(Rgba::rgb(200, 0, 0)),
                ..CharAttrs::default()
            };
            editor.set_character_attrs("Color", &red);
            enter(editor, gdk::Key::Down);
            assert!(matches!(cell(editor, id, 1, 1).content, Content::Text(_)));
            // A formula goes to its field, from the cell and from its text.
            editor.select_cell(id, (2, 2));
            editor.edit_cell(None);
            assert!(editor.types_in_cell());
            write(editor, "=");
            assert!(!editor.types_in_cell());
            assert!(editor.type_in_formula("1+1"));
            editor.close_cell_editor(true);
            assert_eq!(
                cell(editor, id, 2, 2).content,
                Content::Formula("=1+1".into())
            );
        });
    }

    #[test]
    fn b317_ac12_undo_takes_back_what_was_typed_and_then_the_visit() {
        with_table(|editor, id| {
            write(editor, "One");
            enter(editor, gdk::Key::Down);
            editor.select_cell(id, (1, 1));
            editor.edit_cell(None);
            write(editor, " two");
            editor.mark_saved();
            write(editor, " three");
            editor.undo();
            assert!(editor.types_in_cell());
            assert_eq!(drawn(editor, id, (1, 1)), 7);
            write(editor, " four");
            enter(editor, gdk::Key::Down);
            let one =
                |text: &str| assert_eq!(cell(editor, id, 1, 1).content, Content::Text(text.into()));
            one("One two four");
            editor.undo();
            one("One");
            assert_eq!(drawn(editor, id, (1, 1)), 3);
            assert_eq!(editor.selected_cells().unwrap().focus, (1, 1));
            editor.redo();
            one("One two four");
            // A visit that changes nothing is no step.
            let name = editor.undo_name();
            editor.edit_cell(None);
            write(editor, "x");
            editor.delete(false, false);
            enter(editor, gdk::Key::Down);
            assert_eq!(editor.undo_name(), name);
            one("One two four");
        });
    }

    #[test]
    fn b317_ac9_ac20_the_look_of_the_text_changes_in_the_cell() {
        with_table(|editor, id| {
            write(editor, "Bold word");
            editor.move_to(text_nav::Spot::new(0, 0), false, false);
            editor.move_to(text_nav::Spot::new(0, 4), true, false);
            let bold = CharAttrs {
                weight: Some(FontWeight::BOLD),
                ..CharAttrs::default()
            };
            editor.set_character_attrs("Bold", &bold);
            enter(editor, gdk::Key::Down);
            let weights = || {
                let Content::Text(text) = cell(editor, id, 1, 1).content else {
                    panic!()
                };
                let paragraphs = text.paragraphs();
                let runs = paragraphs.iter().flat_map(|p| p.runs());
                runs.map(|run| (run.text().to_owned(), run.attrs.weight))
                    .collect::<Vec<_>>()
            };
            let mixed = vec![
                ("Bold".to_owned(), Some(FontWeight::BOLD)),
                (" word".to_owned(), None),
            ];
            assert_eq!(weights(), mixed);
            // Text typed over it takes the look of its first letter.
            editor.select_cell(id, (1, 1));
            write(editor, "New");
            enter(editor, gdk::Key::Down);
            assert_eq!(weights(), [("New".to_owned(), Some(FontWeight::BOLD))]);
            // After Delete, that of the cell.
            editor.select_cell(id, (1, 1));
            press(editor, gdk::Key::Delete, NONE);
            write(editor, "Plain");
            enter(editor, gdk::Key::Down);
            assert_eq!(
                cell(editor, id, 1, 1).content,
                Content::Text("Plain".into())
            );
        });
    }

    #[test]
    fn b317_ac8_t083_the_row_grows_with_the_text_and_the_table_with_it() {
        with_table(|editor, id| {
            let height = || editor.document().objects().get(id).unwrap().frame.height;
            let before = height();
            write(editor, &"word ".repeat(40));
            assert!(height() > before);
            // The tabs of the table frame the cell.
            assert_eq!(editor.view.object_marks(), []);
            let around = {
                let state = editor.state.borrow();
                let cells = state.typed_cell().unwrap().cells();
                let at = super::super::tables::cells_rect(&state.layout, cells).unwrap();
                (at.x0, at.y0, at.x1, at.y1)
            };
            assert_eq!(editor.view.with_bars(|tabs| Some(tabs.range)), Some(around));
            let frame = editor.document().objects().get(id).unwrap().frame;
            let laid = {
                let state = editor.state.borrow();
                let (_, placed) = find(TextEditor::main_layout(&state), id).unwrap();
                placed.table.as_ref().unwrap().height()
            };
            assert!((frame.height.to_pt() - f64::from(laid)).abs() < 0.01);
            press(editor, gdk::Key::Escape, NONE);
            assert_eq!(height(), before);
        });
    }

    #[test]
    fn b317_what_is_typed_in_an_empty_cell_looks_as_the_cell() {
        with_table(|editor, id| {
            // The look of the cell, and that of the headers of its table.
            editor.set_character_attrs(
                "Weight",
                &desk_model::CharAttrs {
                    weight: Some(desk_model::FontWeight::BOLD),
                    ..desk_model::CharAttrs::default()
                },
            );
            write(editor, "Rent");
            enter(editor, gdk::Key::Down);
            assert_eq!(cell(editor, id, 1, 1).content, Content::Text("Rent".into()));
            editor.select_cell(id, (0, 1));
            write(editor, "Jan");
            editor.select_all();
            editor.delete(false, false);
            write(editor, "Feb");
            enter(editor, gdk::Key::Down);
            assert_eq!(cell(editor, id, 0, 1).content, Content::Text("Feb".into()));
        });
    }

    #[test]
    fn tab_17_the_value_of_the_column_completes_what_is_typed() {
        with_table(|editor, id| {
            write(editor, "Lisbon");
            enter(editor, gdk::Key::Down);
            write(editor, "li");
            assert_eq!(editor.selected_text(), "sbon");
            // Delete takes the rest away, and typing goes on.
            editor.delete(false, false);
            write(editor, "v");
            enter(editor, gdk::Key::Down);
            assert_eq!(cell(editor, id, 2, 1).content, Content::Text("liv".into()));
            write(editor, "Lis");
            assert_eq!(editor.selected_text(), "bon");
            enter(editor, gdk::Key::Down);
            assert_eq!(
                cell(editor, id, 3, 1).content,
                Content::Text("Lisbon".into())
            );
            // The Preferences may turn it off (NS-0642).
            let off = |p: &mut crate::preferences::Preferences| p.cell_suggestions = false;
            crate::preferences::with_changed(off, || {
                write(editor, "Lis");
                assert_eq!(editor.selected_text(), "");
            });
        });
    }

    #[test]
    fn w064_cells_take_the_corrections_of_typing() {
        crate::with_gtk(|| {
            let typed = |text: &str| {
                let shown = std::cell::RefCell::new(Vec::new());
                on_every_table(|editor, id| {
                    match text.strip_prefix('=') {
                        // The field of the formula has the keyboard.
                        Some(rest) => {
                            write(editor, "=");
                            assert!(editor.type_in_formula(rest));
                            editor.close_cell_editor(true);
                        }
                        None => {
                            write(editor, text);
                            enter(editor, gdk::Key::Down);
                        }
                    }
                    let table = editor.table_of(id).unwrap();
                    let text = table.source_text(1, 1, &editor.locale());
                    shown.borrow_mut().push(text);
                });
                let shown = shown.into_inner();
                assert!(shown.iter().all(|text| *text == shown[0]), "{shown:?}");
                shown[0].clone()
            };
            assert_eq!(
                typed("He said \"a\"--"),
                "He said \u{201c}a\u{201d}\u{2014}"
            );
            // A new install replaces nothing, as Pages.
            assert_eq!(typed("(c) "), "(c) ");
            let all = |preferences: &mut Preferences| {
                preferences.autocorrect.replace = true;
                preferences.autocorrect.fractions = true;
                preferences.autocorrect.ordinals = true;
            };
            with_changed(all, || {
                assert_eq!(typed("Desk (c) 1/2. "), "Desk \u{a9} \u{bd}. ");
                assert_eq!(typed("1st "), "1st ");
                // A formula is left as typed.
                assert_eq!(typed("=\"a\""), "=\"a\"");
            });
            let straight = |preferences: &mut Preferences| preferences.smart_quotes = false;
            with_changed(straight, || assert_eq!(typed("a'b"), "a'b"));
        });
    }

    #[test]
    fn b317_ac8_a_press_puts_the_cursor_in_the_text_and_one_outside_leaves_it() {
        with_table(|editor, id| {
            write(editor, "Some words");
            enter(editor, gdk::Key::Down);
            let at = |cell: (u32, u32), dx: f32| {
                let (page, x, y) = {
                    let state = editor.state.borrow();
                    let (page, placed) = find(TextEditor::main_layout(&state), id).unwrap();
                    let (x, y, _, h) = placed
                        .table
                        .as_ref()
                        .unwrap()
                        .cell_rect(cell.0, cell.1)
                        .unwrap();
                    (page, placed.x + x + dx, placed.y + y + h / 2.0)
                };
                editor.view.to_area(page, x.into(), y.into()).unwrap()
            };
            let (x, y) = at((1, 1), 6.0);
            assert!(editor.press_object(1, x, y, NONE));
            assert!(editor.press_object(2, x, y, NONE));
            assert!(editor.types_in_cell());
            assert_eq!(editor.selection().focus.offset, 0);
            assert!(!editor.press_object(1, x, y, NONE));
            write(editor, "A");
            let (x, y) = at((3, 2), 6.0);
            assert!(editor.press_object(1, x, y, NONE));
            assert!(!editor.types_in_cell());
            assert_eq!(editor.selected_cells().unwrap().focus, (3, 2));
            assert_eq!(
                cell(editor, id, 1, 1).content,
                Content::Text("ASome words".into())
            );
        });
    }

    /// Whether a rule of the commands holds now.
    fn on(editor: &TextEditor, when: crate::commands::When) -> bool {
        let mut state = crate::commands::State {
            text: true,
            in_text: true,
            ..Default::default()
        };
        editor.selected_object_state(&mut state);
        editor.selected_cell_state(&mut state);
        state.link = editor.has_link();
        state.cells_look = editor.formats_cells();
        when.holds(&state)
    }

    #[test]
    fn t093_b317_ac16_a_part_of_the_text_links_and_the_whole_keeps_its_link() {
        use crate::commands::When;
        with_table(|editor, id| {
            write(editor, "See the site");
            assert!(on(editor, When::Link) && on(editor, When::AtCursor));
            assert!(!on(editor, When::OnPage), "a cell has no columns");
            editor.move_to(text_nav::Spot::new(0, 8), true, false);
            editor.insert_link();
            editor.set_link("a.org");
            enter(editor, gdk::Key::Down);
            editor.select_cell(id, (1, 1));
            assert!(!on(editor, When::Link) && !on(editor, When::AtCursor));
            let links = || {
                let Content::Text(text) = cell(editor, id, 1, 1).content else {
                    panic!()
                };
                let paragraphs = text.paragraphs();
                let runs = paragraphs.iter().flat_map(|p| p.runs());
                runs.map(|run| {
                    let link = run.attrs.link.clone().flatten();
                    (run.text().to_owned(), link.map(|l| l.to_string()))
                })
                .collect::<Vec<_>>()
            };
            let site = Some("https://a.org".to_owned());
            assert_eq!(
                links(),
                [("See the ".into(), None), ("site".into(), site.clone())]
            );
            assert_eq!(cell(editor, id, 1, 1).link, None);
            // One link over all of the text is that of the cell, in the text
            // while it is edited.
            editor.change_table("Link", |table, _| {
                let cell = table.cell_mut(2, 1);
                cell.content = Content::Text("Site".into());
                cell.link = Some("https://a.org".into());
            });
            editor.select_cell(id, (2, 1));
            assert!(on(editor, When::Link));
            editor.edit_cell(None);
            editor.move_to(text_nav::Spot::new(0, 2), false, false);
            assert!(editor.has_link());
            write(editor, "x");
            enter(editor, gdk::Key::Down);
            let linked = cell(editor, id, 2, 1);
            assert_eq!(linked.content, Content::Text("Sixte".into()));
            assert_eq!(linked.link.map(|l| l.to_string()), site);
            // Taken away, it stays away.
            editor.select_cell(id, (2, 1));
            editor.edit_cell(None);
            editor.select_all();
            editor.set_link("");
            enter(editor, gdk::Key::Down);
            assert_eq!(cell(editor, id, 2, 1).link, None);
        });
    }

    /// T139 (NS-1740): an address that the cell holds whole takes the style
    /// Link when the cursor leaves, unless the preferences say no.
    #[test]
    fn t139_an_address_in_a_cell_takes_the_style_link() {
        with_table(|editor, id| {
            for (at, look) in [((1, 1), true), ((1, 2), false)] {
                editor.select_cell(id, at);
                with_changed(
                    |p| p.link_style = look,
                    || {
                        write(editor, "www.a.org");
                        press(editor, gdk::Key::Return, CONTROL);
                    },
                );
                let cell = cell(editor, id, at.0, at.1);
                assert_eq!(cell.link.as_deref(), Some("https://www.a.org"));
                let Content::Text(text) = &cell.content else {
                    panic!("{:?}", cell.content)
                };
                assert_eq!(text.plain(), "www.a.org");
                let style = text.paragraphs()[0].runs().next().unwrap().style;
                let styles = editor.styles();
                let link = styles.by_name(StyleFamily::Character, "Link");
                assert_eq!(style, link.map(|link| link.id()).filter(|_| look));
                // Edited again and left, it is as it was.
                editor.edit_cell(None);
                press(editor, gdk::Key::Return, CONTROL);
                assert_eq!(super::tests::cell(editor, id, at.0, at.1), cell);
            }
        });
    }

    /// B-317 (AC-9): the letters selected in a cell show, under the tabs of a
    /// table too.
    #[test]
    fn b317_ac9_the_selection_in_a_cell_shows() {
        with_table(|editor, id| {
            write(editor, "Some words");
            assert_eq!(editor.view.shown_selection(0), []);
            editor.select_all();
            assert_eq!(editor.view.shown_selection(0).len(), 1);
            press(editor, gdk::Key::Return, CONTROL);
            editor.select_cell(id, (2, 2));
            // The tabs of the table draw the cells themselves.
            assert_eq!(editor.view.shown_selection(0), []);
        });
    }

    /// B-324, B-317 (AC-17), T141: a list is typed in a cell, its items change
    /// and the page draws their labels. The controls of lists are on while the
    /// text is edited.
    #[test]
    fn b317_ac17_t141_a_cell_takes_a_list() {
        const ALT: gdk::ModifierType = gdk::ModifierType::ALT_MASK;
        with_table(|editor, id| {
            with_changed(|p| p.automatic_lists = true, || write(editor, "1. Rice"));
            assert!(on(editor, crate::commands::When::Lists));
            press(editor, gdk::Key::Return, ALT);
            write(editor, "Beans");
            let labels = || {
                let state = editor.state.borrow();
                let (_, lines) = lines(TextEditor::main_layout(&state), id, (1, 1)).unwrap();
                lines
                    .iter()
                    .filter(|line| line.line.label.is_some())
                    .count()
            };
            let level = || {
                let document = editor.document();
                let story = Story::Cell {
                    table: id,
                    row: 1,
                    col: 1,
                };
                let paragraphs = document.story_paragraphs(story);
                let items = document.styles().list_items(&paragraphs);
                let items = items.into_iter().flatten();
                items
                    .map(|item| (item.label, item.level))
                    .collect::<Vec<_>>()
            };
            let numbers = [("1.".to_owned(), 0), ("2.".to_owned(), 0)];
            assert_eq!(level(), numbers);
            assert_eq!(labels(), 2);
            // Tab leaves the cell: the keys of the indent change the level.
            editor.indent(false);
            assert_eq!(level()[1], ("1.".to_owned(), 1));
            editor.indent(true);
            press(editor, gdk::Key::Return, CONTROL);
            assert_eq!(level(), numbers);
            assert_eq!(labels(), 2);
            assert!(!on(editor, crate::commands::When::Lists));
            // An item with nothing in it ends the list.
            editor.edit_cell(None);
            press(editor, gdk::Key::Return, ALT);
            press(editor, gdk::Key::Return, ALT);
            write(editor, "end");
            assert_eq!(labels(), 2);
            // The bullets of the pane take the place of the numbers.
            editor.select_all();
            crate::lists_pane::set_list(editor, "bullets");
            assert_eq!(level(), vec![("•".to_owned(), 0); 3]);
            assert_eq!(labels(), 3);
        });
    }

    /// B-326, B-317 (AC-19), T148: the reading goes over the letters of a
    /// cell, and goes away.
    #[test]
    fn b326_t148_the_phonetic_guide_goes_over_the_text_of_a_cell() {
        with_table(|editor, id| {
            write(editor, "漢字 too");
            editor.select(Selection {
                anchor: text_nav::Spot::new(0, 0),
                focus: text_nav::Spot::new(0, 6),
            });
            assert!(on(editor, crate::commands::When::Text));
            assert_eq!(editor.phonetic_text().unwrap().0, "漢字");
            let height = || editor.document().objects().get(id).unwrap().frame.height;
            let before = height();
            editor.set_phonetic_guide("かんじ", false);
            assert!(height() > before);
            let ruby = || {
                let Content::Text(text) = cell(editor, id, 1, 1).content else {
                    unreachable!()
                };
                let first = text.paragraphs()[0].runs().next().cloned();
                first.and_then(|run| run.attrs.ruby.flatten())
            };
            assert_eq!(ruby().as_deref(), Some("かんじ"));
            press(editor, gdk::Key::Return, CONTROL);
            assert_eq!(ruby().as_deref(), Some("かんじ"));
            editor.edit_cell(None);
            press(editor, gdk::Key::Home, NONE);
            assert_eq!(editor.phonetic_guide().as_deref(), Some("かんじ"));
            editor.set_phonetic_guide("", false);
            assert_eq!(ruby(), None);
            assert_eq!(height(), before);
        });
    }

    #[test]
    fn b317_ac9_ac16_a_field_goes_in_the_text_and_is_filled() {
        use crate::editing::FieldKind;
        with_table(|editor, id| {
            write(editor, "Page ");
            editor.insert_field(editor.new_field(FieldKind::PageNumber));
            write(editor, "!");
            let words = drawn(editor, id, (1, 1));
            assert!(words >= "Page 1!".len());
            enter(editor, gdk::Key::Down);
            let Content::Text(text) = cell(editor, id, 1, 1).content else {
                panic!()
            };
            let paragraphs = text.paragraphs();
            let fields = (paragraphs.iter())
                .flat_map(|p| p.runs())
                .filter(|run| run.attrs.field.clone().flatten().is_some());
            assert_eq!(fields.count(), 1);
            assert_eq!(drawn(editor, id, (1, 1)), words);
        });
    }

    #[test]
    fn b317_ac21_formatted_text_goes_whole_in_one_cell_and_plain_text_in_several() {
        with_table(|editor, id| {
            let mut from = desk_model::Editor::new(Document::new_word_processing());
            from.edit("Text", |edit| {
                let start = Position::new(edit.document().body().get(0).unwrap().id(), 0);
                let end = edit.insert_text(start, "Two")?;
                let bold = CharAttrs {
                    weight: Some(FontWeight::BOLD),
                    ..CharAttrs::default()
                };
                edit.set_character_attrs(start, end, &bold)?;
                let next = edit.split_paragraph(end)?;
                let end = edit.insert_text(next, "lines")?;
                let after = edit.insert_text(end, "\u{fffc}")?;
                let note = edit.new_id();
                let mark = CharAttrs {
                    field: Some(Some(desk_model::Field::NoteMark { note })),
                    ..CharAttrs::default()
                };
                edit.set_character_attrs(end, after, &mark)
            })
            .unwrap();
            let document = from.document();
            let (first, last) = (document.body().get(0), document.body().get(1));
            let (first, last) = (first.unwrap(), last.unwrap());
            let fragment = document
                .copy_fragment(
                    Position::new(first.id(), 0),
                    Position::new(last.id(), last.len()),
                )
                .unwrap();
            assert!(fragment.text().contains('\u{fffc}'));
            write(editor, "Old");
            enter(editor, gdk::Key::Up);
            editor.select_cell(id, (1, 1));
            editor.paste_fragment(&fragment);
            assert!(editor.types_in_cell());
            // The arrows stay in the text.
            press(editor, gdk::Key::Left, NONE);
            assert!(editor.types_in_cell());
            enter(editor, gdk::Key::Down);
            let Content::Text(text) = cell(editor, id, 1, 1).content else {
                panic!()
            };
            assert_eq!(text.plain(), "Two\nlines");
            let paragraphs = text.paragraphs();
            let weight = |at: usize| paragraphs[at].runs().next().unwrap().attrs.weight;
            assert_eq!((weight(0), weight(1)), (Some(FontWeight::BOLD), None));
            assert_eq!(cell(editor, id, 2, 1).content, Content::Empty);
            editor.select_cell(id, (1, 1));
            assert!(editor.paste_in_cells("a\tb\nc"));
            let text = |row, col| cell(editor, id, row, col).content;
            assert_eq!(text(1, 1), Content::Text("a".into()));
            assert_eq!(text(1, 2), Content::Text("b".into()));
            assert_eq!(text(2, 1), Content::Text("c".into()));
        });
    }

    #[test]
    fn b317_ac12_a_text_saved_while_it_is_edited_stays_saved_when_the_cursor_leaves() {
        with_table(|editor, id| {
            write(editor, "Saved");
            editor.mark_saved();
            assert!(!editor.is_modified());
            enter(editor, gdk::Key::Down);
            assert!(!editor.is_modified(), "in a cell");
            editor.undo();
            assert!(editor.is_modified());
            assert_eq!(cell(editor, id, 1, 1).content, Content::Empty);
            editor.redo();
            assert!(!editor.is_modified());
            // And so in a text box.
            editor.insert_shape(crate::editing::NewShape::TextBox);
            editor.edit_text_box(last(editor), 0, None);
            write(editor, "Saved");
            editor.mark_saved();
            editor.leave_story(None);
            assert!(!editor.is_modified(), "in a text box");
            // What is typed after a save is one more change to save.
            editor.edit_text_box(last(editor), 0, None);
            write(editor, " and");
            editor.mark_saved();
            write(editor, " more");
            editor.leave_story(None);
            assert!(editor.is_modified());
        });
    }

    /// The Text tab, the Table tab and the Arrange tab stay while the text of
    /// a cell is edited, the first for the text, and the others leave it.
    #[test]
    fn b317_ac9_the_inspector_is_that_of_the_table_while_a_cell_is_edited() {
        with_table(|editor, id| {
            write(editor, "Words");
            editor.move_to(text_nav::Spot::new(0, 2), true, false);
            let format = editor.format();
            assert!(format.object_text);
            assert_eq!(format.object.unwrap().object.id, id);
            let of = editor.clone();
            let of: crate::formatting::EditorOf = std::rc::Rc::new(move || Some(of.clone()));
            crate::formatting::Inspector::new(of).show(&editor.format());
            assert!(editor.types_in_cell());
            // A change of the table leaves the cell, and keeps what was typed.
            editor.change_table("Table Name", |table, _| table.name = "Costs".into());
            assert!(!editor.types_in_cell());
            assert_eq!(editor.selected_cells().unwrap().focus, (1, 1));
            assert_eq!(
                cell(editor, id, 1, 1).content,
                Content::Text("Words".into())
            );
            assert_eq!(&*editor.table_of(id).unwrap().name, "Costs");
            editor.undo();
            assert_eq!(
                cell(editor, id, 1, 1).content,
                Content::Text("Words".into())
            );
            editor.undo();
            assert_eq!(cell(editor, id, 1, 1).content, Content::Empty);
        });
    }
}
