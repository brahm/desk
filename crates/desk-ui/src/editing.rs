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
use desk_model::{CharAttrs, Document, Editor, ModelError};
use desk_render::DisplayList;
use gtk::prelude::*;
use gtk::{gdk, glib};

use crate::access::AccessText;
use crate::text_nav::{self, Selection, Spot};
use crate::view::{CommentFlag, DocumentView, WeakView};

mod cell_areas;
pub(crate) mod cell_controls;
mod cell_copies;
#[cfg(test)]
mod cell_copies_test;
mod cell_drag;
#[cfg(test)]
mod cell_keys_test;
mod cell_links;
mod cell_pictures;
#[cfg(test)]
mod cell_pictures_test;
mod cell_rules;
mod cell_spelling;
mod cell_typing;
mod changes;
#[cfg(test)]
pub(crate) mod chart_cells_test;
mod chart_copies;
#[cfg(test)]
mod chart_copies_test;
mod chart_data_button;
pub(crate) mod chart_fills;
#[cfg(test)]
mod chart_fills_test;
mod chart_looks;
pub use chart_looks::LooksOf;
mod chart_names;
#[cfg(test)]
mod chart_names_test;
mod chart_parts;
#[cfg(test)]
mod chart_parts_test;
pub(crate) mod chart_references;
pub(crate) mod chart_series;
#[cfg(test)]
mod chart_series_test;
pub(crate) mod chart_turn;
mod clicks;
mod clipboard;
mod comments;
pub use changes::ChangeBubble;
pub use comments::{CommentOn, CommentTarget, ReviewItem};
pub use drawing::{DRAWING_WIDTHS, DrawingPick, DrawingTools};
pub(crate) use gallery::{
    BUTTON_INSET as GALLERY_BUTTON_INSET, BUTTON_RADIUS as GALLERY_BUTTON_RADIUS,
};
pub(crate) use model3d::HANDLE_RADIUS as MODEL_HANDLE_RADIUS;
pub(crate) use shape_controls::CONTROL_RADIUS;
pub use table_bars::BarMenu;
#[cfg(test)]
mod cells_look_test;
mod connections;
mod copied_looks;
mod copies;
mod custom_formats;
mod document_kind;
mod drawing;
mod equations;
mod fields;
mod find;
mod formula;
mod formula_functions;
#[cfg(test)]
mod formula_functions_test;
mod formula_messages;
#[cfg(test)]
mod formula_test;
mod frame_drawing;
mod gallery;
mod growing;
mod guides;
mod handles;
mod keyboard;
mod letters;
mod link_badges;
mod links;
mod list_items;
mod mask;
mod media;
mod merge;
mod model3d;
mod navigate;
mod object_drags;
mod object_info;
mod object_inserts;
mod object_keys;
mod object_looks;
mod object_order;
mod object_presses;
mod objects;
mod outline;
mod page_setup;
mod page_templates;
pub(crate) mod paths;
mod pen;
mod phonetic;
mod picture_colors;
mod placement;
mod player;
mod pointer;
mod pointers;
mod points;
mod printing;
mod proxies;
mod quick_formulas;
#[cfg(test)]
mod quick_formulas_test;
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
mod spelling;
mod stories;
mod surface_comments;
#[cfg(test)]
pub(crate) mod surfaces_test;
mod table_bars;
mod table_commands;
mod table_looks;
mod table_text;
mod tables;
mod text_format;
mod threads;
mod typing;
mod value_suggestions;

pub(crate) use clipboard::clipboard_text;
use clipboard::{clipboard_bytes, forget_copied_text};
pub use fields::FieldKind;
use fields::note_at;
pub use find::{Hit, Match, Place};
pub use letters::{LetterMark, LetterStep};
pub use links::default_toc;
pub(crate) use links::typed_address;
use links::{bookmarks, detect_link, link_at};
use list_items::{ItemDrag, in_list};
pub use mask::PICTURE_SIZES;
pub use merge::MergePreview;
pub use navigate::Navigate;
pub use object_info::ObjectInfo;
pub use object_inserts::{NewShape, ShapeToSave};
pub(crate) use objects::refresh_contour;
pub use outline::OutlineRow;
pub(crate) use page_setup::text_of;
use pointer::Unit;
pub use points::PointChange;
pub(crate) use printing::pdf_target;
pub use quick_formulas::DraggedCalculation;
pub use sections::has_sections_clip;
pub(crate) use speech::say;
pub use table_looks::TableStylesInfo;
pub use tables::CellSelection;
pub use text_format::Format;
pub(crate) use text_format::differ;
pub use typing::BreakKind;

pub use crate::fields::today;

/// The position of the model at a spot.
fn at_spot(document: &Document, spot: Spot) -> Result<desk_model::Position, ModelError> {
    spot.position(document).ok_or(ModelError::IndexOutOfBounds {
        index: spot.paragraph,
        len: document.body().len(),
    })
}

/// The selections before and after each action of the history, with the
/// number that names the action, and the cells to select when it is undone
/// or redone. It keeps as many as the history of the model,
/// [`desk_model::MAX_UNDO`], which drops the oldest beyond that.
#[derive(Debug, Default)]
pub(crate) struct Selections(Vec<Selected>);

/// What to call when what a search found is shown.
type OnFound = Rc<dyn Fn(&Match)>;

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
    /// Whether tables have looks of their own, as last read.
    own_looks: std::cell::RefCell<table_looks::OwnLooks>,
    /// Whether the marks of the comments are hidden (NS-0247).
    comments_hidden: bool,
    /// The boxes of the comments on the sheets and the slides themselves.
    surface_comments: Rc<crate::surface_comments::SurfaceComments>,
    /// The slider, the buttons or the menu of the selected cell.
    cell_control: Rc<cell_controls::CellControl>,
    /// The button below the selected chart.
    chart_data_button: Rc<chart_data_button::ChartDataButton>,
    /// The value of a rule that waits for a click on a cell.
    pick: Option<cell_rules::Pick>,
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
    /// What to call when what a search found is shown (W153).
    on_found: Vec<OnFound>,
    /// Where the last search found something, with the slide when it is in
    /// its notes, until the selection changes.
    found: Option<(Option<usize>, find::Place, find::Place)>,
    /// The text of a word or paragraph that a double or triple click
    /// selected, which a drag then extends by whole words or paragraphs.
    unit: Unit,
    drag_from: Option<Selection>,
    /// A drag of the label of a list item (LST-02, PXV-11).
    item_drag: Option<ItemDrag>,
    /// Selected cells being dragged (TAB-26, PXV-17).
    cell_drag: Option<cell_drag::CellDrag>,
    /// The table whose cells the pointer selects as it goes over them (B-362).
    cell_sweep: Option<desk_model::NodeId>,
    /// The cells marked to move.
    marked_cells: Option<cell_copies::MarkedCells>,
    /// The picture that clicks take colors out of, while Instant Alpha
    /// is on (OBJ-06), and whether a press on it is being dragged.
    alpha_pick: Option<(desk_model::NodeId, bool)>,
    /// The shape being drawn while the pen is on (OBJ-09).
    pen: Option<pen::Pen>,
    /// The table or the chart that the next drag draws, or that is being drawn.
    frame_drawing: Option<frame_drawing::FrameDrawing>,
    /// Drawing, while it is on (W117).
    drawn: Option<drawing::Drawn>,
    /// The tool, the colour and the width of the next line of a drawing.
    drawing_tools: drawing::DrawingTools,
    /// The drawing whose animation is playing.
    playing: Option<drawing::Playing>,
    /// The player of the selected movie or sound (B-124-media).
    player: Option<Rc<player::Player>>,
    /// A press on what was selected, until the pointer moves away.
    click: Option<clicks::Click>,
    /// The parts chosen of a chart, while it alone is selected (GRF-15).
    chosen_elements: Option<(desk_model::NodeId, Vec<desk_model::chart::Element>)>,
    /// Slices of a pie being pulled out.
    slice_drag: Option<chart_series::SliceDrag>,
    /// A chart in 3D being turned.
    scene_turn: Option<chart_turn::SceneTurn>,
    /// The legend of a chart being moved or made wider.
    legend_drag: Option<chart_parts::LegendDrag>,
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
    /// The words that typing corrected, the last at the end.
    corrected: Vec<spelling::Corrected>,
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
    /// The mistakes in the cells of the tables.
    cell_mistakes: cell_spelling::CellMistakes,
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
    object_drag: Option<object_drags::ObjectDrag>,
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
    /// The other places selected in its table, while that is what is selected
    /// (NS-1613).
    more_cells: Option<(CellSelection, Vec<desk_model::table::Area>)>,
    /// The table whose name is drawn above its reference tabs, and how far,
    /// in points (T058).
    raised_name: Option<(desk_model::NodeId, f32)>,
    /// A drag of the bars of a table (B-122).
    bar_drag: Option<table_bars::BarDrag>,
    /// The chart whose cells are being chosen (C5-chart-references).
    chart_references: Option<chart_references::ChartReferences>,
    /// The colors of the series beside the bars, in the table of the data of a
    /// chart.
    samples: Option<Rc<crate::reference_tabs::Samples>>,
    /// Opens the menu of a letter or a number at a point of the area.
    on_bar_menu: Option<Rc<dyn Fn(f64, f64)>>,
    /// The editor of formulas, once one was edited.
    formula_editor: Option<Rc<formula::FormulaEditor>>,
    /// The field of the names of a chart, once one was typed in.
    name_field: Option<Rc<chart_names::NameField>>,
    /// The list of values under the cell being typed in, once one was.
    value_suggestions: Option<Rc<value_suggestions::ValueSuggestions>>,
    /// Where Tab started, for the Return that ends the row.
    tabbed: Option<tables::Tabbed>,
    /// What to call when the formula being edited changes, starts or ends.
    on_formula: Vec<Rc<dyn Fn()>>,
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
    /// The first of the linked text boxes whose text has the cursor.
    fn edited_box(&self) -> Option<desk_model::NodeId> {
        match self.story.as_ref()?.story {
            desk_model::Story::TextBox(id) => Some(id),
            _ => None,
        }
    }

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

/// The page templates of a page layout document, and the template of the
/// page of the selection or in sight (W095).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageTemplatesAt {
    /// The names of the templates, in order.
    pub names: Vec<Arc<str>>,
    /// The template of the page.
    pub current: Option<Arc<str>>,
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

    /// Whether this is an editor.
    fn is(&self, editor: &TextEditor) -> bool {
        std::ptr::eq(self.state.as_ptr(), Rc::as_ptr(&editor.state))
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
            rects.push(at.span());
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
        let (document, layout) = tables::opened(document);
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
                own_looks: std::cell::RefCell::default(),
                comments_hidden: false,
                surface_comments: Rc::default(),
                cell_control: Rc::default(),
                chart_data_button: Rc::default(),
                pick: None,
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
                on_found: Vec::new(),
                found: None,
                unit: Unit::Character,
                drag_from: None,
                item_drag: None,
                cell_drag: None,
                cell_sweep: None,
                marked_cells: None,
                alpha_pick: None,
                pen: None,
                frame_drawing: None,
                drawn: None,
                drawing_tools: drawing::DrawingTools::default(),
                playing: None,
                player: None,
                click: None,
                chosen_elements: None,
                slice_drag: None,
                scene_turn: None,
                legend_drag: None,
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
                corrected: Vec::new(),
                others: Vec::new(),
                adding: false,
                squiggle_skip: None,
                cell_mistakes: cell_spelling::CellMistakes::default(),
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
                more_cells: None,
                raised_name: None,
                bar_drag: None,
                chart_references: None,
                samples: None,
                on_bar_menu: None,
                formula_editor: None,
                name_field: None,
                value_suggestions: None,
                tabbed: None,
                on_formula: Vec::new(),
                screen: None,
                attached: Attached {
                    area: view.area().downgrade(),
                    controllers: Vec::new(),
                    handlers: Vec::new(),
                    layers: Vec::new(),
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
        this.connect_calculation_drop();
        this.connect_fill_drop();
        this.connect_input_method();
        this.start_blinking();
        this.show_link_addresses();
        this.follow_pointer();
        // What shows over the objects keeps its size at every zoom.
        let weak = this.downgrade();
        view.connect_zoom_changed(move |_| {
            let Some(this) = weak.upgrade() else { return };
            if this.has_selected_objects() {
                this.show_objects();
            } else {
                this.show_reference_tabs();
            }
        });
        view.access().set_places(Rc::new(this.downgrade()));
        this.follow_objects();
        this.follow_surface_comments();
        this.follow_cell_controls();
        this.follow_chart_data_button();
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
        let layout = Self::saved_layout(&state);
        layout
            .pages
            .first()
            .map(|page| DisplayList::from_page(&layout, page))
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
        DisplayList::pages(&Self::saved_layout(&state))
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
        // With a series of a chart chosen, all of them.
        if self.choose_every_series() {
            return;
        }
        // With cells selected, those of their table (NS-1597).
        if self.selected_cells().is_some() {
            self.select_table_cells();
            return;
        }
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
            && let Some((x, y, w, h)) = self.view.to_area_rect(
                caret.page,
                (caret.x, caret.top),
                (caret.x + caret.width, caret.bottom),
            )
        {
            chooser.set_pointing_to(Some(&gdk::Rectangle::new(
                x as i32, y as i32, w as i32, h as i32,
            )));
        }
        let weak = self.downgrade();
        chooser.connect_emoji_picked(move |_, text| {
            if let Some(this) = weak.upgrade() {
                this.type_text(text);
            }
        });
        chooser.connect_closed(|chooser| {
            let chooser = chooser.clone();
            glib::idle_add_local_once(move || chooser.unparent());
        });
        chooser.popup();
    }

    /// Undoes the last action.
    pub fn undo(&self) {
        if self.undo_in_formula(true) {
            return;
        }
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
        if self.undo_in_formula(false) {
            return;
        }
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
            let date = |pattern: &str| Some(crate::fields::format_date(pattern, &locale));
            edit.refresh_fields(&file, Some(&date))
        });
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
            let mut guard = self.state.borrow_mut();
            let state = &mut *guard;
            let before = growing::fits(&state.layout);
            state.layout = state.lay_out(state.editor.document());
            if growing::grow(&mut state.editor, &before, &state.layout) {
                state.layout = state.lay_out(state.editor.document());
            }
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

    fn changed(&self) {
        self.follow_points();
        self.show_name();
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

    /// Whether the keyboard is in the document.
    pub(crate) fn has_focus(&self) -> bool {
        self.view.area().is_focus()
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
        {
            let mut state = self.state.borrow_mut();
            state.found = None;
            // Other places stay only with the cells that they were selected with.
            let with = state.more_cells.as_ref().map(|(cells, _)| *cells);
            if with != state.cells {
                state.more_cells = None;
            }
        }
        self.forget_tabs();
        self.suggest_values();
        self.follow_points();
        self.show_name();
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

    /// The styles of the document.
    pub fn styles(&self) -> desk_model::Styles {
        self.state.borrow().editor.document().styles().clone()
    }

    /// The positions of the selection in the model.
    pub fn selected_positions(&self) -> Option<(desk_model::Position, desk_model::Position)> {
        let (start, end) = self.selection().ordered();
        let state = self.state.borrow();
        let document = state.editor.document();
        Some((start.position(document)?, end.position(document)?))
    }

    /// Sets the selection and shows it.
    pub(crate) fn select(&self, selection: Selection) {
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
                // Up and Down go from where a search or a command put the
                // cursor, and not from where they last did.
                state.goal = None;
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
        self.show_read_cells();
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
            if let Some((x, y, w, h)) = self.view.to_area_rect(
                caret.page,
                (caret.x, caret.top),
                (caret.x + caret.width, caret.bottom),
            ) {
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

    /// Lays a widget over the view, for as long as the editor lives.
    fn lay_over(&self, layer: impl IsA<gtk::Widget>) {
        self.view.add_over(&layer);
        let mut state = self.state.borrow_mut();
        state.attached.layers.push(layer.upcast());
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

/// The controllers and the layers that an editor added to its view. They go
/// with the editor: a document shown again in the same view, as after Revert
/// or Restore, has an editor of its own, and the controllers of the one
/// before, with its input method, stayed on the view, as its blinking went on
/// (review RV, batch 5).
struct Attached {
    area: glib::WeakRef<gtk::DrawingArea>,
    controllers: Vec<gtk::EventController>,
    handlers: Vec<glib::SignalHandlerId>,
    layers: Vec<gtk::Widget>,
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
            if let Some(overlay) = area.parent().and_downcast::<gtk::Overlay>() {
                for layer in self.layers.drain(..) {
                    overlay.remove_overlay(&layer);
                }
            }
        }
    }
}

/// Who makes the changes that tracking keeps: the author of comments,
/// from the preferences, at the local time (W148).
fn signer() -> desk_model::Signer {
    desk_model::Signer::new(|| (crate::comments_page::author(), crate::comments_page::now()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_editor_takes_its_controllers_off_the_view_when_it_goes() {
        // Review RV, batch 5: each document shown again in a view, as after
        // Revert or Restore, added its controllers to those of the one
        // before, which stayed.
        crate::with_gtk(|| {
            let view = crate::view::DocumentView::new();
            // With what it lays over the view, as the editor of a formula.
            let count = |view: &crate::view::DocumentView| {
                let overlay = view.area().parent().unwrap();
                let layers = overlay.observe_children().n_items();
                (view.area().observe_controllers().n_items(), layers)
            };
            let before = count(&view);
            let first = TextEditor::new(&view, Document::new_word_processing());
            let with_one = count(&view);
            assert!(with_one.0 > before.0 && with_one.1 > before.1);
            first.insert_table();
            first.edit_cell(Some("=1"));
            assert!(first.formula_open());
            drop(first);
            let second = TextEditor::new(&view, Document::new_word_processing());
            assert_eq!(count(&view), with_one);
            drop(second);
            assert_eq!(count(&view), before);
        });
    }
}
