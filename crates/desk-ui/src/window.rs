// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A document window: the header bar, the document area, and the zoom
//! and the count over the document (window M+). It saves the document, asks
//! to save it before it closes, and shows it full screen.
//!
//! The window has the skeleton of interface B (docs/interface): the
//! navigation sidebar as high as the window at the start, with the page
//! thumbnails (GNM-12), and the Inspector as a utility pane at the end.
//! Below 720 px, as in half of the smallest screen Desk supports, the
//! sidebar covers the pages instead of pushing them (GNM-01).

use crate::commands;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use adw::prelude::*;
use desk_model::{CaseChange, Document, Field};
use gtk::{gdk, gio, glib};

use crate::app_area::{AppArea, SidebarPage};
use crate::chart_commands;
use crate::chart_data::ChartDataPanel;
use crate::editing::{BarMenu, BreakKind, FieldKind, LetterMark, LetterStep, Match, TextEditor};
use crate::find::{self, FindWindow, Search, SearchSidebar};
use crate::fonts::FontsSlot;
use crate::formatting::{self, EditorOf, Inspector};
use crate::functions_pane::FunctionsPane;
use crate::geometry;
use crate::i18n::{n_, tr};
use crate::nav_sidebar::{self, NavSidebar};
use crate::preferences;
use crate::ruler::{self, Ruler};
use crate::spelling::MistakeKind;
use crate::styles_drawer::StylesDrawer;
use crate::tabs::{Frame, FramePage};
use crate::view::DocumentView;
use crate::writing_tools::{self, Lookup};
use crate::{OpenError, Opener, Profile, Protection};

#[cfg(test)]
mod access_keys;
mod charts;
pub(crate) mod command_search;
mod format_actions;
mod header;
pub use header::{append_author_colors, formula_menu, guides_menu, line_menu};
mod insert_actions;
pub(crate) use header::{author_color_name, clear_recent_action, markup_menu, tab_menu};
mod objects;
mod rename;
mod slides;
mod tables;
mod versions;
mod view_actions;

pub(crate) use objects::arrange_menu;

/// How far from the top of the screen the pointer brings the header bar
/// back in full screen, in pixels.
const REVEAL_EDGE: f64 = 4.0;

/// The width of the Inspector, in pixels, as in the mockups of interface B.
const INSPECTOR_WIDTH: f64 = 332.0;
/// The width of the sidebar while it shows the styles, as the Styles
/// drawer had (INT-18).
const STYLES_WIDTH: f64 = 220.0;
/// The width of the sidebar while it shows the search results (TXT-13).
const SEARCH_WIDTH: f64 = 260.0;
/// The width of the sidebar while it shows Spelling and Grammar.
const SPELLING_WIDTH: f64 = 232.0;
/// The widths below which the window changes, in pixels (GNM-01): the
/// navigation sidebar covers the pages, and the Inspector covers them
/// too. Desk asks for a screen of 1280 × 720 at least, and a window can
/// take half of one.
const OVERLAY_SIDEBAR: f64 = 720.0;
const OVERLAY_INSPECTOR: f64 = 520.0;
/// The width below which the header bar has room for neither Find nor the
/// Add button of the profile, down to 360 px (D-070). The buttons of Desk
/// Slides beside Minimize, Maximize and Close need 494 px (D-267).
const HEADER_TINY: f64 = 495.0;

/// An action of a window on a file that its target names.
type PathAction = fn(&Rc<DocumentWindow>, PathBuf);

/// What an action of the window does.
type WindowAction = fn(&Rc<DocumentWindow>);
/// What an action of the menus does to the editor of a window.
type EditorAction = fn(&TextEditor);

/// A window and the document it shows, if any.
pub struct DocumentWindow {
    /// The window that holds the tab of the document.
    frame: RefCell<Rc<Frame>>,
    /// The controllers and handlers it put on that window, which move
    /// with the tab.
    on_window: crate::tabs::WindowBindings,
    /// The tab of the document: everything the document shows, with its
    /// own breakpoints, since the window has the tabs of other documents.
    root: adw::BreakpointBin,
    tab: std::cell::OnceCell<adw::TabPage>,
    /// The actions of the document (`win.`), which the window answers
    /// while its tab is in sight (see tabs.rs).
    actions: gio::SimpleActionGroup,
    /// The profile of the app: what it is, and how it opens and saves.
    profile: &'static Profile,
    title: adw::WindowTitle,
    toolbar_view: adw::ToolbarView,
    header: adw::HeaderBar,
    stack: gtk::Stack,
    view: DocumentView,
    /// Zoom, the position and the count (GNM-13).
    controls: crate::document_controls::Controls,
    /// The counts of the document as it last changed, which a change of
    /// the selection does not count again.
    counted: Cell<Option<desk_model::Statistics>>,
    /// Says that the document has warnings, with a button to see them.
    warnings_banner: adw::Banner,
    /// The file of the document; none for an untitled one.
    path: RefCell<Option<PathBuf>>,
    /// The name of the document, which is its file's unless untitled.
    name: RefCell<String>,
    warnings: RefCell<Vec<crate::Warning>>,
    editor: Rc<RefCell<Option<TextEditor>>>,
    inspector: Rc<Inspector>,
    /// The functions, which take the place of the Inspector while a formula is
    /// edited (T104).
    functions: Rc<FunctionsPane>,
    /// The data of the selected chart, under the document (C5-chart-data).
    chart_data: Rc<ChartDataPanel>,
    /// The Inspector or the functions.
    side: gtk::Stack,
    /// The styles, a page of the navigation sidebar (INT-18).
    drawer: Rc<StylesDrawer>,
    /// The Fonts window (INT-15), made when first shown.
    fonts: FontsSlot,
    split: adw::OverlaySplitView,
    /// The search of the window (TXT-12, TXT-13).
    search: Rc<Search>,
    /// The Find & Replace window, made when first shown.
    find: Rc<FindWindow>,
    /// The search results, a page of the navigation sidebar (TXT-13).
    search_sidebar: Rc<SearchSidebar>,
    thumbnails: Rc<crate::thumbnails::Thumbnails>,
    /// The table of contents in the sidebar of Desk Writer (W011).
    contents: Rc<crate::contents_page::ContentsPage>,
    /// The comments in the sidebar of Desk Writer (W149).
    comments: Rc<crate::comments_page::CommentsPage>,
    /// The bubble of a comment at its text, the popover it is in, and the
    /// comment and the text it points at (W149).
    bubble: Rc<crate::comments_page::CommentsPage>,
    bubble_popover: gtk::Popover,
    /// The bar of comments and changes of Desk Writer (REV-02).
    review_bar: crate::review_bar::ReviewBar,
    /// The bar of the tools of a drawing, while one is drawn (W117).
    drawing_bar: Rc<crate::drawing_bar::DrawingBar>,
    /// The bar under the shapes whose points are edited (W114).
    object_bar: crate::object_bar::ObjectBar,
    /// The bubble of the tracked change selected (REV-04).
    change_bubble: crate::change_bubble::ChangeBubbleView,
    bubble_at: Cell<Option<(Option<desk_model::NodeId>, crate::text_nav::SpanRect)>>,
    outline: Rc<crate::outline_view::OutlineView>,
    /// The navigation sidebar, with the page thumbnails (GNM-12).
    nav: Rc<NavSidebar>,
    nav_split: adw::OverlaySplitView,
    /// Whether the navigation sidebar showed before full screen hid it.
    nav_before_fullscreen: Cell<bool>,
    /// The Spelling and Grammar page of the sidebar.
    spelling: Rc<crate::spelling_page::SpellingPage>,
    /// Media in the header bar, whose popover holds the Media Browser
    /// (INT-14).
    media_button: gtk::MenuButton,
    /// Table, whose popover shows the table styles (PXV-14).
    table_button: gtk::MenuButton,
    /// Chart, whose popover shows the chart styles (W080).
    chart_button: gtk::MenuButton,
    /// The shape library in the popover of Shape (W113).
    shape_library: Rc<crate::shape_popover::ShapePopover>,
    /// The Media Browser, made when first shown (INT-14).
    media_browser: std::cell::OnceCell<Rc<crate::media_browser::MediaBrowser>>,
    ruler: Ruler,
    vertical_ruler: Ruler,
    /// The corner where the rulers meet.
    ruler_corner: gtk::Box,
    /// The recovery draft of the document, once one is written.
    draft: RefCell<Option<crate::recovery::Draft>>,
    /// Of a recovered document, the title it shows and the name it had:
    /// while it keeps that title, the draft keeps the name it had, so that
    /// a second recovery does not add to it; once renamed or saved, the
    /// new name (second and third reviews of RV batch 5).
    draft_name: RefCell<Option<(String, String)>>,
    /// What Desk Slides adds to the window; none in Desk Writer.
    slides: Option<Rc<slides::Slides>>,
    /// Whether the document changed since the last draft.
    draft_due: Cell<bool>,
    /// The notices over the pages, such as what Screen View hides.
    toasts: adw::ToastOverlay,
    /// How the pages showed before Screen View: the zoom, how it
    /// followed the window, and whether the thumbnails showed (PXV-01).
    before_screen: Cell<Option<(f64, Option<geometry::Fit>, bool)>>,
    /// The save that waits for a pause in the editing (DOC-11).
    autosave_source: RefCell<Option<glib::SourceId>>,
    /// The writes of the file, made on another thread when the document
    /// saves itself (B-058).
    writes: Writes,
    /// Whether the file as it was opened is kept as a version yet.
    opened_kept: Cell<bool>,
    /// Whether the file is not saved over, as the copy of it as opened
    /// could not be kept or it is read-only: changes then wait for Save,
    /// which asks where.
    in_place_refused: Cell<bool>,
    /// Whether the file holds content Desk did not read and the owner of
    /// the document has not said yet to save over it: until then it is
    /// not saved over on its own, and Save asks first (D-031).
    lossy_pending: Cell<bool>,
    /// Whether another program changed the file since Desk read or wrote
    /// it: until the owner says so, it is not saved over (D-108).
    changed_outside: Cell<bool>,
    /// The file the owner said to save over although Desk did not read
    /// all of it: opened again, as after Revert or a version restored, it
    /// saves itself without asking again (D-031).
    save_over: RefCell<Option<PathBuf>>,
    /// The password to open the document, with its hint, when it has one
    /// (W026, DOC-08).
    protection: RefCell<Option<Protection>>,
    /// Whether the window asks for the password of a document it opens,
    /// and so is not empty for another (W026).
    asking: Cell<bool>,
    /// The template chooser of the empty window (INT-01, W018), in an app
    /// that opens documents.
    gallery: Option<Rc<crate::templates::Gallery>>,
    /// The banner that says the document is locked, with Unlock (W027).
    lock_banner: adw::Banner,
    /// The bar of Edit Page Templates, with Done (B-078).
    templates_banner: adw::Banner,
    /// Add Page of the header bar of Desk Writer: a button, or a menu in a
    /// page layout document (GNM-12).
    add_page: Option<gtk::Stack>,
    /// What the app has around its document, such as the bars of a sheet
    /// (B-165 AC-2).
    area: Option<Rc<dyn AppArea>>,
    /// The actions that the documents of the app have nothing for.
    missing: HashSet<String>,
    /// The actions the area brings, which the window leaves to it once
    /// the area shows.
    area_actions: RefCell<Vec<String>>,
    /// Whether each action that the window turned on or off should be
    /// on, before the rule of its command (B-168 AC-10).
    wanted: RefCell<std::collections::HashMap<String, bool>>,
    /// The commands on styles that have nothing to do for what is selected.
    idle: RefCell<std::collections::HashSet<&'static str>>,
    /// What is selected and what the document has, which the rules of the
    /// commands read; none without a document of pages.
    command_state: Cell<Option<commands::State>>,
    /// The page in sight when the commands were last turned on and off.
    page_seen: Cell<Option<usize>>,
    /// The context menu of the document area, whose menu follows what
    /// is selected when it opens (B-168 AC-12).
    context_popover: RefCell<Option<gtk::PopoverMenu>>,
    /// The rules of the commands of the app, by action.
    rules: std::collections::HashMap<String, commands::When>,
    /// The pages of the navigation sidebar, and the actions that show
    /// them.
    nav_pages: Vec<(&'static str, &'static str)>,
}

/// The menus of the header bar of a window of `profile`, with what its
/// area adds, for the check of their access keys (GNM-09, B-165 AC-10):
/// the main menu with View, and Insert as each width of the window shows
/// it. Each comes with the label of the field Go to Page.
pub fn window_menus(
    profile: &'static Profile,
    area: &dyn Fn(crate::app_area::Menu) -> Option<gio::MenuModel>,
) -> Vec<(String, gio::MenuModel, String)> {
    use crate::app_area::Menu;
    let steps = gio::Menu::new();
    crate::document_controls::fill_steps(&steps, false, crate::editing::Navigate::Page);
    let navigation = crate::document_controls::navigation_menu(false, &steps);
    let (view, _) = header::menus(profile, &navigation, false, false, area);
    let main = header::with_section(
        header::main_menu(profile, profile.files.map(|o| o.filters), &view),
        area(Menu::Main),
    );
    let go_to = tr("_Go to Page");
    let mut out = vec![("main menu".to_owned(), main.upcast(), go_to.clone())];
    for (objects, tiny) in [(false, false), (true, false), (true, true)] {
        let (_, insert) = header::menus(profile, &navigation, objects, tiny, area);
        out.push(("Insert".to_owned(), insert.upcast(), go_to.clone()));
    }
    out
}

/// Reads a document, with a password when one is given (W026).
type Attempt<T> = Rc<dyn Fn(Option<&str>) -> Result<T, OpenError>>;

/// What runs once a document opened in a window.
type Then = Box<dyn FnOnce(&Rc<DocumentWindow>)>;

/// What runs once a document opened, with its password when it has one.
type Opened<T> = Box<dyn FnOnce(&Rc<DocumentWindow>, T, Option<Protection>)>;

/// How a document is saved: over its file, as it saves itself; after
/// asking whether to, as its file holds content Desk did not read
/// (D-031) or another program changed it (D-108); or in a new file, which
/// the Save dialog asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SaveRoute {
    InPlace,
    AskFirst,
    NewFile,
}

/// How a document is saved, by whether its file is of the kind the app
/// saves, whether its original could not be kept or it is read-only, and
/// whether saving over it would lose something that has not been agreed to
/// yet.
fn save_route(in_place: bool, refused: bool, asks: bool) -> SaveRoute {
    match (in_place && !refused, asks) {
        (false, _) => SaveRoute::NewFile,
        (true, true) => SaveRoute::AskFirst,
        (true, false) => SaveRoute::InPlace,
    }
}

impl SaveRoute {
    /// Whether the document has a file of its own that it saves to, now
    /// or once asked: its versions and Revert work on that file.
    fn has_file(self) -> bool {
        self != SaveRoute::NewFile
    }
}

/// Whether the file is one its owner keeps from changes, or one the user
/// may not write. A save puts a new file in its place, which only the
/// folder could refuse.
fn is_read_only(path: &Path) -> bool {
    let kept = std::fs::metadata(path).is_ok_and(|m| m.permissions().readonly());
    let writable = gio::File::for_path(path)
        .query_info(
            gio::FILE_ATTRIBUTE_ACCESS_CAN_WRITE,
            gio::FileQueryInfoFlags::NONE,
            gio::Cancellable::NONE,
        )
        .is_ok_and(|info| info.boolean(gio::FILE_ATTRIBUTE_ACCESS_CAN_WRITE));
    kept || !writable
}

/// Whether a file just opened waits to be asked before it is saved over:
/// the reader left out some of it, and the owner has not said yet to
/// save over that file (D-031).
fn waits_to_ask(left_out: bool, save_over: Option<&Path>, path: &Path) -> bool {
    left_out && save_over != Some(path)
}

/// Whether the clipboard holds something.
pub(crate) fn can_paste(widget: &impl IsA<gtk::Widget>) -> bool {
    let formats = widget.clipboard().formats();
    !formats.mime_types().is_empty() || !formats.types().is_empty()
}

/// Runs a command in the field with the focus, as a row of the Inspector,
/// and returns whether one has it. The keys of the app come before those of
/// the field: without this, Ctrl+X there would cut the selected object. Undo
/// is of the document, which has the value once the field gives it.
fn field_takes(window: &impl IsA<gtk::Window>, command: &str) -> bool {
    let action = match command {
        "cut" => "clipboard.cut",
        "copy" => "clipboard.copy",
        "paste" | "paste-match-style" => "clipboard.paste",
        "select-all" => "selection.select-all",
        _ => return false,
    };
    let field = GtkWindowExt::focus(window)
        .filter(|focus| focus.is::<gtk::Text>() || focus.is::<gtk::TextView>());
    // One that is off, as Cut with nothing selected, does nothing.
    field.is_some_and(|field| {
        let _ = field.activate_action(action, None);
        true
    })
}

/// How long a pause in the editing is before the document saves itself
/// (DOC-11).
const AUTOSAVE_SECONDS: u32 = 2;

thread_local! {
    /// The open windows, so that a file opened from outside goes to an
    /// empty window when there is one.
    static WINDOWS: RefCell<Vec<Rc<DocumentWindow>>> = const { RefCell::new(Vec::new()) };
}

/// The actions that need a document.
const DOCUMENT_ACTIONS: [&str; 137] = [
    "outline",
    "screen-view",
    "text-size",
    "contents",
    "edit-toc",
    "go-to-page-end",
    "sidebar",
    "comments",
    "colors",
    "navigate",
    "zoom-to-selection",
    "thumbnails",
    "delete-page",
    "special-characters",
    "make-upper-case",
    "make-lower-case",
    "capitalize",
    "full-width",
    "half-width",
    "convert-quotes",
    "language-region",
    "save",
    "save-as",
    "save-as-template",
    "convert-to-page-layout",
    "convert-to-word-processing",
    "reduce-file-size",
    "save-copy",
    "save-final",
    "export-pdf",
    "export-word",
    "export-epub",
    "print",
    "duplicate",
    "fullscreen",
    "select-all",
    "deselect-all",
    "next-object",
    "rename",
    "move-to",
    "connection-lines",
    "show-guides",
    "show-template-guides",
    "clear-guides",
    "copy-guides",
    "paste-guides",
    "cut",
    "copy",
    "paste",
    "paste-match-style",
    "bold",
    "italic",
    "underline",
    "strikethrough",
    "font-bigger",
    "font-smaller",
    "tighten-spacing",
    "loosen-spacing",
    "no-spacing",
    "default-baseline",
    "superscript",
    "subscript",
    "raise-baseline",
    "lower-baseline",
    "align",
    "text-direction",
    "reverse-columns",
    "decrease-indent",
    "increase-indent",
    "phonetic-guide",
    "remove-phonetic-guide",
    "inspector",
    "fonts",
    "styles-drawer",
    "copy-style",
    "import-styles",
    "add-page",
    "insert-page-break",
    "insert-column-break",
    "insert-layout-break",
    "insert-section-break",
    "captured-pages",
    "page-templates",
    "reapply-page-template",
    "edit-page-templates",
    "finish-page-templates",
    "insert-page-number",
    "insert-auto-page-numbers",
    "columns",
    "insert-page-count",
    "insert-date",
    "insert-file-name",
    "insert-note",
    "next-note",
    "previous-note",
    "insert-comment",
    "insert-highlight",
    "remove-comments",
    "author-color",
    "show-comments",
    "next-comment",
    "previous-comment",
    "track-changes",
    "tracking-on",
    "markup",
    "accept-change",
    "reject-change",
    "accept-all-changes",
    "reject-all-changes",
    "insert-toc",
    "insert-toc-in",
    "update-toc",
    "insert-link",
    "edit-link",
    "remove-link",
    "insert-bookmark",
    "find",
    "find-replace",
    "find-next",
    "find-previous",
    "use-selection-for-find",
    "use-selection-for-replace",
    "jump-to-selection",
    "search",
    "look-up-dictionary",
    "look-up-web",
    "look-up-wikipedia",
    "statistics",
    "check-spelling",
    "spelling",
    "correct-spelling",
    "change-back",
    "never-correct",
    "ignore-spelling",
    "learn-spelling",
    "never-hyphenate",
    "allow-hyphenation",
];

impl DocumentWindow {
    /// The window that holds the tab of the document now.
    fn frame(&self) -> Rc<Frame> {
        self.frame.borrow().clone()
    }

    /// The GTK window that holds the tab of the document now.
    pub fn window(&self) -> adw::ApplicationWindow {
        self.frame.borrow().window().clone()
    }

    /// Adds a controller to the window that holds the tab, which moves
    /// with the tab to another window.
    fn add_window_controller(&self, controller: impl IsA<gtk::EventController>) {
        self.on_window.add_controller(&self.window(), controller);
    }

    /// A new, empty document in a tab of the window in front, or in a new
    /// window when the app has none.
    pub fn new(app: &adw::Application, profile: &'static Profile) -> Rc<Self> {
        let frame = Frame::active(app).unwrap_or_else(|| Self::new_frame(app, profile));
        Self::new_in(&frame, profile)
    }

    /// A new, empty document in a new window (New Window).
    pub fn new_window(app: &adw::Application, profile: &'static Profile) -> Rc<Self> {
        let frame = Self::new_frame(app, profile);
        Self::new_in(&frame, profile)
    }

    /// A new window of the app, whose overview opens a new document.
    fn new_frame(app: &adw::Application, profile: &'static Profile) -> Rc<Frame> {
        let frame = Frame::new(app, profile.info.name);
        let weak = Rc::downgrade(&frame);
        frame.set_new_tab(move || {
            let frame = weak.upgrade()?;
            let document = Self::new_in(&frame, profile);
            if profile.files.is_some() {
                document.new_as_preferred();
            }
            document.tab.get().cloned()
        });
        let app = app.downgrade();
        let weak = Rc::downgrade(&frame);
        frame.set_new_window(move || {
            let app = app
                .upgrade()
                .or_else(|| weak.upgrade()?.window().application().and_downcast());
            Self::new_frame(&app.expect("a window is of an app"), profile)
        });
        frame
    }

    /// Shows what the preferences say, now and as they change.
    fn follow_preferences(self: &Rc<Self>) {
        let current = preferences::get();
        if current.zoom == preferences::AUTOMATIC_ZOOM {
            // A sheet has no width to fit: it opens at its size.
            if self.profile.container != crate::ContainerKind::Sheets {
                self.view.set_fit(Some(geometry::Fit::Width));
            }
        } else {
            self.view.set_zoom(f64::from(current.zoom) / 100.0);
        }
        self.controls.show_zoom(self.view.zoom());
        self.show_window_preferences(&current);
        let weak = Rc::downgrade(self);
        preferences::connect_changed(move |p| {
            if let Some(this) = weak.upgrade() {
                this.show_rulers();
                this.show_window_preferences(p);
                formatting::set_state(
                    &this.actions,
                    "check-spelling-while-typing",
                    p.check_spelling.to_variant(),
                );
                formatting::set_state(
                    &this.actions,
                    "proofread-while-typing",
                    p.proofread.to_variant(),
                );
                if let Some(editor) = this.editor() {
                    // The author's name may have changed, and with it
                    // their colour (W150).
                    editor.show_comment_marks();
                    formatting::set_state(
                        &this.actions,
                        "author-color",
                        editor.local_author_color().key().to_variant(),
                    );
                    editor.update_squiggles();
                }
                this.comments.refresh();
            }
        });
    }

    /// The list of shortcuts, the recovery draft that is kept now and then,
    /// and the state of the commands once a dialog of the window has gone.
    fn connect_frame(self: &Rc<Self>) {
        // The window is looked up when the action runs, as the tab
        // may have moved to another (third review of RV batch 5).
        let weak = Rc::downgrade(self);
        let profile = self.profile;
        let shortcuts = gio::SimpleAction::new("shortcuts", None);
        shortcuts.connect_activate(move |_, _| {
            if let Some(window) = weak.upgrade().map(|this| this.window()) {
                crate::shortcuts::dialog(profile).present(Some(&window));
            }
        });
        self.actions.add_action(&shortcuts);
        let weak = Rc::downgrade(self);
        glib::timeout_add_seconds_local(crate::recovery::INTERVAL_SECONDS, move || {
            let Some(this) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            this.keep_draft();
            glib::ControlFlow::Continue
        });
        let weak = Rc::downgrade(self);
        self.on_window
            .connect(&self.window(), "visible-dialog", move |_| {
                // Once the dialog has gone.
                let weak = weak.clone();
                glib::idle_add_local_once(move || {
                    if let Some(this) = weak.upgrade() {
                        this.refresh();
                    }
                });
            });
    }

    /// Follows the zoom and the page in sight, the bubble of a comment, and
    /// Go to Page.
    fn connect_pages(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.view.connect_zoom_changed(move |zoom| {
            if let Some(this) = weak.upgrade() {
                this.controls.show_zoom(zoom);
            }
        });
        // The page in sight shows in the position and in Go to Page.
        let weak = Rc::downgrade(self);
        self.view.connect_moved(move || {
            if let Some(this) = weak.upgrade() {
                this.show_position();
                this.place_bubble();
                this.change_bubble.place(&this.view);
                // Some commands are for the page in sight.
                let page = this.view.current_page();
                if this.page_seen.replace(page) != page {
                    this.apply_rules();
                }
            }
        });
        // The bubble of a comment goes when it has nothing to show, and
        // gives the keyboard back to the document when it goes.
        let weak = Rc::downgrade(self);
        self.bubble.connect_empty(move || {
            if let Some(this) = weak.upgrade() {
                this.bubble_popover.popdown();
            }
        });
        let weak = Rc::downgrade(self);
        self.bubble_popover.connect_closed(move |_| {
            if let Some(this) = weak.upgrade() {
                this.bubble.set_shown(false);
                this.bubble_at.set(None);
                if let Some(editor) = this.editor() {
                    editor.focus();
                }
            }
        });
        let weak = Rc::downgrade(self);
        self.controls.page_entry.connect_activate(move |entry| {
            let Some(this) = weak.upgrade() else {
                return;
            };
            let count = this.view.page_count();
            if let (Ok(page), Some(editor)) = (entry.text().trim().parse::<usize>(), this.editor())
                && (1..=count).contains(&page)
            {
                if let Some(popover) = entry
                    .ancestor(gtk::Popover::static_type())
                    .and_downcast::<gtk::Popover>()
                {
                    popover.popdown();
                }
                this.go_to_page(page - 1);
                editor.focus();
            } else {
                this.window().error_bell();
            }
        });
        // Go to Page shows the page in sight, ready to be typed over.
        let weak = Rc::downgrade(self);
        self.controls.page_entry.connect_map(move |entry| {
            if let Some(this) = weak.upgrade() {
                if let Some(page) = this.view.current_page() {
                    entry.set_text(&(page + 1).to_string());
                }
                entry.select_region(0, -1);
            }
        });
    }

    /// A new tab of `frame`, with the template chooser of the app, or a new
    /// document when it has none.
    fn new_in(frame: &Rc<Frame>, profile: &'static Profile) -> Rc<Self> {
        let area = profile.area.map(|new| new());
        let (info, opener) = (profile.info, profile.files);
        let presents = profile.presents();
        // The controls over the document, and Go to Page in the View menu
        // (step 3 of M+).
        let controls = crate::document_controls::Controls::new_for(presents);
        let parts = header::Header::new(profile, &controls.navigation, &|menu| {
            area.as_ref().and_then(|area| area.menu(menu))
        });
        let shape_library = crate::shape_popover::ShapePopover::new();
        parts
            .shape_button
            .set_popover(Some(shape_library.popover()));
        let leave_fullscreen = gtk::Button::builder()
            .icon_name("view-restore-symbolic")
            .tooltip_text(tr("Leave Fullscreen"))
            .action_name("win.fullscreen")
            .visible(false)
            .build();
        formatting::labelled(&leave_fullscreen, &tr("Leave Fullscreen"));
        parts.header.pack_end(&leave_fullscreen);
        // Full screen has its own background, as Pages does (DOC-07).
        let backdrop = gtk::ColorDialogButton::builder()
            .dialog(&gtk::ColorDialog::builder().title(tr("Background")).build())
            .rgba(&gdk::RGBA::new(0.25, 0.25, 0.25, 1.0))
            .tooltip_text(tr("Background"))
            .valign(gtk::Align::Center)
            .visible(false)
            .build();
        formatting::labelled(&backdrop, &tr("Background"));
        parts.header.pack_end(&backdrop);
        let banners = Banners::new();

        // The template gallery, as the window shows when it has no
        // document (INT-01, INT-03), or the page of an app that has no
        // templates.
        let gallery = opener
            .and_then(|o| o.template)
            .map(|format| Rc::new(crate::templates::Gallery::new(format)));
        let empty: gtk::Widget = if let Some(gallery) = &gallery {
            // My Templates as they are now, which another window may have
            // added to.
            let shown = gallery.clone();
            gallery.widget().connect_map(move |_| shown.refresh());
            gallery.widget().clone().upcast()
        } else {
            adw::StatusPage::builder()
                .icon_name(info.id)
                .title(info.name)
                .description(tr(
                    "This app is at an early stage of development and cannot open documents yet.",
                ))
                .build()
                .upcast()
        };

        // The canvas of a sheet is among the bars of its app.
        let view = area
            .as_ref()
            .map_or_else(DocumentView::new, |area| area.view());
        // The template gallery is wider than the pages need to be, and
        // must not keep the Inspector from fitting beside them (GNM-01).
        let stack = gtk::Stack::builder().hhomogeneous(false).build();
        stack.add_named(&empty, Some("empty"));

        if let Some(popover) = parts
            .menu_button
            .popover()
            .and_downcast::<gtk::PopoverMenu>()
        {
            popover.add_child(&controls.go_to, "go-to-page");
        }

        let editor: Rc<RefCell<Option<TextEditor>>> = Rc::new(RefCell::new(None));
        let editor_of = || -> EditorOf {
            let cell = editor.clone();
            Rc::new(move || cell.borrow().clone())
        };
        let inspector = Inspector::new(editor_of());
        let drawer = StylesDrawer::new(editor_of());
        let search = Rc::new(Search::default());
        let search_sidebar = SearchSidebar::new(editor_of(), search.clone());
        // The rulers over and beside the pages (INT-17).
        let ruler = Ruler::new(&view, editor_of(), false);
        let vertical_ruler = Ruler::new(&view, editor_of(), true);
        let ruler_corner = gtk::Box::builder()
            .width_request(ruler::THICKNESS)
            .height_request(ruler::THICKNESS)
            .css_classes(["desk-ruler"])
            .build();
        let pages = gtk::Grid::new();
        pages.attach(&ruler_corner, 0, 0, 1, 1);
        pages.attach(ruler.widget(), 1, 0, 1, 1);
        pages.attach(vertical_ruler.widget(), 0, 1, 1, 1);
        pages.attach(view.widget(), 1, 1, 1, 1);
        // Desk Slides has the light table in the place of the slide
        // (KINT-09).
        let slides = presents.then(|| slides::Slides::new(editor_of()));
        let toasts = adw::ToastOverlay::new();
        if let Some(area) = &area {
            area.place_view(pages.upcast_ref());
            toasts.set_child(Some(&area.widget()));
        } else if let Some(slides) = &slides {
            toasts.set_child(Some(&pages));
            stack.add_named(slides.light_table.widget(), Some("light-table"));
            controls.add_to_zoom(&slides.size);
        } else {
            toasts.set_child(Some(&pages));
        }
        stack.add_named(&toasts, Some("document"));
        // The document as an outline (TXT-14).
        let outline = crate::outline_view::OutlineView::new(editor_of());
        stack.add_named(outline.widget(), Some("outline"));
        // The page thumbnails, in the navigation sidebar (INT-19, EST-17,
        // GNM-12).
        let thumbnails = crate::thumbnails::Thumbnails::new(&view, editor_of());
        let contents = crate::contents_page::ContentsPage::new(editor_of());
        let comments = crate::comments_page::CommentsPage::new(editor_of());
        let bubble = crate::comments_page::CommentsPage::bubble(editor_of());
        let bubble_popover = gtk::Popover::builder()
            .child(bubble.widget())
            .position(gtk::PositionType::Bottom)
            .css_classes(["desk-comment-popover"])
            .build();
        bubble_popover.set_parent(view.area());
        // A popover that hides by itself holds the keys of the window, so
        // those that go from comment to comment are its own as well.
        let keys = gtk::ShortcutController::new();
        for action in ["win.next-comment", "win.previous-comment"] {
            for key in commands::shared(action).map_or(&[][..], |c| c.keys) {
                keys.add_shortcut(gtk::Shortcut::new(
                    gtk::ShortcutTrigger::parse_string(key),
                    Some(gtk::NamedAction::new(action)),
                ));
            }
        }
        bubble_popover.add_controller(keys);
        // The pages keep no child of their own when they go.
        let child = bubble_popover.clone();
        view.area().connect_destroy(move |_| child.unparent());
        let change_bubble = crate::change_bubble::ChangeBubbleView::new(&view);
        // The header of the sidebar has its content switcher alone: Add
        // Page and Add Slide are in the header bar (D-066).
        let nav = NavSidebar::new(None);
        let spelling = crate::spelling_page::SpellingPage::new(editor_of());
        let mut pages = if let Some(area) = &area {
            area.sidebar_pages(
                comments.widget().upcast_ref(),
                search_sidebar.widget().upcast_ref(),
            )
        } else if let Some(slides) = &slides {
            slides.sidebar_pages(&thumbnails, &comments, &search_sidebar)
        } else {
            words_pages(&thumbnails, &contents, &drawer, &comments, &search_sidebar)
        };
        pages.push(SidebarPage {
            name: "spelling",
            action: "spelling",
            title: tr("Spelling and Grammar"),
            width: SPELLING_WIDTH,
            child: spelling.widget().clone().upcast(),
        });
        let mut nav_pages = Vec::new();
        for page in pages {
            nav.add_page(page.name, &page.title, page.width, &page.child);
            nav_pages.push((page.name, page.action));
        }
        // The Slide tab of the Format pane when nothing is selected
        // (KINT-13).
        if let Some(slides) = &slides {
            inspector.add_context(
                crate::inspector::Context::Slide,
                vec![crate::inspector::Tab::new(
                    "slide",
                    n_("Slide"),
                    &[&slides.slide_group],
                )],
            );
            inspector.set_document_page(&slides::document_page());
        }
        // The levels of the profile between Format and Document. Animate
        // shows a status page until phase S3 builds it (KINT-14, AC-19);
        // Data and Sheet come with Desk Tables in part 5 of C1.
        if profile.levels.contains(&crate::inspector::Level::Animate) {
            inspector.add_level(crate::inspector::Level::Animate, &slides::animation_page());
        }
        // The panes an area brings (B-165 AC-9).
        if let Some(area) = &area {
            for (level, pane) in area.levels() {
                inspector.set_own_level(level, &pane);
            }
            inspector.keep_levels(profile.levels);
        }
        // The Inspector is a utility pane of a fixed width at the end.
        // The zoom and the count float over the document (GNM-13).
        let document_overlay = gtk::Overlay::builder().child(&stack).build();
        controls.attach(&document_overlay);
        let object_bar = crate::object_bar::ObjectBar::new(&document_overlay, &view, editor_of());
        // Desk Slides has the presenter notes under the slide and its zoom
        // (KINT-05).
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        document_overlay.set_vexpand(true);
        content.append(&document_overlay);
        if let Some(slides) = &slides {
            content.append(&slides.notes_revealer);
        }
        // The data of a chart go under all of them, with an edge that a drag
        // moves.
        let chart_data = ChartDataPanel::new(editor_of());
        let content = gtk::Paned::builder()
            .orientation(gtk::Orientation::Vertical)
            .start_child(&content)
            .end_child(chart_data.widget())
            .resize_end_child(false)
            .shrink_end_child(false)
            .build();
        // In a window narrower than the Inspector, it scrolls sideways
        // (HEADER_TINY), so that the window can still reach 360 px.
        let side_scroller = gtk::ScrolledWindow::builder()
            .child(inspector.widget())
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .build();
        let (of, leave) = (editor_of(), editor_of());
        let functions = FunctionsPane::new(
            move |name| {
                if let Some(editor) = of() {
                    editor.insert_function(name);
                }
            },
            move || {
                if let Some(editor) = leave() {
                    editor.focus_formula();
                }
            },
        );
        let side = gtk::Stack::new();
        side.add_child(&side_scroller);
        side.add_child(functions.widget());
        let split = adw::OverlaySplitView::builder()
            .content(&content)
            .sidebar(&side)
            .min_sidebar_width(INSPECTOR_WIDTH)
            .max_sidebar_width(INSPECTOR_WIDTH)
            .sidebar_position(gtk::PackType::End)
            .show_sidebar(false)
            .build();
        let toolbar_view = adw::ToolbarView::new();
        toolbar_view.add_top_bar(&parts.header);
        // The tabs of the open documents, under the header bar; it shows
        // once two documents are open.
        toolbar_view.add_top_bar(
            &adw::TabBar::builder()
                .view(frame.view())
                .autohide(true)
                .build(),
        );
        // The bar of comments and changes, under the header bar as the
        // bars of iWork are in window M+ (REV-02, D-008).
        let review_bar = crate::review_bar::ReviewBar::new();
        if profile.writes() {
            toolbar_view.add_top_bar(review_bar.widget());
        }
        let drawing_bar = crate::drawing_bar::DrawingBar::new(editor_of());
        toolbar_view.add_top_bar(drawing_bar.widget());
        for banner in [
            &banners.screen,
            &banners.warnings,
            &banners.lock,
            &banners.templates,
        ] {
            toolbar_view.add_top_bar(&formatting::sideways(banner));
        }
        let find = FindWindow::new(editor_of(), search.clone());
        toolbar_view.add_top_bar(find.widget());
        let bars = area.as_ref().map(|area| area.bars());
        if let Some(bars) = &bars {
            toolbar_view.add_top_bar(&bars.top);
            toolbar_view.add_bottom_bar(&bars.bottom);
            // They wait for a document.
            bars.top.set_visible(false);
            bars.bottom.set_visible(false);
        }
        toolbar_view.set_content(Some(&split));

        // The navigation sidebar is as high as the window, beside the
        // header bar and not under it.
        let nav_split = adw::OverlaySplitView::builder()
            .content(&toolbar_view)
            .sidebar(nav.widget())
            .sidebar_position(gtk::PackType::Start)
            .min_sidebar_width(nav_sidebar::WIDTH)
            .max_sidebar_width(nav_sidebar::WIDTH)
            .show_sidebar(false)
            .build();

        let root = adw::BreakpointBin::builder()
            .child(&nav_split)
            .width_request(least_width())
            .height_request(294)
            .build();

        let insert = |tiny| {
            header::menus(profile, &controls.navigation, true, tiny, &|menu| {
                area.as_ref().and_then(|area| area.menu(menu))
            })
            .1
        };
        for breakpoint in breakpoints(
            &parts,
            &nav_split,
            &split,
            &side_scroller,
            &inspector,
            &controls,
            &insert,
        ) {
            // Every breakpoint is of a window narrower than 720 px.
            if let Some(bars) = &bars {
                breakpoint.add_setter(&bars.wide, "visible", Some(&false.to_value()));
            }
            root.add_breakpoint(breakpoint);
        }
        for split in [&nav_split, &split] {
            hide_when_collapsed(split);
        }

        let this = Rc::new(Self {
            frame: RefCell::new(frame.clone()),
            on_window: crate::tabs::WindowBindings::default(),
            root,
            tab: std::cell::OnceCell::new(),
            actions: gio::SimpleActionGroup::new(),
            profile,
            title: parts.title,
            toolbar_view,
            header: parts.header,
            stack,
            view,
            controls,
            counted: Cell::new(None),
            warnings_banner: banners.warnings,
            path: RefCell::new(None),
            name: RefCell::new(String::new()),
            warnings: RefCell::new(Vec::new()),
            editor,
            inspector,
            functions,
            chart_data,
            side,
            drawer,
            fonts: FontsSlot::default(),
            split,
            search,
            find,
            search_sidebar,
            thumbnails,
            contents,
            comments,
            bubble,
            bubble_popover,
            review_bar,
            drawing_bar,
            object_bar,
            change_bubble,
            bubble_at: Cell::new(None),
            outline,
            nav,
            nav_split,
            nav_before_fullscreen: Cell::new(false),
            spelling,
            media_button: parts.media_button,
            table_button: parts.table_button,
            chart_button: parts.chart_button,
            shape_library,
            media_browser: std::cell::OnceCell::new(),
            ruler,
            vertical_ruler,
            ruler_corner,
            draft: RefCell::new(None),
            draft_name: RefCell::new(None),
            draft_due: Cell::new(false),
            toasts,
            before_screen: Cell::new(None),
            autosave_source: RefCell::new(None),
            writes: Writes::default(),
            opened_kept: Cell::new(false),
            in_place_refused: Cell::new(false),
            lossy_pending: Cell::new(false),
            changed_outside: Cell::new(false),
            save_over: RefCell::new(None),
            protection: RefCell::new(None),
            asking: Cell::new(false),
            gallery,
            lock_banner: banners.lock,
            templates_banner: banners.templates,
            add_page: parts.add_page,
            slides,
            missing: profile.missing(),
            area_actions: RefCell::default(),
            wanted: RefCell::default(),
            idle: RefCell::default(),
            command_state: Cell::new(None),
            page_seen: Cell::new(None),
            context_popover: RefCell::new(None),
            rules: profile.rules(),
            area,
            nav_pages,
        });
        this.add_actions();
        this.add_text_format_actions();
        this.connect_header(&parts.find_toggle);
        this.add_rename();
        this.add_slides_actions();
        warn_small_screen(&this.window(), &banners.screen);
        this.show_rulers();
        this.follow_preferences();
        this.connect_pages();
        {
            let weak = Rc::downgrade(&this);
            this.stack.connect_visible_child_name_notify(move |stack| {
                let shown = stack.visible_child_name();
                let document = shown.as_deref() != Some("empty");
                // An area brings its own controls over its document.
                if let Some(this) = weak.upgrade() {
                    this.controls.set_shown(document && this.area.is_none());
                    // The notes go with the slide, not with the light table.
                    if let Some(slides) = &this.slides {
                        let slide = shown.as_deref() == Some("document");
                        slides.notes_revealer.set_visible(slide);
                    }
                }
                for button in &parts.document_buttons {
                    button.set_visible(document);
                }
                if let Some(bars) = &bars {
                    bars.top.set_visible(document);
                    bars.bottom.set_visible(document);
                }
            });
        }
        this.connect_fullscreen(&leave_fullscreen, &backdrop);
        this.connect_context_menu();
        this.connect_frame();
        // A window of slides starts a presentation at once when its app has
        // no templates, and so no chooser.
        if presents && opener.is_none_or(|o| o.template.is_none()) {
            this.show_new_presentation();
        }
        WINDOWS.with(|w| w.borrow_mut().push(this.clone()));
        // The menus of the styles in the Inspector run the commands of the
        // drawer.
        this.root
            .insert_action_group("styles", Some(this.drawer.actions()));
        let tab = frame.add(&this.root, this.clone());
        this.tab.set(tab).ok();
        this.show_title(info.name);
        this
    }

    /// Starts the document from the Blank template (Ctrl+N, INT-01).
    pub fn new_from_blank(&self) {
        gio::prelude::ActionGroupExt::activate_action(
            &self.actions,
            "new-from-template",
            Some(&"blank".to_variant()),
        );
    }

    /// Starts a document as the preference For New Documents says (W019,
    /// DOC-02): from a template, or none, leaving the template chooser
    /// in sight.
    pub fn new_as_preferred(self: &Rc<Self>) {
        // An app without templates has no chooser: a window of slides or of
        // an area has started its document already, and another app starts
        // from Blank.
        let Some((opener, format)) = self.profile.files.and_then(|o| Some((o, o.template?))) else {
            if self.editor().is_none() {
                self.new_from_blank();
            }
            return;
        };
        match crate::templates::NewDocuments::of(&format) {
            crate::templates::NewDocuments::Chooser => {}
            crate::templates::NewDocuments::Basic(target) => {
                gio::prelude::ActionGroupExt::activate_action(
                    &self.actions,
                    "new-from-template",
                    Some(&target.to_variant()),
                );
            }
            crate::templates::NewDocuments::Mine(name) => {
                match crate::templates::path_in(
                    &crate::templates::folder(),
                    &name,
                    format.extension,
                )
                .filter(|path| path.is_file())
                {
                    Some(path) => self.load(opener, &path),
                    // A template that is gone gives Blank, as Preferences
                    // then shows.
                    None => self.new_from_blank(),
                }
            }
        }
    }

    /// Brings the tab of the document and its window to the front.
    pub fn show(&self) {
        if let Some(tab) = self.tab.get() {
            self.frame().view().set_selected_page(tab);
        }
        self.window().present();
    }

    /// The name of the document on its tab, which the window shows as its
    /// title while the tab is in sight.
    fn show_title(&self, title: &str) {
        if let Some(tab) = self.tab.get() {
            tab.set_title(title);
            tab.set_tooltip(title);
        }
    }

    /// Whether the window shows no document.
    pub fn is_empty(&self) -> bool {
        self.editor().is_none() && !self.asking.get()
    }

    /// An open window that shows no document, if any.
    pub fn find_empty() -> Option<Rc<Self>> {
        WINDOWS.with(|w| w.borrow().iter().find(|w| w.is_empty()).cloned())
    }

    /// The window that has the file at `path` open.
    pub fn find_file(path: &Path) -> Option<Rc<Self>> {
        // The same file, by whichever name it is opened.
        let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let wanted = real(path);
        WINDOWS.with(|w| {
            w.borrow()
                .iter()
                .find(|w| {
                    w.path
                        .borrow()
                        .as_deref()
                        .is_some_and(|p| real(p) == wanted)
                })
                .cloned()
        })
    }

    /// Shows the document of the file at `path`, open already, as another
    /// program left it when it changed the file and the document has no
    /// changes (D-108).
    pub(crate) fn show_again(self: &Rc<Self>, opener: &'static Opener, path: &Path) {
        self.show();
        let changed = self.writes.lock().changed(path);
        if changed && !self.editor().is_some_and(|d| d.is_modified()) {
            self.load(opener, path);
        }
    }

    /// The window opened last.
    pub fn last() -> Option<Rc<Self>> {
        WINDOWS.with(|w| w.borrow().last().cloned())
    }

    fn editor(&self) -> Option<TextEditor> {
        self.editor.borrow().clone()
    }

    /// The file of the document as fields of the file name show it: its
    /// path, or its name until it has one.
    fn file(&self) -> String {
        self.path.borrow().as_deref().map_or_else(
            || self.name.borrow().clone(),
            |p| p.to_string_lossy().into_owned(),
        )
    }

    /// Whether closing would lose something: changes since the document
    /// was saved, opened or started. A document that saves itself loses
    /// nothing (DOC-11), and neither does a new one left as its template
    /// has it, which closes with no question, as in iWork 16.0.
    fn needs_saving(&self) -> bool {
        // Desk Slides saves presentations with phase 1 of its plan.
        self.profile.files.is_some()
            && !self.autosaves()
            && self.editor().is_some_and(|d| d.is_modified())
    }

    /// Whether the document saves itself: it has a file of the kind the
    /// app saves (DOC-11, D-001). A new document, or one of another kind
    /// such as a Pages document, waits for Save As, and keeps a recovery
    /// draft until then.
    fn autosaves(&self) -> bool {
        self.route() == SaveRoute::InPlace
    }

    /// How the document is saved now.
    fn route(&self) -> SaveRoute {
        let in_place = self.profile.files.is_some()
            && self
                .path
                .borrow()
                .as_deref()
                .is_some_and(|p| self.saves_in_place(p));
        save_route(
            in_place,
            self.in_place_refused.get(),
            self.asks_to_save_over(),
        )
    }

    /// Whether saving over the file waits for the owner to say so.
    fn asks_to_save_over(&self) -> bool {
        self.lossy_pending.get() || self.changed_outside.get()
    }

    /// Takes the file as it is now for the one that the document is of,
    /// after it was read or written.
    fn saw_file(&self, path: &Path) {
        self.changed_outside.set(false);
        self.writes.lock().seen = Seen::of(path);
    }

    /// Stops saving over a file that another program changed, and says so
    /// (D-108).
    fn stop_saving_over(&self, path: &Path) {
        self.changed_outside.set(true);
        self.alert(
            &tr("“{name}” Was Changed by Another Program").replace("{name}", &display_name(path)),
            &tr("Desk stopped saving your changes in the file, so that it does not replace the other ones. Choose Save to save over the file or in a new file."),
        );
        self.refresh();
    }

    /// Saves the document a moment after the editing pauses (DOC-11).
    fn schedule_autosave(self: &Rc<Self>) {
        if !self.autosaves() {
            return;
        }
        if let Some(source) = self.autosave_source.borrow_mut().take() {
            source.remove();
        }
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_seconds_local_once(AUTOSAVE_SECONDS, move || {
            if let Some(this) = weak.upgrade() {
                // The source has run: forget it before saving.
                this.autosave_source.borrow_mut().take();
                this.autosave_in_background();
            }
        });
        *self.autosave_source.borrow_mut() = Some(source);
    }

    /// Saves the changes of a document that saves itself, keeping a
    /// version of the file first when one is due, and says whether the
    /// file holds the document now. A write made on another thread ends
    /// first, and one asked for that has not started is not made (B-058).
    fn autosave(&self) -> bool {
        if let Some(source) = self.autosave_source.borrow_mut().take() {
            source.remove();
        }
        let Some(path) = self.path.borrow().clone() else {
            return false;
        };
        if !self.autosaves() {
            return false;
        }
        let Some(held) = self.editor().filter(TextEditor::is_modified) else {
            return true;
        };
        let file = self.writes.overtake();
        if file.changed(&path) {
            drop(file);
            self.stop_saving_over(&path);
            return false;
        }
        if !self.keep_version_before_writing(&path) {
            drop(file);
            // The file as it was opened is kept nowhere else: it is not
            // written over (review RV, batch 5).
            self.in_place_refused.set(true);
            self.alert(
                &tr("Cannot Keep the Original of {name}")
                    .replace("{name}", &display_name(&path)),
                &tr("Desk could not keep a copy of the file as it was opened, so it will not save over the file on its own. Choose Save to save the changes in a file."),
            );
            self.refresh();
            return false;
        }
        let written = self.write_held(&path, &path, false);
        drop(file);
        if !written {
            return false;
        }
        self.saw_file(&path);
        held.mark_saved();
        self.refresh();
        true
    }

    /// Saves the changes as [`Self::autosave`] does, with the file written
    /// on another thread, so that a long document with pictures does not
    /// stop the typing while it is written (B-058). The document is taken
    /// as it is now; what changes meanwhile is saved by the next write.
    /// The first save after the document opened, which keeps the file as
    /// it was opened, is made on the thread of the window.
    fn autosave_in_background(self: &Rc<Self>) {
        let Some(path) = self.path.borrow().clone() else {
            return;
        };
        let (Some(opener), Some(editor)) = (self.profile.files, self.editor()) else {
            return;
        };
        if !self.autosaves() || !editor.is_modified() {
            return;
        }
        if !self.opened_kept.get() {
            self.autosave();
            return;
        }
        if self.writes.busy.get() {
            self.writes.again.set(true);
            return;
        }
        let point = editor.save_point();
        let Some((document, preview)) = self.to_save(&path, false) else {
            return;
        };
        let protection = self.protection.borrow().clone();
        let number = self.writes.number();
        let file = Arc::clone(&self.writes.file);
        self.writes.busy.set(true);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let written = path.clone();
            let ended = gio::spawn_blocking(move || {
                write_once(&file, number, &written, || {
                    keep_hourly_version(&written);
                    crate::save_document(
                        opener,
                        &document,
                        preview.as_ref(),
                        protection.as_ref(),
                        &written,
                    )
                })
            })
            .await
            .unwrap_or_else(|_| Ended::Failed(tr("The save stopped before it ended.")));
            let Some(this) = weak.upgrade() else {
                return;
            };
            this.writes.busy.set(false);
            this.write_ended(&editor, &path, number, point, ended);
            if this.writes.again.replace(false) {
                this.schedule_autosave();
            }
        });
    }

    /// Takes in the end of a write made on another thread: the document
    /// as it was taken is saved, or the window says why not.
    fn write_ended(
        &self,
        editor: &TextEditor,
        path: &Path,
        number: u64,
        point: crate::editing::SavePoint,
        ended: Ended,
    ) {
        // A document opened meanwhile, or a write that came after, is not
        // the one this write was of.
        let current = self.path.borrow().as_deref() == Some(path)
            && self.editor().is_some_and(|e| e.is(editor));
        if !current || number <= self.writes.applied.get() {
            return;
        }
        match ended {
            Ended::Written => {
                self.writes.applied.set(number);
                editor.mark_saved_at(point);
                self.refresh();
            }
            Ended::Overtaken => {}
            Ended::ChangedOutside => self.stop_saving_over(path),
            Ended::Failed(message) => self.alert(
                &tr("Cannot save {name}").replace("{name}", &display_name(path)),
                &message,
            ),
        }
    }

    /// Keeps the file as it is as a version before it is written over:
    /// the first time after the document opened, then once an hour, and
    /// thins the old versions (DOC-11). Whether the file may be written
    /// over: not when the version of it as opened could not be kept.
    fn keep_version_before_writing(&self, path: &Path) -> bool {
        if !self.opened_kept.get() && path.exists() {
            let store = crate::versions::Store::for_document(path);
            let now = crate::versions::now();
            if store
                .keep(path, crate::versions::Kind::Opened, now)
                .is_err()
            {
                return false;
            }
            self.opened_kept.set(true);
            store.thin(now, crate::versions::local_offset());
            return true;
        }
        keep_hourly_version(path);
        true
    }

    /// Opens a document in this window, asking for its password when it
    /// has one, or says why it cannot. The password the window has is
    /// tried first, as when the document opens again on Revert.
    pub fn load(self: &Rc<Self>, opener: &'static Opener, path: &Path) {
        self.load_then(opener, path, Box::new(|_| {}));
    }

    /// Opens a document in this window as [`Self::load`] does, then runs
    /// `then`, once the password is given when it has one.
    fn load_then(self: &Rc<Self>, opener: &'static Opener, path: &Path, then: Then) {
        // A write of the file on another thread ends before it is read
        // again, as on Revert, and one that has not started is not made
        // (B-058).
        drop(self.writes.overtake());
        let path = crate::real_file(path);
        let owned = path.clone();
        let tried = self.protection.borrow().clone();
        // The file as it is before it is read, so that a change made while
        // it is read shows as one.
        let seen = Rc::new(Cell::new(None));
        let before = seen.clone();
        self.open_asking(
            display_name(&path),
            Rc::new(move |password| {
                before.set(Seen::of(&owned));
                crate::open_document(opener, &owned, password)
            }),
            tried,
            Box::new({
                let path = path.clone();
                move |this, shown, protection| {
                    *this.protection.borrow_mut() = protection;
                    if let Some(source) = this.autosave_source.borrow_mut().take() {
                        source.remove();
                    }
                    this.opened_kept.set(false);
                    this.in_place_refused.set(false);
                    if shown.template {
                        // A template opens as a new document, with no file
                        // (DOC-13).
                        this.lossy_pending.set(false);
                        this.load_untitled(shown.document, this.untitled());
                    } else {
                        // What Desk did not read is not written over
                        // without asking (D-031).
                        let waits =
                            waits_to_ask(shown.left_out, this.save_over.borrow().as_deref(), &path);
                        this.lossy_pending.set(waits);
                        this.changed_outside.set(false);
                        this.writes.lock().seen = seen.get();
                        this.in_place_refused.set(is_read_only(&path));
                        *this.path.borrow_mut() = Some(path.clone());
                        *this.name.borrow_mut() = display_name(&path);
                        this.show_document(shown.document);
                    }
                    // A banner says when something may not show as it was made;
                    // fonts with the same metrics in place of others are only
                    // in Document Warnings of the main menu.
                    this.warnings_banner
                        .set_revealed(shown.lossy && crate::preferences::get().show_warnings);
                    *this.warnings.borrow_mut() = shown.warnings;
                    this.enable_warnings();
                    // A template is not a document that was opened.
                    if !shown.template {
                        remember_recent(&path);
                    }
                    then(this);
                }
            }),
        );
    }

    /// Opens a document with `attempt`, given a password when the file
    /// takes one: first `known`, the password the window has, then what
    /// the owner types, while it is wrong (W026). Then runs `done` with
    /// what opened and its password, or says why it cannot open.
    fn open_asking<T: 'static>(
        self: &Rc<Self>,
        name: String,
        attempt: Attempt<T>,
        known: Option<Protection>,
        done: Opened<T>,
    ) {
        match attempt(None) {
            Ok(value) => done(self, value, None),
            Err(OpenError::Failed(message)) => self.cannot_open(&name, &message),
            Err(OpenError::Password { hint, .. }) => match known {
                Some(known) => self.open_with(name, attempt, known.password, hint, false, done),
                None => self.ask_and_open(name, attempt, hint, false, done),
            },
        }
    }

    /// Opens a document with `attempt` and a password, typed for it when
    /// `typed`, or asks again when it is wrong (W026).
    fn open_with<T: 'static>(
        self: &Rc<Self>,
        name: String,
        attempt: Attempt<T>,
        password: String,
        hint: Option<String>,
        typed: bool,
        done: Opened<T>,
    ) {
        match attempt(Some(&password)) {
            Ok(value) => {
                let protection = Protection {
                    password,
                    hint: hint.unwrap_or_default(),
                };
                done(self, value, Some(protection));
            }
            Err(OpenError::Failed(message)) => self.cannot_open(&name, &message),
            Err(OpenError::Password { hint, wrong }) => {
                self.ask_and_open(name, attempt, hint, wrong && typed, done);
            }
        }
    }

    /// Asks for the password of a document, with its hint, then opens it
    /// with `attempt` (W026).
    fn ask_and_open<T: 'static>(
        self: &Rc<Self>,
        name: String,
        attempt: Attempt<T>,
        hint: Option<String>,
        wrong: bool,
        done: Opened<T>,
    ) {
        let weak = Rc::downgrade(self);
        let shown = name.clone();
        let shown_hint = hint.clone();
        // An empty window that asks is not taken for another document.
        self.asking.set(true);
        crate::password::ask(
            &self.window(),
            &shown,
            shown_hint.as_deref(),
            wrong,
            move |password| {
                let Some(this) = weak.upgrade() else { return };
                this.asking.set(false);
                if let Some(password) = password {
                    this.open_with(name, attempt, password, hint, true, done);
                }
            },
        );
    }

    fn cannot_open(&self, name: &str, message: &str) {
        self.alert(&tr("Cannot open {name}").replace("{name}", name), message);
    }

    /// The name of a new document until it has a file.
    fn untitled(&self) -> String {
        if self.profile.presents() {
            tr("Untitled Presentation")
        } else {
            tr("Untitled")
        }
    }

    /// Shows a document whose content is in no file of its own yet, such
    /// as a duplicate: closing it asks, though nothing was typed.
    fn load_copy(self: &Rc<Self>, document: Document, name: String) {
        self.load_untitled(document, name);
        if let Some(editor) = self.editor() {
            editor.note_changed_outside();
        }
    }

    /// Shows a new document, which has no file yet.
    fn load_untitled(self: &Rc<Self>, document: Document, name: String) {
        *self.path.borrow_mut() = None;
        *self.name.borrow_mut() = name;
        self.show_document(document);
        // A new document opens in Screen View, if the preferences ask
        // (PXV-01).
        if preferences::get().screen_view && self.profile.has(commands::Needs::Words) {
            self.actions
                .change_action_state("screen-view", &true.to_variant());
        }
    }

    /// How the document shows now.
    fn current_view(&self) -> desk_model::ViewSettings {
        let zoom = match self.view.fit() {
            Some(geometry::Fit::Width) => desk_model::ViewZoom::FitWidth,
            Some(geometry::Fit::Page) => desk_model::ViewZoom::FitPage,
            None => desk_model::ViewZoom::Percent((self.view.zoom() * 100.0).round() as u16),
        };
        desk_model::ViewSettings {
            zoom,
            two_pages: self.view.columns() == 2,
            outline: self.action_state("outline"),
            outline_options: self.outline.options(),
            markup: self.editor().map_or_else(Default::default, |e| e.markup()),
        }
    }

    /// Shows a document as it showed when it was saved.
    fn show_view(&self, view: desk_model::ViewSettings) {
        let layout = if view.two_pages { "two" } else { "one" };
        if let Some(action) = self.actions.lookup_action("page-layout") {
            action.activate(Some(&layout.to_variant()));
        }
        match view.zoom {
            desk_model::ViewZoom::FitWidth => self.view.set_fit(Some(geometry::Fit::Width)),
            desk_model::ViewZoom::FitPage => self.view.set_fit(Some(geometry::Fit::Page)),
            desk_model::ViewZoom::Percent(p) => self.view.set_zoom(f64::from(p) / 100.0),
        }
        self.outline.set_options(view.outline_options);
        if let Some(action) = self.actions.lookup_action("outline") {
            action.change_state(&view.outline.to_variant());
        }
    }

    /// Takes the commands of the area with its first document, in the place
    /// of those of the window with the same name.
    fn add_area_actions(&self) {
        let Some(area) = &self.area else { return };
        for action in area.actions() {
            self.area_actions.borrow_mut().push(action.name().into());
            self.actions.add_action(&action);
        }
    }

    /// Opens the Inspector with the first document of a window, as in
    /// iWork, unless it would cover the pages (B-223). It waits for the
    /// first frame with a width: Libadwaita divides by the width of the
    /// sidebar to animate it, which is 0 while a window that has just
    /// mapped is not laid out, and would place the pages at a width of
    /// about minus two billion pixels.
    fn open_inspector(&self) {
        let actions = self.actions.clone();
        // An area opens with its sidebar too, as the mockups of Desk Tables
        // draw it (tables/01-window).
        let nav = self.area.is_some().then(|| self.nav_split.clone());
        self.split.add_tick_callback(move |split, _| {
            if split.width() == 0 {
                return glib::ControlFlow::Continue;
            }
            if !split.is_collapsed() {
                actions.change_action_state("inspector", &true.to_variant());
            }
            if nav.as_ref().is_some_and(|nav| !nav.is_collapsed()) {
                actions.change_action_state("sidebar", &true.to_variant());
            }
            glib::ControlFlow::Break
        });
    }

    fn show_document(self: &Rc<Self>, document: Document) {
        if let Some(view) = document.view() {
            self.show_view(view);
        }
        let file = self.file();
        let document = crate::fields::opened(document, &file);
        let editor = TextEditor::new(&self.view, document);
        editor.set_file_name(&file);
        let weak = Rc::downgrade(self);
        editor.connect_changed(move || {
            if let Some(this) = weak.upgrade() {
                this.draft_due.set(true);
                this.schedule_autosave();
                this.refresh();
                this.search_sidebar.document_changed();
                this.find.document_changed();
                this.thumbnails.refresh();
                this.contents.refresh();
                this.comments.refresh();
                this.bubble.refresh();
                this.outline.document_changed();
                this.slides_changed();
                this.chart_data.follow();
            }
        });
        let weak = Rc::downgrade(self);
        editor.connect_formula_changed(move || {
            if let Some(this) = weak.upgrade() {
                this.sync_functions();
            }
        });
        let weak = Rc::downgrade(self);
        editor.connect_comment_clicked(move |id| {
            if let Some(this) = weak.upgrade() {
                this.show_bubble(id);
            }
        });
        let weak = Rc::downgrade(self);
        editor.connect_found(move |found| {
            if let Some(this) = weak.upgrade() {
                this.show_found(found);
            }
        });
        let weak = Rc::downgrade(self);
        editor.connect_bar_menu(move |x, y| {
            if let Some(this) = weak.upgrade() {
                let bar = this.editor().and_then(|e| e.bar_menu_at(x, y));
                this.open_context_menu(None, None, bar, (x, y));
            }
        });
        let weak = Rc::downgrade(self);
        editor.connect_selection_changed(move || {
            if let Some(this) = weak.upgrade() {
                this.find.show_place();
                this.apply_rules();
                this.show_format();
                this.show_count();
                this.show_review_bar();
                this.chart_data.follow();
                if this.nav_shows("comments") {
                    this.comments
                        .show_current(this.editor().and_then(|e| e.comment_at_cursor()));
                }
            }
        });
        editor.set_show_invisibles(self.action_state("invisibles"));
        editor.set_show_connection_lines(self.action_state("connection-lines"));
        editor.set_show_layout(self.action_state("show-layout"));
        editor.set_show_comments(self.action_state("show-comments"));
        editor.set_show_guides(self.action_state("show-guides"));
        editor.set_show_template_guides(self.action_state("show-template-guides"));
        let screen = self.action_state("screen-view");
        *self.editor.borrow_mut() = Some(editor.clone());
        let first = self.stack.visible_child_name().as_deref() == Some("empty");
        self.stack.set_visible_child_name("document");
        if first {
            self.add_area_actions();
            self.open_inspector();
        }
        self.sync_functions();
        if let Some(area) = &self.area {
            area.clone().follow(editor);
        }
        // A document saved as an outline opens as one (DOC-16).
        if self.action_state("outline") {
            self.show_outline(true);
        }
        // Screen View stays on for the next document, if it can show it
        // (PXV-01).
        if screen && let Some(editor) = self.editor() {
            if editor.is_page_layout() || editor.is_presentation() {
                self.actions
                    .change_action_state("screen-view", &false.to_variant());
            } else {
                editor.set_screen_view(true);
                self.show_rulers();
            }
        }
        // A page layout document opens with its thumbnails and both
        // rulers, as in Pages (INT-03).
        let presentation = self.editor().is_some_and(|e| e.is_presentation());
        if self.editor().is_some_and(|e| e.is_spreadsheet()) {
            self.actions
                .change_action_state("ruler", &false.to_variant());
        }
        if presentation {
            // A slide fills the window, as in Keynote, without rulers.
            self.view.set_fit(Some(geometry::Fit::Page));
            self.actions
                .change_action_state("ruler", &false.to_variant());
            self.show_rulers();
        }
        if self
            .editor()
            .is_some_and(|e| e.is_page_layout() && !e.is_spreadsheet())
        {
            if !presentation {
                self.actions
                    .change_action_state("ruler", &true.to_variant());
            }
            self.show_rulers();
            // The sidebar opens once the window has its size.
            let weak = Rc::downgrade(self);
            glib::idle_add_local_once(move || {
                if let Some(this) = weak.upgrade() {
                    this.actions
                        .change_action_state("thumbnails", &true.to_variant());
                }
            });
        }
        self.show_lock();
        self.refresh();
        self.show_format();
    }

    /// Shows the Inspector at a tab of its Format pane, for a command
    /// whose control lives there, such as Fonts and Colors (D-024).
    fn reveal_format(&self, tab: &str) {
        self.actions
            .change_action_state("inspector", &true.to_variant());
        self.inspector.show_tab(tab);
    }

    /// Shows the formatting at the selection in the Inspector and the
    /// states of the toggles.
    fn show_format(&self) {
        let Some(editor) = self.editor() else { return };
        let format = editor.format();
        self.show_format_states(&editor, &format);
        self.inspector.show(&format);
        self.show_slide_format(&editor);
        if self.nav_shows("styles") {
            self.drawer.show(&editor);
        }
        if let Some(fonts) = self.fonts.visible() {
            fonts.show(&format.character, &format.paragraph);
        }
        let (setup, text) = editor.ruler();
        for ruler in [&self.ruler, &self.vertical_ruler] {
            ruler.show(setup, format.layout, &format.paragraph, text);
        }
        for mark in LetterMark::ALL {
            let on = editor.has_mark(mark, &format);
            formatting::set_state(&self.actions, mark.action(), on.to_variant());
        }
        let alignment = editor.alignment(&format);
        formatting::set_state(&self.actions, "align", alignment.to_variant());
        formatting::set_state(
            &self.actions,
            "table-wrap",
            editor.cells_wrap().to_variant(),
        );
        self.show_table_style_states(&editor);
        self.show_chart_style_states(&editor);
        self.show_chart_part_states(&editor);
        for (action, rows) in tables::FREEZE_ACTIONS {
            formatting::set_state(
                &self.actions,
                action,
                editor.headers_stay(rows).to_variant(),
            );
        }
        let is_rtl = format.paragraph.direction.is_rtl()
            && !format.paragraphs_differ(|t| t.paragraph.direction);
        formatting::set_state(&self.actions, "text-direction", is_rtl.to_variant());
        formatting::set_state(
            &self.actions,
            "columns",
            i32::from(format.layout.columns.count).to_variant(),
        );
    }

    /// Shows what the preferences say about the window: the count over
    /// the document, the color of invisibles and that of the guides.
    fn show_window_preferences(&self, preferences: &preferences::Preferences) {
        self.controls.set_counted(preferences.show_counts);
        let count = crate::document_controls::Count::from_name(&preferences.count);
        formatting::set_state(&self.actions, "count", count.name().to_variant());
        self.show_count();
        self.view.set_invisibles_color(preferences.invisibles_color);
        self.view.set_guide_color(preferences.guide_color);
        self.view
            .set_template_guide_color(preferences.template_guide_color);
    }

    /// Shows the rulers that Show Ruler and the preferences ask for.
    fn show_rulers(&self) {
        // Screen View has no rulers (PXV-01).
        let screen = self.editor().is_some_and(|e| e.screen_view());
        let on = self.action_state("ruler") && !screen;
        let page_layout = self.editor().is_some_and(|e| e.is_page_layout());
        let vertical = on && (page_layout || preferences::get().vertical_ruler);
        self.ruler.widget().set_visible(on);
        self.vertical_ruler.widget().set_visible(vertical);
        self.ruler_corner.set_visible(vertical);
    }

    /// Whether the navigation sidebar shows the page called `page`.
    fn nav_shows(&self, page: &str) -> bool {
        self.nav_split.shows_sidebar() && self.nav.page() == page
    }

    /// Puts the actions of the pages of the navigation sidebar, its width
    /// and what its pages show in step with what it shows.
    fn sync_nav(&self) {
        let shown = self.nav_split.shows_sidebar();
        formatting::set_state(&self.actions, "sidebar", shown.to_variant());
        let page = self.nav.page();
        let width = self.nav.width(&page);
        self.nav_split.set_min_sidebar_width(width);
        self.nav_split.set_max_sidebar_width(width);
        for &(name, action) in self.nav_pages() {
            let on = shown && page == name;
            let was = self.action_state(action);
            formatting::set_state(&self.actions, action, on.to_variant());
            if on == was {
                continue;
            }
            match name {
                "pages" => self.thumbnails.set_shown(on, self.window().upcast_ref()),
                "search" => {
                    self.search_sidebar.set_shown(on);
                    if !on && let Some(editor) = self.editor() {
                        editor.focus();
                    }
                }
                "contents" => self.contents.set_shown(on),
                "comments" => self.comments.set_shown(on),
                "styles" => self.show_format(),
                "spelling" if on => self.spelling.present(),
                "topics" => {
                    if let Some(slides) = &self.slides {
                        slides.topics.set_shown(on);
                    }
                }
                _ => {}
            }
        }
    }

    /// Shows over the foot of the document the count of the document, or
    /// of the selection when text is selected (DOC-20).
    fn show_count(&self) {
        let Some(editor) = self.editor() else {
            return;
        };
        let kind = self
            .window()
            .lookup_action("count")
            .and_then(|a| a.state())
            .and_then(|s| s.get::<String>())
            .map_or(crate::document_controls::Count::Words, |n| {
                crate::document_controls::Count::from_name(&n)
            });
        let all = self.counted.get().unwrap_or_else(|| {
            let all = editor.main_statistics();
            self.counted.set(Some(all));
            all
        });
        self.controls
            .show_count(&crate::document_controls::count_label(
                kind,
                &all,
                editor.selection_statistics().as_ref(),
                self.view.page_count(),
            ));
    }

    /// The pages of the navigation sidebar, and the actions that show
    /// them.
    fn nav_pages(&self) -> &[(&'static str, &'static str)] {
        &self.nav_pages
    }

    /// Shows the number of pages after Go to Page (INT-19).
    fn show_position(&self) {
        if self.profile.presents() {
            self.show_slide();
            return;
        }
        self.controls.show_page_count(self.view.page_count().max(1));
    }

    fn action_state(&self, name: &str) -> bool {
        self.actions
            .lookup_action(name)
            .and_then(|a| a.downcast::<gio::SimpleAction>().ok())
            .is_some_and(|a| formatting::state_of(&a))
    }

    /// Shows the name, whether the document has changes, the count over
    /// the document, and which actions apply now.
    fn refresh(&self) {
        let editor = self.editor();
        let path = self.path.borrow().clone();
        let name = self.name.borrow().clone();
        if let Some(editor) = &editor {
            if self.inspector.set_styles(editor) {
                self.show_format();
            }
            let edited = if self.needs_saving() { "• " } else { "" };
            self.title.set_title(&format!("{edited}{name}"));
            self.title
                .set_subtitle(&path.as_deref().map(folder_of).unwrap_or_default());
            self.show_title(&format!("{edited}{name}"));
            // The canvas of a sheet has the name of the sheet.
            if self.area.is_none() {
                self.view
                    .access()
                    .update_property(&[gtk::accessible::Property::Label(&name)]);
            }
            self.counted.set(Some(editor.main_statistics()));
            formatting::set_state(
                &self.actions,
                "author-color",
                editor.local_author_color().key().to_variant(),
            );
            formatting::set_state(
                &self.actions,
                "tracking-on",
                (editor.tracking() == desk_model::Tracking::On).to_variant(),
            );
            formatting::set_state(&self.actions, "markup", editor.markup().key().to_variant());
            formatting::set_state(
                &self.actions,
                "track-changes",
                (editor.tracking() != desk_model::Tracking::Off).to_variant(),
            );
            self.show_count();
            self.show_position();
        }
        self.show_review_bar();
        // A dialog over the window keeps the keys of editing, such as
        // Ctrl+A in a field, from reaching the document.
        let free = self.window().visible_dialog().is_none();
        let has_document = editor.is_some() && free;
        let modified = self.editor().is_some_and(|d| d.is_modified());
        for (action, enabled) in [
            (
                "undo",
                free && editor.as_ref().is_some_and(TextEditor::can_undo),
            ),
            (
                "redo",
                free && editor.as_ref().is_some_and(TextEditor::can_redo),
            ),
            (
                "revert",
                self.route().has_file() && (modified || self.opened_kept.get()),
            ),
            ("versions", self.route().has_file()),
            ("properties", free && self.editor().is_some()),
        ] {
            self.enable(action, enabled);
        }
        for action in DOCUMENT_ACTIONS
            .iter()
            .chain(&objects::OBJECT_ACTIONS)
            .chain(&tables::TABLE_ACTIONS)
            .chain(&format_actions::FORMAT_BAR_ACTIONS)
            .chain(&slides::ACTIONS)
        {
            self.enable(action, has_document);
        }
        for &(_, action) in &self.nav_pages {
            self.enable(action, has_document);
        }
        // A password is set, or changed and removed, in an app that saves
        // documents (W026); a locked document takes no Undo or Redo
        // (W027).
        let saves = self.editor().is_some() && free && self.profile.files.is_some();
        let protected = self.protection.borrow().is_some();
        self.enable("set-password", saves && !protected);
        self.enable("change-password", saves && protected);
        let locked = self.is_locked();
        self.enable("lock-document", saves);
        self.enable("unlock-document", saves && locked);
        // A locked document is not made smaller (W027, W029).
        self.enable("reduce-file-size", saves && !locked);
        if locked {
            self.enable("undo", false);
            self.enable("redo", false);
        }
        // Only an app that saves templates saves one (W023).
        self.enable(
            "save-as-template",
            saves && self.profile.files.is_some_and(|o| o.template.is_some()),
        );
        // Only an app that writes Word documents exports to Word.
        self.enable(
            "export-word",
            has_document && self.profile.files.is_some_and(|o| o.word.is_some()),
        );
        self.enable(
            "export-epub",
            has_document && self.profile.files.is_some_and(|o| o.epub.is_some()),
        );
        // Screen View is for word processing documents, and while it is
        // on the pages, their thumbnails and their layout do not show
        // (PXV-01).
        let screen = editor.as_ref().is_some_and(TextEditor::screen_view);
        let words = editor
            .as_ref()
            .is_some_and(|e| !e.is_page_layout() && !e.is_presentation());
        self.enable("screen-view", has_document && words);
        // Page templates are for page layout documents (W095).
        let layout = editor
            .as_ref()
            .is_some_and(|e| e.is_page_layout() && !e.is_presentation());
        // While the templates are edited as pages, only Done changes
        // them (B-078).
        let visiting = editor
            .as_ref()
            .is_some_and(TextEditor::editing_page_templates);
        let has_templates = editor
            .as_ref()
            .is_some_and(|e| !e.page_template_names().is_empty());
        // Screen View has no pages to add (PXV-01).
        if let Some(add_page) = &self.add_page {
            add_page.set_visible_child_name(if layout { "layout" } else { "words" });
            let mut button = add_page.first_child();
            while let Some(widget) = button {
                widget.set_sensitive(!screen);
                button = widget.next_sibling();
            }
        }
        self.enable("page-templates", has_document && layout && !visiting);
        self.enable("reapply-page-template", has_document && layout && !visiting);
        self.enable(
            "edit-page-templates",
            has_document && layout && has_templates && !visiting,
        );
        self.enable("finish-page-templates", has_document && visiting);
        self.enable(
            "show-template-guides",
            has_document && layout && has_templates,
        );
        // Convert to Page Layout, for a word processing document (W017).
        self.enable(
            "convert-to-page-layout",
            editor
                .as_ref()
                .is_some_and(TextEditor::can_convert_to_page_layout),
        );
        self.enable(
            "convert-to-word-processing",
            editor
                .as_ref()
                .is_some_and(TextEditor::can_convert_to_word_processing),
        );
        // A conversion, or its undo, changes which rulers show (INT-03).
        self.show_rulers();
        // The bar names the template of the page in sight, as Edit Page
        // Template: Blank of Pages 15.4.
        if let Some(name) = editor
            .as_ref()
            .filter(|_| visiting)
            .and_then(TextEditor::current_page_template)
        {
            self.templates_banner
                .set_title(&tr("Edit Page Template: {name}").replace("{name}", &name));
        }
        self.templates_banner.set_revealed(visiting);
        // A page of the templates is a template: none is added or taken
        // away there, and the document is not locked until Done.
        if visiting {
            for action in [
                "delete-page",
                "add-page",
                "insert-page-break",
                "insert-layout-break",
                "insert-section-break",
                "captured-pages",
                // Done would be refused on a document locked meanwhile.
                "lock-document",
            ] {
                self.enable(action, false);
            }
        }
        self.enable("text-size", has_document && screen);
        // Screen View has no pages to go to, and shows no page count, as
        // in Pages 15.4 (PXV-01).
        for action in [
            "thumbnails",
            "show-layout",
            "ruler",
            "show-guides",
            "clear-guides",
            "copy-guides",
            "paste-guides",
            "page-layout",
            "go-to-page-end",
        ] {
            self.enable(action, has_document && !screen);
        }
        self.enable("go-to", has_document && !screen);
        let places = self.controls.go_to.clone();
        places.set_sensitive(!screen && editor.is_some_and(|e| e.page_count() > 1));
        self.apply_rules();
    }

    fn enable(&self, name: &str, enabled: bool) {
        // The area turns its own commands on and off.
        if self.area_actions.borrow().iter().any(|own| own == name) {
            return;
        }
        let enabled = enabled && !self.missing.contains(name);
        self.wanted.borrow_mut().insert(name.to_owned(), enabled);
        self.set_enabled(name, enabled && self.allows(name));
    }

    /// Turns the action of the document on or off, which the stand-in of
    /// the window follows (tabs.rs): the menus of the tab answer to the
    /// document.
    fn set_enabled(&self, name: &str, enabled: bool) {
        if let Some(action) = self
            .actions
            .lookup_action(name)
            .and_then(|a| a.downcast::<gio::SimpleAction>().ok())
        {
            action.set_enabled(enabled);
        }
    }

    /// Says whether a command on styles has something to do for what is
    /// selected, which stays when [`Self::refresh`] turns the commands on.
    fn enable_for_selection(&self, name: &'static str, on: bool) {
        match on {
            true => self.idle.borrow_mut().remove(name),
            false => self.idle.borrow_mut().insert(name),
        };
        let wanted = self.wanted.borrow().get(name).copied().unwrap_or(true);
        self.enable(name, wanted);
    }

    /// Whether the rule of the command of `name` holds for what is
    /// selected now (B-168 AC-10).
    fn allows(&self, name: &str) -> bool {
        if self.idle.borrow().contains(name) {
            return false;
        }
        match (self.command_state.get(), self.rules.get(name)) {
            (Some(state), Some(when)) => when.holds(&state),
            _ => true,
        }
    }

    /// What the rules of the commands read, from the document in sight
    /// (B-168 AC-9).
    fn command_state(&self) -> Option<commands::State> {
        let editor = self.editor()?;
        // Cells selected are text too, for the rules of the text.
        let cells = editor.selected_cells().is_some();
        let mut state = commands::State::default();
        editor.selected_object_state(&mut state);
        editor.points_state(&mut state);
        editor.selected_cell_state(&mut state);
        let text = cells || (state.objects == 0 && !editor.selection().is_empty());
        let in_text =
            cells || (state.objects == 0 && (!editor.is_page_layout() || editor.story().is_some()));
        let table = editor.table_shown(true).map(|(table, _)| table);
        Some(commands::State {
            in_text,
            text,
            body_text: text && !cells && editor.story().is_none(),
            clipboard: can_paste(&self.window()),
            copied_cells: editor.copied_cells_have_formulas(),
            marked_cells: editor.has_marked_cells(),
            comments: editor.review_position().1 > 0,
            change: !editor.changes_at_selection().is_empty(),
            pages: editor.page_count(),
            templates: editor.editing_page_templates(),
            link: editor.has_link(),
            merge_text: text && !cells && editor.selection_has_merge_field(),
            phonetic: text && editor.phonetic_guide().is_some(),
            widens: text && !cells && editor.case_changes(CaseChange::FullWidth),
            narrows: text && !cells && editor.case_changes(CaseChange::HalfWidth),
            in_columns: editor.can_reverse_columns(),
            merge_fields: editor.has_merge_fields(),
            // shortcut: reads every run of the selection, linear, keep a
            // flag of the edits once a long selection makes typing slow.
            text_overrides: state.objects == 0 && editor.overrides().text,
            object_text: editor.selected_objects_have_text(),
            cells_look: editor.formats_cells(),
            header_rows: table.as_ref().is_some_and(|t| t.header_rows() > 0),
            header_columns: table.is_some_and(|t| t.header_cols() > 0),
            indented: editor.can_outdent(),
            box_text: matches!(editor.story(), Some(desk_model::Story::TextBox(_))),
            mixed: editor.different_kinds().is_some(),
            by_page: self.navigates_by() == crate::editing::Navigate::Page,
            left_template: editor.page_left_its_template(),
            surface: editor.nothing_selected() && !self.profile.writes(),
            writes: self.profile.writes(),
            guides: !editor.guides_on_page().is_empty(),
            copied_guides: TextEditor::has_copied_guides(),
            copied_look: (in_text || state.objects > 0) && editor.can_paste_style(),
            ..state
        })
    }

    /// What Previous and Next go through, as Navigate By says.
    fn navigates_by(&self) -> crate::editing::Navigate {
        self.actions
            .action_state("navigate-by")
            .and_then(|s| s.get::<String>())
            .map_or(crate::editing::Navigate::Page, |n| {
                crate::editing::Navigate::from_name(&n)
            })
    }

    /// Turns each command with a rule on or off by what is selected now,
    /// in every place that shows it (B-168 AC-10).
    fn apply_rules(&self) {
        self.command_state.set(self.command_state());
        for name in self.rules.keys() {
            if self.area_actions.borrow().contains(name) {
                continue;
            }
            let wanted = self.wanted.borrow().get(name).copied().unwrap_or(true);
            self.set_enabled(name, wanted && self.allows(name));
        }
    }

    fn step_inspector_tab(&self, forward: bool) {
        if !self.inspector.step_tab(forward) {
            self.window().error_bell();
        }
    }

    /// Go to Page and Go to Slide: opens the main menu at the field of its
    /// View submenu.
    fn show_go_to(&self) {
        let Some(menu) = self
            .controls
            .go_to
            .ancestor(gtk::PopoverMenu::static_type())
            .and_downcast::<gtk::PopoverMenu>()
        else {
            return;
        };
        // In full screen the header bar can be away.
        self.toolbar_view.set_reveal_top_bars(true);
        menu.popup();
        menu.set_visible_submenu(Some(&tr("_View")));
        self.controls.page_entry.grab_focus();
        // The keyboard goes back to the document, as the menu was not
        // opened from its button.
        let editor = self.editor();
        let handler: Rc<Cell<Option<glib::SignalHandlerId>>> = Rc::default();
        let once = handler.clone();
        handler.set(Some(menu.connect_closed(move |menu| {
            if let Some(id) = once.take() {
                menu.disconnect(id);
            }
            // The button takes the keyboard as the menu closes.
            if let Some(editor) = editor.clone() {
                glib::idle_add_local_once(move || editor.focus());
            }
        })));
    }

    /// Shows a page, or selects a slide in the light table.
    fn go_to_page(&self, page: usize) {
        if let Some(slides) = &self.slides
            && slides.light_table.is_shown()
        {
            slides.light_table.select(page);
        } else if let Some(editor) = self.editor() {
            editor.go_to_page(page);
        }
    }

    fn show_warnings(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let replace = move |from: &str, to: &str| {
            let Some(this) = weak.upgrade() else {
                return false;
            };
            let Some(held) = this.editor() else {
                return false;
            };
            if held.is_locked() {
                this.window().error_bell();
                return false;
            }
            let (old, new) = (from.to_owned(), to.to_owned());
            held.change_document("Replace Font", move |edit| {
                edit.replace_font_family(&old, &new)
            });
            this.warnings
                .borrow_mut()
                .retain(|w| w.font.as_deref() != Some(from));
            if this.warnings.borrow().is_empty() {
                this.warnings_banner.set_revealed(false);
            }
            this.enable_warnings();
            true
        };
        let weak = Rc::downgrade(self);
        let clear = move || {
            if let Some(this) = weak.upgrade() {
                this.warnings.borrow_mut().clear();
                this.warnings_banner.set_revealed(false);
                this.enable_warnings();
            }
        };
        crate::warnings::show(
            &self.window(),
            &self.name.borrow(),
            &self.warnings.borrow(),
            Rc::new(replace),
            Rc::new(clear),
        );
    }

    /// Sets the password to open the document, or changes or removes it
    /// (W026). The document is saved with it, as any change.
    fn choose_password(self: &Rc<Self>) {
        let current = self.protection.borrow().clone();
        let weak = Rc::downgrade(self);
        crate::password::choose(&self.window(), current.as_ref(), move |change| {
            let Some(this) = weak.upgrade() else { return };
            *this.protection.borrow_mut() = match change {
                crate::password::Change::Set(protection) => Some(protection),
                crate::password::Change::Remove => None,
            };
            match this.editor() {
                Some(held) => held.note_changed_outside(),
                None => this.refresh(),
            }
        });
    }

    /// Locks the document against editing, or unlocks it (W027).
    fn set_locked(&self, locked: bool) {
        let Some(held) = self.editor() else { return };
        if self.is_locked() != locked {
            held.set_locked(locked);
        }
        self.show_lock();
    }

    /// Whether the document is locked against editing (W027).
    fn is_locked(&self) -> bool {
        self.editor().is_some_and(|d| d.is_locked())
    }

    /// Shows whether the document is locked: the banner, and Lock in the
    /// main menu (W027).
    fn show_lock(&self) {
        let locked = self.is_locked();
        self.lock_banner.set_revealed(locked);
        formatting::set_state(&self.actions, "lock-document", locked.to_variant());
    }

    /// Asks before Convert to Page Layout, which takes the text of the
    /// body away, as Pages 15.4 warns (W017).
    fn ask_convert_to_page_layout(self: &Rc<Self>) {
        let dialog = adw::AlertDialog::new(
            Some(&tr("Convert to Page Layout?")),
            Some(&tr(
                "The text of the body and the objects in its lines are removed. Objects that move with the text stay where they are, fixed on their pages.",
            )),
        );
        dialog.add_response("cancel", &tr("_Cancel"));
        dialog.add_response("convert", &tr("_Convert"));
        dialog.set_response_appearance("convert", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        dialog.connect_response(None, move |_, response| {
            let Some(this) = weak.upgrade() else { return };
            if response == "convert"
                && let Some(editor) = this.editor()
            {
                editor.convert_to_page_layout();
            }
            this.refresh();
            this.show_format();
        });
        dialog.present(Some(&self.window()));
    }

    /// Reduce File Size, which asks what is made smaller, and makes it so
    /// in this document or in a copy (W029, T031, S031).
    fn ask_reduce_file_size(self: &Rc<Self>) {
        let (Some(held), Some(opener)) = (self.editor(), self.profile.files) else {
            return;
        };
        let weak = Rc::downgrade(self);
        crate::reduce::ask(
            &self.window(),
            held.document(),
            |document| (opener.save)(document, None, None).ok(),
            move |choice| {
                let Some(this) = weak.upgrade() else { return };
                if choice.copy {
                    this.reduce_a_copy(choice.reduction);
                } else {
                    this.reduce_this_file(choice.reduction);
                }
            },
        );
    }

    /// Makes the media of the document smaller, as one change.
    fn reduce_this_file(self: &Rc<Self>, reduction: crate::reduce::Reduction) {
        let Some(held) = self.editor() else { return };
        let weak = Rc::downgrade(self);
        crate::reduce::run(&self.window(), held.document(), reduction, move |changes| {
            let Some(this) = weak.upgrade() else { return };
            let changes = crate::reduce::unchanged(changes, &held.document());
            if changes.is_empty() {
                this.say_nothing_smaller();
                return;
            }
            held.change_document("Reduce File Size", |edit| {
                crate::reduce::apply(changes, edit)
            });
            this.toasts
                .add_toast(adw::Toast::new(&tr("File size reduced")));
            this.refresh();
        });
    }

    fn say_nothing_smaller(&self) {
        self.toasts
            .add_toast(adw::Toast::new(&tr("Nothing could be made smaller")));
    }

    /// Asks where to save a copy of the document, and saves it there with
    /// its media smaller, unless nothing got smaller; the document stays as
    /// it is.
    fn reduce_a_copy(self: &Rc<Self>, reduction: crate::reduce::Reduction) {
        let weak = Rc::downgrade(self);
        let named = tr("{name} copy");
        self.ask_file_named(&tr("Reduce File Size"), Some(&named), move |path| {
            let (Some(this), Some(path)) = (weak.upgrade(), path) else {
                return;
            };
            // The file of the document itself is no copy.
            if this.path.borrow().as_deref() == Some(path.as_path()) {
                this.reduce_this_file(reduction);
                return;
            }
            let (Some(opener), Some((document, preview))) =
                (this.profile.files, this.to_save(&path, false))
            else {
                return;
            };
            let protection = this.protection.borrow().clone();
            crate::reduce::run(
                &this.window(),
                document.clone(),
                reduction,
                move |changes| {
                    let Some(this) = weak.upgrade() else { return };
                    if changes.is_empty() {
                        this.say_nothing_smaller();
                        return;
                    }
                    let mut copy = desk_model::Editor::new(document);
                    let written = copy
                        .edit("Reduce File Size", |edit| {
                            crate::reduce::apply(changes, edit)
                        })
                        .map_err(|error| error.to_string())
                        .and_then(|()| {
                            crate::save_document(
                                opener,
                                copy.document(),
                                preview.as_ref(),
                                protection.as_ref(),
                                &path,
                            )
                        });
                    match written {
                        Ok(()) => {
                            remember_recent(&path);
                            this.toasts
                                .add_toast(adw::Toast::new(&tr("File size reduced")));
                        }
                        Err(message) => this.alert(
                            &tr("Cannot save {name}").replace("{name}", &display_name(&path)),
                            &message,
                        ),
                    }
                },
            );
        });
    }

    /// Asks before Edit Page Templates, which changes every page of a
    /// template that is edited (B-078).
    fn ask_edit_page_templates(self: &Rc<Self>) {
        let dialog = adw::AlertDialog::new(
            Some(&tr("Edit Page Templates?")),
            Some(&tr(
                "A change to a page template changes every page that uses it; the pages keep what their placeholders hold. Click Done when you finish.",
            )),
        );
        dialog.add_response("cancel", &tr("_Cancel"));
        dialog.add_response("edit", &tr("_Edit Templates"));
        dialog.set_response_appearance("edit", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("edit"));
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        dialog.connect_response(None, move |_, response| {
            if response == "edit"
                && let Some(this) = weak.upgrade()
                && let Some(editor) = this.editor()
            {
                editor.edit_page_templates();
                this.refresh();
            }
        });
        dialog.present(Some(&self.window()));
    }

    fn alert(&self, heading: &str, body: &str) {
        let dialog = adw::AlertDialog::new(Some(heading), Some(body));
        dialog.add_response("close", &tr("_Close"));
        dialog.present(Some(&self.window()));
    }

    /// Whether a file can be saved over as it is: one of the kind the app
    /// saves. Another, such as a Pages document, is saved as a new file.
    fn saves_in_place(&self, path: &Path) -> bool {
        self.profile.files.is_some_and(|opener| {
            path.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case(opener.saves.1))
        })
    }

    /// Writes the document to a file, and says why when it cannot.
    fn write_to(&self, path: &Path) -> bool {
        self.write_named(path, path)
    }

    /// Writes the document to `path`, with the fields of its file name
    /// showing `named`.
    fn write_named(&self, path: &Path, named: &Path) -> bool {
        self.write_document(path, named, false)
    }

    /// Writes the document to `path`, with the fields of its file name
    /// showing `named`, or a copy of it as final when `as_final`: every
    /// change accepted and no comments (REV-07).
    fn write_document(&self, path: &Path, named: &Path, as_final: bool) -> bool {
        // A write of the file of the document on another thread ends
        // first, and one that has not started is not made (B-058).
        let own = self.path.borrow().as_deref() == Some(path);
        let file = own.then(|| self.writes.overtake());
        let written = self.write_held(path, named, as_final);
        drop(file);
        if own && written {
            self.saw_file(path);
        }
        written
    }

    /// Writes the document as [`Self::write_document`] does, with the
    /// writes on other threads already waited for.
    fn write_held(&self, path: &Path, named: &Path, as_final: bool) -> bool {
        let Some(opener) = self.profile.files else {
            return false;
        };
        let Some((document, preview)) = self.to_save(named, as_final) else {
            return false;
        };
        let protection = self.protection.borrow().clone();
        match crate::save_document(
            opener,
            &document,
            preview.as_ref(),
            protection.as_ref(),
            path,
        ) {
            Ok(()) => true,
            Err(message) => {
                self.alert(
                    &tr("Cannot save {name}").replace("{name}", &display_name(path)),
                    &message,
                );
                false
            }
        }
    }

    /// The document as it is saved, with the fields of its file name
    /// showing `named`, or a copy of it as final when `as_final`, and the
    /// first page for the preview of the file; none, saying why, when a
    /// copy as final cannot be made.
    fn to_save(
        &self,
        named: &Path,
        as_final: bool,
    ) -> Option<(Document, Option<desk_render::DisplayList>)> {
        let editor = self.editor()?;
        let document = if as_final {
            match editor.document().final_copy() {
                Ok(copy) => copy,
                Err(error) => {
                    self.alert(
                        &tr("Cannot save {name}").replace("{name}", &display_name(named)),
                        &error.to_string(),
                    );
                    return None;
                }
            }
        } else {
            editor.document()
        };
        let document = editor.measured(document, as_final);
        let mut document = crate::fields::saved(document, &named.to_string_lossy());
        // How it shows, to reopen the same way (INT-08, DOC-16); a copy
        // as final shows changes as a new document does (REV-07).
        if self.area.is_none() {
            document.set_view(Some(self.current_view()));
        }
        if as_final {
            document.set_markup(desk_model::Markup::default());
        }
        // A picture of the first page, unless the preferences leave it out
        // (DOC-09). The pages show the changes and comments that a copy as
        // final leaves out: it has no picture.
        let preview = (crate::preferences::get().include_preview && !as_final)
            .then(|| editor.saved_first_page())
            .flatten();
        Some((document, preview))
    }

    /// Puts in the document what is being typed in a field, or in the editor
    /// of formulas.
    fn confirm_typing(&self) {
        crate::rows::confirm_typing(&self.window());
        self.chart_data.keep();
        if let Some(editor) = self.editor().filter(TextEditor::formula_open) {
            editor.accept_formula();
        }
    }

    /// Saves the document to its file, or asks where when it has none
    /// that it can save over (DOC-09). Then runs `done` with whether it
    /// was saved.
    ///
    /// A document that saves itself saves its changes now and keeps a
    /// version of what it holds, as Cmd-S of iWork does (DOC-11).
    fn save(self: &Rc<Self>, done: impl FnOnce(bool) + 'static) {
        self.confirm_typing();
        if self.route() == SaveRoute::AskFirst {
            self.ask_save_over(done);
            return;
        }
        let path = self.path.borrow().clone();
        match path {
            Some(path) if self.autosaves() => {
                let saved = self.autosave();
                if saved {
                    // The document is saved, and Save asks for a version
                    // of it too, so one that cannot be kept is told. It is
                    // logged as well: a Save that closes the last tab takes
                    // the alert away with the window.
                    if let Err(error) = crate::versions::Store::for_document(&path).keep(
                        &path,
                        crate::versions::Kind::Saved,
                        crate::versions::now(),
                    ) {
                        glib::g_warning!(
                            "desk",
                            "cannot keep a version of {}: {error}",
                            path.display()
                        );
                        self.alert(&tr("Cannot Keep the Version"), &error.to_string());
                    }
                    self.drop_draft();
                    remember_recent(&path);
                }
                done(saved);
            }
            _ => self.save_as(done),
        }
    }

    /// Asks whether to save over a file that holds content Desk did not
    /// read (D-031) or what another program wrote (D-108), which saving
    /// over it leaves out, or to save in a new file. Saving over it once
    /// makes the document save itself again.
    fn ask_save_over(self: &Rc<Self>, done: impl FnOnce(bool) + 'static) {
        let body = if self.changed_outside.get() {
            tr(
                "Another program changed the file after Desk opened it. Saving over it leaves out those changes. The file as it is now stays among its versions.",
            )
        } else {
            tr(
                "Desk did not read everything in this file, as Document Warnings lists. Saving over it leaves out what Desk did not read. The file as it was opened stays among its versions.",
            )
        };
        let dialog = adw::AlertDialog::new(
            Some(&tr("Save Over “{name}”?").replace("{name}", &self.name.borrow())),
            Some(&body),
        );
        dialog.add_response("cancel", &tr("_Cancel"));
        dialog.add_response("new", &tr("Save as _New File"));
        dialog.add_response("over", &tr("Save _Over"));
        dialog.set_response_appearance("over", adw::ResponseAppearance::Destructive);
        dialog.set_response_appearance("new", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("new"));
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        dialog.choose(
            Some(&self.window()),
            gio::Cancellable::NONE,
            move |response| {
                let Some(this) = weak.upgrade() else {
                    done(false);
                    return;
                };
                match response.as_str() {
                    "over" => this.save_over(done),
                    "new" => this.save_as(done),
                    _ => done(false),
                }
            },
        );
    }

    /// Saves over the file, as the owner said to, and lets the document
    /// save itself from now on, even opened again (D-031).
    fn save_over(self: &Rc<Self>, done: impl FnOnce(bool) + 'static) {
        // Saved now as any file is; the answer holds only once the file
        // is written, so that a failed write does not let the document
        // save itself over the file later without asking.
        let lossy = self.lossy_pending.replace(false);
        let changed = self.changed_outside.replace(false);
        let weak = Rc::downgrade(self);
        let path = self.path.borrow().clone();
        if let (true, Some(path)) = (changed, path.as_deref()) {
            // What the other program wrote is kept as a version before it
            // is written over.
            self.writes.lock().seen = Seen::of(path);
            self.opened_kept.set(false);
        }
        // Boxed, as Save may ask again and come back here.
        let after: Box<dyn FnOnce(bool)> = Box::new(move |saved| {
            if let Some(this) = weak.upgrade() {
                if !saved {
                    this.lossy_pending.set(lossy);
                    this.changed_outside.set(changed);
                } else if lossy {
                    *this.save_over.borrow_mut() = path;
                }
                this.refresh();
            }
            done(saved);
        });
        self.save(after);
    }

    /// Keeps the changes of a document that waits to be asked before it
    /// is saved over (D-031) as a version, without touching its file, so
    /// that Revert or a version restored does not lose them. Says whether
    /// nothing was lost.
    fn keep_changes_as_version(&self, path: &Path) -> bool {
        if !self.editor().is_some_and(|d| d.is_modified()) {
            return true;
        }
        let extension = path
            .extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default();
        // A name no one can guess, in a folder that only its owner can
        // read.
        let folder =
            std::env::temp_dir().join(format!("desk-changes-{}", glib::uuid_string_random()));
        let cannot = |message: &str| {
            self.alert(&tr("Cannot Keep the Changes"), message);
            false
        };
        if let Err(error) =
            std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700)
                .create(&folder)
        {
            return cannot(&error.to_string());
        }
        // Named as the document, which the fields of its name show.
        let file = match path.file_name() {
            Some(name) => folder.join(name),
            None => folder.join(format!("document.{extension}")),
        };
        // Writing alerts by itself when it fails.
        let kept = self.write_named(&file, path)
            && match crate::versions::Store::for_document(path).keep(
                &file,
                crate::versions::Kind::Automatic,
                crate::versions::now(),
            ) {
                Ok(_) => true,
                Err(error) => cannot(&error.to_string()),
            };
        let _ = std::fs::remove_dir_all(&folder);
        kept
    }

    /// Drops the recovery draft once the document read again holds no
    /// changes: a draft stays while a Revert or a restore failed.
    fn drop_draft_if_read_again(&self) {
        if self.editor().is_some_and(|d| !d.is_modified()) {
            self.drop_draft();
        }
    }

    /// Asks where to save the document, saves it there, and keeps editing
    /// that file.
    fn save_as(self: &Rc<Self>, done: impl FnOnce(bool) + 'static) {
        self.confirm_typing();
        let weak = Rc::downgrade(self);
        self.ask_file(&tr("Save"), move |path| {
            let Some(this) = weak.upgrade() else { return };
            match path {
                Some(path) if this.write_to(&path) => {
                    this.saved_as(&path);
                    done(true);
                }
                _ => done(false),
            }
        });
    }

    /// Asks where to save a copy of the document, and saves it there,
    /// still editing the same file.
    fn save_copy(self: &Rc<Self>) {
        self.confirm_typing();
        let weak = Rc::downgrade(self);
        self.ask_file(&tr("Save a Copy"), move |path| {
            if let (Some(this), Some(path)) = (weak.upgrade(), path)
                && this.write_to(&path)
            {
                remember_recent(&path);
            }
        });
    }

    /// File > Save as Template (W023, DOC-13): adds the document to My
    /// Templates of the template chooser, or saves it as a template file,
    /// as Pages 15.4 asks.
    fn save_as_template(self: &Rc<Self>) {
        self.confirm_typing();
        let Some(format) = self.profile.files.and_then(|o| o.template) else {
            return;
        };
        let dialog = adw::AlertDialog::new(
            Some(&tr("Save as Template")),
            Some(&tr(
                "Add the template to the template chooser, or save it as a file.",
            )),
        );
        dialog.add_response("cancel", &tr("_Cancel"));
        dialog.add_response("file", &tr("_Save…"));
        dialog.add_response("chooser", &tr("_Add to Template Chooser"));
        dialog.set_response_appearance("chooser", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("chooser"));
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        dialog.connect_response(None, move |_, response| {
            let Some(this) = weak.upgrade() else { return };
            match response {
                "chooser" => this.name_template(format),
                "file" => this.save_template_file(format),
                _ => {}
            }
        });
        dialog.present(Some(&self.window()));
    }

    /// Asks the name of the template that goes to My Templates, then adds
    /// it, asking first before it replaces one of that name.
    fn name_template(self: &Rc<Self>, format: crate::TemplateFormat) {
        let dialog = adw::AlertDialog::new(
            Some(&tr("Add to Template Chooser")),
            Some(&tr(
                "The template shows in My Templates of the template chooser.",
            )),
        );
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        let name = adw::EntryRow::builder()
            .title(tr("_Name"))
            .use_underline(true)
            .activates_default(true)
            .text(self.stem())
            .build();
        list.append(&name);
        dialog.set_extra_child(Some(&list));
        dialog.add_response("cancel", &tr("_Cancel"));
        dialog.add_response("add", &tr("_Add"));
        dialog.set_response_appearance("add", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("add"));
        dialog.set_close_response("cancel");
        let enable = {
            let weak = dialog.downgrade();
            move |row: &adw::EntryRow| {
                if let Some(dialog) = weak.upgrade() {
                    let valid = crate::templates::file_name(&row.text()).is_some();
                    dialog.set_response_enabled("add", valid);
                }
            }
        };
        enable(&name);
        name.connect_changed(enable);
        let weak = Rc::downgrade(self);
        let typed = name.clone();
        dialog.connect_response(None, move |_, response| {
            let Some(this) = weak.upgrade() else { return };
            if response != "add" {
                return;
            }
            let Some(path) = crate::templates::path_in(
                &crate::templates::folder(),
                &typed.text(),
                format.extension,
            ) else {
                return;
            };
            if path.exists() {
                this.replace_template(format, path);
            } else {
                this.add_template(format, &path);
            }
        });
        dialog.present(Some(&self.window()));
        name.grab_focus();
    }

    /// Asks before a template of My Templates is written over.
    fn replace_template(self: &Rc<Self>, format: crate::TemplateFormat, path: PathBuf) {
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let dialog = adw::AlertDialog::new(
            Some(&tr("Replace “{name}”?").replace("{name}", &name)),
            Some(&tr(
                "My Templates has a template of this name. Replacing it writes over it.",
            )),
        );
        dialog.add_response("cancel", &tr("_Cancel"));
        dialog.add_response("replace", &tr("_Replace"));
        dialog.set_response_appearance("replace", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        dialog.connect_response(None, move |_, response| {
            if let Some(this) = weak.upgrade()
                && response == "replace"
            {
                this.add_template(format, &path);
            }
        });
        dialog.present(Some(&self.window()));
    }

    /// Writes the document as the template `path` of My Templates.
    fn add_template(&self, format: crate::TemplateFormat, path: &Path) {
        let written = self
            .template_bytes(format, path)
            .and_then(|bytes| crate::templates::add(path, &bytes).map_err(|e| e.to_string()));
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        match written {
            Ok(()) => self.toasts.add_toast(adw::Toast::new(
                &tr("Added “{name}” to My Templates").replace("{name}", &name),
            )),
            Err(error) => self.alert(&tr("Cannot save {name}").replace("{name}", &name), &error),
        }
    }

    /// Asks where to save the document as a template file, and saves it
    /// there.
    fn save_template_file(self: &Rc<Self>, format: crate::TemplateFormat) {
        let folder = self
            .path
            .borrow()
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_owned);
        let weak = Rc::downgrade(self);
        crate::export::ask_file(
            self.window().upcast_ref(),
            crate::export::FileKind {
                extension: format.extension,
                media_type: format.media_type,
                template: Some(format.name),
            },
            folder.as_deref(),
            &self.stem(),
            move |path| {
                let Some(this) = weak.upgrade() else { return };
                let written = this.template_bytes(format, &path).and_then(|bytes| {
                    crate::write_replacing(&path, &bytes).map_err(|e| e.to_string())
                });
                match written {
                    Ok(()) => this.toasts.add_toast(adw::Toast::new(
                        &tr("Saved {name}").replace("{name}", &display_name(&path)),
                    )),
                    Err(error) => this.alert(
                        &tr("Cannot save {name}").replace("{name}", &display_name(&path)),
                        &error,
                    ),
                }
            },
        );
    }

    /// The document as a template file at `path`, with the preview of its
    /// first page when the preferences keep one, and the password of the
    /// document when it has one, which a template made from it keeps
    /// (W026).
    fn template_bytes(
        &self,
        format: crate::TemplateFormat,
        path: &Path,
    ) -> Result<Vec<u8>, String> {
        let editor = self.editor().ok_or_else(|| tr("There is no document."))?;
        let pages = editor.saved_pages();
        let document = editor.measured(editor.document(), false);
        let mut document = crate::fields::saved(document, &path.to_string_lossy());
        if self.area.is_none() {
            document.set_view(Some(self.current_view()));
        }
        let protection = self.protection.borrow().clone();
        let preview = pages
            .first()
            .filter(|_| crate::preferences::get().include_preview && protection.is_none());
        let thumbnail = preview.and_then(|page| {
            desk_render::Painter::new()
                .and_then(|mut painter| painter.thumbnail_png(page, crate::THUMBNAIL_SIZE))
                .ok()
        });
        (format.save)(&document, thumbnail.as_deref(), protection.as_ref())
    }

    /// Renames a template of My Templates, asking its new name (W023).
    fn rename_template(self: &Rc<Self>, path: PathBuf) {
        let old = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let dialog = adw::AlertDialog::new(
            Some(&tr("Rename Template")),
            Some(&tr("Rename “{name}” in My Templates.").replace("{name}", &old)),
        );
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        let name = adw::EntryRow::builder()
            .title(tr("_Name"))
            .use_underline(true)
            .activates_default(true)
            .text(&old)
            .build();
        list.append(&name);
        dialog.set_extra_child(Some(&list));
        dialog.add_response("cancel", &tr("_Cancel"));
        dialog.add_response("rename", &tr("_Rename"));
        dialog.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("rename"));
        dialog.set_close_response("cancel");
        let enable = {
            let weak = dialog.downgrade();
            move |row: &adw::EntryRow| {
                if let Some(dialog) = weak.upgrade() {
                    let valid = crate::templates::file_name(&row.text()).is_some();
                    dialog.set_response_enabled("rename", valid);
                }
            }
        };
        enable(&name);
        name.connect_changed(enable);
        let weak = Rc::downgrade(self);
        let typed = name.clone();
        dialog.connect_response(None, move |_, response| {
            let Some(this) = weak.upgrade() else { return };
            if response != "rename" {
                return;
            }
            let new = typed.text();
            match crate::templates::rename(&path, &new) {
                Ok(renamed) => {
                    // For New Documents follows the template it names.
                    if let (Some(stem), Some(extension)) = (
                        renamed.file_stem().and_then(|s| s.to_str()),
                        extension(&renamed),
                    ) {
                        crate::templates::renamed_in_preferences(extension, &old, Some(stem));
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => this.alert(
                    &tr("Cannot rename {name}").replace("{name}", &old),
                    &tr("My Templates has a template of this name."),
                ),
                Err(error) => this.alert(
                    &tr("Cannot rename {name}").replace("{name}", &old),
                    &error.to_string(),
                ),
            }
            if let Some(gallery) = &this.gallery {
                gallery.refresh();
            }
        });
        dialog.present(Some(&self.window()));
        name.grab_focus();
    }

    /// Deletes a template of My Templates, after asking: it goes to the
    /// trash (W023).
    fn delete_template(self: &Rc<Self>, path: PathBuf) {
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let dialog = adw::AlertDialog::new(
            Some(&tr("Delete “{name}”?").replace("{name}", &name)),
            Some(&tr("The template goes to the trash.")),
        );
        dialog.add_response("cancel", &tr("_Cancel"));
        dialog.add_response("delete", &tr("_Delete"));
        dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        dialog.connect_response(None, move |_, response| {
            let Some(this) = weak.upgrade() else { return };
            if response != "delete" {
                return;
            }
            match crate::templates::remove(&path) {
                Ok(()) => {
                    if let Some(extension) = extension(&path) {
                        crate::templates::renamed_in_preferences(extension, &name, None);
                    }
                }
                Err(error) => {
                    this.alert(&tr("Cannot delete {name}").replace("{name}", &name), &error);
                }
            }
            if let Some(gallery) = &this.gallery {
                gallery.refresh();
            }
        });
        dialog.present(Some(&self.window()));
    }

    /// Asks where to save a copy of the document as final, with every
    /// tracked change accepted and no comments, and saves it there, still
    /// editing the same file with its changes and comments (REV-07).
    fn save_final(self: &Rc<Self>) {
        self.confirm_typing();
        let weak = Rc::downgrade(self);
        let named = tr("{name} (Final)");
        self.ask_file_named(&tr("Save a Copy as Final"), Some(&named), move |path| {
            let (Some(this), Some(path)) = (weak.upgrade(), path) else {
                return;
            };
            // The copy never takes the place of the document, whose
            // changes and comments it leaves out.
            if this.path.borrow().as_deref() == Some(path.as_path()) {
                this.alert(
                    &tr("Cannot save {name}").replace("{name}", &display_name(&path)),
                    &tr("A copy as final cannot replace the document it is made from. Choose another name or folder."),
                );
                return;
            }
            if this.write_document(&path, &path, true) {
                remember_recent(&path);
            }
        });
    }

    /// Opens the Export dialog in the tab of the format whose files end in
    /// `extension`, and writes the file where it was asked (SF-15): PDF in
    /// the three apps, and Word and EPUB in the app that writes them.
    fn export(self: &Rc<Self>, extension: &str) {
        self.confirm_typing();
        use crate::export_dialog::{self, Format};
        let Some(editor) = self.editor() else { return };
        let window = self.window();
        let window: &gtk::Window = window.upcast_ref();
        let folder = self
            .path
            .borrow()
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_owned);
        let mut formats = vec![Format::pdf(!editor.document().comments().is_empty())];
        if let Some(write) = self.profile.files.and_then(|o| o.word) {
            formats.push(Format::word(write));
        }
        if let Some(write) = self.profile.files.and_then(|o| o.epub) {
            let defaults = self.epub_defaults(&editor);
            formats.push(Format::epub(window, folder.as_deref(), &defaults, write));
        }
        let weak = Rc::downgrade(self);
        export_dialog::present(
            window,
            formats,
            extension,
            folder.as_deref(),
            &self.stem(),
            move |write, path| {
                let Some(this) = weak.upgrade() else { return };
                let Some(editor) = this.editor() else { return };
                let name = display_name(&path);
                let written = write(&editor).and_then(|bytes| {
                    crate::write_replacing(&path, &bytes).map_err(|e| e.to_string())
                });
                match written {
                    Ok(()) => this.toasts.add_toast(adw::Toast::new(
                        &tr("Exported {name}").replace("{name}", &name),
                    )),
                    Err(error) => {
                        this.alert(&tr("Cannot export {name}").replace("{name}", &name), &error);
                    }
                }
            },
        );
    }

    /// What the document gives the EPUB tab of the Export dialog (EXP-09).
    fn epub_defaults(&self, editor: &TextEditor) -> crate::export_dialog::EpubDefaults {
        let document = editor.document();
        let metadata = document.metadata();
        let title = metadata.title.trim();
        let author = metadata.author.trim();
        let mut language = document.language().tag().to_owned();
        if language == "und" {
            crate::language_region::system_language()
                .tag()
                .clone_into(&mut language);
        }
        crate::export_dialog::EpubDefaults {
            title: if title.is_empty() {
                self.stem()
            } else {
                title.to_owned()
            },
            author: if author.is_empty() {
                glib::real_name().to_string_lossy().into_owned()
            } else {
                author.to_owned()
            },
            language: if language == "und" {
                String::new()
            } else {
                language
            },
            page_layout: editor.is_page_layout(),
            has_toc: !document.text_settings().toc.levels.is_empty(),
        }
    }

    /// Prints the document with the print dialog of GNOME (W034,
    /// EXP-03).
    fn print(self: &Rc<Self>) {
        self.confirm_typing();
        let Some(editor) = self.editor() else { return };
        let weak = Rc::downgrade(self);
        let name = self.name.borrow().clone();
        let pages = crate::export::Pages {
            current: self.view.current_page(),
            selected: self.thumbnails.selected_pages(),
        };
        let window = self.window();
        crate::export::print(window.upcast_ref(), &editor, &name, pages, move |error| {
            if let Some(this) = weak.upgrade() {
                this.alert(&tr("Cannot print the document"), &error);
            }
        });
    }

    /// The name of the document without its extension, for the files
    /// made from it.
    fn stem(&self) -> String {
        self.path
            .borrow()
            .as_deref()
            .and_then(Path::file_stem)
            .map_or_else(
                || self.name.borrow().clone(),
                |s| s.to_string_lossy().into_owned(),
            )
    }

    /// Writes the recovery draft of the document, when it has changes
    /// that are not saved nor in the draft yet.
    fn keep_draft(&self) {
        let (Some(opener), Some(held)) = (self.profile.files, self.editor()) else {
            return;
        };
        // A document that saves itself needs no draft (DOC-11).
        if self.autosaves() || !self.draft_due.get() || !held.is_modified() {
            return;
        }
        let draft = self
            .draft
            .borrow_mut()
            .get_or_insert_with(|| crate::recovery::Draft::new(opener.saves.1))
            .clone();
        let name = draft_name(&self.name.borrow(), self.draft_name.borrow().as_ref());
        let written = draft.name_file(&name).is_ok()
            // The draft of a document with a password has it too (W026).
            && crate::save_document(
                opener,
                &held.document(),
                None,
                self.protection.borrow().as_ref(),
                &draft.path,
            )
            .is_ok();
        if written {
            self.draft_due.set(false);
        }
    }

    /// Document Warnings is there when the document has warnings.
    fn enable_warnings(&self) {
        if let Some(action) = self
            .window()
            .lookup_action("warnings")
            .and_downcast::<gio::SimpleAction>()
        {
            action.set_enabled(!self.warnings.borrow().is_empty());
        }
    }

    /// Drops the recovery draft, when what it kept is saved or given up.
    fn drop_draft(&self) {
        if let Some(draft) = self.draft.borrow_mut().take() {
            draft.remove();
        }
        self.draft_due.set(false);
    }

    /// Shows a document that a recovery draft kept, as a new document
    /// with the name it had.
    pub fn recover(self: &Rc<Self>, draft: &crate::recovery::Draft) -> bool {
        let Some(opener) = self.profile.files else {
            return false;
        };
        let name = draft.name();
        let shown_name = if name.is_empty() {
            tr("Untitled")
        } else {
            name.clone()
        };
        let title = tr("{name} (recovered)").replace("{name}", &shown_name);
        let kept = draft.clone();
        let show: Opened<crate::Shown> = Box::new(move |this, shown, protection| {
            // A document with a password keeps it (W026).
            *this.protection.borrow_mut() = protection;
            this.load_copy(shown.document, title.clone());
            *this.draft_name.borrow_mut() = Some((title, name));
            // The draft stays the draft of this window until the
            // document is saved or given up: a second crash before an
            // edit would otherwise lose it (review RV, batch 5).
            *this.draft.borrow_mut() = Some(kept);
        });
        let path = draft.path.clone();
        let attempt: Attempt<crate::Shown> =
            Rc::new(move |password| crate::open_document(opener, &path, password));
        match attempt(None) {
            Ok(shown) => {
                show(self, shown, None);
                true
            }
            // The draft of a document with a password opens with it.
            Err(OpenError::Password { hint, .. }) => {
                self.ask_and_open(shown_name, attempt, hint, false, show);
                true
            }
            Err(OpenError::Failed(_)) => false,
        }
    }

    fn saved_as(&self, path: &Path) {
        self.drop_draft();
        self.draft_name.borrow_mut().take();
        // The file is new: its first version is what was saved now.
        self.opened_kept.set(false);
        self.in_place_refused.set(false);
        self.lossy_pending.set(false);
        self.save_over.borrow_mut().take();
        *self.path.borrow_mut() = Some(path.to_owned());
        self.saw_file(path);
        *self.name.borrow_mut() = display_name(path);
        if let Some(editor) = self.editor() {
            editor.set_file_name(&self.file());
            editor.refresh_fields();
            editor.mark_saved();
        }
        remember_recent(path);
        self.refresh();
    }

    /// The Save dialog, through the file chooser portal in Flatpak. It
    /// offers the name of the document with the extension of the kind the
    /// app saves, in its folder.
    fn ask_file(&self, title: &str, chosen: impl FnOnce(Option<PathBuf>) + 'static) {
        self.ask_file_named(title, None, chosen);
    }

    /// Asks where to save, as [`Self::ask_file`], suggesting the name of
    /// the document as `named` says it, `{name}` standing for it.
    fn ask_file_named(
        &self,
        title: &str,
        named: Option<&str>,
        chosen: impl FnOnce(Option<PathBuf>) + 'static,
    ) {
        let Some(opener) = self.profile.files else {
            return;
        };
        let (kind, extension) = opener.saves;
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(&tr(kind)));
        filter.add_suffix(extension);
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let path = self.path.borrow().clone();
        let stem = path.as_deref().and_then(Path::file_stem).map_or_else(
            || self.name.borrow().clone(),
            |s| s.to_string_lossy().into_owned(),
        );
        let dialog = gtk::FileDialog::builder()
            .title(title)
            .modal(true)
            .filters(&filters)
            .default_filter(&filter)
            .initial_name(format!(
                "{}.{extension}",
                named.map_or(stem.clone(), |n| n.replace("{name}", &stem))
            ))
            .build();
        if let Some(folder) = path.as_deref().and_then(Path::parent) {
            dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
        }
        let window = self.window().clone();
        dialog.save(Some(&self.window()), gio::Cancellable::NONE, move |result| {
            let Some(picked) = result.ok().and_then(|file| file.path()) else {
                chosen(None);
                return;
            };
            let path = with_extension(picked.clone(), extension);
            if !replaces_unasked(&picked, &path) {
                chosen(Some(path));
                return;
            }
            // The dialog asked about the name typed, not about the one
            // with the extension added, which is another file that exists
            // (review RV, batch 5).
            let alert = adw::AlertDialog::new(
                Some(&tr("Replace {name}?").replace("{name}", &display_name(&path))),
                Some(&tr(
                    "A file with this name already exists. Replacing it overwrites its contents.",
                )),
            );
            alert.add_response("cancel", &tr("_Cancel"));
            alert.add_response("replace", &tr("_Replace"));
            alert.set_response_appearance("replace", adw::ResponseAppearance::Destructive);
            alert.set_default_response(Some("cancel"));
            alert.set_close_response("cancel");
            let chosen = std::cell::Cell::new(Some(chosen));
            alert.connect_response(None, move |_, response| {
                if let Some(chosen) = chosen.take() {
                    chosen((response == "replace").then(|| path.clone()));
                }
            });
            alert.present(Some(&window));
        });
    }

    /// Asks for a document, then for which of its styles to bring into
    /// this one, and whether they replace the styles with their names
    /// (STY-10).
    fn import_styles(self: &Rc<Self>) {
        let Some(opener) = self.profile.files else {
            return;
        };
        let (filters, all) = crate::document_filters(opener);
        let dialog = gtk::FileDialog::builder()
            .title(tr("Import Styles"))
            .modal(true)
            .filters(&filters)
            .default_filter(&all)
            .build();
        let weak = Rc::downgrade(self);
        dialog.open(
            Some(&self.window()),
            gio::Cancellable::NONE,
            move |result| {
                let (Some(this), Ok(file)) = (weak.upgrade(), result) else {
                    return;
                };
                let Some(path) = file.path() else { return };
                let name = display_name(&path);
                let package = crate::package_of(&path);
                this.open_asking(
                    name.clone(),
                    Rc::new(move |password| (opener.open)(&package, password)),
                    None,
                    Box::new(move |this, opened, _| this.choose_styles(opened.document, &name)),
                );
            },
        );
    }

    /// Asks which styles of a document to import.
    fn choose_styles(self: &Rc<Self>, source: Document, name: &str) {
        let dialog = adw::AlertDialog::new(
            Some(&tr("Import Styles")),
            Some(&tr("Choose the styles of “{name}” to import.").replace("{name}", name)),
        );
        // The styles in groups by their kind, none chosen at first, as in
        // Pages: Import stays off until one is.
        let groups = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .build();
        let mut checks = Vec::new();
        for (family, heading) in [
            (desk_model::StyleFamily::Paragraph, tr("Paragraph Styles")),
            (desk_model::StyleFamily::Character, tr("Character Styles")),
            (desk_model::StyleFamily::List, tr("List Styles")),
        ] {
            let styles = crate::style_looks::sorted(source.styles(), family);
            if styles.is_empty() {
                continue;
            }
            let label = gtk::Label::builder()
                .label(heading)
                .xalign(0.0)
                .css_classes(["heading"])
                .margin_top(if checks.is_empty() { 0 } else { 12 })
                .build();
            let list = gtk::ListBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .css_classes(["boxed-list"])
                .build();
            for style in styles {
                let check = gtk::CheckButton::new();
                let row = adw::ActionRow::builder()
                    .title(glib::markup_escape_text(&crate::style_looks::shown(&style)))
                    .activatable_widget(&check)
                    .build();
                row.add_prefix(&check);
                list.append(&row);
                checks.push((style.id(), check));
            }
            groups.append(&label);
            groups.append(&list);
        }
        let checks = Rc::new(checks);
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(320)
            .child(&groups)
            .build();
        let select_all = gtk::Button::builder()
            .label(tr("_Select All"))
            .use_underline(true)
            .build();
        let deselect_all = gtk::Button::builder()
            .label(tr("_Deselect All"))
            .use_underline(true)
            .build();
        for (button, active) in [(&select_all, true), (&deselect_all, false)] {
            let checks = Rc::clone(&checks);
            button.connect_clicked(move |_| {
                for (_, check) in checks.iter() {
                    check.set_active(active);
                }
            });
        }
        let buttons = gtk::Box::builder()
            .spacing(6)
            .halign(gtk::Align::End)
            .margin_top(12)
            .build();
        buttons.append(&select_all);
        buttons.append(&deselect_all);
        let replace = adw::SwitchRow::builder()
            .title(tr("Replace Duplicates"))
            .subtitle(tr("Styles with the same names take the imported ones"))
            .build();
        let options = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .margin_top(12)
            .build();
        options.append(&replace);
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        content.append(&scrolled);
        content.append(&buttons);
        content.append(&options);
        dialog.set_extra_child(Some(&content));
        dialog.add_response("cancel", &tr("_Cancel"));
        dialog.add_response("import", &tr("_Import"));
        dialog.set_response_appearance("import", adw::ResponseAppearance::Suggested);
        dialog.set_response_enabled("import", false);
        dialog.set_default_response(Some("import"));
        dialog.set_close_response("cancel");
        for (_, check) in checks.iter() {
            let (dialog, checks) = (dialog.downgrade(), Rc::downgrade(&checks));
            check.connect_toggled(move |_| {
                if let (Some(dialog), Some(checks)) = (dialog.upgrade(), checks.upgrade()) {
                    let any = checks.iter().any(|(_, c)| c.is_active());
                    dialog.set_response_enabled("import", any);
                }
            });
        }
        let weak = Rc::downgrade(self);
        dialog.connect_response(None, move |_, response| {
            let (Some(this), "import") = (weak.upgrade(), response) else {
                return;
            };
            let Some(editor) = this.editor() else { return };
            let ids: Vec<_> = checks
                .iter()
                .filter(|(_, check)| check.is_active())
                .map(|(id, _)| *id)
                .collect();
            if ids.is_empty() {
                return;
            }
            let replace = replace.is_active();
            if let Err(error) = editor.style_edit(&tr("Import Styles"), |edit, _, _| {
                edit.import_styles(&source, &ids, replace)
            }) {
                this.alert(&tr("Cannot Import the Styles"), &error.to_string());
            }
        });
        let weak = Rc::downgrade(self);
        dialog.connect_closed(move |_| {
            if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                editor.focus();
            }
        });
        dialog.present(Some(&self.window()));
    }

    /// Opens the document that a link points to, in its window if it is
    /// open already, and goes to its bookmark (EST-25).
    fn open_linked(self: &Rc<Self>, link: &str) {
        let crate::links::Target::Document { file, bookmark } = crate::links::Target::parse(link)
        else {
            return;
        };
        let folder = self
            .path
            .borrow()
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_owned);
        let Some((path, bookmark)) =
            crate::links::document_file(&file, &bookmark, folder.as_deref())
        else {
            self.alert(
                &tr("Cannot Follow Link"),
                &tr("Save this document first: the link names a file from its folder."),
            );
            return;
        };
        let window = match Self::find_file(&path) {
            Some(window) => window,
            None => {
                let (Some(opener), Some(app)) = (
                    self.profile.files,
                    self.window()
                        .application()
                        .and_then(|a| a.downcast::<adw::Application>().ok()),
                ) else {
                    return;
                };
                let window = Self::new(&app, self.profile);
                window.show();
                // The bookmark is found once the document opens, after
                // its password when it has one.
                window.load_then(
                    opener,
                    &path,
                    Box::new(move |window| {
                        if !bookmark.is_empty()
                            && let Some(editor) = window.editor()
                        {
                            editor.go_to_bookmark(&bookmark);
                        }
                    }),
                );
                return;
            }
        };
        window.show();
        if !bookmark.is_empty()
            && let Some(editor) = window.editor()
        {
            editor.go_to_bookmark(&bookmark);
        }
    }

    /// Opens a copy of the document, untitled, in a new window (DOC-14).
    fn duplicate(&self) {
        self.confirm_typing();
        let (Some(editor), Some(app)) = (
            self.editor(),
            self.window()
                .application()
                .and_then(|a| a.downcast::<adw::Application>().ok()),
        ) else {
            return;
        };
        let stem = self
            .path
            .borrow()
            .as_deref()
            .and_then(Path::file_stem)
            .map_or_else(
                || self.name.borrow().clone(),
                |s| s.to_string_lossy().into_owned(),
            );
        let copy = DocumentWindow::new(&app, self.profile);
        // A duplicate keeps the password, as in Pages (W026).
        *copy.protection.borrow_mut() = self.protection.borrow().clone();
        copy.load_copy(editor.document(), copy_name(&stem));
        copy.view.set_zoom(self.view.zoom());
        copy.window().present();
    }

    /// Opens the merged document of the mail merge, untitled, in a new
    /// window (MAL-04), or says why it cannot.
    fn mail_merge(&self) {
        let (Some(editor), Some(app)) = (
            self.editor(),
            self.window()
                .application()
                .and_then(|a| a.downcast::<adw::Application>().ok()),
        ) else {
            return;
        };
        match crate::mail_merge::merged(&editor) {
            Ok(merged) => {
                let window = DocumentWindow::new(&app, self.profile);
                window.load_copy(merged, tr("Merged Document"));
                window.view.set_zoom(self.view.zoom());
                window.window().present();
            }
            Err(error) => {
                let dialog = adw::AlertDialog::builder()
                    .heading(tr("Cannot Merge"))
                    .body(error)
                    .build();
                dialog.add_response("close", &tr("_Close"));
                dialog.present(Some(&self.window()));
            }
        }
    }

    /// Shows the document as an outline, or as pages (TXT-14).
    fn show_outline(&self, on: bool) {
        if self.editor().is_none() {
            return;
        }
        self.stack
            .set_visible_child_name(if on { "outline" } else { "document" });
        self.outline.set_shown(on);
        if !on && let Some(editor) = self.editor() {
            editor.show_selection();
            editor.focus();
        }
    }

    /// Shows the text in one flow as wide as the window, or as pages
    /// again as they showed before (PXV-01).
    fn show_screen_view(&self, on: bool) {
        let Some(editor) = self.editor() else {
            return;
        };
        if on == editor.screen_view() {
            return;
        }
        if on {
            if editor.is_page_layout() || editor.is_presentation() {
                formatting::set_state(&self.actions, "screen-view", false.to_variant());
                return;
            }
            if self.action_state("outline") {
                self.actions
                    .change_action_state("outline", &false.to_variant());
            }
            let thumbnails = self.action_state("thumbnails");
            self.before_screen
                .set(Some((self.view.zoom(), self.view.fit(), thumbnails)));
            if thumbnails {
                self.actions
                    .change_action_state("thumbnails", &false.to_variant());
            }
            // The text starts at Text Size ▸ Auto.
            self.view
                .set_zoom(geometry::text_size_auto(f64::from(self.window().width())));
            editor.set_screen_view(true);
            // Pages 15.4 always says so, and says what it hides when it
            // hides something (PXV-01).
            let notice = if editor.screen_hides_content() {
                tr("Some content is hidden in Screen View")
            } else {
                tr("Screen View is on")
            };
            self.toasts.add_toast(adw::Toast::new(&notice));
        } else {
            editor.set_screen_view(false);
            self.toasts
                .add_toast(adw::Toast::new(&tr("Screen View is off")));
            if let Some((zoom, fit, thumbnails)) = self.before_screen.take() {
                match fit {
                    Some(fit) => self.view.set_fit(Some(fit)),
                    None => self.view.set_zoom(zoom),
                }
                if thumbnails {
                    self.actions
                        .change_action_state("thumbnails", &true.to_variant());
                }
            }
        }
        self.show_rulers();
        self.refresh();
        editor.show_selection();
        editor.focus();
    }

    /// Deletes the page the cursor is on, after asking (TXT-02).
    fn delete_page(self: &Rc<Self>) {
        let Some(editor) = self.editor() else {
            return;
        };
        let Some(page) = editor.cursor_page() else {
            return;
        };
        let Some((first, last)) = editor.deleted_pages(page) else {
            return;
        };
        // Pages deletes the section of the page and names its pages.
        let (heading, body) = if first == last {
            (
                tr("Delete Page?"),
                tr("Everything on page {n} will be deleted.")
                    .replace("{n}", &(first + 1).to_string()),
            )
        } else {
            (
                tr("Delete Pages?"),
                tr("Pages {first} to {last}, the section of this page, will be deleted.")
                    .replace("{first}", &(first + 1).to_string())
                    .replace("{last}", &(last + 1).to_string()),
            )
        };
        let dialog = adw::AlertDialog::new(Some(&heading), Some(&body));
        dialog.add_response("cancel", &tr("_Cancel"));
        dialog.add_response("delete", &tr("_Delete"));
        dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        dialog.choose(
            Some(&self.window()),
            gio::Cancellable::NONE,
            move |response| {
                if let (Some(this), "delete") = (weak.upgrade(), response.as_str())
                    && let Some(editor) = this.editor()
                {
                    editor.delete_page(page);
                }
            },
        );
    }

    /// Goes back to the document as it was when it opened, as Revert To
    /// ▸ Last Opened of iWork 15 (DOC-11, DOC-12). Nothing is lost: what
    /// the document holds now is kept as a version first.
    fn revert(self: &Rc<Self>) {
        let (Some(opener), Some(path)) = (self.profile.files, self.path.borrow().clone()) else {
            return;
        };
        // Changes not saved yet are saved first, which keeps the file as
        // it was opened as a version, and the changes as the version
        // before the revert (review RV, batch 5).
        if self.asks_to_save_over() {
            // Never saved over while it waits to be asked (D-031): its
            // changes are kept as a version, and the file as it was opened
            // comes back, from its version when another took its place.
            if !self.keep_changes_as_version(&path) {
                return;
            }
            let opened = self
                .opened_kept
                .get()
                .then(|| {
                    crate::versions::Store::for_document(&path)
                        .list()
                        .into_iter()
                        .find(|v| v.kind == crate::versions::Kind::Opened)
                })
                .flatten();
            match opened {
                Some(version) => self.put_in_place(opener, &path, &version),
                None if !self.opened_kept.get() => {
                    self.load_then(
                        opener,
                        &path,
                        Box::new(|this| this.drop_draft_if_read_again()),
                    );
                }
                // A version took the place of the file, and the file as
                // it was opened is gone from its versions.
                None => self.alert(
                    &tr("Cannot Revert"),
                    &tr("The version of the document as it was opened is no longer kept."),
                ),
            }
            return;
        }
        if !self.opened_kept.get() && !self.editor().is_some_and(|d| d.is_modified()) {
            // The file is still as it was opened.
            self.load(opener, &path);
            return;
        }
        if !self.opened_kept.get() && !self.autosave() {
            return;
        }
        let opened = crate::versions::Store::for_document(&path)
            .list()
            .into_iter()
            .find(|v| v.kind == crate::versions::Kind::Opened);
        if let Some(version) = opened {
            self.restore(&version);
        }
    }

    /// Puts an older version in place of the document, keeping what the
    /// document holds now as a version first (DOC-11).
    pub(crate) fn restore(self: &Rc<Self>, version: &crate::versions::Version) {
        let (Some(opener), Some(path)) = (self.profile.files, self.path.borrow().clone()) else {
            return;
        };
        // A file that waits to be asked is not saved over (D-031): its
        // changes are kept as a version instead.
        let kept = if self.asks_to_save_over() {
            self.keep_changes_as_version(&path)
        } else {
            self.autosave()
        };
        if kept {
            self.put_in_place(opener, &path, version);
        }
    }

    /// Puts the bytes of a version in place of the file, keeping the file
    /// as a version first: as opened when it was not kept yet, which a
    /// file read with losses never was. Nothing is replaced when it
    /// cannot be kept.
    fn put_in_place(
        self: &Rc<Self>,
        opener: &'static Opener,
        path: &Path,
        version: &crate::versions::Version,
    ) {
        // The version opens before it takes the place of the file, with
        // its password when it has one, which the window then keeps
        // (W026).
        let source = version.path.clone();
        let known = self.protection.borrow().clone();
        let path = path.to_owned();
        let version_path = version.path.clone();
        self.open_asking(
            display_name(&path),
            Rc::new(move |password| crate::open_document(opener, &source, password)),
            known,
            Box::new(move |this, _, protection| {
                this.put_version_in_place(opener, &path, &version_path, protection);
            }),
        );
    }

    /// Puts the bytes of a version, which opened with `protection`, in the
    /// place of the file, and opens it again.
    fn put_version_in_place(
        self: &Rc<Self>,
        opener: &'static Opener,
        path: &Path,
        version: &Path,
        protection: Option<Protection>,
    ) {
        // A write of the file on another thread ends first, and one that
        // has not started is not made (B-058).
        let file = self.writes.overtake();
        let store = crate::versions::Store::for_document(path);
        if path.exists() {
            let kind = if self.opened_kept.get() {
                crate::versions::Kind::Automatic
            } else {
                crate::versions::Kind::Opened
            };
            if let Err(error) = store.keep(path, kind, crate::versions::now()) {
                self.alert(&tr("Cannot Restore the Version"), &error.to_string());
                return;
            }
            if kind == crate::versions::Kind::Opened {
                self.opened_kept.set(true);
            }
        }
        // The bytes of the version take the place of the file, not the
        // version as Desk reads and writes it again, which may leave out
        // what Desk does not read (review RV, batch 5).
        let replaced =
            std::fs::read(version).and_then(|bytes| crate::write_replacing(path, &bytes));
        drop(file);
        match replaced {
            Ok(()) => {
                // Bytes Desk did not write: whether to save over what it
                // does not read of them is asked again (D-031).
                self.save_over.borrow_mut().take();
                *self.protection.borrow_mut() = protection;
                let opened = self.opened_kept.get();
                self.load_then(
                    opener,
                    path,
                    Box::new(move |this| {
                        this.drop_draft_if_read_again();
                        // The version as opened is kept already.
                        this.opened_kept.set(opened);
                        this.refresh();
                    }),
                );
            }
            Err(error) => self.alert(&tr("Cannot Restore the Version"), &error.to_string()),
        }
    }

    /// Opens an older version in a new window, as an untitled copy, to
    /// take what is needed from it (DOC-11).
    pub(crate) fn open_version_copy(
        self: &Rc<Self>,
        version: &crate::versions::Version,
        name: String,
    ) {
        let (Some(opener), Some(app)) = (
            self.profile.files,
            self.window()
                .application()
                .and_then(|a| a.downcast::<adw::Application>().ok()),
        ) else {
            return;
        };
        let path = version.path.clone();
        let known = self.protection.borrow().clone();
        self.open_asking(
            name.clone(),
            Rc::new(move |password| crate::open_document(opener, &path, password)),
            known,
            Box::new(move |this, shown, protection| {
                let copy = DocumentWindow::new(&app, this.profile);
                // The copy keeps the password of the version (W026).
                *copy.protection.borrow_mut() = protection;
                copy.load_copy(shown.document, name);
                copy.window().present();
            }),
        );
    }

    /// Asks to save the changes before the tab closes (DOC-18), and says
    /// through `done` whether it closes.
    fn ask_to_close(self: &Rc<Self>, done: Box<dyn FnOnce(bool)>) {
        self.confirm_typing();
        // A document that saves itself saves what is left, and closes
        // without asking (DOC-11).
        if self.autosaves() {
            let saved = self.autosave();
            if saved {
                self.drop_draft();
            }
            done(saved);
            return;
        }
        if !self.needs_saving() {
            self.drop_draft();
            done(true);
            return;
        }
        // The tab must be in sight for its dialog to make sense.
        if let Some(tab) = self.tab.get() {
            self.frame().view().set_selected_page(tab);
        }
        if self.route() == SaveRoute::AskFirst {
            self.ask_to_close_unread(done);
            return;
        }
        // The dialog of GNOME apps, rather than Don't Save of Pages.
        let dialog = adw::AlertDialog::new(
            Some(&tr("Save Changes?")),
            Some(
                &tr("“{name}” contains unsaved changes. Changes which are not saved will be permanently lost.")
                    .replace("{name}", &self.name.borrow()),
            ),
        );
        dialog.add_response("cancel", &tr("_Cancel"));
        dialog.add_response("discard", &tr("_Discard"));
        dialog.add_response("save", &tr("_Save"));
        dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("save"));
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        dialog.choose(
            Some(&self.window()),
            gio::Cancellable::NONE,
            move |response| {
                let Some(this) = weak.upgrade() else {
                    done(false);
                    return;
                };
                match response.as_str() {
                    "discard" => {
                        this.drop_draft();
                        done(true);
                    }
                    "save" => {
                        let weak = Rc::downgrade(&this);
                        this.save(move |saved| {
                            if let (true, Some(this)) = (saved, weak.upgrade()) {
                                this.drop_draft();
                            }
                            done(saved);
                        });
                    }
                    _ => done(false),
                }
            },
        );
    }

    /// Asks what to do with the changes of a file that Desk did not read
    /// whole, or that another program changed, before its tab closes, in
    /// one dialog: leave them out, save them as a new file, or save over
    /// the file (D-031, D-108).
    fn ask_to_close_unread(self: &Rc<Self>, done: Box<dyn FnOnce(bool)>) {
        let body = if self.changed_outside.get() {
            tr(
                "“{name}” contains unsaved changes, and another program changed the file after Desk opened it. Saving over it leaves out those changes, and saving as a new file keeps the file as it is.",
            )
        } else {
            tr(
                "“{name}” contains unsaved changes. Desk did not read everything in this file, as Document Warnings lists: saving over it leaves out what Desk did not read, and saving as a new file keeps the file as it is.",
            )
        };
        let dialog = adw::AlertDialog::new(
            Some(&tr("Save Changes?")),
            Some(&body.replace("{name}", &self.name.borrow())),
        );
        dialog.add_response("cancel", &tr("_Cancel"));
        dialog.add_response("discard", &tr("_Discard"));
        dialog.add_response("over", &tr("Save _Over"));
        dialog.add_response("new", &tr("Save as _New File"));
        dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
        dialog.set_response_appearance("over", adw::ResponseAppearance::Destructive);
        dialog.set_response_appearance("new", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("new"));
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        dialog.choose(
            Some(&self.window()),
            gio::Cancellable::NONE,
            move |response| {
                let Some(this) = weak.upgrade() else {
                    done(false);
                    return;
                };
                let after = {
                    let weak = Rc::downgrade(&this);
                    move |saved: bool| {
                        if let (true, Some(this)) = (saved, weak.upgrade()) {
                            this.drop_draft();
                        }
                        done(saved);
                    }
                };
                match response.as_str() {
                    "discard" => after(true),
                    "over" => this.save_over(after),
                    "new" => this.save_as(after),
                    _ => after(false),
                }
            },
        );
    }

    /// Full screen hides the header bar until the pointer reaches the top
    /// of the screen; the zoom and the count stay over the document, and Esc leaves it
    /// (DOC-07). A window always opens in the normal mode.
    fn connect_fullscreen(self: &Rc<Self>, leave: &gtk::Button, backdrop: &gtk::ColorDialogButton) {
        let weak = Rc::downgrade(self);
        let leave = leave.downgrade();
        let button = backdrop.downgrade();
        self.on_window
            .connect(&self.window(), "fullscreened", move |window| {
                let Some(this) = weak.upgrade() else { return };
                let fullscreen = window.is_fullscreen();
                this.toolbar_view.set_reveal_top_bars(!fullscreen);
                // The navigation sidebar leaves room for the pages in full
                // screen and comes back after (GNM-12).
                if fullscreen {
                    this.nav_before_fullscreen
                        .set(this.nav_split.shows_sidebar());
                    this.nav_split.set_show_sidebar(false);
                } else if this.nav_before_fullscreen.replace(false) {
                    this.nav_split.set_show_sidebar(true);
                }
                if let Some(leave) = leave.upgrade() {
                    leave.set_visible(fullscreen);
                }
                if let Some(button) = button.upgrade() {
                    button.set_visible(fullscreen);
                    this.view
                        .set_backdrop(fullscreen.then(|| formatting::from_gdk(&button.rgba())));
                }
            });
        let weak = Rc::downgrade(self);
        backdrop.connect_rgba_notify(move |button| {
            let Some(this) = weak.upgrade() else { return };
            if this.window().is_fullscreen() {
                this.view
                    .set_backdrop(Some(formatting::from_gdk(&button.rgba())));
            }
        });

        let motion = gtk::EventControllerMotion::new();
        let weak: Weak<Self> = Rc::downgrade(self);
        motion.connect_motion(move |_, _, y| {
            let Some(this) = weak.upgrade() else { return };
            if !this.window().is_fullscreen() {
                return;
            }
            let revealed = this.toolbar_view.reveals_top_bars();
            if !revealed && y <= REVEAL_EDGE {
                this.toolbar_view.set_reveal_top_bars(true);
            } else if revealed && y > f64::from(this.header.height()) + REVEAL_EDGE * 4.0 {
                this.toolbar_view.set_reveal_top_bars(false);
            }
        });
        self.add_window_controller(motion);

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let Some(this) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            // The text of a cell and a formula take them before the window
            // does.
            let on_canvas = this.view.area().has_focus();
            if this.editor().is_some_and(|e| {
                (on_canvas && e.breaks_cell_text(key, modifiers)) || e.formula_key(key, modifiers)
            }) {
                return glib::Propagation::Stop;
            }
            let held = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK;
            if modifiers & held == gdk::ModifierType::CONTROL_MASK
                && this.command_state.get().is_some_and(|s| s.objects > 0)
                && let Some((_, action)) = commands::SHIFTED.iter().find(|(k, _)| *k == key)
            {
                let _ = this.root.activate_action(action, None);
                return glib::Propagation::Stop;
            }
            let window = this.window();
            if key == gdk::Key::Escape
                && modifiers.is_empty()
                && window.is_fullscreen()
                && window.visible_dialog().is_none()
            {
                window.unfullscreen();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        self.add_window_controller(keys);
    }

    /// Puts Find and Media in the header bar to work, and adds Search
    /// Commands (INT-14, GNM-10).
    fn connect_header(self: &Rc<Self>, find_toggle: &gtk::ToggleButton) {
        // Find is down while the find bar shows.
        self.find
            .widget()
            .bind_property("search-mode-enabled", find_toggle, "active")
            .sync_create()
            .build();
        let weak = Rc::downgrade(self);
        find_toggle.connect_clicked(move |toggle| {
            if let Some(this) = weak.upgrade() {
                if toggle.is_active() {
                    this.find.present();
                } else {
                    this.find.widget().set_search_mode(false);
                }
            }
        });
        // Under 400 px Find leaves the header bar for the main menu
        // (D-070): its item there is on exactly while the button is hidden.
        let in_menu = gio::SimpleAction::new("find-in-menu", None);
        find_toggle
            .bind_property("visible", &in_menu, "enabled")
            .invert_boolean()
            .sync_create()
            .build();
        let weak = Rc::downgrade(self);
        in_menu.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.actions.activate_action("find", None);
            }
        });
        self.actions.add_action(&in_menu);

        // The kinds of a new table in the styles of the document, drawn
        // again each time the popover of the Table button opens; a click
        // inserts one (PXV-14, T051).
        let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
        holder.set_margin_top(6);
        holder.set_margin_bottom(6);
        holder.set_margin_start(6);
        holder.set_margin_end(6);
        let popover = gtk::Popover::builder().child(&holder).build();
        self.table_button.set_popover(Some(&popover));
        // With Alt, the button draws a table instead (B-346).
        let click = gtk::GestureClick::builder()
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |click, _, _, _| {
            let alt = click.current_event_state();
            if alt.contains(gdk::ModifierType::ALT_MASK)
                && let Some(this) = weak.upgrade()
            {
                click.set_state(gtk::EventSequenceState::Claimed);
                this.actions.activate_action("draw-table", None);
            }
        });
        self.table_button.add_controller(click);
        let weak = Rc::downgrade(self);
        popover.connect_show(move |popover| {
            let Some(editor) = weak.upgrade().and_then(|this| this.editor()) else {
                return;
            };
            while let Some(child) = holder.first_child() {
                holder.remove(&child);
            }
            let weak_popover = popover.downgrade();
            let target = editor.clone();
            let document = editor.document();
            let (styles, spreadsheet) = (document.table_styles(), document.is_spreadsheet());
            holder.append(&crate::table_styles::new_tables(
                styles,
                spreadsheet,
                move |style, kind| {
                    if let Some(popover) = weak_popover.upgrade() {
                        popover.popdown();
                    }
                    target.insert_table_of(Some(style), Some(kind));
                },
            ));
        });

        self.add_chart_popover();

        // The Media Browser goes in the popover when it first opens.
        let (popover, holder) = header::media_popover();
        self.media_button.set_popover(Some(&popover));
        let weak = Rc::downgrade(self);
        popover.connect_show(move |_| {
            if let Some(this) = weak.upgrade()
                && holder.first_child().is_none()
            {
                let browser = this.media_browser();
                browser.widget().set_vexpand(true);
                holder.append(browser.widget());
            }
        });

        let search = gio::SimpleAction::new("command-search", None);
        let weak = Rc::downgrade(self);
        search.connect_activate(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            let opens = this.profile.files.is_some();
            let own = |menu| {
                this.area
                    .as_ref()
                    .and_then(|area: &Rc<dyn AppArea>| area.menu(menu))
            };
            let (view, insert) =
                header::menus(this.profile, &this.controls.navigation, true, false, &own);
            // In the order of the menus of iWork, as screen */86-commands
            // lists them: Insert, Slide and Play, View, then the rest.
            let mut menus: Vec<(String, gio::MenuModel)> = vec![(tr("Insert"), insert.upcast())];
            if this.profile.presents() {
                menus.push((tr("Slide"), slides::slide_menu().upcast()));
                menus.push((tr("Play"), slides::play_menu().upcast()));
                // For the text of a box, which the mockup of the Insert menu
                // does not draw (S094).
                let breaks = gio::Menu::new();
                breaks.append_item(&commands::item("win.insert-column-break"));
                menus.push((tr("Insert"), breaks.upcast()));
            }
            menus.push((tr("View"), view.upcast()));
            // The menus of what an area alone shows, such as a sheet.
            if let Some(more) = own(crate::app_area::Menu::Search) {
                menus.push((this.profile.info.name.to_owned(), more));
            }
            let main = header::with_section(
                header::main_menu(
                    this.profile,
                    this.profile.files.map(|o| o.filters),
                    &gio::Menu::new(),
                ),
                own(crate::app_area::Menu::Main),
            );
            menus.extend(
                [
                    (tr("Main Menu"), main),
                    (tr("Main Menu"), header::more_commands(opens)),
                    (tr("Edit"), undo_menu(this.history())),
                    (tr("Edit"), edit_menu()),
                    (tr("Format"), format_menu()),
                    (tr("Arrange"), objects::arrange_menu()),
                ]
                .into_iter()
                .map(|(name, menu)| (name, menu.upcast())),
            );
            menus.extend(this.inspector.text().search_menus());
            menus.push((tr("Objects"), crate::format_pane::object_menu().upcast()));
            let chart = this.editor().and_then(|editor| editor.selected_chart());
            let charts = chart_commands::search_menu(chart.as_deref());
            menus.push((tr("Chart"), charts.upcast()));
            command_search::present(
                &this.window(),
                this.actions.upcast_ref(),
                this.profile,
                &menus,
            );
        });
        self.actions.add_action(&search);
    }

    fn add_actions(self: &Rc<Self>) {
        // Paste turns on and off with what the clipboard holds (B-168
        // AC-10).
        // shortcut: the handler outlives its document, when documents open by the thousand
        if let Some(display) = gdk::Display::default() {
            let weak = Rc::downgrade(self);
            display.clipboard().connect_changed(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.apply_rules();
                }
            });
        }
        let simple: [(&str, WindowAction); 32] = [
            ("move-tab", |this| this.frame().move_out(&this.root)),
            ("merge-windows", |this| this.frame().merge_all()),
            ("next-inspector-tab", |this| this.step_inspector_tab(true)),
            ("previous-inspector-tab", |this| {
                this.step_inspector_tab(false)
            }),
            ("go-to", |this| this.show_go_to()),
            ("warnings", |this| this.show_warnings()),
            ("set-password", Self::choose_password),
            ("change-password", Self::choose_password),
            ("unlock-document", |this| this.set_locked(false)),
            // Edit in the table of contents of the sidebar: the styles it
            // lists are in the Document tab of the Inspector (W011).
            ("edit-toc", |this| {
                this.actions
                    .change_action_state("inspector", &true.to_variant());
                this.inspector.show_toc_settings();
            }),
            ("versions", |this| this.browse_versions()),
            ("save", |this| this.save(|_| {})),
            ("save-as", |this| this.save_as(|_| {})),
            ("save-as-template", Self::save_as_template),
            ("convert-to-page-layout", Self::ask_convert_to_page_layout),
            // Zoom to Selection (B-027); in Screen View, the size of the
            // text as it is.
            ("zoom-to-selection", |this| {
                let screen = this.editor().is_some_and(|e| e.screen_view());
                match this.view.selection_bounds() {
                    _ if screen => this.view.set_zoom(geometry::DEFAULT_ZOOM),
                    Some((page, bounds)) => this.view.zoom_to_box(page, bounds),
                    None => this.window().error_bell(),
                }
            }),
            ("convert-to-word-processing", |this| {
                if let Some(editor) = this.editor() {
                    editor.convert_to_word_processing();
                }
            }),
            ("reduce-file-size", Self::ask_reduce_file_size),
            ("save-copy", Self::save_copy),
            ("move-to", Self::move_to_folder),
            ("save-final", Self::save_final),
            ("export-pdf", |this| this.export("pdf")),
            ("export-word", |this| this.export("docx")),
            ("export-epub", |this| this.export("epub")),
            ("print", Self::print),
            ("duplicate", |this| this.duplicate()),
            ("revert", Self::revert),
            ("properties", |this| {
                let Some(held) = this.editor() else { return };
                let document = held.document();
                let change = move |metadata| {
                    let set = move |edit: &mut desk_model::Edit| edit.set_metadata(metadata);
                    held.change_document("Change Document Info", set);
                };
                let path = this.path.borrow().clone();
                crate::properties::show(&this.window(), &document, path.as_deref(), change);
            }),
            ("language-region", |this| {
                if let Some(editor) = this.editor() {
                    crate::language_region::present(&this.window(), &editor);
                }
            }),
            ("fullscreen", |this| {
                if this.window().is_fullscreen() {
                    this.window().unfullscreen();
                } else {
                    this.window().fullscreen();
                }
            }),
            // Ctrl+W closes the tab, as in GNOME.
            ("close", |this| this.frame().close(&this.root)),
            ("tab-overview", |this| this.frame().show_overview()),
        ];
        let template = gio::SimpleAction::new("new-from-template", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        template.connect_activate(move |_, target| {
            let (Some(this), Some(target)) = (weak.upgrade(), target.and_then(|t| t.str())) else {
                return;
            };
            let format = this.profile.files.and_then(|o| o.template);
            let start = format.map_or(crate::new_text as fn(&str) -> Document, |f| f.start);
            this.load_untitled(start(target), this.untitled());
        });
        self.actions.add_action(&template);
        // My Templates of the chooser (W018, W023): a new document from
        // one, and Rename and Delete, each naming the file of the template.
        let path_actions: [(&str, PathAction); 3] = [
            ("new-from-file", |this, path| {
                if let Some(opener) = this.profile.files {
                    this.load(opener, &path);
                }
            }),
            ("rename-template", Self::rename_template),
            ("delete-template", Self::delete_template),
        ];
        for (name, run) in path_actions {
            let action = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, target| {
                let (Some(this), Some(path)) = (weak.upgrade(), target.and_then(|t| t.str()))
                else {
                    return;
                };
                run(&this, PathBuf::from(path));
            });
            self.actions.add_action(&action);
        }
        for (name, run) in simple {
            let weak = Rc::downgrade(self);
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    run(&this);
                }
            });
            self.actions.add_action(&action);
        }
        self.enable_warnings();

        let weak = Rc::downgrade(self);
        let zoom = gio::SimpleAction::new("zoom", Some(glib::VariantTy::STRING));
        zoom.connect_activate(move |_, parameter| {
            let (Some(this), Some(value)) =
                (weak.upgrade(), parameter.and_then(|p| p.get::<String>()))
            else {
                return;
            };
            let view = &this.view;
            // In Screen View the zoom sets the size of the text, and the
            // flow is always as wide as the window (PXV-01).
            let screen = this.editor().is_some_and(|e| e.screen_view());
            let value = match value.as_str() {
                "fit-width" | "fit-page" | "content" if screen => {
                    geometry::DEFAULT_ZOOM.to_string()
                }
                _ => value,
            };
            let zoom = match value.as_str() {
                // Its keys are those of View > Text Size of Pages.
                "in" if screen => geometry::text_bigger(view.zoom()),
                "out" if screen => geometry::text_smaller(view.zoom()),
                "in" => geometry::zoom_in(view.zoom()),
                "out" => geometry::zoom_out(view.zoom()),
                // The zoom then follows the window (INT-08).
                "fit-width" => return view.set_fit(Some(geometry::Fit::Width)),
                "fit-page" => return view.set_fit(Some(geometry::Fit::Page)),
                // Zoom to Fit Content (B-027).
                "content" => {
                    if let Some(page) = view.current_page() {
                        let beyond = this.editor().and_then(|e| e.objects_bounds(page));
                        view.zoom_to_content(page, beyond);
                    }
                    return;
                }
                level => level.parse().unwrap_or(geometry::DEFAULT_ZOOM),
            };
            view.set_zoom(zoom);
        });
        self.actions.add_action(&zoom);

        // One page to a row, or two side by side (INT-08).
        let weak = Rc::downgrade(self);
        let layout = gio::SimpleAction::new_stateful(
            "page-layout",
            Some(glib::VariantTy::STRING),
            &"one".to_variant(),
        );
        layout.connect_activate(move |action, parameter| {
            let (Some(this), Some(value)) =
                (weak.upgrade(), parameter.and_then(|p| p.get::<String>()))
            else {
                return;
            };
            action.set_state(&value.to_variant());
            this.view.set_columns(if value == "two" { 2 } else { 1 });
        });
        self.actions.add_action(&layout);

        for (name, run) in [
            ("undo", TextEditor::undo as fn(&TextEditor)),
            ("redo", TextEditor::redo),
            ("cut", TextEditor::cut),
            ("copy", TextEditor::copy),
            ("paste", TextEditor::paste),
            ("paste-match-style", TextEditor::paste_matching_style),
            ("select-all", TextEditor::select_all),
            ("deselect-all", TextEditor::deselect_all),
            ("next-object", TextEditor::go_to_next_object),
            ("special-characters", TextEditor::special_characters),
            ("make-upper-case", |e: &TextEditor| {
                e.change_case(CaseChange::Upper);
            }),
            ("make-lower-case", |e: &TextEditor| {
                e.change_case(CaseChange::Lower);
            }),
            ("capitalize", |e: &TextEditor| {
                e.change_case(CaseChange::Capitalize);
            }),
            ("full-width", |e: &TextEditor| {
                e.change_case(CaseChange::FullWidth);
            }),
            ("half-width", |e: &TextEditor| {
                e.change_case(CaseChange::HalfWidth);
            }),
            ("convert-quotes", TextEditor::convert_quotes),
            ("reverse-columns", TextEditor::reverse_columns),
        ] {
            let weak = Rc::downgrade(self);
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(move |_, _| {
                let Some(this) = weak.upgrade() else { return };
                if field_takes(&this.window(), name) || this.chart_data.takes(name) {
                    return;
                }
                // Pages selected in the thumbnails take Cut, Copy and Paste.
                if matches!(name, "cut" | "copy" | "paste") && this.thumbnails.take_shortcut(name) {
                    return;
                }
                if name == "undo" {
                    crate::rows::confirm_text(&this.window());
                }
                if let Some(editor) = this.editor() {
                    run(&editor);
                }
            });
            self.actions.add_action(&action);
        }
        self.add_format_actions();
        self.refresh();
    }

    /// The toggles of the Format pane, Show Invisibles and the Inspector,
    /// whose states follow the selection.
    fn add_format_actions(self: &Rc<Self>) {
        for mark in LetterMark::ALL {
            let action = gio::SimpleAction::new_stateful(mark.action(), None, &false.to_variant());
            let weak = Rc::downgrade(self);
            action.connect_change_state(move |action, value| {
                let (Some(this), Some(on)) = (weak.upgrade(), value.and_then(|v| v.get::<bool>()))
                else {
                    return;
                };
                action.set_state(&on.to_variant());
                if let Some(editor) = this.editor() {
                    editor.set_mark(mark, on);
                }
            });
            self.actions.add_action(&action);
        }

        for step in LetterStep::ALL {
            let action = gio::SimpleAction::new(step.action(), None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                    editor.step_letters(step);
                }
            });
            self.actions.add_action(&action);
        }

        let align = gio::SimpleAction::new_stateful(
            "align",
            Some(glib::VariantTy::STRING),
            &"left".to_variant(),
        );
        let weak = Rc::downgrade(self);
        align.connect_change_state(move |action, value| {
            let (Some(this), Some(value)) = (weak.upgrade(), value) else {
                return;
            };
            let Some(target) = value.get::<String>() else {
                return;
            };
            action.set_state(value);
            if let Some(editor) = this.editor() {
                editor.align(&target);
            }
        });
        self.actions.add_action(&align);

        // Reverse Text Direction of Pages 15.4 (W071): the paragraph runs
        // the other way, and its alignment goes to the other side, as the
        // start of its lines does.
        let direction =
            gio::SimpleAction::new_stateful("text-direction", None, &false.to_variant());
        let weak = Rc::downgrade(self);
        direction.connect_activate(move |action, _| {
            let Some(this) = weak.upgrade() else { return };
            let Some(editor) = this.editor() else { return };
            // The toggle says which way the selection turns; each paragraph
            // keeps its own alignment, mirrored.
            let format = editor.format();
            let reversed = if format.paragraphs_differ(|t| t.paragraph.direction) {
                desk_model::Direction::RightToLeft
            } else {
                format.paragraph.direction.reversed()
            };
            action.set_state(&reversed.is_rtl().to_variant());
            editor.set_paragraph_direction(reversed);
        });
        self.actions.add_action(&direction);

        for (name, out) in [("decrease-indent", true), ("increase-indent", false)] {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                    editor.indent(out);
                }
            });
            self.actions.add_action(&action);
        }

        // Lock in the main menu, which the banner of a locked document
        // undoes (W027).
        let lock = gio::SimpleAction::new_stateful("lock-document", None, &false.to_variant());
        let weak = Rc::downgrade(self);
        lock.connect_change_state(move |_, value| {
            if let (Some(this), Some(on)) = (weak.upgrade(), value.and_then(|v| v.get::<bool>())) {
                this.set_locked(on);
            }
        });
        self.actions.add_action(&lock);

        self.add_view_actions();
        self.add_navigation_actions();
        self.add_pane_actions();
        self.add_style_actions();
        self.add_insert_actions();
        self.add_merge_actions();
        self.add_page_actions();
        self.add_find_actions();
        self.add_object_actions();
        self.add_table_actions();
        self.add_spelling_actions();
        self.add_comment_actions();
        self.add_tracking_actions();
        self.add_field_actions();
    }

    /// Gives the right sidebar the width of the level and the tabs of the
    /// Inspector, or the narrowest below 720 px. Libadwaita never gives the
    /// sidebar less than its minimum, so a language whose titles do not fit
    /// widens the pane past this width instead of cutting them (D-080, B-232).
    fn fit_side(&self) {
        let width = if self.nav_split.is_collapsed() {
            INSPECTOR_WIDTH
        } else {
            f64::from(self.inspector.width())
        };
        self.split.set_min_sidebar_width(width);
        self.split.set_max_sidebar_width(width);
    }

    /// Shows the functions in the place of the Inspector while a formula is
    /// edited (T104 AC-1).
    fn sync_functions(&self) {
        let editor = self.editor().filter(TextEditor::formula_open);
        let functions = self.functions.widget();
        let shown = self.side.visible_child().as_ref() == Some(functions);
        match (&editor, shown) {
            (Some(editor), false) => {
                self.functions.open(editor.locale());
                self.side.set_visible_child(functions);
                self.functions.follow(editor.function_in_formula());
            }
            (Some(editor), true) => self.functions.follow(editor.function_in_formula()),
            (None, true) => {
                if let Some(inspector) = self.side.first_child() {
                    self.side.set_visible_child(&inspector);
                }
            }
            _ => {}
        }
    }

    /// Shows the Inspector in the right sidebar, or hides it.
    fn show_side(&self, on: bool) {
        self.split.set_show_sidebar(on);
        self.fit_side();
        self.sync_side();
    }

    /// Gives the keyboard back to the document, or to the formula, when a
    /// sidebar over it goes away: Libadwaita gives it to the header bar.
    fn focus_after(&self, split: &adw::OverlaySplitView) {
        if !split.is_collapsed() || split.shows_sidebar() {
            return;
        }
        let editor = self.editor();
        glib::idle_add_local_once(move || match editor {
            Some(editor) if editor.formula_open() => editor.focus_formula(),
            Some(editor) => editor.focus(),
            None => {}
        });
    }

    /// Puts the state of the toggle of the right sidebar in step with what
    /// it shows.
    fn sync_side(&self) {
        let on = self.split.shows_sidebar();
        formatting::set_state(&self.actions, "inspector", on.to_variant());
        self.sync_inspector_tabs();
        // Update of the paragraph style is worked out only while the
        // Inspector shows.
        if on {
            self.show_format();
        }
    }

    /// Turns the next and the previous tab of the Inspector on while it
    /// shows a level with more than one, as Pages does (PS-1313).
    fn sync_inspector_tabs(&self) {
        let on = self.split.shows_sidebar() && self.inspector.has_other_tabs();
        for action in ["next-inspector-tab", "previous-inspector-tab"] {
            self.enable(action, on);
        }
    }

    /// Comment, on the selection or the word at the cursor, which the
    /// Comments page of the sidebar writes, and Next and Previous Comment
    /// (W149).
    fn add_comment_actions(self: &Rc<Self>) {
        let insert = gio::SimpleAction::new("insert-comment", None);
        let weak = Rc::downgrade(self);
        insert.connect_activate(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            let Some(range) = this.editor().and_then(|e| e.comment_target()) else {
                this.window().error_bell();
                return;
            };
            // A cell has one comment: Comment goes to it.
            if let Some(id) = this.editor().and_then(|e| e.target_comment(range)) {
                if this.nav_shows("comments") {
                    this.comments.show_current(Some(id));
                } else {
                    this.show_bubble(id);
                }
                return;
            }
            this.reveal_comments();
            // On the sheet or the slide itself, in its box there.
            if let (Some(editor), crate::editing::CommentTarget::Surface(on)) =
                (this.editor(), range)
            {
                editor.comment_on_surface(on);
                return;
            }
            // In the Comments page when it shows, or else in a bubble at
            // the text, as Pages 15.4 writes it.
            if this.nav_shows("comments") {
                this.comments.start_comment(range);
            } else if let Some(at) = this.editor().and_then(|e| e.target_anchor(range)) {
                this.bubble.start_comment(range);
                this.show_bubble_at(at, None);
            } else {
                this.show_nav_page("comments");
                this.comments.start_comment(range);
            }
        });
        self.actions.add_action(&insert);
        // Highlight: a comment without text on the text selected, and
        // Remove Highlights and Comments on it (W059, PXV-19).
        let highlight = gio::SimpleAction::new("insert-highlight", None);
        let weak = Rc::downgrade(self);
        highlight.connect_activate(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            this.reveal_comments();
            let author = crate::comments_page::author();
            if this
                .editor()
                .and_then(|e| e.add_highlight(&author))
                .is_none()
            {
                this.window().error_bell();
            }
        });
        self.actions.add_action(&highlight);
        let remove = gio::SimpleAction::new("remove-comments", None);
        let weak = Rc::downgrade(self);
        remove.connect_activate(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            if this
                .editor()
                .is_none_or(|e| e.remove_comments_in_selection() == 0)
            {
                this.window().error_bell();
            }
        });
        self.actions.add_action(&remove);
        // Author Color: the colour of the author of this computer in the
        // document, as View > Comments & Changes > Author Color of Pages
        // 15.4 (W150).
        let color = gio::SimpleAction::new_stateful(
            "author-color",
            Some(glib::VariantTy::STRING),
            &desk_model::AuthorColor::Yellow.key().to_variant(),
        );
        let weak = Rc::downgrade(self);
        color.connect_activate(move |action, value| {
            let Some(this) = weak.upgrade() else { return };
            let Some(color) = value
                .and_then(|v| v.get::<String>())
                .and_then(|k| desk_model::AuthorColor::from_key(&k))
            else {
                return;
            };
            if let Some(editor) = this.editor() {
                editor.set_local_author_color(color);
                // What the document has, should the edit be refused.
                action.set_state(&editor.local_author_color().key().to_variant());
            }
        });
        self.actions.add_action(&color);
        for (name, forward) in [("next-comment", true), ("previous-comment", false)] {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                let Some(this) = weak.upgrade() else { return };
                match this.editor().and_then(|e| e.go_to_review_item(forward)) {
                    Some(crate::editing::ReviewItem::Comment(id)) => {
                        this.reveal_comments();
                        if !this.nav_shows("comments") {
                            this.show_bubble(id);
                        }
                    }
                    Some(crate::editing::ReviewItem::Change(_)) => {
                        // At the change selected, in the colour of its
                        // author (REV-04), in place of the bubble of the
                        // comment before it.
                        this.bubble_popover.popdown();
                        match this.current_change_bubble() {
                            Some(bubble) => this.change_bubble.show(&bubble, &this.view),
                            None => this.change_bubble.hide(),
                        }
                    }
                    None => this.window().error_bell(),
                }
            });
            self.actions.add_action(&action);
        }
    }

    /// Shows what a search found where the page does not: in the presenter
    /// notes, or in the text of a comment. The keyboard stays where it is,
    /// for the next match, so the comment shows in the sidebar, or in its
    /// bubble while the sidebar lists the results of the search.
    fn show_found(&self, found: &Match) {
        self.leave_light_table();
        self.find.show_place();
        match found {
            Match::Notes { range, .. } => self.show_found_notes(range),
            Match::Comment { id, .. } => {
                self.reveal_comments();
                let comment = self.editor().map(|e| e.document());
                let comment = comment.and_then(|d| d.comments().get(*id).cloned());
                // The box of one on the sheet or the slide itself shows it.
                if comment.is_none_or(|c| c.surface.is_some()) {
                    return;
                }
                if self.nav_shows("search") {
                    self.show_bubble(*id);
                } else {
                    self.show_nav_page("comments");
                    self.comments.show_current(Some(*id));
                }
            }
            Match::Text(_) | Match::Cell { .. } | Match::Chart { .. } => {}
        }
    }

    /// Shows the marks of the comments again, when they are hidden and one
    /// is written or gone to.
    fn reveal_comments(&self) {
        if !self.action_state("show-comments") {
            self.actions
                .change_action_state("show-comments", &true.to_variant());
        }
    }

    /// The bar of comments and changes as the document and the selection
    /// are now (REV-02).
    fn show_review_bar(&self) {
        if self.profile.writes() {
            self.review_bar.show(self.editor().as_ref());
        }
        // And the bar of drawing, while a drawing is drawn (W117).
        self.drawing_bar.show(self.editor().as_ref());
        self.object_bar
            .show(self.editor().and_then(|e| crate::object_bar::Mode::of(&e)));
        // The bubble of a change stays while its change is selected.
        if let Some(id) = self.change_bubble.shown() {
            match self.current_change_bubble() {
                Some(bubble) if bubble.id == id => self.change_bubble.show(&bubble, &self.view),
                _ => self.change_bubble.hide(),
            }
        }
    }

    /// The bubble of the change selected, if one is.
    fn current_change_bubble(&self) -> Option<crate::editing::ChangeBubble> {
        self.editor()?
            .change_bubble(&crate::comments_page::author())
    }

    /// Track Changes and Turn Off Tracking, Paused and On, Accept All and
    /// Reject All Changes, and Previous and Next of the bar of comments
    /// and changes (W148, REV-02, REV-03).
    fn add_tracking_actions(self: &Rc<Self>) {
        if !self.profile.writes() {
            return;
        }
        // Checked while changes are tracked, on or paused.
        let track = gio::SimpleAction::new_stateful("track-changes", None, &false.to_variant());
        let weak = Rc::downgrade(self);
        track.connect_activate(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            let Some(editor) = this.editor() else { return };
            if editor.tracking() == desk_model::Tracking::Off {
                editor.set_tracking(desk_model::Tracking::On);
            } else if editor.has_changes() {
                this.ask_turn_off_tracking();
            } else if !editor.turn_off_tracking(None) {
                this.window().error_bell();
            }
        });
        self.actions.add_action(&track);
        // How the changes show, which the document keeps (REV-04).
        let markup = gio::SimpleAction::new_stateful(
            "markup",
            Some(glib::VariantTy::STRING),
            &desk_model::Markup::Markup.key().to_variant(),
        );
        let weak = Rc::downgrade(self);
        markup.connect_activate(move |action, value| {
            let Some(this) = weak.upgrade() else { return };
            let Some(markup) = value
                .and_then(|v| v.get::<String>())
                .and_then(|k| desk_model::Markup::from_key(&k))
            else {
                return;
            };
            if let Some(editor) = this.editor() {
                editor.set_markup(markup);
                action.set_state(&editor.markup().key().to_variant());
            }
        });
        self.actions.add_action(&markup);
        // On records changes; off, Paused, makes them as they are.
        let on = gio::SimpleAction::new_stateful("tracking-on", None, &false.to_variant());
        let weak = Rc::downgrade(self);
        on.connect_change_state(move |action, value| {
            let Some(this) = weak.upgrade() else { return };
            let Some(on) = value.and_then(|v| v.get::<bool>()) else {
                return;
            };
            if let Some(editor) = this.editor()
                && editor.tracking() != desk_model::Tracking::Off
            {
                editor.set_tracking(if on {
                    desk_model::Tracking::On
                } else {
                    desk_model::Tracking::Paused
                });
                action.set_state(&(editor.tracking() == desk_model::Tracking::On).to_variant());
            }
        });
        self.actions.add_action(&on);
        // Of the change selected, or those of the text selected (REV-06).
        for (name, accept) in [("accept-change", true), ("reject-change", false)] {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                let Some(this) = weak.upgrade() else { return };
                if this
                    .editor()
                    .is_none_or(|e| e.resolve_selected_changes(accept) == 0)
                {
                    this.window().error_bell();
                }
            });
            self.actions.add_action(&action);
        }
        for (name, accept) in [("accept-all-changes", true), ("reject-all-changes", false)] {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                let Some(this) = weak.upgrade() else { return };
                if this
                    .editor()
                    .is_none_or(|e| e.resolve_all_changes(accept) == 0)
                {
                    this.window().error_bell();
                }
            });
            self.actions.add_action(&action);
        }
    }

    /// Asks what to do with the changes pending before turning tracking
    /// off, as Pages 15.4 does (REV-03): accept them all, reject them all,
    /// or keep tracking.
    fn ask_turn_off_tracking(self: &Rc<Self>) {
        let dialog = adw::AlertDialog::new(
            Some(&tr("Turn Off Change Tracking")),
            Some(&tr(
                "To turn off change tracking, you must accept or reject all changes.",
            )),
        );
        dialog.add_response("cancel", &tr("_Cancel"));
        dialog.add_response("reject", &tr("_Reject All Changes"));
        dialog.add_response("accept", &tr("_Accept All Changes"));
        dialog.set_response_appearance("reject", adw::ResponseAppearance::Destructive);
        dialog.set_response_appearance("accept", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("accept"));
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        dialog.choose(
            Some(&self.window()),
            gio::Cancellable::NONE,
            move |response| {
                let Some(this) = weak.upgrade() else { return };
                let Some(editor) = this.editor() else { return };
                let accept = match response.as_str() {
                    "accept" => true,
                    "reject" => false,
                    _ => return,
                };
                if !editor.turn_off_tracking(Some(accept)) {
                    this.window().error_bell();
                }
            },
        );
    }

    /// Shows the bubble of a comment at its text (W149).
    fn show_bubble(&self, id: desk_model::NodeId) {
        if self.editor().is_some_and(|e| e.focus_surface_comment(id)) {
            return;
        }
        let Some(at) = self.editor().and_then(|e| e.comment_anchor(id)) else {
            return;
        };
        self.bubble.show_comment(id);
        self.show_bubble_at(at, Some(id));
    }

    /// Points the bubble at a piece of text on a page and shows it: that
    /// of a comment, or of a new one.
    fn show_bubble_at(&self, at: crate::text_nav::SpanRect, id: Option<desk_model::NodeId>) {
        self.bubble_at.set(Some((id, at)));
        self.place_bubble();
        self.bubble.set_shown(true);
        self.bubble_popover.popup();
    }

    /// Points the bubble at its text again, after the pages moved.
    fn place_bubble(&self) {
        let Some((id, mut at)) = self.bubble_at.get() else {
            return;
        };
        if let Some(id) = id
            && let Some(now) = self.editor().and_then(|e| e.comment_anchor(id))
        {
            at = now;
            self.bubble_at.set(Some((Some(id), at)));
        }
        let Some((x, y, w, h)) = self
            .view
            .to_area_rect(at.page, (at.x0, at.y0), (at.x1, at.y1))
        else {
            return;
        };
        let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, w as i32, h as i32);
        self.bubble_popover.set_pointing_to(Some(&rect));
    }

    /// Shows a page of the navigation sidebar, by name.
    fn show_nav_page(&self, page: &str) {
        let action = self
            .nav_pages()
            .iter()
            .find(|(p, _)| *p == page)
            .map(|(_, action)| *action);
        if let Some(action) = action {
            self.actions.change_action_state(action, &true.to_variant());
        }
    }

    /// The formats of the field at the cursor, from its context menu
    /// (EST-27).
    fn add_field_actions(self: &Rc<Self>) {
        let change = |this: &Rc<Self>, f: &dyn Fn(Field) -> Field| {
            if let Some(editor) = this.editor()
                && let Some((_, field)) = editor.field_at_cursor()
            {
                editor.set_field_at_cursor(f(field));
            }
        };
        let number = gio::SimpleAction::new_stateful(
            "field-number-format",
            Some(glib::VariantTy::STRING),
            &"decimal".to_variant(),
        );
        let weak = Rc::downgrade(self);
        number.connect_activate(move |_, value| {
            let (Some(this), Some(name)) = (weak.upgrade(), value.and_then(|v| v.str())) else {
                return;
            };
            let format = crate::fields::number_format(name);
            change(&this, &|field| match field {
                Field::PageNumber { .. } => Field::PageNumber { format },
                Field::PageCount { .. } => Field::PageCount { format },
                other => other,
            });
        });
        self.actions.add_action(&number);
        let date = gio::SimpleAction::new_stateful(
            "field-date-format",
            Some(glib::VariantTy::STRING),
            &crate::fields::DATE_PATTERN.to_variant(),
        );
        let weak = Rc::downgrade(self);
        date.connect_activate(move |_, value| {
            let (Some(this), Some(pattern)) = (weak.upgrade(), value.and_then(|v| v.str())) else {
                return;
            };
            let Some(locale) = this.editor().map(|editor| editor.locale()) else {
                return;
            };
            change(&this, &|field| match field {
                Field::DateTime { update, .. } => Field::DateTime {
                    pattern: pattern.into(),
                    shown: crate::fields::format_date(pattern, &locale).into(),
                    update,
                },
                other => other,
            });
        });
        self.actions.add_action(&date);
        let name = gio::SimpleAction::new("field-merge-name", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        name.connect_activate(move |_, value| {
            let (Some(this), Some(new)) = (weak.upgrade(), value.and_then(|v| v.str())) else {
                return;
            };
            change(&this, &|field| match field {
                Field::Merge {
                    sender,
                    single_line,
                    ..
                } => Field::Merge {
                    name: new.into(),
                    sender,
                    single_line,
                    shown: None,
                    origin: None,
                },
                other => other,
            });
        });
        self.actions.add_action(&name);
        type Toggle = fn(Field) -> Field;
        let toggles: [(&str, Toggle); 5] = [
            ("field-merge-sender", |field| match field {
                Field::Merge {
                    name,
                    sender,
                    single_line,
                    origin,
                    ..
                } => Field::Merge {
                    name,
                    sender: !sender,
                    single_line,
                    // The datum of the other kind of field goes.
                    shown: None,
                    origin,
                },
                other => other,
            }),
            ("field-merge-single-line", |field| match field {
                Field::Merge {
                    name,
                    sender,
                    single_line,
                    shown,
                    origin,
                } => Field::Merge {
                    name,
                    sender,
                    single_line: !single_line,
                    shown,
                    origin,
                },
                other => other,
            }),
            ("field-date-update", |field| match field {
                Field::DateTime {
                    pattern,
                    shown,
                    update,
                } => Field::DateTime {
                    pattern,
                    shown,
                    update: !update,
                },
                other => other,
            }),
            ("field-file-path", |field| match field {
                Field::FileName {
                    shown,
                    path,
                    extension,
                } => Field::FileName {
                    shown,
                    path: !path,
                    extension,
                },
                other => other,
            }),
            ("field-file-extension", |field| match field {
                Field::FileName {
                    shown,
                    path,
                    extension,
                } => Field::FileName {
                    shown,
                    path,
                    extension: !extension,
                },
                other => other,
            }),
        ];
        for (name, toggle) in toggles {
            let action = gio::SimpleAction::new_stateful(name, None, &false.to_variant());
            let weak = Rc::downgrade(self);
            action.connect_activate(move |action, _| {
                if let Some(this) = weak.upgrade() {
                    let on = action
                        .state()
                        .and_then(|s| s.get::<bool>())
                        .unwrap_or(false);
                    action.set_state(&(!on).to_variant());
                    change(&this, &toggle);
                }
            });
            self.actions.add_action(&action);
        }
    }

    /// Find & Replace, the Search sidebar and the Writing Tools (TXT-12,
    /// TXT-13, INT-20).
    fn add_find_actions(self: &Rc<Self>) {
        let simple: [(&str, WindowAction); 11] = [
            ("find", |this| {
                this.find.present();
            }),
            ("find-replace", |this| {
                this.find.present_replace();
            }),
            ("find-next", |this| {
                if let Some(editor) = this.editor() {
                    find::find_next(&editor, &this.search, false);
                }
            }),
            ("find-previous", |this| {
                if let Some(editor) = this.editor() {
                    find::find_next(&editor, &this.search, true);
                }
            }),
            ("use-selection-for-find", |this| {
                if let Some(text) = this.editor().and_then(|e| e.text_to_find()) {
                    this.search.query.borrow_mut().text = text;
                }
            }),
            ("use-selection-for-replace", |this| {
                if let Some(text) = this.editor().and_then(|e| e.text_to_find()) {
                    *this.search.replacement.borrow_mut() = text;
                }
            }),
            ("jump-to-selection", |this| {
                if let Some(editor) = this.editor() {
                    editor.jump_to_selection();
                }
            }),
            ("look-up-dictionary", |this| {
                this.look_up(Lookup::Dictionary)
            }),
            ("look-up-web", |this| this.look_up(Lookup::Web)),
            ("look-up-wikipedia", |this| this.look_up(Lookup::Wikipedia)),
            ("statistics", |this| {
                if let Some(editor) = this.editor() {
                    let (all, selected) = editor.statistics();
                    let (lines, selected_lines) = editor.line_counts();
                    writing_tools::show_statistics(
                        &this.window(),
                        (&all, lines),
                        selected.as_ref().map(|s| (s, selected_lines.unwrap_or(0))),
                        this.view.page_count(),
                    );
                }
            }),
        ];
        for (name, run) in simple {
            let weak = Rc::downgrade(self);
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    run(&this);
                }
            });
            self.actions.add_action(&action);
        }
    }

    /// Spelling and proofreading (TXT-10, TXT-11).
    fn add_spelling_actions(self: &Rc<Self>) {
        let simple: [(&str, WindowAction); 3] = [
            ("check-spelling", |this| {
                if let Some(editor) = this.editor() {
                    editor.next_mistake(true, preferences::get().proofread);
                }
            }),
            ("ignore-spelling", |this| {
                if let Some(editor) = this.editor() {
                    let word = editor.selected_text();
                    crate::spelling::ignore(&word);
                    editor.update_squiggles();
                }
            }),
            ("learn-spelling", |this| {
                if let Some(editor) = this.editor() {
                    let word = editor.selected_text();
                    crate::spelling::learn(&word);
                    editor.update_squiggles();
                }
            }),
        ];
        for (name, run) in simple {
            let weak = Rc::downgrade(self);
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    run(&this);
                }
            });
            self.actions.add_action(&action);
        }
        for (name, never) in [("never-hyphenate", true), ("allow-hyphenation", false)] {
            let action = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, parameter| {
                let (Some(this), Some(word)) =
                    (weak.upgrade(), parameter.and_then(|p| p.get::<String>()))
                else {
                    return;
                };
                if let Some(editor) = this.editor() {
                    let word = word.to_lowercase();
                    editor.change_text_settings("Hyphenation", |settings| {
                        if never {
                            settings.never_hyphenate.insert(word);
                        } else {
                            settings.never_hyphenate.remove(&word);
                        }
                    });
                }
            });
            self.actions.add_action(&action);
        }
        for (name, never) in [("change-back", false), ("never-correct", true)] {
            let action = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, parameter| {
                if let (Some(editor), Some(typed)) = (
                    weak.upgrade().and_then(|this| this.editor()),
                    parameter.and_then(|p| p.get::<String>()),
                ) {
                    editor.change_back(&typed, never);
                }
            });
            self.actions.add_action(&action);
        }
        let correct = gio::SimpleAction::new("correct-spelling", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        correct.connect_activate(move |_, parameter| {
            if let (Some(editor), Some(text)) = (
                weak.upgrade().and_then(|this| this.editor()),
                parameter.and_then(|p| p.get::<String>()),
            ) {
                editor.correct(&text);
            }
        });
        self.actions.add_action(&correct);
        let current = preferences::get();
        for (name, state, set) in [
            (
                "check-spelling-while-typing",
                current.check_spelling,
                (|p, on| p.check_spelling = on) as fn(&mut preferences::Preferences, bool),
            ),
            ("proofread-while-typing", current.proofread, |p, on| {
                p.proofread = on
            }),
        ] {
            let action = gio::SimpleAction::new_stateful(name, None, &state.to_variant());
            action.connect_change_state(move |action, value| {
                if let Some(on) = value.and_then(|v| v.get::<bool>()) {
                    action.set_state(&on.to_variant());
                    preferences::change(|p| set(p, on));
                }
            });
            self.actions.add_action(&action);
        }
    }

    /// Looks the selection, or the word at the cursor, up (INT-20).
    fn look_up(&self, lookup: Lookup) {
        if let Some(editor) = self.editor() {
            writing_tools::look_up(&self.window(), lookup, &editor.lookup_text());
        }
    }

    /// A menu of the document at the pointer, on a secondary click or the
    /// Menu key (INT-21).
    fn connect_context_menu(self: &Rc<Self>) {
        let popover = gtk::PopoverMenu::from_model(None::<&gio::MenuModel>);
        popover.set_parent(self.view.area());
        let child = popover.clone();
        self.view.area().connect_destroy(move |_| child.unparent());
        popover.set_has_arrow(false);
        popover.set_halign(gtk::Align::Start);

        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_SECONDARY)
            .build();
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |gesture, _, x, y| {
            let Some(this) = weak.upgrade() else {
                return;
            };
            gesture.set_state(gtk::EventSequenceState::Claimed);
            let editor = this.editor();
            if editor
                .as_ref()
                .is_some_and(|e| e.context_of_references(x, y))
            {
                return;
            }
            let bar = editor.as_ref().and_then(|e| e.bar_menu_at(x, y));
            // What the click lands on is selected first, as in Pages.
            if let Some(editor) = &editor
                && !editor.select_point_at(x, y)
                && !editor.select_object_at(x, y)
            {
                editor.select_field_at(x, y);
            }
            let mistake = editor.as_ref().and_then(|e| e.mistake_at(x, y));
            let corrected = editor
                .as_ref()
                .filter(|_| mistake.is_none())
                .and_then(|e| e.correction_at(x, y));
            this.open_context_menu(mistake, corrected, bar, (x, y));
        });
        self.view.area().add_controller(click);

        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, keycode, modifiers| {
            let Some(this) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let editor = this.editor();
            // The shortcuts of styles: Ctrl+1 to Ctrl+8 in place of F1 to
            // F8 of Pages, with Shift to drop the formatting set over the
            // style in place of Option, since GNOME keeps F1 for Help and
            // Alt with the function keys for the windows (STY-04).
            let control = gdk::ModifierType::CONTROL_MASK;
            let shift = control | gdk::ModifierType::SHIFT_MASK;
            if (modifiers == control || modifiers == shift)
                && let Some(n) = style_key(key, keycode)
                && let Some(editor) = &editor
                && editor.takes_styles()
                && let Some(style) = editor.styles().by_shortcut(n).map(desk_model::Style::id)
            {
                editor.apply_style(style, modifiers == shift);
                return glib::Propagation::Stop;
            }
            let menu_key = key == gdk::Key::Menu
                || (key == gdk::Key::F10 && modifiers == gdk::ModifierType::SHIFT_MASK);
            if !menu_key {
                return glib::Propagation::Proceed;
            }
            let preferences = preferences::get();
            let mistake = editor.as_ref().and_then(|e| {
                e.selected_mistake(preferences.check_spelling, preferences.proofread)
            });
            // At the cursor when it is in sight, or at the middle of what
            // is selected or of the part in sight.
            let area = this.view.area();
            let (width, height) = (f64::from(area.width()), f64::from(area.height()));
            let at = editor
                .as_ref()
                .and_then(|e| e.caret_on_area())
                .or_else(|| this.selection_in_sight())
                .filter(|&(x, y)| (0.0..=width).contains(&x) && (0.0..=height).contains(&y))
                .unwrap_or_else(|| this.view.middle_in_sight());
            let corrected = editor
                .as_ref()
                .filter(|_| mistake.is_none())
                .and_then(TextEditor::correction_here);
            this.open_context_menu(mistake, corrected, None, at);
            glib::Propagation::Stop
        });
        self.view.area().add_controller(keys);
        *self.context_popover.borrow_mut() = Some(popover);
    }

    /// The middle of the part in sight of what is selected, on the area.
    fn selection_in_sight(&self) -> Option<(f64, f64)> {
        let (page, (x0, y0, x1, y1)) = self.view.selection_bounds()?;
        let (left, top, right, bottom) = self.view.in_sight()?;
        let x = f64::midpoint(x0.max(left), x1.min(right));
        let y = f64::midpoint(y0.max(top), y1.min(bottom));
        self.view.to_area(page, x, y)
    }

    /// The names of the changes that Undo takes back and Redo brings
    /// back (D-093).
    fn history(&self) -> (Option<String>, Option<String>) {
        let editor = self.editor();
        (
            editor.as_ref().and_then(TextEditor::undo_name),
            editor.as_ref().and_then(TextEditor::redo_name),
        )
    }

    /// Opens at `(x, y)` the context menu of what is selected, filled for
    /// it (B-168 AC-12).
    fn open_context_menu(
        &self,
        mistake: Option<(crate::spelling::Mistake, String)>,
        corrected: Option<String>,
        bar: Option<BarMenu>,
        (x, y): (f64, f64),
    ) {
        let Some(popover) = self.context_popover.borrow().clone() else {
            return;
        };
        self.apply_rules();
        let editor = self.editor();
        let state = self.command_state.get().unwrap_or_default();
        let cells = editor
            .as_ref()
            .is_some_and(|e| e.selected_cells().is_some());
        let menu = if let Some(bar) = bar {
            let title = editor.as_ref().and_then(TextEditor::column_title);
            let header = |editor: &TextEditor| editor.header_selected(bar == BarMenu::Row);
            let header = editor.as_ref().is_some_and(header);
            bar_menu(self.profile, bar, &title.unwrap_or_default(), header)
        } else {
            match ContextKind::of(&state, cells) {
                ContextKind::Text => {
                    let menu = context_menu(
                        self.profile,
                        &self.inspector.text().styles_menu(),
                        state.link,
                    );
                    fill_guesses(&menu.guesses, mistake);
                    fill_correction(&menu.guesses, corrected.as_deref());
                    fill_hyphenation(&menu.hyphenation, editor.as_ref());
                    fill_change(&menu.change, editor.as_ref());
                    if let Some(window) = window_of(self.view.area()) {
                        fill_field(&menu.field, &window, editor.as_ref());
                    }
                    menu.menu
                }
                ContextKind::Cells => cells_menu(self.profile),
                ContextKind::Points => points_menu(),
                ContextKind::Objects => {
                    let chart = editor.as_ref().and_then(TextEditor::selected_chart);
                    objects_menu(self.profile, &state, chart.as_deref())
                }
                ContextKind::Page => {
                    let own = self.area.as_ref();
                    header::with_section(
                        page_menu(self.profile),
                        own.and_then(|area| area.menu(crate::app_area::Menu::Context)),
                    )
                }
            }
        };
        popover.set_menu_model(Some(&menu));
        popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        popover.popup();
    }
}

impl FramePage for DocumentWindow {
    fn actions(&self) -> gio::ActionGroup {
        self.actions.clone().upcast()
    }

    fn moved_to(&self, frame: &Rc<Frame>) {
        // What is on the window goes with the tab to its new one.
        let old = self.window();
        *self.frame.borrow_mut() = frame.clone();
        self.on_window.move_to(&old, &self.window());
    }

    fn windows_changed(&self, can_move: bool, can_merge: bool) {
        self.enable("move-tab", can_move);
        self.enable("merge-windows", can_merge);
    }

    fn ask_close(self: Rc<Self>, done: Box<dyn FnOnce(bool)>) {
        self.ask_to_close(done);
    }

    fn closed(&self) {
        self.change_bubble.unparent();
        let _ = WINDOWS.try_with(|w| {
            if let Ok(mut w) = w.try_borrow_mut() {
                w.retain(|o| !std::ptr::eq(Rc::as_ptr(o), self));
            }
        });
    }
}

/// The banners over the document.
struct Banners {
    /// The screen is smaller than Desk asks for.
    screen: adw::Banner,
    /// Some of the document might not show as it was made.
    warnings: adw::Banner,
    /// The document is locked.
    lock: adw::Banner,
    /// A page template is being edited.
    templates: adw::Banner,
}

impl Banners {
    fn new() -> Self {
        // Says once, over the first window, that the screen is smaller
        // than Desk asks for (GNM-14).
        let screen = adw::Banner::builder()
            .title(tr(
                "The screen is smaller than 1280 × 720, so parts of the window might not fit",
            ))
            .button_label(tr("_Close"))
            .build();
        screen.connect_button_clicked(|banner| banner.set_revealed(false));
        let warnings = adw::Banner::builder()
            .title(tr("Some of the document might not show as it was made"))
            .button_label(tr("_See Warnings"))
            .action_name("win.warnings")
            .build();

        // The bar of Edit Page Templates, with Done (B-078).
        let templates = adw::Banner::builder()
            .title(tr("Edit Page Template"))
            .button_label(tr("_Done"))
            .action_name("win.finish-page-templates")
            .build();

        let lock = adw::Banner::builder()
            .title(tr("This document is locked"))
            .button_label(tr("_Unlock"))
            .action_name("win.unlock-document")
            .build();

        Self {
            screen,
            warnings,
            lock,
            templates,
        }
    }
}

/// The pages of the navigation sidebar of a document of text: the page
/// thumbnails (INT-19), the table of contents, the styles that were the
/// Styles drawer of Pages (INT-18), the comments, and the search results
/// that were its search sidebar (TXT-13).
fn words_pages(
    thumbnails: &crate::thumbnails::Thumbnails,
    contents: &crate::contents_page::ContentsPage,
    drawer: &StylesDrawer,
    comments: &crate::comments_page::CommentsPage,
    search: &SearchSidebar,
) -> Vec<SidebarPage> {
    let width = nav_sidebar::WIDTH;
    vec![
        SidebarPage {
            name: "pages",
            action: "thumbnails",
            title: tr("Pages"),
            width,
            child: thumbnails.widget().clone().upcast(),
        },
        SidebarPage {
            name: "contents",
            action: "contents",
            title: tr("Table of Contents"),
            width: STYLES_WIDTH,
            child: contents.widget().clone().upcast(),
        },
        SidebarPage {
            name: "styles",
            action: "styles-drawer",
            title: tr("Styles"),
            width: STYLES_WIDTH,
            child: drawer.widget().clone().upcast(),
        },
        SidebarPage {
            name: "comments",
            action: "comments",
            title: tr("Comments"),
            width,
            child: comments.widget().clone().upcast(),
        },
        search_page(search),
    ]
}

/// The page of the search results, which the documents of text and the
/// presentations have (TXT-13).
fn search_page(search: &SearchSidebar) -> SidebarPage {
    SidebarPage {
        name: "search",
        action: "search",
        title: tr("Search Results"),
        width: SEARCH_WIDTH,
        child: search.widget().clone().upcast(),
    }
}

/// The least width of a window: 360 px with Close alone (D-070), and more
/// with each other button that the desktop sets (D-267).
fn least_width() -> i32 {
    const BUTTON: i32 = 28;
    let layout = gtk::Settings::default().and_then(|settings| settings.gtk_decoration_layout());
    let layout = layout.unwrap_or_default();
    let others = ["minimize", "maximize"].into_iter();
    360 + others
        .filter(|button| layout.contains(button))
        .map(|_| BUTTON)
        .sum::<i32>()
}

/// The breakpoints belong to the tab, which is as wide as the window.
/// Of the breakpoints that match, the bin applies the one added
/// last, so each one sets what the wider ones set too (B-165, AC-7
/// to AC-9). Below 720, as when the window takes half of a screen
/// of 1280 × 720, the smallest Desk supports, the sidebars cover the
/// pages instead of pushing them, and the header bar keeps the
/// buttons that matter most: the objects go into Insert. Below 520
/// the Inspector covers the pages too, so that they keep some room
/// (GNM-01). Below 495, Find stays in the main menu and on Ctrl+F,
/// and the Add button of the profile goes into Insert (D-070, D-267).
fn breakpoints(
    header: &header::Header,
    nav_split: &adw::OverlaySplitView,
    split: &adw::OverlaySplitView,
    side_scroller: &gtk::ScrolledWindow,
    inspector: &Inspector,
    controls: &crate::document_controls::Controls,
    insert: &dyn Fn(bool) -> gio::Menu,
) -> Vec<adw::Breakpoint> {
    let insert_icon = gtk::Image::from_icon_name("desk-insert-symbolic");
    let mut breakpoints = Vec::new();
    for width in [OVERLAY_SIDEBAR, OVERLAY_INSPECTOR, HEADER_TINY] {
        let breakpoint = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            width,
            adw::LengthUnit::Sp,
        ));
        let hide = |widget: &gtk::Widget| {
            breakpoint.add_setter(widget, "visible", Some(&false.to_value()));
        };
        let mut collapsed = vec![nav_split];
        if width <= OVERLAY_INSPECTOR {
            collapsed.push(split);
        }
        for split in collapsed {
            breakpoint.add_setter(split, "collapsed", Some(&true.to_value()));
        }
        hide(header.objects.upcast_ref());
        hide(header.overview_button.upcast_ref());
        // Insert keeps its icon alone, flat as the buttons beside it.
        breakpoint.add_setter(
            &header.insert_button,
            "child",
            Some(&insert_icon.to_value()),
        );
        breakpoint.add_setter(
            &header.insert_button,
            "css-classes",
            Some(&["image-button"].to_value()),
        );
        let tiny = width <= HEADER_TINY;
        if tiny {
            inspector.shrink_tabs_in(&breakpoint);
            breakpoint.add_setter(
                side_scroller,
                "hscrollbar-policy",
                Some(&gtk::PolicyType::Automatic.to_value()),
            );
            hide(header.find_toggle.upcast_ref());
            if let Some(add) = &header.add {
                hide(add);
            }
        }
        let menu = insert(tiny);
        breakpoint.add_setter(&header.insert_button, "menu-model", Some(&menu.to_value()));
        // The count goes over the zoom, at the end.
        controls.stack_in(&breakpoint);
        breakpoints.push(breakpoint);
    }
    breakpoints
}

/// Runs `f` on `widget` once it shows: at once on an idle if it is mapped,
/// else when it maps, as a row of the Format pane does after the pane or
/// its tab opens. A popover can only open on a widget that shows.
fn when_shown<W: IsA<gtk::Widget> + Clone>(widget: &W, f: impl FnOnce(&W) + 'static) {
    let later = {
        let widget = widget.clone();
        move || {
            glib::idle_add_local_once(move || f(&widget));
        }
    };
    if widget.is_mapped() {
        later();
        return;
    }
    let later = std::cell::Cell::new(Some(later));
    let handler: Rc<std::cell::Cell<Option<glib::SignalHandlerId>>> = Rc::default();
    let id = {
        let handler = handler.clone();
        widget
            .upcast_ref::<gtk::Widget>()
            .connect_map(move |widget| {
                if let Some(id) = handler.take() {
                    widget.disconnect(id);
                }
                if let Some(later) = later.take() {
                    later();
                }
            })
    };
    handler.set(Some(id));
}

/// The kinds of selection that have a context menu of their own, as in
/// Pages (B-168 AC-12, SF-33).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ContextKind {
    /// The cursor or a selection in text.
    Text,
    /// Cells of a table.
    Cells,
    /// Points of a shape, while they are edited.
    Points,
    /// One object or more.
    Objects,
    /// A page or a slide with nothing on it selected.
    Page,
}

impl ContextKind {
    /// The kind of what is selected.
    fn of(state: &commands::State, cells: bool) -> Self {
        // The table of the cells selected is selected with them.
        if cells {
            ContextKind::Cells
        } else if state.points > 0 {
            ContextKind::Points
        } else if state.objects > 0 {
            ContextKind::Objects
        } else if state.in_text {
            ContextKind::Text
        } else {
            ContextKind::Page
        }
    }
}

/// The context menu of text, as screen `66-menu-context` draws it, with
/// the sections that are filled as it opens: the guesses of a mistake,
/// hyphenation, the field at the cursor, and the tracked change at the
/// selection.
fn context_menu(profile: &Profile, styles: &gio::Menu, link: bool) -> ContextMenu {
    let menu = gio::Menu::new();
    // The guesses for a misspelled word or a mistake, filled when the
    // menu opens on one (TXT-10, TXT-11).
    let guesses = gio::Menu::new();
    menu.append_section(None, &guesses);
    // The format of the field at the cursor (EST-27).
    let field = gio::Menu::new();
    menu.append_section(None, &field);
    // Accept and Reject on a tracked change (PS-2121).
    let change = gio::Menu::new();
    menu.append_section(None, &change);
    let edit = gio::Menu::new();
    edit.append_item(&commands::item("win.cut"));
    edit.append_item(&commands::item("win.copy"));
    edit.append_item(&commands::item("win.paste"));
    edit.append_item(&commands::item("win.paste-match-style"));
    menu.append_section(None, &edit);
    menu.append_section(None, &style_items());
    let tools = gio::Menu::new();
    // One Look Up, as mockup 66 draws it: the dictionary. The Web and
    // Wikipedia stay in Search Commands, with Edit (B-248).
    tools.append_item(&commands::item_as(
        "win.look-up-dictionary",
        &tr("_Look Up"),
    ));
    tools.append_item(&commands::item("win.phonetic-guide"));
    // Never Hyphenate for the word at the cursor comes after these two
    // (TXT-09).
    let hyphenation = tools.clone();
    tools.append_submenu(Some(&tr("Spe_lling and Grammar")), &spelling_menu());
    tools.append_submenu(Some(&tr("Su_bstitutions")), &substitutions_menu());
    menu.append_section(None, &tools);
    let add = gio::Menu::new();
    // Named as the menu of Pages names them, and as mockup 66 draws them.
    link_items(&add, link);
    if profile.writes() {
        add.append_item(&commands::item_as(
            "win.insert-bookmark",
            &tr("Add _Bookmark"),
        ));
    }
    add.append_item(&commands::item_as(
        "win.insert-comment",
        &tr("_Add Comment"),
    ));
    menu.append_section(None, &add);
    let font = gio::Menu::new();
    font.append_item(&commands::item("win.bold"));
    font.append_item(&commands::item("win.italic"));
    font.append_item(&commands::item("win.underline"));
    font.append_item(&commands::item("win.strikethrough"));
    let size = gio::Menu::new();
    size.append_item(&commands::item("win.font-bigger"));
    size.append_item(&commands::item("win.font-smaller"));
    font.append_section(None, &size);
    let format = gio::Menu::new();
    format.append_submenu(Some(&tr("_Font")), &font);
    format.append_submenu(Some(&tr("C_haracter Spacing")), &spacing_menu());
    format.append_submenu(Some(&tr("Baseli_ne")), &baseline_menu());
    format.append_submenu(Some(&tr("_Transformations")), &transformations_menu());
    // The paragraph styles of the document, as the Text tab lists them.
    format.append_submenu(Some(&commands::label("win.paragraph-style")), styles);
    menu.append_section(None, &format);
    ContextMenu {
        menu,
        guesses,
        hyphenation,
        field,
        change,
    }
}

/// The context menu of text and its sections filled as it opens.
struct ContextMenu {
    menu: gio::Menu,
    guesses: gio::Menu,
    hyphenation: gio::Menu,
    field: gio::Menu,
    change: gio::Menu,
}

/// Copy Style and Paste Style, as the context menus of text and of objects
/// have them.
fn style_items() -> gio::Menu {
    let styles = gio::Menu::new();
    styles.append_item(&commands::item("win.copy-style"));
    styles.append_item(&commands::item("win.paste-style"));
    styles
}

/// Adds to a context menu the item of the link: Add Link, or Edit Link and
/// Remove Link where there is one (PS-2120, NS-0219, KS-0182).
fn link_items(menu: &gio::Menu, link: bool) {
    if link {
        menu.append_item(&commands::item("win.edit-link"));
        menu.append_item(&commands::item("win.remove-link"));
    } else {
        menu.append_item(&commands::item_as("win.insert-link", &tr("Add _Link…")));
    }
}

/// Fills the section of the context menu with Accept and Reject Change
/// when a tracked change is at the selection, or empties it.
fn fill_change(menu: &gio::Menu, editor: Option<&TextEditor>) {
    menu.remove_all();
    if editor.is_some_and(|e| !e.changes_at_selection().is_empty()) {
        menu.append_item(&commands::item("win.accept-change"));
        menu.append_item(&commands::item("win.reject-change"));
    }
}

/// The menu of the letter of a column, of the number of a row, or of the
/// table, on its bars, as mockups `517-menu-column` to `519-menu-table` of
/// Desk Tables draw them, without what the app does not have (NS-1126 to
/// NS-1150, PS-1048 to PS-1054). `title` names the column in the item that
/// makes a category of it.
pub fn bar_menu(profile: &Profile, bar: BarMenu, title: &str, header: bool) -> gio::Menu {
    let paste = "win.paste-match-style";
    let edit = [
        "win.cut",
        "win.copy",
        "win.paste",
        paste,
        "win.table-clear-cells",
    ];
    let of_table = [&edit[..], &["win.delete-objects"]].concat();
    let sections: &[&[&str]] = match bar {
        BarMenu::Column => &[
            &edit,
            &[
                "win.table-add-column-before",
                "win.table-add-column-after",
                "win.table-delete-column",
                "win.table-hide-column",
            ],
            &[
                "win.table-fit-column",
                "win.table-wrap",
                "win.table-freeze-columns",
            ],
            &[
                "win.table-sort-ascending",
                "win.table-sort-descending",
                "win.table-sort-options",
            ],
            &["win.table-quick-filter", "win.table-filter-options"],
            &["win.table-add-category", "win.table-category-options"],
        ],
        BarMenu::Row => &[
            &edit,
            &[
                "win.table-add-row-above",
                "win.table-add-row-below",
                "win.table-delete-row",
                "win.table-hide-row",
            ],
            &[
                "win.table-fit-row",
                "win.table-wrap",
                "win.table-freeze-rows",
            ],
            &["win.table-sort-options", "win.table-filter-options"],
            &["win.table-group-row", "win.table-category-options"],
        ],
        BarMenu::Table => &[
            &of_table,
            &[
                "win.table-distribute-rows",
                "win.table-distribute-columns",
                "win.table-unhide-rows",
                "win.table-unhide-columns",
            ],
            &["win.table-freeze-rows", "win.table-freeze-columns"],
            &[
                "win.table-sort-options",
                "win.table-filter-options",
                "win.table-category-options",
                "win.table-pivot",
            ],
            &["win.copy-style", "win.paste-style", "win.table-to-text"],
            &["win.lock", "win.bring-to-front", "win.send-to-back"],
        ],
    };
    let menu = gio::Menu::new();
    for actions in sections {
        let section = gio::Menu::new();
        for &action in *actions {
            if !profile
                .command(action)
                .is_some_and(|command| profile.has(command.needs))
            {
                continue;
            }
            // Those of the menus of objects have other keys here.
            let label = match action {
                "win.table-add-category" => {
                    let title = title.replace('_', "__");
                    tr("Add Cate_gory for “%s”").replace("%s", &title)
                }
                "win.paste-style" => tr("P_aste Style"),
                "win.lock" => tr("Loc_k"),
                "win.send-to-back" => tr("Send to _Back"),
                "win.table-add-row-above" if header => tr("Add Header Row _Above"),
                "win.table-add-row-below" if header => tr("Add Header Row _Below"),
                "win.table-add-column-before" if header => tr("Add Header Column B_efore"),
                "win.table-add-column-after" if header => tr("Add Header Column A_fter"),
                _ => profile.label(action),
            };
            section.append_item(&profile.item_as(action, &label));
        }
        if section.n_items() > 0 {
            menu.append_section(None, &section);
        }
    }
    menu
}

/// The context menu of cells of a table in the three apps, as screen
/// `66-menu-context` of Desk Tables draws it, with what the profile of the
/// app adds (B-249, PS-1038 to PS-1046). An item whose command the app
/// does not have yet shows off.
pub fn cells_menu(profile: &Profile) -> gio::Menu {
    let own = profile.cells;
    let section = |actions: &[&str]| {
        let section = gio::Menu::new();
        for action in actions {
            section.append_item(&profile.item(action));
        }
        section
    };
    let menu = gio::Menu::new();
    menu.append_section(
        None,
        &section(&[
            "win.cut",
            "win.copy",
            "win.paste",
            own.paste,
            "win.table-clear-cells",
        ]),
    );
    menu.append_section(
        None,
        &section(&[
            "win.table-add-row-above",
            "win.table-add-row-below",
            "win.table-delete-row",
        ]),
    );
    menu.append_section(
        None,
        &section(&[
            "win.table-add-column-before",
            "win.table-add-column-after",
            "win.table-delete-column",
        ]),
    );
    let cells = section(&["win.table-merge-cells"]);
    cells.append_submenu(
        Some(&tr("Auto_fill Cells")),
        &section(&[
            "win.table-fill-right",
            "win.table-fill-left",
            "win.table-fill-down",
            "win.table-fill-up",
            "win.table-fill-from-above",
            "win.table-fill-from-before",
            "win.table-autofill",
        ]),
    );
    menu.append_section(None, &cells);
    let mut sort = vec!["win.table-sort-ascending", "win.table-sort-descending"];
    if own.highlighting {
        sort.push("win.show-highlighting-rules");
    }
    menu.append_section(None, &section(&sort));
    let comment = gio::Menu::new();
    comment.append_item(&profile.item_as("win.insert-comment", &tr("_Add Comment")));
    menu.append_section(None, &comment);
    menu
}

/// The context menu of objects, as screen `66-menu-context` of Desk
/// Slides draws it, with the sections of the kinds selected: shapes,
/// lines and text boxes, and images (PS-1016 to PS-1037, PS-1588 to
/// PS-1650, PS-2067 to PS-2077, PS-2580).
fn objects_menu(
    profile: &Profile,
    state: &commands::State,
    chart: Option<&desk_model::Chart>,
) -> gio::Menu {
    let media = state.media > 0 && state.media == state.objects;
    // An object in the text goes with it: it has no order, no place and no
    // link of its own (PS-3282). A movie or a sound that moves with the text
    // has the menu of one on the page (PS-3281).
    let in_text = state.inline > 0 && state.inline == state.objects && !media;
    // A sound has no link, and a movie has one on a slide alone (PS-3279,
    // PS-3280, NS-1723, KS-0795, KS-1413).
    let slides = profile.container == crate::ContainerKind::Slides;
    let links = !media || slides && state.sounds == 0;
    let edit = gio::Menu::new();
    edit.append_item(&commands::item("win.cut"));
    edit.append_item(&commands::item("win.copy"));
    if state.charts > 0 {
        edit.append_item(&commands::item("win.copy-as-pdf"));
    }
    edit.append_item(&commands::item("win.paste"));
    if !in_text {
        edit.append_item(&commands::item("win.duplicate-objects"));
    }
    edit.append_item(&commands::item("win.delete-objects"));
    let grouping = gio::Menu::new();
    // Lock or Unlock, whichever applies, as Pages shows one of them.
    for action in ["win.lock", "win.unlock"] {
        let item = commands::item(action);
        item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
        grouping.append_item(&item);
    }
    grouping.append_item(&commands::item("win.group"));
    grouping.append_item(&commands::item("win.ungroup"));
    let layers = gio::Menu::new();
    layers.append_item(&commands::item("win.bring-to-front"));
    layers.append_item(&commands::item("win.bring-forward"));
    layers.append_item(&commands::item("win.send-backward"));
    layers.append_item(&commands::item("win.send-to-back"));
    let placing = objects::placing_menu();
    let link = style_items();
    if links {
        link_items(&link, state.link);
    }
    if slides {
        link.append_item(&commands::item_as(
            "win.insert-comment",
            &tr("_Add Comment"),
        ));
    }
    let menu = gio::Menu::new();
    menu.append_section(None, &edit);
    if !in_text {
        for section in [&grouping, &layers, &placing, &link] {
            menu.append_section(None, section);
        }
    }
    if state.shapes + state.lines > 0 || state.text_box {
        let shape = gio::Menu::new();
        shape.append_item(&commands::item("win.make-editable"));
        shape.append_item(&commands::item("win.break-apart"));
        shape.append_item(&commands::item("win.save-to-my-shapes"));
        menu.append_section(None, &shape);
    }
    if state.thread {
        let thread = gio::Menu::new();
        thread.append_item(&commands::item("win.select-thread"));
        menu.append_section(None, &thread);
    }
    if state.images > 0 {
        let image = gio::Menu::new();
        image.append_submenu(
            Some(&commands::label("win.mask-with-shape")),
            &objects::mask_menu(),
        );
        // Mask with Selection takes the place of Edit Mask (PS-3133).
        image.append_item(&if state.with_a_shape() {
            commands::item_as("win.edit-mask", &tr("Mask with Selection"))
        } else {
            commands::item("win.edit-mask")
        });
        image.append_item(&commands::item("win.unmask"));
        image.append_item(&commands::item("win.instant-alpha"));
        image.append_item(&commands::item("win.restore-colors"));
        image.append_item(&commands::item("win.replace-image"));
        menu.append_section(None, &image);
    }
    if state.media > state.sounds {
        let movie = gio::Menu::new();
        movie.append_item(&commands::item("win.replace-movie"));
        menu.append_section(None, &movie);
    }
    if state.equations > 0 {
        let equation = gio::Menu::new();
        if !in_text {
            equation.append_item(&commands::item("win.replace-image"));
        }
        equation.append_item(&commands::item("win.edit-equation"));
        menu.append_section(None, &equation);
    }
    if state.charts > 0 {
        let data = gio::Menu::new();
        data.append_item(&commands::item("win.edit-chart-data"));
        menu.append_section(None, &data);
        let parts = chart_commands::menu(chart, &chart_commands::PARTS[..3]);
        menu.append_section(None, &parts);
    }
    menu
}

/// The context menu of the points of a shape, as Pages has it (W114).
fn points_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    for actions in [
        &["make-sharp-point", "make-smooth-point", "make-bezier-point"][..],
        &["delete-points"],
        &["join-points", "split-path", "close-path"],
    ] {
        let section = gio::Menu::new();
        for action in actions {
            section.append_item(&commands::item(&format!("win.{action}")));
        }
        menu.append_section(None, &section);
    }
    menu
}

/// The context menu of a page or a slide with nothing selected on it:
/// Paste and Select All, and Delete Page in a page layout document.
fn page_menu(profile: &Profile) -> gio::Menu {
    let edit = gio::Menu::new();
    edit.append_item(&commands::item("win.paste"));
    edit.append_item(&commands::item("win.select-all"));
    let menu = gio::Menu::new();
    menu.append_section(None, &edit);
    if profile.container == crate::ContainerKind::Pages {
        let page = gio::Menu::new();
        page.append_item(&commands::item("win.delete-page"));
        menu.append_section(None, &page);
    }
    menu
}

/// Fills the section of the context menu with the guesses for a mistake,
/// or empties it.
fn fill_guesses(menu: &gio::Menu, found: Option<(crate::spelling::Mistake, String)>) {
    menu.remove_all();
    let Some((mistake, text)) = found else {
        return;
    };
    if let MistakeKind::Proofreading(_) = mistake.kind {
        // What is wrong, as an item that does nothing.
        menu.append(Some(&mistake.description()), Some("win.none"));
    }
    let guesses = mistake.suggestions(&text);
    if guesses.is_empty() {
        menu.append_item(&commands::item("win.none"));
    }
    for guess in guesses.iter().take(6) {
        let label = if guess.is_empty() {
            tr("Delete")
        } else {
            // Underscores would be mnemonics.
            guess.replace('_', "__")
        };
        let item = gio::MenuItem::new(Some(&label), None);
        item.set_action_and_target_value(Some("win.correct-spelling"), Some(&guess.to_variant()));
        menu.append_item(&item);
    }
    if let MistakeKind::Spelling { .. } = mistake.kind {
        for item in spelling_items() {
            menu.append_item(&item);
        }
    }
}

/// Fills the section of the context menu with what a word that Desk
/// corrected offers (PS-1066): the text typed again, and never correcting
/// it.
fn fill_correction(menu: &gio::Menu, typed: Option<&str>) {
    let Some(typed) = typed else { return };
    for (action, label) in [
        ("win.change-back", tr("Change Back to “{word}”")),
        ("win.never-correct", tr("Never Correct “{word}”")),
    ] {
        // Underscores would be mnemonics.
        let label = label.replace("{word}", &typed.replace('_', "__"));
        let item = gio::MenuItem::new(Some(&label), None);
        item.set_action_and_target_value(Some(action), Some(&typed.to_variant()));
        menu.append_item(&item);
    }
}

/// The items of the context menu for a misspelled word, after its
/// guesses.
fn spelling_items() -> [gio::MenuItem; 2] {
    [
        commands::item("win.ignore-spelling"),
        commands::item("win.learn-spelling"),
    ]
}

/// The item of the context menu that hyphenates `word` never, or again.
fn hyphenation_item(never: bool, word: &str) -> gio::MenuItem {
    let action = if never {
        "win.never-hyphenate"
    } else {
        "win.allow-hyphenation"
    };
    let item = commands::item(action);
    item.set_action_and_target_value(Some(action), Some(&word.to_variant()));
    item
}

/// Adds Never Hyphenate after Look Up and Phonetic Guide, as mockup 415
/// draws it, or Allow Hyphenation for a word that is never hyphenated, when
/// the document is hyphenated and the cursor is in a word (TXT-09).
fn fill_hyphenation(menu: &gio::Menu, editor: Option<&TextEditor>) {
    let Some(editor) = editor else { return };
    let Some(word) = editor.word_at_cursor() else {
        return;
    };
    let settings = editor.format().text_settings;
    if !settings.hyphenation {
        return;
    }
    menu.insert_item(2, &hyphenation_item(settings.may_hyphenate(&word), &word));
}

/// The window that holds a widget now: a tab can move to another window,
/// so it is looked up rather than kept (third review of RV batch 5).
fn window_of(widget: &impl IsA<gtk::Widget>) -> Option<adw::ApplicationWindow> {
    widget
        .as_ref()
        .root()
        .and_downcast::<adw::ApplicationWindow>()
}

/// The name a draft keeps: of a recovered document that still shows the
/// title it was given, the name it had; otherwise the name it shows.
fn draft_name(shown: &str, recovered: Option<&(String, String)>) -> String {
    match recovered {
        Some((title, had)) if title == shown => had.clone(),
        _ => shown.to_string(),
    }
}

/// Fills the section of the context menu with the format of the field at
/// the cursor, and sets the states of its actions (EST-27): the format of
/// a number of pages, of a date and whether it updates on open, and
/// whether a file name shows its folder and extension.
fn fill_field(menu: &gio::Menu, window: &adw::ApplicationWindow, editor: Option<&TextEditor>) {
    menu.remove_all();
    let Some((_, field)) = editor.and_then(TextEditor::field_at_cursor) else {
        return;
    };
    let locale = editor.map(TextEditor::locale).unwrap_or_default();
    field_items(menu, &field, &locale, &|name, value| {
        formatting::set_state(window, name, value);
    });
}

/// The items of the context menu for a field, setting the states of their
/// actions with `state`.
fn field_items(
    menu: &gio::Menu,
    field: &Field,
    locale: &desk_model::table::Locale,
    state: &dyn Fn(&str, glib::Variant),
) {
    match field {
        Field::PageNumber { format } | Field::PageCount { format } => {
            state(
                "field-number-format",
                crate::fields::number_format_name(*format).to_variant(),
            );
            let formats = gio::Menu::new();
            for (_, name, label) in crate::fields::NUMBER_FORMATS {
                let item = gio::MenuItem::new(Some(label), None);
                item.set_action_and_target_value(
                    Some("win.field-number-format"),
                    Some(&name.to_variant()),
                );
                formats.append_item(&item);
            }
            menu.append_submenu(Some(&commands::label("win.field-number-format")), &formats);
        }
        Field::DateTime {
            pattern, update, ..
        } => {
            state("field-date-format", pattern.to_variant());
            state("field-date-update", update.to_variant());
            let formats = gio::Menu::new();
            for pattern in crate::fields::DATE_FORMATS {
                let shown = crate::fields::format_date(pattern, locale);
                let item = gio::MenuItem::new(Some(&shown.replace('_', "__")), None);
                item.set_action_and_target_value(
                    Some("win.field-date-format"),
                    Some(&pattern.to_variant()),
                );
                formats.append_item(&item);
            }
            menu.append_submenu(Some(&commands::label("win.field-date-format")), &formats);
            menu.append_item(&commands::item("win.field-date-update"));
        }
        Field::FileName {
            path, extension, ..
        } => {
            state("field-file-path", path.to_variant());
            state("field-file-extension", extension.to_variant());
            menu.append_item(&commands::item("win.field-file-path"));
            menu.append_item(&commands::item("win.field-file-extension"));
        }
        // The menu of a merge field of Pages 15.4 (MAL-08): another field,
        // Use as Sender Field, and an address on one line.
        Field::Merge {
            name,
            sender,
            single_line,
            ..
        } => {
            state("field-merge-sender", sender.to_variant());
            state("field-merge-single-line", single_line.to_variant());
            // The fields in the order of the other menus of fields.
            let names = gio::Menu::new();
            crate::mail_merge::contact_items(&names, "win.field-merge-name");
            menu.append_submenu(Some(&commands::label("win.field-merge-name")), &names);
            menu.append_item(&commands::item("win.field-merge-sender"));
            if *sender {
                menu.append_item(&commands::item("win.field-merge-own-card"));
            }
            if desk_contacts::canonical(name).is_some_and(|n| n.ends_with("Address")) {
                menu.append_item(&commands::item("win.field-merge-single-line"));
            }
        }
        Field::NoteMark { .. } | Field::PageOf { .. } | Field::ObjectMark { .. } => {}
    }
}

/// The number of a style shortcut, from 1 to 8, for the key of a digit
/// on the row of digits or the keypad. With Shift the key is a symbol on
/// most layouts, so the key is read again without modifiers (STY-04).
fn style_key(key: gdk::Key, keycode: u32) -> Option<u8> {
    let digit = |key: gdk::Key| {
        key.to_unicode()
            .and_then(|c| c.to_digit(10))
            .filter(|d| (1..=8).contains(d))
            .map(|d| d as u8)
    };
    digit(key).or_else(|| {
        let display = gdk::Display::default()?;
        let (plain, ..) = display.translate_key(keycode, gdk::ModifierType::empty(), 0)?;
        digit(plain)
    })
}

/// The extension of the file `path`.
fn extension(path: &Path) -> Option<&str> {
    path.extension().and_then(|e| e.to_str())
}

/// The name of an untitled copy of a document, as Duplicate gives it
/// (DOC-14).
fn copy_name(name: &str) -> String {
    tr("{name} copy").replace("{name}", name)
}

/// The Format menu that Search Commands finds: fonts, colors and styles.
pub(crate) fn format_menu() -> gio::Menu {
    let fonts = gio::Menu::new();
    fonts.append_item(&commands::item("win.fonts"));
    fonts.append_item(&commands::item("win.colors"));
    fonts.append_item(&commands::item("win.special-characters"));
    let styles = gio::Menu::new();
    styles.append_item(&commands::item("win.copy-style"));
    styles.append_item(&commands::item("win.paste-style"));
    styles.append_item(&commands::item("win.paste-match-style"));
    // Format > Phonetic Guide Text… of Pages 15.4 (W071).
    let guide = gio::Menu::new();
    guide.append_item(&commands::item("win.phonetic-guide"));
    guide.append_item(&commands::item("win.remove-phonetic-guide"));
    // Two submenus of Format > Font of iWork (FMT-06, FMT-10): Bigger and
    // Smaller are found by their keys.
    let letters = gio::Menu::new();
    letters.append_submenu(Some(&tr("C_haracter Spacing")), &spacing_menu());
    letters.append_submenu(Some(&tr("Baseli_ne")), &baseline_menu());
    let menu = gio::Menu::new();
    menu.append_section(None, &fonts);
    menu.append_section(None, &letters);
    menu.append_section(None, &styles);
    menu.append_section(None, &guide);
    menu
}

/// Undo and Redo with the name of the change, as Edit of Pages shows
/// them (DOC-12), for the command search: GNOME has no Edit menu, and the
/// context menus have no Undo (D-091, B-248).
fn undo_menu((undo, redo): (Option<String>, Option<String>)) -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append_item(&commands::item_as(
        "win.undo",
        &crate::undo_label(undo.as_deref()),
    ));
    menu.append_item(&commands::item_as(
        "win.redo",
        &crate::redo_label(redo.as_deref()),
    ));
    menu
}

/// Select All and Deselect All, for the command search (VMI-01), Use
/// Selection for Replace, Remove Highlights and Comments (W059), the
/// tracking of changes (REV-03), the transformations of the case (W054),
/// converting quotes (PXV-08) and the Writing Tools of Look Up (INT-20).
pub(crate) fn edit_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append_item(&commands::item("win.select-all"));
    menu.append_item(&commands::item("win.deselect-all"));
    // The one command of Edit > Find of iWork 16.0 without a key (W153,
    // T173, S163).
    let find = gio::Menu::new();
    find.append_item(&commands::item("win.use-selection-for-replace"));
    menu.append_section(None, &find);
    // Highlight and the comments, which only the Insert menu of Desk
    // Writer draws (B-169 AC-6, AC-10).
    let comments = gio::Menu::new();
    comments.append_item(&commands::item("win.insert-highlight"));
    comments.append_item(&commands::item("win.next-comment"));
    comments.append_item(&commands::item("win.previous-comment"));
    comments.append_item(&commands::item("win.show-comments"));
    comments.append_item(&commands::item("win.remove-comments"));
    menu.append_section(None, &comments);
    // Edit > Track Changes of Pages 15.4, which turns tracking off too
    // (REV-03).
    let tracking = gio::Menu::new();
    tracking.append_item(&commands::item("win.track-changes"));
    tracking.append_item(&commands::item("win.accept-change"));
    tracking.append_item(&commands::item("win.reject-change"));
    tracking.append_item(&commands::item("win.accept-all-changes"));
    tracking.append_item(&commands::item("win.reject-all-changes"));
    tracking.append_item(&commands::item("win.save-final"));
    menu.append_section(None, &tracking);
    let characters = gio::Menu::new();
    characters.append_submenu(Some(&tr("_Transformations")), &transformations_menu());
    menu.append_section(None, &characters);
    menu.append_section(None, &substitutions_menu());
    menu.append_section(None, &writing_tools_menu());
    menu
}

/// What Edit > Substitutions of Pages 15.4 does with the panel of macOS
/// for quotes already typed (PXV-08). GNOME has no such panel, so it is a
/// command: on the selection, or on the whole text when nothing is
/// selected.
fn substitutions_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append_item(&commands::item("win.convert-quotes"));
    menu
}

/// Format > Font > Character Spacing of iWork (FMT-10), in the context menu
/// of the text and in the command search.
fn spacing_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append_item(&commands::item("win.tighten-spacing"));
    menu.append_item(&commands::item("win.loosen-spacing"));
    menu.append_item(&commands::item("win.no-spacing"));
    menu
}

/// Format > Font > Baseline of iWork (FMT-06), in the context menu of the
/// text and in the command search.
fn baseline_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append_item(&commands::item("win.default-baseline"));
    menu.append_item(&commands::item("win.superscript"));
    menu.append_item(&commands::item("win.subscript"));
    let shift = gio::Menu::new();
    shift.append_item(&commands::item("win.raise-baseline"));
    shift.append_item(&commands::item("win.lower-baseline"));
    menu.append_section(None, &shift);
    menu
}

/// Edit > Transformations of Pages, which change the characters themselves:
/// their case (W054) and, for Chinese, Japanese and Korean, the room they
/// take (PXV-43). In the context menu of the text and in the command
/// search.
fn transformations_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append_item(&commands::item("win.make-upper-case"));
    menu.append_item(&commands::item("win.make-lower-case"));
    menu.append_item(&commands::item("win.capitalize"));
    let width = gio::Menu::new();
    width.append_item(&commands::item("win.rotate-to-horizontal"));
    width.append_item(&commands::item("win.full-width"));
    width.append_item(&commands::item("win.half-width"));
    menu.append_section(None, &width);
    menu
}

/// Spelling and Grammar, in the context menu (TXT-10, TXT-11).
fn spelling_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    // Show Spelling and Grammar, as the submenu of Pages names it.
    menu.append_item(&commands::item_as(
        "win.spelling",
        &tr("Show _Spelling and Grammar"),
    ));
    menu.append_item(&commands::item("win.check-spelling"));
    let typing = gio::Menu::new();
    typing.append_item(&commands::item("win.check-spelling-while-typing"));
    typing.append_item(&commands::item("win.proofread-while-typing"));
    menu.append_section(None, &typing);
    menu
}

/// The Writing Tools of Look Up (INT-20), in Search Commands.
fn writing_tools_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append_item(&commands::item("win.look-up-dictionary"));
    menu.append_item(&commands::item("win.look-up-web"));
    menu.append_item(&commands::item("win.look-up-wikipedia"));
    menu.append_item(&commands::item("win.statistics"));
    menu
}

/// A path with the extension of the kind of file saved, unless it has it.
fn with_extension(path: PathBuf, extension: &str) -> PathBuf {
    let has = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(extension));
    if has {
        path
    } else {
        let mut name = path.file_name().unwrap_or_default().to_owned();
        name.push(".");
        name.push(extension);
        path.with_file_name(name)
    }
}

/// Whether the path saved to, with its extension added, is another file
/// that exists, which the Save dialog did not ask about replacing.
fn replaces_unasked(picked: &Path, path: &Path) -> bool {
    picked != path && path.exists()
}

thread_local! {
    /// Whether a window of the app looked at the size of the screen.
    static SCREEN_CHECKED: Cell<bool> = const { Cell::new(false) };
}

/// Shows `banner` when the first window of the app appears on a screen
/// smaller than 1280 × 720 (GNM-14). Desk works there, but parts of a
/// window might not fit; the banner does not return until the app opens
/// again.
fn warn_small_screen(window: &adw::ApplicationWindow, banner: &adw::Banner) {
    let banner = banner.downgrade();
    window.connect_map(move |window| {
        if SCREEN_CHECKED.with(|c| c.replace(true)) {
            return;
        }
        let monitor = window
            .surface()
            .and_then(|surface| WidgetExt::display(window).monitor_at_surface(&surface));
        if let (Some(monitor), Some(banner)) = (monitor, banner.upgrade()) {
            let area = monitor.geometry();
            if header::is_small_screen(area.width(), area.height()) {
                banner.set_revealed(true);
            }
        }
    });
}

/// Hides the sidebar of `split` while it would cover the pages, until its
/// button shows it, and shows it again once there is room if it showed
/// before or was opened meanwhile (B-173). A setter of each breakpoint
/// would not do: the bin applies the next breakpoint before it takes the
/// last one back.
fn hide_when_collapsed(split: &adw::OverlaySplitView) {
    let shown = Rc::new(Cell::new(false));
    split.connect_collapsed_notify(move |split| {
        if split.is_collapsed() {
            shown.set(split.shows_sidebar());
            split.set_show_sidebar(false);
        } else {
            split.set_show_sidebar(shown.get() || split.shows_sidebar());
        }
    });
}

/// The name of a document as the title of its window. A package of Pages
/// is a folder; its name is the document's.
pub fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// The folder of a document, with the home folder as `~`.
fn folder_of(path: &Path) -> String {
    let Some(parent) = path.parent() else {
        return String::new();
    };
    let home = glib::home_dir();
    match parent.strip_prefix(&home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => parent.display().to_string(),
    }
}

/// Adds a document to the recent files of the desktop (DOC-03): a Pages
/// package, not the index file in it that the Open dialog may have picked.
fn remember_recent(path: &Path) {
    let file = gio::File::for_path(crate::package_of(path));
    gtk::RecentManager::default().add_item(&file.uri());
}

/// What tells that a file is the one Desk read or wrote last: when it was
/// changed, and its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Seen {
    time: std::time::SystemTime,
    size: u64,
}

impl Seen {
    /// The file at `path` as it is now; none when there is none.
    fn of(path: &Path) -> Option<Self> {
        let metadata = std::fs::metadata(path).ok()?;
        Some(Self {
            time: metadata.modified().ok()?,
            size: metadata.len(),
        })
    }

    /// Whether `now` is another file. The disks of a network and FAT give
    /// the time of the same file rounded, by up to two seconds.
    fn is_other(self, now: Self) -> bool {
        let apart = now
            .time
            .duration_since(self.time)
            .unwrap_or_else(|earlier| earlier.duration());
        self.size != now.size || apart > std::time::Duration::from_secs(2)
    }
}

/// The last write of the file of a window.
#[derive(Debug, Default)]
struct Written {
    /// The number of the write made or overtaken.
    number: u64,
    /// The file as Desk read or wrote it.
    seen: Option<Seen>,
}

impl Written {
    /// Whether another program changed the file at `path` since. A file
    /// that is gone has nothing to lose.
    fn changed(&self, path: &Path) -> bool {
        self.seen
            .zip(Seen::of(path))
            .is_some_and(|(seen, now)| seen.is_other(now))
    }
}

/// The writes of the file of a window, in the order the window asked for
/// them, whether made on its thread or on another (B-058).
#[derive(Default)]
struct Writes {
    /// The last write made or overtaken, held while a write is made, so
    /// that two never cross and one asked for earlier does not land after
    /// a later one.
    file: Arc<Mutex<Written>>,
    /// The number of the last write asked for.
    asked: Cell<u64>,
    /// The number of the last write whose end the window took in.
    applied: Cell<u64>,
    /// Whether a write is being made on another thread.
    busy: Cell<bool>,
    /// Whether a save was due while it was.
    again: Cell<bool>,
}

impl Writes {
    /// The number of a new write.
    fn number(&self) -> u64 {
        let number = self.asked.get() + 1;
        self.asked.set(number);
        number
    }

    /// The file, for a write of the thread of the window, once a write
    /// made on another thread has ended; the writes asked for before,
    /// which have not started, are not made.
    fn overtake(&self) -> MutexGuard<'_, Written> {
        let mut file = self.lock();
        let number = self.number();
        file.number = number;
        self.applied.set(number);
        file
    }

    /// The last write, once one that is being made has ended.
    fn lock(&self) -> MutexGuard<'_, Written> {
        self.file.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// How a write made on another thread ended.
#[derive(Debug, PartialEq, Eq)]
enum Ended {
    Written,
    /// A later write was made first, which holds more.
    Overtaken,
    /// Another program changed the file, which was not written.
    ChangedOutside,
    Failed(String),
}

/// Makes write number `number` of the file at `path` with `write`, unless
/// a later one was made first or another program changed the file.
fn write_once(
    file: &Mutex<Written>,
    number: u64,
    path: &Path,
    write: impl FnOnce() -> Result<(), String>,
) -> Ended {
    let mut file = file.lock().unwrap_or_else(PoisonError::into_inner);
    if file.number >= number {
        return Ended::Overtaken;
    }
    if file.changed(path) {
        return Ended::ChangedOutside;
    }
    match write() {
        Ok(()) => {
            file.number = number;
            file.seen = Seen::of(path);
            Ended::Written
        }
        Err(message) => Ended::Failed(message),
    }
}

/// Keeps the file as it is as an automatic version before it is written
/// over, when an hour has passed since the last version, and thins the
/// old versions (DOC-11).
fn keep_hourly_version(path: &Path) {
    if !path.exists() {
        return;
    }
    let store = crate::versions::Store::for_document(path);
    let now = crate::versions::now();
    if store
        .latest()
        .is_none_or(|v| now - v.time >= crate::versions::HOURLY_SECONDS)
    {
        // An hourly version is kept without being asked for, so one that
        // cannot be kept is logged, and the document is still written.
        if let Err(error) = store.keep(path, crate::versions::Kind::Automatic, now) {
            glib::g_warning!(
                "desk",
                "cannot keep a version of {}: {error}",
                path.display()
            );
        }
    }
    store.thin(now, crate::versions::local_offset());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_write_asked_for_earlier_does_not_land_after_a_later_one() {
        // B-058: the file is written on another thread, and a save on
        // close writes it on the thread of the window meanwhile.
        let writes = Writes::default();
        let path = Path::new("/nonexistent/Letter.odt");
        let (first, second) = (writes.number(), writes.number());
        assert_eq!(
            write_once(&writes.file, second, path, || Ok(())),
            Ended::Written
        );
        let mut wrote = false;
        let ended = write_once(&writes.file, first, path, || {
            wrote = true;
            Ok(())
        });
        assert_eq!(ended, Ended::Overtaken);
        assert!(!wrote);
        let third = writes.number();
        assert_eq!(
            write_once(&writes.file, third, path, || Err("full".into())),
            Ended::Failed("full".into())
        );
        // A write of the thread of the window overtakes those asked for
        // before it that have not started.
        let fourth = writes.number();
        drop(writes.overtake());
        assert_eq!(
            write_once(&writes.file, fourth, path, || Ok(())),
            Ended::Overtaken
        );
        assert_eq!(writes.applied.get(), 5);
    }

    #[test]
    fn d_108_a_file_that_another_program_changed_is_not_written_over() {
        let path = std::env::temp_dir().join(format!("desk-seen-{}.odt", std::process::id()));
        std::fs::write(&path, "as Desk wrote it").unwrap();
        let writes = Writes::default();
        writes.lock().seen = Seen::of(&path);
        let write = |text: &'static str| {
            let path = path.clone();
            move || std::fs::write(path, text).map_err(|e| e.to_string())
        };
        let ended = write_once(
            &writes.file,
            writes.number(),
            &path,
            write("longer, by Desk"),
        );
        assert_eq!(ended, Ended::Written);
        // Its own write is not a change of another program.
        let ended = write_once(&writes.file, writes.number(), &path, write("by Desk again"));
        assert_eq!(ended, Ended::Written);
        std::fs::write(&path, "what another program wrote").unwrap();
        let ended = write_once(&writes.file, writes.number(), &path, write("by Desk"));
        assert_eq!(ended, Ended::ChangedOutside);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "what another program wrote"
        );
        // A file that is gone is written again.
        std::fs::remove_file(&path).unwrap();
        let ended = write_once(&writes.file, writes.number(), &path, write("by Desk"));
        assert_eq!(ended, Ended::Written);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn mod_03_a_document_without_a_template_starts_with_basic_styles() {
        let count = |target: &str| {
            let document = crate::new_text(target);
            let styles = document.styles();
            let of = |family| styles.iter().filter(|s| s.family() == family).count();
            // The list and the character styles are the same in every
            // document (LST-05, PS-1396).
            assert_eq!(of(desk_model::StyleFamily::List), 8, "{target}");
            assert_eq!(of(desk_model::StyleFamily::Character), 7, "{target}");
            of(desk_model::StyleFamily::Paragraph)
        };
        // Body and the eight styles of the Blank templates of Pages 15.4.
        assert_eq!(count("blank"), 9);
        assert_eq!(count("layout"), 9);
        // An envelope keeps only Body.
        assert_eq!(count("envelope-classic"), 1);
    }

    #[test]
    fn a_file_read_with_losses_is_saved_over_only_after_asking() {
        // B-061, decided by the owner (D-031): a file opened with content
        // Desk does not read was saved over on its own after the first
        // edit.
        assert_eq!(save_route(true, false, false), SaveRoute::InPlace);
        assert_eq!(save_route(true, false, true), SaveRoute::AskFirst);
        assert_eq!(save_route(false, false, true), SaveRoute::NewFile);
        assert_eq!(save_route(true, true, true), SaveRoute::NewFile);
        assert_eq!(save_route(true, true, false), SaveRoute::NewFile);
    }

    #[test]
    fn a_file_saved_over_once_is_not_asked_about_again() {
        // Review of the pull request of D-031: after Save Over, Revert or
        // a version restored read the file again and asked again, and the
        // versions could no longer be browsed.
        let file = Path::new("/d/Report.odt");
        assert!(waits_to_ask(true, None, file));
        assert!(!waits_to_ask(true, Some(file), file));
        assert!(waits_to_ask(true, Some(Path::new("/d/Other.odt")), file));
        // A font replaced by another loses nothing, and does not ask.
        assert!(!waits_to_ask(false, None, file));
        // The versions of a file that waits to be asked can be browsed.
        assert!(SaveRoute::AskFirst.has_file());
        assert!(SaveRoute::InPlace.has_file());
        assert!(!SaveRoute::NewFile.has_file());
    }

    #[test]
    fn doc_14_a_copy_is_named_after_the_original() {
        assert_eq!(copy_name("Letter"), "Letter copy");
    }

    #[test]
    fn a_recovered_document_keeps_its_name_in_its_draft() {
        // Second and third reviews of RV batch 5: recovered twice, a
        // document was "(recovered) (recovered)"; renamed, it went back.
        let recovered = ("Letter (recovered)".to_string(), "Letter".to_string());
        assert_eq!(draft_name("Letter (recovered)", Some(&recovered)), "Letter");
        assert_eq!(draft_name("Note", Some(&recovered)), "Note");
        assert_eq!(draft_name("Note", None), "Note");
    }

    #[test]
    fn a_name_saved_with_its_extension_added_asks_before_replacing() {
        // Review RV, batch 5: "Report" typed in the Save dialog saved over
        // an existing Report.odt without asking.
        let folder = std::env::temp_dir().join(format!("desk-replace-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let typed = folder.join("Report");
        let saved = with_extension(typed.clone(), "odt");
        assert!(!replaces_unasked(&typed, &saved));
        std::fs::write(&saved, b"kept").unwrap();
        assert!(replaces_unasked(&typed, &saved));
        // The dialog itself asked about a name typed with its extension.
        assert!(!replaces_unasked(&saved, &saved));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn doc_09_a_saved_file_gets_the_extension_of_its_kind() {
        assert_eq!(
            with_extension(PathBuf::from("/d/Letter"), "odt"),
            PathBuf::from("/d/Letter.odt")
        );
        assert_eq!(
            with_extension(PathBuf::from("/d/Letter.ODT"), "odt"),
            PathBuf::from("/d/Letter.ODT")
        );
        // A Pages document saved again becomes a new ODT next to it.
        assert_eq!(
            with_extension(PathBuf::from("/d/Report.pages"), "odt"),
            PathBuf::from("/d/Report.pages.odt")
        );
    }

    #[test]
    fn b168_ac10_a_command_turns_on_and_off_with_the_selection() {
        // Cut is off with the pointer in the text, as in Pages 16.0, and on
        // once text is selected; Lock is off with no object (PS-1198,
        // PS-1296).
        const PAGES: Profile = crate::profile::tests::profile("Pages", crate::ContainerKind::Pages);
        let found = crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.RulesTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            let document = DocumentWindow::new_window(&app, &PAGES);
            document.new_from_blank();
            let editor = document.editor().expect("a document");
            let on = |name: &str| document.actions.is_action_enabled(name);
            let before = (on("cut"), on("lock"));
            editor.replace_selection("Typing", "Some words");
            editor.select_all();
            let after = (on("cut"), on("lock"));
            document.window().destroy();
            (before, after)
        });
        match found {
            Some(found) => assert_eq!(found, ((false, false), (true, false))),
            None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
        }
    }

    /// B-313 (D-200): a template has the place of an object pinned in the text
    /// measured from the top of its paragraph, as a saved document has.
    #[test]
    fn b313_a_template_has_the_place_of_a_pinned_object_measured() {
        const PAGES: Profile = crate::profile::tests::profile("Pages", crate::ContainerKind::Pages);
        fn tops(document: &Document) -> String {
            let tops = document.objects().iter().map(|o| o.frame.y.to_string());
            tops.collect::<Vec<_>>().join(" ")
        }
        const FORMAT: crate::TemplateFormat = crate::TemplateFormat {
            name: "",
            extension: "ott",
            media_type: "",
            save: |document, _, _| Ok(tops(document).into_bytes()),
            thumbnail: |_| None,
            title: "",
            about: "",
            sections: &[],
            start: |_| Document::new_word_processing(),
        };
        let found = crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.PinnedTemplateTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            let window = DocumentWindow::new_window(&app, &PAGES);
            window.new_from_blank();
            let editor = window.editor().expect("a document");
            editor.replace_selection("Typing", &"some words ".repeat(120));
            editor.insert_shape(crate::editing::NewShape::Rectangle);
            editor.set_object("Place", |o| {
                o.frame = desk_model::Frame::from_pt(300.0, 150.0, 80.0, 40.0);
            });
            // Lines before the pin, in its paragraph, take the shape down.
            let start = crate::text_nav::Spot::new(0, 5);
            editor.select(crate::text_nav::Selection::cursor(start));
            editor.replace_selection("Typing", &"more ".repeat(60));
            let written = window.template_bytes(FORMAT, Path::new("/d/Letter.ott"));
            let measured = tops(&editor.measured(editor.document(), false));
            let held = tops(&editor.document());
            window.window().destroy();
            (String::from_utf8(written.unwrap()).unwrap(), measured, held)
        });
        match found {
            Some((written, measured, held)) => {
                assert_ne!(measured, held);
                assert_eq!(written, measured);
            }
            None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
        }
    }

    #[test]
    fn b168_ac10_default_text_box_stays_off_for_a_shape_when_the_rules_run_again() {
        // Set as Default Text Box Appearance is off with a shape selected,
        // as in Pages 16.0; a change of the clipboard ran the rules again
        // and turned it on, since the rule asked only for an object.
        const PAGES: Profile = crate::profile::tests::profile("Pages", crate::ContainerKind::Pages);
        let found = crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.TextBoxRuleTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            let document = DocumentWindow::new_window(&app, &PAGES);
            document.new_from_blank();
            let editor = document.editor().expect("a document");
            let on = || document.actions.is_action_enabled("default-text-box");
            editor.insert_shape(crate::editing::NewShape::Rectangle);
            let shape = on();
            document.apply_rules();
            let again = on();
            editor.insert_shape(crate::editing::NewShape::TextBox);
            // A new text box is edited at once: select it as an object.
            if let Some(desk_model::Story::TextBox(id)) = editor.story() {
                editor.select_objects(vec![id]);
            }
            let text_box = on();
            document.window().destroy();
            (shape, again, text_box)
        });
        match found {
            Some(found) => assert_eq!(found, (false, false, true)),
            None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
        }
    }

    #[test]
    fn b168_ac10_new_style_from_selection_stays_off_with_two_objects() {
        // Create Style of Pages 16.0 makes the style of one object, so it
        // is off with two (PS-2956); the panes turned the action on again
        // after the rules, from the first object (review of #487).
        const PAGES: Profile = crate::profile::tests::profile("Pages", crate::ContainerKind::Pages);
        let found = crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.NewStyleRuleTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            let document = DocumentWindow::new_window(&app, &PAGES);
            document.new_from_blank();
            let editor = document.editor().expect("a document");
            // The action of the window, which the menus and the panes run.
            let on = || {
                (
                    document.actions.is_action_enabled("new-object-style"),
                    document
                        .window()
                        .lookup_action("new-object-style")
                        .is_some_and(|a| a.is_enabled()),
                )
            };
            editor.insert_shape(crate::editing::NewShape::Rectangle);
            let first = editor.selected_objects();
            document.apply_rules();
            document.show_format();
            let one = on();
            editor.insert_shape(crate::editing::NewShape::Rectangle);
            let both = [first, editor.selected_objects()].concat();
            editor.select_objects(both);
            document.apply_rules();
            document.show_format();
            let two = on();
            document.window().destroy();
            (one, two)
        });
        match found {
            Some(found) => assert_eq!(found, ((true, true), (false, false))),
            None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
        }
    }

    /// The buttons of several objects are on only when the text of each has
    /// what they give, and give it to all of them (AC-56).
    #[test]
    fn obj_13_w125_the_buttons_say_what_the_texts_of_the_objects_share() {
        const PAGES: Profile = crate::profile::tests::profile("Pages", crate::ContainerKind::Pages);
        let found = crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.SharedTextTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            let document = DocumentWindow::new_window(&app, &PAGES);
            document.new_from_blank();
            let editor = document.editor().expect("a document");
            let texts = ["One", "Two"].map(|text| {
                editor.insert_shape(crate::editing::NewShape::TextBox);
                editor.replace_selection("Typing", text);
                let Some(desk_model::Story::TextBox(id)) = editor.story() else {
                    panic!("a text box");
                };
                editor.leave_story(None);
                id
            });
            let state =
                |name: &str| gio::prelude::ActionGroupExt::action_state(&document.actions, name);
            let on = |name: &str| state(name).and_then(|s| s.get::<bool>()).unwrap();
            let align = || state("align").and_then(|s| s.get::<String>()).unwrap();
            let give = |to: &[desk_model::NodeId]| {
                editor.select_objects(to.to_vec());
                for name in ["bold", "text-direction"] {
                    gio::prelude::ActionGroupExt::activate_action(&document.actions, name, None);
                }
                document.show_format();
            };
            let shown = || (on("bold"), on("text-direction"), align());
            // The first alone has them, and then both.
            give(&texts[..1]);
            let first = shown();
            editor.select_objects(texts.to_vec());
            document.show_format();
            let apart = shown();
            give(&texts);
            let both = shown();
            document.window().destroy();
            [first, apart, both]
        });
        match found {
            Some(found) => {
                let right = String::from("right");
                assert_eq!(
                    found,
                    [
                        (true, true, right.clone()),
                        (false, false, String::new()),
                        (true, true, right)
                    ]
                );
            }
            None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
        }
    }

    /// PXV-01 (PS-0306, PS-0748, PS-0749), FMT-05 and FMT-06: in Screen View
    /// the keys of the zoom step through the text sizes, which have more
    /// steps than the zoom, and the commands of the letters are of the
    /// text.
    #[test]
    fn pxv_01_fmt_05_the_keys_of_the_zoom_and_of_the_letters_have_their_own_steps() {
        const PAGES: Profile = crate::profile::tests::profile("Pages", crate::ContainerKind::Pages);
        let found = crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.TextSizeTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            let document = DocumentWindow::new_window(&app, &PAGES);
            document.new_from_blank();
            let run = |name: &str, value: Option<&str>| {
                let value = value.map(ToVariant::to_variant);
                gio::prelude::ActionGroupExt::activate_action(
                    &document.actions,
                    name,
                    value.as_ref(),
                );
            };
            let zoom = |to: &str| {
                run("zoom", Some(to));
                document.view.zoom()
            };
            let pages = [zoom("1"), zoom("in"), zoom("out")];
            document.show_screen_view(true);
            let flow = [zoom("1"), zoom("in"), zoom("in"), zoom("out")];
            document.show_screen_view(false);
            let editor = document.editor().expect("a document");
            editor.replace_selection("Typing", "Text");
            editor.select_all();
            document.apply_rules();
            let size = || editor.format().character.font_size.to_pt();
            let start = size();
            run("font-bigger", None);
            run("superscript", None);
            let look = (size() - start, editor.format().character.baseline);
            document.window().destroy();
            (pages, flow, look)
        });
        match found {
            Some((pages, flow, look)) => {
                assert_eq!(pages, [1.0, geometry::zoom_in(1.0), 1.0]);
                assert_eq!(flow, [1.0, 1.1, 1.2, 1.1]);
                assert_eq!(look, (1.0, desk_model::Baseline::Superscript));
            }
            None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
        }
    }

    /// The actions of a menu and of its sections and submenus.
    fn actions_of(menu: &gio::MenuModel) -> Vec<String> {
        let mut found = Vec::new();
        for i in 0..menu.n_items() {
            if let Some(action) = menu.item_attribute_value(i, "action", None) {
                found.extend(action.str().map(str::to_owned));
            }
            for link in ["section", "submenu"] {
                if let Some(inner) = menu.item_link(i, link) {
                    found.extend(actions_of(&inner));
                }
            }
        }
        found
    }

    #[test]
    fn b168_ac13_each_kind_of_selection_has_its_context_menu() {
        // What is selected picks the menu: cells before objects, and
        // objects before text.
        let state = |objects, in_text| commands::State {
            objects,
            in_text,
            ..Default::default()
        };
        // The table of the cells selected is an object selected too.
        assert_eq!(ContextKind::of(&state(1, true), true), ContextKind::Cells);
        assert_eq!(
            ContextKind::of(&state(1, false), false),
            ContextKind::Objects
        );
        assert_eq!(ContextKind::of(&state(0, true), false), ContextKind::Text);
        assert_eq!(ContextKind::of(&state(0, false), false), ContextKind::Page);
        // Each menu holds what applies to its kind, as mockup 66 draws.
        let has = |menu: &gio::Menu, action: &str| {
            actions_of(menu.upcast_ref()).iter().any(|a| a == action)
        };
        const PAGES: Profile = crate::profile::tests::profile("Pages", crate::ContainerKind::Pages);
        const SLIDES: Profile =
            crate::profile::tests::profile("Slides", crate::ContainerKind::Slides);
        let text = context_menu(&PAGES, &gio::Menu::new(), false).menu;
        assert!(has(&text, "win.paste-match-style") && has(&text, "win.insert-comment"));
        assert!(!has(&text, "win.undo") && !has(&text, "win.duplicate-objects"));
        let cells = cells_menu(&PAGES);
        assert!(has(&cells, "win.table-merge-cells") && has(&cells, "win.cut"));
        let shapes = commands::State {
            shapes: 1,
            ..Default::default()
        };
        let objects = objects_menu(&PAGES, &shapes, None);
        assert!(has(&objects, "win.duplicate-objects") && has(&objects, "win.bring-to-front"));
        assert!(has(&objects, "win.make-editable") && !has(&objects, "win.unmask"));
        // An image in the text has no order, no link and no copy beside it
        // (PS-3282), and one selected with a shape can take it for a mask.
        let image = commands::State {
            objects: 1,
            images: 1,
            inline: 1,
            ..Default::default()
        };
        let menu = objects_menu(&PAGES, &image, None);
        assert!(has(&menu, "win.edit-mask") && has(&menu, "win.replace-image"));
        for action in [
            "duplicate-objects",
            "bring-to-front",
            "align-objects",
            "lock",
            "insert-link",
        ] {
            assert!(!has(&menu, &format!("win.{action}")), "{action}");
        }
        // A line has the items of a shape, which its rules turn off
        // (PS-1425, PS-2580).
        let line = commands::State {
            objects: 1,
            lines: 1,
            connections: 1,
            ..Default::default()
        };
        assert!(has(
            &objects_menu(&PAGES, &line, None),
            "win.save-to-my-shapes"
        ));
        for action in ["make-editable", "break-apart", "save-to-my-shapes"] {
            assert!(!PAGES.rules()[action].holds(&line), "{action}");
        }
        let page = page_menu(&PAGES);
        assert!(has(&page, "win.select-all") && !has(&page, "win.cut"));
        // Desk Slides comments a text and, as its mockup 66 draws it, an
        // object (S158). Bookmarks are of Desk Writer.
        let slide = context_menu(&SLIDES, &gio::Menu::new(), false).menu;
        assert!(has(&slide, "win.insert-comment") && !has(&slide, "win.insert-bookmark"));
        assert!(has(
            &objects_menu(&SLIDES, &shapes, None),
            "win.insert-comment"
        ));
        assert!(!has(&objects, "win.insert-comment"));
    }

    #[test]
    fn b248_the_context_menus_have_what_mockups_66_draw() {
        let has = |menu: &gio::Menu, action: &str| {
            actions_of(menu.upcast_ref()).iter().any(|a| a == action)
        };
        // Text: one Look Up, and the paragraph styles of the document.
        let styles = gio::Menu::new();
        styles.append(Some("Body"), Some("win.paragraph-style(0)"));
        const PAGES: Profile = crate::profile::tests::profile("Pages", crate::ContainerKind::Pages);
        let text = context_menu(&PAGES, &styles, false).menu;
        assert!(has(&text, "win.look-up-dictionary") && has(&text, "win.paragraph-style"));
        assert!(has(&text, "win.phonetic-guide"));
        // The submenus of mockup 415 (PXV-43, FMT-05, FMT-06, FMT-10),
        // which Search Commands finds too.
        for action in [
            "font-bigger",
            "font-smaller",
            "tighten-spacing",
            "loosen-spacing",
            "no-spacing",
            "default-baseline",
            "superscript",
            "subscript",
            "raise-baseline",
            "lower-baseline",
            "make-upper-case",
            "rotate-to-horizontal",
            "full-width",
            "half-width",
        ] {
            let action = format!("win.{action}");
            assert!(has(&text, &action), "{action}");
            let mut found = Vec::new();
            for menu in [format_menu(), edit_menu()] {
                command_search::commands(&PAGES, menu.upcast_ref(), "", &mut found);
            }
            command_search::keyed(&PAGES, &mut found);
            assert!(found.iter().any(|c| c.action == action), "{action}");
        }
        // A link has Edit Link and Remove Link in the place of Add Link
        // (B-169 AC-13).
        let linked = context_menu(&PAGES, &styles, true).menu;
        assert!(has(&linked, "win.edit-link") && has(&linked, "win.remove-link"));
        assert!(!has(&linked, "win.insert-link") && !has(&text, "win.edit-link"));
        assert!(!has(&text, "win.look-up-web") && !has(&text, "win.look-up-wikipedia"));
        assert!(has(&edit_menu(), "win.look-up-web") && has(&edit_menu(), "win.look-up-wikipedia"));
        // Objects: Delete for any, Replace Image… for an image alone.
        let shape = commands::State {
            objects: 1,
            shapes: 1,
            ..Default::default()
        };
        let image = commands::State {
            objects: 1,
            images: 1,
            ..Default::default()
        };
        assert!(has(
            &objects_menu(&PAGES, &shape, None),
            "win.delete-objects"
        ));
        assert!(!has(
            &objects_menu(&PAGES, &shape, None),
            "win.replace-image"
        ));
        assert!(has(
            &objects_menu(&PAGES, &image, None),
            "win.replace-image"
        ));
        // Their rules: Delete with an object, Replace Image… with one image.
        let rules = PAGES.rules();
        let on = |action: &str, state: &commands::State| rules[action].holds(state);
        assert!(on("delete-objects", &shape) && !on("delete-objects", &Default::default()));
        assert!(on("replace-image", &image) && !on("replace-image", &shape));
        // An image replaces an equation on the page, and not one in the line
        // of a text (B-124-equations AC-13, PS-1057, KS-1412, NS-1178).
        let equation = |inline| commands::State {
            objects: 1,
            equations: 1,
            inline,
            ..Default::default()
        };
        for (state, replaces) in [(equation(0), true), (equation(1), false)] {
            assert!(has(
                &objects_menu(&PAGES, &state, None),
                "win.edit-equation"
            ));
            assert_eq!(
                has(&objects_menu(&PAGES, &state, None), "win.replace-image"),
                replaces
            );
            assert_eq!(on("replace-image", &state), replaces);
        }
    }

    #[test]
    fn ac22_a_movie_and_a_sound_have_their_context_menus() {
        const PAGES: Profile = crate::profile::tests::profile("Pages", crate::ContainerKind::Pages);
        const SLIDES: Profile =
            crate::profile::tests::profile("Slides", crate::ContainerKind::Slides);
        let state = |sounds, inline| commands::State {
            objects: 1,
            media: 1,
            sounds,
            inline,
            with_text: inline,
            ..Default::default()
        };
        let has = |profile: &Profile, state: &commands::State, action: &str| {
            let menu = objects_menu(profile, state, None);
            (actions_of(menu.upcast_ref()).iter()).any(|a| a.strip_prefix("win.") == Some(action))
        };
        let (movie, sound) = (state(0, 0), state(1, 0));
        // Only a movie on a slide has a link (PS-3279, PS-3280, NS-1723,
        // KS-0795, KS-1413).
        assert!(has(&SLIDES, &movie, "insert-link"));
        for (profile, state) in [(&PAGES, &movie), (&PAGES, &sound), (&SLIDES, &sound)] {
            assert!(!has(profile, state, "insert-link"));
        }
        assert!(has(&PAGES, &movie, "replace-movie") && !has(&PAGES, &sound, "replace-movie"));
        // One that moves with the text has the same menu, and its rule takes
        // Lock out (PS-3281).
        let in_text = state(0, 1);
        for action in ["duplicate-objects", "bring-to-front", "align-objects"] {
            assert!(has(&PAGES, &in_text, action), "{action}");
        }
        let rules = PAGES.rules();
        assert!(rules["lock"].holds(&movie) && !rules["lock"].holds(&in_text));
        assert!(rules["replace-movie"].holds(&movie) && !rules["replace-movie"].holds(&sound));
    }

    #[test]
    fn ndoc_08_search_commands_name_the_change_of_an_area() {
        // Desk Tables names its changes, as Numbers does in Edit > Undo;
        // the window reads them from its area (B-249, D-093).
        let menu = undo_menu((Some("Rename Table".to_owned()), None));
        let label = |i| {
            menu.item_attribute_value(i, "label", Some(glib::VariantTy::STRING))
                .and_then(|v| v.get::<String>())
        };
        assert_eq!(label(0).as_deref(), Some("_Undo Rename Table"));
        assert_eq!(label(1).as_deref(), Some("_Redo"));
    }

    #[test]
    fn b249_ac2_one_menu_of_cells_with_what_each_profile_adds() {
        let has = |menu: &gio::Menu, action: &str| {
            actions_of(menu.upcast_ref()).iter().any(|a| a == action)
        };
        const PAGES: Profile = crate::profile::tests::profile("Pages", crate::ContainerKind::Pages);
        const SLIDES: Profile =
            crate::profile::tests::profile("Slides", crate::ContainerKind::Slides);
        let pages = cells_menu(&PAGES);
        let slides = cells_menu(&SLIDES);
        for menu in [&pages, &slides] {
            assert!(has(menu, "win.paste-match-style") && has(menu, "win.table-add-row-above"));
            assert!(has(menu, "win.table-fill-down") && has(menu, "win.table-sort-descending"));
            assert!(!has(menu, "win.show-highlighting-rules"));
        }
        assert!(has(&pages, "win.insert-comment") && has(&slides, "win.insert-comment"));
        // Every item is a command of the register, and the keys of rows
        // and columns are those of iWork (NS-0112 to NS-0115). The tables
        // of text reach the rows, the columns and Clear by it (PS-1039,
        // PS-1040, PS-1041, PS-1045), as those of a sheet do (NS-1113).
        assert!(commands::unregistered(&PAGES, pages.upcast_ref()).is_empty());
        assert!(commands::problems(&PAGES).is_empty());
        assert_eq!(
            PAGES.command("win.table-add-row-above").map(|c| c.keys),
            Some(&["<Alt>Up"][..])
        );
    }

    #[test]
    fn sf13_ac9_a_new_document_of_an_app_without_templates_is_of_its_kind() {
        // Desk Slides has files and no templates yet: Ctrl+N and Ctrl+T
        // start a presentation, not a text from the Blank of Desk Writer.
        const OPENER: crate::Opener = crate::Opener {
            filters: &[],
            open: |_, _| Err(OpenError::Failed(String::new())),
            saves: ("", "odp"),
            save: |_, _, _| Err(String::new()),
            objects: None,
            word: None,
            epub: None,
            merge_tables: None,
            template: None,
        };
        const SLIDES: Profile = Profile {
            files: Some(&OPENER),
            ..crate::profile::tests::profile("Slides", crate::ContainerKind::Slides)
        };
        let found = crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.NewOfItsKindTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            let document = DocumentWindow::new_window(&app, &SLIDES);
            document.new_as_preferred();
            let presents = document.editor().is_some_and(|e| e.is_presentation());
            document.window().destroy();
            presents
        });
        match found {
            Some(presents) => assert!(presents),
            None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
        }
    }

    #[test]
    fn b248_search_commands_name_the_change_undo_takes_back() {
        // Pages names the change in Edit > Undo (DOC-12, PS-0046); Desk
        // has no Edit menu, so Search Commands names it.
        const PAGES: Profile = crate::profile::tests::profile("Pages", crate::ContainerKind::Pages);
        let found = crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.NamedUndoTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            let document = DocumentWindow::new_window(&app, &PAGES);
            document.new_from_blank();
            let editor = document.editor().expect("a document");
            let labels = |menu: gio::Menu| -> Vec<String> {
                (0..menu.n_items())
                    .filter_map(|i| {
                        menu.item_attribute_value(i, "label", Some(glib::VariantTy::STRING))
                            .and_then(|v| v.get::<String>())
                    })
                    .collect()
            };
            let before = labels(undo_menu(document.history()));
            editor.replace_selection("Typing", "x");
            let typed = labels(undo_menu(document.history()));
            document.window().destroy();
            (before, typed)
        });
        match found {
            Some((before, typed)) => {
                assert_eq!(before, ["_Undo", "_Redo"]);
                assert_eq!(typed, ["_Undo Typing", "_Redo"]);
            }
            None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
        }
    }

    #[test]
    fn b168_ac10_the_plus_of_character_styles_needs_text_over_its_style() {
        // The + of Character Styles of Pages 16.0 is off until the text
        // differs from its character style (PS-3267).
        const PAGES: Profile = crate::profile::tests::profile("Pages", crate::ContainerKind::Pages);
        let found = crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.CharacterStyleRuleTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            let document = DocumentWindow::new_window(&app, &PAGES);
            document.new_from_blank();
            let editor = document.editor().expect("a document");
            let on = || {
                document.apply_rules();
                document.show_format();
                document
                    .window()
                    .lookup_action("new-character-style")
                    .is_some_and(|a| a.is_enabled())
            };
            editor.replace_selection("Typing", "one two");
            editor.select_all();
            let plain = on();
            editor.set_character_attrs(
                "Italic",
                &desk_model::CharAttrs {
                    italic: Some(true),
                    ..desk_model::CharAttrs::default()
                },
            );
            let italic = on();
            document.window().destroy();
            (plain, italic)
        });
        match found {
            Some(found) => assert_eq!(found, (false, true)),
            None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
        }
    }

    #[test]
    fn b168_ac10_the_order_commands_follow_the_place_of_the_object() {
        // With two shapes, Bring Forward is off for the one in front and
        // Send Backward for the one behind, as in Pages 16.0, where Arrange
        // would move nothing (PS-1859, PS-2176).
        const PAGES: Profile = crate::profile::tests::profile("Pages", crate::ContainerKind::Pages);
        let found = crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.OrderRuleTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            let document = DocumentWindow::new_window(&app, &PAGES);
            document.new_from_blank();
            let editor = document.editor().expect("a document");
            let on = |name: &str| document.actions.is_action_enabled(name);
            let order = || {
                (
                    on("bring-forward"),
                    on("send-backward"),
                    on("combine-shapes"),
                )
            };
            editor.insert_shape(crate::editing::NewShape::Rectangle);
            let back = editor.selected_objects();
            editor.insert_shape(crate::editing::NewShape::Ellipse);
            let ahead = editor.selected_objects();
            let front = order();
            editor.select_objects(back.clone());
            let behind = order();
            editor.select_objects([back, ahead].concat());
            let both = order();
            document.window().destroy();
            (front, behind, both)
        });
        match found {
            Some(found) => assert_eq!(
                found,
                (
                    (false, true, false),
                    (true, false, false),
                    (false, false, true)
                )
            ),
            None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
        }
    }

    #[test]
    fn b247_the_menus_of_desk_slides_turn_on_and_off_as_keynote_does() {
        // What Keynote 16.0 showed on the Mac on 20 and 21 December 2026
        // for each kind of selection, for the items Desk Slides has
        // (KS-1400 to KS-1406, KS-1410).
        const SLIDES: Profile =
            crate::profile::tests::profile("Slides", crate::ContainerKind::Slides);
        const OBJECT: [&str; 9] = [
            "copy-style",
            "cut",
            "copy",
            "flip-horizontal",
            "flip-vertical",
            "lock",
            "align-objects",
            "bring-forward",
            "bring-to-front",
        ];
        // The submenu Distribute Objects opens with one object, and its
        // items need three (KS-0271, NS-0311, PS-3198).
        const NOT_ONE: [&str; 4] = ["unlock", "group", "ungroup", "distribute-objects"];
        const ORDER: [&str; 4] = ["cut", "copy", "send-backward", "send-to-back"];
        // Of a table cell and of a chart (KS-1403, KS-1404, NS-0303).
        const FLIPS: [&str; 3] = ["copy-style", "flip-horizontal", "flip-vertical"];
        let found = crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.KeynoteMenuStateTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            // The window starts a presentation at once.
            let document = DocumentWindow::new_window(&app, &SLIDES);
            let editor = document.editor().expect("a presentation");
            let read = |names: &[&str]| -> Vec<bool> {
                document.apply_rules();
                names
                    .iter()
                    .map(|name| document.actions.is_action_enabled(name))
                    .collect()
            };
            let nothing = read(&["copy-style", "cut", "copy"]);
            // The text box first, so that it stays at the back.
            editor.insert_shape(crate::editing::NewShape::TextBox);
            editor.replace_selection("Typing", "x");
            let Some(desk_model::Story::TextBox(text_box)) = editor.story() else {
                panic!("the new text box is not being edited");
            };
            let in_box = read(&ORDER);
            editor.insert_shape(crate::editing::NewShape::Rectangle);
            let shape = editor.selected_objects();
            editor.insert_shape(crate::editing::NewShape::Line);
            let line = (read(&OBJECT), read(&NOT_ONE));
            editor.select_objects(shape);
            let behind = (read(&OBJECT), read(&NOT_ONE));
            let surface =
                gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 30, 20).unwrap();
            let mut png = Vec::new();
            surface.write_to_png(&mut png).unwrap();
            editor.insert_picture_at(desk_model::Picture::from_png(png).unwrap(), None);
            let image = (read(&OBJECT), read(&NOT_ONE));
            let mut mov = vec![0, 0, 0, 20];
            mov.extend(b"ftypqt  \0\0\0\0qt  moov");
            editor.insert_media(desk_model::Media::from_bytes(mov).unwrap(), None);
            let movie = read(&OBJECT);
            editor.insert_table();
            let cell = read(&FLIPS);
            editor.insert_chart(desk_model::chart::ChartKind::Column);
            let chart = read(&FLIPS);
            // Paste Style, once a look that fits was copied, and with
            // nothing selected (KS-0270).
            editor.copy_style();
            let pasted = read(&["paste-style"]);
            editor.select_objects(Vec::new());
            let unselected = read(&["paste-style"]);
            // The box selected as an object, behind all the others.
            editor.select_objects(vec![text_box]);
            let at_back = read(&ORDER);
            document.window().destroy();
            (
                nothing,
                line,
                behind,
                image,
                movie,
                cell,
                chart,
                in_box,
                at_back,
                [pasted, unselected].concat(),
            )
        });
        let Some((nothing, line, behind, image, movie, cell, chart, in_box, at_back, paste)) =
            found
        else {
            assert!(std::env::var_os("CI").is_none(), "no display in CI");
            return;
        };
        // KS-1406: Copy Style is off with nothing selected, as Cut and Copy.
        assert_eq!(nothing, [false; 3]);
        assert_eq!(paste, [true, false]);
        // KS-1400: a line in front of the others; Arrange cannot move it
        // forward, and Unlock, Group and Ungroup are off.
        let in_front = [true, true, true, true, true, true, true, false, false];
        assert_eq!(line, (in_front.to_vec(), vec![false; 4]));
        // KS-1401: a shape with the line in front of it.
        assert_eq!(behind, (vec![true; 9], vec![false; 4]));
        // KS-1405: an image, as a shape, here in front.
        assert_eq!(image, (in_front.to_vec(), vec![false; 4]));
        // KS-1410: a movie in front: the flips and Lock are on.
        assert_eq!(movie, in_front);
        // KS-1403 and KS-1404: a table cell and a chart are not flipped.
        assert_eq!(
            (cell, chart),
            (vec![true, false, false], vec![true, false, false])
        );
        // KS-1402: text in a box at the back, with no text selected: Cut,
        // Copy, Send Backward and Send to Back are off.
        assert_eq!(in_box, [false; 4]);
        // The same box selected: the order commands that would move it
        // back are off for the place it has, not for the editing.
        assert_eq!(at_back, [true, true, false, false]);
    }

    /// The panel of the data of a chart in the window of each app (S131, W142,
    /// C5-chart-data).
    #[test]
    fn b217_s131_w142_ac1_ac9_the_panel_chart_data_in_a_window() {
        const APPS: [Profile; 3] = [
            crate::profile::tests::profile("Pages", crate::ContainerKind::Pages),
            crate::profile::tests::profile("Tables", crate::ContainerKind::Sheets),
            crate::profile::tests::profile("Slides", crate::ContainerKind::Slides),
        ];
        crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.ChartDataTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            for profile in &APPS {
                let name = profile.info.name;
                let document = DocumentWindow::new_window(&app, profile);
                let new = match profile.container {
                    crate::ContainerKind::Pages => Document::new_page_layout(),
                    crate::ContainerKind::Sheets => Document::new_spreadsheet("Sheet", "Table"),
                    crate::ContainerKind::Slides => Document::new_presentation(),
                };
                document.load_untitled(new, document.untitled());
                let editor = document.editor().expect("a document");
                let is_on = || {
                    document.apply_rules();
                    document.actions.is_action_enabled("edit-chart-data")
                };
                editor.select_objects(Vec::new());
                assert!(!is_on(), "{name}");
                editor.insert_chart(desk_model::chart::ChartKind::Column);
                let chart = editor.selected_objects();
                assert!(is_on(), "{name}");
                editor.lock_objects(true);
                assert!(!is_on(), "{name}");
                editor.lock_objects(false);
                let panel = document.chart_data.widget().clone();
                assert!(!panel.is_visible(), "{name}");
                document.window().present();
                document.actions.activate_action("edit-chart-data", None);
                assert!(panel.is_visible(), "{name}");
                assert_eq!(editor.selected_objects(), chart, "{name}");
                // Copy, Paste and Select All are of the cells, and Undo is of the
                // document.
                for (command, takes) in [("select-all", true), ("copy", true), ("undo", false)] {
                    assert_eq!(
                        document.chart_data.takes(command),
                        takes,
                        "{name}: {command}"
                    );
                }
                assert_eq!(editor.selected_objects(), chart, "{name}");
                editor.focus();
                assert!(!document.chart_data.takes("copy"), "{name}");
                document.window().destroy();
            }
        });
    }

    /// NS-0306, NS-0307, NS-0317 and NS-0318 (B-125-text-panes AC-82): what
    /// Numbers 16.0 has on with a shape selected and while its text is
    /// written, for the items Desk Tables has. PXV-60: Reverse Column Order
    /// needs columns.
    #[test]
    fn b125_the_menus_of_the_text_of_a_shape_turn_on_and_off_as_numbers_does() {
        const TABLES: Profile =
            crate::profile::tests::profile("Tables", crate::ContainerKind::Sheets);
        const OF_TEXT: [&str; 18] = [
            "fonts",
            "bold",
            "italic",
            "underline",
            "strikethrough",
            "font-bigger",
            "font-smaller",
            "tighten-spacing",
            "loosen-spacing",
            "no-spacing",
            "default-baseline",
            "superscript",
            "subscript",
            "raise-baseline",
            "lower-baseline",
            "text-direction",
            "align",
            "increase-indent",
        ];
        const EDIT: [&str; 6] = [
            "undo",
            "cut",
            "copy",
            "paste",
            "paste-match-style",
            "deselect-all",
        ];
        const INSERT: [&str; 5] = [
            "insert-column-break",
            "insert-page-number",
            "insert-page-count",
            "insert-date",
            "insert-highlight",
        ];
        let found = crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.NumbersMenuStateTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            let document = DocumentWindow::new_window(&app, &TABLES);
            document.load_untitled(
                Document::new_spreadsheet("Sheet", "Table"),
                document.untitled(),
            );
            let editor = document.editor().expect("a spreadsheet");
            let off = |names: &[&str]| -> Vec<String> {
                document.apply_rules();
                let off = names.iter();
                let off = off.filter(|name| !document.actions.is_action_enabled(name));
                off.map(|name| (*name).to_owned()).collect()
            };
            editor.insert_shape(crate::editing::NewShape::Rectangle);
            let id = editor.selected_objects()[0];
            let on_sheet = off(&INSERT);
            editor.edit_text_box(id, 0, None);
            editor.replace_selection("Typing", "Words");
            editor.leave_story(None);
            editor.select_objects(vec![id]);
            let shape = [off(&OF_TEXT), off(&["table-auto-align"])];
            editor.edit_text_box(id, 0, None);
            editor.select_all();
            editor.copy();
            let text = [off(&EDIT), off(&INSERT), off(&["duplicate-objects"])];
            let one = off(&["reverse-columns"]);
            editor.set_column_count(2);
            let two = off(&["reverse-columns"]);
            document.window().destroy();
            (shape, on_sheet, text, one, two)
        });
        let Some((shape, on_sheet, text, one, two)) = found else {
            assert!(std::env::var_os("CI").is_none(), "no display in CI");
            return;
        };
        assert_eq!(shape, [vec![], vec!["table-auto-align".to_owned()]]);
        assert_eq!(on_sheet, INSERT);
        let copies = vec!["duplicate-objects".to_owned()];
        assert_eq!(text, [vec![], vec![], copies]);
        assert_eq!((one.len(), two.len()), (1, 0));
    }

    #[test]
    fn w026_a_command_the_document_turns_off_stays_off_in_its_window() {
        // The main menu of a new document showed Set Password and Change
        // Password together: the document turned off the stand-in of the
        // window, and its tab, routed after, turned it on again from the
        // action of the document.
        const PAGES: Profile = crate::profile::tests::profile("Pages", crate::ContainerKind::Pages);
        let found = crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.WindowTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            let document = DocumentWindow::new_window(&app, &PAGES);
            document.new_from_blank();
            let on = |name: &str| {
                let stand_in = document.window().lookup_action(name);
                (
                    document.actions.is_action_enabled(name),
                    stand_in.is_some_and(|a| a.is_enabled()),
                )
            };
            // A profile with no files saves nothing, so takes no password.
            let found = [on("set-password"), on("change-password")];
            document.window().destroy();
            found
        });
        match found {
            Some(found) => assert_eq!(found, [(false, false); 2]),
            None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
        }
    }

    /// B-261, for the surveys of Numbers and Keynote: what their menus have
    /// on with nothing selected (NS-0284 to NS-0292, KS-0270), with cells
    /// (NS-0295, KS-1403) and with a chart (NS-0299 to NS-0301, KS-1404), for
    /// the items Desk has. Paste follows the clipboard alone.
    #[test]
    fn b261_the_menus_of_a_sheet_and_a_slide_turn_on_and_off_as_iwork_does() {
        const TABLES: Profile =
            crate::profile::tests::profile("Tables", crate::ContainerKind::Sheets);
        const SLIDES: Profile =
            crate::profile::tests::profile("Slides", crate::ContainerKind::Slides);
        // On with nothing selected, as the menus File, Edit, Insert and View.
        const ALWAYS: [&str; 18] = [
            "save",
            "save-as",
            "duplicate",
            "rename",
            "move-to",
            "select-all",
            "deselect-all",
            "find",
            "spelling",
            "insert-table",
            "insert-chart",
            "insert-shape",
            "insert-text-box",
            "insert-picture",
            "insert-comment",
            "inspector",
            "ruler",
            "zoom",
        ];
        // Off with nothing selected: a command that would do nothing (PXV-62).
        const OF_SELECTION: [&str; 48] = [
            "cut",
            "copy",
            "delete-objects",
            "duplicate-objects",
            "remove-comments",
            "table-clear-cells",
            "insert-column-break",
            "insert-page-number",
            "insert-page-count",
            "insert-date",
            "insert-highlight",
            "copy-style",
            "paste-style",
            "insert-link",
            "remove-link",
            "phonetic-guide",
            "fonts",
            "colors",
            "bold",
            "italic",
            "underline",
            "strikethrough",
            "font-bigger",
            "font-smaller",
            "tighten-spacing",
            "superscript",
            "align",
            "paragraph-style",
            "character-style",
            "list-style",
            "line-spacing",
            "columns",
            "increase-indent",
            "make-upper-case",
            "bring-forward",
            "bring-to-front",
            "send-backward",
            "send-to-back",
            "align-objects",
            "distribute-objects",
            "flip-horizontal",
            "flip-vertical",
            "lock",
            "unlock",
            "group",
            "ungroup",
            "table-add-row-above",
            "table-delete-column",
        ];
        const OF_CELLS: [&str; 12] = [
            "cut",
            "copy",
            "table-clear-cells",
            "duplicate-objects",
            "select-all",
            "deselect-all",
            "bold",
            "align",
            "fonts",
            "copy-style",
            "table-add-row-above",
            "table-delete-column",
        ];
        const OF_A_CHART: [&str; 11] = [
            "cut",
            "copy",
            "delete-objects",
            "duplicate-objects",
            "select-all",
            "deselect-all",
            "copy-style",
            "send-backward",
            "send-to-back",
            "align-objects",
            "lock",
        ];
        const NOT_OF_A_CHART: [&str; 13] = [
            "insert-equation",
            "insert-page-number",
            "table-clear-cells",
            "table-add-row-above",
            "table-delete-column",
            "bold",
            "align",
            "flip-horizontal",
            "flip-vertical",
            "unlock",
            "group",
            "ungroup",
            "bring-forward",
        ];
        for (profile, id) in [(&TABLES, "Sheet"), (&SLIDES, "Slide")] {
            let found = crate::with_gtk(move || {
                let _ = adw::init();
                let app = adw::Application::builder()
                    .application_id(format!("br.com.brahm.Desk.{id}MenusTest"))
                    .flags(gio::ApplicationFlags::NON_UNIQUE)
                    .build();
                let _ = app.register(gio::Cancellable::NONE);
                let document = DocumentWindow::new_window(&app, profile);
                let start = if profile.presents() {
                    Document::new_presentation()
                } else {
                    Document::new_spreadsheet("Sheet", "Table")
                };
                document.load_untitled(start, document.untitled());
                let editor = document.editor().expect("a document");
                let which = |names: &[&'static str], on: bool| -> Vec<&'static str> {
                    document.apply_rules();
                    let names = names.iter().copied();
                    let is_on = |name: &str| document.actions.is_action_enabled(name);
                    names.filter(|name| is_on(name) == on).collect()
                };
                let mut wrong = vec![
                    ("nothing", which(&ALWAYS, false)),
                    ("nothing", which(&OF_SELECTION, true)),
                    ("nothing", which(&["insert-equation"], false)),
                ];
                editor.insert_table();
                wrong.push(("cells", which(&OF_CELLS, false)));
                wrong.push(("cells", which(&["insert-equation"], true)));
                editor.insert_chart(desk_model::chart::ChartKind::Column);
                wrong.push(("chart", which(&OF_A_CHART, false)));
                wrong.push(("chart", which(&NOT_OF_A_CHART, true)));
                document.window().destroy();
                wrong.retain(|(_, names)| !names.is_empty());
                wrong
            });
            match found {
                Some(wrong) => assert_eq!(wrong, [], "{id}"),
                None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
            }
        }
    }

    // T010, T104 AC-1, T104 AC-8.
    #[test]
    fn t010_t104_the_functions_take_the_place_of_the_inspector() {
        const TABLES: Profile =
            crate::profile::tests::profile("Tables", crate::ContainerKind::Sheets);
        let found = crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.FunctionsTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            let mut out = Vec::new();
            for start in [
                Document::new_spreadsheet("Sheet", "Table"),
                Document::new_page_layout(),
                Document::new_presentation(),
            ] {
                let document = DocumentWindow::new_window(&app, &TABLES);
                document.load_untitled(start, document.untitled());
                let editor = document.editor().expect("a document");
                editor.insert_table();
                let show = || {
                    let child = document.side.visible_child();
                    let functions = child.as_ref() == Some(document.functions.widget());
                    (functions, document.split.shows_sidebar())
                };
                let mut shown = vec![show()];
                // Typing a formula leaves the sidebar hidden.
                editor.edit_cell(Some("="));
                shown.push(show());
                editor.cancel_formula();
                document.apply_rules();
                let browser = "function-browser";
                assert!(document.actions.is_action_enabled(browser));
                document.actions.activate_action(browser, None);
                assert!(editor.formula_open());
                shown.push(show());
                document
                    .functions
                    .follow(desk_model::table::function("SUM"));
                editor.accept_formula();
                shown.push(show());
                out.push(shown);
                document.window().destroy();
            }
            out
        });
        let all = vec![(false, false), (true, false), (true, true), (false, true)];
        match found {
            Some(found) => assert_eq!(found, vec![all; 3]),
            None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
        }
    }

    /// B-261, for NS-1744, NS-1745 and PS-3261: a new document closes with no
    /// question until it changes, and a copy of another always asks.
    #[test]
    fn b261_a_new_document_closes_with_no_question_until_it_changes() {
        const OPENER: crate::Opener = crate::Opener {
            filters: &[],
            open: |_, _| Err(OpenError::Failed(String::new())),
            saves: ("", "ods"),
            save: |_, _, _| Err(String::new()),
            objects: None,
            word: None,
            epub: None,
            merge_tables: None,
            template: None,
        };
        const TABLES: Profile = Profile {
            files: Some(&OPENER),
            ..crate::profile::tests::profile("Tables", crate::ContainerKind::Sheets)
        };
        let found = crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.CloseNewTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            let document = DocumentWindow::new_window(&app, &TABLES);
            let sheets = || Document::new_spreadsheet("Sheet", "Table");
            document.load_untitled(sheets(), document.untitled());
            let closed = Rc::new(Cell::new(false));
            let done = closed.clone();
            document.ask_to_close(Box::new(move |closes| done.set(closes)));
            let mut found = vec![closed.get(), document.needs_saving()];
            document.load_untitled(sheets(), document.untitled());
            let editor = document.editor().expect("a spreadsheet");
            editor.insert_table();
            found.push(document.needs_saving());
            editor.undo();
            found.push(document.needs_saving());
            // What is typed as a formula is in the document that is saved or
            // closed (T103-formula-editor AC-18).
            let table = editor.document().objects().iter().next().map(|o| o.id);
            editor.select_cell(table.expect("the table of the sheet"), (1, 1));
            editor.edit_cell(Some("=1+2"));
            found.extend([editor.formula_open(), document.needs_saving()]);
            document.confirm_typing();
            found.extend([editor.formula_open(), document.needs_saving()]);
            document.load_copy(sheets(), "Copy".to_owned());
            found.push(document.needs_saving());
            document.window().destroy();
            found
        });
        match found {
            Some(found) => assert_eq!(
                found,
                [true, false, true, false, true, false, false, true, true]
            ),
            None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
        }
    }

    /// B-261, the survey of Pages (PS-1067, PS-2111, PS-2116, PS-2122): the
    /// menu of the text starts with the guesses for a misspelled word, or says that
    /// there is none, and with the format of a field.
    #[test]
    fn b261_the_menu_of_the_text_offers_guesses_and_the_format_of_a_field() {
        const PAGES: Profile = crate::profile::tests::profile("Pages", crate::ContainerKind::Pages);
        let labels = |menu: &gio::Menu| -> Vec<String> {
            crate::menu_keys::levels(menu.upcast_ref(), "")[0]
                .iter()
                .map(|label| label.replace('_', ""))
                .collect()
        };
        let menu = context_menu(&PAGES, &gio::Menu::new(), false);
        let mistake = |word: &str| crate::spelling::Mistake {
            range: 0..word.len(),
            kind: MistakeKind::Spelling {
                language: "en-US".into(),
            },
        };
        fill_guesses(&menu.guesses, Some((mistake("recieve"), "recieve".into())));
        let shown = labels(&menu.menu);
        if desk_lang::speller("en-US").is_some() {
            assert_eq!(shown[0], "receive");
        }
        let at = |label: &str| shown.iter().position(|l| l == label).unwrap();
        assert!(at("Ignore Spelling") < at("Learn Spelling"));
        assert!(at("Learn Spelling") < at("Cut"));
        let word = "qqqqqqqqqqqqqqqqqqqqqqqq";
        fill_guesses(&menu.guesses, Some((mistake(word), word.into())));
        assert_eq!(
            labels(&menu.menu)[..3],
            ["No Guesses Found", "Ignore Spelling", "Learn Spelling"]
        );
        fill_guesses(&menu.guesses, None);
        assert_eq!(labels(&menu.menu)[0], "Cut");
        // The number of the page keeps Cut, Copy and Paste after its format.
        let number = Field::PageNumber {
            format: desk_model::NumberFormat::Decimal,
        };
        field_items(&menu.field, &number, &Default::default(), &|_, _| ());
        let shown = labels(&menu.menu);
        let cut = shown.iter().position(|l| l == "Cut").unwrap();
        assert!(cut > 0, "{shown:?}");
        assert_eq!(shown[cut..cut + 3], ["Cut", "Copy", "Paste"]);
        // In a table of contents the commands of shapes are off (PS-2111).
        let text = commands::State {
            in_text: true,
            text: true,
            ..Default::default()
        };
        let rules = PAGES.rules();
        for action in ["make-editable", "break-apart", "save-to-my-shapes"] {
            assert!(!rules[action].holds(&text), "{action}");
        }
    }

    /// B-261, the survey of Pages (PS-1213, PS-1708, PS-1926, PS-2059,
    /// PS-2071, PS-2570, PS-3139): what the menus of objects and pages hold,
    /// and when.
    #[test]
    fn b261_the_menus_of_the_objects_and_the_pages_of_pages() {
        const PAGES: Profile = crate::profile::tests::profile("Pages", crate::ContainerKind::Pages);
        let labels = |menu: &gio::Menu| -> Vec<String> {
            crate::menu_keys::levels(menu.upcast_ref(), "")
                .concat()
                .iter()
                .map(|label| label.replace('_', ""))
                .collect()
        };
        let mut masks = labels(&objects::mask_menu());
        masks.sort();
        assert_eq!(
            masks,
            [
                "Arrow",
                "Callout",
                "Diamond",
                "Double Arrow",
                "Oval",
                "Polygon",
                "Quote Bubble",
                "Rectangle",
                "Right Triangle",
                "Rounded Rectangle",
                "Star",
                "Triangle"
            ]
        );
        let shapes = commands::State {
            objects: 2,
            shapes: 2,
            ..Default::default()
        };
        let menu = actions_of(objects_menu(&PAGES, &shapes, None).upcast_ref());
        let rules = PAGES.rules();
        for (action, on) in [
            ("make-editable", true),
            ("break-apart", false),
            ("save-to-my-shapes", true),
        ] {
            assert!(menu.contains(&format!("win.{action}")), "{action}");
            assert_eq!(rules[action].holds(&shapes), on, "{action}");
        }
        // Colors come back once some were taken out.
        let image = |cleared| commands::State {
            objects: 1,
            images: 1,
            cleared,
            ..Default::default()
        };
        assert!(!rules["restore-colors"].holds(&image(0)));
        assert!(rules["restore-colors"].holds(&image(1)));
        // Use Selection for Replace needs text selected.
        assert!(!rules["use-selection-for-replace"].holds(&commands::State::default()));
        // Bookmark Suggestions is on whatever is selected.
        assert!(!rules.contains_key("inspector-tab"));
        let pages = labels(&crate::thumbnails::thumbnails_menu(false));
        for item in ["Cut", "Copy", "Delete", "Duplicate", "Select All"] {
            assert!(pages.iter().any(|label| label == item), "{item}: {pages:?}");
        }
    }

    #[test]
    fn b361_a_window_with_more_buttons_has_a_larger_least_width() {
        let found = crate::with_gtk(|| {
            let settings = gtk::Settings::default().unwrap();
            let before = settings.gtk_decoration_layout();
            let widths = ["appmenu:close", ":minimize,maximize,close"].map(|layout| {
                settings.set_gtk_decoration_layout(Some(layout));
                super::least_width()
            });
            settings.set_gtk_decoration_layout(before.as_deref());
            widths
        });
        if let Some(found) = found {
            assert_eq!(found, [360, 416]);
        }
    }
}
