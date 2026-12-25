// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Fonts popover (INT-15), on the Family row of the Format pane, with
//! what the Fonts panel that Pages opens with
//! Show Fonts: collections, families, typefaces and sizes, a bar of
//! effects (underline, strikethrough, text and paragraph colors and a
//! shadow with opacity, blur, offset and angle, FMT-03), and the
//! typography of the font (FMT-08, FMT-09).
//!
//! It stays open beside the document, and shows and changes the
//! formatting at the selection.

use crate::rows;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use desk_model::{
    CharAttrs, CharFormat, FontFeature, FontFeatures, FontWeight, Length, LineColor, LineStyle,
    ParaAttrs, ParaFormat, Rgba, Shadow,
};

/// The color of a line drawn with the text that a row shows: its own when
/// turned on, else that of the text.
fn line_color(row: &ColorRow) -> LineColor {
    match row.value() {
        Some(color) => LineColor::Custom(color),
        None => LineColor::Text,
    }
}

use crate::effects::{Change, ColorRow, LIGATURES, ligatures_name};
use crate::formatting::{EditorOf, from_gdk, labelled, to_gdk};
use crate::i18n::tr;
use crate::tab_stops::string_list;

/// The sizes in the list, as in the Fonts panel.
const SIZES: [u32; 16] = [
    9, 10, 11, 12, 13, 14, 18, 24, 36, 48, 64, 72, 96, 144, 288, 1638,
];

/// The sizes with a name in the standard of China, which Pages lists with
/// the others when the region of the system is China mainland (PXV-46).
const CHINESE_SIZES: [(&str, f64); 16] = [
    ("初号", 42.0),
    ("小初", 36.0),
    ("一号", 26.0),
    ("小一", 24.0),
    ("二号", 22.0),
    ("小二", 18.0),
    ("三号", 16.0),
    ("小三", 15.0),
    ("四号", 14.0),
    ("小四", 12.0),
    ("五号", 10.5),
    ("小五", 9.0),
    ("六号", 7.5),
    ("小六", 6.5),
    ("七号", 5.5),
    ("八号", 5.0),
];

/// The names and the sizes of the list in a region of the system.
fn sizes_in(region: &str) -> Vec<(String, f64)> {
    let named = CHINESE_SIZES.iter().filter(|_| region == "CN");
    let named = named.map(|&(name, size)| (format!("{name} ({size})"), size));
    let plain = SIZES.map(|size| (size.to_string(), f64::from(size)));
    named.chain(plain).collect()
}

/// The largest font size, as Pages takes it.
const MAX_SIZE: f64 = 1638.0;

/// The styles of lines in the menus of underline and strikethrough.
const LINES: [LineStyle; 3] = [LineStyle::None, LineStyle::Single, LineStyle::Double];

/// A face of a family: its weight and whether it is italic (INT-15).
pub(crate) type Face = (FontWeight, bool);

/// The faces offered for a family that is not installed.
const FACES: [Face; 4] = [
    (FontWeight::NORMAL, false),
    (FontWeight::NORMAL, true),
    (FontWeight::BOLD, false),
    (FontWeight::BOLD, true),
];

/// The faces of an installed family, lightest first, or the four basic
/// faces when the family is not installed.
pub(crate) fn family_faces(context: &gtk::pango::Context, family: &str) -> Vec<Face> {
    let mut faces: Vec<Face> = context
        .list_families()
        .iter()
        .filter(|f| f.name().eq_ignore_ascii_case(family))
        .flat_map(|f| f.list_faces())
        .map(|face| {
            let description = face.describe();
            let weight = FontWeight::new(weight_value(description.weight()));
            let italic = description.style() != gtk::pango::Style::Normal;
            (weight, italic)
        })
        .collect();
    faces.sort();
    faces.dedup();
    if faces.is_empty() {
        let mut basic = FACES.to_vec();
        basic.sort();
        return basic;
    }
    faces
}

/// The number of a Pango weight, from 100 to 900.
fn weight_value(weight: gtk::pango::Weight) -> u16 {
    use gtk::pango::Weight;
    match weight {
        Weight::Thin => 100,
        Weight::Ultralight => 200,
        Weight::Light | Weight::Semilight => 300,
        Weight::Book | Weight::Normal => 400,
        Weight::Medium => 500,
        Weight::Semibold => 600,
        Weight::Bold => 700,
        Weight::Ultrabold => 800,
        Weight::Heavy | Weight::Ultraheavy => 900,
        _ => 400,
    }
}

/// The face of a family nearest to a weight and slant.
pub(crate) fn nearest_face(faces: &[Face], wanted: Face) -> usize {
    faces
        .iter()
        .enumerate()
        .min_by_key(|(_, (weight, italic))| {
            (
                *italic != wanted.1,
                weight.value().abs_diff(wanted.0.value()),
            )
        })
        .map_or(0, |(i, _)| i)
}

/// The features of OpenType fonts that the Typography section offers,
/// with their names (FMT-08).
fn features() -> [(&'static str, String); 12] {
    [
        ("onum", tr("Old-Style Figures")),
        ("lnum", tr("Lining Figures")),
        ("pnum", tr("Proportional Figures")),
        ("tnum", tr("Tabular Figures")),
        ("frac", tr("Fractions")),
        ("zero", tr("Slashed Zero")),
        ("smcp", tr("Small Capitals from Lower Case")),
        ("c2sc", tr("Small Capitals from Capitals")),
        ("case", tr("Case-Sensitive Forms")),
        ("swsh", tr("Swashes")),
        ("salt", tr("Stylistic Alternates")),
        ("ss01", tr("Stylistic Set 1")),
    ]
}

/// The collections of fonts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Collection {
    All,
    /// The families that write the language of the system.
    Language,
    /// The families marked with the star, kept in the preferences.
    Favorites,
    FixedWidth,
    Recent,
}

const COLLECTIONS: [Collection; 5] = [
    Collection::All,
    Collection::Language,
    Collection::Favorites,
    Collection::Recent,
    Collection::FixedWidth,
];

fn collection_name(collection: Collection) -> String {
    match collection {
        Collection::All => tr("All Fonts"),
        Collection::Language => language_named(&system_code()).unwrap_or_default(),
        Collection::Favorites => tr("Favorites"),
        Collection::FixedWidth => tr("Fixed Width"),
        Collection::Recent => tr("Recently Used"),
    }
}

pub(crate) fn face_name((weight, italic): Face) -> String {
    match (weight.value(), italic) {
        (..=150, false) => tr("Thin"),
        (..=150, true) => tr("Thin Italic"),
        (151..=250, false) => tr("Extra Light"),
        (151..=250, true) => tr("Extra Light Italic"),
        (251..=350, false) => tr("Light"),
        (251..=350, true) => tr("Light Italic"),
        (351..=450, false) => tr("Regular"),
        (351..=450, true) => tr("Italic"),
        (451..=550, false) => tr("Medium"),
        (451..=550, true) => tr("Medium Italic"),
        (551..=650, false) => tr("Semibold"),
        (551..=650, true) => tr("Semibold Italic"),
        (651..=750, false) => tr("Bold"),
        (651..=750, true) => tr("Bold Italic"),
        (751..=850, false) => tr("Extra Bold"),
        (751..=850, true) => tr("Extra Bold Italic"),
        (_, false) => tr("Black"),
        (_, true) => tr("Black Italic"),
    }
}

fn line_name(line: LineStyle) -> String {
    match line {
        LineStyle::None => tr("None"),
        LineStyle::Single => tr("Single"),
        LineStyle::Double => tr("Double"),
    }
}

/// The code of the language of the system, without its region.
fn system_code() -> String {
    let language = crate::language_region::system_language();
    let tag = language.tag();
    tag.split('-').next().unwrap_or(tag).to_owned()
}

/// The name of the language called `code`, if Desk knows it.
fn language_named(code: &str) -> Option<String> {
    crate::language_region::names()
        .into_iter()
        .find(|(known, _)| known.split('-').next() == Some(code))
        .map(|(_, name)| name)
}

/// Whether the family writes the language called `code`, as its first face
/// says.
fn writes(context: &gtk::pango::Context, family: &gtk::pango::FontFamily, code: &str) -> bool {
    family
        .list_faces()
        .first()
        .and_then(|face| context.load_font(&face.describe()))
        .is_some_and(|font| {
            font.languages()
                .iter()
                .any(|l| l.to_str().split('-').next() == Some(code))
        })
}

/// The app of GNOME that shows and installs fonts, as Manage Fonts of the
/// panel of the Mac opens Font Book.
fn fonts_app() -> Option<gtk::gio::AppInfo> {
    gtk::gio::AppInfo::all()
        .into_iter()
        .find(|app| app.id().as_deref() == Some("org.gnome.font-viewer.desktop"))
}

thread_local! {
    /// The families chosen in this session, the latest first.
    static RECENT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// A list of names to choose one of.
fn name_list(title: &str) -> (gtk::ListBox, gtk::ScrolledWindow) {
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        // Tab goes to the next list, and the arrows to the next name.
        .tab_behavior(gtk::ListTabBehavior::Item)
        .css_classes(["navigation-sidebar"])
        .build();
    labelled(&list, title);
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&list)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .min_content_height(220)
        .build();
    (list, scrolled)
}

fn fill(list: &gtk::ListBox, names: &[String]) {
    list.remove_all();
    for name in names {
        let label = gtk::Label::builder().label(name).xalign(0.0).build();
        list.append(&label);
    }
}

/// The list of families, each name in its own font as mockup
/// writer/68-popover-fonts draws it. Only the rows in sight load theirs.
struct Families {
    names: gtk::StringList,
    selection: gtk::SingleSelection,
    view: gtk::ListView,
}

impl Families {
    fn new() -> Self {
        let names = gtk::StringList::new(&[]);
        let selection = gtk::SingleSelection::builder()
            .model(&names)
            .autoselect(false)
            .can_unselect(true)
            .build();
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            let label = gtk::Label::builder()
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build();
            if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
                item.set_child(Some(&label));
            }
        });
        factory.connect_bind(|_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            if let (Some(label), Some(name)) = (
                item.child().and_downcast::<gtk::Label>(),
                item.item().and_downcast::<gtk::StringObject>(),
            ) {
                let name = name.string();
                let attributes = gtk::pango::AttrList::new();
                attributes.insert(gtk::pango::AttrString::new_family(&name));
                label.set_attributes(Some(&attributes));
                // A font of symbols writes its name in symbols.
                label.set_tooltip_text(Some(&name));
                label.set_label(&name);
                item.set_accessible_label(&name);
            }
        });
        let view = gtk::ListView::builder()
            .model(&selection)
            .factory(&factory)
            .tab_behavior(gtk::ListTabBehavior::Item)
            .css_classes(["navigation-sidebar"])
            .build();
        labelled(&view, &tr("Family"));
        Self {
            names,
            selection,
            view,
        }
    }

    fn fill(&self, names: &[String]) {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        self.names.splice(0, self.names.n_items(), &names);
    }

    /// The family chosen.
    fn selected(&self) -> Option<String> {
        self.names
            .string(self.selection.selected())
            .map(|name| name.to_string())
    }

    /// Chooses a family of the list, or none when it is not there.
    fn select(&self, name: &str) {
        let at = (0..self.names.n_items()).find(|&i| {
            self.names
                .string(i)
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        });
        self.selection
            .set_selected(at.unwrap_or(gtk::INVALID_LIST_POSITION));
        if let Some(at) = at {
            self.view.scroll_to(at, gtk::ListScrollFlags::NONE, None);
        }
    }
}

/// The Fonts popover of a document window.
pub struct FontsWindow {
    window: gtk::Popover,
    collections: gtk::ListBox,
    families: Families,
    faces: gtk::ListBox,
    /// The faces that the list of faces shows, for the family shown.
    face_list: RefCell<(String, Vec<Face>)>,
    sizes: gtk::ListBox,
    /// The size of each row of the list.
    size_list: Vec<f64>,
    size: gtk::SpinButton,
    search: gtk::SearchEntry,
    /// Adds the family chosen to Favorites, or takes it out.
    favorite: gtk::ToggleButton,
    underline: gtk::DropDown,
    strikethrough: gtk::DropDown,
    color: gtk::ColorDialogButton,
    /// The colors of the underline and the strikethrough, when they are
    /// not those of the text (FMT-01, FMT-02).
    underline_color: ColorRow,
    strikethrough_color: ColorRow,
    background: ColorRow,
    shadow: rows::SwitchRow,
    opacity: rows::SpinRow,
    blur: rows::SpinRow,
    offset: rows::SpinRow,
    angle: rows::SpinRow,
    ligatures: rows::ComboRow,
    features: Vec<(&'static str, rows::SwitchRow)>,
    /// Every installed family and whether it has a fixed width.
    installed: Vec<(String, bool)>,
    /// The families that write the language of the system, once asked for.
    in_language: OnceCell<Vec<String>>,
    shown: RefCell<Option<(CharFormat, ParaFormat)>>,
    updating: Cell<bool>,
}

impl FontsWindow {
    /// The Fonts popover for an editor, with the fonts that a widget can
    /// use and the sizes of a region of the system. [`FontsSlot::present`]
    /// hangs it on one.
    fn new(parent: &impl IsA<gtk::Widget>, editor: EditorOf, region: &str) -> Rc<Self> {
        let mut installed: Vec<(String, bool)> = parent
            .upcast_ref::<gtk::Widget>()
            .pango_context()
            .list_families()
            .iter()
            .map(|f| (f.name().to_string(), f.is_monospace()))
            .collect();
        installed.sort_by_key(|(name, _)| name.to_lowercase());
        installed.dedup_by(|a, b| a.0 == b.0);

        let (collections, collections_view) = name_list(&tr("Collection"));
        fill(&collections, &COLLECTIONS.map(collection_name));
        // A system that names no language, as `LANG=C`, has no such
        // collection.
        let of_language = COLLECTIONS.iter().position(|c| *c == Collection::Language);
        if let Some(row) = of_language.and_then(|i| collections.row_at_index(i as i32)) {
            row.set_visible(language_named(&system_code()).is_some());
        }
        let families = Families::new();
        let families_view = gtk::ScrolledWindow::builder()
            .child(&families.view)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .width_request(200)
            .vexpand(true)
            .hexpand(true)
            .min_content_height(220)
            .build();
        let (faces, faces_view) = name_list(&tr("Typeface"));
        let mut basic = FACES.to_vec();
        basic.sort();
        fill(
            &faces,
            &basic.iter().copied().map(face_name).collect::<Vec<_>>(),
        );
        let (sizes, sizes_view) = name_list(&tr("Size"));
        let (size_names, size_list): (Vec<_>, _) = sizes_in(region).into_iter().unzip();
        fill(&sizes, &size_names);
        let size = gtk::SpinButton::with_range(1.0, MAX_SIZE, 1.0);
        size.set_digits(1);
        labelled(&size, &tr("Font Size"));
        let search = gtk::SearchEntry::builder()
            .placeholder_text(tr("Search Fonts"))
            .hexpand(true)
            .build();
        labelled(&search, &tr("Search Fonts"));
        crate::formatting::escape_closes(&search);
        let favorite = gtk::ToggleButton::builder()
            .icon_name("starred-symbolic")
            .tooltip_text(tr("Add to Favorites"))
            .build();
        labelled(&favorite, &tr("Favorite"));
        let family_top = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        family_top.append(&search);
        family_top.append(&favorite);

        let column = |title: &str, top: Option<&gtk::Widget>, view: &gtk::ScrolledWindow| {
            let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
            column.append(
                &gtk::Label::builder()
                    .label(title)
                    .xalign(0.0)
                    .css_classes(["heading"])
                    .build(),
            );
            if let Some(top) = top {
                column.append(top);
            }
            column.append(view);
            column
        };
        let lists = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let collection_column = column(&tr("Collection"), None, &collections_view);
        // Out of sight where the app is not to be found, as in the sandbox.
        if fonts_app().is_some() {
            let manage = gtk::Button::builder()
                .label(tr("Manage Fonts…"))
                .css_classes(["flat"])
                .build();
            manage.connect_clicked(|button| {
                let context = button.display().app_launch_context();
                if let Some(Err(error)) = fonts_app().map(|app| app.launch(&[], Some(&context))) {
                    gtk::glib::g_warning!("desk", "cannot start Fonts: {error}");
                }
            });
            collection_column.append(&manage);
        }
        lists.append(&collection_column);
        lists.append(&column(
            &tr("Family"),
            Some(family_top.upcast_ref()),
            &families_view,
        ));
        lists.append(&column(&tr("Typeface"), None, &faces_view));
        lists.append(&column(&tr("Size"), Some(size.upcast_ref()), &sizes_view));

        // The bar of effects, over the lists, as in the Fonts panel.
        let underline = gtk::DropDown::new(
            Some(string_list(LINES.map(line_name))),
            None::<gtk::Expression>,
        );
        underline.set_tooltip_text(Some(&tr("Underline")));
        labelled(&underline, &tr("Underline"));
        let strikethrough = gtk::DropDown::new(
            Some(string_list(LINES.map(line_name))),
            None::<gtk::Expression>,
        );
        strikethrough.set_tooltip_text(Some(&tr("Strikethrough")));
        labelled(&strikethrough, &tr("Strikethrough"));
        let color = gtk::ColorDialogButton::builder()
            .dialog(&gtk::ColorDialog::builder().title(tr("Text Color")).build())
            .tooltip_text(tr("Text Color"))
            .build();
        labelled(&color, &tr("Text Color"));
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        for (label, widget) in [
            (tr("Underline"), underline.upcast_ref::<gtk::Widget>()),
            (tr("Strikethrough"), strikethrough.upcast_ref()),
            (tr("Text"), color.upcast_ref()),
            (
                String::new(),
                crate::eyedropper::button(&color).upcast_ref(),
            ),
        ] {
            if !label.is_empty() {
                bar.append(&gtk::Label::new(Some(&label)));
            }
            bar.append(widget);
        }

        let underline_color = ColorRow::new(&tr("Underline Color"), Rgba::rgb(255, 0, 0));
        underline_color
            .row
            .set_subtitle(&tr("Otherwise the color of the text"));
        let strikethrough_color = ColorRow::new(&tr("Strikethrough Color"), Rgba::rgb(255, 0, 0));
        strikethrough_color
            .row
            .set_subtitle(&tr("Otherwise the color of the text"));
        let background = ColorRow::new(&tr("Paragraph Background"), Rgba::rgb(255, 255, 117));
        let shadow = rows::SwitchRow::builder().title(tr("Shadow")).build();
        let spin =
            |title: String, unit: rows::Unit, hint: String, min: f64, max: f64, step: f64| {
                let row = rows::SpinRow::with_range(min, max, step);
                row.set_title(&title);
                row.set_unit(unit, &hint);
                row
            };
        let opacity = spin(
            tr("Shadow Opacity"),
            rows::Unit::Percent,
            tr("Percent"),
            0.0,
            100.0,
            1.0,
        );
        let blur = spin(
            tr("Shadow Blur"),
            rows::Unit::Points,
            tr("Points"),
            0.0,
            100.0,
            1.0,
        );
        let offset = spin(
            tr("Shadow Offset"),
            rows::Unit::Points,
            tr("Points"),
            0.0,
            100.0,
            1.0,
        );
        let angle = spin(
            tr("Shadow Angle"),
            rows::Unit::Degrees,
            tr("Degrees"),
            0.0,
            359.0,
            1.0,
        );
        angle.set_wrap(true);
        let effects = rows::Group::builder().title(tr("Effects")).build();
        effects.add(&underline_color.row);
        effects.add(&strikethrough_color.row);
        effects.add(&background.row);
        effects.add(&shadow);
        effects.add(&opacity);
        effects.add(&blur);
        effects.add(&offset);
        effects.add(&angle);

        let ligatures = rows::ComboRow::builder()
            .title(tr("Ligatures"))
            .model(&string_list(LIGATURES.map(ligatures_name)))
            .build();
        let typography = rows::Group::builder()
            .title(tr("Typography"))
            .description(tr("Features of the font, where it has them"))
            .build();
        typography.add(&ligatures);
        let expander = rows::ExpanderRow::builder()
            .title(tr("Font Features"))
            .build();
        let features: Vec<(&'static str, rows::SwitchRow)> = features()
            .into_iter()
            .map(|(tag, name)| {
                let row = rows::SwitchRow::builder().title(name).subtitle(tag).build();
                expander.add_row(&row);
                (tag, row)
            })
            .collect();
        typography.add(&expander);

        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(18)
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(12)
            .margin_end(12)
            .build();
        content.append(&bar);
        content.append(&lists);
        content.append(effects.widget());
        content.append(typography.widget());
        let scrolled = gtk::ScrolledWindow::builder()
            .child(&content)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .min_content_width(680)
            .min_content_height(420)
            .max_content_height(640)
            .propagate_natural_height(true)
            .build();
        // Beside the Format pane it opens from, over the document, as the
        // plan of window M+ draws it (D-024).
        let window = gtk::Popover::builder()
            .child(&scrolled)
            .position(gtk::PositionType::Left)
            .build();
        labelled(&window, &tr("Fonts"));
        // Back to the text when the popover closes.
        let of = editor.clone();
        window.connect_closed(move |_| {
            // Once GTK has given the focus back to the button.
            let of = of.clone();
            gtk::glib::idle_add_local_once(move || {
                if let Some(editor) = of() {
                    editor.focus();
                }
            });
        });

        let this = Rc::new(Self {
            window,
            collections,
            families,
            faces,
            face_list: RefCell::new((String::new(), basic)),
            sizes,
            size_list,
            size,
            search,
            favorite,
            underline,
            strikethrough,
            color,
            underline_color,
            strikethrough_color,
            background,
            shadow,
            opacity,
            blur,
            offset,
            angle,
            ligatures,
            features,
            installed,
            in_language: OnceCell::new(),
            shown: RefCell::new(None),
            updating: Cell::new(false),
        });
        this.collections
            .select_row(this.collections.row_at_index(0).as_ref());
        this.show_families();
        this.show_star();
        this.connect(editor);
        this
    }

    /// Shows whether the family chosen is a favorite.
    fn show_star(&self) {
        let name = self.families.selected();
        let on = name
            .as_ref()
            .is_some_and(|n| crate::preferences::get().font_favorites.contains(n));
        let was = self.updating.replace(true);
        self.favorite.set_sensitive(name.is_some());
        self.favorite.set_active(on);
        self.favorite.set_tooltip_text(Some(&if on {
            tr("Remove from Favorites")
        } else {
            tr("Add to Favorites")
        }));
        self.updating.set(was);
    }

    /// The families that write the language of the system. Each loads a
    /// font, so they are read when the collection is first chosen.
    fn families_in_language(&self) -> &[String] {
        self.in_language.get_or_init(|| {
            let context = self.window.pango_context();
            let code = system_code();
            let mut names: Vec<String> = context
                .list_families()
                .iter()
                .filter(|family| writes(&context, family, &code))
                .map(|family| family.name().to_string())
                .collect();
            names.sort_by_key(|name| name.to_lowercase());
            names.dedup();
            names
        })
    }

    /// The families of the collection chosen that match the search.
    fn show_families(&self) {
        let collection = self
            .collections
            .selected_row()
            .map_or(Collection::All, |r| {
                COLLECTIONS[(r.index().max(0) as usize).min(COLLECTIONS.len() - 1)]
            });
        let query = self.search.text().to_lowercase();
        let names: Vec<String> = match collection {
            Collection::Recent => RECENT.with(|r| r.borrow().clone()),
            Collection::Favorites => crate::preferences::get().font_favorites,
            Collection::Language => self.families_in_language().to_vec(),
            Collection::All | Collection::FixedWidth => self
                .installed
                .iter()
                .filter(|(_, mono)| collection == Collection::All || *mono)
                .map(|(name, _)| name.clone())
                .collect(),
        };
        let names: Vec<String> = names
            .into_iter()
            .filter(|n| n.to_lowercase().contains(&query))
            .collect();
        let was = self.updating.replace(true);
        self.families.fill(&names);
        if let Some((character, _)) = &*self.shown.borrow() {
            self.families.select(&character.font_family);
        }
        self.updating.set(was);
    }

    fn connect(self: &Rc<Self>, editor: EditorOf) {
        // Calls `f` with the editor, unless the window is being shown.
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
        let character = |name: &'static str, attrs: fn(&Self) -> Option<CharAttrs>| {
            with(
                self,
                Rc::new(move |this, editor| {
                    if let Some(attrs) = attrs(this) {
                        editor.set_character_attrs(name, &attrs);
                    }
                }),
            )
        };

        let weak = Rc::downgrade(self);
        let changed = move || {
            if let Some(this) = weak.upgrade() {
                this.show_families();
            }
        };
        let again = changed.clone();
        self.collections.connect_row_selected(move |_, _| again());
        // The star adds the family chosen to Favorites or takes it out.
        let weak = Rc::downgrade(self);
        self.favorite.connect_toggled(move |button| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            let Some(name) = this.families.selected() else {
                return;
            };
            let on = button.is_active();
            crate::preferences::change(|p| {
                p.font_favorites.retain(|n| n != &name);
                if on {
                    p.font_favorites.push(name.clone());
                    p.font_favorites.sort_by_key(|n| n.to_lowercase());
                }
            });
            this.show_star();
        });
        let weak = Rc::downgrade(self);
        self.families.selection.connect_selected_notify(move |_| {
            if let Some(this) = weak.upgrade() {
                this.show_star();
            }
        });
        self.search.connect_search_changed(move |_| changed());

        let family = character("Font", |this| {
            let name = this.families.selected()?;
            RECENT.with(|r| {
                let mut recent = r.borrow_mut();
                recent.retain(|n| n != &name);
                recent.insert(0, name.clone());
                recent.truncate(20);
            });
            Some(CharAttrs {
                font_family: Some(Arc::from(name.as_str())),
                ..CharAttrs::default()
            })
        });
        // Nothing is asked of the text when the list has no family chosen.
        self.families
            .selection
            .connect_selected_notify(move |_| family());
        let face = character("Typeface", |this| {
            let row = this.faces.selected_row()?;
            let (weight, italic) = *this.face_list.borrow().1.get(row.index().max(0) as usize)?;
            Some(CharAttrs {
                weight: Some(weight),
                italic: Some(italic),
                ..CharAttrs::default()
            })
        });
        self.faces.connect_row_selected(move |_, row| {
            if row.is_some() {
                face();
            }
        });
        let weak = Rc::downgrade(self);
        self.sizes.connect_row_selected(move |_, row| {
            let (Some(this), Some(row)) = (weak.upgrade(), row) else {
                return;
            };
            if this.updating.get() {
                return;
            }
            if let Some(size) = this.size_list.get(row.index() as usize) {
                this.size.set_value(*size);
            }
        });
        let size = character("Font Size", |this| {
            Some(CharAttrs {
                font_size: Some(Length::from_pt(this.size.value())),
                ..CharAttrs::default()
            })
        });
        self.size.connect_value_changed(move |_| size());
        let underline = character("Underline", |this| {
            Some(CharAttrs {
                underline: LINES.get(this.underline.selected() as usize).copied(),
                ..CharAttrs::default()
            })
        });
        self.underline.connect_selected_notify(move |_| underline());
        let strikethrough = character("Strikethrough", |this| {
            Some(CharAttrs {
                strikethrough: LINES.get(this.strikethrough.selected() as usize).copied(),
                ..CharAttrs::default()
            })
        });
        self.strikethrough
            .connect_selected_notify(move |_| strikethrough());
        let color = character("Text Color", |this| {
            Some(CharAttrs {
                color: Some(from_gdk(&this.color.rgba())),
                ..CharAttrs::default()
            })
        });
        self.color.connect_rgba_notify(move |_| color());
        let underline_color = character("Underline Color", |this| {
            this.underline_color
                .button
                .set_sensitive(this.underline_color.switch.is_active());
            Some(CharAttrs {
                underline_color: Some(line_color(&this.underline_color)),
                ..CharAttrs::default()
            })
        });
        self.underline_color.connect_changed(underline_color);
        let strikethrough_color = character("Strikethrough Color", |this| {
            this.strikethrough_color
                .button
                .set_sensitive(this.strikethrough_color.switch.is_active());
            Some(CharAttrs {
                strikethrough_color: Some(line_color(&this.strikethrough_color)),
                ..CharAttrs::default()
            })
        });
        self.strikethrough_color
            .connect_changed(strikethrough_color);
        self.background.connect_changed(with(
            self,
            Rc::new(|this, editor| {
                this.background
                    .button
                    .set_sensitive(this.background.switch.is_active());
                editor.set_paragraph_attrs(
                    "Paragraph Background",
                    &ParaAttrs {
                        background: Some(this.background.value()),
                        ..ParaAttrs::default()
                    },
                );
            }),
        ));
        let shadow = character("Shadow", |this| {
            let on = this.shadow.is_active();
            this.show_shadow_rows(on);
            Some(CharAttrs {
                shadow: Some(on.then(|| {
                    Shadow {
                        angle: this.angle.value().round() as i32,
                        offset: Length::from_pt(this.offset.value()),
                        blur: Length::from_pt(this.blur.value()),
                        opacity: this.opacity.value().round() as u8,
                        color: this
                            .shown
                            .borrow()
                            .as_ref()
                            .and_then(|(c, _)| c.shadow)
                            .map_or(Rgba::BLACK, |s| s.color),
                    }
                })),
                ..CharAttrs::default()
            })
        });
        let again = shadow.clone();
        self.shadow.connect_active_notify(move |_| again());
        for row in [&self.opacity, &self.blur, &self.offset, &self.angle] {
            let again = shadow.clone();
            row.connect_value_notify(move |_| again());
        }
        let ligatures = character("Ligatures", |this| {
            Some(CharAttrs {
                ligatures: LIGATURES.get(this.ligatures.selected() as usize).copied(),
                ..CharAttrs::default()
            })
        });
        self.ligatures.connect_selected_notify(move |_| ligatures());
        for (tag, row) in &self.features {
            let tag = *tag;
            let changed = with(
                self,
                Rc::new(move |this, editor| {
                    let on = this
                        .features
                        .iter()
                        .find(|(t, _)| *t == tag)
                        .is_some_and(|(_, r)| r.is_active());
                    let current = this
                        .shown
                        .borrow()
                        .as_ref()
                        .map_or_else(FontFeatures::none, |(c, _)| c.font_features.clone());
                    let features = if on {
                        FontFeature::new(tag, 1).map_or(current.clone(), |f| current.with(f))
                    } else {
                        current.without(tag)
                    };
                    editor.set_character_attrs(
                        "Typography",
                        &CharAttrs {
                            font_features: Some(features),
                            ..CharAttrs::default()
                        },
                    );
                }),
            );
            row.connect_active_notify(move |_| changed());
        }
    }

    fn show_shadow_rows(&self, on: bool) {
        for row in [&self.opacity, &self.blur, &self.offset, &self.angle] {
            row.set_sensitive(on);
        }
    }

    /// Shows the popover, on its button.
    pub fn present(&self) {
        self.window.popup();
    }

    /// Whether the popover is showing.
    pub fn is_visible(&self) -> bool {
        self.window.is_visible()
    }

    /// Fills the list of faces with those of a family, unless it shows
    /// them already.
    fn show_faces(&self, family: &str) {
        if self.face_list.borrow().0 == family {
            return;
        }
        let faces = family_faces(&self.window.pango_context(), family);
        fill(
            &self.faces,
            &faces.iter().copied().map(face_name).collect::<Vec<_>>(),
        );
        *self.face_list.borrow_mut() = (family.to_owned(), faces);
    }

    /// Shows the formatting at the selection.
    pub fn show(&self, character: &CharFormat, paragraph: &ParaFormat) {
        let shown = (character.clone(), paragraph.clone());
        if self.shown.borrow().as_ref() == Some(&shown) {
            return;
        }
        *self.shown.borrow_mut() = Some(shown);
        self.updating.set(true);
        self.families.select(&character.font_family);
        self.show_faces(&character.font_family);
        let face = nearest_face(
            &self.face_list.borrow().1,
            (character.weight, character.italic),
        );
        self.faces
            .select_row(self.faces.row_at_index(face as i32).as_ref());
        let size = character.font_size.to_pt();
        if (self.size.value() - size).abs() > 0.01 {
            self.size.set_value(size);
        }
        // A size with a name shows on its row without one, when it has both.
        let same = |listed: &f64| (listed - size).abs() < 0.01;
        let row = self.size_list.iter().rposition(same);
        let row = row.and_then(|at| self.sizes.row_at_index(at as i32));
        self.sizes.select_row(row.as_ref());
        let line = |style| LINES.iter().position(|l| *l == style).unwrap_or(0) as u32;
        self.underline.set_selected(line(character.underline));
        self.strikethrough
            .set_selected(line(character.strikethrough));
        let color = to_gdk(character.color);
        if self.color.rgba() != color {
            self.color.set_rgba(&color);
        }
        let custom = |color| match color {
            LineColor::Custom(color) => Some(color),
            LineColor::Text => None,
        };
        self.underline_color.show(custom(character.underline_color));
        self.strikethrough_color
            .show(custom(character.strikethrough_color));
        self.background.show(paragraph.background);
        let shadow = character.shadow;
        self.shadow.set_active(shadow.is_some());
        let shadow = shadow.unwrap_or_default();
        self.opacity.set_value(f64::from(shadow.opacity));
        self.blur.set_value(shadow.blur.to_pt());
        self.offset.set_value(shadow.offset.to_pt());
        self.angle.set_value(f64::from(shadow.angle));
        self.show_shadow_rows(character.shadow.is_some());
        self.ligatures.set_selected(
            LIGATURES
                .iter()
                .position(|l| *l == character.ligatures)
                .unwrap_or(0) as u32,
        );
        for (tag, row) in &self.features {
            row.set_active(character.font_features.get(tag).is_some_and(|v| v > 0));
        }
        self.updating.set(false);
    }
}

/// Keeps the Fonts popover of a document window, made when first shown.
#[derive(Default)]
pub struct FontsSlot(RefCell<Option<Rc<FontsWindow>>>);

impl FontsSlot {
    /// Shows the Fonts popover, making it the first time.
    pub fn present(&self, parent: &impl IsA<gtk::Widget>, editor: EditorOf) -> Rc<FontsWindow> {
        let fonts = self
            .0
            .borrow_mut()
            .get_or_insert_with(|| FontsWindow::new(parent, editor, &crate::preferences::region()))
            .clone();
        // On the button it was asked from: the Family row of text in the
        // Format pane, or that of the Text tab of a shape (OBJ-13).
        let parent = parent.upcast_ref::<gtk::Widget>();
        if fonts.window.parent().as_ref() != Some(parent) {
            fonts.window.unparent();
            fonts.window.set_parent(parent);
            // The popover goes before its row when the window closes.
            let window = fonts.window.downgrade();
            parent.connect_destroy(move |parent| {
                if let Some(window) = window.upgrade()
                    && window.parent().as_ref() == Some(parent)
                {
                    window.unparent();
                }
            });
        }
        fonts.present();
        fonts
    }

    /// The Fonts popover, if it is showing.
    pub fn visible(&self) -> Option<Rc<FontsWindow>> {
        self.0.borrow().clone().filter(|f| f.is_visible())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int_15_fmt_08_choices_have_names_and_valid_tags() {
        assert!(FACES.map(face_name).iter().all(|n| !n.is_empty()));
        assert!(LINES.map(line_name).iter().all(|n| !n.is_empty()));
        assert!(
            COLLECTIONS
                .iter()
                .filter(|c| **c != Collection::Language)
                .all(|c| !collection_name(*c).is_empty())
        );
        assert_eq!(language_named("pt").as_deref(), Some("Portuguese"));
        assert_eq!(language_named("und"), None);
        for (tag, _) in features() {
            assert!(FontFeature::new(tag, 1).is_some(), "{tag}");
        }
        assert!(SIZES.windows(2).all(|w| w[0] < w[1]));
    }

    /// PXV-46: with the region China mainland, the list has the sizes of the
    /// standard of China by their names, and each gives its size to the text.
    #[test]
    fn pxv_46_the_sizes_of_china_have_their_names() {
        assert_eq!(sizes_in("BR").len(), SIZES.len());
        assert_eq!(sizes_in("TW").len(), SIZES.len());
        let sizes = sizes_in("CN");
        assert_eq!(sizes.len(), CHINESE_SIZES.len() + SIZES.len());
        assert_eq!(sizes[0], ("初号 (42)".to_owned(), 42.0));
        assert_eq!(sizes[10], ("五号 (10.5)".to_owned(), 10.5));
        crate::with_gtk(|| {
            crate::editing::surfaces_test::with_words("字", |editor, surface, _| {
                let (label, held) = (gtk::Label::new(None), editor.clone());
                let editor_of: EditorOf = Rc::new(move || Some(held.clone()));
                let fonts = FontsWindow::new(&label, editor_of, "CN");
                let selected = || {
                    let format = editor.format();
                    fonts.show(&format.character, &format.paragraph);
                    let row = fonts.sizes.selected_row();
                    let size = format.character.font_size.to_pt();
                    (size, row.map(|row| row.index()))
                };
                for (chosen, shown, size) in [(10, 10, 10.5), (9, 19, 12.0), (15, 15, 5.0)] {
                    selected();
                    let row = fonts.sizes.row_at_index(chosen);
                    fonts.sizes.select_row(row.as_ref());
                    assert_eq!(selected(), (size, Some(shown)), "on a {surface}");
                }
                fonts.size.set_value(33.0);
                assert_eq!(selected(), (33.0, None), "on a {surface}");
            });
        });
    }

    #[test]
    fn int_15_a_collection_has_the_families_of_a_language() {
        crate::with_gtk(|| {
            let context = gtk::Label::new(None).pango_context();
            let families = context.list_families();
            let writing = |code: &str| {
                families
                    .iter()
                    .filter(|family| writes(&context, family, code))
                    .count()
            };
            // Every machine that runs this has a font for English.
            assert!(writing("en") > 0);
            assert_eq!(writing("no-such-language"), 0);
            let list = Families::new();
            list.fill(&["Alpha".to_owned(), "Beta".to_owned()]);
            assert_eq!(list.selected(), None);
            list.select("beta");
            assert_eq!(list.selected().as_deref(), Some("Beta"));
            list.select("Gamma");
            assert_eq!(list.selected(), None);
        });
    }

    /// B-261, the survey of Pages (PS-2034, PS-2037): the Fonts popover sets
    /// the ligatures and each feature of the font, and the color behind the
    /// paragraph, on every surface.
    #[test]
    fn b261_the_popover_sets_the_features_and_the_background() {
        crate::with_gtk(|| {
            crate::editing::surfaces_test::with_words("Words", |editor, surface, _| {
                let (label, held) = (gtk::Label::new(None), editor.clone());
                let editor_of: EditorOf = Rc::new(move || Some(held.clone()));
                let fonts = FontsWindow::new(&label, editor_of, "BR");
                let now = || {
                    let format = editor.format();
                    fonts.show(&format.character, &format.paragraph);
                    format
                };
                now();
                for (index, ligatures) in LIGATURES.into_iter().enumerate().rev() {
                    fonts.ligatures.set_selected(index as u32);
                    assert_eq!(now().character.ligatures, ligatures, "on a {surface}");
                }
                let has = |tag| now().character.font_features.get(tag);
                for (tag, row) in &fonts.features {
                    row.set_active(true);
                    assert_eq!(has(tag), Some(1), "{tag} on a {surface}");
                }
                // Each goes by itself.
                let (first, row) = &fonts.features[0];
                row.set_active(false);
                assert_eq!(has(first), None, "{first} on a {surface}");
                assert_eq!(has(fonts.features[1].0), Some(1), "on a {surface}");
                let blue = Rgba::rgb(0, 0, 200);
                fonts.background.button.set_rgba(&to_gdk(blue));
                assert_eq!(now().paragraph.background, Some(blue), "on a {surface}");
                fonts.background.switch.set_active(false);
                assert_eq!(now().paragraph.background, None, "on a {surface}");
            });
        });
    }
}
