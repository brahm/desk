// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Export dialog: one dialog with a tab for each format that the app
//! declares, as the sheet of iWork 16.0 (SF-15, B-151). Each item of
//! Export To opens it in the tab of its format. Save asks where, and gives
//! the window what writes the file. What the file holds is made in
//! [`crate::export`].

use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::editing::TextEditor;
use crate::export::{self, Accessibility, EPUB, FileKind, ImageQuality, PDF, PdfOptions, WORD};
use crate::i18n::{n_, tr};
use crate::password::ExportPassword;
use crate::{EpubFn, EpubSettings, WordFn};

/// Makes the bytes of a file from the document, as the dialog was asked.
pub type Write = Box<dyn FnOnce(&TextEditor) -> Result<Vec<u8>, String>>;

/// Gives what writes the file to what follows, once all that a format
/// asks before the Save dialog was answered.
type Choose = Box<dyn Fn(Box<dyn FnOnce(Write)>)>;

/// A format of the dialog: its tab.
pub struct Format {
    kind: FileKind,
    /// The name of its tab, which is that of the format.
    name: &'static str,
    page: gtk::Widget,
    /// Its password, whose rows turn Save on and off.
    password: Option<Rc<ExportPassword>>,
    choose: Choose,
}

/// What the EPUB tab offers before it asks: the title, the author and
/// the language that the document gives, whether it is a page layout
/// document, which only a fixed layout holds, and whether it has styles
/// that a table of contents lists.
#[derive(Default)]
pub struct EpubDefaults {
    /// The title.
    pub title: String,
    /// The author.
    pub author: String,
    /// The language, as a BCP 47 tag; empty when the document has none.
    pub language: String,
    /// Whether it is a page layout document.
    pub page_layout: bool,
    /// Whether its tables of contents list styles.
    pub has_toc: bool,
}

/// The categories that the EPUB tab offers (EXP-09); any other can be
/// typed.
const CATEGORIES: [&str; 31] = [
    n_("Architecture"),
    n_("Art"),
    n_("Biography"),
    n_("Business"),
    n_("Children"),
    n_("Comics"),
    n_("Computers"),
    n_("Cooking"),
    n_("Crafts"),
    n_("Drama"),
    n_("Economics"),
    n_("Education"),
    n_("Family and Home"),
    n_("Fiction"),
    n_("Games"),
    n_("Gardening"),
    n_("Health"),
    n_("History"),
    n_("Humor"),
    n_("Law"),
    n_("Medicine"),
    n_("Music"),
    n_("Nature"),
    n_("Philosophy"),
    n_("Poetry"),
    n_("Politics"),
    n_("Psychology"),
    n_("Religion"),
    n_("Science"),
    n_("Sports"),
    n_("Travel"),
];

/// A list of rows, as each tab has.
fn rows() -> gtk::ListBox {
    gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build()
}

/// A row that chooses one of `items`.
fn choice(title: &str, items: &[String], selected: u32) -> adw::ComboRow {
    let items: Vec<&str> = items.iter().map(String::as_str).collect();
    adw::ComboRow::builder()
        .title(title)
        .use_underline(true)
        .model(&gtk::StringList::new(&items))
        .selected(selected)
        .build()
}

impl Format {
    /// PDF (W173, EXP-05). The comments are offered only when the document
    /// has some.
    pub fn pdf(has_comments: bool) -> Self {
        let list = rows();
        let labels: Vec<String> = ImageQuality::ALL.iter().map(|q| q.label()).collect();
        let quality = choice(&tr("_Image Quality"), &labels, 2);
        list.append(&quality);
        let comments = adw::SwitchRow::builder()
            .title(tr("Include Co_mments"))
            .use_underline(true)
            .sensitive(has_comments)
            .build();
        list.append(&comments);
        let password = Rc::new(ExportPassword::new(&list));
        // Closed at first, as in Pages (PS-1966).
        let labels = Accessibility::ALL.map(Accessibility::label);
        let accessibility = choice(&tr("_Accessibility"), &labels, 0);
        accessibility.set_subtitle(&tr(
            "Marks the headings, lists, tables and figures for screen readers. Default leaves out the cells of tables of 10,000 cells or more.",
        ));
        let advanced = adw::ExpanderRow::builder()
            .title(tr("Advanced Options"))
            .build();
        advanced.add_row(&accessibility);
        list.append(&advanced);
        let page = gtk::Box::new(gtk::Orientation::Vertical, 12);
        page.append(&list);
        page.append(
            &gtk::Label::builder()
                .label(tr(
                    "To choose the pages or to put more than one on a sheet, use Print.",
                ))
                .wrap(true)
                .xalign(0.0)
                .css_classes(["caption", "dim-label"])
                .build(),
        );
        let asked = password.clone();
        Self::with_password(
            PDF,
            "PDF",
            page.upcast(),
            password,
            Box::new(move |next| {
                let options = PdfOptions {
                    quality: ImageQuality::ALL
                        .get(quality.selected() as usize)
                        .copied()
                        .unwrap_or_default(),
                    comments: comments.is_active(),
                    accessibility: Accessibility::ALL
                        .get(accessibility.selected() as usize)
                        .copied()
                        .unwrap_or_default(),
                };
                let password = asked.password();
                next(Box::new(move |editor| {
                    export::pdf_bytes(editor, options, password.as_deref())
                }));
            }),
        )
    }

    /// Word (W172, EXP-08), written by `write`.
    pub fn word(write: WordFn) -> Self {
        let list = rows();
        let password = Rc::new(ExportPassword::new(&list));
        let asked = password.clone();
        Self::with_password(
            WORD,
            "Word",
            list.upcast(),
            password,
            Box::new(move |next| {
                let password = asked.password();
                next(Box::new(move |editor| {
                    export::docx_bytes(editor, write, password.as_deref())
                }));
            }),
        )
    }

    /// Whether what the tab asks is answered.
    fn valid(&self) -> bool {
        self.password.as_ref().is_none_or(|p| p.valid())
    }

    /// A format whose files take a password.
    fn with_password(
        kind: FileKind,
        name: &'static str,
        page: gtk::Widget,
        password: Rc<ExportPassword>,
        choose: Choose,
    ) -> Self {
        Self {
            kind,
            name,
            page,
            password: Some(password),
            choose,
        }
    }

    /// EPUB, as the tab of Pages 16.0 asks for it (W032, W174, EXP-09),
    /// written by `write`: the title, the author, the cover, the layout,
    /// and in Advanced Options the category, the language, the table of
    /// contents and the fonts.
    pub fn epub(
        window: &gtk::Window,
        folder: Option<&Path>,
        defaults: &EpubDefaults,
        write: EpubFn,
    ) -> Self {
        let list = rows();
        let entry = |title: &str, text: &str| {
            adw::EntryRow::builder()
                .title(title)
                .use_underline(true)
                .text(text)
                .build()
        };
        let title = entry(&tr("_Title"), &defaults.title);
        list.append(&title);
        let author = entry(&tr("_Author"), &defaults.author);
        list.append(&author);
        let covers = [tr("None"), tr("First Page"), tr("Picture…")];
        let cover = choice(&tr("C_over"), &covers, 1);
        list.append(&cover);
        // A page layout document has no text that flows.
        let layouts = [tr("Reflowable"), tr("Fixed Layout")];
        let layout = choice(&tr("La_yout"), &layouts, u32::from(defaults.page_layout));
        layout.set_sensitive(!defaults.page_layout);
        list.append(&layout);
        let spreads = [tr("Single Page"), tr("Two Pages")];
        let spread = choice(&tr("_View As"), &spreads, 0);
        list.append(&spread);
        let explain = {
            let spread = spread.clone();
            move |layout: &adw::ComboRow| {
                let fixed = layout.selected() == 1;
                spread.set_visible(fixed);
                layout.set_subtitle(&if fixed {
                    tr("Each page looks as it does in the document")
                } else {
                    tr("The text adapts to the screen, and the reader chooses the size of the letters")
                });
            }
        };
        explain(&layout);
        layout.connect_selected_notify(explain);

        let advanced = adw::ExpanderRow::builder()
            .title(tr("Advanced Options"))
            .build();
        let category = entry(&tr("Cate_gory"), "");
        category.add_suffix(&category_menu(&category));
        advanced.add_row(&category);
        let (tags, names, chosen) = languages(&defaults.language);
        let language = choice(&tr("_Language"), &names, chosen);
        advanced.add_row(&language);
        let switch = |title: &str, active: bool| {
            adw::SwitchRow::builder()
                .title(title)
                .use_underline(true)
                .active(active)
                .build()
        };
        let toc = switch(&tr("_Use Table of Contents"), defaults.has_toc);
        toc.set_subtitle(&tr(
            "The contents of the book list the styles of the table of contents",
        ));
        toc.set_sensitive(defaults.has_toc);
        advanced.add_row(&toc);
        let fonts = switch(&tr("_Embed Fonts"), true);
        advanced.add_row(&fonts);
        list.append(&advanced);

        let window = window.clone();
        let folder = folder.map(Path::to_owned);
        let picked = cover.clone();
        Self {
            kind: EPUB,
            name: "EPUB",
            page: list.upcast(),
            password: None,
            choose: Box::new(move |next| {
                let settings = EpubSettings {
                    title: title.text().trim().to_owned(),
                    author: author.text().trim().to_owned(),
                    first_page_cover: picked.selected() == 1,
                    cover: None,
                    fixed: layout.selected() == 1,
                    two_pages: spread.selected() == 1,
                    category: category.text().trim().to_owned(),
                    language: tags
                        .get(language.selected() as usize)
                        .cloned()
                        .unwrap_or_default(),
                    use_toc: toc.is_active(),
                    embed_fonts: fonts.is_active(),
                };
                let write = move |settings: EpubSettings| -> Write {
                    Box::new(move |editor| export::epub_bytes(editor, &settings, write))
                };
                if picked.selected() == 2 {
                    export::ask_cover(&window, folder.as_deref(), move |cover| {
                        next(write(EpubSettings {
                            cover: Some(cover),
                            ..settings
                        }));
                    });
                } else {
                    next(write(settings));
                }
            }),
        }
    }
}

/// The button that opens the list of categories, which fills `row`.
fn category_menu(row: &adw::EntryRow) -> gtk::MenuButton {
    let menu = gio::Menu::new();
    let mut names = CATEGORIES.map(tr);
    names.sort_by_key(|name| name.to_lowercase());
    for name in names {
        let item = gio::MenuItem::new(Some(&name.replace('_', "__")), None);
        item.set_action_and_target_value(Some("export.category"), Some(&name.to_variant()));
        menu.append_item(&item);
    }
    let pick = gio::ActionEntry::builder("category")
        .parameter_type(Some(glib::VariantTy::STRING))
        .activate(glib::clone!(
            #[weak]
            row,
            move |_, _, name| {
                if let Some(name) = name.and_then(glib::Variant::str) {
                    row.set_text(name);
                }
            }
        ))
        .build();
    let actions = gio::SimpleActionGroup::new();
    actions.add_action_entries([pick]);
    row.insert_action_group("export", Some(&actions));
    gtk::MenuButton::builder()
        .icon_name("pan-down-symbolic")
        .tooltip_text(tr("Categories"))
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .menu_model(&menu)
        .build()
}

/// The tags and the names of the languages a book can be in, and the one
/// that `tag` says: with it first when it is not among those Desk names,
/// and with none first when the document has no language.
fn languages(tag: &str) -> (Vec<String>, Vec<String>, u32) {
    let (mut tags, mut names): (Vec<String>, Vec<String>) = crate::language_region::names()
        .into_iter()
        .map(|(tag, name)| (tag.to_owned(), name))
        .unzip();
    let base = tag.split('-').next().unwrap_or_default();
    let at = tags
        .iter()
        .position(|t| t == tag)
        .or_else(|| tags.iter().position(|t| t == base));
    let at = match at {
        // The document says more than the language, as its region.
        Some(at) => {
            tag.clone_into(&mut tags[at]);
            at
        }
        None => {
            tags.insert(0, tag.to_owned());
            names.insert(
                0,
                if tag.is_empty() {
                    tr("None")
                } else {
                    tag.to_owned()
                },
            );
            0
        }
    };
    (tags, names, at as u32)
}

/// Shows the dialog in the tab of the format whose files end in
/// `extension`, and once Save is chosen and the place too, calls `chosen`
/// with what writes the file. Cancel in the Save dialog comes back here.
pub fn present(
    window: &gtk::Window,
    formats: Vec<Format>,
    extension: &str,
    folder: Option<&Path>,
    stem: &str,
    chosen: impl Fn(Write, PathBuf) + 'static,
) {
    let (dialog, save, shown) = build(formats, extension);
    let folder = folder.map(Path::to_owned);
    let stem = stem.to_owned();
    let chosen = Rc::new(chosen);
    save.connect_clicked(glib::clone!(
        #[weak]
        dialog,
        #[weak]
        window,
        move |_| {
            let Some(format) = shown() else { return };
            // A password asked for but not typed twice never becomes an
            // export without one.
            if !format.valid() {
                return;
            }
            let (kind, folder, stem) = (format.kind, folder.clone(), stem.clone());
            let chosen = chosen.clone();
            (format.choose)(Box::new(move |write| {
                export::ask_file(&window, kind, folder.as_deref(), &stem, move |path| {
                    dialog.close();
                    chosen(write, path);
                });
            }));
        }
    ));
    dialog.present(Some(window));
}

/// Gives the format whose tab shows.
type Shown = Rc<dyn Fn() -> Option<Rc<Format>>>;

/// The dialog, its Save button, which is off while the tab that shows
/// waits for a password, and what gives the format that shows.
fn build(formats: Vec<Format>, extension: &str) -> (adw::Dialog, gtk::Button, Shown) {
    let formats: Vec<Rc<Format>> = formats.into_iter().map(Rc::new).collect();
    let header = adw::HeaderBar::builder()
        .show_start_title_buttons(false)
        .show_end_title_buttons(false)
        .build();
    let cancel = gtk::Button::with_mnemonic(&tr("_Cancel"));
    header.pack_start(&cancel);
    let save = gtk::Button::with_mnemonic(&tr("_Save…"));
    save.add_css_class("suggested-action");
    header.pack_end(&save);

    let tabs = adw::ToggleGroup::builder().homogeneous(true).build();
    // One format needs no tab.
    tabs.set_visible(formats.len() > 1);
    let stack = gtk::Stack::builder().vhomogeneous(false).build();
    for format in &formats {
        tabs.add(
            adw::Toggle::builder()
                .name(format.kind.extension)
                .label(format.name)
                .build(),
        );
        stack.add_named(&format.page, Some(format.kind.extension));
    }
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_top(6)
        .margin_bottom(18)
        .margin_start(18)
        .margin_end(18)
        .build();
    content.append(&tabs);
    content.append(&stack);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(
        &gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&content)
            .build(),
    ));
    let dialog = adw::Dialog::builder()
        .title(tr("Export"))
        .content_width(520)
        .content_height(440)
        .child(&view)
        .default_widget(&save)
        .build();
    cancel.connect_clicked(glib::clone!(
        #[weak]
        dialog,
        move |_| {
            dialog.close();
        }
    ));

    let shown: Shown = {
        let (stack, formats) = (stack.downgrade(), formats.clone());
        Rc::new(move || {
            let name = stack.upgrade()?.visible_child_name()?;
            formats.iter().find(|f| f.kind.extension == name).cloned()
        })
    };
    let update = {
        // The rows of a tab call this, and what shows holds the tabs: held
        // here too, the password would outlive the dialog.
        let shown = Rc::downgrade(&shown);
        let save = save.downgrade();
        move || {
            if let (Some(save), Some(shown)) = (save.upgrade(), shown.upgrade()) {
                save.set_sensitive(shown().is_some_and(|f| f.valid()));
            }
        }
    };
    for format in &formats {
        if let Some(password) = &format.password {
            password.connect_changed(update.clone());
        }
    }
    tabs.connect_active_name_notify(glib::clone!(
        #[weak]
        stack,
        move |tabs| {
            if let Some(name) = tabs.active_name() {
                stack.set_visible_child_name(&name);
            }
            update();
        }
    ));
    tabs.set_active_name(Some(extension));
    (dialog, save, shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(
        _: &desk_model::Document,
        _: &crate::ExportPictures,
        _: Option<&str>,
    ) -> Result<Vec<u8>, String> {
        Ok(Vec::new())
    }

    fn book(
        _: &desk_model::Document,
        settings: &EpubSettings,
        _: &crate::EpubPictures,
    ) -> Result<Vec<u8>, String> {
        Ok(format!("{settings:?}").into_bytes())
    }

    /// The first widget under `root` that `found` takes.
    fn find<T: IsA<gtk::Widget>>(
        root: &impl IsA<gtk::Widget>,
        found: &dyn Fn(&T) -> bool,
    ) -> Option<T> {
        let mut child = root.first_child();
        while let Some(widget) = child {
            if let Some(hit) = widget.downcast_ref::<T>().filter(|w| found(w)) {
                return Some(hit.clone());
            }
            if let Some(hit) = find(&widget, found) {
                return Some(hit);
            }
            child = widget.next_sibling();
        }
        None
    }

    fn row<T: IsA<adw::PreferencesRow> + IsA<gtk::Widget>>(
        root: &impl IsA<gtk::Widget>,
        title: &str,
    ) -> T {
        find::<T>(root, &|r| {
            crate::i18n::without_mnemonic(&r.title()) == title
        })
        .unwrap_or_else(|| panic!("no row {title}"))
    }

    #[test]
    fn w031_one_dialog_has_a_tab_for_each_format() {
        crate::with_gtk(|| {
            let window = gtk::Window::new();
            let defaults = EpubDefaults::default();
            let formats = vec![
                Format::pdf(false),
                Format::word(word),
                Format::epub(&window, None, &defaults, book),
            ];
            // It opens in the tab of the item of the menu.
            let (dialog, save, shown) = build(formats, "docx");
            assert_eq!(shown().unwrap().name, "Word");
            let tabs = find::<adw::ToggleGroup>(&dialog.child().unwrap(), &|_| true).unwrap();
            assert_eq!(tabs.n_toggles(), 3);
            assert!(tabs.is_visible() && save.is_sensitive());
            // A password not typed twice turns Save off in its tab alone.
            let page = shown().unwrap().page.clone();
            row::<adw::SwitchRow>(&page, "Require Password to Open").set_active(true);
            assert!(!save.is_sensitive());
            tabs.set_active_name(Some("pdf"));
            assert_eq!(shown().unwrap().name, "PDF");
            assert!(save.is_sensitive());
            tabs.set_active_name(Some("docx"));
            assert!(!save.is_sensitive());
            for title in ["Password", "Verify"] {
                row::<adw::PasswordEntryRow>(&page, title).set_text("open");
            }
            assert!(save.is_sensitive());
            // An app with one format has no tabs.
            let (dialog, _, shown) = build(vec![Format::pdf(false)], "pdf");
            assert_eq!(shown().unwrap().name, "PDF");
            assert!(
                !find::<adw::ToggleGroup>(&dialog.child().unwrap(), &|_| true)
                    .unwrap()
                    .is_visible()
            );
        });
    }

    #[test]
    fn ps_1966_a_pdf_is_tagged_unless_accessibility_is_off() {
        crate::with_gtk(|| {
            let mut document = desk_model::Document::new_word_processing();
            document
                .transact("Typing", |edit| {
                    let start = edit.document().start();
                    edit.insert_text(start, "Hello world")
                })
                .unwrap();
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            let file = std::env::temp_dir().join(format!("desk-tagged-{}.pdf", std::process::id()));
            for (choice, tagged) in [(0, true), (1, true), (2, false)] {
                let format = Format::pdf(false);
                let advanced = row::<adw::ExpanderRow>(&format.page, "Advanced Options");
                assert!(!advanced.is_expanded());
                let rows = row::<adw::ComboRow>(&advanced, "Accessibility");
                assert_eq!(rows.selected(), 0);
                rows.set_selected(choice);
                let (editor, out) = (editor.clone(), file.clone());
                (format.choose)(Box::new(move |write| {
                    std::fs::write(&out, write(&editor).unwrap()).unwrap();
                }));
                let info = std::process::Command::new("pdfinfo").arg(&file).output();
                let info = info.expect("pdfinfo is needed for this test (poppler-utils)");
                let info = String::from_utf8(info.stdout).unwrap();
                let line = info.lines().find(|l| l.starts_with("Tagged:")).unwrap();
                assert_eq!(line.ends_with("yes"), tagged, "{choice}: {line}");
            }
            std::fs::remove_file(&file).unwrap();
        });
    }

    #[test]
    fn exp_09_the_epub_tab_asks_as_pages_does() {
        crate::with_gtk(|| {
            let window = gtk::Window::new();
            let defaults = EpubDefaults {
                title: "Barcos".into(),
                language: "pt-BR".into(),
                ..EpubDefaults::default()
            };
            let format = Format::epub(&window, None, &defaults, book);
            let page = format.page.clone();
            // The fonts go inside, in the language of the document.
            assert!(row::<adw::SwitchRow>(&page, "Embed Fonts").is_active());
            let layout = row::<adw::ComboRow>(&page, "Layout");
            let spread = row::<adw::ComboRow>(&page, "View As");
            let text = layout.subtitle();
            assert!(!spread.is_visible());
            layout.set_selected(1);
            assert!(spread.is_visible());
            assert_ne!(layout.subtitle(), text);
            spread.set_selected(1);
            let category = row::<adw::EntryRow>(&page, "Category");
            category
                .activate_action("export.category", Some(&"Travel".to_variant()))
                .unwrap();
            assert_eq!(category.text(), "Travel");
            let editor = TextEditor::new(
                &crate::view::DocumentView::new(),
                desk_model::Document::new_word_processing(),
            );
            let written: Rc<std::cell::RefCell<String>> = Rc::default();
            let out = written.clone();
            (format.choose)(Box::new(move |write| {
                *out.borrow_mut() = String::from_utf8(write(&editor).unwrap()).unwrap();
            }));
            let written = written.borrow();
            for part in [
                "\"Barcos\"",
                "fixed: true",
                "two_pages: true",
                "\"Travel\"",
                "\"pt-BR\"",
                "embed_fonts: true",
            ] {
                assert!(written.contains(part), "{part} in {written}");
            }
            // A language that Desk does not name is kept, and none is none.
            assert_eq!(languages("tlh").0[0], "tlh");
            let (tags, _, chosen) = languages("");
            assert_eq!(tags[chosen as usize], "");
            let (tags, names, chosen) = languages("sr-Latn");
            assert_eq!(
                (
                    tags[chosen as usize].as_str(),
                    names[chosen as usize].as_str()
                ),
                ("sr-Latn", "Serbian (Latin)")
            );
        });
    }
}
