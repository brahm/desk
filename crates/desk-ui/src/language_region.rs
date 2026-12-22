// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Language and Region of the main menu, as File > Advanced > Language &
//! Region in Pages 15.4 (PXV-09): the language of the document, System by
//! default, and its region, with a preview of a date, a time, a number and
//! an amount written in them.

use adw::prelude::*;
use desk_model::Language;
use desk_model::table::{
    DateStyle, Format, Locale, Negative, Place, REGIONS, TimeStyle, Value, WORDS, Words, words_of,
};
use gtk::{gio, glib};

use crate::editing::TextEditor;
use crate::i18n::tr;

/// The name of a language Desk writes dates and numbers in, translated;
/// the English one of its words for one this list misses.
fn language_name(words: &Words) -> String {
    match words.code {
        "be" => tr("Belarusian"),
        "bg" => tr("Bulgarian"),
        "ca" => tr("Catalan"),
        "cs" => tr("Czech"),
        "de" => tr("German"),
        "el" => tr("Greek"),
        "en" => tr("English"),
        "eo" => tr("Esperanto"),
        "es" => tr("Spanish"),
        "eu" => tr("Basque"),
        "fa" => tr("Persian"),
        "fr" => tr("French"),
        "gl" => tr("Galician"),
        "he" => tr("Hebrew"),
        "hi" => tr("Hindi"),
        "hr" => tr("Croatian"),
        "hu" => tr("Hungarian"),
        "id" => tr("Indonesian"),
        "it" => tr("Italian"),
        "kk" => tr("Kazakh"),
        "ko" => tr("Korean"),
        "lt" => tr("Lithuanian"),
        "lv" => tr("Latvian"),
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
        "uk" => tr("Ukrainian"),
        _ => words.name.to_owned(),
    }
}

/// The name of a region Desk knows, translated; its English one for one
/// this list misses.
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
        "ZA" => tr("South Africa"),
        _ => place.name.to_owned(),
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

/// The regions Desk knows, by their names in the interface.
fn known_regions() -> Vec<(&'static Place, String)> {
    let mut all: Vec<_> = REGIONS.iter().map(|r| (r, region_name(r))).collect();
    all.sort_by_key(|(_, name)| name.to_lowercase());
    all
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
    let full = tag;
    let tag = tag.split(['.', '@']).next().unwrap_or_default();
    let mut pieces = tag.split(['-', '_']);
    let language = pieces.next().unwrap_or_default();
    let rest: Vec<&str> = pieces.collect();
    // Serbian in the Latin script has words of its own (B-043).
    // `sr@latin` is how a system names Serbian in the Latin script.
    let script = rest
        .iter()
        .find(|p| p.len() == 4 && p.chars().all(|c| c.is_ascii_alphabetic()))
        .copied()
        .or_else(|| full.contains("@latin").then_some("Latn"));
    let known = script
        .and_then(|s| words_of(&format!("{language}-{s}")))
        .or_else(|| words_of(language));
    let region = rest
        .iter()
        .filter_map(|p| REGIONS.iter().find(|r| r.code.eq_ignore_ascii_case(p)))
        .map(|r| r.code)
        .next();
    let fallback = known.map_or("US", |w| w.region);
    (known.map(|w| w.code), region.unwrap_or(fallback))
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
        date: DateStyle::Full,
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
        decimals: 2,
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

/// Asks for the language and region of the document, and sets them.
pub fn present(parent: &impl IsA<gtk::Widget>, editor: &TextEditor) {
    let dialog = adw::AlertDialog::new(Some(&tr("Language and Region")), None);
    let (language, region) = parts(editor.document_language().tag());
    let (system_language, system_region) = parts(&system());
    let region = if language.is_none() {
        system_region
    } else {
        region
    };

    let mut languages = vec![match system_language {
        Some(code) => tr("System ({language})").replace(
            "{language}",
            &words_of(code).map_or_else(String::new, language_name),
        ),
        None => tr("System"),
    }];
    let known = known_languages();
    languages.extend(known.iter().map(|(_, name)| name.clone()));
    let names: Vec<&str> = languages.iter().map(String::as_str).collect();
    let language_row = adw::ComboRow::builder()
        .title(tr("_Language"))
        .use_underline(true)
        .model(&gtk::StringList::new(&names))
        .build();
    let chosen = language
        .and_then(|l| known.iter().position(|(w, _)| w.code == l))
        .map_or(0, |i| i + 1);
    language_row.set_selected(chosen as u32);

    let places = known_regions();
    let names: Vec<&str> = places.iter().map(|(_, name)| name.as_str()).collect();
    let region_row = adw::ComboRow::builder()
        .title(tr("_Region"))
        .use_underline(true)
        .model(&gtk::StringList::new(&names))
        .build();
    let at = places
        .iter()
        .position(|(r, _)| r.code == region)
        .unwrap_or(0);
    region_row.set_selected(at as u32);

    let group = adw::PreferencesGroup::new();
    group.add(&language_row);
    group.add(&region_row);
    let samples = adw::PreferencesGroup::builder()
        .title(tr("Preview"))
        .build();
    let rows: Vec<adw::ActionRow> = [tr("Date"), tr("Time"), tr("Number"), tr("Currency")]
        .iter()
        .map(|title| {
            let row = adw::ActionRow::builder()
                .title(title)
                .css_classes(["property"])
                .build();
            samples.add(&row);
            row
        })
        .collect();
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .build();
    content.append(&group);
    content.append(&samples);

    // What the rows choose: the language, none for the system, and the
    // region.
    let choice = {
        let language_row = language_row.clone();
        let region_row = region_row.clone();
        move || {
            let language = (language_row.selected() as usize)
                .checked_sub(1)
                .and_then(|i| known.get(i))
                .map(|(w, _)| w.code);
            let region = places
                .get(region_row.selected() as usize)
                .map_or("US", |(r, _)| r.code);
            (language, region)
        }
    };
    let day = crate::fields::now().unwrap_or(0.0);
    let update = {
        let choice = choice.clone();
        let region_row = region_row.clone();
        move || {
            let (language, region) = choice();
            // The system gives its own region.
            region_row.set_sensitive(language.is_some());
            let shown = preview(&locale_of(language, region), day);
            for (row, text) in rows.iter().zip(shown) {
                row.set_subtitle(&glib::markup_escape_text(&text));
            }
        }
    };
    update();
    let on_change = update.clone();
    language_row.connect_selected_notify(move |_| on_change());
    region_row.connect_selected_notify(move |_| update());

    dialog.set_extra_child(Some(&content));
    dialog.add_response("cancel", &tr("_Cancel"));
    dialog.add_response("apply", &tr("_Apply"));
    dialog.set_response_appearance("apply", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("apply"));
    dialog.set_close_response("cancel");
    let editor = editor.clone();
    dialog.choose(Some(parent), gio::Cancellable::NONE, move |response| {
        if response == "apply" {
            let (language, region) = choice();
            editor.set_document_language(tag(language, region));
        }
    });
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
        // language: each code has its arm.
        let source = include_str!("language_region.rs");
        for words in WORDS {
            let arm = format!("\"{}\" => tr(\"{}\")", words.code, words.name);
            assert!(source.contains(&arm), "{arm}");
        }
        for place in REGIONS {
            let arm = format!("\"{}\" => tr(\"{}\")", place.code, place.name);
            assert!(source.contains(&arm), "{arm}");
        }
    }

    #[test]
    fn pxv_09_the_preview_follows_the_language_and_region() {
        // Wednesday 18 November 2026, at 14:05.
        let day = 46_344.0 + (14.0 * 60.0 + 5.0) / 1440.0;
        assert_eq!(
            preview(&locale_of(Some("pt"), "BR"), day),
            [
                "quarta-feira, 18 de novembro de 2026",
                "14:05",
                "1.234,56",
                "R$\u{a0}1.234,56"
            ]
        );
        assert_eq!(
            preview(&locale_of(Some("en"), "GB"), day),
            [
                "Wednesday, November 18, 2026",
                "14:05",
                "1,234.56",
                "£1,234.56"
            ]
        );
    }
}
