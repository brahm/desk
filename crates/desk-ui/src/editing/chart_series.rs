// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The series of a chart, or the slices, that a click on them chooses, and the
//! slices pulled out with a drag (GRF-15, C5-chart-panes AC-49 to AC-52).

use desk_layout::PlacedObject;
use desk_model::chart::{Chart, ChartKind, Element, SeriesKind};
use desk_model::{NodeId, ObjectKind};

use super::TextEditor;
use super::objects::find;
use crate::view::ObjectMark;

/// How many bars get handles: more of them would hide the chart.
pub(super) const MOST_HANDLES: usize = 100;

/// Slices being dragged out of a pie.
#[derive(Clone, Copy, Debug)]
pub(super) struct SliceDrag {
    page: usize,
    /// Where it started, in the frame of the chart.
    from: (f32, f32),
    /// The way out of the slice pressed, as long as its radius.
    pub(super) way: (f32, f32),
    /// How much further out the slices are now, in percent of the radius.
    out: f32,
}

/// The series that a chart draws, by the look that each has: a chart of points
/// draws the ones of its y values (W142).
pub(crate) fn drawn_series(chart: &Chart) -> Vec<usize> {
    match chart.kind.has_x_values() {
        true => chart.point_series().iter().map(|own| own.y).collect(),
        false => (0..chart.series_count()).collect(),
    }
}

/// Moves slices out of a pie, or back in.
fn move_slices(chart: &mut Chart, slices: &[usize], out: f32) {
    let styles = chart.styles_mut().iter_mut().enumerate();
    for (_, style) in styles.filter(|(s, _)| slices.contains(s)) {
        style.explode = (f32::from(style.explode) + out).round().clamp(0.0, 100.0) as u8;
    }
}

/// The way out of a slice, as long as the radius of its pie.
fn way_out(placed: &PlacedObject, slice: usize) -> Option<(f32, f32)> {
    let outlines = placed.chart.as_ref()?.outlines(Element::Series(slice));
    // The top of the slice starts at its tip and goes along its arc.
    let (top, _) = outlines.iter().rev().find(|(_, filled)| *filled)?;
    let (tip, arc) = top.split_first()?;
    let middle = arc.get(arc.len() / 2)?;
    Some((middle.0 - tip.0, middle.1 - tip.1))
}

/// What shows that series of a chart are chosen: a line around each of their
/// shapes, and handles on the corners of the bars.
pub(super) fn series_marks(
    page: usize,
    placed: &PlacedObject,
    chosen: &[Element],
) -> Vec<ObjectMark> {
    let (Some(laid), ObjectKind::Chart(chart)) = (&placed.chart, &placed.object.kind) else {
        return Vec::new();
    };
    let mark = |points: Vec<(f32, f32)>, closed: bool| ObjectMark {
        page,
        outline: (points.into_iter())
            .map(|(x, y)| placed.to_page(x, y))
            .map(|(x, y)| (f64::from(x), f64::from(y)))
            .collect(),
        closed,
        ..ObjectMark::default()
    };
    let bars = |s: usize| {
        let points = chart.kind.has_x_values() || chart.kind == ChartKind::Radar;
        !points && !chart.kind.is_round() && chart.drawn_as(s) == SeriesKind::Column
    };
    let mut marks = Vec::new();
    let series = chosen.iter().filter_map(|part| match part {
        Element::Series(s) => Some(*s),
        _ => None,
    });
    for s in series {
        if !bars(s) {
            let outlines = laid.outlines(Element::Series(s)).into_iter();
            marks.extend(outlines.map(|(points, closed)| mark(points, closed)));
            continue;
        }
        let own = laid.drawing.hits.iter();
        let own = own.filter(|bar| bar.series == s && bar.category.is_some());
        marks.extend(own.map(|bar| {
            let (x, y, w, h) = bar.rect;
            let around = mark(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true);
            ObjectMark {
                handles: around.outline.clone(),
                ..around
            }
        }));
    }
    if marks.len() > MOST_HANDLES {
        marks.iter_mut().for_each(|bar| bar.handles.clear());
    }
    marks
}

impl TextEditor {
    /// Select All with a series chosen chooses them all. Whether one is.
    pub(super) fn choose_every_series(&self) -> bool {
        let one = !self.chosen_series().is_empty();
        if one && let Some(chart) = self.selected_chart() {
            self.choose_series(drawn_series(&chart));
        }
        one
    }

    /// The series of a chart at a point of its page.
    pub(super) fn series_at(&self, id: NodeId, x: f32, y: f32) -> Option<usize> {
        match self.element_at(id, x, y)? {
            Element::Series(s) => Some(s),
            _ => None,
        }
    }

    /// A press on a chart that chooses what is there at once: with Ctrl a
    /// series joins the ones chosen, or leaves them, and a double click
    /// chooses a slice, or a part that is no series, and goes into its text.
    /// Whether it did.
    pub(super) fn press_chart_part(
        &self,
        id: NodeId,
        (x, y): (f32, f32),
        presses: i32,
        control: bool,
    ) -> bool {
        let Some((part, chart)) = self.element_at(id, x, y).zip(self.chart_of(id)) else {
            return false;
        };
        let series = matches!(part, Element::Series(_));
        if presses > 1 && !control && (!series || chart.kind.is_round()) {
            self.select_objects(vec![id]);
            self.choose_elements(&[part]);
            if self.on_text(id, part, (x, y)) {
                self.edit_name();
            }
            return true;
        }
        if presses != 1 || !control || !series || self.selected_objects() != [id] {
            return false;
        }
        // The other parts are chosen alone.
        let mut chosen = self.chosen_elements();
        chosen.retain(|own| matches!(own, Element::Series(_)));
        match chosen.iter().position(|own| *own == part) {
            Some(at) => {
                chosen.remove(at);
            }
            None => chosen.push(part),
        }
        self.choose_elements(&chosen);
        true
    }

    /// Starts to drag the slices chosen of a pie, with a press on one of them.
    /// Whether it is on one.
    pub(super) fn start_slice_drag(&self, id: NodeId, page: usize, (x, y): (f32, f32)) -> bool {
        let Some(slice) = self.series_at(id, x, y) else {
            return false;
        };
        let pie = self.chart_of(id).is_some_and(|c| c.kind == ChartKind::Pie);
        if !pie || !self.chosen_series().contains(&slice) {
            return false;
        }
        let drag = {
            let state = self.state.borrow();
            find(&state.layout, id).and_then(|(_, placed)| {
                Some(SliceDrag {
                    page,
                    from: placed.to_frame(x, y),
                    way: way_out(&placed, slice)?,
                    out: 0.0,
                })
            })
        };
        self.state.borrow_mut().slice_drag = drag;
        drag.is_some()
    }

    /// Pulls the slices as far as the pointer goes along the one pressed.
    /// Whether slices are being dragged.
    pub(super) fn drag_slices(&self, x: f64, y: f64) -> bool {
        let Some(mut drag) = self.state.borrow().slice_drag else {
            return false;
        };
        if let Some(at) = self.in_selected_chart(drag.page, x, y) {
            let moved = (at.0 - drag.from.0, at.1 - drag.from.1);
            let long = drag.way.0.powi(2) + drag.way.1.powi(2);
            drag.out = (moved.0 * drag.way.0 + moved.1 * drag.way.1) / long.max(1.0) * 100.0;
            self.state.borrow_mut().slice_drag = Some(drag);
            let chosen = self.chosen_series();
            self.preview_chart(|chart| move_slices(chart, &chosen, drag.out));
            self.show_objects();
        }
        true
    }

    /// Leaves the slices where the drag put them.
    pub(super) fn end_slice_drag(&self) {
        let Some(drag) = self.state.borrow_mut().slice_drag.take() else {
            return;
        };
        // What the page shows is of the document again.
        self.preview_chart(|_| {});
        let chosen = self.chosen_series();
        self.change_chart("Wedge Position", |chart| {
            move_slices(chart, &chosen, drag.out);
        });
        self.show_objects();
    }
}
