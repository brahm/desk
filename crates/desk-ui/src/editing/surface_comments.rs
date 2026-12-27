// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The comments on the sheets and the slides themselves, as the editor adds,
//! writes, moves and shows them (T174, S158, D-168).

use std::rc::Rc;

use desk_model::{Comment, CommentSurface, Edit, Frame, ModelError, NEW_COMMENT_AT, NodeId};
use gtk::glib;

use super::{ReviewItem, TextEditor};
use crate::comments_page::{ShownAuthors, author, palette, shown_date};
use crate::surface_comments::{Said, Shown, Tell};

/// How many boxes show at most: each is widgets, and a file may have any
/// number of them. The Comments page lists them all.
// shortcut: the first 200 comments of a sheet or a slide have a box, until a real sheet has more
const MOST: usize = 200;

/// How far from the edges of its surface a box can be moved, in points:
/// some of its heading stays on it, to take it again.
const REACH: f64 = 24.0;

/// How far a box can be moved on a sheet, which has no edges, in points.
const FARTHEST: f64 = 100_000.0;

impl TextEditor {
    /// Keeps the boxes of the comments over their sheets and slides, from
    /// now on.
    pub(super) fn follow_surface_comments(&self) {
        let layer = self.state.borrow().surface_comments.widget().clone();
        self.lay_over(layer);
        let weak = self.downgrade();
        // The view tells that its pages moved while it is laid out, when
        // no box can move.
        self.view.connect_moved(move || {
            let weak = weak.clone();
            glib::idle_add_local_once(move || {
                if let Some(this) = weak.upgrade() {
                    this.show_surface_comments();
                    this.show_cell_control();
                    this.show_chart_data_button();
                    this.show_formula();
                    this.show_name();
                    this.suggest_values();
                }
            });
        });
    }

    /// Shows the boxes of the comments of the sheet or the slide in sight.
    pub(super) fn show_surface_comments(&self) {
        let document = self.document();
        let boxes = self.state.borrow().surface_comments.clone();
        let mut shown = Vec::new();
        let mut room: Vec<(usize, (f64, f64))> = Vec::new();
        let hidden = self.state.borrow().comments_hidden;
        if document.is_spreadsheet() && !hidden {
            for (id, sheet) in document.surface_comments() {
                let comment = document.comments().get(id);
                let Some(on) = comment.and_then(|c| c.surface) else {
                    continue;
                };
                let right = on.frame.x.to_pt() + on.frame.width.to_pt();
                let bottom = on.frame.y.to_pt() + on.frame.height.to_pt();
                match room.last_mut() {
                    Some((last, (w, h))) if *last == sheet => {
                        (*w, *h) = (w.max(right), h.max(bottom));
                    }
                    _ => room.push((sheet, (right, bottom))),
                }
            }
        }
        self.view.set_comment_room(room);
        if !hidden {
            // One sheet or slide shows at a time.
            let in_sight = self.view.current_page();
            let palette = palette(&document);
            let authors = ShownAuthors::now();
            let now = glib::DateTime::now_local().ok();
            let editable = !self.is_locked();
            for (id, page) in document.surface_comments() {
                let Some(comment) = document.comments().get(id) else {
                    continue;
                };
                let Some(place) = comment
                    .surface
                    .filter(|_| in_sight == Some(page))
                    .and_then(|on| self.over(page, on.frame))
                else {
                    continue;
                };
                shown.push(Shown {
                    id,
                    author: authors.name(&comment.author).to_owned(),
                    color: palette.color(&comment.author),
                    date: comment
                        .date
                        .as_deref()
                        .zip(now.as_ref())
                        .map(|(d, now)| shown_date(d, now)),
                    text: comment.text.to_string(),
                    place,
                    editable,
                });
                if shown.len() == MOST {
                    break;
                }
            }
        }
        let weak = self.downgrade();
        let tell: Tell = Rc::new(move |id, said| {
            if let Some(this) = weak.upgrade() {
                this.surface_comment_said(id, said);
            }
        });
        boxes.show(shown, &tell);
    }

    /// Where a frame of a page is over the canvas.
    fn over(&self, page: usize, frame: Frame) -> Option<(f64, f64, f64, f64)> {
        let (x, y) = (frame.x.to_pt(), frame.y.to_pt());
        let end = (x + frame.width.to_pt(), y + frame.height.to_pt());
        self.view.to_area_rect(page, (x, y), end)
    }

    /// Does what a person did with the box of a comment.
    fn surface_comment_said(&self, id: NodeId, said: Said) {
        match said {
            Said::Entered => {
                self.unselect();
                self.state.borrow_mut().reviewed = Some(ReviewItem::Comment(id));
                self.selection_changed();
            }
            Said::Left => self.focus(),
            Said::Deleted => {
                self.delete_comment(id);
                self.focus();
            }
            Said::Wrote { text, joins } => {
                self.change_surface_comment("Edit Comment", id, joins, |comment| {
                    comment.text = text.into();
                });
            }
            Said::Placed {
                place,
                resized,
                joins,
            } => self.place_surface_comment(id, place, resized, joins),
        }
    }

    /// Takes the selection off the text and the objects, so that what is
    /// chosen is the sheet or the slide, or a comment on it.
    pub(super) fn unselect(&self) {
        if self.story().is_some() {
            self.leave_story(None);
        }
        if self.has_selected_objects() {
            self.select_objects(Vec::new());
        }
    }

    /// Moves the box of a comment to a place over the canvas, or resizes
    /// it.
    fn place_surface_comment(
        &self,
        id: NodeId,
        (left, top, width, height): (f64, f64, f64, f64),
        resized: bool,
        joins: bool,
    ) {
        let document = self.document();
        let surfaces = document.surface_comments();
        let Some(&(_, page)) = surfaces.iter().find(|(c, _)| *c == id) else {
            return;
        };
        let (Some((x0, y0)), Some((x1, y1))) = (
            self.view.from_area(page, left, top),
            self.view.from_area(page, left + width, top + height),
        ) else {
            return;
        };
        // A sheet goes on as far as what is on it.
        let (page_width, page_height) = match self.view.page_size(page) {
            Some(size) if document.is_presentation() => size,
            _ => (FARTHEST, FARTHEST),
        };
        let on = |at: f64, size: f64| at.clamp(0.0, (size - REACH).max(0.0));
        let name = if resized {
            "Resize Comment"
        } else {
            "Move Comment"
        };
        self.change_surface_comment(name, id, joins, |comment| {
            let Some(surface) = &mut comment.surface else {
                return;
            };
            let frame = &mut surface.frame;
            let new = Frame::from_pt(on(x0, page_width), on(y0, page_height), x1 - x0, y1 - y0);
            if resized {
                (frame.width, frame.height) = (new.width, new.height);
            } else {
                (frame.x, frame.y) = (new.x, new.y);
            }
        });
    }

    /// Changes a comment on a sheet or a slide, in a step of its own or, as
    /// each letter typed, in the one before.
    fn change_surface_comment(
        &self,
        name: &str,
        id: NodeId,
        joins: bool,
        change: impl FnOnce(&mut Comment),
    ) {
        let Some(old) = self.document().comments().get(id).cloned() else {
            return;
        };
        let mut new = old.clone();
        change(&mut new);
        if new == old || self.refuse_if_locked() {
            return;
        }
        let edit = |edit: &mut Edit| -> Result<(), ModelError> { edit.set_comment(id, Some(new)) };
        let selection = self.selection();
        let result = {
            let mut state = self.state.borrow_mut();
            state.typing = false;
            if joins {
                state
                    .editor
                    .edit_continuing(name, edit)
                    .map(|(_, joined)| joined)
            } else {
                state.editor.edit(name, edit).map(|()| false)
            }
        };
        match result {
            Ok(joined) => {
                if !joined {
                    self.state.borrow_mut().record(selection, selection);
                }
                self.after_change(selection);
            }
            Err(error) => glib::g_warning!("desk", "cannot change the comment: {error}"),
        }
    }

    /// Puts a comment on the sheet or the slide `on` itself, at the top
    /// left of the part of it in sight and clear of those there, by the
    /// author of this computer. Its box is empty, and takes the keyboard.
    pub fn comment_on_surface(&self, on: NodeId) -> Option<NodeId> {
        let id = self.add_comment_on(super::CommentTarget::Surface(on), &author(), "")?;
        self.select_comment(id);
        self.focus_surface_comment(id);
        Some(id)
    }

    /// Puts the keyboard in the box of a comment on a sheet or a slide;
    /// false for a comment on something else, which has no box.
    pub fn focus_surface_comment(&self, id: NodeId) -> bool {
        let document = self.document();
        let on = document.comments().get(id).and_then(|c| c.surface);
        if on.is_some() {
            let boxes = self.state.borrow().surface_comments.clone();
            boxes.focus(id);
        }
        on.is_some()
    }

    /// Where a new comment on a sheet or a slide goes: in the middle of the
    /// slide or of what is in sight of the sheet, as Keynote and Numbers 16.0
    /// put it, and a little aside when another is there.
    pub(super) fn new_surface_comment(&self, on: NodeId) -> CommentSurface {
        let document = self.document();
        let page = document.surface_index(on);
        let room = if document.is_presentation() {
            page.and_then(|page| self.view.page_size(page))
                .map(|(width, height)| (0.0, 0.0, width, height))
        } else {
            page.filter(|&page| self.view.current_page() == Some(page))
                .and_then(|_| self.view.in_sight())
        };
        let (width, height) = desk_model::NEW_COMMENT_SIZE;
        let (x, y) = room.map_or(NEW_COMMENT_AT, |(left, top, right, bottom)| {
            // What is in sight may be smaller than the box.
            (
                (f64::midpoint(left, right) - width / 2.0)
                    .max(left)
                    .max(0.0),
                (f64::midpoint(top, bottom) - height / 2.0)
                    .max(top)
                    .max(0.0),
            )
        });
        let taken: Vec<Frame> = document
            .comments()
            .iter()
            .filter_map(|c| c.surface.filter(|s| s.id == on))
            .map(|s| s.frame)
            .collect();
        let mut frame = Frame::from_pt(x, y, width, height);
        while taken.iter().any(|t| (t.x, t.y) == (frame.x, frame.y)) {
            frame = Frame::from_pt(
                frame.x.to_pt() + REACH,
                frame.y.to_pt() + REACH,
                frame.width.to_pt(),
                frame.height.to_pt(),
            );
        }
        CommentSurface { id: on, frame }
    }
}
