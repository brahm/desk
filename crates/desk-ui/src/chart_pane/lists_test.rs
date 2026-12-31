// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The lists of the tabs of a chart whose choices are of the chart itself.

use std::rc::Rc;

use adw::prelude::*;
use desk_model::chart::{Chart, ChartKind, Interactive};

use super::ChartGroups;
use super::pane_test::descendants;
use crate::editing::surfaces_test::on_every_surface;

/// T121, W141 and B-013: a choice in a list of the parts or of the data sets
/// stays. Each once filled its list again while it told of the choice, which
/// went round without an end.
#[test]
fn t121_a_choice_in_a_list_of_the_chart_stays() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            editor.insert_chart(ChartKind::Column);
            let held = editor.clone();
            let groups = ChartGroups::new(Rc::new(move || Some(held.clone())));
            groups.show(editor);
            let choose = |name: &str, list: &gtk::DropDown| {
                list.set_selected(1);
                assert_eq!(list.selected(), 1, "{name} on a {surface}");
            };
            let font = descendants(groups.font_group.widget().upcast_ref()).into_iter();
            let mut lists = font.filter_map(|part| part.downcast::<gtk::DropDown>().ok());
            choose("Text Of", &lists.next().unwrap());
            editor.change_chart("Interactive Chart", |chart: &mut Chart| {
                chart.interactive = Some(Interactive::default());
            });
            groups.show(editor);
            choose("Data Set", &groups.data_set);
            let chart = editor.selected_chart().unwrap();
            assert_eq!(chart.interactive.unwrap().shown, 1, "on a {surface}");
        });
    });
}
