// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The register of commands (B-168): each command written once, with its
//! name, its keys and the section of the Keyboard Shortcuts dialog it is
//! in. The keys of the app and the dialog are made from it. The commands
//! of every app are here; an app adds its own through its profile.

use gtk::glib::translate::IntoGlib;

use crate::i18n::n_;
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
}

/// A command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    /// The action it runs, with its prefix and its target, as
    /// `win.zoom('in')`; none for keys that a widget handles itself, such
    /// as the arrows in text.
    pub action: Option<&'static str>,
    /// What it does, as the dialog names it.
    pub name: &'static str,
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
            keys,
            section,
            needs,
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
            keys,
            section,
            needs,
        }
    }
}

use Needs::{Comments, Files, Guide, NoFiles, Nothing, Pages};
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
    ),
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
    ),
    Command::run(
        "app.open",
        n_("Open a document"),
        &["<Control>o"],
        Windows,
        Files,
    ),
    Command::run("win.save", n_("Save"), &["<Control>s"], Windows, Files),
    Command::run(
        "win.save-as",
        n_("Save As"),
        &["<Control><Shift>s"],
        Windows,
        Files,
    ),
    Command::run("win.print", n_("Print"), &["<Control>p"], Windows, Files),
    Command::run(
        "win.duplicate",
        n_("Duplicate"),
        &["<Control><Shift>d"],
        Windows,
        Nothing,
    ),
    Command::run(
        "win.properties",
        n_("Document info"),
        &["<Alt>Return"],
        Windows,
        Files,
    ),
    // Ctrl+W closes the tab and Ctrl+Shift+W the window, as in GNOME.
    Command::run(
        "win.close",
        n_("Close the document"),
        &["<Control>w"],
        Windows,
        Nothing,
    ),
    Command::run(
        "window.close",
        n_("Close the window"),
        &["<Control><Shift>w"],
        Windows,
        Nothing,
    ),
    Command::run(
        "app.close-all",
        n_("Close all windows"),
        &["<Control><Alt>w"],
        Windows,
        Nothing,
    ),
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
    ),
    Command::run(
        "win.shortcuts",
        n_("Keyboard shortcuts"),
        &["<Control>question"],
        Windows,
        Nothing,
    ),
    Command::run(
        "win.command-search",
        n_("Search commands"),
        &["<Control>slash"],
        Windows,
        Nothing,
    ),
    Command::run("app.help", n_("Help"), &["F1"], Windows, Guide),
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
    ),
    Command::run(
        "win.colors",
        n_("Show colors"),
        &["<Control><Shift>c"],
        Panes,
        Pages,
    ),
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
    ),
    Command::run(
        "win.spelling",
        n_("Spelling and Grammar"),
        &["<Control>colon"],
        Panes,
        Pages,
    ),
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
    Command::run("win.fullscreen", n_("Fullscreen"), &["F11"], Panes, Nothing),
    // Text, and the editing of what is selected.
    Command::run("win.undo", n_("Undo"), &["<Control>z"], Text, Nothing),
    Command::run(
        "win.redo",
        n_("Redo"),
        &["<Control><Shift>z", "<Control>y"],
        Text,
        Nothing,
    ),
    Command::run("win.cut", n_("Cut"), &["<Control>x"], Text, Pages),
    Command::run("win.copy", n_("Copy"), &["<Control>c"], Text, Pages),
    Command::run("win.paste", n_("Paste"), &["<Control>v"], Text, Pages),
    // Ctrl+Shift+V is Paste Special in GNOME.
    Command::run(
        "win.paste-match-style",
        n_("Paste and match style"),
        &["<Control><Shift>v", "<Control><Shift><Alt>v"],
        Text,
        Pages,
    ),
    Command::run(
        "win.select-all",
        n_("Select all"),
        &["<Control>a"],
        Text,
        Pages,
    ),
    Command::run(
        "win.deselect-all",
        n_("Deselect all"),
        &["<Control><Shift>a"],
        Text,
        Nothing,
    ),
    Command::run(
        "win.special-characters",
        n_("Special characters"),
        &["<Control>period"],
        Text,
        Pages,
    ),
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
    Command::run("win.bold", n_("Bold"), &["<Control>b"], Text, Pages),
    Command::run("win.italic", n_("Italic"), &["<Control>i"], Text, Pages),
    Command::run(
        "win.underline",
        n_("Underline"),
        &["<Control>u"],
        Text,
        Pages,
    ),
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
    ),
    Command::run(
        "win.copy-character-style",
        n_("Copy character style"),
        &["<Control><Shift><Alt>c"],
        Text,
        Pages,
    ),
    Command::run(
        "win.paste-style",
        n_("Paste style"),
        &["<Control><Alt>v"],
        Text,
        Pages,
    ),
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
    ),
    // Objects.
    Command::run(
        "win.duplicate-objects",
        n_("Duplicate"),
        &["<Control>d"],
        Objects,
        Pages,
    ),
    // Ctrl+Shift+V is Paste Special in GNOME, so Choose… of Pages moves to
    // Ctrl+Alt+P, for picture.
    Command::run(
        "win.insert-picture",
        n_("Choose an image, movie or sound"),
        &["<Control><Alt>p"],
        Objects,
        Pages,
    ),
    // Insert > Equation of Pages 15.4, Option-Command-E (W104).
    Command::run(
        "win.insert-equation",
        n_("Insert an equation"),
        &["<Control><Alt>e"],
        Objects,
        Pages,
    ),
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
    ),
    Command::run(
        "win.bring-forward",
        n_("Bring forward"),
        &["<Control>bracketright"],
        Objects,
        Pages,
    ),
    Command::run(
        "win.send-backward",
        n_("Send backward"),
        &["<Control>bracketleft"],
        Objects,
        Pages,
    ),
    Command::run(
        "win.send-to-back",
        n_("Send to back"),
        &["<Control><Shift>bracketleft"],
        Objects,
        Pages,
    ),
    Command::run(
        "win.group",
        n_("Group"),
        &["<Control><Alt>g"],
        Objects,
        Pages,
    ),
    Command::run(
        "win.ungroup",
        n_("Ungroup"),
        &["<Control><Shift><Alt>g"],
        Objects,
        Pages,
    ),
    Command::run("win.lock", n_("Lock"), &["<Control>l"], Objects, Pages),
    Command::run(
        "win.unlock",
        n_("Unlock"),
        &["<Control><Shift><Alt>l"],
        Objects,
        Pages,
    ),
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
    ),
    Command::run(
        "win.invisibles",
        n_("Show invisibles"),
        &["<Control><Shift>i"],
        Container,
        Pages,
    ),
    Command::run(
        "win.show-layout",
        n_("Show layout"),
        &["<Control><Shift>l"],
        Container,
        Pages,
    ),
    Command::run(
        "win.screen-view",
        n_("Screen View"),
        &["<Control><Shift>r"],
        Container,
        Pages,
    ),
    // ⇧⌘K, ⌥⌘K and ⇧⌥⌘K in Pages 15.4 (W149).
    Command::run(
        "win.insert-comment",
        n_("Comment on the selection or the word"),
        &["<Control><Shift>k"],
        Container,
        Comments,
    ),
    Command::run(
        "win.next-comment",
        n_("Next comment"),
        &["<Control><Alt>k"],
        Container,
        Comments,
    ),
    Command::run(
        "win.previous-comment",
        n_("Previous comment"),
        &["<Control><Shift><Alt>k"],
        Container,
        Comments,
    ),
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
        }
    }

    /// Whether the keys of a command that needs `needs` are set in the
    /// app. The actions of the pages are in every window, an app with an
    /// area of its own included, so their keys stay set there as they
    /// were; the dialog alone leaves them out.
    pub(crate) fn binds(&self, needs: Needs) -> bool {
        matches!(needs, Pages | Comments) || self.has(needs)
    }

    /// The commands of the app: the shared ones it has, then its own.
    pub(crate) fn commands(&self) -> impl Iterator<Item = &'static Command> + '_ {
        SHARED
            .iter()
            .chain(self.commands)
            .filter(|c| self.has(c.needs))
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
    let bound: Vec<&Command> = SHARED
        .iter()
        .chain(profile.commands)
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
        static TWICE: &[Command] = &[Command::run(
            "win.undo",
            "Undo again",
            &["F12"],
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
            ["win.undo is in the register twice"]
        );
        assert_eq!(problems(&with(ONE_KEY)), ["one key runs One and Two"]);
        assert!(problems(&with(TAKES)).is_empty());
    }
}
