// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Links, bookmarks and tables of contents in the Inspector (EST-22,
//! EST-23, EST-25, EST-26).
//!
//! The Links group shows where the text at the cursor links to, whether
//! the links of the document are followed on a click, and its bookmarks,
//! each of which can be gone to, renamed or taken away. The Table of
//! Contents group chooses the paragraph styles that tables list, and
//! whether their entries show page numbers.

use crate::rows;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use desk_model::{StyleId, TocLevel, TocScope, TocSettings};

use crate::editing::Format;
use crate::formatting::{EditorOf, labelled};
use crate::i18n::{n_, tr};
use crate::links::{Kind, SLIDES, Slide, Target};

/// An icon button for the end of a row.
fn icon_button(icon: &str, label: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon)
        .valign(gtk::Align::Center)
        .tooltip_text(label)
        .build();
    labelled(&button, label);
    button
}

/// The link at the cursor, and the names of the bookmarks.
type Shown = (Option<Arc<str>>, Vec<Arc<str>>);

/// The styles that links suggest as bookmarks, and the paragraph styles
/// of the document, as shown.
type Suggested = (Vec<StyleId>, Vec<(StyleId, String)>);

/// The Links and Bookmarks group of the Inspector.
pub struct LinksGroup {
    group: rows::Group,
    /// What the link at the cursor points to, of the kinds of the document
    /// (EST-25, B-169 AC-8).
    kind: rows::ComboRow,
    /// The kinds that the document offers, as the row lists them, and the
    /// sheets or the slides that `place` lists.
    offered: RefCell<(&'static [Kind], Vec<String>)>,
    /// The text of the link, when it is on text (NS-1735).
    display: rows::EntryRow,
    /// The sheet or the slide that the link goes to (T154, S202).
    place: rows::ComboRow,
    /// Its address, whom the message is to, the file or the bookmark.
    link: rows::EntryRow,
    /// The subject of the message, or the bookmark of the document.
    second: rows::EntryRow,
    choose: gtk::Button,
    /// The bookmarks and the suggested ones that a link to a bookmark can
    /// go to (W101).
    pick: gtk::MenuButton,
    inactive: rows::SwitchRow,
    /// The Bookmarks tab of the Document pane (W101).
    bookmarks: rows::Group,
    /// The paragraph styles that links suggest as bookmarks: Manage
    /// Bookmark Suggestions of Pages 15.4 (W101).
    suggestions: rows::Group,
    suggested: rows::ExpanderRow,
    suggestion_rows: RefCell<Vec<(StyleId, rows::SwitchRow)>>,
    suggestions_shown: RefCell<Suggested>,
    /// Whether the bookmarks are listed by name, rather than in the order
    /// of their pages (EST-26).
    by_name: gtk::DropDown,
    rows: RefCell<Vec<rows::EntryRow>>,
    /// The link at the cursor and the names of the bookmarks shown.
    shown: RefCell<Shown>,
    /// The text of the link shown.
    words: RefCell<String>,
    updating: Cell<bool>,
    editor: EditorOf,
}

impl LinksGroup {
    /// The group for the editor of a window.
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let kind = rows::ComboRow::builder().title(tr("Link To")).build();
        let place = rows::ComboRow::builder().visible(false).build();
        let display = rows::EntryRow::builder().title(tr("Display")).build();
        let open = icon_button("go-next-symbolic", &tr("Follow Link"));
        let remove = icon_button("user-trash-symbolic", &tr("Remove Link"));
        kind.add_suffix(&open);
        kind.add_suffix(&remove);
        let link = rows::EntryRow::builder().title(tr("Address")).build();
        let choose = icon_button("document-open-symbolic", &tr("Choose Document"));
        link.add_suffix(&choose);
        let pick = gtk::MenuButton::builder()
            .icon_name("pan-down-symbolic")
            .valign(gtk::Align::Center)
            .tooltip_text(tr("Choose Bookmark"))
            .build();
        labelled(&pick, &tr("Choose Bookmark"));
        link.add_suffix(&pick);
        let second = rows::EntryRow::builder().title(tr("Subject")).build();
        let inactive = rows::SwitchRow::builder()
            .title(tr("Make Links Inactive"))
            .subtitle(tr(
                "A click puts the cursor in a link instead of following it",
            ))
            .build();
        let group = rows::Group::builder().title(tr("Hyperlinks")).build();
        group.add(&display);
        group.add(&kind);
        group.add(&place);
        group.add(&link);
        group.add(&second);
        group.add(&inactive);
        let bookmarks = rows::Group::builder()
            .title(tr("Bookmarks"))
            .description(tr(
                "Add Bookmark marks the selection, or the word at the cursor. An empty name takes a bookmark away.",
            ))
            .build();
        let by_name = gtk::DropDown::from_strings(&[&tr("By Page"), &tr("By Name")]);
        by_name.set_valign(gtk::Align::Center);
        by_name.set_tooltip_text(Some(&tr("Sort Bookmarks")));
        labelled(&by_name, &tr("Sort Bookmarks"));
        let add = gtk::Button::builder()
            .label(tr("Add Bookmark"))
            .action_name("win.insert-bookmark")
            .valign(gtk::Align::Center)
            .build();
        let header = gtk::Box::builder().spacing(6).build();
        header.append(&by_name);
        header.append(&add);
        bookmarks.set_header_suffix(Some(&header));
        let suggested = rows::ExpanderRow::builder()
            .title(tr("Styles to Suggest"))
            .build();
        let suggestions = rows::Group::builder()
            .title(tr("Bookmark Suggestions"))
            .description(tr(
                "A link to a bookmark also suggests the paragraphs of these styles.",
            ))
            .build();
        suggestions.add(&suggested);
        let this = Rc::new(Self {
            group,
            kind,
            offered: RefCell::new((&[], Vec::new())),
            place,
            display,
            link,
            second,
            choose,
            pick,
            inactive,
            bookmarks,
            suggestions,
            suggested,
            suggestion_rows: RefCell::new(Vec::new()),
            suggestions_shown: RefCell::new(Default::default()),
            by_name,
            rows: RefCell::new(Vec::new()),
            shown: RefCell::new(Default::default()),
            words: RefCell::new(String::new()),
            updating: Cell::new(false),
            editor,
        });
        for row in [&this.link, &this.second] {
            let weak = Rc::downgrade(&this);
            row.connect_apply(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.apply();
                }
            });
        }
        let weak = Rc::downgrade(&this);
        this.display.connect_apply(move |row| {
            if let Some(editor) = weak.upgrade().and_then(|this| (this.editor)()) {
                editor.set_link_text(&row.text());
            }
        });
        let weak = Rc::downgrade(&this);
        this.pick.set_create_popup_func(move |button| {
            if let Some(this) = weak.upgrade() {
                button.set_popover(Some(&this.bookmark_menu()));
            }
        });
        let weak = Rc::downgrade(&this);
        this.by_name.connect_selected_notify(move |_| {
            if let Some(this) = weak.upgrade() {
                this.fill_bookmarks();
            }
        });
        let weak = Rc::downgrade(&this);
        this.kind.connect_selected_notify(move |_| {
            if let Some(this) = weak.upgrade()
                && !this.updating.get()
            {
                this.show_kind();
                // Its place is in a list, which shows one from the start.
                if this.chosen().is_listed() {
                    this.apply();
                }
            }
        });
        let weak = Rc::downgrade(&this);
        this.place.connect_selected_notify(move |_| {
            if let Some(this) = weak.upgrade()
                && !this.updating.get()
            {
                this.apply();
            }
        });
        let weak = Rc::downgrade(&this);
        this.choose.connect_clicked(move |button| {
            if let Some(this) = weak.upgrade() {
                this.choose_document(button);
            }
        });
        let weak = Rc::downgrade(&this);
        open.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade()
                && let Some(link) = this.shown.borrow().0.clone()
                && let Some(editor) = (this.editor)()
            {
                editor.open_link(&link);
            }
        });
        let weak = Rc::downgrade(&this);
        remove.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade()
                && let Some(editor) = (this.editor)()
            {
                editor.set_link("");
            }
        });
        let weak = Rc::downgrade(&this);
        this.inactive.connect_active_notify(move |row| {
            if let Some(this) = weak.upgrade()
                && !this.updating.get()
                && let Some(editor) = (this.editor)()
            {
                let inactive = row.is_active();
                editor.change_text_settings("Links", |text| text.links_inactive = inactive);
            }
        });
        this
    }

    /// The groups: the link, the bookmarks and the styles they suggest.
    pub fn groups(&self) -> [&rows::Group; 3] {
        [&self.group, &self.bookmarks, &self.suggestions]
    }

    /// The list that a link to a bookmark chooses from: the bookmarks,
    /// then the paragraphs suggested (W101).
    fn bookmark_menu(self: &Rc<Self>) -> gtk::Popover {
        let list = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        let popover = gtk::Popover::builder()
            .child(
                &gtk::ScrolledWindow::builder()
                    .hscrollbar_policy(gtk::PolicyType::Never)
                    .propagate_natural_height(true)
                    .max_content_height(360)
                    .child(&list)
                    .build(),
            )
            .build();
        let (names, suggested) = (self.editor)()
            .map(|e| e.bookmark_choices())
            .unwrap_or_default();
        let item = |label: &str| {
            gtk::Button::builder()
                .child(
                    &gtk::Label::builder()
                        .label(label)
                        .xalign(0.0)
                        .ellipsize(gtk::pango::EllipsizeMode::End)
                        .max_width_chars(32)
                        .build(),
                )
                .css_classes(["flat"])
                .build()
        };
        let heading = |text: String| {
            gtk::Label::builder()
                .label(text)
                .xalign(0.0)
                .margin_start(6)
                .margin_top(6)
                .css_classes(["heading"])
                .build()
        };
        if !names.is_empty() {
            list.append(&heading(tr("Bookmarks")));
        }
        for name in names {
            let button = item(&name);
            let weak = Rc::downgrade(self);
            let popover = popover.downgrade();
            button.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.link.set_text(&name);
                    this.apply();
                }
                if let Some(popover) = popover.upgrade() {
                    popover.popdown();
                }
            });
            list.append(&button);
        }
        if !suggested.is_empty() {
            list.append(&heading(tr("Suggested")));
        }
        for (index, text) in suggested {
            let button = item(&text);
            let editor = self.editor.clone();
            let popover = popover.downgrade();
            button.connect_clicked(move |_| {
                if let Some(editor) = editor() {
                    editor.link_to_paragraph(index);
                }
                if let Some(popover) = popover.upgrade() {
                    popover.popdown();
                }
            });
            list.append(&button);
        }
        if list.first_child().is_none() {
            list.append(
                &gtk::Label::builder()
                    .label(tr("No Bookmarks"))
                    .margin_top(6)
                    .margin_bottom(6)
                    .css_classes(["dim-label"])
                    .build(),
            );
        }
        popover
    }

    /// Shows the styles that links suggest as bookmarks.
    fn show_suggestions(self: &Rc<Self>, format: &Format) {
        let styles = (self.editor)()
            .map(|e| e.paragraph_styles())
            .unwrap_or_default();
        let chosen = format.bookmark_suggestions.clone();
        if *self.suggestions_shown.borrow() == (chosen.clone(), styles.clone()) {
            return;
        }
        if self.suggestions_shown.borrow().1 != styles {
            for (_, row) in self.suggestion_rows.borrow_mut().drain(..) {
                self.suggested.remove(&row);
            }
            for (id, name) in &styles {
                // A style's name is text, not markup.
                let row = rows::SwitchRow::builder()
                    .title(gtk::glib::markup_escape_text(name))
                    .build();
                let weak = Rc::downgrade(self);
                row.connect_active_notify(move |_| {
                    if let Some(this) = weak.upgrade()
                        && !this.updating.get()
                    {
                        this.suggestions_changed();
                    }
                });
                self.suggested.add_row(&row);
                self.suggestion_rows.borrow_mut().push((*id, row));
            }
        }
        for (id, row) in self.suggestion_rows.borrow().iter() {
            let on = chosen.contains(id);
            if row.is_active() != on {
                row.set_active(on);
            }
        }
        self.suggested.set_subtitle(&if chosen.is_empty() {
            tr("None")
        } else {
            tr("{n} styles").replace("{n}", &chosen.len().to_string())
        });
        *self.suggestions_shown.borrow_mut() = (chosen, styles);
    }

    fn suggestions_changed(&self) {
        let Some(editor) = (self.editor)() else {
            return;
        };
        let chosen: Vec<StyleId> = self
            .suggestion_rows
            .borrow()
            .iter()
            .filter(|(_, row)| row.is_active())
            .map(|(id, _)| *id)
            .collect();
        if chosen != self.suggestions_shown.borrow().0 {
            editor.set_bookmark_suggestions(chosen);
        }
    }

    /// The kind of link chosen.
    fn chosen(&self) -> Kind {
        let kinds = self.offered.borrow().0;
        let chosen = kinds.get(self.kind.selected() as usize);
        chosen.copied().unwrap_or(Kind::Web)
    }

    /// Lists the kinds of link of the document and its sheets or slides.
    /// Returns whether they are others.
    fn offer(&self) -> bool {
        let Some(offered) = (self.editor)().map(|editor| editor.link_kinds()) else {
            return false;
        };
        let (kinds, places) = std::mem::replace(&mut *self.offered.borrow_mut(), offered.clone());
        let list = |names: &[String]| {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            gtk::StringList::new(&names)
        };
        if kinds != offered.0 {
            let names: Vec<String> = offered.0.iter().map(|kind| kind.name()).collect();
            self.kind.set_model(Some(&list(&names)));
        }
        if places != offered.1 {
            self.place.set_model(Some(&list(&offered.1)));
        }
        kinds != offered.0 || places != offered.1
    }

    /// Shows the link again as it is, without what was typed in the rows
    /// and not applied.
    pub fn refresh(self: &Rc<Self>) {
        self.shown.borrow_mut().0 = None;
        if let Some(editor) = (self.editor)() {
            self.show(&editor.format());
        }
    }

    /// Puts the cursor in the row that names where the link goes.
    pub fn focus(&self) {
        if self.place.is_visible() {
            self.place.grab_focus();
        } else {
            self.link.grab_focus();
        }
    }

    /// Shows the link at the cursor, and the bookmarks of the document.
    pub fn show(self: &Rc<Self>, format: &Format) {
        self.updating.set(true);
        let inactive = format.text_settings.links_inactive;
        if self.inactive.is_active() != inactive {
            self.inactive.set_active(inactive);
        }
        let changed = self.offer() || self.shown.borrow().0 != format.link;
        // How to make one, while there is none.
        let hint = format.link.is_none();
        let hint = hint.then(|| tr("Insert ▸ Hyperlink links the selection."));
        self.group.set_description(hint.as_deref());
        self.kind.set_visible(format.link.is_some());
        self.link.set_visible(format.link.is_some());
        let text = (self.editor)().and_then(|editor| editor.link_text());
        self.display.set_visible(text.is_some());
        let text = text.unwrap_or_default();
        if changed || self.words.replace(text.clone()) != text {
            self.display.set_text(&text);
        }
        if let Some(link) = &format.link
            && changed
        {
            let mut target = Target::parse(link);
            let kinds = self.offered.borrow().0;
            let mut kind = target.kind(kinds);
            // One that the document does not offer shows its address, but
            // the one of a presentation what it does.
            if kind.is_none() && !matches!(target, Target::Slide(_)) {
                target = Target::Web(link.to_string());
                kind = Some(Kind::Web);
            }
            if let Some(at) = kinds.iter().position(|k| Some(*k) == kind) {
                self.kind.set_selected(at as u32);
            }
            let words = if kind == Some(Kind::Slide) {
                SLIDES.len()
            } else {
                0
            };
            let listed = match &target {
                Target::Page(number) | Target::Slide(Slide::Number(number)) => {
                    Some(words + (*number as usize).saturating_sub(1))
                }
                Target::Slide(slide) => SLIDES.iter().position(|(_, s)| s == slide),
                _ => None,
            };
            if let Some(at) = listed.filter(|_| kind.is_some_and(Kind::is_listed)) {
                self.place.set_selected(at as u32);
            }
            let (first, second) = match &target {
                Target::Web(address) => (address.as_str(), ""),
                Target::Email { to, subject } => (to.as_str(), subject.as_str()),
                Target::Phone(number) => (number.as_str(), ""),
                Target::Document { file, bookmark } => (file.as_str(), bookmark.as_str()),
                Target::Bookmark(name) => (name.as_str(), ""),
                Target::Page(_) | Target::Slide(_) => ("", ""),
            };
            let number = match &target {
                Target::Page(number) => Some(number.to_string()),
                _ => None,
            };
            // A link to a slide, which only a presentation follows, shows
            // what it does and stays as it is (IOP-32).
            let slide = match &target {
                Target::Slide(slide) if kind.is_none() => Some(slide.describe()),
                _ => None,
            };
            self.kind.set_sensitive(slide.is_none());
            self.link.set_editable(slide.is_none());
            self.link
                .set_text(slide.as_deref().or(number.as_deref()).unwrap_or(first));
            self.second.set_text(second);
        }
        self.updating.set(false);
        self.show_kind();
        self.updating.set(true);
        if format.link.is_none() {
            self.place.set_visible(false);
            self.second.set_visible(false);
            self.choose.set_visible(false);
            self.pick.set_visible(false);
        }
        let names_changed = self.shown.borrow().1 != format.bookmarks;
        *self.shown.borrow_mut() = (format.link.clone(), format.bookmarks.clone());
        if names_changed {
            self.fill_bookmarks();
        }
        self.show_suggestions(format);
        self.updating.set(false);
    }

    /// Lists the bookmarks, in the order chosen.
    fn fill_bookmarks(self: &Rc<Self>) {
        for row in self.rows.borrow_mut().drain(..) {
            self.bookmarks.remove(&row);
        }
        let mut names = self.shown.borrow().1.clone();
        if self.by_name.selected() == 1 {
            names.sort_by_cached_key(|n| n.to_lowercase());
        }
        for name in &names {
            let row = self.bookmark_row(name);
            self.bookmarks.add(&row);
            self.rows.borrow_mut().push(row);
        }
    }

    /// Names the rows for the kind of link chosen.
    fn show_kind(&self) {
        let known = self.kind.is_sensitive();
        let kind = self.chosen();
        let linked = self.kind.is_visible();
        self.place.set_visible(linked && known && kind.is_listed());
        self.place.set_title(&kind.name());
        self.link.set_visible(linked && !self.place.is_visible());
        if !known {
            self.link.set_title(&tr("Link of a Presentation"));
            self.second.set_visible(false);
            self.choose.set_visible(false);
            self.pick.set_visible(false);
            return;
        }
        let (first, second) = match kind {
            Kind::Email => (tr("To"), Some(tr("Subject"))),
            Kind::Phone => (tr("Phone Number"), None),
            Kind::Document => (tr("File"), Some(tr("Bookmark in the Document"))),
            Kind::Bookmark => (tr("Bookmark"), None),
            Kind::Page => (tr("Page to Go To"), None),
            Kind::Web | Kind::Sheet | Kind::Slide => (tr("Address"), None),
        };
        self.link.set_title(&first);
        self.second.set_visible(second.is_some());
        if let Some(second) = second {
            self.second.set_title(&second);
        }
        self.choose.set_visible(kind == Kind::Document);
        self.pick.set_visible(kind == Kind::Bookmark);
    }

    /// Links the text at the cursor to what the rows say.
    fn apply(&self) {
        let Some(editor) = (self.editor)() else {
            return;
        };
        if !self.kind.is_sensitive() {
            return;
        }
        let first = self.link.text().to_string();
        let second = self.second.text().to_string();
        let place = self.place.selected() as usize;
        let kind = self.chosen();
        // A link to a slide that is no longer there shows none of the list.
        if kind.is_listed() && place >= self.offered.borrow().1.len() {
            return;
        }
        let target = match kind {
            Kind::Sheet => Target::Page(place as u32 + 1),
            Kind::Slide => match SLIDES.get(place) {
                Some((_, slide)) => Target::Slide(*slide),
                None => Target::Page((place - SLIDES.len()) as u32 + 1),
            },
            Kind::Email => Target::Email {
                to: first,
                subject: second,
            },
            Kind::Phone => Target::Phone(first),
            Kind::Document => Target::Document {
                file: first,
                bookmark: second,
            },
            Kind::Bookmark => Target::Bookmark(first),
            // An empty row takes the link away; a page that is not in the
            // document leaves it as it was (B-079).
            Kind::Page if first.trim().is_empty() => Target::Page(0),
            Kind::Page => match first
                .trim()
                .parse()
                .ok()
                .filter(|n| (1..=editor.page_count()).contains(n))
            {
                Some(number) => Target::Page(number),
                None => {
                    self.link.error_bell();
                    let shown = self.shown.borrow().0.clone();
                    let number = shown.as_deref().map(Target::parse).and_then(|t| match t {
                        Target::Page(n) => Some(n.to_string()),
                        _ => None,
                    });
                    self.link.set_text(number.as_deref().unwrap_or(""));
                    return;
                }
            },
            Kind::Web => Target::Web(first),
        };
        let empty = matches!(&target, Target::Web(a) | Target::Bookmark(a) if a.is_empty())
            || matches!(&target, Target::Phone(n) if !n.chars().any(|c| c.is_ascii_digit()))
            || matches!(&target, Target::Email { to, .. } if to.is_empty())
            || matches!(&target, Target::Page(0))
            || matches!(&target, Target::Document { file, .. } if file.is_empty());
        editor.set_link(&if empty { String::new() } else { target.link() });
    }

    /// Asks for the document that the link opens.
    fn choose_document(self: &Rc<Self>, button: &gtk::Button) {
        let dialog = gtk::FileDialog::builder()
            .title(tr("Choose Document"))
            .modal(true)
            .build();
        let window = button.root().and_downcast::<gtk::Window>();
        let weak = Rc::downgrade(self);
        dialog.open(
            window.as_ref(),
            gtk::gio::Cancellable::NONE,
            move |result| {
                if let (Some(this), Ok(file)) = (weak.upgrade(), result) {
                    this.link.set_text(&file.uri());
                    this.apply();
                }
            },
        );
    }

    fn bookmark_row(self: &Rc<Self>, name: &Arc<str>) -> rows::EntryRow {
        let row = rows::EntryRow::builder()
            .title(tr("Bookmark"))
            .text(&**name)
            .build();
        let go = icon_button("go-next-symbolic", &tr("Go to Bookmark"));
        let remove = icon_button("user-trash-symbolic", &tr("Remove Bookmark"));
        row.add_suffix(&go);
        row.add_suffix(&remove);
        let editor = self.editor.clone();
        let old = name.clone();
        row.connect_apply(move |row| {
            if let Some(editor) = editor() {
                editor.rename_bookmark(&old, &row.text());
            }
        });
        let editor = self.editor.clone();
        let old = name.clone();
        go.connect_clicked(move |_| {
            if let Some(editor) = editor() {
                editor.go_to_bookmark(&old);
                editor.focus();
            }
        });
        let editor = self.editor.clone();
        let old = name.clone();
        remove.connect_clicked(move |_| {
            if let Some(editor) = editor() {
                editor.rename_bookmark(&old, "");
            }
        });
        row
    }
}

/// The ranges of a table of contents, as Insert > Table of Contents and
/// the Range of the Format pane name them in Pages 15.4 (W100).
pub const TOC_SCOPES: [(TocScope, &str); 3] = [
    (TocScope::Document, n_("Document")),
    (TocScope::Section, n_("Section")),
    (TocScope::NextTable, n_("To Next Occurrence")),
];

/// The Table of Contents group of the Inspector.
pub struct TocGroup {
    group: rows::Group,
    /// Which paragraphs the table at the cursor lists (W100).
    range: rows::ComboRow,
    page_links: rows::SwitchRow,
    styles: rows::ExpanderRow,
    /// For each paragraph style, whether it is listed, and whether its
    /// entries show their page number: Pages' "#" column.
    rows: RefCell<Vec<(StyleId, rows::SwitchRow, gtk::ToggleButton)>>,
    shown: RefCell<(TocSettings, Vec<(StyleId, String)>)>,
    updating: Cell<bool>,
    editor: EditorOf,
}

impl TocGroup {
    /// The group for the editor of a window.
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let page_links = rows::SwitchRow::builder()
            .title(tr("Make Page Numbers Links"))
            .active(true)
            .build();
        let styles = rows::ExpanderRow::builder()
            .title(tr("Styles to Include"))
            .build();
        let range = rows::ComboRow::builder()
            .title(tr("Range"))
            .subtitle(tr("The paragraphs that the table at the cursor lists"))
            .model(&crate::tab_stops::string_list(
                TOC_SCOPES.iter().map(|(_, name)| tr(name)),
            ))
            .visible(false)
            .build();
        let update = gtk::Button::builder()
            .label(tr("Update Now"))
            .valign(gtk::Align::Center)
            .build();
        let group = rows::Group::builder()
            .title(tr("Table of Contents"))
            .description(tr(
                "Insert ▸ Table of Contents adds one before the paragraph of the cursor.",
            ))
            .header_suffix(&update)
            .build();
        group.add(&range);
        group.add(&styles);
        group.add(&page_links);
        let this = Rc::new(Self {
            group,
            range,
            page_links,
            styles,
            rows: RefCell::new(Vec::new()),
            shown: RefCell::new(Default::default()),
            updating: Cell::new(false),
            editor,
        });
        let weak = Rc::downgrade(&this);
        update.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade()
                && let Some(editor) = (this.editor)()
            {
                editor.update_tables_of_contents();
            }
        });
        let weak = Rc::downgrade(&this);
        this.range.connect_selected_notify(move |row| {
            if let Some(this) = weak.upgrade()
                && !this.updating.get()
                && let Some((scope, _)) = TOC_SCOPES.get(row.selected() as usize)
                && let Some(editor) = (this.editor)()
            {
                editor.set_toc_scope(*scope);
            }
        });
        let weak = Rc::downgrade(&this);
        this.page_links.connect_active_notify(move |_| {
            if let Some(this) = weak.upgrade()
                && !this.updating.get()
            {
                this.changed();
            }
        });
        this
    }

    /// The group.
    pub fn widget(&self) -> &rows::Group {
        &self.group
    }

    /// Shows what tables of contents list.
    pub fn show(self: &Rc<Self>, format: &Format) {
        let styles = (self.editor)()
            .map(|e| e.paragraph_styles())
            .unwrap_or_default();
        let toc = format.text_settings.toc.clone();
        self.updating.set(true);
        self.range.set_visible(format.toc_scope.is_some());
        if let Some(scope) = format.toc_scope
            && let Some(at) = TOC_SCOPES.iter().position(|(s, _)| *s == scope)
            && self.range.selected() != at as u32
        {
            self.range.set_selected(at as u32);
        }
        if self.shown.borrow().1 != styles {
            for (_, row, _) in self.rows.borrow_mut().drain(..) {
                self.styles.remove(&row);
            }
            for (id, name) in &styles {
                // A style's name is text, not markup: "Header & Footer".
                let row = rows::SwitchRow::builder()
                    .title(gtk::glib::markup_escape_text(name))
                    .build();
                let number = gtk::ToggleButton::builder()
                    .label("#")
                    .tooltip_text(tr("Show Page Number"))
                    .valign(gtk::Align::Center)
                    .active(true)
                    .css_classes(["flat"])
                    .build();
                row.add_suffix(&number);
                let weak = Rc::downgrade(self);
                row.connect_active_notify(move |_| {
                    if let Some(this) = weak.upgrade()
                        && !this.updating.get()
                    {
                        this.changed();
                    }
                });
                let weak = Rc::downgrade(self);
                number.connect_toggled(move |_| {
                    if let Some(this) = weak.upgrade()
                        && !this.updating.get()
                    {
                        this.changed();
                    }
                });
                self.styles.add_row(&row);
                self.rows.borrow_mut().push((*id, row, number));
            }
        }
        for (id, row, number) in self.rows.borrow().iter() {
            let level = toc.level(*id);
            if row.is_active() != level.is_some() {
                row.set_active(level.is_some());
            }
            let shown = level.is_none_or(|l| l.page_number);
            if number.is_active() != shown {
                number.set_active(shown);
            }
            number.set_sensitive(level.is_some());
        }
        let links = toc.levels.is_empty() || toc.page_links;
        if self.page_links.is_active() != links {
            self.page_links.set_active(links);
        }
        let listed = toc.levels.len();
        self.styles.set_subtitle(&if listed == 0 {
            tr("Headings, once a table is inserted")
        } else {
            tr("{n} styles").replace("{n}", &listed.to_string())
        });
        *self.shown.borrow_mut() = (toc, styles);
        self.updating.set(false);
    }

    fn changed(&self) {
        let Some(editor) = (self.editor)() else {
            return;
        };
        let (old, styles) = self.shown.borrow().clone();
        let body = editor.styles().default_paragraph();
        let levels = self
            .rows
            .borrow()
            .iter()
            .filter(|(_, row, _)| row.is_active())
            .map(|(id, _, number)| {
                let entry = old.level(*id).map_or_else(
                    || {
                        let name = styles
                            .iter()
                            .find(|(s, _)| s == id)
                            .map(|(_, n)| format!("TOC {n}"))
                            .unwrap_or_default();
                        styles
                            .iter()
                            .find(|(_, n)| *n == name)
                            .map_or(body, |(s, _)| *s)
                    },
                    |l| l.entry,
                );
                TocLevel {
                    style: *id,
                    entry,
                    page_number: number.is_active(),
                }
            })
            .collect();
        let toc = TocSettings {
            levels,
            page_links: self.page_links.is_active(),
        };
        if toc != old {
            editor.set_toc(toc);
        }
    }
}

#[cfg(test)]
mod tests {
    use desk_model::Document;

    use super::*;
    use crate::editing::{NewShape, TextEditor};
    use crate::view::DocumentView;

    /// The rows of the link that show, with what they have.
    fn rows_shown(links: &LinksGroup) -> Vec<String> {
        let of_list = |row: &rows::ComboRow| {
            let item = row.selected_item().and_downcast::<gtk::StringObject>();
            item.map(|item| item.string().to_string())
        };
        let listed = [&links.kind, &links.place]
            .into_iter()
            .filter(|row| row.is_visible())
            .filter_map(of_list);
        let typed = [&links.link, &links.second]
            .into_iter()
            .filter(|row| row.is_visible())
            .map(|row| row.text().to_string());
        listed.chain(typed).collect()
    }

    /// A document with a shape on its first page, sheet or slide, and the
    /// rows of the link over it.
    fn linked(document: Document) -> (DocumentView, TextEditor, Rc<LinksGroup>) {
        let view = DocumentView::new();
        let editor = TextEditor::new(&view, document);
        let shown = editor.clone();
        let links = LinksGroup::new(Rc::new(move || Some(shown.clone())));
        (view, editor, links)
    }

    /// T154, S202 (B-169 AC-8 to AC-11).
    #[test]
    fn t154_s202_each_document_links_to_its_own_places() {
        crate::with_gtk(|| {
            let mut sheets = desk_model::Editor::new(Document::new_spreadsheet("Costs", "Table"));
            let first = sheets.document().sheets().unwrap()[0].id;
            sheets
                .edit("Sheet", |edit| edit.add_sheet(Some(first), "Plan", "Table"))
                .unwrap();
            let mut slides = desk_model::Editor::new(Document::new_presentation());
            slides
                .edit("Slides", |edit| {
                    edit.add_layout_page(0)?;
                    edit.add_layout_page(1)
                })
                .unwrap();
            let cases = [
                (
                    sheets.document().clone(),
                    vec!["Webpage", "Email Message", "Phone Number", "Sheet"],
                    vec!["Webpage", "https://"],
                    3,
                    vec!["Sheet", "Costs 1"],
                    ("Plan 1", "desk:page/2"),
                ),
                (
                    slides.document().clone(),
                    vec!["Slide", "Webpage", "Email Message", "Phone Number"],
                    vec!["Slide", "Next Slide"],
                    0,
                    vec!["Slide", "Next Slide"],
                    ("Slide 3", "desk:page/3"),
                ),
            ];
            for (document, kinds, new, listed, at_first, (place, address)) in cases {
                let (view, editor, links) = linked(document);
                editor.insert_shape(NewShape::Rectangle);
                let shape = editor.selected_objects()[0];
                editor.insert_link();
                links.show(&editor.format());
                let model = links.kind.model().unwrap();
                let model = model.downcast_ref::<gtk::StringList>().unwrap().clone();
                let names: Vec<String> = (0..model.n_items())
                    .filter_map(|i| model.string(i))
                    .map(|name| name.to_string())
                    .collect();
                assert_eq!(names, kinds);
                assert_eq!(rows_shown(&links), new);

                // A place of a list links as it is chosen.
                let link = || {
                    let document = editor.document();
                    let object = document.objects().get(shape).unwrap();
                    object.link.as_deref().map(str::to_owned)
                };
                let choose = |name: &str| {
                    let places = links.offered.borrow().1.clone();
                    let at = places.iter().position(|place| place == name).unwrap();
                    links.place.set_selected(at as u32);
                    links.show(&editor.format());
                };
                links.kind.set_selected(listed);
                links.show(&editor.format());
                assert_eq!(rows_shown(&links), at_first);
                choose(place);
                assert_eq!(link().as_deref(), Some(address));
                assert_eq!(rows_shown(&links), [kinds[listed as usize], place]);

                // Following it shows the sheet or the slide.
                editor.open_link(address);
                let last = editor.page_count() as usize - 1;
                assert_eq!(view.current_page(), Some(last));
                editor.open_link("desk:page/1");
                assert_eq!(view.current_page(), Some(0));

                // A phone number is typed.
                editor.select_objects(vec![shape]);
                links.show(&editor.format());
                let phone = kinds.iter().position(|k| *k == "Phone Number").unwrap();
                links.kind.set_selected(phone as u32);
                links.link.set_text("+1 555 0100");
                links.apply();
                links.show(&editor.format());
                assert_eq!(link().as_deref(), Some("tel:+15550100"));
                editor.set_link("");
                links.show(&editor.format());
                assert_eq!(rows_shown(&links), [""; 0]);
            }
        });
    }

    /// S202 (B-169 AC-10): the places of a slide counted from the one in
    /// sight, and those of a slideshow, which go nowhere here.
    #[test]
    fn s202_a_link_goes_to_the_next_and_to_the_last_slide() {
        crate::with_gtk(|| {
            let mut slides = desk_model::Editor::new(Document::new_presentation());
            slides
                .edit("Slides", |edit| {
                    edit.add_layout_page(0)?;
                    edit.add_layout_page(1)
                })
                .unwrap();
            let (view, editor, _links) = linked(slides.document().clone());
            for (link, shown) in [
                ("next", 1),
                ("last-viewed", 1),
                ("exit", 1),
                ("next", 2),
                ("next", 2),
                ("previous", 1),
                ("last", 2),
                ("first", 0),
                ("previous", 0),
                ("2", 1),
            ] {
                editor.open_link(&format!("desk:slide/{link}"));
                assert_eq!(view.current_page(), Some(shown), "{link}");
            }
            // In a text document it says what it does, and stays.
            let (_view, editor, words) = linked(Document::new_page_layout());
            editor.insert_shape(NewShape::Rectangle);
            editor.insert_link();
            editor.set_link("desk:slide/next");
            words.show(&editor.format());
            assert!(!words.kind.is_sensitive());
            assert_eq!(words.link.text(), "Goes to the next slide");
        });
    }

    /// T154 (B-169 AC-13): Display, the text of a link, in the popover.
    #[test]
    fn t154_the_popover_of_a_link_changes_its_text() {
        crate::with_gtk(|| {
            let (_view, editor, links) = linked(Document::new_word_processing());
            editor.replace_selection("Typing", "notes");
            editor.select_all();
            editor.insert_link();
            editor.set_link("https://a.org");
            // In its popover, still closed, which opens as tall as the rows.
            let popover = gtk::Popover::builder()
                .child(links.groups()[0].widget())
                .build();
            links.refresh();
            assert!(links.link.get_visible() && links.kind.is_visible());
            popover.set_child(None::<&gtk::Widget>);
            assert_eq!(links.display.text(), "notes");
            links.display.set_text("summary");
            links.display.emit_by_name::<()>("entry-activated", &[]);
            assert_eq!(editor.link_text().as_deref(), Some("summary"));
            // What was typed and not applied goes when it opens again.
            links.link.set_text("half an addr");
            links.show(&editor.format());
            assert_eq!(links.link.text(), "half an addr");
            links.refresh();
            assert_eq!(links.link.text(), "https://a.org");
            // An object has no such text.
            editor.insert_shape(NewShape::Rectangle);
            editor.insert_link();
            links.refresh();
            assert!(!links.display.is_visible());
        });
    }

    /// B-261, the survey of Pages (PS-0088, PS-0435 to PS-0437, PS-2038,
    /// PS-2039, PS-2052): the bookmarks of the document are listed, named,
    /// found and taken away, and a link chooses one of them or a
    /// paragraph of the styles suggested.
    #[test]
    fn b261_the_bookmarks_are_listed_and_a_link_chooses_one() {
        crate::with_gtk(|| {
            fn button(row: &impl IsA<gtk::Widget>, tooltip: &str) -> gtk::Button {
                let mut todo: Vec<gtk::Widget> = vec![row.clone().upcast()];
                while let Some(widget) = todo.pop() {
                    if widget.tooltip_text().as_deref() == Some(tooltip) {
                        return widget.downcast().unwrap();
                    }
                    let mut child = widget.first_child();
                    while let Some(c) = child {
                        child = c.next_sibling();
                        todo.push(c);
                    }
                }
                panic!("no button {tooltip}");
            }
            /// The names of the items of the popover, and one to press.
            fn items(popover: &gtk::Popover) -> Vec<(String, Option<gtk::Button>)> {
                let mut todo: Vec<gtk::Widget> = popover.child().into_iter().collect();
                let mut found = Vec::new();
                while let Some(widget) = todo.pop() {
                    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                        let button = widget.parent().and_downcast::<gtk::Button>();
                        found.push((label.label().to_string(), button));
                        continue;
                    }
                    let mut child = widget.last_child();
                    while let Some(c) = child {
                        child = c.prev_sibling();
                        todo.push(c);
                    }
                }
                found
            }
            let mut document = crate::with_ready_styles(Document::new_word_processing());
            let heading = document
                .styles()
                .by_name(desk_model::StyleFamily::Paragraph, "Heading 2")
                .unwrap()
                .id();
            document
                .transact("Text", |edit| {
                    let start = edit.document().start();
                    edit.insert_text(start, "west\nA part\neast")?;
                    let part = edit.document().body().get(1).unwrap().id();
                    let part = desk_model::Position::new(part, 0);
                    edit.set_paragraph_style(part, part, heading)
                })
                .unwrap();
            let (_view, editor, links) = linked(document);
            let show = || links.show(&editor.format());
            let names = || -> Vec<String> {
                let rows = links.rows.borrow();
                rows.iter().map(|row| row.text().to_string()).collect()
            };
            show();
            // With no bookmark, the group says how to add one.
            assert!(names().is_empty());
            assert!(links.bookmarks.description().is_some_and(|d| !d.is_empty()));
            assert_eq!(
                items(&links.bookmark_menu())
                    .iter()
                    .map(|(n, _)| n.as_str())
                    .collect::<Vec<_>>(),
                ["Suggested", "A part"]
            );
            for paragraph in [0, 2] {
                editor.go_to_paragraph(paragraph);
                editor.insert_bookmark();
            }
            show();
            assert_eq!(names(), ["west", "east"]);
            links.by_name.set_selected(1);
            assert_eq!(names(), ["east", "west"]);
            // A new name, then the place, then none.
            let row = links.rows.borrow()[1].clone();
            row.set_text("sunset");
            row.emit_by_name::<()>("entry-activated", &[]);
            show();
            assert_eq!(names(), ["east", "sunset"]);
            let row = links.rows.borrow()[1].clone();
            button(&*row, "Go to Bookmark").emit_clicked();
            assert_eq!(
                editor.selection().ordered().0,
                crate::text_nav::Spot::new(0, 0)
            );
            assert_eq!(
                editor.selection().ordered().1,
                crate::text_nav::Spot::new(0, 4)
            );
            // The paragraph east goes to each of them.
            let press = |name: &str| {
                let menu = links.bookmark_menu();
                let found = items(&menu).into_iter().find(|(n, _)| n == name);
                found.unwrap().1.unwrap().emit_clicked();
                show();
                editor.format().link.unwrap().to_string()
            };
            editor.go_to_bookmark("east");
            editor.set_link("https://desk.example/");
            show();
            let bookmark = links
                .offered
                .borrow()
                .0
                .iter()
                .position(|k| *k == Kind::Bookmark);
            links.kind.set_selected(bookmark.unwrap() as u32);
            assert_eq!(press("sunset"), "#sunset");
            let to_part = press("A part");
            assert_eq!(to_part, "#A part");
            show();
            assert_eq!(names(), ["A part", "east", "sunset"]);
            let row = links.rows.borrow()[2].clone();
            button(&*row, "Remove Bookmark").emit_clicked();
            show();
            assert_eq!(names(), ["A part", "east"]);
            // Heading 2 and Heading 3 are suggested from the start, and the
            // rows choose others.
            let on = || -> Vec<String> {
                let styles = editor.paragraph_styles();
                let rows = links.suggestion_rows.borrow();
                rows.iter()
                    .filter(|(_, row)| row.is_active())
                    .filter_map(|(id, _)| styles.iter().find(|(s, _)| s == id))
                    .map(|(_, name)| name.clone())
                    .collect()
            };
            assert_eq!(on(), ["Heading 2", "Heading 3"]);
            assert_eq!(links.suggested.subtitle(), "2 styles");
            let row = links
                .suggestion_rows
                .borrow()
                .iter()
                .find(|(id, _)| *id == heading)
                .unwrap()
                .1
                .clone();
            row.set_active(false);
            show();
            assert_eq!(on(), ["Heading 3"]);
            assert!(editor.bookmark_choices().1.is_empty());
        });
    }

    /// B-261, the survey of Pages (PS-2105, PS-2106): the group of the
    /// table of contents sets its range, the styles that it lists, which
    /// of them show the page, and whether the numbers are links.
    #[test]
    fn b261_the_rows_of_a_table_of_contents_change_it() {
        crate::with_gtk(|| {
            let document = crate::with_ready_styles(Document::new_word_processing());
            let view = DocumentView::new();
            let editor = TextEditor::new(&view, document);
            editor.replace_selection("Typing", "Chapter one");
            let shown = editor.clone();
            let group = TocGroup::new(Rc::new(move || Some(shown.clone())));
            let show = || group.show(&editor.format());
            show();
            // The range is that of a table, with none at the cursor.
            assert!(!group.range.is_visible());
            editor.insert_table_of_contents();
            editor.go_to_paragraph(0);
            show();
            assert!(group.range.is_visible());
            for (index, (scope, _)) in TOC_SCOPES.into_iter().enumerate().rev() {
                group.range.set_selected(index as u32);
                assert_eq!(editor.format().toc_scope, Some(scope));
                show();
            }
            let row = |name: &str| {
                let styles = editor.paragraph_styles();
                let (id, _) = styles.iter().find(|(_, n)| n == name).unwrap();
                let rows = group.rows.borrow();
                let (_, row, number) = rows.iter().find(|(style, ..)| style == id).unwrap();
                (*id, row.clone(), number.clone())
            };
            let (id, body, number) = row("Body");
            let level = || {
                show();
                editor.format().text_settings.toc.level(id).copied()
            };
            assert!(level().is_none() && !number.is_sensitive());
            body.set_active(true);
            assert!(level().unwrap().page_number && number.is_sensitive());
            number.set_active(false);
            assert!(!level().unwrap().page_number);
            body.set_active(false);
            assert!(level().is_none());
            let links = || editor.format().text_settings.toc.page_links;
            let before = links();
            group.page_links.set_active(!before);
            assert_eq!(links(), !before);
        });
    }
}
