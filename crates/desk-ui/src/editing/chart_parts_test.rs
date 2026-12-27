// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The title and the legend of a chart chosen with a click, on a page, on a
//! sheet and on a slide (T121, C5-chart-panes AC-57 and AC-58).

use desk_model::chart::{AxisId, Chart, ChartKind, ChartLine, ChartPart, Element};
use desk_model::chart::{
    ErrorAmount, ErrorBars, ReferenceKind, ReferenceLine, TrendKind, Trendline,
};
use desk_model::{Length, NodeId};
use gtk::gdk::{Key, ModifierType};

use super::TextEditor;
use super::chart_series_test::{NONE, chart, click, in_window, marks, put};
use super::objects::find;
use super::surfaces_test::on_every_surface;

const SHIFT: ModifierType = ModifierType::SHIFT_MASK;

/// A point of the page in the first box of a part: at a share of its width,
/// half down it.
pub(super) fn on(
    editor: &TextEditor,
    id: NodeId,
    part: Element,
    across: f32,
) -> (usize, (f32, f32)) {
    let state = editor.state.borrow();
    let (page, placed) = find(&state.layout, id).unwrap();
    let [a, b, c, d] = placed.chart.as_ref().unwrap().boxes(part)[0];
    let left = ((a.0 + d.0) / 2.0, (a.1 + d.1) / 2.0);
    let right = ((b.0 + c.0) / 2.0, (b.1 + c.1) / 2.0);
    let along = |from: f32, to: f32| from + (to - from) * across;
    let (x, y) = (along(left.0, right.0), along(left.1, right.1));
    (page, placed.to_page(x, y))
}

pub(super) fn click_part(editor: &TextEditor, id: NodeId, part: Element, presses: i32) {
    let (page, at) = on(editor, id, part, 0.5);
    click(editor, in_window(editor, page, at), presses, NONE);
}

/// The left, the top and the width of the legend, in points of the chart.
fn legend(editor: &TextEditor) -> [f32; 3] {
    let (x, y, w, _) = editor.legend().unwrap().frame;
    [x, y, w]
}

/// Drags the legend from a share of its width, and lets it go.
fn drag(editor: &TextEditor, id: NodeId, across: f32, (dx, dy): (f32, f32)) {
    let (page, from) = on(editor, id, Element::Legend, across);
    let at = in_window(editor, page, from);
    assert!(editor.press_object(1, at.0, at.1, NONE));
    let to = in_window(editor, page, (from.0 + dx, from.1 + dy));
    assert!(editor.drag_legend(to.0, to.1));
    editor.end_object_drag();
    editor.end_legend_drag();
}

fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.6)
}

#[test]
fn t121_a_click_chooses_the_title_or_the_legend() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let id = put(editor, ChartKind::Column);
            editor.change_chart("Title", |chart| chart.title = Some("Sales".into()));
            editor.select_objects(Vec::new());
            for part in [Element::Text(ChartPart::Title), Element::Legend] {
                click_part(editor, id, part, 1);
                click_part(editor, id, part, 1);
                assert_eq!(editor.chosen_elements(), [part], "{surface}");
                assert!(editor.chosen_series().is_empty(), "{surface}");
                assert_eq!(marks(editor), 1, "{surface}: {part:?}");
                let mark = editor.view.object_marks().pop().unwrap();
                assert_eq!((mark.outline.len(), mark.handles.len()), (4, 2));
                assert_eq!(
                    mark.round,
                    part == Element::Text(ChartPart::Title),
                    "{surface}"
                );
                assert!(editor.object_key(Key::Escape, NONE), "{surface}");
                assert!(editor.chosen_elements().is_empty(), "{surface}");
                assert_eq!(editor.selected_objects(), [id], "{surface}");

                // A double click chooses it at once.
                editor.select_objects(Vec::new());
                click_part(editor, id, part, 2);
                assert_eq!(editor.chosen_elements(), [part], "{surface}");

                // Delete takes it away, and not the chart.
                let before = editor.document();
                assert!(editor.object_key(Key::Delete, NONE), "{surface}");
                let now = chart(editor);
                let gone = match part {
                    Element::Text(ChartPart::Title) => now.title.is_none(),
                    _ => !now.legend,
                };
                assert!(gone, "{surface}: {part:?}");
                assert!(editor.chosen_elements().is_empty(), "{surface}");
                editor.undo();
                assert_eq!(editor.document(), before, "{surface}");
                editor.select_objects(vec![id]);
            }
        });
    });
}

#[test]
fn t121_the_legend_chosen_moves_and_gets_wider() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let id = put(editor, ChartKind::Column);
            click_part(editor, id, Element::Legend, 2);
            let frame = editor.object_by_id(id).frame;
            let [x, y, w] = legend(editor);
            let before = editor.document();
            assert!(chart(editor).legend_look.place.is_none(), "{surface}");

            // A drag of its middle moves it, in one step.
            drag(editor, id, 0.5, (-30.0, 90.0));
            let moved = [x - 30.0, y + 90.0, w];
            assert!(near(legend(editor), moved), "{surface}: {moved:?}");
            assert_eq!(editor.object_by_id(id).frame, frame, "{surface}");
            editor.undo();
            assert_eq!(editor.document(), before, "{surface}: one step");
            editor.redo();
            editor.select_objects(vec![id]);
            editor.choose_elements(&[Element::Legend]);

            // Its handles change the width, and the other side stays.
            drag(editor, id, 1.0, (40.0, 0.0));
            assert!(near(legend(editor), [x - 30.0, y + 90.0, w + 40.0]));
            drag(editor, id, 0.0, (20.0, 0.0));
            assert!(near(legend(editor), [x - 10.0, y + 90.0, w + 20.0]));

            // The arrows move it a point, and ten with Shift.
            assert!(editor.object_key(Key::Right, NONE), "{surface}");
            assert!(editor.object_key(Key::Down, SHIFT), "{surface}");
            assert!(near(legend(editor), [x - 9.0, y + 100.0, w + 20.0]));
            assert_eq!(editor.object_by_id(id).frame, frame, "{surface}");

            // It stays inside the chart, and scales with it.
            drag(editor, id, 0.5, (900.0, 900.0));
            let [left, top, width] = legend(editor);
            assert!((left + width - 360.0).abs() < 0.6 && top < 240.0);
            editor.set_object("Resize", |chart| chart.frame.width = Length::from_pt(180.0));
            assert!(near(
                legend(editor),
                [left / 2.0, legend(editor)[1], width / 2.0]
            ));
        });
    });
}

/// Has a chart show labels of every sort that its kind has.
fn label_all(chart: &mut Chart) {
    chart.title = None;
    chart.value_axis.title = Some("Money".into());
    chart.value_axis2.title = Some("People".into());
    chart.category_axis.title = Some("Years".into());
    // Turned names are chosen where they are drawn.
    chart.category_axis.label_angle = 45;
    chart.styles_mut()[0].labels.show = true;
    if chart.takes_reference_lines() {
        chart.value_axis.reference_lines = vec![ReferenceLine {
            kind: ReferenceKind::Average,
            name: "Middle".into(),
            show_name: true,
            show_value: true,
            line: ChartLine::REFERENCE,
            text: None,
        }];
    }
    if chart.kind.is_stacked() {
        chart.summary = Some(Default::default());
    }
}

/// C5-chart-panes AC-62. T121, T122, T123.
#[test]
fn t121_a_click_chooses_the_labels_of_a_part() {
    use AxisId::{Category, Second, Value};
    use ChartPart::{Axis, AxisName, Reference, Series, Summary};
    let kinds: [(ChartKind, &[ChartPart]); 4] = [
        (
            ChartKind::Column,
            &[
                Axis(Value),
                AxisName(Value),
                Axis(Category),
                AxisName(Category),
                Reference(Value, 0),
                Series(0),
            ],
        ),
        (ChartKind::TwoAxis, &[Axis(Second), AxisName(Second)]),
        (ChartKind::StackedBar, &[Summary, Axis(Category)]),
        (ChartKind::Pie, &[Series(0)]),
    ];
    crate::with_gtk(move || {
        on_every_surface(|editor, surface| {
            for (kind, parts) in kinds {
                let id = put(editor, kind);
                editor.change_chart("Labels", label_all);
                for part in parts {
                    let own = Element::Text(*part);
                    let said = format!("{surface}: {kind:?}, {part:?}");
                    editor.select_objects(vec![id]);
                    click_part(editor, id, own, 1);
                    assert_eq!(editor.chosen_elements(), [own], "{said}");
                    let boxes = {
                        let state = editor.state.borrow();
                        let (_, placed) = find(&state.layout, id).unwrap();
                        placed.chart.as_ref().unwrap().boxes(own).len()
                    };
                    assert_eq!(marks(editor), boxes, "{said}");
                    assert!(editor.view.object_marks().pop().unwrap().round, "{said}");

                    // Delete hides them, in one step.
                    let before = editor.document();
                    assert!(editor.object_key(Key::Delete, NONE), "{said}");
                    assert!(editor.chosen_elements().is_empty(), "{said}");
                    assert_ne!(editor.document(), before, "{said}");
                    editor.undo();
                    assert_eq!(editor.document(), before, "{said}");
                }
                editor.select_objects(vec![id]);
                editor.delete_objects();
            }
        });
    });
}

/// A column chart whose first series has error bars and a trendline, with two
/// reference lines.
fn rule(chart: &mut Chart) {
    let line = |kind| ReferenceLine {
        kind,
        name: String::new(),
        show_name: false,
        show_value: false,
        line: ChartLine::REFERENCE,
        text: None,
    };
    let lines = [ReferenceKind::Minimum, ReferenceKind::Average];
    chart.value_axis.reference_lines = lines.map(line).to_vec();
    let style = &mut chart.styles_mut()[0];
    style.errors = Some(ErrorBars::new(ErrorAmount::Percent(
        desk_model::table::Num(20.0),
    )));
    style.trend = Some(Trendline::new(TrendKind::Linear));
}

/// C5-chart-panes AC-64. T124, T125.
#[test]
fn t124_t125_a_click_chooses_a_line_over_the_series() {
    let parts = [
        Element::ErrorBars(0, false),
        Element::Trendline(0),
        Element::Reference(AxisId::Value, 0),
    ];
    crate::with_gtk(move || {
        on_every_surface(|editor, surface| {
            let id = put(editor, ChartKind::Column);
            editor.change_chart("Lines", rule);
            let outlines = |part| {
                let state = editor.state.borrow();
                let (page, placed) = find(&state.layout, id).unwrap();
                let all = placed.chart.as_ref().unwrap().outlines(part);
                let on_page = |(x, y): &(f32, f32)| placed.to_page(*x, *y);
                let all = all.iter().map(|(points, _)| points.iter().map(on_page));
                (page, all.map(Iterator::collect).collect::<Vec<Vec<_>>>())
            };
            for part in parts {
                let said = format!("{surface}: {part:?}");
                let (page, lines) = outlines(part);
                // A press near the end of a line, where nothing covers it.
                let end = *lines[0].last().unwrap();
                let press = |presses| {
                    click(editor, in_window(editor, page, end), presses, NONE);
                };
                editor.select_objects(vec![id]);
                press(1);
                assert_eq!(editor.chosen_elements(), [part], "{said}");
                editor.select_objects(Vec::new());
                press(2);
                assert_eq!(editor.chosen_elements(), [part], "{said}");

                // Two round handles stand on the ends of each.
                let own = editor.view.object_marks();
                let own: Vec<_> = own.into_iter().filter(|mark| mark.round).collect();
                assert_eq!(own.len(), lines.len(), "{said}");
                for (mark, line) in own.iter().zip(&lines) {
                    let ends = [line[0], line[line.len() - 1]];
                    let ends = ends.map(|(x, y)| (f64::from(x), f64::from(y)));
                    assert_eq!(mark.handles, ends, "{said}");
                }

                // Delete takes it away, and does not choose the next one.
                let before = editor.document();
                assert!(editor.object_key(Key::Delete, NONE), "{said}");
                assert!(editor.chosen_elements().is_empty(), "{said}");
                assert!(outlines(part) != (page, lines), "{said}");
                editor.undo();
                assert_eq!(editor.document(), before, "{said}");
                // Escape goes back to the whole chart.
                editor.choose_elements(&[part]);
                assert!(editor.object_key(Key::Escape, NONE), "{said}");
                assert!(editor.chosen_elements().is_empty(), "{said}");
                assert_eq!(editor.selected_objects(), [id], "{said}");
            }
        });
    });
}

/// The parts of a chart that a click can choose, by points all over it.
fn under_the_pointer(editor: &TextEditor, id: NodeId) -> Vec<Element> {
    let state = editor.state.borrow();
    let (_, placed) = find(&state.layout, id).unwrap();
    let laid = placed.chart.as_ref().unwrap();
    let (columns, rows) = (placed.width as usize, placed.height as usize);
    let mut found = Vec::new();
    for at in 0..columns * rows {
        let (x, y) = ((at % columns) as f32, (at / columns) as f32);
        if let Some(part) = laid.element_at(x, y, 1.0)
            && !found.contains(&part)
        {
            found.push(part);
        }
    }
    found
}

/// C5-chart-panes AC-70 to AC-72. B-358, T121, T122, T124, T125.
#[test]
fn b358_the_keys_choose_every_part_that_a_click_does() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            for kind in ChartKind::ALL {
                let said = format!("{surface}: {kind:?}");
                let id = put(editor, kind);
                editor.change_chart("Lines", |chart| {
                    if kind.has_trendlines() {
                        rule(chart);
                    }
                    label_all(chart);
                    chart.title = Some("Sales".into());
                    chart.legend = true;
                });
                editor.select_objects(vec![id]);
                let own = || editor.chosen_elements();

                // Return goes in, and Tab goes through the parts and around.
                assert!(editor.object_key(Key::Return, NONE), "{said}");
                let first = own();
                assert_eq!(first, [Element::Text(ChartPart::Title)], "{said}");
                let mut walked = first.clone();
                while walked.len() < 100 {
                    assert!(editor.object_key(Key::Tab, NONE), "{said}");
                    if own() == first {
                        break;
                    }
                    walked.extend(own());
                }
                for part in under_the_pointer(editor, id) {
                    assert!(walked.contains(&part), "{said}: {part:?}");
                }
                assert!(walked.contains(&Element::Legend), "{said}");
                assert_eq!(editor.selected_objects(), [id], "{said}");

                // Shift goes back through them.
                for part in walked.iter().rev() {
                    editor.object_key(Key::ISO_Left_Tab, SHIFT);
                    assert_eq!(own(), [*part], "{said}");
                }

                // Escape goes back to the chart, and Tab to the next object.
                editor.object_key(Key::Escape, NONE);
                assert!(own().is_empty(), "{said}");
                editor.object_key(Key::Tab, NONE);
                assert!(own().is_empty(), "{said}");

                // A locked chart keeps its parts.
                editor.select_objects(vec![id]);
                editor.lock_objects(true);
                if editor.selection_locked() {
                    assert!(editor.object_key(Key::Return, NONE), "{said}");
                    assert!(own().is_empty(), "{said}");
                    editor.lock_objects(false);
                }
                editor.delete_objects();
            }
        });
    });
}
