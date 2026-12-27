// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The knob of the slider of an interactive chart dragged, as in Pages
//! 15.4 (B-084): a press on the slider shows the nearest data set, the
//! knob follows the pointer through the data sets while the button is
//! down, and the release keeps the one shown as one change to undo.

use std::sync::Arc;

use desk_model::{Chart, NodeId, ObjectKind};

use super::TextEditor;
use super::objects::find;

/// The slider of an interactive chart being dragged.
#[derive(Clone, Debug)]
pub(super) struct SliderDrag {
    /// The chart.
    id: NodeId,
    /// The page it is on.
    page: usize,
    /// The data set the knob shows now.
    shown: usize,
}

impl TextEditor {
    /// Starts a drag of the slider of an interactive chart, showing the
    /// data set `shown` that the press landed on. Whether it started.
    pub(super) fn start_slider_drag(&self, id: NodeId, page: usize, shown: usize) -> bool {
        if self.chart_of(id).and_then(|c| c.interactive).is_none() {
            return false;
        }
        self.state.borrow_mut().slider_drag = Some(SliderDrag {
            id,
            page,
            shown: usize::MAX,
        });
        self.preview_data_set(shown);
        true
    }

    /// Moves the knob to the data set nearest the pointer, at `(x, y)` in
    /// the view, along the slider wherever the pointer is across it.
    /// Whether a slider is being dragged.
    pub(super) fn drag_slider(&self, x: f64, y: f64) -> bool {
        let Some((id, page)) = self
            .state
            .borrow()
            .slider_drag
            .as_ref()
            .map(|d| (d.id, d.page))
        else {
            return false;
        };
        // Along the page the chart is on, wherever the pointer is.
        let Some((px, py)) = self.view.from_area(page, x, y) else {
            return true;
        };
        let shown = {
            let state = self.state.borrow();
            find(&state.layout, id).and_then(|(_, placed)| {
                let controls = placed.chart.as_ref()?.drawing.controls?;
                controls.slide(placed.to_frame(px as f32, py as f32).0)
            })
        };
        if let Some(shown) = shown {
            self.preview_data_set(shown);
        }
        true
    }

    /// Ends a drag of the slider, keeping the data set it shows as one
    /// change, or none when it shows the one shown before. The chart is
    /// taken as the document has it now, which an undo during the drag
    /// may have changed.
    pub(super) fn end_slider_drag(&self) {
        let Some(drag) = self.state.borrow_mut().slider_drag.take() else {
            return;
        };
        let Some(chart) = self.chart_of(drag.id) else {
            // Gone with the drag: the layout of the document has none.
            return;
        };
        // The preview goes, so that the page shows the document.
        self.relayout_chart(drag.id, &chart);
        let before = chart.interactive.map(|i| i.shown as usize);
        if before.is_none_or(|before| before == drag.shown) {
            self.show_pages();
            return;
        }
        self.select_objects(vec![drag.id]);
        self.show_data_set(drag.shown);
    }

    /// Shows a data set of the chart of the slider being dragged on the
    /// page, without changing the document.
    fn preview_data_set(&self, shown: usize) {
        let id = {
            let mut state = self.state.borrow_mut();
            let Some(id) = state.slider_drag.as_ref().map(|d| d.id) else {
                return;
            };
            // A layout made meanwhile shows the document: the preview is
            // made again.
            let showing = find(&state.layout, id)
                .and_then(|(_, placed)| placed.chart.as_ref()?.drawing.controls)
                .map(|c| c.shown);
            let Some(drag) = state.slider_drag.as_mut() else {
                return;
            };
            if drag.shown == shown && showing == Some(shown) {
                return;
            }
            drag.shown = shown;
            id
        };
        // The chart as the document has it now, with that data set.
        let Some(mut chart) = self.chart_of(id) else {
            return;
        };
        if let Some(interactive) = Arc::make_mut(&mut chart).interactive.as_mut() {
            interactive.shown = u32::try_from(shown).unwrap_or(u32::MAX);
        }
        self.relayout_chart(id, &chart);
        self.show_pages();
    }

    /// Shows the selected chart on the page as `change` leaves it, without
    /// changing the document. A change that does nothing shows it as it is.
    pub(crate) fn preview_chart(&self, change: impl FnOnce(&mut Chart)) {
        let Some(mut chart) = self.selected_chart() else {
            return;
        };
        if let Some(id) = self.selected_objects().first().copied() {
            change(Arc::make_mut(&mut chart));
            self.relayout_chart(id, &chart);
            self.show_pages();
        }
    }

    /// Lays out a chart again where it is placed, as `chart`.
    fn relayout_chart(&self, id: NodeId, chart: &Arc<Chart>) {
        let mut state = self.state.borrow_mut();
        let state = &mut *state;
        let document = state.editor.document();
        let locale = document.locale();
        for page in &mut state.layout.pages {
            for placed in page.objects.iter_mut().filter_map(|o| o.inner_mut(id)) {
                let laid = crate::with_text_system(|system| {
                    desk_layout::lay_out_chart(
                        document,
                        chart,
                        placed.width,
                        placed.height,
                        system,
                        &locale,
                    )
                });
                placed.object.kind = ObjectKind::Chart(chart.clone());
                placed.chart = Some(Arc::new(laid));
            }
        }
    }
}
