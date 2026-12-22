// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The document area of Desk Tables in the shared window (B-165, NINT-02):
//! the formula bar, the canvas of the sheet with the zoom over it, and the
//! bar of the sheets, with the sheet switcher and the instant calculations
//! (NINT-04, NGNM-13). It brings to the window the pages of the sidebar,
//! with the tables and charts of the sheet shown (NINT-03, NGNM-12), the
//! panes of the levels Format, Data and Sheet of the Inspector (D-067),
//! and its commands; the window has the header bar, the sidebar, the frame
//! of the Inspector, the menus and the keys.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use desk_model::sheets::Outline;
use desk_model::{Document, Edit, Editor, ModelError, NodeId};
use gtk::{gio, glib};

use desk_ui::app_area::{AppArea, DocumentChange, Host, Menu, SidebarPage};
use desk_ui::geometry;
use desk_ui::i18n::{n_, tr};

use crate::bars::{BottomBar, FormulaBar};
use crate::canvas::{self, Canvas, Selection};
use crate::inspector::{Change, Inspector};
use crate::menus;
use crate::view::{self, ItemKind, Sheet, SheetItem};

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

/// The sheet shown and the selection, which Undo and Redo bring back
/// with the document (NDOC-08).
type Place = (usize, Selection);

/// The place of before each action that Undo takes back, and of before
/// each that Redo brings back, one for each action of the history of the
/// editor, in its order.
#[derive(Debug, Default)]
struct Places {
    undo: Vec<Place>,
    redo: Vec<Place>,
}

impl Places {
    /// An action entered the history from `was`; the editor keeps
    /// `depth` actions, forgetting the oldest past its limit.
    fn entered(&mut self, was: Place, depth: usize) {
        self.undo.push(was);
        let extra = self.undo.len().saturating_sub(depth);
        self.undo.drain(..extra);
        self.redo.clear();
    }

    /// The editor took an action back while `now` was shown; the place
    /// to show.
    fn undone(&mut self, now: Place) -> Place {
        self.redo.push(now);
        self.undo.pop().unwrap_or(now)
    }

    /// The editor brought an action back while `now` was shown; the
    /// place to show.
    fn redone(&mut self, now: Place) -> Place {
        self.undo.push(now);
        self.redo.pop().unwrap_or(now)
    }
}

/// What the menu of the sidebar was opened on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum MenuTarget {
    Sheet(usize),
    Item(usize),
}

/// A document of Desk Tables and what shows it.
pub(crate) struct SheetsArea {
    /// The bars and the canvas, under the header bar of the window.
    root: gtk::Box,
    /// The commands of the document, which the window answers as `win.`.
    actions: gio::SimpleActionGroup,
    /// What the window does for the area, once it holds it.
    host: RefCell<Option<Host>>,
    /// The pages of the sidebar: name, action, title, width and child.
    pages: Vec<(&'static str, &'static str, String, f64, gtk::Widget)>,
    /// The document, and the history of its actions (B-167).
    editor: RefCell<Editor>,
    /// The sheet shown.
    current: Cell<usize>,
    selection: Cell<Selection>,
    /// Where each action of the history was made.
    places: RefCell<Places>,
    /// Whether the document changed since it was made.
    modified: Cell<bool>,
    /// The sheets and the items of the sheet shown (NINT-03).
    sidebar: adw::Sidebar,
    items_section: adw::SidebarSection,
    menu_target: Cell<Option<MenuTarget>>,
    /// Whether the sidebar is being filled, when its selection changes
    /// without anyone choosing.
    filling: Cell<bool>,
    canvas: Rc<Canvas>,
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
        let canvas = Canvas::new();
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
        let canvas_overlay = gtk::Overlay::builder()
            .child(canvas.widget())
            .vexpand(true)
            .build();
        canvas_overlay.add_overlay(&bottom.zoom_pill);
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        root.append(&formula_revealer);
        root.append(&canvas_overlay);
        root.append(&bottom.bar);

        let context_menu = gtk::PopoverMenu::builder()
            .has_arrow(false)
            .halign(gtk::Align::Start)
            .build();
        context_menu.set_parent(canvas.area());
        let child = context_menu.clone();
        canvas.area().connect_destroy(move |_| child.unparent());

        let this = Rc::new(Self {
            root,
            actions: gio::SimpleActionGroup::new(),
            host: RefCell::new(None),
            pages,
            editor: RefCell::new(Editor::new(document)),
            current: Cell::new(0),
            selection: Cell::new(Selection::None),
            places: RefCell::new(Places::default()),
            modified: Cell::new(false),
            sidebar,
            items_section,
            menu_target: Cell::new(None),
            filling: Cell::new(false),
            canvas,
            formula,
            formula_revealer,
            bottom,
            inspector,
            context_menu,
        });
        *inspector_slot.borrow_mut() = Some(Rc::downgrade(&this));
        this.add_actions();
        this.connect_sidebar();
        this.connect_canvas();
        this.refresh();
        this.select_first_cell();
        this
    }

    /// Gives the focus to the first table of the first sheet, in its
    /// first cell, ready to type in, as Numbers does with a new document.
    fn select_first_cell(&self) {
        if !self.sheet(0).items.is_empty() {
            self.select(Selection::Cells {
                item: 0,
                anchor: (0, 0),
                focus: (0, 0),
            });
        }
    }

    /// The sheet at `index` of the document, as the view shows it; an
    /// empty one past the last.
    fn sheet(&self, index: usize) -> Sheet {
        let editor = self.editor.borrow();
        let document = editor.document();
        document
            .sheets()
            .and_then(|sheets| sheets.get(index))
            .map(|s| Sheet::of(document, s.id))
            .unwrap_or_default()
    }

    /// How many sheets the document has.
    fn sheet_count(&self) -> usize {
        let editor = self.editor.borrow();
        editor.document().sheets().map_or(0, |s| s.len())
    }

    /// Shows the document, the sheet and the selection everywhere.
    fn refresh(&self) {
        let count = self.sheet_count();
        let current = self.current.get().min(count.saturating_sub(1));
        self.current.set(current);
        let sheet = self.sheet(current);
        let selection = self.selection.get();
        let item = selection.item().and_then(|i| sheet.items.get(i));
        self.canvas.show(&sheet, selection);
        self.fill_sidebar(current, &sheet);
        self.inspector
            .show(view::counts(self.editor.borrow().document()), &sheet, item);
        self.bottom.show_count(selection.cells());
        // The cell in focus, or the table, in the formula bar.
        let reference = match (selection, item) {
            (Selection::Cells { .. }, Some(_)) => selection
                .range()
                .map(|(first, last)| canvas::range_name(first, last))
                .unwrap_or_default(),
            (_, Some(item)) => item.name.clone(),
            _ => String::new(),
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
    fn fill_sidebar(&self, current: usize, sheet: &Sheet) {
        self.filling.set(true);
        let names: Vec<String> = self
            .editor
            .borrow()
            .document()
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
            self.selection
                .get()
                .item()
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
            let item = index as usize;
            this.select(Selection::Item(item));
            this.canvas.scroll_to(item);
            this.canvas.focus();
        });
        // The switcher of the sheets shows the sheet chosen (NGNM-13).
        let weak = Rc::downgrade(self);
        self.bottom.sheets.connect_active_name_notify(move |group| {
            let Some(this) = weak.upgrade() else { return };
            if this.filling.get() {
                return;
            }
            if let Some(index) = group.active_name().and_then(|n| n.parse::<usize>().ok())
                && index != this.current.get()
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
            this.menu_target.set(Some(MenuTarget::Sheet(index)));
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
                position(&this.items_section).map(|i| MenuTarget::Item(i as usize))
            });
            this.menu_target.set(target);
        });
    }

    fn connect_canvas(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.canvas.connect_selected(move |selection| {
            if let Some(this) = weak.upgrade() {
                this.selection.set(selection);
                this.refresh();
            }
        });
        let weak = Rc::downgrade(self);
        self.canvas.connect_context_menu(move |x, y| {
            if let Some(this) = weak.upgrade() {
                let menu = context_menu(this.selection.get());
                this.context_menu.set_menu_model(Some(&menu));
                this.context_menu
                    .set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
                this.context_menu.popup();
            }
        });
    }

    /// Shows the sheet at `index`, with nothing selected on it.
    fn show_sheet(&self, index: usize) {
        if index >= self.sheet_count() {
            return;
        }
        self.current.set(index);
        self.selection.set(Selection::None);
        self.menu_target.set(None);
        self.refresh();
    }

    fn select(&self, selection: Selection) {
        self.selection.set(selection);
        self.refresh();
    }

    /// The sheet that a command of the sidebar's menu is for: the one it
    /// was opened on, or the one shown.
    fn target_sheet(&self) -> usize {
        match self.menu_target.take() {
            Some(MenuTarget::Sheet(index)) => index,
            _ => self.current.get(),
        }
    }

    /// The item that a command is for: the one the sidebar's menu was
    /// opened on, or the one selected.
    fn target_item(&self) -> Option<usize> {
        match self.menu_target.take() {
            Some(MenuTarget::Item(index)) => Some(index),
            _ => self.selection.get().item(),
        }
    }

    /// The identifier of the sheet at `index`.
    fn sheet_id(&self, index: usize) -> Option<NodeId> {
        let editor = self.editor.borrow();
        editor.document().sheets()?.get(index).map(|s| s.id)
    }

    /// The identifier of the item selected on the sheet shown; none, with
    /// the error bell, when nothing is.
    fn selected_item(&self) -> Option<NodeId> {
        let item = self.item_id(self.current.get(), self.selection.get().item());
        if item.is_none() {
            self.root.error_bell();
        }
        item
    }

    /// The identifier of the item at `index` of the sheet at `sheet`.
    fn item_id(&self, sheet: usize, index: Option<usize>) -> Option<NodeId> {
        self.sheet(sheet).items.get(index?).map(|i| i.id)
    }

    /// Changes the document as one action that undo takes back (NDOC-08,
    /// B-167). The change returns the sheet to show and the selection, or
    /// why it could not be made, which leaves the document as it was and
    /// enters no history.
    fn change(
        &self,
        name: &str,
        f: impl FnOnce(&mut Edit, usize, Selection) -> Result<(usize, Selection), ModelError>,
    ) -> bool {
        let was = (self.current.get(), self.selection.get());
        let result = {
            let mut editor = self.editor.borrow_mut();
            let recorded = editor.recorded();
            editor
                .edit(name, |edit| f(edit, was.0, was.1))
                .map(|place| (place, editor.recorded() > recorded, editor.undo_depth()))
        };
        match result {
            Ok(((current, selection), entered, depth)) => {
                self.current.set(current);
                self.selection.set(selection);
                // A change that changes nothing, as a name given again, is
                // not a step of the history.
                if entered {
                    self.places.borrow_mut().entered(was, depth);
                    self.edited();
                }
                self.refresh();
                true
            }
            Err(_) => {
                self.root.error_bell();
                false
            }
        }
    }

    fn undo(&self) {
        if !matches!(self.editor.borrow_mut().undo(), Ok(true)) {
            return;
        }
        let now = (self.current.get(), self.selection.get());
        let place = self.places.borrow_mut().undone(now);
        self.restore(place);
    }

    fn redo(&self) {
        if !matches!(self.editor.borrow_mut().redo(), Ok(true)) {
            return;
        }
        let now = (self.current.get(), self.selection.get());
        let place = self.places.borrow_mut().redone(now);
        self.restore(place);
    }

    /// Shows a sheet and a selection that undo or redo brings back.
    fn restore(&self, (current, selection): Place) {
        self.current.set(current);
        self.selection.set(selection);
        self.edited();
        self.refresh();
    }

    /// The document has changes that are not saved, and the window is to
    /// save them.
    fn edited(&self) {
        self.modified.set(true);
        let edited = self.host.borrow().as_ref().map(|host| host.edited.clone());
        if let Some(edited) = edited {
            edited();
        }
    }

    /// Applies what the Inspector asks.
    fn inspector_changed(&self, change: Change) {
        match change {
            Change::SheetName(name) => {
                let index = self.current.get();
                self.rename_sheet(index, &name);
            }
            Change::ItemName(name) => {
                let Some(item) = self.selected_item() else {
                    return;
                };
                self.change(&tr("Rename Table"), |edit, current, selection| {
                    edit.rename_table(item, &name)?;
                    Ok((current, selection))
                });
            }
            Change::NameShown(shown) => self.set_name_shown(shown),
            Change::Grid(grid) => {
                let Some(item) = self.selected_item() else {
                    return;
                };
                self.change(&tr("Change Table"), |edit, current, selection| {
                    let grid = edit.set_table_outline(item, grid)?;
                    Ok((current, clamped(selection, &grid)))
                });
            }
        }
    }

    fn rename_sheet(&self, index: usize, name: &str) {
        let Some(sheet) = self.sheet_id(index) else {
            return;
        };
        self.change(&tr("Rename Sheet"), |edit, current, selection| {
            edit.rename_sheet(sheet, name)?;
            Ok((current, selection))
        });
    }

    fn set_name_shown(&self, shown: bool) {
        let Some(item) = self.selected_item() else {
            return;
        };
        self.change(&tr("Show Table Name"), |edit, current, selection| {
            edit.show_table_name(item, shown)?;
            Ok((current, selection))
        });
    }

    /// Asks for a new name of a sheet, in a dialog (NTAB-04).
    fn ask_sheet_name(self: &Rc<Self>, index: usize) {
        if index >= self.sheet_count() {
            return;
        }
        let name = self.sheet(index).name;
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
                this.rename_sheet(index, &field.text());
            }
        });
        entry.grab_focus();
    }

    /// Adds a row or a column next to the cell in focus (NTAB-06): Alt and
    /// the arrows, as decided for Desk Tables.
    fn add_line(&self, row: bool, after: bool) {
        let name = match (row, after) {
            (true, false) => tr("Add Row Above"),
            (true, true) => tr("Add Row Below"),
            (false, false) => tr("Add Column Before"),
            (false, true) => tr("Add Column After"),
        };
        let Selection::Cells {
            item,
            anchor,
            focus,
        } = self.selection.get()
        else {
            self.root.error_bell();
            return;
        };
        let Some(id) = self.item_id(self.current.get(), Some(item)) else {
            return;
        };
        self.change(&name, |edit, current, selection| {
            let line = if row { focus.0 } else { focus.1 };
            edit.add_table_line(id, row, line + u32::from(after))?;
            let shift = |(r, c): (u32, u32)| if row { (r + 1, c) } else { (r, c + 1) };
            // The cells move with what was in them: a line added before the
            // cell in focus pushes it on.
            let selection = if after {
                selection
            } else {
                Selection::Cells {
                    item,
                    anchor: shift(anchor),
                    focus: shift(focus),
                }
            };
            Ok((current, selection))
        });
    }

    /// Puts a new table on the sheet shown, under what is there, and
    /// selects its first cell (NTAB-05).
    fn insert_table(&self) {
        let stem = tr("Table");
        let Some(sheet) = self.sheet_id(self.current.get()) else {
            return;
        };
        self.change(&tr("Insert Table"), |edit, current, _| {
            let (rows, columns) = NEW_TABLE;
            let id = edit.insert_table(sheet, &stem, rows, columns)?;
            let item = edit
                .document()
                .sheet_objects(sheet)
                .iter()
                .position(|o| o.id == id)
                .unwrap_or(0);
            Ok((
                current,
                Selection::Cells {
                    item,
                    anchor: (0, 0),
                    focus: (0, 0),
                },
            ))
        });
        if let Some(item) = self.selection.get().item() {
            self.canvas.scroll_to(item);
        }
        self.canvas.focus();
    }

    /// Sets which actions can run, and the states that follow the
    /// selection.
    fn update_actions(&self) {
        let count = self.sheet_count();
        let current = self.current.get();
        let selection = self.selection.get();
        let sheet = self.sheet(current);
        let item = selection.item().and_then(|i| sheet.items.get(i));
        let cells = matches!(selection, Selection::Cells { .. });
        let table = item.is_some_and(SheetItem::is_table);
        // A locked document takes no change, nor Undo and Redo (W027).
        let free = !self.is_locked();
        for (name, enabled) in [
            ("undo", free && self.editor.borrow().undo_name().is_some()),
            ("redo", free && self.editor.borrow().redo_name().is_some()),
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
            ("show-table-name", free && table),
            ("deselect-all", selection != Selection::None),
            ("zoom-to-selection", selection != Selection::None),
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
            item.is_some_and(|i| i.name_shown).to_variant(),
        );
    }

    fn add_actions(self: &Rc<Self>) {
        let simple: [(&str, AreaAction); 16] = [
            ("undo", |this| this.undo()),
            ("redo", |this| this.redo()),
            ("add-sheet", |this| {
                let (sheet, table) = (tr("Sheet"), tr("Table"));
                let after = this.sheet_id(this.current.get());
                this.change(&tr("Add Sheet"), |edit, _, _| {
                    let id = edit.add_sheet(after, &sheet, &table)?;
                    Ok((edit.document().sheet_index(id)?, Selection::None))
                });
            }),
            ("duplicate-sheet", |this| {
                let Some(sheet) = this.sheet_id(this.target_sheet()) else {
                    return;
                };
                let copy = tr("(copy)");
                this.change(&tr("Duplicate Sheet"), |edit, _, _| {
                    let id = edit.duplicate_sheet(sheet, &copy)?;
                    Ok((edit.document().sheet_index(id)?, Selection::None))
                });
            }),
            ("delete-sheet", |this| {
                let index = this.target_sheet();
                let Some(sheet) = this.sheet_id(index) else {
                    return;
                };
                this.change(&tr("Delete Sheet"), |edit, current, selection| {
                    edit.delete_sheet(sheet)?;
                    let left = edit.document().sheets().map_or(1, |s| s.len());
                    if index == current {
                        Ok((index.min(left - 1), Selection::None))
                    } else {
                        Ok((current - usize::from(index < current), selection))
                    }
                });
            }),
            ("rename-sheet", |this| {
                let index = this.target_sheet();
                this.ask_sheet_name(index);
            }),
            ("delete-item", |this| {
                let Some(item) = this.item_id(this.current.get(), this.target_item()) else {
                    return;
                };
                this.change(&tr("Delete"), |edit, current, _| {
                    edit.delete_objects(&[item])?;
                    Ok((current, Selection::None))
                });
            }),
            ("insert-table", |this| this.insert_table()),
            ("table-add-row-above", |this| this.add_line(true, false)),
            ("table-add-row-below", |this| this.add_line(true, true)),
            ("table-add-column-before", |this| {
                this.add_line(false, false)
            }),
            ("table-add-column-after", |this| this.add_line(false, true)),
            ("previous-sheet", |this| {
                let current = this.current.get();
                if current > 0 {
                    this.show_sheet(current - 1);
                }
            }),
            ("next-sheet", |this| this.show_sheet(this.current.get() + 1)),
            ("deselect-all", |this| this.select(Selection::None)),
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
            let index = this.target_sheet();
            let to = if way == "up" {
                index.checked_sub(1)
            } else {
                Some(index + 1)
            };
            let Some(to) = to else {
                this.root.error_bell();
                return;
            };
            let Some(sheet) = this.sheet_id(index) else {
                return;
            };
            if to >= this.sheet_count() {
                this.root.error_bell();
                return;
            }
            this.change(&tr("Move Sheet"), |edit, current, selection| {
                edit.move_sheet(sheet, to)?;
                // The sheet shown stays shown, wherever it went.
                let current = if current == index {
                    to
                } else if current == to {
                    index
                } else {
                    current
                };
                Ok((current, selection))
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
            let Some(index) = this.target_item() else {
                return;
            };
            let current = this.current.get();
            let Some(item) = this.item_id(current, Some(index)) else {
                return;
            };
            let target = match way.as_str() {
                "up" => index.checked_sub(1).map(|to| (current, to)),
                "down" => Some((current, index + 1)),
                "previous-sheet" => current.checked_sub(1).map(|to| (to, 0)),
                _ => Some((current + 1, 0)),
            };
            let Some((sheet, to)) = target else {
                this.root.error_bell();
                return;
            };
            let Some(sheet_id) = this.sheet_id(sheet) else {
                this.root.error_bell();
                return;
            };
            this.change(&tr("Move"), |edit, _, _| {
                if sheet == current {
                    edit.move_in_sheet(item, to)?;
                } else {
                    edit.move_to_sheet(item, sheet_id)?;
                }
                let listed = edit.document().sheet_objects(sheet_id);
                let at = listed.iter().position(|o| o.id == item).unwrap_or(0);
                Ok((sheet, Selection::Item(at)))
            });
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
                "in" => geometry::zoom_in(this.canvas.zoom()),
                "out" => geometry::zoom_out(this.canvas.zoom()),
                level => level.parse().unwrap_or(geometry::DEFAULT_ZOOM),
            };
            this.canvas.set_zoom(level);
            desk_ui::show_zoom(&this.bottom.zoom, level);
        });
        self.actions.add_action(&zoom);
        // Zoom to Selection (B-027).
        let to_selection = gio::SimpleAction::new("zoom-to-selection", None);
        let weak = Rc::downgrade(self);
        to_selection.connect_activate(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            match this.canvas.zoom_to_selection() {
                Some(zoom) => desk_ui::show_zoom(&this.bottom.zoom, zoom),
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
fn context_menu(selection: Selection) -> gio::Menu {
    match selection {
        Selection::Cells { .. } => desk_ui::cells_menu(&crate::PROFILE),
        Selection::Item(_) => menus::item_menu(),
        Selection::None => menus::sheet_menu(),
    }
}

/// A selection of cells that stays inside a grid that shrank.
fn clamped(selection: Selection, grid: &Outline) -> Selection {
    let clamp = |(row, column): (u32, u32)| (row.min(grid.rows - 1), column.min(grid.columns - 1));
    match selection {
        Selection::Cells {
            item,
            anchor,
            focus,
        } => Selection::Cells {
            item,
            anchor: clamp(anchor),
            focus: clamp(focus),
        },
        other => other,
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

    fn is_modified(&self) -> bool {
        self.modified.get()
    }

    fn duplicate(&self) -> Rc<dyn AppArea> {
        // A copy without a title (NDOC-11).
        Self::with_document(self.editor.borrow().snapshot())
    }

    fn document(&self) -> Document {
        self.editor.borrow().snapshot()
    }

    fn show_document(&self, document: Document) {
        *self.editor.borrow_mut() = Editor::new(document);
        *self.places.borrow_mut() = Places::default();
        self.current.set(0);
        self.selection.set(Selection::None);
        self.modified.set(false);
        self.refresh();
        self.select_first_cell();
    }

    fn mark_saved(&self) {
        self.modified.set(false);
        self.refresh();
    }

    fn mark_changed(&self) {
        self.edited();
        self.refresh();
    }

    fn edit(&self, name: &str, change: DocumentChange) {
        self.change(name, |edit, current, selection| {
            change(edit)?;
            Ok((current, selection))
        });
    }

    fn is_locked(&self) -> bool {
        self.editor.borrow().document().is_locked()
    }

    fn set_locked(&self, locked: bool) {
        self.editor.borrow_mut().set_locked(locked);
        self.mark_changed();
    }

    fn focus(&self) {
        self.canvas.focus();
    }

    fn history(&self) -> (Option<String>, Option<String>) {
        let editor = self.editor.borrow();
        (
            editor.undo_name().map(str::to_owned),
            editor.redo_name().map(str::to_owned),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ntab_06_the_selection_stays_in_a_table_that_shrinks() {
        let selection = Selection::Cells {
            item: 0,
            anchor: (9, 4),
            focus: (2, 2),
        };
        let grid = Outline {
            rows: 5,
            columns: 3,
            header_rows: 1,
            header_columns: 1,
            footer_rows: 0,
        };
        assert_eq!(
            clamped(selection, &grid),
            Selection::Cells {
                item: 0,
                anchor: (4, 2),
                focus: (2, 2)
            }
        );
    }

    #[test]
    fn b167_ac14_undo_shows_the_place_of_its_own_action_past_the_limit() {
        // Each rename is made with the sheet of its number shown; Undo
        // must bring back that sheet, also once the editor forgot the
        // oldest actions.
        let mut editor = Editor::new(Document::new_spreadsheet("Sheet", "Table"));
        let sheet = editor.document().sheets().unwrap()[0].id;
        let mut places = Places::default();
        let steps = desk_model::MAX_UNDO + 5;
        for step in 0..steps {
            editor
                .edit("Rename Sheet", |edit| {
                    edit.rename_sheet(sheet, &format!("Sheet {step}"))
                })
                .unwrap();
            places.entered((step, Selection::None), editor.undo_depth());
        }
        // No more places than the actions the editor keeps.
        assert_eq!(places.undo.len(), editor.undo_depth());
        let mut now = (steps, Selection::None);
        let mut undone = 0;
        while editor.undo().unwrap() {
            undone += 1;
            now = places.undone(now);
            assert_eq!(now, (steps - undone, Selection::None));
        }
        assert_eq!(undone, desk_model::MAX_UNDO);
        assert!(editor.redo().unwrap());
        assert_eq!(places.redone(now), (now.0 + 1, Selection::None));
    }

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
        let cells = Selection::Cells {
            item: 0,
            anchor: (0, 0),
            focus: (0, 0),
        };
        assert_eq!(
            actions(context_menu(cells).upcast_ref()),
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
        let item = actions(context_menu(Selection::Item(0)).upcast_ref());
        assert_eq!(item, actions(menus::item_menu().upcast_ref()));
        let sheet = actions(context_menu(Selection::None).upcast_ref());
        assert_eq!(sheet, actions(menus::sheet_menu().upcast_ref()));
    }

    #[test]
    fn ntab_05_the_new_table_is_the_first_of_the_template() {
        assert_eq!(NEW_TABLE, (10, 5));
        assert_eq!(TABLE_STYLES.len(), 10);
    }
}
