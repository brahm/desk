// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The look of the text: what the selection shares, and the changes of its
//! attributes and styles (TXT-06, STY-01).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use desk_model::table::Area;
use desk_model::{
    CharAttrs, CharFormat, Document, Layout, ModelError, Object, PageSetup, ParaAttrs, ParaFormat,
    Section, Story, StyleFamily, StyleId,
};
use gtk::glib;

use crate::text_nav::{self, Selection, Spot};

use super::handles::is_equation_in_text;
use super::{
    ObjectInfo, PageTemplatesAt, State, TextEditor, at_spot, bookmarks, equations, note_at, tables,
};

/// The ends of the texts that a change left longer or shorter, each with
/// by how many bytes.
type Resized = Vec<(Spot, isize)>;

/// The selection of the same text after such a change.
fn same_text(selection: Selection, resized: &Resized) -> Selection {
    let moved = |spot: Spot| {
        let before = |(end, _): &&(Spot, isize)| end.paragraph == spot.paragraph && *end <= spot;
        let by = resized.iter().filter(before).map(|(_, by)| by).sum();
        Spot::new(spot.paragraph, spot.offset.saturating_add_signed(by))
    };
    Selection {
        anchor: moved(selection.anchor),
        focus: moved(selection.focus),
    }
}

/// The formatting at the selection, resolved through the styles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Format {
    /// The character formatting.
    pub character: CharFormat,
    /// The paragraph formatting.
    pub paragraph: ParaFormat,
    /// The paragraph style.
    pub style: Option<StyleId>,
    /// The list style of the paragraph, when it has one.
    pub list: Option<desk_model::ListStyle>,
    /// The settings of the text of the document.
    pub text_settings: desk_model::TextSettings,
    /// The size and margins of the pages.
    pub setup: PageSetup,
    /// The layout that the selection starts in, or that has the columns of
    /// the box whose text is selected.
    pub layout: Layout,
    /// The width that its columns share, in points: none for a text with no
    /// columns, as that of a header, a note or a cell.
    pub columns_width: Option<f64>,
    /// Whether the lines of the text go from top to bottom, those of the
    /// document or of the box whose text is selected (W071, PXV-41).
    pub vertical: bool,
    /// The room between the box whose text is selected and that text.
    pub inset: Option<desk_model::Length>,
    /// The section that the selection starts in.
    pub section: Section,
    /// Whether that section is the first one of the document.
    pub first_section: bool,
    /// What fills the pages of that section (W098).
    pub background: Option<desk_model::Fill>,
    /// The section whose headers and footers the selection shows, by the
    /// paragraph that starts it, or none for the first one's (EST-16).
    pub headers_section: Option<desk_model::NodeId>,
    /// The headers and footers of the document.
    pub headers: desk_model::HeadersFooters,
    /// The note whose mark is at the cursor, or nearest to it in its
    /// paragraph (EST-13).
    pub note: Option<desk_model::Note>,
    /// Where the text at the cursor links to (EST-25).
    pub link: Option<Arc<str>>,
    /// The names of the bookmarks of the document, in order (EST-26).
    pub bookmarks: Vec<Arc<str>>,
    /// The paragraph styles whose paragraphs a link to a bookmark
    /// suggests (W101).
    pub bookmark_suggestions: Vec<StyleId>,
    /// Which paragraphs the table of contents at the cursor lists, when
    /// the cursor is in one (W100).
    pub toc_scope: Option<desk_model::TocScope>,
    /// The selected objects, when objects are selected (OBJ-21).
    pub object: Option<ObjectInfo>,
    /// Whether the selected objects hold text, which the Text tab of the
    /// Inspector formats (OBJ-13).
    pub object_text: bool,
    /// How the texts of the selected objects start, or each look that parts
    /// of the selected text have, to tell what they do not share (OBJ-13,
    /// B-311).
    pub texts: Vec<TextLook>,
    /// The page templates of a page layout document, in order, and the
    /// template of the page of the selection or in sight (W095).
    pub page_templates: Option<PageTemplatesAt>,
}

impl Format {
    /// Whether the selected text, or the texts of the selected objects,
    /// differ in something of their characters. A shape with no text has
    /// none.
    pub fn characters_differ<T: PartialEq>(&self, of: impl Fn(&CharFormat) -> T) -> bool {
        let texts = self.texts.iter();
        differ(texts.filter_map(|t| t.character.as_ref()).map(of))
    }

    /// Whether the selected paragraphs, or the texts of the selected
    /// objects, differ in something of their paragraphs.
    pub fn paragraphs_differ<T: PartialEq>(&self, of: impl Fn(&TextLook) -> T) -> bool {
        differ(self.texts.iter().map(of))
    }
}

/// Whether some values are not all the same.
pub(crate) fn differ<T: PartialEq>(mut values: impl Iterator<Item = T>) -> bool {
    let first = values.next();
    values.any(|v| Some(v) != first)
}

/// The look of a text: of a part of a paragraph, or of the start of the
/// text of an object.
#[derive(Clone, Debug, PartialEq)]
pub struct TextLook {
    /// The formatting of its characters, if it has text.
    pub character: Option<CharFormat>,
    /// The formatting of its paragraph.
    pub paragraph: ParaFormat,
    /// The list style of that paragraph, when it has one.
    pub list: Option<desk_model::ListStyle>,
}

impl TextLook {
    /// The look of a paragraph, and of characters of it with a style and
    /// attributes.
    fn of(
        document: &Document,
        paragraph: &desk_model::Paragraph,
        character: Option<(Option<StyleId>, &CharAttrs)>,
    ) -> Self {
        let styles = document.styles();
        let format = styles.resolve_paragraph(paragraph.style(), paragraph.attrs());
        Self {
            character: character
                .map(|(style, attrs)| styles.resolve_character(paragraph.style(), style, attrs)),
            list: format.list_style.and_then(|id| styles.list(id)).cloned(),
            paragraph: format,
        }
    }
}

/// The looks of the text in some ranges, each once, in the order of the
/// text. None when nothing is selected.
fn text_looks(document: &Document, ranges: impl Iterator<Item = (Spot, Spot)>) -> Vec<TextLook> {
    let mut looks = Vec::new();
    let mut seen = HashSet::new();
    for (start, end) in ranges.filter(|(start, end)| start != end) {
        let (Ok(from), Ok(to)) = (at_spot(document, start), at_spot(document, end)) else {
            continue;
        };
        let ranges = document.paragraph_ranges(from, to).unwrap_or_default();
        // By its place, as finding each by its id reads the whole text.
        for (index, (_, range)) in (start.paragraph..).zip(ranges) {
            let Some(paragraph) = document.body().get(index) else {
                break;
            };
            // The runs as they stand: a cut copies their text.
            let mut end = 0;
            let mut parts: Vec<_> = (paragraph.runs())
                .filter(|run| {
                    let start = end;
                    end += run.len();
                    start.max(range.start) < end.min(range.end)
                })
                .map(|run| Some((run.style, &run.attrs)))
                .collect();
            if parts.is_empty() {
                parts.push(None);
            }
            for part in parts {
                if seen.insert((paragraph.style(), paragraph.attrs(), part)) {
                    looks.push(TextLook::of(document, paragraph, part));
                }
            }
        }
    }
    looks
}

/// The text of a selected object that the Text tab of the Inspector shows.
struct SelectedText {
    /// The copy of the document with the text of the cells of a table.
    cells: Option<Document>,
    /// The first paragraph, or the one that an equation is in.
    paragraph: desk_model::Paragraph,
    /// Whether it is there, and not only how the first one would be.
    has_text: bool,
    /// The place in the paragraph after the character that says its format.
    at: usize,
}

impl TextEditor {
    /// The formatting at the selection: that of its first character, or
    /// that which text typed at the cursor takes.
    pub fn format(&self) -> Format {
        let page_templates = self.is_page_layout().then(|| PageTemplatesAt {
            names: self.page_template_names(),
            current: self.current_page_template(),
        });
        let edited_template = self.edited_page_template();
        let state = self.state.borrow();
        let document = state.editor.document();
        let (start, end) = state.selection.ordered();
        let Some(body_paragraph) = document.body().get(start.paragraph) else {
            return Format::default();
        };
        // With a shape or a text box selected, the formatting of its text,
        // which the Text tab of the Inspector shows (OBJ-13).
        let texts = Self::object_text_paragraphs(&state);
        // One with text says more than a shape that has none yet.
        let object_text = texts.iter().find(|text| text.has_text).or(texts.first());
        let paragraph = object_text.map_or(body_paragraph, |text| &text.paragraph);
        let at = if let Some(text) = object_text {
            text.at
        } else if start == end || start.offset >= paragraph.len() {
            start.offset
        } else {
            // The character after the start of the selection.
            start.offset + 1
        };
        // The styles of the document, with the look of the table over them
        // for the text of cells.
        let of_text = object_text
            .and_then(|text| text.cells.as_ref())
            .unwrap_or(document);
        let styles = of_text.styles();
        let (style, mut attrs) = of_text.typed_format(paragraph, at);
        if start == end
            && object_text.is_none()
            && let Some(pending) = &state.pending
        {
            attrs.merge(pending);
        }
        let format = styles.resolve_paragraph(paragraph.style(), paragraph.attrs());
        let holder = state.text_object();
        let holder = holder.and_then(|id| Self::main_document(&state).objects().get(id));
        let held = holder.and_then(desk_model::Object::text_box);
        let layout = match held {
            Some(text) => Layout {
                columns: text.columns,
                ..Layout::default()
            },
            None if holder.is_some() => Layout::default(),
            None => document.layout_at(start.paragraph).1,
        };
        let columns_width = match holder {
            Some(object) => Some(object.text_width()),
            None if state.story.is_some() => None,
            None => Some(crate::layout_pane::layout_width(
                document.page_setup(),
                &layout,
            )),
        };
        Format {
            character: styles.resolve_character(paragraph.style(), style, &attrs),
            list: format.list_style.and_then(|id| styles.list(id)).cloned(),
            paragraph: format,
            // A cell with no style of its own has that of its table.
            style: Some(paragraph.style()).filter(|style| *style != desk_model::CELL_STYLE),
            text_settings: document.text_settings().clone(),
            setup: *document.page_setup(),
            layout,
            columns_width,
            vertical: document.page_setup().turns_text()
                || held.is_some_and(|text| text.top_to_bottom),
            inset: held.map(|text| text.inset),
            section: document.section_at(start.paragraph).1,
            first_section: document.section_at(start.paragraph).0.is_none(),
            background: match &edited_template {
                Some(name) => document
                    .page_templates()
                    .get(name)
                    .and_then(|t| t.background.clone()),
                None => document
                    .section_background(document.section_key(start.paragraph))
                    .cloned(),
            },
            headers_section: document.headers_section(start.paragraph),
            headers: document
                .section_headers_footers(document.headers_section(start.paragraph))
                .clone(),
            note: note_at(document, start),
            // The link of the selected objects, or of the text (W102).
            link: self.link_here(),
            bookmarks: bookmarks(document)
                .into_iter()
                .map(|(name, _, _)| name)
                .collect(),
            bookmark_suggestions: document.bookmark_suggestion_styles(),
            toc_scope: object_text
                .is_none()
                .then(|| body_paragraph.attrs().toc_entry.flatten())
                .flatten()
                .filter(|_| state.story.is_none())
                .map(|e| e.scope),
            object: self.shown_info(),
            object_text: state.typed_cell().is_some() || texts.iter().any(|text| text.has_text),
            texts: if texts.is_empty() {
                let ranges = std::iter::once(&state.selection).chain(&state.others);
                text_looks(document, ranges.map(Selection::ordered))
            } else {
                let looks = |text: &SelectedText| {
                    if let Some(cells) = &text.cells {
                        let ends = [cells.start(), cells.end()].map(|at| Spot::of(cells, at));
                        return match ends {
                            [Some(start), Some(end)] => {
                                text_looks(cells, std::iter::once((start, end)))
                            }
                            _ => Vec::new(),
                        };
                    }
                    let (style, attrs) = text.paragraph.format_at(text.at);
                    let character = text.has_text.then_some((style, &attrs));
                    vec![TextLook::of(document, &text.paragraph, character)]
                };
                texts.iter().flat_map(looks).collect()
            },
            page_templates,
        }
    }

    /// The text that each selected object holds, or that an equation is in,
    /// when objects are selected and no text is being edited.
    fn object_text_paragraphs(state: &State) -> Vec<SelectedText> {
        if state.story.is_some() || state.objects.is_empty() {
            return Vec::new();
        }
        let document = state.editor.document();
        let marks = equations::marks(document);
        let of_cells = |id: &desk_model::NodeId| {
            let areas = state.areas_of(document.objects().get(*id)?)?;
            let texts = areas.into_iter().filter_map(|area| {
                let cells = document.with_cells(*id, area)?;
                Some(SelectedText {
                    paragraph: cells.body().get(0)?.clone(),
                    cells: Some(cells),
                    has_text: true,
                    at: 1,
                })
            });
            Some(texts.collect::<Vec<_>>())
        };
        let first = |id: &desk_model::NodeId| {
            let object = document.objects().get(*id)?;
            if let Some(mark) = marks.get(id) {
                return Some(SelectedText {
                    cells: None,
                    paragraph: mark.paragraph(document)?,
                    has_text: true,
                    at: mark.to().offset,
                });
            }
            if !object.holds_text() {
                return None;
            }
            let paragraphs = document.story_paragraphs(Story::TextBox(*id));
            let has_text = !paragraphs.is_empty();
            // A shape with no text: how its first text is set.
            let first = || document.first_paragraph(object, object.id);
            let paragraph = paragraphs.into_iter().next().unwrap_or_else(first);
            Some(SelectedText {
                cells: None,
                at: usize::from(!paragraph.is_empty()),
                paragraph,
                has_text,
            })
        };
        let texts = |id| of_cells(id).unwrap_or_else(|| first(id).into_iter().collect());
        state.objects.iter().flat_map(texts).collect()
    }

    /// Whether the selected objects have text that the Text tab of the
    /// Inspector formats: a text box, a shape with text in it, a table, or
    /// an equation in the line of a text.
    pub fn selected_objects_have_text(&self) -> bool {
        let state = self.state.borrow();
        let document = state.editor.document();
        state.story.is_none()
            && state.objects.iter().any(|id| {
                !document.story_paragraphs(Story::TextBox(*id)).is_empty()
                    || document.objects().get(*id).is_some_and(|object| {
                        is_equation_in_text(object) || state.cells_of(object).is_some()
                    })
            })
    }

    /// The tables selected that are not locked, each with the cells that a
    /// change of the look of the text is for: those selected, or all of them
    /// (B-317-text-of-cells AC-14). None while a text is edited.
    pub(super) fn formatted_cells(&self) -> Vec<(desk_model::NodeId, Area)> {
        let state = self.state.borrow();
        if state.story.is_some() {
            return Vec::new();
        }
        let objects = state.editor.document().objects();
        let selected = state.objects.iter().filter_map(|id| objects.get(*id));
        let cells = |object: &Object| {
            let areas = state.areas_of(object).unwrap_or_default();
            let id = object.id;
            areas.into_iter().map(move |area| (id, area))
        };
        selected.filter(|o| !o.locked).flat_map(cells).collect()
    }

    /// Whether a change of the look of the text is for whole cells, which
    /// take no list (B-317-text-of-cells AC-17).
    pub fn formats_cells(&self) -> bool {
        !self.formatted_cells().is_empty()
    }

    /// Formats the whole text of each selected shape and text box, and the
    /// cells of a table, as the Text tab of the Inspector and the keys do with
    /// objects selected (OBJ-13). False when no object is selected, and the
    /// change is for the text.
    pub(crate) fn format_object_texts(
        &self,
        name: &str,
        change: impl Fn(
            &mut desk_model::Edit,
            desk_model::Position,
            desk_model::Position,
        ) -> Result<(), ModelError>,
    ) -> bool {
        self.change_object_texts(name, false, change)
    }

    /// Changes the whole text of each selected object, as
    /// [`Self::format_object_texts`] does; with `letters`, the letters
    /// themselves of the text of cells and not the look of the cells.
    fn change_object_texts(
        &self,
        name: &str,
        letters: bool,
        change: impl Fn(
            &mut desk_model::Edit,
            desk_model::Position,
            desk_model::Position,
        ) -> Result<(), ModelError>,
    ) -> bool {
        let cells = self.formatted_cells();
        let (heads, marks) = {
            let state = self.state.borrow();
            if state.story.is_some() || state.objects.is_empty() {
                return false;
            }
            let document = state.editor.document();
            let all_heads = document.text_box_heads();
            let of = |id: &desk_model::NodeId| document.objects().get(*id);
            let free = state
                .objects
                .iter()
                .filter(|id| of(id).is_some_and(|object| !object.locked));
            let mut heads: Vec<desk_model::NodeId> = free
                .clone()
                .filter(|id| of(id).is_some_and(desk_model::Object::holds_text))
                .map(|id| all_heads.get(id).copied().unwrap_or(*id))
                .collect();
            heads.dedup();
            let all_marks = equations::marks(document);
            let marks: Vec<equations::Mark> =
                free.filter_map(|id| all_marks.get(id).copied()).collect();
            (heads, marks)
        };
        if !heads.is_empty() || !marks.is_empty() || !cells.is_empty() {
            self.format_edit(name, |edit| {
                for (id, area) in cells {
                    let change = |edit: &mut _, from, to| change(edit, from, to);
                    tables::fitting(edit, id, |edit| match letters {
                        true => edit.change_cell_texts(id, area, change),
                        false => edit.format_cells(id, area, change),
                    })?;
                }
                for head in heads {
                    edit.format_whole_story(Story::TextBox(head), &change)?;
                }
                // An equation in a line is formatted as a character of it.
                for mark in marks {
                    match mark.story {
                        None => change(edit, mark.at, mark.to())?,
                        Some(story) => {
                            edit.edit_story(story, |edit| change(edit, mark.at, mark.to()))?;
                        }
                    }
                }
                Ok(())
            });
        }
        true
    }

    /// Changes the settings of the text of the whole document, as one
    /// action of the history.
    pub fn change_text_settings(
        &self,
        name: &str,
        change: impl FnOnce(&mut desk_model::TextSettings),
    ) {
        let mut settings = self
            .state
            .borrow()
            .editor
            .document()
            .text_settings()
            .clone();
        change(&mut settings);
        self.format_edit(name, move |edit| edit.set_text_settings(settings));
    }

    /// The paragraph styles of the document, in their order, with the names
    /// they show.
    pub fn paragraph_styles(&self) -> Vec<(StyleId, String)> {
        self.styles_of(StyleFamily::Paragraph)
    }

    /// The character styles of the document, in their order, with the names
    /// they show.
    pub fn character_styles(&self) -> Vec<(StyleId, String)> {
        self.styles_of(StyleFamily::Character)
    }

    fn styles_of(&self, family: StyleFamily) -> Vec<(StyleId, String)> {
        let state = self.state.borrow();
        let styles = state.editor.document().styles();
        crate::style_looks::sorted(styles, family)
            .iter()
            .map(|style| (style.id(), crate::style_looks::shown(style)))
            .collect()
    }

    /// Sets character formatting on the selection, as one action of the
    /// history. With nothing selected, the next text typed takes it.
    pub fn set_character_attrs(&self, name: &str, attrs: &CharAttrs) {
        if self.format_object_texts(name, |edit, from, to| {
            edit.set_character_attrs(from, to, attrs)
        }) {
            return;
        }
        let selection = self.selection();
        if selection.is_empty() {
            {
                let mut state = self.state.borrow_mut();
                let pending = state.pending.get_or_insert_with(CharAttrs::default);
                pending.merge(attrs);
                state.typing = false;
            }
            self.selection_changed();
            return;
        }
        self.format_ranges(name, |edit, from, to| {
            edit.set_character_attrs(from, to, attrs)
        });
    }

    /// Changes the formatting of each part of the selected text by what
    /// `change` makes of the one it has, as one action of the history: what
    /// the parts do not share stays (B-311). A part with none is left as it
    /// is. With nothing selected, the next text typed takes the change.
    pub fn change_characters(&self, name: &str, change: impl Fn(&CharFormat) -> Option<CharAttrs>) {
        let of_objects = self.story().is_none() && self.has_selected_objects();
        if self.selection().is_empty() && !of_objects {
            if let Some(attrs) = change(&self.format().character) {
                self.set_character_attrs(name, &attrs);
            }
            return;
        }
        self.format_ranges(name, |edit, from, to| {
            for (paragraph, range) in edit.document().paragraph_ranges(from, to)? {
                let held = edit.document().paragraph(paragraph)?;
                let (style, mut at) = (held.style(), range.start);
                for run in held.slice(range)? {
                    let start = desk_model::Position::new(paragraph, at);
                    at += run.len();
                    let styles = edit.document().styles();
                    let format = styles.resolve_character(style, run.style, &run.attrs);
                    if let Some(attrs) = change(&format) {
                        let end = desk_model::Position::new(paragraph, at);
                        edit.set_character_attrs(start, end, &attrs)?;
                    }
                }
            }
            Ok(())
        });
    }

    /// Changes the selected characters themselves, as one action of the
    /// history, as Edit > Transformations does in Pages 15.4 (W054).
    pub fn change_case(&self, case: desk_model::CaseChange) {
        let name = match case {
            desk_model::CaseChange::Upper => "Make Upper Case",
            desk_model::CaseChange::Lower => "Make Lower Case",
            desk_model::CaseChange::Capitalize => "Capitalize",
            desk_model::CaseChange::FullWidth => "Make Characters Full Width",
            desk_model::CaseChange::HalfWidth => "Make Characters Half Width",
        };
        self.change_letters(name, |edit, from, to| {
            edit.change_case(from, to, case).map(|_| ())
        });
    }

    /// Whether [`Self::change_case`] has something to change in a part of
    /// the selection.
    pub fn case_changes(&self, case: desk_model::CaseChange) -> bool {
        let ranges = self.ranges();
        let state = self.state.borrow();
        let body = state.editor.document().body();
        ranges.iter().any(|(start, end)| {
            (start.paragraph..=end.paragraph).any(|index| {
                let Some(paragraph) = body.get(index) else {
                    return false;
                };
                let text = paragraph.text();
                let from = if index == start.paragraph {
                    start.offset
                } else {
                    0
                };
                let to = if index == end.paragraph {
                    end.offset
                } else {
                    text.len()
                };
                text.get(from..to).is_some_and(|part| case.changes(part))
            })
        })
    }

    /// Makes the quotes of the selection, or of the whole text when
    /// nothing is selected, those of the preferences, straight or curly,
    /// as one action of the history (PXV-08), and with smart quotes two or
    /// three hyphens an em dash. It is what Replace in Selection and
    /// Replace All of the substitutions of macOS do with smart quotes and
    /// dashes for Pages 15.4.
    pub fn convert_quotes(&self) {
        let preferences = crate::preferences::get();
        let (style, dashes) = (preferences.quotes, preferences.smart_dashes);
        let name = "Convert Quotes";
        // Inside a text box with nothing selected, as with a selection:
        // the whole text is that of the body.
        if !self.selection().is_empty() || self.has_selected_objects() || self.story().is_some() {
            self.change_letters(name, |edit, from, to| {
                edit.convert_quotes(from, to, style, dashes)
            });
            return;
        }
        let document = self.state.borrow().editor.snapshot();
        let end = text_nav::document_edge(&document, true);
        self.format_edit(name, move |edit| {
            let document = edit.document();
            let from = at_spot(document, Spot::default())?;
            let to = at_spot(document, end)?;
            edit.convert_quotes(from, to, style, dashes)
        });
    }

    /// Sets paragraph formatting on the paragraphs of the selection.
    pub fn set_paragraph_attrs(&self, name: &str, attrs: &ParaAttrs) {
        self.format_ranges(name, |edit, from, to| {
            edit.set_paragraph_attrs(from, to, attrs)
        });
    }

    /// Changes the formatting of each selected paragraph by what `change`
    /// makes of the one it has, as [`Self::change_characters`] does.
    pub fn change_paragraphs(&self, name: &str, change: impl Fn(&ParaFormat) -> Option<ParaAttrs>) {
        self.format_ranges(name, |edit, from, to| {
            for (id, _) in edit.document().paragraph_ranges(from, to)? {
                let document = edit.document();
                let paragraph = document.paragraph(id)?;
                let styles = document.styles();
                let format = styles.resolve_paragraph(paragraph.style(), paragraph.attrs());
                if let Some(attrs) = change(&format) {
                    let at = desk_model::Position::new(id, 0);
                    edit.set_paragraph_attrs(at, at, &attrs)?;
                }
            }
            Ok(())
        });
    }

    /// Gives the selected paragraphs a direction, mirroring the alignment
    /// of each that changes (W071).
    pub fn set_paragraph_direction(&self, direction: desk_model::Direction) {
        self.format_ranges("Text Direction", move |edit, from, to| {
            edit.set_paragraph_direction(from, to, direction)
        });
    }

    /// The styles of drop caps of the document (PXV-06).
    pub fn drop_cap_styles(&self) -> Vec<desk_model::DropCapStyle> {
        self.state
            .borrow()
            .editor
            .document()
            .drop_cap_styles()
            .to_vec()
    }

    /// The look of the drop cap of the paragraph at the cursor, as a
    /// style would keep it; none when it has none.
    pub fn drop_cap_style(&self) -> Option<desk_model::DropCapStyle> {
        let state = self.state.borrow();
        let document = state.editor.document();
        let at = at_spot(document, state.selection.focus).ok()?;
        document.drop_cap_style_at(at.paragraph)
    }

    /// Gives the paragraphs of the selection the drop cap of a style, and
    /// their first characters its weight and color.
    pub fn apply_drop_cap_style(&self, style: desk_model::DropCapStyle) {
        self.format_ranges("Drop Cap Style", move |edit, from, to| {
            edit.apply_drop_cap_style(from, to, &style)
        });
    }

    /// Sets the styles of drop caps, as one action of the history.
    pub fn set_drop_cap_styles(&self, name: &str, styles: Vec<desk_model::DropCapStyle>) {
        self.format_edit(name, move |edit| edit.set_drop_cap_styles(styles));
    }

    /// Gives the paragraphs of the selection a paragraph style.
    pub fn set_paragraph_style(&self, style: StyleId) {
        if self.style_selected_objects(
            "Paragraph Style",
            desk_model::TextStyling::Paragraph {
                style,
                clean: false,
            },
        ) {
            return;
        }
        self.format_ranges("Paragraph Style", |edit, from, to| {
            edit.apply_paragraph_style(from, to, style)
        });
    }

    /// Whether there is text for a style to act on: that being edited, or
    /// that of the objects selected. A sheet has no text of its own.
    pub fn takes_styles(&self) -> bool {
        !self.is_spreadsheet() || self.story().is_some() || self.has_selected_objects()
    }

    /// Gives the paragraphs of the selection a paragraph style and drops
    /// the formatting and character styles set over it, as a double click
    /// on the style or a style shortcut with Shift does (STY-04, STY-06).
    pub fn set_paragraph_style_clean(&self, style: StyleId) {
        if self.style_selected_objects(
            "Paragraph Style",
            desk_model::TextStyling::Paragraph { style, clean: true },
        ) {
            return;
        }
        self.format_ranges("Paragraph Style", |edit, from, to| {
            edit.set_paragraph_style_clean(from, to, style)
        });
    }

    /// Gives the selected text a character style, or none.
    pub fn set_character_style(&self, style: Option<StyleId>) {
        if self.style_selected_objects(
            "Character Style",
            desk_model::TextStyling::Character {
                style,
                clean: false,
            },
        ) {
            return;
        }
        self.format_ranges("Character Style", |edit, from, to| {
            edit.set_character_style(from, to, style)
        });
    }

    /// Gives all the text of the selected objects a style, when objects
    /// rather than text are selected, as one action (STY-02). Whether
    /// they were.
    fn style_selected_objects(&self, name: &str, styling: desk_model::TextStyling) -> bool {
        if self.story().is_some() || !self.has_selected_objects() {
            return false;
        }
        let info = self.object_info();
        if info.is_some_and(|info| is_equation_in_text(&info.object)) {
            return false;
        }
        let mut cells: HashMap<_, Vec<_>> = HashMap::new();
        for (id, area) in self.formatted_cells() {
            cells.entry(id).or_default().push(area);
        }
        self.arrange_objects(name, |edit, ids| {
            for &id in ids {
                match cells.get(&id) {
                    Some(areas) => tables::fitting(edit, id, |edit| {
                        let mut areas = areas.iter();
                        areas.try_for_each(|area| edit.style_cells(id, *area, styling))
                    })?,
                    None => edit.style_object_text(id, styling)?,
                }
            }
            Ok(None)
        });
        true
    }

    /// Gives the selection a style of either family; with `clean`, the
    /// formatting set over it goes too.
    pub fn apply_style(&self, style: StyleId, clean: bool) {
        let family = self.styles().get(style).map(desk_model::Style::family);
        match family {
            Some(StyleFamily::Paragraph) if clean => self.set_paragraph_style_clean(style),
            Some(StyleFamily::Paragraph) => self.set_paragraph_style(style),
            Some(StyleFamily::Character) if clean => {
                let styling = desk_model::TextStyling::Character {
                    style: Some(style),
                    clean: true,
                };
                if !self.style_selected_objects("Character Style", styling) {
                    self.format_ranges("Character Style", |edit, from, to| {
                        edit.set_character_style(from, to, Some(style))?;
                        edit.clear_character_attrs(from, to)
                    });
                }
            }
            Some(StyleFamily::Character) => self.set_character_style(Some(style)),
            Some(StyleFamily::List) => self.set_list_style(Some(style)),
            None => {}
        }
    }

    /// The list style of the paragraph at the selection, when it is in a
    /// list.
    pub fn list_style(&self) -> Option<StyleId> {
        let format = self.format().paragraph;
        let styles = self.styles();
        format.list_style.filter(|id| {
            styles
                .list(*id)
                .is_some_and(desk_model::ListStyle::has_labels)
        })
    }

    /// Makes the selected paragraphs items of a list style, or takes them
    /// out of their lists (LST-02).
    pub fn set_list_style(&self, style: Option<StyleId>) {
        if self.formats_cells() {
            return;
        }
        self.format_ranges("List Style", |edit, from, to| {
            edit.set_list_style(from, to, style)
        });
    }

    /// The selected ranges: the selection, then those that Select All
    /// Uses added.
    pub(super) fn ranges(&self) -> Vec<(Spot, Spot)> {
        let state = self.state.borrow();
        std::iter::once(&state.selection)
            .chain(&state.others)
            .map(Selection::ordered)
            .collect()
    }

    /// Changes the letters themselves of each selected range, or of the text
    /// of the selected objects and cells, as one action of the history.
    fn change_letters(
        &self,
        name: &str,
        change: impl Fn(
            &mut desk_model::Edit,
            desk_model::Position,
            desk_model::Position,
        ) -> Result<(), ModelError>,
    ) {
        if !self.change_object_texts(name, true, &change) {
            self.format_ranges(name, change);
        }
    }

    /// Changes each selected range as one action of the history.
    pub(super) fn format_ranges(
        &self,
        name: &str,
        change: impl Fn(
            &mut desk_model::Edit,
            desk_model::Position,
            desk_model::Position,
        ) -> Result<(), ModelError>,
    ) {
        if self.format_object_texts(name, &change) {
            return;
        }
        // From the last range to the first, as a change such as Make Upper
        // Case may leave a text longer or shorter than it was.
        let mut ranges = self.ranges();
        ranges.sort_unstable_by(|a, b| b.cmp(a));
        self.format_edit_resizing(name, move |edit| {
            let mut resized = Vec::new();
            for (start, end) in ranges {
                let length = |edit: &desk_model::Edit| {
                    let paragraph = edit.document().body().get(end.paragraph);
                    paragraph.map_or(0, desk_model::Paragraph::len)
                };
                let document = edit.document();
                let from = at_spot(document, start)?;
                let to = at_spot(document, end)?;
                let before = length(edit);
                change(edit, from, to)?;
                resized.push((end, length(edit) as isize - before as isize));
            }
            Ok(resized)
        });
    }

    /// Runs a change of the styles on the selection, as one action of
    /// the history, and gives back its value. A change that the model
    /// refuses, such as a name that another style has, gives the error.
    pub fn style_edit<T>(
        &self,
        name: &str,
        change: impl FnOnce(
            &mut desk_model::Edit,
            desk_model::Position,
            desk_model::Position,
        ) -> Result<T, ModelError>,
    ) -> Result<T, ModelError> {
        let (start, end) = self.selection().ordered();
        let mut value = None;
        self.format_edit_quiet(name, |edit| {
            let document = edit.document();
            let from = at_spot(document, start)?;
            let to = at_spot(document, end)?;
            value = Some(change(edit, from, to)?);
            Ok(())
        })?;
        value.ok_or(ModelError::InvalidText)
    }

    /// Runs a change on the text at the selection, as one action of the
    /// history, and gives back its value, as [`Self::style_edit`] does: with
    /// objects selected, on all the text of the first that has some, or on
    /// the cells of a table.
    pub fn text_edit<T>(
        &self,
        name: &str,
        change: impl FnOnce(
            &mut desk_model::Edit,
            desk_model::Position,
            desk_model::Position,
        ) -> Result<T, ModelError>,
    ) -> Result<T, ModelError> {
        let story = Self::object_story(&self.state.borrow());
        let cells = self.formatted_cells().first().copied();
        let mut value = None;
        let Some(story) = story else {
            let Some((id, area)) = cells else {
                return self.style_edit(name, change);
            };
            self.format_edit_quiet(name, |edit| {
                let changed = |edit: &mut desk_model::Edit| edit.format_cells(id, area, change);
                value = Some(tables::fitting(edit, id, changed)?);
                Ok(())
            })?;
            return value.ok_or(ModelError::InvalidText);
        };
        self.format_edit_quiet(name, |edit| {
            value = Some(edit.edit_story(story, |edit| {
                let (from, to) = (edit.document().start(), edit.document().end());
                change(edit, from, to)
            })?);
            Ok(())
        })?;
        value.ok_or(ModelError::InvalidText)
    }

    /// The text of the first selected object that has some, when objects
    /// are selected and no text is being edited.
    fn object_story(state: &State) -> Option<Story> {
        if state.story.is_some() {
            return None;
        }
        let document = state.editor.document();
        let heads = document.text_box_heads();
        let stories = state
            .objects
            .iter()
            .map(|id| Story::TextBox(heads.get(id).copied().unwrap_or(*id)));
        let mut with_text = stories.filter(|story| !document.story_paragraphs(*story).is_empty());
        with_text.next()
    }

    /// The text of the first selected object that has some, or that of the
    /// cells of a table, as the body of a copy of the document.
    fn object_copy(&self) -> Option<Document> {
        let state = self.state.borrow();
        let document = state.editor.document();
        if let Some(story) = Self::object_story(&state) {
            return Some(document.with_body(document.story_paragraphs(story)));
        }
        let objects = state.objects.iter().filter(|_| state.story.is_none());
        let mut tables = objects.filter_map(|id| {
            let area = state.cells_of(document.objects().get(*id)?)?;
            document.with_cells(*id, area)
        });
        tables.next()
    }

    /// Where the formatting at the selection differs from its styles.
    pub fn overrides(&self) -> desk_model::Overrides {
        if let Some(text) = self.object_copy() {
            return text.overrides(text.start(), text.end()).unwrap_or_default();
        }
        let Some((start, end)) = self.selected_positions() else {
            return desk_model::Overrides::default();
        };
        self.state
            .borrow()
            .editor
            .document()
            .overrides(start, end)
            .unwrap_or_default()
    }

    /// The character style at the selection.
    pub fn character_style(&self) -> Option<StyleId> {
        if let Some(text) = self.object_copy() {
            let first = text.body().get(0)?;
            return first.format_at(usize::from(!first.is_empty())).0;
        }
        let (start, end) = self.selection().ordered();
        let state = self.state.borrow();
        let document = state.editor.document();
        let paragraph = document.body().get(start.paragraph)?;
        let at = if start == end || start.offset >= paragraph.len() {
            start.offset
        } else {
            start.offset + 1
        };
        document.typed_format(paragraph, at).0
    }

    /// Selects every use of a style in the body (STY-09). Returns false
    /// when nothing uses it.
    pub fn select_uses(&self, style: StyleId) -> bool {
        let selections: Vec<Selection> = {
            let state = self.state.borrow();
            let document = state.editor.document();
            document
                .style_uses(style)
                .into_iter()
                .filter_map(|(paragraph, range)| {
                    let start =
                        Spot::of(document, desk_model::Position::new(paragraph, range.start))?;
                    let end = Spot::of(document, desk_model::Position::new(paragraph, range.end))?;
                    Some(Selection {
                        anchor: start,
                        focus: end,
                    })
                })
                .collect()
        };
        let Some((first, rest)) = selections.split_first() else {
            return false;
        };
        self.state.borrow_mut().typing = false;
        self.select(*first);
        self.state.borrow_mut().others = rest.to_vec();
        self.select(*first);
        true
    }

    /// Changes formatting as one action of the history, keeping the
    /// selection.
    pub(super) fn format_edit(
        &self,
        name: &str,
        change: impl FnOnce(&mut desk_model::Edit) -> Result<(), ModelError>,
    ) {
        self.format_edit_resizing(name, |edit| change(edit).map(|()| Vec::new()));
    }

    /// Changes formatting as [`Self::format_edit`] does, with a change that
    /// gives back the ends of the texts that it left longer or shorter,
    /// each with by how many bytes. The same text stays selected.
    fn format_edit_resizing(
        &self,
        name: &str,
        change: impl FnOnce(&mut desk_model::Edit) -> Result<Resized, ModelError>,
    ) {
        if self.refuse_if_locked() {
            return;
        }
        if let Err(error) = self.edit_resizing(name, change) {
            glib::g_warning!("desk", "cannot format: {error}");
        }
    }

    /// Changes formatting as one action of the history, keeping the
    /// selection, and gives back the error of a refused change.
    pub(super) fn format_edit_quiet(
        &self,
        name: &str,
        change: impl FnOnce(&mut desk_model::Edit) -> Result<(), ModelError>,
    ) -> Result<(), ModelError> {
        self.edit_resizing(name, |edit| change(edit).map(|()| Vec::new()))
    }

    /// [`Self::format_edit_resizing`], which gives back the error of a
    /// refused change.
    fn edit_resizing(
        &self,
        name: &str,
        change: impl FnOnce(&mut desk_model::Edit) -> Result<Resized, ModelError>,
    ) -> Result<(), ModelError> {
        let selection = self.selection();
        let depth = self.state.borrow().editor.recorded();
        let result = self.state.borrow_mut().editor.edit(name, |edit| {
            let before = equations::looks(edit.document());
            let resized = change(edit)?;
            equations::follow_text(edit, &before).map(|()| resized)
        });
        self.state.borrow_mut().typing = false;
        match result {
            // Formatting that was there already changes nothing.
            Ok(_) if self.state.borrow().editor.recorded() == depth => {}
            Ok(resized) => {
                let after = same_text(selection, &resized);
                {
                    let mut state = self.state.borrow_mut();
                    for other in &mut state.others {
                        *other = same_text(*other, &resized);
                    }
                    state.record(selection, after);
                    // Another selection would take the other pieces away.
                    state.selection = after;
                }
                self.after_change(after);
            }
            Err(error) => return Err(error),
        }
        Ok(())
    }
}
