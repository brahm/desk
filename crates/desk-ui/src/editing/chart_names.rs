// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The title of a chart, and the names in it, typed where they stand: a field
//! over the text (T121, PS-3288, C5-chart-panes AC-67 to AC-69).

use std::cell::Cell;

use adw::prelude::*;
use desk_model::NodeId;
use desk_model::chart::{AxisId, Chart, ChartPart, ChartTitle, Element};
use gtk::{gdk, glib, pango};

use super::TextEditor;
use super::chart_parts::{change_name, element_name};
use super::objects::find;
use crate::surface_comments::Layer;

/// The least width of the field, in pixels.
const LEAST: f64 = 160.0;

/// How much of the height of a line of text is the size of its letters.
const LETTERS: f64 = 0.8;

/// The field over the canvas, made when a name is first typed in.
pub(super) struct NameField {
    layer: Layer,
    pub(super) entry: gtk::Entry,
    /// The chart and the part that it names, while it shows.
    of: Cell<Option<(NodeId, Element)>>,
}

/// The title that names a part.
fn title_of(part: ChartPart) -> Option<ChartTitle> {
    match part {
        ChartPart::Title => Some(ChartTitle::Chart),
        ChartPart::AxisName(AxisId::Value) => Some(ChartTitle::ValueAxis),
        ChartPart::AxisName(AxisId::Second) => Some(ChartTitle::SecondAxis),
        ChartPart::AxisName(_) => Some(ChartTitle::CategoryAxis),
        _ => None,
    }
}

/// The text of a part that is typed in its place; none for one that the chart
/// writes itself, as a value, or that it does not show.
fn typed(chart: &Chart, part: Element) -> Option<&str> {
    match part {
        Element::Text(ChartPart::Reference(axis, i)) => {
            let line = chart.values_on(axis)?.reference_lines.get(i)?;
            line.show_name.then_some(line.name.as_str())
        }
        Element::Text(part) => chart.title_of(title_of(part)?),
        Element::Trendline(s) => {
            let label = &chart.series.get(s)?.trend.as_ref()?.label;
            Some(label.as_str()).filter(|label| !label.is_empty())
        }
        _ => None,
    }
}

/// Gives a part its text. A title with none goes away.
fn write(chart: &mut Chart, part: Element, text: &str) {
    match part {
        Element::Text(ChartPart::Reference(axis, i)) => {
            let lines = chart.values_on_mut(axis);
            if let Some(line) = lines.and_then(|axis| axis.reference_lines.get_mut(i)) {
                text.clone_into(&mut line.name);
            }
        }
        Element::Text(part) => {
            if let Some(title) = title_of(part) {
                chart.set_title(title, text);
            }
        }
        Element::Trendline(s) => {
            let style = chart.styles_mut().get_mut(s);
            if let Some(line) = style.and_then(|style| style.trend.as_mut()) {
                text.clone_into(&mut line.label);
            }
        }
        _ => {}
    }
}

impl TextEditor {
    /// Opens the field over the part chosen of the selected chart, with its
    /// text selected. Whether that part has a text to type.
    pub(super) fn edit_name(&self) -> bool {
        let (Some(chart), [part]) = (self.selected_chart(), &self.chosen_elements()[..]) else {
            return false;
        };
        let Some(text) = typed(&chart, *part).filter(|_| !self.selection_locked()) else {
            return false;
        };
        let field = self.name_field();
        field.of.set(Some((self.selected_objects()[0], *part)));
        field.entry.set_text(text);
        let name = element_name(&chart, *part);
        field
            .entry
            .update_property(&[gtk::accessible::Property::Label(&name)]);
        self.show_name();
        field.entry.grab_focus();
        true
    }

    /// Whether a point of the page is on the text of a part, and not on the
    /// line that a trendline has too.
    pub(super) fn on_text(&self, id: NodeId, part: Element, (x, y): (f32, f32)) -> bool {
        let Element::Trendline(_) = part else {
            return true;
        };
        let state = self.state.borrow();
        find(&state.layout, id).is_some_and(|(_, placed)| {
            let (x, y) = placed.to_frame(x, y);
            let boxes = placed.chart.iter().flat_map(|laid| laid.boxes(part));
            let inside = |[a, _, c, _]: [(f32, f32); 4]| {
                (a.0..=c.0).contains(&x) && (a.1..=c.1).contains(&y)
            };
            boxes.into_iter().any(inside)
        })
    }

    /// Puts what was typed in the chart, or leaves it as it was, and closes
    /// the field.
    pub(super) fn close_name(&self, keep: bool) {
        let Some(field) = self.state.borrow().name_field.clone() else {
            return;
        };
        // Hiding the field takes the focus from it, which closes it too.
        let Some((id, part)) = field.of.take() else {
            return;
        };
        let text = field.entry.text();
        field.entry.set_visible(false);
        let same = self.selected_objects() == [id];
        if let Some(chart) = self.selected_chart().filter(|_| keep && same)
            && typed(&chart, part).is_some_and(|was| was != text)
        {
            let name = match part {
                Element::Text(part) => change_name(part),
                _ => "Trendline",
            };
            self.change_chart(name, |chart| write(chart, part, &text));
        }
    }

    /// Puts the field over its part, inside what is in sight, or closes it when
    /// the part went away.
    pub(super) fn show_name(&self) {
        let Some(field) = self.state.borrow().name_field.clone() else {
            return;
        };
        let Some((id, part)) = field.of.get() else {
            return;
        };
        let shown = self.selected_objects() == [id]
            && (self.selected_chart()).is_some_and(|chart| typed(&chart, part).is_some());
        let place = {
            let state = self.state.borrow();
            find(&state.layout, id)
                .filter(|_| shown)
                .and_then(|(page, placed)| {
                    let corners = *placed.chart.as_ref()?.boxes(part).first()?;
                    let [a, b, c, d] = corners.map(|(x, y)| placed.to_page(x, y));
                    let far =
                        |a: (f32, f32), b: (f32, f32)| f64::from((a.0 - b.0).hypot(a.1 - b.1));
                    let middle = ((a.0 + c.0) / 2.0, (a.1 + c.1) / 2.0);
                    Some((page, middle, far(a, b), far(a, d)))
                })
        };
        let Some((page, (x, y), wide, tall)) = place else {
            return self.close_name(false);
        };
        field.entry.set_visible(true);
        let at = self.view.to_area(page, f64::from(x), f64::from(y));
        let Some((x, y)) = at.filter(|_| self.view.pages_in_sight().contains(&page)) else {
            // It shows again with its page, as the focus stays in it.
            return field.entry.set_opacity(0.0);
        };
        field.entry.set_opacity(1.0);
        let scale = self.view.scale();
        let letters = pango::AttrList::new();
        let size = tall * scale * LETTERS * f64::from(pango::SCALE);
        letters.insert(pango::AttrSize::new_size_absolute(size as i32));
        field.entry.set_attributes(&letters);
        let (left, top, width, height) = self.view.sight();
        // A name that is turned is as long in the level field.
        let wide = (wide * scale * 1.5).max(LEAST).min(width);
        field.entry.set_width_request(wide as i32);
        let tall = f64::from(field.entry.measure(gtk::Orientation::Vertical, -1).1);
        let inside = |middle: f64, size: f64, start: f64, length: f64| {
            (middle - size / 2.0).min(start + length - size).max(start)
        };
        let x = inside(x, wide, left, width);
        let y = inside(y, tall, top, height);
        field.layer.move_(&field.entry, x, y);
    }

    fn name_field(&self) -> std::rc::Rc<NameField> {
        if let Some(field) = &self.state.borrow().name_field {
            return field.clone();
        }
        let entry = gtk::Entry::builder()
            .css_classes(["desk-chart-name"])
            .xalign(0.5)
            .visible(false)
            .build();
        let weak = self.downgrade();
        entry.connect_activate(move |_| {
            if let Some(this) = weak.upgrade() {
                this.close_name(true);
                this.focus();
            }
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = self.downgrade();
        keys.connect_key_pressed(move |_, key, _, _| {
            let escape = weak.upgrade().filter(|_| key == gdk::Key::Escape);
            escape.map_or(glib::Propagation::Proceed, |this| {
                this.close_name(false);
                this.focus();
                glib::Propagation::Stop
            })
        });
        entry.add_controller(keys);
        let focus = gtk::EventControllerFocus::new();
        let weak = self.downgrade();
        focus.connect_leave(move |_| {
            if let Some(this) = weak.upgrade() {
                this.close_name(true);
            }
        });
        entry.add_controller(focus);
        let field = std::rc::Rc::new(NameField {
            layer: Layer::default(),
            entry,
            of: Cell::default(),
        });
        field.layer.put(&field.entry, 0.0, 0.0);
        self.lay_over(field.layer.clone());
        self.state.borrow_mut().name_field = Some(field.clone());
        field
    }
}
