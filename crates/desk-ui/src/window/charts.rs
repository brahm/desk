// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The commands on the chart styles (T127): on that of the selected chart, and
//! on the one whose sample has the menu, which the target names (NS-1729).

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use super::DocumentWindow;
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

    /// C5-chart-styles AC-13 to AC-16, in the window of each app.
    #[test]
    fn t127_s133_w080_a_new_style_asks_whose_looks_it_takes() {
        const APPS: [Profile; 3] = [
            profile("Pages", crate::ContainerKind::Pages),
            profile("Tables", crate::ContainerKind::Sheets),
            profile("Slides", crate::ContainerKind::Slides),
        ];
        crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.ChartStylesTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            for own in &APPS {
                let name = own.info.name;
                let window = DocumentWindow::new_window(&app, own);
                let new = match own.container {
                    crate::ContainerKind::Pages => Document::new_page_layout(),
                    crate::ContainerKind::Sheets => Document::new_spreadsheet("Sheet", "Table"),
                    crate::ContainerKind::Slides => Document::new_presentation(),
                };
                window.load_untitled(new, window.untitled());
                window.window().present();
                let editor = window.editor().expect("a document");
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
                window.window().destroy();
            }
        });
    }
}
