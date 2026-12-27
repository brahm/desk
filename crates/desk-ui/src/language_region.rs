// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Language and Region of the main menu, as File > Advanced > Language &
//! Region in Pages 15.4 (PXV-09, T149): the language of the document, System
//! by default, with a date, a time, a number and an amount written in it, and
//! the regions, as mockup writer/416 draws them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use desk_model::Language;
use desk_model::table::{
    Continent, DateStyle, Format, Locale, Negative, Place, REGIONS, TimeStyle, Value, WORDS, Words,
    of_tag, words_of,
};
use gtk::glib;

use crate::editing::TextEditor;
use crate::i18n::tr;
use crate::rows;

/// The name of a language Desk writes dates and numbers in, translated;
/// the English one of its words for one this list misses.
fn language_name(words: &Words) -> String {
    match words.code {
        "ar" => tr("Arabic"),
        "be" => tr("Belarusian"),
        "bg" => tr("Bulgarian"),
        "ca" => tr("Catalan"),
        "cs" => tr("Czech"),
        "da" => tr("Danish"),
        "de" => tr("German"),
        "el" => tr("Greek"),
        "en" => tr("English"),
        "eo" => tr("Esperanto"),
        "es" => tr("Spanish"),
        "eu" => tr("Basque"),
        "fa" => tr("Persian"),
        "fi" => tr("Finnish"),
        "fr" => tr("French"),
        "gl" => tr("Galician"),
        "he" => tr("Hebrew"),
        "hi" => tr("Hindi"),
        "hr" => tr("Croatian"),
        "hu" => tr("Hungarian"),
        "id" => tr("Indonesian"),
        "it" => tr("Italian"),
        "ja" => tr("Japanese"),
        "kk" => tr("Kazakh"),
        "ko" => tr("Korean"),
        "lt" => tr("Lithuanian"),
        "lv" => tr("Latvian"),
        "ms" => tr("Malay"),
        "nb" => tr("Norwegian Bokmål"),
        "nl" => tr("Dutch"),
        "nn" => tr("Norwegian Nynorsk"),
        "oc" => tr("Occitan"),
        "pa" => tr("Punjabi"),
        "pl" => tr("Polish"),
        "pt" => tr("Portuguese"),
        "ro" => tr("Romanian"),
        "ru" => tr("Russian"),
        "sk" => tr("Slovak"),
        "sl" => tr("Slovenian"),
        "sr" => tr("Serbian"),
        "sr-Latn" => tr("Serbian (Latin)"),
        "sv" => tr("Swedish"),
        "th" => tr("Thai"),
        "tr" => tr("Turkish"),
        "uk" => tr("Ukrainian"),
        "vi" => tr("Vietnamese"),
        "zh-Hans" => tr("Chinese (Simplified)"),
        "zh-Hant" => tr("Chinese (Traditional)"),
        _ => words.name.to_owned(),
    }
}

/// The name of a region Desk knows, translated: here for those of the
/// languages of Desk, and by the iso-codes of the system for the rest.
fn region_name(place: &Place) -> String {
    match place.code {
        "001" => tr("Esperanto speakers"),
        "AR" => tr("Argentina"),
        "AT" => tr("Austria"),
        "AU" => tr("Australia"),
        "BE" => tr("Belgium"),
        "BG" => tr("Bulgaria"),
        "BR" => tr("Brazil"),
        "BY" => tr("Belarus"),
        "CA" => tr("Canada"),
        "CH" => tr("Switzerland"),
        "CZ" => tr("Czechia"),
        "DE" => tr("Germany"),
        "ES" => tr("Spain"),
        "FR" => tr("France"),
        "GB" => tr("United Kingdom"),
        "GR" => tr("Greece"),
        "HR" => tr("Croatia"),
        "HU" => tr("Hungary"),
        "ID" => tr("Indonesia"),
        "IL" => tr("Israel"),
        "IN" => tr("India"),
        "IR" => tr("Iran"),
        "IT" => tr("Italy"),
        "KR" => tr("South Korea"),
        "KZ" => tr("Kazakhstan"),
        "LT" => tr("Lithuania"),
        "LV" => tr("Latvia"),
        "ME" => tr("Montenegro"),
        "MX" => tr("Mexico"),
        "NL" => tr("Netherlands"),
        "NO" => tr("Norway"),
        "PL" => tr("Poland"),
        "PT" => tr("Portugal"),
        "RO" => tr("Romania"),
        "RS" => tr("Serbia"),
        "RU" => tr("Russia"),
        "SE" => tr("Sweden"),
        "SI" => tr("Slovenia"),
        "SK" => tr("Slovakia"),
        "UA" => tr("Ukraine"),
        "US" => tr("United States"),
        "XK" => tr("Kosovo"),
        "ZA" => tr("South Africa"),
        _ => glib::dgettext(Some("iso_3166-1"), place.name).into(),
    }
}

/// The languages Desk has the words of, by their names in the interface.
fn known_languages() -> Vec<(&'static Words, String)> {
    let mut all: Vec<_> = WORDS.iter().map(|w| (*w, language_name(w))).collect();
    all.sort_by_key(|(_, name)| name.to_lowercase());
    all
}

/// The codes and the names of the languages Desk has the words of.
pub fn names() -> Vec<(&'static str, String)> {
    known_languages()
        .into_iter()
        .map(|(words, name)| (words.code, name))
        .collect()
}

/// The language of the system, which a document that names none follows.
pub fn system_language() -> Language {
    let (language, region) = parts(&system());
    tag(language, region)
}

/// Regions by their names in the interface.
fn by_name<'a>(regions: impl Iterator<Item = &'a Place>) -> Vec<(&'a Place, String)> {
    let mut all: Vec<_> = regions.map(|r| (r, region_name(r))).collect();
    all.sort_by_cached_key(|(_, name)| glib::CollationKey::from(name.as_str()));
    all
}

/// The regions of a language: the one chosen when it is not of the
/// language, the one the language takes when none is chosen, and the others
/// by name.
fn regions_of(words: &Words, chosen: &str) -> Vec<(&'static Place, String)> {
    let place = |code: &&str| REGIONS.iter().find(|r| r.code == *code);
    let kept = (!words.regions.contains(&chosen)).then_some(chosen);
    let mut all = by_name(kept.iter().filter_map(place));
    all.extend(by_name(words.regions[..1].iter().filter_map(place)));
    all.extend(by_name(words.regions[1..].iter().filter_map(place)));
    all
}

/// The parts of the world, in the order of the list.
const CONTINENTS: [Continent; 5] = [
    Continent::Africa,
    Continent::Americas,
    Continent::Asia,
    Continent::Europe,
    Continent::Oceania,
];

fn continent_name(continent: Continent) -> String {
    match continent {
        Continent::Africa => tr("Africa"),
        Continent::Americas => tr("Americas"),
        Continent::Asia => tr("Asia"),
        Continent::Europe => tr("Europe"),
        Continent::Oceania => tr("Oceania"),
    }
}

/// The language and region of the system, from `LANG`, as the document
/// takes them when it follows the system.
fn system() -> String {
    std::env::var("LANG").unwrap_or_default()
}

/// The language and the region of a tag, among those Desk knows: none for
/// the language when the document follows the system, and the region of
/// the language when the tag has none.
fn parts(tag: &str) -> (Option<&'static str>, &'static str) {
    let (words, region) = of_tag(tag);
    let fallback = words.map_or("US", |w| w.regions[0]);
    (words.map(|w| w.code), region.map_or(fallback, |r| r.code))
}

/// The tag of a language and a region; the undetermined language when the
/// document follows the system.
fn tag(language: Option<&str>, region: &str) -> Language {
    match language {
        Some(language) => Language::new(&format!("{language}-{region}")),
        None => Language::undetermined(),
    }
}

/// A date, a time, a number and an amount, at a day counted from 30
/// December 1899, as a locale writes them.
fn preview(locale: &Locale, day: f64) -> [String; 4] {
    let date = Format::DateTime {
        date: DateStyle::Long,
        time: TimeStyle::None,
    };
    let time = Format::DateTime {
        date: DateStyle::None,
        time: TimeStyle::Short,
    };
    let number = Format::Number {
        decimals: Some(2),
        thousands: true,
        negative: Negative::Minus,
    };
    let amount = Format::Currency {
        symbol: locale.currency.clone(),
        decimals: Some(2),
        thousands: true,
        negative: Negative::Minus,
        accounting: false,
    };
    [
        date.show(&Value::Date(day), locale).text,
        time.show(&Value::Date(day), locale).text,
        number.show(&Value::Number(1234.56), locale).text,
        amount.show(&Value::Number(1234.56), locale).text,
    ]
}

/// The locale of what the rows show.
fn locale_of(language: Option<&str>, region: &str) -> Locale {
    match language {
        Some(language) => Locale::of(language, Some(region)),
        None => Locale::from_tag(&system()),
    }
}

/// A row of a region with a mark, and the code of the region.
type RegionRow = (&'static str, adw::ActionRow, gtk::Image);

/// The dialog while it is open.
struct Choice {
    /// The languages after System, in the order of their row.
    known: Vec<(&'static Words, String)>,
    language: rows::ComboRow,
    example: adw::ActionRow,
    /// The regions of the language, under a title with its name.
    own: rows::Group,
    /// What shows the regions, off while the system gives its own.
    regions: gtk::Box,
    region: Cell<&'static str>,
    own_rows: RefCell<Vec<RegionRow>>,
    other_rows: RefCell<Vec<RegionRow>>,
    /// The day of the example, counted from 30 December 1899.
    day: f64,
}

impl Choice {
    /// The dialog for a tag, with its rows.
    fn new(tag: &str) -> Rc<Self> {
        let (language, region) = parts(tag);
        // The system gives its own region.
        let region = language.map_or_else(|| parts(&system()).1, |_| region);
        let known = known_languages();
        let automatic = match parts(&system()).0.and_then(words_of) {
            Some(words) => tr("System ({language})").replace("{language}", &language_name(words)),
            None => tr("System"),
        };
        let names: Vec<&str> = std::iter::once(automatic.as_str())
            .chain(known.iter().map(|(_, name)| name.as_str()))
            .collect();
        let chosen = language.and_then(|l| known.iter().position(|(w, _)| w.code == l));
        let language_row = rows::ComboRow::builder()
            .title(tr("Language"))
            .model(&gtk::StringList::new(&names))
            .selected(chosen.map_or(0, |i| i as u32 + 1))
            .enable_search(true)
            .expression(gtk::PropertyExpression::new(
                gtk::StringObject::static_type(),
                gtk::Expression::NONE,
                "string",
            ))
            .build();
        // Alt with the letter opens the list, which keeps its plain name.
        language_row.widget().set_title(&tr("_Language"));
        language_row.widget().set_use_underline(true);
        let this = Rc::new(Self {
            known,
            language: language_row,
            example: adw::ActionRow::builder()
                .title(tr("Example"))
                .css_classes(["property"])
                .build(),
            own: rows::Group::new(),
            regions: gtk::Box::new(gtk::Orientation::Vertical, 12),
            region: Cell::new(region),
            own_rows: RefCell::default(),
            other_rows: RefCell::default(),
            day: desk_model::table::now(),
        });
        this.regions.append(&*this.own);
        let continents = rows::Group::builder().title(tr("Other Regions")).build();
        for continent in CONTINENTS {
            let expander = adw::ExpanderRow::builder()
                .title(continent_name(continent))
                .build();
            for region in by_name(REGIONS.iter().filter(|r| r.continent == continent)) {
                let row = this.region_row(&region);
                expander.add_row(&row.1);
                this.other_rows.borrow_mut().push(row);
            }
            continents.add(&expander);
        }
        this.regions.append(&*continents);
        this.list_own();
        this.show();
        let weak = Rc::downgrade(&this);
        this.language.connect_selected_notify(move |_| {
            if let Some(this) = weak.upgrade() {
                // Another language keeps the region, as in Pages (D-207).
                if this.words().is_none() {
                    this.region.set(parts(&system()).1);
                }
                this.list_own();
                this.show();
            }
        });
        this
    }

    /// The language chosen, none for that of the system.
    fn words(&self) -> Option<&'static Words> {
        let at = (self.language.selected() as usize).checked_sub(1)?;
        self.known.get(at).map(|(words, _)| *words)
    }

    /// The row of a region, which a click chooses.
    fn region_row(self: &Rc<Self>, (place, name): &(&'static Place, String)) -> RegionRow {
        let mark = gtk::Image::from_icon_name("object-select-symbolic");
        let row = adw::ActionRow::builder()
            .title(glib::markup_escape_text(name))
            .activatable(true)
            .build();
        row.add_suffix(&mark);
        let (weak, code) = (Rc::downgrade(self), place.code);
        row.connect_activated(move |_| {
            if let Some(this) = weak.upgrade() {
                this.region.set(code);
                this.show();
            }
        });
        (code, row, mark)
    }

    /// Lists the regions of the language chosen.
    fn list_own(self: &Rc<Self>) {
        self.regions.set_sensitive(self.words().is_some());
        let language = self
            .words()
            .map_or_else(|| parts(&system()).0, |w| Some(w.code));
        let words = words_of(language.unwrap_or("en")).expect("a language of the list");
        let title = tr("Regions of {language}").replace("{language}", &language_name(words));
        self.own.set_title(&title);
        let rows = regions_of(words, self.region.get());
        let rows: Vec<RegionRow> = rows.iter().map(|region| self.region_row(region)).collect();
        for (_, row, _) in self.own_rows.replace(rows) {
            self.own.remove(&row);
        }
        for (_, row, _) in self.own_rows.borrow().iter() {
            self.own.add(row);
        }
    }

    /// Shows the example, and the mark on the region chosen.
    fn show(&self) {
        let locale = locale_of(self.words().map(|w| w.code), self.region.get());
        let [date, time, number, amount] = preview(&locale, self.day);
        let text = format!("{date} {time}\n{number}\n{amount}");
        self.example.set_subtitle(&glib::markup_escape_text(&text));
        let (own, others) = (self.own_rows.borrow(), self.other_rows.borrow());
        for (code, row, mark) in own.iter().chain(others.iter()) {
            let chosen = *code == self.region.get();
            mark.set_visible(chosen);
            row.upcast_ref::<gtk::Widget>()
                .update_state(&[gtk::accessible::State::Selected(Some(chosen))]);
        }
    }

    /// The tag of what is chosen.
    fn tag(&self) -> Language {
        tag(self.words().map(|w| w.code), self.region.get())
    }
}

/// Asks for the language and region of the document, and sets them.
pub fn present(parent: &impl IsA<gtk::Widget>, editor: &TextEditor) {
    let choice = Choice::new(editor.document_language().tag());
    let first = rows::Group::new();
    first.add(&choice.language);
    first.add(&choice.example);
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(20)
        .margin_start(16)
        .margin_end(16)
        .build();
    content.append(&*first);
    content.append(&choice.regions);
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&content)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .build();
    let cancel = gtk::Button::with_mnemonic(&tr("_Cancel"));
    let done = gtk::Button::builder()
        .label(tr("_Done"))
        .use_underline(true)
        .css_classes(["suggested-action"])
        .build();
    let header = adw::HeaderBar::builder()
        .show_start_title_buttons(false)
        .show_end_title_buttons(false)
        .build();
    header.pack_start(&cancel);
    header.pack_end(&done);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&scrolled));
    let dialog = adw::Dialog::builder()
        .title(tr("Language and Region"))
        .content_width(460)
        .content_height(760)
        .child(&view)
        .default_widget(&done)
        .build();
    let weak = dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(dialog) = weak.upgrade() {
            dialog.close();
        }
    });
    let weak = dialog.downgrade();
    let editor = editor.clone();
    done.connect_clicked(move |_| {
        editor.set_document_language(choice.tag());
        if let Some(dialog) = weak.upgrade() {
            dialog.close();
        }
    });
    dialog.present(Some(parent));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pxv_09_the_rows_read_and_write_the_tag() {
        assert_eq!(parts("und"), (None, "US"));
        assert_eq!(parts("pt"), (Some("pt"), "BR"));
        assert_eq!(parts("en-GB"), (Some("en"), "GB"));
        assert_eq!(parts("pt_PT.UTF-8"), (Some("pt"), "PT"));
        assert_eq!(parts("fr-FR"), (Some("fr"), "FR"));
        assert_eq!(parts("xx-FR"), (None, "FR"));
        assert_eq!(parts("sr_RS.UTF-8@latin"), (Some("sr-Latn"), "RS"));
        assert_eq!(parts("sr-Latn-RS"), (Some("sr-Latn"), "RS"));
        assert_eq!(tag(Some("en"), "BR"), Language::new("en-BR"));
        assert_eq!(tag(None, "BR"), Language::undetermined());
    }

    #[test]
    fn b_043_every_language_and_region_has_a_name_to_translate() {
        // A name the match misses would show in English in every
        // language: each code has its arm, or a name in iso-codes.
        let source = include_str!("language_region.rs");
        for words in WORDS {
            let arm = format!("\"{}\" => tr(\"{}\")", words.code, words.name);
            assert!(source.contains(&arm), "{arm}");
        }
        let catalog = "/usr/share/iso-codes/json/iso_3166-1.json";
        let names = std::fs::read_to_string(catalog).ok();
        for place in REGIONS {
            let arm = format!("\"{}\" => tr(\"{}\")", place.code, place.name);
            let named = |names: &String| names.contains(&format!("name\": \"{}\"", place.name));
            assert!(
                source.contains(&arm) || names.as_ref().is_none_or(named),
                "{arm}"
            );
        }
    }

    /// PS-2003 and PS-2004: the ten languages that Desk lacked, the regions
    /// of the language first, and all of them by continent.
    #[test]
    fn t149_the_regions_follow_the_language() {
        crate::with_gtk(|| {
            for code in "ar da fi ja ms th tr vi zh-Hans zh-Hant".split(' ') {
                assert!(words_of(code).is_some(), "{code}");
            }
            let choice = Choice::new("pt-BR");
            let own = || {
                let rows = choice.own_rows.borrow();
                rows.iter().map(|row| row.0).collect::<Vec<_>>()
            };
            assert_eq!(own()[0], "BR");
            for code in ["PT", "AO", "MZ"] {
                assert!(own().contains(&code), "{code}");
            }
            assert_eq!(choice.other_rows.borrow().len(), REGIONS.len());
            let marked = || {
                let rows = choice.other_rows.borrow();
                let marked = rows.iter().filter(|(_, _, mark)| mark.get_visible());
                marked.map(|row| row.0).collect::<Vec<_>>()
            };
            assert_eq!(marked(), ["BR"]);
            let example = || choice.example.subtitle().unwrap().to_string();
            assert!(example().contains("1.234,56"));
            // A region of another language keeps the words of this one.
            let swiss = choice
                .other_rows
                .borrow()
                .iter()
                .find(|r| r.0 == "CH")
                .unwrap()
                .1
                .clone();
            ActionRowExt::activate(&swiss);
            assert_eq!(
                (marked(), choice.tag()),
                (vec!["CH"], Language::new("pt-CH"))
            );
            assert!(example().contains("1’234.56"), "{}", example());
            // Another language keeps the region, alone at the top of the
            // list.
            let japanese = choice
                .known
                .iter()
                .position(|(w, _)| w.code == "ja")
                .unwrap();
            choice.language.set_selected(japanese as u32 + 1);
            let kept = (vec!["CH", "JP"], Language::new("ja-CH"));
            assert_eq!((own(), choice.tag()), kept);
            // The system gives its own region.
            choice.language.set_selected(0);
            assert_eq!(choice.tag(), Language::undetermined());
            assert!(!choice.regions.get_sensitive());
        });
    }

    /// NS-0035 and NS-1227: the language of a spreadsheet writes its cells,
    /// and that of the other documents their dates.
    #[test]
    fn t149_the_language_writes_the_document_on_every_surface() {
        crate::with_gtk(|| {
            crate::editing::surfaces_test::on_every_surface(|editor, surface| {
                let written = || {
                    let locale = editor.locale();
                    let [date, _, number, amount] = preview(&locale, 46_344.0);
                    format!("{date}; {number}; {amount}")
                };
                editor.set_document_language(Language::new("da-DK"));
                assert_eq!(
                    written(),
                    "18. november 2026; 1.234,56; 1.234,56\u{a0}kr.",
                    "on a {surface}"
                );
                editor.set_document_language(Language::new("zh-TW"));
                assert_eq!(
                    written(),
                    "2026年11月18日; 1,234.56; $1,234.56",
                    "on a {surface}"
                );
                editor.undo();
                assert_eq!(
                    editor.document_language(),
                    Language::new("da-DK"),
                    "on a {surface}"
                );
            })
        });
    }

    #[test]
    fn pxv_09_the_preview_follows_the_language_and_region() {
        // Wednesday 18 November 2026, at 14:05.
        let day = 46_344.0 + (14.0 * 60.0 + 5.0) / 1440.0;
        assert_eq!(
            preview(&locale_of(Some("pt"), "BR"), day),
            [
                "18 de novembro de 2026",
                "14:05",
                "1.234,56",
                "R$\u{a0}1.234,56"
            ]
        );
        assert_eq!(
            preview(&locale_of(Some("en"), "GB"), day),
            ["November 18, 2026", "14:05", "1,234.56", "£1,234.56"]
        );
    }
}
