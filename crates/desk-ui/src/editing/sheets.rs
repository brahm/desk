// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The surfaces that the view shows one at a time: the slides of a
//! presentation and the sheets of a spreadsheet (S001, T172). Undo and
//! Redo show the one that they changed. On a sheet, the table whose cells
//! are selected has its reference tabs (T058).

use std::rc::Rc;

use desk_layout::DocumentLayout;
use desk_model::{NodeId, ObjectKind, Slide, StyleId};
use desk_render::DisplayList;

use super::TextEditor;
use super::objects::{find, hit};
use crate::i18n::tr;
use crate::reference_tabs::{COLUMN_TAB, ReferenceTabs};

/// The rows and the columns of a new table on a sheet, those of a new
/// table in Numbers (NTAB-05).
const NEW_TABLE: (u32, u32) = (10, 5);

/// The surfaces as they are kept and as they are drawn, to tell which one
/// an undo changed.
#[derive(Default)]
pub(super) struct DrawnSurfaces {
    kept: Vec<Kept>,
    drawn: Rc<Vec<DisplayList>>,
}

/// What the document keeps of a surface besides its objects.
#[derive(PartialEq)]
enum Kept {
    Slide(Slide),
    Sheet(NodeId, String),
}

impl TextEditor {
    /// Whether the document is a spreadsheet.
    pub fn is_spreadsheet(&self) -> bool {
        Self::main_document(&self.state.borrow()).is_spreadsheet()
    }

    /// The sheet in sight, or none when the document is no spreadsheet.
    fn sheet_shown(&self) -> Option<NodeId> {
        let page = self.view.current_page().unwrap_or(0);
        let document = self.document();
        document.sheets()?.get(page).map(|sheet| sheet.id)
    }

    /// Puts a new table of 10 rows by 5 columns on the sheet in sight,
    /// under what is there, in the look of a table style when one is given,
    /// and selects its first cell (NTAB-05). Whether the document is a
    /// spreadsheet.
    pub(super) fn insert_table_on_sheet(&self, style: Option<StyleId>) -> bool {
        let Some(sheet) = self.sheet_shown() else {
            return false;
        };
        let (rows, columns) = NEW_TABLE;
        let look = style.and_then(|s| self.document().table_styles().get(s).cloned());
        let made = self.change_document("Insert Table", |edit| {
            let id = edit.insert_table(sheet, &tr("Table"), rows, columns)?;
            if let Some(entry) = look
                && let Some(mut object) = edit.document().objects().get(id).cloned()
                && let ObjectKind::Table(table) = &mut object.kind
            {
                entry.look.apply_to(std::sync::Arc::make_mut(table));
                edit.replace_object(object)?;
            }
            Ok(id)
        });
        if let Some(table) = made {
            self.select_cell(table, (0, 0));
            self.show_in_sight(table, None);
        }
        self.focus();
        true
    }

    /// Names the selected table. The names of the tables of a sheet are
    /// unique on it, as the formulas tell them by name (NTAB-09).
    pub fn rename_table(&self, name: &str) {
        let &[id] = &self.selected_objects()[..] else {
            return;
        };
        if self.is_spreadsheet() {
            self.change_document("Table Name", |edit| edit.rename_table(id, name));
        } else {
            self.change_table("Table Name", |table, _| name.clone_into(&mut table.name));
        }
    }

    /// Shows the name of the selected table over it, or hides it. On a page
    /// it is centered, as in Pages (PXV-15); on a sheet it starts at the
    /// table, as mockup tables/01-window draws it (NTAB-09).
    pub fn show_table_title(&self, shown: bool) {
        let centered = !self.is_spreadsheet();
        self.change_table("Table Title", |table, _| {
            table.options.show_name = shown;
            table.options.name_centered = centered;
        });
    }

    /// The cells selected on a sheet, where their table shows its reference
    /// tabs in the place of its handles.
    pub(super) fn sheet_cells(&self) -> Option<super::tables::CellSelection> {
        self.selected_cells().filter(|_| self.is_spreadsheet())
    }

    /// Shows the reference tabs of the table whose cells are selected on a
    /// sheet, or takes them away (T058). The name of the table goes up to
    /// leave them their room.
    pub(super) fn show_reference_tabs(&self) {
        if !self.is_spreadsheet() {
            return;
        }
        let cells = self.sheet_cells();
        let (tabs, pages) = {
            let mut state = self.state.borrow_mut();
            let tabs = cells.and_then(|cells| reference_tabs(&state.layout, cells));
            let raised = cells.map(|c| c.id).filter(|_| tabs.is_some());
            let was = std::mem::replace(&mut state.raised_name, raised);
            let mut pages = Vec::new();
            if was != raised {
                for id in [was, raised].into_iter().flatten() {
                    if let Some((page, _)) = find(&state.layout, id) {
                        pages.push((page, sheet_drawn(&state.layout, page, raised)));
                    }
                }
            }
            (tabs, pages)
        };
        for (page, drawn) in pages {
            self.view.set_page(page, drawn);
        }
        if let Some(tabs) = &tabs {
            self.view.turn_to(tabs.page);
        }
        self.view.set_reference_tabs(tabs);
    }

    /// Answers a right click on a sheet: the cell under it is selected,
    /// unless it is among those selected already. Whether it was on a cell
    /// or on the reference tabs.
    pub(super) fn select_cell_at(&self, page: usize, x: f32, y: f32) -> bool {
        if !self.is_spreadsheet() {
            return false;
        }
        if self.press_reference_tabs(page, x, y) {
            return true;
        }
        let under = {
            let state = self.state.borrow();
            let id = hit(&state.layout, page, x, y, 0.0, state.selectable);
            id.and_then(|id| {
                let (_, placed) = find(&state.layout, id)?;
                let cell = placed.table.as_ref()?.cell_at(x - placed.x, y - placed.y)?;
                (!placed.object.locked).then_some((id, cell))
            })
        };
        let Some((id, cell)) = under else {
            return false;
        };
        let inside = self.selected_cells().is_some_and(|cells| {
            cells.id == id
                && self
                    .table_of(id)
                    .is_some_and(|table| cells.area(&table).contains(cell.0, cell.1))
        });
        if !inside {
            self.select_cell(id, cell);
        }
        true
    }

    /// Answers a press on the reference tabs, which selects the table as an
    /// object. Whether it took it.
    pub(super) fn press_reference_tabs(&self, page: usize, x: f32, y: f32) -> bool {
        let Some(cells) = self.sheet_cells() else {
            return false;
        };
        if !self.view.on_reference_tabs(page, x.into(), y.into()) {
            return false;
        }
        self.close_cell_editor(true);
        self.select_objects(vec![cells.id]);
        true
    }

    /// The slides or the sheets, to compare with what an undo leaves, or
    /// none in a document of pages. The view has them drawn already.
    pub(super) fn surfaces_drawn(&self) -> DrawnSurfaces {
        let state = self.state.borrow();
        let document = Self::main_document(&state);
        let kept: Vec<Kept> = match (document.slides(), document.sheets()) {
            (Some(slides), _) => slides.iter().cloned().map(Kept::Slide).collect(),
            (_, Some(sheets)) => sheets
                .iter()
                .map(|s| Kept::Sheet(s.id, s.name.clone()))
                .collect(),
            _ => return DrawnSurfaces::default(),
        };
        DrawnSurfaces {
            kept,
            drawn: self.view.drawn_pages(),
        }
    }

    /// Shows the first slide or sheet that is not as it was in `before`.
    /// The one shown stays when it is one of those that changed in their
    /// places (S001).
    pub(super) fn show_changed_surface(&self, before: &DrawnSurfaces) {
        if before.kept.is_empty() {
            return;
        }
        let after = self.surfaces_drawn();
        let changed = |index: usize| {
            before.kept.get(index) != after.kept.get(index)
                || before.drawn.get(index) != after.drawn.get(index)
        };
        let (was, is) = (before.kept.len(), after.kept.len());
        let shown = self.view.current_page().unwrap_or(0);
        if was == is && changed(shown) {
            return;
        }
        // The last one taken away leaves the one before it.
        if let Some(index) = (0..was.max(is)).find(|&index| changed(index)) {
            self.view.turn_to(index.min(is.saturating_sub(1)));
        }
    }
}

/// The reference tabs of the table of `cells`, where it is laid out.
fn reference_tabs(
    layout: &DocumentLayout,
    cells: super::tables::CellSelection,
) -> Option<ReferenceTabs> {
    let (page, placed) = find(layout, cells.id)?;
    let laid = placed.table.as_ref()?;
    let ObjectKind::Table(table) = &placed.object.kind else {
        return None;
    };
    let (left, top) = (f64::from(placed.x), f64::from(placed.y));
    let columns: Vec<(f64, f64)> = (0..table.cols() as usize)
        .map(|c| (f64::from(laid.col_x(c)), f64::from(laid.col_x(c + 1))))
        .map(|(a, b)| (left + a.min(b), left + a.max(b)))
        .collect();
    let rows: Vec<(f64, f64)> = laid
        .rows
        .windows(2)
        .map(|edges| (top + f64::from(edges[0]), top + f64::from(edges[1])))
        .collect();
    let around = |area: desk_model::table::Area| {
        let (a, b) = (
            columns.get(area.col as usize)?,
            columns.get(area.col_end() as usize - 1)?,
        );
        let (first, last) = (
            rows.get(area.row as usize)?,
            rows.get(area.row_end() as usize - 1)?,
        );
        Some((a.0.min(b.0), first.0, a.1.max(b.1), last.1))
    };
    let lit = cells.area(table);
    let (range, start) = (
        around(lit)?,
        around(table.selection_area(cells.anchor, cells.anchor))?,
    );
    Some(ReferenceTabs {
        page,
        columns,
        rows,
        lit,
        range,
        start,
    })
}

/// A sheet as it is drawn, with the name of the table `raised` above its
/// reference tabs.
fn sheet_drawn(layout: &DocumentLayout, page: usize, raised: Option<NodeId>) -> DisplayList {
    let mut sheet = layout.pages[page].clone();
    let object = sheet
        .objects
        .iter_mut()
        .find(|placed| Some(placed.object.id) == raised);
    if let Some(table) = object.and_then(|placed| placed.table.as_mut()) {
        let table = std::sync::Arc::make_mut(table);
        for line in &mut table.name {
            line.origin.1 -= COLUMN_TAB as f32;
        }
        if let Some(outline) = &mut table.name_outline {
            outline.1 -= COLUMN_TAB as f32;
        }
    }
    DisplayList::from_page(layout, &sheet)
}

#[cfg(test)]
mod tests {
    use desk_model::{Anchor, Document};
    use gtk::prelude::*;

    use super::*;
    use crate::editing::NewShape;
    use crate::view::DocumentView;

    /// A spreadsheet of three sheets, each with a table, on its first.
    fn three_sheets() -> (DocumentView, TextEditor, Vec<NodeId>) {
        let mut editor = desk_model::Editor::new(Document::new_spreadsheet("Sheet", "Table"));
        for _ in 0..2 {
            editor
                .edit("Add Sheet", |edit| edit.add_sheet(None, "Sheet", "Table"))
                .unwrap();
        }
        let document = editor.snapshot();
        let ids = document.sheets().unwrap().iter().map(|s| s.id).collect();
        let view = DocumentView::new();
        let editor = TextEditor::new(&view, document);
        (view, editor, ids)
    }

    /// AC-12 and AC-13 of docs/specs/B-170-one-surface.md.
    ///
    /// T172.
    #[test]
    fn t172_one_sheet_shows_at_a_time() {
        crate::with_gtk(|| {
            let (view, editor, _) = three_sheets();
            assert_eq!(view.page_count(), 3);
            assert_eq!(view.current_page(), Some(0));
            assert!(view.to_area(1, 0.0, 0.0).is_none());
            // The sheet starts at the top left, with the room of its tabs.
            let margin = (crate::geometry::SHEET_MARGIN * view.scale()).floor();
            assert_eq!(view.to_area(0, 0.0, 0.0), Some((margin, margin)));
            // It is as wide as its table, of 13 columns of an inch at half
            // an inch from the corner, and grows with what is put on it.
            let width = view.area().content_width();
            assert_eq!(
                width,
                ((36.0 + 13.0 * 72.0) * view.scale() + 2.0 * margin) as i32
            );
            editor.insert_shape(NewShape::Rectangle);
            editor.set_object("Move", |o| {
                o.frame.x = desk_model::Length::from_points(2000)
            });
            assert!(view.area().content_width() > width + 1000);
            assert!(editor.is_page_layout() && !editor.can_convert_to_word_processing());
        });
    }

    /// AC-28 of docs/specs/B-170-one-surface.md.
    ///
    /// T172.
    #[test]
    fn t172_select_all_takes_the_objects_of_the_sheet_shown() {
        crate::with_gtk(|| {
            let (view, editor, sheets) = three_sheets();
            view.turn_to(1);
            editor.insert_shape(NewShape::Rectangle);
            editor.select_all();
            assert_eq!(view.current_page(), Some(1));
            let mut selected = editor.selected_objects();
            let mut there: Vec<NodeId> = editor
                .document()
                .sheet_objects(sheets[1])
                .iter()
                .map(|o| o.id)
                .collect();
            selected.sort();
            there.sort();
            assert_eq!(selected, there);
        });
    }

    /// AC-14 of docs/specs/B-170-one-surface.md.
    ///
    /// T172.
    #[test]
    fn t172_a_new_object_goes_on_the_sheet_shown() {
        crate::with_gtk(|| {
            let (view, editor, sheets) = three_sheets();
            view.turn_to(1);
            let on = |sheet: usize| {
                let document = editor.document();
                document.sheet_objects(sheets[sheet]).len()
            };
            editor.insert_shape(NewShape::Rectangle);
            editor.copy_objects();
            editor.insert_table();
            editor.insert_chart(desk_model::chart::ChartKind::Column);
            assert_eq!((on(0), on(1), on(2)), (1, 4, 1));
            editor.select_objects(Vec::new());
            view.turn_to(2);
            assert_eq!(editor.cursor_page(), Some(2));
            assert!(editor.paste_objects());
            assert_eq!((on(0), on(1), on(2)), (1, 4, 2));
            // An object selected on another sheet shows its sheet.
            let table = editor.document().sheet_objects(sheets[0])[0].id;
            editor.select_objects(vec![table]);
            assert_eq!(view.current_page(), Some(0));
            assert!(
                editor
                    .document()
                    .objects()
                    .iter()
                    .all(|o| matches!(o.anchor, Anchor::Sheet(_)))
            );
        });
    }

    /// AC-33 of docs/specs/B-170-one-surface.md, and the settings of
    /// NS-0662, NS-0665, NS-0666, NS-0667 and NS-0669.
    #[test]
    fn t154_t136_t143_t144_t145_the_text_of_a_box_on_a_sheet_takes_the_settings() {
        crate::with_gtk(|| {
            let typed = |on: bool| {
                let (_, editor, _) = three_sheets();
                let change = |p: &mut crate::preferences::Preferences| {
                    p.smart_quotes = on;
                    p.smart_dashes = on;
                    p.detect_links = on;
                    p.autocorrect.ordinals = on;
                    p.autocorrect.fractions = on;
                    p.autocorrect.replace = on;
                };
                crate::preferences::with_changed(change, || {
                    editor.insert_shape(NewShape::TextBox);
                    for c in "\"a\" -- 1/2 1st (c) www.gnome.org ".chars() {
                        editor.replace_selection("Typing", &c.to_string());
                    }
                });
                let story = editor.story().unwrap();
                editor.leave_story(None);
                let text = editor.document().story_paragraphs(story).remove(0);
                let runs = || text.runs();
                let linked = runs().any(|r| r.attrs.link.is_some());
                let raised = runs().any(|r| r.attrs.baseline.is_some());
                (text.text(), linked, raised)
            };
            let plain = "\"a\" -- 1/2 1st (c) www.gnome.org ";
            assert_eq!(typed(false), (plain.to_owned(), false, false));
            let set = "“a” — ½ 1st © www.gnome.org ";
            assert_eq!(typed(true), (set.to_owned(), true, true));
        });
    }

    /// AC-34 of docs/specs/B-170-one-surface.md, and the settings of
    /// NS-0651, NS-0652, NS-0653 and NS-0654.
    ///
    /// T171.
    #[test]
    fn t171_a_drag_on_a_sheet_shows_its_guides_and_its_place() {
        use crate::preferences::{Preferences, Units, with_changed};
        crate::with_gtk(|| {
            let red = desk_model::Rgba::rgb(200, 0, 0);
            // A square at (300, 700), moved to where its middle is that of
            // another, and its left side with it.
            let marks = |change: fn(&mut Preferences)| {
                let (view, editor, _) = three_sheets();
                view.set_guide_color(red);
                for x in [300.0, 600.0] {
                    editor.insert_shape(NewShape::Rectangle);
                    let id = editor.selected_objects()[0];
                    editor.change_objects("Move", &[id], |object, _| {
                        object.frame = desk_model::Frame::from_pt(x, 700.0, 100.0, 100.0);
                    });
                }
                let none = gtk::gdk::ModifierType::empty();
                let at = |x: f64, y: f64| view.to_area(0, x, y).unwrap();
                let (x, y) = at(650.0, 750.0);
                assert!(editor.press_object(1, x, y, none));
                let (x, y) = at(350.0, 900.0);
                with_changed(change, || editor.drag_objects(x, y, none));
                view.drag_marks(0, (200, 0, 0))
            };
            let points: fn(&mut Preferences) = |p| {
                p.units = Units::Points;
                p.guides_at_center = true;
                p.guides_at_edges = false;
                p.show_size_and_position = true;
            };
            assert_eq!(
                marks(points),
                ("x: 300.0 pt  y: 850.0 pt".to_owned(), 1, true)
            );
            let (label, ..) = marks(|p| p.units = Units::Inches);
            assert!(label.starts_with("x: 4.17 in"), "{label}");
            let (label, guides, drawn) = marks(|p| {
                p.show_size_and_position = false;
                p.guides_at_center = false;
                p.guides_at_edges = false;
            });
            assert_eq!((label.as_str(), guides, drawn), ("", 0, false));
            let (_, guides, _) = marks(|p| {
                p.guides_at_center = false;
                p.guides_at_edges = true;
            });
            assert!(guides >= 1);
        });
    }

    /// AC-31 and AC-32 of docs/specs/B-124-arrange.md.
    ///
    /// T171, S045.
    #[test]
    fn t171_s045_the_rulers_measure_the_sheet_and_the_text_of_a_box() {
        use crate::ruler::RulerText;
        crate::with_gtk(|| {
            let (view, editor, _) = three_sheets();
            let (setup, text) = editor.ruler();
            assert_eq!(text, RulerText::None);
            assert_eq!(setup.margin_left, desk_model::Length::ZERO);
            assert_eq!(setup.margin_top, desk_model::Length::ZERO);
            for (document, marked) in [
                (Document::new_presentation(), RulerText::None),
                (Document::new_page_layout(), RulerText::None),
                (Document::new_word_processing(), RulerText::Body),
            ] {
                let editor = TextEditor::new(&DocumentView::new(), document);
                assert_eq!(editor.ruler().1, marked);
            }
            // A sheet is as wide as what is on it, and the ruler with it.
            let width = |page| view.page_size(page).unwrap().0;
            let before = width(0);
            editor.insert_shape(NewShape::Rectangle);
            let id = editor.selected_objects()[0];
            editor.change_objects("Move", &[id], |object, _| {
                object.frame = desk_model::Frame::from_pt(1500.0, 200.0, 300.0, 100.0);
            });
            let after = width(0);
            assert!(before < 1500.0 && after >= 1799.0, "{before} {after}");
            // The indents are those of the text in the box, where it is.
            editor.enter_story(desk_model::Story::TextBox(id), 0, None);
            let RulerText::Box(start, width) = editor.ruler().1 else {
                panic!("the text of a shape is edited");
            };
            assert!((1501.0..1510.0).contains(&start), "{start}");
            assert!((start - 1500.0 - (1800.0 - start - width)).abs() < 0.01);
        });
    }

    /// AC-15 of docs/specs/B-170-one-surface.md.
    ///
    /// T172.
    #[test]
    fn t172_undo_shows_the_sheet_it_changed() {
        crate::with_gtk(|| {
            let (view, editor, _) = three_sheets();
            view.turn_to(2);
            editor.insert_shape(NewShape::Rectangle);
            view.turn_to(0);
            editor.undo();
            assert_eq!(view.current_page(), Some(2));
            view.turn_to(1);
            editor.redo();
            assert_eq!(view.current_page(), Some(2));
        });
    }

    /// The rows undone may be those of the cells selected.
    #[test]
    fn ntab_06_undo_of_a_row_leaves_the_cells_in_the_table() {
        crate::with_gtk(|| {
            let (_, editor, sheets) = three_sheets();
            let table = editor.document().sheet_objects(sheets[0])[0].id;
            editor.select_objects(vec![table]);
            editor.change_table("Add Row", |table, _| {
                table.insert_rows(45, 3).expect("rows");
            });
            editor.select_cell(table, (47, 2));
            editor.undo();
            let cells = editor.selected_cells().expect("cells");
            assert_eq!((cells.anchor, cells.focus), ((44, 2), (44, 2)));
        });
    }
}
