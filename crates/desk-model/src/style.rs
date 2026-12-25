// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Named styles and their inheritance.
//!
//! Styles inherit from a parent of the same family, as in ODF. Resolving
//! the formatting of a run of text goes from the built-in defaults through
//! the chain of the paragraph style, then the chain of the character style,
//! and ends with the attributes set on the run itself.

use std::sync::Arc;

use imbl::OrdMap;

use crate::Length;
use crate::error::ModelError;
use crate::format::{CharAttrs, CharFormat, ParaAttrs, ParaFormat, TabStops};
use crate::id::NodeId;
use crate::list::ListStyle;

/// The most styles in the chain of a style, the style itself and its
/// parents: the filter of ODF stops its own walks at the same depth.
const MAX_STYLE_DEPTH: usize = 64;

/// The identifier of a style. Styles are nodes, so a style keeps its
/// identifier when it is renamed.
pub type StyleId = NodeId;

/// The kind of thing a style applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StyleFamily {
    /// Paragraph styles.
    Paragraph,
    /// Character styles.
    Character,
    /// List styles, which set the bullets, numbers and indents of lists.
    List,
}

/// A paragraph style. It also sets character attributes for the text of
/// the paragraph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParagraphStyle {
    /// The identifier.
    pub id: StyleId,
    /// The name shown to the user.
    pub name: Arc<str>,
    /// The style it inherits from.
    pub parent: Option<StyleId>,
    /// The style of the paragraph that Return starts at the end of a
    /// paragraph with this style. `None` keeps the same style.
    pub next: Option<StyleId>,
    /// The shortcut that applies the style, from 1 for Ctrl+1 to 8 for Ctrl+8
    /// (STY-04).
    pub shortcut: Option<u8>,
    /// The paragraph attributes.
    pub paragraph: ParaAttrs,
    /// The character attributes for the text of the paragraph.
    pub character: CharAttrs,
}

impl ParagraphStyle {
    /// Makes a paragraph style that sets nothing.
    pub fn new(id: StyleId, name: &str) -> Self {
        Self {
            id,
            name: name.into(),
            parent: None,
            next: None,
            shortcut: None,
            paragraph: ParaAttrs::default(),
            character: CharAttrs::default(),
        }
    }
}

/// A character style.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharacterStyle {
    /// The identifier.
    pub id: StyleId,
    /// The name shown to the user.
    pub name: Arc<str>,
    /// The style it inherits from.
    pub parent: Option<StyleId>,
    /// The shortcut that applies the style, from 1 for Ctrl+1 to 8 for Ctrl+8
    /// (STY-04).
    pub shortcut: Option<u8>,
    /// The character attributes.
    pub character: CharAttrs,
}

impl CharacterStyle {
    /// Makes a character style that sets nothing.
    pub fn new(id: StyleId, name: &str) -> Self {
        Self {
            id,
            name: name.into(),
            parent: None,
            shortcut: None,
            character: CharAttrs::default(),
        }
    }
}

/// A style of any family.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Style {
    /// A paragraph style, boxed, as styles of text are much larger than
    /// list styles.
    Paragraph(Box<ParagraphStyle>),
    /// A character style, boxed too.
    Character(Box<CharacterStyle>),
    /// A list style.
    List(ListStyle),
}

impl Style {
    /// The identifier.
    pub fn id(&self) -> StyleId {
        match self {
            Self::Paragraph(style) => style.id,
            Self::Character(style) => style.id,
            Self::List(style) => style.id,
        }
    }

    /// The name shown to the user.
    pub fn name(&self) -> &str {
        match self {
            Self::Paragraph(style) => &style.name,
            Self::Character(style) => &style.name,
            Self::List(style) => &style.name,
        }
    }

    /// The style it inherits from.
    pub fn parent(&self) -> Option<StyleId> {
        match self {
            Self::Paragraph(style) => style.parent,
            Self::Character(style) => style.parent,
            Self::List(_) => None,
        }
    }

    /// The shortcut that applies the style, Ctrl and a digit from 1 to 8.
    pub fn shortcut(&self) -> Option<u8> {
        match self {
            Self::Paragraph(style) => style.shortcut,
            Self::Character(style) => style.shortcut,
            Self::List(style) => style.shortcut,
        }
    }

    /// The same style with another name.
    pub fn with_name(mut self, name: &str) -> Self {
        match &mut self {
            Self::Paragraph(style) => style.name = name.into(),
            Self::Character(style) => style.name = name.into(),
            Self::List(style) => style.name = name.into(),
        }
        self
    }

    /// The same style with another shortcut.
    pub fn with_shortcut(mut self, key: Option<u8>) -> Self {
        match &mut self {
            Self::Paragraph(style) => style.shortcut = key,
            Self::Character(style) => style.shortcut = key,
            Self::List(style) => style.shortcut = key,
        }
        self
    }

    /// The family.
    pub fn family(&self) -> StyleFamily {
        match self {
            Self::Paragraph(_) => StyleFamily::Paragraph,
            Self::Character(_) => StyleFamily::Character,
            Self::List(_) => StyleFamily::List,
        }
    }
}

impl From<ParagraphStyle> for Style {
    fn from(style: ParagraphStyle) -> Self {
        Self::Paragraph(Box::new(style))
    }
}

impl From<Box<ParagraphStyle>> for Style {
    fn from(style: Box<ParagraphStyle>) -> Self {
        Self::Paragraph(style)
    }
}

impl From<ListStyle> for Style {
    fn from(style: ListStyle) -> Self {
        Self::List(style)
    }
}

impl From<CharacterStyle> for Style {
    fn from(style: CharacterStyle) -> Self {
        Self::Character(Box::new(style))
    }
}

impl From<Box<CharacterStyle>> for Style {
    fn from(style: Box<CharacterStyle>) -> Self {
        Self::Character(style)
    }
}

/// The styles of a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Styles {
    styles: OrdMap<StyleId, Style>,
    default_paragraph: StyleId,
    /// The Text Size of Screen View, in thousandths, while the styles
    /// resolve formatting as it shows (PXV-01); never saved.
    screen: Option<u32>,
}

impl Styles {
    /// The styles that differ in another set, by [`crate::story::between`].
    pub(crate) fn between(&self, other: &Self) -> Vec<(StyleId, Option<Style>)> {
        crate::story::between(&self.styles, &other.styles)
    }

    /// Makes a set of styles with only the default paragraph style.
    pub(crate) fn new(default_paragraph: ParagraphStyle) -> Self {
        let id = default_paragraph.id;
        let mut styles = OrdMap::new();
        styles.insert(id, Style::Paragraph(Box::new(default_paragraph)));
        Self {
            styles,
            default_paragraph: id,
            screen: None,
        }
    }

    /// Resolves formatting as Screen View shows it at a Text Size of
    /// `zoom`, 1 for 100%, or as the pages do: see [`screen_font_size`].
    pub fn set_screen(&mut self, zoom: Option<f64>) {
        self.screen = zoom.map(|z| (z * 1000.0).round().max(1.0) as u32);
    }

    /// The paragraph style of new paragraphs, which cannot be removed.
    pub fn default_paragraph(&self) -> StyleId {
        self.default_paragraph
    }

    /// A style by identifier.
    pub fn get(&self, id: StyleId) -> Option<&Style> {
        self.styles.get(&id)
    }

    /// A paragraph style by identifier.
    pub fn paragraph(&self, id: StyleId) -> Option<&ParagraphStyle> {
        match self.get(id) {
            Some(Style::Paragraph(style)) => Some(style),
            _ => None,
        }
    }

    /// A character style by identifier.
    pub fn character(&self, id: StyleId) -> Option<&CharacterStyle> {
        match self.get(id) {
            Some(Style::Character(style)) => Some(style),
            _ => None,
        }
    }

    /// A list style by identifier.
    pub fn list(&self, id: StyleId) -> Option<&ListStyle> {
        match self.get(id) {
            Some(Style::List(style)) => Some(style),
            _ => None,
        }
    }

    /// The first style with this name in a family.
    pub fn by_name(&self, family: StyleFamily, name: &str) -> Option<&Style> {
        self.iter()
            .find(|style| style.family() == family && style.name() == name)
    }

    /// The style that a shortcut applies, from 1 for Ctrl+1 to 8 for Ctrl+8.
    pub fn by_shortcut(&self, key: u8) -> Option<&Style> {
        self.iter().find(|style| style.shortcut() == Some(key))
    }

    /// A name that no style of the family has: the name itself, or the
    /// name followed by the first free number from 2, as "Body 2".
    pub fn unique_name(&self, family: StyleFamily, name: &str) -> String {
        // One pass over the styles: a document may hold thousands that
        // share one name (S-024).
        let mut plain = false;
        let mut taken = std::collections::HashSet::new();
        for style in self.iter().filter(|style| style.family() == family) {
            if style.name() == name {
                plain = true;
            } else if let Some(n) = style
                .name()
                .strip_prefix(name)
                .and_then(|rest| rest.strip_prefix(' '))
                .and_then(|n| n.parse::<u64>().ok())
            {
                taken.insert(n);
            }
        }
        if !plain {
            return name.to_owned();
        }
        let n = (2..).find(|n| !taken.contains(n)).expect("a free number");
        format!("{name} {n}")
    }

    /// All styles, in the order of their identifiers.
    pub fn iter(&self) -> impl Iterator<Item = &Style> {
        self.styles.values()
    }

    /// The number of styles.
    pub fn len(&self) -> usize {
        self.styles.len()
    }

    /// Whether there are no styles. A document always has its default
    /// paragraph style, so this is false for the styles of a document.
    pub fn is_empty(&self) -> bool {
        self.styles.is_empty()
    }

    /// Checks that an identifier names a style of the family.
    pub(crate) fn check_family(&self, id: StyleId, family: StyleFamily) -> Result<(), ModelError> {
        match self.get(id) {
            None => Err(ModelError::UnknownStyle(id)),
            Some(style) if style.family() != family => Err(ModelError::WrongStyleFamily {
                style: id,
                expected: family,
            }),
            Some(_) => Ok(()),
        }
    }

    /// Checks that a style can be added, or replace the style with the
    /// same identifier.
    pub(crate) fn check_put(&self, style: &Style) -> Result<(), ModelError> {
        let id = style.id();
        if let Some(old) = self.get(id)
            && old.family() != style.family()
        {
            return Err(ModelError::WrongStyleFamily {
                style: id,
                expected: old.family(),
            });
        }
        if let Some(key) = style.shortcut()
            && !(1..=8).contains(&key)
        {
            return Err(ModelError::InvalidShortcut(key));
        }
        if let Style::Paragraph(paragraph) = style
            && let Some(next) = paragraph.next
            && next != id
        {
            self.check_family(next, StyleFamily::Paragraph)?;
        }
        if let Style::Paragraph(paragraph) = style
            && let Some(Some(list)) = paragraph.paragraph.list_style
        {
            self.check_family(list, StyleFamily::List)?;
        }
        // Walk up from the new parent: reaching the style itself means the
        // change would make a cycle.
        let mut parent = style.parent();
        let mut steps = 0;
        while let Some(current) = parent {
            if current == id {
                return Err(ModelError::StyleCycle(id));
            }
            self.check_family(current, style.family())?;
            steps += 1;
            if steps > self.styles.len() {
                return Err(ModelError::StyleCycle(id));
            }
            // Each look of the style walks its parents: a document must
            // not make that walk as long as its thousands of styles (S-023).
            if steps >= MAX_STYLE_DEPTH {
                return Err(ModelError::StyleTooDeep(id));
            }
            parent = self.get(current).and_then(Style::parent);
        }
        Ok(())
    }

    /// Whether a style is the parent or the next style of another style.
    pub(crate) fn is_referenced(&self, id: StyleId) -> bool {
        self.iter().any(|style| {
            style.id() != id
                && (style.parent() == Some(id)
                    || matches!(style, Style::Paragraph(p)
                        if p.next == Some(id) || p.paragraph.list_style == Some(Some(id))))
        })
    }

    pub(crate) fn insert(&mut self, style: Style) -> Option<Style> {
        self.styles.insert(style.id(), style)
    }

    /// The styles with the look of a cell of a table as [`CELL_STYLE`], over
    /// the default paragraph style, for its text to resolve by (B-317).
    ///
    /// [`CELL_STYLE`]: crate::CELL_STYLE
    #[must_use]
    pub fn with_cell_look(&self, paragraph: ParaAttrs, character: CharAttrs) -> Self {
        let mut look = ParagraphStyle::new(crate::CELL_STYLE, "");
        look.parent = Some(self.default_paragraph);
        (look.paragraph, look.character) = (paragraph, character);
        let mut styles = self.clone();
        styles.insert(Style::Paragraph(Box::new(look)));
        styles
    }

    /// The attributes that a character style leaves to what is under it, of
    /// those that are there.
    pub(crate) fn beside(&self, id: StyleId, under: &CharAttrs) -> CharAttrs {
        let mut attrs = under.clone();
        for style in self.chain(id) {
            if let Style::Character(style) = style {
                attrs.remove(&style.character);
            }
        }
        attrs
    }

    pub(crate) fn remove(&mut self, id: StyleId) -> Option<Style> {
        self.styles.remove(&id)
    }

    /// The chain of a style, from the style itself up to its root.
    pub(crate) fn chain(&self, id: StyleId) -> impl Iterator<Item = &Style> {
        let mut current = self.get(id);
        let mut steps = 0;
        std::iter::from_fn(move || {
            let style = current?;
            steps += 1;
            // Cycles are refused when styles change; the bound only keeps a
            // bug from looping forever. A style given a new parent may leave
            // those under it deeper than a style may be: they stop there.
            current = if steps > self.styles.len() || steps >= MAX_STYLE_DEPTH {
                None
            } else {
                style.parent().and_then(|parent| self.get(parent))
            };
            Some(style)
        })
    }

    /// Resolves the paragraph formatting of a paragraph with a style and
    /// its own attributes.
    pub fn resolve_paragraph(&self, style: StyleId, direct: &ParaAttrs) -> ParaFormat {
        let mut format = ParaFormat::default();
        let chain: Vec<_> = self.chain(style).collect();
        for style in chain.iter().rev() {
            if let Style::Paragraph(style) = style {
                style.paragraph.apply_to(&mut format);
            }
        }
        direct.apply_to(&mut format);
        // Screen View sets no left indent, and a first line indent of its
        // own, 36 points on the screen whatever the Text Size, when the
        // paragraph has one to the right; a hanging first line starts at
        // the edge with the others (the Mac, steps 19g and 19i of W1). Its
        // tabs go every 36 points on the screen, whatever the stops of the
        // paragraph (step 19h). Its line spacing and space before and
        // after depend on the font, and the text system sets them.
        if let Some(zoom) = self.screen {
            let zoom = f64::from(zoom) / 1000.0;
            format.left_indent = Length::ZERO;
            format.first_line_indent = if format.first_line_indent > Length::ZERO {
                Length::from_pt(SCREEN_TAB / zoom)
            } else {
                Length::ZERO
            };
            format.tab_stops = TabStops::none();
            format.default_tab_interval = Length::from_pt(SCREEN_TAB / zoom);
        }
        format
    }

    /// The Text Size of Screen View while the styles resolve formatting
    /// as it shows, 1 for 100%.
    pub fn screen(&self) -> Option<f64> {
        self.screen.map(|zoom| f64::from(zoom) / 1000.0)
    }

    /// The character formatting of a paragraph style as it prints, also
    /// while the styles resolve formatting as Screen View shows it, which
    /// spaces paragraphs by the font and size of their style (step 19i of
    /// W1).
    pub fn printed_character(&self, style: StyleId) -> CharFormat {
        let mut format = CharFormat::default();
        for style in self.chain(style).collect::<Vec<_>>().iter().rev() {
            if let Style::Paragraph(style) = style {
                style.character.apply_to(&mut format);
            }
        }
        format
    }

    /// Resolves the character formatting of a run of text, from the style
    /// of its paragraph, its character style and its own attributes.
    pub fn resolve_character(
        &self,
        paragraph_style: StyleId,
        character_style: Option<StyleId>,
        direct: &CharAttrs,
    ) -> CharFormat {
        let mut format = CharFormat::default();
        let paragraph: Vec<_> = self.chain(paragraph_style).collect();
        for style in paragraph.iter().rev() {
            if let Style::Paragraph(style) = style {
                style.character.apply_to(&mut format);
            }
        }
        if let Some(id) = character_style {
            let character: Vec<_> = self.chain(id).collect();
            for style in character.iter().rev() {
                if let Style::Character(style) = style {
                    style.character.apply_to(&mut format);
                }
            }
        }
        direct.apply_to(&mut format);
        if self.screen.is_some() {
            format.font_size = Length::from_pt(screen_font_size(format.font_size.to_pt()));
        }
        format
    }
}

/// The size, in points at a Text Size of 100%, at which Screen View of
/// Pages 15.4 shows text of a size: one curve for every font, with a floor
/// of 10 points and a ceiling of 26, measured on the owner's Mac for 23
/// sizes from 4 to 96 points within 0.1 point (step 19g of W1).
pub fn screen_font_size(size: f64) -> f64 {
    match size {
        s if s <= 8.0 => 10.0,
        s if s <= 11.0 => s + 2.0,
        s if s <= 24.0 => 13.0 + (s - 11.0) / 2.0,
        s if s <= 50.0 => 19.5 + (s - 24.0) / 4.0,
        _ => 26.0,
    }
}

/// The distance between the tab stops of Screen View, and its first line
/// indent, in points on the screen (steps 19g and 19h of W1).
const SCREEN_TAB: f64 = 36.0;
