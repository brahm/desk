// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The series and the slices of a chart chosen with a click, on a page, on a
//! sheet and on a slide (GRF-15, C5-chart-panes AC-49 to AC-53).

use desk_model::chart::{Chart, ChartData, ChartKind, Element, SeriesKind};
use desk_model::table::Num;
use desk_model::{Length, NodeId};
use gtk::gdk::{Key, ModifierType};

use super::TextEditor;
use super::chart_series::drawn_series;
use super::objects::find;
use super::surfaces_test::{last, on_every_surface};
use crate::commands::{State, When};

pub(super) const NONE: ModifierType = ModifierType::empty();
const CONTROL: ModifierType = ModifierType::CONTROL_MASK;

/// Puts a chart that is large enough to click on.
pub(super) fn put(editor: &TextEditor, kind: ChartKind) -> NodeId {
    editor.insert_chart(kind);
    editor.set_object("Resize", |chart| {
        (chart.frame.width, chart.frame.height) = (Length::from_pt(360.0), Length::from_pt(240.0));
    });
    last(editor)
}

/// A point of the page where a chart shows a series: in the middle of its last
/// bar, slice or point.
pub(super) fn place(editor: &TextEditor, id: NodeId, s: usize) -> (usize, (f32, f32)) {
    let state = editor.state.borrow();
    let (page, placed) = find(&state.layout, id).unwrap();
    let laid = placed.chart.as_ref().unwrap();
    let bar = laid.drawing.hits.iter();
    let mut bar = bar.filter(|bar| bar.series == s && bar.category.is_some());
    let (x, y, w, h) = bar.next_back().unwrap().rect;
    (page, placed.to_page(x + w / 2.0, y + h / 2.0))
}

pub(super) fn in_window(editor: &TextEditor, page: usize, (x, y): (f32, f32)) -> (f64, f64) {
    let at = editor.view.to_area(page, f64::from(x), f64::from(y));
    at.unwrap()
}

/// A press and a release with no move between them.
pub(super) fn click(editor: &TextEditor, at: (f64, f64), presses: i32, with: ModifierType) {
    assert!(editor.press_object(presses, at.0, at.1, with));
    editor.end_object_drag();
    editor.end_slice_drag();
    editor.end_legend_drag();
    editor.end_click();
}

fn click_series(editor: &TextEditor, id: NodeId, s: usize, with: ModifierType) {
    let (page, at) = place(editor, id, s);
    click(editor, in_window(editor, page, at), 1, with);
}

pub(super) fn chart(editor: &TextEditor) -> Chart {
    (*editor.selected_chart().unwrap()).clone()
}

/// The marks of the series, without the one of the whole chart.
pub(super) fn marks(editor: &TextEditor) -> usize {
    editor.view.object_marks().len() - 1
}

#[test]
fn t126_s132_a_click_chooses_a_series_of_the_selected_chart() {
    crate::with_gtk(|| {
        // C5-chart-panes AC-49 and AC-50.
        on_every_surface(|editor, surface| {
            let id = put(editor, ChartKind::Column);
            let before = editor.document();
            editor.select_objects(Vec::new());
            click_series(editor, id, 1, NONE);
            assert_eq!(editor.selected_objects(), [id], "{surface}");
            assert!(editor.chosen_series().is_empty(), "{surface}: the chart");
            assert_eq!(marks(editor), 0, "{surface}");

            click_series(editor, id, 1, NONE);
            assert_eq!(editor.chosen_series(), [1], "{surface}");
            let bars = marks(editor);
            assert_eq!(bars, chart(editor).category_count(), "{surface}: its bars");
            let bar = editor.view.object_marks().pop().unwrap();
            assert_eq!((bar.outline.len(), bar.handles.len()), (4, 4), "{surface}");

            click_series(editor, id, 0, CONTROL);
            assert_eq!(editor.chosen_series(), [0, 1], "{surface}");
            assert_eq!(marks(editor), 2 * bars, "{surface}");
            click_series(editor, id, 1, CONTROL);
            assert_eq!(editor.chosen_series(), [0], "{surface}");

            editor.select_all();
            let all = drawn_series(&chart(editor));
            assert_eq!(editor.chosen_series(), all, "{surface}");
            assert!(editor.object_key(Key::Delete, NONE), "{surface}");
            assert!(editor.chart_of(id).is_some(), "{surface}: a series stays");
            assert!(editor.object_key(Key::Escape, NONE), "{surface}");
            assert!(editor.chosen_series().is_empty(), "{surface}");
            assert_eq!(editor.selected_objects(), [id], "{surface}");

            // The corner of the frame has no series.
            click_series(editor, id, 0, NONE);
            let (page, corner) = {
                let state = editor.state.borrow();
                let (page, placed) = find(&state.layout, id).unwrap();
                (page, placed.to_page(20.0, placed.height - 1.0))
            };
            click(editor, in_window(editor, page, corner), 1, NONE);
            assert!(editor.chosen_series().is_empty(), "{surface}");
            assert_eq!(editor.selected_objects(), [id], "{surface}");

            click_series(editor, id, 0, NONE);
            editor.select_objects(Vec::new());
            editor.select_objects(vec![id]);
            assert!(editor.chosen_series().is_empty(), "{surface}: chosen anew");
            assert_eq!(editor.document(), before, "{surface}: nothing changed");

            editor.lock_objects(true);
            editor.choose_series(vec![0]);
            assert!(editor.chosen_series().is_empty(), "{surface}: locked");
            editor.lock_objects(false);

            // A series that the chart no longer draws is not chosen.
            click_series(editor, id, 0, NONE);
            editor.change_chart("Chart Type", |chart| {
                chart.set_kind(ChartKind::Scatter, "Size")
            });
            assert!(editor.chosen_series().is_empty(), "{surface}: gone");
            editor.undo();

            // A new chart starts whole.
            click_series(editor, id, 0, NONE);
            put(editor, ChartKind::Column);
            assert!(editor.chosen_series().is_empty(), "{surface}: a new one");
        });
    });
}

#[test]
fn t116_s129_each_kind_of_chart_has_series_to_click() {
    crate::with_gtk(|| {
        // C5-chart-panes AC-49: a mark lies on the shape that is clicked.
        on_every_surface(|editor, surface| {
            for kind in ChartKind::ALL {
                let id = put(editor, kind);
                for s in drawn_series(&chart(editor)) {
                    editor.choose_series(vec![s]);
                    let shown = marks(editor);
                    assert!(shown > 0, "{surface}: {kind:?}, series {s}");
                    let at = {
                        let state = editor.state.borrow();
                        let (_, placed) = find(&state.layout, id).unwrap();
                        let outlines = placed.chart.as_ref().unwrap().outlines(Element::Series(s));
                        let (x, y) = outlines.last().unwrap().0[0];
                        placed.to_page(x, y)
                    };
                    let found = editor.series_at(id, at.0, at.1);
                    assert!(found.is_some(), "{surface}: {kind:?}, series {s}");
                }
                editor.delete_objects();
            }

            // In a mixed chart only the bars have handles.
            put(editor, ChartKind::Mixed);
            let drawn = chart(editor);
            let line = drawn_series(&drawn)
                .into_iter()
                .find(|s| drawn.drawn_as(*s) == SeriesKind::Line)
                .unwrap();
            editor.choose_series(vec![0, line]);
            let marks = editor.view.object_marks();
            let handles: Vec<usize> = marks[1..].iter().map(|m| m.handles.len()).collect();
            assert!(handles.contains(&4), "{surface}: {handles:?}");
            assert!(handles.contains(&0), "{surface}: {handles:?}");
            assert!(handles.iter().all(|n| [0, 4].contains(n)), "{handles:?}");
        });
    });
}

#[test]
fn t128_a_drag_pulls_the_chosen_slices_of_a_pie_out() {
    crate::with_gtk(|| {
        // C5-chart-panes AC-51 and AC-52.
        on_every_surface(|editor, surface| {
            let id = put(editor, ChartKind::Pie);
            editor.select_objects(Vec::new());
            let (page, from) = place(editor, id, 0);
            let at = in_window(editor, page, from);
            click(editor, at, 2, NONE);
            assert_eq!(editor.chosen_series(), [0], "{surface}: a double click");
            click_series(editor, id, 1, CONTROL);
            assert_eq!(editor.chosen_series(), [0, 1], "{surface}");

            let before = editor.document();
            let frame = editor.object_by_id(id).frame;
            assert!(editor.press_object(1, at.0, at.1, NONE), "{surface}");
            let way = {
                let state = editor.state.borrow();
                state.slice_drag.expect("a drag of the slices").way
            };
            let to = in_window(editor, page, (from.0 + way.0 * 0.3, from.1 + way.1 * 0.3));
            assert!(editor.drag_slices(to.0, to.1), "{surface}");
            assert_eq!(editor.document(), before, "{surface}: a preview");
            editor.end_slice_drag();
            let out: Vec<u8> = {
                let chart = chart(editor);
                let all = 0..chart.series_count();
                all.map(|s| chart.style(s).explode).collect()
            };
            assert!((29..=31).contains(&out[0]), "{surface}: {out:?}");
            assert_eq!(out[1], out[0], "{surface}: both of them");
            assert!(out[2..].iter().all(|out| *out == 0), "{surface}: {out:?}");
            let moved = editor.object_by_id(id).frame;
            assert_eq!(moved, frame, "{surface}: the chart stays");
            editor.undo();
            assert_eq!(editor.document(), before, "{surface}: one step");
        });
    });
}

/// S-042: a chart of more points than a table has rows, as a file of another
/// program can have, does not open the table of its data (GRF-03).
#[test]
fn b217_ac7_a_chart_of_too_many_points_does_not_open_its_data() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            put(editor, ChartKind::Line);
            let holds = |when: When| {
                let mut state = State::default();
                editor.selected_object_state(&mut state);
                when.holds(&state)
            };
            assert!(editor.edits_chart_data(), "{surface}");
            assert!(holds(When::ChartTable), "{surface}");
            editor.change_chart("Edit Data", |chart| {
                chart.data = ChartData {
                    rows: vec!["A".to_owned()],
                    cols: vec![String::new(); 70_000],
                    values: vec![vec![Some(Num(1.0)); 70_000]],
                    formats: Vec::new(),
                };
            });
            assert!(!editor.edits_chart_data(), "{surface}");
            assert!(!holds(When::ChartTable), "{surface}");
            assert!(holds(When::ChartData), "{surface}: its look may change");
        });
    });
}
