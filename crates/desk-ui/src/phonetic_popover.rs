// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The popover of the phonetic guide, on the word it is over (PXV-39,
//! mockup 414): a field with the reading, the readings that Desk suggests
//! and Remove Phonetic Guide.
//!
//! A word with no guide takes the first suggestion as the popover opens.
//! What is chosen or typed goes to the text at once, and all of it is one
//! step to undo.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use desk_lang::Reading;
use gtk::glib;

use crate::editing::TextEditor;
use crate::formatting::labelled;
use crate::i18n::tr;

/// The name of a way to write a reading.
fn name(reading: Reading) -> String {
    match reading {
        Reading::Hiragana => tr("Hiragana"),
        Reading::Katakana => tr("Katakana"),
        Reading::Romaji => tr("Romaji"),
        Reading::Pinyin => tr("Pinyin"),
        Reading::Zhuyin => tr("Zhuyin"),
    }
}

/// The popover of the word selected, or of the word at the cursor; none
/// when there is no word there. It takes the first suggestion to the text.
fn popover(editor: &TextEditor) -> Option<(gtk::Popover, gtk::Entry)> {
    let (text, language) = editor.phonetic_text()?;
    let suggestions = desk_lang::readings(&text, &language);
    let guide = editor.phonetic_guide();
    // The first change of the popover is a step of its own to undo.
    let changed = Rc::new(Cell::new(false));
    let put = {
        let (editor, changed) = (editor.clone(), Rc::clone(&changed));
        move |reading: &str| editor.set_phonetic_guide(reading, changed.replace(true))
    };
    if let (None, Some((_, first))) = (&guide, suggestions.first()) {
        put(first);
    }
    let shown = guide.or_else(|| suggestions.first().map(|(_, first)| first.clone()));

    let heading = gtk::Label::builder()
        .label(tr("Phonetic Guide"))
        .xalign(0.0)
        .css_classes(["heading"])
        .build();
    let entry = gtk::Entry::builder()
        .text(shown.unwrap_or_default())
        .build();
    labelled(&entry, &tr("Phonetic Guide"));
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    labelled(&list, &tr("Suggestions"));
    list.set_visible(!suggestions.is_empty());
    let remove = gtk::Button::builder()
        .label(tr("_Remove Phonetic Guide"))
        .use_underline(true)
        .css_classes(["flat"])
        .build();
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .width_request(260)
        .build();
    content.append(&heading);
    content.append(&entry);
    content.append(&list);
    content.append(&remove);
    let popover = gtk::Popover::builder().child(&content).build();

    let mut marks = Vec::new();
    for (kind, reading) in suggestions {
        let mark = gtk::Image::from_icon_name("object-select-symbolic");
        let row = adw::ActionRow::builder()
            .title(glib::markup_escape_text(&reading))
            .title_lines(2)
            .subtitle(name(kind))
            .activatable(true)
            .build();
        row.add_suffix(&mark);
        let field = entry.downgrade();
        let of_row = reading.clone();
        row.connect_activated(move |_| {
            if let Some(field) = field.upgrade() {
                field.set_text(&of_row);
            }
        });
        list.append(&row);
        marks.push((reading, row, mark));
    }
    // The mark is on the first suggestion that the field has.
    let show = move |text: &str| {
        let chosen = marks.iter().position(|(reading, ..)| reading == text);
        for (at, (_, row, mark)) in marks.iter().enumerate() {
            mark.set_visible(chosen == Some(at));
            row.upcast_ref::<gtk::Widget>()
                .update_state(&[gtk::accessible::State::Selected(Some(chosen == Some(at)))]);
        }
    };
    show(&entry.text());
    entry.connect_changed(move |entry| {
        put(&entry.text());
        show(&entry.text());
    });
    let weak = popover.downgrade();
    entry.connect_activate(move |_| {
        if let Some(popover) = weak.upgrade() {
            popover.popdown();
        }
    });
    let (weak, editor) = (popover.downgrade(), editor.clone());
    remove.connect_clicked(move |_| {
        editor.set_phonetic_guide("", changed.replace(true));
        if let Some(popover) = weak.upgrade() {
            popover.popdown();
        }
    });
    Some((popover, entry))
}

/// Opens the popover on the word, in the area of the document.
pub fn present(area: &gtk::DrawingArea, editor: &TextEditor) {
    let Some((popover, entry)) = popover(editor) else {
        return;
    };
    popover.set_parent(area);
    popover.set_pointing_to(editor.selection_in_area().as_ref());
    popover.connect_closed(|popover| {
        // The area does not keep it, and takes the keys again.
        let popover = popover.clone();
        glib::idle_add_local_once(move || {
            if let Some(area) = popover.parent() {
                area.grab_focus();
                popover.unparent();
            }
        });
    });
    popover.popup();
    entry.grab_focus();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editing::surfaces_test::{pick, with_words};
    use desk_model::Story;

    // PXV-39, T148, S080: the popover of the phonetic guide, as in mockup
    // 414, on the text of a page, a sheet and a slide.
    #[test]
    fn pxv_39_the_phonetic_guide_suggests_readings_on_every_surface() {
        crate::with_gtk(|| {
            with_words("東京 Desk", |editor, surface, id| {
                let guide = || {
                    let paragraphs = editor.document().story_paragraphs(Story::TextBox(id));
                    let runs = paragraphs[0].runs();
                    let first = runs.map(|run| run.attrs.ruby.clone().flatten()).next();
                    first.flatten().map(|reading| reading.to_string())
                };
                pick(editor, (0, 0), (0, "東京".len()));
                // The first suggestion is on the word at once.
                let (popover, entry) = popover(editor).expect("the popover of a word");
                assert_eq!(guide().as_deref(), Some("とうきょう"), "on a {surface}");
                assert_eq!(entry.text(), "とうきょう");
                let list = entry.next_sibling().and_downcast::<gtk::ListBox>().unwrap();
                let row = |at| {
                    list.row_at_index(at)
                        .and_downcast::<adw::ActionRow>()
                        .unwrap()
                };
                let kinds: Vec<_> = (0..4).map(|at| row(at).subtitle().unwrap()).collect();
                assert_eq!(kinds, ["Hiragana", "Katakana", "Romaji", "Zhuyin"]);
                assert!(list.row_at_index(4).is_none());
                // Another one, and then a text of one's own.
                ActionRowExt::activate(&row(2));
                assert_eq!(guide().as_deref(), Some("tōkyō"), "on a {surface}");
                entry.set_text("Tokyo");
                assert_eq!(guide().as_deref(), Some("Tokyo"), "on a {surface}");
                editor.undo();
                assert_eq!(guide(), None, "on a {surface}");
                editor.redo();
                // It opens again on what the word has.
                drop(popover);
                let (popover, entry) = super::popover(editor).unwrap();
                assert_eq!(entry.text(), "Tokyo");
                let content = popover.child().unwrap();
                let remove = content.last_child().and_downcast::<gtk::Button>().unwrap();
                remove.emit_clicked();
                assert_eq!(guide(), None, "on a {surface}");
                editor.undo();
                assert_eq!(guide().as_deref(), Some("Tokyo"), "on a {surface}");
                editor.undo();
                assert_eq!(guide(), None, "on a {surface}");
                // A word of another alphabet has the field alone.
                pick(editor, (0, 0), (0, "東京".len()));
                editor.replace_selection("Typing", "Москва");
                pick(editor, (0, 0), (0, "Москва".len()));
                let (_popover, entry) = super::popover(editor).unwrap();
                assert_eq!((entry.text().as_str(), guide()), ("", None));
                assert!(!entry.next_sibling().unwrap().is_visible());
                // With no word there is nothing to open.
                pick(editor, (0, 0), (0, "Москва Desk".len()));
                editor.replace_selection("Typing", "");
                assert!(super::popover(editor).is_none(), "on a {surface}");
                editor.replace_selection("Typing", "a   b");
                pick(editor, (0, 2), (0, 2));
                assert!(super::popover(editor).is_none(), "on a {surface}");
            });
        });
    }
}
