// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The button Edit Data below the selected chart (GRF-03, C5-chart-data),
//! which opens the panel of its data.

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
            .action_name("win.edit-chart-data")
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
    }

    /// Shows the button below the selected chart, when its data may be
    /// edited, or hides it: while a drag moves the chart too.
    pub(super) fn show_chart_data_button(&self) {
        let edited = self.edits_chart_data();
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

    /// Whether what is selected is one chart whose data the panel edits: not
    /// a locked one, nor one of cells (T117).
    pub(crate) fn edits_chart_data(&self) -> bool {
        self.selected_chart()
            .is_some_and(|chart| chart.cells.is_none())
            && !self.selection_locked()
    }
}
