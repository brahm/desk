// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The register of commands (B-168): each command written once, with its
//! name, its label in the menus, the name iWork gives it, its keys and the
//! section of the Keyboard Shortcuts dialog it is in. The keys of the app,
//! the dialog, the menus and Search Commands are made from it. The
//! commands of every app are here; an app adds its own through its
//! profile.

use gtk::gio;
use gtk::glib::translate::IntoGlib;

use crate::i18n::{n_, tr, without_mnemonic};
use crate::profile::{ContainerKind, Profile};

/// The sections of the Keyboard Shortcuts dialog, in their order, as the
/// mockup `*/85-shortcuts` draws them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    /// The documents, the windows and the app.
    Windows,
    /// The panes and the view.
    Panes,
    /// Text, and the editing of what is selected.
    Text,
    /// The objects on a page or a sheet.
    Objects,
    /// What the documents of the app hold: pages, sheets or slides. Its
    /// title is that of the container of the profile.
    Container,
}

impl Section {
    /// The sections, in the order the dialog shows them.
    pub const ALL: [Section; 5] = [
        Section::Windows,
        Section::Panes,
        Section::Text,
        Section::Objects,
        Section::Container,
    ];
}

/// What an app must have for a command to be in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs {
    /// Nothing: every app has it.
    Nothing,
    /// Documents saved to files.
    Files,
    /// No files yet: the app starts a new document in a tab.
    NoFiles,
    /// The pages of the text editor, which an app with an area of its
    /// own, such as the sheets of Desk Tables, does not show.
    Pages,
    /// The comments of the text editor, which documents of pages have.
    Comments,
    /// A guide, which F1 opens.
    Guide,
    /// The slides of a presentation.
    Slides,
}

/// A command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    /// The action it runs, with its prefix and its target, as
    /// `win.zoom('in')`; none for keys that a widget handles itself, such
    /// as the arrows in text.
    pub action: Option<&'static str>,
    /// What it does, as the dialog and Search Commands name it; empty when
    /// its label says it.
    pub name: &'static str,
    /// Its label in the menus, with the underline of its access key.
    pub label: Option<&'static str>,
    /// The name iWork 16.0 gives it, when that differs, which Search
    /// Commands finds too.
    pub iwork: Option<&'static str>,
    /// Its keys, as GTK writes them; the first is the one shown first.
    pub keys: &'static [&'static str],
    /// Its section of the dialog.
    pub section: Section,
    /// What the app must have for it.
    pub needs: Needs,
}

impl Command {
    /// A command that runs `action`.
    pub const fn run(
        action: &'static str,
        name: &'static str,
        keys: &'static [&'static str],
        section: Section,
        needs: Needs,
    ) -> Self {
        Self {
            action: Some(action),
            name,
            label: None,
            iwork: None,
            keys,
            section,
            needs,
        }
    }

    /// A command of the menus with no key, which its label names.
    pub const fn menu(action: &'static str, label: &'static str) -> Self {
        Self {
            action: Some(action),
            name: "",
            label: Some(label),
            iwork: None,
            keys: &[],
            section: Section::Windows,
            needs: Needs::Nothing,
        }
    }

    /// The command, with its label in the menus.
    pub const fn label(self, label: &'static str) -> Self {
        Self {
            label: Some(label),
            ..self
        }
    }

    /// The command, with the name the dialog and Search Commands give it
    /// when its label alone does not say it, as Page Break under Break.
    pub const fn named(self, name: &'static str) -> Self {
        Self { name, ..self }
    }

    /// The command, with the name iWork 16.0 gives it.
    pub const fn iwork(self, name: &'static str) -> Self {
        Self {
            iwork: Some(name),
            ..self
        }
    }

    /// Its name in the language of the interface.
    pub fn title(&self) -> String {
        match (self.name, self.label) {
            ("", Some(label)) => without_mnemonic(&tr(label)),
            (name, _) => tr(name),
        }
    }

    /// Keys that a widget handles, listed in the dialog.
    pub const fn keys(
        name: &'static str,
        keys: &'static [&'static str],
        section: Section,
        needs: Needs,
    ) -> Self {
        Self {
            action: None,
            name,
            label: None,
            iwork: None,
            keys,
            section,
            needs,
        }
    }
}

use Needs::{Comments, Files, Guide, NoFiles, Nothing, Pages, Slides};
use Section::{Container, Objects, Panes, Text, Windows};

/// The commands of every app, in the order of their sections.
pub const SHARED: &[Command] = &[
    // Windows.
    Command::run(
        "app.new-document",
        n_("New document"),
        &["<Control>n", "<Control>t"],
        Windows,
        Files,
    )
    .label(n_("_New Document"))
    .iwork(n_("New…")),
    // An app that saves no file yet starts a new document in a tab with
    // Ctrl+N and Ctrl+T.
    Command::run(
        "app.new-tab",
        n_("New document"),
        &["<Control>n", "<Control>t"],
        Windows,
        NoFiles,
    ),
    Command::run(
        "app.new-window",
        n_("New window"),
        &["<Control><Shift>n"],
        Windows,
        Nothing,
    )
    .label(n_("_New Window"))
    .iwork(n_("New…")),
    Command::run(
        "app.open",
        n_("Open a document"),
        &["<Control>o"],
        Windows,
        Files,
    )
    .label(n_("_Open…")),
    Command::run("win.save", n_("Save"), &["<Control>s"], Windows, Files).label(n_("_Save")),
    Command::run(
        "win.save-as",
        n_("Save As"),
        &["<Control><Shift>s"],
        Windows,
        Files,
    )
    .label(n_("Save _As…")),
    Command::run("win.print", n_("Print"), &["<Control>p"], Windows, Files).label(n_("_Print…")),
    Command::run(
        "win.duplicate",
        n_("Duplicate"),
        &["<Control><Shift>d"],
        Windows,
        Nothing,
    )
    .label(n_("_Duplicate")),
    Command::run(
        "win.properties",
        n_("Document info"),
        &["<Alt>Return"],
        Windows,
        Files,
    )
    .label(n_("Document _Info")),
    // Ctrl+W closes the tab and Ctrl+Shift+W the window, as in GNOME.
    Command::run(
        "win.close",
        n_("Close the document"),
        &["<Control>w"],
        Windows,
        Nothing,
    )
    .label(n_("C_lose")),
    Command::run(
        "window.close",
        n_("Close the window"),
        &["<Control><Shift>w"],
        Windows,
        Nothing,
    )
    .label(n_("Close _Window")),
    Command::run(
        "app.close-all",
        n_("Close all windows"),
        &["<Control><Alt>w"],
        Windows,
        Nothing,
    )
    .label(n_("Close _All Windows")),
    // The tabs of Libadwaita take these keys.
    Command::keys(
        n_("Previous or next document"),
        &["<Control>Page_Up", "<Control>Page_Down"],
        Windows,
        Nothing,
    ),
    Command::keys(
        n_("Next or previous document"),
        &["<Control>Tab", "<Control><Shift>Tab"],
        Windows,
        Nothing,
    ),
    Command::keys(
        n_("First to ninth document"),
        &["<Alt>1", "<Alt>9"],
        Windows,
        Nothing,
    ),
    Command::run(
        "app.preferences",
        n_("Preferences"),
        &["<Control>comma"],
        Windows,
        Nothing,
    )
    .label(n_("_Preferences"))
    .iwork(n_("Settings…")),
    Command::run(
        "win.shortcuts",
        n_("Keyboard shortcuts"),
        &["<Control>question"],
        Windows,
        Nothing,
    )
    .label(n_("_Keyboard Shortcuts")),
    Command::run(
        "win.command-search",
        n_("Search commands"),
        &["<Control>slash"],
        Windows,
        Nothing,
    )
    .label(n_("Search _Commands…")),
    Command::run("app.help", n_("Help"), &["F1"], Windows, Guide).label(n_("_Help")),
    Command::keys(n_("Main menu"), &["F10"], Windows, Nothing),
    Command::keys(
        n_("Context menu"),
        &["Menu", "<Shift>F10"],
        Windows,
        Nothing,
    ),
    Command::run("app.quit", n_("Quit"), &["<Control>q"], Windows, Nothing),
    // Panes.
    Command::run(
        "win.sidebar",
        n_("Show the sidebar"),
        &["F9"],
        Panes,
        Nothing,
    ),
    Command::run(
        "win.inspector",
        n_("Inspector"),
        &["<Control><Alt>i"],
        Panes,
        Nothing,
    ),
    Command::run(
        "win.styles-drawer",
        n_("Show the styles in the sidebar"),
        &["<Control><Shift>t"],
        Panes,
        Pages,
    )
    .label(n_("_Styles")),
    Command::run(
        "win.colors",
        n_("Show colors"),
        &["<Control><Shift>c"],
        Panes,
        Pages,
    )
    .label(n_("_Colors…")),
    Command::run(
        "win.function-browser",
        n_("Show the functions"),
        &["<Control><Shift>F3"],
        Panes,
        Pages,
    ),
    Command::run(
        "win.find",
        n_("Find & Replace"),
        &["<Control>f"],
        Panes,
        Pages,
    ),
    Command::run(
        "win.find-replace",
        n_("Replace"),
        &["<Control>h"],
        Panes,
        Pages,
    ),
    Command::run(
        "win.find-next",
        n_("Find next"),
        &["<Control>g"],
        Panes,
        Pages,
    ),
    Command::run(
        "win.find-previous",
        n_("Find previous"),
        &["<Control><Shift>g"],
        Panes,
        Pages,
    ),
    Command::run(
        "win.use-selection-for-find",
        n_("Use selection for Find"),
        &["<Control>e"],
        Panes,
        Pages,
    ),
    Command::run(
        "win.jump-to-selection",
        n_("Jump to the selection"),
        &["<Control>j"],
        Panes,
        Pages,
    ),
    Command::run(
        "win.search",
        n_("Show the search results in the sidebar"),
        &["<Control><Alt>f"],
        Panes,
        Nothing,
    )
    .label(n_("Search _Results")),
    Command::run(
        "win.spelling",
        n_("Spelling and Grammar"),
        &["<Control>colon"],
        Panes,
        Pages,
    )
    .label(n_("Spe_lling and Grammar"))
    .iwork(n_("Show Spelling and Grammar")),
    Command::run(
        "win.zoom('in')",
        n_("Zoom in"),
        &["<Control>plus", "<Control>equal"],
        Panes,
        Nothing,
    ),
    Command::run(
        "win.zoom('out')",
        n_("Zoom out"),
        &["<Control>minus"],
        Panes,
        Nothing,
    ),
    Command::run(
        "win.zoom('1')",
        n_("Actual size"),
        &["<Control>0"],
        Panes,
        Nothing,
    ),
    Command::run("win.fullscreen", n_("Fullscreen"), &["F11"], Panes, Nothing)
        .label(n_("_Fullscreen"))
        .iwork(n_("Enter Full Screen")),
    // Text, and the editing of what is selected.
    Command::run("win.undo", n_("Undo"), &["<Control>z"], Text, Nothing),
    Command::run(
        "win.redo",
        n_("Redo"),
        &["<Control><Shift>z", "<Control>y"],
        Text,
        Nothing,
    ),
    Command::run("win.cut", n_("Cut"), &["<Control>x"], Text, Pages).label(n_("Cu_t")),
    Command::run("win.copy", n_("Copy"), &["<Control>c"], Text, Pages).label(n_("_Copy")),
    Command::run("win.paste", n_("Paste"), &["<Control>v"], Text, Pages).label(n_("_Paste")),
    // Ctrl+Shift+V is Paste Special in GNOME.
    Command::run(
        "win.paste-match-style",
        n_("Paste and match style"),
        &["<Control><Shift>v", "<Control><Shift><Alt>v"],
        Text,
        Pages,
    )
    .label(n_("Paste and _Match Style")),
    Command::run(
        "win.select-all",
        n_("Select all"),
        &["<Control>a"],
        Text,
        Pages,
    )
    .label(n_("Select _All")),
    Command::run(
        "win.deselect-all",
        n_("Deselect all"),
        &["<Control><Shift>a"],
        Text,
        Nothing,
    )
    .label(n_("_Deselect All")),
    Command::run(
        "win.special-characters",
        n_("Special characters"),
        &["<Control>period"],
        Text,
        Pages,
    )
    .label(n_("Special _Characters…"))
    .iwork(n_("Emoji & Symbols")),
    Command::keys(n_("Line break"), &["<Shift>Return"], Text, Pages),
    Command::keys(
        n_("Delete the word before"),
        &["<Control>BackSpace"],
        Text,
        Pages,
    ),
    Command::keys(
        n_("Move by word"),
        &["<Control>Left", "<Control>Right"],
        Text,
        Pages,
    ),
    Command::keys(
        n_("Move by paragraph"),
        &["<Control>Up", "<Control>Down"],
        Text,
        Pages,
    ),
    Command::keys(
        n_("Start or end of the line"),
        &["Home", "End"],
        Text,
        Pages,
    ),
    Command::keys(
        n_("Start or end of the document"),
        &["<Control>Home", "<Control>End"],
        Text,
        Pages,
    ),
    Command::keys(
        n_("Select while moving"),
        &["<Shift>Left", "<Shift>Right"],
        Text,
        Pages,
    ),
    Command::keys(
        n_("Change the level of a list item alone"),
        &["<Alt><Shift>Right", "<Alt><Shift>Left"],
        Text,
        Pages,
    ),
    Command::run("win.bold", n_("Bold"), &["<Control>b"], Text, Pages).label(n_("_Bold")),
    Command::run("win.italic", n_("Italic"), &["<Control>i"], Text, Pages).label(n_("_Italic")),
    Command::run(
        "win.underline",
        n_("Underline"),
        &["<Control>u"],
        Text,
        Pages,
    )
    .label(n_("_Underline")),
    Command::run(
        "win.align('left')",
        n_("Align left"),
        &["<Control>braceleft"],
        Text,
        Pages,
    ),
    Command::run(
        "win.align('center')",
        n_("Center"),
        &["<Control>bar"],
        Text,
        Pages,
    ),
    Command::run(
        "win.align('right')",
        n_("Align right"),
        &["<Control>braceright"],
        Text,
        Pages,
    ),
    Command::run(
        "win.copy-paragraph-style",
        n_("Copy paragraph style"),
        &["<Control><Alt>c"],
        Text,
        Pages,
    )
    .label(n_("Copy _Paragraph Style")),
    Command::run(
        "win.copy-character-style",
        n_("Copy character style"),
        &["<Control><Shift><Alt>c"],
        Text,
        Pages,
    )
    .label(n_("Copy C_haracter Style")),
    Command::run(
        "win.paste-style",
        n_("Paste style"),
        &["<Control><Alt>v"],
        Text,
        Pages,
    )
    .label(n_("Paste Sty_le")),
    Command::keys(
        n_("Apply the style of the key"),
        &[
            "<Control>1",
            "<Control>2",
            "<Control>3",
            "<Control>4",
            "<Control>5",
            "<Control>6",
            "<Control>7",
            "<Control>8",
        ],
        Text,
        Pages,
    ),
    Command::keys(
        n_("Apply a style and drop the formatting over it"),
        &["<Control><Shift>1"],
        Text,
        Pages,
    ),
    Command::run(
        "win.check-spelling",
        n_("Find the next misspelled word"),
        &["<Control>semicolon"],
        Text,
        Pages,
    )
    .label(n_("_Check Document Now")),
    // Objects.
    Command::run(
        "win.duplicate-objects",
        n_("Duplicate"),
        &["<Control>d"],
        Objects,
        Pages,
    )
    .label(n_("Dupl_icate")),
    // Ctrl+Shift+V is Paste Special in GNOME, so Choose… of Pages moves to
    // Ctrl+Alt+P, for picture.
    Command::run(
        "win.insert-picture",
        n_("Choose an image, movie or sound"),
        &["<Control><Alt>p"],
        Objects,
        Pages,
    )
    .label(n_("_Image, Movie or Sound…"))
    .iwork(n_("Choose…")),
    // Insert > Equation of Pages 15.4, Option-Command-E (W104).
    Command::run(
        "win.insert-equation",
        n_("Insert an equation"),
        &["<Control><Alt>e"],
        Objects,
        Pages,
    )
    .label(n_("_Equation…")),
    // Mask of Pages masks with a rectangle (OBJ-04).
    Command::run(
        "win.mask-with-shape('rectangle')",
        n_("Mask the picture"),
        &["<Control><Shift>m"],
        Objects,
        Pages,
    ),
    Command::run(
        "win.bring-to-front",
        n_("Bring to front"),
        &["<Control><Shift>bracketright"],
        Objects,
        Pages,
    )
    .label(n_("Bring to _Front")),
    Command::run(
        "win.bring-forward",
        n_("Bring forward"),
        &["<Control>bracketright"],
        Objects,
        Pages,
    )
    .label(n_("Bring _Forward")),
    Command::run(
        "win.send-backward",
        n_("Send backward"),
        &["<Control>bracketleft"],
        Objects,
        Pages,
    )
    .label(n_("Send _Backward")),
    Command::run(
        "win.send-to-back",
        n_("Send to back"),
        &["<Control><Shift>bracketleft"],
        Objects,
        Pages,
    )
    .label(n_("Send to Bac_k")),
    Command::run(
        "win.group",
        n_("Group"),
        &["<Control><Alt>g"],
        Objects,
        Pages,
    )
    .label(n_("_Group")),
    Command::run(
        "win.ungroup",
        n_("Ungroup"),
        &["<Control><Shift><Alt>g"],
        Objects,
        Pages,
    )
    .label(n_("_Ungroup")),
    Command::run("win.lock", n_("Lock"), &["<Control>l"], Objects, Pages).label(n_("_Lock")),
    Command::run(
        "win.unlock",
        n_("Unlock"),
        &["<Control><Shift><Alt>l"],
        Objects,
        Pages,
    )
    .label(n_("U_nlock")),
    Command::keys(
        n_("Nudge the selected objects"),
        &["Left", "Right", "Up", "Down"],
        Objects,
        Pages,
    ),
    Command::keys(n_("Deselect the objects"), &["Escape"], Objects, Pages),
    // What the documents hold.
    Command::run(
        "win.ruler",
        n_("Show ruler"),
        &["<Control>r"],
        Container,
        Pages,
    )
    .label(n_("_Ruler"))
    .iwork(n_("Show Rulers")),
    Command::run(
        "win.invisibles",
        n_("Show invisibles (breaks and spaces)"),
        &["<Control><Shift>i"],
        Container,
        Pages,
    )
    .label(n_("_Invisibles")),
    Command::run(
        "win.show-layout",
        n_("Show layout"),
        &["<Control><Shift>l"],
        Container,
        Pages,
    )
    .label(n_("_Layout")),
    Command::run(
        "win.screen-view",
        n_("Screen View"),
        &["<Control><Shift>r"],
        Container,
        Pages,
    )
    .label(n_("Scr_een View"))
    .iwork(n_("Enter Screen View")),
    // ⇧⌘K, ⌥⌘K and ⇧⌥⌘K in Pages 15.4 (W149).
    Command::run(
        "win.insert-comment",
        n_("Comment on the selection or the word"),
        &["<Control><Shift>k"],
        Container,
        Comments,
    )
    .label(n_("Co_mment")),
    Command::run(
        "win.next-comment",
        n_("Next comment"),
        &["<Control><Alt>k"],
        Container,
        Comments,
    )
    .label(n_("Next Comment"))
    .iwork(n_("Show Next Comment or Change")),
    Command::run(
        "win.previous-comment",
        n_("Previous comment"),
        &["<Control><Shift><Alt>k"],
        Container,
        Comments,
    )
    .label(n_("Previous Comment"))
    .iwork(n_("Show Previous Comment or Change")),
    // The shortcuts approved on 14/11/2026: Ctrl+M for a new slide,
    // Ctrl+Shift+H to skip it and F5 to play (KGNM-11).
    Command::run(
        "win.new-slide",
        n_("New slide"),
        &["<Control>m"],
        Container,
        Slides,
    )
    .label(n_("_New Slide")),
    Command::run(
        "win.skip-slide",
        n_("Skip slide"),
        &["<Control><Shift>h"],
        Container,
        Slides,
    )
    .label(n_("_Skip Slide")),
    Command::run(
        "win.play",
        n_("Play the presentation"),
        &["F5"],
        Container,
        Slides,
    )
    .label(n_("Play from _Start")),
    // The commands of the menus with no key, in the order of the menus.
    Command::menu("win.versions", n_("_Browse Versions…")).iwork(n_("Browse All Versions…")),
    Command::menu("win.export-pdf", n_("_PDF…")),
    Command::menu("win.export-word", n_("_Word…")),
    Command::menu("win.export-epub", n_("_EPUB…")),
    Command::menu("win.lock-document", n_("_Lock Document")),
    Command::menu("win.language-region", n_("_Language and Region…"))
        .iwork(n_("Language & Region…")),
    Command::menu("win.reduce-file-size", n_("Reduce File _Size…")),
    Command::menu("win.save-copy", n_("Save a _Copy…")),
    Command::menu("win.rename", n_("Re_name…")),
    Command::menu("win.revert", n_("Revert to _Last Opened")),
    Command::menu("win.import-styles", n_("_Import Styles…")),
    Command::menu("win.thumbnails", n_("Page _Thumbnails")),
    Command::menu("win.contents", n_("Table of C_ontents")),
    Command::menu("win.comments", n_("_Comments")).iwork(n_("Show Comments Pane")),
    Command::menu("win.edit-page-templates", n_("Edit Page _Templates")),
    Command::menu("win.warnings", n_("Document _Warnings")).iwork(n_("Show Warnings")),
    Command::menu("win.outline", n_("As _Outline")),
    Command::menu("win.text-size('auto')", n_("_Auto")),
    Command::menu("win.text-size('bigger')", n_("_Bigger")),
    Command::menu("win.text-size('smaller')", n_("_Smaller")),
    Command::menu("win.insert-table", n_("_Table")),
    Command::menu("win.insert-text-box", n_("Te_xt Box")),
    Command::menu("win.insert-model", n_("3D _Object…")),
    Command::menu("win.record-audio", n_("Record _Audio…")),
    Command::menu("win.insert-image-gallery", n_("Image _Gallery")),
    Command::menu("win.insert-drawing", n_("Dra_wing")),
    Command::menu("win.insert-page-break", n_("_Page Break")).named(n_("Insert page break")),
    Command::menu("win.insert-column-break", n_("_Column Break")).named(n_("Insert column break")),
    Command::menu("win.insert-layout-break", n_("_Layout Break")).named(n_("Insert layout break")),
    Command::menu("win.insert-section-break", n_("_Section Break"))
        .named(n_("Insert section break")),
    Command::menu("win.captured-pages", n_("_Captured Pages…")),
    Command::menu("win.insert-auto-page-numbers", n_("_Auto Page Numbers…")),
    Command::menu("win.insert-page-number", n_("Page _Number")),
    Command::menu("win.insert-page-count", n_("Page Co_unt")),
    Command::menu("win.insert-date", n_("_Date")).iwork(n_("Date & Time")),
    Command::menu("win.insert-file-name", n_("_File Name")),
    Command::menu("win.insert-note", n_("Foot_note")),
    Command::menu("win.next-note", n_("Ne_xt Note")),
    Command::menu("win.previous-note", n_("Pre_vious Note")),
    Command::menu("win.update-toc", n_("Update Table of C_ontents")),
    Command::menu("win.insert-bookmark", n_("_Bookmark")),
    Command::menu(
        "win.inspector-tab::bookmarks",
        n_("Manage Bookmark _Suggestions"),
    ),
    Command::menu("win.insert-link", n_("_Hyperlink")).iwork(n_("Add Link…")),
    Command::menu("win.add-linked-text-box", n_("Add _Linked Text Box")),
    Command::menu("win.draw-with-pen", n_("Pe_n")).iwork(n_("Draw with Pen")),
    Command::menu("win.insert-connection", n_("Connection L_ine"))
        .iwork(n_("Straight Connection Line")),
    Command::menu("win.save-as-template", n_("Save as _Template…")),
    Command::menu("win.convert-to-page-layout", n_("Convert to Page _Layout…")),
    Command::menu("win.find-in-menu", n_("_Find…")),
    Command::menu("win.play-from-slide", n_("Play from _This Slide")),
    Command::menu("win.rehearse", n_("_Rehearse Slideshow")),
    Command::menu("win.record", n_("Re_cord Slideshow…")),
    Command::menu("win.presenter-display", n_("_Presenter Display")),
    Command::menu("win.play-in-window", n_("Play in a _Window")),
    Command::menu("win.slide-outline", n_("_Outline")),
    Command::menu("win.masters", n_("_Master Slides")),
    Command::menu("win.light-table", n_("Light _Table")),
    Command::menu("win.presenter-notes", n_("Presenter _Notes")).iwork(n_("Show Presenter Notes")),
    Command::menu("win.insert-chart", n_("C_hart")),
    Command::menu("win.duplicate-slide", n_("_Duplicate Slide")),
    Command::menu("win.delete-slide", n_("_Delete Slide")),
    Command::menu(
        "win.distribute-objects('horizontally')",
        n_("_Horizontally"),
    ),
    Command::menu("win.distribute-objects('vertically')", n_("_Vertically")),
    Command::menu("win.flip-horizontal", n_("Flip _Horizontally")),
    Command::menu("win.flip-vertical", n_("Flip _Vertically")),
    Command::menu("win.make-editable", n_("Make _Editable")),
    Command::menu("win.smooth-path", n_("Smoo_th Path")),
    Command::menu("win.sharpen-path", n_("Sha_rpen Path")),
    Command::menu(
        "win.reset-text-handles",
        n_("_Reset Text and Object Handles"),
    ),
    Command::menu("win.unmask", n_("Un_mask")),
    Command::menu("win.break-apart", n_("Break Apart")),
    Command::menu("win.save-to-my-shapes", n_("Save to My Shapes…")),
    Command::menu("win.move-to-master", n_("Move to Section _Master"))
        .iwork(n_("Move Object to Section Layout")),
    Command::menu("win.move-to-page", n_("Move to _Page")),
    Command::menu(
        "win.background-selectable",
        n_("Make Background Objects _Selectable"),
    ),
    Command::menu(
        "win.masters-selectable",
        n_("Make Master _Objects Selectable"),
    )
    .iwork(n_("Make Layout Objects Selectable")),
    // Desk Writer gives Highlight its key.
    Command::menu("win.insert-highlight", n_("_Highlight")),
    Command::menu("win.remove-comments", n_("_Remove Highlights and Comments")),
    Command::menu("win.delete-page", n_("Delete _Page…")),
    Command::menu("win.none", n_("No Guesses Found")),
    Command::menu("win.field-date-update", n_("_Automatically Update on Open")),
    Command::menu("win.field-file-path", n_("Show _Directory Path")),
    Command::menu(
        "win.field-file-extension",
        n_("Always Show File_name Extension"),
    ),
    Command::menu("win.field-merge-sender", n_("Use as _Sender Field")),
    Command::menu("win.field-merge-own-card", n_("Fill With _My Card")),
    Command::menu("win.field-merge-single-line", n_("Single _Line Address")),
    Command::menu("win.fonts", n_("_Fonts…")),
    Command::menu("win.phonetic-guide", n_("P_honetic Guide Text…")),
    Command::menu(
        "win.remove-phonetic-guide",
        n_("_Remove Phonetic Guide Text"),
    ),
    Command::menu("win.track-changes", n_("_Track Changes")),
    Command::menu("win.accept-change", n_("Acc_ept Change")),
    Command::menu("win.reject-change", n_("Re_ject Change")),
    Command::menu("win.accept-all-changes", n_("_Accept All Changes")),
    Command::menu("win.reject-all-changes", n_("_Reject All Changes")),
    Command::menu("win.save-final", n_("_Save a Copy as Final…")),
    Command::menu("win.convert-quotes", n_("Convert _Quotes")),
    Command::menu("win.make-upper-case", n_("Make _Upper Case")),
    Command::menu("win.make-lower-case", n_("Make _Lower Case")),
    Command::menu("win.capitalize", n_("_Capitalize")),
    Command::menu(
        "win.check-spelling-while-typing",
        n_("Check Spelling While _Typing"),
    ),
    Command::menu(
        "win.proofread-while-typing",
        n_("Check _Grammar While Typing"),
    ),
    Command::menu(
        "win.look-up-dictionary",
        n_("Look Up in _Dictionary and Thesaurus"),
    ),
    Command::menu("win.look-up-web", n_("Search the _Web")),
    Command::menu("win.look-up-wikipedia", n_("Search in Wi_kipedia")),
    Command::menu("win.statistics", n_("Show _Statistics")),
    Command::menu("win.strikethrough", n_("_Strikethrough")),
    Command::menu("win.text-direction", n_("_Right to Left")),
    Command::menu("win.instant-alpha", n_("_Instant Alpha")),
    Command::menu("win.reapply-defaults", n_("Reapply _Defaults to Selection")),
    Command::menu(
        "win.default-text-box",
        n_("Set as Default _Text Box Appearance"),
    ),
    Command::menu("win.connection-lines", n_("Show Co_nnection Lines")),
    Command::menu("win.go-to-slide('first')", n_("_First Slide")),
    Command::menu("win.go-to-slide('last')", n_("_Last Slide")),
    Command::menu("win.go-to-page-end('first')", n_("_First Page")),
    Command::menu("win.go-to-page-end('last')", n_("_Last Page")),
    Command::menu("win.zoom('selection')", n_("Zoom to _Selection")),
    Command::menu("win.zoom('content')", n_("Zoom to Fit _Content")),
    Command::menu("win.auto-center", n_("_Auto-Center")),
    Command::menu(
        "win.update-object-style",
        n_("_Update Style from Selection"),
    ),
    Command::menu("win.new-object-style", n_("_New Style from Selection")),
    Command::menu("win.default-object-style", n_("Define as _Default Style")),
    Command::menu("win.rename-object-style", n_("_Rename Style…")),
    Command::menu("win.delete-object-style", n_("De_lete Style")),
    Command::menu(
        "styles.new-paragraph",
        n_("New _Paragraph Style from Selection…"),
    ),
    Command::menu(
        "styles.new-character",
        n_("New _Character Style from Selection…"),
    ),
    Command::menu("styles.new-list", n_("New _List Style from Selection…")),
    Command::menu("styles.redefine", n_("Re_define Style from Selection")),
    Command::menu("styles.revert", n_("Re_vert to Defined Style")),
    Command::menu("styles.select-uses", n_("_Select All Uses")),
    Command::menu("styles.replace-uses", n_("Re_place All Uses…")),
    Command::menu("styles.next-style", n_("_Following Paragraph Style…")),
    Command::menu("styles.rename", n_("_Rename Style…")),
    Command::menu("styles.delete", n_("_Delete Style…")),
    Command::menu("thumbs.cut", n_("Cu_t")),
    Command::menu("thumbs.copy", n_("_Copy")),
    Command::menu("thumbs.paste", n_("_Paste")),
    Command::menu("thumbs.duplicate", n_("D_uplicate")),
    Command::menu("thumbs.delete", n_("_Delete")),
    Command::menu("thumbs.select-all", n_("Select _All")),
    Command::menu("win.page-layout('one')", n_("_One Page")),
    Command::menu("win.page-layout('two')", n_("_Two Pages")),
    Command::menu("win.combine-shapes('unite')", n_("Unite Shapes")),
    Command::menu("win.combine-shapes('intersect')", n_("Intersect Shapes")),
    Command::menu("win.combine-shapes('subtract')", n_("Subtract Shapes")),
    Command::menu("win.combine-shapes('exclude')", n_("Exclude Shapes")),
    Command::menu("win.ignore-spelling", n_("_Ignore Spelling")),
    Command::menu("win.learn-spelling", n_("_Learn Spelling")),
    Command::menu("win.never-hyphenate", n_("Never _Hyphenate")),
    Command::menu("win.allow-hyphenation", n_("Allow _Hyphenation")),
    Command::menu("win.set-password", n_("Set Pass_word…")),
    Command::menu("win.change-password", n_("Change Pass_word…")),
    Command::menu("win.page-templates", n_("Page _Templates…")),
    Command::menu("win.reapply-page-template", n_("_Reapply Page Template")),
    Command::menu("app.about", n_("_About {app}")),
    // The commands of an action with a parameter: the items of the menus
    // are its values, under its label, or named by what they go to.
    Command::menu("win.zoom", n_("_Zoom")),
    Command::menu("win.align", n_("_Alignment")),
    Command::menu("win.align-objects", n_("_Align Objects")),
    Command::menu("win.mask-with-shape", n_("Mask with S_hape")),
    Command::menu("win.author-color", n_("_Author Color")),
    Command::menu("win.markup", n_("Change _Markup")),
    Command::menu("win.insert-chart-kind", n_("C_hart")),
    Command::menu("win.insert-shape", n_("S_hape")),
    Command::menu("win.insert-toc-in", n_("_Table of Contents")),
    Command::menu("win.navigate", n_("Previous or Next Place")),
    Command::menu("win.navigate-by", n_("Navigate _By")),
    Command::menu("win.count", n_("Word Count")),
    Command::menu("win.object-wrap", n_("_Wrap")),
    Command::menu("win.paragraph-style", n_("Paragraph Style")),
    Command::menu("win.character-style", n_("C_haracter Style")),
    Command::menu("win.list-style", n_("L_ist")),
    Command::menu("win.line-spacing", n_("_Line Spacing")),
    Command::menu("win.columns", n_("Col_umns")),
    Command::menu("win.correct-spelling", n_("Guesses")),
    Command::menu("win.field-number-format", n_("Number _Format")),
    Command::menu("win.field-date-format", n_("Date and Time _Format")),
    Command::menu("win.field-merge-name", n_("Change _Field")),
    Command::menu("win.insert-sender-field", n_("_Sender Field")),
    Command::menu("win.insert-merge-field", n_("_Mail Merge Field")),
    Command::menu("merge.source", n_("Populate With")),
    Command::menu("styles.shortcut", n_("_Shortcut")),
];

impl Profile {
    /// Whether the app has what `needs` names.
    pub(crate) fn has(&self, needs: Needs) -> bool {
        match needs {
            Nothing => true,
            Files => self.files.is_some(),
            NoFiles => self.files.is_none(),
            Pages => self.area.is_none(),
            Comments => self.area.is_none() && self.container == ContainerKind::Pages,
            Guide => self.guide,
            Slides => self.container == ContainerKind::Slides,
        }
    }

    /// Whether the keys of a command that needs `needs` are set in the
    /// app. The actions of the pages are in every window, an app with an
    /// area of its own included, so their keys stay set there as they
    /// were; the dialog alone leaves them out.
    pub(crate) fn binds(&self, needs: Needs) -> bool {
        matches!(needs, Pages | Comments) || self.has(needs)
    }

    /// Every command of the register in the app: the shared ones, then its
    /// own. A command of its own takes over the shared command with its
    /// action, as Highlight takes a key in Desk Writer alone.
    fn register(&self) -> impl Iterator<Item = &'static Command> + '_ {
        SHARED
            .iter()
            .filter(|c| c.action.is_none() || self.commands.iter().all(|o| o.action != c.action))
            .chain(self.commands)
    }

    /// The commands of the app: the shared ones it has, then its own.
    pub(crate) fn commands(&self) -> impl Iterator<Item = &'static Command> + '_ {
        self.register().filter(|c| self.has(c.needs))
    }

    /// The command of the app that runs `action`, the detailed name of an
    /// action: its own, or a shared one.
    pub fn command(&self, action: &str) -> Option<&'static Command> {
        self.commands
            .iter()
            .chain(SHARED)
            .find(|c| c.action == Some(action))
    }

    /// The label of the command of the app that runs `action`, or that of
    /// the shared command it takes over when it has none.
    fn label_of(&self, action: &str) -> Option<&'static str> {
        self.command(action)
            .and_then(|c| c.label)
            .or_else(|| shared(action).and_then(|c| c.label))
    }

    /// The item of a menu that runs `action`, a command of the app.
    pub fn item(&self, action: &str) -> gio::MenuItem {
        menu_item(self.label_of(action), action)
    }

    /// The label of the command of the app that runs `action`, in the
    /// language of the interface.
    pub fn label(&self, action: &str) -> String {
        let label = self.label_of(action);
        debug_assert!(label.is_some(), "{action} has no label in the register");
        label.map_or_else(|| action.to_owned(), tr)
    }

    /// The command of the app of the action `name` with `target`, as the
    /// item of a menu holds them: its own, or a shared one.
    pub fn command_of(
        &self,
        name: &str,
        target: Option<&gtk::glib::Variant>,
    ) -> Option<&'static Command> {
        of(self.commands, name, target).or_else(|| of(SHARED, name, target))
    }

    /// The item of a menu that runs `action`, a command of the app, under
    /// the label its place gives it, in the language of the interface.
    pub fn item_as(&self, action: &str, label: &str) -> gio::MenuItem {
        debug_assert!(
            self.command(action).is_some(),
            "{action} is not in the register"
        );
        gio::MenuItem::new(Some(label), Some(action))
    }

    /// The title of the section of what its documents hold.
    pub(crate) fn container_title(&self) -> &'static str {
        match self.container {
            ContainerKind::Pages => n_("Pages"),
            ContainerKind::Sheets => n_("Sheets and Tables"),
            ContainerKind::Slides => n_("Slides"),
        }
    }
}

/// The shared command that runs `action`, the detailed name of an action.
pub fn shared(action: &str) -> Option<&'static Command> {
    SHARED.iter().find(|c| c.action == Some(action))
}

/// The command of `commands` of the action `name` with `target`.
fn of(
    commands: &'static [Command],
    name: &str,
    target: Option<&gtk::glib::Variant>,
) -> Option<&'static Command> {
    commands.iter().find(|c| {
        c.action
            .and_then(|a| gio::Action::parse_detailed_name(a).ok())
            .is_some_and(|(n, t)| n == name && t.as_ref() == target)
    })
}

/// The actions of the items of `menu`, of its sections and of its
/// submenus that are not commands of `profile` (B-168 AC-3). An item of a
/// value of an action, such as a colour of an author, is the command of
/// its action.
pub fn unregistered(profile: &Profile, menu: &gio::MenuModel) -> Vec<String> {
    use gtk::glib;
    use gtk::prelude::*;
    let known = |name: &str, target: Option<&glib::Variant>| {
        profile.command_of(name, target).is_some() || profile.command_of(name, None).is_some()
    };
    let mut out = Vec::new();
    for i in 0..menu.n_items() {
        if let Some(action) = menu
            .item_attribute_value(i, "action", Some(glib::VariantTy::STRING))
            .and_then(|v| v.get::<String>())
        {
            let target = menu.item_attribute_value(i, "target", None);
            if !known(&action, target.as_ref()) {
                out.push(gio::Action::print_detailed_name(&action, target.as_ref()).to_string());
            }
        }
        for link in ["section", "submenu"] {
            if let Some(inner) = menu.item_link(i, link) {
                out.extend(unregistered(profile, &inner));
            }
        }
    }
    out
}

/// The item of a menu that runs `action`, a shared command, with the label
/// the register gives it.
pub fn item(action: &str) -> gio::MenuItem {
    menu_item(shared(action).and_then(|c| c.label), action)
}

/// The item of a menu that runs `action`, a shared command, under the
/// label its place gives it, in the language of the interface: Blank Page
/// in the menu of Add Page inserts a page break, and Slide Number in Desk
/// Slides is the number of the page.
pub fn item_as(action: &str, label: &str) -> gio::MenuItem {
    debug_assert!(shared(action).is_some(), "{action} is not in the register");
    gio::MenuItem::new(Some(label), Some(action))
}

/// The label of the shared command that runs `action`, in the language
/// of the interface: the title of the submenu of the values of an action
/// with a parameter, such as the colours of an author.
pub fn label(action: &str) -> String {
    let label = shared(action).and_then(|c| c.label);
    debug_assert!(label.is_some(), "{action} has no label in the register");
    label.map_or_else(|| action.to_owned(), tr)
}

/// The item of a menu that runs `action`, with `label`. A command without
/// a label fails the tests (B-168 AC-3), and shows its action in a build
/// that leaves them out.
fn menu_item(label: Option<&str>, action: &str) -> gio::MenuItem {
    debug_assert!(label.is_some(), "{action} has no label in the register");
    gio::MenuItem::new(
        Some(&label.map_or_else(|| action.to_owned(), tr)),
        Some(action),
    )
}

/// What is wrong with the register of an app: two commands with one
/// action, two commands that are in the app together with one key, or a
/// key that GTK does not know. A key of the app takes the key from a
/// shared command, as Ctrl+Shift+T is the styles in one app and the table
/// styles in another (B-165 AC-11).
pub fn problems(profile: &Profile) -> Vec<String> {
    let mut out = Vec::new();
    let commands: Vec<&Command> = profile.commands().collect();
    let own = |c: &Command| profile.commands.contains(c);
    let taken: Vec<_> = profile
        .commands
        .iter()
        .flat_map(|c| c.keys)
        .map(|k| parse(k))
        .collect();
    // The keys a command keeps in the app.
    let kept = |c: &Command| -> Vec<_> {
        c.keys
            .iter()
            .map(|k| parse(k))
            .filter(|k| own(c) || !taken.contains(k))
            .collect()
    };
    for (i, command) in commands.iter().enumerate() {
        if let Some(action) = command.action {
            if gtk::gio::Action::parse_detailed_name(action).is_err() {
                out.push(format!("{action} is not an action"));
            }
            if commands[..i].iter().any(|c| c.action == Some(action)) {
                out.push(format!("{action} is in the register twice"));
            }
        }
        for key in command.keys {
            if parse(key).is_none() {
                out.push(format!("{key} of {} is not a key", command.name));
            }
        }
    }
    // The keys the dialog lists, and the keys set as accelerators.
    let bound: Vec<&Command> = profile
        .register()
        .filter(|c| c.action.is_some() && profile.binds(c.needs))
        .collect();
    for list in [&commands, &bound] {
        for (i, command) in list.iter().enumerate() {
            for key in kept(command) {
                if let Some(other) = list[..i].iter().find(|c| kept(c).contains(&key)) {
                    let clash = format!("one key runs {} and {}", other.name, command.name);
                    if !out.contains(&clash) {
                        out.push(clash);
                    }
                }
            }
        }
    }
    out
}

/// A key as GTK writes it, read without GTK running: its modifiers, in
/// order, and the key in lower case. None when a modifier or the key is
/// not one that GTK knows.
fn parse(key: &str) -> Option<(Vec<&'static str>, u32)> {
    let mut rest = key;
    let mut modifiers = Vec::new();
    while let Some(inner) = rest.strip_prefix('<') {
        let (name, after) = inner.split_once('>')?;
        modifiers.push(match name {
            "Control" | "Primary" | "Ctrl" => "Control",
            "Shift" => "Shift",
            "Alt" => "Alt",
            _ => return None,
        });
        rest = after;
    }
    modifiers.sort_unstable();
    let key = gtk::gdk::Key::from_name(rest)?.to_lower();
    Some((modifiers, key.into_glib()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::tests::profile;

    #[test]
    fn b168_ac5_the_shared_register_has_one_command_for_each_key() {
        for container in [
            ContainerKind::Pages,
            ContainerKind::Sheets,
            ContainerKind::Slides,
        ] {
            assert_eq!(problems(&profile("Test", container)), Vec::<String>::new());
        }
    }

    #[test]
    fn b168_ac2_a_command_entered_twice_or_a_key_of_two_fails() {
        static TWICE: &[Command] = &[
            Command::run(
                "win.again",
                "Again",
                &["F11"],
                Section::Text,
                Needs::Nothing,
            ),
            Command::run(
                "win.again",
                "Again and again",
                &["F12"],
                Section::Text,
                Needs::Nothing,
            ),
        ];
        // A command of the app takes over the shared command with its
        // action: no problem.
        static OVER: &[Command] = &[Command::run(
            "win.undo",
            "Undo again",
            &["<Control>z"],
            Section::Text,
            Needs::Nothing,
        )];
        static ONE_KEY: &[Command] = &[
            Command::run(
                "win.one",
                "One",
                &["F12"],
                Section::Container,
                Needs::Nothing,
            ),
            Command::run(
                "win.two",
                "Two",
                &["F12"],
                Section::Container,
                Needs::Nothing,
            ),
        ];
        // A key of the app takes the key of a shared command: no problem.
        static TAKES: &[Command] = &[Command::run(
            "win.table-styles",
            "Table styles",
            &["<Control><Shift>t"],
            Section::Panes,
            Needs::Nothing,
        )];
        let with = |commands: &'static [Command]| Profile {
            commands,
            ..profile("Test", ContainerKind::Pages)
        };
        assert_eq!(
            problems(&with(TWICE)),
            ["win.again is in the register twice"]
        );
        assert!(problems(&with(OVER)).is_empty());
        assert_eq!(problems(&with(ONE_KEY)), ["one key runs One and Two"]);
        assert!(problems(&with(TAKES)).is_empty());
    }
}
