// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The layout view, which outlines the body, the columns, the headers,
//! the footers and the text boxes (INT-09, EST-03), and the guides fixed
//! on the pages, dragged out of the rulers and off the page again
//! (OBJ-28).

use std::cell::RefCell;

use desk_layout::DocumentLayout;
use desk_model::{Document, FixedGuide, Length};
use gtk::prelude::*;

use super::{State, TextEditor};
use crate::view::Outline;

/// How near a fixed guide a press must be to take it, in pixels.
const REACH: f64 = 4.0;

/// A fixed guide being dragged along the page, or out of a ruler.
#[derive(Clone, Copy, Debug)]
pub(super) struct GuideDrag {
    /// The guide it moves, by its index, or none for one coming out of a
    /// ruler.
    index: Option<usize>,
    /// Where it is now, or none while it is off the pages, to go when it
    /// is let go.
    guide: Option<FixedGuide>,
}

/// Which guides show.
#[derive(Clone, Copy, Debug)]
pub(super) struct ShownGuides {
    /// Those of the pages: Show Guides.
    own: bool,
    /// Those of the page templates: Show Page Template Guides.
    template: bool,
}

impl Default for ShownGuides {
    fn default() -> Self {
        Self {
            own: true,
            template: true,
        }
    }
}

thread_local! {
    /// The guides that Copy Guides took, for the windows of the app.
    static COPIED: RefCell<Vec<FixedGuide>> = const { RefCell::new(Vec::new()) };
}

/// The boxes that the layout view outlines on each page: the body, its
/// columns, the fields of the header and the footer, and the text boxes;
/// only the text boxes in a page layout document (INT-09).
pub(super) fn outlines(document: &Document, layout: &DocumentLayout) -> Vec<Outline> {
    let setup = document.page_setup();
    let width = setup.width.to_pt();
    let height = setup.height.to_pt();
    let mut out = Vec::new();
    for (index, page) in layout.pages.iter().enumerate() {
        let mut add = |x: f64, y: f64, w: f64, h: f64| {
            if w > 0.0 && h > 0.0 {
                out.push(Outline {
                    page: index,
                    rect: (x, y, w, h),
                });
            }
        };
        if !setup.is_page_layout() {
            let left = f64::from(page.margins.0);
            let right = width - f64::from(page.margins.1);
            let (top, bottom) = (f64::from(page.body.0), f64::from(page.body.1));
            add(left, top, right - left, bottom - top);
            // Three fields across each header and footer, where a click
            // types in each of them (W096).
            let third = (right - left) / 3.0;
            for field in 0..3 {
                let x = left + third * f64::from(field);
                if setup.headers && !page.blank {
                    let from = setup.header_margin.to_pt();
                    add(x, from, third, top - from);
                }
                if setup.footers && !page.blank {
                    let to = height - setup.footer_margin.to_pt();
                    add(x, bottom, third, to - bottom);
                }
            }
            // The columns of each layout on the page, from its first line
            // to its last, or to the edge of the body at either end.
            let mut runs: Vec<(Option<usize>, desk_model::Layout, f64, f64)> = Vec::new();
            for line in &page.lines {
                let (start, layout) = document.layout_at(line.paragraph);
                let (y0, y1) = (f64::from(line.top()), f64::from(line.bottom()));
                match runs.last_mut() {
                    Some(run) if run.0 == start => {
                        run.2 = run.2.min(y0);
                        run.3 = run.3.max(y1);
                    }
                    _ => runs.push((start, layout, y0, y1)),
                }
            }
            let count = runs.len();
            for (i, (_, layout, y0, y1)) in runs.into_iter().enumerate() {
                if layout.columns.count < 2 {
                    continue;
                }
                let y0 = if i == 0 { top } else { y0 };
                let y1 = if i + 1 == count { bottom } else { y1 };
                let from = left + layout.left.to_pt();
                let across = right - from - layout.right.to_pt();
                let columns = document.page_setup().columns_of(&layout);
                for (x, w) in columns.spans(across.max(1.0)) {
                    add(from + x, y0, w, y1 - y0);
                }
            }
        }
        for placed in &page.objects {
            if placed.object.text_box().is_some() {
                add(
                    f64::from(placed.x),
                    f64::from(placed.y),
                    f64::from(placed.width),
                    f64::from(placed.height),
                );
            }
        }
    }
    out
}

impl TextEditor {
    /// Shows or hides the layout view (INT-09).
    pub fn set_show_layout(&self, show: bool) {
        self.state.borrow_mut().show_layout = show;
        self.show_outlines();
    }

    /// Shows the outlines of the layout view, when it is on.
    pub(super) fn show_outlines(&self) {
        let outlines = {
            let state = self.state.borrow();
            // Screen View has no layout to show (PXV-01).
            if state.show_layout && state.screen.is_none() {
                outlines(Self::main_document(&state), Self::main_layout(&state))
            } else {
                Vec::new()
            }
        };
        self.view.set_outlines(outlines);
    }

    /// Shows or hides the guides fixed on the pages: Show Guides.
    pub fn set_show_guides(&self, show: bool) {
        self.state.borrow_mut().shown_guides.own = show;
        self.show_guides();
    }

    /// Shows or hides the guides of the page templates: Show Page
    /// Template Guides.
    pub fn set_show_template_guides(&self, show: bool) {
        self.state.borrow_mut().shown_guides.template = show;
        self.show_guides();
    }

    /// The guides that show, and that objects snap to: those of the pages
    /// and those of their templates.
    pub(super) fn guides_in_sight(state: &State) -> (Vec<FixedGuide>, Vec<FixedGuide>) {
        let document = Self::main_document(state);
        let shown = state.shown_guides;
        let own = document.text_settings().guides.clone();
        // While the page templates are edited, the guides on the pages
        // are theirs.
        if state.template_pages.is_some() {
            return (Vec::new(), if shown.template { own } else { Vec::new() });
        }
        (
            if shown.own { own } else { Vec::new() },
            if shown.template {
                document.template_guides()
            } else {
                Vec::new()
            },
        )
    }

    /// Shows the guides fixed on the pages, but one being moved, which
    /// shows where it goes.
    pub(super) fn show_guides(&self) {
        let (own, template, dragged) = {
            let state = self.state.borrow();
            let (mut own, mut template) = Self::guides_in_sight(&state);
            let drag = state.guide_drag;
            if let Some(index) = drag.and_then(|d| d.index) {
                let guides = if state.template_pages.is_some() {
                    &mut template
                } else {
                    &mut own
                };
                if index < guides.len() {
                    guides.remove(index);
                }
            }
            (own, template, drag.and_then(|d| d.guide))
        };
        let of_template = self.editing_page_templates();
        self.view.set_fixed_guides(own, template);
        self.view
            .set_dragged_guide(dragged.map(|g| (g, of_template)));
    }

    /// The page that Clear All Guides, Copy Guides and Paste Guides are
    /// for.
    fn guides_page(&self) -> u32 {
        let page = self.view.current_page().or_else(|| self.cursor_page());
        page.and_then(|p| u32::try_from(p).ok()).unwrap_or(0)
    }

    /// The guides on the page in sight, without those of its template.
    pub fn guides_on_page(&self) -> Vec<FixedGuide> {
        let page = self.guides_page();
        let state = self.state.borrow();
        Self::main_document(&state).guides_on(page).collect()
    }

    /// Takes the guides off the page in sight: Clear All Guides.
    pub fn clear_guides(&self) {
        let page = self.guides_page();
        self.change_guides("Clear All Guides", |edit| edit.clear_guides(page));
    }

    /// Keeps the guides of the slide in sight for Paste Guides: Copy
    /// Guides.
    pub fn copy_guides(&self) {
        COPIED.replace(self.guides_on_page());
    }

    /// Whether Paste Guides has guides to add.
    pub fn has_copied_guides() -> bool {
        COPIED.with_borrow(|guides| !guides.is_empty())
    }

    /// Adds the guides copied to the slide in sight: Paste Guides.
    pub fn paste_guides(&self) {
        let page = self.guides_page();
        let copied = COPIED.with_borrow(Clone::clone);
        self.change_guides("Paste Guides", |edit| edit.paste_guides(page, &copied));
    }

    /// Changes the guides of the document, out of a header or a note
    /// being edited.
    fn change_guides(
        &self,
        name: &str,
        change: impl FnOnce(&mut desk_model::Edit) -> Result<(), desk_model::ModelError>,
    ) {
        if self.story().is_some() {
            self.leave_story(None);
        }
        self.format_edit(name, change);
        self.show_guides();
    }

    /// Follows a guide dragged out of a ruler, to a point of the ruler:
    /// one across the page from the ruler above the pages, or down it
    /// from the one beside them. It shows only while the pointer is over
    /// a page.
    pub fn drag_guide_from_ruler(
        &self,
        ruler: &impl IsA<gtk::Widget>,
        vertical: bool,
        x: f64,
        y: f64,
    ) {
        let guide = self
            .view
            .page_at_widget(ruler, x, y)
            .filter(|(_, _, _, inside)| *inside)
            .and_then(|(page, px, py, _)| {
                let (ax, ay) = self.view.to_area(page, px, py)?;
                self.guide_at(vertical, ax, ay)
            });
        self.state.borrow_mut().guide_drag = Some(GuideDrag { index: None, guide });
        self.show_guides();
    }

    /// Ends a drag of a guide, out of a ruler or along the page: the guide
    /// stays where it is let go, or goes when it is off the pages.
    pub fn end_guide_drag(&self) {
        let Some(drag) = self.state.borrow_mut().guide_drag.take() else {
            return;
        };
        let before = self.main_guides();
        let mut guides = before.clone();
        if let Some(index) = drag.index
            && index < guides.len()
        {
            guides.remove(index);
        }
        guides.extend(drag.guide.filter(|g| !guides.contains(g)));
        guides.sort();
        if guides == before {
            self.show_guides();
            return;
        }
        let name = match (drag.index, drag.guide) {
            (None, _) => "Add Guide",
            (Some(_), Some(_)) => "Move Guide",
            (Some(_), None) => "Remove Guide",
        };
        self.change_guides(name, |edit| edit.set_guides(guides));
        // A guide made while the guides are hidden shows them.
        let (shown, action) = {
            let state = self.state.borrow();
            if state.template_pages.is_some() {
                (state.shown_guides.template, "win.show-template-guides")
            } else {
                (state.shown_guides.own, "win.show-guides")
            }
        };
        if !shown {
            self.view.area().activate_action(action, None).ok();
        }
    }

    fn main_guides(&self) -> Vec<FixedGuide> {
        Self::main_document(&self.state.borrow())
            .text_settings()
            .guides
            .clone()
    }

    /// Takes a fixed guide that a press on a page is on, to move it.
    pub(super) fn press_guide(&self, page: usize, x: f32, y: f32) -> bool {
        let reach = REACH / self.view.scale();
        let shown = self.state.borrow().shown_guides;
        let hidden = if self.editing_page_templates() {
            !shown.template
        } else {
            !shown.own
        };
        if hidden {
            return false;
        }
        let found = self.main_guides().iter().position(|g| {
            let along = if g.vertical { x } else { y };
            g.is_on(page) && (f64::from(along) - g.at.to_pt()).abs() <= reach
        });
        let Some(index) = found else {
            return false;
        };
        let guide = self.main_guides()[index];
        self.state.borrow_mut().guide_drag = Some(GuideDrag {
            index: Some(index),
            guide: Some(guide),
        });
        self.show_guides();
        true
    }

    /// Follows the pointer in a drag of a fixed guide along the page, to a
    /// point of the area. Whether such a drag is going on.
    pub(super) fn drag_guide(&self, x: f64, y: f64) -> bool {
        let Some(drag) = self.state.borrow().guide_drag else {
            return false;
        };
        let Some(vertical) = drag.guide.map(|g| g.vertical).or_else(|| {
            drag.index
                .and_then(|i| self.main_guides().get(i).map(|g| g.vertical))
        }) else {
            return true;
        };
        let guide = self.guide_at(vertical, x, y);
        self.state.borrow_mut().guide_drag = Some(GuideDrag { guide, ..drag });
        self.show_guides();
        true
    }

    /// The guide at a point of the area, or none off the pages.
    fn guide_at(&self, vertical: bool, x: f64, y: f64) -> Option<FixedGuide> {
        let (page, px, py) = self.view.page_at(x, y)?;
        // On the page as it is laid out, turned for vertical text (W071).
        let setup = Self::main_document(&self.state.borrow())
            .page_setup()
            .text_frame();
        let (width, height) = (setup.width.to_pt(), setup.height.to_pt());
        let on = (0.0..=width).contains(&px) && (0.0..=height).contains(&py);
        on.then(|| FixedGuide {
            page: Some(page as u32),
            vertical,
            at: Length::from_pt(if vertical { px } else { py }),
        })
    }
}

#[cfg(test)]
mod tests {
    use desk_model::{Columns, Document, Editor};

    use super::outlines;

    #[test]
    fn int_09_est_03_the_layout_view_outlines_the_body_the_margins_and_the_columns() {
        let mut editor = Editor::new(Document::new_word_processing());
        editor
            .edit("Columns", |edit| {
                let mut setup = *edit.document().page_setup();
                setup.layout.columns = Columns::equal(2, Columns::DEFAULT_GAP);
                edit.set_page_setup(setup)
            })
            .unwrap();
        let layout = crate::lay_out(editor.document());
        let setup = *editor.document().page_setup();
        let boxes: Vec<_> = outlines(editor.document(), &layout)
            .into_iter()
            .map(|o| o.rect)
            .collect();
        let (width, margin) = (setup.width.to_pt(), setup.margin_left.to_pt());
        // The body, inside the margins of an inch.
        let body = boxes[0];
        assert_eq!((body.0, body.1), (margin, setup.margin_top.to_pt()));
        assert!((body.2 - (width - 2.0 * margin)).abs() < 0.01);
        // The three fields of the header and of the footer (PS-0692), and
        // the two columns of the body.
        assert_eq!(boxes.len(), 9);
        let headers: Vec<_> = boxes[1..7].iter().step_by(2).collect();
        assert_eq!(headers[0].0, margin);
        assert!((headers[1].0 - (headers[0].0 + headers[0].2)).abs() < 0.01);
        assert!((headers[2].0 + headers[2].2 - (width - margin)).abs() < 0.01);
        let columns = &boxes[7..];
        assert_eq!(columns[0].0, margin);
        assert!((columns[1].0 + columns[1].2 - (width - margin)).abs() < 0.01);
        assert!(columns[0].0 + columns[0].2 < columns[1].0);
    }

    #[test]
    fn obj_28_objects_snap_to_the_fixed_guides() {
        use desk_model::{FixedGuide, Length};
        let editor = Editor::new(Document::new_word_processing());
        let layout = crate::lay_out(editor.document());
        let guide = FixedGuide {
            page: Some(0),
            vertical: true,
            at: Length::from_pt(201.0),
        };
        let snaps = super::super::snaps::Snaps::new(&layout, 0, &[]).with_fixed(&[guide]);
        let ((dx, _), _) = snaps.moved((199.0, 300.0, 230.0, 320.0), 5.0, (true, true));
        assert!((dx - 2.0).abs() < 0.01);
        // A guide belongs to its page, as in Pages: the objects of another
        // page do not snap to it.
        let other = FixedGuide {
            page: Some(1),
            ..guide
        };
        let snaps = super::super::snaps::Snaps::new(&layout, 0, &[]).with_fixed(&[other]);
        let ((dx, _), _) = snaps.moved((199.0, 300.0, 230.0, 320.0), 5.0, (true, true));
        assert_eq!(dx, 0.0);
    }

    fn guide(page: u32, at: f64) -> desk_model::FixedGuide {
        desk_model::FixedGuide {
            page: Some(page),
            vertical: true,
            at: desk_model::Length::from_pt(at),
        }
    }

    /// The page a guide is on, whether it runs down it, and where it is.
    fn places(editor: &super::TextEditor) -> Vec<(Option<u32>, f64)> {
        let document = editor.document();
        let guides = &document.text_settings().guides;
        guides.iter().map(|g| (g.page, g.at.to_pt())).collect()
    }

    /// W124, AC-21 to AC-23: what each change of a guide is called, the
    /// guides of a page cleared together, and hidden ones that nothing
    /// takes or snaps to.
    #[test]
    fn w124_guides_are_made_moved_hidden_and_cleared() {
        crate::with_gtk(|| {
            let view = crate::view::DocumentView::new();
            let editor = super::TextEditor::new(&view, Document::new_page_layout());
            let let_go = |index, guide| {
                editor.state.borrow_mut().guide_drag = Some(super::GuideDrag { index, guide });
                editor.end_guide_drag();
                editor.undo_name()
            };
            let name = |name: &str| Some(name.to_owned());
            // One that never came to a page changes nothing.
            assert_eq!(let_go(None, None), None);
            assert_eq!(let_go(None, Some(guide(0, 90.0))), name("Add Guide"));
            assert_eq!(let_go(Some(0), Some(guide(0, 120.0))), name("Move Guide"));
            assert_eq!(places(&editor), [(Some(0), 120.0)]);
            assert_eq!(let_go(Some(0), None), name("Remove Guide"));
            assert!(places(&editor).is_empty());
            editor.undo();

            let seen = || super::TextEditor::guides_in_sight(&editor.state.borrow()).0;
            assert_eq!(seen(), [guide(0, 120.0)]);
            // A click on one moves nothing.
            assert!(editor.press_guide(0, 120.0, 300.0));
            editor.end_guide_drag();
            assert_eq!(editor.undo_name(), name("Move Guide"));
            editor.set_show_guides(false);
            assert!(seen().is_empty());
            assert!(!editor.press_guide(0, 120.0, 300.0));
            // They can be cleared all the same.
            editor.clear_guides();
            assert!(places(&editor).is_empty());
            assert_eq!(editor.undo_name(), name("Clear All Guides"));
            assert!(editor.guides_on_page().is_empty());
        });
    }

    /// PS-3269, AC-24: a guide put on a page template shows on the pages
    /// that have it, and is not taken there.
    #[test]
    fn w124_the_guides_of_a_page_template_show_on_its_pages() {
        crate::with_gtk(|| {
            let view = crate::view::DocumentView::new();
            let editor = super::TextEditor::new(&view, Document::new_page_layout());
            editor.create_page_template("Chapter");
            assert!(editor.edit_page_templates());
            editor.state.borrow_mut().guide_drag = Some(super::GuideDrag {
                index: None,
                guide: Some(guide(0, 90.0)),
            });
            editor.end_guide_drag();
            let seen = || super::TextEditor::guides_in_sight(&editor.state.borrow());
            assert_eq!(seen(), (vec![], vec![guide(0, 90.0)]));
            editor.finish_page_templates();
            editor.add_page_from_template("Chapter");
            editor.add_page_from_template("Chapter");
            assert!(places(&editor).is_empty());
            let on = seen().1;
            assert!(on.contains(&guide(1, 90.0)) && on.contains(&guide(2, 90.0)));
            assert!(!editor.press_guide(1, 90.0, 300.0));
            editor.set_show_template_guides(false);
            assert_eq!(seen(), (vec![], vec![]));
        });
    }

    /// KXVI-11, AC-25: the guides of a slide are copied to another, beside
    /// those it has.
    ///
    /// S046.
    #[test]
    fn s046_the_guides_of_a_slide_are_pasted_on_another() {
        crate::with_gtk(|| {
            let mut document = Editor::new(Document::new_presentation());
            document
                .edit("Slides", |edit| {
                    edit.add_layout_page(0)?;
                    edit.set_guides(vec![guide(0, 90.0), guide(1, 50.0)])
                })
                .unwrap();
            let view = crate::view::DocumentView::new();
            let editor = super::TextEditor::new(&view, document.snapshot());
            assert_eq!(editor.guides_on_page(), [guide(0, 90.0)]);
            editor.copy_guides();
            assert!(super::TextEditor::has_copied_guides());
            editor.go_to_page(1);
            editor.paste_guides();
            assert_eq!(
                places(&editor),
                [(Some(0), 90.0), (Some(1), 50.0), (Some(1), 90.0)]
            );
            assert_eq!(editor.undo_name().as_deref(), Some("Paste Guides"));
        });
    }
}
