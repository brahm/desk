// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Table and Chart commands of the window (TAB-01 to TAB-32, GRF-01
//! to GRF-20): inserting them, the rows, columns and cells of the
//! selected table, the data of the selected chart and the Function
//! Browser.

use std::rc::Rc;

use desk_model::chart::ChartKind;
use desk_model::table::{BorderSet, FillDirection, Split, Step, TableKind};
use gtk::prelude::*;
use gtk::{gio, glib};

use super::DocumentWindow;
use crate::editing::TextEditor;

/// The actions of tables and charts, which need a document.
pub(super) const TABLE_ACTIONS: [&str; 41] = [
    "insert-table",
    "insert-table-kind",
    "insert-chart",
    "insert-chart-kind",
    "table-add-row-above",
    "table-add-row-below",
    "table-add-column-before",
    "table-add-column-after",
    "table-delete-row",
    "table-delete-column",
    "table-merge-cells",
    "table-unmerge-cells",
    "table-split-rows",
    "table-split-columns",
    "table-sort-ascending",
    "table-sort-descending",
    "table-autofill",
    "table-fill-down",
    "table-fill-right",
    "table-fill-up",
    "table-fill-left",
    "table-fill-from-above",
    "table-fill-from-before",
    "table-fit-row",
    "table-fit-column",
    "table-insert-date",
    "table-insert-time",
    "table-reverse",
    "table-select",
    "table-wrap",
    "table-freeze-rows",
    "table-freeze-columns",
    "table-clear-cells",
    "table-auto-align",
    "table-distribute-rows",
    "table-distribute-columns",
    "table-border",
    "conditional-highlighting",
    "show-highlighting-rules",
    "edit-chart-data",
    "function-browser",
];

/// The kind of chart a name of the Insert menu stands for.
pub(crate) fn chart_kind(name: &str) -> (ChartKind, bool) {
    let three_d = name.ends_with("-3d");
    let kind = match name.trim_end_matches("-3d") {
        "stacked-column" => ChartKind::StackedColumn,
        "bar" => ChartKind::Bar,
        "stacked-bar" => ChartKind::StackedBar,
        "line" => ChartKind::Line,
        "area" => ChartKind::Area,
        "stacked-area" => ChartKind::StackedArea,
        "pie" => ChartKind::Pie,
        "donut" => ChartKind::Donut,
        "scatter" => ChartKind::Scatter,
        "bubble" => ChartKind::Bubble,
        "radar" => ChartKind::Radar,
        "mixed" => ChartKind::Mixed,
        "two-axis" => ChartKind::TwoAxis,
        _ => ChartKind::Column,
    };
    (kind, three_d && kind.has_3d())
}

/// The commands that keep the headers of a table in sight, and whether they
/// are for its header rows (T055).
pub(super) const FREEZE_ACTIONS: [(&str, bool); 2] =
    [("table-freeze-rows", true), ("table-freeze-columns", false)];

type EditorAction = fn(&TextEditor);

impl DocumentWindow {
    pub(super) fn add_table_actions(self: &Rc<Self>) {
        let simple: [(&str, EditorAction); 30] = [
            ("insert-table", TextEditor::insert_table),
            ("insert-chart", |e| e.insert_chart(ChartKind::Column)),
            ("table-add-row-above", |e| e.add_rows(false)),
            ("table-add-row-below", |e| e.add_rows(true)),
            ("table-autofill", |e| e.start_autofill()),
            ("table-add-column-before", |e| e.add_cols(false)),
            ("table-add-column-after", |e| e.add_cols(true)),
            ("table-delete-row", TextEditor::delete_rows),
            ("table-delete-column", TextEditor::delete_cols),
            ("table-merge-cells", TextEditor::merge_cells),
            ("table-unmerge-cells", TextEditor::unmerge_cells),
            ("table-split-rows", |e| e.split_cell(Split::Rows)),
            ("table-split-columns", |e| e.split_cell(Split::Columns)),
            ("table-sort-ascending", |e| e.sort_rows(true)),
            ("table-sort-descending", |e| e.sort_rows(false)),
            ("table-fill-down", |e| e.fill_cells(FillDirection::Down)),
            ("table-fill-right", |e| e.fill_cells(FillDirection::Right)),
            ("table-fill-up", |e| e.fill_cells(FillDirection::Up)),
            ("table-fill-left", |e| e.fill_cells(FillDirection::Left)),
            ("table-fill-from-above", |e| e.fill_cells_from_beside(true)),
            ("table-fill-from-before", |e| {
                e.fill_cells_from_beside(false);
            }),
            ("table-fit-row", |e| e.fit_cells(true)),
            ("table-fit-column", |e| e.fit_cells(false)),
            ("table-insert-date", |e| e.insert_now_in_cell(false)),
            ("table-insert-time", |e| e.insert_now_in_cell(true)),
            ("table-reverse", TextEditor::reverse_table),
            ("table-clear-cells", |e| e.clear_cells(true)),
            ("table-auto-align", |e| e.align("auto")),
            ("table-distribute-rows", |e| e.distribute_cells(true)),
            ("table-distribute-columns", |e| e.distribute_cells(false)),
        ];
        for (name, run) in simple {
            let weak = Rc::downgrade(self);
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(move |_, _| {
                if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                    run(&editor);
                }
            });
            self.actions.add_action(&action);
        }
        let weak = Rc::downgrade(self);
        let action = gio::SimpleAction::new("table-select", Some(glib::VariantTy::STRING));
        action.connect_activate(move |_, parameter| {
            let what = parameter.and_then(|p| p.get::<String>());
            if let Some((what, editor)) = what.zip(weak.upgrade().and_then(|this| this.editor())) {
                select(&editor, &what);
            }
        });
        self.actions.add_action(&action);
        let weak = Rc::downgrade(self);
        let action = gio::SimpleAction::new("table-border", Some(glib::VariantTy::STRING));
        action.connect_activate(move |_, parameter| {
            let side = parameter.and_then(|p| p.get::<String>());
            let which = match side.as_deref() {
                Some("top") => BorderSet::Top,
                Some("bottom") => BorderSet::Bottom,
                Some("left") => BorderSet::Left,
                Some("right") => BorderSet::Right,
                _ => return,
            };
            if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                editor.toggle_cell_border(which);
            }
        });
        self.actions.add_action(&action);
        // Format > Conditional Highlighting of iWork, and the item of the
        // menu of cells of Numbers: the rules are in the Cell tab.
        for name in ["conditional-highlighting", "show-highlighting-rules"] {
            let weak = Rc::downgrade(self);
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.reveal_format("cell");
                    this.inspector.show_rules();
                }
            });
            self.actions.add_action(&action);
        }
        let weak = Rc::downgrade(self);
        let action = gio::SimpleAction::new_stateful("table-wrap", None, &false.to_variant());
        action.connect_activate(move |_, _| {
            if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                editor.toggle_cells_wrap();
            }
        });
        self.actions.add_action(&action);
        for (name, rows) in FREEZE_ACTIONS {
            let weak = Rc::downgrade(self);
            let action = gio::SimpleAction::new_stateful(name, None, &false.to_variant());
            action.connect_activate(move |_, _| {
                if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                    editor.toggle_headers_stay(rows);
                }
            });
            self.actions.add_action(&action);
        }
        let weak = Rc::downgrade(self);
        let action = gio::SimpleAction::new("insert-table-kind", Some(glib::VariantTy::STRING));
        action.connect_activate(move |_, parameter| {
            let kind = match parameter.and_then(|p| p.str()) {
                Some("headers") => TableKind::Headers,
                Some("basic") => TableKind::Basic,
                Some("plain") => TableKind::Plain,
                Some("sums") => TableKind::Sums,
                Some("checklist") => TableKind::Checklist,
                Some("sums-checklist") => TableKind::SumsChecklist,
                _ => return,
            };
            if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                editor.insert_table_of(None, Some(kind));
            }
        });
        self.actions.add_action(&action);
        let weak = Rc::downgrade(self);
        let action = gio::SimpleAction::new("insert-chart-kind", Some(glib::VariantTy::STRING));
        action.connect_activate(move |_, parameter| {
            let Some(value) = parameter.and_then(|p| p.get::<String>()) else {
                return;
            };
            if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                if let Some(name) = value.strip_suffix("-interactive") {
                    editor.insert_interactive_chart(chart_kind(name).0);
                    return;
                }
                let (kind, three_d) = chart_kind(&value);
                editor.insert_chart(kind);
                if three_d {
                    editor.change_chart("3D", |chart| chart.three_d = true);
                }
            }
        });
        self.actions.add_action(&action);
        let weak = Rc::downgrade(self);
        let action = gio::SimpleAction::new("edit-chart-data", None);
        action.connect_activate(move |_, _| {
            if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                editor.edit_chart_data();
            }
        });
        self.actions.add_action(&action);
        let weak = Rc::downgrade(self);
        let action = gio::SimpleAction::new("function-browser", None);
        action.connect_activate(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            let Some(editor) = this.editor() else { return };
            let window = this.window().clone().upcast::<gtk::Window>();
            crate::function_browser::open(Some(&window), move |text| {
                if !editor.insert_in_cell(text) && editor.shown_cells().is_some() {
                    editor.edit_cell(Some(&format!("={text}")));
                }
            });
        });
        self.actions.add_action(&action);
    }
}

/// Selects what a value of `win.table-select` names.
fn select(editor: &TextEditor, what: &str) {
    let (extend, end) = match what.strip_prefix("to-") {
        Some(end) => (true, end),
        None => (false, what),
    };
    let step = match end {
        "row" => return editor.select_whole(true),
        "column" => return editor.select_whole(false),
        "first-in-row" => Step::Left,
        "last-in-row" => Step::Right,
        "first-in-column" => Step::Up,
        _ => Step::Down,
    };
    editor.select_end(step, extend);
}

/// The Chart submenu of the Insert menu: the kinds in 2D and in 3D.
pub(crate) fn chart_menu() -> gio::Menu {
    use crate::i18n::tr;
    let menu = gio::Menu::new();
    let two = gio::Menu::new();
    let three = gio::Menu::new();
    for (name, label) in [
        ("column", tr("Column")),
        ("stacked-column", tr("Stacked Column")),
        ("bar", tr("Bar")),
        ("stacked-bar", tr("Stacked Bar")),
        ("line", tr("Line")),
        ("area", tr("Area")),
        ("stacked-area", tr("Stacked Area")),
        ("pie", tr("Pie")),
        ("donut", tr("Donut")),
        ("scatter", tr("Scatter")),
        ("bubble", tr("Bubble")),
        ("radar", tr("Radar")),
        ("mixed", tr("Mixed")),
        ("two-axis", tr("2-Axis")),
    ] {
        two.append(
            Some(&label),
            Some(&format!("win.insert-chart-kind('{name}')")),
        );
        if chart_kind(name).0.has_3d() {
            three.append(
                Some(&format!("{label} 3D")),
                Some(&format!("win.insert-chart-kind('{name}-3d')")),
            );
        }
    }
    // The interactive charts of Pages 15.4 (W141).
    let interactive = gio::Menu::new();
    for (name, label) in [
        ("column", tr("Column")),
        ("bar", tr("Bar")),
        ("scatter", tr("Scatter")),
        ("bubble", tr("Bubble")),
    ] {
        debug_assert!(chart_kind(name).0.can_be_interactive());
        interactive.append(
            Some(&label),
            Some(&format!("win.insert-chart-kind('{name}-interactive')")),
        );
    }
    menu.append_section(Some(&tr("2D")), &two);
    menu.append_section(Some(&tr("3D")), &three);
    menu.append_section(Some(&tr("Interactive")), &interactive);
    menu
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grf_01_every_kind_has_a_name_in_the_menu() {
        for kind in ChartKind::ALL.iter() {
            let names = [
                "column",
                "stacked-column",
                "bar",
                "stacked-bar",
                "line",
                "area",
                "stacked-area",
                "pie",
                "donut",
                "scatter",
                "bubble",
                "radar",
                "mixed",
                "two-axis",
            ];
            assert!(names.iter().any(|n| chart_kind(n).0 == *kind));
        }
        assert_eq!(chart_kind("pie-3d"), (ChartKind::Pie, true));
        assert_eq!(chart_kind("scatter-3d"), (ChartKind::Scatter, false));
        assert_eq!(chart_kind("donut-3d"), (ChartKind::Donut, false));
    }

    /// B-122, T090, S127 (AC-10; NS-0217, KS-0177, PS-0276): the commands of
    /// the three apps show the rules of the cells selected.
    #[test]
    fn b122_t090_s127_the_commands_open_the_rules_of_the_cells() {
        const TABLES: crate::Profile =
            crate::profile::tests::profile("Tables", crate::ContainerKind::Sheets);
        const PAGES: crate::Profile =
            crate::profile::tests::profile("Pages", crate::ContainerKind::Pages);
        const SLIDES: crate::Profile =
            crate::profile::tests::profile("Slides", crate::ContainerKind::Slides);
        let found = crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.RulesTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            for (app_name, profile) in
                [("Tables", &TABLES), ("Writer", &PAGES), ("Slides", &SLIDES)]
            {
                let document = DocumentWindow::new_window(&app, profile);
                document.new_from_blank();
                let editor = document.editor().unwrap();
                let on = |name: &str| document.actions.is_action_enabled(name);
                let name = "conditional-highlighting";
                assert!(!on(name), "{app_name} with nothing selected");
                editor.insert_table();
                editor.edit_cell(None);
                assert!(on(name), "{app_name}");
                for name in [name, "show-highlighting-rules"] {
                    document
                        .actions
                        .change_action_state("inspector", &false.to_variant());
                    ActionGroupExt::activate_action(&document.actions, name, None);
                    let state = document.actions.action_state("inspector");
                    assert_eq!(state.and_then(|state| state.get()), Some(true), "{name}");
                    assert!(document.inspector.shows_format(), "{name}");
                }
                document.window().destroy();
            }
        });
        assert!(
            found.is_some() || std::env::var_os("CI").is_none(),
            "no display in CI"
        );
    }
}
