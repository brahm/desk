// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Editing in the document area: the cursor and the selection with the
//! pointer and the keyboard, typing through input methods, the clipboard,
//! and Undo and Redo (TXT-03 to TXT-05, DOC-12).
//!
//! Each change runs as a transaction of the model, which Undo takes back,
//! and the document is laid out again.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use desk_layout::DocumentLayout;
use desk_model::{
    CharAttrs, CharFormat, Document, Editor, FIELD_CHARACTER, Field, LINE_BREAK, Layout, Length,
    MarginPlace, ModelError, PageSetup, ParaAttrs, ParaFormat, Section, Start, StyleFamily,
    StyleId,
};
use desk_render::DisplayList;
use gtk::prelude::*;
use gtk::{gdk, glib};

use crate::access::AccessText;
use crate::i18n::tr;
use crate::text_nav::{self, Selection, Spot};
use crate::view::{CommentFlag, DocumentView, WeakView};

mod cell_drag;
mod changes;
mod chart_looks;
mod comments;
pub use changes::ChangeBubble;
pub use comments::{CommentOn, CommentTarget, ReviewItem};
pub use drawing::{DRAWING_WIDTHS, DrawingPick, DrawingTools};
pub(crate) use gallery::{
    BUTTON_INSET as GALLERY_BUTTON_INSET, BUTTON_RADIUS as GALLERY_BUTTON_RADIUS,
};
pub(crate) use model3d::HANDLE_RADIUS as MODEL_HANDLE_RADIUS;
pub(crate) use shape_controls::CONTROL_RADIUS;
mod connections;
mod copies;
mod custom_formats;
mod document_kind;
mod drawing;
mod equations;
mod gallery;
mod guides;
mod mask;
mod media;
mod merge;
mod model3d;
mod navigate;
mod objects;
mod outline;
mod page_templates;
pub(crate) mod paths;
mod pen;
mod placement;
mod player;
mod pointers;
mod points;
mod printing;
mod proxies;
#[cfg(feature = "testing")]
pub mod random;
mod screen;
mod sections;
mod shape_controls;
mod sheets;
mod slider_drag;
mod slides;
mod snaps;
mod speech;
mod stories;
mod surface_comments;
#[cfg(test)]
mod surfaces_test;
mod table_looks;
mod tables;
mod threads;

pub use mask::PICTURE_SIZES;
pub use merge::MergePreview;
pub use navigate::Navigate;
pub(crate) use objects::refresh_contour;
pub use objects::{NewShape, ObjectInfo, ObjectStylesInfo, ShapeToSave};
pub use outline::OutlineRow;
pub use points::PointChange;
pub use sections::has_sections_clip;
pub(crate) use speech::say;
pub use tables::CellSelection;

use desk_model::Story;

/// A break that Insert puts at the cursor (EST-04, EST-08, EST-09,
/// EST-16).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakKind {
    /// The text after it starts a new page.
    Page,
    /// The text after it starts the next column.
    Column,
    /// The text after it starts a new layout, with the columns of the one
    /// it is in.
    Layout,
    /// The text after it starts a new section on a new page.
    Section,
}

/// A field that Insert puts at the cursor (EST-27).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    /// The number of the page.
    PageNumber,
    /// The number of pages.
    PageCount,
    /// Today's date.
    Date,
    /// The name of the file.
    FileName,
}

pub use crate::fields::today;

/// Whether a paragraph is an item of a list: its list style has a label at
/// its level.
fn in_list(document: &Document, paragraph: desk_model::NodeId) -> bool {
    let Ok(paragraph) = document.paragraph(paragraph) else {
        return false;
    };
    let styles = document.styles();
    let format = styles.resolve_paragraph(paragraph.style(), paragraph.attrs());
    format
        .list_style
        .and_then(|id| styles.list(id))
        .is_some_and(|list| list.level(format.list_level).label.is_some())
}

/// Makes the corrections of the word that ends at a position, as typing
/// a space or a punctuation mark after it does (TXT-07), and gives where
/// the position is after them.
fn autocorrect(
    edit: &mut desk_model::Edit,
    at: desk_model::Position,
    options: &desk_model::AutoCorrect,
) -> Result<desk_model::Position, ModelError> {
    let text = edit.document().paragraph(at.paragraph)?.text();
    let Some(correction) = options.correct(text.get(..at.offset).unwrap_or_default()) else {
        return Ok(at);
    };
    let found = desk_model::Found {
        paragraph: at.paragraph,
        index: 0,
        range: correction.range.clone(),
        story: None,
    };
    let end = edit.replace_found(&found, &correction.text)?;
    if let Some(raised) = &correction.superscript {
        let start = correction.range.start;
        edit.set_character_attrs(
            desk_model::Position::new(at.paragraph, start + raised.start),
            desk_model::Position::new(at.paragraph, start + raised.end),
            &CharAttrs {
                baseline: Some(desk_model::Baseline::Superscript),
                ..CharAttrs::default()
            },
        )?;
    }
    Ok(desk_model::Position::new(
        at.paragraph,
        at.offset + end.offset - correction.range.end,
    ))
}

/// Corrects the misspelled word that ends at `at` when the dictionary has
/// one suggestion for it (TXT-07), and returns where `at` moved.
fn accept_single_suggestion(
    edit: &mut desk_model::Edit,
    at: desk_model::Position,
) -> Result<desk_model::Position, ModelError> {
    let document = edit.document();
    let paragraph = document.paragraph(at.paragraph)?;
    let text = paragraph.text();
    let mistakes = crate::spelling::mistakes(document.styles(), paragraph, true, false);
    let Some(mistake) = mistakes.iter().find(|m| m.range.end == at.offset) else {
        return Ok(at);
    };
    let suggestions = mistake.suggestions(&text);
    let [suggestion] = suggestions.as_slice() else {
        return Ok(at);
    };
    let found = desk_model::Found {
        paragraph: at.paragraph,
        index: 0,
        range: mistake.range.clone(),
        story: None,
    };
    let end = edit.replace_found(&found, suggestion)?;
    Ok(desk_model::Position::new(at.paragraph, end.offset))
}

thread_local! {
    /// The text last copied in Desk, with its styles, while the clipboard
    /// still holds that text.
    static COPIED: RefCell<Option<(String, desk_model::Fragment)>> = const { RefCell::new(None) };
}

/// Forgets the text copied, as objects were copied after it.
fn forget_copied_text() {
    COPIED.with(|c| *c.borrow_mut() = None);
}

/// The marks of the notes in the body, by paragraph and offset, in order.
fn note_marks(document: &Document) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (index, paragraph) in document.body().iter().enumerate() {
        let mut offset = 0;
        for run in paragraph.runs() {
            if let Some(Some(Field::NoteMark { note })) = &run.attrs.field
                && document.notes().get(*note).is_some()
            {
                out.push((index, offset));
            }
            offset += run.len();
        }
    }
    out
}

/// The note whose mark is just before a spot in its paragraph, or else
/// the nearest one in the paragraph.
fn note_at(document: &Document, spot: Spot) -> Option<desk_model::Note> {
    let paragraph = document.body().get(spot.paragraph)?;
    let mut offset = 0;
    let mut best: Option<(usize, desk_model::NodeId)> = None;
    for run in paragraph.runs() {
        if let Some(Some(Field::NoteMark { note })) = &run.attrs.field
            && document.notes().get(*note).is_some()
        {
            let end = offset + run.len();
            let distance = if end <= spot.offset {
                spot.offset - end
            } else {
                offset.abs_diff(spot.offset) + 1
            };
            if best.is_none_or(|(d, _)| distance < d) {
                best = Some((distance, *note));
            }
        }
        offset += run.len();
    }
    best.and_then(|(_, note)| document.notes().get(note).cloned())
}

/// The linked text at a spot: the character after it, or else the one
/// before, with the link and the range of the text that shares it.
fn link_at(document: &Document, spot: Spot) -> Option<(Arc<str>, std::ops::Range<usize>)> {
    let paragraph = document.body().get(spot.paragraph)?;
    let mut runs: Vec<(std::ops::Range<usize>, Option<Arc<str>>)> = Vec::new();
    let mut offset = 0;
    for run in paragraph.runs() {
        runs.push((offset..offset + run.len(), run.attrs.link.clone().flatten()));
        offset += run.len();
    }
    let index = runs
        .iter()
        .position(|(r, l)| l.is_some() && r.start <= spot.offset && spot.offset < r.end)
        .or_else(|| {
            runs.iter()
                .position(|(r, l)| l.is_some() && r.end == spot.offset && r.start < r.end)
        })?;
    let link = runs[index].1.clone()?;
    let same = |i: usize| runs[i].1.as_deref() == Some(&*link);
    let mut first = index;
    while first > 0 && same(first - 1) {
        first -= 1;
    }
    let mut last = index;
    while last + 1 < runs.len() && same(last + 1) {
        last += 1;
    }
    Some((link, runs[first].0.start..runs[last].0.end))
}

/// The bookmarks of the body, in order: each name, from the start of its
/// first text to the end of its last.
fn bookmarks(document: &Document) -> Vec<(Arc<str>, Spot, Spot)> {
    let mut out: Vec<(Arc<str>, Spot, Spot)> = Vec::new();
    for (index, paragraph) in document.body().iter().enumerate() {
        let mut offset = 0;
        for run in paragraph.runs() {
            let end = offset + run.len();
            if let Some(Some(name)) = &run.attrs.bookmark {
                match out.iter_mut().find(|(n, _, _)| n == name) {
                    Some(found) => found.2 = Spot::new(index, end),
                    None => out.push((
                        name.clone(),
                        Spot::new(index, offset),
                        Spot::new(index, end),
                    )),
                }
            }
            offset = end;
        }
    }
    out
}

/// The email or web address that the text before the cursor ends with,
/// which Pages makes a link as it is typed (TXT-07): a word that starts
/// with "www." or "http", or an address with "@" and a dot after it.
/// Gives its range, without the punctuation after it, and where it
/// links to.
pub fn typed_address(before: &str) -> Option<(std::ops::Range<usize>, String)> {
    let start = before
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(i, c)| i + c.len_utf8());
    let word = &before[start..];
    let opening = |c: char| matches!(c, '(' | '[' | '{' | '"' | '\'' | '“' | '‘');
    let closing = |c: char| {
        matches!(
            c,
            '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '"' | '\'' | '”' | '’'
        )
    };
    let address = word.trim_start_matches(opening).trim_end_matches(closing);
    let lower = address.to_lowercase();
    let web = ["www.", "http://", "https://"]
        .iter()
        .any(|p| lower.starts_with(p) && lower.len() > p.len());
    let email = address.split_once('@').is_some_and(|(name, domain)| {
        !name.is_empty()
            && !domain.contains('@')
            && domain
                .split_once('.')
                .is_some_and(|(host, top)| !host.is_empty() && !top.is_empty())
    });
    if !(web || email) {
        return None;
    }
    let from = start + (word.len() - word.trim_start_matches(opening).len());
    Some((from..from + address.len(), link_target(address)))
}

/// Makes the address that ends before `at` a link, unless its text links
/// somewhere already (TXT-07).
fn detect_link(edit: &mut desk_model::Edit, at: desk_model::Position) -> Result<(), ModelError> {
    let paragraph = edit.document().paragraph(at.paragraph)?;
    let text = paragraph.text();
    let Some((range, target)) = typed_address(text.get(..at.offset).unwrap_or_default()) else {
        return Ok(());
    };
    let (_, attrs) = paragraph.format_at(range.start + 1);
    if attrs.link.is_some() {
        return Ok(());
    }
    edit.set_link(
        desk_model::Position::new(at.paragraph, range.start),
        desk_model::Position::new(at.paragraph, range.end),
        Some(Arc::from(target)),
    )
}

/// The place a link of the text names as it is typed: a web page when it
/// names no other kind of place.
pub fn link_target(text: &str) -> String {
    let text = text.trim();
    if text.is_empty()
        || text.starts_with('#')
        || text.contains("://")
        || text.starts_with("mailto:")
        || text.starts_with("tel:")
    {
        text.to_owned()
    } else if text.contains('@') && !text.contains(char::is_whitespace) {
        format!("mailto:{text}")
    } else {
        format!("https://{text}")
    }
}

/// What tables of contents list in a document that chose nothing yet:
/// the paragraph styles whose names start with "Heading", in the order of
/// their names, each with the style "TOC" and its name for its entries
/// when there is one.
pub fn default_toc(document: &Document) -> desk_model::TocSettings {
    let styles = document.styles();
    let mut headings: Vec<(String, StyleId)> = styles
        .iter()
        .filter(|s| s.family() == StyleFamily::Paragraph && s.name().starts_with("Heading"))
        .map(|s| (s.name().to_owned(), s.id()))
        .collect();
    headings.sort();
    desk_model::TocSettings {
        levels: headings
            .into_iter()
            .map(|(name, style)| desk_model::TocLevel {
                style,
                entry: styles
                    .by_name(StyleFamily::Paragraph, &format!("TOC {name}"))
                    .map_or(styles.default_paragraph(), |s| s.id()),
                page_number: true,
            })
            .collect(),
        page_links: true,
    }
}

/// The position of the model at a spot.
fn at_spot(document: &Document, spot: Spot) -> Result<desk_model::Position, ModelError> {
    spot.position(document).ok_or(ModelError::IndexOutOfBounds {
        index: spot.paragraph,
        len: document.body().len(),
    })
}

/// The text of a selected object that the Text tab of the Inspector shows.
struct SelectedText {
    /// The first paragraph, or the one that an equation is in.
    paragraph: desk_model::Paragraph,
    /// Whether it is there, and not only how the first one would be.
    has_text: bool,
    /// The place in the paragraph after the character that says its format.
    at: usize,
}

/// The selections before and after each action of the history, with the
/// number that names the action, and the cells to select when it is undone
/// or redone. It keeps as many as the history of the model,
/// [`desk_model::MAX_UNDO`], which drops the oldest beyond that.
#[derive(Debug, Default)]
pub(crate) struct Selections(Vec<Selected>);

/// The selections of an action, as [`Selections`] keeps them.
type Selected = (Selection, Selection, u64, Option<CellSelection>);

impl Selections {
    /// Adds the selections of the last action, and leaves out the oldest
    /// when the history is full.
    fn push(&mut self, entry: Selected) {
        if self.0.len() >= desk_model::MAX_UNDO {
            self.0.remove(0);
        }
        self.0.push(entry);
    }
}

impl std::ops::Deref for Selections {
    type Target = Vec<Selected>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for Selections {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

struct State {
    editor: Editor,
    layout: DocumentLayout,
    /// The comment or change that Previous or Next of the bar of
    /// comments and changes selected last (REV-02).
    reviewed: Option<ReviewItem>,
    /// The comments and changes in their order, for the document they
    /// were found in, which moving the cursor does not find again.
    review_order: std::cell::RefCell<Option<comments::ReviewOrder>>,
    /// Whether the marks of the comments are hidden (NS-0247).
    comments_hidden: bool,
    /// The boxes of the comments on the sheets and the slides themselves.
    surface_comments: Rc<crate::surface_comments::SurfaceComments>,
    selection: Selection,
    /// The distance from the left of the page that Up and Down keep.
    goal: Option<f64>,
    /// The selection before and after each action of the history, so that
    /// Undo and Redo put it back, and a number that names the action.
    undo: Selections,
    redo: Selections,
    /// The number of the next action.
    next_action: u64,
    /// The last action done when the document was saved, or opened.
    saved: Option<u64>,
    /// Whether something outside the history changed since then, as the
    /// lock of the document (W027) or its password (W026).
    changed_outside: bool,
    /// How many times something outside the history changed, so that a
    /// save that ends later knows whether it saw the last change (B-058).
    outside_changes: u64,
    /// Formatting chosen with nothing selected, which the next text typed
    /// at the cursor takes.
    pending: Option<CharAttrs>,
    on_select: Vec<Rc<dyn Fn()>>,
    /// Whether the invisible characters show (INT-10).
    invisibles: bool,
    /// Whether the lines between linked text boxes show (VMI-03).
    connection_lines: bool,
    /// A text box of the thread that changed last (PXV-13).
    changed_thread: Option<desk_model::NodeId>,
    /// The text as screen readers read it.
    access: AccessText,
    on_change: Vec<Rc<dyn Fn()>>,
    /// What to call when the mark of a comment in the margin is clicked
    /// (W149).
    on_comment: Vec<Rc<dyn Fn(desk_model::NodeId)>>,
    /// The text of a word or paragraph that a double or triple click
    /// selected, which a drag then extends by whole words or paragraphs.
    unit: Unit,
    drag_from: Option<Selection>,
    /// A drag of the label of a list item (LST-02, PXV-11).
    item_drag: Option<ItemDrag>,
    /// Selected cells being dragged (TAB-26, PXV-17).
    cell_drag: Option<cell_drag::CellDrag>,
    /// The picture that clicks take colors out of, while Instant Alpha
    /// is on (OBJ-06), and whether a press on it is being dragged.
    alpha_pick: Option<(desk_model::NodeId, bool)>,
    /// The shape being drawn while the pen is on (OBJ-09).
    pen: Option<pen::Pen>,
    /// Drawing, while it is on (W117).
    drawn: Option<drawing::Drawn>,
    /// The tool, the colour and the width of the next line of a drawing.
    drawing_tools: drawing::DrawingTools,
    /// The drawing whose animation is playing.
    playing: Option<drawing::Playing>,
    /// The player of the selected movie or sound (B-124-media).
    player: Option<Rc<player::Player>>,
    /// The movie or the sound that a click is on, which was selected.
    media_click: Option<desk_model::NodeId>,
    /// A drag of an end or the middle of a connection line (OBJ-31).
    connection_drag: Option<connections::ConnectionDrag>,
    /// The shape whose points show to be edited (OBJ-10).
    points_edit: Option<points::PointsEdit>,
    /// The image whose mask shows on the page (OBJ-04).
    mask_edit: Option<mask::MaskEdit>,
    /// The gallery whose image is placed in its frame (B-124-images AC-29).
    image_edit: Option<gallery::ImageEdit>,
    /// The last adjustment of an image: its name, the image, and how many
    /// steps the history had taken. The next move of the same slider is
    /// part of that step when the history has taken no other.
    adjusted: Option<(&'static str, desk_model::NodeId, u64)>,
    /// Whether the last action was typing at the cursor, which the next
    /// letter typed continues as one step of the history.
    typing: bool,
    /// The text that Check Spelling was limited to, by selecting it
    /// first (TXT-10), while it goes through it.
    spelling_scope: Option<(Spot, Spot)>,
    /// More selected ranges, which Select All Uses adds (STY-09). Changes
    /// of formatting apply to them too; moving the cursor drops them.
    others: Vec<Selection>,
    /// Whether a Ctrl-click or the drag after it is adding a range to the
    /// selection, which keeps the others (TXT-03).
    adding: bool,
    /// The name of the file of the document, which a field of the file
    /// name shows when it is inserted (EST-27).
    file_name: String,
    /// The cursor at the end of a word being typed, which the spelling
    /// checker leaves unmarked until the cursor leaves it.
    squiggle_skip: Option<Spot>,
    /// Whether a dead key began a sequence of `TextEditor::compose` that
    /// has not ended (W065).
    composing: bool,
    /// The header, footer or note being edited on the page, while the
    /// editor edits a copy of it (EST-12, EST-13).
    story: Option<stories::StoryMode>,
    /// The document itself while Edit Page Templates edits its templates
    /// as pages (B-078).
    template_pages: Option<page_templates::TemplatePages>,
    /// The objects selected, from back to front, rather than text
    /// (OBJ-21).
    objects: Vec<desk_model::NodeId>,
    /// The shadows last chosen in this document, one of each kind at most,
    /// the last one at the end.
    shadows: Vec<desk_model::ObjectShadow>,
    /// The objects that were last told to a screen reader.
    described: Vec<desk_model::NodeId>,
    /// A drag of objects in progress.
    object_drag: Option<objects::ObjectDrag>,
    /// A drag of the handle that turns a 3D object (W116).
    model_turn: Option<model3d::ModelTurn>,
    /// A drag of a green control of a shape (OBJ-11).
    control_drag: Option<shape_controls::ControlDrag>,
    /// The slider of an interactive chart being dragged (B-084).
    slider_drag: Option<slider_drag::SliderDrag>,
    /// The animation of a 3D model as it plays (W116).
    model_playing: Option<model3d::ModelPlaying>,
    /// A drag that selects the objects in a rectangle (OBJ-21).
    marquee: Option<copies::MarqueeDrag>,
    /// Whether the layout view is on (INT-09).
    show_layout: bool,
    /// A drag of a fixed guide (OBJ-28).
    guide_drag: Option<guides::GuideDrag>,
    /// Which guides show, of the pages and of their templates.
    shown_guides: guides::ShownGuides,
    /// Which objects behind the text a press selects (OBJ-25, EST-21).
    selectable: objects::Selectable,
    /// The guides it snaps to.
    guides: Vec<crate::view::Guide>,
    /// The cells selected in the selected table (TAB-05).
    cells: Option<CellSelection>,
    /// The table whose name is drawn above its reference tabs (T058).
    raised_name: Option<desk_model::NodeId>,
    /// The field that edits the text of a cell.
    cell_editor: Option<tables::CellEditor>,
    /// How wide the text flows in Screen View, in points, and its Text
    /// Size, while it is on (PXV-01).
    screen: Option<(f64, f64)>,
    /// What the editor added to its view, taken off with it.
    attached: Attached,
    /// The data of the record that the merge fields show, while the
    /// preview of a mail merge is on (MAL-04).
    merge_preview: Option<merge::MergePreview>,
    /// The comment and the tracked changes at the cursor that the screen
    /// reader was told of last (W163).
    spoken: speech::Spoken,
}

impl State {
    /// Records an action that entered the history of the editor: the
    /// selection before it and after it, which Undo and Redo put back,
    /// under the number of the next action. Nothing can be redone after a
    /// new action (B-196).
    fn record(&mut self, before: Selection, after: Selection) {
        let action = self.next_action;
        self.next_action += 1;
        let cells = self.cells_selected();
        self.undo.push((before, after, action, cells));
        self.redo.clear();
    }

    /// Ends the last action, for a save: what comes next does not join it.
    /// The document under a story keeps its history, and only the slider
    /// that changed it last forgets it.
    fn end_step(&mut self) {
        self.typing = false;
        self.adjusted = None;
        self.editor.end_step();
    }

    /// The cells selected, of the only object selected.
    fn cells_selected(&self) -> Option<CellSelection> {
        self.cells.filter(|cells| self.objects == [cells.id])
    }

    /// Selects the cells that an action undone or redone was made with, and
    /// keeps in `entry` those selected now for the way back.
    fn swap_cells(&mut self, entry: &mut Selected) {
        let now = self.cells_selected();
        let Some(cells) = std::mem::replace(&mut entry.3, now) else {
            return;
        };
        if self.editor.document().objects().get(cells.id).is_some() {
            self.objects = vec![cells.id];
            self.cells = Some(cells);
        }
    }

    /// Lays out a document as the view shows it: as pages, or in Screen
    /// View.
    fn lay_out(&self, document: &Document) -> DocumentLayout {
        if let Some(filled) = self
            .merge_preview
            .as_ref()
            .and_then(|preview| merge::filled(document, preview))
        {
            return lay_out_in(self.screen, &filled);
        }
        lay_out_in(self.screen, document)
    }
}

/// Lays out a document as pages, or in Screen View as `screen` says.
fn lay_out_in(screen: Option<(f64, f64)>, document: &Document) -> DocumentLayout {
    match screen {
        Some((width, zoom)) => crate::lay_out_screen(document, width, zoom),
        None => crate::lay_out(document),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Unit {
    Character,
    Word,
    Paragraph,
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
    /// The layout that the selection starts in.
    pub layout: Layout,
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
    /// How the texts of the selected objects start, to tell what they do
    /// not share (OBJ-13).
    pub object_texts: Vec<ObjectText>,
    /// The page templates of a page layout document, in order, and the
    /// template of the page of the selection or in sight (W095).
    pub page_templates: Option<PageTemplatesAt>,
}

impl Format {
    /// Whether the texts of the selected objects differ in something of
    /// their characters. A shape with no text has none.
    pub fn characters_differ<T: PartialEq>(&self, of: impl Fn(&CharFormat) -> T) -> bool {
        let texts = self.object_texts.iter();
        differ(texts.filter_map(|t| t.character.as_ref()).map(of))
    }

    /// Whether the texts of the selected objects differ in something of
    /// their paragraphs.
    pub fn paragraphs_differ<T: PartialEq>(&self, of: impl Fn(&ObjectText) -> T) -> bool {
        differ(self.object_texts.iter().map(of))
    }
}

/// Whether some values are not all the same.
pub(crate) fn differ<T: PartialEq>(mut values: impl Iterator<Item = T>) -> bool {
    let first = values.next();
    values.any(|v| Some(v) != first)
}

/// How the text of an object starts.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectText {
    /// The formatting of its first character, if it has text.
    pub character: Option<CharFormat>,
    /// The formatting of its first paragraph.
    pub paragraph: ParaFormat,
    /// The list style of that paragraph, when it has one.
    pub list: Option<desk_model::ListStyle>,
}

/// The page templates of a page layout document, and the template of the
/// page of the selection or in sight (W095).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageTemplatesAt {
    /// The names of the templates, in order.
    pub names: Vec<Arc<str>>,
    /// The template of the page.
    pub current: Option<Arc<str>>,
}

/// A drag of a list item by its label (LST-02, PXV-11).
#[derive(Clone, Copy, Debug)]
struct ItemDrag {
    /// The paragraph of the item.
    paragraph: usize,
    /// Where the drag started across its page.
    from: f64,
    /// Where its label starts, from the left of its column.
    label: f64,
    /// Its level when the drag started.
    level: u8,
    /// The paragraph it goes before, and its level there, once the drag
    /// has moved.
    target: Option<(usize, u8)>,
}

/// The document at a moment, as the history names it, for a save that
/// ends later (B-058).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavePoint {
    last: Option<u64>,
    outside: u64,
}

/// Edits the document of a window.
#[derive(Clone)]
pub struct TextEditor {
    view: DocumentView,
    im: gtk::IMMulticontext,
    /// Composes dead keys and Compose sequences that the input method
    /// leaves alone (see `connect_keyboard`).
    compose: gtk::IMContextSimple,
    state: Rc<RefCell<State>>,
}

/// A text editor that its own signal handlers hold without keeping the
/// window alive.
#[derive(Clone)]
struct WeakEditor {
    view: WeakView,
    im: glib::WeakRef<gtk::IMMulticontext>,
    compose: glib::WeakRef<gtk::IMContextSimple>,
    state: std::rc::Weak<RefCell<State>>,
}

impl WeakEditor {
    fn upgrade(&self) -> Option<TextEditor> {
        Some(TextEditor {
            view: self.view.upgrade()?,
            im: self.im.upgrade()?,
            compose: self.compose.upgrade()?,
            state: self.state.upgrade()?,
        })
    }
}

impl crate::area::AccessPlaces for WeakEditor {
    fn extents(&self, start: u32, end: u32) -> Option<gtk::graphene::Rect> {
        let this = self.upgrade()?;
        let state = this.state.borrow();
        let document = state.editor.document();
        let spot = |offset| state.access.spot_at(document, offset);
        let selection = Selection {
            anchor: spot(start),
            focus: spot(end),
        };
        let mut rects = text_nav::selection_rects(&state.layout, &selection);
        // Where no text is drawn, as at the end of a paragraph, the place
        // of the cursor.
        if rects.is_empty() {
            let at = text_nav::caret(&state.layout, selection.anchor)?;
            rects.push(text_nav::SpanRect {
                page: at.page,
                x0: at.x,
                y0: at.top,
                x1: at.x,
                y1: at.bottom,
            });
        }
        rects
            .iter()
            .filter_map(|r| this.view.to_area_rect(r.page, (r.x0, r.y0), (r.x1, r.y1)))
            .map(|(x, y, width, height)| {
                gtk::graphene::Rect::new(x as f32, y as f32, width as f32, height as f32)
            })
            .reduce(|a, b| a.union(&b))
    }

    fn offset(&self, x: f64, y: f64) -> Option<u32> {
        let this = self.upgrade()?;
        let spot = this.spot_at(x, y)?;
        let state = this.state.borrow();
        Some(state.access.offset_of(state.editor.document(), spot))
    }

    fn select(&self, from: u32, to: u32) -> bool {
        let Some(this) = self.upgrade() else {
            return false;
        };
        let selection = {
            let state = this.state.borrow();
            let document = state.editor.document();
            Selection {
                anchor: state.access.spot_at(document, from),
                focus: state.access.spot_at(document, to),
            }
        };
        if this.has_selected_objects() {
            this.select_objects(Vec::new());
        }
        this.state.borrow_mut().typing = false;
        TextEditor::select(&this, selection);
        true
    }
}

impl TextEditor {
    fn downgrade(&self) -> WeakEditor {
        WeakEditor {
            view: self.view.downgrade(),
            im: self.im.downgrade(),
            compose: self.compose.downgrade(),
            state: Rc::downgrade(&self.state),
        }
    }

    /// Starts editing a document shown in a view.
    pub fn new(view: &DocumentView, document: Document) -> Self {
        let layout = crate::lay_out(&document);
        let im = gtk::IMMulticontext::new();
        let this = Self {
            view: view.clone(),
            im,
            compose: gtk::IMContextSimple::new(),
            state: Rc::new(RefCell::new(State {
                editor: {
                    let mut editor = Editor::new(document);
                    editor.set_signer(signer());
                    editor
                },
                layout,
                reviewed: None,
                review_order: std::cell::RefCell::new(None),
                comments_hidden: false,
                surface_comments: Rc::default(),
                selection: Selection::default(),
                goal: None,
                undo: Selections::default(),
                redo: Selections::default(),
                next_action: 0,
                saved: None,
                changed_outside: false,
                outside_changes: 0,
                on_change: Vec::new(),
                on_comment: Vec::new(),
                unit: Unit::Character,
                drag_from: None,
                item_drag: None,
                cell_drag: None,
                alpha_pick: None,
                pen: None,
                drawn: None,
                drawing_tools: drawing::DrawingTools::default(),
                playing: None,
                player: None,
                media_click: None,
                spoken: speech::Spoken::default(),
                connection_drag: None,
                points_edit: None,
                mask_edit: None,
                image_edit: None,
                adjusted: None,
                typing: false,
                pending: None,
                on_select: Vec::new(),
                invisibles: false,
                connection_lines: false,
                changed_thread: None,
                access: AccessText::default(),
                spelling_scope: None,
                others: Vec::new(),
                adding: false,
                squiggle_skip: None,
                composing: false,
                file_name: String::new(),
                story: None,
                template_pages: None,
                objects: Vec::new(),
                shadows: Vec::new(),
                described: Vec::new(),
                object_drag: None,
                model_turn: None,
                control_drag: None,
                slider_drag: None,
                model_playing: None,
                marquee: None,
                show_layout: false,
                shown_guides: guides::ShownGuides::default(),
                guide_drag: None,
                selectable: objects::Selectable::default(),
                guides: Vec::new(),
                cells: None,
                raised_name: None,
                cell_editor: None,
                screen: None,
                attached: Attached {
                    area: view.area().downgrade(),
                    controllers: Vec::new(),
                    handlers: Vec::new(),
                },
                merge_preview: None,
            })),
        };
        // A presentation or a spreadsheet opened in the place of another
        // starts at its first slide or sheet.
        view.set_alone(false);
        this.show_pages();
        this.update_squiggles();
        this.follow_screen_width();
        this.connect_keyboard();
        this.connect_pointer();
        this.connect_drop();
        this.connect_input_method();
        this.start_blinking();
        this.show_link_addresses();
        this.follow_pointer();
        // What shows over the objects keeps its size at every zoom.
        let weak = this.downgrade();
        view.connect_zoom_changed(move |_| {
            if let Some(this) = weak.upgrade().filter(Self::has_selected_objects) {
                this.show_objects();
            }
        });
        view.access().set_places(Rc::new(this.downgrade()));
        this.follow_objects();
        this.follow_surface_comments();
        this.view.area().grab_focus();
        this
    }

    /// The document as it is now.
    pub fn document(&self) -> Document {
        let state = self.state.borrow();
        // While its templates are edited as pages, the document with
        // them as they are now (B-078).
        if let Some(visit) = &state.template_pages {
            return visit.document_with(Self::main_document(&state));
        }
        match &state.story {
            Some(mode) => mode.main.snapshot(),
            None => state.editor.snapshot(),
        }
    }

    /// Whether this is the same editor as `other`.
    pub fn is(&self, other: &TextEditor) -> bool {
        Rc::ptr_eq(&self.state, &other.state)
    }

    /// The first of [`Self::saved_pages`], for the preview of the file,
    /// drawn from the layout the window has when it can be.
    pub fn saved_first_page(&self) -> Option<DisplayList> {
        if self.editing_page_templates() || self.state.borrow().merge_preview.is_some() {
            return self.saved_pages().into_iter().next();
        }
        let state = self.state.borrow();
        let layout = Self::main_layout(&state);
        layout
            .pages
            .first()
            .map(|page| DisplayList::from_page(layout, page))
    }

    /// The pages as a saved file shows them: without the data of the
    /// preview of a mail merge, which is not in the document (MAL-04).
    pub fn saved_pages(&self) -> Vec<DisplayList> {
        // While the templates are edited, the pages of the document as it
        // is saved, not the templates (B-078).
        if self.editing_page_templates() {
            return DisplayList::pages(&crate::lay_out(&self.document()));
        }
        let state = self.state.borrow();
        if state.merge_preview.is_some() {
            return DisplayList::pages(&crate::lay_out(Self::main_document(&state)));
        }
        DisplayList::pages(Self::main_layout(&state))
    }

    /// The paper and the margins of the pages in sight, which the rulers
    /// show.
    pub fn page_setup(&self) -> desk_model::PageSetup {
        *Self::main_document(&self.state.borrow()).page_setup()
    }

    /// The pages as they are now.
    pub fn pages(&self) -> Vec<DisplayList> {
        let state = self.state.borrow();
        DisplayList::pages(Self::main_layout(&state))
    }

    /// The counts of the document, without the header or note being
    /// edited, for the bottom of the window (DOC-20).
    pub fn main_statistics(&self) -> desk_model::Statistics {
        Self::main_document(&self.state.borrow()).statistics()
    }

    /// Whether the document has changed since it was saved or opened.
    pub fn is_modified(&self) -> bool {
        let state = self.state.borrow();
        let last = match &state.story {
            Some(mode) => state.undo.last().or(mode.undo.last()),
            None => state.undo.last(),
        };
        state.changed_outside || last.map(|a| a.2) != state.saved
    }

    /// Notes that something outside the history changed, as the password
    /// of the document (W026), so that it is saved.
    pub fn note_changed_outside(&self) {
        {
            // Let go before the callbacks, which read the state.
            let mut state = self.state.borrow_mut();
            state.changed_outside = true;
            state.outside_changes += 1;
        }
        self.changed();
    }

    /// Whether the document is locked against editing (W027).
    pub fn is_locked(&self) -> bool {
        self.state.borrow().editor.document().is_locked()
    }

    /// Rings the bell when the document is locked, for an edit that it
    /// refuses (W027), and says whether it is.
    fn refuse_if_locked(&self) -> bool {
        let locked = self.is_locked();
        if locked {
            self.view.area().error_bell();
        }
        locked
    }

    /// Locks the document against editing, or unlocks it (W027): no edit,
    /// Undo or Redo changes it while it is locked. The lock is saved with
    /// the document.
    pub fn set_locked(&self, locked: bool) {
        {
            let mut guard = self.state.borrow_mut();
            let state = &mut *guard;
            state.editor.set_locked(locked);
            if let Some(mode) = state.story.as_mut() {
                mode.main.set_locked(locked);
            }
            if let Some(visit) = state.template_pages.as_mut() {
                visit.set_locked(locked);
            }
            state.changed_outside = true;
            state.outside_changes += 1;
            state.typing = false;
        }
        self.changed();
    }

    /// The document as it is now, for a save that ends later and then
    /// gives it to [`Self::mark_saved_at`] (B-058). The next letter typed,
    /// or the next move of a slider or a drag, starts a new action, so that
    /// what changes while the file is written is not taken as saved.
    pub fn save_point(&self) -> SavePoint {
        let mut state = self.state.borrow_mut();
        state.end_step();
        let last = match &state.story {
            Some(mode) => state.undo.last().or(mode.undo.last()),
            None => state.undo.last(),
        };
        SavePoint {
            last: last.map(|a| a.2),
            outside: state.outside_changes,
        }
    }

    /// Notes that the document as it was at `point` was saved: the
    /// changes made since are still to save.
    pub fn mark_saved_at(&self, point: SavePoint) {
        {
            let mut state = self.state.borrow_mut();
            state.saved = point.last;
            if state.outside_changes == point.outside {
                state.changed_outside = false;
            }
        }
        self.changed();
    }

    /// Notes that the document as it is now was saved. The next letter
    /// typed, or the next move of a slider or a drag, starts a new action,
    /// so that Undo goes back to what was saved.
    pub fn mark_saved(&self) {
        {
            let mut state = self.state.borrow_mut();
            let last = match &state.story {
                Some(mode) => state.undo.last().or(mode.undo.last()),
                None => state.undo.last(),
            };
            state.saved = last.map(|a| a.2);
            state.changed_outside = false;
            state.end_step();
        }
        self.changed();
    }

    /// Whether Undo has something to take back.
    pub fn can_undo(&self) -> bool {
        let state = self.state.borrow();
        state.editor.undo_name().is_some()
            || state
                .story
                .as_ref()
                .is_some_and(|m| m.main.undo_name().is_some())
    }

    /// The name of the change that Undo takes back, if any (DOC-12).
    pub fn undo_name(&self) -> Option<String> {
        let state = self.state.borrow();
        let main = state.story.as_ref().and_then(|m| m.main.undo_name());
        match (state.story.is_some() && state.undo.is_empty(), main) {
            // Nothing left of the visit: Undo goes on in the body.
            (true, Some(main)) => Some(main.to_owned()),
            _ => state.editor.undo_name().map(str::to_owned),
        }
    }

    /// The name of the change that Redo brings back, if any.
    pub fn redo_name(&self) -> Option<String> {
        let state = self.state.borrow();
        state
            .editor
            .redo_name()
            .or_else(|| state.story.as_ref().and_then(|m| m.main.redo_name()))
            .map(str::to_owned)
    }

    /// Whether Redo has something to bring back.
    pub fn can_redo(&self) -> bool {
        let state = self.state.borrow();
        state.editor.redo_name().is_some()
            || state
                .story
                .as_ref()
                .is_some_and(|m| m.main.redo_name().is_some())
    }

    /// Calls `f` after every change of the document.
    pub fn connect_changed(&self, f: impl Fn() + 'static) {
        self.state.borrow_mut().on_change.push(Rc::new(f));
    }

    /// The selection.
    pub fn selection(&self) -> Selection {
        self.state.borrow().selection
    }

    /// Selects the whole document.
    pub fn select_all(&self) {
        // Out of the text, it selects the objects (OBJ-21).
        if self.has_selected_objects() || (self.is_page_layout() && self.story().is_none()) {
            self.select_all_objects();
            return;
        }
        let document = self.state.borrow().editor.snapshot();
        self.select(Selection {
            anchor: Spot::default(),
            focus: text_nav::document_edge(&document, true),
        });
    }

    /// Takes away the selection of text and of objects, the reverse of
    /// Select All: the cursor stays where the selection ended (VMI-01).
    pub fn deselect_all(&self) {
        if self.has_selected_objects() {
            self.select_objects(Vec::new());
            return;
        }
        let focus = self.selection().focus;
        self.select(Selection::cursor(focus));
    }

    /// Shows the emoji and symbols of GTK at the cursor, and types the one
    /// chosen (TXT-05, as Edit ▸ Special Characters in Pages). Accents and
    /// the scripts of Chinese, Japanese and Korean come through the input
    /// methods.
    pub fn special_characters(&self) {
        let caret = {
            let state = self.state.borrow();
            text_nav::caret(&state.layout, state.selection.focus)
        };
        let area = self.view.area();
        let chooser = gtk::EmojiChooser::new();
        chooser.set_parent(area);
        if let Some(caret) = caret
            && let Some((x, y, w, h)) =
                self.view
                    .to_area_rect(caret.page, (caret.x, caret.top), (caret.x, caret.bottom))
        {
            chooser.set_pointing_to(Some(&gdk::Rectangle::new(
                x as i32, y as i32, w as i32, h as i32,
            )));
        }
        let weak = self.downgrade();
        chooser.connect_emoji_picked(move |_, text| {
            if let Some(this) = weak.upgrade() {
                this.replace_selection("Typing", text);
            }
        });
        chooser.connect_closed(|chooser| {
            let chooser = chooser.clone();
            glib::idle_add_local_once(move || chooser.unparent());
        });
        chooser.popup();
    }

    /// The selected text, with paragraphs on lines of their own.
    pub fn selected_text(&self) -> String {
        let state = self.state.borrow();
        let (start, end) = state.selection.ordered();
        let body = state.editor.document().body();
        let mut text = String::new();
        for index in start.paragraph..=end.paragraph {
            let Some(paragraph) = body.get(index) else {
                break;
            };
            let all = paragraph.text();
            let from = if index == start.paragraph {
                start.offset
            } else {
                0
            };
            let to = if index == end.paragraph {
                end.offset
            } else {
                all.len()
            };
            if index > start.paragraph {
                text.push('\n');
            }
            text.push_str(all.get(from..to).unwrap_or_default());
        }
        text
    }

    /// Copies the selection to the clipboard: with its styles for Desk,
    /// with its formatting for the other programs that read it, and as
    /// text alone for the rest (TXT-04).
    pub fn copy(&self) {
        // Cells go as lines of values between tabs, as spreadsheets read
        // them (IOP-19).
        if let Some(text) = self.cells_text() {
            copies::forget_copied_objects();
            self.view.area().clipboard().set_text(&text);
            return;
        }
        if self.has_selected_objects() {
            self.copy_objects();
            return;
        }
        let text = self.selected_text();
        if text.is_empty() {
            return;
        }
        let fragment = {
            let state = self.state.borrow();
            let document = state.editor.document();
            let (start, end) = state.selection.ordered();
            at_spot(document, start)
                .and_then(|a| at_spot(document, end).map(|b| (a, b)))
                .and_then(|(a, b)| document.copy_fragment(a, b))
                .ok()
        };
        let mut contents = vec![gdk::ContentProvider::for_value(&text.to_value())];
        if let Some((fragment, format)) = fragment.as_ref().zip(crate::objects_format()) {
            // The other apps of Desk get the text with its styles (IOP-17,
            // IOP-25).
            match (format.write_text)(fragment) {
                Ok(bytes) => contents.push(gdk::ContentProvider::for_bytes(
                    format.text_type,
                    &gtk::glib::Bytes::from_owned(bytes),
                )),
                Err(error) => {
                    gtk::glib::g_warning!("desk", "cannot copy the styles of the text: {error}");
                }
            }
            // Other programs get it with its formatting, as a word
            // processor or a web browser reads it.
            match (format.write_foreign_text)(fragment) {
                Ok(flavors) => contents.extend(flavors.into_iter().map(|(media_type, bytes)| {
                    gdk::ContentProvider::for_bytes(
                        media_type,
                        &gtk::glib::Bytes::from_owned(bytes),
                    )
                })),
                Err(error) => {
                    gtk::glib::g_warning!(
                        "desk",
                        "cannot copy the formatting of the text: {error}"
                    );
                }
            }
        }
        COPIED.with(|c| *c.borrow_mut() = fragment.map(|f| (text.clone(), f)));
        copies::forget_copied_objects();
        let clipboard = self.view.area().clipboard();
        if contents.len() == 1 {
            clipboard.set_text(&text);
        } else if let Err(error) =
            clipboard.set_content(Some(&gdk::ContentProvider::new_union(&contents)))
        {
            gtk::glib::g_warning!("desk", "cannot copy: {error}");
        }
    }

    /// Copies the selection and deletes it.
    pub fn cut(&self) {
        if self.refuse_if_locked() {
            return;
        }
        if self.selected_cells().is_some() {
            self.copy();
            self.clear_cells(false);
            return;
        }
        if self.has_selected_objects() {
            self.cut_objects();
            return;
        }
        if self.selection().is_empty() {
            return;
        }
        self.copy();
        self.replace_selection("Cut", "");
    }

    /// Inserts the clipboard over the selection: text copied in Desk
    /// keeps its styles, and text from other apps takes the format at the
    /// cursor (TXT-04).
    pub fn paste(&self) {
        if self.refuse_if_locked() {
            return;
        }
        self.paste_keeping_style(true);
    }

    /// Inserts the text of the clipboard over the selection with the
    /// format at the cursor: Paste and Match Style (TXT-04).
    pub fn paste_matching_style(&self) {
        if self.refuse_if_locked() {
            return;
        }
        self.paste_keeping_style(false);
    }

    fn paste_keeping_style(&self, keep: bool) {
        // Into selected cells, from the focused one (IOP-19).
        if self.selected_cells().is_some() {
            // Pictures, shapes and equations go in the focused cell (W106).
            if self.paste_objects_in_cell() {
                return;
            }
            let weak = self.downgrade();
            let clipboard = self.view.area().clipboard();
            gtk::glib::spawn_future_local(async move {
                if let (Some(text), Some(this)) = (clipboard_text(&clipboard).await, weak.upgrade())
                {
                    this.paste_in_cells(&text);
                }
            });
            return;
        }
        if self.paste_objects() {
            return;
        }
        if keep && self.paste_text_of_other_apps() {
            return;
        }
        if self.paste_picture_of_other_programs() {
            return;
        }
        if keep && self.paste_formatted_text_of_other_programs() {
            return;
        }
        let weak = self.downgrade();
        let clipboard = self.view.area().clipboard();
        gtk::glib::spawn_future_local(async move {
            let (Some(text), Some(this)) = (clipboard_text(&clipboard).await, weak.upgrade())
            else {
                return;
            };
            let fragment = keep
                .then(|| {
                    COPIED.with(|c| {
                        c.borrow()
                            .as_ref()
                            .filter(|(copied, _)| copied.as_str() == text.as_str())
                            .map(|(_, f)| f.clone())
                    })
                })
                .flatten();
            match fragment {
                Some(fragment) => this.paste_fragment(&fragment),
                None => this.replace_selection("Paste", &text),
            }
        });
    }

    /// Pastes the text with its styles that another app of Desk put on the
    /// clipboard, when it holds some (IOP-17, IOP-25).
    fn paste_text_of_other_apps(&self) -> bool {
        let clipboard = self.view.area().clipboard();
        let Some(format) = crate::objects_format() else {
            return false;
        };
        if clipboard.is_local() || !clipboard.formats().contain_mime_type(format.text_type) {
            return false;
        }
        let weak = self.downgrade();
        gtk::glib::spawn_future_local(async move {
            let read = async {
                let bytes = clipboard_bytes(&clipboard, format.text_type).await?;
                (format.read_text)(&bytes)
            };
            let fragment = match read.await {
                Ok(fragment) => fragment,
                Err(error) => {
                    gtk::glib::g_warning!("desk", "cannot paste the text: {error}");
                    return;
                }
            };
            if let Some(this) = weak.upgrade() {
                this.paste_fragment(&fragment);
            }
        });
        true
    }

    /// Pastes the formatted text that another program put on the
    /// clipboard, as LibreOffice and web browsers do, with its emphasis,
    /// sizes, colors and links (TXT-04).
    fn paste_formatted_text_of_other_programs(&self) -> bool {
        let clipboard = self.view.area().clipboard();
        let Some(format) = crate::objects_format() else {
            return false;
        };
        if clipboard.is_local() {
            return false;
        }
        let formats = clipboard.formats();
        let Some(&media_type) = format
            .foreign_text_types
            .iter()
            .find(|t| formats.contain_mime_type(t))
        else {
            return false;
        };
        let weak = self.downgrade();
        gtk::glib::spawn_future_local(async move {
            let fragment = match clipboard_bytes(&clipboard, media_type).await {
                Ok(bytes) => (format.read_foreign_text)(media_type, &bytes),
                Err(error) => Err(error),
            };
            match fragment {
                Ok(fragment) if !fragment.text().is_empty() => {
                    if let Some(this) = weak.upgrade() {
                        this.paste_fragment(&fragment);
                    }
                }
                // Nothing to read: the text alone. The editor is not held
                // while it is read.
                _ => {
                    if let Some(text) = clipboard_text(&clipboard).await
                        && let Some(this) = weak.upgrade()
                    {
                        this.replace_selection("Paste", &text);
                    }
                }
            }
        });
        true
    }

    /// Pastes the picture that another program put on the clipboard with
    /// no text, in the line of the text at the cursor (TXT-04).
    fn paste_picture_of_other_programs(&self) -> bool {
        let clipboard = self.view.area().clipboard();
        let formats = clipboard.formats();
        if clipboard.is_local()
            || !formats.contains_type(gdk::Texture::static_type())
            || text_type(formats.mime_types().iter().map(|t| t.as_str())).is_some()
        {
            return false;
        }
        // PNG or JPEG, which a document keeps as they are read: of other
        // kinds, some decoders make all the pixels before the size can be
        // checked (second review of RV batch 5).
        let Some(media_type) = ["image/png", "image/jpeg"]
            .into_iter()
            .find(|t| formats.contain_mime_type(t))
        else {
            return false;
        };
        let weak = self.downgrade();
        gtk::glib::spawn_future_local(async move {
            // Read with a bound, refused by the size its header gives, and
            // decoded once to check it away from the thread of the window.
            let picture = match clipboard_bytes(&clipboard, media_type).await {
                Ok(bytes) => match picture_of_image(&bytes, MAX_PASTED_PIXELS) {
                    Ok(picture) => {
                        let checked = picture.clone();
                        match gtk::gio::spawn_blocking(move || {
                            desk_render::picture_surface(&checked).is_some()
                        })
                        .await
                        {
                            Ok(true) => Ok(picture),
                            _ => Err("cannot decode the picture".to_string()),
                        }
                    }
                    Err(error) => Err(error),
                },
                Err(error) => Err(error),
            };
            let Some(this) = weak.upgrade() else { return };
            match picture {
                Ok(picture) => this.insert_picture_in_line(picture),
                Err(error) => {
                    gtk::glib::g_warning!("desk", "cannot paste the picture: {error}");
                    this.view.area().error_bell();
                }
            }
        });
        true
    }

    /// Replaces the selection with text copied with its styles.
    fn paste_fragment(&self, fragment: &desk_model::Fragment) {
        let before = self.selection();
        let (start, end) = before.ordered();
        if self.toc_refuses(start, end) {
            return;
        }
        let result = self.state.borrow_mut().editor.edit("Paste", |edit| {
            let from = at_spot(edit.document(), start)?;
            let to = at_spot(edit.document(), end)?;
            let at = if start == end {
                from
            } else {
                edit.delete(from, to)?
            };
            let named = crate::objects_format().is_none_or(|f| f.named_styles);
            let after = if named {
                edit.paste_fragment(at, fragment)?
            } else {
                edit.paste_fragment_resolved(at, fragment)?
            };
            Ok(Spot::of(edit.document(), after))
        });
        self.finish_edit(before, result);
    }

    /// Undoes the last action.
    pub fn undo(&self) {
        if self.refuse_if_locked() {
            return;
        }
        self.state.borrow_mut().typing = false;
        if self.story().is_some() && self.state.borrow().undo.is_empty() {
            // Nothing left of the visit: Undo goes on in the body.
            self.leave_story(None);
        }
        let surfaces = self.surfaces_drawn();
        let restored = {
            let mut state = self.state.borrow_mut();
            match state.editor.undo() {
                Ok(true) => state.undo.pop().map(|mut entry| {
                    state.swap_cells(&mut entry);
                    state.redo.push(entry);
                    entry.0
                }),
                _ => None,
            }
        };
        if let Some(selection) = restored {
            self.after_change(selection);
            self.show_changed_surface(&surfaces);
        }
    }

    /// Redoes the last undone action.
    pub fn redo(&self) {
        if self.refuse_if_locked() {
            return;
        }
        self.state.borrow_mut().typing = false;
        if self.story().is_some() && self.state.borrow().redo.is_empty() {
            self.leave_story(None);
        }
        let surfaces = self.surfaces_drawn();
        let restored = {
            let mut state = self.state.borrow_mut();
            match state.editor.redo() {
                Ok(true) => state.redo.pop().map(|mut entry| {
                    state.swap_cells(&mut entry);
                    state.undo.push(entry);
                    entry.1
                }),
                _ => None,
            }
        };
        if let Some(selection) = restored {
            self.after_change(selection);
            self.show_changed_surface(&surfaces);
        }
    }

    /// Replaces the selection with text, as one action of the history.
    pub fn replace_selection(&self, name: &str, text: &str) {
        if self.refuse_if_locked() {
            return;
        }
        let before = self.selection();
        let (start, end) = before.ordered();
        if self.toc_refuses(start, end) {
            return;
        }
        let typing = name == "Typing" && start == end;
        // An edit that changes nothing enters no history, joined or not.
        let recorded = self.state.borrow().editor.recorded();
        let result = {
            let mut state = self.state.borrow_mut();
            let continuing = typing && state.typing;
            let pending = if start == end {
                state.pending.take()
            } else {
                None
            };
            let preferences = crate::preferences::get();
            let edits = |edit: &mut desk_model::Edit| {
                let document = edit.document();
                let from = at_spot(document, start)?;
                let to = at_spot(document, end)?;
                let at = if start == end {
                    from
                } else {
                    edit.delete(from, to)?
                };
                let mut chars = text.chars();
                let typed = match (chars.next(), chars.next()) {
                    (Some(c), None) if name == "Typing" => Some(c),
                    _ => None,
                };
                let before = edit.document().paragraph(at.paragraph)?.text();
                let before = before.get(..at.offset).unwrap_or_default();
                // Smart quotes and dashes (TXT-06, PXV-08).
                let mut at = at;
                let quoted;
                let text = match typed {
                    Some(c @ ('"' | '\'')) if preferences.smart_quotes => {
                        quoted = preferences.quotes.smart_quote(before, c).to_string();
                        quoted.as_str()
                    }
                    Some(c) if preferences.smart_quotes && desk_model::smart_dash(before, c) => {
                        let hyphen = desk_model::Position::new(at.paragraph, at.offset - 1);
                        at = edit.delete(hyphen, at)?;
                        "\u{2014}"
                    }
                    _ => text,
                };
                let after = edit.insert_text(at, text)?;
                if let Some(pending) = &pending {
                    edit.set_character_attrs(at, after, pending)?;
                }
                // The corrections of the word that the character ends
                // (TXT-07).
                if let Some(c) = typed
                    && c.is_whitespace()
                    && preferences.detect_links
                {
                    detect_link(edit, at)?;
                }
                // The corrections of the word come after, as an action of
                // their own (PXV-07).
                let word_end = typed.filter(|&c| desk_model::ends_word(c)).map(|_| at);
                Ok((Spot::of(edit.document(), after), word_end))
            };
            if continuing {
                state.editor.edit_continuing(name, edits)
            } else {
                state.editor.edit(name, edits).map(|spot| (spot, false))
            }
        };
        let (result, word_end) = match result {
            Ok(((spot, word_end), joined)) => (Ok((spot, joined)), word_end),
            Err(error) => (Err(error), None),
        };
        match result {
            // The letter joins the typing before it: Undo goes back to
            // where that started.
            Ok((Some(spot), true)) => {
                let after = Selection::cursor(spot);
                if let Some(last) = self.state.borrow_mut().undo.last_mut() {
                    last.1 = after;
                }
                self.after_change(after);
            }
            Ok((spot, false)) => {
                let entered = self.state.borrow().editor.recorded() > recorded;
                self.finish_edit(before, Ok(spot.filter(|_| entered)));
            }
            Ok((None, true)) => {}
            Err(error) => self.finish_edit(before, Err(error)),
        }
        if let Some(at) = word_end {
            self.correct_word(at);
        }
        self.state.borrow_mut().typing = typing;
    }

    /// Makes the corrections of the word that ends at a position, after
    /// the character that ends it was typed, as an action of its own: as
    /// in Pages '09 and 15.4, the first Undo brings back what was typed,
    /// as "1/2 " for "½ ", and the next one takes back the typing (TXT-07,
    /// PXV-07).
    fn correct_word(&self, at: desk_model::Position) {
        let before = self.selection();
        let result = {
            let mut state = self.state.borrow_mut();
            let preferences = crate::preferences::get();
            let depth = state.editor.recorded();
            let corrected = state.editor.edit("Replace", |edit| {
                let typed_end = desk_model::Position::new(at.paragraph, at.offset);
                let cursor = at_spot(edit.document(), before.focus)?;
                let mut corrected = autocorrect(edit, typed_end, &preferences.autocorrect)?;
                if preferences.accept_single_suggestion {
                    corrected = accept_single_suggestion(edit, corrected)?;
                }
                let mut after = cursor;
                if after.paragraph == at.paragraph && after.offset >= at.offset {
                    after.offset = after.offset + corrected.offset - at.offset;
                }
                Ok(Spot::of(edit.document(), after))
            });
            match corrected {
                Ok(spot) if state.editor.recorded() > depth => Ok(spot),
                Ok(_) => return,
                Err(error) => Err(error),
            }
        };
        self.finish_edit(before, result);
    }

    /// Deletes the selection, or what a key deletes next to the cursor.
    fn delete(&self, forward: bool, word: bool) {
        let before = self.selection();
        let (start, end) = if before.is_empty() {
            let document = self.state.borrow().editor.snapshot();
            // From where the cursor shows, past text the view hides
            // (REV-04).
            let from = text_nav::skip_hidden(&document, before.focus, forward);
            let other = if word {
                text_nav::move_word(&document, from, forward)
            } else {
                text_nav::move_char(&document, from, forward)
            };
            if other == from {
                return;
            }
            Selection {
                anchor: from,
                focus: other,
            }
            .ordered()
        } else {
            before.ordered()
        };
        if self.toc_refuses(start, end) {
            return;
        }
        let result = {
            let mut state = self.state.borrow_mut();
            state.editor.edit("Delete", |edit| {
                let document = edit.document();
                let from = at_spot(document, start)?;
                let to = at_spot(document, end)?;
                // Tracked, the Delete key goes past the text it deletes,
                // which stays (W148).
                let at = if forward && before.is_empty() {
                    edit.delete_forward(from, to)?
                } else {
                    edit.delete(from, to)?
                };
                Ok(Spot::of(edit.document(), at))
            })
        };
        self.finish_edit(before, result);
    }

    /// Splits the paragraph at the cursor, as Return does. A paragraph
    /// that starts with a marker such as "1. " becomes an item of a list
    /// first, when automatic lists are on (LST-01), and Return in an
    /// empty item ends the list instead (LST-02).
    fn split(&self) {
        let before = self.selection();
        let (start, end) = before.ordered();
        if self.toc_refuses(start, end) {
            return;
        }
        let preferences = crate::preferences::get();
        let automatic = preferences.automatic_lists;
        let result = {
            let mut state = self.state.borrow_mut();
            state.editor.edit("Typing", |edit| {
                let document = edit.document();
                let from = at_spot(document, start)?;
                let to = at_spot(document, end)?;
                if start == end && in_list(document, from.paragraph) {
                    let paragraph = document.paragraph(from.paragraph)?;
                    if paragraph.is_empty() {
                        edit.set_list_style(from, from, None)?;
                        return Ok((Spot::of(edit.document(), from), None));
                    }
                }
                let mut at = if start == end {
                    if preferences.detect_links {
                        detect_link(edit, from)?;
                    }
                    from
                } else {
                    edit.delete(from, to)?
                };
                if automatic && let Some(len) = edit.list_from_marker(at.paragraph)? {
                    at.offset = at.offset.saturating_sub(len);
                }
                let after = edit.split_paragraph(at)?;
                Ok((
                    Spot::of(edit.document(), after),
                    (start == end).then_some(at),
                ))
            })
        };
        let (result, word_end) = match result {
            Ok((spot, word_end)) => (Ok(spot), word_end),
            Err(error) => (Err(error), None),
        };
        self.finish_edit(before, result);
        // Return ends a word too, and its corrections are an action of
        // their own, as after a space (W064).
        if let Some(at) = word_end {
            self.correct_word(at);
        }
    }

    /// Puts a break at the cursor, or in place of the selection: the
    /// paragraph splits there, and the text after the break starts a
    /// page, a column, a layout or a section.
    pub fn insert_break(&self, kind: BreakKind) {
        if self.is_page_layout() {
            // A page layout document has pages, not text to break: a
            // page break adds a page (INT-03).
            if kind == BreakKind::Page {
                self.add_layout_page();
            }
            return;
        }
        if self.story().is_some() {
            // Not in headers, footers and notes, as in Pages.
            return;
        }
        let before = self.selection();
        let (start, end) = before.ordered();
        if self.toc_refuses(start, end) {
            return;
        }
        let result = {
            let mut state = self.state.borrow_mut();
            state.editor.edit("Insert Break", |edit| {
                let document = edit.document();
                let from = at_spot(document, start)?;
                let to = at_spot(document, end)?;
                let at = edit.delete(from, to)?;
                let index = edit.document().body().index_of(at.paragraph).unwrap_or(0);
                let (_, layout) = edit.document().layout_at(index);
                let after = edit.split_paragraph(at)?;
                let attrs = match kind {
                    BreakKind::Page => ParaAttrs {
                        page_break_before: Some(true),
                        ..ParaAttrs::default()
                    },
                    BreakKind::Column => ParaAttrs {
                        column_break_before: Some(true),
                        ..ParaAttrs::default()
                    },
                    BreakKind::Layout => ParaAttrs {
                        start: Some(Some(Arc::new(Start::Layout(layout)))),
                        ..ParaAttrs::default()
                    },
                    BreakKind::Section => ParaAttrs {
                        start: Some(Some(Arc::new(Start::Section(Section::default(), layout)))),
                        ..ParaAttrs::default()
                    },
                };
                edit.set_paragraph_attrs(after, after, &attrs)?;
                Ok(Spot::of(edit.document(), after))
            })
        };
        self.finish_edit(before, result);
    }

    /// Sets the file of the document, its path or only its name when it
    /// has none, which fields of the file name show.
    pub fn set_file_name(&self, name: &str) {
        self.state.borrow_mut().file_name = name.to_owned();
    }

    /// The file of the document: its path, or only its name.
    pub fn file_name(&self) -> String {
        self.state.borrow().file_name.clone()
    }

    /// Changes the document as one action of the history called `name`, and
    /// gives what the change gives. A change that cannot be made leaves the
    /// document as it was and rings the bell (B-167).
    pub fn change_document<T>(
        &self,
        name: &str,
        change: impl FnOnce(&mut desk_model::Edit) -> Result<T, ModelError>,
    ) -> Option<T> {
        if self.refuse_if_locked() {
            return None;
        }
        // Not of the header or the text box that the cursor is in.
        self.leave_story(None);
        let mut made = None;
        let result = self.format_edit_quiet(name, |edit| {
            made = Some(change(edit)?);
            Ok(())
        });
        if result.is_err() {
            self.view.area().error_bell();
            return None;
        }
        made
    }

    /// The language and region of the document (PXV-09).
    pub fn document_language(&self) -> desk_model::Language {
        self.state.borrow().editor.document().language()
    }

    /// Sets the language and region of the document, and writes the dates
    /// that update on open again in them (PXV-09).
    pub fn set_document_language(&self, language: desk_model::Language) {
        let file = self.file_name();
        self.format_edit("Change Language and Region", move |edit| {
            edit.set_document_language(language)?;
            let locale = edit.document().locale();
            let date = |pattern: &str| crate::fields::format_date(pattern, &locale);
            edit.refresh_fields(&file, Some(&date))
        });
    }

    /// A field of the file name, or of today's date, as Insert makes them.
    pub fn new_field(&self, kind: FieldKind) -> Field {
        match kind {
            FieldKind::PageNumber => Field::PAGE_NUMBER,
            FieldKind::PageCount => Field::PAGE_COUNT,
            FieldKind::Date => today(&self.locale()),
            FieldKind::FileName => Field::FileName {
                shown: desk_model::file_shown(&self.file_name(), false, true).into(),
                path: false,
                extension: true,
            },
        }
    }

    /// The field at the cursor that has a format (EST-27): the one
    /// selected, or just after or before the cursor. With the spot where
    /// it starts.
    pub fn field_at_cursor(&self) -> Option<(Spot, Field)> {
        let state = self.state.borrow();
        let (start, _) = state.selection.ordered();
        let paragraph = state.editor.document().body().get(start.paragraph)?;
        let mut offset = 0;
        let mut before = None;
        for run in paragraph.runs() {
            let end = offset + run.len();
            if let Some(Some(field)) = &run.attrs.field
                && !matches!(
                    field,
                    Field::NoteMark { .. } | Field::PageOf { .. } | Field::ObjectMark { .. }
                )
            {
                let found = (Spot::new(start.paragraph, offset), field.clone());
                if offset <= start.offset && start.offset < end {
                    return Some(found);
                }
                if end == start.offset {
                    before = Some(found);
                }
            }
            offset = end;
        }
        before
    }

    /// Selects the field under a point of the view, as a secondary click
    /// on it does before its menu opens. Whether there was one.
    pub fn select_field_at(&self, x: f64, y: f64) -> bool {
        let Some(spot) = self.spot_at(x, y) else {
            return false;
        };
        let (start, end) = self.selection().ordered();
        // A click inside the selection keeps it.
        if start != end && start <= spot && spot <= end {
            return false;
        }
        self.select(Selection::cursor(spot));
        match self.field_at_cursor() {
            Some((at, _)) => {
                self.select(Selection {
                    anchor: at,
                    focus: Spot::new(at.paragraph, at.offset + FIELD_CHARACTER.len_utf8()),
                });
                true
            }
            None => false,
        }
    }

    /// Changes the field at the cursor, as the menu of a field does.
    pub fn set_field_at_cursor(&self, field: Field) {
        let Some((spot, old)) = self.field_at_cursor() else {
            return;
        };
        if old == field {
            return;
        }
        let file = self.file_name();
        // A new format of a file name or date shows at once.
        let locale = self.locale();
        let date = |pattern: &str| crate::fields::format_date(pattern, &locale);
        let field = field.refreshed(&file, Some(&date)).unwrap_or(field);
        self.format_edit("Field Format", move |edit| {
            let at = at_spot(edit.document(), spot)?;
            let end =
                desk_model::Position::new(at.paragraph, at.offset + FIELD_CHARACTER.len_utf8());
            edit.set_character_attrs(
                at,
                end,
                &CharAttrs {
                    field: Some(Some(field)),
                    ..CharAttrs::default()
                },
            )
        });
    }

    /// Shows the file in the fields of the file name, as when the
    /// document is saved under another name (EST-27).
    pub fn refresh_fields(&self) {
        let file = self.file_name();
        // The fields of a locked document follow its file too: the lock
        // is against the edits of people (W027).
        self.unlocked_while(|| {
            self.format_edit("Update Fields", move |edit| {
                edit.refresh_fields(&file, None)
            });
        });
    }

    /// Runs `f` with the document unlocked, if it is locked, and locks it
    /// again after, for what Desk changes by itself (W027).
    fn unlocked_while(&self, f: impl FnOnce()) {
        let locked = self.is_locked();
        let set = |locked: bool| {
            let mut guard = self.state.borrow_mut();
            let state = &mut *guard;
            state.editor.set_locked(locked);
            if let Some(mode) = state.story.as_mut() {
                mode.main.set_locked(locked);
            }
        };
        if locked {
            set(false);
        }
        f();
        if locked {
            set(true);
        }
    }

    /// Puts a field at the cursor, or in place of the selection (EST-27).
    pub fn insert_field(&self, field: Field) {
        let before = self.selection();
        let (start, end) = before.ordered();
        if self.toc_refuses(start, end) {
            return;
        }
        let pending = self.state.borrow_mut().pending.take();
        let result = {
            let mut state = self.state.borrow_mut();
            state.editor.edit("Insert Field", |edit| {
                let document = edit.document();
                let from = at_spot(document, start)?;
                let to = at_spot(document, end)?;
                let at = edit.delete(from, to)?;
                let after = edit.insert_text(at, &FIELD_CHARACTER.to_string())?;
                let mut attrs = pending.unwrap_or_default();
                attrs.field = Some(Some(field));
                edit.set_character_attrs(at, after, &attrs)?;
                Ok(Spot::of(edit.document(), after))
            })
        };
        self.finish_edit(before, result);
    }

    /// Puts the mark of a new note at the cursor, or in place of the
    /// selection, with an empty note (EST-13). The note takes the Footnote
    /// Text style when the document has one.
    pub fn insert_note(&self) {
        if self.story().is_some() {
            // Not in headers, footers and notes, as in Pages.
            return;
        }
        let before = self.selection();
        let (start, end) = before.ordered();
        if self.toc_refuses(start, end) {
            return;
        }
        let pending = self.state.borrow_mut().pending.take();
        let result = {
            let mut state = self.state.borrow_mut();
            state.editor.edit("Insert Note", |edit| {
                let document = edit.document();
                let styles = document.styles();
                let style = ["Footnote Text", "Footnote"]
                    .iter()
                    .find_map(|name| styles.by_name(StyleFamily::Paragraph, name))
                    .map_or(styles.default_paragraph(), |s| s.id());
                let from = at_spot(document, start)?;
                let to = at_spot(document, end)?;
                let at = edit.delete(from, to)?;
                let note = edit.new_id();
                let after = edit.insert_text(at, &FIELD_CHARACTER.to_string())?;
                let mark = CharAttrs {
                    field: Some(Some(Field::NoteMark { note })),
                    baseline: Some(desk_model::Baseline::Superscript),
                    ..pending.unwrap_or_default().without_field()
                };
                edit.set_character_attrs(at, after, &mark)?;
                let id = edit.new_id();
                let paragraph = desk_model::Paragraph::from_runs(
                    id,
                    style,
                    ParaAttrs::default(),
                    [
                        desk_model::Run::with_attrs(&FIELD_CHARACTER.to_string(), None, mark),
                        desk_model::Run::new(" "),
                    ],
                )?;
                edit.set_note(
                    note,
                    Some(desk_model::Note {
                        id: note,
                        mark: None,
                        paragraphs: vec![paragraph].into(),
                    }),
                )?;
                Ok(Spot::of(edit.document(), after))
            })
        };
        self.finish_edit(before, result);
    }

    /// Sets the text of a note from the text of its row in the Inspector,
    /// after its mark, keeping the formatting of its first paragraph.
    pub fn set_note_text(&self, note: desk_model::NodeId, text: &str) {
        let text = text.to_owned();
        let file_name = self.file_name();
        self.format_edit("Note Text", move |edit| {
            let Some(old) = edit.document().notes().get(note).cloned() else {
                return Ok(());
            };
            let paragraphs = crate::notes_pane::paragraphs(edit, &old, &text, &file_name)?;
            edit.set_note(
                note,
                Some(desk_model::Note {
                    paragraphs: paragraphs.into(),
                    ..old
                }),
            )
        });
    }

    /// Gives a note a mark of its own, or a number again when the mark is
    /// empty (EST-14).
    pub fn set_note_mark(&self, note: desk_model::NodeId, mark: &str) {
        let mark = mark.trim();
        let mark = (!mark.is_empty()).then(|| Arc::<str>::from(mark));
        self.format_edit("Note Mark", move |edit| {
            let Some(old) = edit.document().notes().get(note).cloned() else {
                return Ok(());
            };
            edit.set_note(note, Some(desk_model::Note { mark, ..old }))
        });
    }

    /// Links the selection to the place its text names, or puts a new
    /// link at the cursor, selected, to name its place in the Inspector
    /// (EST-25).
    pub fn insert_link(&self) {
        // Selected objects get a link to a web page, which the popover
        // of the link then changes (W102).
        if self.has_selected_objects() {
            // Those without a link; the others keep theirs.
            let ids: Vec<_> = {
                let state = self.state.borrow();
                let objects = state.editor.document().objects();
                self.selected_objects()
                    .into_iter()
                    .filter(|id| objects.get(*id).is_some_and(|o| o.link.is_none()))
                    .collect()
            };
            if !ids.is_empty() {
                self.format_edit("Insert Link", move |edit| {
                    edit.set_object_links(&ids, Some("https://".into()))
                });
            }
            return;
        }
        let selection = self.selection();
        let (start, end) = selection.ordered();
        if start != end {
            let text = self.selected_text();
            let names: Vec<Arc<str>> = bookmarks(&self.state.borrow().editor.snapshot())
                .into_iter()
                .map(|(n, _, _)| n)
                .collect();
            let trimmed = text.trim();
            let link = if names.iter().any(|n| &**n == trimmed) {
                format!("#{trimmed}")
            } else if trimmed.contains(char::is_whitespace) || !trimmed.contains('.') {
                "https://".to_owned()
            } else {
                link_target(trimmed)
            };
            self.format_edit("Insert Link", move |edit| {
                let document = edit.document();
                let from = at_spot(document, start)?;
                let to = at_spot(document, end)?;
                edit.set_link(from, to, Some(link.into()))
            });
            return;
        }
        let before = selection;
        let pending = self.state.borrow_mut().pending.take();
        let text = "https://";
        let result = {
            let mut state = self.state.borrow_mut();
            state.editor.edit("Insert Link", |edit| {
                let at = at_spot(edit.document(), start)?;
                let after = edit.insert_text(at, text)?;
                if let Some(attrs) = pending {
                    edit.set_character_attrs(at, after, &attrs.without_field())?;
                }
                edit.set_link(at, after, Some(text.into()))?;
                Ok(Spot::of(edit.document(), after))
            })
        };
        self.finish_edit(before, result);
        self.select(Selection {
            anchor: start,
            focus: Spot::new(start.paragraph, start.offset + text.len()),
        });
    }

    /// Changes where the linked text at the cursor, or the selection,
    /// links to. An empty place takes the link away.
    pub fn set_link(&self, place: &str) {
        let place = link_target(place);
        let link = (!place.is_empty()).then(|| Arc::<str>::from(place));
        // The selected objects link where a click on them goes (W102).
        if self.has_selected_objects() {
            let ids = self.selected_objects();
            let name = if link.is_some() {
                "Link"
            } else {
                "Remove Link"
            };
            self.format_edit(name, move |edit| edit.set_object_links(&ids, link));
            return;
        }
        let Some((from, to)) = self.link_range() else {
            return;
        };
        let name = if link.is_some() {
            "Link"
        } else {
            "Remove Link"
        };
        self.format_edit(name, move |edit| {
            let document = edit.document();
            let from = at_spot(document, from)?;
            let to = at_spot(document, to)?;
            edit.set_link(from, to, link)
        });
    }

    /// The text that a link set now goes on: the link at the cursor, or
    /// the selection.
    fn link_range(&self) -> Option<(Spot, Spot)> {
        let (start, end) = self.selection().ordered();
        let range = {
            let state = self.state.borrow();
            link_at(state.editor.document(), start)
        };
        Some(match range {
            Some((_, range))
                if start == end
                    || start.paragraph == end.paragraph
                        && range.start <= start.offset
                        && end.offset <= range.end =>
            {
                (
                    Spot::new(start.paragraph, range.start),
                    Spot::new(start.paragraph, range.end),
                )
            }
            _ if start != end => (start, end),
            _ => return None,
        })
    }

    /// The bookmarks of the document, in order, and the paragraphs that a
    /// link to a bookmark suggests, by index with their text (W101).
    pub fn bookmark_choices(&self) -> (Vec<Arc<str>>, Vec<(usize, String)>) {
        let state = self.state.borrow();
        // The bookmarks are those of the body, also while a header, a
        // note or a text box is edited; its paragraphs are suggested
        // only from the body.
        let document = Self::main_document(&state);
        let names = bookmarks(document).into_iter().map(|(n, _, _)| n).collect();
        let suggested = if state.story.is_none() {
            document.suggested_bookmarks()
        } else {
            Vec::new()
        };
        (names, suggested)
    }

    /// Links the text at the cursor to paragraph `index` of the body,
    /// which becomes a bookmark named by its text unless it holds one
    /// already, which the link then goes to: choosing a suggested
    /// bookmark (W101).
    pub fn link_to_paragraph(&self, index: usize) {
        if self.story().is_some() {
            return;
        }
        // The selected objects, or the text.
        let objects = self.has_selected_objects().then(|| self.selected_objects());
        let range = if objects.is_some() {
            None
        } else {
            let Some(range) = self.link_range() else {
                return;
            };
            Some(range)
        };
        let (text, length, existing) = {
            let state = self.state.borrow();
            let document = state.editor.document();
            let Some(paragraph) = document.body().get(index) else {
                return;
            };
            // A bookmark in the paragraph already, which the link goes
            // to rather than one written over it.
            let existing = paragraph
                .runs()
                .find_map(|r| r.attrs.bookmark.clone().flatten());
            (paragraph.text(), paragraph.len(), existing)
        };
        let mark = existing.is_none();
        let name: Arc<str> = existing.unwrap_or_else(|| self.unique_bookmark_name(&text).into());
        let link: Arc<str> = crate::links::Target::Bookmark(name.to_string())
            .link()
            .into();
        self.format_edit("Link", move |edit| {
            if mark {
                let document = edit.document();
                let start = at_spot(document, Spot::new(index, 0))?;
                let end = at_spot(document, Spot::new(index, length))?;
                edit.set_bookmark(start, end, Some(name))?;
            }
            if let Some(ids) = &objects {
                return edit.set_object_links(ids, Some(link));
            }
            let Some((from, to)) = range else {
                return Ok(());
            };
            let document = edit.document();
            let from = at_spot(document, from)?;
            let to = at_spot(document, to)?;
            edit.set_link(from, to, Some(link))
        });
    }

    /// A name for a new bookmark from its text, which no bookmark of the
    /// document has: the first words, then a number when taken.
    fn unique_bookmark_name(&self, text: &str) -> String {
        let base: String = text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .filter(|c| !c.is_control() && *c != FIELD_CHARACTER)
            .take(40)
            .collect();
        let base = if base.is_empty() {
            tr("Bookmark")
        } else {
            base
        };
        let names: Vec<Arc<str>> = bookmarks(&self.state.borrow().editor.snapshot())
            .into_iter()
            .map(|(n, _, _)| n)
            .collect();
        let mut name = base.clone();
        let mut n = 2;
        while names.iter().any(|b| **b == *name) {
            name = format!("{base} {n}");
            n += 1;
        }
        name
    }

    /// Follows the link of the text at a spot when the links of the
    /// document are active: a bookmark of the document, or a page in the
    /// browser. Whether there was a link to follow.
    fn follow_link(&self, spot: Spot) -> bool {
        let link = {
            let state = self.state.borrow();
            let document = state.editor.document();
            if document.text_settings().links_inactive {
                return false;
            }
            link_at(document, spot).map(|(l, _)| l)
        };
        match link {
            Some(link) => {
                self.open_link(&link);
                true
            }
            None => false,
        }
    }

    /// A click on an entry of a table of contents (EST-22, EST-23): on its
    /// page number, when those are links, it goes to the heading;
    /// elsewhere it updates the tables and selects the entries of its
    /// level, which are formatted together. Whether the spot was an
    /// entry.
    fn click_toc_entry(&self, spot: Spot) -> bool {
        let (target, style, follow) = {
            let state = self.state.borrow();
            let document = state.editor.document();
            let Some(paragraph) = document.body().get(spot.paragraph) else {
                return false;
            };
            let Some(entry) = paragraph.attrs().toc_entry.flatten() else {
                return false;
            };
            let settings = document.text_settings();
            let on_number = paragraph
                .text()
                .rfind('\t')
                .is_some_and(|tab| spot.offset > tab);
            let follow = settings.toc.page_links && !settings.links_inactive && on_number;
            (entry.target, paragraph.style(), follow)
        };
        let heading = |this: &Self| {
            let state = this.state.borrow();
            let document = state.editor.document();
            target.and_then(|t| document.body().index_of(t))
        };
        if follow && let Some(index) = heading(self) {
            self.move_to(Spot::new(index, 0), false, false);
            return true;
        }
        self.update_tables_of_contents();
        let selections: Vec<Selection> = {
            let state = self.state.borrow();
            let document = state.editor.document();
            let body = document.body();
            // The entry again, which updating may have made anew.
            let index = (0..body.len())
                .find(|&i| {
                    body.get(i).is_some_and(|p| {
                        p.style() == style
                            && p.attrs().toc_entry.flatten().map(|e| e.target) == Some(target)
                    })
                })
                .unwrap_or(spot.paragraph.min(body.len().saturating_sub(1)));
            document
                .entries_of_level(index)
                .into_iter()
                .map(|i| Selection {
                    anchor: Spot::new(i, 0),
                    focus: Spot::new(i, body.get(i).map_or(0, |p| p.len())),
                })
                .collect()
        };
        let Some((first, rest)) = selections.split_first() else {
            return true;
        };
        self.state.borrow_mut().typing = false;
        self.select(*first);
        self.state.borrow_mut().others = rest.to_vec();
        self.select(*first);
        true
    }

    /// Whether a change of the text from one spot to another would change
    /// a table of contents, which only updating it changes; the bell
    /// rings then (EST-22). Nothing changes the body of a page layout
    /// document (INT-03).
    fn toc_refuses(&self, start: Spot, end: Spot) -> bool {
        if self.story().is_none() && self.is_page_layout() {
            // A page layout document has no body text to edit (INT-03).
            return true;
        }
        let refused = {
            let state = self.state.borrow();
            let document = state.editor.document();
            std::iter::once((start, end))
                .chain(state.others.iter().map(|o| o.ordered()))
                .any(|(a, b)| {
                    document.toc_protects((a.paragraph, a.offset), (b.paragraph, b.offset))
                })
        };
        if refused {
            self.view.area().error_bell();
        }
        refused
    }

    /// Opens a link: a bookmark of the document, or a page in the browser.
    pub fn open_link(&self, link: &str) {
        if let Some(name) = link.strip_prefix('#') {
            self.go_to_bookmark(name);
            return;
        }
        // A link to a page goes to it (B-079).
        if let crate::links::Target::Page(number) = crate::links::Target::parse(link) {
            match (number as usize)
                .checked_sub(1)
                .filter(|&p| p < self.page_count() as usize)
            {
                Some(page) => self.go_to_page(page),
                None => self.view.area().error_bell(),
            }
            return;
        }
        // A link of a presentation does nothing in a document (IOP-32).
        if let crate::links::Target::Slide(_) = crate::links::Target::parse(link) {
            self.view.area().error_bell();
            return;
        }
        // Another document opens in the app, at its bookmark.
        if let crate::links::Target::Document { .. } = crate::links::Target::parse(link) {
            if let Some(root) = self.view.area().root() {
                let _ = root.activate_action("win.open-linked", Some(&link.to_variant()));
            }
            return;
        }
        let window = self.view.area().root().and_downcast::<gtk::Window>();
        follow_outside(window.as_ref(), link);
    }

    /// The selection, or the word at the cursor when nothing is
    /// selected: for Chinese and Japanese, whose words the rules of
    /// Unicode split into single characters, the run of kanji, or of
    /// kana, around it.
    fn selection_or_word(&self) -> (Spot, Spot) {
        let (mut start, mut end) = self.selection().ordered();
        if start == end {
            let state = self.state.borrow();
            if let Some(paragraph) = state.editor.document().body().get(start.paragraph) {
                let text = paragraph.text();
                if let Some(word) = cjk_run(&text, start.offset).or_else(|| {
                    desk_lang::words(&text)
                        .into_iter()
                        .find(|r| r.start <= start.offset && start.offset <= r.end)
                }) {
                    start.offset = word.start;
                    end.offset = word.end;
                }
            }
        }
        (start, end)
    }

    /// The reading over the text at the start of the selection, its
    /// phonetic guide (W071).
    pub fn phonetic_guide(&self) -> Option<String> {
        let (start, _) = self.selection_or_word();
        let state = self.state.borrow();
        let paragraph = state.editor.document().body().get(start.paragraph)?;
        let mut at = 0;
        for run in paragraph.runs() {
            let end = at + run.len();
            if start.offset < end || (start.offset == end && end == paragraph.text().len()) {
                return run.attrs.ruby.clone().flatten().map(|r| r.to_string());
            }
            at = end;
        }
        None
    }

    /// Puts a reading over the selected text, or over the word at the
    /// cursor, as Phonetic Guide Text of Pages 15.4 does; none, or an
    /// empty one, takes it away (W071).
    pub fn set_phonetic_guide(&self, reading: Option<&str>) {
        let (start, end) = self.selection_or_word();
        if start == end {
            return;
        }
        let reading: Option<Arc<str>> = reading
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .map(Arc::from);
        let name = if reading.is_some() {
            "Phonetic Guide Text"
        } else {
            "Remove Phonetic Guide Text"
        };
        self.format_edit(name, move |edit| {
            let document = edit.document();
            let from = at_spot(document, start)?;
            let to = at_spot(document, end)?;
            edit.set_ruby(from, to, reading)
        });
    }

    /// Makes the selection, or the word at the cursor, a bookmark named by
    /// its text (EST-26).
    pub fn insert_bookmark(&self) {
        let (mut start, mut end) = self.selection().ordered();
        if start == end {
            let state = self.state.borrow();
            let Some(paragraph) = state.editor.document().body().get(start.paragraph) else {
                return;
            };
            let text = paragraph.text();
            let Some(word) = desk_lang::words(&text)
                .into_iter()
                .find(|r| r.start <= start.offset && start.offset <= r.end)
            else {
                return;
            };
            start.offset = word.start;
            end.offset = word.end;
        }
        let text: String = {
            let state = self.state.borrow();
            let body = state.editor.document().body();
            let paragraph = body
                .get(start.paragraph)
                .map(|p| p.text())
                .unwrap_or_default();
            let to = if end.paragraph == start.paragraph {
                end.offset
            } else {
                paragraph.len()
            };
            paragraph
                .get(start.offset..to)
                .unwrap_or_default()
                .to_owned()
        };
        let name = self.unique_bookmark_name(&text);
        self.format_edit("Insert Bookmark", move |edit| {
            let document = edit.document();
            let from = at_spot(document, start)?;
            let to = at_spot(document, end)?;
            edit.set_bookmark(from, to, Some(name.into()))
        });
    }

    /// Selects the text of a bookmark.
    pub fn go_to_bookmark(&self, name: &str) -> bool {
        let found = bookmarks(&self.state.borrow().editor.snapshot())
            .into_iter()
            .find(|(n, _, _)| &**n == name);
        match found {
            Some((_, start, end)) => {
                self.move_to(start, false, false);
                self.select(Selection {
                    anchor: start,
                    focus: end,
                });
                true
            }
            None => false,
        }
    }

    /// Puts the cursor at the start of paragraph `index` of the body, as a
    /// click on a heading of the table of contents in the sidebar does
    /// (W011), and gives the keyboard back to the document.
    pub fn go_to_paragraph(&self, index: usize) {
        let last = self
            .state
            .borrow()
            .editor
            .document()
            .body()
            .len()
            .saturating_sub(1);
        self.move_to(Spot::new(index.min(last), 0), false, false);
        self.focus();
    }

    /// Renames a bookmark, and the links to it; an empty name takes the
    /// bookmark away, and leaves its links.
    pub fn rename_bookmark(&self, old: &str, new: &str) {
        let old: Arc<str> = old.into();
        let new = new.trim().trim_start_matches('#').to_owned();
        let name = if new.is_empty() {
            "Remove Bookmark"
        } else {
            "Rename Bookmark"
        };
        self.format_edit(name, move |edit| {
            if !new.is_empty()
                && bookmarks(edit.document())
                    .iter()
                    .any(|(n, _, _)| **n == *new)
            {
                return Ok(());
            }
            let new: Option<Arc<str>> = (!new.is_empty()).then(|| new.into());
            let to_old = format!("#{old}");
            let mut marked = Vec::new();
            let mut linked = Vec::new();
            for paragraph in edit.document().body().iter() {
                let mut offset = 0;
                for run in paragraph.runs() {
                    let at = desk_model::Position::new(paragraph.id(), offset);
                    let end = desk_model::Position::new(paragraph.id(), offset + run.len());
                    if run.attrs.bookmark.clone().flatten().as_deref() == Some(&*old) {
                        marked.push((at, end));
                    }
                    if run.attrs.link.clone().flatten().as_deref() == Some(to_old.as_str()) {
                        linked.push((at, end));
                    }
                    offset += run.len();
                }
            }
            for (at, end) in marked {
                edit.set_bookmark(at, end, new.clone())?;
            }
            if let Some(new) = &new {
                let link: Arc<str> = format!("#{new}").into();
                for (at, end) in linked {
                    edit.set_link(at, end, Some(link.clone()))?;
                }
            }
            Ok(())
        });
    }

    /// Puts a table of contents of the whole document before the
    /// paragraph of the cursor (EST-22).
    pub fn insert_table_of_contents(&self) {
        self.insert_table_of_contents_in(desk_model::TocScope::Document);
    }

    /// Puts a table of contents before the paragraph of the cursor that
    /// lists what `scope` says (EST-22, W100). A document whose tables
    /// list nothing yet lists its headings, by the styles whose names
    /// start with "Heading".
    pub fn insert_table_of_contents_in(&self, scope: desk_model::TocScope) {
        if self.story().is_some() {
            // Not in headers, footers and notes, as in Pages.
            return;
        }
        let before = self.selection();
        let (start, _) = before.ordered();
        // Not in a table, nor right after one, which it would join: the
        // bell rings, as for a change of the text of a table.
        let joins = {
            let state = self.state.borrow();
            let document = state.editor.document();
            let at = |i: usize| document.table_of_contents_at(i).is_some();
            at(start.paragraph) || (start.paragraph > 0 && at(start.paragraph - 1))
        };
        if joins {
            self.view.area().error_bell();
            return;
        }
        let result = {
            let mut state = self.state.borrow_mut();
            state.editor.edit("Insert Table of Contents", |edit| {
                if edit.document().text_settings().toc.levels.is_empty() {
                    let mut settings = edit.document().text_settings().clone();
                    settings.toc = default_toc(edit.document());
                    edit.set_text_settings(settings)?;
                }
                edit.add_toc_entry_styles()?;
                edit.insert_table_of_contents(start.paragraph, scope)?;
                Ok(Some(Spot::new(start.paragraph, 0)))
            })
        };
        self.finish_edit(before, result);
    }

    /// Makes the entries of every table of contents again (EST-22).
    pub fn update_tables_of_contents(&self) {
        self.format_edit("Update Table of Contents", |edit| {
            edit.update_tables_of_contents()
        });
    }

    /// Chooses the paragraph styles whose paragraphs a link to a bookmark
    /// suggests: Manage Bookmark Suggestions (W101).
    pub fn set_bookmark_suggestions(&self, styles: Vec<StyleId>) {
        self.format_edit("Bookmark Suggestions", move |edit| {
            let mut settings = edit.document().text_settings().clone();
            settings.bookmark_suggestions = Some(styles);
            edit.set_text_settings(settings)
        });
    }

    /// Changes which paragraphs the table of contents at the cursor lists,
    /// and updates it: the Range of the Format pane (W100).
    pub fn set_toc_scope(&self, scope: desk_model::TocScope) {
        if self.story().is_some() {
            return;
        }
        let (start, _) = self.selection().ordered();
        self.format_edit("Table of Contents Range", move |edit| {
            edit.set_toc_scope(start.paragraph, scope)
        });
    }

    /// Changes what tables of contents list, and updates them (EST-23).
    pub fn set_toc(&self, toc: desk_model::TocSettings) {
        self.format_edit("Table of Contents", move |edit| {
            let mut settings = edit.document().text_settings().clone();
            settings.toc = toc;
            edit.set_text_settings(settings)?;
            edit.update_tables_of_contents()
        });
    }

    /// Moves the cursor after the mark of the next note in the body, or of
    /// the one before (EST-15). The Inspector then shows that note.
    pub fn go_to_note(&self, forward: bool) -> bool {
        let (start, end) = self.selection().ordered();
        let marks = {
            let state = self.state.borrow();
            note_marks(state.editor.document())
        };
        let mark = FIELD_CHARACTER.len_utf8();
        let spot = if forward {
            marks
                .into_iter()
                .find(|&(p, o)| (p, o) >= (end.paragraph, end.offset))
        } else {
            marks
                .into_iter()
                .rev()
                .find(|&(p, o)| (p, o + mark) < (start.paragraph, start.offset))
        };
        match spot {
            Some((paragraph, offset)) => {
                self.move_to(Spot::new(paragraph, offset + mark), false, false);
                true
            }
            None => false,
        }
    }

    /// Sets the text of a header or a footer from the text of its row in
    /// the Inspector, as `crate::headers_pane` writes it.
    pub fn set_header_footer_text(&self, place: MarginPlace, text: &str) {
        let file_name = self.file_name();
        let text = text.to_owned();
        let (start, _) = self.selection().ordered();
        self.format_edit("Header and Footer", move |edit| {
            // Those of the section at the cursor (EST-16).
            let section = edit.document().headers_section(start.paragraph);
            let old = edit
                .document()
                .section_headers_footers(section)
                .get(place)
                .to_vec();
            let paragraphs = crate::headers_pane::paragraphs(edit, &text, &old, &file_name)?;
            edit.set_section_header_footer(section, place, paragraphs)
        });
    }

    /// Puts the numbers of pages in the headers or footers, as Insert >
    /// Auto Page Numbers (EST-27). `text` is the line, where `{page}` and
    /// `{pages}` are the number of the page and of pages.
    pub fn set_auto_page_numbers(&self, numbers: desk_model::AutoPageNumbers, text: &str) {
        let file_name = self.file_name();
        let text = text.to_owned();
        let (start, _) = self.selection().ordered();
        self.format_edit("Auto Page Numbers", move |edit| {
            let at = start.paragraph;
            let section = edit.document().headers_section(at);
            let place = MarginPlace::new(numbers.kind, desk_model::MarginPages::Default);
            let old = edit
                .document()
                .section_headers_footers(section)
                .get(place)
                .to_vec();
            let mut line = crate::headers_pane::paragraphs(edit, &text, &old, &file_name)?;
            let Some(line) = line.pop() else {
                return Ok(());
            };
            edit.set_auto_page_numbers(at, numbers, &line)
        });
    }

    /// Changes the layout that the cursor is in, as one action of the
    /// history.
    pub fn set_layout(&self, name: &str, layout: Layout) {
        let (start, _) = self.selection().ordered();
        self.format_edit(name, move |edit| {
            let document = edit.document();
            match document.layout_at(start.paragraph) {
                (None, _) => {
                    let setup = PageSetup {
                        layout,
                        ..*document.page_setup()
                    };
                    edit.set_page_setup(setup)
                }
                (Some(index), _) => {
                    let paragraph = document.body().get(index).expect("the paragraph is there");
                    let held = paragraph.attrs().start.clone().flatten();
                    let start = match held.as_deref() {
                        Some(Start::Section(section, _)) => Start::Section(*section, layout),
                        _ => Start::Layout(layout),
                    };
                    let at = desk_model::Position::new(paragraph.id(), 0);
                    edit.set_paragraph_attrs(
                        at,
                        at,
                        &ParaAttrs {
                            start: Some(Some(Arc::new(start))),
                            ..ParaAttrs::default()
                        },
                    )
                }
            }
        });
    }

    /// Gives the columns of a layout to the selected paragraphs of the
    /// body, between layout breaks, as Pages 15 does (PXV-12), or to the
    /// layout at the cursor when nothing is selected.
    pub fn set_columns(&self, name: &str, layout: Layout) {
        let (start, end) = self.selection().ordered();
        if start == end || self.story().is_some() {
            self.set_layout(name, layout);
            return;
        }
        // A selection that ends at the start of a paragraph stops before it.
        let last = if end.offset == 0 && end.paragraph > start.paragraph {
            end.paragraph - 1
        } else {
            end.paragraph
        };
        let columns = layout.columns;
        self.format_edit(name, move |edit| {
            edit.set_columns_between(start.paragraph, last, columns)
        });
    }

    /// Sets what fills the pages of the section at the cursor, as one
    /// action of the history (W098).
    pub fn set_section_background(&self, fill: Option<desk_model::Fill>) {
        // While the page templates are edited, that of the template of
        // the page in sight (B-091).
        if self.editing_page_templates() {
            // A page without a template has no background to keep.
            if let Some(name) = self.edited_page_template() {
                self.format_edit("Background", move |edit| {
                    edit.set_page_template_background(&name, fill)
                });
            }
            return;
        }
        let (start, _) = self.selection().ordered();
        self.format_edit("Background", move |edit| {
            let section = edit.document().section_key(start.paragraph);
            edit.set_section_background(section, fill)
        });
    }

    /// Changes the section that the cursor is in, as one action of the
    /// history.
    pub fn set_section(&self, name: &str, section: Section) {
        let (start, _) = self.selection().ordered();
        self.format_edit(name, move |edit| {
            let document = edit.document();
            match document.section_at(start.paragraph) {
                (None, _) => {
                    let setup = PageSetup {
                        section,
                        ..*document.page_setup()
                    };
                    edit.set_page_setup(setup)
                }
                (Some(index), _) => {
                    let paragraph = document.body().get(index).expect("the paragraph is there");
                    let layout = *paragraph
                        .attrs()
                        .start
                        .clone()
                        .flatten()
                        .expect("a section starts there")
                        .layout();
                    let at = desk_model::Position::new(paragraph.id(), 0);
                    edit.set_paragraph_attrs(
                        at,
                        at,
                        &ParaAttrs {
                            start: Some(Some(Arc::new(Start::Section(section, layout)))),
                            ..ParaAttrs::default()
                        },
                    )
                }
            }
        });
    }

    /// Changes the page setup, as one action of the history.
    pub fn set_page_setup(&self, name: &str, setup: PageSetup) {
        self.format_edit(name, move |edit| edit.set_page_setup(setup));
    }

    /// Shows where a list item dragged by its label to a point of the
    /// window would go, and at which level: a level for each step of the
    /// indent of a level that the pointer moved sideways, at most one
    /// deeper than the item it would follow (PXV-11).
    fn drag_list_item(&self, drag: ItemDrag, x: f64, y: f64) {
        const STEP: f64 = 18.0;
        let Some((page, px, py)) = self.view.page_at(x, y) else {
            return;
        };
        let found = {
            let state = self.state.borrow();
            let document = state.editor.document();
            // From right to left, deeper levels are further left (W071).
            let rtl = document.body().get(drag.paragraph).is_some_and(|p| {
                document
                    .styles()
                    .resolve_paragraph(p.style(), p.attrs())
                    .direction
                    .is_rtl()
            });
            let sideways = if rtl { drag.from - px } else { px - drag.from };
            text_nav::list_drop_at(&state.layout, page, py).map(|drop| {
                let wanted = i32::from(drag.level) + (sideways / STEP).round() as i32;
                let level =
                    text_nav::list_drop_level(document, drag.paragraph, drop.before, wanted);
                let indent = |level: u8| {
                    let p = document.body().get(drag.paragraph)?;
                    let styles = document.styles();
                    let format = styles.resolve_paragraph(p.style(), p.attrs());
                    let style = styles.list(format.list_style?)?;
                    Some(style.level(level).label_indent.to_pt())
                };
                let shift = indent(level).zip(indent(drag.level)).map_or(
                    f64::from(i32::from(level) - i32::from(drag.level)) * STEP,
                    |(to, from)| to - from,
                );
                let shift = if rtl { -shift } else { shift };
                (drop, level, drop.left + drag.label + shift)
            })
        };
        let Some((drop, level, at)) = found else {
            return;
        };
        self.state.borrow_mut().item_drag = Some(ItemDrag {
            target: Some((drop.before, level)),
            ..drag
        });
        self.view.set_list_drop(Some(crate::view::ListDropMark {
            page,
            at: (at, drop.y),
            right: drop.right,
        }));
    }

    /// Puts a list item dragged by its label where the drag showed, and
    /// keeps its text selected (PXV-11).
    fn end_item_drag(&self) {
        let Some(drag) = self.state.borrow_mut().item_drag.take() else {
            return;
        };
        self.view.set_list_drop(None);
        if let Some((before, level)) = drag.target {
            self.move_list_item(drag.paragraph, before, level);
        }
    }

    /// Moves a list item, with the items under it, before paragraph
    /// `before` and to `level`, as one action, and selects its text
    /// (PXV-11).
    pub fn move_list_item(&self, index: usize, before: usize, level: u8) {
        let selection = self.selection();
        let depth = self.state.borrow().editor.recorded();
        let result = self
            .state
            .borrow_mut()
            .editor
            .edit("Move", |edit| edit.move_list_item(index, before, level));
        self.state.borrow_mut().typing = false;
        match result {
            // A drop where the item was, at its level, changes nothing.
            Ok(_) if self.state.borrow().editor.recorded() == depth => {}
            Ok(moved) => {
                let after = text_nav::paragraph_at(
                    self.state.borrow().editor.document(),
                    Spot::new(moved.start, 0),
                );
                self.state.borrow_mut().record(selection, after);
                self.after_change(after);
            }
            Err(error) => glib::g_warning!("desk", "cannot move: {error}"),
        }
    }

    /// Moves the selected items of lists `by` levels, with the items
    /// under them when `children` is true (LST-02). Returns false when
    /// the selection is not in a list, for Tab to insert a tab.
    pub fn change_list_level(&self, by: i32, children: bool) -> bool {
        let (start, _) = self.selection().ordered();
        let listed = {
            let state = self.state.borrow();
            let document = state.editor.document();
            at_spot(document, start).is_ok_and(|at| in_list(document, at.paragraph))
        };
        if listed {
            self.format_ranges("List Level", |edit, from, to| {
                edit.change_list_level(from, to, by, children)
            });
        }
        listed
    }

    fn finish_edit(&self, before: Selection, result: Result<Option<Spot>, ModelError>) {
        self.state.borrow_mut().typing = false;
        match result {
            Ok(Some(spot)) => {
                let after = Selection::cursor(spot);
                self.state.borrow_mut().record(before, after);
                self.after_change(after);
            }
            Ok(None) => {}
            Err(error) => glib::g_warning!("desk", "cannot edit: {error}"),
        }
    }

    /// Lays out the document again and shows a selection.
    fn after_change(&self, selection: Selection) {
        // An edit ends the preview of a mail merge, which shows the
        // document as it is again (MAL-04).
        self.state.borrow_mut().merge_preview = None;
        self.keep_cells_in_table();
        if !self.sync_story() {
            let mut state = self.state.borrow_mut();
            state.layout = state.lay_out(state.editor.document());
        }
        if self.story().is_some_and(|story| !self.story_exists(story)) {
            self.leave_story(None);
            return;
        }
        self.show_pages();
        self.state.borrow_mut().goal = None;
        self.select(selection);
        let other_objects = {
            let state = self.state.borrow();
            state.described != state.objects
        };
        if other_objects || self.selected_cells().is_some() {
            // The value of the cell, or with Undo the cell, may be another;
            // and an object put in the document or taken away changes what
            // is selected.
            self.describe_table_or_chart();
        }
        self.update_squiggles();
        self.changed();
    }

    /// Marks the misspelled words and the mistakes of the proofreader,
    /// as the preferences ask (TXT-10, TXT-11).
    pub fn update_squiggles(&self) {
        let preferences = crate::preferences::get();
        let squiggles = {
            let mut state = self.state.borrow_mut();
            let cursor =
                (state.typing && state.selection.is_empty()).then_some(state.selection.focus);
            let mut skipped = None;
            let mut squiggles = Vec::new();
            let document = state.editor.document();
            for (index, paragraph) in document.body().iter().enumerate() {
                for mistake in crate::spelling::mistakes(
                    document.styles(),
                    paragraph,
                    preferences.check_spelling,
                    preferences.proofread,
                ) {
                    if let Some(cursor) = cursor
                        && cursor.paragraph == index
                        && mistake.range.end == cursor.offset
                        && matches!(mistake.kind, crate::spelling::MistakeKind::Spelling { .. })
                    {
                        skipped = Some(cursor);
                        continue;
                    }
                    let selection = Selection {
                        anchor: Spot::new(index, mistake.range.start),
                        focus: Spot::new(index, mistake.range.end),
                    };
                    let proofreading =
                        matches!(mistake.kind, crate::spelling::MistakeKind::Proofreading(_));
                    for span in text_nav::selection_rects(&state.layout, &selection) {
                        squiggles.push(crate::view::Squiggle { span, proofreading });
                    }
                }
            }
            state.squiggle_skip = skipped;
            // The headers, footers and notes not being edited too, and
            // the body while one of them is.
            let story = state.story.as_ref().map(|m| m.story);
            if let Some(mode) = &state.story {
                let main = mode.main.document();
                for (index, paragraph) in main.body().iter().enumerate() {
                    for mistake in crate::spelling::mistakes(
                        main.styles(),
                        paragraph,
                        preferences.check_spelling,
                        preferences.proofread,
                    ) {
                        let selection = Selection {
                            anchor: Spot::new(index, mistake.range.start),
                            focus: Spot::new(index, mistake.range.end),
                        };
                        let proofreading =
                            matches!(mistake.kind, crate::spelling::MistakeKind::Proofreading(_));
                        for span in text_nav::selection_rects(&mode.main_layout, &selection) {
                            squiggles.push(crate::view::Squiggle { span, proofreading });
                        }
                    }
                }
            }
            squiggles.extend(stories::story_squiggles(
                Self::main_document(&state),
                Self::main_layout(&state),
                story,
                preferences.check_spelling,
                preferences.proofread,
            ));
            squiggles
        };
        self.view.set_squiggles(squiggles);
    }

    /// The mistakes of a paragraph, by its index, as the preferences ask.
    fn mistakes_of(
        &self,
        index: usize,
        spelling: bool,
        proofreading: bool,
    ) -> Vec<crate::spelling::Mistake> {
        let state = self.state.borrow();
        let document = state.editor.document();
        document
            .body()
            .get(index)
            .map(|p| crate::spelling::mistakes(document.styles(), p, spelling, proofreading))
            .unwrap_or_default()
    }

    /// The text of a paragraph, by its index.
    fn paragraph_text(&self, index: usize) -> String {
        let state = self.state.borrow();
        state
            .editor
            .document()
            .body()
            .get(index)
            .map(|p| p.text())
            .unwrap_or_default()
    }

    /// The mistake under a point of the document area, which it selects,
    /// with the text of its paragraph, for the context menu.
    pub fn mistake_at(&self, x: f64, y: f64) -> Option<(crate::spelling::Mistake, String)> {
        let preferences = crate::preferences::get();
        let spot = self.spot_at(x, y)?;
        let mistake = self
            .mistakes_of(
                spot.paragraph,
                preferences.check_spelling,
                preferences.proofread,
            )
            .into_iter()
            .find(|m| m.range.start <= spot.offset && spot.offset <= m.range.end)?;
        self.select_mistake(spot.paragraph, &mistake);
        Some((mistake, self.paragraph_text(spot.paragraph)))
    }

    fn select_mistake(&self, index: usize, mistake: &crate::spelling::Mistake) {
        self.state.borrow_mut().typing = false;
        self.select(Selection {
            anchor: Spot::new(index, mistake.range.start),
            focus: Spot::new(index, mistake.range.end),
        });
    }

    /// The foot of the cursor on the area, where the context menu that a
    /// key opens points, as GtkTextView puts it; None when the cursor is
    /// not drawn, as on a selected object.
    pub fn caret_on_area(&self) -> Option<(f64, f64)> {
        if self.has_selected_objects() {
            return None;
        }
        let caret = {
            let state = self.state.borrow();
            text_nav::caret(&state.layout, state.selection.focus)?
        };
        let (x, y, _, h) =
            self.view
                .to_area_rect(caret.page, (caret.x, caret.top), (caret.x, caret.bottom))?;
        Some((x, y + h))
    }

    /// The mistake that the selection is, if it is one.
    pub fn selected_mistake(
        &self,
        spelling: bool,
        proofreading: bool,
    ) -> Option<(crate::spelling::Mistake, String)> {
        let (start, end) = self.selection().ordered();
        if start.paragraph != end.paragraph {
            return None;
        }
        let mistake = self
            .mistakes_of(start.paragraph, spelling, proofreading)
            .into_iter()
            .find(|m| m.range == (start.offset..end.offset))?;
        Some((mistake, self.paragraph_text(start.paragraph)))
    }

    /// Selects the next mistake after the selection, going round the
    /// document (Check Spelling), and gives it with the text of its
    /// paragraph. With text selected that is not a mistake, it looks only
    /// in that text, from its start, and goes on through it each time it
    /// is asked again (TXT-10).
    pub fn next_mistake(
        &self,
        spelling: bool,
        proofreading: bool,
    ) -> Option<(crate::spelling::Mistake, String)> {
        let (start, end) = self.selection().ordered();
        let scope = if start != end && self.selected_mistake(spelling, proofreading).is_none() {
            Some((start, end, start))
        } else {
            let scope = self.state.borrow().spelling_scope;
            scope
                .filter(|&(from, to)| from <= start && end <= to)
                .map(|(from, to)| (from, to, end))
        };
        self.state.borrow_mut().spelling_scope = scope.map(|(from, to, _)| (from, to));
        if let Some((_, to, after)) = scope {
            for index in after.paragraph..=to.paragraph {
                let found = self
                    .mistakes_of(index, spelling, proofreading)
                    .into_iter()
                    .find(|m| {
                        (index > after.paragraph || m.range.start >= after.offset)
                            && (index < to.paragraph || m.range.end <= to.offset)
                    });
                if let Some(mistake) = found {
                    self.select_mistake(index, &mistake);
                    return Some((mistake, self.paragraph_text(index)));
                }
            }
            self.state.borrow_mut().spelling_scope = None;
            return None;
        }
        // From the selection to the end of its text, then through the
        // headers, footers and notes, and round to the selection.
        let contexts: Vec<Option<Story>> = std::iter::once(None)
            .chain(
                stories::story_pages(Self::main_layout(&self.state.borrow()))
                    .into_iter()
                    .map(|(story, _)| Some(story)),
            )
            .collect();
        let here = self.story();
        let rank = contexts.iter().position(|c| *c == here).unwrap_or(0);
        let count = contexts.len();
        for step in 0..=count {
            let context = contexts[(rank + step) % count];
            let (styles, paragraphs) = {
                let state = self.state.borrow();
                let document = Self::main_document(&state);
                let paragraphs = match context {
                    None => document.body().iter().cloned().collect(),
                    Some(story) => document.story_paragraphs(story),
                };
                (document.styles().clone(), paragraphs)
            };
            for (index, paragraph) in paragraphs.iter().enumerate() {
                let found = crate::spelling::mistakes(&styles, paragraph, spelling, proofreading)
                    .into_iter()
                    .find(|m| {
                        let at = (index, m.range.start);
                        if step == 0 {
                            at >= (end.paragraph, end.offset)
                        } else if step == count {
                            at < (end.paragraph, end.offset)
                        } else {
                            true
                        }
                    });
                if let Some(mistake) = found {
                    self.go_to_story(context);
                    self.select_mistake(index, &mistake);
                    return Some((mistake, paragraph.text()));
                }
            }
        }
        None
    }

    /// Replaces the selection with a correction, which takes the
    /// formatting of the text it replaces.
    pub fn correct(&self, with: &str) {
        let (start, end) = self.selection().ordered();
        if start.paragraph != end.paragraph {
            return;
        }
        let paragraph = {
            let state = self.state.borrow();
            state
                .editor
                .document()
                .body()
                .get(start.paragraph)
                .map(|p| p.id())
        };
        if let Some(paragraph) = paragraph {
            self.replace_found(
                &desk_model::Found {
                    paragraph,
                    index: start.paragraph,
                    range: start.offset..end.offset,
                    story: None,
                },
                with,
            );
        }
    }

    fn changed(&self) {
        self.follow_points();
        self.follow_mask();
        self.follow_placing();
        self.follow_media();
        let callbacks = self.state.borrow().on_change.clone();
        for callback in callbacks {
            callback();
        }
    }

    /// Marks the text under comments and puts their marks in the margin,
    /// in the colours of their authors, again when the author of this
    /// computer is renamed (W149, W150).
    pub fn show_comment_marks(&self) {
        let local = crate::comments_page::author();
        let (marks, bars) = self.change_view(&local);
        self.view.set_change_marks(marks);
        self.view.set_change_bars(bars);
        self.show_surface_comments();
        if self.state.borrow().comments_hidden {
            self.view.set_comment_marks(Vec::new());
            self.view.set_comment_flags(Vec::new());
            return;
        }
        let color = self.comment_colors(&local);
        self.view.set_comment_marks(
            self.comment_marks()
                .into_iter()
                .map(|(id, r)| (r, color(id)))
                .collect(),
        );
        self.view.set_comment_flags(
            self.comment_flags()
                .into_iter()
                .map(|f| CommentFlag {
                    at: f.at,
                    corner: f.corner,
                    color: color(f.id),
                })
                .collect(),
        );
    }

    fn show_pages(&self) {
        let (pages, invisibles, text) = {
            let state = self.state.borrow();
            // A screen reader reads the fields of the preview as they show
            // (MAL-04).
            let filled = state
                .merge_preview
                .as_ref()
                .and_then(|preview| merge::filled(state.editor.document(), preview));
            let text = AccessText::new(
                filled.as_ref().unwrap_or(state.editor.document()),
                &state.layout,
            );
            let invisibles = if state.invisibles {
                text_nav::invisibles(state.editor.document(), &state.layout)
            } else {
                Vec::new()
            };
            (
                DisplayList::pages(Self::main_layout(&state)),
                invisibles,
                text,
            )
        };
        self.view.set_book(self.facing_pages());
        if self.is_spreadsheet() {
            self.view.set_sheets();
        } else {
            self.view.set_alone(self.is_presentation());
        }
        self.view.set_pages(pages);
        self.view.set_empty_galleries(self.empty_galleries());
        self.show_player();
        // They are drawn with the names of the tables in their places.
        self.state.borrow_mut().raised_name = None;
        self.show_reference_tabs();
        self.view.set_invisibles(invisibles);
        self.show_comment_marks();
        self.show_outlines();
        self.show_guides();
        self.view.access().set_text(text.clone());
        self.state.borrow_mut().access = text;
    }

    /// Gives the keyboard back to the document.
    pub fn focus(&self) {
        self.view.area().grab_focus();
    }

    /// Shows or hides the invisible characters (INT-10).
    pub fn set_show_invisibles(&self, show: bool) {
        self.state.borrow_mut().invisibles = show;
        self.show_pages();
    }

    /// Shows or hides the lines between linked text boxes (VMI-03).
    pub fn set_show_connection_lines(&self, show: bool) {
        self.state.borrow_mut().connection_lines = show;
        self.show_objects();
    }

    /// Calls `f` whenever the selection moves, or the formatting that text
    /// typed at the cursor takes changes.
    pub fn connect_selection_changed(&self, f: impl Fn() + 'static) {
        self.state.borrow_mut().on_select.push(Rc::new(f));
    }

    fn selection_changed(&self) {
        self.follow_points();
        self.follow_mask();
        self.follow_placing();
        self.follow_media();
        // An animation plays while its drawing alone is selected (W117).
        let playing = self.state.borrow().playing.as_ref().map(|p| p.id());
        if let Some(id) = playing
            && self.state.borrow().objects != [id]
        {
            self.stop_drawing_animation();
        }
        // And that of a 3D model while it alone is (W116).
        let model = self.state.borrow().model_playing.as_ref().map(|p| p.id());
        if let Some(id) = model
            && self.state.borrow().objects != [id]
        {
            self.stop_model_animation();
        }
        self.speak_review_marks();
        let callbacks = self.state.borrow().on_select.clone();
        for callback in callbacks {
            callback();
        }
    }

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
        let styles = document.styles();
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
        let (style, mut attrs) = paragraph.format_at(at);
        if start == end
            && object_text.is_none()
            && let Some(pending) = &state.pending
        {
            attrs.merge(pending);
        }
        let format = styles.resolve_paragraph(paragraph.style(), paragraph.attrs());
        Format {
            character: styles.resolve_character(paragraph.style(), style, &attrs),
            list: format.list_style.and_then(|id| styles.list(id)).cloned(),
            paragraph: format,
            style: Some(paragraph.style()),
            text_settings: document.text_settings().clone(),
            setup: *document.page_setup(),
            layout: document.layout_at(start.paragraph).1,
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
            link: match state.objects.first() {
                Some(id) if state.story.is_none() => {
                    document.objects().get(*id).and_then(|o| o.link.clone())
                }
                _ => link_at(document, start).map(|(link, _)| link),
            },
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
            object: self.object_info(),
            object_text: texts.iter().any(|text| text.has_text),
            object_texts: texts
                .iter()
                .map(|text| {
                    let paragraph = &text.paragraph;
                    let (style, attrs) = paragraph.format_at(text.at);
                    let format = styles.resolve_paragraph(paragraph.style(), paragraph.attrs());
                    ObjectText {
                        character: text
                            .has_text
                            .then(|| styles.resolve_character(paragraph.style(), style, &attrs)),
                        list: format.list_style.and_then(|id| styles.list(id)).cloned(),
                        paragraph: format,
                    }
                })
                .collect(),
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
        let first = |id: &desk_model::NodeId| {
            let object = document.objects().get(*id)?;
            if let Some(mark) = marks.get(id) {
                return Some(SelectedText {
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
            let paragraph = paragraphs.into_iter().next().unwrap_or_else(|| {
                // A shape with no text: how its first text is set.
                let style = document.styles().default_paragraph();
                let attrs = ParaAttrs {
                    alignment: Some(desk_model::Alignment::Center),
                    ..ParaAttrs::default()
                };
                desk_model::Paragraph::from_runs(object.id, style, attrs, [])
                    .unwrap_or_else(|_| desk_model::Paragraph::new(object.id, style))
            });
            Some(SelectedText {
                at: usize::from(!paragraph.is_empty()),
                paragraph,
                has_text,
            })
        };
        state.objects.iter().filter_map(first).collect()
    }

    /// Whether the selected objects have text that the Text tab of the
    /// Inspector formats: a text box, a shape with text in it, or an
    /// equation in the line of a text.
    pub fn selected_objects_have_text(&self) -> bool {
        let state = self.state.borrow();
        let document = state.editor.document();
        state.story.is_none()
            && state.objects.iter().any(|id| {
                !document.story_paragraphs(Story::TextBox(*id)).is_empty()
                    || document
                        .objects()
                        .get(*id)
                        .is_some_and(objects::is_equation_in_text)
            })
    }

    /// Formats the whole text of each selected shape and text box, as the
    /// Text tab of the Inspector and the keys do with objects selected
    /// (OBJ-13). False when no object is selected, and the change is for
    /// the text.
    pub(crate) fn format_object_texts(
        &self,
        name: &str,
        change: impl Fn(
            &mut desk_model::Edit,
            desk_model::Position,
            desk_model::Position,
        ) -> Result<(), ModelError>,
    ) -> bool {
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
        if !heads.is_empty() || !marks.is_empty() {
            self.format_edit(name, |edit| {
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

    /// The word at the cursor or the start of the selection, when there is
    /// one: what Never Hyphenate takes.
    pub fn word_at_cursor(&self) -> Option<String> {
        let state = self.state.borrow();
        let document = state.editor.document();
        let (start, _) = state.selection.ordered();
        let text = document.body().get(start.paragraph)?.text();
        desk_lang::words(&text)
            .into_iter()
            .find(|r| r.start <= start.offset && start.offset <= r.end)
            .map(|r| text[r].to_owned())
    }

    /// The paragraph styles of the document, by name.
    pub fn paragraph_styles(&self) -> Vec<(StyleId, String)> {
        let state = self.state.borrow();
        let mut styles: Vec<_> = state
            .editor
            .document()
            .styles()
            .iter()
            .filter(|s| s.family() == StyleFamily::Paragraph)
            .map(|s| (s.id(), s.name().to_owned()))
            .collect();
        styles.sort_by_key(|s| s.1.to_lowercase());
        styles
    }

    /// The character styles of the document, by name.
    pub fn character_styles(&self) -> Vec<(StyleId, String)> {
        let state = self.state.borrow();
        let mut styles: Vec<_> = state
            .editor
            .document()
            .styles()
            .iter()
            .filter(|s| s.family() == StyleFamily::Character)
            .map(|s| (s.id(), s.name().to_owned()))
            .collect();
        styles.sort_by_key(|s| s.1.to_lowercase());
        styles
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

    /// Changes the case of the selected characters, as one action of the
    /// history, as Edit > Transformations does in Pages 15.4 (W054).
    pub fn change_case(&self, case: desk_model::CaseChange) {
        let name = match case {
            desk_model::CaseChange::Upper => "Make Upper Case",
            desk_model::CaseChange::Lower => "Make Lower Case",
            desk_model::CaseChange::Capitalize => "Capitalize",
        };
        self.format_ranges(name, |edit, from, to| {
            edit.change_case(from, to, case).map(|_| ())
        });
    }

    /// Makes the quotes of the selection, or of the whole text when
    /// nothing is selected, those of the preferences, straight or curly,
    /// as one action of the history (PXV-08), and with smart quotes two or
    /// three hyphens an em dash. It is what Replace in Selection and
    /// Replace All of the substitutions of macOS do with smart quotes and
    /// dashes for Pages 15.4.
    pub fn convert_quotes(&self) {
        let preferences = crate::preferences::get();
        let (style, dashes) = (preferences.quotes, preferences.smart_quotes);
        let name = "Convert Quotes";
        // Inside a text box with nothing selected, as with a selection:
        // the whole text is that of the body.
        if !self.selection().is_empty() || self.has_selected_objects() || self.story().is_some() {
            self.format_ranges(name, |edit, from, to| {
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

    /// Changes the margins of the page, as one action of the history
    /// (FMT-18). With `keep_indents`, how far each edge of the text moved
    /// in, in points, the paragraphs of the selection change their indents
    /// so that they stay where they are on the page.
    pub fn set_margins(
        &self,
        name: &str,
        setup: desk_model::PageSetup,
        keep_indents: Option<(f64, f64)>,
    ) {
        let ranges = self.ranges();
        self.format_edit(name, move |edit| {
            edit.set_page_setup(setup)?;
            let Some((left, right)) = keep_indents else {
                return Ok(());
            };
            for (start, end) in ranges {
                let document = edit.document();
                let from = at_spot(document, start)?;
                let to = at_spot(document, end)?;
                for (id, _) in document.paragraph_ranges(from, to)? {
                    let paragraph = edit.document().paragraph(id)?;
                    let format = edit
                        .document()
                        .styles()
                        .resolve_paragraph(paragraph.style(), paragraph.attrs());
                    let indent = |value: Length, shift: f64| {
                        Length::from_pt((value.to_pt() - shift).max(0.0))
                    };
                    let at = desk_model::Position::new(id, 0);
                    edit.set_paragraph_attrs(
                        at,
                        at,
                        &ParaAttrs {
                            left_indent: Some(indent(format.left_indent, left)),
                            right_indent: Some(indent(format.right_indent, right)),
                            ..ParaAttrs::default()
                        },
                    )?;
                }
            }
            Ok(())
        });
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
        if info.is_some_and(|info| objects::is_equation_in_text(&info.object)) {
            return false;
        }
        self.arrange_objects(name, |edit, ids| {
            for &id in ids {
                edit.style_object_text(id, styling)?;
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
            Some(StyleFamily::Character) => {
                if clean
                    && !self.style_selected_objects(
                        "Character Style",
                        desk_model::TextStyling::Character {
                            style: Some(style),
                            clean: true,
                        },
                    )
                {
                    self.format_ranges("Character Style", |edit, from, to| {
                        edit.set_character_style(from, to, Some(style))?;
                        edit.clear_character_attrs(from, to)
                    });
                } else {
                    self.set_character_style(Some(style));
                }
            }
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
        self.format_ranges("List Style", |edit, from, to| {
            edit.set_list_style(from, to, style)
        });
    }

    /// The text that the Writing Tools look up (INT-20): the selection,
    /// or the word at the cursor.
    pub fn lookup_text(&self) -> String {
        let selection = self.selection();
        if !selection.is_empty() {
            return self.selected_text();
        }
        let word = self.unit_at(selection.focus, Unit::Word);
        let (start, end) = word.ordered();
        let state = self.state.borrow();
        state
            .editor
            .document()
            .body()
            .get(start.paragraph)
            .filter(|_| start.paragraph == end.paragraph)
            .and_then(|p| p.text().get(start.offset..end.offset).map(str::to_owned))
            .unwrap_or_default()
            .trim()
            .to_owned()
    }

    /// The counts of the document, and of the selection when there is
    /// one (INT-20).
    pub fn statistics(&self) -> (desk_model::Statistics, Option<desk_model::Statistics>) {
        let all = self.state.borrow().editor.document().statistics();
        (all, self.selection_statistics())
    }

    /// The counts of the text selected, when there is some (DOC-20).
    pub fn selection_statistics(&self) -> Option<desk_model::Statistics> {
        let state = self.state.borrow();
        let document = state.editor.document();
        let (start, end) = state.selection.ordered();
        (start != end)
            .then(|| {
                document
                    .statistics_between(start.position(document)?, end.position(document)?)
                    .ok()
            })
            .flatten()
    }

    /// The lines of the document, and of the selection when there is one
    /// (DOC-20).
    pub fn line_counts(&self) -> (usize, Option<usize>) {
        let state = self.state.borrow();
        let (start, end) = state.selection.ordered();
        let selected = (start != end).then(|| {
            state
                .layout
                .lines_between((start.paragraph, start.offset), (end.paragraph, end.offset))
        });
        (state.layout.line_count(), selected)
    }

    /// Everything that a search finds in the document, and in its
    /// headers, footers and notes (TXT-12, TXT-13).
    pub fn find(&self, query: &desk_model::Query) -> Vec<desk_model::Found> {
        let stories = self.all_stories();
        let state = self.state.borrow();
        Self::main_document(&state).find_everywhere(query, &stories)
    }

    /// The headers, footers, notes, text boxes and shapes with text that
    /// the pages show.
    pub fn all_stories(&self) -> Vec<Story> {
        stories::story_pages(Self::main_layout(&self.state.borrow()))
            .into_iter()
            .map(|(story, _)| story)
            .collect()
    }

    /// Whether any text uses a style: in the body, or in a header, a
    /// footer, a note, a text box or a shape, or a title or a caption, one
    /// turned off too (STY-09).
    pub fn style_used(&self, style: StyleId) -> bool {
        let stories = self.all_stories();
        let state = self.state.borrow();
        let document = Self::main_document(&state);
        !document.style_uses(style).is_empty()
            || stories.iter().any(|&story| {
                !document
                    .with_body(document.story_paragraphs(story))
                    .style_uses(style)
                    .is_empty()
            })
            || document.objects().use_style(style)
    }

    /// Selects a piece of text that a search found, and shows it, in the
    /// header, footer or note it is in.
    pub fn select_found(&self, found: &desk_model::Found) {
        self.go_to_story(found.story);
        self.state.borrow_mut().typing = false;
        self.select(Selection {
            anchor: Spot {
                paragraph: found.index,
                offset: found.range.start,
            },
            focus: Spot {
                paragraph: found.index,
                offset: found.range.end,
            },
        });
    }

    /// Scrolls to the selection (Jump to Selection).
    pub fn show_selection(&self) {
        let selection = self.selection();
        self.select(selection);
    }

    /// The page, from 0, that a piece of text is on.
    pub fn page_of(&self, found: &desk_model::Found) -> Option<usize> {
        let state = self.state.borrow();
        let layout = Self::main_layout(&state);
        match found.story {
            Some(story) => stories::story_pages(layout)
                .into_iter()
                .find(|(s, _)| *s == story)
                .map(|(_, page)| page),
            None => {
                let spot = Spot {
                    paragraph: found.index,
                    offset: found.range.start,
                };
                text_nav::caret(layout, spot).map(|c| c.page)
            }
        }
    }

    /// Replaces a piece of text that a search found, as one action of the
    /// history, and puts the cursor after it.
    pub fn replace_found(&self, found: &desk_model::Found, with: &str) {
        self.go_to_story(found.story);
        let before = self.selection();
        let result = self.state.borrow_mut().editor.edit("Replace", |edit| {
            let after = edit.replace_found(found, with)?;
            Ok(Spot::of(edit.document(), after))
        });
        self.finish_edit(before, result);
    }

    /// Replaces everything a search finds, in the body and in the
    /// headers, footers and notes, as one action of the history, and
    /// gives how many pieces were replaced.
    pub fn replace_all(&self, query: &desk_model::Query, with: &str) -> usize {
        self.leave_story(None);
        let before = self.selection();
        let stories: Vec<Story> = stories::story_pages(&self.state.borrow().layout)
            .into_iter()
            .map(|(story, _)| story)
            .collect();
        let mut count = 0;
        let result = self.state.borrow_mut().editor.edit("Replace All", |edit| {
            count = edit.replace_everywhere(query, with, &stories)?;
            let last = edit.document().body().len().saturating_sub(1);
            let (start, _) = before.ordered();
            let paragraph = start.paragraph.min(last);
            let length = edit.document().body().get(paragraph).map_or(0, |p| p.len());
            Ok(Some(Spot::new(paragraph, start.offset.min(length))))
        });
        if count > 0 {
            self.finish_edit(before, result);
        }
        count
    }

    /// The styles of the document.
    pub fn styles(&self) -> desk_model::Styles {
        self.state.borrow().editor.document().styles().clone()
    }

    /// The selected ranges: the selection, then those that Select All
    /// Uses added.
    fn ranges(&self) -> Vec<(Spot, Spot)> {
        let state = self.state.borrow();
        std::iter::once(&state.selection)
            .chain(&state.others)
            .map(Selection::ordered)
            .collect()
    }

    /// Changes each selected range as one action of the history.
    fn format_ranges(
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
        let ranges = self.ranges();
        self.format_edit(name, move |edit| {
            for (start, end) in ranges {
                let document = edit.document();
                let from = at_spot(document, start)?;
                let to = at_spot(document, end)?;
                change(edit, from, to)?;
            }
            Ok(())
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

    /// The positions of the selection in the model.
    pub fn selected_positions(&self) -> Option<(desk_model::Position, desk_model::Position)> {
        let (start, end) = self.selection().ordered();
        let state = self.state.borrow();
        let document = state.editor.document();
        Some((start.position(document)?, end.position(document)?))
    }

    /// Where the formatting at the selection differs from its styles.
    pub fn overrides(&self) -> desk_model::Overrides {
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
        let (start, end) = self.selection().ordered();
        let state = self.state.borrow();
        let paragraph = state.editor.document().body().get(start.paragraph)?;
        let at = if start == end || start.offset >= paragraph.len() {
            start.offset
        } else {
            start.offset + 1
        };
        paragraph.format_at(at).0
    }

    /// Takes the style of the text at the selection (STY-08).
    pub fn copy_style(&self) -> Option<desk_model::CopiedStyle> {
        let (start, _) = self.selected_positions()?;
        self.state.borrow().editor.document().copy_style(start).ok()
    }

    /// Pastes a copied style over the selection.
    pub fn paste_style(&self, copied: &desk_model::CopiedStyle) {
        self.format_ranges("Paste Style", |edit, from, to| {
            edit.paste_style(from, to, copied)
        });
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
    fn format_edit(
        &self,
        name: &str,
        change: impl FnOnce(&mut desk_model::Edit) -> Result<(), ModelError>,
    ) {
        if self.refuse_if_locked() {
            return;
        }
        if let Err(error) = self.format_edit_quiet(name, change) {
            glib::g_warning!("desk", "cannot format: {error}");
        }
    }

    /// Changes formatting as one action of the history, keeping the
    /// selection, and gives back the error of a refused change.
    fn format_edit_quiet(
        &self,
        name: &str,
        change: impl FnOnce(&mut desk_model::Edit) -> Result<(), ModelError>,
    ) -> Result<(), ModelError> {
        let selection = self.selection();
        let depth = self.state.borrow().editor.recorded();
        let result = self.state.borrow_mut().editor.edit(name, |edit| {
            let before = equations::looks(edit.document());
            change(edit)?;
            equations::follow_text(edit, &before)
        });
        self.state.borrow_mut().typing = false;
        match result {
            // Formatting that was there already changes nothing.
            Ok(()) if self.state.borrow().editor.recorded() == depth => {}
            Ok(()) => {
                self.state.borrow_mut().record(selection, selection);
                self.after_change(selection);
            }
            Err(error) => return Err(error),
        }
        Ok(())
    }

    /// Sets the selection and shows it.
    fn select(&self, selection: Selection) {
        let mut moved = false;
        let (rects, caret) = {
            let mut state = self.state.borrow_mut();
            let document = state.editor.document();
            let selection = text_nav::out_of_hidden(
                document,
                Selection {
                    anchor: text_nav::clamp(document, selection.anchor),
                    focus: text_nav::clamp(document, selection.focus),
                },
            );
            if state.selection != selection {
                moved = true;
                state.pending = None;
                if !state.adding {
                    state.others.clear();
                }
            }
            state.selection = selection;
            let mut rects = text_nav::selection_rects(&state.layout, &selection);
            for other in &state.others {
                rects.extend(text_nav::selection_rects(&state.layout, other));
            }
            (rects, text_nav::caret(&state.layout, selection.focus))
        };
        // A click or a move ends a sequence of dead keys, as in GtkTextView.
        if moved && self.state.borrow().composing {
            self.compose.reset();
        }
        // The selected cells of a table, in place of the text's.
        let (rects, caret) = match self.cell_rects() {
            Some(cells) => (cells, None),
            None => (rects, caret),
        };
        self.view.set_marks(rects, caret);
        let (focus, range) = {
            let state = self.state.borrow();
            let document = state.editor.document();
            let selection = state.selection;
            let offset = |spot| state.access.offset_of(document, spot);
            let (start, end) = selection.ordered();
            let range = (!selection.is_empty()).then(|| (offset(start), offset(end)));
            (offset(selection.focus), range)
        };
        self.view.access().set_caret(focus, range);
        let skip = self.state.borrow().squiggle_skip;
        if skip.is_some_and(|s| s != self.state.borrow().selection.focus) {
            self.update_squiggles();
        }
        self.selection_changed();
        self.show_objects();
        // A page layout document has no body text, so the cursor of its
        // body, on the first page, does not scroll there.
        let body_only = self.is_page_layout() && self.story().is_none();
        if let Some(caret) = caret.filter(|_| !self.has_selected_objects() && !body_only) {
            self.view.scroll_to(&caret);
            if let Some((x, y, w, h)) =
                self.view
                    .to_area_rect(caret.page, (caret.x, caret.top), (caret.x, caret.bottom))
            {
                self.im.set_cursor_location(&gdk::Rectangle::new(
                    x as i32, y as i32, w as i32, h as i32,
                ));
            }
        }
    }

    /// Moves the cursor, or the end of the selection with Shift.
    fn move_to(&self, spot: Spot, extend: bool, keep_goal: bool) {
        self.state.borrow_mut().typing = false;
        let goal = self.state.borrow().goal;
        let anchor = if extend {
            self.selection().anchor
        } else {
            spot
        };
        self.select(Selection {
            anchor,
            focus: spot,
        });
        if keep_goal {
            self.state.borrow_mut().goal = goal;
        } else {
            self.state.borrow_mut().goal = None;
        }
    }

    fn handle_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        // A sheet has no text of its own: with nothing selected the key is
        // for the window, so that Tab leaves the sheet.
        if self.is_spreadsheet() && self.story().is_none() {
            return false;
        }
        let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
        let control = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
        let (document, layout, selection) = {
            let state = self.state.borrow();
            (
                state.editor.snapshot(),
                state.layout.clone(),
                state.selection,
            )
        };
        let focus = selection.focus;
        let (start, end) = selection.ordered();
        // Without Shift, an arrow first collapses a selection to its side.
        let collapse = |forward: bool| {
            (!shift && !selection.is_empty()).then_some(if forward { end } else { start })
        };
        let alt = modifiers.contains(gdk::ModifierType::ALT_MASK);
        // In vertical text, Down and Up go along the line, which the page
        // laid out has across, and Left goes to the next line (W071).
        let key = if layout.setup.turns_text() {
            vertical_arrow(key)
        } else {
            key
        };
        match key {
            // In a list, Alt+Shift+Right and Alt+Shift+Left change the
            // level of the item alone, as Option-Tab does in Pages:
            // Alt+Tab belongs to GNOME (LST-02).
            gdk::Key::Right | gdk::Key::KP_Right | gdk::Key::Left | gdk::Key::KP_Left
                if alt
                    && shift
                    && !control
                    && self.change_list_level(
                        // Toward the text: from right to left, Left goes
                        // deeper (W071).
                        if matches!(key, gdk::Key::Left | gdk::Key::KP_Left)
                            != rtl_at(&document, focus)
                        {
                            -1
                        } else {
                            1
                        },
                        false,
                    ) => {}
            gdk::Key::Left | gdk::Key::KP_Left | gdk::Key::Right | gdk::Key::KP_Right => {
                // The arrows go the way the paragraph reads: from right to
                // left, Left goes on through the text (W071).
                let right = matches!(key, gdk::Key::Right | gdk::Key::KP_Right);
                let forward = right != rtl_at(&document, focus);
                let spot = collapse(forward).unwrap_or_else(|| {
                    if control {
                        text_nav::move_word(&document, focus, forward)
                    } else {
                        text_nav::move_char(&document, focus, forward)
                    }
                });
                self.move_to(spot, shift, false);
            }
            gdk::Key::Up | gdk::Key::KP_Up | gdk::Key::Down | gdk::Key::KP_Down => {
                let down = matches!(key, gdk::Key::Down | gdk::Key::KP_Down);
                // Alt, as Option in Pages, goes to the edge of the
                // paragraph too (TXT-03).
                if control || modifiers.contains(gdk::ModifierType::ALT_MASK) {
                    self.move_to(
                        text_nav::paragraph_edge(&document, focus, down),
                        shift,
                        false,
                    );
                } else {
                    let goal = self.goal_for(&layout, focus);
                    let spot = text_nav::move_line(&layout, focus, goal, down, 1);
                    self.move_to(spot, shift, true);
                    self.state.borrow_mut().goal = Some(goal);
                }
            }
            gdk::Key::Page_Up
            | gdk::Key::Page_Down
            | gdk::Key::KP_Page_Up
            | gdk::Key::KP_Page_Down => {
                let down = matches!(key, gdk::Key::Page_Down | gdk::Key::KP_Page_Down);
                let goal = self.goal_for(&layout, focus);
                // About a screenful of lines of the size of this one.
                let lines = text_nav::caret(&layout, focus).map_or(20, |c| {
                    let height = (c.bottom - c.top).max(1.0)
                        * self.view.zoom()
                        * crate::geometry::PIXELS_PER_POINT;
                    ((self.view.widget().height() as f64 / height) as usize).max(1)
                });
                let spot = text_nav::move_line(&layout, focus, goal, down, lines);
                self.move_to(spot, shift, true);
                self.state.borrow_mut().goal = Some(goal);
            }
            gdk::Key::Home | gdk::Key::KP_Home => {
                let spot = if control {
                    text_nav::document_edge(&document, false)
                } else {
                    text_nav::line_edge(&layout, focus, false)
                };
                self.move_to(spot, shift, false);
            }
            gdk::Key::End | gdk::Key::KP_End => {
                let spot = if control {
                    text_nav::document_edge(&document, true)
                } else {
                    text_nav::line_edge(&layout, focus, true)
                };
                self.move_to(spot, shift, false);
            }
            gdk::Key::BackSpace => self.delete(false, control),
            gdk::Key::Delete | gdk::Key::KP_Delete => {
                if shift && !selection.is_empty() {
                    self.cut();
                } else {
                    self.delete(true, control);
                }
            }
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter => {
                if shift {
                    // A line break inside the paragraph.
                    self.replace_selection("Typing", &LINE_BREAK.to_string());
                } else {
                    self.split();
                }
            }
            gdk::Key::Tab | gdk::Key::ISO_Left_Tab if !control => {
                // In a list, Tab and Shift-Tab change the level of the
                // item and the items under it (LST-02).
                let by = if shift { -1 } else { 1 };
                if !self.change_list_level(by, true) {
                    self.replace_selection("Typing", "\t");
                }
            }
            gdk::Key::Insert if shift => self.paste(),
            gdk::Key::Insert if control => self.copy(),
            _ => return false,
        }
        true
    }

    fn goal_for(&self, layout: &DocumentLayout, focus: Spot) -> f64 {
        self.state
            .borrow()
            .goal
            .or_else(|| text_nav::caret(layout, focus).map(|c| c.x))
            .unwrap_or(0.0)
    }

    fn connect_keyboard(&self) {
        let keys = gtk::EventControllerKey::new();
        keys.set_im_context(Some(&self.im));
        let weak = self.downgrade();
        keys.connect_key_pressed(move |keys, key, _, modifiers| {
            let Some(this) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            // Since GTK 4.20 the input method of Wayland leaves dead keys
            // and Compose to an input method of the compositor. Without
            // one, as in KDE Plasma by default, they reach this handler
            // and the accent was lost: "não" came out "nao". They start a
            // sequence of the context that GTK used for them before.
            if crate::compose::is_compose_key(key)
                && keys
                    .current_event()
                    .is_some_and(|event| this.compose.filter_keypress(&event))
            {
                this.state.borrow_mut().composing = true;
                return glib::Propagation::Stop;
            }
            // Esc takes the cursor from a header, footer or note back to
            // the body.
            if this.drawing_key(key)
                || this.pen_key(key)
                || this.points_key(key, modifiers)
                || this.mask_key(key, modifiers)
                || this.placing_key(key, modifiers)
            {
                return glib::Propagation::Stop;
            }
            if matches!(
                key,
                gdk::Key::Escape | gdk::Key::Return | gdk::Key::KP_Enter
            ) && this.instant_alpha_on()
            {
                this.stop_instant_alpha();
                return glib::Propagation::Stop;
            }
            // Ctrl+Return leaves the text of a box too, as Command does it
            // in iWork (B-124 AC-14).
            let leaves = key == gdk::Key::Escape
                || (matches!(key, gdk::Key::Return | gdk::Key::KP_Enter)
                    && modifiers.contains(gdk::ModifierType::CONTROL_MASK)
                    && matches!(this.story(), Some(Story::TextBox(_))));
            if leaves && this.story().is_some() {
                let story = this.story();
                this.leave_story(None);
                // The box is then selected, as in Pages, which a press
                // moves (OBJ-13, INT-04).
                if let Some(Story::TextBox(head)) = story {
                    this.select_objects(vec![head]);
                }
                return glib::Propagation::Stop;
            }
            // The keys that edit, in a locked document, only ring the
            // bell (W027); typing does in the input method.
            if matches!(
                key,
                gdk::Key::BackSpace
                    | gdk::Key::Delete
                    | gdk::Key::KP_Delete
                    | gdk::Key::Return
                    | gdk::Key::KP_Enter
                    | gdk::Key::ISO_Enter
            ) && this.refuse_if_locked()
            {
                return glib::Propagation::Stop;
            }
            // A sheet has no pages to turn: these keys scroll it.
            if this.is_spreadsheet()
                && matches!(
                    key,
                    gdk::Key::Page_Up
                        | gdk::Key::KP_Page_Up
                        | gdk::Key::Page_Down
                        | gdk::Key::KP_Page_Down
                        | gdk::Key::Home
                        | gdk::Key::KP_Home
                        | gdk::Key::End
                        | gdk::Key::KP_End
                )
            {
                return glib::Propagation::Proceed;
            }
            if this.table_key(key, modifiers)
                || this.page_key(key, modifiers)
                || this.object_key(key, modifiers)
                || this.handle_key(key, modifiers)
            {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        self.attach(keys);

        // The keys of a sequence begun above go to it before the input
        // method, which would type the letter without its accent.
        let sequence = gtk::EventControllerKey::new();
        sequence.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = self.downgrade();
        sequence.connect_key_pressed(move |sequence, _, _, _| {
            let Some(this) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let composing = this.state.borrow().composing;
            if composing
                && sequence
                    .current_event()
                    .is_some_and(|event| this.compose.filter_keypress(&event))
            {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        self.attach(sequence);

        let focus = gtk::EventControllerFocus::new();
        let weak = self.downgrade();
        focus.connect_enter(move |_| {
            if let Some(this) = weak.upgrade() {
                this.im.focus_in();
                this.view.area().queue_draw();
            }
        });
        let weak = self.downgrade();
        focus.connect_leave(move |_| {
            if let Some(this) = weak.upgrade() {
                this.im.focus_out();
                this.compose.reset();
                this.view.area().queue_draw();
            }
        });
        self.attach(focus);
    }

    fn connect_input_method(&self) {
        // A sequence ends when it gives its letter, or when it is dropped;
        // before the letter is typed, which moves the cursor.
        let weak = self.downgrade();
        let ended = move || {
            if let Some(this) = weak.upgrade() {
                this.state.borrow_mut().composing = false;
            }
        };
        let end = ended.clone();
        self.compose.connect_commit(move |_, _| end());
        self.compose.connect_preedit_end(move |_| ended());
        for context in [
            self.im.upcast_ref::<gtk::IMContext>(),
            self.compose.upcast_ref(),
        ] {
            self.connect_context(context);
        }
    }

    fn connect_context(&self, im: &gtk::IMContext) {
        im.set_client_widget(Some(self.view.area()));
        let weak = self.downgrade();
        im.connect_commit(move |_, text| {
            let Some(this) = weak.upgrade() else {
                return Default::default();
            };
            this.view.set_preedit("");
            // Typing with cells selected goes in the cell (TAB-18).
            if this.type_in_cell(text) {
                return;
            }
            // Typing with objects selected does not reach the text.
            if this.has_selected_objects() {
                return;
            }
            this.replace_selection("Typing", text);
        });
        let weak = self.downgrade();
        im.connect_preedit_changed(move |im| {
            let Some(this) = weak.upgrade() else {
                return Default::default();
            };
            let (text, _, _) = im.preedit_string();
            this.view.set_preedit(&text);
        });
        let weak = self.downgrade();
        im.connect_preedit_end(move |_| {
            if let Some(this) = weak.upgrade() {
                this.view.set_preedit("");
            }
        });
    }

    fn spot_at(&self, x: f64, y: f64) -> Option<Spot> {
        let (page, px, py) = self.view.page_at(x, y)?;
        text_nav::hit(&self.state.borrow().layout, page, px, py)
    }

    /// The selection that a click selects: a cursor, a word or a paragraph.
    fn unit_at(&self, spot: Spot, unit: Unit) -> Selection {
        let document = self.state.borrow().editor.snapshot();
        match unit {
            Unit::Character => Selection::cursor(spot),
            Unit::Word => text_nav::word_at(&document, spot),
            Unit::Paragraph => text_nav::paragraph_at(&document, spot),
        }
    }

    /// Extends a selection that started as `from` to cover `spot`, by
    /// whole units.
    fn extend(&self, from: Selection, spot: Spot) {
        let unit = self.state.borrow().unit;
        let (from_start, from_end) = from.ordered();
        let here = self.unit_at(spot, unit);
        let (here_start, here_end) = here.ordered();
        let selection = if spot < from_start {
            Selection {
                anchor: from_end,
                focus: here_start,
            }
        } else {
            Selection {
                anchor: from_start,
                focus: here_end.max(from_end),
            }
        };
        self.select(selection);
    }

    fn connect_pointer(&self) {
        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_PRIMARY)
            .build();
        let weak = self.downgrade();
        click.connect_pressed(move |gesture, presses, x, y| {
            let Some(this) = weak.upgrade() else {
                return Default::default();
            };
            this.view.area().grab_focus();
            // While Instant Alpha is on, a click on the picture takes out
            // the color under it (OBJ-06).
            if this.press_alpha(x, y)
                || this.press_drawing(x, y)
                || this.press_pen(presses, x, y)
                || this.press_mask(presses, x, y)
                || this.press_placing(presses, x, y)
                || (this.editing_points()
                    && this.press_points(presses, x, y, gesture.current_event_state()))
            {
                this.state.borrow_mut().drag_from = None;
                return;
            }
            // A click on an object selects it, or on a handle of one
            // starts resizing it (OBJ-33).
            if this.press_thread(x, y)
                || this.press_object(presses, x, y, gesture.current_event_state())
            {
                this.state.borrow_mut().drag_from = None;
                return;
            }
            // A click on the mark of a comment in the margin selects its
            // text and shows its bubble (W149).
            if presses == 1 && this.press_comment_mark(x, y) {
                this.state.borrow_mut().drag_from = None;
                return;
            }
            // A click in a header, footer or note puts the cursor there,
            // and a click in the body takes it back (EST-12, EST-13).
            if !gesture
                .current_event_state()
                .contains(gdk::ModifierType::SHIFT_MASK)
            {
                this.press_story(x, y);
            }
            let Some(spot) = this.spot_at(x, y) else {
                return;
            };
            // A double click on the mark of a note goes to the note, and
            // on the mark at the start of the note back to the body.
            if presses == 2 && this.double_click_mark(spot) {
                let mut state = this.state.borrow_mut();
                state.drag_from = None;
                return;
            }
            let modifiers = gesture.current_event_state();
            let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
            let control = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
            {
                // Ctrl and a click start another range, and keep what was
                // selected (TXT-03).
                let mut state = this.state.borrow_mut();
                state.adding = control && !shift;
                if state.adding {
                    let current = state.selection;
                    if !current.is_empty() && !state.others.contains(&current) {
                        state.others.push(current);
                    }
                }
            }
            // A press on the label of a list item selects the item, and a
            // drag of it moves the item to another level (LST-02).
            if presses == 1
                && !shift
                && !control
                && let Some((page, px, py)) = this.view.page_at(x, y)
                && let Some(paragraph) =
                    text_nav::label_at(&this.state.borrow().layout, page, px, py)
            {
                let selection = text_nav::paragraph_at(
                    &this.state.borrow().editor.snapshot(),
                    Spot::new(paragraph, 0),
                );
                this.select(selection);
                let mut state = this.state.borrow_mut();
                let label = state
                    .layout
                    .pages
                    .get(page)
                    .and_then(|p| p.lines.iter().find(|l| l.paragraph == paragraph))
                    .and_then(|l| l.line.label.clone())
                    .map_or(0.0, |label| f64::from(label.start));
                let level = state.editor.document().list_level(paragraph).unwrap_or(0);
                state.typing = false;
                state.drag_from = None;
                state.item_drag = Some(ItemDrag {
                    paragraph,
                    from: px,
                    label,
                    level,
                    target: None,
                });
                return;
            }
            // A click on a link follows it, unless the document's links
            // are inactive (EST-25).
            if presses == 1
                && !shift
                && !control
                && (this.click_toc_entry(spot) || this.follow_link(spot))
            {
                let mut state = this.state.borrow_mut();
                state.adding = false;
                state.drag_from = None;
                return;
            }
            let unit = match presses {
                1 => Unit::Character,
                2 => Unit::Word,
                _ => Unit::Paragraph,
            };
            this.state.borrow_mut().unit = unit;
            this.state.borrow_mut().typing = false;
            if shift && presses == 1 {
                // Shift and a click extend the selection (TXT-03).
                let anchor = this.selection().anchor;
                this.select(Selection {
                    anchor,
                    focus: spot,
                });
                this.state.borrow_mut().drag_from = Some(Selection::cursor(anchor));
            } else {
                let selection = this.unit_at(spot, unit);
                this.select(selection);
                this.state.borrow_mut().drag_from = Some(selection);
            }
        });
        let weak = self.downgrade();
        click.connect_released(move |_, _, _, _| {
            if let Some(this) = weak.upgrade() {
                this.state.borrow_mut().adding = false;
            }
        });
        self.attach(click);

        let drag = gtk::GestureDrag::builder()
            .button(gdk::BUTTON_PRIMARY)
            .build();
        let weak = self.downgrade();
        drag.connect_drag_update(move |gesture, dx, dy| {
            let Some(this) = weak.upgrade() else {
                return Default::default();
            };
            let Some((x, y)) = gesture.start_point() else {
                return;
            };
            this.show_grabbing();
            let copying = cell_drag::copying(gesture.current_event_state());
            if this.drag_cells(dx, dy, copying)
                || this.drag_slider(x + dx, y + dy)
                || this.drag_model(x + dx, y + dy)
                || this.drag_shape_control(x + dx, y + dy)
                || this.drag_alpha(dx, dy)
                || this.drag_drawing(dx, dy)
                || this.drag_pen(dx, dy)
                || this.drag_points(x + dx, y + dy)
                || this.drag_mask(x + dx, y + dy, gesture.current_event_state())
                || this.drag_placing(x + dx, y + dy)
                || this.drag_connection(x + dx, y + dy)
            {
                return;
            }
            if this.drag_guide(x + dx, y + dy) {
                this.state.borrow_mut().drag_from = None;
                return;
            }
            let state = gesture.current_event_state();
            let outward = state.contains(gdk::ModifierType::ALT_MASK);
            if this.drag_marquee(x + dx, y + dy, outward) {
                this.state.borrow_mut().drag_from = None;
                return;
            }
            if this.holds_media_click((dx, dy)) {
                return;
            }
            if this.dragging_objects() {
                this.drag_objects(x + dx, y + dy, gesture.current_event_state());
                return;
            }
            let item_drag = this.state.borrow().item_drag;
            if let Some(drag) = item_drag {
                this.drag_list_item(drag, x + dx, y + dy);
                return;
            }
            let Some(from) = this.state.borrow().drag_from else {
                return;
            };
            if let Some(spot) = this.spot_at(x + dx, y + dy) {
                this.extend(from, spot);
            }
        });
        let weak = self.downgrade();
        drag.connect_drag_end(move |gesture, dx, dy| {
            let Some(this) = weak.upgrade() else {
                return Default::default();
            };
            if let Some((x, y)) = gesture.start_point() {
                let copying = cell_drag::copying(gesture.current_event_state());
                this.end_cell_drag(x + dx, y + dy, copying);
            }
            this.end_object_drag();
            this.end_media_click();
            this.end_slider_drag();
            this.end_model_drag();
            this.end_control_drag();
            this.end_marquee();
            this.end_guide_drag();
            this.end_alpha_drag();
            this.end_pen_drag();
            this.end_drawing_drag();
            this.end_points_drag();
            this.end_mask_drag();
            this.end_placing_drag();
            this.end_connection_drag();
            this.end_item_drag();
            {
                let mut state = this.state.borrow_mut();
                state.drag_from = None;
                state.adding = false;
            }
            // The pointer of what a press does where the drag ended.
            if let Some((x, y)) = gesture.start_point() {
                this.show_pointer(x + dx, y + dy, gesture.current_event_state());
            }
        });
        self.attach(drag);
    }

    /// Shows by the pointer what a press under it does, as GTK names its
    /// pointers: resize over a handle, move over a selected object, the
    /// hand over a link that a click follows, and the text pointer over
    /// text (OBJ-33). Drawing, the pen and Instant Alpha keep their cross.
    /// A drag keeps the pointer it started with, but for the closed hand
    /// of `show_grabbing`, until it ends.
    fn follow_pointer(&self) {
        // Where the pointer last was, to show again what a press does
        // when the selection changes under it.
        let at = Rc::new(std::cell::Cell::new(None));
        let motion = gtk::EventControllerMotion::new();
        let weak = self.downgrade();
        let last = at.clone();
        motion.connect_motion(move |controller, x, y| {
            let Some(this) = weak.upgrade() else { return };
            let state = controller.current_event_state();
            let held = state.intersects(
                gdk::ModifierType::BUTTON1_MASK
                    | gdk::ModifierType::BUTTON2_MASK
                    | gdk::ModifierType::BUTTON3_MASK,
            );
            last.set((!held).then_some((x, y)));
            if !held {
                this.show_pointer(x, y, state);
            }
        });
        let last = at.clone();
        motion.connect_leave(move |_| last.set(None));
        self.attach(motion);
        // Ctrl makes a handle turn its object (B-112).
        let keys = gtk::EventControllerKey::new();
        let (weak, last) = (self.downgrade(), at.clone());
        keys.connect_modifiers(move |_, state| {
            if let (Some(this), Some((x, y))) = (weak.upgrade(), last.get())
                && !this.dragging_objects()
            {
                this.show_pointer(x, y, state);
            }
            glib::Propagation::Proceed
        });
        self.attach(keys);
        let weak = self.downgrade();
        self.connect_selection_changed(move || {
            if let (Some(this), Some((x, y))) = (weak.upgrade(), at.get()) {
                this.show_pointer(x, y, gdk::ModifierType::empty());
            }
        });
    }

    /// Shows the closed hand while something that was taken hold of is
    /// dragged: objects being moved, a control of a shape, the handle
    /// that turns a 3D object, or the label of a list item, as GNOME shows
    /// a drag. Selected cells show theirs (TAB-26).
    fn show_grabbing(&self) {
        let grabbing = {
            let state = self.state.borrow();
            state.model_turn.is_some() || state.control_drag.is_some() || state.item_drag.is_some()
        } || self.moving_objects();
        let area = self.view.area();
        if grabbing && area.cursor().and_then(|c| c.name()).as_deref() != Some("grabbing") {
            area.set_cursor_from_name(Some("grabbing"));
        }
    }

    /// Sets the pointer for a point of the area: see `follow_pointer`.
    fn show_pointer(&self, x: f64, y: f64, state: gdk::ModifierType) {
        if self.drawing_on() || self.pen_on() || self.instant_alpha_on() {
            return;
        }
        pointers::show(self.view.area(), self.pointer_at(x, y, state));
    }

    /// The name of the pointer for a point of the area: see
    /// `follow_pointer`.
    fn pointer_at(&self, x: f64, y: f64, state: gdk::ModifierType) -> &'static str {
        let turning = state.contains(gdk::ModifierType::CONTROL_MASK);
        if let Some(name) = self
            .points_pointer(x, y)
            .or_else(|| self.mask_pointer(x, y))
        {
            return name;
        }
        if let Some(name) = self.object_pointer(x, y, turning) {
            return name;
        }
        // As `follow_link` finds the link a click follows.
        let on_link = self.spot_at(x, y).is_some_and(|spot| {
            let state = self.state.borrow();
            let document = state.editor.document();
            !document.text_settings().links_inactive && link_at(document, spot).is_some()
        });
        if on_link { "pointer" } else { "text" }
    }

    /// Shows the whole address of a link while the pointer is over it, as
    /// a link opens with a click (decided by the owner in review RV,
    /// batch 5).
    fn show_link_addresses(&self) {
        let area = self.view.area();
        area.set_has_tooltip(true);
        let weak = self.downgrade();
        let handler = area.connect_query_tooltip(move |_, x, y, keyboard, tooltip| {
            let Some(this) = weak.upgrade() else {
                return false;
            };
            if keyboard {
                return false;
            }
            let Some(spot) = this.spot_at(f64::from(x), f64::from(y)) else {
                return false;
            };
            let link = {
                let state = this.state.borrow();
                // Over the link, not just after it.
                link_at(state.editor.document(), spot)
                    .filter(|(_, range)| range.contains(&spot.offset))
                    .map(|(l, _)| l)
            };
            match link {
                Some(link) => {
                    tooltip.set_text(Some(&crate::links::shown(&link)));
                    true
                }
                None => false,
            }
        });
        self.state.borrow_mut().attached.handlers.push(handler);
    }

    /// Adds a controller to the view, for as long as the editor lives.
    pub(super) fn attach(&self, controller: impl IsA<gtk::EventController>) {
        let controller = controller.upcast();
        self.view.area().add_controller(controller.clone());
        self.state
            .borrow_mut()
            .attached
            .controllers
            .push(controller);
    }

    /// Blinks the cursor, as GTK text views do, while the window lives.
    fn start_blinking(&self) {
        let blink = self.view.area().settings().is_gtk_cursor_blink();
        if !blink {
            return;
        }
        let view = self.view.downgrade();
        // It stops with the editor, not only with the view.
        let state = Rc::downgrade(&self.state);
        let mut on = true;
        glib::timeout_add_local(Duration::from_millis(600), move || {
            let (Some(view), Some(_)) = (view.upgrade(), state.upgrade()) else {
                return glib::ControlFlow::Break;
            };
            on = !on;
            view.set_caret_on(on);
            glib::ControlFlow::Continue
        });
    }
}

/// Follows a link outside the document and its other documents, as the
/// preferences say (review RV, batch 5): a link to the web opens, asks or
/// never opens, and the first click on one asks which; any other link
/// shows its address and asks.
fn follow_outside(window: Option<&gtk::Window>, link: &str) {
    use crate::links::Follow;
    use crate::preferences::OpenLinks;
    use adw::prelude::{AdwDialogExt, AlertDialogExt};
    let launch = |window: Option<&gtk::Window>, link: &str| {
        gtk::UriLauncher::new(link).launch(window, gtk::gio::Cancellable::NONE, |result| {
            if let Err(error) = result {
                glib::g_warning!("desk", "cannot open the link: {error}");
            }
        });
    };
    let follow = crate::links::follow(link, crate::preferences::get().open_links);
    let dialog = match follow {
        Follow::Open => {
            launch(window, link);
            return;
        }
        Follow::Refuse => {
            if let Some(window) = window {
                window.error_bell();
            }
            return;
        }
        Follow::Confirm => {
            let dialog = adw::AlertDialog::new(
                Some(&tr("Open This Link?")),
                Some(&crate::links::shown(link)),
            );
            dialog.add_response("cancel", &tr("_Cancel"));
            dialog.add_response("open", &tr("_Open"));
            dialog.set_default_response(Some("cancel"));
            dialog
        }
        Follow::Choose => {
            let body = tr("{link}\n\nDesk can open links of documents to the web at once, ask first each time, or never open them. Links to other documents always open. You can change this in Preferences.")
                .replace("{link}", &crate::links::shown(link));
            let dialog = adw::AlertDialog::new(Some(&tr("Open Links to the Web?")), Some(&body));
            dialog.add_response("never", &tr("_Never Open"));
            dialog.add_response("ask", &tr("_Ask First"));
            dialog.add_response("open", &tr("Open at _Once"));
            dialog.set_default_response(Some("ask"));
            dialog
        }
    };
    if !crate::links::is_web(link) {
        dialog.set_response_appearance("open", adw::ResponseAppearance::Destructive);
    } else {
        dialog.set_response_appearance("open", adw::ResponseAppearance::Suggested);
    }
    dialog.set_close_response("cancel");
    let link = link.to_owned();
    let parent = window.cloned();
    dialog.connect_response(None, move |_, response| {
        if follow == Follow::Choose {
            let choice = match response {
                "never" => Some(OpenLinks::Never),
                "ask" => Some(OpenLinks::Ask),
                "open" => Some(OpenLinks::Open),
                _ => None,
            };
            let Some(choice) = choice else { return };
            crate::preferences::change(|p| p.open_links = Some(choice));
            // The click that asked was meant to open the link.
            if choice != OpenLinks::Never {
                launch(parent.as_ref(), &link);
            }
        } else if response == "open" {
            launch(parent.as_ref(), &link);
        }
    });
    dialog.present(window);
}

/// The controllers that an editor added to its view. They go with the
/// editor: a document shown again in the same view, as after Revert or
/// Restore, has an editor of its own, and the controllers of the one
/// before, with its input method, stayed on the view, as its blinking
/// went on (review RV, batch 5).
struct Attached {
    area: glib::WeakRef<gtk::DrawingArea>,
    controllers: Vec<gtk::EventController>,
    handlers: Vec<glib::SignalHandlerId>,
}

impl Drop for Attached {
    fn drop(&mut self) {
        if let Some(area) = self.area.upgrade() {
            for controller in self.controllers.drain(..) {
                area.remove_controller(&controller);
            }
            for handler in self.handlers.drain(..) {
                area.disconnect(handler);
            }
        }
    }
}

/// The most bytes read from the clipboard: what another app offers may
/// be of any size, and was read whole into memory (review RV, batch 5).
const MAX_CLIPBOARD_BYTES: usize = 256 << 20;

/// The bytes of the clipboard as `media_type`, unless there are more than
/// [`MAX_CLIPBOARD_BYTES`].
pub(super) async fn clipboard_bytes(
    clipboard: &gdk::Clipboard,
    media_type: &str,
) -> Result<glib::Bytes, String> {
    let (stream, _) = clipboard
        .read_future(&[media_type], glib::Priority::DEFAULT)
        .await
        .map_err(|e| e.to_string())?;
    read_bounded(&stream, MAX_CLIPBOARD_BYTES).await
}

/// The text of the clipboard, read as [`clipboard_bytes`] are when
/// another app offers it: the text alone was read whole, whatever its
/// size (second review of RV batch 5).
pub(crate) async fn clipboard_text(clipboard: &gdk::Clipboard) -> Option<String> {
    if clipboard.is_local() {
        return clipboard
            .read_text_future()
            .await
            .ok()
            .flatten()
            .map(String::from);
    }
    let types = clipboard.formats().mime_types();
    let (media_type, charset) = text_type(types.iter().map(|t| t.as_str()))?;
    match clipboard_bytes(clipboard, &media_type).await {
        Ok(bytes) => Some(plain_text(&bytes, charset.as_deref())),
        Err(error) => {
            gtk::glib::g_warning!("desk", "cannot paste the text: {error}");
            None
        }
    }
}

/// Of the types a clipboard offers, the one of plain text to read, with
/// its character set when it gives one: UTF-8 first, in any case of
/// letters, then another set, then text with no set.
fn text_type<'a>(types: impl Iterator<Item = &'a str>) -> Option<(String, Option<String>)> {
    let mut best: Option<(u8, String, Option<String>)> = None;
    for media_type in types {
        let lower = media_type.to_ascii_lowercase();
        let (rank, charset) = if lower == "utf8_string" {
            (0, Some("UTF-8".to_string()))
        } else if let Some(params) = lower.strip_prefix("text/plain;") {
            let Some(set) = params
                .split(';')
                .find_map(|p| p.trim().strip_prefix("charset="))
            else {
                continue;
            };
            let set = set.trim_matches('"').to_string();
            let utf8 = set == "utf-8" || set == "utf8";
            (if utf8 { 0 } else { 1 }, Some(set))
        } else if lower == "text/plain" {
            (2, None)
        } else if lower == "string" {
            (3, Some("ISO-8859-1".to_string()))
        } else {
            continue;
        };
        if best.as_ref().is_none_or(|(b, _, _)| rank < *b) {
            best = Some((rank, media_type.to_string(), charset));
        }
    }
    best.map(|(_, media_type, charset)| (media_type, charset))
}

/// The text of the bytes of a plain text in `charset`, without the null
/// that some apps end it with. With no set, UTF-8, or Latin-1 when the
/// bytes are not UTF-8.
fn plain_text(bytes: &[u8], charset: Option<&str>) -> String {
    let text = match charset {
        Some(set) if !set.eq_ignore_ascii_case("utf-8") && !set.eq_ignore_ascii_case("utf8") => {
            glib::convert(bytes, "UTF-8", set)
                .map(|(converted, _)| String::from_utf8_lossy(&converted).into_owned())
                .unwrap_or_else(|_| String::from_utf8_lossy(bytes).into_owned())
        }
        Some(_) => String::from_utf8_lossy(bytes).into_owned(),
        None => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_string(),
            Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
        },
    };
    text.trim_end_matches('\0').to_string()
}

/// The most pixels of a picture pasted from another program: those of the
/// largest the pages draw.
const MAX_PASTED_PIXELS: i64 = 8192 * 8192;

/// The picture of the bytes of a PNG or a JPEG, kept as they are, unless
/// its header gives it more than `most` pixels.
fn picture_of_image(bytes: &[u8], most: i64) -> Result<desk_model::Picture, String> {
    let picture = desk_model::Picture::from_bytes(bytes.to_vec()).ok_or("not a picture")?;
    if i64::from(picture.width()) * i64::from(picture.height()) > most {
        return Err("the picture is too large".to_string());
    }
    Ok(picture)
}

/// The bytes of a stream, read without blocking, or an error past `most`.
async fn read_bounded(
    stream: &impl IsA<gtk::gio::InputStream>,
    most: usize,
) -> Result<glib::Bytes, String> {
    let mut out = Vec::new();
    loop {
        let chunk = stream
            .read_bytes_future(1 << 16, glib::Priority::DEFAULT)
            .await
            .map_err(|e| e.to_string())?;
        if chunk.is_empty() {
            break;
        }
        if out.len() + chunk.len() > most {
            let _ = stream.close_future(glib::Priority::DEFAULT).await;
            return Err(format!("more than {} MB", most >> 20));
        }
        out.extend_from_slice(&chunk);
    }
    let _ = stream.close_future(glib::Priority::DEFAULT).await;
    Ok(glib::Bytes::from_owned(out))
}

/// Who makes the changes that tracking keeps: the author of comments,
/// from the preferences, at the local time (W148).
fn signer() -> desk_model::Signer {
    desk_model::Signer::new(|| (crate::comments_page::author(), crate::comments_page::now()))
}

/// The run of characters of one script of Chinese and Japanese around an
/// offset of a text: kanji, hiragana or katakana (W071).
fn cjk_run(text: &str, offset: usize) -> Option<std::ops::Range<usize>> {
    fn script(c: char) -> Option<u8> {
        match c {
            '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{3005}' => Some(0),
            '\u{3040}'..='\u{309F}' => Some(1),
            '\u{30A0}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' => Some(2),
            _ => None,
        }
    }
    // The character after the offset, or before it at the end of a run;
    // kanji first, which readings go over.
    let after = text.get(offset..)?.chars().next().and_then(script);
    let before = text.get(..offset)?.chars().next_back().and_then(script);
    let kind = if before == Some(0) {
        0
    } else {
        after.or(before)?
    };
    let start = text[..offset]
        .char_indices()
        .rev()
        .take_while(|(_, c)| script(*c) == Some(kind))
        .last()
        .map_or(offset, |(i, _)| i);
    let end = text[offset..]
        .char_indices()
        .find(|(_, c)| script(*c) != Some(kind))
        .map_or(text.len(), |(i, _)| offset + i);
    (start < end).then_some(start..end)
}

/// The arrow key that does on the page laid out what an arrow does on the
/// paper of vertical text, which is that page turned a quarter turn
/// clockwise (W071).
fn vertical_arrow(key: gdk::Key) -> gdk::Key {
    match key {
        gdk::Key::Down => gdk::Key::Right,
        gdk::Key::KP_Down => gdk::Key::KP_Right,
        gdk::Key::Up => gdk::Key::Left,
        gdk::Key::KP_Up => gdk::Key::KP_Left,
        gdk::Key::Left => gdk::Key::Down,
        gdk::Key::KP_Left => gdk::Key::KP_Down,
        gdk::Key::Right => gdk::Key::Up,
        gdk::Key::KP_Right => gdk::Key::KP_Up,
        key => key,
    }
}

/// Whether the paragraph at a spot of the body reads from right to left
/// (W071).
fn rtl_at(document: &desk_model::Document, spot: Spot) -> bool {
    document.body().get(spot.paragraph).is_some_and(|p| {
        document
            .styles()
            .resolve_paragraph(p.style(), p.attrs())
            .direction
            .is_rtl()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w071_a_reading_goes_over_the_kanji_around_the_cursor() {
        let text = "東京へ行く";
        assert_eq!(cjk_run(text, 3), Some(0..6));
        assert_eq!(cjk_run(text, 6), Some(0..6));
        assert_eq!(cjk_run(text, 9), Some(9..12));
        assert_eq!(cjk_run("abc", 1), None);
    }
    use desk_model::{Editor, Language};

    #[test]
    fn what_the_clipboard_offers_is_read_up_to_a_bound() {
        // Review RV, batch 5: what another app offered was read whole,
        // whatever its size.
        let context = glib::MainContext::new();
        let read = |bytes: Vec<u8>, most: usize| {
            let stream = gtk::gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(bytes));
            context
                .with_thread_default(|| context.block_on(read_bounded(&stream, most)))
                .unwrap()
        };
        let small = read(vec![7; 200_000], 300_000).unwrap();
        assert_eq!(small.len(), 200_000);
        assert!(read(vec![7; 400_000], 300_000).is_err());
    }

    #[test]
    fn a_picture_pasted_is_refused_by_its_size_before_it_is_decoded() {
        // Second review of RV batch 5: the picture of another program was
        // decoded whole before its size was checked.
        let pixbuf =
            gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, true, 8, 64, 48)
                .unwrap();
        pixbuf.fill(0x3366_99ff);
        let png = pixbuf.save_to_bufferv("png", &[]).unwrap();
        let picture = picture_of_image(&png, 64 * 48).unwrap();
        assert_eq!((picture.width(), picture.height()), (64, 48));
        // Kept as it is, not decoded and made again.
        assert_eq!(picture.data(), &png[..]);
        assert!(picture_of_image(&png, 64 * 48 - 1).is_err());
        assert!(picture_of_image(b"not a picture", 1 << 20).is_err());
    }

    #[test]
    fn plain_text_is_read_in_the_set_its_type_gives() {
        // Third review of RV batch 5: only types written in lower case were
        // read, and all as UTF-8.
        let pick = |types: &[&str]| text_type(types.iter().copied());
        assert_eq!(
            pick(&["STRING", "text/plain;charset=UTF-8", "TEXT"]),
            Some(("text/plain;charset=UTF-8".into(), Some("utf-8".into())))
        );
        assert_eq!(
            pick(&["text/plain", "STRING"]),
            Some(("text/plain".into(), None))
        );
        assert_eq!(
            pick(&["STRING"]),
            Some(("STRING".into(), Some("ISO-8859-1".into())))
        );
        assert_eq!(pick(&["image/png"]), None);
        assert_eq!(plain_text(b"caf\xe9", Some("ISO-8859-1")), "café");
        assert_eq!(plain_text(b"caf\xe9", None), "café");
        assert_eq!(plain_text("café\0".as_bytes(), None), "café");
    }

    #[test]
    fn an_editor_takes_its_controllers_off_the_view_when_it_goes() {
        // Review RV, batch 5: each document shown again in a view, as after
        // Revert or Restore, added its controllers to those of the one
        // before, which stayed.
        crate::with_gtk(|| {
            let view = crate::view::DocumentView::new();
            let count =
                |view: &crate::view::DocumentView| view.area().observe_controllers().n_items();
            let before = count(&view);
            let first = TextEditor::new(&view, Document::new_word_processing());
            let with_one = count(&view);
            assert!(with_one > before);
            drop(first);
            let second = TextEditor::new(&view, Document::new_word_processing());
            assert_eq!(count(&view), with_one);
            drop(second);
            assert_eq!(count(&view), before);
        });
    }

    #[test]
    fn txt_07_a_misspelling_with_one_suggestion_is_corrected() {
        if desk_lang::speller("en-US").is_none() {
            return;
        }
        let english = CharAttrs {
            language: Some(Language::new("en-US")),
            ..CharAttrs::default()
        };
        let correct = |text: &str| {
            let mut editor = Editor::new(Document::new_word_processing());
            let start = editor.document().start();
            editor
                .edit("Typing", |edit| {
                    let end = edit.insert_text(start, text)?;
                    edit.set_character_attrs(start, end, &english)?;
                    accept_single_suggestion(edit, end)
                })
                .unwrap();
            editor.document().body().get(0).unwrap().text().to_string()
        };
        // The dictionary has one suggestion for "acheive", and three for
        // "recieve".
        assert_eq!(correct("We acheive"), "We achieve");
        assert_eq!(correct("We recieve"), "We recieve");
        assert_eq!(correct("We achieve"), "We achieve");
    }

    #[test]
    fn txt_07_typed_addresses_become_links() {
        fn found(text: &str) -> Option<(&str, String)> {
            typed_address(text).map(|(r, t)| (&text[r], t))
        }
        assert_eq!(
            found("See www.gnome.org"),
            Some(("www.gnome.org", "https://www.gnome.org".into()))
        );
        assert_eq!(
            found("(https://a.b/c),"),
            Some(("https://a.b/c", "https://a.b/c".into()))
        );
        assert_eq!(
            found("Mail me@example.com."),
            Some(("me@example.com", "mailto:me@example.com".into()))
        );
        assert_eq!(
            found("Olá “www.x.pt”"),
            Some(("www.x.pt", "https://www.x.pt".into()))
        );
        for text in ["www.", "http://", "a@b", "@b.c", "gnome.org", "e-mail", ""] {
            assert_eq!(found(text), None, "{text}");
        }
        // In the text, the address before the cursor takes the link,
        // unless it links somewhere already.
        let mut editor = Editor::new(Document::new_word_processing());
        let start = editor.document().start();
        editor
            .edit("Typing", |edit| {
                let end = edit.insert_text(start, "Go to www.gnome.org")?;
                detect_link(edit, end)
            })
            .unwrap();
        let document = editor.document();
        let (link, range) = link_at(document, Spot::new(0, 8)).unwrap();
        assert_eq!(&*link, "https://www.gnome.org");
        assert_eq!(range, 6..19);
        assert!(link_at(document, Spot::new(0, 2)).is_none());
        editor
            .edit("Typing", |edit| {
                let id = edit.document().body().get(0).unwrap().id();
                let at = desk_model::Position::new(id, 19);
                edit.set_link(start, at, Some(Arc::from("#Elsewhere")))?;
                detect_link(edit, at)
            })
            .unwrap();
        let (link, _) = link_at(editor.document(), Spot::new(0, 8)).unwrap();
        assert_eq!(&*link, "#Elsewhere");
    }

    #[test]
    fn est_25_links_name_their_kind_of_place() {
        assert_eq!(link_target("example.com"), "https://example.com");
        assert_eq!(link_target(" http://a.b/c "), "http://a.b/c");
        assert_eq!(link_target("me@example.com"), "mailto:me@example.com");
        assert_eq!(link_target("#Intro"), "#Intro");
        assert_eq!(link_target(""), "");
    }

    #[test]
    fn est_25_est_26_links_and_bookmarks_are_found_in_the_text() {
        let mut editor = Editor::new(Document::new_word_processing());
        let start = editor.document().start();
        editor
            .edit("Text", |edit| {
                let id = start.paragraph;
                edit.insert_text(start, "See the site now")?;
                let at = |o| desk_model::Position::new(id, o);
                edit.set_link(at(4), at(8), Some("https://a.b".into()))?;
                edit.set_link(at(8), at(13), Some("https://a.b".into()))?;
                edit.set_bookmark(at(0), at(3), Some("See".into()))
            })
            .unwrap();
        let document = editor.document();
        let (link, range) = link_at(document, Spot::new(0, 10)).unwrap();
        assert_eq!(&*link, "https://a.b");
        assert_eq!(range, 4..13);
        // At the end of a link, the link is still the one before.
        assert_eq!(link_at(document, Spot::new(0, 13)).unwrap().1, 4..13);
        assert!(link_at(document, Spot::new(0, 2)).is_none());
        let marks = bookmarks(document);
        assert_eq!(marks.len(), 1);
        assert_eq!(&*marks[0].0, "See");
        assert_eq!((marks[0].1, marks[0].2), (Spot::new(0, 0), Spot::new(0, 3)));
    }

    #[test]
    fn est_23_a_new_table_lists_the_headings() {
        let mut editor = Editor::new(Document::new_word_processing());
        let start = editor.document().start();
        editor
            .edit("Styles", |edit| {
                for name in ["Heading 2", "Heading 1", "TOC Heading 1", "Quote"] {
                    edit.new_paragraph_style(name, start, start, false)?;
                }
                Ok(())
            })
            .unwrap();
        let document = editor.document();
        let styles = document.styles();
        let id = |name| styles.by_name(StyleFamily::Paragraph, name).unwrap().id();
        let toc = default_toc(document);
        let levels: Vec<_> = toc.levels.iter().map(|l| (l.style, l.entry)).collect();
        assert_eq!(
            levels,
            [
                (id("Heading 1"), id("TOC Heading 1")),
                (id("Heading 2"), styles.default_paragraph()),
            ]
        );
    }
}
