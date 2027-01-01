// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The chart styles at the top of the Chart tab of the Format pane (W080,
//! T127): the name of the style of the selected chart with its commands, and
//! under it each style drawn as a chart of the same type, where a click gives
//! the style to the chart.

use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use desk_model::{ChartStyle, Picture};
use gtk::{gio, glib};

use crate::chart_types::ChartType;
use crate::commands;
use crate::editing::TextEditor;
use crate::formatting::{EditorOf, labelled};
use crate::i18n::{n_, tr};
use crate::object_styles_pane::{Sampled, Samples, StylePicker, head, said_of, style_name};
use crate::rows;

/// The size of the chart of a sample, in pixels, without the paper around it.
const SIZE: (i32, i32) = (62, 36);

/// A chart style, with the type of chart that its sample is.
#[derive(Clone, PartialEq)]
struct Sample {
    style: ChartStyle,
    of: ChartType,
}

impl Sampled for Sample {
    type Id = Arc<str>;

    const DRAGGED: &'static str = "desk-chart-style:";
    const MAKE: (&'static str, &'static str) = ("win.create-chart-style", n_("Create Style"));

    fn id(&self) -> Self::Id {
        self.style.name.clone()
    }

    fn button(&self) -> gtk::ToggleButton {
        let name = style_name(&self.style.name);
        let picture = self.of.picture(&self.style.look, SIZE);
        picture.add_css_class("desk-chart-sample");
        let button = gtk::ToggleButton::builder()
            .child(&picture)
            .tooltip_text(&name)
            .css_classes(["flat", "desk-fill"])
            .build();
        labelled(&button, &name);
        button.set_action_name(Some("win.chart-style"));
        button.set_action_target_value(Some(&self.style.name.to_variant()));
        let target = self.style.name.to_variant();
        crate::item_menu::connect(&button, move || one_style_menu(&target));
        button
    }

    fn takes_image(&self) -> bool {
        true
    }

    fn move_to(editor: &TextEditor, style: Self::Id, to: usize) {
        editor.move_chart_style(&style, to);
    }

    fn from_image(editor: &TextEditor, like: Self::Id, picture: &Picture) -> bool {
        editor.chart_style_from_image(&like, picture)
    }
}

/// The commands on the style of the selected chart, as a menu.
pub(crate) fn commands_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let copy = gio::Menu::new();
    copy.append(Some(&tr("_Copy Style")), Some("win.copy-style"));
    copy.append(Some(&tr("_Paste Style")), Some("win.paste-style"));
    menu.append_section(None, &copy);
    let look = gio::Menu::new();
    look.append_item(&commands::item("win.apply-chart-style"));
    look.append_item(&commands::item("win.redefine-chart-style"));
    menu.append_section(None, &look);
    let make = gio::Menu::new();
    make.append(Some(&tr("Cr_eate Style…")), Some("win.create-chart-style"));
    make.append_item(&commands::item("win.chart-style-from-image"));
    menu.append_section(None, &make);
    let manage = gio::Menu::new();
    manage.append_item(&commands::item("win.delete-chart-style"));
    menu.append_section(None, &manage);
    menu
}

/// The menu of the sample of a style: the commands on it, whichever style the
/// chart has (NS-1729).
fn one_style_menu(style: &glib::Variant) -> gio::Menu {
    let menu = gio::Menu::new();
    for (label, action) in [
        (tr("_Apply Chart Style"), "apply"),
        (tr("Re_define Style from Selection"), "redefine"),
        (tr("Create Style from _Image…"), "image"),
        (tr("De_lete Style"), "delete"),
    ] {
        let item = gio::MenuItem::new(Some(&label), None);
        let action = format!("win.{action}-one-chart-style");
        item.set_action_and_target_value(Some(&action), Some(style));
        menu.append_item(&item);
    }
    menu
}

/// The group of chart styles at the top of the Chart tab of the Inspector.
pub(crate) struct ChartStylesGroup {
    group: rows::Group,
    name: rows::ActionRow,
    picker: Rc<StylePicker<Sample>>,
}

impl ChartStylesGroup {
    pub(crate) fn new(editor: EditorOf) -> Self {
        let (group, name, _) = head(&tr("Chart Styles"), &commands_menu());
        let picker = StylePicker::new(editor, Samples::Pages(3));
        group.widget().add(picker.widget());
        Self {
            group,
            name,
            picker,
        }
    }

    pub(crate) fn group(&self) -> &rows::Group {
        &self.group
    }

    /// Shows the styles of the document, with the name of that of the selected
    /// chart. An asterisk says that the chart looks otherwise.
    pub(crate) fn show(&self, editor: &TextEditor) {
        let Some(chart) = editor.selected_chart() else {
            return;
        };
        let of = ChartType::of(&chart);
        let styles = editor.chart_styles().into_iter();
        let samples: Vec<Sample> = styles.map(|style| Sample { style, of }).collect();
        let current = editor.current_chart_style();
        let name = current.as_ref().map(|(style, _)| style.name.clone());
        self.picker.show(&samples, name);
        let name = match current {
            // New charts have the look of the first.
            Some((style, modified)) => {
                let first = samples.first().is_some_and(|own| own.style == style);
                said_of(&style.name, modified, first)
            }
            None => tr("No style"),
        };
        self.name.set_title(&glib::markup_escape_text(&name));
    }
}

#[cfg(test)]
#[path = "chart_styles_test.rs"]
mod tests;
