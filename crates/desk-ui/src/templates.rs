// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! My Templates (W018, W023, DOC-13): the templates the owner saved with
//! File > Save as Template > Add to Template Chooser, kept as files in a
//! folder of Desk, which the template chooser lists, renames and deletes.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::i18n::{n_, tr};
use crate::{Look, StartTemplate, TemplateFormat, TemplateSection};

/// The folder of My Templates: `desk/templates` in the data folder of the
/// user, inside the sandbox in Flatpak.
pub(crate) fn folder() -> PathBuf {
    glib::user_data_dir().join("desk").join("templates")
}

/// A template of My Templates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Template {
    /// Its name, the name of its file without the extension.
    pub name: String,
    /// Its file.
    pub path: PathBuf,
}

/// The templates in `folder` whose files end in `.extension`, by name.
pub(crate) fn list_in(folder: &Path, extension: &str) -> Vec<Template> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut templates: Vec<Template> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            // As the name of a template is found again: the extension as
            // it is written.
            path.extension().is_some_and(|e| e == extension) && path.is_file()
        })
        .filter_map(|path| {
            let name = path.file_stem()?.to_str()?.to_owned();
            // Files that a failed save left behind start with a dot.
            (!name.starts_with('.')).then_some(Template { name, path })
        })
        .collect();
    templates.sort_by_cached_key(|t| (t.name.to_lowercase(), t.name.clone()));
    templates
}

/// The longest name of a template, in bytes, leaving room in a file name
/// of 255 bytes for the extension and the temporary name of a save.
const MAX_NAME: usize = 200;

/// The name of a template as its file takes it: without slashes, which
/// would make it a path, or a dot at the start, which would hide it; none
/// when nothing is left.
pub(crate) fn file_name(name: &str) -> Option<String> {
    let cleaned: String = name
        .chars()
        .map(|c| if c == '/' || c.is_control() { '-' } else { c })
        .collect();
    let mut cleaned = cleaned.trim().trim_start_matches('.').trim().to_owned();
    while cleaned.len() > MAX_NAME {
        cleaned.pop();
    }
    let cleaned = cleaned.trim_end().to_owned();
    (!cleaned.is_empty()).then_some(cleaned)
}

/// The file of the template `name` in `folder`.
pub(crate) fn path_in(folder: &Path, name: &str, extension: &str) -> Option<PathBuf> {
    Some(folder.join(format!("{}.{extension}", file_name(name)?)))
}

/// Writes `bytes` as the template `path`, making its folder, whole or not
/// at all.
pub(crate) fn add(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    crate::write_replacing(path, bytes)
}

/// Gives the template `path` the name `name`, in the same folder; never
/// over another template.
pub(crate) fn rename(path: &Path, name: &str) -> std::io::Result<PathBuf> {
    let invalid = || std::io::Error::from(std::io::ErrorKind::InvalidInput);
    let folder = path.parent().ok_or_else(invalid)?;
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .ok_or_else(invalid)?;
    let target = path_in(folder, name, extension).ok_or_else(invalid)?;
    if target == path {
        return Ok(target);
    }
    // A name that differs only in case is the same file on some disks.
    let same_file = |a: &Path, b: &Path| {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(a)
            .ok()
            .zip(std::fs::metadata(b).ok())
            .is_some_and(|(a, b)| a.dev() == b.dev() && a.ino() == b.ino())
    };
    if same_file(path, &target) {
        std::fs::rename(path, &target)?;
    } else {
        // A link fails where a file has the name, which a rename would
        // replace; a disk with no links is checked first instead.
        match std::fs::hard_link(path, &target) {
            Ok(()) => std::fs::remove_file(path)?,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => return Err(error),
            Err(_) if target.exists() => {
                return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
            }
            Err(_) => std::fs::rename(path, &target)?,
        }
    }
    Ok(target)
}

/// Moves the template `path` to the trash, where it can be brought back,
/// or deletes it where there is no trash.
pub(crate) fn remove(path: &Path) -> Result<(), String> {
    match gio::File::for_path(path).trash(gio::Cancellable::NONE) {
        Ok(()) => Ok(()),
        Err(error) if error.matches(gio::IOErrorEnum::NotSupported) => {
            std::fs::remove_file(path).map_err(|e| e.to_string())
        }
        Err(error) => Err(error.to_string()),
    }
}

/// What a new document starts from, as the preference For New Documents
/// of Pages 15.4 chooses (W019, DOC-02).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NewDocuments {
    /// None: the template chooser shows.
    Chooser,
    /// A template of Basic, by its action target, as `blank`.
    Basic(&'static str),
    /// A template of My Templates, by its name.
    Mine(String),
}

impl NewDocuments {
    /// What the key of the preferences says for an app with the templates
    /// `sections`: Blank for a key it does not know.
    pub fn from_key(key: &str, sections: &[TemplateSection]) -> Self {
        if key == "chooser" {
            return Self::Chooser;
        }
        match key.strip_prefix("mine:") {
            Some(name) if !name.is_empty() => Self::Mine(name.to_owned()),
            _ => Self::Basic(
                basic(sections)
                    .iter()
                    .find(|t| t.target == key)
                    .map_or("blank", |t| t.target),
            ),
        }
    }

    /// What the preferences say for the templates of `format`.
    pub fn of(format: &TemplateFormat) -> Self {
        Self::from_key(
            crate::preferences::get().new_from(format.extension),
            format.sections,
        )
    }

    /// The key of the preferences.
    pub fn key(&self) -> String {
        match self {
            Self::Chooser => "chooser".into(),
            Self::Basic(target) => (*target).into(),
            Self::Mine(name) => format!("mine:{name}"),
        }
    }

    /// The choices of the preference: the chooser, Basic, then My
    /// Templates, each with its name.
    pub fn choices(format: &TemplateFormat) -> Vec<(Self, String)> {
        let mut choices = vec![(Self::Chooser, tr("Show the Template Chooser"))];
        choices.extend(
            basic(format.sections)
                .iter()
                .map(|t| (Self::Basic(t.target), tr(t.name))),
        );
        choices.extend(
            list_in(&folder(), format.extension)
                .into_iter()
                .map(|t| (Self::Mine(t.name.clone()), t.name)),
        );
        choices
    }
}

/// The templates of the section Basic, the first of an app.
fn basic(sections: &[TemplateSection]) -> &'static [StartTemplate] {
    sections.first().map_or(&[], |s| s.templates)
}

/// Makes For New Documents follow a template of My Templates, of the
/// files with `extension`, that was renamed `new`, or deleted when none,
/// back to Blank.
pub(crate) fn renamed_in_preferences(extension: &str, old: &str, new: Option<&str>) {
    let named = NewDocuments::Mine(old.to_owned()).key();
    if crate::preferences::get().new_from(extension) == named {
        let key = new.map_or_else(
            || NewDocuments::Basic("blank").key(),
            |new| NewDocuments::Mine(new.to_owned()).key(),
        );
        crate::preferences::change(|p| p.set_new_from(extension, key));
    }
}

/// The templates of texts: Basic, for both kinds of document, and
/// Stationery, drawn for Desk (W035).
pub const TEXT_TEMPLATES: &[TemplateSection] = &[
    TemplateSection {
        title: n_("Basic"),
        templates: &[
            StartTemplate {
                target: "blank",
                name: n_("Blank"),
                look: Look::Page,
            },
            StartTemplate {
                target: "layout",
                name: n_("Blank Layout"),
                look: Look::Layout,
            },
        ],
    },
    TemplateSection {
        title: n_("Stationery"),
        templates: &[
            StartTemplate {
                target: "envelope-classic",
                name: n_("Classic Envelope"),
                look: Look::Picture,
            },
            StartTemplate {
                target: "envelope-modern",
                name: n_("Modern Envelope"),
                look: Look::Picture,
            },
        ],
    },
];

/// A new document with the character styles and the list styles that every
/// one starts with (PS-1396, LST-05).
fn with_text_styles(mut document: desk_model::Document) -> desk_model::Document {
    document.add_character_styles();
    document.add_list_styles(crate::bullet_pictures::default_picture().as_ref());
    document
}

/// A new blank document with the styles that it starts with, of
/// paragraphs, of characters and of lists (D-186).
pub fn with_ready_styles(mut document: desk_model::Document) -> desk_model::Document {
    document.add_basic_styles();
    with_text_styles(document)
}

/// A new text from one of [`TEXT_TEMPLATES`], in the Default Font of the
/// preferences when it is set (PXV-03).
pub fn new_text(target: &str) -> desk_model::Document {
    // The Blank templates start with the basic paragraph styles; the
    // envelopes keep only Body (MOD-03).
    let mut document = match stationery(target) {
        Some(envelope) => with_text_styles(envelope),
        None if target == "layout" => with_ready_styles(desk_model::Document::new_page_layout()),
        None => with_ready_styles(desk_model::Document::new_word_processing()),
    };
    let preferences = crate::preferences::get();
    if preferences.set_default_font {
        document.set_default_font(&preferences.default_font, preferences.default_font_size);
    }
    document
}

/// The size of an envelope, in points: the No. 10 of North America
/// where its paper is Letter, the DL of ISO 269 elsewhere.
fn envelope_size(region: &str) -> (f64, f64) {
    if matches!(region, "US" | "CA" | "MX" | "PH" | "CL" | "CO" | "VE") {
        (684.0, 297.0)
    } else {
        // 220 × 110 mm.
        (220.0 * 72.0 / 25.4, 110.0 * 72.0 / 25.4)
    }
}

/// The accent of the Modern envelope: the blue of GNOME.
const ACCENT: desk_model::Rgba = desk_model::Rgba::rgb(28, 113, 216);

/// A new envelope of Stationery, by its action target, in the size of
/// the region: a page layout document with the address of the sender and
/// that of the recipient in text boxes that are text placeholders, which
/// a click selects whole and typing replaces (W024, W035).
pub(crate) fn stationery(target: &str) -> Option<desk_model::Document> {
    envelope(target, envelope_size(&crate::preferences::region()))
}

fn envelope(target: &str, (width, height): (f64, f64)) -> Option<desk_model::Document> {
    use desk_model::{
        CharAttrs, Document, Fill, FontWeight, Frame, Length, Object, ObjectKind, ParaAttrs,
        Paragraph, Placeholder, PlaceholderKind, Run, Shape, TextBox,
    };
    let modern = match target {
        "envelope-classic" => false,
        "envelope-modern" => true,
        _ => return None,
    };
    let mut document = Document::new_page_layout();
    let sender = [
        tr("Your Name"),
        tr("Street Address"),
        tr("City and Postal Code"),
    ];
    let recipient = [
        tr("Recipient Name"),
        tr("Street Address"),
        tr("City and Postal Code"),
    ];
    document
        .transact("Envelope", |edit| {
            let mut page = *edit.document().page_setup();
            page.width = Length::from_pt(width);
            page.height = Length::from_pt(height);
            for margin in [
                &mut page.margin_top,
                &mut page.margin_bottom,
                &mut page.margin_left,
                &mut page.margin_right,
            ] {
                *margin = Length::from_pt(18.0);
            }
            page.headers = false;
            page.footers = false;
            edit.set_page_setup(page)?;
            let style = edit.document().styles().default_paragraph();
            let text_box = |edit: &mut desk_model::Edit,
                            lines: &[String],
                            size: f64,
                            frame: Frame,
                            tag: &str|
             -> Result<(), desk_model::ModelError> {
                let mut paragraphs = Vec::new();
                for (n, line) in lines.iter().enumerate() {
                    let first = n == 0;
                    let attrs = CharAttrs {
                        font_size: Some(Length::from_pt(size)),
                        weight: (first && modern).then_some(FontWeight::BOLD),
                        color: (first && modern).then_some(ACCENT),
                        ..Default::default()
                    };
                    paragraphs.push(Paragraph::from_runs(
                        edit.new_id(),
                        style,
                        ParaAttrs::default(),
                        [Run::with_attrs(line, None, attrs)],
                    )?);
                }
                let text = TextBox::new(Arc::from(paragraphs), Length::from_pt(4.0));
                let mut object = Object::new(edit.new_id(), ObjectKind::TextBox(text), frame);
                object.placeholder = Some(Placeholder {
                    kind: PlaceholderKind::Text,
                    tag: Some(Arc::from(tag)),
                    filled: false,
                });
                edit.add_object(object)
            };
            let left = if modern { 48.0 } else { 30.0 };
            text_box(
                edit,
                &sender,
                10.0,
                Frame::from_pt(left, 26.0, 220.0, 60.0),
                "sender",
            )?;
            text_box(
                edit,
                &recipient,
                12.0,
                Frame::from_pt(width * 0.45, height * 0.48, width * 0.5, 72.0),
                "recipient",
            )?;
            if modern {
                // A band of the accent down the left edge.
                let mut band = Object::new(
                    edit.new_id(),
                    ObjectKind::Shape(Shape::Rectangle),
                    Frame::from_pt(0.0, 0.0, 22.0, height),
                );
                band.style.fill = Some(Fill::Color(ACCENT));
                edit.add_object(band)?;
            }
            Ok(())
        })
        .map_err(|error| glib::g_warning!("desk", "cannot make the envelope: {error}"))
        .ok()?;
    Some(document)
}

/// The width and the height of the page of a card, in pixels.
fn card_size(look: Look) -> (i32, i32) {
    match look {
        Look::Page | Look::Layout => (120, 170),
        // An envelope lies on its side.
        Look::Picture => (120, 60),
        Look::Table => (150, 105),
        Look::Slide => (168, 95),
    }
}

/// How far the page of a card is from the left edge of its section: the
/// padding of the card, `.desk-template` in the style of the app. The
/// title, the headings and Open start there too, so that they line up with
/// the pages under them, as in the chooser of Pages.
const INSET: i32 = 9;

/// The template chooser of an empty window (INT-01, W018): its title, the
/// sections of the app and My Templates, each template a card that starts
/// a new document, in one column that starts on the left, and Open in a
/// bar under them.
pub(crate) struct Gallery {
    root: adw::ToolbarView,
    mine: gtk::FlowBox,
    mine_section: gtk::Box,
    format: TemplateFormat,
}

impl Gallery {
    /// The chooser of an app whose templates are of `format`.
    pub fn new(format: TemplateFormat) -> Self {
        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(24)
            .margin_top(24)
            .margin_bottom(24)
            .margin_start(12)
            .margin_end(12)
            .build();
        let header = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .margin_start(INSET)
            .build();
        header.append(
            &gtk::Label::builder()
                .label(tr(format.title))
                .xalign(0.0)
                .wrap(true)
                .css_classes(["title-1"])
                .accessible_role(gtk::AccessibleRole::Heading)
                .build(),
        );
        header.append(
            &gtk::Label::builder()
                .label(tr(format.about))
                .xalign(0.0)
                .wrap(true)
                .css_classes(["dim-label"])
                .build(),
        );
        column.append(&header);
        for TemplateSection { title, templates } in format.sections {
            let (section, cards) = section(&tr(title));
            for template in *templates {
                let page = page(template.look);
                if template.look == Look::Picture
                    && let Some(preview) = preview_of(&(format.start)(template.target))
                {
                    page.append(&picture(&preview));
                }
                cards.append(&card(
                    &tr(template.name),
                    &page,
                    "win.new-from-template",
                    &template.target.to_variant(),
                ));
            }
            cards_take_focus(&cards);
            column.append(&section);
        }
        let (mine_section, mine) = section(&tr("My Templates"));
        mine_section.set_visible(false);
        column.append(&mine_section);
        // Open stays in a bar under the templates, however many there
        // are, and starts where the cards do.
        let open = gtk::Button::builder()
            .label(tr("_Open a Document…"))
            .use_underline(true)
            .action_name("app.open")
            .halign(gtk::Align::Start)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(12 + INSET)
            .margin_end(12)
            .css_classes(["pill"])
            .build();
        let clamp = |child: &gtk::Widget| {
            adw::Clamp::builder()
                .maximum_size(1400)
                .tightening_threshold(1000)
                .child(child)
                .build()
        };
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&clamp(column.upcast_ref()))
            .build();
        let root = adw::ToolbarView::builder()
            .content(&scrolled)
            .bottom_bar_style(adw::ToolbarStyle::Flat)
            .build();
        root.add_bottom_bar(&clamp(open.upcast_ref()));
        let gallery = Self {
            root,
            mine,
            mine_section,
            format,
        };
        gallery.refresh();
        gallery
    }

    /// The widget of the chooser.
    pub fn widget(&self) -> &adw::ToolbarView {
        &self.root
    }

    /// Lists My Templates again, as they are in their folder now.
    pub fn refresh(&self) {
        self.mine.remove_all();
        let format = self.format;
        // One of My Templates without a picture is drawn as Blank is.
        let look = basic(format.sections)
            .first()
            .map_or(Look::Page, |t| t.look);
        let templates = list_in(&folder(), format.extension);
        self.mine_section.set_visible(!templates.is_empty());
        for template in templates {
            let Some(target) = template.path.to_str() else {
                continue;
            };
            let target = target.to_variant();
            let preview = (format.thumbnail)(&template.path)
                .and_then(|png| gtk::gdk::Texture::from_bytes(&glib::Bytes::from_owned(png)).ok());
            let page = page(look);
            if let Some(preview) = preview {
                page.remove_css_class("desk-template-table");
                page.append(&picture(&preview));
            }
            let button = card(&template.name, &page, "win.new-from-file", &target);
            // Rename and Delete, on a button of the card, which the
            // keyboard reaches too.
            let menu = gio::Menu::new();
            let item = |label: &str, action: &str| {
                let item = gio::MenuItem::new(Some(label), None);
                item.set_action_and_target_value(Some(action), Some(&target));
                item
            };
            menu.append_item(&item(&tr("_Rename…"), "win.rename-template"));
            menu.append_item(&item(&tr("_Delete"), "win.delete-template"));
            let more = gtk::MenuButton::builder()
                .icon_name("view-more-symbolic")
                .menu_model(&menu)
                .halign(gtk::Align::End)
                .valign(gtk::Align::Start)
                .margin_top(3)
                .margin_end(3)
                .tooltip_text(tr("Template Options"))
                .css_classes(["circular", "osd"])
                .build();
            crate::formatting::labelled(
                &more,
                &tr("Options of {name}").replace("{name}", &template.name),
            );
            let overlay = gtk::Overlay::builder().child(&button).build();
            overlay.add_overlay(&more);
            self.mine.append(&overlay);
        }
        cards_take_focus(&self.mine);
    }
}

/// Lets the cards of a section take the focus themselves, not the
/// children of the flow box around them.
fn cards_take_focus(cards: &gtk::FlowBox) {
    let mut child = cards.first_child();
    while let Some(widget) = child {
        widget.set_focusable(false);
        child = widget.next_sibling();
    }
}

/// A picture of the first page of a document, for its card.
fn preview_of(document: &desk_model::Document) -> Option<gtk::gdk::Texture> {
    let pages = desk_render::DisplayList::pages(&crate::lay_out(document));
    let first = pages.first()?;
    let png = desk_render::Painter::new()
        .and_then(|mut painter| painter.thumbnail_png(first, 2 * card_size(Look::Page).0 as u32))
        .ok()?;
    gtk::gdk::Texture::from_bytes(&glib::Bytes::from_owned(png)).ok()
}

/// A section of the chooser: its title, and the box of its cards.
fn section(title: &str) -> (gtk::Box, gtk::FlowBox) {
    let label = gtk::Label::builder()
        .label(title)
        .xalign(0.0)
        .margin_start(INSET)
        .css_classes(["heading"])
        .accessible_role(gtk::AccessibleRole::Heading)
        .build();
    // The cards start under the heading, not in the middle of the line.
    let cards = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .column_spacing(12)
        .row_spacing(12)
        .min_children_per_line(1)
        .max_children_per_line(8)
        .halign(gtk::Align::Start)
        .css_classes(["desk-templates"])
        .build();
    let section = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(3)
        .build();
    section.append(&label);
    section.append(&cards);
    cards.update_relation(&[gtk::accessible::Relation::LabelledBy(&[label.upcast_ref()])]);
    (section, cards)
}

/// The page of a card, white like paper, as `look` says.
fn page(look: Look) -> gtk::Box {
    let (width, height) = card_size(look);
    let page = gtk::Box::builder()
        .width_request(width)
        .height_request(height)
        .overflow(gtk::Overflow::Hidden)
        .css_classes(["desk-template-page"])
        .build();
    match look {
        Look::Layout => page.add_css_class("desk-template-layout"),
        Look::Table => page.add_css_class("desk-template-table"),
        Look::Picture => page.set_valign(gtk::Align::Center),
        Look::Page | Look::Slide => {}
    }
    page
}

/// A picture that fills the page of a card.
fn picture(preview: &gtk::gdk::Texture) -> gtk::Picture {
    gtk::Picture::builder()
        .paintable(preview)
        .content_fit(gtk::ContentFit::Contain)
        .hexpand(true)
        .vexpand(true)
        .build()
}

/// A card of the chooser: the page, its name under it, and the action
/// that starts a document from it.
fn card(name: &str, page: &gtk::Box, action: &str, target: &glib::Variant) -> gtk::Button {
    let label = gtk::Label::builder()
        .label(name)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .lines(2)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .justify(gtk::Justification::Center)
        .max_width_chars(14)
        .build();
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(9)
        .build();
    content.append(page);
    content.append(&label);
    let button = gtk::Button::builder()
        .child(&content)
        .action_name(action)
        .action_target(target)
        .tooltip_text(name)
        .css_classes(["flat", "desk-template"])
        .build();
    crate::formatting::labelled(&button, name);
    button
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("desk-templates-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn w035_envelopes_are_page_layouts_of_the_size_of_the_region() {
        assert_eq!(envelope_size("US"), (684.0, 297.0));
        let (width, height) = envelope_size("BR");
        assert!((width - 623.62).abs() < 0.01 && (height - 311.81).abs() < 0.01);
        assert!(envelope("letter", (width, height)).is_none());
        for (target, objects) in [("envelope-classic", 2), ("envelope-modern", 3)] {
            let document = envelope(target, (width, height)).unwrap();
            assert!(document.page_setup().is_page_layout(), "{target}");
            let page = document.page_setup();
            assert!((page.width.to_pt() - width).abs() < 0.01);
            assert!((page.height.to_pt() - height).abs() < 0.01);
            assert_eq!(document.objects().len(), objects, "{target}");
            // The sender and the recipient are text placeholders, on the
            // envelope.
            let tags: Vec<_> = document
                .objects()
                .iter()
                .filter_map(|o| {
                    let placeholder = o.placeholder.as_ref()?;
                    assert_eq!(placeholder.kind, desk_model::PlaceholderKind::Text);
                    assert!(o.frame.x.to_pt() + o.frame.width.to_pt() <= width);
                    assert!(o.frame.y.to_pt() + o.frame.height.to_pt() <= height);
                    placeholder.tag.as_deref().map(str::to_owned)
                })
                .collect();
            assert_eq!(tags, ["sender", "recipient"], "{target}");
        }
    }

    #[test]
    fn doc_02_the_preference_names_what_new_documents_start_from() {
        let from_key = |key: &str| NewDocuments::from_key(key, TEXT_TEMPLATES);
        for choice in [
            NewDocuments::Chooser,
            NewDocuments::Basic("blank"),
            NewDocuments::Basic("layout"),
            NewDocuments::Mine("Carta: nova".into()),
        ] {
            assert_eq!(from_key(&choice.key()), choice);
        }
        for key in ["", "mine:", "other"] {
            assert_eq!(from_key(key), NewDocuments::Basic("blank"), "{key:?}");
        }
        // An app without a template of that name starts from Blank.
        assert_eq!(
            NewDocuments::from_key("layout", &[]),
            NewDocuments::Basic("blank")
        );
    }

    #[test]
    fn doc_13_a_template_is_named_as_a_file_takes_it() {
        assert_eq!(file_name("Carta"), Some("Carta".into()));
        assert_eq!(
            file_name("  ../Relatório/2026 "),
            Some("-Relatório-2026".into())
        );
        assert_eq!(file_name(".oculto"), Some("oculto".into()));
        assert_eq!(file_name(" . "), None);
        assert_eq!(file_name(""), None);
        assert_eq!(file_name("a\nb"), Some("a-b".into()));
        let long = "é".repeat(300);
        let cut = file_name(&long).unwrap();
        assert!(cut.len() <= MAX_NAME);
        assert!(cut.chars().all(|c| c == 'é'));
    }

    #[test]
    fn doc_13_my_templates_are_added_listed_renamed_and_removed() {
        let dir = scratch("list");
        assert!(list_in(&dir, "ott").is_empty());
        let letter = path_in(&dir, "Carta", "ott").unwrap();
        add(&letter, b"one").unwrap();
        add(&path_in(&dir, "ata", "ott").unwrap(), b"two").unwrap();
        // Not templates of the app.
        std::fs::write(dir.join("Planilha.ots"), b"").unwrap();
        std::fs::write(dir.join(".Carta.ott.desk-1234"), b"").unwrap();
        let names: Vec<_> = list_in(&dir, "ott").into_iter().map(|t| t.name).collect();
        assert_eq!(names, ["ata", "Carta"]);
        // Saved again in its place.
        add(&letter, b"three").unwrap();
        assert_eq!(std::fs::read(&letter).unwrap(), b"three");
        assert!(rename(&letter, "ata").is_err());
        let renamed = rename(&letter, "Carta de Apresentação").unwrap();
        assert_eq!(renamed, dir.join("Carta de Apresentação.ott"));
        assert!(!letter.exists());
        assert_eq!(
            rename(&renamed, "carta de apresentação").unwrap(),
            dir.join("carta de apresentação.ott")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The widgets under `widget`, in the order of the tree.
    fn descendants(widget: &gtk::Widget) -> Vec<gtk::Widget> {
        let mut all = Vec::new();
        let mut child = widget.first_child();
        while let Some(c) = child {
            child = c.next_sibling();
            all.push(c.clone());
            all.extend(descendants(&c));
        }
        all
    }

    #[test]
    fn w018_titles_headings_and_cards_of_the_chooser_line_up_on_the_left() {
        // The cards of Basic stood in the middle of the window, away from
        // their heading on the left (the maker, 2026-12-15).
        crate::with_gtk(|| {
            let _ = adw::init();
            crate::load_css();
            let gallery = Gallery::new(TemplateFormat {
                name: "OpenDocument Text Template",
                extension: "desk-test",
                media_type: "",
                save: |_, _, _| Err(String::new()),
                thumbnail: |_| None,
                title: "Choose a Template",
                about: "Start a new document.",
                sections: &TEXT_TEMPLATES[..1],
                start: new_text,
            });
            let root: gtk::Widget = gallery.widget().clone().upcast();
            let (_, height, _, _) = root.measure(gtk::Orientation::Vertical, 1200);
            root.size_allocate(&gtk::Allocation::new(0, 0, 1200, height), -1);
            let left = |widget: &gtk::Widget| {
                // The border box, as Open has the padding of a pill.
                widget.compute_bounds(&root).unwrap().x()
            };
            // What shows: My Templates is hidden while it has none.
            let all: Vec<_> = descendants(&root)
                .into_iter()
                .filter(|w| w.width() > 0)
                .collect();
            let pages: Vec<_> = all
                .iter()
                .filter(|w| w.has_css_class("desk-template-page"))
                .collect();
            let texts: Vec<_> = all
                .iter()
                .filter(|w| {
                    w.is::<gtk::Label>()
                        && (w.has_css_class("title-1")
                            || w.has_css_class("heading")
                            || w.has_css_class("dim-label"))
                })
                .chain(all.iter().filter(|w| w.has_css_class("pill")))
                .collect();
            assert_eq!(pages.len(), basic(TEXT_TEMPLATES).len());
            assert_eq!(texts.len(), 4, "title, description, Basic and Open");
            let edge = left(pages[0]);
            // Not in the middle of the line of 1200 pixels.
            assert!(edge < 300.0, "the first card starts at {edge}");
            // Open shows however many templates there are to scroll by.
            let open = texts.last().unwrap();
            assert!(open.has_css_class("pill"));
            assert!(open.ancestor(gtk::ScrolledWindow::static_type()).is_none());
            for text in texts {
                assert_eq!(
                    left(text),
                    edge,
                    "{text:?} starts where the first card does"
                );
            }
        });
    }
}
