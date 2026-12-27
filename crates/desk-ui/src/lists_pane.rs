// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Bullets and numbering in the Inspector (LST-02 to LST-05), as the
//! approved mockups writer/400 to 413 draw them: the list style, the kind
//! of label, the bullet, the picture or the number format, where the
//! numbers start, and the look, the level and the indents of the labels.
//!
//! The list style takes the place of all that the items had. The other
//! rows change the level of the selected items over their list style,
//! which shows with an asterisk until it is redefined from the selection
//! or the override is cleared (D-185).

use crate::rows;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use desk_model::{
    Length, ListLabel, ListLevel, ListStyle, NumberFormat, Position, Style, StyleFamily, StyleId,
    Styles,
};
use gtk::{glib, pango};

use crate::bullet_pictures;
use crate::editing::{Format, TextEditor, differ};
use crate::effects::ColorRow;
use crate::formatting::{EditorOf, labelled};
use crate::i18n::tr;
use crate::preferences::Units;
use crate::ready::Ready;
use crate::style_looks::{shown_name, sorted};
use crate::styles_popover::{Entry, StylesPopover, in_use};
use crate::tab_stops::{self, string_list};

/// The kinds of label, in the order of their list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// No label: the text keeps the indents of the list.
    None,
    /// Text bullets.
    Bullets,
    /// Image bullets (LST-03).
    Images,
    /// Numbers.
    Numbers,
}

const KINDS: [Kind; 4] = [Kind::None, Kind::Bullets, Kind::Images, Kind::Numbers];

impl Kind {
    fn name(self) -> String {
        match self {
            Self::None => tr("No Bullets"),
            Self::Bullets => tr("Text Bullets"),
            Self::Images => tr("Image Bullets"),
            Self::Numbers => tr("Numbers"),
        }
    }

    /// The kind of a label.
    pub fn of(label: &ListLabel) -> Self {
        match label {
            ListLabel::None => Self::None,
            ListLabel::Bullet(_) => Self::Bullets,
            ListLabel::Image(_) => Self::Images,
            ListLabel::Number { .. } => Self::Numbers,
        }
    }

    /// The name of the ready list style of the kind.
    fn ready_name(self) -> &'static str {
        match self {
            Self::None => NONE,
            Self::Bullets => "Bullet",
            Self::Images => "Image",
            Self::Numbers => "Numbered",
        }
    }

    /// The ready list style of the kind.
    fn ready(self, id: StyleId, name: &str) -> ListStyle {
        match self {
            Self::None => ListStyle::none(id, name),
            Self::Bullets => ListStyle::bullet(id, name),
            Self::Images => match bullet_pictures::default_picture() {
                Some(picture) => ListStyle::image(id, name, &picture),
                None => ListStyle::bullet(id, name),
            },
            Self::Numbers => ListStyle::numbered(id, name),
        }
    }
}

/// The name of the list style of the paragraphs that have the indents of
/// a list and no label, which the list of the styles shows as no style.
const NONE: &str = "None";

/// The characters of Ready Bullets.
const BULLETS: [&str; 12] = [
    "\u{2022}", "\u{25E6}", "\u{25AA}", "\u{25AB}", "\u{25A0}", "\u{25C6}", "\u{25B8}", "\u{2013}",
    "\u{2713}", "\u{2605}", "\u{2192}", "\u{2756}",
];

/// The list of the selection.
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    /// The list style, if there is one.
    list: Option<ListStyle>,
    /// The level, from 0.
    level: u8,
    /// The definition of the level that the item has.
    definition: ListLevel,
    /// Whether the other selected paragraphs have another list or label.
    differs: bool,
}

impl Shown {
    fn of(list: Option<&ListStyle>, paragraph: &desk_model::ParaFormat) -> Self {
        let level = paragraph.list_level;
        let own = paragraph.list_override.as_deref();
        Self {
            list: list.cloned(),
            level,
            definition: own
                .or(list.map(|list| list.level(level)))
                .cloned()
                .unwrap_or_default(),
            differs: false,
        }
    }

    fn kind(&self) -> Kind {
        Kind::of(&self.definition.label)
    }

    /// Whether the numbers show those above them, as in 1.1: also at the
    /// first level of a list whose other levels do, as Legal, which has
    /// none above it.
    fn is_tiered(&self) -> bool {
        let tiered = |l: &ListLevel| matches!(l.label, ListLabel::Number { tiered: true, .. });
        let levels = self.list.iter().flat_map(|list| list.levels.iter());
        tiered(&self.definition) || self.level == 0 && levels.clone().any(tiered)
    }
}

/// Whether a paragraph overrides its list style.
fn is_changed(list: Option<&ListStyle>, paragraph: &desk_model::ParaFormat) -> bool {
    list.is_some() && paragraph.list_override.is_some()
}

/// The name of the list style of a paragraph, with an asterisk when the
/// paragraph overrides it.
fn style_name(list: Option<&ListStyle>, paragraph: &desk_model::ParaFormat) -> String {
    let name = list
        .filter(|list| !is_none(list))
        .map_or_else(|| tr(NONE), |list| shown_name(&list.name));
    in_use(&name, is_changed(list, paragraph))
}

/// Whether a list style stands for no list style.
fn is_none(list: &ListStyle) -> bool {
    !list.has_labels() && &*list.name == NONE
}

/// The list styles of a document after None, for their popover.
fn entries(styles: &Styles, format: &Format) -> Vec<Entry> {
    let list = format.list.as_ref();
    let current = list.filter(|list| !is_none(list)).map(|list| list.id);
    let changed = is_changed(list, &format.paragraph);
    let entry = |id: Option<StyleId>, name: String, sample| Entry {
        id,
        name,
        look: None,
        sample,
        current: id == current,
        changed: id == current && changed,
    };
    let none = entry(None, tr(NONE), None);
    let lists = sorted(styles, StyleFamily::List);
    let lists = lists.iter().filter_map(|style| match style {
        Style::List(list) if !is_none(list) => {
            let sample = sample(list.level(0));
            Some(entry(Some(list.id), shown_name(&list.name), Some(sample)))
        }
        _ => None,
    });
    std::iter::once(none).chain(lists).collect()
}

/// The label of the first item of a list, as large as it is beside text.
fn sample(level: &ListLevel) -> gtk::Widget {
    const WIDTH: i32 = 24;
    let text = match &level.label {
        ListLabel::Image(picture) => {
            let image = gtk::Image::builder().width_request(WIDTH).build();
            image.set_paintable(bullet_pictures::texture(picture).as_ref());
            return image.upcast();
        }
        ListLabel::Bullet(text) => text.to_string(),
        ListLabel::Number {
            format,
            prefix,
            suffix,
            ..
        } => format!("{prefix}{}{suffix}", format.write(level.start)),
        ListLabel::None => String::new(),
    };
    let size = pango::AttrList::new();
    size.insert(pango::AttrFloat::new_scale(
        (f64::from(level.size) / 100.0).clamp(0.5, 1.5),
    ));
    gtk::Label::builder()
        .label(text)
        .attributes(&size)
        .width_request(WIDTH)
        .ellipsize(pango::EllipsizeMode::End)
        .max_width_chars(6)
        .build()
        .upcast()
}

/// Makes the selection a list of the kind that the List menu names
/// (`none`, `bullets`, `numbers` or `tiered`), with the ready list style
/// for it (INT-12).
pub(crate) fn set_list(editor: &TextEditor, kind: &str) {
    match kind {
        "bullets" => set_ready(editor, Kind::Bullets),
        "numbers" => set_ready(editor, Kind::Numbers),
        "tiered" => set_style(editor, "Legal", ListStyle::legal),
        _ => editor.set_list_style(None),
    }
}

/// Gives the selection the ready list style of a kind.
fn set_ready(editor: &TextEditor, kind: Kind) {
    set_style(editor, kind.ready_name(), |id, name| kind.ready(id, name));
}

/// Gives the selection a list style, which the document may not have yet.
fn set_style(editor: &TextEditor, name: &str, make: impl Fn(StyleId, &str) -> ListStyle) {
    change_items(editor, "List Style", |edit, from, to| {
        let style = edit.list_style_or_add(name, &make)?;
        edit.set_list_style(from, to, Some(style))
    });
}

/// Changes the selected items, as one action of the history: with objects
/// selected, the whole text of each shape and text box (OBJ-13).
fn change_items(
    editor: &TextEditor,
    name: &str,
    change: impl Fn(&mut desk_model::Edit, Position, Position) -> Result<(), desk_model::ModelError>,
) {
    if editor.formats_cells() || editor.format_object_texts(name, &change) {
        return;
    }
    if let Err(error) = editor.style_edit(name, change) {
        glib::g_warning!("desk", "cannot change the list: {error}");
    }
}

/// The paragraphs between two positions, each with its formatting.
fn paragraphs(
    edit: &desk_model::Edit,
    from: Position,
    to: Position,
) -> Result<Vec<(Position, desk_model::ParaFormat)>, desk_model::ModelError> {
    let document = edit.document();
    let mut found = Vec::new();
    for (id, _) in document.paragraph_ranges(from, to)? {
        let text = document.paragraph(id)?;
        let format = document
            .styles()
            .resolve_paragraph(text.style(), text.attrs());
        found.push((Position::new(id, 0), format));
    }
    Ok(found)
}

/// Puts the selected items at a level: with the items under them when they
/// are all at one, and each by itself when they are not.
fn set_level(editor: &TextEditor, level: u8) {
    change_items(editor, "List Level", |edit, from, to| {
        let mut items = paragraphs(edit, from, to)?;
        items.retain(|(_, format)| edit.document().styles().in_list(format));
        let by = |format: &desk_model::ParaFormat| i32::from(level) - i32::from(format.list_level);
        match &items[..] {
            [] => {}
            [(_, first), rest @ ..] if rest.iter().all(|(_, f)| by(f) == by(first)) => {
                edit.change_list_level(from, to, by(first), true)?;
            }
            items => {
                for (at, format) in items {
                    edit.change_list_level(*at, *at, by(format), false)?;
                }
            }
        }
        Ok(())
    });
}

/// The number formats of the menu: how the number is written, and the
/// text before and after it. After those of Latin letters come the
/// sequences of Chinese, Japanese and Korean (PXV-45).
const NUMBERS: [(NumberFormat, &str, &str); 30] = {
    use NumberFormat::*;
    [
        (Decimal, "", "."),
        (UpperRoman, "", "."),
        (LowerRoman, "", "."),
        (UpperAlpha, "", "."),
        (LowerAlpha, "", "."),
        (Decimal, "", ")"),
        (UpperRoman, "", ")"),
        (LowerRoman, "", ")"),
        (UpperAlpha, "", ")"),
        (LowerAlpha, "", ")"),
        (Decimal, "(", ")"),
        (UpperRoman, "(", ")"),
        (LowerRoman, "(", ")"),
        (UpperAlpha, "(", ")"),
        (LowerAlpha, "(", ")"),
        (Circled, "", ""),
        (Counting, "", "、"),
        (Counting, "(", ")"),
        (SimplifiedFormal, "", "、"),
        (TraditionalFormal, "", "、"),
        (JapaneseFormal, "", "、"),
        (Stems, "", "、"),
        (Branches, "", "、"),
        (Katakana, "", "."),
        (Katakana, "(", ")"),
        (Iroha, "", "."),
        (Hangul, "", "."),
        (Hangul, "(", ")"),
        (Consonants, "", "."),
        (Korean, "", "."),
    ]
};

/// How a number format of the menu looks, as "1. 2. 3.".
fn number_name((format, prefix, suffix): (NumberFormat, &str, &str)) -> String {
    (1..=3)
        .map(|n| format!("{prefix}{}{suffix}", format.write(n)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The item of the menu for a label: the same format, prefix and suffix,
/// or else the same format.
pub fn number_index(label: &ListLabel) -> Option<usize> {
    let ListLabel::Number {
        format,
        prefix,
        suffix,
        ..
    } = label
    else {
        return None;
    };
    NUMBERS
        .iter()
        .position(|&(f, p, s)| f == *format && p == &**prefix && s == &**suffix)
        .or_else(|| NUMBERS.iter().position(|&(f, _, _)| f == *format))
}

/// The largest size of a label, in percent.
const MAX_SIZE: f64 = 400.0;

/// The bullets and numbering of the Inspector.
pub struct ListsGroup {
    group: rows::Group,
    /// The button of the list style, with its name.
    styles: Rc<StylesPopover>,
    kind: rows::ComboRow,
    /// The bullet, typed or chosen from the ready ones.
    bullet_row: rows::ActionRow,
    bullet: gtk::Entry,
    bullets: Rc<Ready<&'static str>>,
    /// The picture of an image bullet, and the button that chooses one.
    image: rows::ActionRow,
    image_preview: gtk::Image,
    images: Rc<Ready<usize>>,
    choose_image: gtk::Button,
    number: rows::ComboRow,
    tiered: rows::SwitchRow,
    continues: rows::SwitchRow,
    start: rows::SpinRow,
    color: ColorRow,
    size: rows::SpinRow,
    scale: rows::SwitchRow,
    raise: rows::SpinRow,
    level: rows::SpinRow,
    label_indent: rows::SpinRow,
    text_indent: rows::SpinRow,
    /// The list shown, which the rows change.
    shown: RefCell<Shown>,
    units: Cell<Units>,
    editor: EditorOf,
    updating: Cell<bool>,
}

impl ListsGroup {
    /// The bullets and numbering of the Inspector of a window.
    pub fn new(editor: EditorOf, units: Units) -> Rc<Self> {
        let group = rows::Group::builder()
            .title(gtk::glib::markup_escape_text(&tr("Bullets & Numbering")))
            .build();
        let (read, write) = (editor.clone(), editor.clone());
        let styles = StylesPopover::new(
            &tr("List Styles"),
            "styles.new-list",
            crate::styles_drawer::popover_menu(),
            None,
            move || {
                read().map_or_else(Vec::new, |editor| {
                    entries(&editor.styles(), &editor.format())
                })
            },
            move |id| {
                if let Some(editor) = write() {
                    editor.set_list_style(id);
                }
            },
        );
        labelled(styles.button(), &tr("List Style"));
        let style = rows::ActionRow::builder().title(tr("List Style")).build();
        style.add_suffix(styles.button());
        style.set_activatable_widget(Some(styles.button()));
        let kind = rows::ComboRow::builder()
            .title(tr("Kind"))
            .model(&string_list(KINDS.map(Kind::name)))
            .build();
        let bullet = gtk::Entry::builder()
            .width_chars(3)
            .max_width_chars(3)
            .xalign(0.5)
            .build();
        labelled(&bullet, &tr("Bullet"));
        let bullets = Ready::samples(
            &tr("Ready Bullets"),
            6,
            BULLETS
                .iter()
                .map(|text| {
                    let sample = gtk::Label::builder()
                        .label(*text)
                        .css_classes(["title-3"])
                        .build();
                    (*text, (*text).to_owned(), sample.upcast())
                })
                .collect(),
            None,
        );
        let bullet_row = rows::ActionRow::builder().title(tr("Bullet")).build();
        bullet_row.add_suffix(&bullet);
        bullet_row.add_suffix(bullets.button());
        bullet_row.set_activatable_widget(Some(&bullet));
        let image_preview = gtk::Image::builder().pixel_size(24).build();
        let choose_image = gtk::Button::builder()
            .label(tr("Choose Image…"))
            .css_classes(["flat"])
            .build();
        let images = Ready::samples(
            &tr("Ready Images"),
            bullet_pictures::PER_ROW as i32,
            (0..bullet_pictures::READY)
                .map(|index| {
                    let area = gtk::DrawingArea::builder()
                        .content_width(20)
                        .content_height(20)
                        .build();
                    area.set_draw_func(move |_, cr, width, _| {
                        // A picture that cannot be drawn leaves its place
                        // empty.
                        let _ = bullet_pictures::draw_ready(cr, index, f64::from(width));
                    });
                    (index, bullet_pictures::ready_name(index), area.upcast())
                })
                .collect(),
            Some(&choose_image),
        );
        let image = rows::ActionRow::builder().title(tr("Image")).build();
        image.add_suffix(&image_preview);
        image.add_suffix(images.button());
        image.set_activatable_widget(Some(images.button()));
        let number = rows::ComboRow::builder()
            .title(tr("Number Format"))
            .model(&string_list(NUMBERS.map(number_name)))
            .build();
        let tiered = rows::SwitchRow::builder()
            .title(tr("Tiered Numbers"))
            .subtitle(tr("As in 1.1 and 1.2"))
            .build();
        let continues = rows::SwitchRow::builder()
            .title(tr("Continue from Previous"))
            .build();
        let start = rows::SpinRow::with_range(1.0, 9999.0, 1.0);
        start.set_title(&tr("Start At"));
        let color = ColorRow::new(&tr("Label Color"), desk_model::Rgba::BLACK);
        let size = rows::SpinRow::with_range(1.0, MAX_SIZE, 1.0);
        size.set_title(&tr("Size"));
        size.set_unit(rows::Unit::Percent, &tr("Percent"));
        let scale = rows::SwitchRow::builder()
            .title(tr("Scale with Text"))
            .build();
        let raise = rows::SpinRow::with_range(-100.0, 100.0, 0.5);
        raise.set_title(&tr("Align"));
        raise.set_unit(rows::Unit::Points, &tr("Points above the baseline"));
        raise.set_digits(1);
        let level = rows::SpinRow::with_range(1.0, desk_model::LIST_LEVELS as f64, 1.0);
        level.set_title(&tr("Indent Level"));
        let label_indent = rows::SpinRow::with_range(0.0, 1.0, 1.0);
        label_indent.set_title(&tr("Bullet Indent"));
        let text_indent = rows::SpinRow::with_range(0.0, 1.0, 1.0);
        text_indent.set_title(&tr("Text Indent"));
        for row in [
            &style as &dyn rows::Row,
            &kind,
            &bullet_row,
            &image,
            &number,
            &tiered,
            &continues,
            &start,
            &color.row,
            &size,
            &scale,
            &raise,
            &level,
            &label_indent,
            &text_indent,
        ] {
            group.add(row);
        }

        let this = Rc::new(Self {
            group,
            styles,
            kind,
            bullet_row,
            bullet,
            bullets,
            image,
            image_preview,
            images,
            choose_image,
            number,
            tiered,
            continues,
            start,
            color,
            size,
            scale,
            raise,
            level,
            label_indent,
            text_indent,
            shown: RefCell::new(Shown::of(None, &desk_model::ParaFormat::default())),
            units: Cell::new(units),
            editor,
            updating: Cell::new(false),
        });
        this.set_units(units);
        this.show(&Format::default());
        this.connect();
        this
    }

    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.kind.connect_selected_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if let Some(&kind) = KINDS.get(row.selected() as usize)
                && !this.updating.get()
            {
                this.set_kind(kind);
            }
        });
        let weak = Rc::downgrade(self);
        self.level.connect_value_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if !this.updating.get()
                && let Some(editor) = (this.editor)()
            {
                set_level(&editor, row.value() as u8 - 1);
            }
        });
        let weak = Rc::downgrade(self);
        self.bullet.connect_activate(move |_| {
            if let Some(this) = weak.upgrade() {
                this.type_bullet();
            }
        });
        let focus = gtk::EventControllerFocus::new();
        let weak = Rc::downgrade(self);
        focus.connect_leave(move |_| {
            if let Some(this) = weak.upgrade() {
                this.type_bullet();
            }
        });
        self.bullet.add_controller(focus);
        let weak = Rc::downgrade(self);
        self.bullets.connect_chosen(move |text| {
            if let Some(this) = weak.upgrade() {
                this.set_label(ListLabel::bullet(text));
            }
        });
        let weak = Rc::downgrade(self);
        self.images.connect_chosen(move |index| {
            if let (Some(this), Some(picture)) = (weak.upgrade(), bullet_pictures::ready(index)) {
                this.set_label(ListLabel::Image(picture));
            }
        });
        let weak = Rc::downgrade(self);
        self.choose_image.connect_clicked(move |button| {
            if let Some(this) = weak.upgrade() {
                this.choose_image(button);
            }
        });
        let weak = Rc::downgrade(self);
        self.tiered.connect_active_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            let on = row.is_active();
            this.edit_level("Tiered Numbers", |level| {
                if let ListLabel::Number { tiered, .. } = &mut level.label {
                    *tiered = on;
                }
            });
        });
        let weak = Rc::downgrade(self);
        self.number.connect_selected_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            let Some(&(format, prefix, suffix)) = NUMBERS.get(row.selected() as usize) else {
                return;
            };
            this.edit_level("Number Format", |level| {
                let tiered = matches!(level.label, ListLabel::Number { tiered: true, .. });
                level.label = ListLabel::Number {
                    format,
                    prefix: prefix.into(),
                    suffix: suffix.into(),
                    tiered,
                };
            });
        });
        let weak = Rc::downgrade(self);
        self.continues.connect_active_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            this.start.set_sensitive(!row.is_active());
            let start = (!row.is_active()).then(|| this.start.value() as u32);
            this.set_start(start);
        });
        let weak = Rc::downgrade(self);
        self.start.connect_value_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if !this.continues.is_active() {
                this.set_start(Some(row.value() as u32));
            }
        });
        for (row, indent) in [(&self.label_indent, true), (&self.text_indent, false)] {
            let weak = Rc::downgrade(self);
            row.connect_value_notify(move |row| {
                let Some(this) = weak.upgrade() else { return };
                let length = tab_stops::from_units(row.value(), this.units.get());
                this.edit_level("Indent", |level| {
                    if indent {
                        level.label_indent = length;
                    } else {
                        level.text_indent = length;
                    }
                });
            });
        }
        let weak = Rc::downgrade(self);
        self.size.connect_value_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            let size = row.value().round() as u16;
            this.edit_level("Label Size", |level| level.size = size);
        });
        let weak = Rc::downgrade(self);
        self.scale.connect_active_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            let scale = row.is_active();
            this.edit_level("Label Size", |level| level.scale_with_text = scale);
        });
        let weak = Rc::downgrade(self);
        self.raise.connect_value_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            let raise = Length::from_pt(row.value());
            this.edit_level("Label Position", |level| level.raise = raise);
        });
        let weak = Rc::downgrade(self);
        self.color.connect_changed(move || {
            let Some(this) = weak.upgrade() else { return };
            this.color
                .button
                .set_sensitive(this.color.switch.is_active());
            let color = this.color.value();
            this.edit_level("Label Color", |level| level.color = color);
        });
    }

    /// Gives the selected items a label of a kind. In a list, the label
    /// goes over the list style, with the distance to the text and the
    /// height of the ready one; it is that of the style when it is of
    /// that kind. Outside a list, the selection takes the ready list
    /// style of the kind (D-185).
    fn set_kind(&self, kind: Kind) {
        let shown = self.shown.borrow().clone();
        if self.updating.get() || shown.kind() == kind && !shown.differs {
            return;
        }
        let Some(editor) = (self.editor)() else {
            return;
        };
        let Some(list) = shown.list.filter(ListStyle::has_labels) else {
            set_ready(&editor, kind);
            return;
        };
        let ready = kind.ready(list.id, kind.ready_name());
        change_items(&editor, "List Style", |edit, from, to| {
            for (at, format) in paragraphs(edit, from, to)? {
                // Text with no list joins that of the first item, unless
                // there is no label to give it.
                if !edit.document().styles().in_list(&format) {
                    if kind == Kind::None {
                        continue;
                    }
                    edit.set_list_style(at, at, Some(list.id))?;
                }
                let styles = edit.document().styles();
                let own = format.list_style.and_then(|id| styles.list(id));
                let own = own.filter(|own| own.has_labels()).unwrap_or(&list);
                let defined = own.level(format.list_level);
                let like = if Kind::of(&defined.label) == kind {
                    defined.clone()
                } else {
                    ready.level(format.list_level).clone()
                };
                edit.change_list_items(at, at, |level| {
                    level.label = like.label.clone();
                    if kind != Kind::None {
                        level.text_indent = like.text_indent;
                        level.raise = like.raise;
                    }
                })?;
            }
            Ok(())
        });
    }

    /// Gives the selected items a label.
    fn set_label(&self, label: ListLabel) {
        let name = match label {
            ListLabel::Image(_) => "Image Bullet",
            _ => "Bullet",
        };
        self.edit_level(name, |level| level.label = label.clone());
    }

    /// Takes the bullet typed in the field, any text but none.
    fn type_bullet(&self) {
        let text = self.bullet.text();
        let shown = self.shown.borrow().clone();
        match &shown.definition.label {
            ListLabel::Bullet(_) if text.is_empty() => self.show_level(&shown),
            ListLabel::Bullet(now) if **now != *text => self.set_label(ListLabel::bullet(&text)),
            _ => {}
        }
    }

    /// Asks for the file of the picture of the image bullets.
    fn choose_image(self: &Rc<Self>, button: &gtk::Button) {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(&tr("Images")));
        filter.add_mime_type("image/*");
        let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let dialog = gtk::FileDialog::builder()
            .title(tr("Choose an Image for the Bullets"))
            .modal(true)
            .filters(&filters)
            .default_filter(&filter)
            .build();
        let parent = button.root().and_downcast::<gtk::Window>();
        let weak = Rc::downgrade(self);
        dialog.open(
            parent.as_ref(),
            gtk::gio::Cancellable::NONE,
            move |result| {
                let (Some(this), Ok(file)) = (weak.upgrade(), result) else {
                    return;
                };
                match bullet_pictures::picture_from_file(&file) {
                    Some(picture) => this.set_label(ListLabel::Image(picture)),
                    None => glib::g_warning!("desk", "cannot read the picture"),
                }
            },
        );
    }

    /// Changes the levels of the selected items over their list style. A
    /// paragraph with no list stays as it is, unless its indents change:
    /// it takes None, which holds them.
    fn edit_level(&self, name: &str, change: impl Fn(&mut ListLevel)) {
        if self.updating.get() {
            return;
        }
        let changed = |level: &ListLevel| {
            let mut level = level.clone();
            change(&mut level);
            level
        };
        let shown = self.shown.borrow().clone();
        if changed(&shown.definition) == shown.definition && !shown.differs {
            return;
        }
        let Some(editor) = (self.editor)() else {
            return;
        };
        let alone = changed(&ListLevel::default());
        let holds = !alone.label.is_some() && !alone.is_plain();
        change_items(&editor, name, |edit, from, to| {
            for (at, format) in paragraphs(edit, from, to)? {
                if holds && format.list_style.is_none() {
                    let none = edit.list_style_or_add(NONE, ListStyle::none)?;
                    edit.set_list_style(at, at, Some(none))?;
                }
            }
            edit.change_list_items(from, to, &change)
        });
    }

    /// Makes the first selected item start its list again at a number, or
    /// count on from the item before it.
    fn set_start(&self, start: Option<u32>) {
        if self.updating.get() || self.shown.borrow().kind() != Kind::Numbers {
            return;
        }
        let Some(editor) = (self.editor)() else {
            return;
        };
        let result = editor.text_edit("List Start", |edit, from, _| {
            edit.set_list_start(from.paragraph, start)
        });
        if let Err(error) = result {
            glib::g_warning!("desk", "cannot number the list: {error}");
        }
    }

    /// The group to put in the Inspector.
    pub fn widget(&self) -> &rows::Group {
        &self.group
    }

    /// Measures the indents in other units.
    pub fn set_units(&self, units: Units) {
        self.updating.set(true);
        self.units.set(units);
        tab_stops::set_units(&self.label_indent, units, 0.0, 1584.0);
        tab_stops::set_units(&self.text_indent, units, 0.0, 1584.0);
        self.updating.set(false);
        let shown = self.shown.borrow().clone();
        self.show_level(&shown);
    }

    /// Shows the list at the selection.
    pub fn show(&self, format: &Format) {
        let paragraph = &format.paragraph;
        let texts = format.texts.iter();
        let texts: Vec<Shown> = texts
            .map(|t| Shown::of(t.list.as_ref(), &t.paragraph))
            .collect();
        let shown = Shown {
            differs: differ(texts.iter()),
            ..Shown::of(format.list.as_ref(), paragraph)
        };
        self.updating.set(true);
        let names_differ = format.paragraphs_differ(|t| style_name(t.list.as_ref(), &t.paragraph));
        self.styles.button().set_label(&if names_differ {
            tr("Different Values")
        } else {
            style_name(format.list.as_ref(), paragraph)
        });
        let kind = shown.kind();
        let index = KINDS.iter().position(|k| *k == kind).unwrap_or(0) as u32;
        if self.kind.selected() != index {
            self.kind.set_selected(index);
        }
        let continues = paragraph.list_start.is_none();
        if self.continues.is_active() != continues {
            self.continues.set_active(continues);
        }
        self.start.set_sensitive(!continues);
        self.updating.set(false);
        self.show_level(&shown);
        self.show_different(&texts);
        *self.shown.borrow_mut() = shown;
        if let Some(start) = paragraph.list_start {
            self.updating.set(true);
            self.start.set_value(f64::from(start));
            self.updating.set(false);
        }
    }

    /// Says in each row whether the selected paragraphs do not share it.
    fn show_different(&self, texts: &[Shown]) {
        self.updating.set(true);
        self.kind
            .set_different(differ(texts.iter().map(Shown::kind)));
        self.label_indent
            .set_different(differ(texts.iter().map(|t| t.definition.label_indent)));
        self.text_indent
            .set_different(differ(texts.iter().map(|t| t.definition.text_indent)));
        // The rest is of the items that have a label.
        let items = || texts.iter().filter(|t| t.kind() != Kind::None);
        self.level.set_different(differ(items().map(|t| t.level)));
        self.size
            .set_different(differ(items().map(|t| t.definition.size)));
        self.scale
            .set_different(differ(items().map(|t| t.definition.scale_with_text)));
        self.raise
            .set_different(differ(items().map(|t| t.definition.raise)));
        self.color
            .set_different(differ(items().map(|t| t.definition.color)));
        let numbers = || texts.iter().filter(|t| t.kind() == Kind::Numbers);
        self.number
            .set_different(differ(numbers().map(|t| number_index(&t.definition.label))));
        self.tiered
            .set_different(differ(numbers().map(Shown::is_tiered)));
        self.updating.set(false);
    }

    fn show_level(&self, shown: &Shown) {
        self.updating.set(true);
        let (kind, definition) = (shown.kind(), &shown.definition);
        let numbered = kind == Kind::Numbers;
        let labelled = kind != Kind::None;
        self.bullet_row.set_visible(kind == Kind::Bullets);
        self.image.set_visible(kind == Kind::Images);
        self.number.set_visible(numbered);
        self.tiered.set_visible(numbered);
        self.continues.set_visible(numbered);
        self.start.set_visible(numbered);
        // A picture has no color of its own to set.
        self.color.row.set_visible(labelled && kind != Kind::Images);
        self.size.set_visible(labelled);
        self.scale.set_visible(labelled);
        self.raise.set_visible(labelled);
        self.level.set_visible(labelled);
        let set = |row: &rows::SpinRow, value: f64| {
            if (row.value() - value).abs() > 0.001 {
                row.set_value(value);
            }
        };
        set(&self.level, f64::from(shown.level) + 1.0);
        match &definition.label {
            ListLabel::None => {}
            ListLabel::Bullet(text) => {
                if self.bullet.text() != **text {
                    self.bullet.set_text(text);
                }
            }
            ListLabel::Image(picture) => {
                self.image_preview
                    .set_paintable(bullet_pictures::texture(picture).as_ref());
            }
            label @ ListLabel::Number { .. } => {
                if let Some(index) = number_index(label)
                    && self.number.selected() != index as u32
                {
                    self.number.set_selected(index as u32);
                }
                let tiered = shown.is_tiered();
                if self.tiered.is_active() != tiered {
                    self.tiered.set_active(tiered);
                }
                if self.continues.is_active() {
                    set(&self.start, f64::from(definition.start));
                }
            }
        }
        let units = self.units.get();
        set(
            &self.label_indent,
            tab_stops::in_units(definition.label_indent, units),
        );
        set(
            &self.text_indent,
            tab_stops::in_units(definition.text_indent, units),
        );
        set(&self.size, f64::from(definition.size));
        if self.scale.is_active() != definition.scale_with_text {
            self.scale.set_active(definition.scale_with_text);
        }
        set(&self.raise, definition.raise.to_pt());
        self.color.show(definition.color);
        self.updating.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::{Document, ListItem};

    #[test]
    fn number_formats_look_like_their_labels() {
        assert_eq!(number_name(NUMBERS[0]), "1. 2. 3.");
        assert_eq!(number_name(NUMBERS[11]), "(I) (II) (III)");
        // PXV-45: the sequences of Chinese, Japanese and Korean.
        assert_eq!(number_name(NUMBERS[15]), "① ② ③");
        assert_eq!(number_name(NUMBERS[16]), "一、 二、 三、");
        assert_eq!(number_name(NUMBERS[29]), "일. 이. 삼.");
        let label = ListLabel::number(NumberFormat::LowerAlpha, ")");
        assert_eq!(number_index(&label), Some(9));
        // A label that the menu does not have shows its number format.
        let label = ListLabel::Number {
            format: NumberFormat::LowerRoman,
            prefix: "[".into(),
            suffix: "]".into(),
            tiered: false,
        };
        assert_eq!(number_index(&label), Some(2));
        assert_eq!(number_index(&ListLabel::bullet("•")), None);
    }

    /// The group over a new document of three lines, all selected.
    fn with_group(check: fn(&TextEditor, &ListsGroup, &dyn Fn())) {
        crate::with_gtk(move || {
            let document = crate::templates::with_ready_styles(Document::new_word_processing());
            let view = crate::DocumentView::new();
            let editor = TextEditor::new(&view, document);
            editor.replace_selection("Typing", "one\ntwo\nthree");
            editor.select_all();
            let of = editor.clone();
            let group = ListsGroup::new(Rc::new(move || Some(of.clone())), Units::Points);
            group.show(&editor.format());
            check(&editor, &group, &|| group.show(&editor.format()));
        });
    }

    /// The items of the three lines.
    fn items(editor: &TextEditor) -> Vec<Option<ListItem>> {
        let document = editor.document();
        document.styles().list_items(document.body().iter())
    }

    fn labels(editor: &TextEditor) -> Vec<String> {
        let label = |item: Option<ListItem>| item.map(|i| i.label).unwrap_or_default();
        items(editor).into_iter().map(label).collect()
    }

    /// The names of the rows that show.
    fn rows_shown(group: &ListsGroup) -> Vec<String> {
        let rows: [(&str, bool); 13] = [
            ("Bullet", group.bullet_row.is_visible()),
            ("Image", group.image.is_visible()),
            ("Number Format", group.number.is_visible()),
            ("Tiered Numbers", group.tiered.is_visible()),
            ("Continue from Previous", group.continues.is_visible()),
            ("Start At", group.start.is_visible()),
            ("Label Color", group.color.row.is_visible()),
            ("Size", group.size.is_visible()),
            ("Scale with Text", group.scale.is_visible()),
            ("Align", group.raise.is_visible()),
            ("Indent Level", group.level.is_visible()),
            ("Bullet Indent", group.label_indent.is_visible()),
            ("Text Indent", group.text_indent.is_visible()),
        ];
        let shown = rows.into_iter().filter(|(_, visible)| *visible);
        shown.map(|(name, _)| name.to_owned()).collect()
    }

    fn select_kind(group: &ListsGroup, kind: Kind) {
        let index = KINDS.iter().position(|k| *k == kind).unwrap();
        group.kind.set_selected(index as u32);
    }

    #[test]
    fn b125_lists_ac30_each_kind_has_the_rows_of_the_mockup() {
        with_group(|_, group, show| {
            assert_eq!(rows_shown(group), ["Bullet Indent", "Text Indent"]);
            let looks = ["Size", "Scale with Text", "Align"];
            let places = ["Indent Level", "Bullet Indent", "Text Indent"];
            for (kind, own) in [
                (Kind::Bullets, &["Bullet", "Label Color"][..]),
                (Kind::Images, &["Image"]),
                (
                    Kind::Numbers,
                    &[
                        "Number Format",
                        "Tiered Numbers",
                        "Continue from Previous",
                        "Start At",
                        "Label Color",
                    ],
                ),
            ] {
                select_kind(group, kind);
                show();
                assert_eq!(rows_shown(group), [own, &looks, &places].concat());
            }
        });
    }

    #[test]
    fn b125_lists_ac29_the_list_styles_are_ready_and_marked() {
        with_group(|editor, group, show| {
            let ready = [
                "None",
                "Bullet",
                "Big Bullet",
                "Dash",
                "Image",
                "Numbered",
                "Lettered",
                "Harvard",
                "Note Taking",
            ];
            assert_eq!(group.styles.names(), ready);
            group.styles.choose("Lettered");
            assert_eq!(labels(editor), ["A.", "B.", "C."]);
            show();
            let name = || group.styles.button().label().unwrap();
            assert_eq!(name(), "Lettered");
            // A row changes the list over its style, which says so.
            group.size.set_value(150.0);
            show();
            assert_eq!(name(), "Lettered*");
            assert_eq!(group.styles.names()[6], "Lettered*");
            // Another style leaves nothing of it.
            group.styles.choose("Bullet");
            assert_eq!(items(editor)[0].as_ref().unwrap().definition.size, 100);
            show();
            group.styles.choose("None");
            assert_eq!(items(editor), [None, None, None]);
            show();
            assert_eq!(name(), "None");
        });
    }

    #[test]
    fn b125_lists_ac31_a_kind_goes_over_the_list_style() {
        with_group(|editor, group, show| {
            // Outside a list, a kind gives its ready style.
            select_kind(group, Kind::Numbers);
            show();
            assert_eq!(labels(editor), ["1.", "2.", "3."]);
            let name = || group.styles.button().label().unwrap();
            assert_eq!(name(), "Numbered");
            select_kind(group, Kind::Bullets);
            show();
            assert_eq!(labels(editor), ["\u{2022}"; 3]);
            assert_eq!(name(), "Numbered*");
            // The kind of the style is the style as it is.
            select_kind(group, Kind::Numbers);
            show();
            assert_eq!(name(), "Numbered");
            // No Bullets keeps the text where it is, and can come back.
            select_kind(group, Kind::None);
            show();
            assert_eq!((name().as_str(), group.kind.selected()), ("Numbered*", 0));
            assert_eq!(rows_shown(group), ["Bullet Indent", "Text Indent"]);
            let item = items(editor)[1].clone().unwrap();
            assert_eq!((item.label.as_str(), item.number), ("", None));
            assert_eq!(item.definition.text_indent, Length::from_points(18));
            select_kind(group, Kind::Images);
            show();
            let item = items(editor)[1].clone().unwrap();
            assert!(matches!(item.definition.label, ListLabel::Image(_)));
        });
    }

    #[test]
    fn b125_lists_ac31_items_that_differ_change_together() {
        with_group(|editor, group, show| {
            let line = |index: usize| {
                let end = editor.document().body().get(index).unwrap().text().len();
                editor.select(crate::text_nav::Selection {
                    anchor: crate::text_nav::Spot::new(index, 0),
                    focus: crate::text_nav::Spot::new(index, end),
                });
            };
            let levels = |editor: &TextEditor| -> Vec<u8> {
                let level = |item: Option<ListItem>| item.map_or(0, |i| i.level);
                items(editor).into_iter().map(level).collect()
            };
            set_style(editor, "Harvard", ListStyle::harvard);
            line(1);
            assert!(editor.change_list_level(1, false));
            line(2);
            editor.set_list_style(None);
            editor.select_all();
            show();
            assert_eq!(labels(editor), ["I.", "A.", ""]);
            // The rows say what the items do not share.
            let name = || group.styles.button().label().unwrap();
            assert_eq!(name(), "Different Values");
            // The kind of the first item goes to all: the text with no list
            // joins its list, and each item keeps the label of its level.
            group.kind.choose_different(4);
            show();
            assert_eq!(labels(editor), ["I.", "A.", "II."]);
            assert_eq!(name(), "Harvard");
            // A level typed is that of each item.
            group.level.type_different("2");
            show();
            assert_eq!(levels(editor), [1, 1, 1]);
            line(1);
            show();
            select_kind(group, Kind::Bullets);
            editor.select_all();
            show();
            group.kind.choose_different(4);
            assert_eq!(labels(editor), ["A.", "B.", "C."]);
            // An indent leaves the items in their list, and gives None to the
            // text with no list only.
            line(0);
            editor.set_list_style(None);
            editor.select_all();
            show();
            group.text_indent.type_different("30");
            let found = items(editor);
            assert_eq!(labels(editor), ["", "A.", "B."]);
            for item in found {
                let indent = item.unwrap().definition.text_indent;
                assert_eq!(indent, Length::from_points(30));
            }
            // The size is of labels: the text with none takes no style.
            editor.undo();
            show();
            group.size.set_value(150.0);
            assert!(items(editor)[0].is_none());
        });
    }

    #[test]
    fn b125_lists_ac32_text_with_no_list_takes_the_two_indents() {
        with_group(|editor, group, show| {
            group.label_indent.set_value(20.0);
            show();
            group.text_indent.set_value(10.0);
            show();
            for item in items(editor) {
                let item = item.expect("the indents make it an item");
                assert_eq!(item.label, "");
                assert_eq!(item.definition.label_indent, Length::from_points(20));
                assert_eq!(item.definition.text_indent, Length::from_points(10));
            }
            // It still has no list style, and no other row shows.
            assert_eq!(group.styles.button().label().unwrap(), "None*");
            assert_eq!(rows_shown(group), ["Bullet Indent", "Text Indent"]);
            assert_eq!(group.styles.names()[0], "None*");
            assert_eq!(group.styles.names().len(), 9);
            group.styles.choose("None*");
            assert_eq!(items(editor), [None, None, None]);
        });
    }

    #[test]
    fn b125_lists_ac33_ready_bullets_and_images_change_the_label() {
        with_group(|editor, group, show| {
            select_kind(group, Kind::Bullets);
            show();
            group.bullets.choose("\u{2605}");
            show();
            assert_eq!(labels(editor), ["\u{2605}"; 3]);
            assert_eq!(group.bullet.text(), "\u{2605}");
            // The field takes any text, and gets its bullet back when it is
            // left empty.
            group.bullet.set_text("=>");
            group.bullet.emit_activate();
            show();
            assert_eq!(labels(editor), ["=>"; 3]);
            group.bullet.set_text("");
            group.bullet.emit_activate();
            assert_eq!(group.bullet.text(), "=>");
            select_kind(group, Kind::Images);
            show();
            let star = bullet_pictures::PER_ROW * 2 + 4;
            group.images.choose("Star, Red");
            let item = items(editor)[2].clone().unwrap();
            let picture = bullet_pictures::ready(star).unwrap();
            assert_eq!(item.definition.label, ListLabel::Image(picture));
        });
    }

    #[test]
    fn b125_lists_ac34_tiered_numbers_are_a_switch() {
        with_group(|editor, group, show| {
            select_kind(group, Kind::Numbers);
            show();
            assert!(!group.tiered.is_active());
            group.tiered.set_active(true);
            show();
            assert!(group.tiered.is_active());
            // The level under the first shows its number.
            let second = editor.document().body().get(1).unwrap().id();
            editor
                .text_edit("List Level", |edit, _, _| {
                    let at = desk_model::Position::new(second, 0);
                    edit.change_list_level(at, at, 1, false)
                })
                .unwrap();
            assert_eq!(labels(editor), ["1.", "1.1.", "2."]);
            group.tiered.set_active(false);
            assert_eq!(labels(editor), ["1.", "1.", "2."]);
            // The first level of Legal, from the List menu, counts with the
            // others.
            set_list(editor, "tiered");
            show();
            assert!(group.tiered.is_active());
        });
    }

    /// B-261, the survey of Pages (PS-1349 to PS-1361): each row of a label
    /// changes its own part of it, for the three kinds.
    #[test]
    fn b261_each_row_of_a_label_changes_its_part() {
        with_group(|editor, group, show| {
            let first = || items(editor)[0].clone().unwrap().definition;
            for (step, kind) in [Kind::Bullets, Kind::Images, Kind::Numbers]
                .into_iter()
                .enumerate()
            {
                select_kind(group, kind);
                show();
                let by = step as f64;
                let red = desk_model::Rgba::rgb(200, 0, step as u8);
                group.label_indent.set_value(10.0 + by);
                show();
                group.text_indent.set_value(30.0 + by);
                show();
                group.size.set_value(80.0 + by);
                show();
                group.raise.set_value(3.0 + by);
                show();
                let now = first();
                assert_eq!(now.label_indent, Length::from_pt(10.0 + by));
                assert_eq!(now.text_indent, Length::from_pt(30.0 + by));
                assert_eq!(now.size, 80 + step as u16);
                assert_eq!(now.raise, Length::from_pt(3.0 + by));
                if kind != Kind::Images {
                    group.color.button.set_rgba(&crate::formatting::to_gdk(red));
                    show();
                    assert_eq!(first().color, Some(red));
                    group.color.switch.set_active(false);
                    show();
                    assert_eq!(first().color, None);
                }
            }
            // The numbers start where the field says, or go on.
            group.continues.set_active(false);
            show();
            group.start.set_value(5.0);
            show();
            assert_eq!(labels(editor), ["5.", "6.", "7."]);
            // The fifteen formats of Pages come first.
            let mut found = Vec::new();
            for index in 0..15 {
                group.number.set_selected(index);
                show();
                assert_eq!(group.number.selected(), index);
                found.push(labels(editor)[0].clone());
            }
            let each = |wrap: fn(&str) -> String| ["5", "V", "v", "E", "e"].map(wrap);
            let expected = [
                each(|n| format!("{n}.")),
                each(|n| format!("{n})")),
                each(|n| format!("({n})")),
            ];
            assert_eq!(found, expected.concat());
        });
    }
}
