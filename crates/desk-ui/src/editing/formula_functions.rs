// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The functions put in the formula being edited: from the pane beside it,
//! from the suggestions under the editor or typed, each with its arguments to
//! fill (T104, T104-functions-browser).

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::table::{
    FUNCTIONS, FunctionInfo, Writing, after_comma, before_close, blanks, call, function,
    function_at, typed_name,
};
use gtk::{gdk, gio, glib};

use super::TextEditor;
use super::formula::FormulaEditor;
use crate::formula_field::Token;
use crate::function_words::{order, summary};
use crate::i18n::tr;

/// The most functions suggested.
const MOST_SUGGESTED: usize = 5;

/// The functions suggested for the name being typed.
#[derive(Clone, Default)]
struct Suggested {
    /// Where the name is in the formula.
    range: Range<usize>,
    functions: Vec<&'static FunctionInfo>,
    /// Which one goes in the formula.
    marked: usize,
}

/// The strip of the suggestions, under the editor.
pub(super) struct Suggestions {
    strip: gtk::Box,
    shown: RefCell<Option<Suggested>>,
    /// The formula for which they were sent away.
    refused: RefCell<Option<String>>,
}

impl Default for Suggestions {
    fn default() -> Self {
        let strip = gtk::Box::builder()
            .spacing(2)
            .css_classes(["suggestions"])
            .accessible_role(gtk::AccessibleRole::Toolbar)
            .visible(false)
            .build();
        crate::formatting::labelled(&strip, &tr("Suggested Functions"));
        Self {
            strip,
            shown: RefCell::default(),
            refused: RefCell::default(),
        }
    }
}

impl Suggestions {
    pub(super) fn widget(&self) -> &gtk::Box {
        &self.strip
    }

    pub(super) fn hide(&self) {
        *self.shown.borrow_mut() = None;
        *self.refused.borrow_mut() = None;
        self.strip.set_visible(false);
    }

    /// Whether there are some for what is typed.
    pub(super) fn any(&self) -> bool {
        self.shown.borrow().is_some()
    }

    /// The names suggested, and the place of the one marked.
    #[cfg(test)]
    pub(super) fn names(&self) -> (Vec<&'static str>, usize) {
        let shown = self.shown.borrow().clone().unwrap_or_default();
        let names = shown.functions.iter().map(|info| info.name);
        (names.collect(), shown.marked)
    }

    fn mark(&self, marked: usize) {
        let mut child = self.strip.first_child();
        let mut at = 0;
        while let Some(button) = child {
            if at == marked {
                button.add_css_class("marked");
            } else {
                button.remove_css_class("marked");
            }
            child = button.next_sibling();
            at += 1;
        }
    }
}

/// The functions whose name starts with what is typed; the one that it names
/// whole is the first of them, as the names go in order.
fn starting_with(writing: &Writing, typed: &str) -> Vec<&'static FunctionInfo> {
    let typed = typed.to_uppercase();
    let starts = |info: &&FunctionInfo| writing.name(info.name).starts_with(&typed);
    let mut starts: Vec<_> = FUNCTIONS.iter().copied().filter(starts).collect();
    starts.sort_by_cached_key(|info| order(writing.name(info.name)));
    starts.truncate(MOST_SUGGESTED);
    starts
}

impl TextEditor {
    /// Suggests the functions whose name starts with the one being typed, or
    /// none (T104 AC-14).
    pub(super) fn suggest_functions(&self) {
        let Some(editor) = self.formula_editor() else {
            return;
        };
        let writing = self.writing();
        let suggestions = &editor.suggestions;
        let field = &editor.field;
        let (text, selected) = (field.text(), field.selected());
        let refused = suggestions.refused.borrow().as_ref() == Some(&text);
        let typing = selected.is_empty() && !refused && field.widget().is_focus();
        let range = typing
            .then(|| typed_name(writing, &text, selected.start))
            .flatten();
        let functions = range
            .clone()
            .map(|range| starting_with(writing, &text[range]));
        let Some((range, functions)) = range.zip(functions.filter(|found| !found.is_empty()))
        else {
            *suggestions.shown.borrow_mut() = None;
            suggestions.strip.set_visible(false);
            field.show_rest("");
            return;
        };
        let names = |found: &[&FunctionInfo]| found.iter().map(|f| f.name).collect::<Vec<_>>();
        let last = suggestions.shown.borrow().clone().unwrap_or_default();
        let same = names(&last.functions) == names(&functions);
        let marked = if same { last.marked } else { 0 };
        if !same {
            while let Some(button) = suggestions.strip.first_child() {
                suggestions.strip.remove(&button);
            }
            for info in &functions {
                let button = gtk::Button::builder()
                    .label(writing.name(info.name))
                    .css_classes(["flat"])
                    .tooltip_text(summary(info))
                    .focus_on_click(false)
                    .can_focus(false)
                    .build();
                let (weak, name) = (self.downgrade(), info.name);
                button.connect_clicked(move |_| {
                    if let Some(this) = weak.upgrade() {
                        this.take_suggested(name);
                    }
                });
                suggestions.strip.append(&button);
            }
        }
        // The rest of the name shows with nothing after it alone.
        let rest = writing.name(functions[marked].name).get(range.len()..);
        let rest = rest.filter(|_| range.end == text.len());
        field.show_rest(rest.unwrap_or_default());
        *suggestions.shown.borrow_mut() = Some(Suggested {
            range,
            functions,
            marked,
        });
        suggestions.mark(marked);
        suggestions.strip.set_visible(editor.bar.get_visible());
    }

    /// The function that the cursor of the formula being edited is in, or the
    /// one that is suggested.
    pub fn function_in_formula(&self) -> Option<&'static FunctionInfo> {
        let editor = self.formula_editor()?;
        let suggested = editor.suggestions.shown.borrow();
        let suggested = suggested
            .as_ref()
            .map(|shown| shown.functions[shown.marked]);
        let field = &editor.field;
        suggested.or_else(|| function_at(self.writing(), &field.text(), field.selected().end))
    }

    /// Puts a suggested function in the place of the name being typed.
    fn take_suggested(&self, name: &str) {
        let Some(editor) = self.formula_editor() else {
            return;
        };
        let range = editor
            .suggestions
            .shown
            .borrow()
            .as_ref()
            .map(|shown| shown.range.clone());
        if let Some((range, info)) = range.zip(function(name)) {
            self.put_function(&editor, range, "", info, false);
            crate::preferences::used_function(info.name);
        }
    }

    /// Puts a function at the cursor of the formula being edited, with its
    /// arguments (T104 AC-7, AC-9). Whether there is one.
    pub fn insert_function(&self, name: &str) -> bool {
        let Some((editor, info)) = self.formula_editor().zip(function(name)) else {
            return false;
        };
        let selected = editor.field.selected();
        let sign = match selected.is_empty() {
            true => self.sign_at(&editor.field.text(), selected.start),
            false => "",
        };
        self.put_function(&editor, selected, sign, info, false);
        crate::preferences::used_function(info.name);
        true
    }

    /// Puts a function in the place of a part of the formula, with its first
    /// argument selected. With none the cursor goes after it, or inside its
    /// parentheses when `inside`.
    fn put_function(
        &self,
        editor: &Rc<FormulaEditor>,
        part: Range<usize>,
        sign: &str,
        info: &FunctionInfo,
        inside: bool,
    ) {
        let field = &editor.field;
        // A formula shown as text has no arguments to fill.
        let written = match field.is_plain() {
            true => format!("{}()", info.name),
            false => call(info),
        };
        let written = self.writing().show(&written);
        let first = blanks(&written).first().map(|blank| blank.range.clone());
        let put = field.splice(part, &format!("{sign}{written}"));
        let start = put.start + sign.len();
        if let Some(first) = first {
            field.select(start + first.start..start + first.end);
        } else if inside || field.is_plain() {
            field.select(put.end - 1..put.end - 1);
        }
        field.widget().grab_focus();
    }

    /// Answers a key about the functions: the ones of the suggestions, and the
    /// signs that go on from an argument to the next (AC-12, AC-15). Whether it
    /// took it.
    pub(super) fn function_key(&self, editor: &Rc<FormulaEditor>, key: gdk::Key) -> bool {
        let (field, writing) = (&editor.field, self.writing());
        let shown = editor.suggestions.shown.borrow().clone();
        if let Some(shown) = shown {
            let step = match key {
                gdk::Key::Down | gdk::Key::KP_Down => 1,
                gdk::Key::Up | gdk::Key::KP_Up => shown.functions.len() - 1,
                gdk::Key::Tab | gdk::Key::KP_Tab => {
                    self.take_suggested(shown.functions[shown.marked].name);
                    return true;
                }
                gdk::Key::Escape => {
                    *editor.suggestions.refused.borrow_mut() = Some(field.text());
                    self.suggest_functions();
                    return true;
                }
                _ => 0,
            };
            if step > 0 {
                let marked = (shown.marked + step) % shown.functions.len();
                super::speech::say(field.widget(), writing.name(shown.functions[marked].name));
                *editor.suggestions.shown.borrow_mut() = Some(Suggested { marked, ..shown });
                self.suggest_functions();
                return true;
            }
        }
        let sign = key.to_unicode();
        if field.is_plain() || !matches!(sign, Some('(' | ')' | ',' | ';')) {
            return false;
        }
        let (text, selected) = (field.text(), field.selected());
        // Whether a number ends at the cursor, and not the name of a cell.
        let before = &text[..selected.start];
        let digits = before.trim_end_matches(|c: char| c.is_ascii_digit());
        let number =
            digits != before && !digits.ends_with(|c: char| c.is_alphanumeric() || c == '$');
        let blank = blanks(&text).iter().any(|blank| blank.range == selected);
        if !selected.is_empty() && !blank {
            return false;
        }
        match sign {
            // After a number it is that of the decimals.
            Some(',') if writing.separator() == ';' && number => return false,
            Some('(') => {
                let name = typed_name(writing, &text, selected.start).filter(|_| !blank);
                let info = name.clone().and_then(|name| writing.function(&text[name]));
                let Some((name, info)) = name.zip(info) else {
                    return false;
                };
                self.put_function(editor, name, "", info, true);
            }
            Some(')') => {
                let Some(gone) = before_close(writing, &text, selected.end) else {
                    return false;
                };
                let put = field.splice(selected.start..gone.end, "");
                field.select(put.end + 1..put.end + 1);
            }
            _ => {
                let Some(next) = after_comma(&text, selected.end) else {
                    return false;
                };
                if blank {
                    field.splice(selected.clone(), "");
                }
                field.select(next.start - selected.len()..next.end - selected.len());
            }
        }
        true
    }

    /// The values that an argument takes, one of which goes in its place
    /// (T104 AC-11).
    pub(super) fn choices_menu(
        &self,
        token: &Token,
        choices: &[(&str, &str)],
    ) -> Option<gtk::Popover> {
        if choices.is_empty() {
            return None;
        }
        let menu = gio::Menu::new();
        for (value, about) in choices {
            let value = self.writing().show(value);
            let item = gio::MenuItem::new(Some(&format!("{value}: {}", tr(about))), None);
            item.set_action_and_target_value(Some("token.value"), Some(&value.to_variant()));
            menu.append_item(&item);
        }
        let action = gio::SimpleAction::new("value", Some(glib::VariantTy::STRING));
        let (weak, range) = (self.downgrade(), token.range.clone());
        action.connect_activate(move |_, value| {
            let Some(value) = value.and_then(|value| value.get::<String>()) else {
                return;
            };
            // After the menu closes: its token goes away.
            let (weak, range) = (weak.clone(), range.clone());
            glib::idle_add_local_once(move || {
                if let Some(editor) = weak.upgrade().and_then(|this| this.formula_editor()) {
                    editor.field.splice(range, &value);
                    editor.field.widget().grab_focus();
                }
            });
        });
        let actions = gio::SimpleActionGroup::new();
        actions.add_action(&action);
        let popover = gtk::PopoverMenu::from_model(Some(&menu));
        popover.insert_action_group("token", Some(&actions));
        Some(popover.upcast())
    }
}
