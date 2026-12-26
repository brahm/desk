// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The table styles in view, as Pages 15 shows them (PXV-14): small
//! tables drawn in the look of each style, in the popover of the Table
//! button, where a click inserts a table of that style, and in the Table
//! tab of the Format pane and a page of the sidebar of Desk Tables, where a
//! click gives the style to the selected tables.

use std::rc::Rc;

use adw::prelude::*;
use desk_model::table::{Area, Border, Rgba, TableStyle};
use desk_model::{Picture, StyleId, Table, TableStyleEntry};
use gtk::{gio, glib};

use crate::commands;
use crate::editing::{TableStylesInfo, TextEditor};
use crate::formatting::{EditorOf, labelled};
use crate::i18n::{n_, tr};
use crate::object_styles_pane::{
    Sampled, Samples, StylePicker, head, make_button, said_of, style_name, style_target,
};
use crate::rows;

/// The size of a picture of a style, in pixels.
const WIDTH: i32 = 48;
const HEIGHT: i32 = 34;
/// The rows and columns of a picture: one of headers, three of body.
const ROWS: u32 = 4;
const COLUMNS: u32 = 3;

fn rgb(c: Rgba) -> (f64, f64, f64) {
    let part = |v: u8| f64::from(v) / 255.0;
    (part(c.r), part(c.g), part(c.b))
}

/// A small table in the look of a style.
pub fn picture(look: &TableStyle) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(WIDTH)
        .content_height(HEIGHT)
        .build();
    let mut table = Table::new(ROWS, COLUMNS);
    table.style = look.clone();
    area.set_draw_func(move |_, cr, w, h| {
        let (w, h) = (f64::from(w), f64::from(h));
        let (cw, ch) = (w / f64::from(COLUMNS), h / f64::from(ROWS));
        let x = |col: u32| (f64::from(col) * cw).round().clamp(0.5, w - 0.5);
        let y = |row: u32| (f64::from(row) * ch).round().clamp(0.5, h - 0.5);
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.rectangle(0.0, 0.0, w, h);
        cr.fill().ok();
        let cells = Area::between((0, 0), (ROWS - 1, COLUMNS - 1));
        for (row, col) in cells.cells() {
            if let Some(fill) = table.background(row, col) {
                let (r, g, b) = rgb(fill);
                cr.set_source_rgb(r, g, b);
                cr.rectangle(f64::from(col) * cw, f64::from(row) * ch, cw, ch);
                cr.fill().ok();
            }
        }
        cr.set_line_width(1.0);
        let line = |border: Option<Border>, from: (f64, f64), to: (f64, f64)| {
            if let Some(border) = border {
                let (r, g, b) = rgb(border.color);
                cr.set_source_rgb(r, g, b);
                cr.move_to(from.0, from.1);
                cr.line_to(to.0, to.1);
                cr.stroke().ok();
            }
        };
        for row in 0..=ROWS {
            for col in 0..COLUMNS {
                let y = y(row);
                line(table.h_border(row, col), (x(col), y), (x(col + 1), y));
            }
        }
        for row in 0..ROWS {
            for col in 0..=COLUMNS {
                let x = x(col);
                line(table.v_border(row, col), (x, y(row)), (x, y(row + 1)));
            }
        }
    });
    area
}

/// Pictures of styles in a grid of three a line, each with its name for
/// the tooltip and the screen reader, the current one shown as chosen;
/// `pick` runs with the place of the one a click chooses. The table
/// styles and the chart styles show this way (PXV-14, W080).
pub fn pictures(
    label: &str,
    items: Vec<(gtk::Widget, String)>,
    current: Option<usize>,
    pick: impl Fn(usize) + 'static,
) -> gtk::FlowBox {
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .min_children_per_line(3)
        .max_children_per_line(3)
        .homogeneous(true)
        .column_spacing(6)
        .row_spacing(6)
        .activate_on_single_click(true)
        .build();
    flow.update_property(&[gtk::accessible::Property::Label(label)]);
    for (index, (picture, name)) in items.into_iter().enumerate() {
        let child = gtk::FlowBoxChild::new();
        child.set_child(Some(&picture));
        child.set_tooltip_text(Some(&name));
        child.update_property(&[gtk::accessible::Property::Label(&name)]);
        flow.append(&child);
        if current == Some(index) {
            flow.select_child(&child);
        }
    }
    flow.connect_child_activated(move |_, child| {
        if let Ok(index) = usize::try_from(child.index()) {
            pick(index);
        }
    });
    flow
}

/// The table styles of a document as a grid of pictures, the current one
/// shown as chosen; `pick` runs with the style that a click chooses.
pub fn grid(
    styles: &[TableStyleEntry],
    current: Option<StyleId>,
    pick: impl Fn(StyleId) + 'static,
) -> gtk::FlowBox {
    let items = styles
        .iter()
        .map(|s| (picture(&s.look).upcast(), style_name(&s.name)))
        .collect();
    let chosen = styles.iter().position(|s| Some(s.id) == current);
    let ids: Vec<StyleId> = styles.iter().map(|s| s.id).collect();
    pictures(&tr("Table Styles"), items, chosen, move |i| {
        if let Some(&id) = ids.get(i) {
            pick(id);
        }
    })
}

impl Sampled for TableStyleEntry {
    const DRAGGED: &'static str = "desk-table-style:";
    const MAKE: (&'static str, &'static str) = ("win.create-table-style", n_("Create Style"));

    fn id(&self) -> StyleId {
        self.id
    }

    fn button(&self) -> gtk::ToggleButton {
        let name = style_name(&self.name);
        let button = gtk::ToggleButton::builder()
            .child(&picture(&self.look))
            .tooltip_text(&name)
            .css_classes(["flat", "desk-fill"])
            .build();
        labelled(&button, &name);
        button.set_action_name(Some("win.table-style"));
        let target = style_target(self.id);
        button.set_action_target_value(Some(&target.to_variant()));
        crate::item_menu::connect(&button, move || one_style_menu(&target));
        button
    }

    fn takes_image(&self) -> bool {
        true
    }

    fn move_to(editor: &TextEditor, style: StyleId, to: usize) {
        editor.move_table_style(style, to);
    }

    fn from_image(editor: &TextEditor, like: StyleId, picture: &Picture) -> bool {
        editor.table_style_from_image(like, picture)
    }
}

/// The commands on the style of the selected table, as a menu.
pub(crate) fn commands_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let copy = gio::Menu::new();
    copy.append(Some(&tr("_Copy Style")), Some("win.copy-table-style"));
    copy.append(Some(&tr("_Paste Style")), Some("win.paste-table-style"));
    menu.append_section(None, &copy);
    let look = gio::Menu::new();
    look.append_item(&commands::item("win.clear-table-style"));
    look.append_item(&commands::item("win.redefine-table-style"));
    menu.append_section(None, &look);
    let make = gio::Menu::new();
    make.append(Some(&tr("Cr_eate Style")), Some("win.create-table-style"));
    make.append_item(&commands::item("win.table-style-from-image"));
    menu.append_section(None, &make);
    let manage = gio::Menu::new();
    manage.append_item(&commands::item("win.rename-table-style"));
    manage.append_item(&commands::item("win.delete-table-style"));
    menu.append_section(None, &manage);
    menu
}

/// The menu of the sample of a style: the commands on it, whichever style the
/// table has (NS-1182, NS-1183, NS-1728), with that of Numbers '09 that makes
/// it the style of new tables (NEST-05).
fn one_style_menu(style: &str) -> gio::Menu {
    let menu = gio::Menu::new();
    for (label, action) in [
        (tr("_Apply"), "apply"),
        (tr("Clear _Overrides and Apply Style"), "clear"),
        (tr("Re_define Style from Selection"), "redefine"),
        (tr("Create Style from _Image…"), "image"),
        (tr("_Set as Default Style for New Tables"), "default"),
        (tr("_Rename Style…"), "rename"),
        (tr("De_lete Style"), "delete"),
    ] {
        let action = format!("win.{action}-one-table-style('{style}')");
        menu.append(Some(&label), Some(&action));
    }
    menu
}

/// The group of table styles at the top of the Table tab of the Inspector:
/// the name of the style with its commands, and under it the styles.
pub(crate) struct TableStylesGroup {
    group: rows::Group,
    name: rows::ActionRow,
    picker: Rc<StylePicker<TableStyleEntry>>,
}

impl TableStylesGroup {
    pub(crate) fn new(editor: EditorOf) -> Self {
        let (group, name, _) = head(&tr("Table Styles"), &commands_menu());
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

    /// Shows the styles, with the name of that of the selected table. An
    /// asterisk says that the table or its cells look otherwise.
    pub(crate) fn show(&self, info: &TableStylesInfo) {
        self.picker.show(&info.styles, info.current);
        let current = info.styles.iter().find(|s| Some(s.id) == info.current);
        let name = match current {
            Some(style) => {
                let default = info.default == Some(style.id);
                said_of(&style.name, info.modified, default)
            }
            None => tr("No style"),
        };
        self.name.set_title(&glib::markup_escape_text(&name));
    }
}

/// The page of the sidebar with the table styles of the document, two a line,
/// and under them the button that makes one of the selected table (NINT-12).
pub struct TableStylesPage {
    root: gtk::Box,
    picker: Rc<StylePicker<TableStyleEntry>>,
}

impl TableStylesPage {
    /// The page, for the editor of the document shown.
    pub fn new(editor: impl Fn() -> Option<TextEditor> + 'static) -> Self {
        let picker = StylePicker::new(Rc::new(editor), Samples::All(2));
        let styles = picker.widget();
        styles.set_margin_start(6);
        styles.set_margin_end(6);
        let scrolled = gtk::ScrolledWindow::builder()
            .child(styles)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build();
        let make = make_button::<TableStyleEntry>();
        make.set_halign(gtk::Align::Start);
        make.set_margin_start(6);
        make.set_margin_top(6);
        make.set_margin_bottom(6);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.append(&scrolled);
        root.append(&make);
        Self { root, picker }
    }

    /// The page as a widget.
    pub fn widget(&self) -> &gtk::Widget {
        self.root.upcast_ref()
    }

    /// Shows the styles of the document of an editor.
    pub fn show(&self, editor: &TextEditor) {
        let info = editor.table_styles_info();
        self.picker.show(&info.styles, info.current);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::Document;

    /// The samples of the page, in their order.
    fn samples(page: &TableStylesPage) -> Vec<gtk::ToggleButton> {
        let mut found = Vec::new();
        let mut left = vec![page.widget().clone()];
        while let Some(widget) = left.pop() {
            if let Ok(sample) = widget.clone().downcast() {
                found.push(sample);
                continue;
            }
            let mut child = widget.last_child();
            while let Some(widget) = child {
                child = widget.prev_sibling();
                left.push(widget);
            }
        }
        found
    }

    /// The sidebar has the styles of the document, that of the table chosen,
    /// and each gives itself to the table by a click (T007, NINT-12).
    #[test]
    fn t007_nint_12_the_page_of_the_sidebar_has_the_styles_of_the_document() {
        crate::with_gtk(|| {
            let view = crate::DocumentView::new();
            let document = Document::new_spreadsheet("Sheet", "Table");
            let editor = TextEditor::new(&view, crate::with_ready_styles(document));
            let page = TableStylesPage::new({
                let editor = editor.clone();
                move || Some(editor.clone())
            });
            page.show(&editor);
            let info = editor.table_styles_info();
            assert_eq!((samples(&page).len(), info.styles.len()), (12, 12));
            for (sample, style) in samples(&page).iter().zip(&info.styles) {
                assert_eq!(sample.action_name().as_deref(), Some("win.table-style"));
                let target = sample.action_target_value().and_then(|v| v.get());
                assert_eq!(target, Some(style_target(style.id)));
            }

            let id = editor.document().objects().iter().next().unwrap().id;
            editor.select_objects(vec![id]);
            let blue = info.styles[2].id;
            editor.apply_table_style(blue, false);
            page.show(&editor);
            assert_eq!(editor.table_styles_info().current, Some(blue));
            editor.create_table_style();
            page.show(&editor);
            assert_eq!(samples(&page).len(), 13);
        });
    }
}
