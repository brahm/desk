// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The header bar of window M+ (INT-11, INT-14, GNM-10): at the start,
//! the Sidebar button, the Add button of the profile, the Insert menu and
//! the buttons of the objects; at the end, Open Documents, the tools of
//! the profile, Find, the Inspector and the main menu, which holds View
//! (B-165, AC-5).

use crate::commands;
use adw::prelude::*;
use gtk::gio;
use gtk::glib;

use crate::app_area::Menu;
use crate::formatting;
use crate::i18n::{tr, trc};
use crate::{ContainerKind, Profile};

/// The parts of the header bar that the window changes later.
pub(super) struct Header {
    pub header: adw::HeaderBar,
    pub title: adw::WindowTitle,
    /// What shows only with a document: the start and the end buttons.
    pub document_buttons: [gtk::Widget; 2],
    /// The Add button of the profile, before Insert, which a window
    /// narrower than 400 px moves into Insert (D-070).
    pub add: Option<gtk::Widget>,
    /// Add Page of a document of pages, as in the toolbar of Pages 15.4
    /// (GNM-12): a button that adds a blank page to a word processing
    /// document, and a menu with the page templates in a page layout
    /// document. Its pages are named `words` and `layout`.
    pub add_page: Option<gtk::Stack>,
    /// Insert, whose menu takes the objects in a narrow window.
    pub insert_button: gtk::MenuButton,
    /// Open Documents, which a narrow window leaves out.
    pub overview_button: gtk::Button,
    /// The buttons of the objects, which a narrow window leaves out.
    pub objects: gtk::Box,
    /// Media, whose popover holds the Media Browser (INT-14).
    pub media_button: gtk::MenuButton,
    /// Table, whose popover shows the table styles (PXV-14).
    pub table_button: gtk::MenuButton,
    /// Chart, whose popover shows the chart styles (W080).
    pub chart_button: gtk::MenuButton,
    /// Shape, whose popover is the shape library (W113).
    pub shape_button: gtk::MenuButton,
    /// Find, in step with the find bar.
    pub find_toggle: gtk::ToggleButton,
    /// The main menu, whose View submenu holds Go to Page.
    pub menu_button: gtk::MenuButton,
}

impl Header {
    /// The header bar of `profile`, with what the area of the app adds to
    /// the menus (B-165 AC-10).
    pub fn new(
        profile: &Profile,
        navigation: &gio::Menu,
        area: &dyn Fn(Menu) -> Option<gio::MenuModel>,
    ) -> Self {
        let opens = profile.files.map(|o| o.filters);
        let title = adw::WindowTitle::new(profile.info.name, "");
        let slides = profile.presents();
        let (view, insert) = menus(profile, navigation, false, false, area);
        let header = adw::HeaderBar::builder().title_widget(&title).build();

        // The Sidebar button shows the navigation sidebar (F9). In window
        // M+ it has no menu: View is a submenu of the main menu.
        let sidebar_button = gtk::ToggleButton::builder()
            .icon_name("sidebar-show-symbolic")
            .action_name("win.sidebar")
            .tooltip_text(tr("Sidebar"))
            .build();
        formatting::labelled(&sidebar_button, &tr("Sidebar"));
        // Add Page for pages, Add Slide for slides (D-066). Sheets get
        // theirs in the bar of sheets.
        let add_page = (profile.container == ContainerKind::Pages).then(add_page_button);
        let add: Option<gtk::Widget> = match profile.container {
            ContainerKind::Pages => add_page.clone().map(Cast::upcast),
            ContainerKind::Slides => Some(super::slides::add_slide_button().upcast()),
            ContainerKind::Sheets => None,
        };
        let insert_label = adw::ButtonContent::builder()
            .icon_name("desk-insert-symbolic")
            .label(tr("_Insert"))
            .use_underline(true)
            .build();
        let insert_button = gtk::MenuButton::builder()
            .child(&insert_label)
            .menu_model(&insert)
            .tooltip_text(tr("Insert"))
            .build();
        // Its name stays when a narrow window leaves the label out.
        formatting::labelled(&insert_button, &tr("Insert"));
        let objects = gtk::Box::builder().spacing(6).build();
        let media_button = menu_button("desk-media-symbolic", &tr("Media"));
        let table_button = menu_button("desk-table-symbolic", &tr("Table"));
        let chart_button = menu_button("desk-chart-symbolic", &tr("Chart"));
        // Its popover is the shape library (W113).
        let shape_button = menu_button("desk-shape-symbolic", &tr("Shape"));
        // The quick formulas have a button in a window of sheets alone (NS-0582).
        if profile.container == ContainerKind::Sheets {
            let formula = menu_button("desk-function-symbolic", &tr("Insert Formula"));
            formula.set_menu_model(Some(&formula_menu()));
            objects.append(&formula);
        }
        objects.append(&table_button);
        objects.append(&chart_button);
        objects.append(&object_button(
            "desk-textbox-symbolic",
            &tr("Text Box"),
            "win.insert-text-box",
        ));
        objects.append(&shape_button);
        objects.append(&media_button);
        objects.append(&object_button(
            "desk-comment-symbolic",
            &tr("Comment"),
            "win.insert-comment",
        ));
        let start = gtk::Box::builder().spacing(6).visible(false).build();
        start.append(&sidebar_button);
        if let Some(add) = &add {
            start.append(add);
        }
        start.append(&insert_button);
        start.append(&objects);
        header.pack_start(&start);

        let main = with_section(main_menu(profile, opens, &view), area(Menu::Main));
        let menu_button = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .menu_model(&main)
            .primary(true)
            .tooltip_text(tr("Main Menu"))
            .build();
        // Open Recent is made again each time the main menu opens, with
        // the documents opened since.
        if let (Some(filters), Some(recent)) = (opens, recent_in(&main)) {
            menu_button.connect_notify_local(Some("active"), move |button, _| {
                if button.is_active() {
                    fill_recent(&recent, filters);
                }
            });
        }
        formatting::labelled(&menu_button, &tr("Main Menu"));
        header.pack_end(&menu_button);
        let inspector_toggle = gtk::ToggleButton::builder()
            .icon_name("sidebar-show-right-symbolic")
            .action_name("win.inspector")
            .tooltip_text(tr("Inspector"))
            .build();
        formatting::labelled(&inspector_toggle, &tr("Inspector"));
        let find_toggle = gtk::ToggleButton::builder()
            .icon_name("edit-find-symbolic")
            .tooltip_text(tr("Find"))
            .build();
        formatting::labelled(&find_toggle, &tr("Find"));
        // Open Documents shows the open documents as a grid
        // (AdwTabOverview), to switch between them.
        let overview_button = gtk::Button::builder()
            .icon_name("view-grid-symbolic")
            .action_name("win.tab-overview")
            .tooltip_text(tr("Open Documents"))
            .build();
        formatting::labelled(&overview_button, &tr("Open Documents"));
        let end = gtk::Box::builder().spacing(6).visible(false).build();
        end.append(&overview_button);
        if slides {
            // Play, before Find (KINT-05, KINT-12).
            end.append(&super::slides::play_button());
        }
        end.append(&find_toggle);
        end.append(&inspector_toggle);
        header.pack_end(&end);

        Self {
            header,
            title,
            document_buttons: [start.upcast(), end.upcast()],
            add,
            add_page,
            insert_button,
            overview_button,
            objects,
            media_button,
            table_button,
            chart_button,
            shape_button,
            find_toggle,
            menu_button,
        }
    }
}

/// `menu`, with what an area adds at its end (B-165 AC-10): each of its
/// sections is one of `menu`, as GTK draws no line between the sections of
/// a section.
pub(super) fn with_section(menu: gio::Menu, section: Option<gio::MenuModel>) -> gio::Menu {
    if let Some(section) = section {
        for i in 0..section.n_items() {
            menu.append_item(&gio::MenuItem::from_model(&section, i));
        }
    }
    menu
}

/// The View and the Insert menus of a window of `profile`, with what its
/// area adds (B-165 AC-10). With `objects`, Insert holds the objects, as a
/// window narrower than 720 px shows them; with `tiny`, the Add button
/// too. A sheet holds no text, so a container of sheets gets none of the
/// entries of text: its area brings what a sheet has.
pub(super) fn menus(
    profile: &Profile,
    navigation: &gio::Menu,
    objects: bool,
    tiny: bool,
    area: &dyn Fn(Menu) -> Option<gio::MenuModel>,
) -> (gio::Menu, gio::Menu) {
    let (view, insert) = match profile.container {
        ContainerKind::Pages => (view_menu(navigation), insert_menu(objects, tiny)),
        ContainerKind::Slides => (
            super::slides::view_menu(navigation),
            super::slides::insert_menu(objects, tiny),
        ),
        ContainerKind::Sheets => {
            let view = with_section(gio::Menu::new(), area(Menu::View));
            let window = gio::Menu::new();
            window.append_item(&commands::item("win.fullscreen"));
            window.append_submenu(
                Some(&commands::label("win.zoom")),
                &crate::document_controls::zoom_menu(ContainerKind::Sheets),
            );
            view.append_section(None, &window);
            let insert = gio::Menu::new();
            if objects {
                insert.append_section(None, &object_items());
            }
            return (view, with_section(insert, area(Menu::Insert)));
        }
    };
    (
        with_section(view, area(Menu::View)),
        with_section(insert, area(Menu::Insert)),
    )
}

/// The objects of a slide and of a sheet, as the narrow window of both has
/// them in Insert, in the place of the buttons.
pub(super) fn object_items() -> gio::Menu {
    let items = gio::Menu::new();
    items.append_item(&commands::item("win.insert-table"));
    items.append_item(&commands::item("win.insert-chart"));
    items.append_item(&commands::item("win.insert-text-box"));
    items.append_submenu(Some(&commands::label("win.insert-shape")), &shape_menu());
    items.append_item(&commands::item("win.insert-picture"));
    items.append_item(&commands::item("win.insert-comment"));
    items
}

/// Add Page (GNM-12): a button for a word processing document, where
/// Pages 15.4 adds a blank page at once, and a menu for a page layout
/// document, where it also offers the page templates (W095). Section
/// Break and Captured Pages are in Insert ▸ Break, as Pages has them in
/// its Insert menu.
fn add_page_button() -> gtk::Stack {
    let label = tr("Add Page");
    let words = gtk::Button::builder()
        .icon_name("document-new-symbolic")
        .action_name("win.add-page")
        .tooltip_text(&label)
        .build();
    formatting::labelled(&words, &label);
    let layout = gtk::MenuButton::builder()
        .icon_name("document-new-symbolic")
        .menu_model(&add_page_menu(false))
        .tooltip_text(&label)
        .build();
    formatting::labelled(&layout, &label);
    let stack = gtk::Stack::builder().hhomogeneous(false).build();
    stack.add_named(&words, Some("words"));
    stack.add_named(&layout, Some("layout"));
    stack
}

/// The menu of Add Page in a page layout document: a blank page, and the
/// page templates (W095). With `hidden`, a template command that does not
/// apply is left out, as Insert holds the menu in any document.
pub(super) fn add_page_menu(hidden: bool) -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append_item(&commands::item("win.add-page"));
    let templates = gio::Menu::new();
    for item in [
        commands::item("win.page-templates"),
        commands::item("win.reapply-page-template"),
        // Its access key in the View menu is taken here by Reapply in
        // some languages.
        commands::item_as("win.edit-page-templates", &tr("_Edit Page Templates")),
    ] {
        if hidden {
            item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
        }
        templates.append_item(&item);
    }
    menu.append_section(None, &templates);
    menu
}

/// A button of an object whose popover the window fills.
fn menu_button(icon: &str, label: &str) -> gtk::MenuButton {
    let button = gtk::MenuButton::builder()
        .icon_name(icon)
        .tooltip_text(label)
        .build();
    formatting::labelled(&button, label);
    button
}

/// A button that inserts an object, by the detailed name of its action.
fn object_button(icon: &str, label: &str, action: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(label)
        .build();
    button.set_detailed_action_name(action);
    formatting::labelled(&button, label);
    button
}

/// The main menu: what belongs to the file and to the app (GNM-10), and
/// `view`, the View menu, as a submenu. What the menu bar of iWork had and
/// is not here, the command search finds. Save is not in it: a document
/// saves itself, and its versions are browsed from here (D-001, DOC-11);
/// Ctrl+S keeps a version. `opens` holds the kinds of document the app
/// opens, when it opens documents.
pub(super) fn main_menu(profile: &Profile, opens: Option<Filters>, view: &gio::Menu) -> gio::Menu {
    let menu = gio::Menu::new();
    let file = gio::Menu::new();
    if let Some(filters) = opens {
        file.append_item(&commands::item("app.new-document"));
        file.append_item(&commands::item("app.open"));
        file.append_submenu(Some(&tr("Open _Recent")), &recent_menu(filters));
    } else {
        file.append_item(&commands::item("app.new-window"));
    }
    menu.append_section(None, &file);
    if opens.is_some() {
        let save = gio::Menu::new();
        save.append_item(&commands::item("win.save-as"));
        let template = commands::item("win.save-as-template");
        template.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
        save.append_item(&template);
        save.append_item(&commands::item("win.versions"));
        let export = gio::Menu::new();
        for action in profile.exports {
            export.append_item(&profile.item(action));
        }
        save.append_submenu(Some(&tr("_Export To")), &export);
        save.append_item(&commands::item("win.print"));
        // Set Password or Change Password, whichever the document takes
        // (W026), and Lock (W027).
        for action in ["win.set-password", "win.change-password"] {
            let item = commands::item(action);
            item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
            save.append_item(&item);
        }
        save.append_item(&commands::item("win.lock-document"));
        save.append_item(&commands::item("win.language-region"));
        // Convert to Page Layout or to Word Processing, whichever the
        // document is not (W017).
        for action in [
            "win.convert-to-page-layout",
            "win.convert-to-word-processing",
        ] {
            let item = commands::item(action);
            item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
            save.append_item(&item);
        }
        save.append_item(&commands::item("win.reduce-file-size"));
        menu.append_section(None, &save);
    }
    let shown = gio::Menu::new();
    shown.append_submenu(Some(&tr("_View")), view);
    menu.append_section(None, &shown);
    let search = gio::Menu::new();
    // Find, while the header bar has no room for it (D-070).
    let find = commands::item("win.find-in-menu");
    find.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
    search.append_item(&find);
    search.append_item(&commands::item("win.command-search"));
    menu.append_section(None, &search);
    let help = gio::Menu::new();
    help.append_item(&commands::item("app.preferences"));
    help.append_item(&commands::item("win.shortcuts"));
    // The guide, in Yelp, as GNOME apps have it (INT-23, D-016).
    if profile.guide {
        help.append_item(&commands::item("app.help"));
    }
    help.append(
        Some(&commands::label("app.about").replace("{app}", profile.info.name)),
        Some("app.about"),
    );
    menu.append_section(None, &help);
    menu
}

/// The commands that left the main menu, which the command search still
/// finds by name: they have shortcuts, or belonged to the File menu of
/// iWork.
pub(super) fn more_commands(opens: bool) -> gio::Menu {
    let menu = gio::Menu::new();
    if opens {
        menu.append_item(&commands::item("app.new-window"));
        menu.append_item(&commands::item("win.save"));
        menu.append_item(&commands::item("win.save-copy"));
        menu.append_item(&commands::item("win.duplicate"));
        menu.append_item(&commands::item("win.rename"));
        menu.append_item(&commands::item("win.move-to"));
        menu.append_item(&commands::item("win.revert"));
        menu.append_item(&commands::item("win.properties"));
        menu.append_item(&commands::item("win.import-styles"));
    }
    menu.append_item(&commands::item("win.close"));
    menu.append_item(&commands::item("window.close"));
    menu.append_item(&commands::item("app.close-all"));
    menu.append_item(&commands::item("win.move-tab"));
    menu.append_item(&commands::item("win.merge-windows"));
    menu
}

/// The context menu of a tab.
pub(crate) fn tab_menu() -> gio::Menu {
    let windows = gio::Menu::new();
    windows.append_item(&commands::item("win.move-tab"));
    windows.append_item(&commands::item("win.merge-windows"));
    let close = gio::Menu::new();
    close.append_item(&commands::item("win.close"));
    let menu = gio::Menu::new();
    menu.append_section(None, &windows);
    menu.append_section(None, &close);
    menu
}

/// The kinds of document an app opens: a name, and the extensions of the
/// file names.
pub(crate) type Filters = &'static [(&'static str, &'static [&'static str])];

/// The documents opened last, newest first, for Open Recent. The menu is
/// made again each time the main menu opens.
pub(super) fn recent_menu(filters: Filters) -> gio::Menu {
    let menu = gio::Menu::new();
    // The checks of the menus build them without GTK, which the recent
    // documents need.
    if gtk::is_initialized_main_thread() {
        fill_recent(&menu, filters);
    }
    menu
}

/// The Open Recent submenu of a main menu, in its first section.
fn recent_in(main: &gio::Menu) -> Option<gio::Menu> {
    let file = main.item_link(0, "section")?;
    (0..file.n_items())
        .find_map(|i| file.item_link(i, "submenu"))
        .and_then(|recent| recent.downcast().ok())
}

/// The local documents of the kinds in `filters` among the recent files of
/// the desktop, in any order.
fn recent_documents(filters: Filters) -> impl Iterator<Item = gtk::RecentInfo> {
    gtk::RecentManager::default()
        .items()
        .into_iter()
        .filter(move |item| {
            // The file is looked for last, for the few items left: GTK
            // finds only local files.
            !item.mime_type().starts_with("text/") && opened(&item.uri(), filters) && item.exists()
        })
}

/// The action of Clear List, which is off while no recent document is of
/// the kinds in `filters`.
pub(crate) fn clear_recent_action(filters: Filters) -> gio::SimpleAction {
    let action = gio::SimpleAction::new("clear-recent", None);
    action.connect_activate(move |_, _| clear_recent(filters));
    let refresh = glib::clone!(
        #[weak]
        action,
        move || action.set_enabled(recent_documents(filters).next().is_some())
    );
    refresh();
    gtk::RecentManager::default().connect_changed(move |_| refresh());
    action
}

/// Clear List of Open Recent: the documents it lists, and the older ones
/// it has no room for, leave the recent files of the desktop (D-105).
fn clear_recent(filters: Filters) {
    let manager = gtk::RecentManager::default();
    for item in recent_documents(filters) {
        if let Err(error) = manager.remove_item(&item.uri()) {
            glib::g_warning!("desk", "{} stays in the recent files: {error}", item.uri());
        }
    }
}

/// The number of documents that Open Recent lists.
const RECENT: usize = 10;

/// Puts in `menu` the recent documents of the kinds the app opens, and
/// Clear List after them: Word documents and Pages templates too in Desk
/// Writer, by the extensions of its Open dialog. Only local files are
/// listed, as only they open, and no text file, as a name such as
/// `deploy.env.template` is not a Pages template.
pub(super) fn fill_recent(menu: &gio::Menu, filters: Filters) {
    menu.remove_all();
    let mut items: Vec<_> = recent_documents(filters).collect();
    items.sort_by_key(|item| std::cmp::Reverse(item.modified().to_unix()));
    let documents = gio::Menu::new();
    for item in items.into_iter().take(RECENT) {
        // Underscores would be mnemonics.
        let entry = gio::MenuItem::new(Some(&item.display_name().replace('_', "__")), None);
        entry.set_action_and_target_value(
            Some("app.open-recent"),
            Some(&item.uri().as_str().to_variant()),
        );
        documents.append_item(&entry);
    }
    menu.append_section(None, &documents);
    let clear = gio::Menu::new();
    clear.append_item(&commands::item("app.clear-recent"));
    menu.append_section(None, &clear);
}

/// Whether a document is of a kind the app opens, by the extension of its
/// name, in any case.
fn opened(uri: &str, filters: Filters) -> bool {
    let uri = uri.trim_end_matches('/');
    let name = uri.rsplit('/').next().unwrap_or(uri);
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        filters
            .iter()
            .flat_map(|(_, extensions)| extensions.iter())
            .any(|wanted| extension.eq_ignore_ascii_case(wanted))
    })
}

/// The views of the markup of tracked changes (REV-04).
pub(crate) fn markup_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    for markup in desk_model::Markup::ALL {
        let label = match markup {
            desk_model::Markup::Markup => tr("_Markup"),
            desk_model::Markup::WithoutDeletions => tr("Markup _Without Deletions"),
            desk_model::Markup::Final => tr("_Final"),
        };
        menu.append(
            Some(&label),
            Some(&format!("win.markup('{}')", markup.key())),
        );
    }
    menu
}

/// Adds Author Color to the View menu, as View > Comments of iWork has it
/// (W150, T175, S159).
pub fn append_author_colors(menu: &gio::Menu) {
    let colors = gio::Menu::new();
    for color in desk_model::AuthorColor::ALL {
        colors.append(
            Some(&author_color_name(color)),
            Some(&format!("win.author-color('{}')", color.key())),
        );
    }
    menu.append_submenu(Some(&commands::label("win.author-color")), &colors);
}

/// The View menu, a submenu of the main menu (GNM-10): the pages of the
/// sidebar, what the window shows, the zoom, and `navigation`, Go to Page
/// and the places to go to (INT-19).
pub(super) fn view_menu(navigation: &gio::Menu) -> gio::Menu {
    let panes = gio::Menu::new();
    panes.append_item(&commands::item("win.thumbnails"));
    panes.append_item(&commands::item("win.contents"));
    panes.append_item(&commands::item("win.styles-drawer"));
    panes.append_item(&commands::item("win.comments"));
    panes.append_item(&commands::item("win.search"));
    panes.append_item(&commands::item("win.spelling"));
    let document = gio::Menu::new();
    document.append_item(&commands::item("win.ruler"));
    document.append_submenu(Some(&tr("Gui_des")), &guides_menu(ContainerKind::Pages));
    document.append_item(&commands::item("win.show-layout"));
    document.append_item(&commands::item("win.invisibles"));
    // Edit Page Templates of a page layout document (B-078).
    document.append_item(&commands::item("win.edit-page-templates"));
    // Show Warnings, as the View menu of Pages 15.4 has it (W009).
    document.append_item(&commands::item("win.warnings"));
    append_author_colors(&document);
    // How tracked changes show, as the review toolbar of Pages 15.4
    // (REV-04).
    document.append_submenu(Some(&commands::label("win.markup")), &markup_menu());
    let window = gio::Menu::new();
    window.append_item(&commands::item("win.outline"));
    // Screen View, and the size of its text (PXV-01).
    window.append_item(&commands::item("win.screen-view"));
    let text_size = gio::Menu::new();
    text_size.append_item(&commands::item("win.text-size('auto')"));
    text_size.append_item(&commands::item("win.text-size('bigger')"));
    text_size.append_item(&commands::item("win.text-size('smaller')"));
    window.append_submenu(Some(&tr("Te_xt Size")), &text_size);
    window.append_item(&commands::item("win.fullscreen"));
    window.append_submenu(
        Some(&commands::label("win.zoom")),
        &crate::document_controls::zoom_menu(ContainerKind::Pages),
    );
    let menu = gio::Menu::new();
    menu.append_section(Some(&tr("Sidebar")), &panes);
    menu.append_section(None, &document);
    menu.append_section(None, &window);
    menu.append_section(None, navigation);
    menu
}

/// The Guides menu of View (OBJ-28): what shows, the guides of a slide
/// for another in a presentation, as in Keynote 16.0 (KXVI-11), and Clear
/// All Guides.
pub fn guides_menu(container: ContainerKind) -> gio::Menu {
    let shown = gio::Menu::new();
    shown.append_item(&commands::item("win.show-guides"));
    if container == ContainerKind::Pages {
        shown.append_item(&commands::item("win.show-template-guides"));
    }
    let menu = gio::Menu::new();
    menu.append_section(None, &shown);
    if container == ContainerKind::Slides {
        let copies = gio::Menu::new();
        copies.append_item(&commands::item("win.copy-guides"));
        copies.append_item(&commands::item("win.paste-guides"));
        menu.append_section(None, &copies);
    }
    let clear = gio::Menu::new();
    clear.append_item(&commands::item("win.clear-guides"));
    menu.append_section(None, &clear);
    menu
}

/// The name of an author colour, as the menu shows it (W150).
pub(crate) fn author_color_name(color: desk_model::AuthorColor) -> String {
    use desk_model::AuthorColor::*;
    match color {
        Yellow => tr("Yellow"),
        Green => tr("Green"),
        Blue => tr("Blue"),
        Pink => tr("Pink"),
        Purple => tr("Purple"),
        Teal => tr("Teal"),
        Orange => tr("Orange"),
        Red => tr("Red"),
        Brown => tr("Brown"),
        GrayBlue => tr("Gray Blue"),
    }
}

/// The Insert menu (GNM-10): what the Insert menu of Pages had besides the
/// objects, which have buttons of their own: breaks, fields, notes,
/// tables of contents, links and bookmarks (EST-04, EST-08, EST-09,
/// EST-13, EST-15, EST-16, EST-22, EST-25, EST-26, EST-27) and comments
/// (W149); with `objects`, the objects too, as a window narrower than
/// 720 px shows them; with `add`, Add Page and its menu first, as a
/// window narrower than 400 px has no Add Page button (D-070).
pub(super) fn insert_menu(objects: bool, add: bool) -> gio::Menu {
    let menu = gio::Menu::new();
    if add {
        // One row, as the button it stands for, with the menu of the
        // button under it.
        let first = gio::Menu::new();
        first.append_submenu(Some(&tr("Add Page")), &add_page_menu(true));
        menu.append_section(None, &first);
    }
    if objects {
        let items = gio::Menu::new();
        items.append_item(&commands::item("win.insert-table"));
        items.append_submenu(
            Some(&commands::label("win.insert-chart-kind")),
            &super::tables::chart_menu(),
        );
        items.append_item(&commands::item("win.insert-text-box"));
        items.append_submenu(Some(&commands::label("win.insert-shape")), &shape_menu());
        items.append_item(&commands::item("win.insert-picture"));
        items.append_item(&commands::item("win.insert-model"));
        // Insert > Record Audio of Pages 15.4 (W118).
        items.append_item(&commands::item("win.record-audio"));
        items.append_item(&commands::item("win.insert-image-gallery"));
        items.append_item(&commands::item("win.insert-drawing"));
        menu.append_section(None, &items);
    }
    let breaks = gio::Menu::new();
    breaks.append_item(&commands::item("win.insert-page-break"));
    breaks.append_item(&commands::item("win.insert-column-break"));
    breaks.append_item(&commands::item("win.insert-layout-break"));
    breaks.append_item(&commands::item("win.insert-section-break"));
    breaks.append_item(&commands::item("win.captured-pages"));
    let fields = gio::Menu::new();
    fields.append_item(&commands::item("win.insert-auto-page-numbers"));
    fields.append_item(&commands::item("win.insert-page-number"));
    fields.append_item(&commands::item("win.insert-page-count"));
    fields.append_item(&commands::item("win.insert-date"));
    fields.append_item(&commands::item("win.insert-file-name"));
    // Insert ▸ Mail Merge Field of Pages 15.4 (MAL-07).
    fields.append_submenu(
        Some(&commands::label("win.insert-merge-field")),
        &crate::mail_merge::insert_menu(),
    );
    let inserts = gio::Menu::new();
    inserts.append_submenu(Some(&tr("_Break")), &breaks);
    inserts.append_submenu(Some(&tr("_Field")), &fields);
    menu.append_section(None, &inserts);
    let notes = gio::Menu::new();
    notes.append_item(&commands::item("win.insert-note"));
    notes.append_item(&commands::item("win.next-note"));
    notes.append_item(&commands::item("win.previous-note"));
    menu.append_section(None, &notes);
    let comments = gio::Menu::new();
    comments.append_item(&commands::item("win.insert-comment"));
    comments.append_item(&commands::item("win.insert-highlight"));
    comments.append_item(&commands::item("win.next-comment"));
    comments.append_item(&commands::item("win.previous-comment"));
    menu.append_section(None, &comments);
    let structure = gio::Menu::new();
    // What the table lists, as in Pages 15.4 (W100).
    let tocs = gio::Menu::new();
    for (scope, name) in [
        ("document", tr("_Document")),
        ("section", tr("_Section")),
        ("next", tr("To _Next Occurrence")),
    ] {
        tocs.append(Some(&name), Some(&format!("win.insert-toc-in::{scope}")));
    }
    structure.append_submenu(Some(&commands::label("win.insert-toc-in")), &tocs);
    structure.append_item(&commands::item("win.update-toc"));
    structure.append_item(&commands::item("win.insert-bookmark"));
    // Edit > Manage Bookmark Suggestions of Pages 15.4, in the Bookmarks
    // tab of the Document pane (W101).
    structure.append_item(&commands::item("win.inspector-tab::bookmarks"));
    structure.append_item(&commands::item("win.insert-link"));
    menu.append_section(None, &structure);
    let other = gio::Menu::new();
    other.append_submenu(Some(&trc("insert menu", "_Formula")), &formula_menu());
    other.append_item(&commands::item("win.special-characters"));
    other.append_item(&commands::item("win.add-linked-text-box"));
    other.append_item(&commands::item_as("win.insert-picture", &tr("C_hoose…")));
    // A 3D model from a file (W116).
    other.append_item(&commands::item("win.insert-model"));
    other.append_item(&commands::item("win.record-audio"));
    // Insert > Image Gallery of Pages 15.4 (W111).
    other.append_item(&commands::item("win.insert-image-gallery"));
    other.append_item(&commands::item("win.insert-equation"));
    // Insert > Drawing of Pages 15.4 (W117).
    other.append_item(&commands::item("win.insert-drawing"));
    menu.append_section(None, &other);
    menu
}

/// The quick formulas, and the editor of a new one (T105, NS-0746, PS-0166).
pub fn formula_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let quick = gio::Menu::new();
    for function in desk_model::table::QUICK_FUNCTIONS {
        quick.append_item(&commands::item(&format!("win.quick-formula('{function}')")));
    }
    menu.append_section(None, &quick);
    let new = gio::Menu::new();
    new.append_item(&commands::item("win.new-formula"));
    menu.append_section(None, &new);
    menu
}

/// The menu of the Shape button: the shapes, the pen and the connection
/// lines (OBJ-08).
pub(super) fn shape_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let shapes = gio::Menu::new();
    for (label, value) in super::objects::shape_names()
        .into_iter()
        .chain([(tr("_Line"), "line")])
    {
        shapes.append(Some(&label), Some(&format!("win.insert-shape('{value}')")));
    }
    menu.append_section(None, &shapes);
    let drawn = gio::Menu::new();
    drawn.append_item(&commands::item("win.draw-with-pen"));
    drawn.append_item(&commands::item("win.insert-drawing"));
    menu.append_section(None, &drawn);
    menu.append_section(None, &connection_items());
    menu
}

/// The three kinds of connection lines (OBJ-31).
fn connection_items() -> gio::Menu {
    let menu = gio::Menu::new();
    for action in [
        "win.insert-connection",
        "win.insert-curved-connection",
        "win.insert-corner-connection",
    ] {
        menu.append_item(&commands::item(action));
    }
    menu
}

/// The Line submenu of Insert: the lines, the pen and the connection lines.
pub fn line_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let drawn = gio::Menu::new();
    for (label, value) in [
        (tr("_Line"), "line"),
        (tr("Line with _Arrowhead"), "arrow-line"),
        (tr("Line with T_wo Arrowheads"), "double-arrow-line"),
    ] {
        drawn.append(Some(&label), Some(&format!("win.insert-shape('{value}')")));
    }
    drawn.append_item(&commands::item("win.draw-with-pen"));
    menu.append_section(None, &drawn);
    menu.append_section(None, &connection_items());
    menu
}

/// The popover of the Media button: the Media Browser, and Choose File
/// for what is elsewhere (INT-14). The browser goes in when the popover
/// first opens.
pub(super) fn media_popover() -> (gtk::Popover, gtk::Box) {
    let holder = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .width_request(360)
        .height_request(420)
        .build();
    let choose = gtk::Button::builder()
        .label(tr("Choose _File…"))
        .use_underline(true)
        .action_name("win.insert-picture")
        .margin_start(12)
        .margin_end(12)
        .margin_bottom(12)
        .build();
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .build();
    content.append(&holder);
    content.append(&choose);
    let popover = gtk::Popover::builder().child(&content).build();
    // Choosing a file closes the popover, as the file dialog takes over.
    let weak = popover.downgrade();
    choose.connect_clicked(move |_| {
        if let Some(popover) = weak.upgrade() {
            popover.popdown();
        }
    });
    (popover, holder)
}

/// Whether a monitor of this size, in logical pixels, is smaller than the
/// 1280 × 720 that Desk asks for (GNM-14).
pub(super) fn is_small_screen(width: i32, height: i32) -> bool {
    width < MIN_SCREEN.0 || height < MIN_SCREEN.1
}

/// The smallest screen Desk supports, in logical pixels.
const MIN_SCREEN: (i32, i32) = (1280, 720);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_03_the_main_menu_has_open_recent_to_fill_again() {
        // Open Recent reads the recent files of GTK, which needs a display.
        let found = crate::with_gtk(|| {
            const OPENS: Filters = &[("Word Documents", &["docx"])];
            let profile = crate::profile::tests::profile("Desk", crate::ContainerKind::Pages);
            let main = main_menu(&profile, Some(OPENS), &gio::Menu::new());
            let none = main_menu(&profile, None, &gio::Menu::new());
            (recent_in(&main).is_some(), recent_in(&none).is_none())
        });
        match found {
            Some(found) => assert_eq!(found, (true, true)),
            None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
        }
    }

    #[test]
    fn b181_export_to_has_the_formats_of_the_profile() {
        // The recent files of GTK need a display.
        let found = crate::with_gtk(|| {
            const OPENS: Filters = &[("Spreadsheets", &["ods"])];
            const EXPORTS: &[&str] = &["win.export-epub", "win.export-pdf"];
            let mut profile = crate::profile::tests::profile("Desk", crate::ContainerKind::Sheets);
            profile.exports = EXPORTS;
            let main = main_menu(&profile, Some(OPENS), &gio::Menu::new());
            let save = main.item_link(1, "section").unwrap();
            let export = (0..save.n_items())
                .find_map(|i| save.item_link(i, "submenu"))
                .unwrap();
            let found: Vec<String> = (0..export.n_items())
                .filter_map(|i| export.item_attribute_value(i, "action", None)?.get())
                .collect();
            found == EXPORTS
        });
        match found {
            Some(found) => assert!(found),
            None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
        }
    }

    #[test]
    fn b181_what_an_app_adds_is_in_sections_of_the_menu() {
        let added = gio::Menu::new();
        for name in ["win.search", "win.fullscreen"] {
            let section = gio::Menu::new();
            section.append(Some(name), Some(name));
            added.append_section(None, &section);
        }
        let menu = with_section(gio::Menu::new(), Some(added.upcast()));
        assert_eq!(menu.n_items(), 2);
        let second = menu.item_link(1, "section").unwrap();
        assert!(second.item_attribute_value(0, "action", None).is_some());
    }

    #[test]
    fn doc_03_open_recent_lists_every_kind_the_app_opens() {
        const WRITER: Filters = &[
            ("OpenDocument Text", &["odt", "ott"]),
            ("Pages Documents", &["pages", "template"]),
            ("Word Documents", &["docx"]),
        ];
        for uri in [
            "file:///home/a/report.docx",
            "file:///home/a/Letter.DOCX",
            "file:///home/a/Plan.template",
            "file:///home/a/notes.odt",
            "file:///home/a/form.ott",
            "file:///home/a/x.y/book.pages",
            "file:///home/a/Book.pages/",
        ] {
            assert!(opened(uri, WRITER), "{uri}");
        }
        for uri in [
            "file:///home/a/sheet.ods",
            "file:///home/a/talk.key",
            "file:///home/a/x.docx/readme",
            "file:///home/a/docx",
        ] {
            assert!(!opened(uri, WRITER), "{uri}");
        }
    }

    #[test]
    fn gnm_14_a_screen_below_720p_is_small() {
        assert!(!is_small_screen(1280, 720));
        assert!(!is_small_screen(2560, 1440));
        assert!(is_small_screen(1024, 600));
        assert!(is_small_screen(1279, 800));
        // A tablet standing up.
        assert!(is_small_screen(800, 1280));
        // 1920 × 1080 at 200 %.
        assert!(is_small_screen(960, 540));
    }
}
