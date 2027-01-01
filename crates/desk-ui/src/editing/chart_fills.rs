// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A fill of Chart Colors dropped on a series or a slice of the selected
//! chart, as in iWork '09 (T126, GRF-11, C5-chart-panes AC-66).

use std::cell::Cell;
use std::rc::Rc;

use desk_model::chart::{Chart, SeriesFill};
use gtk::gdk::DragAction;
use gtk::glib;
use gtk::prelude::*;

use super::TextEditor;

/// A fill on its way to a series.
#[derive(Clone, Debug, glib::Boxed)]
#[boxed_type(name = "DeskDraggedFill")]
pub(crate) struct DraggedFill(pub(crate) SeriesFill);

fn give(chart: &mut Chart, s: usize, fill: &SeriesFill) {
    if let Some(style) = chart.styles_mut().get_mut(s) {
        style.fill = fill.clone();
    }
}

impl TextEditor {
    /// Takes a fill dragged from Chart Colors. The series under it shows it
    /// before the drop.
    pub(super) fn connect_fill_drop(&self) {
        let drop = gtk::DropTarget::new(DraggedFill::static_type(), DragAction::COPY);
        // The motion has the fill too, and not the drop alone.
        drop.set_preload(true);
        let shown = Rc::new(Cell::new(None));
        let (weak, last) = (self.downgrade(), shown.clone());
        drop.connect_motion(move |drop, x, y| {
            let Some(this) = weak.upgrade() else {
                return DragAction::empty();
            };
            let over = this.series_under(x, y);
            // The fill comes a moment after the pointer.
            let fill = drop.value_as::<DraggedFill>();
            let shows = over.filter(|_| fill.is_some());
            if last.replace(shows) != shows {
                this.preview_chart(|chart| {
                    if let Some((s, fill)) = over.zip(fill) {
                        give(chart, s, &fill.0);
                    }
                });
            }
            over.map_or(DragAction::empty(), |_| DragAction::COPY)
        });
        let (weak, last) = (self.downgrade(), shown.clone());
        drop.connect_leave(move |_| {
            if let Some(this) = weak.upgrade()
                && last.take().is_some()
            {
                this.preview_chart(|_| {});
            }
        });
        let weak = self.downgrade();
        drop.connect_drop(move |_, value, x, y| {
            shown.set(None);
            let fill = value.get::<DraggedFill>().ok();
            let dropped = weak.upgrade().zip(fill);
            dropped.is_some_and(|(this, fill)| this.drop_fill(&fill, x, y))
        });
        self.attach(drop);
    }

    /// The series or the slice of the selected chart at a point of the window,
    /// when a change can be made to it.
    fn series_under(&self, x: f64, y: f64) -> Option<usize> {
        let (page, x, y) = self.view.page_at(x, y)?;
        let chart = self.selected_chart().filter(|_| !self.selection_locked());
        let id = *self
            .selected_objects()
            .first()
            .filter(|_| chart.is_some())?;
        let on_page = super::objects::find(&self.state.borrow().layout, id)?.0 == page;
        on_page.then(|| self.series_at(id, x as f32, y as f32))?
    }

    /// Gives a fill to the series under a point of the window. Whether there is
    /// one.
    pub(super) fn drop_fill(&self, fill: &DraggedFill, x: f64, y: f64) -> bool {
        let series = self.series_under(x, y);
        // What the page shows is of the document again.
        self.preview_chart(|_| {});
        if let Some(s) = series {
            self.change_chart("Chart Colors", |chart| give(chart, s, &fill.0));
        }
        series.is_some()
    }
}
