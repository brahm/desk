// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The commands on the parts of a chart (NS-0197), and those on the chart styles
//! (T127): on that of the selected chart, and on the one whose sample has the
//! menu, which the target names (NS-1729).

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use super::DocumentWindow;
use crate::chart_commands::PARTS;
use crate::chart_types::ChartType;
use crate::editing::{LooksOf, TextEditor};
use crate::i18n::{n_, tr};
use crate::rows;

/// How many series a chart has in the least so that all the looks of a style
/// are in it.
const ALL: usize = 6;

/// What asks whose looks a style takes: the heading, and the button that goes
/// on.
type Question = (&'static str, &'static str);

const CREATE: Question = (n_("Create Chart Style"), n_("C_reate"));
const REDEFINE: Question = (n_("Redefine Chart Style"), n_("_Redefine"));

impl DocumentWindow {
    pub(super) fn add_chart_style_actions(self: &Rc<Self>) {
        /// A command on one of the chart styles.
        type OneStyle = fn(&Rc<DocumentWindow>, &TextEditor, String);
        // The style of the selected chart is the state, and choosing another
        // applies it.
        let text = Some(glib::VariantTy::STRING);
        let action = gio::SimpleAction::new_stateful("chart-style", text, &"".to_variant());
        let weak = Rc::downgrade(self);
        action.connect_activate(move |_, target| {
            let editor = weak.upgrade().and_then(|this| this.editor());
            if let Some((name, editor)) = target.and_then(|t| t.str()).zip(editor) {
                editor.apply_chart_style(name);
            }
        });
        self.actions.add_action(&action);
        let weak = Rc::downgrade(self);
        let action = gio::SimpleAction::new("create-chart-style", None);
        action.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.ask_looks(CREATE, |editor, of| editor.create_chart_style(of));
            }
        });
        self.actions.add_action(&action);

        let apply: OneStyle = |_, editor, name| editor.apply_chart_style(&name);
        let redefine: OneStyle = |this, editor, name| {
            let series = editor.selected_chart().map(|chart| chart.series_count());
            if series.is_some_and(|count| count < ALL) {
                this.ask_looks(REDEFINE, move |editor, of| {
                    editor.redefine_chart_style(&name, of);
                });
            } else {
                editor.redefine_chart_style(&name, LooksOf::All);
            }
        };
        let image: OneStyle = |this, _, name| {
            this.style_from_image(move |editor, picture| {
                editor.chart_style_from_image(&name, picture)
            });
        };
        let delete: OneStyle = |_, editor, name| editor.delete_chart_style(&name);
        for (name, of_target, run) in [
            ("apply-chart-style", false, apply),
            ("redefine-chart-style", false, redefine),
            ("chart-style-from-image", false, image),
            ("delete-chart-style", false, delete),
            ("apply-one-chart-style", true, apply),
            ("redefine-one-chart-style", true, redefine),
            ("image-one-chart-style", true, image),
            ("delete-one-chart-style", true, delete),
        ] {
            let action = gio::SimpleAction::new(name, text.filter(|_| of_target));
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, target| {
                let Some(this) = weak.upgrade() else { return };
                let Some(editor) = this.editor() else { return };
                let style = match target {
                    Some(target) => target.str().map(str::to_owned),
                    None => (editor.current_chart_style()).map(|(style, _)| style.name.to_string()),
                };
                if let Some(style) = style {
                    run(&this, &editor, style);
                }
            });
            self.actions.add_action(&action);
        }
    }

    /// The commands that show and hide the parts of the selected chart, and the
    /// one that copies it as a picture.
    pub(super) fn add_chart_part_actions(self: &Rc<Self>) {
        for part in &PARTS {
            let action = gio::SimpleAction::new(part.action, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                    editor.change_chart(part.step, |chart| {
                        if let Some(shown) = (part.shown)(chart) {
                            (part.show)(chart, !shown);
                        }
                    });
                }
            });
            self.actions.add_action(&action);
        }
        let action = gio::SimpleAction::new("chart-type", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        action.connect_activate(move |_, parameter| {
            let of = parameter.and_then(|p| p.str());
            let of = of.and_then(ChartType::from_action);
            let editor = weak.upgrade().and_then(|this| this.editor());
            if let Some((of, editor)) = of.zip(editor) {
                editor.give_chart_type(of);
            }
        });
        self.actions.add_action(&action);
        let action = gio::SimpleAction::new("copy-as-pdf", None);
        let weak = Rc::downgrade(self);
        action.connect_activate(move |_, _| {
            if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                editor.copy_chart_as_pdf();
            }
        });
        self.actions.add_action(&action);
    }

    /// Asks which series of the selected chart a style takes its looks from.
    fn ask_looks(
        self: &Rc<Self>,
        (heading, go): Question,
        run: impl Fn(&TextEditor, LooksOf) + 'static,
    ) {
        let Some(chart) = self.editor().and_then(|editor| editor.selected_chart()) else {
            return;
        };
        let count = chart.series_count();
        let body = tr("Which series does the style take its look from?");
        let dialog = adw::AlertDialog::new(Some(&tr(heading)), Some(&body));
        // How many looks the style takes stands after each, as in Numbers.
        let choice = |title: &str, looks: usize| {
            let check = gtk::CheckButton::builder()
                .valign(gtk::Align::Center)
                .build();
            let row = rows::ActionRow::builder()
                .title(format!("{} ({looks})", tr(title)))
                .activatable_widget(&check)
                .build();
            row.add_prefix(&check);
            (row, check)
        };
        let (all_row, all) = choice(n_("All Series Styles"), count.max(ALL));
        let (shown_row, shown) = choice(n_("Only the Series Shown"), count);
        shown.set_group(Some(&all));
        all.set_active(true);
        let group = rows::Group::new();
        group.add(&all_row);
        group.add(&shown_row);
        dialog.set_extra_child(Some(group.widget()));
        dialog.add_response("cancel", &tr("_Cancel"));
        dialog.add_response("go", &tr(go));
        dialog.set_response_appearance("go", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("go"));
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        dialog.connect_response(None, move |_, response| {
            if response != "go" {
                return;
            }
            let of = match shown.is_active() {
                true => LooksOf::Shown,
                false => LooksOf::All,
            };
            if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                run(&editor, of);
            }
        });
        dialog.present(Some(&self.window()));
    }

    /// Turns the commands on the parts of a chart on and off: a pie has no axes.
    pub(super) fn show_chart_part_states(&self, editor: &TextEditor) {
        let chart = editor.selected_chart();
        for part in &PARTS {
            let has = chart.as_deref().and_then(part.shown).is_some();
            self.enable_for_selection(part.action, has);
        }
    }

    /// Turns the commands on the chart styles on and off, and shows the style
    /// of the selected chart.
    pub(super) fn show_chart_style_states(&self, editor: &TextEditor) {
        let free = editor.selected_chart().is_some() && !editor.selection_locked();
        let current = editor.current_chart_style();
        let modified = current.as_ref().is_some_and(|(_, modified)| *modified);
        let has = current.is_some();
        let name = current.map(|(style, _)| style.name).unwrap_or_default();
        crate::formatting::set_state(&self.actions, "chart-style", name.to_variant());
        let one = editor.document().chart_styles().len() > 1;
        for (name, on) in [
            ("chart-style", free),
            ("create-chart-style", free),
            ("apply-chart-style", free && modified),
            ("redefine-chart-style", free && modified),
            ("chart-style-from-image", has),
            ("delete-chart-style", has && one),
            ("apply-one-chart-style", free),
            ("redefine-one-chart-style", free),
            ("image-one-chart-style", true),
            ("delete-one-chart-style", one),
        ] {
            self.enable_for_selection(name, on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Profile;
    use crate::profile::tests::profile;
    use desk_model::chart::ChartKind;
    use desk_model::{Chart, Document};

    /// The labels of a menu, by their actions.
    fn labels(menu: &gio::MenuModel) -> std::collections::HashMap<String, String> {
        let text = |at, name: &str| {
            let value = menu.item_attribute_value(at, name, Some(glib::VariantTy::STRING));
            value.and_then(|value| value.get::<String>())
        };
        let mut found = std::collections::HashMap::new();
        for at in 0..menu.n_items() {
            found.extend(text(at, "action").zip(text(at, "label")));
            if let Some(section) = menu.item_link(at, "section") {
                found.extend(labels(&section));
            }
        }
        found
    }

    /// How many types of chart the submenu Chart Type has.
    fn kinds_in(menu: &gio::MenuModel) -> i32 {
        let types = (0..menu.n_items()).find_map(|at| menu.item_link(at, "submenu"));
        let types = types.expect("the submenu");
        let forms = (0..types.n_items()).filter_map(|at| types.item_link(at, "section"));
        forms.map(|form| form.n_items()).sum()
    }

    /// C5-chart-commands AC-1 to AC-6 and AC-10, in the window of each app. T121, S132,
    /// GRF-07 and GRF-10.
    #[test]
    fn t121_s132_the_commands_show_and_hide_the_parts_of_a_chart() {
        const ALL_OF_THEM: [&str; 11] = [
            "chart-title",
            "chart-legend",
            "chart-border",
            "chart-y-name",
            "chart-y-labels",
            "chart-y2-name",
            "chart-y2-labels",
            "chart-x-name",
            "chart-x-labels",
            "chart-series-names",
            "chart-value-labels",
        ];
        on_every_window(
            "br.com.brahm.Desk.ChartPartsTest",
            |window, editor, name| {
                let on = || {
                    window.apply_rules();
                    let mut on = ALL_OF_THEM.to_vec();
                    on.retain(|action| window.actions.is_action_enabled(action));
                    on
                };
                let has = |kind: ChartKind| {
                    editor.change_chart("Chart Type", |chart| chart.kind = kind);
                    assert_eq!(editor.selected_chart().unwrap().kind, kind);
                    on()
                };
                editor.select_objects(Vec::new());
                assert!(on().is_empty(), "with no chart in {name}");
                editor.insert_chart(ChartKind::TwoAxis);
                assert_eq!(on(), ALL_OF_THEM, "{name}");

                // Each is one step, that the menus name by what it does.
                let menu_of = |action: &str| {
                    let chart = editor.selected_chart();
                    let menu = crate::chart_commands::search_menu(chart.as_deref());
                    labels(menu.upcast_ref())[&format!("win.{action}")].replace('_', "")
                };
                for (action, part) in ALL_OF_THEM.iter().zip(&PARTS) {
                    assert_eq!(*action, part.action);
                    let shown = || (part.shown)(&editor.selected_chart().unwrap()).unwrap();
                    for _ in 0..2 {
                        let before = shown();
                        let word = if before { "Hide " } else { "Show " };
                        assert!(menu_of(action).starts_with(word), "{action} in {name}");
                        window.actions.activate_action(action, None);
                        assert_eq!(shown(), !before, "{action} in {name}");
                        assert_eq!(editor.undo_name().as_deref(), Some(part.step));
                        editor.undo();
                        assert_eq!(shown(), before, "{action} in {name}");
                        editor.redo();
                    }
                }

                // Chart Type changes a chart, also with other objects
                // selected (AC-10).
                let id = editor.selected_objects()[0];
                let before = editor.document();
                let kind_of = |id| match &editor.document().objects().get(id).unwrap().kind {
                    desk_model::ObjectKind::Chart(chart) => (chart.kind, chart.three_d),
                    _ => unreachable!(),
                };
                editor.insert_shape(crate::editing::NewShape::TextBox);
                editor.leave_story(None);
                let boxed = editor.document().objects().iter().last().unwrap().id;
                editor.select_objects(vec![boxed]);
                window.apply_rules();
                assert!(!window.actions.is_action_enabled("chart-type"), "{name}");
                editor.select_objects(vec![boxed, id]);
                window.apply_rules();
                assert!(window.actions.is_action_enabled("chart-type"), "{name}");
                let menu = crate::chart_commands::search_menu(None);
                assert_eq!(kinds_in(menu.upcast_ref()), 26, "{name}");
                let to = "bar-3d".to_variant();
                window.actions.activate_action("chart-type", Some(&to));
                assert_eq!(kind_of(id), (ChartKind::Bar, true), "{name}");
                assert_eq!(editor.undo_name().as_deref(), Some("Chart Type"));
                editor.undo();
                editor.undo();
                assert_eq!(editor.document(), before, "{name}");
                editor.select_objects(vec![id]);

                // Those of what a kind has.
                let axes = ["chart-title", "chart-legend", "chart-value-labels"];
                assert_eq!(has(ChartKind::Pie), axes, "{name}");
                for kind in [ChartKind::Scatter, ChartKind::Line, ChartKind::StackedBar] {
                    let mut wanted = ALL_OF_THEM.to_vec();
                    wanted.retain(|a| !a.contains("y2") && *a != "chart-series-names");
                    assert_eq!(has(kind), wanted, "{kind:?} in {name}");
                }
                // In bars that lie, the categories stand.
                has(ChartKind::Bar);
                window.actions.activate_action("chart-y-labels", None);
                let chart = editor.selected_chart().unwrap();
                assert!(!chart.category_axis.labels && chart.value_axis.labels);

                // The menu of a chart has the first three, and Copy as PDF, that a
                // locked one keeps.
                let state = window.command_state.get().unwrap();
                let menu = super::super::objects_menu(window.profile, &state, Some(&chart));
                let found = labels(menu.upcast_ref());
                for action in &ALL_OF_THEM[..3] {
                    assert!(found.contains_key(&format!("win.{action}")), "{action}");
                }
                assert!(!found.contains_key("win.chart-y-name"));
                assert!(found.contains_key("win.copy-as-pdf"));
                editor.lock_objects(true);
                if editor.selection_locked() {
                    assert!(on().is_empty(), "locked, in {name}");
                    assert!(window.actions.is_action_enabled("copy-as-pdf"));
                }
            },
        );
    }

    /// Runs `test` in the window of each app, with an empty document.
    fn on_every_window(
        id: &'static str,
        test: impl Fn(&Rc<DocumentWindow>, &TextEditor, &str) + Send + std::panic::UnwindSafe + 'static,
    ) {
        const APPS: [Profile; 3] = [
            profile("Pages", crate::ContainerKind::Pages),
            profile("Tables", crate::ContainerKind::Sheets),
            profile("Slides", crate::ContainerKind::Slides),
        ];
        crate::with_gtk(move || {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id(id)
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            for own in &APPS {
                let window = DocumentWindow::new_window(&app, own);
                let new = match own.container {
                    crate::ContainerKind::Pages => Document::new_page_layout(),
                    crate::ContainerKind::Sheets => Document::new_spreadsheet("Sheet", "Table"),
                    crate::ContainerKind::Slides => Document::new_presentation(),
                };
                window.load_untitled(new, window.untitled());
                window.window().present();
                let editor = window.editor().expect("a document");
                test(&window, &editor, own.info.name);
                window.window().destroy();
            }
        });
    }

    /// C5-chart-styles AC-13 to AC-16, in the window of each app.
    #[test]
    fn t127_s133_w080_a_new_style_asks_whose_looks_it_takes() {
        on_every_window(
            "br.com.brahm.Desk.ChartStylesTest",
            |window, editor, name| {
                let is_on = |action: &str| {
                    window.apply_rules();
                    window.actions.is_action_enabled(action)
                };
                let run = |action: &str| {
                    assert!(is_on(action), "{action} in {name}");
                    window.actions.activate_action(action, None);
                    let dialog = window.window().visible_dialog();
                    dialog.and_downcast::<adw::AlertDialog>()
                };
                // The radio buttons, and what one of the answers does.
                let answer = |dialog: &adw::AlertDialog, shown: bool, answer: &str| {
                    let mut found = Vec::new();
                    let mut left = vec![dialog.extra_child().unwrap()];
                    while let Some(widget) = left.pop() {
                        let mut child = widget.last_child();
                        while let Some(own) = child {
                            child = own.prev_sibling();
                            left.push(own);
                        }
                        found.extend(widget.downcast::<gtk::CheckButton>());
                    }
                    assert_eq!(found.len(), 2);
                    assert!(found[0].is_active(), "all, at first");
                    found[usize::from(shown)].set_active(true);
                    dialog.emit_by_name::<()>("response", &[&answer]);
                    dialog.force_close();
                };
                editor.select_objects(Vec::new());
                assert!(!is_on("create-chart-style") && !is_on("delete-chart-style"));
                editor.insert_chart(ChartKind::Column);
                assert!(!is_on("redefine-chart-style"), "as its style in {name}");
                let look = |chart: &mut Chart| chart.styles_mut()[1].opacity = 40;
                editor.change_chart("Opacity", look);
                let dialog = run("create-chart-style").expect("a question");
                assert_eq!(dialog.heading().as_deref(), Some("Create Chart Style"));
                answer(&dialog, true, "cancel");
                assert_eq!(editor.chart_styles().len(), 12, "{name}");
                let dialog = run("create-chart-style").expect("a question");
                answer(&dialog, true, "go");
                let made = editor.chart_styles().pop().unwrap();
                assert_eq!(editor.chart_styles().len(), 13, "{name}");
                assert_eq!(made.look.fill(2), made.look.fill(0), "two looks");

                // With all the looks in the chart, there is nothing to ask.
                let radius = |chart: &mut Chart| chart.corner_radius = 20;
                editor.change_chart("Corner Radius", radius);
                let dialog = run("redefine-chart-style").expect("a question");
                assert_eq!(dialog.heading().as_deref(), Some("Redefine Chart Style"));
                answer(&dialog, false, "go");
                assert!(!editor.current_chart_style().unwrap().1, "{name}");
                editor.change_chart("Corner Radius", |chart| {
                    chart.corner_radius = 30;
                    for at in chart.series_count()..ALL {
                        chart.data.insert_row(at, String::new());
                    }
                });
                assert_eq!(editor.selected_chart().unwrap().series_count(), ALL);
                assert!(run("redefine-chart-style").is_none(), "{name}");
                assert!(!editor.current_chart_style().unwrap().1, "{name}");
                assert!(run("delete-chart-style").is_none());
                assert_eq!(editor.chart_styles().len(), 12, "{name}");
            },
        );
    }
}
