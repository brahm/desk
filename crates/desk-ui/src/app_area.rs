// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The document area that an app brings to the shared window (B-165
//! AC-2, D-058): the canvas of a sheet with its formula bar and its bar of
//! sheets, the pages of the sidebar and the panes of the Inspector that go
//! with it, and its commands. The window keeps the header bar, the
//! sidebar, the frame of the Inspector, the menus, the keys and the tabs,
//! and asks the area only for what it alone has.

use std::rc::Rc;

use gtk::gio;

use crate::inspector::Level;

/// A page of the navigation sidebar that an area brings.
pub struct SidebarPage {
    /// The name of the page.
    pub name: &'static str,
    /// The stateful action that shows it, as `win.` names it.
    pub action: &'static str,
    /// Its title in the content switcher.
    pub title: String,
    /// The width of the sidebar while it shows.
    pub width: f64,
    /// What it shows.
    pub child: gtk::Widget,
}

/// The menus an area adds entries to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    /// The main menu, after the commands of the document.
    Main,
    /// The View menu.
    View,
    /// Insert.
    Insert,
    /// What Search Commands lists besides the menus of the window: the
    /// context menus of what the area shows.
    Search,
}

/// What the window does for an area.
#[derive(Clone)]
pub struct Host {
    /// Shows the Inspector at a level.
    pub show_level: Rc<dyn Fn(Level)>,
    /// Says that the document, or what can be done to it, changed.
    pub changed: Rc<dyn Fn()>,
}

/// What an app that draws its own documents gives the shared window.
pub trait AppArea {
    /// The content of the tab under the header bar.
    fn widget(&self) -> gtk::Widget;

    /// The pages of the navigation sidebar, in their order.
    fn sidebar_pages(&self) -> Vec<SidebarPage>;

    /// The pane of each level of the Inspector it brings.
    fn levels(&self) -> Vec<(Level, gtk::Widget)>;

    /// The entries it adds to a menu.
    fn menu(&self, menu: Menu) -> Option<gio::MenuModel>;

    /// Its commands, which the window adds to the actions of the tab in
    /// place of any of the same name. Called once.
    fn actions(&self) -> Vec<gio::SimpleAction>;

    /// Takes what the window does for it, once the tab is built.
    fn connect(&self, host: Host);

    /// Whether the document has changes since it was made or saved.
    fn is_modified(&self) -> bool;

    /// A copy of the document, without a file (Duplicate).
    fn duplicate(&self) -> Rc<dyn AppArea>;

    /// Gives the keyboard to the document.
    fn focus(&self);

    /// The names of the changes that Undo takes back and Redo brings
    /// back, which Search Commands shows (D-093).
    fn history(&self) -> (Option<String>, Option<String>);
}

/// Makes the area of a new document.
pub type NewArea = fn() -> Rc<dyn AppArea>;
