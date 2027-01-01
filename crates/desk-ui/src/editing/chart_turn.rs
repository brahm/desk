// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The handle in the middle of a selected chart in 3D, that of a 3D object,
//! which turns its scene as Rotation X and Rotation Y do (T129, S134, PS-1549).

use desk_layout::PlacedObject;
use desk_model::ObjectKind;
use desk_model::chart::{Chart, Scene};

use super::TextEditor;
use super::model3d::HANDLE_RADIUS;
use super::objects::find;

/// How far a chart turns for each pixel of a drag, in degrees: as a 3D object.
const TURN_PER_PIXEL: f64 = 0.5;

/// The angles that a chart in 3D is seen from, in degrees: from above, and
/// from its left to its right.
pub(crate) const PITCH: (f64, f64) = (0.0, 45.0);
pub(crate) const YAW: (f64, f64) = (-45.0, 45.0);

/// A drag of the handle.
#[derive(Clone, Copy, Debug)]
pub(super) struct SceneTurn {
    page: usize,
    /// Where it started, in points on the page.
    from: (f32, f32),
    /// The yaw and the pitch that it gives.
    angles: (i8, i8),
}

/// Where the handle of a chart is, in points on its page; none for one that is
/// not in 3D.
pub(super) fn scene_handle(placed: &PlacedObject) -> Option<(f32, f32)> {
    match &placed.object.kind {
        ObjectKind::Chart(chart) if chart.three_d => Some(placed.center()),
        _ => None,
    }
}

fn turn(chart: &mut Chart, (yaw, pitch): (i8, i8)) {
    chart.scene = Scene {
        yaw,
        pitch,
        ..chart.scene
    };
}

impl TextEditor {
    /// Whether a point of a page is on the handle of the selected chart, which
    /// shows while the whole chart is chosen.
    pub(super) fn on_scene_handle(&self, page: usize, (x, y): (f32, f32)) -> bool {
        let reach = (HANDLE_RADIUS / self.view.scale()) as f32;
        let state = self.state.borrow();
        let [id] = state.objects[..] else {
            return false;
        };
        let found = find(&state.layout, id);
        found.is_some_and(|(on, placed)| {
            let near = |(hx, hy): (f32, f32)| (hx - x).hypot(hy - y) <= reach;
            on == page
                && !placed.object.locked
                && state.chosen_elements().is_empty()
                && scene_handle(&placed).is_some_and(near)
        })
    }

    /// Starts to turn the selected chart, with a press on its handle. Whether
    /// it is there.
    pub(super) fn press_scene_handle(&self, page: usize, from: (f32, f32)) -> bool {
        let chart = self.selected_chart();
        let Some(chart) = chart.filter(|_| self.on_scene_handle(page, from)) else {
            return false;
        };
        self.state.borrow_mut().scene_turn = Some(SceneTurn {
            page,
            from,
            angles: (chart.scene.yaw, chart.scene.pitch),
        });
        true
    }

    /// Shows the chart as a drag of its handle to a point of the area turns
    /// it. Whether the handle is being dragged.
    pub(super) fn drag_scene(&self, x: f64, y: f64) -> bool {
        let Some(mut drag) = self.state.borrow().scene_turn else {
            return false;
        };
        let (from, chart) = (drag.from, self.selected_chart());
        let from = self.view.to_area(drag.page, from.0.into(), from.1.into());
        let Some(((sx, sy), chart)) = from.zip(chart) else {
            return true;
        };
        // In pixels, so that it turns as fast at any zoom. Dragged right, the
        // front goes right, and dragged down the top comes forward.
        let to = |angle: i8, moved: f64, (least, most): (f64, f64)| {
            (f64::from(angle) + moved * TURN_PER_PIXEL)
                .round()
                .clamp(least, most) as i8
        };
        let angles = (
            to(chart.scene.yaw, sx - x, YAW),
            to(chart.scene.pitch, y - sy, PITCH),
        );
        if angles != drag.angles {
            drag.angles = angles;
            self.state.borrow_mut().scene_turn = Some(drag);
            self.preview_chart(|chart| turn(chart, angles));
        }
        true
    }

    /// Leaves the chart as the drag turned it, in one step.
    pub(super) fn end_scene_drag(&self) {
        let Some(drag) = self.state.borrow_mut().scene_turn.take() else {
            return;
        };
        // What the page shows is of the document again.
        self.preview_chart(|_| {});
        self.change_chart("Rotate", |chart| turn(chart, drag.angles));
    }
}

#[cfg(test)]
mod tests {
    use desk_model::chart::{ChartKind, Element};
    use gtk::gdk::ModifierType;

    use super::super::chart_series_test::{chart, in_window, marks, put};
    use super::super::surfaces_test::on_every_surface;
    use super::*;

    /// T129, S134, GRF-20 and AC-73 to AC-75 of C5-chart-panes.
    #[test]
    fn t129_s134_the_handle_of_a_chart_in_3d_turns_it() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                let id = put(editor, ChartKind::Column);
                let handle = || {
                    let marks = editor.view.object_marks();
                    marks.iter().find_map(|mark| mark.turn)
                };
                editor.select_objects(vec![id]);
                assert_eq!(handle(), None, "{surface}: in 2D");
                // The chart itself neither turns nor flips (PS-1561).
                let info = editor.object_info().unwrap();
                assert!(!info.turns && !info.rotates, "{surface}");
                editor.change_chart("Chart Type", |chart| chart.three_d = true);
                assert!(handle().is_some(), "{surface}");
                let (page, middle) = {
                    let state = editor.state.borrow();
                    let (page, placed) = find(&state.layout, id).unwrap();
                    (page, placed.center())
                };
                let start = in_window(editor, page, middle);
                let press = || editor.press_object(1, start.0, start.1, ModifierType::empty());
                let angles = || {
                    let scene = chart(editor).scene;
                    (scene.yaw, scene.pitch)
                };
                let shown = || {
                    let state = editor.state.borrow();
                    let (_, placed) = find(&state.layout, id).unwrap();
                    match &placed.object.kind {
                        ObjectKind::Chart(chart) => (chart.scene.yaw, chart.scene.pitch),
                        _ => unreachable!(),
                    }
                };
                let before = editor.document();
                assert_eq!(angles(), (20, 15), "{surface}");
                assert_eq!(
                    editor.object_pointer(start.0, start.1, false),
                    Some("grab"),
                    "{surface}"
                );

                // The page shows it turn, and the document has it at the end.
                assert!(press(), "{surface}");
                assert!(editor.drag_scene(start.0 + 40.0, start.1 + 20.0));
                assert_eq!(shown(), (0, 25), "{surface}");
                assert_eq!(angles(), (20, 15), "{surface}");
                assert!(editor.drag_scene(start.0 + 60.0, start.1 + 10.0));
                editor.end_scene_drag();
                assert_eq!((angles(), shown()), ((-10, 20), (-10, 20)), "{surface}");
                assert!(!editor.drag_scene(0.0, 0.0), "{surface}");
                editor.undo();
                assert_eq!(editor.document(), before, "{surface}: one step");

                // It stops at the angles of the rows, and a press alone
                // changes nothing.
                editor.select_objects(vec![id]);
                assert!(press(), "{surface}");
                editor.drag_scene(start.0 - 900.0, start.1 - 900.0);
                editor.end_scene_drag();
                assert_eq!(angles(), (45, 0), "{surface}");
                editor.undo();
                editor.select_objects(vec![id]);
                assert!(press(), "{surface}");
                editor.end_scene_drag();
                assert_eq!(editor.document(), before, "{surface}");

                // A part chosen, or a lock, takes it away.
                editor.choose_elements(&[Element::Series(0)]);
                assert_eq!(handle(), None, "{surface}");
                assert!(marks(editor) > 0, "{surface}");
                editor.choose_elements(&[]);
                assert!(handle().is_some(), "{surface}");
                editor.lock_objects(true);
                if editor.selection_locked() {
                    assert_eq!(handle(), None, "{surface}");
                    assert!(!editor.on_scene_handle(page, middle), "{surface}");
                }
            });
        });
    }
}
