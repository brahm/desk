// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The effects of characters in the Inspector, as the Text
//! inspector of Pages has them: tracking, ligatures, outline and the
//! background of characters (FMT-04, FMT-09, FMT-10, FMT-20), and the
//! shadow of the text, which Pages sets in its Graphic inspector when
//! text is selected (FMT-03).

use crate::rows;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use desk_model::{
    Baseline, BorderStyle, Brush, Capitalization, CharAttrs, CharFormat, Emphasis, EmphasisMark,
    Language, Length, Ligatures, LineColor, Rgba, Shadow, TextOutline,
};

use crate::editing::{Format, differ};
use crate::fill_rows::{DIFFERENT, say_different};
use crate::formatting::{EditorOf, from_gdk, labelled, to_gdk};
use crate::i18n::tr;

/// A change that a row makes through the editor.
pub(crate) type Change<T> = Rc<dyn Fn(&T, &crate::editing::TextEditor)>;
use crate::tab_stops::string_list;

/// The ligatures in the order of their menu.
pub const LIGATURES: [Ligatures; 3] = [Ligatures::Default, Ligatures::None, Ligatures::All];

/// The baselines in the order of their menu (FMT-06).
const BASELINES: [Baseline; 3] = [Baseline::Normal, Baseline::Superscript, Baseline::Subscript];

/// The capitalizations in the order of their menu (FMT-07).
const CAPITALIZATIONS: [Capitalization; 5] = [
    Capitalization::None,
    Capitalization::AllCaps,
    Capitalization::SmallCaps,
    Capitalization::Title,
    Capitalization::Start,
];

/// The emphasis marks in the order of their menu (W071).
const EMPHASES: [Emphasis; 9] = [
    Emphasis::NONE,
    Emphasis {
        mark: EmphasisMark::Dot,
        below: false,
    },
    Emphasis {
        mark: EmphasisMark::Accent,
        below: false,
    },
    Emphasis {
        mark: EmphasisMark::Circle,
        below: false,
    },
    Emphasis {
        mark: EmphasisMark::Disc,
        below: false,
    },
    Emphasis {
        mark: EmphasisMark::Dot,
        below: true,
    },
    // Word and ODF also put the other marks below: a document that has
    // them shows them in the menu (W071).
    Emphasis {
        mark: EmphasisMark::Accent,
        below: true,
    },
    Emphasis {
        mark: EmphasisMark::Circle,
        below: true,
    },
    Emphasis {
        mark: EmphasisMark::Disc,
        below: true,
    },
];

/// The name of an emphasis mark in its menu.
fn emphasis_name(emphasis: Emphasis) -> String {
    match (emphasis.mark, emphasis.below) {
        (EmphasisMark::None, _) => tr("None"),
        (EmphasisMark::Dot, true) => tr("Dot Below"),
        (EmphasisMark::Dot, false) => tr("Dot"),
        (EmphasisMark::Accent, false) => tr("Sesame"),
        (EmphasisMark::Accent, true) => tr("Sesame Below"),
        (EmphasisMark::Circle, false) => tr("Circle"),
        (EmphasisMark::Circle, true) => tr("Circle Below"),
        (EmphasisMark::Disc, false) => tr("Filled Circle"),
        (EmphasisMark::Disc, true) => tr("Filled Circle Below"),
    }
}

/// The name of a baseline in its menu.
fn baseline_name(baseline: Baseline) -> String {
    match baseline {
        Baseline::Normal => tr("Default"),
        Baseline::Superscript => tr("Superscript"),
        Baseline::Subscript => tr("Subscript"),
    }
}

/// The name of a capitalization in its menu.
fn capitalization_name(capitalization: Capitalization) -> String {
    match capitalization {
        Capitalization::None => tr("None"),
        Capitalization::AllCaps => tr("All Caps"),
        Capitalization::SmallCaps => tr("Small Caps"),
        Capitalization::Title => tr("Title Case"),
        Capitalization::Start => tr("Start Case"),
    }
}

/// The name of a language in the menu of languages: its name for the
/// usual ones, and its tag for the others (TXT-10).
pub fn language_name(tag: &str) -> String {
    match tag {
        "und" => tr("No Language"),
        "en-US" => tr("English (US)"),
        "en-GB" => tr("English (UK)"),
        "en" => tr("English"),
        "pt-BR" => tr("Portuguese (Brazil)"),
        "pt-PT" => tr("Portuguese (Portugal)"),
        "pt" => tr("Portuguese"),
        "es" | "es-ES" => tr("Spanish"),
        "fr" | "fr-FR" => tr("French"),
        "de" | "de-DE" => tr("German"),
        "it" | "it-IT" => tr("Italian"),
        _ => tag.to_owned(),
    }
}

/// The languages of the menu: none, then those the system has
/// dictionaries for, then `extra` when it is another.
fn language_tags(extra: Option<&str>) -> Vec<String> {
    let mut tags = desk_lang::installed(desk_lang::Kind::Spelling);
    tags.extend(desk_lang::installed(desk_lang::Kind::Hyphenation));
    tags.sort();
    tags.dedup();
    if let Some(extra) = extra
        && extra != "und"
        && !tags.iter().any(|t| t == extra)
    {
        tags.push(extra.to_owned());
    }
    tags.insert(0, "und".to_owned());
    tags
}

/// The styles of the lines of paragraphs in the order of their menu.
pub(crate) const STYLES: [BorderStyle; 3] =
    [BorderStyle::Solid, BorderStyle::Dotted, BorderStyle::Dashed];

/// Sets the pattern of a line `width` wide in a small picture of it. A
/// brush draws a solid line there.
pub(crate) fn set_pattern(cr: &gtk::cairo::Context, style: BorderStyle, width: f64) {
    cr.set_dash(&style.dashes(width), 0.0);
    cr.set_line_cap(if style.is_round() {
        gtk::cairo::LineCap::Round
    } else {
        gtk::cairo::LineCap::Butt
    });
}

/// The name of a choice of ligatures.
pub fn ligatures_name(ligatures: Ligatures) -> String {
    match ligatures {
        Ligatures::Default => tr("Use Default"),
        Ligatures::None => tr("Use None"),
        Ligatures::All => tr("Use All"),
    }
}

pub(crate) fn style_name(style: BorderStyle) -> String {
    match style {
        BorderStyle::Solid => tr("Solid"),
        BorderStyle::Dotted => tr("Square Dots"),
        BorderStyle::Dashed => tr("Dashes"),
        BorderStyle::LongDashed => tr("Long Dashes"),
        BorderStyle::RoundDots => tr("Round Dots"),
        BorderStyle::Artistic(Brush::Chalk) => tr("Chalk"),
        BorderStyle::Artistic(Brush::ThickBrush) => tr("Thick Brush"),
        BorderStyle::Artistic(Brush::ChiselPen) => tr("Chisel Pen"),
        BorderStyle::Artistic(Brush::DryBrush) => tr("Dry Brush"),
        BorderStyle::Artistic(Brush::UnevenInk) => tr("Uneven Ink"),
    }
}

/// A row with a switch that turns a color on and the color.
pub struct ColorRow {
    /// The row.
    pub row: rows::ActionRow,
    /// Whether there is a color.
    pub switch: gtk::Switch,
    /// The color.
    pub button: gtk::ColorDialogButton,
    /// The color it starts with, also after different ones.
    default: Rgba,
}

impl ColorRow {
    /// A row titled `title`, whose color is `default` when turned on.
    pub fn new(title: &str, default: Rgba) -> Self {
        let switch = gtk::Switch::builder().valign(gtk::Align::Center).build();
        labelled(&switch, title);
        let button = gtk::ColorDialogButton::builder()
            .dialog(&gtk::ColorDialog::builder().title(title).build())
            .rgba(&to_gdk(default))
            .valign(gtk::Align::Center)
            .build();
        labelled(&button, &format!("{title}: {}", tr("Color")));
        let row = rows::ActionRow::builder().title(title).build();
        // A color chosen in the Colors popover, or picked from the screen,
        // turns the color on (INT-16, step 2 of M+).
        let on = switch.downgrade();
        button.connect_rgba_notify(move |_| {
            if let Some(on) = on.upgrade() {
                on.set_active(true);
            }
        });
        let colors = crate::color_popover::button(&button, &format!("{title}: {}", tr("Color")));
        // The switch turns the color off; the button shows it off too.
        switch
            .bind_property("active", &colors, "sensitive")
            .sync_create()
            .build();
        // None turns the color off, as the switch does (B-026); a row
        // whose color is always on hides its switch, and None with it.
        if let Some(none) = crate::color_popover::add_none(&colors, {
            let switch = switch.downgrade();
            move || {
                if let Some(switch) = switch.upgrade() {
                    switch.set_active(false);
                }
            }
        }) {
            switch
                .bind_property("visible", &none, "visible")
                .sync_create()
                .build();
        }
        row.add_suffix(&colors);
        row.add_suffix(&switch);
        row.set_activatable_widget(Some(&switch));
        Self {
            row,
            switch,
            button,
            default,
        }
    }

    /// The color, if turned on.
    pub fn value(&self) -> Option<Rgba> {
        let color = self.button.rgba();
        self.switch.is_active().then(|| {
            if color == DIFFERENT {
                self.default
            } else {
                from_gdk(&color)
            }
        })
    }

    /// Says that the selected text does not share the color, after
    /// [`Self::show`] with that of its start: any color chosen is another.
    pub fn set_different(&self, differs: bool) {
        say_different(&self.row, differs);
        if differs {
            self.button.set_rgba(&DIFFERENT);
        }
    }

    /// Shows a color, or none.
    pub fn show(&self, color: Option<Rgba>) {
        self.switch.set_active(color.is_some());
        self.button.set_sensitive(color.is_some());
        if let Some(color) = color {
            let color = to_gdk(color);
            if self.button.rgba() != color {
                self.button.set_rgba(&color);
            }
        }
    }

    /// Calls `f` when the color is turned on or off or changes.
    pub fn connect_changed(&self, f: impl Fn() + Clone + 'static) {
        let changed = f.clone();
        self.switch.connect_active_notify(move |_| changed());
        self.button.connect_rgba_notify(move |_| f());
    }
}

/// The groups of effects in the Inspector.
pub struct Effects {
    character: rows::Group,
    tracking: rows::SpinRow,
    baseline: rows::ComboRow,
    baseline_shift: rows::SpinRow,
    capitalization: rows::ComboRow,
    ligatures: rows::ComboRow,
    outline: rows::SwitchRow,
    /// The line of the outline, shown while it is on (PS-1398).
    outline_style: rows::ComboRow,
    outline_color: gtk::ColorDialogButton,
    outline_color_row: rows::ActionRow,
    outline_width: rows::SpinRow,
    /// The marks of Chinese, Japanese and Korean (W071).
    emphasis: rows::ComboRow,
    language: rows::ComboRow,
    /// The tags of the menu of languages, in its order.
    languages: RefCell<Vec<String>>,
    text_background: ColorRow,
    shadow_group: rows::Group,
    shadow: ColorRow,
    shadow_angle: rows::SpinRow,
    shadow_offset: rows::SpinRow,
    shadow_blur: rows::SpinRow,
    shadow_opacity: rows::SpinRow,
    /// The outline shown, which a change of one of its rows changes.
    outlined: Cell<Option<TextOutline>>,
    shown: RefCell<Option<CharFormat>>,
    updating: Cell<bool>,
}

impl Effects {
    /// The effects for the editor of a window.
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let tracking = rows::SpinRow::with_range(-50.0, 500.0, 1.0);
        tracking.set_title(&tr("Character Spacing"));
        tracking.set_unit(rows::Unit::Percent, &tr("Percent"));
        let ligatures = rows::ComboRow::builder()
            .title(tr("Ligatures"))
            .model(&string_list(LIGATURES.map(ligatures_name)))
            .build();
        let baseline = rows::ComboRow::builder()
            .title(tr("Baseline"))
            .model(&string_list(BASELINES.map(baseline_name)))
            .build();
        let baseline_shift = rows::SpinRow::with_range(-1000.0, 1000.0, 0.5);
        baseline_shift.set_title(&tr("Baseline Shift"));
        baseline_shift.set_unit(rows::Unit::Points, &tr("Points"));
        baseline_shift.set_digits(1);
        let capitalization = rows::ComboRow::builder()
            .title(tr("Capitalization"))
            .model(&string_list(CAPITALIZATIONS.map(capitalization_name)))
            .build();
        let outline = rows::SwitchRow::builder().title(tr("Outline")).build();
        let outline_style = rows::ComboRow::builder()
            .title(tr("Outline Style"))
            .model(&string_list(STYLES.map(style_name)))
            .build();
        crate::ready::draw_patterns(&outline_style, |i| STYLES.get(i as usize).copied());
        let (outline_color_row, outline_color, _) =
            crate::fill_rows::color_row(&tr("Outline Color"));
        let outline_width = rows::SpinRow::with_range(0.1, 100.0, 0.5);
        outline_width.set_title(&tr("Outline Width"));
        outline_width.set_unit(rows::Unit::Points, &tr("Points"));
        outline_width.set_digits(1);
        let text_background = ColorRow::new(&tr("Character Background"), Rgba::rgb(255, 255, 0));
        // Character spacing, the baseline, capitalization, ligatures and
        // the background go in the Advanced Options of the Font group
        // ([`Effects::advanced_rows`], B-019); the rest stays here.
        let character = rows::Group::builder().title(tr("Characters")).build();
        character.add(&outline);
        character.add(&outline_style);
        character.add(&outline_color_row);
        character.add(&outline_width);
        // The language of the text, which chooses its dictionaries, as in
        // the Text inspector of Pages (TXT-10).
        let languages = language_tags(None);
        let language = rows::ComboRow::builder()
            .title(tr("Language"))
            .model(&string_list(languages.iter().map(|t| language_name(t))))
            .build();
        character.add(&language);
        let emphasis = rows::ComboRow::builder()
            .title(tr("Emphasis Marks"))
            .model(&string_list(EMPHASES.map(emphasis_name)))
            .build();
        character.add(&emphasis);

        let shadow = ColorRow::new(&tr("Text Shadow"), Rgba::BLACK);
        let spin = |title: String, max: f64, unit: rows::Unit, hint: String| {
            let row = rows::SpinRow::with_range(0.0, max, 1.0);
            row.set_title(&title);
            row.set_unit(unit, &hint);
            row
        };
        let shadow_angle = spin(
            tr("Shadow Angle"),
            359.0,
            rows::Unit::Degrees,
            tr("Degrees, counterclockwise"),
        );
        let shadow_offset = spin(tr("Shadow Offset"), 100.0, rows::Unit::Points, tr("Points"));
        let shadow_blur = spin(tr("Shadow Blur"), 100.0, rows::Unit::Points, tr("Points"));
        let shadow_opacity = spin(
            tr("Shadow Opacity"),
            100.0,
            rows::Unit::Percent,
            tr("Percent"),
        );
        let shadow_group = rows::Group::builder().title(tr("Text Shadow")).build();
        shadow_group.add(&shadow.row);
        for row in [&shadow_angle, &shadow_offset, &shadow_blur, &shadow_opacity] {
            shadow_group.add(row);
        }

        let this = Rc::new(Self {
            character,
            tracking,
            baseline,
            baseline_shift,
            capitalization,
            ligatures,
            outline,
            outline_style,
            outline_color,
            outline_color_row,
            outline_width,
            emphasis,
            language,
            languages: RefCell::new(languages),
            text_background,
            shadow_group,
            shadow,
            shadow_angle,
            shadow_offset,
            shadow_blur,
            shadow_opacity,
            outlined: Cell::new(None),
            shown: RefCell::new(None),
            updating: Cell::new(false),
        });
        this.show_outline_rows(false);
        this.connect(editor);
        this
    }

    fn connect(self: &Rc<Self>, editor: EditorOf) {
        // Runs `f` with the editor, unless the rows are being shown.
        let with = |this: &Rc<Self>, f: Change<Self>| {
            let weak = Rc::downgrade(this);
            let editor = editor.clone();
            move || {
                let Some(this) = weak.upgrade() else { return };
                if this.updating.get() {
                    return;
                }
                if let Some(editor) = editor() {
                    f(&this, &editor);
                }
            }
        };
        let changed = with(
            self,
            Rc::new(|this, editor| {
                editor.set_character_attrs(
                    "Character Spacing",
                    &CharAttrs {
                        tracking: Some((this.tracking.value() * 10.0).round() as i32),
                        ..CharAttrs::default()
                    },
                );
            }),
        );
        self.tracking.connect_value_notify(move |_| changed());
        let changed = with(
            self,
            Rc::new(|this, editor| {
                let baseline = BASELINES[(this.baseline.selected() as usize).min(2)];
                editor.set_character_attrs(
                    "Baseline",
                    &CharAttrs {
                        baseline: Some(baseline),
                        ..CharAttrs::default()
                    },
                );
            }),
        );
        self.baseline.connect_selected_notify(move |_| changed());
        let changed = with(
            self,
            Rc::new(|this, editor| {
                let emphasis =
                    EMPHASES[(this.emphasis.selected() as usize).min(EMPHASES.len() - 1)];
                editor.set_character_attrs(
                    "Emphasis Marks",
                    &CharAttrs {
                        emphasis: Some(emphasis),
                        ..CharAttrs::default()
                    },
                );
            }),
        );
        self.emphasis.connect_selected_notify(move |_| changed());
        let changed = with(
            self,
            Rc::new(|this, editor| {
                editor.set_character_attrs(
                    "Baseline Shift",
                    &CharAttrs {
                        baseline_shift: Some(Length::from_pt(this.baseline_shift.value())),
                        ..CharAttrs::default()
                    },
                );
            }),
        );
        self.baseline_shift.connect_value_notify(move |_| changed());
        let changed = with(
            self,
            Rc::new(|this, editor| {
                let capitalization = CAPITALIZATIONS
                    [(this.capitalization.selected() as usize).min(CAPITALIZATIONS.len() - 1)];
                editor.set_character_attrs(
                    "Capitalization",
                    &CharAttrs {
                        capitalization: Some(capitalization),
                        ..CharAttrs::default()
                    },
                );
            }),
        );
        self.capitalization
            .connect_selected_notify(move |_| changed());
        let changed = with(
            self,
            Rc::new(|this, editor| {
                let Some(tag) = this
                    .languages
                    .borrow()
                    .get(this.language.selected() as usize)
                    .cloned()
                else {
                    return;
                };
                editor.set_character_attrs(
                    "Language",
                    &CharAttrs {
                        language: Some(Language::new(&tag)),
                        ..CharAttrs::default()
                    },
                );
            }),
        );
        self.language.connect_selected_notify(move |_| changed());
        // Each row of a shadow and of an outline changes its own part, and
        // leaves the others of each text as they are.
        let shadowed = |change: fn(Option<Shadow>, Shadow) -> Option<Shadow>| {
            with(
                self,
                Rc::new(move |this, editor| {
                    let color = this.shadow.value();
                    this.show_shadow_rows(color.is_some());
                    let rows = Shadow {
                        angle: this.shadow_angle.value().round() as i32,
                        offset: Length::from_pt(this.shadow_offset.value()),
                        blur: Length::from_pt(this.shadow_blur.value()),
                        opacity: this.shadow_opacity.value().round() as u8,
                        color: color.unwrap_or(Rgba::BLACK),
                    };
                    editor.change_characters("Text Shadow", |c| {
                        let shadow = color.and_then(|_| change(c.shadow, rows));
                        (shadow != c.shadow).then(|| CharAttrs {
                            shadow: Some(shadow),
                            ..CharAttrs::default()
                        })
                    });
                }),
            )
        };
        self.shadow.connect_changed(shadowed(|own, rows| {
            Some(Shadow {
                color: rows.color,
                ..own.unwrap_or(rows)
            })
        }));
        let changed = shadowed(|own, Shadow { angle, .. }| own.map(|s| Shadow { angle, ..s }));
        self.shadow_angle.connect_value_notify(move |_| changed());
        let changed = shadowed(|own, Shadow { offset, .. }| own.map(|s| Shadow { offset, ..s }));
        self.shadow_offset.connect_value_notify(move |_| changed());
        let changed = shadowed(|own, Shadow { blur, .. }| own.map(|s| Shadow { blur, ..s }));
        self.shadow_blur.connect_value_notify(move |_| changed());
        let changed = shadowed(|own, Shadow { opacity, .. }| own.map(|s| Shadow { opacity, ..s }));
        self.shadow_opacity.connect_value_notify(move |_| changed());
        let changed = with(
            self,
            Rc::new(|this, editor| {
                let ligatures = LIGATURES[(this.ligatures.selected() as usize).min(2)];
                editor.set_character_attrs(
                    "Ligatures",
                    &CharAttrs {
                        ligatures: Some(ligatures),
                        ..CharAttrs::default()
                    },
                );
            }),
        );
        self.ligatures.connect_selected_notify(move |_| changed());
        let changed = with(
            self,
            Rc::new(|this, editor| {
                let on = this.outline.is_active();
                let shown = this.outlined.get().unwrap_or_default();
                editor.change_characters("Outline", |c| {
                    (c.outline.is_some() != on).then(|| CharAttrs {
                        outline: Some(on.then_some(shown)),
                        ..CharAttrs::default()
                    })
                });
            }),
        );
        self.outline.connect_active_notify(move |_| changed());
        let outlined = |change: fn(&Self, &mut TextOutline)| {
            with(
                self,
                Rc::new(move |this, editor| {
                    editor.change_characters("Outline", |c| {
                        let mut outline = c.outline?;
                        change(this, &mut outline);
                        Some(CharAttrs {
                            outline: Some(Some(outline)),
                            ..CharAttrs::default()
                        })
                    });
                }),
            )
        };
        let changed = outlined(|this, outline| {
            outline.style = STYLES[(this.outline_style.selected() as usize).min(STYLES.len() - 1)];
        });
        self.outline_style
            .connect_selected_notify(move |_| changed());
        let changed = outlined(|this, outline| {
            outline.color = LineColor::Custom(from_gdk(&this.outline_color.rgba()));
        });
        self.outline_color.connect_rgba_notify(move |_| changed());
        let changed = outlined(|this, outline| {
            outline.width = Some(Length::from_pt(this.outline_width.value()));
        });
        self.outline_width.connect_value_notify(move |_| changed());
        self.text_background.connect_changed(with(
            self,
            Rc::new(|this, editor| {
                this.text_background
                    .button
                    .set_sensitive(this.text_background.switch.is_active());
                editor.set_character_attrs(
                    "Character Background",
                    &CharAttrs {
                        background: Some(this.text_background.value()),
                        ..CharAttrs::default()
                    },
                );
            }),
        ));
    }

    /// The groups, to add to the Inspector.
    pub fn groups(&self) -> [&rows::Group; 2] {
        [&self.character, &self.shadow_group]
    }

    /// The rows of the Advanced Options of the Font group, as the scene of
    /// window M+ draws them: character spacing, the baseline and its
    /// shift, capitalization, ligatures and the background of the
    /// characters (FMT-06, FMT-07, FMT-09, FMT-10, FMT-20, B-019).
    pub fn advanced_rows(&self) -> [&dyn rows::Row; 6] {
        [
            &self.tracking,
            &self.baseline,
            &self.baseline_shift,
            &self.capitalization,
            &self.ligatures,
            &self.text_background.row,
        ]
    }

    /// All the rows, taken out of their groups: the Advanced Options of the
    /// text of cells, whose tab has no other group for them (D-205).
    pub fn take_rows(&self) -> Vec<&dyn rows::Row> {
        self.character.remove(&self.outline);
        self.character.remove(&self.outline_style);
        self.character.remove(&self.outline_color_row);
        self.character.remove(&self.outline_width);
        self.character.remove(&self.language);
        self.character.remove(&self.emphasis);
        self.shadow_group.remove(&self.shadow.row);
        let shadow = [
            &self.shadow_angle,
            &self.shadow_offset,
            &self.shadow_blur,
            &self.shadow_opacity,
        ];
        let mut rows = self.advanced_rows().to_vec();
        rows.extend::<[&dyn rows::Row; 7]>([
            &self.outline,
            &self.outline_style,
            &self.outline_color_row,
            &self.outline_width,
            &self.language,
            &self.emphasis,
            &self.shadow.row,
        ]);
        for row in shadow {
            self.shadow_group.remove(row);
            rows.push(row);
        }
        rows
    }

    /// The details of the shadow only matter when there is one.
    fn show_shadow_rows(&self, on: bool) {
        self.shadow.button.set_sensitive(on);
        for row in [
            &self.shadow_angle,
            &self.shadow_offset,
            &self.shadow_blur,
            &self.shadow_opacity,
        ] {
            row.set_sensitive(on);
        }
    }

    /// Shows the rows of the line of the outline, while it is on.
    fn show_outline_rows(&self, on: bool) {
        for row in [
            &self.outline_style as &dyn rows::Row,
            &self.outline_color_row,
            &self.outline_width,
        ] {
            row.show(on);
        }
    }

    /// Shows the formatting at the selection.
    pub fn show(&self, format: &Format) {
        let character = &format.character;
        self.updating.set(true);
        if self.shown.borrow().as_ref() != Some(character) {
            self.show_character(character);
            *self.shown.borrow_mut() = Some(character.clone());
        }
        self.show_different(format);
        self.updating.set(false);
    }

    fn show_character(&self, character: &CharFormat) {
        let tracking = f64::from(character.tracking) / 10.0;
        if (self.tracking.value() - tracking).abs() > 0.01 {
            self.tracking.set_value(tracking);
        }
        let index = |i: Option<usize>| i.unwrap_or(0) as u32;
        self.baseline.set_selected(index(
            BASELINES.iter().position(|b| *b == character.baseline),
        ));
        let shift = character.baseline_shift.to_pt();
        if (self.baseline_shift.value() - shift).abs() > 0.01 {
            self.baseline_shift.set_value(shift);
        }
        self.capitalization.set_selected(index(
            CAPITALIZATIONS
                .iter()
                .position(|c| *c == character.capitalization),
        ));
        self.ligatures.set_selected(index(
            LIGATURES.iter().position(|l| *l == character.ligatures),
        ));
        self.outlined.set(character.outline);
        self.outline.set_active(character.outline.is_some());
        let outline = character.outline.unwrap_or_default();
        self.outline_style
            .set_selected(index(STYLES.iter().position(|s| *s == outline.style)));
        self.outline_width
            .set_value(outline.width_of(character.font_size.to_pt()));
        self.show_outline_rows(character.outline.is_some());
        self.emphasis.set_selected(index(
            EMPHASES.iter().position(|e| *e == character.emphasis),
        ));
        let tag = character.language.tag();
        if !self.languages.borrow().iter().any(|t| t == tag) {
            let tags = language_tags(Some(tag));
            let names: Vec<_> = tags.iter().map(|t| language_name(t)).collect();
            self.language.set_names(&names);
            *self.languages.borrow_mut() = tags;
        }
        self.language
            .set_selected(index(self.languages.borrow().iter().position(|t| t == tag)));
        let shadow = character.shadow.unwrap_or_default();
        self.shadow_angle.set_value(f64::from(shadow.angle));
        self.shadow_offset.set_value(shadow.offset.to_pt());
        self.shadow_blur.set_value(shadow.blur.to_pt());
        self.shadow_opacity.set_value(f64::from(shadow.opacity));
        self.show_shadow_rows(character.shadow.is_some());
    }

    /// Says in each row whether the selected text does not share its value.
    fn show_different(&self, format: &Format) {
        self.tracking
            .set_different(format.characters_differ(|c| c.tracking));
        self.baseline
            .set_different(format.characters_differ(|c| c.baseline));
        self.baseline_shift
            .set_different(format.characters_differ(|c| c.baseline_shift));
        self.capitalization
            .set_different(format.characters_differ(|c| c.capitalization));
        self.ligatures
            .set_different(format.characters_differ(|c| c.ligatures));
        self.emphasis
            .set_different(format.characters_differ(|c| c.emphasis));
        self.language
            .set_different(format.characters_differ(|c| c.language.clone()));
        let character = &format.character;
        self.text_background.show(character.background);
        self.text_background
            .set_different(format.characters_differ(|c| c.background));
        self.outline
            .set_different(format.characters_differ(|c| c.outline.is_some()));
        // The rest is of the outlines and of the shadows there are.
        let texts = || format.texts.iter().filter_map(|t| t.character.as_ref());
        let outlines = || texts().filter_map(|c| c.outline);
        self.outline_style
            .set_different(differ(outlines().map(|o| o.style)));
        self.outline_width
            .set_different(differ(outlines().map(|o| o.width)));
        let color = |c: &CharFormat| match c.outline.map(|o| o.color) {
            Some(LineColor::Custom(color)) => color,
            _ => c.color,
        };
        let differs = differ(texts().filter(|c| c.outline.is_some()).map(color));
        say_different(&self.outline_color_row, differs);
        self.outline_color.set_rgba(&if differs {
            DIFFERENT
        } else {
            to_gdk(color(character))
        });
        self.shadow.show(character.shadow.map(|s| s.color));
        self.shadow
            .set_different(format.characters_differ(|c| c.shadow.map(|s| s.color)));
        let shadows = || texts().filter_map(|c| c.shadow);
        self.shadow_angle
            .set_different(differ(shadows().map(|s| s.angle)));
        self.shadow_offset
            .set_different(differ(shadows().map(|s| s.offset)));
        self.shadow_blur
            .set_different(differ(shadows().map(|s| s.blur)));
        self.shadow_opacity
            .set_different(differ(shadows().map(|s| s.opacity)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::editing::TextEditor;
    use crate::editing::surfaces_test::{pick, with_words};

    /// The rows over an editor.
    fn rows_of(editor: &TextEditor) -> Rc<Effects> {
        let held = editor.clone();
        let effects = Effects::new(Rc::new(move || Some(held.clone())));
        show(&effects, editor);
        effects
    }

    fn show(effects: &Effects, editor: &TextEditor) {
        effects.show(&editor.format());
    }

    /// B-125-text-panes AC-7 (S067, T133): the switch turns the line on,
    /// and its rows change it.
    #[test]
    fn fmt_04_the_rows_of_the_outline_change_its_line() {
        crate::with_gtk(|| {
            with_words("Words", |editor, surface, _| {
                let effects = rows_of(editor);
                let outline = || {
                    show(&effects, editor);
                    editor.format().character.outline
                };
                let visible = || {
                    (
                        effects.outline_style.is_visible(),
                        effects.outline_color_row.is_visible(),
                        effects.outline_width.is_visible(),
                    )
                };
                assert_eq!(outline(), None, "on a {surface}");
                assert_eq!(visible(), (false, false, false));
                effects.outline.set_active(true);
                let mut line = TextOutline::default();
                assert_eq!(outline(), Some(line), "on a {surface}");
                assert_eq!(visible(), (true, true, true));
                effects.outline_width.set_value(2.5);
                line.width = Some(Length::from_pt(2.5));
                assert_eq!(outline(), Some(line));
                let red = Rgba::rgb(200, 0, 0);
                effects.outline_color.set_rgba(&to_gdk(red));
                line.color = LineColor::Custom(red);
                assert_eq!(outline(), Some(line));
                effects.outline_style.set_selected(1);
                line.style = STYLES[1];
                assert_eq!(outline(), Some(line));
                effects.outline.set_active(false);
                assert_eq!(outline(), None);
            });
        });
    }

    /// B-125-text-panes AC-25 and AC-26 (T133, S067): the rows say what the
    /// selected text does not share, and each changes its own part of the
    /// shadow and of the outline of each text.
    #[test]
    fn w125_the_rows_change_a_part_of_each_text() {
        crate::with_gtk(|| {
            with_words("One two six", |editor, surface, _| {
                let effects = rows_of(editor);
                let (red, blue) = (Rgba::rgb(200, 0, 0), Rgba::rgb(0, 0, 200));
                let shadow = |angle, color| {
                    Some(Shadow {
                        angle,
                        color,
                        ..Shadow::default()
                    })
                };
                let outline = |style, points| {
                    Some(TextOutline {
                        style,
                        width: Some(Length::from_points(points)),
                        ..TextOutline::default()
                    })
                };
                let set = [
                    (shadow(315, red), outline(STYLES[0], 1)),
                    (None, None),
                    (shadow(90, blue), outline(STYLES[2], 3)),
                ];
                for (at, (shadow, outline)) in [0, 4, 8].into_iter().zip(set) {
                    pick(editor, (0, at), (0, at + 3));
                    let attrs = CharAttrs {
                        shadow: Some(shadow),
                        outline: Some(outline),
                        ..CharAttrs::default()
                    };
                    editor.set_character_attrs("Look", &attrs);
                }
                editor.select_all();
                let looks = || {
                    show(&effects, editor);
                    let texts = editor.format().texts;
                    let texts = texts.iter().map(|t| t.character.clone().unwrap());
                    let mut looks: Vec<_> = texts.map(|c| (c.shadow, c.outline)).collect();
                    // The spaces have the look of the text with none.
                    looks.dedup();
                    looks
                };
                assert_eq!(looks(), set, "on a {surface}");
                assert!(!effects.outline.get_visible() && !effects.outline_width.get_visible());
                assert_eq!(effects.shadow.button.rgba(), DIFFERENT);
                assert!(effects.tracking.get_visible() && effects.shadow_blur.get_visible());

                effects.outline_width.type_different("2");
                effects.shadow_blur.set_value(9.0);
                let blur = Length::from_points(9);
                let soft = |shadow: Option<Shadow>| shadow.map(|s| Shadow { blur, ..s });
                let two = [
                    (soft(set[0].0), outline(STYLES[0], 2)),
                    (None, None),
                    (soft(set[2].0), outline(STYLES[2], 2)),
                ];
                assert_eq!(looks(), two, "on a {surface}");
                // The outline of the start for the text that has none.
                effects.outline.choose_different(1);
                let on = looks();
                assert_eq!(on[1], (None, two[0].1), "on a {surface}");
                assert_eq!(on[2], two[2]);
                editor.undo();
                assert_eq!(looks(), two, "one step to undo on a {surface}");
                // A shadow for all keeps the angle of those that have one.
                effects.shadow.button.set_rgba(&to_gdk(blue));
                let angles: Vec<_> = looks().iter().map(|l| l.0.unwrap().angle).collect();
                assert_eq!(angles, [315, 315, 90], "on a {surface}");
                assert_eq!(effects.shadow.button.rgba(), to_gdk(blue));
                effects.shadow.switch.set_active(false);
                assert!(looks().iter().all(|look| look.0.is_none()));
            });
        });
    }

    /// Start Case set Title Case, which is before it in the menu.
    #[test]
    fn fmt_07_each_capitalization_of_the_menu_is_the_one_set() {
        crate::with_gtk(|| {
            with_words("words", |editor, surface, _| {
                let effects = rows_of(editor);
                for (index, capitalization) in CAPITALIZATIONS.into_iter().enumerate().rev() {
                    effects.capitalization.set_selected(index as u32);
                    let set = editor.format().character.capitalization;
                    assert_eq!(set, capitalization, "on a {surface}");
                }
            });
        });
    }

    #[test]
    fn every_choice_has_a_name() {
        let names: Vec<String> = LIGATURES.map(ligatures_name).into();
        assert_eq!(names.len(), 3);
        assert!(STYLES.map(style_name).iter().all(|n| !n.is_empty()));
    }

    #[test]
    fn txt_10_the_menu_of_languages_starts_with_none_and_keeps_the_text_language() {
        let tags = language_tags(Some("tlh"));
        assert_eq!(tags[0], "und");
        assert!(tags.iter().any(|t| t == "tlh"));
        assert_eq!(language_name("pt-BR"), "Portuguese (Brazil)");
        assert_eq!(language_name("tlh"), "tlh");
        assert_eq!(
            language_tags(Some("und"))
                .iter()
                .filter(|t| *t == "und")
                .count(),
            1
        );
    }

    /// B-261, the survey of Pages (PS-0209, PS-0387, PS-1397 and PS-1399):
    /// the character spacing, the ligatures, the marks and each part of the
    /// shadow.
    #[test]
    fn b261_each_row_of_the_letters_changes_its_part() {
        crate::with_gtk(|| {
            with_words("Words", |editor, surface, _| {
                let effects = rows_of(editor);
                let now = || {
                    show(&effects, editor);
                    editor.format().character
                };
                now();
                effects.tracking.set_value(12.0);
                assert_eq!(now().tracking, 120, "on a {surface}");
                for (index, ligatures) in LIGATURES.into_iter().enumerate() {
                    effects.ligatures.set_selected(index as u32);
                    assert_eq!(now().ligatures, ligatures, "on a {surface}");
                }
                for index in [1, 5, 0] {
                    effects.emphasis.set_selected(index);
                    assert_eq!(now().emphasis.is_some(), index > 0, "on a {surface}");
                    assert_eq!(effects.emphasis.selected(), index);
                }
                let blue = Rgba::rgb(0, 0, 200);
                effects.shadow.button.set_rgba(&to_gdk(blue));
                now();
                effects.shadow_angle.set_value(90.0);
                now();
                effects.shadow_offset.set_value(4.0);
                now();
                effects.shadow_blur.set_value(6.0);
                now();
                effects.shadow_opacity.set_value(40.0);
                let shadow = now().shadow.unwrap();
                assert_eq!((shadow.color, shadow.angle), (blue, 90));
                assert_eq!(shadow.offset, Length::from_points(4));
                assert_eq!(shadow.blur, Length::from_points(6));
                assert_eq!(shadow.opacity, 40, "on a {surface}");
            });
        });
    }
}
