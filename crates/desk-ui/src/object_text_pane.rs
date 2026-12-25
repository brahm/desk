// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The formatting of the text of a selected shape or text box, in the Text
//! tab of the Inspector (OBJ-13): the font, its size, style and color, and
//! the alignment, as the Text inspector of Pages sets them for all the
//! text of a selected object. The rows change the whole text of
//! each selected shape and text box; with the text being edited, the
//! Inspector shows the tabs of text instead.
//!
//! The same groups, made a second time, are the Font and Alignment groups
//! of the Style tab of text in window M+ (step 2), where they take the
//! place of the format bar of interface B; [`ObjectTextGroups::show_text`]
//! shows them for selected text.
//!
//! The Font group has the Type row under Family, which lists the faces
//! of the family, and, in the Format pane of text, the Advanced Options
//! that the Inspector fills ([`ObjectTextGroups::add_advanced`]), as the
//! scene of window M+ draws them (INT-15, B-019).
//!
//! The style and alignment toggles run the actions of the window, which
//! format the text of the selected objects as they format selected text;
//! the rest calls the editor through `editor`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use desk_model::{CharAttrs, CharFormat, Length, TextOutline};

use crate::fonts::{Face, face_name, family_faces, nearest_face};

use crate::editing::Format;
use crate::fill_rows::{DIFFERENT, FillRows, Kind, say_different};
use crate::formatting::{EditorOf, from_gdk, labelled, to_gdk};
use crate::i18n::{n_, tr};
use crate::rows;

/// The largest font size Pages takes, in points.
const MAX_FONT_SIZE: f64 = 1638.0;

/// The style toggles: an icon, the action and a name.
pub(crate) const STYLES: [(&str, &str, &str); 4] = [
    ("format-text-bold-symbolic", "win.bold", n_("Bold")),
    ("format-text-italic-symbolic", "win.italic", n_("Italic")),
    (
        "format-text-underline-symbolic",
        "win.underline",
        n_("Underline"),
    ),
    (
        "format-text-strikethrough-symbolic",
        "win.strikethrough",
        n_("Strikethrough"),
    ),
];

/// The style class that turns the pictures of the alignments a quarter turn,
/// for lines that go from top to bottom (B-327).
const VERTICAL: &str = "desk-vertical";

/// The alignments: an icon, the target of `win.align` and a name.
const ALIGNMENTS: [(&str, &str, &str); 4] = [
    ("format-justify-left-symbolic", "left", n_("Align Left")),
    ("format-justify-center-symbolic", "center", n_("Center")),
    ("format-justify-right-symbolic", "right", n_("Align Right")),
    ("format-justify-fill-symbolic", "justify", n_("Justify")),
];

/// The buttons of the alignments, those of text and then `more`, which run
/// `win.align`.
pub(crate) fn alignment_buttons(more: &[(&str, &str, &str)]) -> gtk::Box {
    let buttons = gtk::Box::builder()
        .spacing(2)
        .valign(gtk::Align::Center)
        .build();
    for (icon, target, name) in ALIGNMENTS.iter().chain(more) {
        let button = gtk::ToggleButton::builder()
            .icon_name(*icon)
            .tooltip_text(tr(name))
            .build();
        labelled(&button, &tr(name));
        button.set_action_name(Some("win.align"));
        button.set_action_target_value(Some(&target.to_variant()));
        buttons.append(&button);
    }
    buttons
}

/// The row of the two buttons of the indent.
pub(crate) fn indent_row() -> impl rows::Row {
    rows::buttons(
        &tr("Indent"),
        &[
            ("format-indent-less-symbolic", "win.decrease-indent"),
            ("format-indent-more-symbolic", "win.increase-indent"),
        ],
    )
}

/// The Font and Alignment groups of the Text tab of an object.
pub struct ObjectTextGroups {
    font: rows::Group,
    alignment: rows::Group,
    /// The buttons of the alignments.
    alignments: gtk::Box,
    /// The family, whose row opens the Fonts popover.
    family: adw::ActionRow,
    family_label: gtk::Label,
    /// The faces of the family shown.
    typeface: rows::ComboRow,
    /// The family whose faces `typeface` lists, and those faces.
    faces: RefCell<(String, Vec<Face>)>,
    size: rows::SpinRow,
    /// The Advanced Options, hidden for the text of a shape.
    advanced: rows::ExpanderRow,
    color: gtk::ColorDialogButton,
    color_row: rows::ActionRow,
    /// The button of the Colors popover, which shows `color`.
    colors: gtk::MenuButton,
    /// The gradient or picture that fills the letters in place of their
    /// color (PXV-04).
    fill: Rc<FillRows>,
    /// Whether a gradient runs across the whole page: "Apply gradient to
    /// entire page" of Pages 15.4 (W052).
    fill_page: rows::SwitchRow,
    /// Whether the selected objects differ in what fills their letters.
    fills_differ: Cell<bool>,
    /// The outline of the letters shown, which No Fill leaves alone.
    outline: Cell<Option<TextOutline>>,
    updating: Cell<bool>,
}

impl ObjectTextGroups {
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let font = rows::Group::builder().title(tr("Font")).build();
        let (family, family_label) = rows::command_saying(&tr("Family"), "");
        family_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        family_label.set_max_width_chars(16);
        family.set_action_name(Some("win.fonts"));
        family.set_tooltip_text(Some(&tr("Fonts")));
        font.add(&family);
        let typeface = rows::ComboRow::builder()
            .title(tr("Type"))
            .model(&gtk::StringList::new(&[]))
            .build();
        font.add(&typeface);

        let size = rows::SpinRow::with_range(1.0, MAX_FONT_SIZE, 1.0);
        size.set_title(&tr("Size"));
        size.set_unit(rows::Unit::Points, &tr("Points"));
        size.set_digits(0);
        font.add(&size);

        let toggles = gtk::Box::builder()
            .spacing(2)
            .valign(gtk::Align::Center)
            .build();
        for (icon, action, name) in STYLES {
            let button = gtk::ToggleButton::builder()
                .icon_name(icon)
                .action_name(action)
                .tooltip_text(tr(name))
                .build();
            labelled(&button, &tr(name));
            toggles.append(&button);
        }
        let style_row = rows::ActionRow::builder().title(tr("Style")).build();
        style_row.add_suffix(&toggles);
        font.add(&style_row);

        let color = gtk::ColorDialogButton::new(Some(
            gtk::ColorDialog::builder()
                .title(tr("Text Color"))
                .modal(true)
                .with_alpha(true)
                .build(),
        ));
        color.set_valign(gtk::Align::Center);
        labelled(&color, &tr("Text Color"));
        let color_row = rows::ActionRow::builder().title(tr("Text Color")).build();
        // The Colors popover opens from the row (INT-16, step 2 of M+).
        let colors = crate::color_popover::button(&color, &tr("Text Color"));
        color_row.add_suffix(&colors);
        // The fill of the letters, before their color, as the menu of
        // the text color of Pages offers it (PXV-04).
        let fill = FillRows::new(
            &[
                Kind::Plain,
                Kind::Gradient,
                Kind::Advanced,
                Kind::Image,
                Kind::TintedImage,
                Kind::Hollow,
            ],
            &tr("Color Fill"),
        );
        let mut fill_rows = fill.rows().into_iter();
        if let Some(first) = fill_rows.next() {
            font.add(first);
        }
        font.add(&color_row);
        for row in fill_rows {
            font.add(row);
        }
        let fill_page = rows::SwitchRow::builder()
            .title(tr("Apply Gradient to Entire Page"))
            .subtitle(tr("The gradient stretches across the page"))
            .build();
        font.add(&fill_page);
        if let Some(ready) = fill.ready_row() {
            font.add(ready);
        }
        let advanced = rows::ExpanderRow::builder()
            .title(tr("Advanced Options"))
            .build();
        advanced.set_visible(false);
        font.add(&advanced);

        let alignment = rows::Group::builder().title(tr("Alignment")).build();
        let directed = gtk::Box::builder()
            .spacing(2)
            .valign(gtk::Align::Center)
            .build();
        let alignments = alignment_buttons(&[]);
        directed.append(&alignments);
        // The direction of the paragraph, beside the alignments as in
        // Pages 15.4, and always there, as GNOME shows it (W071, D-022).
        // The way of the letters keeps its picture in vertical text.
        let direction = gtk::ToggleButton::builder()
            .icon_name("format-text-direction-rtl-symbolic")
            .tooltip_text(tr("Right to Left"))
            .build();
        labelled(&direction, &tr("Right to Left"));
        direction.set_action_name(Some("win.text-direction"));
        directed.append(&direction);
        let horizontal = rows::ActionRow::builder().title(tr("Horizontal")).build();
        horizontal.add_suffix(&directed);
        alignment.add(&horizontal);
        alignment.add(&indent_row());

        let this = Rc::new(Self {
            font,
            alignment,
            alignments,
            family,
            family_label,
            typeface,
            faces: RefCell::new((String::new(), Vec::new())),
            size,
            advanced,
            color,
            color_row,
            colors,
            fill,
            fill_page,
            fills_differ: Cell::new(false),
            outline: Cell::new(None),
            updating: Cell::new(false),
        });

        let weak = Rc::downgrade(&this);
        let of = editor.clone();
        this.typeface.connect_selected_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            let Some((weight, italic)) =
                this.faces.borrow().1.get(row.selected() as usize).copied()
            else {
                return;
            };
            if let Some(editor) = of() {
                editor.set_character_attrs(
                    "Typeface",
                    &CharAttrs {
                        weight: Some(weight),
                        italic: Some(italic),
                        ..CharAttrs::default()
                    },
                );
            }
        });
        let weak = Rc::downgrade(&this);
        let of = editor.clone();
        this.size.connect_value_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            if let Some(editor) = of() {
                editor.set_character_attrs(
                    "Font Size",
                    &CharAttrs {
                        font_size: Some(Length::from_pt(row.value())),
                        ..CharAttrs::default()
                    },
                );
            }
        });
        let weak = Rc::downgrade(&this);
        let of = editor.clone();
        this.color.connect_rgba_notify(move |button| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            if let Some(editor) = of() {
                editor.set_character_attrs(
                    "Text Color",
                    &CharAttrs {
                        color: Some(from_gdk(&button.rgba())),
                        ..CharAttrs::default()
                    },
                );
            }
        });
        let weak = Rc::downgrade(&this);
        let of = editor.clone();
        this.fill_page.connect_active_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            if let Some(editor) = of() {
                editor.set_character_attrs(
                    "Text Color",
                    &CharAttrs {
                        fill_page: Some(row.is_active()),
                        ..CharAttrs::default()
                    },
                );
            }
        });
        let weak = Rc::downgrade(&this);
        let of = editor.clone();
        this.fill.connect_changed(move || {
            let Some(this) = weak.upgrade() else { return };
            this.show_fill_rows();
            if this.updating.get() {
                return;
            }
            if let Some(editor) = of() {
                // No Fill keeps the fill, for when the letters have one again.
                // Only that choice and the way back change the outline, so
                // that letters with none beside those shown stay so.
                let hollow = this.fill.kind() == Kind::Hollow;
                let turned = this.outline.get().filter(|o| o.filled == hollow);
                editor.set_character_attrs(
                    "Text Color",
                    &CharAttrs {
                        fill: (!hollow).then(|| this.fill.value()),
                        outline: turned.map(|outline| {
                            Some(TextOutline {
                                filled: !hollow,
                                ..outline
                            })
                        }),
                        ..CharAttrs::default()
                    },
                );
            }
        });
        this.show_fill_rows();
        this
    }

    /// The groups, to put in the Text tab.
    pub fn groups(&self) -> [&rows::Group; 2] {
        [&self.font, &self.alignment]
    }

    /// The row of the family, which the Fonts popover opens on.
    pub fn family_row(&self) -> &adw::ActionRow {
        &self.family
    }

    /// Puts a row in the Advanced Options of the Font group.
    pub fn add_advanced(&self, row: &dyn rows::Row) {
        self.advanced.add_row(row);
    }

    /// Shows the Advanced Options, which are hidden at first.
    pub fn show_advanced(&self, on: bool) {
        self.advanced.set_visible(on);
    }

    /// The button of the Colors popover of the text color, which
    /// `win.colors` opens.
    pub fn colors_button(&self) -> &gtk::MenuButton {
        &self.colors
    }

    /// Shows the formatting of the text of the selected object. A shape
    /// with no text has no characters to format yet, only its paragraph.
    pub fn show(&self, format: &Format, has_text: bool) {
        let Some(info) = &format.object else {
            return;
        };
        let editable = !info.all_locked;
        self.font.set_sensitive(editable && has_text);
        self.font.set_description(
            (!has_text)
                .then(|| tr("Type in the shape to format its text"))
                .as_deref(),
        );
        self.alignment.set_sensitive(editable);
        self.show_characters(format);
    }

    /// Shows the formatting at selected text, in the Format pane of text
    /// (step 2 of window M+), where these groups take the place of the
    /// format bar of interface B.
    pub fn show_text(&self, format: &Format) {
        self.show_characters(format);
    }

    /// Shows the Text Color row while no gradient or picture fills the
    /// letters.
    fn show_fill_rows(&self) {
        let kind = (!self.fills_differ.get()).then(|| self.fill.kind());
        self.color_row.set_visible(kind == Some(Kind::Plain));
        self.fill_page
            .set_visible(matches!(kind, Some(Kind::Gradient | Kind::Advanced)));
    }

    /// Lists the faces of the family at the selection, and chooses the one
    /// nearest to its weight and slant, as the Fonts popover does.
    fn show_typeface(&self, character: &CharFormat) {
        let family = &*character.font_family;
        if self.faces.borrow().0 != family {
            let faces = family_faces(&self.font.widget().pango_context(), family);
            let names: Vec<String> = faces.iter().copied().map(face_name).collect();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            *self.faces.borrow_mut() = (family.to_owned(), faces);
            self.typeface.set_model(Some(&gtk::StringList::new(&names)));
        }
        let index = nearest_face(&self.faces.borrow().1, (character.weight, character.italic));
        if self.typeface.selected() != index as u32 {
            self.typeface.set_selected(index as u32);
        }
    }

    /// Shows the font, its size and its color at the selection.
    fn show_characters(&self, format: &Format) {
        self.updating.set(true);
        if format.vertical {
            self.alignments.add_css_class(VERTICAL);
        } else {
            self.alignments.remove_css_class(VERTICAL);
        }
        let character = &format.character;
        let families_differ = format.characters_differ(|c| c.font_family.clone());
        let different = families_differ.then(|| tr("Different Values"));
        self.family_label
            .set_label(different.as_deref().unwrap_or(&character.font_family));
        self.show_typeface(character);
        self.typeface
            .set_different(families_differ || format.characters_differ(|c| (c.weight, c.italic)));
        let size = character.font_size.to_pt();
        if (self.size.value() - size).abs() > 0.01 {
            self.size.set_value(size);
        }
        self.size
            .set_different(format.characters_differ(|c| c.font_size));
        let colors_differ = format.characters_differ(|c| c.color);
        say_different(&self.color_row, colors_differ);
        let color = if colors_differ {
            DIFFERENT
        } else {
            to_gdk(character.color)
        };
        if self.color.rgba() != color {
            self.color.set_rgba(&color);
        }
        self.outline.set(character.outline);
        self.fill.offer_hollow(character.outline.is_some());
        self.fill.show(character.fill.as_ref(), character.color);
        let hollow = |c: &CharFormat| c.outline.is_some_and(|outline| !outline.filled);
        if hollow(character) {
            self.fill.show_hollow();
        }
        let fills_differ = format.characters_differ(|c| (c.fill.clone(), hollow(c)));
        self.fills_differ.set(fills_differ);
        self.fill.set_different(fills_differ, false);
        if self.fill_page.is_active() != character.fill_page {
            self.fill_page.set_active(character.fill_page);
        }
        self.fill_page
            .set_different(format.characters_differ(|c| c.fill_page));
        self.show_fill_rows();
        self.updating.set(false);
    }
    /// Whether the size and the color say that the objects differ.
    #[cfg(test)]
    pub fn shown_different(&self) -> (bool, bool) {
        (!self.size.get_visible(), self.color.rgba() == DIFFERENT)
    }

    /// Types a size for objects with different ones.
    #[cfg(test)]
    pub fn type_size(&self, text: &str) {
        self.size.type_different(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use desk_model::{Fill, Rgba};

    use crate::text_nav::{Selection, Spot};

    /// B-125-text-panes AC-83 (T148, S080, W071): the buttons of the alignment
    /// show lines from top to bottom while the text is vertical.
    #[test]
    fn t148_s080_the_alignments_of_vertical_text_have_their_pictures() {
        crate::with_gtk(|| {
            crate::editing::surfaces_test::with_words("Words", |editor, surface, id| {
                let held = editor.clone();
                let groups = ObjectTextGroups::new(Rc::new(move || Some(held.clone())));
                let turned = || {
                    groups.show_text(&editor.format());
                    groups.alignments.has_css_class(VERTICAL)
                };
                assert!(!turned(), "on a {surface}");
                editor.leave_story(None);
                editor.select_objects(vec![id]);
                editor.set_vertical_text(true);
                assert!(turned(), "on a {surface}");
                editor.edit_text_box(id, 0, None);
                assert!(turned(), "on a {surface}");
                editor.undo();
                assert!(!turned(), "on a {surface}");
            });
        });
    }

    /// B-125-text-panes AC-8 (S066, T134): the letters of an outlined text
    /// can have nothing inside, and get their fill back.
    #[test]
    fn fmt_04_no_fill_is_there_for_outlined_letters_only() {
        crate::with_gtk(|| {
            crate::editing::surfaces_test::with_words("Words", |editor, surface, _| {
                let held = editor.clone();
                let groups = ObjectTextGroups::new(Rc::new(move || Some(held.clone())));
                let character = || {
                    groups.show_text(&editor.format());
                    editor.format().character
                };
                let kinds = || groups.fill.kinds_offered();
                let set = |attrs: &CharAttrs| {
                    editor.set_character_attrs("Look", attrs);
                    character()
                };
                let gradient = Fill::Gradient {
                    from: Rgba::rgb(200, 0, 0),
                    to: Rgba::rgb(0, 0, 200),
                    angle: 0,
                };
                set(&CharAttrs {
                    fill: Some(Some(gradient.clone())),
                    ..CharAttrs::default()
                });
                assert_eq!(kinds(), 5, "on a {surface}");
                let line = TextOutline::default();
                set(&CharAttrs {
                    outline: Some(Some(line)),
                    ..CharAttrs::default()
                });
                assert_eq!(kinds(), 6, "on a {surface}");
                groups.fill.select(Kind::Hollow);
                let hollow = TextOutline {
                    filled: false,
                    ..line
                };
                let shown = character();
                assert_eq!(shown.outline, Some(hollow), "on a {surface}");
                assert_eq!(shown.fill, Some(gradient.clone()));
                assert_eq!(groups.fill.kind(), Kind::Hollow);
                assert!(!groups.color_row.is_visible());
                groups.fill.select(Kind::Gradient);
                let shown = character();
                assert_eq!((shown.outline, shown.fill), (Some(line), Some(gradient)));
                // Without an outline there is nothing else to see.
                groups.fill.select(Kind::Hollow);
                set(&CharAttrs {
                    outline: Some(None),
                    ..CharAttrs::default()
                });
                assert_eq!((kinds(), groups.fill.kind()), (5, Kind::Gradient));
                // Another fill leaves letters with no outline beside those
                // with one as they are.
                let (start, end) = editor.selection().ordered();
                let second = Spot::new(start.paragraph, start.offset + 1);
                let select = |anchor, focus| editor.select(Selection { anchor, focus });
                select(start, second);
                set(&CharAttrs {
                    outline: Some(Some(line)),
                    ..CharAttrs::default()
                });
                select(start, end);
                character();
                groups.fill.select(Kind::Color);
                select(second, end);
                assert_eq!(character().outline, None, "on a {surface}");
            });
        });
    }

    /// B-261, the survey of Pages (PS-1384): a gradient of the letters goes
    /// across the whole page with its switch.
    #[test]
    fn b261_a_gradient_goes_across_the_page() {
        crate::with_gtk(|| {
            crate::editing::surfaces_test::with_words("Words", |editor, surface, _| {
                let held = editor.clone();
                let groups = ObjectTextGroups::new(Rc::new(move || Some(held.clone())));
                let show = || groups.show_text(&editor.format());
                show();
                assert!(!groups.fill_page.is_visible(), "on a {surface}");
                groups.fill.select(Kind::Gradient);
                show();
                assert!(groups.fill_page.is_visible(), "on a {surface}");
                groups.fill_page.set_active(true);
                show();
                assert!(editor.format().character.fill_page, "on a {surface}");
                groups.fill_page.set_active(false);
                assert!(!editor.format().character.fill_page, "on a {surface}");
            });
        });
    }
}
