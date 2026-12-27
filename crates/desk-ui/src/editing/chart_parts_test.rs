// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The title and the legend of a chart chosen with a click, on a page, on a
//! sheet and on a slide (T121, C5-chart-panes AC-57 and AC-58).

use desk_model::chart::{ChartKind, Element};
use desk_model::{Length, NodeId};
use gtk::gdk::{Key, ModifierType};

use super::TextEditor;
use super::chart_series_test::{NONE, chart, click, in_window, marks, put};
use super::objects::find;
use super::surfaces_test::on_every_surface;

const SHIFT: ModifierType = ModifierType::SHIFT_MASK;

/// A point of the page in the frame of a part: at a share of its width, half
/// down it.
fn on(editor: &TextEditor, id: NodeId, part: Element, across: f32) -> (usize, (f32, f32)) {
    let state = editor.state.borrow();
    let (page, placed) = find(&state.layout, id).unwrap();
    let frame = placed.chart.as_ref().unwrap().element_frame(part);
    let (x, y, w, h) = frame.unwrap();
    (page, placed.to_page(x + w * across, y + h / 2.0))
}

fn click_part(editor: &TextEditor, id: NodeId, part: Element, presses: i32) {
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
            for part in [Element::Title, Element::Legend] {
                click_part(editor, id, part, 1);
                click_part(editor, id, part, 1);
                assert_eq!(editor.chosen_elements(), [part], "{surface}");
                assert!(editor.chosen_series().is_empty(), "{surface}");
                assert_eq!(marks(editor), 1, "{surface}: {part:?}");
                let mark = editor.view.object_marks().pop().unwrap();
                assert_eq!((mark.outline.len(), mark.handles.len()), (4, 2));
                assert_eq!(mark.round, part == Element::Title, "{surface}");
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
                    Element::Title => now.title.is_none(),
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
