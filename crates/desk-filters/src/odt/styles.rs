// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The styles of a document of ODF as styles of the model.

use std::collections::{HashMap, HashSet};

use desk_model::{
    CharacterStyle, DEFAULT_TAB_INTERVAL, Direction, Document, LIST_LEVELS, ListLevel, ListStyle,
    ParaAttrs, ParagraphStyle, Style, StyleId,
};
use desk_odf as odf;

use super::formats::{char_attrs, para_attrs, shifted, tabs_move_at};
use super::lists::list_levels;
use super::source::{
    DEFAULT_STYLE, Source, inherit_direction, odf_default_size, odf_font_size, odf_rtl,
};
use crate::FilterError;

/// The name of the default paragraph style of a file without a `Standard`
/// style.
const DEFAULT_NAME: &str = "Body";

/// The styles of the model by the names the file gives them.
pub(super) type StyleIds<'a> = HashMap<(odf::Family, &'a str), StyleId>;

/// The styles that a document was given.
pub(super) struct Imported<'a> {
    /// Those that content.xml names.
    pub(super) ids: StyleIds<'a>,
    /// Those that the headers, the footers and the objects of masters name:
    /// both files may give one name to list styles of their own.
    pub(super) master_ids: StyleIds<'a>,
}

/// The names that the styles read so far took.
#[derive(Default)]
struct Names<'a> {
    used: HashSet<(odf::Family, String)>,
    /// The next number to try for a shown name, so that thousands of styles
    /// of one name do not try every number again (S-019, S-024).
    next: HashMap<(odf::Family, &'a str), usize>,
}

impl<'a> Names<'a> {
    /// A name of its own for a style shown as `shown`.
    fn take(&mut self, family: odf::Family, shown: &'a str) -> String {
        let mut name = shown.to_owned();
        let n = self.next.entry((family, shown)).or_insert(2);
        while !self.used.insert((family, name.clone())) {
            name = format!("{shown} {n}");
            *n += 1;
        }
        name
    }
}

/// The key of a style, from the settings.
fn shortcut(source: &Source<'_>, family: odf::Family, name: &str) -> Option<u8> {
    let mut keys = source.style_shortcuts.iter();
    keys.find(|key| key.family == family && key.style == name)
        .map(|key| key.key)
}

/// Gives a new document the styles of a file.
pub(super) fn import_styles<'a>(
    source: &Source<'a>,
    document: &mut Document,
) -> Result<Imported<'a>, FilterError> {
    let default = document.styles().default_paragraph();
    let styles = &source.document.styles;
    let standard = styles
        .iter()
        .find(|s| s.family == odf::Family::Paragraph && s.name == DEFAULT_STYLE);
    let mut names = Names::default();
    // Without a Standard style the default keeps the name of a new
    // document, which no other style may then take.
    if standard.is_none() {
        let family = odf::Family::Paragraph;
        names.used.insert((family, DEFAULT_NAME.to_owned()));
    }
    // Identifiers and names for the common styles first, so that parents
    // and next styles can refer to any of them.
    let mut ids = StyleIds::new();
    let mut shown: HashMap<StyleId, String> = HashMap::new();
    for style in styles {
        let id = if Some(style) == standard {
            default
        } else {
            document.new_id()
        };
        ids.insert((style.family, style.name.as_str()), id);
        shown.insert(id, names.take(style.family, style.shown_name()));
    }
    let (lists, master_lists) = import_lists(source, document, &mut names)?;
    // By name with the other styles, for the lists of every text.
    let family = odf::Family::List;
    ids.extend(lists.into_iter().map(|(name, id)| ((family, name), id)));
    let default_style = default_style(source, &ids, default, standard, &shown);
    import_common(source, document, &ids, default, &shown)?;
    document.put_style(default_style)?;
    let mut master_ids = ids.clone();
    master_ids.extend(
        master_lists
            .into_iter()
            .map(|(name, id)| ((family, name), id)),
    );
    Ok(Imported { ids, master_ids })
}

/// The list styles by the names of a file of the package.
type Lists<'a> = HashMap<&'a str, StyleId>;

/// The automatic list styles that only items override their list with:
/// their levels go on the items.
fn overriding(members: &[&odf::ListMember]) -> HashSet<String> {
    let own: HashSet<&str> = members.iter().map(|m| m.style.as_str()).collect();
    members
        .iter()
        .filter_map(|m| m.style_override.clone())
        .filter(|name| !own.contains(name.as_str()))
        .collect()
}

/// The list styles, which paragraph styles name, those of content.xml and
/// those of styles.xml. Automatic ones take the style with the same levels,
/// or come in as new styles.
fn import_lists<'a>(
    source: &Source<'a>,
    document: &mut Document,
    names: &mut Names<'a>,
) -> Result<(Lists<'a>, Lists<'a>), FilterError> {
    let file = source.document;
    let mut lists = Lists::new();
    let mut master_lists = Lists::new();
    // Those of items that deletions took too (B-068), of notes (B-075) and
    // of objects.
    let content_overriding = overriding(&source.list_members());
    let master_overriding = overriding(&source.master_list_members());
    // The list styles by their levels, the first of each, and the names
    // they hold, so that each style is placed in one look (S-024).
    let mut by_levels: HashMap<[ListLevel; LIST_LEVELS], StyleId> = HashMap::new();
    let mut by_name: HashMap<&str, StyleId> = HashMap::new();
    for style in document.styles().iter() {
        if let Style::List(list) = style {
            names
                .used
                .insert((odf::Family::List, list.name.to_string()));
            by_levels.entry((*list.levels).clone()).or_insert(list.id);
        }
    }
    let content = file.automatic_list_styles.iter();
    let content = content.filter(|s| !content_overriding.contains(&s.name));
    let master = file.master_list_styles.iter();
    let master = master.filter(|s| !master_overriding.contains(&s.name));
    for (automatic, in_master, style) in (file.list_styles.iter().map(|s| (false, false, s)))
        .chain(content.map(|s| (true, false, s)))
        .chain(master.map(|s| (true, true, s)))
    {
        let levels = list_levels(style, source);
        if levels.iter().all(ListLevel::is_plain) {
            continue;
        }
        // The copy of a list style has its name, as others may have its levels.
        let of_name = (style.display_name.as_deref())
            .filter(|_| automatic)
            .and_then(|name| by_name.get(name).copied())
            .filter(|id| {
                document
                    .styles()
                    .list(*id)
                    .is_some_and(|s| *s.levels == levels)
            });
        let same = of_name.or_else(|| by_levels.get(&levels).copied());
        let id = match same {
            Some(id) if automatic => id,
            _ => {
                let base = if automatic {
                    "List"
                } else {
                    style.shown_name()
                };
                let id = document.new_id();
                by_levels.entry(levels.clone()).or_insert(id);
                document.put_style(ListStyle {
                    id,
                    name: names.take(odf::Family::List, base).into(),
                    shortcut: shortcut(source, odf::Family::List, &style.name),
                    levels: levels.into(),
                })?;
                id
            }
        };
        let named = if in_master {
            &mut master_lists
        } else {
            &mut lists
        };
        named.entry(style.name.as_str()).or_insert(id);
        if !automatic {
            by_name.entry(style.shown_name()).or_insert(id);
        }
    }
    Ok((lists, master_lists))
}

/// The list style that a paragraph style names, none for the empty name
/// and for one that the file does not have.
fn list_of(ids: &StyleIds<'_>, name: Option<&str>) -> Option<Option<StyleId>> {
    name.map(|name| ids.get(&(odf::Family::List, name)).copied())
}

/// The default paragraph style: the defaults of the file with those of its
/// `Standard` style over them.
fn default_style(
    source: &Source<'_>,
    ids: &StyleIds<'_>,
    default: StyleId,
    standard: Option<&odf::Style>,
    shown: &HashMap<StyleId, String>,
) -> ParagraphStyle {
    let size = odf_default_size(source);
    let defaults = &source.default_style;
    let mut style = ParagraphStyle::new(default, DEFAULT_NAME);
    style.paragraph = para_attrs(&defaults.paragraph, &defaults.text);
    style.character = char_attrs(source, &defaults.text, size);
    if let Some(standard) = standard {
        let own = &standard.properties;
        style.name = shown[&default].as_str().into();
        style.shortcut = shortcut(source, odf::Family::Paragraph, &standard.name);
        style
            .paragraph
            .merge(&para_attrs(&own.paragraph, &own.text));
        style.character.merge(&char_attrs(source, &own.text, size));
        let next = standard.next.as_deref();
        style.next = next.and_then(|n| ids.get(&(odf::Family::Paragraph, n)).copied());
        if let Some(list) = list_of(ids, standard.list_style.as_deref()) {
            style.paragraph.list_style = Some(list);
        }
    }
    // Desk writes the distance of the default stops even when it is the
    // default of the model, for other programs, which have defaults of
    // their own.
    if style.paragraph.default_tab_interval == Some(DEFAULT_TAB_INTERVAL) {
        style.paragraph.default_tab_interval = None;
    }
    // The way of text that says none, which the export writes beside columns
    // that go the other way (PXV-60).
    if style.paragraph.direction == Some(Direction::LeftToRight) {
        style.paragraph.direction = None;
    }
    style
}

/// The common styles of paragraphs and of letters but the default one.
fn import_common(
    source: &Source<'_>,
    document: &mut Document,
    ids: &StyleIds<'_>,
    default: StyleId,
    shown: &HashMap<StyleId, String>,
) -> Result<(), FilterError> {
    // Twice: without parents and next styles, then with them, dropping a
    // reference that would make a cycle or point to the wrong family.
    for pass in 0..2 {
        for style in &source.styles {
            let id = ids[&(style.family, style.name.as_str())];
            if id == default {
                continue;
            }
            let size = odf_font_size(source, style.family, Some(&style.name))
                .unwrap_or_else(|| odf_default_size(source));
            let link = |name: &Option<String>, family| {
                name.as_deref()
                    .and_then(|n| ids.get(&(family, n)).copied())
                    .filter(|_| pass == 1)
            };
            let own = &style.properties;
            let name = shown[&id].as_str().into();
            let shortcut = shortcut(source, style.family, &style.name);
            let character = char_attrs(source, &own.text, size);
            let mut built: Style = match style.family {
                odf::Family::Paragraph => {
                    let mut paragraph = ParaAttrs {
                        list_style: list_of(ids, style.list_style.as_deref()),
                        ..para_attrs(&own.paragraph, &own.text)
                    };
                    let rtl = odf_rtl(source, style.parent.as_deref());
                    inherit_direction(&mut paragraph, &own.paragraph, rtl);
                    ParagraphStyle {
                        id,
                        name,
                        shortcut,
                        parent: link(&style.parent, odf::Family::Paragraph).or(Some(default)),
                        next: link(&style.next, odf::Family::Paragraph),
                        paragraph,
                        character,
                    }
                    .into()
                }
                odf::Family::Text => CharacterStyle {
                    id,
                    name,
                    shortcut,
                    parent: link(&style.parent, odf::Family::Text),
                    character,
                }
                .into(),
                _ => continue,
            };
            if document.put_style(built.clone()).is_err() {
                match &mut built {
                    Style::Paragraph(p) => {
                        p.parent = Some(default);
                        p.next = None;
                    }
                    Style::Character(c) => c.parent = None,
                    Style::List(_) => {}
                }
                document.put_style(built)?;
            }
        }
    }
    Ok(())
}

/// Moves the tab stops of the paragraph styles, which ODF measures from
/// the indent, to the left edge of the text, where the model does. After
/// those of the paragraphs, which are measured from the indents the styles
/// had as read.
pub(super) fn move_tab_stops(document: &mut Document) -> Result<(), FilterError> {
    let styles = document.styles();
    let moved: Vec<Style> = styles
        .iter()
        .filter_map(|style| {
            let Style::Paragraph(p) = style else {
                return None;
            };
            let resolved = styles.resolve_paragraph(p.id, &ParaAttrs::default());
            tabs_move_at(&p.paragraph, &resolved).then(|| {
                let mut p = p.clone();
                p.paragraph.tab_stops = Some(shifted(&resolved.tab_stops, resolved.left_indent));
                Style::Paragraph(p)
            })
        })
        .collect();
    for style in moved {
        document.put_style(style)?;
    }
    Ok(())
}
