// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Chart Colors, on the three surfaces (C5-chart-panes).

use adw::prelude::*;
use desk_model::chart::{ChartKind, Collection, SeriesFill};

use super::colors::fill_at;
use super::pane_test::{Pane, chart, control, pages, until};
use crate::editing::surfaces_test::{changes, drawn, on_every_surface};

/// The pointer that comes over a set, or leaves it.
fn point(set: &gtk::FlowBoxChild, over: bool) {
    let controllers = set.observe_controllers();
    let mut all = (0..controllers.n_items()).filter_map(|at| controllers.item(at));
    let motion = all.find_map(|own| own.downcast::<gtk::EventControllerMotion>().ok());
    let motion = motion.unwrap();
    if over {
        motion.emit_by_name::<()>("enter", &[&1.0_f64, &1.0_f64]);
    } else {
        motion.emit_by_name::<()>("leave", &[]);
    }
}

/// C5-chart-panes AC-43, AC-44, AC-45. T126.
#[test]
fn t126_a_set_of_colors_shows_under_the_pointer_and_goes_to_every_series() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let kind = match surface {
                "page" => ChartKind::Column,
                "sheet" => ChartKind::Pie,
                _ => ChartKind::Area,
            };
            let pane = Pane::new(editor, 0, kind, |_| {});
            let button = control::<gtk::MenuButton>(&pane, "Colors");
            let top = button.ancestor(adw::PreferencesGroup::static_type());
            let window = gtk::Window::builder().child(&top.unwrap()).build();
            window.present();
            until(|| button.is_mapped());
            let popover = button.popover().unwrap();
            let open = || {
                button.popup();
                until(|| popover.is_mapped());
                pages(popover.upcast_ref())
            };
            // Two pages of colors, one of gradients and one of textures, with
            // the colors of a new chart chosen.
            let sets = open();
            let names = |page: &gtk::FlowBox| -> Vec<String> {
                let child = |at| page.child_at_index(at);
                (0..)
                    .map_while(child)
                    .map(|set| set.tooltip_text().unwrap().into())
                    .collect()
            };
            let counts: Vec<usize> = sets.iter().map(|page| names(page).len()).collect();
            assert_eq!(counts, [6; 4], "{surface}");
            let mut all: Vec<String> = sets.iter().flat_map(names).collect();
            assert_eq!(all[0], "Default");
            all.sort();
            all.dedup();
            assert_eq!(all.len(), 24, "{surface}: each has a name of its own");
            let chosen = |sets: &[gtk::FlowBox]| -> Vec<(usize, i32)> {
                let own = sets.iter().enumerate();
                own.flat_map(|(page, sets)| {
                    let chosen = sets.selected_children().into_iter();
                    chosen.map(move |set| (page, set.index()))
                })
                .collect()
            };
            assert_eq!(chosen(&sets), [(0, 0)], "{surface}");

            // The pointer over a set shows it, and the document stays.
            let (before, looked) = (editor.document(), drawn(editor));
            for (page, at) in [(0, 1), (1, 2), (2, 3), (3, 4)] {
                let set = sets[page].child_at_index(at).unwrap();
                point(&set, true);
                assert!(drawn(editor) != looked, "{surface}: {page}, {at}");
                assert!(editor.document().objects() == before.objects());
                point(&set, false);
                assert!(drawn(editor) == looked, "{surface}: {page}, {at}");
            }
            // One that closes under the pointer too.
            point(&sets[1].child_at_index(0).unwrap(), true);
            popover.popdown();
            until(|| !popover.is_mapped());
            assert!(drawn(editor) == looked, "{surface}: the popover closed");

            for (page, at) in [(1, 0), (3, 0)] {
                let sets = open();
                let set = sets[page].child_at_index(at).unwrap();
                changes(editor, &format!("the colors on a {surface}"), || {
                    set.activate();
                });
                until(|| !popover.is_mapped());
                pane.show(editor);
                assert_eq!(chosen(&open()), [(page, at)], "{surface}");
                popover.popdown();
                until(|| !popover.is_mapped());
            }
            // Six textures, each one a picture.
            let own = chart(editor);
            let fills = (0..own.series_count()).map(|s| own.style(s).fill);
            assert!(
                fills
                    .into_iter()
                    .all(|fill| matches!(fill, SeriesFill::Fill(_)))
            );
            window.destroy();
        });
    });
}

#[test]
fn t126_grf_11_a_drag_takes_the_fill_under_the_pointer() {
    // C5-chart-panes AC-66: a picture has a stripe for each of the first six.
    let fills: Vec<SeriesFill> = (0..8).map(|i| Collection::Default.fill(i)).collect();
    assert_eq!(fill_at(&fills, 0.0).as_ref(), fills.first());
    assert_eq!(fill_at(&fills, 0.49).as_ref(), fills.get(2));
    assert_eq!(fill_at(&fills, 0.5).as_ref(), fills.get(3));
    assert_eq!(fill_at(&fills, 1.0).as_ref(), fills.get(5));
    assert_eq!(fill_at(&fills[..2], 0.6).as_ref(), fills.get(1));
    assert_eq!(fill_at(&[], 0.5), None);
}
