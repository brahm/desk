// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The popover of the Shape button, as the Shapes of the Content Hub of
//! Pages 16.0 (W113, D-126): a search field, a row of categories, and one
//! list that scrolls, with a title for each. The Suggestions come first
//! and My Shapes last. The connection line, the pen and a drawing (W117)
//! are at the bottom.
//!
//! The list makes only the rows in sight, since the library is long.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use desk_model::PathSegment;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::editing::NewShape;
use crate::i18n::tr;
use crate::shape_library::{self, Category, Entry, Made, Saved};

/// The side of the picture of a shape, in pixels, and the shapes in a row.
const PICTURE: i32 = 28;
const COLUMNS: usize = 6;

/// A shape that the list shows.
#[derive(Clone)]
enum Tile {
    Library(&'static Entry),
    Mine(Saved),
}

impl Tile {
    fn name(&self) -> String {
        match self {
            Self::Library(entry) => entry.name(),
            Self::Mine(saved) => saved.name.clone(),
        }
    }

    fn made(&self) -> Option<Made> {
        match self {
            Self::Library(entry) => entry.made(),
            Self::Mine(saved) => saved.made(),
        }
    }

    /// The value of the action that inserts it.
    fn value(&self) -> String {
        match self {
            Self::Library(entry) => entry.id.to_owned(),
            Self::Mine(saved) => format!("mine:{:x}", saved.id),
        }
    }
}

/// A row of the list.
enum Row {
    /// The title of a category, or of the Suggestions.
    Title(Option<Category>),
    /// Shapes side by side, and their category.
    Tiles(Option<Category>, Vec<Tile>),
}

impl Row {
    fn category(&self) -> Option<Category> {
        match self {
            Self::Title(category) | Self::Tiles(category, _) => *category,
        }
    }
}

/// The shape library in the popover of the Shape button.
pub(crate) struct ShapePopover {
    popover: gtk::Popover,
    search: gtk::SearchEntry,
    /// The row of categories, and what scrolls it.
    side: gtk::ScrolledWindow,
    categories: Vec<(Category, gtk::ToggleButton)>,
    model: gio::ListStore,
    list: gtk::ListView,
    scrolled: gtk::ScrolledWindow,
    empty: adw::StatusPage,
    /// The buttons under the list.
    drawn: gtk::Box,
    /// The rows in sight, and those just out of it, by their place.
    rows: RefCell<BTreeMap<u32, gtk::Box>>,
    /// What was searched for when the list was made.
    query: RefCell<glib::GString>,
    /// The category to open on, in place of the start of the list.
    open_on: Cell<Option<Category>>,
    /// The category that was asked for last, which is the one marked at
    /// the end of the list, where its title may not reach the top.
    asked: Cell<Option<Category>>,
}

impl ShapePopover {
    pub(crate) fn new() -> Rc<Self> {
        let search = gtk::SearchEntry::builder()
            .placeholder_text(tr("Search Shapes"))
            .build();
        crate::formatting::labelled(&search, &tr("Search Shapes"));
        crate::formatting::escape_closes(&search);
        let buttons = gtk::Box::builder().spacing(3).build();
        let categories: Vec<_> = Category::ALL
            .into_iter()
            .map(|category| {
                let button = gtk::ToggleButton::builder()
                    .label(category.name())
                    .css_classes(["flat"])
                    .build();
                buttons.append(&button);
                (category, button)
            })
            .collect();
        for (_, button) in &categories[1..] {
            button.set_group(Some(&categories[0].1));
        }
        crate::formatting::labelled(&buttons, &tr("Categories"));
        let side = gtk::ScrolledWindow::builder()
            .child(&buttons)
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .build();
        let model = gio::ListStore::new::<glib::BoxedAnyObject>();
        let list = gtk::ListView::builder()
            .model(&gtk::NoSelection::new(Some(model.clone())))
            .css_classes(["desk-shapes"])
            .build();
        crate::formatting::labelled(&list, &tr("Shapes"));
        let scrolled = gtk::ScrolledWindow::builder()
            .child(&list)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build();
        let empty = adw::StatusPage::builder()
            .icon_name("system-search-symbolic")
            .title(tr("No Shapes Found"))
            .css_classes(["compact"])
            .vexpand(true)
            .visible(false)
            .build();
        let drawn = gtk::Box::builder().spacing(6).build();
        for (label, action) in [
            (tr("Connection L_ine"), "win.insert-curved-connection"),
            (tr("Pe_n"), "win.draw-with-pen"),
            (tr("Dra_wing"), "win.insert-drawing"),
        ] {
            let button = gtk::Button::builder()
                .label(label)
                .use_underline(true)
                .action_name(action)
                .css_classes(["flat"])
                .build();
            drawn.append(&button);
        }
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(9)
            .margin_top(9)
            .margin_bottom(9)
            .margin_start(9)
            .margin_end(9)
            .width_request(336)
            .height_request(440)
            .build();
        content.append(&search);
        content.append(&side);
        content.append(&scrolled);
        content.append(&empty);
        content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        content.append(&drawn);
        let popover = gtk::Popover::builder().child(&content).build();
        let this = Rc::new(Self {
            popover,
            search,
            side,
            categories,
            model,
            list,
            scrolled,
            empty,
            drawn,
            rows: RefCell::default(),
            query: RefCell::default(),
            open_on: Cell::new(None),
            asked: Cell::new(None),
        });
        this.connect();
        this
    }

    fn connect(self: &Rc<Self>) {
        let factory = gtk::SignalListItemFactory::new();
        let weak = Rc::downgrade(self);
        factory.connect_bind(move |_, item| {
            let (Some(this), Some(item)) = (weak.upgrade(), item.downcast_ref::<gtk::ListItem>())
            else {
                return;
            };
            let Some(row) = item.item().and_downcast::<glib::BoxedAnyObject>() else {
                return;
            };
            item.set_focusable(false);
            item.set_activatable(false);
            let child = this.row(&row.borrow());
            item.set_child(Some(&child));
            this.rows.borrow_mut().insert(item.position(), child);
        });
        let weak = Rc::downgrade(self);
        factory.connect_unbind(move |_, item| {
            let (Some(this), Some(item)) = (weak.upgrade(), item.downcast_ref::<gtk::ListItem>())
            else {
                return;
            };
            // A row of a list made again may already have its place.
            let child = item.child().and_downcast::<gtk::Box>();
            let mut rows = this.rows.borrow_mut();
            if rows.get(&item.position()) == child.as_ref() {
                rows.remove(&item.position());
            }
            drop(rows);
            item.set_child(None::<&gtk::Widget>);
        });
        self.list.set_factory(Some(&factory));
        for (category, button) in &self.categories {
            let (weak, category) = (Rc::downgrade(self), *category);
            button.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.search.set_text("");
                    this.fill();
                    this.go_to(category);
                }
            });
        }
        let weak = Rc::downgrade(self);
        self.search.connect_search_changed(move |_| {
            // It comes a moment after the text changed, when a category may
            // have made the list already.
            if let Some(this) = weak.upgrade()
                && *this.query.borrow() != this.search.text()
            {
                this.fill();
                this.asked.set(None);
                this.scroll_to(0);
                this.mark();
            }
        });
        let weak = Rc::downgrade(self);
        self.popover.connect_show(move |_| {
            let Some(this) = weak.upgrade() else { return };
            this.search.set_text("");
            this.fill();
            this.search.grab_focus();
            match this.open_on.take() {
                // The last of My Shapes may be gone.
                Some(category) if this.title_of(category).is_some() => this.go_to(category),
                _ => {
                    this.asked.set(None);
                    this.scroll_to(0);
                }
            }
        });
        let adjustment = self.scrolled.vadjustment();
        let weak = Rc::downgrade(self);
        adjustment.connect_value_changed(move |_| {
            if let Some(this) = weak.upgrade() {
                this.mark_soon();
            }
        });
        let weak = Rc::downgrade(self);
        adjustment.connect_changed(move |_| {
            if let Some(this) = weak.upgrade() {
                this.mark_soon();
            }
        });
        // The wheel over the categories takes them to the sides.
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        let side = self.side.downgrade();
        wheel.connect_scroll(move |_, _, dy| {
            if let Some(side) = side.upgrade() {
                let at = side.hadjustment();
                at.set_value(at.value() + dy * 40.0);
            }
            glib::Propagation::Stop
        });
        self.side.add_controller(wheel);
        self.connect_keys();
    }

    /// The arrow keys go from shape to shape, Tab leaves the list, and the
    /// Menu key opens the menu of a shape.
    fn connect_keys(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, state| {
            let (Some(this), true) = (
                weak.upgrade(),
                (state & gtk::accelerator_get_default_mod_mask())
                    .difference(gdk::ModifierType::SHIFT_MASK)
                    .is_empty(),
            ) else {
                return glib::Propagation::Proceed;
            };
            let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
            let rtl = this.list.direction() == gtk::TextDirection::Rtl;
            let (dx, dy) = match key {
                gdk::Key::Left => (if rtl { 1 } else { -1 }, 0),
                gdk::Key::Right => (if rtl { -1 } else { 1 }, 0),
                gdk::Key::Up => (0, -1),
                gdk::Key::Down => (0, 1),
                gdk::Key::Tab if !shift => {
                    this.drawn.child_focus(gtk::DirectionType::TabForward);
                    return glib::Propagation::Stop;
                }
                gdk::Key::Tab | gdk::Key::ISO_Left_Tab => {
                    this.focus_categories();
                    return glib::Propagation::Stop;
                }
                gdk::Key::Menu | gdk::Key::F10 if shift || key == gdk::Key::Menu => {
                    if let Some((row, column)) = this.focused()
                        && let Some(tile) = this.tile(row, column)
                        && let Some(button) = this.button_at(row, column)
                    {
                        open_menu(&button, &tile, None);
                    }
                    return glib::Propagation::Stop;
                }
                _ => return glib::Propagation::Proceed,
            };
            this.step(dx, dy);
            glib::Propagation::Stop
        });
        self.list.add_controller(keys);
        // Down leaves the search field for the first shape.
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            let Some(this) = weak.upgrade().filter(|_| key == gdk::Key::Down) else {
                return glib::Propagation::Proceed;
            };
            if let Some(row) = this.next_tiles(None, 1) {
                this.focus(row, 0);
            }
            glib::Propagation::Stop
        });
        self.search.add_controller(keys);
    }

    /// The popover, to give the Shape button.
    pub(crate) fn popover(&self) -> &gtk::Popover {
        &self.popover
    }

    /// Opens on My Shapes, as after one of them changed. A narrow
    /// window has no Shape button: it opens there the next time.
    pub(crate) fn open_on_mine(&self) {
        self.open_on.set(Some(Category::Mine));
        let button = self.popover.parent().and_downcast::<gtk::MenuButton>();
        if let Some(button) = button.filter(|b| b.is_mapped()) {
            button.popup();
        }
    }

    /// Makes the list again.
    fn fill(&self) {
        self.query.replace(self.search.text());
        let rows: Vec<glib::BoxedAnyObject> = rows_to_show(
            &self.search.text(),
            shape_library::suggestions(&shape_library::used_path()),
            shape_library::read_saved(&shape_library::saved_path()),
        )
        .into_iter()
        .map(glib::BoxedAnyObject::new)
        .collect();
        self.model.splice(0, self.model.n_items(), &rows);
        self.empty.set_visible(rows.is_empty());
        self.scrolled.set_visible(!rows.is_empty());
        // My Shapes is there only while a shape is saved.
        if self.search.text().trim().is_empty() {
            for (category, button) in &self.categories {
                button.set_visible(self.title_of(*category).is_some());
            }
        }
    }

    /// The row of the title of a category.
    fn title_of(&self, category: Category) -> Option<u32> {
        (0..self.model.n_items()).find(|&at| {
            self.with_row(
                at,
                |row| matches!(row, Row::Title(Some(title)) if *title == category),
            ) == Some(true)
        })
    }

    fn with_row<R>(&self, at: u32, read: impl FnOnce(&Row) -> R) -> Option<R> {
        let row = self.model.item(at).and_downcast::<glib::BoxedAnyObject>()?;
        Some(read(&row.borrow::<Row>()))
    }

    /// Takes the list to the title of a category, at the top.
    fn go_to(self: &Rc<Self>, category: Category) {
        self.asked.set(Some(category));
        if let Some(row) = self.title_of(category) {
            self.scroll_to(row);
        }
        self.mark_soon();
    }

    /// Scrolls a row to the top. A list brings a row in by the nearest
    /// side, so it comes from the end.
    fn scroll_to(&self, row: u32) {
        let count = self.model.n_items();
        if row < count {
            let flags = gtk::ListScrollFlags::NONE;
            self.list.scroll_to(count - 1, flags, None);
            self.list.scroll_to(row, flags, None);
        }
    }

    /// The category at the top of the list.
    fn top(&self) -> Option<Category> {
        let rows = self.rows.borrow();
        let (at, _) = rows.iter().find(|(_, child)| {
            child
                .compute_bounds(&self.scrolled)
                .is_some_and(|b| child.is_mapped() && b.y() + b.height() > 1.0)
        })?;
        self.with_row(*at, Row::category)?
    }

    fn mark_soon(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(this) = weak.upgrade() {
                this.mark();
            }
        });
    }

    /// Marks the category at the top of the list: Basic over the
    /// Suggestions, which have no button, and none while searching.
    fn mark(&self) {
        let searching = !self.search.text().trim().is_empty();
        let at = self.scrolled.vadjustment();
        let end = at.value() + at.page_size() >= at.upper() - 1.0;
        let marked = if searching {
            None
        } else {
            self.asked
                .get()
                .filter(|_| end)
                .or_else(|| self.top())
                .or(Some(Category::Basic))
        };
        for (category, button) in &self.categories {
            let on = marked == Some(*category);
            if button.is_active() != on {
                button.set_active(on);
            }
            if on {
                self.show_button(button);
            }
        }
    }

    /// Scrolls the row of categories to one of its buttons.
    fn show_button(&self, button: &gtk::ToggleButton) {
        let Some(bounds) = button.parent().and_then(|row| button.compute_bounds(&row)) else {
            return;
        };
        let (start, end) = (bounds.x(), bounds.x() + bounds.width());
        let at = self.side.hadjustment();
        at.clamp_page(f64::from(start) - 24.0, f64::from(end) + 24.0);
    }

    fn focus_categories(&self) {
        let active = self.categories.iter().find(|(_, b)| b.is_active());
        match active {
            Some((_, button)) => button.grab_focus(),
            None => self.search.grab_focus(),
        };
    }

    /// The row and the column of the shape that has the focus.
    fn focused(&self) -> Option<(u32, usize)> {
        let rows = self.rows.borrow();
        rows.iter().find_map(|(at, row)| {
            let column = buttons(row).position(|button| button.has_focus())?;
            Some((*at, column))
        })
    }

    fn button_at(&self, row: u32, column: usize) -> Option<gtk::Button> {
        buttons(self.rows.borrow().get(&row)?).nth(column)
    }

    fn tile(&self, row: u32, column: usize) -> Option<Tile> {
        self.with_row(row, |row| match row {
            Row::Tiles(_, tiles) => tiles.get(column).cloned(),
            Row::Title(_) => None,
        })?
    }

    /// The next row of shapes after a row, or before it.
    fn next_tiles(&self, from: Option<u32>, step: i32) -> Option<u32> {
        let mut at = from.map_or(Some(0), |from| from.checked_add_signed(step))?;
        loop {
            if self.with_row(at, |row| matches!(row, Row::Tiles(..)))? {
                return Some(at);
            }
            at = at.checked_add_signed(step)?;
        }
    }

    /// How many shapes a row has.
    fn width(&self, row: u32) -> usize {
        self.with_row(row, |row| match row {
            Row::Tiles(_, tiles) => tiles.len(),
            Row::Title(_) => 0,
        })
        .unwrap_or(0)
    }

    /// Moves the focus by a shape to a side, or by a row up or down.
    fn step(self: &Rc<Self>, dx: i32, dy: i32) {
        let Some((row, column)) = self.focused() else {
            // Reset has the focus: the shapes start under it.
            if let Some(row) = self.next_tiles(None, 1) {
                self.focus(row, 0);
            }
            return;
        };
        let beside = column.checked_add_signed(dx as isize);
        if dy == 0
            && let Some(column) = beside.filter(|c| *c < self.width(row))
        {
            self.focus(row, column);
            return;
        }
        let Some(next) = self.next_tiles(Some(row), dx + dy) else {
            // Up from the first row goes back to the categories.
            if dy < 0 {
                self.focus_categories();
            }
            return;
        };
        let last = self.width(next).saturating_sub(1);
        let column = match dx {
            0 => column.min(last),
            1 => 0,
            _ => last,
        };
        self.focus(next, column);
    }

    /// Brings a shape into sight and gives it the focus.
    fn focus(self: &Rc<Self>, row: u32, column: usize) {
        // The title over the first row of a category comes with it.
        let title = row.checked_sub(1).filter(|&at| self.width(at) == 0);
        if let Some(title) = title {
            self.list.scroll_to(title, gtk::ListScrollFlags::NONE, None);
        }
        self.list.scroll_to(row, gtk::ListScrollFlags::NONE, None);
        if let Some(button) = self.button_at(row, column) {
            button.grab_focus();
        }
    }

    /// What a row of the list shows.
    fn row(self: &Rc<Self>, row: &Row) -> gtk::Box {
        let line = gtk::Box::builder().build();
        match row {
            Row::Title(category) => {
                let title = category.map_or_else(|| tr("Suggestions"), Category::name);
                let label = crate::ready::heading(&title);
                label.set_hexpand(true);
                line.append(&label);
                line.set_height_request(34);
                if category.is_none() {
                    let reset = gtk::Button::builder()
                        .label(tr("Reset"))
                        .tooltip_text(tr("Reset Suggestions"))
                        .css_classes(["flat"])
                        .valign(gtk::Align::Center)
                        .build();
                    crate::formatting::labelled(&reset, &tr("Reset Suggestions"));
                    let weak = Rc::downgrade(self);
                    reset.connect_clicked(move |_| {
                        if let Some(this) = weak.upgrade() {
                            shape_library::reset_suggestions(&shape_library::used_path());
                            this.fill();
                            this.search.grab_focus();
                        }
                    });
                    line.append(&reset);
                }
            }
            Row::Tiles(_, tiles) => {
                line.set_homogeneous(true);
                for tile in tiles {
                    line.append(&self.button(tile));
                }
                // The last row keeps the width of the others.
                for _ in tiles.len()..COLUMNS {
                    line.append(&gtk::Label::new(None));
                }
            }
        }
        line
    }

    /// A button that inserts a shape, with its picture.
    fn button(&self, tile: &Tile) -> gtk::Button {
        let picture = gtk::DrawingArea::builder()
            .content_width(PICTURE)
            .content_height(PICTURE)
            .halign(gtk::Align::Center)
            .build();
        if let Some(made) = tile.made() {
            picture.set_draw_func(move |area, cairo, w, h| draw(area, cairo, &made, w, h));
        }
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(3)
            .margin_top(6)
            .margin_bottom(6)
            .build();
        content.append(&picture);
        let name = tile.name();
        // The shapes of the user show their names, as in Pages.
        if let Tile::Mine(_) = tile {
            content.append(
                &gtk::Label::builder()
                    .label(&name)
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .max_width_chars(1)
                    .hexpand(true)
                    .css_classes(["caption"])
                    .build(),
            );
        }
        let button = gtk::Button::builder()
            .child(&content)
            .tooltip_text(&name)
            .css_classes(["flat", "desk-fill"])
            .action_name("win.insert-library-shape")
            .action_target(&tile.value().to_variant())
            .build();
        button.update_property(&[gtk::accessible::Property::Label(&name)]);
        let click = gtk::GestureClick::builder().button(3).build();
        let press = gtk::GestureLongPress::builder().touch_only(true).build();
        let (weak, of) = (button.downgrade(), tile.clone());
        let open = Rc::new(move |x: f64, y: f64| {
            if let Some(button) = weak.upgrade() {
                open_menu(&button, &of, Some((x, y)));
            }
        });
        let menu = open.clone();
        click.connect_pressed(move |gesture, _, x, y| {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            menu(x, y);
        });
        press.connect_pressed(move |gesture, x, y| {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            open(x, y);
        });
        button.add_controller(click);
        button.add_controller(press);
        button
    }
}

/// The rows to show: the shapes that `query` finds, with no titles, or
/// every category under its title when it is empty.
fn rows_to_show(query: &str, suggested: Vec<&'static Entry>, saved: Vec<Saved>) -> Vec<Row> {
    let entries = shape_library::entries();
    let lines = |category: Option<Category>, tiles: Vec<Tile>| -> Vec<Row> {
        tiles
            .chunks(COLUMNS)
            .map(|tiles| Row::Tiles(category, tiles.to_vec()))
            .collect()
    };
    if !query.trim().is_empty() {
        let mut found: Vec<&Entry> = entries.iter().filter(|e| e.matches(query)).collect();
        // Those with the term in their name come first.
        found.sort_by_key(|e| !e.is_named(query));
        let saved = saved.into_iter().filter(|s| s.matches(query));
        let tiles = found.into_iter().map(Tile::Library);
        return lines(None, tiles.chain(saved.map(Tile::Mine)).collect());
    }
    let library = |tiles: Vec<&'static Entry>| tiles.into_iter().map(Tile::Library).collect();
    let mut sections = vec![(None, library(suggested))];
    for category in Category::ALL {
        let of = entries.iter().filter(|e| e.is_in(category)).collect();
        let mut tiles: Vec<Tile> = library(of);
        if category == Category::Mine {
            tiles.extend(saved.iter().cloned().map(Tile::Mine));
        }
        sections.push((Some(category), tiles));
    }
    sections.retain(|(_, tiles)| !tiles.is_empty());
    sections
        .into_iter()
        .flat_map(|(category, tiles)| {
            let mut rows = lines(category, tiles);
            rows.insert(0, Row::Title(category));
            rows
        })
        .collect()
}

/// The shapes of a row.
fn buttons(row: &gtk::Box) -> impl Iterator<Item = gtk::Button> {
    std::iter::successors(row.first_child(), |child| child.next_sibling())
        .filter_map(|child| child.downcast::<gtk::Button>().ok())
}

/// Opens the menu of a shape, at a point of its button.
fn open_menu(button: &gtk::Button, tile: &Tile, at: Option<(f64, f64)>) {
    let menu = gio::Menu::new();
    let item = |label: String, action: &str, value: &str| {
        menu.append(Some(&label), Some(&format!("win.{action}('{value}')")));
    };
    item(tr("_Insert"), "insert-library-shape", &tile.value());
    if let Tile::Mine(saved) = tile {
        let id = format!("{:x}", saved.id);
        item(tr("_Rename…"), "rename-my-shape", &id);
        item(tr("_Delete"), "delete-my-shape", &id);
    }
    let menu = gtk::PopoverMenu::from_model(Some(&menu));
    menu.set_parent(button);
    menu.set_has_arrow(false);
    if let Some((x, y)) = at {
        menu.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    }
    // The item chosen is done after the menu closes.
    menu.connect_closed(|menu| {
        let menu = menu.clone();
        glib::idle_add_local_once(move || menu.unparent());
    });
    menu.popup();
}

/// Draws a shape in its tile, as large as fits, in the color of the text.
fn draw(area: &gtk::DrawingArea, cairo: &gtk::cairo::Context, made: &Made, w: i32, h: i32) {
    let (shape, size) = match made {
        Made::New(new) => match new.shape() {
            Some(shape) => (shape, (100.0, 100.0)),
            None => return draw_line(area, cairo, *new, w, h),
        },
        Made::Shape(shape, size) | Made::Saved(shape, size) => (shape.clone(), *size),
    };
    let margin = 3.0;
    let (bw, bh) = (f64::from(w) - 2.0 * margin, f64::from(h) - 2.0 * margin);
    let scale = (bw / size.0).min(bh / size.1);
    let (sw, sh) = (size.0 * scale, size.1 * scale);
    let (ox, oy) = (margin + (bw - sw) / 2.0, margin + (bh - sh) / 2.0);
    set_color(area, cairo);
    // Made at its own size, as the corners of a rounded rectangle are.
    cairo.translate(ox, oy);
    cairo.scale(scale, scale);
    for segment in shape.outline(size.0, size.1) {
        match segment {
            PathSegment::Move(x, y) => cairo.move_to(x, y),
            PathSegment::Line(x, y) => cairo.line_to(x, y),
            PathSegment::Curve(ax, ay, bx, by, x, y) => cairo.curve_to(ax, ay, bx, by, x, y),
            PathSegment::Close => cairo.close_path(),
        }
    }
    cairo.set_fill_rule(gtk::cairo::FillRule::Winding);
    report(cairo.fill());
}

fn set_color(area: &gtk::DrawingArea, cairo: &gtk::cairo::Context) {
    let color = area.color();
    cairo.set_source_rgba(
        f64::from(color.red()),
        f64::from(color.green()),
        f64::from(color.blue()),
        f64::from(color.alpha()) * 0.8,
    );
}

fn report(drawn: Result<(), gtk::cairo::Error>) {
    if let Err(error) = drawn {
        glib::g_debug!("desk", "cannot draw a shape: {error}");
    }
}

/// Draws what has no outline: a text box, a line, one with an arrowhead
/// and a connection line.
fn draw_line(area: &gtk::DrawingArea, cairo: &gtk::cairo::Context, new: NewShape, w: i32, h: i32) {
    let (w, h) = (f64::from(w), f64::from(h));
    let (x0, y0, x1, y1) = (4.0, 4.0, w - 4.0, h - 4.0);
    set_color(area, cairo);
    cairo.set_line_width(2.0);
    match new {
        NewShape::TextBox => {
            cairo.rectangle(x0, y0 + 2.0, x1 - x0, y1 - y0 - 4.0);
            cairo.move_to(w / 2.0 - 4.0, y0 + 7.0);
            cairo.line_to(w / 2.0 + 4.0, y0 + 7.0);
            cairo.move_to(w / 2.0, y0 + 7.0);
            cairo.line_to(w / 2.0, y1 - 6.0);
        }
        NewShape::Connection(_) => {
            cairo.move_to(x0, y1);
            cairo.curve_to(w / 2.0, y1, w / 2.0, y0, x1, y0);
        }
        _ => {
            cairo.move_to(x0, y1);
            cairo.line_to(x1, y0);
            if let NewShape::ArrowLine { .. } = new {
                cairo.move_to(x1 - 8.0, y0);
                cairo.line_to(x1, y0);
                cairo.line_to(x1, y0 + 8.0);
            }
        }
    }
    report(cairo.stroke());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .flat_map(|row| match row {
                Row::Title(category) => {
                    vec![category.map_or_else(|| "Suggestions:".to_owned(), |c| c.name() + ":")]
                }
                Row::Tiles(_, tiles) => tiles.iter().map(Tile::name).collect(),
            })
            .collect()
    }

    fn mine() -> Saved {
        Saved {
            id: 7,
            name: "Broad arrow".to_owned(),
            path: "M 0 0 L 9 5 L 0 10 Z".to_owned(),
        }
    }

    #[test]
    fn w113_t160_s101_one_list_has_a_title_for_each_category() {
        let suggested = shape_library::entries().iter().take(12).collect();
        let rows = rows_to_show(" ", suggested, vec![mine()]);
        let titles: Vec<_> = names(&rows)
            .into_iter()
            .filter(|n| n.ends_with(':'))
            .collect();
        assert_eq!(titles[..3], ["Suggestions:", "Basic:", "Geometry:"]);
        assert_eq!(titles.last().unwrap(), "My Shapes:");
        assert_eq!(names(&rows).last().unwrap(), "Broad arrow");
        // Twelve suggestions are two rows, and the sixteen of Basic three.
        assert!(matches!(&rows[1], Row::Tiles(None, tiles) if tiles.len() == 6));
        assert!(matches!(&rows[3], Row::Title(Some(Category::Basic))));
        assert!(matches!(&rows[6], Row::Tiles(Some(Category::Basic), tiles) if tiles.len() == 4));
        assert!(matches!(&rows[7], Row::Title(Some(Category::Geometry))));
        // My Shapes is there only while a shape is saved.
        let rows = rows_to_show("", Vec::new(), Vec::new());
        assert_eq!(names(&rows)[0], "Basic:");
        assert!(!names(&rows).contains(&"My Shapes:".to_owned()));
    }

    #[test]
    fn w113_a_search_puts_the_names_first() {
        // Every category is searched, and there are no titles.
        let found = names(&rows_to_show("box", Vec::new(), vec![mine()]));
        assert_eq!(found[..3], ["Text Box", "Pointed Box", "Bento box"]);
        let place = |name: &str| found.iter().position(|n| n == name).unwrap();
        assert!(place("Ballot box with ballot") < place("Rectangle"));
        let found = names(&rows_to_show("circle", Vec::new(), vec![mine()]));
        let place = |name: &str| found.iter().position(|n| n == name).unwrap();
        assert!(place("Quarter Circle") < place("Oval"), "{found:?}");
        let found = names(&rows_to_show("arrow", Vec::new(), vec![mine()]));
        assert_eq!(found.last().unwrap(), "Broad arrow");
        assert!(rows_to_show("qqq", Vec::new(), vec![mine()]).is_empty());
    }

    #[test]
    fn w113_the_keys_go_from_shape_to_shape() {
        crate::with_gtk(|| {
            let popover = ShapePopover::new();
            let rows = rows_to_show(
                "",
                shape_library::entries().iter().take(8).collect(),
                vec![],
            );
            let rows: Vec<_> = rows.into_iter().map(glib::BoxedAnyObject::new).collect();
            popover.model.splice(0, 0, &rows);
            // Title, six, two, and then the title and the rows of Basic.
            assert_eq!(popover.next_tiles(None, 1), Some(1));
            assert_eq!(popover.next_tiles(Some(1), 1), Some(2));
            assert_eq!(popover.next_tiles(Some(2), 1), Some(4));
            assert_eq!(popover.next_tiles(Some(4), -1), Some(2));
            assert_eq!(popover.next_tiles(Some(1), -1), None);
            assert_eq!((popover.width(0), popover.width(2)), (0, 2));
            assert_eq!(popover.title_of(Category::Basic), Some(3));
            assert_eq!(popover.title_of(Category::Mine), None);
            let last = popover.model.n_items() - 1;
            assert_eq!(popover.next_tiles(Some(last), 1), None);
        });
    }
}
