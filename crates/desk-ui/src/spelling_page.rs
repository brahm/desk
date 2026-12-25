// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Spelling and Grammar page of the sidebar (TXT-10, TXT-11, W151, T177,
//! S161): the mistake at the selection, what is wrong with it and how to fix
//! it, with the actions of the Spelling window of the Mac, the language to
//! check by and Check Grammar, as mockup writer/417 draws them.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::formatting::{EditorOf, labelled};
use crate::i18n::tr;
use crate::rows::{ComboRow, Group, SwitchRow};
use crate::spelling::{self, Mistake, MistakeKind};

/// The buttons of the page, in the order of the mockup.
struct Buttons {
    change: gtk::Button,
    next: gtk::Button,
    guess: gtk::Button,
    ignore: gtk::Button,
    learn: gtk::Button,
    forget: gtk::Button,
}

/// The Spelling and Grammar page of a document window.
pub struct SpellingPage {
    root: gtk::ScrolledWindow,
    description: gtk::Label,
    entry: gtk::Entry,
    guesses: gtk::ListBox,
    buttons: Buttons,
    /// The mistake shown, and the text of its paragraph.
    shown: RefCell<Option<(Mistake, String)>>,
    /// The guesses listed.
    suggestions: RefCell<Vec<String>>,
    editor: EditorOf,
}

impl SpellingPage {
    /// The page, for the editor of a document window.
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let description = gtk::Label::builder().xalign(0.0).wrap(true).build();
        description.set_accessible_role(gtk::AccessibleRole::Status);
        let entry = gtk::Entry::new();
        labelled(&entry, &tr("Correction"));
        // A click on a guess marks it and puts it in the field, and two
        // clicks or Return change the text too.
        let guesses = gtk::ListBox::builder()
            .css_classes(["boxed-list", "desk-guesses"])
            .activate_on_single_click(false)
            .build();
        labelled(&guesses, &tr("Guesses"));

        let actions = gtk::Grid::builder()
            .column_spacing(6)
            .row_spacing(6)
            .column_homogeneous(true)
            .build();
        let button = |label: &str, column: i32, row: i32| {
            let button = gtk::Button::builder()
                .label(label)
                .use_underline(true)
                .build();
            actions.attach(&button, column, row, 1, 1);
            button
        };
        let buttons = Buttons {
            change: button(&tr("_Change"), 0, 0),
            next: button(&tr("_Find Next"), 1, 0),
            guess: button(&tr("_Guess"), 0, 1),
            ignore: button(&tr("_Ignore"), 1, 1),
            learn: button(&tr("_Learn"), 0, 2),
            forget: button(&tr("F_orget"), 1, 2),
        };
        buttons.change.add_css_class("suggested-action");

        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(10)
            .margin_end(10)
            .build();
        content.append(&description);
        content.append(&entry);
        content.append(&guesses);
        content.append(&actions);
        content.append(&*options());
        let root = gtk::ScrolledWindow::builder()
            .child(&content)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build();

        let this = Rc::new(Self {
            root,
            description,
            entry,
            guesses,
            buttons,
            shown: RefCell::new(None),
            suggestions: RefCell::default(),
            editor,
        });
        this.connect();
        this
    }

    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.guesses.connect_row_selected(move |guesses, row| {
            let Some(this) = weak.upgrade() else { return };
            let chosen = row.map(gtk::ListBoxRow::index);
            for index in 0.. {
                let Some(row) = guesses.row_at_index(index) else {
                    break;
                };
                if let Some(mark) = row.child().and_then(|child| child.last_child()) {
                    mark.set_visible(chosen == Some(index));
                }
            }
            let guess =
                chosen.and_then(|index| this.suggestions.borrow().get(index as usize).cloned());
            if let Some(guess) = guess {
                this.entry.set_text(&guess);
            }
        });
        let weak = Rc::downgrade(self);
        self.guesses.connect_row_activated(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.change();
            }
        });
        let weak = Rc::downgrade(self);
        self.entry.connect_activate(move |_| {
            if let Some(this) = weak.upgrade() {
                this.change();
            }
        });
        let weak = Rc::downgrade(self);
        self.entry.connect_changed(move |_| {
            if let Some(this) = weak.upgrade() {
                this.show_word_buttons();
            }
        });
        let connect = |button: &gtk::Button, run: fn(&Self)| {
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    run(&this);
                }
            });
        };
        connect(&self.buttons.change, Self::change);
        connect(&self.buttons.next, Self::find_next);
        connect(&self.buttons.guess, Self::guess);
        connect(&self.buttons.ignore, |this| {
            if let Some(word) = this.misspelled() {
                spelling::ignore(&word);
            }
            this.refresh_marks();
            this.find_next();
        });
        connect(&self.buttons.learn, |this| {
            if let Some(word) = this.misspelled() {
                spelling::learn(&word);
            }
            this.refresh_marks();
            this.find_next();
        });
        connect(&self.buttons.forget, |this| {
            spelling::forget(&this.entry.text());
            this.show_word_buttons();
            this.refresh_marks();
        });
    }

    fn refresh_marks(&self) {
        if let Some(editor) = (self.editor)() {
            editor.update_squiggles();
        }
    }

    /// The page, to put in the sidebar.
    pub fn widget(&self) -> &gtk::ScrolledWindow {
        &self.root
    }

    /// Shows the mistake at the selection, or the next.
    pub fn present(&self) {
        let grammar = crate::preferences::get().proofread;
        let Some(editor) = (self.editor)() else {
            return;
        };
        match editor.selected_mistake(true, grammar) {
            Some(found) => self.show(Some(found)),
            None => self.find_next(),
        }
    }

    fn find_next(&self) {
        let Some(editor) = (self.editor)() else {
            return;
        };
        let found = editor.next_mistake(true, crate::preferences::get().proofread);
        self.show(found);
    }

    /// Puts the correction in place of the mistake shown, while it is still
    /// what is selected, and goes to the next one.
    fn change(&self) {
        let Some(editor) = (self.editor)() else {
            return;
        };
        let grammar = crate::preferences::get().proofread;
        let shown = self.shown.borrow().clone();
        if shown.is_some() && editor.selected_mistake(true, grammar) == shown {
            editor.correct(&self.entry.text());
        }
        self.find_next();
    }

    /// Lists the guesses for what the field has, which may be another word
    /// than that of the text.
    fn guess(&self) {
        let language = match self.shown.borrow().as_ref().map(|(m, _)| &m.kind) {
            Some(MistakeKind::Spelling { language }) => language.clone(),
            _ => spelling::language_now(),
        };
        let word = self.entry.text();
        let guesses = desk_lang::speller(&language)
            .map(|speller| speller.suggest(word.trim()))
            .unwrap_or_default();
        self.list(guesses);
    }

    /// The word of the mistake shown, when it is one of spelling.
    fn misspelled(&self) -> Option<String> {
        let shown = self.shown.borrow();
        let (mistake, text) = shown.as_ref()?;
        matches!(mistake.kind, MistakeKind::Spelling { .. })
            .then(|| text[mistake.range.clone()].to_owned())
    }

    /// Turns on Guess for a field with text, and Forget for a word that
    /// Desk learned.
    fn show_word_buttons(&self) {
        let word = self.entry.text();
        self.buttons.guess.set_sensitive(!word.trim().is_empty());
        self.buttons
            .forget
            .set_sensitive(spelling::is_learned(&word));
    }

    /// Lists guesses, with none chosen.
    fn list(&self, guesses: Vec<String>) {
        *self.suggestions.borrow_mut() = Vec::new();
        self.guesses.remove_all();
        for guess in &guesses {
            let row = gtk::Box::builder()
                .margin_top(12)
                .margin_bottom(12)
                .margin_start(12)
                .margin_end(12)
                .build();
            let text = if guess.is_empty() {
                tr("(Delete)")
            } else {
                guess.clone()
            };
            row.append(
                &gtk::Label::builder()
                    .label(text)
                    .xalign(0.0)
                    .hexpand(true)
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .build(),
            );
            row.append(
                &gtk::Image::builder()
                    .icon_name("object-select-symbolic")
                    .visible(false)
                    .build(),
            );
            self.guesses.append(&row);
        }
        self.guesses.set_visible(!guesses.is_empty());
        *self.suggestions.borrow_mut() = guesses;
    }

    /// Shows a mistake, or that there are none.
    fn show(&self, found: Option<(Mistake, String)>) {
        let spelling = found
            .as_ref()
            .is_some_and(|(m, _)| matches!(m.kind, MistakeKind::Spelling { .. }));
        self.buttons.change.set_sensitive(found.is_some());
        self.buttons.ignore.set_sensitive(found.is_some());
        self.buttons.learn.set_sensitive(spelling);
        let (description, word, guesses) = match &found {
            Some((mistake, text)) => {
                let word = &text[mistake.range.clone()];
                let description = if spelling {
                    tr("“{word}” is not in the dictionary").replace("{word}", word)
                } else {
                    mistake.description()
                };
                (description, word.to_owned(), mistake.suggestions(text))
            }
            None => (tr("No mistakes found"), String::new(), Vec::new()),
        };
        self.description.set_label(&description);
        self.entry.set_text(&word);
        self.list(guesses);
        // The likeliest guess is the one that Change takes.
        self.guesses
            .select_row(self.guesses.row_at_index(0).as_ref());
        self.show_word_buttons();
        *self.shown.borrow_mut() = found;
    }
}

#[cfg(test)]
impl SpellingPage {
    /// The correction that Change would make.
    pub fn word(&self) -> String {
        self.entry.text().to_string()
    }

    /// Whether the page says something of a word.
    pub fn says(&self, word: &str) -> bool {
        self.description.label().contains(word)
    }

    /// Presses the button of a label, in English.
    pub fn press(&self, label: &str) {
        let Buttons {
            change,
            next,
            guess,
            ignore,
            learn,
            forget,
        } = &self.buttons;
        let all = [change, next, guess, ignore, learn, forget];
        let named = |button: &&&gtk::Button| {
            let text = button.label().unwrap_or_default();
            text.replace('_', "") == tr(label)
        };
        all.iter().find(named).unwrap().emit_clicked();
    }
}

/// The place in the list of languages of the one chosen, after Automatic.
fn place(tags: &[String], preferences: &crate::preferences::Preferences) -> u32 {
    let chosen = preferences.spelling_language.as_ref();
    let found = chosen.and_then(|chosen| tags.iter().position(|tag| tag == chosen));
    found.map_or(0, |i| i as u32 + 1)
}

/// The rows under the buttons: the language to check by, Automatic for that
/// of each text, and Check Grammar. Both are preferences, which the marks of
/// the document follow.
fn options() -> Group {
    let current = crate::preferences::get();
    let tags = desk_lang::installed(desk_lang::Kind::Spelling);
    let mut names = vec![tr("Automatic")];
    names.extend(tags.iter().map(|tag| crate::effects::language_name(tag)));
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let language = ComboRow::builder()
        .title(tr("Language"))
        .model(&gtk::StringList::new(&names))
        .selected(place(&tags, &current))
        .build();
    let grammar = SwitchRow::builder()
        .title(tr("Check Grammar"))
        .active(current.proofread)
        .build();
    language.connect_selected_notify({
        let tags = tags.clone();
        move |row| {
            let chosen = (row.selected() as usize).checked_sub(1);
            let chosen = chosen.and_then(|i| tags.get(i).cloned());
            if crate::preferences::spelling_language() != chosen {
                crate::preferences::change(|p| p.spelling_language = chosen);
            }
        }
    });
    grammar.connect_active_notify(|row| {
        if crate::preferences::get().proofread != row.is_active() {
            crate::preferences::change(|p| p.proofread = row.is_active());
        }
    });
    let group = Group::new();
    group.add(&language);
    group.add(&grammar);
    // Another window, or Check Grammar While Typing, changes them too.
    let (language, grammar) = (language.downgrade(), grammar.downgrade());
    crate::preferences::connect_changed(move |p| {
        if let (Some(language), Some(grammar)) = (language.upgrade(), grammar.upgrade()) {
            language.set_selected(place(&tags, p));
            grammar.set_active(p.proofread);
        }
    });
    group
}
