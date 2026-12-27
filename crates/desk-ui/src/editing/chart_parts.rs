// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The parts of the selected chart that are chosen: its series, its title or
//! its legend, and the legend moved and made wider (B-123, C5-chart-panes
//! AC-57 to AC-60).

use desk_layout::PlacedObject;
use desk_model::chart::{Chart, Element};
use desk_model::table::Num;
use desk_model::{NodeId, ObjectKind};

use super::chart_series::drawn_series;
use super::objects::{REACH, find};
use super::{State, TextEditor};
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
            frame: placed.chart.as_ref()?.element_frame(Element::Legend)?,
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

/// The parts that a chart draws, and a click can choose.
fn drawn(chart: &Chart) -> Vec<Element> {
    let series = drawn_series(chart).into_iter().map(Element::Series);
    let title = chart.title.is_some().then_some(Element::Title);
    let legend = chart.legend && chart.series_count() > 0;
    series
        .chain(title)
        .chain(legend.then_some(Element::Legend))
        .collect()
}

/// What shows that the title or the legend is chosen: a line around it, with a
/// handle on each side.
pub(super) fn part_mark(
    page: usize,
    placed: &PlacedObject,
    element: Element,
) -> Option<ObjectMark> {
    if !matches!(placed.object.kind, ObjectKind::Chart(_)) {
        return None;
    }
    let (left, top, width, height) = placed.chart.as_ref()?.element_frame(element)?;
    let on_page = |(x, y): (f32, f32)| {
        let (x, y) = placed.to_page(x, y);
        (f64::from(x), f64::from(y))
    };
    let (right, bottom, middle) = (left + width, top + height, top + height / 2.0);
    Some(ObjectMark {
        page,
        outline: [(left, top), (right, top), (right, bottom), (left, bottom)]
            .map(on_page)
            .to_vec(),
        closed: true,
        handles: [(left, middle), (right, middle)].map(on_page).to_vec(),
        // Those of the title are round, as they pull nothing (PS-1570).
        round: element != Element::Legend,
        ..ObjectMark::default()
    })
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
        let mut chosen = drawn(&chart);
        let state = self.state.borrow();
        chosen.retain(|element| state.chosen_elements().contains(element));
        chosen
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
        let mut chosen = drawn(&chart);
        chosen.retain(|element| elements.contains(element));
        if self.chosen_elements() == chosen {
            return;
        }
        let name = |element: &Element| match element {
            Element::Series(s) => chart.series_name(*s).to_owned(),
            Element::Title => tr("Title"),
            Element::Legend => tr("Legend"),
        };
        let said = match chosen.is_empty() {
            true => tr("Chart"),
            false => chosen.iter().map(name).collect::<Vec<_>>().join(", "),
        };
        let id = self.selected_objects()[0];
        self.state.borrow_mut().chosen_elements = Some((id, chosen));
        self.show_objects();
        self.selection_changed();
        super::say(self.view.area(), &said);
    }

    /// Goes back from the parts chosen to the whole chart. Whether one was
    /// chosen.
    pub(super) fn leave_elements(&self) -> bool {
        let one = !self.chosen_elements().is_empty();
        self.choose_elements(&[]);
        one
    }

    /// Takes away the title or the legend chosen. A series goes with its data,
    /// and not with this. Whether a part is chosen.
    pub(super) fn delete_element(&self) -> bool {
        match self.chosen_elements().first() {
            None => return false,
            Some(Element::Series(_)) => {
                gtk::prelude::WidgetExt::error_bell(self.view.area());
            }
            Some(Element::Title) => self.change_chart("Title", |chart| chart.title = None),
            Some(Element::Legend) => self.change_chart("Legend", |chart| chart.legend = false),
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
