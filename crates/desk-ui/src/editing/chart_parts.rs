// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The parts of the selected chart that are chosen: its series, its title or
//! its legend, and the legend moved and made wider (B-123, C5-chart-panes
//! AC-57 to AC-60).

use desk_layout::PlacedObject;
use desk_model::NodeId;
use desk_model::chart::{AxisId, Chart, ChartPart, Element};
use desk_model::table::Num;

use super::chart_series::{MOST_HANDLES, drawn_series};
use super::objects::{REACH, find};
use super::{State, TextEditor};
use crate::chart_pane::part_name;
use crate::i18n::tr;
use crate::view::ObjectMark;

type Rect = (f32, f32, f32, f32);

/// The least width of a legend, in points.
const LEAST: f32 = 24.0;

/// What a drag of the legend does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    Move,
    Left,
    Right,
}

/// The legend of the selected chart being dragged.
#[derive(Clone, Copy, Debug)]
pub(super) struct LegendDrag {
    page: usize,
    /// Where it started, in the frame of the chart.
    from: (f32, f32),
    hold: Hold,
    legend: Legend,
    /// The place it is dragged to.
    to: Option<[Num; 3]>,
}

/// The legend of a chart as it is laid out.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Legend {
    /// Its frame in that of the chart, in points.
    pub(crate) frame: Rect,
    /// The width and the height of the chart.
    pub(crate) chart: (f32, f32),
}

impl Legend {
    fn of(placed: &PlacedObject) -> Option<Self> {
        Some(Self {
            frame: placed.chart.as_ref()?.drawing.legend?,
            chart: (placed.width, placed.height),
        })
    }

    /// The place in the chart of a left, a top and a width, inside the chart
    /// all of it.
    pub(crate) fn place(&self, left: f32, top: f32, width: f32) -> [Num; 3] {
        let (w, h) = self.chart;
        let width = width.min(w).max(LEAST.min(w));
        let left = left.clamp(0.0, w - width);
        let top = top.clamp(0.0, (h - self.frame.3).max(0.0));
        [left / w, top / h, width / w].map(|share| Num(f64::from(share)))
    }

    /// The place when it is held and pulled this far.
    fn pulled(&self, hold: Hold, (dx, dy): (f32, f32)) -> [Num; 3] {
        let (left, top, width, _) = self.frame;
        let right = left + width;
        match hold {
            Hold::Move => self.place(left + dx, top + dy, width),
            Hold::Left => {
                let left = (left + dx).clamp(0.0, (right - LEAST).max(0.0));
                self.place(left, top, right - left)
            }
            Hold::Right => self.place(left, top, (width + dx).min(self.chart.0 - left)),
        }
    }

    /// What a press at a point holds of it.
    fn held(&self, (x, y): (f32, f32), reach: f32) -> Option<Hold> {
        let (left, top, width, height) = self.frame;
        let near = |at: f32| (x - at).hypot(y - top - height / 2.0) <= reach;
        let inside = (left..=left + width).contains(&x) && (top..=top + height).contains(&y);
        match () {
            () if near(left) => Some(Hold::Left),
            () if near(left + width) => Some(Hold::Right),
            () => inside.then_some(Hold::Move),
        }
    }
}

/// What shows that error bars, a trendline or a reference line are chosen: a
/// round handle on each end, or a line along each where there are many.
fn line_marks(page: usize, placed: &PlacedObject, element: Element) -> Vec<ObjectMark> {
    let laid = placed.chart.iter();
    let lines: Vec<_> = laid.flat_map(|laid| laid.outlines(element)).collect();
    let handles = 2 * lines.len() <= MOST_HANDLES;
    let mark = |(points, _): (Vec<(f32, f32)>, bool)| {
        let on_page = |(x, y): (f32, f32)| {
            let (x, y) = placed.to_page(x, y);
            (f64::from(x), f64::from(y))
        };
        let points: Vec<_> = match handles {
            true => points.first().into_iter().chain(points.last()).collect(),
            false => points.iter().collect(),
        };
        let points = points.into_iter().map(|at| on_page(*at)).collect();
        // The line shows its own color between its handles.
        let (outline, handles) = match handles {
            true => (Vec::new(), points),
            false => (points, Vec::new()),
        };
        ObjectMark {
            page,
            outline,
            handles,
            round: true,
            ..ObjectMark::default()
        }
    };
    lines.into_iter().map(mark).collect()
}

/// What shows that a part other than a series is chosen: a line around the
/// legend, the title or each label, with a handle on each side.
pub(super) fn part_marks(page: usize, placed: &PlacedObject, element: Element) -> Vec<ObjectMark> {
    let Some(laid) = &placed.chart else {
        return Vec::new();
    };
    if is_line(element) {
        return line_marks(page, placed, element);
    }
    let on_page = |(x, y): (f32, f32)| {
        let (x, y) = placed.to_page(x, y);
        (f64::from(x), f64::from(y))
    };
    let boxes = laid.boxes(element);
    let handles = 2 * boxes.len() <= MOST_HANDLES;
    let mark = |corners: [(f32, f32); 4]| {
        let half = |a: usize, b: usize| {
            let (a, b) = (corners[a], corners[b]);
            ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
        };
        let sides = [half(0, 3), half(1, 2)].map(on_page);
        ObjectMark {
            page,
            outline: corners.map(on_page).to_vec(),
            closed: true,
            handles: sides.into_iter().filter(|_| handles).collect(),
            // Those of a label are round, as they pull nothing (PS-1570).
            round: element != Element::Legend,
            ..ObjectMark::default()
        }
    };
    boxes.into_iter().map(mark).collect()
}

/// Whether a part is error bars, a trendline or a reference line.
fn is_line(element: Element) -> bool {
    matches!(
        element,
        Element::ErrorBars(..) | Element::Trendline(_) | Element::Reference(..)
    )
}

/// What a change to labels, or to a title, is called in the history.
pub(super) fn change_name(part: ChartPart) -> &'static str {
    match part {
        ChartPart::Title | ChartPart::Chart => "Title",
        ChartPart::Legend => "Legend",
        ChartPart::Axis(AxisId::Category) => "Category Labels",
        ChartPart::Axis(_) | ChartPart::Series(_) => "Value Labels",
        ChartPart::AxisName(_) => "Axis Name",
        ChartPart::Reference(..) => "Reference Line",
        ChartPart::Summary => "Summary Labels",
    }
}

/// What the screen reader calls a part of a chart.
pub(super) fn element_name(chart: &Chart, element: Element) -> String {
    let of_series = |sort: &str, s| format!("{}: {}", tr(sort), chart.series_name(s));
    match element {
        Element::Series(s) => chart.series_name(s).to_owned(),
        Element::Legend => tr("Legend"),
        Element::Text(ChartPart::Series(s)) => of_series("Value Labels", s),
        Element::Text(part) => part_name(chart, part),
        Element::ErrorBars(s, _) => of_series("Error Bars", s),
        Element::Trendline(s) => of_series("Trendline", s),
        Element::Reference(axis, i) => part_name(chart, ChartPart::Reference(axis, i)),
    }
}

/// The parts that a chart can have, in the order in which Tab goes through them.
fn every_part(chart: &Chart) -> Vec<Element> {
    let mut parts = vec![Element::Text(ChartPart::Title), Element::Legend];
    for &axis in chart.axes() {
        parts.push(Element::Text(ChartPart::Axis(axis)));
        parts.push(Element::Text(ChartPart::AxisName(axis)));
        let lines = chart.values_on(axis).map_or(0, |a| a.reference_lines.len());
        for i in 0..lines {
            parts.push(Element::Reference(axis, i));
            parts.push(Element::Text(ChartPart::Reference(axis, i)));
        }
    }
    for s in drawn_series(chart) {
        parts.push(Element::Series(s));
        parts.push(Element::Text(ChartPart::Series(s)));
        parts.extend([false, true].map(|x| Element::ErrorBars(s, x)));
        parts.push(Element::Trendline(s));
    }
    parts.push(Element::Text(ChartPart::Summary));
    parts
}

/// Has a chart not show some of its labels, or a title.
fn take_away(chart: &mut Chart, part: ChartPart) {
    match part {
        ChartPart::Chart | ChartPart::Legend => {}
        ChartPart::Title => chart.title = None,
        ChartPart::Summary => chart.summary = None,
        ChartPart::Axis(axis) => match chart.values_on_mut(axis) {
            Some(axis) => axis.labels = false,
            None => chart.category_axis.labels = false,
        },
        ChartPart::AxisName(axis) => match chart.values_on_mut(axis) {
            Some(axis) => axis.title = None,
            None => chart.category_axis.title = None,
        },
        ChartPart::Reference(axis, i) => {
            let lines = chart.values_on_mut(axis);
            let line = lines.and_then(|axis| axis.reference_lines.get_mut(i));
            if let Some(line) = line {
                (line.show_name, line.show_value) = (false, false);
            }
        }
        ChartPart::Series(s) => {
            if chart.kind.is_round() {
                chart.split_slice_labels();
            }
            if let Some(style) = chart.styles_mut().get_mut(s) {
                (style.labels.show, style.labels.series_name) = (false, false);
            }
        }
    }
}

impl State {
    /// The parts chosen of the chart that alone is selected.
    pub(super) fn chosen_elements(&self) -> &[Element] {
        match &self.chosen_elements {
            Some((chart, chosen)) if self.objects == [*chart] => chosen,
            _ => &[],
        }
    }
}

impl TextEditor {
    /// The parts chosen of the selected chart, of those that it draws now;
    /// none when it is chosen whole. Several are series.
    pub fn chosen_elements(&self) -> Vec<Element> {
        let Some(chart) = self.selected_chart() else {
            return Vec::new();
        };
        let mut chosen = self.state.borrow().chosen_elements().to_vec();
        self.keep_drawn(&chart, &mut chosen);
        chosen
    }

    /// Leaves out the parts that the selected chart does not draw.
    fn keep_drawn(&self, chart: &Chart, parts: &mut Vec<Element>) {
        let state = self.state.borrow();
        let found = (self.selected_objects().first()).and_then(|id| find(&state.layout, *id));
        let laid = found.and_then(|(_, placed)| placed.chart.clone());
        let series = drawn_series(chart);
        parts.retain(|part| match part {
            Element::Series(s) => series.contains(s),
            _ if is_line(*part) => {
                (laid.as_ref()).is_some_and(|laid| !laid.outlines(*part).is_empty())
            }
            _ => (laid.as_ref()).is_some_and(|laid| !laid.boxes(*part).is_empty()),
        });
    }

    /// The series chosen of the selected chart.
    pub fn chosen_series(&self) -> Vec<usize> {
        let chosen = self.chosen_elements().into_iter();
        chosen
            .filter_map(|element| match element {
                Element::Series(s) => Some(s),
                _ => None,
            })
            .collect()
    }

    /// Chooses series of the selected chart, or the whole chart.
    pub fn choose_series(&self, series: Vec<usize>) {
        self.choose_elements(&series.into_iter().map(Element::Series).collect::<Vec<_>>());
    }

    /// Chooses parts of the selected chart, or the whole chart.
    pub fn choose_elements(&self, elements: &[Element]) {
        let Some(chart) = self.selected_chart().filter(|_| !self.selection_locked()) else {
            return;
        };
        let mut chosen = elements.to_vec();
        self.keep_drawn(&chart, &mut chosen);
        // The series are in the order of the chart, each once.
        chosen.sort_by_key(|part| match part {
            Element::Series(s) => *s,
            _ => usize::MAX,
        });
        chosen.dedup();
        if self.chosen_elements() == chosen {
            return;
        }
        let said = match chosen.is_empty() {
            true => tr("Chart"),
            false => chosen
                .iter()
                .map(|part| element_name(&chart, *part))
                .collect::<Vec<_>>()
                .join(", "),
        };
        let id = self.selected_objects()[0];
        self.state.borrow_mut().chosen_elements = Some((id, chosen));
        self.show_objects();
        self.selection_changed();
        super::say(self.view.area(), &said);
    }

    /// The parts that the selected chart draws.
    fn drawn_parts(&self) -> Vec<Element> {
        let Some(chart) = self.selected_chart() else {
            return Vec::new();
        };
        let mut parts = every_part(&chart);
        self.keep_drawn(&chart, &mut parts);
        parts
    }

    /// Goes from the whole chart selected to its first part. Whether it did.
    pub(super) fn go_into_chart(&self) -> bool {
        if !self.chosen_elements().is_empty() {
            return false;
        }
        let first = self.drawn_parts().into_iter().next();
        self.choose_elements(first.as_slice());
        !self.chosen_elements().is_empty()
    }

    /// Chooses the part after the ones chosen of a chart, or the one before
    /// them, going around at the ends. Whether one was chosen.
    pub(super) fn choose_next_part(&self, back: bool) -> bool {
        let (chosen, parts) = (self.chosen_elements(), self.drawn_parts());
        let from = if back { chosen.first() } else { chosen.last() };
        let at = from.and_then(|from| parts.iter().position(|part| part == from));
        let Some(at) = at else { return false };
        let step = if back { parts.len() - 1 } else { 1 };
        self.choose_elements(&[parts[(at + step) % parts.len()]]);
        true
    }

    /// Goes back from the parts chosen to the whole chart. Whether one was
    /// chosen.
    pub(super) fn leave_elements(&self) -> bool {
        let one = !self.chosen_elements().is_empty();
        self.choose_elements(&[]);
        one
    }

    /// Takes away the title, the legend, the labels or the lines chosen. A
    /// series goes with its data, and not with this. Whether a part is chosen.
    pub(super) fn delete_element(&self) -> bool {
        match self.chosen_elements().first() {
            None => return false,
            Some(Element::Series(_)) => {
                gtk::prelude::WidgetExt::error_bell(self.view.area());
            }
            Some(Element::Legend) => self.change_chart("Legend", |chart| chart.legend = false),
            Some(Element::Text(part)) => {
                let (name, part) = (change_name(*part), *part);
                self.change_chart(name, |chart| take_away(chart, part));
            }
            Some(line) => {
                let (name, line) = match line {
                    Element::ErrorBars(..) => ("Error Bars", *line),
                    Element::Trendline(_) => ("Trendline", *line),
                    _ => ("Reference Line", *line),
                };
                // The next reference line would be chosen in its place.
                self.choose_elements(&[]);
                self.change_chart(name, |chart| chart.remove_line(line));
            }
        }
        self.selection_changed();
        true
    }

    /// The part of a chart at a point of its page.
    pub(super) fn element_at(&self, id: NodeId, x: f32, y: f32) -> Option<Element> {
        let reach = (REACH / self.view.scale()) as f32;
        let state = self.state.borrow();
        let (_, placed) = find(&state.layout, id)?;
        let at = placed.to_frame(x, y);
        // The handles of the legend stand out of it.
        let chosen = state.chosen_elements() == [Element::Legend];
        if chosen && Legend::of(&placed).is_some_and(|legend| legend.held(at, reach).is_some()) {
            return Some(Element::Legend);
        }
        placed.chart.as_ref()?.element_at(at.0, at.1, reach)
    }

    /// The legend of the selected chart, when it shows.
    pub(crate) fn legend(&self) -> Option<Legend> {
        let id = *self.selected_objects().first()?;
        let state = self.state.borrow();
        Legend::of(&find(&state.layout, id)?.1)
    }

    /// Moves the legend chosen, as the arrows do. Whether it is chosen.
    pub(super) fn nudge_legend(&self, dx: f64, dy: f64) -> bool {
        if self.chosen_elements() != [Element::Legend] {
            return false;
        }
        if let Some(legend) = self.legend() {
            let place = legend.pulled(Hold::Move, (dx as f32, dy as f32));
            self.change_chart("Move", |chart| chart.legend_look.place = Some(place));
        }
        true
    }

    /// Starts to drag the legend chosen, with a press on it or on one of its
    /// handles. Whether it is there.
    pub(super) fn start_legend_drag(&self, id: NodeId, page: usize, (x, y): (f32, f32)) -> bool {
        let reach = (REACH / self.view.scale()) as f32;
        let drag = {
            let state = self.state.borrow();
            let chosen = state.chosen_elements() == [Element::Legend];
            let found = find(&state.layout, id).filter(|_| chosen);
            found.and_then(|(_, placed)| {
                let (from, legend) = (placed.to_frame(x, y), Legend::of(&placed)?);
                Some(LegendDrag {
                    page,
                    from,
                    hold: legend.held(from, reach)?,
                    legend,
                    to: None,
                })
            })
        };
        self.state.borrow_mut().legend_drag = drag;
        drag.is_some()
    }

    /// Drags the legend to the pointer. Whether it is being dragged.
    pub(super) fn drag_legend(&self, x: f64, y: f64) -> bool {
        let Some(mut drag) = self.state.borrow().legend_drag else {
            return false;
        };
        if let Some(at) = self.in_selected_chart(drag.page, x, y) {
            let far = (at.0 - drag.from.0, at.1 - drag.from.1);
            let place = drag.legend.pulled(drag.hold, far);
            drag.to = Some(place);
            self.state.borrow_mut().legend_drag = Some(drag);
            self.preview_chart(|chart| chart.legend_look.place = Some(place));
            self.show_objects();
        }
        true
    }

    /// A point of the window in the frame of the selected chart.
    pub(super) fn in_selected_chart(&self, page: usize, x: f64, y: f64) -> Option<(f32, f32)> {
        let (x, y) = self.view.from_area(page, x, y)?;
        let id = *self.selected_objects().first()?;
        let state = self.state.borrow();
        Some(find(&state.layout, id)?.1.to_frame(x as f32, y as f32))
    }

    /// Leaves the legend where the drag put it.
    pub(super) fn end_legend_drag(&self) {
        let drag = self.state.borrow_mut().legend_drag.take();
        let Some((drag, place)) = drag.and_then(|drag| Some((drag, drag.to?))) else {
            return;
        };
        // What the page shows is of the document again.
        self.preview_chart(|_| {});
        let name = match drag.hold {
            Hold::Move => "Move",
            _ => "Resize",
        };
        self.change_chart(name, |chart| chart.legend_look.place = Some(place));
        self.show_objects();
    }
}
