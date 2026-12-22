// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The panes that Desk Tables brings to the Inspector of the window (B-165
//! AC-9, D-067): Data has what Numbers called Reorganize (sort, filter and
//! categories), and Sheet has the sheet and the information of the
//! document. Format is that of the window, as in the other apps (B-170).

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;

use crate::view::Sheet;

use desk_ui::i18n::{n_, tr};

/// The tabs of a level, chosen by an inline switcher that hides when there
/// is only one.
fn tabs(pages: &[(&str, &str, gtk::Widget)]) -> (gtk::Box, adw::ViewStack) {
    let stack = adw::ViewStack::builder()
        .vhomogeneous(false)
        .vexpand(true)
        .build();
    for (name, title, child) in pages {
        let content = gtk::ScrolledWindow::builder()
            .child(child)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build();
        stack.add_titled(&content, Some(name), &tr(title));
    }
    let switcher = adw::InlineViewSwitcher::builder()
        .stack(&stack)
        .homogeneous(true)
        .css_classes(["flat"])
        .margin_start(12)
        .margin_end(12)
        .margin_top(8)
        .visible(pages.len() > 1)
        .build();
    let root = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .build();
    root.append(&switcher);
    root.append(&stack);
    (root, stack)
}

/// The box of the groups of a tab.
fn page() -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build()
}

/// A dim line that says why a tab has nothing to set.
fn note(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .wrap(true)
        .xalign(0.0)
        .css_classes(["dim-label"])
        .build()
}

/// The panes of the Inspector of a document.
pub(crate) struct Inspector {
    /// The panes of Data and Sheet.
    data: gtk::Box,
    sheet: gtk::Widget,
    data_note: gtk::Label,
    sheet_name: adw::EntryRow,
    sheets: adw::ActionRow,
    tables: adw::ActionRow,
    charts: adw::ActionRow,
    /// Whether the controls are being set from the document, which is no
    /// change to ask for.
    updating: Cell<bool>,
}

impl Inspector {
    /// The panes, which call `rename` with the new name of the sheet shown.
    pub fn new(rename: impl Fn(&str) + 'static) -> Rc<Self> {
        // Data: sort, filter and categories (NTAB-24 to NTAB-30).
        let data_pages: Vec<(&str, &str, gtk::Widget)> = [
            (
                "sort",
                n_("Sort"),
                n_("Sort the rows of the table by its columns."),
            ),
            (
                "filter",
                n_("Filter"),
                n_("Show only the rows that match rules."),
            ),
            (
                "categories",
                n_("Categories"),
                n_("Group the rows by the values of a column."),
            ),
        ]
        .into_iter()
        .map(|(name, title, what)| {
            let content = page();
            content.append(&note(&tr(what)));
            (name, title, content.upcast())
        })
        .collect();
        let (data_tabs, _) = tabs(&data_pages);
        data_tabs.set_sensitive(false);
        let data_note = note(&tr("Select a table to sort, filter and categorize it."));
        data_note.set_margin_start(14);
        data_note.set_margin_end(14);
        data_note.set_margin_top(12);
        let data = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        data.append(&data_note);
        data.append(&data_tabs);

        // Sheet: the sheet and the information of the document.
        let sheet_name = adw::EntryRow::builder()
            .title(tr("Name"))
            .show_apply_button(true)
            .build();
        let sheet_group = adw::PreferencesGroup::builder().title(tr("Sheet")).build();
        sheet_group.add(&sheet_name);
        let sheet_page = page();
        sheet_page.append(&sheet_group);
        let count_row = |title: &str| {
            let row = adw::ActionRow::builder().title(title).build();
            row.add_css_class("property");
            row
        };
        let sheets = count_row(&tr("Sheets"));
        let tables = count_row(&tr("Tables"));
        let charts = count_row(&tr("Charts"));
        let counts = adw::PreferencesGroup::builder()
            .title(tr("Document"))
            .build();
        counts.add(&sheets);
        counts.add(&tables);
        counts.add(&charts);
        let info_page = page();
        info_page.append(&counts);
        let (document, _) = tabs(&[
            ("sheet", n_("Sheet"), sheet_page.upcast()),
            ("info", n_("Info"), info_page.upcast()),
        ]);

        let this = Rc::new(Self {
            data,
            sheet: document.upcast(),
            data_note,
            sheet_name,
            sheets,
            tables,
            charts,
            updating: Cell::new(false),
        });
        let weak = Rc::downgrade(&this);
        this.sheet_name.connect_apply(move |row| {
            if weak.upgrade().is_some_and(|this| !this.updating.get()) {
                rename(&row.text());
            }
        });
        this
    }

    /// The panes, at the levels of the profile.
    pub fn levels(&self) -> Vec<(desk_ui::Level, gtk::Widget)> {
        vec![
            (desk_ui::Level::Data, self.data.clone().upcast()),
            (desk_ui::Level::Sheet, self.sheet.clone()),
        ]
    }

    /// Shows what the document has, and Data when a table is selected.
    pub fn show(&self, counts: (usize, usize, usize), sheet: &Sheet, table: bool) {
        self.updating.set(true);
        self.data_note.set_visible(!table);
        self.data
            .last_child()
            .inspect(|tabs| tabs.set_visible(table));
        if !self.sheet_name.has_focus() || self.sheet_name.text() != sheet.name {
            self.sheet_name.set_text(&sheet.name);
        }
        let (sheets, tables, charts) = counts;
        for (row, n) in [
            (&self.sheets, sheets),
            (&self.tables, tables),
            (&self.charts, charts),
        ] {
            row.set_subtitle(&desk_ui::grouped(n));
        }
        self.updating.set(false);
    }
}
