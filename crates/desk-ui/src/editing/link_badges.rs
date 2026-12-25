// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The badge of an object with a link: a round arrow at its lower right
//! corner, whose click opens the popover of the link (B-316).

use std::sync::Arc;

use desk_layout::{DocumentLayout, PlacedObject};
use desk_model::NodeId;
use gtk::prelude::*;

use super::TextEditor;
use super::objects::PRESSED_ON;
use crate::view::LinkBadge;

/// How far the center of the badge is from the two edges beside it, in
/// pixels.
const INSIDE: f64 = 14.0;

/// The badges of the objects with a link, those inside groups too, with
/// the object and the link of each.
fn link_badges(layout: &DocumentLayout) -> Vec<(NodeId, Arc<str>, LinkBadge)> {
    fn linked(placed: &PlacedObject) -> bool {
        placed.object.link.is_some() || placed.children.iter().any(linked)
    }
    fn add(badges: &mut Vec<(NodeId, Arc<str>, LinkBadge)>, page: usize, placed: &PlacedObject) {
        if !linked(placed) {
            return;
        }
        if let Some(link) = &placed.object.link {
            let point = |dx: f32, dy: f32| {
                let (x, y) = placed.to_page(placed.width - dx, placed.height - dy);
                (f64::from(x), f64::from(y))
            };
            let (corner, inside) = (point(0.0, 0.0), point(1.0, 1.0));
            let inward = (
                (inside.0 - corner.0) * INSIDE,
                (inside.1 - corner.1) * INSIDE,
            );
            let badge = LinkBadge {
                page,
                corner,
                inward,
            };
            badges.push((placed.object.id, link.clone(), badge));
        }
        for member in placed.members() {
            add(badges, page, &member);
        }
    }
    let mut badges = Vec::new();
    for (page, layout) in layout.pages.iter().enumerate() {
        for placed in &layout.objects {
            add(&mut badges, page, placed);
        }
    }
    badges
}

impl TextEditor {
    /// Shows the badges, but while a drag moves the objects. The objects
    /// in the flow of Screen View are not selected, and have none.
    pub(super) fn show_link_badges(&self) {
        let badges = {
            let state = self.state.borrow();
            match state.object_drag.is_some() || state.screen.is_some() {
                true => Vec::new(),
                false => link_badges(Self::main_layout(&state))
                    .into_iter()
                    .map(|(.., badge)| badge)
                    .collect(),
            }
        };
        self.view.set_link_badges(badges);
    }

    /// The object whose badge is under a point of the area, with its page
    /// and its link.
    pub(super) fn link_badge_at(&self, x: f64, y: f64) -> Option<(usize, NodeId, Arc<str>)> {
        let state = self.state.borrow();
        if state.screen.is_some() {
            return None;
        }
        link_badges(Self::main_layout(&state))
            .into_iter()
            .rev()
            .find(|(.., badge)| self.view.on_link_badge(badge, x, y))
            .map(|(id, link, badge)| (badge.page, id, link))
    }

    /// Answers a press on a badge: selects its object and opens the
    /// popover of the link, as Edit Link does.
    pub(super) fn press_link_badge(&self, x: f64, y: f64) -> bool {
        let Some((page, id, _)) = self.link_badge_at(x, y) else {
            return false;
        };
        PRESSED_ON.set(Some(page));
        self.leave_story(None);
        self.select_objects(vec![id]);
        // Off only where the window has no such command, as in a test.
        let _ = self.view.area().activate_action("win.edit-link", None);
        true
    }
}
