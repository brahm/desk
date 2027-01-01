// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The button Edit Data below the selected chart (GRF-03, C5-chart-data),
//! which opens the panel of its data.

use std::sync::Arc;

use desk_model::{Chart, has_chart_grid};
use gtk::prelude::*;

use super::TextEditor;
use super::objects::find;
use crate::i18n::tr;
use crate::surface_comments::Layer;

/// The room between the chart and its button, in pixels: that of a handle.
const BELOW: f64 = 8.0;

/// The button, over the canvas.
pub(super) struct ChartDataButton {
    layer: Layer,
    button: gtk::Button,
}

impl Default for ChartDataButton {
    fn default() -> Self {
        let button = gtk::Button::builder()
            .label(tr("Edit Data"))
            .css_classes(["suggested-action", "desk-chart-data"])
            .focus_on_click(false)
            .visible(false)
            .build();
        button.set_cursor_from_name(Some("default"));
        let layer = Layer::default();
        layer.put(&button, 0.0, 0.0);
        Self { layer, button }
    }
}

impl TextEditor {
    /// Keeps the button below the selected chart, from now on.
    pub(super) fn follow_chart_data_button(&self) {
        let layer = self.state.borrow().chart_data_button.layer.clone();
        self.lay_over(layer);
        let weak = self.downgrade();
        let button = self.state.borrow().chart_data_button.button.clone();
        button.connect_clicked(move |button| {
            let Some(this) = weak.upgrade() else { return };
            if this.takes_first_cells() {
                this.edit_chart_references();
            } else {
                let _ = button.activate_action("win.edit-chart-data", None);
            }
        });
    }

    /// Shows the button below the selected chart, when its data may be
    /// edited, or hides it: while a drag moves the chart too.
    pub(super) fn show_chart_data_button(&self) {
        let edited = self.has_chart_data() && self.chart_of_references().is_none();
        let label = if self.takes_first_cells() {
            tr("Add Chart Data")
        } else {
            tr("Edit Data")
        };
        let state = self.state.borrow();
        let ChartDataButton { layer, button } = &*state.chart_data_button;
        let place = state.objects.first().filter(|_| edited).and_then(|id| {
            let (page, placed) = find(&state.layout, *id)?;
            let (left, top, right, bottom) = placed.bounds_with_captions();
            let point = |x: f32, y: f32| (f64::from(x), f64::from(y));
            self.view
                .to_area_rect(page, point(left, top), point(right, bottom))
        });
        button.set_visible(place.is_some() && state.object_drag.is_none());
        if let Some((x, y, width, height)) = place {
            button.set_label(&label);
            let size = button.preferred_size().1;
            let x = x + (width - f64::from(size.width())) / 2.0;
            layer.move_(button, x.max(0.0).round(), (y + height + BELOW).round());
        }
    }

    /// Whether the button shows.
    #[cfg(test)]
    pub(crate) fn chart_data_button_shown(&self) -> bool {
        self.state.borrow().chart_data_button.button.is_visible()
    }

    /// Whether what is selected is one chart whose data may change: more than a
    /// table holds may not.
    fn has_chart_data(&self) -> bool {
        let fits = |chart: Arc<Chart>| chart.cells.is_some() || has_chart_grid(&chart);
        self.selected_chart().is_some_and(fits) && !self.selection_locked()
    }

    /// Whether the panel edits these data: not those of a chart of cells (T117).
    pub(crate) fn edits_chart_data(&self) -> bool {
        let own = self.selected_chart();
        own.is_some_and(|chart| chart.cells.is_none()) && self.has_chart_data()
    }

    /// Whether the chart is one of a sheet that has no cells yet
    /// (C5-chart-references AC-1).
    fn takes_first_cells(&self) -> bool {
        self.is_spreadsheet() && self.edits_chart_data()
    }
}
