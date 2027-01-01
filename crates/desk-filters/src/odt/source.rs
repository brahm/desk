// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A document of ODF to import, with its styles found by name.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

use desk_model::table::Locale;
use desk_model::{CharFormat, ParaAttrs};
use desk_odf as odf;

use super::{data_styles, rules};

/// The ODF name of the default paragraph style.
pub(super) const DEFAULT_STYLE: &str = "Standard";

/// An ODF document being read, with its styles, its files and what else
/// its objects name found by name: every paragraph and span walks up the
/// parents of its style, every object names its style and its file, and a
/// document may hold thousands of each (S-020, S-028).
pub(super) struct Source<'a> {
    pub(super) document: &'a odf::TextDocument,
    pub(super) by_name: HashMap<(odf::Family, &'a str), &'a odf::Style>,
    pub(super) automatic: HashMap<(odf::Family, &'a str), &'a odf::Style>,
    pub(super) lists: HashMap<&'a str, &'a odf::ListStyle>,
    pub(super) sections: HashMap<&'a str, &'a odf::SectionStyle>,
    pub(super) master_pages: HashMap<&'a str, &'a odf::MasterPage>,
    pub(super) gradients_by_name: HashMap<&'a str, &'a odf::Gradient>,
    pub(super) dashes_by_name: HashMap<&'a str, &'a odf::StrokeDash>,
    pub(super) fill_images_by_name: HashMap<&'a str, &'a odf::FillImage>,
    pub(super) files: HashMap<&'a str, (&'a str, &'a Arc<[u8]>)>,
    pub(super) charts_by_name: HashMap<&'a str, &'a odf::ChartDocument>,
    pub(super) formulas_by_name: HashMap<&'a str, &'a str>,
    pub(super) data_by_name: HashMap<&'a str, &'a odf::DataStyle>,
    /// The formats of the data styles read so far, by the name of each and
    /// whether it writes dates.
    pub(super) formats: RefCell<HashMap<(&'a str, bool), Option<desk_table::Format>>>,
    pub(super) validations_by_name: HashMap<&'a str, &'a odf::Validation>,
    /// The menus of the cells read so far, by the name of the list of each.
    pub(super) menus: RefCell<HashMap<&'a str, Option<Arc<desk_table::Choices>>>>,
    /// The forms of the date of Desk, for those data styles.
    pub(super) date_forms: OnceCell<data_styles::DateForms>,
    /// The cells that the charts of a spreadsheet show.
    pub(super) charts: super::sheets::ChartSheets,
    /// How many more rules that name cells the cells take.
    pub(super) rules_left: Cell<usize>,
}

/// The path of a file of a package, which may be written from the folder
/// it is in.
fn path_of(href: &str) -> &str {
    href.strip_prefix("./").unwrap_or(href)
}

/// The things of a list by their names, the first of each name.
pub(super) fn named<K: Eq + std::hash::Hash, V>(
    things: impl DoubleEndedIterator<Item = (K, V)>,
) -> HashMap<K, V> {
    things.rev().collect()
}

impl<'a> Source<'a> {
    pub(super) fn new(document: &'a odf::TextDocument) -> Self {
        let style = |s: &'a odf::Style| ((s.family, s.name.as_str()), s);
        let automatic = document.automatic_styles.iter().map(style);
        let list = |s: &'a odf::ListStyle| (s.name.as_str(), s);
        Self {
            document,
            // The first of a name wins, among the automatic styles first,
            // as in `TextDocument::style`.
            by_name: named(automatic.clone().chain(document.styles.iter().map(style))),
            automatic: named(automatic),
            lists: named(
                document
                    .automatic_list_styles
                    .iter()
                    .chain(&document.list_styles)
                    .map(list),
            ),
            sections: named(document.section_styles.iter().map(|s| (s.name.as_str(), s))),
            master_pages: named(
                std::iter::once((document.master_name(), &document.master))
                    .chain(document.masters.iter().map(|(name, m)| (name.as_str(), m))),
            ),
            gradients_by_name: named(document.gradients.iter().map(|g| (g.name.as_str(), g))),
            dashes_by_name: named(document.stroke_dashes.iter().map(|d| (d.name.as_str(), d))),
            fill_images_by_name: named(document.fill_images.iter().map(|i| (i.name.as_str(), i))),
            files: named(
                document
                    .pictures
                    .iter()
                    .map(|(path, bytes)| (path_of(path), (path.as_str(), bytes))),
            ),
            charts_by_name: named(document.charts.iter().map(|(href, c)| (href.as_str(), c))),
            formulas_by_name: named(
                document
                    .formulas
                    .iter()
                    .map(|(href, f)| (href.as_str(), f.as_str())),
            ),
            data_by_name: named(
                (document.data_styles.iter())
                    .chain(&document.common_data_styles)
                    .map(|s| (s.name.as_str(), s)),
            ),
            formats: RefCell::default(),
            validations_by_name: named(document.validations.iter().map(|v| (v.name.as_str(), v))),
            menus: RefCell::default(),
            date_forms: OnceCell::new(),
            charts: Default::default(),
            rules_left: Cell::new(rules::MOST_OWN_RULES),
        }
    }

    /// The automatic style of a name, the first one, in one look (S-020).
    pub(super) fn automatic(&self, family: odf::Family, name: &str) -> Option<&'a odf::Style> {
        self.automatic.get(&(family, name)).copied()
    }

    pub(super) fn style(&self, family: odf::Family, name: &str) -> Option<&'a odf::Style> {
        self.by_name.get(&(family, name)).copied()
    }

    pub(super) fn section_style(&self, name: &str) -> Option<&'a odf::SectionStyle> {
        self.sections.get(name).copied()
    }

    pub(super) fn master_page(&self, name: &str) -> Option<&'a odf::MasterPage> {
        self.master_pages.get(name).copied()
    }

    pub(super) fn gradient(&self, name: &str) -> Option<&'a odf::Gradient> {
        self.gradients_by_name.get(name).copied()
    }

    pub(super) fn stroke_dash(&self, name: &str) -> Option<&'a odf::StrokeDash> {
        self.dashes_by_name.get(name).copied()
    }

    pub(super) fn fill_image(&self, name: &str) -> Option<&'a odf::FillImage> {
        self.fill_images_by_name.get(name).copied()
    }

    /// The chart in an object of the package, by its path.
    pub(super) fn chart(&self, href: &str) -> Option<&'a odf::ChartDocument> {
        self.charts_by_name.get(href).copied()
    }

    /// The MathML of an equation in an object of the package.
    pub(super) fn formula(&self, href: &str) -> Option<&'a str> {
        self.formulas_by_name.get(href).copied()
    }

    /// The format of a cell by the data style that its style or a parent of
    /// it names.
    pub(super) fn format(
        &self,
        style: &'a odf::Style,
        of_dates: bool,
        locale: &desk_table::Locale,
    ) -> Option<desk_table::Format> {
        let mut style = style;
        // A damaged file can have a style that is its own parent.
        for _ in 0..16 {
            if let Some(name) = style.properties.table.data_style.as_deref() {
                let data = *self.data_by_name.get(name)?;
                let mut formats = self.formats.borrow_mut();
                let named = |name: &str| self.data_by_name.get(name).copied();
                let read = || data_styles::import(data, &named, of_dates, &self.date_forms, locale);
                return formats.entry((name, of_dates)).or_insert_with(read).clone();
            }
            style = self.style(style.family, style.parent.as_deref()?)?;
        }
        None
    }

    /// The menu of the cells that take the values of a list.
    pub(super) fn menu(
        &self,
        name: &str,
        locale: &desk_table::Locale,
    ) -> Option<Arc<desk_table::Choices>> {
        let list = *self.validations_by_name.get(name)?;
        let read = || {
            let values = list.values(desk_table::MOST_CHOICES)?;
            let typed = |value: &String| desk_table::Choice::typed(value, locale);
            Some(Arc::new(desk_table::Choices {
                items: values.iter().map(typed).collect(),
                blank: true,
            }))
        };
        let mut menus = self.menus.borrow_mut();
        menus.entry(&list.name).or_insert_with(read).clone()
    }

    /// A picture, a movie, a sound or a model of the package, with its
    /// path there.
    pub(super) fn file(&self, href: &str) -> Option<(&'a str, &'a Arc<[u8]>)> {
        self.files.get(path_of(href)).copied()
    }
}

impl std::ops::Deref for Source<'_> {
    type Target = odf::TextDocument;

    fn deref(&self) -> &odf::TextDocument {
        self.document
    }
}

/// The language of the text of an ODF document, from its default style,
/// which the numbers of its merged cells are written in; without one, the
/// locale of the system, as [`desk_model::Document::locale`] takes.
pub(super) fn odf_locale(source: &odf::TextDocument) -> Locale {
    // A document of Desk has it in the default paragraph style.
    let standard = source.style(odf::Family::Paragraph, DEFAULT_STYLE);
    let standard = standard.map(|style| &style.properties.text);
    let text = standard
        .filter(|text| text.language.is_some())
        .unwrap_or(&source.default_style.text);
    match text.language.as_deref() {
        Some(language) if !language.is_empty() && !matches!(language, "zxx" | "und") => {
            // With the script, as Serbian in Latin letters (B-043).
            let mut tag = language.to_owned();
            for part in [text.script.as_deref(), text.country.as_deref()]
                .into_iter()
                .flatten()
            {
                tag.push('-');
                tag.push_str(part);
            }
            Locale::from_tag(&tag)
        }
        _ => Locale::system(),
    }
}

/// The font size that a style of an ODF document sets, itself or through
/// its parents, in points.
pub(super) fn odf_font_size(
    source: &Source<'_>,
    family: odf::Family,
    name: Option<&str>,
) -> Option<f64> {
    let mut name = name;
    // The chain is short; the bound keeps a cycle from looping forever.
    for _ in 0..64 {
        let style = source.style(family, name?)?;
        if let Some(size) = style.properties.text.font_size {
            return Some(size.0);
        }
        name = style.parent.as_deref();
    }
    None
}

/// Whether a paragraph style of ODF runs from right to left, by its own
/// `style:writing-mode` or that of the styles it inherits from, then the
/// default style (W071).
pub(super) fn odf_rtl(source: &Source<'_>, name: Option<&str>) -> bool {
    let rtl = |mode: odf::WritingMode| mode == odf::WritingMode::RlTb;
    let mut name = name;
    for _ in 0..64 {
        let Some(style) = name.and_then(|n| source.style(odf::Family::Paragraph, n)) else {
            break;
        };
        if let Some(mode) = style.properties.paragraph.writing_mode {
            return rtl(mode);
        }
        name = style.parent.as_deref();
    }
    source.default_style.paragraph.writing_mode.is_some_and(rtl)
}

/// The attributes of a style of ODF that does not set its direction and
/// inherits one from right to left: its margins, which [`para_attrs`]
/// read from left to right, are on the other sides.
pub(super) fn inherit_direction(
    attrs: &mut ParaAttrs,
    p: &odf::ParagraphProperties,
    inherited_rtl: bool,
) {
    if p.writing_mode.is_none() && inherited_rtl {
        std::mem::swap(&mut attrs.left_indent, &mut attrs.right_indent);
    }
}

/// The size of the text of the default style of an ODF document.
pub(super) fn odf_default_size(source: &Source<'_>) -> f64 {
    odf_font_size(source, odf::Family::Paragraph, Some(DEFAULT_STYLE))
        .or(source.default_style.text.font_size.map(|s| s.0))
        .unwrap_or(CharFormat::default().font_size.to_pt())
}
