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
use desk_model::table::CellRef;
use desk_model::{Document, Edit, ModelError, NodeId, ObjectKind};
use gtk::{gio, glib};

use desk_ui::app_area::{AppArea, AreaBars, Menu, SidebarPage};
use desk_ui::i18n::{n_, tr};
use desk_ui::{DocumentView, TableStylesPage, TextEditor};

use crate::PROFILE;
use crate::bars::{BottomBar, FormulaBar, ReferencesBar};
use crate::inspector::Inspector;
use crate::menus;
use crate::view::{self, ItemKind, Sheet};

/// The width of the sidebar while it shows the search results.
const SEARCH_WIDTH: f64 = 260.0;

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
        desk_ui::SIDEBAR_WIDTH,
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
    /// The sheet, between the bars.
    root: gtk::Box,
    /// The commands of the document, which the window answers as `win.`.
    actions: gio::SimpleActionGroup,
    /// The pages of the sidebar: name, action, title, width and child.
    pages: Vec<(&'static str, &'static str, String, f64, Option<gtk::Widget>)>,
    /// The page of the table styles (NINT-12).
    styles: TableStylesPage,
    /// The sheets, of which it shows one.
    view: DocumentView,
    /// The view of the sheet, under the zoom that floats over it.
    sheet_overlay: gtk::Overlay,
    /// The document, its selection and its history, once the window has
    /// one (B-167, B-170).
    editor: RefCell<Option<TextEditor>>,
    /// The sheets and the items of the sheet shown (NINT-03).
    sidebar: adw::Sidebar,
    items_section: adw::SidebarSection,
    menu_target: Cell<Option<MenuTarget>>,
    /// Whether the sidebar is being filled, when its selection changes
    /// without anyone choosing.
    filling: Cell<bool>,
    formula: Rc<FormulaBar>,
    formula_revealer: gtk::Revealer,
    bottom: BottomBar,
    /// The cells of a chart being chosen (C5-chart-references).
    references: ReferencesBar,
    inspector: Rc<Inspector>,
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
            menus::field_menu(),
        ] {
            all.append_section(None, &section);
        }
        all
    }

    /// An area for a new tab, with no document yet.
    pub(crate) fn in_tab() -> Rc<dyn AppArea> {
        static STYLE: std::sync::Once = std::sync::Once::new();
        STYLE.call_once(load_css);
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
        let slot: Rc<RefCell<Option<std::rc::Weak<Self>>>> = Rc::new(RefCell::new(None));
        let area = slot.clone();
        let styles = TableStylesPage::new(move || {
            let this = area.borrow().as_ref().and_then(std::rc::Weak::upgrade);
            this.and_then(|this| this.editor())
        });
        let pages = NAV_PAGES
            .into_iter()
            .map(|(name, action, title, width)| {
                let child: gtk::Widget = match name {
                    "sheets" => sidebar.clone().upcast(),
                    "table-styles" => styles.widget().clone(),
                    // The window has them.
                    "comments" | "search" => return (name, action, tr(title), width, None),
                    _ => empty_page(
                        "desk-function-symbolic",
                        &tr("No Formulas"),
                        &tr("The formulas of the document show here, with their results."),
                    ),
                };
                (name, action, tr(title), width, Some(child))
            })
            .collect();

        let inspector = {
            let slot = slot.clone();
            Inspector::new(move |name| {
                let this = slot.borrow().as_ref().and_then(std::rc::Weak::upgrade);
                if let Some(this) = this
                    && let Some(sheet) = this.sheet_id(this.current())
                {
                    this.rename_sheet(sheet, name);
                }
            })
        };
        // The zoom floats over the sheet (NINT-04).
        let sheet_overlay = gtk::Overlay::builder().vexpand(true).build();
        sheet_overlay.add_overlay(&bottom.zoom_pill);
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        root.append(&sheet_overlay);
        let references = ReferencesBar::new();
        root.append(&references.widget);

        let this = Rc::new(Self {
            root,
            actions: gio::SimpleActionGroup::new(),
            pages,
            styles,
            editor: RefCell::new(None),
            view,
            sheet_overlay,
            sidebar,
            items_section,
            menu_target: Cell::new(None),
            filling: Cell::new(false),
            formula,
            formula_revealer,
            bottom,
            references,
            inspector,
        });
        *slot.borrow_mut() = Some(Rc::downgrade(&this));
        this.add_actions();
        this.connect_sidebar();
        this.connect_view();
        this
    }

    /// The editor of the document shown; none in a new tab.
    fn editor(&self) -> Option<TextEditor> {
        self.editor.borrow().clone()
    }

    /// The sheet at `index` of the document, as the view shows it; an
    /// empty one past the last.
    fn sheet(&self, index: usize) -> Sheet {
        let Some(editor) = self.editor() else {
            return Sheet::default();
        };
        let document = editor.document();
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

    /// The object selected, when it is alone, or the table of the cell whose
    /// text is edited.
    fn selected(&self) -> Option<NodeId> {
        let editor = self.editor()?;
        if let Some(cells) = editor.shown_cells() {
            return Some(cells.id);
        }
        match editor.selected_objects()[..] {
            [id] => Some(id),
            _ => None,
        }
    }

    /// Shows the document, the sheet and the selection everywhere.
    fn refresh(&self) {
        let Some(editor) = self.editor() else { return };
        let document = editor.document();
        let current = self.current();
        let sheet = self.sheet(current);
        let selected = self.selected();
        let item = sheet.items.iter().find(|i| Some(i.id) == selected);
        let cells = editor.shown_cells().zip(editor.table_areas(true));
        // A screen reader hears the sheet, and what is selected on it.
        self.view
            .area()
            .update_property(&[gtk::accessible::Property::Label(&sheet.name)]);
        self.fill_sidebar(&document, current, &sheet, selected);
        self.styles.show(&editor);
        let table = item.is_some_and(crate::view::SheetItem::is_table);
        self.inspector.show(view::counts(&document), &sheet, table);
        self.bottom.results.show(&editor);
        self.references.show(&editor);
        // The cells, or the table, in the formula bar.
        let reference = match (&cells, item) {
            (Some((cells, (table, _))), _) => cells.name(table),
            (None, Some(item)) => item.name.clone(),
            (None, None) => String::new(),
        };
        self.formula.show(&reference, &editor);
        self.update_actions();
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
        let dots: Vec<usize> = (self.editor())
            .map(|editor| editor.sheets_of_references())
            .unwrap_or_default()
            .iter()
            .filter_map(|id| document.sheets()?.iter().position(|sheet| sheet.id == *id))
            .collect();
        self.bottom.show_sheets(&names, current, &dots);
        self.items_section.remove_all();
        self.items_section
            .set_title(Some(&tr("In “{sheet}”").replace("{sheet}", &sheet.name)));
        for item in &sheet.items {
            let icon = match item.kind {
                ItemKind::Table => "desk-table-symbolic",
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
            let Some(editor) = this.editor() else { return };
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

    /// Follows the sheet shown and the zoom.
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
    }

    /// Shows the sheet at `index`, with nothing selected on it. While a formula
    /// or a rule waits for a cell, which may be there, its own stays selected.
    fn show_sheet(&self, index: usize) {
        self.menu_target.set(None);
        if let Some(editor) = self.editor()
            && !(editor.formula_open() || editor.waits_for_cell())
        {
            editor.select_objects(Vec::new());
        }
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
        let document = self.editor()?.document();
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
        let Some(editor) = self.editor() else { return };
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

    fn rename_sheet(&self, sheet: NodeId, name: &str) {
        self.change("Rename Sheet", |edit| {
            edit.rename_sheet(sheet, name).map(|()| None)
        });
    }

    /// Asks for a new name of a sheet, in a dialog (NTAB-04).
    fn ask_sheet_name(self: &Rc<Self>, sheet: NodeId) {
        let Some(editor) = self.editor() else { return };
        let Ok(name) = editor.document().sheet(sheet).map(|s| s.name.clone()) else {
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

    /// The table that Go to Cell is for: the selected one, or the first of the
    /// sheet.
    fn table_in_sight(&self) -> Option<NodeId> {
        let tables = self.sheet(self.current()).items;
        let mut tables = tables
            .iter()
            .filter(|item| item.is_table())
            .map(|item| item.id);
        let selected = self.selected();
        let first = tables.clone().next();
        tables.find(|id| Some(*id) == selected).or(first)
    }

    /// Asks for the name of a cell, in a dialog, and goes to it.
    fn ask_cell(self: &Rc<Self>) {
        let dialog = adw::AlertDialog::new(Some(&tr("Go to Cell")), None);
        let entry = gtk::Entry::builder()
            .placeholder_text("B2")
            .activates_default(true)
            .build();
        desk_ui::labelled(&entry, &tr("Cell"));
        dialog.set_extra_child(Some(&entry));
        dialog.add_response("cancel", &tr("_Cancel"));
        dialog.add_response("go", &tr("_Go"));
        dialog.set_response_appearance("go", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("go"));
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        let field = entry.clone();
        dialog.choose(Some(&self.root), gio::Cancellable::NONE, move |response| {
            if let (Some(this), "go") = (weak.upgrade(), response.as_str())
                && !this.go_to_cell(&field.text())
            {
                this.root.error_bell();
            }
        });
        entry.grab_focus();
    }

    /// Selects the cell with a name, as "B2". Whether the table has one.
    fn go_to_cell(&self, name: &str) -> bool {
        let Some((editor, id)) = self.editor().zip(self.table_in_sight()) else {
            return false;
        };
        let document = editor.document();
        let Some(ObjectKind::Table(table)) = document.objects().get(id).map(|o| &o.kind) else {
            return false;
        };
        let cell = CellRef::parse(&name.trim().to_uppercase())
            .filter(|cell| cell.row < table.rows() && cell.col < table.cols());
        if let Some(cell) = cell {
            editor.select_cell(id, (cell.row, cell.col));
            editor.show_in_sight(id, Some((cell.row, cell.col)));
            editor.focus();
        }
        cell.is_some()
    }

    /// The menu of the cell in focus in the formula bar: Go to Cell, and the
    /// tables of the sheet.
    fn places_menu(&self) -> gio::Menu {
        let menu = gio::Menu::new();
        let cell = gio::Menu::new();
        cell.append_item(&PROFILE.item("win.go-to-cell"));
        menu.append_section(None, &cell);
        let tables = gio::Menu::new();
        let items = self.sheet(self.current()).items;
        for table in items.iter().filter(|item| item.is_table()) {
            let item = gio::MenuItem::new(Some(&table.name.replace('_', "__")), None);
            let target = table.id.get().to_string().to_variant();
            item.set_action_and_target_value(Some("win.go-to-table"), Some(&target));
            tables.append_item(&item);
        }
        menu.append_section(Some(&tr("Tables")), &tables);
        menu
    }

    /// Sets which actions can run, and the states that follow the
    /// selection.
    fn update_actions(&self) {
        let Some(editor) = self.editor() else { return };
        let count = self.view.page_count();
        let current = self.current();
        // A locked document takes no change, nor Undo and Redo (W027).
        let free = !editor.is_locked();
        for (name, enabled) in [
            ("add-sheet", free),
            ("duplicate-sheet", free),
            ("rename-sheet", free),
            ("move-sheet", free),
            ("delete-sheet", free && count > 1),
            ("previous-sheet", current > 0),
            ("next-sheet", current + 1 < count),
            ("delete-item", free),
            ("move-item", free),
            ("go-to-cell", self.table_in_sight().is_some()),
        ] {
            if let Some(action) = self
                .actions
                .lookup_action(name)
                .and_downcast::<gio::SimpleAction>()
            {
                action.set_enabled(enabled);
            }
        }
    }

    fn add_actions(self: &Rc<Self>) {
        let simple: [(&str, AreaAction); 8] = [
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
            ("previous-sheet", |this| {
                let current = this.current();
                if current > 0 {
                    this.show_sheet(current - 1);
                }
            }),
            ("next-sheet", |this| this.show_sheet(this.current() + 1)),
            ("go-to-cell", |this| this.ask_cell()),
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
            let (Some(editor), Some(sheet)) = (this.editor(), this.target_sheet()) else {
                return;
            };
            let Ok(index) = editor.document().sheet_index(sheet) else {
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
            if let Some(editor) = this.editor() {
                editor.select_objects(vec![item]);
            }
        });
        self.actions.add_action(&move_item);

        let go_to_table = gio::SimpleAction::new("go-to-table", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        go_to_table.connect_activate(move |_, value| {
            let id = value.and_then(|v| NodeId::new(v.str()?.parse().ok()?));
            if let Some((id, editor)) = id.zip(weak.upgrade().and_then(|this| this.editor())) {
                editor.select_objects(vec![id]);
                editor.show_in_sight(id, None);
                editor.focus();
            }
        });
        self.actions.add_action(&go_to_table);
        let weak = Rc::downgrade(self);
        self.formula.reference.set_create_popup_func(move |button| {
            if let Some(this) = weak.upgrade() {
                button.set_menu_model(Some(&this.places_menu()));
            }
        });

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
         .desk-formula-bar entry { font-family: monospace; }\n\
         .desk-formula-source { padding: 0 8px; border-radius: 99px; \
         background-color: color-mix(in srgb, var(--success-color) 25%, transparent); }",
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

impl AppArea for SheetsArea {
    fn bars(&self) -> AreaBars {
        AreaBars {
            top: self.formula_revealer.clone().upcast(),
            bottom: self.bottom.bar.clone().upcast(),
            wide: self.bottom.results.widget.clone().upcast(),
        }
    }

    fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }

    fn view(&self) -> DocumentView {
        self.view.clone()
    }

    fn place_view(&self, view: &gtk::Widget) {
        self.sheet_overlay.set_child(Some(view));
    }

    fn sidebar_pages(&self, comments: &gtk::Widget, search: &gtk::Widget) -> Vec<SidebarPage> {
        let of_window = |name: &str| if name == "search" { search } else { comments };
        self.pages
            .iter()
            .map(|(name, action, title, width, child)| SidebarPage {
                name,
                action,
                title: title.clone(),
                width: *width,
                child: child.as_ref().unwrap_or(of_window(name)).clone(),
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
            // Its commands run on the selection and on the sheet shown.
            Menu::Context => {
                self.menu_target.set(None);
                menus::sheet_menu()
            }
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

    /// Shows the first table of the first sheet with its first cell
    /// selected, ready to type in, as Numbers does with a new document.
    fn follow(self: Rc<Self>, editor: TextEditor) {
        *self.editor.borrow_mut() = Some(editor.clone());
        let weak = Rc::downgrade(&self);
        editor.connect_changed(move || {
            if let Some(this) = weak.upgrade() {
                this.refresh();
            }
        });
        let weak = Rc::downgrade(&self);
        editor.connect_selection_changed(move || {
            if let Some(this) = weak.upgrade() {
                this.refresh();
            }
        });
        let weak = Rc::downgrade(&self);
        editor.connect_formula_changed(move || {
            if let Some(this) = weak.upgrade() {
                this.refresh();
            }
        });
        let weak = Rc::downgrade(&self);
        self.formula.follow(&editor, move || {
            if let Some(this) = weak.upgrade() {
                this.refresh();
            }
        });
        match self.sheet(0).items.first() {
            Some(item) if item.is_table() => editor.select_cell(item.id, (0, 0)),
            _ => self.refresh(),
        }
        editor.focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b249_ac1_the_cells_have_the_menu_of_the_mockup() {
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
            actions(desk_ui::cells_menu(&crate::PROFILE).upcast_ref()),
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
                "win.table-fill-right",
                "win.table-fill-left",
                "win.table-fill-down",
                "win.table-fill-up",
                "win.table-fill-from-above",
                "win.table-fill-from-before",
                "win.table-autofill",
                "win.table-sort-ascending",
                "win.table-sort-descending",
                "win.show-highlighting-rules",
                "win.insert-comment",
            ]
        );
    }
}
