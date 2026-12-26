// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How the styles of a document show in lists: their names, in the
//! language of the user when Desk made them, their order, and each name
//! drawn in the look of its style.

use std::collections::HashSet;
use std::fmt::Write;

use desk_model::{
    Capitalization, CharAttrs, CharFormat, LineStyle, Rgba, Style, StyleFamily, StyleId, Styles,
};
use gtk::{glib, pango};

use crate::i18n::{n_, tr};

/// The largest size, in points, that the name of a style is shown at.
const MAX_SIZE: f64 = 18.0;

/// The smallest size, in points, that the name of a style is shown at.
const MIN_SIZE: f64 = 9.0;

/// The names of the styles that a new document starts with, in the order
/// of the lists of iWork. A document holds them in English, which its
/// outline and its tables of contents read, and the interface shows them
/// in the language of the user (D-186).
const READY: [&str; 27] = [
    n_("Title"),
    n_("Subtitle"),
    n_("Heading"),
    n_("Heading 2"),
    n_("Heading 3"),
    n_("Body"),
    n_("Caption"),
    n_("Header & Footer"),
    n_("Footnote"),
    n_("Bullet"),
    n_("Big Bullet"),
    n_("Dash"),
    n_("Image"),
    n_("Numbered"),
    n_("Lettered"),
    n_("Harvard"),
    n_("Note Taking"),
    n_("Legal"),
    n_("Emphasis"),
    n_("Italic"),
    n_("Link"),
    n_("Red Bold"),
    n_("Strikethrough"),
    n_("Underline"),
    n_("White"),
    // Those of the numbers typed in other ways.
    n_("Lower Lettered"),
    n_("Roman"),
];

/// The name that a stored one shows as.
pub fn shown_name(name: &str) -> String {
    if READY.contains(&name) {
        tr(name)
    } else {
        name.to_owned()
    }
}

/// The name of a style, as the interface shows it.
pub fn shown(style: &Style) -> String {
    shown_name(style.name())
}

/// Whether a style of a family, other than `except`, shows a name.
pub fn is_taken(styles: &Styles, family: StyleFamily, name: &str, except: Option<StyleId>) -> bool {
    let mut others = styles
        .iter()
        .filter(|s| s.family() == family && Some(s.id()) != except);
    others.any(|style| shown(style) == name)
}

/// A name for a new style of a family that no other has or shows: the one
/// given, or with the first free number from 2 after it.
pub fn unique_name(styles: &Styles, family: StyleFamily, base: &str) -> String {
    let of_family = styles.iter().filter(|s| s.family() == family);
    let taken: HashSet<String> = of_family
        .flat_map(|style| [style.name().to_owned(), shown(style)])
        .collect();
    let numbered = (2..).map(|n| format!("{base} {n}"));
    std::iter::once(base.to_owned())
        .chain(numbered)
        .find(|name| !taken.contains(name))
        .expect("a free number")
}

/// The styles of a family: those that Desk made in their order, and then
/// the others by name. Character styles are all by name.
pub fn sorted(styles: &Styles, family: StyleFamily) -> Vec<Style> {
    let of_family = styles.iter().filter(|s| s.family() == family);
    let mut list: Vec<Style> = of_family.cloned().collect();
    list.sort_by_cached_key(|style| {
        let place = READY.iter().position(|name| *name == style.name());
        let place = place.filter(|_| family != StyleFamily::Character);
        (place.unwrap_or(READY.len()), shown(style).to_lowercase())
    });
    list
}

/// How a style looks on its own.
pub fn look(styles: &Styles, style: &Style) -> CharFormat {
    let body = styles.default_paragraph();
    let (paragraph, character) = match style {
        Style::Paragraph(p) => (p.id, None),
        Style::Character(c) => (body, Some(c.id)),
        Style::List(_) => (body, None),
    };
    styles.resolve_character(paragraph, character, &CharAttrs::default())
}

/// A color as markup writes it.
fn hex(color: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)
}

/// The markup of a name drawn in a look: its font, size within bounds,
/// weight, slant, lines, capitals and colors. A black or a dark gray
/// takes the color of the interface, to show on a dark background too,
/// and a letter that is nearly white stands on a gray.
pub fn markup(name: &str, look: &CharFormat) -> String {
    let mut attrs = String::new();
    let mut set = |name: &str, value: &str| {
        // Writing to a text cannot fail.
        let _ = write!(attrs, " {name}=\"{}\"", glib::markup_escape_text(value));
    };
    set("font_family", &look.font_family);
    let size = look.font_size.to_pt().clamp(MIN_SIZE, MAX_SIZE);
    let size = (size * f64::from(pango::SCALE)) as i32;
    set("size", &size.to_string());
    set("weight", &look.weight.value().to_string());
    if look.italic {
        set("style", "italic");
    }
    if look.underline != LineStyle::None {
        set("underline", "single");
    }
    if look.strikethrough != LineStyle::None {
        set("strikethrough", "true");
    }
    match look.capitalization {
        Capitalization::AllCaps => set("text_transform", "uppercase"),
        Capitalization::SmallCaps => set("variant", "small-caps"),
        _ => {}
    }
    let Rgba { r, g, b, .. } = look.color;
    let (low, high) = (r.min(g).min(b), r.max(g).max(b));
    if let Some(background) = look.background {
        set("background", &hex(background));
        set("foreground", &hex(look.color));
    } else if low > 0xd8 {
        set("background", "#77767b");
        set("foreground", &hex(look.color));
    } else if low != high || low > 0x60 {
        set("foreground", &hex(look.color));
    }
    format!("<span{attrs}>{}</span>", glib::markup_escape_text(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::{Document, FontWeight, Length};

    #[test]
    fn b126_a_name_is_drawn_in_the_look_of_its_style() {
        let plain = CharFormat {
            font_family: "A & B".into(),
            font_size: Length::from_pt(30.0),
            ..CharFormat::default()
        };
        // The size stops at a limit, and black is the color of the interface.
        assert_eq!(
            markup("P < Q", &plain),
            "<span font_family=\"A &amp; B\" size=\"18432\" weight=\"400\">P &lt; Q</span>"
        );
        let with = |change: fn(&mut CharFormat)| {
            let mut look = plain.clone();
            change(&mut look);
            let text = markup("Name", &look);
            pango::parse_markup(&text, '\0').expect("it is markup");
            text
        };
        assert!(with(|l| l.weight = FontWeight::BOLD).contains("weight=\"700\""));
        assert!(with(|l| l.underline = LineStyle::Double).contains("underline=\"single\""));
        assert!(with(|l| l.capitalization = Capitalization::AllCaps).contains("uppercase"));
        assert!(with(|l| l.capitalization = Capitalization::SmallCaps).contains("small-caps"));
        let red = with(|l| l.color = Rgba::rgb(200, 0, 10));
        assert!(red.contains("foreground=\"#c8000a\"") && !red.contains("background"));
        let gray = with(|l| l.color = Rgba::rgb(130, 130, 130));
        assert!(gray.contains("foreground=\"#828282\""));
        // White stands on a gray, to show on a light list.
        let white = with(|l| l.color = Rgba::WHITE);
        assert!(white.contains("background=\"#77767b\" foreground=\"#ffffff\""));
    }

    #[test]
    fn b117_the_ready_styles_come_in_the_order_of_iwork() {
        let mut document = Document::new_word_processing();
        document.add_basic_styles();
        let styles = document.styles();
        let names: Vec<_> = sorted(styles, StyleFamily::Paragraph)
            .iter()
            .map(shown)
            .collect();
        assert_eq!(names, READY[..9]);
        assert_eq!(shown_name("My “Title”"), "My “Title”");
        // No two styles of a family show one name.
        let family = StyleFamily::Paragraph;
        let body = styles.default_paragraph();
        assert!(is_taken(styles, family, "Body", None));
        assert!(!is_taken(styles, family, "Body", Some(body)));
        assert!(!is_taken(styles, StyleFamily::List, "Body", None));
        assert_eq!(unique_name(styles, family, "Body"), "Body 2");
        assert_eq!(unique_name(styles, family, "Heading"), "Heading 4");
        assert_eq!(unique_name(styles, family, "Quote"), "Quote");
    }
}
