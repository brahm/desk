// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The styles of lists, from ODF to the model and back, and where a list starts
//! again.

use std::collections::{HashMap, HashSet};

use desk_model::{
    Document, LIST_LEVELS, LabelFollow, Length, ListLabel, ListLevel, ListStyle, ParaAttrs,
    Paragraph, StyleId,
};
use desk_odf as odf;

use super::export::follow;
use super::formats::{length, odf_color, odf_length, rgba};
use super::source::Source;
use crate::numbers;

/// The size that the raise of a list label is measured against, since
/// ODF raises labels by a percentage of their size and the model by a
/// length: 12 points, the size of the text Pages measures labels for.
const LABEL_RAISE_BASE: f64 = 12.0;

/// The size that the size of a list label that does not scale with the
/// text is a part of, as in the model: 12 points.
const LABEL_FIXED_BASE: f64 = 12.0;

/// The levels of a list style of ODF; the levels it does not set have no
/// label.
pub(super) fn list_levels(style: &odf::ListStyle, source: &Source<'_>) -> [ListLevel; LIST_LEVELS] {
    std::array::from_fn(|index| {
        let Some(level) = style
            .levels
            .iter()
            .find(|l| usize::from(l.level) == index + 1)
        else {
            return ListLevel::new(ListLabel::None, index, Length::ZERO);
        };
        let (label, start) = match &level.label {
            odf::ListLabel::Bullet(c) => (ListLabel::bullet(&c.to_string()), 1),
            odf::ListLabel::Image {
                href,
                height,
                raise,
                ..
            } => {
                let picture = source.file(href).and_then(|(path, bytes)| {
                    crate::picture::picture_of(path, bytes, crate::picture::MAX_SIDE)
                });
                // A picture of its own height does not scale with the
                // text; without the picture, a bullet takes its place.
                let level = match picture {
                    Some(picture) => {
                        let (size, scale) = match (level.relative_size, height) {
                            (Some(percent), _) => (percent, true),
                            (None, Some(height)) => (height.0 / LABEL_FIXED_BASE * 100.0, false),
                            (None, None) => (100.0, true),
                        };
                        ListLevel {
                            label: ListLabel::Image(picture),
                            label_indent: level.space_before.map_or(Length::ZERO, length),
                            text_indent: level.min_label_width.map_or(Length::ZERO, length),
                            size: size.round().clamp(1.0, 1000.0) as u16,
                            scale_with_text: scale,
                            raise: raise.map_or(Length::ZERO, length),
                            followed_by: follow(level.followed_by.as_deref()),
                            ..ListLevel::new(ListLabel::None, index, Length::ZERO)
                        }
                    }
                    None => ListLevel {
                        label: ListLabel::bullet("\u{2022}"),
                        label_indent: level.space_before.map_or(Length::ZERO, length),
                        text_indent: level.min_label_width.map_or(Length::ZERO, length),
                        followed_by: follow(level.followed_by.as_deref()),
                        ..ListLevel::new(ListLabel::None, index, Length::ZERO)
                    },
                };
                return level;
            }
            odf::ListLabel::Number {
                format,
                prefix,
                suffix,
                display_levels,
                start,
            } => {
                let number = (!format.is_empty()).then(|| numbers::from_odf(format));
                let label = match number {
                    Some(format) => ListLabel::Number {
                        format,
                        prefix: prefix.as_str().into(),
                        suffix: suffix.as_str().into(),
                        tiered: *display_levels > 1,
                    },
                    // Without a number, the prefix and the suffix are a
                    // bullet of more than one character.
                    None if prefix.is_empty() && suffix.is_empty() => ListLabel::None,
                    None => ListLabel::bullet(&format!("{prefix}{suffix}")),
                };
                (label, *start)
            }
        };
        // A label of a size of its own, in points, does not scale with the
        // text (LST-03); its size is a part of 12 points.
        let fixed = level
            .text
            .font_size
            .filter(|_| level.relative_size.is_none() && level.text.font_size_percent.is_none());
        let size = match fixed {
            Some(points) => (points.0 / LABEL_FIXED_BASE * 100.0)
                .round()
                .clamp(1.0, 1000.0) as u16,
            None => level
                .relative_size
                .or(level.text.font_size_percent)
                .map_or(100, |p| p.round().clamp(1.0, 1000.0) as u16),
        };
        let raise = match level.text.position {
            Some(odf::TextPosition::Percent(p)) => Length::from_pt(p * LABEL_RAISE_BASE / 100.0),
            _ => Length::ZERO,
        };
        ListLevel {
            label,
            start,
            label_indent: level.space_before.map_or(Length::ZERO, length),
            text_indent: level.min_label_width.map_or(Length::ZERO, length),
            size,
            scale_with_text: fixed.is_none(),
            raise,
            color: level.text.color.map(rgba),
            followed_by: follow(level.followed_by.as_deref()),
        }
    })
}

/// The automatic list styles: those of the items with levels of their own
/// (LST-02), and in a presentation the copies of the list styles.
pub(super) struct ListOverrides {
    /// What their names start with, and no list style of the document.
    pub(super) prefix: String,
    pub(super) names: HashMap<[ListLevel; LIST_LEVELS], String>,
    /// The copy of each list style, which its items name in its place:
    /// LibreOffice shows no label on a slide by a list style of the document
    /// (B-125-text-panes AC-86).
    pub(super) copies: Option<HashMap<StyleId, String>>,
    pub(super) styles: Vec<odf::ListStyle>,
}

impl ListOverrides {
    pub(super) fn new(document: &Document, names: &HashMap<StyleId, String>) -> Self {
        let mut prefix = "LO".to_owned();
        while names.values().any(|name| name.starts_with(&prefix)) {
            prefix.push('O');
        }
        Self {
            prefix,
            names: HashMap::new(),
            copies: document.is_presentation().then(HashMap::new),
            styles: Vec::new(),
        }
    }

    /// The name of the list style of an item.
    pub(super) fn style(
        &mut self,
        style: &ListStyle,
        names: &HashMap<StyleId, String>,
        pictures: &mut Vec<(String, Vec<u8>)>,
    ) -> String {
        let Some(copies) = &self.copies else {
            return names[&style.id].clone();
        };
        if let Some(name) = copies.get(&style.id) {
            return name.clone();
        }
        let name = self.add(style, pictures);
        if let Some(copies) = &mut self.copies {
            copies.insert(style.id, name.clone());
        }
        name
    }

    /// The name of the automatic list style of an item whose level `own`
    /// is its own, made the first time.
    pub(super) fn name(
        &mut self,
        styles: &desk_model::Styles,
        item: &desk_model::ListItem,
        own: Option<std::sync::Arc<ListLevel>>,
        pictures: &mut Vec<(String, Vec<u8>)>,
    ) -> Option<String> {
        let own = own?;
        let style = styles.list(item.style)?;
        let mut levels = (*style.levels).clone();
        levels[usize::from(item.level)] = (*own).clone();
        if let Some(name) = self.names.get(&levels) {
            return Some(name.clone());
        }
        let style = ListStyle {
            levels: levels.clone().into(),
            ..style.clone()
        };
        let name = self.add(&style, pictures);
        self.names.insert(levels, name.clone());
        Some(name)
    }

    /// Adds a list style.
    pub(super) fn add(
        &mut self,
        style: &ListStyle,
        pictures: &mut Vec<(String, Vec<u8>)>,
    ) -> String {
        let name = format!("{}{}", self.prefix, self.styles.len() + 1);
        let mut written = odf_list_style(style, name.clone(), pictures);
        if self.copies.is_some() {
            // LibreOffice shows a label that says no size on a slide at less
            // than half the size of the text.
            for level in &mut written.levels {
                if level.text.font_size.is_none() {
                    level.text.font_size_percent.get_or_insert(100.0);
                }
                if matches!(level.label, odf::ListLabel::Bullet(_)) {
                    level.relative_size = level.text.font_size_percent;
                }
            }
        }
        self.styles.push(written);
        name
    }
}

/// The lists of a text while it is written: which list style each
/// paragraph is an item of, and where each run of neighbors in one list
/// starts.
pub(super) struct StoryLists<'a> {
    pub(super) styles: &'a desk_model::Styles,
    pub(super) items: std::vec::IntoIter<Option<desk_model::ListItem>>,
    pub(super) previous: Option<StyleId>,
    pub(super) listed: HashSet<StyleId>,
}

impl<'a> StoryLists<'a> {
    pub(super) fn new(
        document: &'a Document,
        paragraphs: impl IntoIterator<Item = &'a Paragraph>,
    ) -> Self {
        let styles = document.styles();
        Self {
            styles,
            items: styles.list_items(paragraphs).into_iter(),
            previous: None,
            listed: HashSet::new(),
        }
    }

    /// The list of the next paragraph of the text.
    pub(super) fn member(
        &mut self,
        paragraph: &Paragraph,
        names: &HashMap<StyleId, String>,
        overrides: &mut ListOverrides,
        pictures: &mut Vec<(String, Vec<u8>)>,
    ) -> Option<odf::ListMember> {
        let item = self.items.next().flatten();
        let first = self.previous != item.as_ref().map(|item| item.style);
        self.previous = item.as_ref().map(|item| item.style);
        let item = item?;
        let attrs = paragraph.attrs();
        let start = attrs.list_start.flatten();
        let own = attrs.list_override.clone().flatten();
        let seen = !self.listed.insert(item.style);
        let style = self.styles.list(item.style)?;
        Some(odf::ListMember {
            style: overrides.style(style, names, pictures),
            level: item.level,
            start,
            style_override: overrides.name(self.styles, &item, own, pictures),
            first,
            continues: first && start.is_none() && seen,
            header: attrs.list_header.unwrap_or(false),
        })
    }
}

/// The name of the list style that a paragraph sets over its style, empty
/// for none.
pub(super) fn list_style_name(own: &ParaAttrs, names: &HashMap<StyleId, String>) -> Option<String> {
    own.list_style.map(|list| {
        list.and_then(|id| names.get(&id).cloned())
            .unwrap_or_default()
    })
}

/// A list style of the model as one of ODF.
pub(super) fn odf_list_style(
    style: &ListStyle,
    name: String,
    pictures: &mut Vec<(String, Vec<u8>)>,
) -> odf::ListStyle {
    let display_name = (name != *style.name).then(|| style.name.to_string());
    let levels = style
        .levels
        .iter()
        .enumerate()
        .map(|(index, level)| {
            let number =
                |format: &str, prefix: &str, suffix: &str, tiered: bool| odf::ListLabel::Number {
                    format: format.to_owned(),
                    prefix: prefix.to_owned(),
                    suffix: suffix.to_owned(),
                    // The first level has no other to show, and says it is
                    // tiered with one more than it has.
                    display_levels: if tiered { (index as u8 + 1).max(2) } else { 1 },
                    start: level.start,
                };
            let label = match &level.label {
                ListLabel::None => number("", "", "", false),
                ListLabel::Image(picture) => {
                    let href = match pictures.iter().find(|(_, b)| b == picture.data()) {
                        Some((href, _)) => href.clone(),
                        None => {
                            let href = format!(
                                "Pictures/bullet{}.{}",
                                pictures.len() + 1,
                                picture.format().extension()
                            );
                            pictures.push((href.clone(), picture.data().to_vec()));
                            href
                        }
                    };
                    let height = f64::from(level.size) / 100.0 * LABEL_FIXED_BASE;
                    odf::ListLabel::Image {
                        href,
                        width: Some(odf::Length(height * picture.aspect())),
                        height: Some(odf::Length(height)),
                        raise: (level.raise != Length::ZERO).then(|| odf_length(level.raise)),
                    }
                }
                ListLabel::Bullet(text) => {
                    let mut chars = text.chars();
                    match (chars.next(), chars.next()) {
                        (Some(c), None) => odf::ListLabel::Bullet(c),
                        _ => number("", text, "", false),
                    }
                }
                ListLabel::Number {
                    format,
                    prefix,
                    suffix,
                    tiered,
                } => number(numbers::odf(*format), prefix, suffix, *tiered),
            };
            let sized = level.size != 100 && level.scale_with_text;
            odf::ListLevelStyle {
                level: index as u8 + 1,
                relative_size: match label {
                    odf::ListLabel::Bullet(_) => sized.then_some(f64::from(level.size)),
                    odf::ListLabel::Image { .. } => {
                        level.scale_with_text.then_some(f64::from(level.size))
                    }
                    odf::ListLabel::Number { .. } => None,
                },
                label,
                space_before: Some(odf_length(level.label_indent)),
                min_label_width: Some(odf_length(level.text_indent)),
                followed_by: match level.followed_by {
                    LabelFollow::Tab => None,
                    LabelFollow::Space => Some("space".to_owned()),
                    LabelFollow::Nothing => Some("nothing".to_owned()),
                },
                text: odf::TextProperties {
                    font_size_percent: sized.then_some(f64::from(level.size)),
                    font_size: (!level.scale_with_text)
                        .then(|| odf::Length(f64::from(level.size) / 100.0 * LABEL_FIXED_BASE)),
                    color: level.color.map(odf_color),
                    position: (level.raise != Length::ZERO).then(|| {
                        odf::TextPosition::Percent(level.raise.to_pt() / LABEL_RAISE_BASE * 100.0)
                    }),
                    ..odf::TextProperties::default()
                },
            }
        })
        .collect();
    odf::ListStyle {
        name,
        display_name,
        levels,
    }
}

/// Where the lists of a story start again rather than going on from the
/// list before.
#[derive(Default)]
pub(super) struct ListRestarts {
    /// The list styles that a list was met with.
    pub(super) listed: HashSet<StyleId>,
    /// Whether a header started its list, which the first item after it
    /// starts again as the list would (B-052).
    pub(super) header_first: bool,
}

impl ListRestarts {
    /// Sets the start of the item `member` of `list`, the next of its
    /// story, on its attributes.
    pub(super) fn start(
        &mut self,
        document: &Document,
        list: StyleId,
        member: &odf::ListMember,
        attrs: &mut ParaAttrs,
    ) {
        let first = if member.header {
            self.header_first = member.first;
            false
        } else {
            std::mem::take(&mut self.header_first) || member.first
        };
        let restart = first && !member.continues && self.listed.contains(&list);
        if let Some(start) = member.start.filter(|_| !member.header) {
            attrs.list_start = Some(Some(start));
        } else if restart && let Some(style) = document.styles().list(list) {
            attrs.list_start = Some(Some(style.level(member.level).start));
        }
        if !member.header {
            self.listed.insert(list);
        }
    }
}
