// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the format bar of interface B held for text, in the Format pane of
//! window M+ (step 2, INT-12, INT-13): the paragraph style over the tabs,
//! the character style in the Font group, and the link in the More tab.
//! The font, its size, style and color, and the alignment are the Font and
//! Alignment groups that a selected shape shows too
//! ([`crate::object_text_pane`]); the Fonts popover opens from the Family
//! row and the color chooser from the Text Color row, as in
//! `docs/interface/README.md`.
//!
//! The menus of the format bar stay as what Search Commands finds
//! ([`TextFormat::search_menus`]), and their commands as actions of the
//! window, which the keyboard runs too.

use crate::commands;
use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::{Overrides, Style, StyleFamily, StyleId};
use gtk::gio;

use crate::editing::{Format, TextEditor};
use crate::formatting::{EditorOf, labelled};
use crate::i18n::{n_, tr};
use crate::rows;
use crate::style_looks::{look, shown, sorted};
use crate::styles_popover::{Entry, StylesPopover, in_use};

/// The line spacings of the menu, in percent of single, and their names.
pub const LINE_SPACINGS: [(u32, &str); 4] = [
    (100, n_("Single")),
    (115, n_("1.15")),
    (150, n_("1.5 Lines")),
    (200, n_("Double")),
];

/// The lists of the menu: the target of `win.list-style` and its name.
pub const LISTS: [(&str, &str); 4] = [
    ("none", n_("None")),
    ("bullets", n_("Bullets")),
    ("numbers", n_("Numbers")),
    ("tiered", n_("Tiered Numbers")),
];

/// The wraps of the menu: the target of `win.object-wrap` and its name.
pub const WRAPS: [(&str, &str); 8] = [
    ("automatic", n_("Automatic")),
    ("both", n_("Around")),
    ("largest", n_("Largest Side")),
    ("left", n_("Left Side")),
    ("right", n_("Right Side")),
    ("above-and-below", n_("Above and Below")),
    ("through", n_("In Front of Text")),
    ("behind", n_("Behind Text")),
];

/// The alignments: an icon, the target of `win.align` and a name.
const ALIGNMENTS: [(&str, &str, &str); 4] = [
    ("format-justify-left-symbolic", "left", n_("Align Left")),
    ("format-justify-center-symbolic", "center", n_("Center")),
    ("format-justify-right-symbolic", "right", n_("Align Right")),
    ("format-justify-fill-symbolic", "justify", n_("Justify")),
];

/// The parts of the Format pane of text that the shape's Text tab does not
/// have.
pub struct TextFormat {
    /// The card over the tabs, with the paragraph style.
    header: rows::Group,
    /// The name of the paragraph style, with a * when the selection
    /// overrides it, and the button of the popover of the styles, as in
    /// Pages (STY-02, STY-03). It is cut short so that a long name does
    /// not widen the pane.
    style_row: adw::ActionRow,
    /// The paragraph styles, as the items of its menu.
    style_ids: RefCell<Vec<StyleId>>,
    style_names: RefCell<Vec<String>>,
    style_menu: gio::Menu,
    /// Update, beside the paragraph style when the selection overrides it
    /// (STY-06).
    update: gtk::Button,
    /// The character style, a row of the Font group (STY-02).
    character_row: rows::ActionRow,
    character_button: gtk::MenuButton,
    /// The popovers of the two, for as long as the pane.
    _popovers: [Rc<StylesPopover>; 2],
    /// The name of the character style in a row that opens its popover, as
    /// the Text tab of an object has it.
    character_label: Option<gtk::Label>,
    /// The character styles after none, as the items of its menu.
    character_ids: RefCell<Vec<Option<StyleId>>>,
    character_names: RefCell<Vec<String>>,
    character_menu: gio::Menu,
    /// The hyperlink at the selection, in the More tab: the Link inspector
    /// of Pages '09 is a popover (INT-13).
    link_group: rows::Group,
    link: gtk::MenuButton,
}

impl TextFormat {
    /// The parts for the editor of a window.
    pub fn new(editor: EditorOf) -> Rc<Self> {
        Self::with(editor, false)
    }

    /// The styles of the text of selected objects, for their Text tab: the
    /// paragraph style in a group with a title, and the character style in
    /// a row that opens its popover.
    pub fn for_objects(editor: EditorOf) -> Rc<Self> {
        Self::with(editor, true)
    }

    fn with(editor: EditorOf, objects: bool) -> Rc<Self> {
        let paragraphs = styles_popover(
            &tr("Paragraph Styles"),
            "win.new-paragraph-style",
            Some("win.update-paragraph-style"),
            &editor,
            paragraph_entries,
            |editor, style| {
                if let Some(style) = style {
                    editor.set_paragraph_style(style);
                }
            },
        );
        let style_button = paragraphs.button().clone();
        style_button.set_icon_name("go-next-symbolic");
        style_button.set_tooltip_text(Some(&tr("Paragraph Styles")));
        if !objects {
            style_button.add_css_class("flat");
        }
        labelled(&style_button, &tr("Paragraph Style"));
        let update = gtk::Button::builder()
            .label(tr("Update"))
            .action_name("win.update-paragraph-style")
            .tooltip_text(tr("Redefine the Style from the Selection"))
            .valign(gtk::Align::Center)
            .visible(false)
            .css_classes(["flat"])
            .build();
        // A style may have any name, with an underscore or an "&" in it.
        let style_row = adw::ActionRow::builder()
            .title(tr("None"))
            .subtitle(tr("Paragraph style"))
            .use_markup(false)
            .title_lines(1)
            .activatable(true)
            .build();
        // As its activatable widget the button would take the name of the
        // style for its own.
        let button = style_button.downgrade();
        style_row.connect_activated(move |_| {
            if let Some(button) = button.upgrade() {
                button.popup();
            }
        });
        style_row.add_suffix(&update);
        style_row.add_suffix(&style_button);
        let header = rows::Group::new();
        if objects {
            header.set_title(&tr("Paragraph Style"));
        }
        header.add(&style_row);

        let characters = styles_popover(
            &tr("Character Styles"),
            "win.new-character-style",
            None,
            &editor,
            character_entries,
            TextEditor::set_character_style,
        );
        let character_button = characters.button().clone();
        character_button.set_label(&tr("None"));
        labelled(&character_button, &tr("Character Style"));
        let character_row = rows::ActionRow::builder()
            .title(tr("Character Style"))
            .build();
        character_row.add_suffix(&character_button);
        let character_label = objects.then(|| {
            // A value, and not the bold label of a button.
            let weight = gtk::pango::AttrList::new();
            weight.insert(gtk::pango::AttrInt::new_weight(gtk::pango::Weight::Normal));
            let label = gtk::Label::builder()
                .label(tr("None"))
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .max_width_chars(16)
                .css_classes(["dimmed"])
                .attributes(&weight)
                .build();
            let arrow = gtk::Image::from_icon_name("go-next-symbolic");
            let value = gtk::Box::builder().spacing(6).build();
            value.append(&label);
            value.append(&arrow);
            character_button.set_child(Some(&value));
            character_button.add_css_class("flat");
            label
        });

        let link = gtk::MenuButton::builder()
            .icon_name("desk-link-symbolic")
            .tooltip_text(tr("Link"))
            .valign(gtk::Align::Center)
            .build();
        labelled(&link, &tr("Link"));
        let link_row = rows::ActionRow::builder()
            .title(tr("Link"))
            .subtitle(tr("A web page, an email or a bookmark"))
            .build();
        link_row.add_suffix(&link);
        let link_group = rows::Group::builder().title(tr("Link")).build();
        link_group.add(&link_row);

        Rc::new(Self {
            header,
            style_row,
            style_ids: RefCell::new(Vec::new()),
            style_names: RefCell::new(Vec::new()),
            style_menu: gio::Menu::new(),
            update,
            character_row,
            character_button,
            _popovers: [paragraphs, characters],
            character_label,
            character_ids: RefCell::new(Vec::new()),
            character_names: RefCell::new(Vec::new()),
            character_menu: gio::Menu::new(),
            link_group,
            link,
        })
    }

    /// The card with the paragraph style, over the tabs of text.
    pub fn header(&self) -> &rows::Group {
        &self.header
    }

    /// The row of the character style, for the Font group.
    pub fn character_row(&self) -> &rows::ActionRow {
        &self.character_row
    }

    /// The Link group, for the More tab.
    pub fn link_group(&self) -> &rows::Group {
        &self.link_group
    }

    /// Gives the Link button the popover of the hyperlink.
    pub fn set_link_popover(&self, popover: &gtk::Popover) {
        crate::formatting::share_popover(&self.link, popover);
    }

    /// The menus that the format bar of interface B had, with the names
    /// they go by, for Search Commands (GNM-10).
    pub fn search_menus(&self) -> Vec<(String, gio::MenuModel)> {
        vec![(tr("Format"), format_menu(&self.character_menu).upcast())]
    }

    /// The menu of the paragraph styles of the document, which the
    /// context menu of text shows too (B-248).
    pub fn styles_menu(&self) -> gio::Menu {
        self.style_menu.clone()
    }

    /// Shows the paragraph styles of a document in the menu of the
    /// Paragraph Style row. Returns whether they changed.
    pub fn set_styles(&self, styles: &[(StyleId, String)]) -> bool {
        let ids: Vec<StyleId> = styles.iter().map(|(id, _)| *id).collect();
        let names: Vec<String> = styles.iter().map(|(_, n)| n.clone()).collect();
        if *self.style_ids.borrow() == ids && *self.style_names.borrow() == names {
            return false;
        }
        fill_styles_menu(&self.style_menu, &names, "win.paragraph-style");
        *self.style_ids.borrow_mut() = ids;
        *self.style_names.borrow_mut() = names;
        true
    }

    /// The place of a paragraph style in its menu, as the state of
    /// `win.paragraph-style`; -1 when it is not there.
    pub fn paragraph_index(&self, style: Option<StyleId>) -> i32 {
        style
            .and_then(|s| self.style_ids.borrow().iter().position(|id| *id == s))
            .map_or(-1, |i| i as i32)
    }

    /// The paragraph style at a place of its menu.
    pub fn paragraph_style(&self, index: i32) -> Option<StyleId> {
        let index = usize::try_from(index).ok()?;
        self.style_ids.borrow().get(index).copied()
    }

    /// Shows the character styles of a document, after none, in the menu
    /// of the Character Style row. Returns whether they changed.
    pub fn set_character_styles(&self, styles: &[(StyleId, String)]) -> bool {
        let ids: Vec<Option<StyleId>> = std::iter::once(None)
            .chain(styles.iter().map(|(id, _)| Some(*id)))
            .collect();
        let mut names = vec![tr("None")];
        names.extend(styles.iter().map(|(_, n)| n.clone()));
        if *self.character_names.borrow() == names && *self.character_ids.borrow() == ids {
            return false;
        }
        fill_styles_menu(&self.character_menu, &names, "win.character-style");
        *self.character_ids.borrow_mut() = ids;
        *self.character_names.borrow_mut() = names;
        true
    }

    /// The place of a character style in its menu, as the state of
    /// `win.character-style`; -1 when it is not there.
    pub fn character_index(&self, style: Option<StyleId>) -> i32 {
        self.character_ids
            .borrow()
            .iter()
            .position(|id| *id == style)
            .map_or(-1, |i| i as i32)
    }

    /// The character style at a place of its menu: none for no style, and
    /// nothing when there is no such place.
    pub fn character_style(&self, index: i32) -> Option<Option<StyleId>> {
        let index = usize::try_from(index).ok()?;
        self.character_ids.borrow().get(index).copied()
    }

    /// Shows the paragraph and the character style at the selection, each
    /// with an asterisk when the selection overrides it, and Update beside
    /// such a paragraph style.
    pub fn show(&self, format: &Format, character: Option<StyleId>, overrides: Overrides) {
        let name = usize::try_from(self.paragraph_index(format.style))
            .ok()
            .and_then(|i| self.style_names.borrow().get(i).cloned());
        let overridden = overrides.paragraph && name.is_some();
        let name = name.unwrap_or_else(|| tr("None"));
        self.style_row.set_title(&in_use(&name, overridden));
        self.update.set_visible(overridden);
        let name = usize::try_from(self.character_index(character))
            .ok()
            .and_then(|i| self.character_names.borrow().get(i).cloned());
        let name = in_use(&name.unwrap_or_else(|| tr("None")), overrides.text);
        match &self.character_label {
            Some(label) => label.set_label(&name),
            None => self.character_button.set_label(&name),
        }
    }

    /// The popovers of the paragraph and of the character styles.
    #[cfg(test)]
    pub fn popovers(&self) -> &[Rc<StylesPopover>; 2] {
        &self._popovers
    }

    /// The names of the two styles, whether Update is there, and whether
    /// the rows are on.
    #[cfg(test)]
    pub fn shown(&self) -> (String, String, bool, bool, bool) {
        let character = match &self.character_label {
            Some(label) => label.label().to_string(),
            None => self.character_button.label().unwrap_or_default().into(),
        };
        (
            self.style_row.title().into(),
            character,
            self.update.get_visible(),
            self.header.get_sensitive(),
            self.character_row.is_sensitive(),
        )
    }

    /// Turns the rows off while every selected object is locked, and that
    /// of the character style while they have no text.
    pub fn set_editable(&self, editable: bool, has_text: bool) {
        self.header.set_sensitive(editable);
        self.character_row.set_sensitive(editable && has_text);
    }
}

/// The button and the popover of the styles of a kind.
fn styles_popover(
    title: &str,
    new_action: &str,
    update: Option<&'static str>,
    editor: &EditorOf,
    entries: fn(&TextEditor) -> Vec<Entry>,
    choose: fn(&TextEditor, Option<StyleId>),
) -> Rc<StylesPopover> {
    let (read, write) = (editor.clone(), editor.clone());
    StylesPopover::new(
        title,
        new_action,
        crate::styles_drawer::popover_menu(),
        update,
        move || read().map_or_else(Vec::new, |editor| entries(&editor)),
        move |id| {
            if let Some(editor) = write() {
                choose(&editor, id);
                editor.focus();
            }
        },
    )
}

/// The styles of a family, each in its look, with the one in use marked,
/// and whether the selection overrides it.
fn entries(
    editor: &TextEditor,
    family: StyleFamily,
    current: Option<StyleId>,
    changed: bool,
) -> Vec<Entry> {
    let styles = editor.styles();
    let entry = |style: &Style| Entry {
        id: Some(style.id()),
        name: shown(style),
        look: Some(look(&styles, style)),
        sample: None,
        current: Some(style.id()) == current,
        changed: Some(style.id()) == current && changed,
    };
    sorted(&styles, family).iter().map(entry).collect()
}

fn paragraph_entries(editor: &TextEditor) -> Vec<Entry> {
    let changed = editor.overrides().paragraph;
    entries(
        editor,
        StyleFamily::Paragraph,
        editor.format().style,
        changed,
    )
}

/// The character styles, after none.
fn character_entries(editor: &TextEditor) -> Vec<Entry> {
    let (current, changed) = (editor.character_style(), editor.overrides().text);
    let none = Entry {
        id: None,
        name: tr("None"),
        look: None,
        sample: None,
        current: current.is_none(),
        changed: current.is_none() && changed,
    };
    let styles = entries(editor, StyleFamily::Character, current, changed);
    std::iter::once(none).chain(styles).collect()
}

/// Fills a menu of styles, each a radio item of `action` whose target is
/// its place.
fn fill_styles_menu(menu: &gio::Menu, names: &[String], action: &str) {
    menu.remove_all();
    for (index, name) in names.iter().enumerate() {
        // Underscores would be mnemonics.
        let item = gio::MenuItem::new(Some(&name.replace('_', "__")), None);
        item.set_action_and_target_value(Some(action), Some(&(index as i32).to_variant()));
        menu.append_item(&item);
    }
}

/// The Line Spacing menu: single to double.
pub(crate) fn line_spacing_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    for (percent, name) in LINE_SPACINGS {
        let item = gio::MenuItem::new(Some(&tr(name)), None);
        item.set_action_and_target_value(
            Some("win.line-spacing"),
            Some(&percent.to_string().to_variant()),
        );
        menu.append_item(&item);
    }
    menu
}

/// The List menu: none, bullets or numbers.
pub(crate) fn list_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    for (target, name) in LISTS {
        let item = gio::MenuItem::new(Some(&tr(name)), None);
        item.set_action_and_target_value(Some("win.list-style"), Some(&target.to_variant()));
        menu.append_item(&item);
    }
    menu
}

/// What the format bar of interface B and its More menu ran, which Search
/// Commands keeps finding: the character style, strikethrough, columns,
/// the alignment, the line spacing, the list, and the Format menu of
/// Pages.
pub(crate) fn format_menu(character_menu: &gio::Menu) -> gio::Menu {
    let menu = gio::Menu::new();
    let character = gio::Menu::new();
    character.append_submenu(
        Some(&commands::label("win.character-style")),
        character_menu,
    );
    character.append_item(&commands::item("win.strikethrough"));
    let columns = gio::Menu::new();
    for (count, label) in [
        (1, n_("1 Column")),
        (2, n_("2 Columns")),
        (3, n_("3 Columns")),
        (4, n_("4 Columns")),
    ] {
        let item = gio::MenuItem::new(Some(&tr(label)), None);
        item.set_action_and_target_value(Some("win.columns"), Some(&count.to_variant()));
        columns.append_item(&item);
    }
    character.append_submenu(Some(&commands::label("win.columns")), &columns);
    character.append_item(&commands::item("win.reverse-columns"));
    menu.append_section(None, &character);
    let paragraph = gio::Menu::new();
    let alignment = gio::Menu::new();
    for (_, target, name) in ALIGNMENTS {
        let item = gio::MenuItem::new(Some(&tr(name)), None);
        item.set_action_and_target_value(Some("win.align"), Some(&target.to_variant()));
        alignment.append_item(&item);
    }
    let direction = gio::Menu::new();
    direction.append_item(&commands::item("win.text-direction"));
    alignment.append_section(None, &direction);
    paragraph.append_submenu(Some(&commands::label("win.align")), &alignment);
    paragraph.append_item(&commands::item("win.decrease-indent"));
    paragraph.append_item(&commands::item("win.increase-indent"));
    paragraph.append_submenu(
        Some(&commands::label("win.line-spacing")),
        &line_spacing_menu(),
    );
    paragraph.append_submenu(Some(&commands::label("win.list-style")), &list_menu());
    menu.append_section(None, &paragraph);
    let format = crate::window::format_menu();
    for i in 0..format.n_items() {
        if let Some(section) = format.item_link(i, "section") {
            menu.append_section(None, &section);
        }
    }
    menu
}

/// The menu of an object's More commands that the format bar had and the
/// Inspector has no row for, for Search Commands.
pub(crate) fn object_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let picture = gio::Menu::new();
    picture.append_item(&commands::item("win.instant-alpha"));
    picture.append_item(&commands::item("win.restore-colors"));
    picture.append_item(&commands::item("win.unmask"));
    menu.append_section(None, &picture);
    let copy = gio::Menu::new();
    copy.append(
        Some(&crate::i18n::trc("Arrange", "Dupl_icate")),
        Some("win.duplicate-objects"),
    );
    copy.append_item(&commands::item("win.lock"));
    copy.append_item(&commands::item("win.unlock"));
    menu.append_section(None, &copy);
    let defaults = gio::Menu::new();
    defaults.append_item(&commands::item("win.reapply-defaults"));
    defaults.append_item(&commands::item("win.edit-chart-data"));
    defaults.append_item(&commands::item("win.default-text-box"));
    defaults.append_item(&commands::item("win.connection-lines"));
    menu.append_section(None, &defaults);
    let thread = gio::Menu::new();
    thread.append_item(&commands::item("win.start-thread"));
    thread.append_item(&commands::item("win.new-thread"));
    thread.append_item(&commands::item("win.select-thread"));
    thread.append_item(&commands::item("win.remove-from-thread"));
    menu.append_section(None, &thread);
    let wraps = gio::Menu::new();
    for (target, name) in WRAPS {
        let item = gio::MenuItem::new(Some(&tr(name)), None);
        item.set_action_and_target_value(Some("win.object-wrap"), Some(&target.to_variant()));
        wraps.append_item(&item);
    }
    let wrap = gio::Menu::new();
    wrap.append_submenu(Some(&commands::label("win.object-wrap")), &wraps);
    menu.append_section(None, &wrap);
    menu
}
