// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Table and Chart commands of the window (TAB-01 to TAB-32, GRF-01
//! to GRF-20): inserting them, the rows, columns and cells of the
//! selected table, the data of the selected chart and the Function
//! Browser.

use std::cell::Cell;
use std::rc::Rc;

use desk_model::StyleId;
use desk_model::chart::ChartKind;
use desk_model::table::{Axis, BorderSet, FillDirection, Split, Step, TableKind};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use super::DocumentWindow;
use crate::chart_types::ChartType;
use crate::editing::TextEditor;
use crate::object_styles_pane::{style_of_target, style_target};

/// The actions of tables and charts, which need a document.
pub(super) const TABLE_ACTIONS: [&str; 71] = [
    "paste-formula-results",
    "insert-copied-rows",
    "insert-copied-columns",
    "mark-for-move",
    "move-marked",
    "insert-table",
    "draw-table",
    "insert-table-kind",
    "insert-chart",
    "insert-chart-kind",
    "draw-chart",
    "edit-cell-as-formula",
    "formula-message",
    "quick-formula",
    "new-formula",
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
    "text-to-table",
    "table-to-text",
    "table-select",
    "table-wrap",
    "table-freeze-rows",
    "table-freeze-columns",
    "table-clear-cells",
    "table-auto-align",
    "table-distribute-rows",
    "table-distribute-columns",
    "table-border",
    "table-style",
    "copy-table-style",
    "paste-table-style",
    "create-table-style",
    "reapply-table-style",
    "clear-table-style",
    "redefine-table-style",
    "table-style-from-image",
    "rename-table-style",
    "delete-table-style",
    "apply-one-table-style",
    "clear-one-table-style",
    "redefine-one-table-style",
    "image-one-table-style",
    "default-one-table-style",
    "rename-one-table-style",
    "delete-one-table-style",
    "conditional-highlighting",
    "show-highlighting-rules",
    "edit-chart-data",
    "function-browser",
];

/// The commands that keep the headers of a table in sight, and whether they
/// are for its header rows (T055).
pub(super) const FREEZE_ACTIONS: [(&str, bool); 2] =
    [("table-freeze-rows", true), ("table-freeze-columns", false)];

type EditorAction = fn(&TextEditor);

impl DocumentWindow {
    /// The popover of the Chart button: the types of chart in the first chart
    /// styles of the document, drawn again each time it opens. A click inserts
    /// one. With Alt, on the button or on the type, the next drag draws it.
    pub(super) fn add_chart_popover(self: &Rc<Self>) {
        let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let popover = gtk::Popover::builder().child(&holder).build();
        self.chart_button.set_popover(Some(&popover));
        let draws = Rc::new(Cell::new(false));
        for widget in [
            self.chart_button.upcast_ref::<gtk::Widget>(),
            holder.upcast_ref(),
        ] {
            let click = gtk::GestureClick::builder()
                .propagation_phase(gtk::PropagationPhase::Capture)
                .build();
            let draws = draws.clone();
            click.connect_pressed(move |click, _, _, _| {
                let state = click.current_event_state();
                draws.set(draws.get() || state.contains(gdk::ModifierType::ALT_MASK));
            });
            widget.add_controller(click);
        }
        let held = draws.clone();
        popover.connect_closed(move |_| held.set(false));
        let weak = Rc::downgrade(self);
        popover.connect_show(move |popover| {
            let Some(editor) = weak.upgrade().and_then(|this| this.editor()) else {
                return;
            };
            while let Some(child) = holder.first_child() {
                holder.remove(&child);
            }
            let (weak, draws) = (popover.downgrade(), draws.clone());
            let styles = editor.chart_styles();
            holder.append(&crate::chart_types::new_charts(
                &styles,
                move |style, of| {
                    let draws = draws.get();
                    if let Some(popover) = weak.upgrade() {
                        popover.popdown();
                    }
                    if draws {
                        editor.start_chart_drawing(of, Some(style));
                    } else {
                        editor.insert_chart_of(of, Some(style));
                    }
                },
            ));
        });
    }

    pub(super) fn add_table_actions(self: &Rc<Self>) {
        self.add_table_style_actions();
        self.add_chart_style_actions();
        self.add_chart_part_actions();
        let simple: [(&str, EditorAction); 46] = [
            ("paste-formula-results", TextEditor::paste_formula_results),
            ("insert-copied-rows", |e| e.insert_copied_cells(Axis::Rows)),
            ("insert-copied-columns", |e| {
                e.insert_copied_cells(Axis::Columns)
            }),
            ("mark-for-move", TextEditor::mark_for_move),
            ("move-marked", TextEditor::move_marked_cells),
            ("copy-table-style", TextEditor::copy_table_style),
            ("paste-table-style", TextEditor::paste_table_style),
            ("create-table-style", TextEditor::create_table_style),
            ("reapply-table-style", TextEditor::reapply_table_style),
            ("insert-table", TextEditor::insert_table),
            ("draw-table", TextEditor::start_table_drawing),
            ("draw-chart", |e| {
                e.start_chart_drawing(ChartKind::Column.into(), None)
            }),
            ("insert-chart", |e| e.insert_chart(ChartKind::Column)),
            ("edit-cell-as-formula", TextEditor::edit_as_formula),
            ("formula-message", TextEditor::show_formula_message),
            ("new-formula", TextEditor::new_formula),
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
            ("text-to-table", TextEditor::text_to_table),
            ("table-to-text", TextEditor::table_to_text),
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
        let action = gio::SimpleAction::new("quick-formula", Some(glib::VariantTy::STRING));
        action.connect_activate(move |_, parameter| {
            let editor = weak.upgrade().and_then(|this| this.editor());
            if let Some((function, editor)) = parameter.and_then(|p| p.str()).zip(editor) {
                editor.quick_formula(function);
            }
        });
        self.actions.add_action(&action);
        let weak = Rc::downgrade(self);
        let action = gio::SimpleAction::new("insert-chart-kind", Some(glib::VariantTy::STRING));
        action.connect_activate(move |_, parameter| {
            let of = parameter
                .and_then(|p| p.str())
                .and_then(ChartType::from_action);
            let editor = weak.upgrade().and_then(|this| this.editor());
            if let Some((of, editor)) = of.zip(editor) {
                editor.insert_chart_of(of, None);
            }
        });
        self.actions.add_action(&action);
        let weak = Rc::downgrade(self);
        let action = gio::SimpleAction::new("edit-chart-data", None);
        action.connect_activate(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            match this.editor().filter(|editor| !editor.edits_chart_data()) {
                Some(editor) => editor.edit_chart_references(),
                None => this.chart_data.open(),
            }
        });
        self.actions.add_action(&action);
        let weak = Rc::downgrade(self);
        let action = gio::SimpleAction::new("function-browser", None);
        action.connect_activate(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            let Some(editor) = this.editor() else { return };
            if !editor.formula_open() {
                editor.open_formula();
            }
            if editor.formula_open() {
                this.show_side(true);
                this.functions.focus();
            }
        });
        self.actions.add_action(&action);
    }
}

impl DocumentWindow {
    /// The commands on the table styles (PXV-14, NEST-01 to NEST-06): on that
    /// of the selected table, and on the one whose sample has the menu, which
    /// the target names.
    fn add_table_style_actions(self: &Rc<Self>) {
        /// A command on one of the table styles.
        type OneStyle = fn(&Rc<DocumentWindow>, &TextEditor, StyleId);
        // The style of the selected table is the state, and choosing another
        // applies it.
        let text = Some(glib::VariantTy::STRING);
        let action = gio::SimpleAction::new_stateful("table-style", text, &"".to_variant());
        let weak = Rc::downgrade(self);
        action.connect_activate(move |_, target| {
            let style = target.and_then(|t| style_of_target(t.str()?));
            if let Some((style, editor)) = style.zip(weak.upgrade().and_then(|this| this.editor()))
            {
                editor.apply_table_style(style, false);
            }
        });
        self.actions.add_action(&action);
        let clear: OneStyle = |_, editor, style| editor.apply_table_style(style, true);
        let redefine: OneStyle = |_, editor, style| editor.redefine_table_style(style);
        let image: OneStyle = |this, _, style| {
            this.style_from_image(move |editor, picture| {
                editor.table_style_from_image(style, picture)
            });
        };
        let rename: OneStyle = |this, editor, id| {
            if let Some(style) = editor.document().table_styles().get(id) {
                this.rename_style(&style.name, move |editor, name| {
                    editor.rename_table_style(id, name)
                });
            }
        };
        let delete: OneStyle = |_, editor, style| editor.delete_table_style(style);
        for (name, of_target, run) in [
            ("clear-table-style", false, clear),
            ("redefine-table-style", false, redefine),
            ("table-style-from-image", false, image),
            ("rename-table-style", false, rename),
            ("delete-table-style", false, delete),
            ("apply-one-table-style", true, |_, editor, style| {
                editor.apply_table_style(style, false);
            }),
            ("clear-one-table-style", true, clear),
            ("redefine-one-table-style", true, redefine),
            ("image-one-table-style", true, image),
            ("default-one-table-style", true, |_, editor, style| {
                editor.set_default_table_style(style);
            }),
            ("rename-one-table-style", true, rename),
            ("delete-one-table-style", true, delete),
        ] {
            let action = gio::SimpleAction::new(name, text.filter(|_| of_target));
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, target| {
                let Some(this) = weak.upgrade() else { return };
                let Some(editor) = this.editor() else { return };
                let style = match target {
                    Some(target) => target.str().and_then(style_of_target),
                    None => editor.table_styles_info().current,
                };
                if let Some(style) = style {
                    run(&this, &editor, style);
                }
            });
            self.actions.add_action(&action);
        }
    }

    /// Turns the commands on the table styles on and off, and shows the style
    /// of the selected tables.
    pub(super) fn show_table_style_states(&self, editor: &TextEditor) {
        let info = editor.table_styles_info();
        let current = info.current.map(style_target).unwrap_or_default();
        crate::formatting::set_state(&self.actions, "table-style", current.to_variant());
        let free = info.selected && !editor.selection_locked();
        let one = info.styles.len() > 1;
        let has = info.current.is_some();
        for (name, on) in [
            ("table-style", free),
            ("copy-table-style", true),
            ("paste-table-style", free && editor.can_paste_table_style()),
            ("create-table-style", free),
            ("reapply-table-style", free && has),
            ("clear-table-style", free && has),
            ("redefine-table-style", free && has && info.modified),
            ("table-style-from-image", has),
            ("rename-table-style", has),
            ("delete-table-style", has && one),
            ("apply-one-table-style", free),
            ("clear-one-table-style", free),
            ("redefine-one-table-style", free),
            ("image-one-table-style", true),
            ("default-one-table-style", true),
            ("rename-one-table-style", true),
            ("delete-one-table-style", one),
        ] {
            self.enable_for_selection(name, on);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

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

    /// T007, T068, S127 (B-122-look-of-tables AC-25 to AC-29): the commands on
    /// the table styles, in the menus and from the samples.
    #[test]
    fn b122_t068_the_commands_on_the_table_styles_follow_the_selection() {
        const TABLES: crate::Profile =
            crate::profile::tests::profile("Tables", crate::ContainerKind::Sheets);
        let found = crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.TableStylesTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            let document = DocumentWindow::new_window(&app, &TABLES);
            document.new_from_blank();
            let editor = document.editor().unwrap();
            let on = |name: &str| document.actions.is_action_enabled(name);
            let run = |name: &str, style: Option<StyleId>| {
                let target = style.map(|style| style_target(style).to_variant());
                ActionGroupExt::activate_action(&document.actions, name, target.as_ref());
            };
            let of_table = [
                "table-style",
                "create-table-style",
                "reapply-table-style",
                "clear-table-style",
                "rename-table-style",
                "delete-table-style",
                "apply-one-table-style",
                "redefine-one-table-style",
            ];
            assert_eq!(of_table.map(on), [false; 8]);
            assert!(on("default-one-table-style") && on("delete-one-table-style"));
            editor.insert_table();
            assert_eq!(of_table.map(on), [true; 8]);
            let blue = editor.table_styles_info().styles[2].id;
            run("table-style", Some(blue));
            let state = document.actions.action_state("table-style");
            let state = state.and_then(|state| state.get::<String>());
            assert_eq!(state, Some(style_target(blue)));
            // There is something to redefine once the table looks otherwise.
            assert!(!on("redefine-table-style"));
            editor.change_table("Change", |table, _| table.style.font_size = 20_000);
            assert!(on("redefine-table-style"));
            run("redefine-table-style", None);
            let size = || editor.table_styles_info().styles[2].look.font_size;
            assert_eq!(size(), 20_000);
            assert!(!on("redefine-table-style"));
            run("default-one-table-style", Some(blue));
            assert_eq!(editor.table_styles_info().default, Some(blue));
            run("delete-table-style", None);
            assert_eq!(editor.table_styles().len(), 11);
            assert!(!on("clear-table-style"), "the table has no style");
            // So do those on the styles of objects.
            editor.insert_shape(crate::editing::NewShape::Rectangle);
            assert!(on("default-object-style") && !on("update-object-style"));
            assert!(!on("create-table-style"));
            document.window().destroy();
            true
        });
        assert!(
            found == Some(true) || std::env::var_os("CI").is_none(),
            "no display in CI"
        );
    }
}
