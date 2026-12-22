// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The document area of Desk Tables in the shared window (B-165, NINT-02):
//! the formula bar, the sheet with the zoom over it, and the bar of the
//! sheets, with the sheet switcher and the instant calculations
//! (NINT-04, NGNM-13). It brings to the window the pages of the sidebar,
//! with the tables and charts of the sheet shown (NINT-03, NGNM-12), the
//! panes of the levels Format, Data and Sheet of the Inspector (D-067),
//! and its commands. The editor that the three apps share draws the sheet
//! and edits what is on it (B-170); the window has the header bar, the
//! sidebar, the frame of the Inspector, the menus and the keys.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use desk_model::table::TableError;
use desk_model::{Document, Edit, ModelError, NodeId, Table};
use gtk::{gdk, gio, glib};

use desk_ui::app_area::{AppArea, Host, Menu, SidebarPage};
use desk_ui::geometry;
use desk_ui::i18n::{n_, tr};
use desk_ui::{CellSelection, DocumentView, TextEditor};

use crate::bars::{BottomBar, FormulaBar};
use crate::inspector::{Change, Inspector};
use crate::menus;
use crate::view::{self, ItemKind, Sheet};

/// The width of the sidebar while it shows the search results.
const SEARCH_WIDTH: f64 = 260.0;
/// The width of the sidebar while it shows the table styles.
const STYLES_WIDTH: f64 = 220.0;

/// The pages of the navigation sidebar, the actions that show them, and
/// their titles and widths (B-165 AC-6).
const NAV_PAGES: [(&str, &str, &str, f64); 5] = [
    (
        "sheets",
        "sheets",
        n_("Tables and Charts"),
        desk_ui::SIDEBAR_WIDTH,
    ),
    (
        "table-styles",
        "table-styles",
        n_("Table Styles"),
        STYLES_WIDTH,
    ),
    (
        "comments",
        "comments",
        n_("Comments"),
        desk_ui::SIDEBAR_WIDTH,
    ),
    ("search", "search", n_("Search Results"), SEARCH_WIDTH),
    ("formulas", "formula-list", n_("Formula List"), SEARCH_WIDTH),
];

/// The table styles of the Blank template of Numbers '09, in its order
/// (NTAB-30), which the sidebar lists.
const TABLE_STYLES: [&str; 10] = [
    n_("Basic"),
    n_("Basic (No Grid)"),
    n_("Gray"),
    n_("Gray Headers"),
    n_("Gray Fill"),
    n_("Beige"),
    n_("Ledger"),
    n_("Blue"),
    n_("Blue Headers"),
    n_("Blue Fill"),
];

/// The table that the Table button puts on a sheet: the first of the
/// tables of the Blank template, Headers, of 5 columns by 10 rows with a
/// header row and a header column (NTAB-05).
const NEW_TABLE: (u32, u32) = (10, 5);

/// What an action of the window does.
type AreaAction = fn(&Rc<SheetsArea>);

/// What the menu of the sidebar was opened on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum MenuTarget {
    Sheet(NodeId),
    Item(NodeId),
}

/// A document of Desk Tables and what shows it.
pub(crate) struct SheetsArea {
    /// The bars and the sheet, under the header bar of the window.
    root: gtk::Box,
    /// The commands of the document, which the window answers as `win.`.
    actions: gio::SimpleActionGroup,
    /// What the window does for the area, once it holds it.
    host: RefCell<Option<Host>>,
    /// The pages of the sidebar: name, action, title, width and child.
    pages: Vec<(&'static str, &'static str, String, f64, gtk::Widget)>,
    /// The sheets, of which it shows one.
    view: DocumentView,
    /// The document, its selection and its history (B-167, B-170).
    editor: RefCell<TextEditor>,
    /// The sheets and the items of the sheet shown (NINT-03).
    sidebar: adw::Sidebar,
    items_section: adw::SidebarSection,
    menu_target: Cell<Option<MenuTarget>>,
    /// Whether the sidebar is being filled, when its selection changes
    /// without anyone choosing.
    filling: Cell<bool>,
    formula: FormulaBar,
    formula_revealer: gtk::Revealer,
    bottom: BottomBar,
    inspector: Rc<Inspector>,
    context_menu: gtk::PopoverMenu,
}

impl SheetsArea {
    /// What Search Commands finds of a sheet besides the View and the
    /// Insert menus: the sheets, and the menus of a sheet and of an item.
    /// Those of cells are the shared ones (B-249).
    pub(crate) fn search_menu() -> gio::Menu {
        let all = gio::Menu::new();
        for section in [
            menus::go_to_sheet(),
            menus::add_sheet_menu(),
            menus::sheet_menu(),
            menus::item_menu(),
        ] {
            all.append_section(None, &section);
        }
        all
    }

    /// A new document, from the Blank template.
    pub(crate) fn blank() -> Rc<dyn AppArea> {
        static STYLE: std::sync::Once = std::sync::Once::new();
        STYLE.call_once(load_css);
        Self::with_document(Document::new_spreadsheet(&tr("Sheet"), &tr("Table")))
    }

    /// An area that shows `document`.
    fn with_document(document: Document) -> Rc<Self> {
        let formula = FormulaBar::new();
        let formula_revealer = gtk::Revealer::builder()
            .child(&formula.bar)
            .reveal_child(true)
            .build();
        let view = DocumentView::new();
        let bottom = BottomBar::new();

        // In window M+ the sheets are in the switcher of the bottom bar,
        // and the sidebar lists the tables and charts of the sheet in sight
        // (NGNM-12, NINT-03). Its header has the content switcher alone: a
        // table or a chart is added from the header bar (D-066, AC-7).
        let sidebar = adw::Sidebar::new();
        let items_section = adw::SidebarSection::new();
        items_section.set_menu_model(Some(&menus::item_menu()));
        sidebar.append(items_section.clone());
        let pages = NAV_PAGES
            .into_iter()
            .map(|(name, action, title, width)| {
                let child: gtk::Widget = match name {
                    "sheets" => sidebar.clone().upcast(),
                    "table-styles" => table_styles_page().upcast(),
                    "comments" => empty_page(
                        "desk-comment-symbolic",
                        &tr("No Comments"),
                        &tr("Comments on the cells and the objects of the sheets show here."),
                    ),
                    "search" => empty_page(
                        "edit-find-symbolic",
                        &tr("No Results"),
                        &tr("What a search finds in the sheets shows here."),
                    ),
                    _ => empty_page(
                        "desk-function-symbolic",
                        &tr("No Formulas"),
                        &tr("The formulas of the document show here, with their results."),
                    ),
                };
                (name, action, tr(title), width, child)
            })
            .collect();

        let inspector_slot: Rc<RefCell<Option<std::rc::Weak<Self>>>> = Rc::new(RefCell::new(None));
        let inspector = {
            let slot = inspector_slot.clone();
            Inspector::new(move |change| {
                let this = slot.borrow().as_ref().and_then(std::rc::Weak::upgrade);
                if let Some(this) = this {
                    this.inspector_changed(change);
                }
            })
        };
        // The zoom floats over the sheet (NINT-04).
        let sheet_overlay = gtk::Overlay::builder()
            .child(view.widget())
            .vexpand(true)
            .build();
        sheet_overlay.add_overlay(&bottom.zoom_pill);
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        root.append(&formula_revealer);
        root.append(&sheet_overlay);
        root.append(&bottom.bar);

        let context_menu = gtk::PopoverMenu::builder()
            .has_arrow(false)
            .halign(gtk::Align::Start)
            .build();
        context_menu.set_parent(view.area());
        let child = context_menu.clone();
        view.area().connect_destroy(move |_| child.unparent());

        let this = Rc::new(Self {
            root,
            actions: gio::SimpleActionGroup::new(),
            host: RefCell::new(None),
            pages,
            editor: RefCell::new(TextEditor::new(&view, document)),
            view,
            sidebar,
            items_section,
            menu_target: Cell::new(None),
            filling: Cell::new(false),
            formula,
            formula_revealer,
            bottom,
            inspector,
            context_menu,
        });
        *inspector_slot.borrow_mut() = Some(Rc::downgrade(&this));
        this.add_actions();
        this.connect_sidebar();
        this.connect_view();
        this.follow_editor();
        this
    }

    /// Follows the editor of the document shown, and gives the focus to the
    /// first table of the first sheet, in its first cell, ready to type in,
    /// as Numbers does with a new document.
    fn follow_editor(self: &Rc<Self>) {
        let editor = self.editor();
        let weak = Rc::downgrade(self);
        editor.connect_changed(move || {
            if let Some(this) = weak.upgrade() {
                let edited = this.host.borrow().as_ref().map(|host| host.edited.clone());
                if let Some(edited) = edited {
                    edited();
                }
                this.refresh();
            }
        });
        let weak = Rc::downgrade(self);
        editor.connect_selection_changed(move || {
            if let Some(this) = weak.upgrade() {
                this.refresh();
            }
        });
        match self.sheet(0).items.first() {
            Some(item) if item.is_table() => editor.select_cell(item.id, (0, 0)),
            _ => self.refresh(),
        }
    }

    /// The sheet at `index` of the document, as the view shows it; an
    /// empty one past the last.
    fn sheet(&self, index: usize) -> Sheet {
        let document = self.editor().document();
        document
            .sheets()
            .and_then(|sheets| sheets.get(index))
            .map(|s| Sheet::of(&document, s.id))
            .unwrap_or_default()
    }

    /// The sheet shown, from 0.
    fn current(&self) -> usize {
        self.view.current_page().unwrap_or(0)
    }

    /// The object selected, when it is alone.
    fn selected(&self) -> Option<NodeId> {
        match self.editor().selected_objects()[..] {
            [id] => Some(id),
            _ => None,
        }
    }

    /// Shows the document, the sheet and the selection everywhere.
    fn refresh(&self) {
        let editor = self.editor();
        let document = editor.document();
        let current = self.current();
        let sheet = self.sheet(current);
        let selected = self.selected();
        let item = sheet.items.iter().find(|i| Some(i.id) == selected);
        let cells = editor.selected_cells().zip(editor.table_selection());
        // A screen reader hears the sheet, and what is selected on it.
        self.view
            .area()
            .update_property(&[gtk::accessible::Property::Label(&sheet.name)]);
        self.fill_sidebar(&document, current, &sheet, selected);
        self.inspector.show(view::counts(&document), &sheet, item);
        self.bottom.show_count(
            cells
                .as_ref()
                .map(|(_, (_, area))| u64::from(area.rows) * u64::from(area.cols)),
        );
        // The cells, or the table, in the formula bar.
        let reference = match (&cells, item) {
            (Some((cells, (table, _))), _) => cells.name(table),
            (None, Some(item)) => item.name.clone(),
            (None, None) => String::new(),
        };
        self.formula.show_reference(&reference);
        self.update_actions();
        // The window shows whether the document has changes.
        let changed = self.host.borrow().as_ref().map(|host| host.changed.clone());
        if let Some(changed) = changed {
            changed();
        }
    }

    /// Fills the sidebar: the sheets, then the items of the sheet shown
    /// under its name (NINT-03).
    fn fill_sidebar(
        &self,
        document: &Document,
        current: usize,
        sheet: &Sheet,
        selected: Option<NodeId>,
    ) {
        self.filling.set(true);
        let names: Vec<String> = document
            .sheets()
            .map(|sheets| sheets.iter().map(|s| s.name.clone()).collect())
            .unwrap_or_default();
        self.bottom.show_sheets(&names, current);
        self.items_section.remove_all();
        self.items_section
            .set_title(Some(&tr("In “{sheet}”").replace("{sheet}", &sheet.name)));
        for item in &sheet.items {
            let icon = match item.kind {
                ItemKind::Table(_) => "desk-table-symbolic",
                ItemKind::Chart => "desk-chart-symbolic",
            };
            self.items_section.append(
                adw::SidebarItem::builder()
                    .title(&item.name)
                    .icon_name(icon)
                    .build(),
            );
        }
        // The item selected is lit.
        self.sidebar.set_selected(
            sheet
                .items
                .iter()
                .position(|item| Some(item.id) == selected)
                .map_or(gtk::INVALID_LIST_POSITION, |item| item as u32),
        );
        self.filling.set(false);
    }

    fn connect_sidebar(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.sidebar.connect_activated(move |_, index| {
            let Some(this) = weak.upgrade() else { return };
            if this.filling.get() {
                return;
            }
            // Choosing a table or a chart selects it and shows it.
            let Some(item) = this.item_at(index) else {
                return;
            };
            let editor = this.editor();
            editor.select_objects(vec![item]);
            editor.show_in_sight(item, None);
            editor.focus();
        });
        // The switcher of the sheets shows the sheet chosen (NGNM-13).
        let weak = Rc::downgrade(self);
        self.bottom.sheets.connect_active_name_notify(move |group| {
            let Some(this) = weak.upgrade() else { return };
            if this.filling.get() {
                return;
            }
            if let Some(index) = group.active_name().and_then(|n| n.parse::<usize>().ok())
                && index != this.current()
            {
                this.show_sheet(index);
            }
        });
        // A secondary click on a sheet opens its menu (NINT-16).
        let menu = gtk::PopoverMenu::from_model(Some(&menus::sheet_menu()));
        menu.set_parent(&self.bottom.sheets);
        // The switcher keeps no child of its own when it goes.
        let child = menu.clone();
        self.bottom
            .sheets
            .connect_destroy(move |_| child.unparent());
        menu.set_has_arrow(false);
        menu.set_position(gtk::PositionType::Top);
        // Closed with nothing chosen, the menu leaves the next command to
        // the sheet shown. The command chosen runs after the menu closes,
        // so the target goes a turn later, as that of the sidebar does.
        let weak = Rc::downgrade(self);
        menu.connect_closed(move |_| {
            let weak = weak.clone();
            glib::idle_add_local_once(move || {
                if let Some(this) = weak.upgrade() {
                    this.menu_target.set(None);
                }
            });
        });
        let click = gtk::GestureClick::builder()
            .button(gtk::gdk::BUTTON_SECONDARY)
            .build();
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |gesture, _, x, y| {
            let Some(this) = weak.upgrade() else { return };
            let group = &this.bottom.sheets;
            // The toggle under the pointer is a child of the group, in the
            // order of the sheets, with a separator between two toggles.
            let mut picked = group.pick(x, y, gtk::PickFlags::DEFAULT);
            while let Some(widget) = picked.clone() {
                if widget.parent().as_ref() == Some(group.upcast_ref()) {
                    break;
                }
                picked = widget.parent();
            }
            let Some(picked) = picked else { return };
            let mut index = 0;
            let mut child = group.first_child();
            while let Some(widget) = child {
                if widget == picked {
                    break;
                }
                if !widget.is::<gtk::Separator>() && !widget.is::<gtk::Popover>() {
                    index += 1;
                }
                child = widget.next_sibling();
            }
            this.menu_target
                .set(this.sheet_id(index).map(MenuTarget::Sheet));
            menu.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
            menu.popup();
            gesture.set_state(gtk::EventSequenceState::Claimed);
        });
        self.bottom.sheets.add_controller(click);
        let weak = Rc::downgrade(self);
        self.sidebar.connect_setup_menu(move |_, item| {
            let Some(this) = weak.upgrade() else { return };
            let target = item.and_then(|item| {
                let position = |section: &adw::SidebarSection| {
                    (0..section.items().n_items()).find(|&i| section.item(i).as_ref() == Some(item))
                };
                position(&this.items_section)
                    .and_then(|i| this.item_at(i))
                    .map(MenuTarget::Item)
            });
            this.menu_target.set(target);
        });
    }

    /// Follows the sheet shown and the zoom, and opens the context menu
    /// (NINT-16).
    fn connect_view(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.view.connect_pages_changed(move || {
            if let Some(this) = weak.upgrade() {
                this.refresh();
            }
        });
        let weak = Rc::downgrade(self);
        self.view.connect_zoom_changed(move |zoom| {
            if let Some(this) = weak.upgrade() {
                desk_ui::show_zoom(&this.bottom.zoom, zoom);
            }
        });
        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_SECONDARY)
            .build();
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |gesture, _, x, y| {
            let Some(this) = weak.upgrade() else { return };
            gesture.set_state(gtk::EventSequenceState::Claimed);
            // What the click lands on is selected first.
            this.editor().select_object_at(x, y);
            this.open_context_menu(x, y);
        });
        self.view.area().add_controller(click);
        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let menu_key = key == gdk::Key::Menu
                || (key == gdk::Key::F10 && modifiers == gdk::ModifierType::SHIFT_MASK);
            let Some(this) = weak.upgrade().filter(|_| menu_key) else {
                return glib::Propagation::Proceed;
            };
            if let Some((x, y)) = this.selection_in_sight() {
                this.open_context_menu(x, y);
            }
            glib::Propagation::Stop
        });
        self.view.area().add_controller(keys);
    }

    /// The middle of the part in sight of what is selected, or of the sheet
    /// when nothing is, on the area.
    fn selection_in_sight(&self) -> Option<(f64, f64)> {
        let sight = self.view.in_sight()?;
        let (page, (x0, y0, x1, y1)) = self
            .view
            .selection_bounds()
            .unwrap_or((self.current(), sight));
        let (left, top, right, bottom) = sight;
        let x = (x0.max(left) + x1.min(right)) / 2.0;
        let y = (y0.max(top) + y1.min(bottom)) / 2.0;
        self.view.to_area(page, x, y)
    }

    fn open_context_menu(&self, x: f64, y: f64) {
        let editor = self.editor();
        let menu = context_menu(
            editor.selected_cells().is_some(),
            editor.has_selected_objects(),
        );
        self.context_menu.set_menu_model(Some(&menu));
        self.context_menu
            .set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        self.context_menu.popup();
    }

    /// Shows the sheet at `index`, with nothing selected on it.
    fn show_sheet(&self, index: usize) {
        self.menu_target.set(None);
        self.editor().select_objects(Vec::new());
        self.view.turn_to(index);
    }

    /// The sheet that a command of the sidebar's menu is for: the one it
    /// was opened on, or the one shown.
    fn target_sheet(&self) -> Option<NodeId> {
        match self.menu_target.take() {
            Some(MenuTarget::Sheet(sheet)) => Some(sheet),
            _ => self.sheet_id(self.current()),
        }
    }

    /// The item that a command is for: the one the sidebar's menu was
    /// opened on, or the one selected.
    fn target_item(&self) -> Option<NodeId> {
        match self.menu_target.take() {
            Some(MenuTarget::Item(item)) => Some(item),
            _ => self.selected(),
        }
    }

    /// The identifier of the sheet at `index`.
    fn sheet_id(&self, index: usize) -> Option<NodeId> {
        let document = self.editor().document();
        document.sheets()?.get(index).map(|s| s.id)
    }

    /// The identifier of the item at `index` of the sidebar.
    fn item_at(&self, index: u32) -> Option<NodeId> {
        let sheet = self.sheet(self.current());
        sheet.items.get(index as usize).map(|i| i.id)
    }

    /// Changes the document as one action that undo takes back (NDOC-08,
    /// B-167), and shows the sheet that the change gives, with nothing
    /// selected when it is another one; the sheet shown stays when it gives
    /// none.
    fn change(&self, name: &str, f: impl FnOnce(&mut Edit) -> Result<Option<NodeId>, ModelError>) {
        let current = self.current();
        let was = self.sheet_id(current);
        let editor = self.editor();
        let Some(shown) = editor.change_document(name, f) else {
            return;
        };
        if shown.is_some_and(|shown| Some(shown) != was) {
            editor.select_objects(Vec::new());
        }
        let document = editor.document();
        if let Some(Ok(index)) = shown.or(was).map(|id| document.sheet_index(id)) {
            self.view.turn_to(index);
        }
    }

    /// Changes the table selected as one action that undo takes back, or
    /// rings the bell when it cannot be made.
    fn change_table<E>(
        &self,
        name: &str,
        change: impl FnOnce(&mut Table, &mut CellSelection) -> Result<(), E>,
    ) {
        let editor = self.editor();
        if editor.is_locked() || editor.table_selection().is_none() {
            self.root.error_bell();
            return;
        }
        editor.rearrange_table(name, |table, cells| {
            let before = table.clone();
            if change(table, cells).is_err() {
                *table = before;
                self.root.error_bell();
            }
        });
    }

    /// Applies what the Inspector asks.
    fn inspector_changed(&self, change: Change) {
        match change {
            Change::SheetName(name) => {
                if let Some(sheet) = self.sheet_id(self.current()) {
                    self.rename_sheet(sheet, &name);
                }
            }
            Change::ItemName(name) => {
                let Some(item) = self.selected() else {
                    self.root.error_bell();
                    return;
                };
                self.change("Rename Table", |edit| {
                    edit.rename_table(item, &name).map(|()| None)
                });
            }
            Change::NameShown(shown) => self.set_name_shown(shown),
            Change::Grid(grid) => {
                self.change_table("Change Table", |table, _| grid.apply_to(table));
            }
        }
    }

    fn rename_sheet(&self, sheet: NodeId, name: &str) {
        self.change("Rename Sheet", |edit| {
            edit.rename_sheet(sheet, name).map(|()| None)
        });
    }

    fn set_name_shown(&self, shown: bool) {
        self.change_table("Show Table Name", |table, _| {
            table.options.show_name = shown;
            Ok::<(), ModelError>(())
        });
    }

    /// Asks for a new name of a sheet, in a dialog (NTAB-04).
    fn ask_sheet_name(self: &Rc<Self>, sheet: NodeId) {
        let Ok(name) = self
            .editor()
            .document()
            .sheet(sheet)
            .map(|s| s.name.clone())
        else {
            return;
        };
        let dialog = adw::AlertDialog::new(Some(&tr("Rename Sheet")), None);
        let entry = gtk::Entry::builder()
            .text(&name)
            .activates_default(true)
            .build();
        desk_ui::labelled(&entry, &tr("Name"));
        dialog.set_extra_child(Some(&entry));
        dialog.add_response("cancel", &tr("_Cancel"));
        dialog.add_response("rename", &tr("_Rename"));
        dialog.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("rename"));
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        let field = entry.clone();
        dialog.choose(Some(&self.root), gio::Cancellable::NONE, move |response| {
            if let (Some(this), "rename") = (weak.upgrade(), response.as_str()) {
                this.rename_sheet(sheet, &field.text());
            }
        });
        entry.grab_focus();
    }

    /// Adds a row or a column next to the cell in focus (NTAB-06): Alt and
    /// the arrows, as decided for Desk Tables.
    fn add_line(&self, row: bool, after: bool) {
        if self.editor().selected_cells().is_none() {
            self.root.error_bell();
            return;
        }
        let name = if row { "Add Row" } else { "Add Column" };
        self.change_table(name, |table, cells| {
            let area = cells.area(table);
            let at = match (row, after) {
                (true, false) => area.row,
                (true, true) => area.row_end(),
                (false, false) => area.col,
                (false, true) => area.col_end(),
            };
            if row {
                table.insert_rows(at, 1)?;
            } else {
                table.insert_cols(at, 1)?;
            }
            // The cells move with what was in them: a line added before
            // them pushes them on.
            if !after {
                let shift = |(r, c): (u32, u32)| if row { (r + 1, c) } else { (r, c + 1) };
                cells.anchor = shift(cells.anchor);
                cells.focus = shift(cells.focus);
            }
            Ok::<(), TableError>(())
        });
    }

    /// Puts a new table on the sheet shown, under what is there, and
    /// selects its first cell (NTAB-05).
    fn insert_table(&self) {
        let stem = tr("Table");
        let Some(sheet) = self.sheet_id(self.current()) else {
            return;
        };
        let (rows, columns) = NEW_TABLE;
        let editor = self.editor();
        let made = editor.change_document("Insert Table", |edit| {
            edit.insert_table(sheet, &stem, rows, columns)
        });
        if let Some(table) = made {
            editor.select_cell(table, (0, 0));
            editor.show_in_sight(table, None);
        }
        editor.focus();
    }

    /// Sets which actions can run, and the states that follow the
    /// selection.
    fn update_actions(&self) {
        let editor = self.editor();
        let count = self.view.page_count();
        let current = self.current();
        let selection = editor.has_selected_objects();
        let cells = editor.selected_cells().is_some();
        let table = editor.table_selection();
        // A locked document takes no change, nor Undo and Redo (W027).
        let free = !editor.is_locked();
        for (name, enabled) in [
            ("undo", free && editor.can_undo()),
            ("redo", free && editor.can_redo()),
            ("add-sheet", free),
            ("duplicate-sheet", free),
            ("rename-sheet", free),
            ("move-sheet", free),
            ("delete-sheet", free && count > 1),
            ("previous-sheet", current > 0),
            ("next-sheet", current + 1 < count),
            ("insert-table", free),
            ("delete-item", free),
            ("move-item", free),
            ("table-add-row-above", free && cells),
            ("table-add-row-below", free && cells),
            ("table-add-column-before", free && cells),
            ("table-add-column-after", free && cells),
            ("show-table-name", free && table.is_some()),
            ("deselect-all", selection),
            ("zoom-to-selection", selection),
        ] {
            if let Some(action) = self
                .actions
                .lookup_action(name)
                .and_downcast::<gio::SimpleAction>()
            {
                action.set_enabled(enabled);
            }
        }
        desk_ui::set_state(
            &self.actions,
            "show-table-name",
            table
                .is_some_and(|(table, _)| table.options.show_name)
                .to_variant(),
        );
    }

    fn add_actions(self: &Rc<Self>) {
        let simple: [(&str, AreaAction); 16] = [
            ("undo", |this| this.editor().undo()),
            ("redo", |this| this.editor().redo()),
            ("add-sheet", |this| {
                let (sheet, table) = (tr("Sheet"), tr("Table"));
                let after = this.sheet_id(this.current());
                this.change("Add Sheet", |edit| {
                    edit.add_sheet(after, &sheet, &table).map(Some)
                });
            }),
            ("duplicate-sheet", |this| {
                let Some(sheet) = this.target_sheet() else {
                    return;
                };
                let copy = tr("(copy)");
                this.change("Duplicate Sheet", |edit| {
                    edit.duplicate_sheet(sheet, &copy).map(Some)
                });
            }),
            ("delete-sheet", |this| {
                let Some(sheet) = this.target_sheet() else {
                    return;
                };
                this.change("Delete Sheet", |edit| {
                    edit.delete_sheet(sheet).map(|()| None)
                });
            }),
            ("rename-sheet", |this| {
                if let Some(sheet) = this.target_sheet() {
                    this.ask_sheet_name(sheet);
                }
            }),
            ("delete-item", |this| {
                let Some(item) = this.target_item() else {
                    return;
                };
                this.change("Delete", |edit| edit.delete_objects(&[item]).map(|()| None));
            }),
            ("insert-table", |this| this.insert_table()),
            ("table-add-row-above", |this| this.add_line(true, false)),
            ("table-add-row-below", |this| this.add_line(true, true)),
            ("table-add-column-before", |this| {
                this.add_line(false, false)
            }),
            ("table-add-column-after", |this| this.add_line(false, true)),
            ("previous-sheet", |this| {
                let current = this.current();
                if current > 0 {
                    this.show_sheet(current - 1);
                }
            }),
            ("next-sheet", |this| this.show_sheet(this.current() + 1)),
            ("deselect-all", |this| this.editor().deselect_all()),
            ("show-in-inspector", |this| {
                let show = this.host.borrow().as_ref().map(|h| h.show_level.clone());
                if let Some(show) = show {
                    show(desk_ui::Level::Format);
                }
            }),
        ];
        for (name, f) in simple {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    f(&this);
                }
            });
            self.actions.add_action(&action);
        }

        // Moves a sheet up or down in the list (NTAB-03).
        let move_sheet = gio::SimpleAction::new("move-sheet", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        move_sheet.connect_activate(move |_, value| {
            let (Some(this), Some(way)) = (weak.upgrade(), value.and_then(|v| v.get::<String>()))
            else {
                return;
            };
            let Some(sheet) = this.target_sheet() else {
                return;
            };
            let Ok(index) = this.editor().document().sheet_index(sheet) else {
                return;
            };
            let to = if way == "up" {
                index.checked_sub(1)
            } else {
                Some(index + 1).filter(|&to| to < this.view.page_count())
            };
            let Some(to) = to else {
                this.root.error_bell();
                return;
            };
            // The sheet shown stays shown, wherever it went.
            this.change("Move Sheet", |edit| {
                edit.move_sheet(sheet, to).map(|()| None)
            });
        });
        self.actions.add_action(&move_sheet);

        // Moves a table or a chart in the list, or to another sheet,
        // without moving it on the sheet (NTAB-03).
        let move_item = gio::SimpleAction::new("move-item", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        move_item.connect_activate(move |_, value| {
            let (Some(this), Some(way)) = (weak.upgrade(), value.and_then(|v| v.get::<String>()))
            else {
                return;
            };
            let Some(item) = this.target_item() else {
                return;
            };
            let current = this.current();
            let listed = this.sheet(current).items;
            let Some(index) = listed.iter().position(|i| i.id == item) else {
                return;
            };
            let target = match way.as_str() {
                "up" => index.checked_sub(1).map(|to| (current, to)),
                "down" => Some((current, index + 1)),
                "previous-sheet" => current.checked_sub(1).map(|to| (to, 0)),
                _ => Some((current + 1, 0)),
            };
            let Some((sheet, to)) =
                target.and_then(|(sheet, to)| Some((this.sheet_id(sheet)?, to)))
            else {
                this.root.error_bell();
                return;
            };
            let here = this.sheet_id(current) == Some(sheet);
            this.change("Move", |edit| {
                if here {
                    edit.move_in_sheet(item, to)?;
                } else {
                    edit.move_to_sheet(item, sheet)?;
                }
                Ok(Some(sheet))
            });
            this.editor().select_objects(vec![item]);
        });
        self.actions.add_action(&move_item);

        // Show Table Name, over the table (NTAB-09).
        let show_name =
            gio::SimpleAction::new_stateful("show-table-name", None, &false.to_variant());
        let weak = Rc::downgrade(self);
        show_name.connect_change_state(move |_, value| {
            if let (Some(this), Some(on)) = (weak.upgrade(), value.and_then(|v| v.get::<bool>())) {
                this.set_name_shown(on);
            }
        });
        self.actions.add_action(&show_name);

        // The zoom (NINT-04).
        let zoom = gio::SimpleAction::new("zoom", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        zoom.connect_activate(move |_, value| {
            let (Some(this), Some(value)) = (weak.upgrade(), value.and_then(|v| v.get::<String>()))
            else {
                return;
            };
            let level = match value.as_str() {
                "in" => geometry::zoom_in(this.view.zoom()),
                "out" => geometry::zoom_out(this.view.zoom()),
                level => level.parse().unwrap_or(geometry::DEFAULT_ZOOM),
            };
            this.view.set_zoom(level);
        });
        self.actions.add_action(&zoom);
        // Zoom to Selection (B-027).
        let to_selection = gio::SimpleAction::new("zoom-to-selection", None);
        let weak = Rc::downgrade(self);
        to_selection.connect_activate(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            match this.view.selection_bounds() {
                Some((page, bounds)) => this.view.zoom_to_box(page, bounds),
                None => this.root.error_bell(),
            }
        });
        self.actions.add_action(&to_selection);

        // The formula bar, which View shows and hides (AC-5).
        let formula_bar = gio::SimpleAction::new_stateful("formula-bar", None, &true.to_variant());
        let weak = Rc::downgrade(self);
        formula_bar.connect_change_state(move |action, value| {
            let (Some(this), Some(on)) = (weak.upgrade(), value.and_then(|v| v.get::<bool>()))
            else {
                return;
            };
            action.set_state(&on.to_variant());
            this.formula_revealer.set_reveal_child(on);
        });
        self.actions.add_action(&formula_bar);
    }
}

/// The context menu of what is selected, as mockup tables/66 draws that
/// of cells (B-249): a table or a chart alone has the menu of the
/// sidebar, and the sheet with nothing selected that of its tab. Their
/// commands run on the selection and on the sheet shown.
fn context_menu(cells: bool, objects: bool) -> gio::Menu {
    if cells {
        desk_ui::cells_menu(&crate::PROFILE)
    } else if objects {
        menus::item_menu()
    } else {
        menus::sheet_menu()
    }
}

/// The style of the parts that only Desk Tables has: the instant
/// calculations at the bottom, as chips.
fn load_css() {
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_string(
        ".desk-calc-chip { padding: 2px 8px; border-radius: 99px; \
         background-color: color-mix(in srgb, var(--window-fg-color) 8%, transparent); }\n\
         .desk-formula-bar entry { font-family: monospace; }",
    );
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

/// A page of the sidebar with nothing in it yet.
fn empty_page(icon: &str, title: &str, description: &str) -> gtk::Widget {
    adw::StatusPage::builder()
        .icon_name(icon)
        .title(title)
        .description(description)
        .css_classes(["compact"])
        .build()
        .upcast()
}

/// The table styles of the document, as the Styles pane of Numbers listed
/// them (NTAB-30).
fn table_styles_page() -> gtk::ScrolledWindow {
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["navigation-sidebar"])
        .build();
    desk_ui::labelled(&list, &tr("Table Styles"));
    for style in TABLE_STYLES {
        let row = adw::ActionRow::builder()
            .title(tr(style))
            .sensitive(false)
            .build();
        list.append(&row);
    }
    gtk::ScrolledWindow::builder()
        .child(&list)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build()
}

impl AppArea for SheetsArea {
    fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }

    fn sidebar_pages(&self) -> Vec<SidebarPage> {
        self.pages
            .iter()
            .map(|(name, action, title, width, child)| SidebarPage {
                name,
                action,
                title: title.clone(),
                width: *width,
                child: child.clone(),
            })
            .collect()
    }

    fn levels(&self) -> Vec<(desk_ui::Level, gtk::Widget)> {
        self.inspector.levels()
    }

    fn menu(&self, menu: Menu) -> Option<gio::MenuModel> {
        let model = match menu {
            // The main menu of Numbers 15.4 has nothing of a sheet.
            Menu::Main => return None,
            Menu::View => menus::view_section(),
            Menu::Insert => menus::insert_section(),
            Menu::Search => Self::search_menu(),
        };
        Some(model.upcast())
    }

    fn actions(&self) -> Vec<gio::SimpleAction> {
        self.actions
            .list_actions()
            .iter()
            .filter_map(|name| self.actions.lookup_action(name).and_downcast())
            .collect()
    }

    fn connect(&self, host: Host) {
        *self.host.borrow_mut() = Some(host);
    }

    fn editor(&self) -> TextEditor {
        self.editor.borrow().clone()
    }

    fn duplicate(&self) -> Rc<dyn AppArea> {
        // A copy without a title (NDOC-11).
        Self::with_document(self.editor().document())
    }

    fn show_document(self: Rc<Self>, document: Document) {
        let editor = TextEditor::new(&self.view, document);
        *self.editor.borrow_mut() = editor;
        self.follow_editor();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b249_ac1_ac5_each_selection_opens_its_context_menu() {
        // The actions of a menu, its sections and its submenus, in order.
        fn actions(menu: &gio::MenuModel) -> Vec<String> {
            let mut out = Vec::new();
            for i in 0..menu.n_items() {
                if let Some(action) = menu
                    .item_attribute_value(i, "action", Some(glib::VariantTy::STRING))
                    .and_then(|v| v.get::<String>())
                {
                    out.push(action);
                }
                for link in ["section", "submenu"] {
                    if let Some(inner) = menu.item_link(i, link) {
                        out.extend(actions(&inner));
                    }
                }
            }
            out
        }
        assert_eq!(
            actions(context_menu(true, true).upcast_ref()),
            [
                "win.cut",
                "win.copy",
                "win.paste",
                "win.paste-formula-results",
                "win.table-clear-cells",
                "win.table-add-row-above",
                "win.table-add-row-below",
                "win.table-delete-row",
                "win.table-add-column-before",
                "win.table-add-column-after",
                "win.table-delete-column",
                "win.table-merge-cells",
                "win.table-fill-down",
                "win.table-fill-right",
                "win.table-sort-ascending",
                "win.table-sort-descending",
                "win.show-highlighting-rules",
                "win.insert-comment",
            ]
        );
        let item = actions(context_menu(false, true).upcast_ref());
        assert_eq!(item, actions(menus::item_menu().upcast_ref()));
        let sheet = actions(context_menu(false, false).upcast_ref());
        assert_eq!(sheet, actions(menus::sheet_menu().upcast_ref()));
    }

    #[test]
    fn ntab_05_the_new_table_is_the_first_of_the_template() {
        assert_eq!(NEW_TABLE, (10, 5));
        assert_eq!(TABLE_STYLES.len(), 10);
    }
}
