// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The title of a chart and the names in it typed where they stand, on a page,
//! on a sheet and on a slide (T121, PS-3288, C5-chart-panes AC-67 to AC-69).

use desk_model::chart::{AxisId, Chart, ChartKind, ChartLine, ChartPart, Element};
use desk_model::chart::{ReferenceKind, ReferenceLine, TrendKind, Trendline};
use gtk::gdk::Key;
use gtk::prelude::*;

use super::TextEditor;
use super::chart_parts_test::{click_part, on};
use super::chart_series_test::{NONE, chart, in_window, put};
use super::surfaces_test::on_every_surface;

/// The field over the chart, when it shows.
fn field(editor: &TextEditor) -> Option<gtk::Entry> {
    let state = editor.state.borrow();
    let entry = &state.name_field.as_ref()?.entry;
    entry.get_visible().then(|| entry.clone())
}

fn named(chart: &mut Chart) {
    chart.title = Some("Sales".into());
    chart.value_axis.title = Some("Units".into());
    chart.category_axis.title = Some("Months".into());
    chart.value_axis.reference_lines = vec![ReferenceLine {
        kind: ReferenceKind::Average,
        name: "Mean".into(),
        show_name: true,
        show_value: true,
        line: ChartLine::REFERENCE,
        text: None,
    }];
    let mut trend = Trendline::new(TrendKind::Linear);
    trend.label = "Trend".into();
    trend.show_equation = true;
    chart.styles_mut()[0].trend = Some(trend);
}

/// Lets GTK go on until something is so.
fn until(done: impl Fn() -> bool) {
    while !done() {
        gtk::glib::MainContext::default().iteration(true);
    }
}

type Read = fn(&Chart) -> Option<&str>;

#[test]
fn t121_the_names_of_a_chart_are_typed_where_they_stand() {
    crate::with_gtk(|| {
        // C5-chart-panes AC-67 and AC-68.
        let title = |axis| Element::Text(ChartPart::AxisName(axis));
        let reference = Element::Text(ChartPart::Reference(AxisId::Value, 0));
        let parts: [(Element, &str, &str, Read); 5] = [
            (Element::Text(ChartPart::Title), "Sales", "Title", |c| {
                c.title.as_deref()
            }),
            (title(AxisId::Value), "Units", "Axis Name", |c| {
                c.value_axis.title.as_deref()
            }),
            (title(AxisId::Category), "Months", "Axis Name", |c| {
                c.category_axis.title.as_deref()
            }),
            (reference, "Mean", "Reference Line", |c| {
                c.value_axis
                    .reference_lines
                    .first()
                    .map(|l| l.name.as_str())
            }),
            (Element::Trendline(0), "Trend", "Trendline", |c| {
                let line = c.series[0].trend.as_ref();
                line.map(|line| line.label.as_str())
            }),
        ];
        on_every_surface(|editor, surface| {
            let id = put(editor, ChartKind::Column);
            editor.change_chart("Title", named);
            editor.select_objects(Vec::new());
            let before = editor.document();
            for (part, was, step, read) in parts {
                let said = format!("{surface}: {was}");
                click_part(editor, id, part, 2);
                assert_eq!(editor.chosen_elements(), [part], "{said}");
                let entry = field(editor).expect(&said);
                assert_eq!(entry.text(), was, "{said}");
                entry.set_text("Other");
                assert_eq!(editor.document(), before, "{said}: not yet");
                entry.emit_activate();
                assert!(field(editor).is_none(), "{said}");
                assert_eq!(read(&chart(editor)), Some("Other"), "{said}");
                assert_eq!(editor.chosen_elements(), [part], "{said}");
                assert_eq!(editor.undo_name().as_deref(), Some(step), "{said}");
                editor.undo();
                assert_eq!(editor.document(), before, "{said}");

                // Return opens it too, and Escape leaves the text.
                assert_eq!(editor.chosen_elements(), [part], "{said}");
                assert!(editor.object_key(Key::Return, NONE), "{said}");
                field(editor).expect(&said).set_text("Third");
                editor.close_name(false);
                assert!(field(editor).is_none(), "{said}");
                assert_eq!(editor.document(), before, "{said}");

                // A press elsewhere keeps it.
                assert!(editor.object_key(Key::Return, NONE), "{said}");
                field(editor).expect(&said).set_text("Fourth");
                click_part(editor, id, Element::Legend, 1);
                assert_eq!(read(&chart(editor)), Some("Fourth"), "{said}");
                editor.undo();
                assert_eq!(editor.document(), before, "{said}");
            }
        });
    });
}

#[test]
fn t121_a_name_with_no_text_goes_away_and_a_locked_chart_opens_no_field() {
    crate::with_gtk(|| {
        // C5-chart-panes AC-68 and AC-69.
        on_every_surface(|editor, surface| {
            let id = put(editor, ChartKind::Column);
            editor.change_chart("Title", named);
            let title = Element::Text(ChartPart::Title);
            click_part(editor, id, title, 2);
            field(editor).expect(surface).set_text("");
            editor.close_name(true);
            assert_eq!(chart(editor).title, None, "{surface}");
            assert!(editor.chosen_elements().is_empty(), "{surface}");
            editor.undo();
            // Undo of the name takes the field away.
            editor.choose_elements(&[title]);
            assert!(editor.edit_name(), "{surface}");
            editor.undo();
            assert!(field(editor).is_none(), "{surface}");
            editor.redo();
            // The legend has no text of its own.
            editor.choose_elements(&[Element::Legend]);
            assert!(!editor.edit_name(), "{surface}");
            editor.lock_objects(true);
            click_part(editor, id, title, 2);
            assert!(field(editor).is_none(), "{surface}");
        });
    });
}

#[test]
fn t121_the_field_of_a_name_stands_over_it_and_takes_the_keyboard() {
    crate::with_gtk(|| {
        // C5-chart-panes AC-67 to AC-69.
        on_every_surface(|editor, surface| {
            let window = gtk::Window::builder().child(editor.view.widget()).build();
            window.set_default_size(900, 700);
            window.present();
            let id = put(editor, ChartKind::Column);
            editor.change_chart("Title", named);
            let focus = || gtk::prelude::GtkWindowExt::focus(&window);
            let types = |entry: &gtk::Entry| focus().is_some_and(|w| w.is_ancestor(entry));
            for part in [ChartPart::Title, ChartPart::AxisName(AxisId::Value)] {
                let said = format!("{surface}: {part:?}");
                let part = Element::Text(part);
                editor.choose_elements(&[part]);
                assert!(editor.edit_name(), "{said}");
                let entry = field(editor).expect(&said);
                until(|| types(&entry) && entry.width() > 0);
                assert_eq!(entry.selection_bounds(), Some((0, 5)), "{said}");
                // All of it is in sight, and its middle is that of the name.
                let stands = || {
                    let bounds = entry.compute_bounds(editor.view.area()).unwrap();
                    let (x, y) = (f64::from(bounds.x()), f64::from(bounds.y()));
                    let (wide, tall) = (f64::from(bounds.width()), f64::from(bounds.height()));
                    let (left, top, width, height) = editor.view.sight();
                    let (page, at) = on(editor, id, part, 0.5);
                    let (_, middle) = in_window(editor, page, at);
                    let across = x >= left - 1.0 && x + wide <= left + width + 1.0;
                    let down = y >= top - 1.0 && y + tall <= top + height + 1.0;
                    let centered = (y + tall / 2.0 - middle).abs() < 2.0;
                    across && down && centered && wide >= 160.0
                };
                // GTK moves it with the next frames.
                for _ in 0..200 {
                    if stands() {
                        break;
                    }
                    gtk::glib::MainContext::default().iteration(true);
                }
                assert!(stands(), "{said}");

                // A save puts the name in the chart, and closes the field.
                let before = editor.document();
                entry.set_text("Other");
                crate::rows::confirm_typing(&window);
                assert!(field(editor).is_none(), "{said}");
                assert_ne!(editor.document(), before, "{said}");
                // The canvas has the keyboard after Return.
                assert!(editor.edit_name(), "{said}");
                until(|| types(&entry));
                entry.emit_activate();
                let area = editor.view.area().clone().upcast::<gtk::Widget>();
                assert_eq!(focus(), Some(area), "{said}");
            }
            window.destroy();
        });
    });
}
