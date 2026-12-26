// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What an app brings to the shared window beside its document (B-165
//! AC-2, D-058): the formula bar and the bar of sheets over and under it,
//! the pages of the sidebar and the panes of the Inspector that go with it,
//! and its commands. The window has the document, its editor, the header
//! bar, the sidebar, the frame of the Inspector, the menus, the keys and
//! the tabs, and asks the area only for what it alone has (B-170).

use std::rc::Rc;

use gtk::gio;

use crate::editing::TextEditor;
use crate::inspector::Level;
use crate::view::DocumentView;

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

/// The menus an area adds entries to, or brings.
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
    /// The context menu with nothing selected, after Paste and Select All.
    Context,
}

/// The bars of an area, across the window under the header bar and at its
/// foot.
pub struct AreaBars {
    /// The one over the document and the Inspector.
    pub top: gtk::Widget,
    /// The one under them.
    pub bottom: gtk::Widget,
    /// What the lower one leaves out in a window narrower than 720 px (B-273).
    pub wide: gtk::Widget,
}

/// What an app with an area of its own gives the shared window.
pub trait AppArea {
    /// Its bars.
    fn bars(&self) -> AreaBars;

    /// The content of the tab under the header bar.
    fn widget(&self) -> gtk::Widget;

    /// The view in it, which shows the document of the window.
    fn view(&self) -> DocumentView;

    /// Puts the view, with the rulers of the window around it, in its
    /// place in the content.
    fn place_view(&self, view: &gtk::Widget);

    /// The pages of the navigation sidebar, in their order, with the pages
    /// of the comments and of the search results, which the window has.
    fn sidebar_pages(&self, comments: &gtk::Widget, search: &gtk::Widget) -> Vec<SidebarPage>;

    /// The pane of each level of the Inspector it brings.
    fn levels(&self) -> Vec<(Level, gtk::Widget)>;

    /// The entries it adds to a menu.
    fn menu(&self, menu: Menu) -> Option<gio::MenuModel>;

    /// Its commands, which the window adds to the actions of the tab in
    /// place of any of the same name. Called once.
    fn actions(&self) -> Vec<gio::SimpleAction>;

    /// Shows the document of `editor`, in place of the one shown, and
    /// follows it from here on.
    fn follow(self: Rc<Self>, editor: TextEditor);
}

/// Makes the area of a new tab.
pub type NewArea = fn() -> Rc<dyn AppArea>;
