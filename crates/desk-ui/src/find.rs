// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Find & Replace (TXT-12) and the Search sidebar (TXT-13), by the approved
//! mockups 54, 70 and 71.
//!
//! The Find & Replace bar has the text to find, and its replacement on a
//! second row. The menu of its gear goes from one to the other, has Match
//! Case and Whole Words, and inserts tabs and line breaks into the fields,
//! which show them as ⇥ and ↵. Its buttons replace all, replace, replace and
//! find, and go to the previous and next match. The search of a window is
//! shared: Find Next and Find Previous use it with the bar closed, and Use
//! Selection for Find sets it from the selection.
//!
//! The Search sidebar lists every match as it is typed, under its page, its
//! sheet or its slide, with the text around it, and selects a match when it
//! is clicked, so that it can be edited in place. The magnifier of both
//! fields opens the last ten searches.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use desk_model::{LINE_BREAK, Query};
use gtk::{gio, glib};

use crate::editing::{Hit, Match, Place, TextEditor};
use crate::formatting::{EditorOf, labelled};
use crate::i18n::{tr, trn};
use crate::{comments_page, item_menu};

/// How the fields of Find & Replace show a tab and a line break.
const TAB_SIGN: char = '⇥';
const LINE_BREAK_SIGN: char = '↵';

/// The text that a field of Find & Replace stands for: its signs become
/// the tabs and line breaks they show (TXT-12).
pub fn from_field(text: &str) -> String {
    text.replace(TAB_SIGN, "\t")
        .replace(LINE_BREAK_SIGN, &LINE_BREAK.to_string())
}

/// How a field of Find & Replace shows a text.
pub fn to_field(text: &str) -> String {
    text.replace('\t', &TAB_SIGN.to_string())
        .replace(LINE_BREAK, &LINE_BREAK_SIGN.to_string())
}

/// How many searches the sidebar keeps.
pub const RECENT: usize = 10;

/// How many matches the sidebar lists.
const MAX_RESULTS: usize = 1000;

/// How many characters a result shows before the match, on its first line,
/// and on the line under it.
const BEFORE: usize = 12;
const AROUND: usize = 28;
const CONTEXT: usize = 60;

/// How long the typing rests before the sidebar searches.
const TYPING: Duration = Duration::from_millis(150);

/// The search of a window, which the Find & Replace window, Find Next and
/// the Search sidebar share.
#[derive(Default)]
pub struct Search {
    /// What to find.
    pub query: RefCell<Query>,
    /// What replaces it.
    pub replacement: RefCell<String>,
    /// The last searches, the newest first.
    pub recent: RefCell<Vec<String>>,
    /// The menu of the last searches.
    menu: gio::Menu,
}

impl Search {
    /// Keeps a search among the recent ones.
    pub fn remember(&self, text: &str) {
        if text.is_empty() {
            return;
        }
        let mut recent = self.recent.borrow_mut();
        recent.retain(|t| t != text);
        recent.insert(0, text.to_owned());
        recent.truncate(RECENT);
        drop(recent);
        self.show_recent();
    }

    /// Writes the menu of the last searches again.
    fn show_recent(&self) {
        self.menu.remove_all();
        let list = gio::Menu::new();
        for text in self.recent.borrow().iter() {
            // Underscores would be mnemonics.
            let item = gio::MenuItem::new(Some(&to_field(text).replace('_', "__")), None);
            item.set_action_and_target_value(Some("search.recent"), Some(&text.to_variant()));
            list.append_item(&item);
        }
        if list.n_items() == 0 {
            // No action has this name, so the row is off.
            self.menu
                .append(Some(&tr("No Recent Searches")), Some("search.none"));
            return;
        }
        self.menu.append_section(None, &list);
        let clear = gio::Menu::new();
        clear.append(
            Some(&tr("Clear Recent Searches")),
            Some("search.clear-recent"),
        );
        self.menu.append_section(None, &clear);
    }
}

/// The match after the selection, or before it with `backwards`, going
/// round the document. A match that is the selection is skipped.
pub fn next_match(found: &[Hit], selection: (Place, Place), backwards: bool) -> Option<&Hit> {
    let (start, end) = selection;
    let selected = |hit: &Hit| (hit.start, hit.end) == selection;
    if backwards {
        found
            .iter()
            .rev()
            .find(|hit| hit.end <= start && !selected(hit))
            .or_else(|| found.last())
    } else {
        found
            .iter()
            .find(|hit| hit.start >= end && !selected(hit))
            .or_else(|| found.first())
    }
}

/// Selects the next match of the search, or the previous one, and says
/// whether there was one.
pub fn find_next(editor: &TextEditor, search: &Search, backwards: bool) -> bool {
    let found = editor.find(&search.query.borrow());
    match next_match(&found, editor.search_place(), backwards) {
        Some(next) => {
            editor.select_found(next);
            true
        }
        None => false,
    }
}

/// The match that the selection is, if it is one.
fn selected_match(editor: &TextEditor, query: &Query) -> Option<Hit> {
    let place = editor.search_place();
    let mut found = editor.find(query).into_iter();
    found.find(|hit| (hit.start, hit.end) == place)
}

/// What a result says of the text it is in: the words around the match, and
/// what comes after them, or before them at the end of the text.
fn excerpt(text: &str, range: Range<usize>) -> (String, String) {
    let clean = |part: &str| part.trim().replace(['\t', '\n', LINE_BREAK], " ");
    let space = char::is_whitespace;
    // From the start of a word that is near.
    let near = text[..range.start].char_indices().rev().nth(BEFORE);
    let start = near.map_or(0, |(from, _)| {
        let word = text[from..range.start].split_inclusive(space).next();
        let at = from + word.map_or(0, str::len);
        if text[..at].ends_with(space) {
            at
        } else {
            range.start
        }
    });
    // To the end of the last word that fits, or of that of the match.
    let limit = text[start..].char_indices().nth(AROUND);
    let limit = limit.map_or(text.len(), |(at, _)| (start + at).max(range.end));
    let rest = &text[range.end..];
    let end = match rest[..limit - range.end].rfind(space) {
        _ if limit == text.len() => limit,
        Some(at) => range.end + at,
        None => range.end + rest.find(space).unwrap_or(rest.len()),
    };
    let after = clean(&text[end..]);
    let context: String = if after.is_empty() {
        let before = clean(&text[..start]);
        let skip = before.chars().count().saturating_sub(CONTEXT);
        before.chars().skip(skip).collect()
    } else {
        after.chars().take(CONTEXT).collect()
    };
    let more = if context.is_empty() { "" } else { "\u{2026}" };
    (clean(&text[start..end]), format!("{more}{context}"))
}

/// A field for what to find. As in iWork 16.0, its magnifier opens the
/// recent searches, which are in its context menu too, for the keyboard.
fn search_field(search: &Rc<Search>, placeholder: &str) -> gtk::Entry {
    let entry = gtk::Entry::builder()
        .placeholder_text(placeholder)
        .primary_icon_name("system-search-symbolic")
        .primary_icon_tooltip_text(tr("Recent Searches"))
        .hexpand(true)
        // Narrow enough for a narrow window (GNM-01); it grows with the
        // window.
        .width_chars(6)
        .build();
    labelled(&entry, &tr("Find"));
    entry.connect_changed(|entry| {
        let clear = entry.text_length() > 0;
        entry.set_secondary_icon_name(clear.then_some("edit-clear-symbolic"));
        entry.set_icon_tooltip_text(
            gtk::EntryIconPosition::Secondary,
            clear.then(|| tr("Clear")).as_deref(),
        );
    });
    let actions = gio::SimpleActionGroup::new();
    let recent = gio::SimpleAction::new("recent", Some(glib::VariantTy::STRING));
    let weak = entry.downgrade();
    recent.connect_activate(move |_, text| {
        let text = text.and_then(|text| text.get::<String>());
        if let Some((entry, text)) = weak.upgrade().zip(text) {
            entry.set_text(&to_field(&text));
            entry.set_position(-1);
        }
    });
    actions.add_action(&recent);
    let clear = gio::SimpleAction::new("clear-recent", None);
    let weak = Rc::downgrade(search);
    clear.connect_activate(move |_, _| {
        if let Some(search) = weak.upgrade() {
            search.recent.borrow_mut().clear();
            search.show_recent();
        }
    });
    actions.add_action(&clear);
    entry.insert_action_group("search", Some(&actions));
    let extra = gio::Menu::new();
    extra.append_submenu(Some(&tr("Recent Searches")), &search.menu);
    entry.set_extra_menu(Some(&extra));
    let menu = search.menu.clone();
    entry.connect_icon_press(move |entry, icon| {
        if icon == gtk::EntryIconPosition::Primary {
            let area = entry.icon_area(icon);
            let at = (area.x() + area.width() / 2, area.y() + area.height());
            item_menu::open(entry, &menu, Some((at.0.into(), at.1.into())));
        } else {
            entry.set_text("");
            entry.grab_focus();
        }
    });
    search.show_recent();
    entry
}

/// The Find & Replace bar of a document window, under the header bar,
/// with Replace on a second row and the options in the menu of the gear.
pub struct FindWindow {
    window: gtk::SearchBar,
    find: gtk::Entry,
    replace: gtk::Entry,
    replace_row: gtk::Box,
    /// The choices of the gear: Find or Find & Replace, Match Case and
    /// Whole Words.
    view: gio::SimpleAction,
    match_case: gio::SimpleAction,
    whole_words: gio::SimpleAction,
    status: gtk::Label,
    /// What the last count found, to say which one is selected.
    found: RefCell<Vec<Hit>>,
    search: Rc<Search>,
    editor: EditorOf,
    updating: Cell<bool>,
    /// Whether the replacement was the last field with the focus, where
    /// the tabs and line breaks of the menu go.
    into_replace: Cell<bool>,
}

/// The menu of the gear of the bar.
fn options_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let sections: [&[(String, &str)]; 4] = [
        &[
            (tr("Find"), "find.view::find"),
            (tr("Find & Replace"), "find.view::replace"),
        ],
        &[
            (tr("Match Case"), "find.match-case"),
            (tr("Whole Words"), "find.whole-words"),
        ],
        // Tabs and line breaks cannot be typed in a field, so the menu
        // inserts them, as the Insert menu of Pages does (TXT-12).
        &[
            (tr("Insert _Tab"), "find.insert-tab"),
            (tr("Insert _Line Break"), "find.insert-line-break"),
        ],
        &[(tr("Show All Results in the Sidebar"), "win.search")],
    ];
    for items in sections {
        let section = gio::Menu::new();
        for (label, action) in items {
            section.append(Some(label), Some(action));
        }
        menu.append_section(None, &section);
    }
    menu
}

impl FindWindow {
    /// The bar, for the editor of a document window.
    pub fn new(editor: EditorOf, search: Rc<Search>) -> Rc<Self> {
        let find = search_field(&search, &tr("Find in document…"));
        let replace = gtk::Entry::builder()
            .placeholder_text(tr("Replace with…"))
            .hexpand(true)
            .width_chars(6)
            .build();
        labelled(&replace, &tr("Replace"));
        let button = |label: &str| {
            gtk::Button::builder()
                .label(label)
                .use_underline(true)
                .build()
        };
        let replace_all = button(&tr("Replace _All"));
        let replace_one = button(&tr("_Replace"));
        let replace_find = button(&tr("Replace and _Find"));
        let icon = |name: &str, label: &str| {
            let button = gtk::Button::builder()
                .icon_name(name)
                .tooltip_text(label)
                .css_classes(["flat"])
                .build();
            labelled(&button, label);
            button
        };
        let previous = icon("go-up-symbolic", &tr("Previous"));
        let next = icon("go-down-symbolic", &tr("Next"));
        let close = icon("window-close-symbolic", &tr("Close"));
        let options = gtk::MenuButton::builder()
            .icon_name("emblem-system-symbolic")
            .menu_model(&options_menu())
            .tooltip_text(tr("Find Options"))
            .css_classes(["flat"])
            .build();
        labelled(&options, &tr("Find Options"));
        let status = gtk::Label::builder()
            // It gives way in a narrow window (GNM-01).
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["dim-label", "numeric"])
            .build();
        status.set_accessible_role(gtk::AccessibleRole::Status);

        let find_row = gtk::Box::builder().spacing(6).build();
        find_row.append(&find);
        find_row.append(&status);
        find_row.append(&previous);
        find_row.append(&next);
        find_row.append(&options);
        find_row.append(&close);
        let replace_row = gtk::Box::builder().spacing(6).visible(false).build();
        replace_row.append(&replace);
        replace_row.append(&replace_one);
        replace_row.append(&replace_find);
        replace_row.append(&replace_all);
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .build();
        content.append(&find_row);
        content.append(&replace_row);
        let clamp = adw::Clamp::builder()
            .maximum_size(650)
            .hexpand(true)
            .child(&content)
            .build();
        let window = gtk::SearchBar::builder().child(&clamp).build();
        labelled(&window, &tr("Find & Replace"));
        window.connect_entry(&find);
        // A closed bar takes no room, not even the width of its fields,
        // so that the window can be narrow (GNM-01).
        window.set_visible(false);
        window.connect_search_mode_enabled_notify(|bar| {
            bar.set_visible(bar.is_search_mode());
        });
        // The fields are plain entries, which the search bar does not close
        // on Escape by itself, so Escape in either of them closes it.
        let escape = gtk::EventControllerKey::new();
        {
            let window = window.downgrade();
            escape.connect_key_pressed(move |_, key, _, state| {
                if key == gtk::gdk::Key::Escape
                    && !state.intersects(
                        gtk::gdk::ModifierType::CONTROL_MASK
                            | gtk::gdk::ModifierType::SHIFT_MASK
                            | gtk::gdk::ModifierType::ALT_MASK,
                    )
                    && let Some(window) = window.upgrade()
                {
                    window.set_search_mode(false);
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
        }
        clamp.add_controller(escape);

        let choice = |name: &str, state: glib::Variant| {
            let kind = Some(state.type_()).filter(|kind| *kind == glib::VariantTy::STRING);
            gio::SimpleAction::new_stateful(name, kind, &state)
        };
        let this = Rc::new(Self {
            window,
            find,
            replace,
            replace_row,
            view: choice("view", "find".to_variant()),
            match_case: choice("match-case", false.to_variant()),
            whole_words: choice("whole-words", false.to_variant()),
            status,
            found: RefCell::default(),
            search,
            editor,
            updating: Cell::new(false),
            into_replace: Cell::new(false),
        });
        for (entry, replace) in [(&this.find, false), (&this.replace, true)] {
            let focus = gtk::EventControllerFocus::new();
            let weak = Rc::downgrade(&this);
            focus.connect_enter(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.into_replace.set(replace);
                }
            });
            entry.add_controller(focus);
        }
        let actions = gio::SimpleActionGroup::new();
        for (name, sign) in [
            ("insert-tab", TAB_SIGN),
            ("insert-line-break", LINE_BREAK_SIGN),
        ] {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(&this);
            action.connect_activate(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.insert_sign(sign);
                }
            });
            actions.add_action(&action);
        }
        let weak = Rc::downgrade(&this);
        this.view.connect_change_state(move |_, state| {
            let replace = state.and_then(|state| state.str()) == Some("replace");
            if let Some(this) = weak.upgrade() {
                this.show_replace(replace);
            }
        });
        actions.add_action(&this.view);
        for option in [&this.match_case, &this.whole_words] {
            let weak = Rc::downgrade(&this);
            option.connect_change_state(move |option, state| {
                if let Some((this, state)) = weak.upgrade().zip(state) {
                    option.set_state(state);
                    this.store();
                    this.count();
                }
            });
            actions.add_action(option);
        }
        this.window.insert_action_group("find", Some(&actions));
        for entry in [&this.find, &this.replace] {
            let weak = Rc::downgrade(&this);
            entry.connect_changed(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.store();
                    this.count();
                }
            });
        }
        let weak = Rc::downgrade(&this);
        this.find.connect_activate(move |_| {
            if let Some(this) = weak.upgrade() {
                this.go(false);
            }
        });
        let weak = Rc::downgrade(&this);
        this.replace.connect_activate(move |_| {
            if let Some(this) = weak.upgrade() {
                this.replace_selected();
                this.go(false);
            }
        });
        // Back to the text when the bar closes.
        let weak = Rc::downgrade(&this);
        this.window.connect_search_mode_enabled_notify(move |bar| {
            if let (false, Some(this)) = (bar.is_search_mode(), weak.upgrade())
                && let Some(editor) = (this.editor)()
            {
                editor.focus();
            }
        });
        let connect = |button: &gtk::Button, run: fn(&FindWindow)| {
            let weak = Rc::downgrade(&this);
            button.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    run(&this);
                }
            });
        };
        connect(&close, |this| this.window.set_search_mode(false));
        connect(&next, |this| this.go(false));
        connect(&previous, |this| this.go(true));
        connect(&replace_one, |this| {
            this.replace_selected();
        });
        connect(&replace_find, |this| {
            this.replace_selected();
            this.go(false);
        });
        connect(&replace_all, FindWindow::replace_everything);
        this
    }

    /// The bar, to put under the header bar.
    pub fn widget(&self) -> &gtk::SearchBar {
        &self.window
    }

    /// The query that the fields set.
    fn query(&self) -> Query {
        let on = |choice: &gio::SimpleAction| choice.state().and_then(|s| s.get()) == Some(true);
        Query {
            text: from_field(&self.find.text()),
            match_case: on(&self.match_case),
            whole_words: on(&self.whole_words),
        }
    }

    /// Shows the replacement, or only what to find.
    fn show_replace(&self, replace: bool) {
        let view = if replace { "replace" } else { "find" };
        self.view.set_state(&view.to_variant());
        self.replace_row.set_visible(replace);
        let field = if replace { &self.replace } else { &self.find };
        field.grab_focus();
    }

    /// Puts the sign of a tab or of a line break in the field last used.
    fn insert_sign(&self, sign: char) {
        let entry = if self.into_replace.get() && self.replace_row.is_visible() {
            &self.replace
        } else {
            &self.find
        };
        let mut at = entry.position();
        entry.insert_text(&sign.to_string(), &mut at);
        entry.grab_focus_without_selecting();
        entry.set_position(at);
    }

    /// Keeps what the fields say in the search of the window.
    fn store(&self) {
        if self.updating.get() {
            return;
        }
        *self.search.query.borrow_mut() = self.query();
        *self.search.replacement.borrow_mut() = from_field(&self.replace.text());
    }

    /// Counts the matches again, as the document changed, while the bar
    /// shows: a replacement, an edit or Undo changes how many there are.
    pub fn document_changed(&self) {
        if self.window.is_search_mode() {
            self.count();
        }
    }

    /// Counts the matches of the document.
    fn count(&self) {
        let found = (self.editor)().map(|editor| editor.find(&self.search.query.borrow()));
        *self.found.borrow_mut() = found.unwrap_or_default();
        self.show_place();
    }

    /// Says which match is selected and how many there are, as mockup 70
    /// does, or how many there are when none is.
    pub fn show_place(&self) {
        if !self.window.is_search_mode() {
            return;
        }
        let found = self.found.borrow();
        let place = (self.editor)().map(|editor| editor.search_place());
        let at = found
            .iter()
            .position(|hit| Some((hit.start, hit.end)) == place);
        self.status.set_label(&match at {
            _ if self.search.query.borrow().text.is_empty() => String::new(),
            Some(at) => tr("{n} of {count}")
                .replace("{n}", &crate::document_controls::grouped(at + 1))
                .replace("{count}", &crate::document_controls::grouped(found.len())),
            None => found_label(found.len()),
        });
    }

    /// Shows the bar with the search of the window, and the keyboard in
    /// the field to find.
    pub fn present(&self) {
        self.updating.set(true);
        let query = self.search.query.borrow().clone();
        let shown = to_field(&query.text);
        if self.find.text() != shown {
            self.find.set_text(&shown);
        }
        let replacement = self.search.replacement.borrow().clone();
        let replacement = to_field(&replacement);
        if self.replace.text() != replacement {
            self.replace.set_text(&replacement);
        }
        self.match_case.set_state(&query.match_case.to_variant());
        self.whole_words.set_state(&query.whole_words.to_variant());
        self.updating.set(false);
        self.window.set_search_mode(true);
        self.count();
        self.find.grab_focus();
    }

    /// Shows the bar with its replacement, as Ctrl+H does in GNOME.
    pub fn present_replace(&self) {
        self.present();
        self.show_replace(true);
    }

    /// Goes to the next match, or the previous one.
    fn go(&self, backwards: bool) {
        let Some(editor) = (self.editor)() else {
            return;
        };
        self.store();
        let text = self.search.query.borrow().text.clone();
        self.search.remember(&text);
        if !find_next(&editor, &self.search, backwards) {
            self.status.set_label(&found_label(0));
        }
    }

    /// Replaces the selection when it is a match.
    fn replace_selected(&self) {
        let Some(editor) = (self.editor)() else {
            return;
        };
        self.store();
        let query = self.search.query.borrow().clone();
        if let Some(found) = selected_match(&editor, &query) {
            editor.replace_found(&found, &from_field(&self.replace.text()));
        }
    }

    fn replace_everything(&self) {
        let Some(editor) = (self.editor)() else {
            return;
        };
        self.store();
        let query = self.search.query.borrow().clone();
        let count = editor.replace_all(&query, &from_field(&self.replace.text()));
        self.status.set_label(&if count == 0 {
            found_label(0)
        } else {
            replaced_label(count)
        });
    }
}

/// How many matches there are, in the words of Pages 15.4: "11 found",
/// or "Not Found".
pub fn found_label(count: usize) -> String {
    if count == 0 {
        tr("Not Found")
    } else {
        trn("{n} found", "{n} found", count as u64)
            .replace("{n}", &crate::document_controls::grouped(count))
    }
}

/// How many matches Replace All replaced, as Pages 15.4 says it.
pub fn replaced_label(count: usize) -> String {
    trn("{n} replaced", "{n} replaced", count as u64)
        .replace("{n}", &crate::document_controls::grouped(count))
}

/// The Search sidebar (TXT-13).
pub struct SearchSidebar {
    root: gtk::Box,
    entry: gtk::Entry,
    match_case: gtk::CheckButton,
    whole_words: gtk::CheckButton,
    results: gtk::ListBox,
    /// What the list shows with no results.
    nothing: gtk::Label,
    found: RefCell<Vec<Hit>>,
    /// The page, the sheet or the slide of each result, which the list
    /// writes over the first one of each.
    places: RefCell<Vec<Option<String>>>,
    search: Rc<Search>,
    editor: EditorOf,
    /// Whether the sidebar shows, so that it searches again when the
    /// document changes.
    shown: Cell<bool>,
    /// The search to come when the typing rests.
    due: RefCell<Option<glib::SourceId>>,
}

impl SearchSidebar {
    /// The sidebar of a document window.
    pub fn new(editor: EditorOf, search: Rc<Search>) -> Rc<Self> {
        let entry = search_field(&search, &tr("Search"));
        let check = |label: &str| {
            gtk::CheckButton::builder()
                .label(label)
                .css_classes(["caption"])
                .build()
        };
        let match_case = check(&tr("Match Case"));
        let whole_words = check(&tr("Whole Words"));
        // One under the other where the words are long.
        let options = adw::WrapBox::builder().child_spacing(6).build();
        options.append(&match_case);
        options.append(&whole_words);
        let results = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::Single)
            .css_classes(["navigation-sidebar"])
            .build();
        labelled(&results, &tr("Search Results"));
        let nothing = gtk::Label::builder()
            .label(tr("No Results"))
            .margin_top(12)
            .css_classes(["dim-label"])
            .build();
        results.set_placeholder(Some(&nothing));
        let scroll = gtk::ScrolledWindow::builder()
            .child(&results)
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        let top = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .margin_top(6)
            .margin_start(9)
            .margin_end(9)
            .build();
        top.append(&entry);
        top.append(&options);
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .width_request(240)
            .build();
        root.append(&top);
        root.append(&scroll);

        let this = Rc::new(Self {
            root,
            entry,
            match_case,
            whole_words,
            results,
            nothing,
            found: RefCell::default(),
            places: RefCell::default(),
            search,
            editor,
            shown: Cell::new(false),
            due: RefCell::default(),
        });
        let weak = Rc::downgrade(&this);
        this.results.set_header_func(move |row, _| {
            if let Some(this) = weak.upgrade() {
                let heading = comments_page::heading_over(&this.places.borrow(), row);
                // Over the text of the rows.
                heading.iter().for_each(|label| label.set_margin_start(14));
                row.set_header(heading.as_ref());
            }
        });
        let weak = Rc::downgrade(&this);
        this.entry.connect_changed(move |_| {
            let Some(this) = weak.upgrade() else { return };
            let weak = Rc::downgrade(&this);
            let due = glib::timeout_add_local_once(TYPING, move || {
                if let Some(this) = weak.upgrade() {
                    this.due.take();
                    this.run();
                }
            });
            if let Some(before) = this.due.replace(Some(due)) {
                before.remove();
            }
        });
        let weak = Rc::downgrade(&this);
        this.entry.connect_activate(move |entry| {
            if let Some(this) = weak.upgrade() {
                this.run();
                this.search.remember(&from_field(&entry.text()));
                if let Some(row) = this.results.row_at_index(0) {
                    this.results.select_row(Some(&row));
                }
            }
        });
        for option in [&this.match_case, &this.whole_words] {
            let weak = Rc::downgrade(&this);
            option.connect_toggled(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.run();
                }
            });
        }
        let weak = Rc::downgrade(&this);
        this.results.connect_row_selected(move |_, row| {
            let (Some(this), Some(row)) = (weak.upgrade(), row) else {
                return;
            };
            let found = this.found.borrow().get(row.index() as usize).cloned();
            if let (Some(found), Some(editor)) = (found, (this.editor)()) {
                this.search.remember(&this.search.query.borrow().text);
                editor.select_found(&found);
            }
        });
        this
    }

    /// The widget to put at the side of the window.
    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// Shows or hides the sidebar, with the search of the window and the
    /// keyboard in its field.
    pub fn set_shown(&self, shown: bool) {
        self.shown.set(shown);
        if shown {
            let query = self.search.query.borrow().clone();
            self.entry.set_text(&to_field(&query.text));
            self.match_case.set_active(query.match_case);
            self.whole_words.set_active(query.whole_words);
            self.run();
            self.entry.grab_focus();
        }
    }

    /// Searches again, as the document changed.
    pub fn document_changed(&self) {
        if self.shown.get() {
            self.run();
        }
    }

    /// Lists the matches under their pages, sheets or slides.
    fn run(&self) {
        if let Some(due) = self.due.take() {
            due.remove();
        }
        let query = Query {
            text: from_field(&self.entry.text()),
            match_case: self.match_case.is_active(),
            whole_words: self.whole_words.is_active(),
        };
        let Some(editor) = (self.editor)() else {
            return;
        };
        let found = editor.find(&query);
        let count = found.len();
        // The body comes first in a search, whatever its pages.
        let mut found: Vec<_> = found
            .into_iter()
            .take(MAX_RESULTS)
            .map(|hit| (editor.page_of(&hit), hit))
            .collect();
        found.sort_by_key(|(page, _)| page.unwrap_or(usize::MAX));
        let places = found
            .iter()
            .map(|(page, _)| page.map(|page| editor.page_name(page)));
        *self.places.borrow_mut() = places.collect();
        self.results.remove_all();
        self.nothing.set_visible(!query.text.is_empty());
        // A table is computed once for all of its rows here.
        let _work = desk_model::table::share_work();
        for (_, hit) in &found {
            let (Match::Text(desk_model::Found { range, .. })
            | Match::Cell { range, .. }
            | Match::Chart { range, .. }
            | Match::Notes { range, .. }
            | Match::Comment { range, .. }) = &hit.what;
            let (words, around) = excerpt(&editor.text_of(&hit.what), range.clone());
            let row = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .margin_top(6)
                .margin_bottom(6)
                .build();
            let line = |text: &str, classes: &[&str]| {
                gtk::Label::builder()
                    .label(text)
                    .xalign(0.0)
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .css_classes(classes)
                    .build()
            };
            row.append(&line(&words, &[]));
            let second = editor.holder_name(&hit.what).unwrap_or(around);
            if !second.is_empty() {
                row.append(&line(&second, &["dim-label", "caption"]));
            }
            self.results.append(&row);
        }
        *self.found.borrow_mut() = found.into_iter().map(|(_, hit)| hit).collect();
        // Find Next goes on from this search.
        if !query.text.is_empty() {
            let said = trn("{n} match", "{n} matches", count as u64);
            crate::editing::say(&self.results, &said.replace("{n}", &count.to_string()));
            *self.search.query.borrow_mut() = query;
        }
    }
}

/// What the bar and the sidebar say in a test.
#[cfg(test)]
impl FindWindow {
    pub(crate) fn said(&self) -> String {
        self.status.label().into()
    }
}

#[cfg(test)]
impl SearchSidebar {
    /// The heading and the lines of each result.
    pub(crate) fn listed(&self) -> Vec<Vec<String>> {
        let label = |w: gtk::Widget| w.downcast::<gtk::Label>().map(|l| l.label().to_string());
        let rows = (0..).map_while(|at| self.results.row_at_index(at));
        rows.map(|row| {
            let lines = row.child().unwrap();
            let next = |line: &gtk::Widget| line.next_sibling();
            let lines = std::iter::successors(lines.first_child(), next);
            row.header()
                .into_iter()
                .chain(lines)
                .filter_map(|w| label(w).ok())
                .collect()
        })
        .collect()
    }

    pub(crate) fn choose(&self, at: i32) {
        self.results
            .select_row(self.results.row_at_index(at).as_ref());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn txt_12_next_and_previous_go_round() {
        let hit = |rank: usize, index: usize, start: usize, end: usize| Hit {
            what: Match::Notes {
                slide: 0,
                range: start..end,
            },
            page: None,
            start: (rank, index, start),
            end: (rank, index, end),
        };
        let all = [
            hit(0, 0, 2, 4),
            hit(0, 0, 8, 10),
            hit(0, 3, 0, 2),
            hit(1, 0, 0, 2),
        ];
        let at = |hit: &Hit| (hit.start, hit.end);
        let next = |from, backwards| next_match(&all, from, backwards);
        // From the cursor at the start.
        assert_eq!(next(((0, 0, 0), (0, 0, 0)), false), Some(&all[0]));
        // From a match, the next one.
        assert_eq!(next(at(&all[0]), false), Some(&all[1]));
        // From the last, round to the first.
        assert_eq!(next(at(&all[3]), false), Some(&all[0]));
        assert_eq!(next(at(&all[1]), true), Some(&all[0]));
        assert_eq!(next(at(&all[0]), true), Some(&all[3]));
        assert_eq!(next_match(&[], ((0, 0, 0), (0, 0, 0)), false), None);
        // A match in a note comes after those in the body, even at the
        // first paragraph of the note.
        assert_eq!(next(at(&all[2]), false), Some(&all[3]));
        assert_eq!(next(((1, 0, 0), (1, 0, 0)), true), Some(&all[2]));
    }

    #[test]
    fn txt_13_a_result_shows_the_words_around_it() {
        let text = "In this year the cost of logistics fell after the change of carrier, by 12%.";
        let at = text.find("cost").unwrap();
        let (words, after) = excerpt(text, at..at + 4);
        assert_eq!(words, "year the cost of logistics");
        assert_eq!(after, "…fell after the change of carrier, by 12%.");
        // At the end of the text, what comes before is what is left.
        let at = text.find("12").unwrap();
        let (words, before) = excerpt(text, at..at + 2);
        assert_eq!(words, "carrier, by 12%.");
        assert!(before.starts_with('…') && before.ends_with("the change of"));
        assert!(before.chars().count() <= CONTEXT + 1);
        // A short text is all there, on one line.
        let short = format!("a\tcat{LINE_BREAK}b");
        assert_eq!(excerpt(&short, 2..5), ("a cat b".into(), String::new()));
        // A long word is not cut, nor a letter of several bytes.
        let long = "é".repeat(50) + " cat";
        assert_eq!(excerpt(&long, 40..42).0, "é".repeat(30));
        assert_eq!(excerpt("", 0..0), (String::new(), String::new()));
    }

    #[test]
    fn txt_12_the_count_says_how_many_were_found_and_replaced() {
        assert_eq!(found_label(0), "Not Found");
        assert_eq!(found_label(1), "1 found");
        assert_eq!(found_label(11), "11 found");
        assert_eq!(replaced_label(10), "10 replaced");
        assert_eq!(found_label(12345), "12,345 found");
    }

    #[test]
    fn txt_13_recent_searches_keep_ten() {
        let search = Search::default();
        for n in 0..12 {
            search.remember(&n.to_string());
        }
        search.remember("5");
        let recent = search.recent.borrow();
        assert_eq!(recent.len(), RECENT);
        assert_eq!(recent[0], "5");
        assert_eq!(recent.iter().filter(|t| *t == "5").count(), 1);
    }

    #[test]
    fn txt_12_the_fields_show_tabs_and_line_breaks_as_signs() {
        let text = format!("a\tb{LINE_BREAK}c");
        assert_eq!(to_field(&text), "a⇥b↵c");
        assert_eq!(from_field(&to_field(&text)), text);
    }

    /// B-261, the survey of Pages (PS-0865): Return in the field of the
    /// replacement replaces the match selected and goes to the next.
    #[test]
    fn b261_return_in_the_replacement_replaces_and_goes_on() {
        crate::with_gtk(|| {
            let mut document = desk_model::Document::new_word_processing();
            document
                .transact("Text", |edit| {
                    let start = edit.document().start();
                    edit.insert_text(start, "a cat, a cat").map(|_| ())
                })
                .unwrap();
            let view = crate::view::DocumentView::new();
            let editor = crate::editing::TextEditor::new(&view, document);
            let shown = editor.clone();
            let bar = FindWindow::new(Rc::new(move || Some(shown.clone())), Rc::default());
            let text = || editor.document().body().get(0).unwrap().text();
            let selected = || {
                let (from, to) = editor.selection().ordered();
                (from.offset, to.offset)
            };
            bar.present_replace();
            bar.find.set_text("cat");
            bar.replace.set_text("dog");
            bar.find.emit_by_name::<()>("activate", &[]);
            assert_eq!(selected(), (2, 5));
            bar.replace.emit_by_name::<()>("activate", &[]);
            assert_eq!((text().as_str(), selected()), ("a dog, a cat", (9, 12)));
            bar.replace.emit_by_name::<()>("activate", &[]);
            assert_eq!(text(), "a dog, a dog");
        });
    }
}
