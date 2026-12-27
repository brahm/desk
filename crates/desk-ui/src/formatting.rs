// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Inspector at the side of a window, as in Pages: it shows the
//! formatting at the selection and changes it. Its Format pane holds what
//! the format bar of interface B had (step 2 of window M+).
//!
//! The toggles of the Format pane (bold, italic, underline, strikethrough
//! and alignment) are actions of the window, which the keyboard shortcuts
//! also run; the rest calls the editor through `editor`.

use crate::arrange_pane::{Around, ArrangePane};
use crate::rows;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::{Alignment, Length, PageSetup, ParaAttrs, ParaFormat, Rgba, StyleId};
use gtk::{gdk, glib};

use crate::chart_pane::ChartGroups;
use crate::editing::{Format, TextEditor};
use crate::effects::Effects;
use crate::i18n::{n_, tr};
use crate::inspector::{Context, Levels, Tab};
use crate::layout_pane::LayoutGroups;
use crate::lists_pane::ListsGroup;
use crate::page_templates_pane::PlaceholderGroup;
use crate::preferences::{self, Units};
use crate::tab_stops::{self, TabStopsGroup};

/// The Arrange tab of the objects that have a placeholder.
fn arrange_tab(arrange: &ArrangePane, placeholder: &PlaceholderGroup) -> Tab {
    let mut groups: Vec<gtk::Widget> = arrange.groups().into_iter().cloned().collect();
    groups.insert(groups.len() - 1, placeholder.widget().clone().upcast());
    Tab::of(crate::inspector::ARRANGE, n_("Arrange"), groups)
}

/// Finds the editor of the window, if it shows a document.
pub type EditorOf = Rc<dyn Fn() -> Option<TextEditor>>;

/// The alignment as the target of the `win.align` action.
pub fn alignment_name(alignment: Alignment) -> &'static str {
    match alignment {
        Alignment::Left | Alignment::Auto => "left",
        Alignment::Center => "center",
        Alignment::Right => "right",
        Alignment::Justify => "justify",
    }
}

/// The alignment that a target of the `win.align` action names.
pub fn alignment_of(name: &str) -> Option<Alignment> {
    Some(match name {
        "left" => Alignment::Left,
        "center" => Alignment::Center,
        "right" => Alignment::Right,
        "justify" => Alignment::Justify,
        _ => return None,
    })
}

/// A color of the model as GDK takes it.
pub fn to_gdk(color: Rgba) -> gdk::RGBA {
    gdk::RGBA::new(
        f32::from(color.r) / 255.0,
        f32::from(color.g) / 255.0,
        f32::from(color.b) / 255.0,
        f32::from(color.a) / 255.0,
    )
}

/// A color of GDK as the model keeps it.
pub fn from_gdk(color: &gdk::RGBA) -> Rgba {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Rgba {
        r: byte(color.red()),
        g: byte(color.green()),
        b: byte(color.blue()),
        a: byte(color.alpha()),
    }
}

/// The Inspector: Format, with the tabs of what is selected, and Document
/// (INT-13).
pub struct Inspector {
    root: gtk::Box,
    /// Format and Document, and their tabs.
    levels: Rc<Levels>,
    /// The counts of the Info tab of Document.
    statistics: InfoRows,
    /// What the format bar of interface B held for text: the paragraph
    /// style over the tabs, the character style and the link (step 2 of
    /// window M+).
    text: Rc<crate::format_pane::TextFormat>,
    /// The font and alignment of selected text, in its Style tab.
    text_font: Rc<crate::object_text_pane::ObjectTextGroups>,
    editor: EditorOf,
    line_spacing: Rc<crate::line_spacing::LineSpacingRows>,
    before: rows::SpinRow,
    after: rows::SpinRow,
    first_line: rows::SpinRow,
    left: rows::SpinRow,
    right: rows::SpinRow,
    /// Whether words break with hyphens (TXT-09).
    hyphenate: rows::SwitchRow,
    /// The drop cap of the paragraphs (PXV-06).
    drop_cap: Rc<crate::drop_cap_pane::DropCapGroup>,
    /// Whether the document is hyphenated and has ligatures at all.
    document_hyphenation: rows::SwitchRow,
    document_ligatures: rows::SwitchRow,
    /// Whether pages face each other (EST-11).
    facing_pages: rows::SwitchRow,
    /// Whether the document has a body: a word processing document, or
    /// off, a page layout document (W017).
    document_body: rows::SwitchRow,
    tabs: Rc<TabStopsGroup>,
    layouts: Rc<LayoutGroups>,
    headers: Rc<crate::headers_pane::HeadersGroup>,
    notes: Rc<crate::notes_pane::NotesGroup>,
    links: Rc<crate::links_pane::LinksGroup>,
    /// The popover of the link, which a button of the Inspector or the
    /// document shows.
    link_popover: gtk::Popover,
    toc: Rc<crate::links_pane::TocGroup>,
    /// Mail Merge of the Document tab (W105).
    mail_merge: Rc<crate::mail_merge::MailMergeGroup>,
    /// The Page Template of the Section tab and the Placeholder of the
    /// Arrange tab of a page layout document (W095).
    page_template: Rc<crate::page_templates_pane::TemplateGroup>,
    placeholder: Rc<PlaceholderGroup>,
    lists: Rc<ListsGroup>,
    effects: Rc<Effects>,
    /// Those of the text of cells.
    cell_effects: Rc<Effects>,
    borders: Rc<crate::paragraph_borders::ParagraphBorders>,
    more: Rc<crate::more_pane::MoreGroups>,
    /// The Arrange tab of the selected objects.
    arrange: Rc<ArrangePane>,
    /// What the selected objects have by their kind.
    objects: Rc<crate::objects_pane::ObjectGroups>,
    /// The font and alignment of the text of a selected shape or text
    /// box (OBJ-13).
    object_text: Rc<crate::object_text_pane::ObjectTextGroups>,
    /// Its paragraph style and its character style.
    object_styling: Rc<crate::format_pane::TextFormat>,
    /// The object styles of the selected object (MOD-04).
    object_styles: Rc<crate::object_styles_pane::StylesGroup>,
    /// The Table, Cell and Text tabs of a selected table (TAB-02).
    table: Rc<crate::table_pane::TableGroups>,
    /// The tabs of a selected chart (GRF-03), made when one is first
    /// selected: they are half of all the rows of the pane, which a window
    /// waits for.
    chart: OnceCell<Rc<ChartGroups>>,
    /// The units of the indents, those of the rulers.
    units: Cell<Units>,
    /// The paragraph format shown, to show again in other units.
    shown: RefCell<Option<Format>>,
    updating: Cell<bool>,
}

/// What a row of the Inspector sets.
#[derive(Clone, Copy)]
enum Field {
    Before,
    After,
    FirstLine,
    Left,
    Right,
}

impl Field {
    fn name(self) -> &'static str {
        match self {
            Self::Before => "Space Before",
            Self::After => "Space After",
            Self::FirstLine | Self::Left | Self::Right => "Indent",
        }
    }

    /// Whether the field is a length in the units of the rulers; the
    /// others are in points, as in Pages.
    fn in_units(self) -> bool {
        matches!(self, Self::FirstLine | Self::Left | Self::Right)
    }

    /// The attributes for a value of the field, in its units.
    fn attrs(self, value: f64, units: Units) -> ParaAttrs {
        let length = Some(if self.in_units() {
            tab_stops::from_units(value, units)
        } else {
            Length::from_pt(value)
        });
        let mut attrs = ParaAttrs::default();
        match self {
            Self::Before => attrs.space_before = length,
            Self::After => attrs.space_after = length,
            Self::FirstLine => attrs.first_line_indent = length,
            Self::Left => attrs.left_indent = length,
            Self::Right => attrs.right_indent = length,
        }
        attrs
    }
}

/// The largest indent the fields take, in points: as large as a page can
/// be, since what limits an indent is the column (step 19o of W1).
const INDENT_UPPER: f64 = 15_000.0;

impl Field {
    /// The attributes for a value of an indent field, as the Indents of
    /// Pages 15.4 take it: First is where the first line starts, from the
    /// edge of the text like Left, and each value is kept between 0 and
    /// what leaves 18 points of the column, W: First and Left up to W less
    /// Right, and Right up to W less the larger of the two. Setting one
    /// leaves the others where they are (step 19o of W1, 49 values exact).
    fn indent_attrs(
        self,
        value: f64,
        units: Units,
        page: &PageSetup,
        paragraph: &ParaFormat,
    ) -> ParaAttrs {
        let column = (page.width - page.margin_left - page.margin_right).to_pt();
        let left = paragraph.left_indent.to_pt();
        let first = left + paragraph.first_line_indent.to_pt();
        let right = paragraph.right_indent.to_pt();
        let value = tab_stops::from_units(value, units).to_pt();
        let within = |upper: f64| Length::from_pt(value.min(upper).max(0.0));
        let mut attrs = ParaAttrs::default();
        match self {
            Self::FirstLine => {
                let first = within(column - right - 18.0);
                attrs.first_line_indent = Some(first - paragraph.left_indent);
            }
            Self::Left => {
                let left = within(column - right - 18.0);
                attrs.left_indent = Some(left);
                attrs.first_line_indent = Some(Length::from_pt(first) - left);
            }
            Self::Right => attrs.right_indent = Some(within(column - left.max(first) - 18.0)),
            _ => return self.attrs(value, Units::Points),
        }
        attrs
    }
}

impl Inspector {
    /// An Inspector for the editor of a window.
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let row = |title: &str, subtitle: &str, min: f64, max: f64, step: f64, digits: u32| {
            let row = rows::SpinRow::with_range(min, max, step);
            row.set_title(title);
            row.set_subtitle(subtitle);
            row.set_digits(digits);
            row
        };
        let line_spacing = crate::line_spacing::LineSpacingRows::new(editor.clone());
        let before = row(&tr("Before Paragraph"), "", 0.0, 1584.0, 1.0, 0);
        let after = row(&tr("After Paragraph"), "", 0.0, 1584.0, 1.0, 0);
        for row in [&before, &after] {
            row.set_unit(rows::Unit::Points, &tr("Points"));
        }
        let units = preferences::get().units;
        let first_line = row(&tr("First Line"), "", 0.0, 1.0, 1.0, 0);
        let left = row(&tr("Left"), "", 0.0, 1.0, 1.0, 0);
        let right = row(&tr("Right"), "", 0.0, 1.0, 1.0, 0);
        let tabs = TabStopsGroup::new(editor.clone(), units);
        let lists = ListsGroup::new(editor.clone(), units);
        let effects = Effects::new(editor.clone());
        let borders = crate::paragraph_borders::ParagraphBorders::new(editor.clone());
        let more = crate::more_pane::MoreGroups::new(editor.clone());
        let layouts = LayoutGroups::new(editor.clone(), units);
        let headers = crate::headers_pane::HeadersGroup::new(editor.clone(), units);
        let notes = crate::notes_pane::NotesGroup::new(editor.clone(), units);
        let links = crate::links_pane::LinksGroup::new(editor.clone());
        let toc = crate::links_pane::TocGroup::new(editor.clone());
        let mail_merge = crate::mail_merge::MailMergeGroup::new(editor.clone());
        let page_template = crate::page_templates_pane::TemplateGroup::new(editor.clone());
        let placeholder = PlaceholderGroup::new(editor.clone());
        let objects = crate::objects_pane::ObjectGroups::new(editor.clone(), units);
        let object_text = crate::object_text_pane::ObjectTextGroups::new(editor.clone());
        let text = crate::format_pane::TextFormat::new(editor.clone());
        let object_styling = crate::format_pane::TextFormat::for_objects(editor.clone());
        let text_font = crate::object_text_pane::ObjectTextGroups::new(editor.clone());
        let [text_family, text_alignment] = text_font.groups();
        text_family.add(text.character_row());
        // Character spacing, the baseline, capitalization, ligatures and
        // the background of characters, in the Advanced Options of the
        // Font group (B-019).
        for row in effects.advanced_rows() {
            text_font.add_advanced(row);
        }
        text_font.show_advanced(true);
        // Those of cells have all the effects (D-205).
        let cell_effects = Effects::new(editor.clone());
        for row in cell_effects.take_rows() {
            object_text.add_advanced(row);
        }
        let object_styles = crate::object_styles_pane::StylesGroup::new(editor.clone());
        let table = crate::table_pane::TableGroups::new(editor.clone());

        let spacing = rows::Group::builder().title(tr("Spacing")).build();
        for row in line_spacing.rows() {
            spacing.add(row);
        }
        spacing.add(&before);
        spacing.add(&after);
        let indents = rows::Group::builder().title(tr("Indents")).build();
        indents.add(&first_line);
        indents.add(&left);
        indents.add(&right);
        let hyphenate = rows::SwitchRow::builder()
            .title(tr("Hyphenate Words"))
            .subtitle(tr("At the ends of lines, in the language of the text"))
            .build();
        let hyphenation = rows::Group::builder().title(tr("Hyphenation")).build();
        let drop_cap = crate::drop_cap_pane::DropCapGroup::new(editor.clone());
        hyphenation.add(&hyphenate);
        let document_hyphenation = rows::SwitchRow::builder()
            .title(tr("Hyphenate the Document"))
            .subtitle(tr("In every paragraph that allows it"))
            .build();
        let document_ligatures = rows::SwitchRow::builder()
            .title(tr("Use Ligatures"))
            .subtitle(tr("In the whole document"))
            .build();
        let facing_pages = rows::SwitchRow::builder()
            .title(tr("Facing Pages"))
            .subtitle(tr("Left and right pages swap their margins, as in a book"))
            .build();
        let document_body = rows::SwitchRow::builder()
            .title(tr("Document Body"))
            .subtitle(tr(
                "Text that flows from page to page; off, a page layout document",
            ))
            .build();
        let document = rows::Group::builder().title(tr("Document")).build();
        document.add(&document_body);
        document.add(&document_hyphenation);
        document.add(&document_ligatures);
        document.add(&facing_pages);
        // The tabs of Format for each kind of selection, and those of
        // Document (INT-13, the Inspector of interface B).
        let [shape, drawing, model, model_description, graphic, text_box] = objects.groups();
        let [font, alignment] = object_text.groups();
        font.add(object_styling.character_row());
        let text_groups = [
            object_styling.header(),
            font,
            alignment,
            &spacing,
            lists.widget(),
        ];
        let [character, text_shadow] = effects.groups();
        let [page, layout, section] = layouts.groups();
        let [breaks, following] = more.groups();
        let [link, bookmarks, suggestions] = links.groups();
        let link_popover = link_popover(&[link]);
        // A change of the table leaves the cell being edited.
        let of = editor.clone();
        let outside: EditorOf = Rc::new(move || {
            let editor = of()?;
            editor.leave_cell_for_change();
            Some(editor)
        });
        let arrange_pane = ArrangePane::new(outside, units, &link_popover);
        let arrange = || arrange_tab(&arrange_pane, &placeholder);
        let styles = object_styles.group();
        let style = || Tab::new("style", n_("Style"), &[styles, graphic, shape]);
        let mut contexts = HashMap::new();
        contexts.insert(
            Context::Text,
            vec![
                Tab::new(
                    "style",
                    n_("Style"),
                    &[
                        text_family,
                        text_alignment,
                        &spacing,
                        lists.widget(),
                        character,
                        text_shadow,
                        drop_cap.group(),
                    ],
                ),
                Tab::new(
                    "layout",
                    n_("Layout"),
                    &[&indents, tabs.widget(), layout, borders.widget()],
                ),
                Tab::new(
                    crate::inspector::MORE,
                    n_("More"),
                    &[breaks, text.link_group(), &hyphenation, following],
                ),
            ],
        );
        contexts.insert(
            Context::Image,
            vec![
                Tab::new("style", n_("Style"), &[styles, graphic]),
                Tab::of("image", n_("Image"), objects.picture_groups()),
                arrange(),
            ],
        );
        for context in [Context::Shape, Context::TextBox] {
            contexts.insert(
                context,
                vec![
                    style(),
                    Tab::new(
                        "text",
                        n_("Text"),
                        &[&text_groups[..], &[text_box]].concat(),
                    ),
                    arrange(),
                ],
            );
        }
        contexts.insert(
            Context::Movie,
            vec![
                Tab::new("style", n_("Style"), &[styles, graphic]),
                Tab::of("movie", n_("Movie"), objects.media_groups()),
                arrange(),
            ],
        );
        // A sound is a button on the page, with no style of its own.
        contexts.insert(
            Context::Sound,
            vec![
                Tab::of("sound", n_("Sound"), objects.media_groups()),
                arrange(),
            ],
        );
        // A gallery has no Style tab, as in Pages 16.0 (PS-1641).
        contexts.insert(
            Context::Gallery,
            vec![
                Tab::of("gallery", n_("Gallery"), objects.gallery_groups()),
                arrange(),
            ],
        );
        // The Drawing tab of Pages 15.4: drawing on it again, and its
        // animation (W117).
        contexts.insert(
            Context::Drawing,
            vec![
                Tab::new("style", n_("Style"), &[styles, graphic]),
                Tab::new("drawing", n_("Drawing"), &[drawing]),
                arrange(),
            ],
        );
        // The Object tab of Pages 15.4 for a 3D object: its turn and its
        // description (W116).
        contexts.insert(
            Context::Model,
            vec![
                Tab::new("style", n_("Style"), &[graphic]),
                Tab::new("object", n_("Object"), &[model, model_description]),
                arrange(),
            ],
        );
        // iWork gives a group no tabs: what is in it has a style of its own.
        contexts.insert(Context::Group, vec![arrange()]);
        contexts.insert(Context::Line, vec![style(), arrange()]);
        contexts.insert(Context::Connection, vec![style(), arrange()]);
        contexts.insert(
            Context::Pictured,
            vec![
                Tab::new("style", n_("Style"), &[styles, graphic]),
                arrange(),
            ],
        );
        contexts.insert(Context::Mixed, vec![arrange()]);
        contexts.insert(Context::Sheet, vec![Tab::new("sheet", n_("Sheet"), &[])]);
        // The Page pane of Pages: what a page of a page layout document has
        // of its own (INT-03).
        contexts.insert(
            Context::Page,
            vec![Tab::new(
                "page",
                n_("Page"),
                &[page_template.widget(), section],
            )],
        );
        let [
            table_styles,
            table_group,
            table_headers,
            rows_cols,
            table_look,
            table_typing,
            data_format,
            cell_fill,
            cell_borders,
            highlight,
            cell_alignment,
            cell_layout,
        ] = table.groups();
        contexts.insert(
            Context::Table,
            vec![
                Tab::new(
                    "table",
                    n_("Table"),
                    &[
                        table_styles,
                        table_group,
                        table_headers,
                        rows_cols,
                        table_look,
                        table_typing,
                    ],
                ),
                Tab::new(
                    "cell",
                    n_("Cell"),
                    &[data_format, cell_fill, cell_borders, highlight],
                ),
                // Whole cells take no list (B-317-text-of-cells AC-17).
                Tab::new(
                    "text",
                    n_("Text"),
                    &[
                        object_styling.header(),
                        font,
                        cell_alignment,
                        &spacing,
                        cell_layout,
                        &indents,
                        tabs.widget(),
                        borders.widget(),
                    ],
                ),
                arrange(),
            ],
        );
        // The style of an equation has its size and its color too (W104).
        let equation = vec![objects.equation_group(), graphic.widget().clone().upcast()];
        contexts.insert(
            Context::Equation,
            vec![Tab::of("style", n_("Style"), equation), arrange()],
        );
        contexts.insert(
            Context::EquationInText,
            vec![Tab::new("text", n_("Text"), &text_groups), arrange()],
        );
        let statistics = InfoRows::new();
        let document_tabs = vec![
            Tab::new(
                "document",
                n_("Document"),
                &[
                    page,
                    &document,
                    headers.widget(),
                    notes.widget(),
                    toc.widget(),
                    mail_merge.widget(),
                ],
            ),
            Tab::new("section", n_("Section"), &[page_template.widget(), section]),
            // The Bookmarks tab of Pages 15.4 (W101).
            Tab::new("bookmarks", n_("Bookmarks"), &[bookmarks, suggestions]),
            Tab::new("info", n_("Info"), &[&statistics.group]),
        ];
        let levels = Levels::new(contexts, document_tabs);
        levels.set_header(Context::Text, text.header().widget());
        text.set_link_popover(&link_popover);
        link_popover.connect_closed(|popover| {
            // The area of the document does not keep it, and takes the keys
            // again.
            let popover = popover.clone();
            glib::idle_add_local_once(move || {
                let area = popover.parent().and_downcast::<gtk::DrawingArea>();
                if let Some(area) = area.filter(|_| !popover.is_visible()) {
                    popover.unparent();
                    area.grab_focus();
                }
            });
        });
        let root = levels.widget().clone();
        {
            // The Colors popovers of the Inspector show the colors that
            // its document already uses (INT-16, B-019).
            let editor = editor.clone();
            crate::color_popover::set_document_colors(&root, move || {
                editor().map(|e| e.document().colors()).unwrap_or_default()
            });
        }

        let this = Rc::new(Self {
            root,
            levels,
            statistics,
            text,
            text_font,
            editor: editor.clone(),
            line_spacing,
            before,
            after,
            first_line,
            left,
            right,
            hyphenate,
            drop_cap,
            document_hyphenation,
            document_ligatures,
            facing_pages,
            document_body,
            tabs,
            layouts,
            headers,
            notes,
            links,
            link_popover,
            toc,
            mail_merge,
            page_template,
            placeholder,
            lists,
            effects,
            cell_effects,
            borders,
            more,
            arrange: arrange_pane,
            objects,
            object_text,
            object_styling,
            object_styles,
            table,
            chart: OnceCell::new(),
            units: Cell::new(units),
            shown: RefCell::new(None),
            updating: Cell::new(false),
        });
        this.set_units(units);
        let weak = Rc::downgrade(&this);
        this.levels.connect_document_shown(move || {
            if let Some(this) = weak.upgrade() {
                this.show_statistics();
            }
        });
        let weak = Rc::downgrade(&this);
        preferences::connect_changed(move |p| {
            if let Some(this) = weak.upgrade() {
                this.set_units(p.units);
            }
        });
        let weak = Rc::downgrade(&this);
        let hyphenate_editor = editor.clone();
        this.hyphenate.connect_active_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            if let Some(editor) = hyphenate_editor() {
                editor.set_paragraph_attrs(
                    "Hyphenation",
                    &ParaAttrs {
                        hyphenate: Some(row.is_active()),
                        ..ParaAttrs::default()
                    },
                );
            }
        });
        for (row, hyphenation) in [
            (&this.document_hyphenation, true),
            (&this.document_ligatures, false),
        ] {
            let weak = Rc::downgrade(&this);
            let editor = editor.clone();
            row.connect_active_notify(move |row| {
                let Some(this) = weak.upgrade() else { return };
                if this.updating.get() {
                    return;
                }
                let Some(editor) = editor() else { return };
                let on = row.is_active();
                if hyphenation {
                    editor.change_text_settings("Hyphenation", |s| s.hyphenation = on);
                } else {
                    editor.change_text_settings("Ligatures", |s| s.ligatures = on);
                }
            });
        }
        // Document Body: off asks before the body goes, as Convert to
        // Page Layout does; on makes a word processing document (W017).
        let weak = Rc::downgrade(&this);
        this.document_body.connect_active_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            let Some(editor) = (this.editor)() else {
                return;
            };
            let wants_body = row.is_active();
            if wants_body {
                editor.convert_to_word_processing();
            }
            // The switch shows the document as it is: converted, or not
            // yet, until the question of Convert to Page Layout is
            // answered.
            this.updating.set(true);
            row.set_active(!editor.is_page_layout());
            this.updating.set(false);
            if !wants_body && editor.can_convert_to_page_layout() {
                let _ = row.activate_action("win.convert-to-page-layout", None);
            }
        });
        let weak = Rc::downgrade(&this);
        let facing_editor = editor.clone();
        this.facing_pages.connect_active_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            if let Some(editor) = facing_editor() {
                let setup = desk_model::PageSetup {
                    facing_pages: row.is_active(),
                    ..editor.format().setup
                };
                editor.set_page_setup("Facing Pages", setup);
            }
        });
        for (row, field) in [
            (&this.before, Field::Before),
            (&this.after, Field::After),
            (&this.first_line, Field::FirstLine),
            (&this.left, Field::Left),
            (&this.right, Field::Right),
        ] {
            let weak = Rc::downgrade(&this);
            let editor = editor.clone();
            row.connect_value_notify(move |row| {
                let Some(this) = weak.upgrade() else { return };
                if this.updating.get() {
                    return;
                }
                if let Some(editor) = editor() {
                    let units = this.units.get();
                    let page = this.shown.borrow().as_ref().map(|format| format.setup);
                    editor.change_paragraphs(field.name(), |paragraph| {
                        Some(match &page {
                            Some(page) if field.in_units() => {
                                field.indent_attrs(row.value(), units, page, paragraph)
                            }
                            _ => field.attrs(row.value(), units),
                        })
                    });
                }
            });
        }
        this
    }

    /// The widget to put at the side of the window.
    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// Lets the titles of the tabs shrink while `breakpoint` applies.
    pub fn shrink_tabs_in(&self, breakpoint: &adw::Breakpoint) {
        self.levels.shrink_tabs_in(breakpoint);
    }

    /// The paragraph and character styles and the link of text.
    pub fn text(&self) -> &Rc<crate::format_pane::TextFormat> {
        &self.text
    }

    /// Lists the paragraph and the character styles of a document, for the
    /// text and for that of the selected objects. Whether they changed.
    pub fn set_styles(&self, editor: &TextEditor) -> bool {
        let (paragraphs, characters) = (editor.paragraph_styles(), editor.character_styles());
        [&self.text, &self.object_styling]
            .into_iter()
            .fold(false, |changed, of| {
                let paragraph = of.set_styles(&paragraphs);
                of.set_character_styles(&characters) || paragraph || changed
            })
    }

    /// Shows the styles at the selection, and which of them it overrides.
    pub fn show_styles(
        &self,
        format: &Format,
        character: Option<StyleId>,
        overrides: desk_model::Overrides,
    ) {
        for of in [&self.text, &self.object_styling] {
            of.show(format, character, overrides);
        }
        let editable = format.object.as_ref().is_none_or(|info| !info.all_locked);
        self.object_styling
            .set_editable(editable, format.object_text);
    }

    /// Shows the popover of the link beside `at`, in the area of the
    /// document, with the cursor in what it asks for first (B-169 AC-13).
    pub fn show_link(&self, area: &gtk::DrawingArea, at: &gtk::gdk::Rectangle) {
        // Before it opens, for its size to be that of its rows.
        self.links.refresh();
        take_popover(&self.link_popover);
        self.link_popover.set_parent(area);
        self.link_popover.set_pointing_to(Some(at));
        self.link_popover.popup();
        self.links.focus();
    }

    /// The row of the font family of selected text, in the Style tab,
    /// which the Fonts popover opens on (D-024).
    pub fn text_font_row(&self) -> &adw::ActionRow {
        self.text_font.family_row()
    }

    /// The button of the Colors popover of the text color: that of a
    /// selected shape's text (in its Text tab), else that of selected
    /// text (in the Style tab).
    pub fn text_color_button(&self, object: bool) -> &gtk::MenuButton {
        if object {
            self.object_text.colors_button()
        } else {
            self.text_font.colors_button()
        }
    }

    /// Adds the tabs of a kind of selection that only an app has, such as
    /// the slide of Desk Slides (KINT-13).
    pub fn add_context(&self, context: Context, tabs: Vec<Tab>) {
        self.levels.add_context(context, tabs);
    }

    /// Shows the tabs of a kind of selection in place of those the
    /// selection chose, such as the slide when nothing is selected in
    /// Desk Slides.
    pub fn show_context(&self, context: Context) {
        self.levels.show(context);
    }

    /// The row of the font family in the Text tab of a selected shape,
    /// which the Fonts popover opens on.
    pub fn object_font_row(&self) -> &adw::ActionRow {
        self.object_text.family_row()
    }

    /// Shows a tab, by its name: "style", "image", "arrange", "document"…
    pub fn show_tab(&self, name: &str) -> bool {
        self.levels.show_tab(name)
    }

    /// Whether its level Format is the one in sight.
    pub fn shows_format(&self) -> bool {
        self.levels.level().as_deref() == Some(crate::inspector::FORMAT)
    }

    /// Shows the Table of Contents group of the Document tab, for Edit in
    /// the table of contents of the sidebar (W011): the tab shows, and
    /// the group takes the focus and its title goes to the top.
    pub fn show_toc_settings(&self) {
        self.levels.show_tab("document");
        let group = self.toc.widget().widget().clone();
        gtk::glib::idle_add_local_once(move || {
            group.child_focus(gtk::DirectionType::TabForward);
            // The focus only brings the group into view; its title goes
            // to the top of the tab.
            let Some(scrolled) = group
                .ancestor(gtk::ScrolledWindow::static_type())
                .and_downcast::<gtk::ScrolledWindow>()
            else {
                return;
            };
            if let Some(content) = scrolled.child()
                && let Some(point) =
                    group.compute_point(&content, &gtk::graphene::Point::new(0.0, 0.0))
            {
                scrolled.vadjustment().set_value(f64::from(point.y()));
            }
        });
    }

    /// Adds a level of an app before Document, such as Animate in
    /// Desk Slides (KINT-14).
    pub fn add_level(&self, level: crate::inspector::Level, child: &impl IsA<gtk::Widget>) {
        self.levels.add_level(level, child);
    }

    /// Puts the pane an app brings in a level (B-165 AC-9).
    pub fn set_own_level(&self, level: crate::inspector::Level, child: &impl IsA<gtk::Widget>) {
        self.levels.set_own_level(level, child);
    }

    /// Leaves out the levels of the frame the profile does not list.
    pub fn keep_levels(&self, levels: &[crate::inspector::Level]) {
        self.levels.keep_levels(levels);
    }

    /// The width of the pane for what it shows (AC-17).
    pub fn width(&self) -> i32 {
        self.levels.width()
    }

    /// Calls `f` when the pane needs another width.
    pub fn connect_resized(&self, f: impl Fn() + 'static) {
        self.levels.connect_resized(f);
    }

    /// Shows `page` for Document in an app whose documents have no pages of
    /// text.
    pub fn set_document_page(&self, page: &impl IsA<gtk::Widget>) {
        self.levels.set_document_page(page);
    }

    /// Whether the level in sight has more than one tab.
    pub fn has_other_tabs(&self) -> bool {
        self.levels.has_other_tabs()
    }

    /// Shows the next tab of the level in sight, or the one before.
    /// Whether it has other tabs.
    pub fn step_tab(&self, forward: bool) -> bool {
        self.levels.step_tab(forward)
    }

    /// Shows a level: "format" or "document".
    pub fn show_level(&self, name: &str) {
        self.levels.show_level(name);
    }

    /// Counts the document again while its Info tab shows.
    fn show_statistics(&self) {
        if self.levels.document_tab().as_deref() != Some("info") {
            return;
        }
        if let Some(editor) = (self.editor)() {
            let (all, _) = editor.statistics();
            self.statistics.show(&all);
        }
    }

    /// Measures the indents in other units.
    fn set_units(&self, units: Units) {
        self.updating.set(true);
        self.units.set(units);
        // No fixed limit: what a column leaves (step 19o of W1).
        tab_stops::set_units(&self.first_line, units, 0.0, INDENT_UPPER);
        tab_stops::set_units(&self.left, units, 0.0, INDENT_UPPER);
        tab_stops::set_units(&self.right, units, 0.0, INDENT_UPPER);
        self.updating.set(false);
        self.tabs.set_units(units);
        self.lists.set_units(units);
        self.layouts.set_units(units);
        self.headers.set_units(units);
        self.notes.set_units(units);
        self.arrange.set_units(units);
        self.objects.set_units(units);
        self.table.set_units(units);
        let shown = self.shown.borrow().clone();
        if let Some(format) = shown {
            self.show(&format);
        }
    }

    /// Puts the keyboard on the rules of the cells, whose tab shows.
    pub fn show_rules(&self) {
        self.table.show_rules();
    }

    /// The tabs of a chart, of one of its series and of its slices.
    fn chart(&self) -> &Rc<ChartGroups> {
        self.chart.get_or_init(|| {
            let chart = ChartGroups::new(self.editor.clone());
            let [whole, axis, series, slices, style] = chart.tabs();
            let whole = || Tab::new("chart", n_("Chart"), &whole);
            let series = || Tab::new("series", n_("Series"), &series);
            let wedges = || Tab::new("wedges", n_("Wedges"), &slices);
            let segments = || Tab::new("segments", n_("Segments"), &slices);
            let style = || Tab::new("style", n_("Style"), &style);
            let arrange = || arrange_tab(&self.arrange, &self.placeholder);
            let axis = Tab::new("axis", n_("Axis"), &axis);
            for (context, tabs) in [
                (Context::Chart, vec![whole(), axis, series(), arrange()]),
                (Context::Pie, vec![whole(), wedges(), arrange()]),
                (Context::Donut, vec![whole(), segments(), arrange()]),
                // One series has its look in place of the axes and of Arrange.
                (Context::Series, vec![whole(), series(), style()]),
                (Context::Wedge, vec![whole(), wedges(), style()]),
                (Context::Segment, vec![whole(), segments(), style()]),
            ] {
                self.levels.add_context(context, tabs);
            }
            chart
        })
    }

    /// Adds the tabs of the title and of the legend of a chart, once.
    fn add_part_tabs(&self, editor: &TextEditor) {
        if self.levels.has_context(Context::Legend) {
            return;
        }
        let chart = self.chart();
        let [title, legend, place] = chart.part_tabs();
        let [whole, ..] = chart.tabs();
        let arrange = arrange_tab(&self.arrange, &self.placeholder);
        for (context, tabs) in [
            (
                Context::ChartTitle,
                vec![
                    Tab::new("chart", n_("Chart"), &whole),
                    Tab::new("title", n_("Title"), &title),
                    arrange,
                ],
            ),
            (
                Context::Legend,
                vec![
                    Tab::new("style", n_("Style"), &legend),
                    Tab::new("arrange", n_("Arrange"), &place),
                ],
            ),
        ] {
            self.levels.add_context(context, tabs);
        }
        // Their rows show the chart from the start.
        chart.show(editor);
    }

    /// Adds the tabs of the labels of a chart, once.
    fn add_labels_tab(&self, editor: &TextEditor) {
        if self.levels.has_context(Context::ChartLabels) {
            return;
        }
        let chart = self.chart();
        let [whole, ..] = chart.tabs();
        let tabs = vec![
            Tab::new("chart", n_("Chart"), &whole),
            Tab::new("labels", n_("Labels"), &chart.labels_tab()),
        ];
        self.levels.add_context(Context::ChartLabels, tabs);
        chart.show(editor);
    }

    /// Adds the tabs of the lines that a click on a chart chooses, once.
    fn add_line_tabs(&self, editor: &TextEditor) {
        if self.levels.has_context(Context::ErrorBars) {
            return;
        }
        let chart = self.chart();
        let [whole, ..] = chart.tabs();
        let [bars, line] = chart.line_tabs();
        for (context, name, groups) in [
            (Context::ErrorBars, n_("Error Bars"), &bars),
            (Context::Trendline, n_("Trendline"), &line),
            (Context::ReferenceLine, n_("Reference Line"), &line),
        ] {
            let tabs = vec![
                Tab::new("chart", n_("Chart"), &whole),
                Tab::new("line", name, groups),
            ];
            self.levels.add_context(context, tabs);
        }
        chart.show(editor);
    }

    /// Shows the formatting at the selection.
    pub fn show(&self, format: &Format) {
        *self.shown.borrow_mut() = Some(format.clone());
        self.objects.show_format(format);
        self.object_text.show(format, format.object_text);
        self.text_font.show_text(format);
        self.object_styles.show(format.object.as_ref());
        let mut context = Context::of(format.object.as_ref());
        let mut tabs = None;
        let mut page_layout = false;
        let mut paged = true;
        if let Some(editor) = (self.editor)() {
            page_layout = editor.is_page_layout() && !editor.is_presentation();
            paged = !editor.is_presentation() && !editor.is_spreadsheet();
            if page_layout && editor.nothing_selected() {
                context = if editor.is_spreadsheet() {
                    Context::Sheet
                } else {
                    Context::Page
                };
            }
            if let Some(different) = editor.different_kinds() {
                context = different;
            }
            match context {
                Context::Table => self.table.show(&editor),
                Context::Chart | Context::Pie | Context::Donut => {
                    self.chart().show(&editor);
                    // A locked chart has only the tab that unlocks it.
                    if !editor.selection_locked() {
                        tabs = self.chart().context(&editor);
                    }
                    match tabs {
                        Some(Context::ChartTitle | Context::Legend) => self.add_part_tabs(&editor),
                        Some(Context::ChartLabels) => self.add_labels_tab(&editor),
                        Some(Context::ErrorBars | Context::Trendline | Context::ReferenceLine) => {
                            self.add_line_tabs(&editor)
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        let object = format.object.as_ref();
        let around = match (self.editor)() {
            Some(editor) if editor.is_presentation() || editor.is_spreadsheet() => Around::Nothing,
            Some(editor) if editor.is_page_layout() => Around::Boxes,
            _ => Around::Body,
        };
        self.arrange.show(object, context, around);
        let locked = object.is_some_and(|info| info.all_locked);
        self.levels.set_locked(locked);
        self.levels.set_paged(paged);
        self.levels.show_in(tabs.unwrap_or(context), page_layout);
        self.show_statistics();
        self.updating.set(true);
        let paragraph = &format.paragraph;
        let set = |row: &rows::SpinRow, value: f64| {
            if (row.value() - value).abs() > 0.001 {
                row.set_value(value);
            }
        };
        self.line_spacing.show(format);
        set(&self.before, paragraph.space_before.to_pt());
        set(&self.after, paragraph.space_after.to_pt());
        self.before
            .set_different(format.paragraphs_differ(|t| t.paragraph.space_before));
        self.after
            .set_different(format.paragraphs_differ(|t| t.paragraph.space_after));
        let units = self.units.get();
        set(
            &self.first_line,
            tab_stops::in_units(paragraph.left_indent + paragraph.first_line_indent, units),
        );
        set(
            &self.left,
            tab_stops::in_units(paragraph.left_indent, units),
        );
        set(
            &self.right,
            tab_stops::in_units(paragraph.right_indent, units),
        );
        let first = |p: &ParaFormat| p.left_indent + p.first_line_indent;
        self.first_line
            .set_different(format.paragraphs_differ(|t| first(&t.paragraph)));
        self.left
            .set_different(format.paragraphs_differ(|t| t.paragraph.left_indent));
        self.right
            .set_different(format.paragraphs_differ(|t| t.paragraph.right_indent));
        if self.hyphenate.is_active() != paragraph.hyphenate {
            self.hyphenate.set_active(paragraph.hyphenate);
        }
        self.hyphenate
            .set_different(format.paragraphs_differ(|t| t.paragraph.hyphenate));
        self.drop_cap.show(format);
        let settings = &format.text_settings;
        if self.document_hyphenation.is_active() != settings.hyphenation {
            self.document_hyphenation.set_active(settings.hyphenation);
        }
        if self.document_ligatures.is_active() != settings.ligatures {
            self.document_ligatures.set_active(settings.ligatures);
        }
        if self.facing_pages.is_active() != format.setup.facing_pages {
            self.facing_pages.set_active(format.setup.facing_pages);
        }
        let body = !format.setup.is_page_layout();
        if self.document_body.is_active() != body {
            self.document_body.set_active(body);
        }
        let convertible = (self.editor)()
            .is_some_and(|e| e.can_convert_to_page_layout() || e.can_convert_to_word_processing());
        self.document_body.set_visible(convertible);
        self.updating.set(false);
        self.tabs.show(paragraph);
        self.lists.show(format);
        self.layouts.show(format);
        self.headers.show(format);
        self.notes.show(format);
        self.toc.show(format);
        // Notes and a table of contents are of the text of a body.
        for group in [self.notes.widget(), self.toc.widget()] {
            group.set_visible(!page_layout);
        }
        self.mail_merge.show(format);
        self.links.show(format);
        self.page_template.show(format);
        self.placeholder.show(format, context);
        self.effects.show(format);
        self.object_text.show_advanced(context == Context::Table);
        if context == Context::Table {
            self.cell_effects.show(format);
        }
        self.borders.show(format);
        self.more.show(format);
    }
}

/// The counts of the document in the Info tab of Document.
struct InfoRows {
    group: rows::Group,
    values: Vec<gtk::Label>,
}

impl InfoRows {
    fn new() -> Self {
        let group = rows::Group::builder().title(tr("Statistics")).build();
        let all = gtk::Button::builder()
            .label(tr("Show All"))
            .action_name("win.statistics")
            .css_classes(["flat"])
            .build();
        group.set_header_suffix(Some(&all));
        let values = [
            n_("Words"),
            n_("Characters"),
            n_("Paragraphs"),
            n_("Sections"),
            n_("Graphics"),
        ]
        .into_iter()
        .map(|title| {
            let row = rows::ActionRow::builder().title(tr(title)).build();
            let value = gtk::Label::builder()
                .css_classes(["numeric"])
                .selectable(true)
                .build();
            row.add_suffix(&value);
            group.add(&row);
            value
        })
        .collect();
        Self { group, values }
    }

    fn show(&self, statistics: &desk_model::Statistics) {
        let counts = [
            statistics.words,
            statistics.characters,
            statistics.paragraphs,
            statistics.sections,
            statistics.graphics,
        ];
        for (label, count) in self.values.iter().zip(counts) {
            let text = count.to_string();
            if label.label() != text {
                label.set_label(&text);
            }
        }
    }
}

/// Makes a button show a popover that other buttons show too: it takes
/// the popover from the button that had it, when it opens.
pub fn share_popover(button: &gtk::MenuButton, popover: &gtk::Popover) {
    let popover = popover.clone();
    button.set_create_popup_func(move |button| {
        if button.popover().as_ref() != Some(&popover) {
            take_popover(&popover);
            button.set_popover(Some(&popover));
        }
    });
}

/// Takes a popover from the button or the widget that has it.
fn take_popover(popover: &gtk::Popover) {
    match popover.parent().and_downcast::<gtk::MenuButton>() {
        Some(button) => button.set_popover(None::<&gtk::Popover>),
        None if popover.parent().is_some() => popover.unparent(),
        None => {}
    }
}

/// A popover that holds the group of the hyperlink, as the Link
/// inspector of Pages became in interface B.
fn link_popover(groups: &[&rows::Group]) -> gtk::Popover {
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    for group in groups {
        content.append(group.widget());
    }
    // As wide as the Inspector, and as tall as its rows are at that width.
    let clamp = adw::Clamp::builder()
        .child(&content)
        .maximum_size(332)
        .tightening_threshold(332)
        .width_request(332)
        .build();
    gtk::Popover::builder().child(&clamp).build()
}

/// Names a button that shows only an icon, for screen readers.
pub fn labelled(widget: &impl IsA<gtk::Accessible>, label: &str) {
    widget.update_property(&[gtk::accessible::Property::Label(label)]);
}

/// Closes the popover or the dialog that a search field is in on Escape,
/// which the field takes for itself.
pub fn escape_closes(search: &gtk::SearchEntry) {
    search.connect_stop_search(|search| {
        let ancestor = |kind| search.ancestor(kind);
        if let Some(popover) = ancestor(gtk::Popover::static_type()).and_downcast::<gtk::Popover>()
        {
            popover.popdown();
        } else if let Some(dialog) =
            ancestor(adw::Dialog::static_type()).and_downcast::<adw::Dialog>()
        {
            dialog.close();
        }
    });
}

/// The item that a drag of this app names as `prefix` and its number,
/// as `desk-slide:3`, if it is one of the `count` items there are: none
/// for a drag from another app, whose text may say anything (B-192).
pub(crate) fn dragged_index(
    drop: &gtk::DropTarget,
    value: &glib::Value,
    prefix: &str,
    count: usize,
) -> Option<usize> {
    drop.current_drop()?.drag()?;
    index_named(&value.get::<String>().ok()?, prefix, count)
}

/// The number after `prefix` in `text`, if it is below `count`.
fn index_named(text: &str, prefix: &str, count: usize) -> Option<usize> {
    text.strip_prefix(prefix)?
        .parse::<usize>()
        .ok()
        .filter(|&index| index < count)
}

/// A bar under the header bar, hidden until it slides down. Its content
/// scrolls sideways in a window narrower than it, so that a bar, shown
/// or not, never makes the window wider (B-173).
pub fn bar_revealer(bar: &impl IsA<gtk::Widget>) -> gtk::Revealer {
    gtk::Revealer::builder()
        .child(&sideways(bar))
        .transition_type(gtk::RevealerTransitionType::SlideDown)
        .build()
}

/// `child` in a frame that is as wide as it when there is room, and that
/// scrolls it sideways when there is not: a bar or a banner under the
/// header bar then never makes the window wider than 360 px (B-173).
pub fn sideways(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .child(child)
        .hscrollbar_policy(gtk::PolicyType::External)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_width(true)
        .propagate_natural_height(true)
        .build()
}

/// The value of a boolean action's state.
pub fn state_of(action: &gtk::gio::SimpleAction) -> bool {
    action
        .state()
        .and_then(|s| s.get::<bool>())
        .unwrap_or(false)
}

/// Sets the state of a stateful action without running it.
pub fn set_state(window: &impl IsA<gtk::gio::ActionMap>, name: &str, value: glib::Variant) {
    if let Some(action) = window
        .lookup_action(name)
        .and_then(|a| a.downcast::<gtk::gio::SimpleAction>().ok())
        && action.state().as_ref() != Some(&value)
    {
        action.set_state(&value);
    }
}

/// Shows the strings of a list as labels, cut short to `chars`
/// characters when it is given.
pub(crate) fn label_factory(chars: Option<i32>) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let label = gtk::Label::builder().xalign(0.0).build();
        if let Some(chars) = chars {
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            label.set_max_width_chars(chars);
        }
        item.set_child(Some(&label));
    });
    factory.connect_bind(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let text = item
            .item()
            .and_downcast::<gtk::StringObject>()
            .map(|s| s.string().to_string())
            .unwrap_or_default();
        if let Some(label) = item.child().and_downcast::<gtk::Label>() {
            label.set_label(&text);
        }
    });
    factory
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AC-17 of B-165: the Inspector is as wide as the mockups draw it,
    /// and what each level and selection shows fits in that width.
    #[test]
    fn ac_17_each_level_and_selection_fits_its_width() {
        use crate::inspector::{Context, DOCUMENT, FORMAT};
        crate::with_gtk(|| {
            let _ = adw::init();
            crate::load_css();
            let inspector = Inspector::new(Rc::new(|| None));
            inspector.chart();
            let root: gtk::Widget = inspector.root.clone().upcast();
            let mut widths = Vec::new();
            for level in [FORMAT, DOCUMENT] {
                inspector.levels.show_level(level);
                for context in [
                    Context::Text,
                    Context::Image,
                    Context::Shape,
                    Context::Line,
                    Context::Connection,
                    Context::TextBox,
                    Context::Movie,
                    Context::Sound,
                    Context::Group,
                    Context::Table,
                    Context::Chart,
                    Context::Pie,
                    Context::Donut,
                    Context::Series,
                    Context::Wedge,
                    Context::Segment,
                    Context::Equation,
                    Context::EquationInText,
                    Context::Gallery,
                    Context::Drawing,
                    Context::Model,
                ] {
                    inspector.levels.show(context);
                    let width = inspector.levels.width();
                    let (min, ..) = root.measure(gtk::Orientation::Horizontal, -1);
                    assert!(
                        min <= width,
                        "{level} {context:?} needs {min} px of {width}"
                    );
                    widths.push((level, context, width));
                }
            }
            let width = |level, context| {
                widths
                    .iter()
                    .find(|w| w.0 == level && w.1 == context)
                    .map(|w| w.2)
            };
            assert_eq!(width(FORMAT, Context::Text), Some(332));
            assert_eq!(width(FORMAT, Context::Image), Some(372));
            assert_eq!(width(FORMAT, Context::Table), Some(404));
            assert_eq!(width(FORMAT, Context::Chart), Some(404));
            assert_eq!(width(FORMAT, Context::Pie), Some(372));
            assert_eq!(width(FORMAT, Context::Series), Some(372));
            assert_eq!(width(DOCUMENT, Context::Text), Some(404));
        });
    }

    /// C5-chart-panes AC-37. T126.
    #[test]
    fn t126_one_series_has_the_tabs_chart_series_and_style() {
        use desk_model::chart::ChartKind;
        crate::with_gtk(|| {
            crate::editing::surfaces_test::on_every_surface(|editor, surface| {
                let held = editor.clone();
                let inspector = Inspector::new(Rc::new(move || Some(held.clone())));
                let shows = || {
                    inspector.show(&editor.format());
                    inspector.levels.tabs_shown()
                };
                assert!(
                    inspector.chart.get().is_none(),
                    "no chart yet on a {surface}"
                );
                for (kind, whole, one) in [
                    (
                        ChartKind::Column,
                        &["chart", "axis", "series", "arrange"][..],
                        ["chart", "series", "style"],
                    ),
                    (
                        ChartKind::Pie,
                        &["chart", "wedges", "arrange"],
                        ["chart", "wedges", "style"],
                    ),
                    (
                        ChartKind::Donut,
                        &["chart", "segments", "arrange"],
                        ["chart", "segments", "style"],
                    ),
                ] {
                    editor.insert_chart(kind);
                    let id = editor.selected_objects()[0];
                    assert_eq!(shows().0, whole, "{kind:?} on a {surface}");
                    inspector.levels.show_tab(one[1]);
                    // The list of the series stays in front.
                    let list = inspector.chart().list_of_series();
                    list.set_selected(1);
                    assert_eq!(shows().0, one, "{kind:?} on a {surface}");
                    assert_eq!(shows().1, one[1], "{kind:?} on a {surface}");
                    inspector.levels.show_tab("style");
                    assert_eq!(shows().1, "style");
                    list.set_selected(0);
                    assert_eq!(shows().0, whole, "{kind:?} on a {surface}");
                    // A locked chart has only Arrange, and another object ends
                    // the choice.
                    list.set_selected(1);
                    editor.lock_objects(true);
                    assert_eq!(shows().0, ["arrange"], "{kind:?} on a {surface}");
                    editor.lock_objects(false);
                    assert_eq!(shows().0, one, "{kind:?} on a {surface}");
                    editor.select_objects(Vec::new());
                    shows();
                    editor.select_objects(vec![id]);
                    assert_eq!(shows().0, whole, "{kind:?} on a {surface}");
                }
            });
        });
    }

    /// C5-chart-panes AC-65. T124, T125.
    #[test]
    fn t124_t125_the_lines_of_a_chart_have_tabs_of_their_own() {
        use desk_model::chart::{AxisId, ChartKind, ChartLine, Element, ErrorAmount, ErrorBars};
        use desk_model::chart::{ReferenceKind, ReferenceLine, TrendKind, Trendline};
        crate::with_gtk(|| {
            crate::editing::surfaces_test::on_every_surface(|editor, surface| {
                let held = editor.clone();
                let inspector = Inspector::new(Rc::new(move || Some(held.clone())));
                editor.insert_chart(ChartKind::Column);
                // With no window to say how much is in sight, it is tiny.
                editor.set_object("Resize", |chart| {
                    chart.frame.width = desk_model::Length::from_pt(360.0);
                    chart.frame.height = desk_model::Length::from_pt(240.0);
                });
                editor.change_chart("Lines", |chart| {
                    chart.value_axis.reference_lines = vec![ReferenceLine {
                        kind: ReferenceKind::Average,
                        name: String::new(),
                        show_name: false,
                        show_value: false,
                        line: ChartLine::REFERENCE,
                        text: None,
                    }];
                    let style = &mut chart.styles_mut()[0];
                    style.errors = Some(ErrorBars::new(ErrorAmount::Percent(
                        desk_model::table::Num(20.0),
                    )));
                    style.trend = Some(Trendline::new(TrendKind::Linear));
                });
                for (part, groups) in [
                    (Element::ErrorBars(0, false), ["Bar Style", "Shadow"]),
                    (Element::Trendline(0), ["Stroke", "Shadow"]),
                    (Element::Reference(AxisId::Value, 0), ["Stroke", "Shadow"]),
                    (Element::ErrorBars(0, false), ["Bar Style", "Shadow"]),
                ] {
                    editor.choose_elements(&[part]);
                    inspector.show(&editor.format());
                    inspector.levels.show_tab("line");
                    let (tabs, shown) = inspector.levels.tabs_shown();
                    assert_eq!(tabs, ["chart", "line"], "{part:?} on a {surface}");
                    assert_eq!(shown, "line", "{part:?} on a {surface}");
                    // The group of the shadow goes from one tab to the other.
                    let [bars, line] = inspector.chart().line_tabs();
                    let own = if groups[0] == "Stroke" { line } else { bars };
                    let names: Vec<_> = (own.iter().map(|group| group.widget()))
                        .filter(|group| group.is_ancestor(inspector.widget()))
                        .map(|group| group.title().to_string())
                        .collect();
                    assert_eq!(names, groups, "{part:?} on a {surface}");
                    let (least, ..) = inspector.widget().measure(gtk::Orientation::Horizontal, -1);
                    let width = inspector.levels.width();
                    assert!(least <= width, "{part:?} needs {least} px of {width}");
                }
            });
        });
    }

    /// C5-chart-panes AC-59 and AC-60. T121.
    #[test]
    fn t121_the_title_and_the_legend_have_tabs_of_their_own() {
        use desk_model::chart::{ChartKind, ChartPart, Element};
        crate::with_gtk(|| {
            crate::editing::surfaces_test::on_every_surface(|editor, surface| {
                let held = editor.clone();
                let inspector = Inspector::new(Rc::new(move || Some(held.clone())));
                let root = inspector.widget();
                editor.insert_chart(ChartKind::Pie);
                editor.change_chart("Title", |chart| chart.title = Some("Sales".into()));
                for (part, tabs) in [
                    (
                        Element::Text(ChartPart::Title),
                        &["chart", "title", "arrange"][..],
                    ),
                    (Element::Legend, &["style", "arrange"]),
                    (
                        Element::Text(ChartPart::Title),
                        &["chart", "title", "arrange"],
                    ),
                    (Element::Series(0), &["chart", "wedges", "style"]),
                ] {
                    editor.choose_elements(&[part]);
                    inspector.show(&editor.format());
                    let shown = inspector.levels.tabs_shown().0;
                    assert_eq!(shown, tabs, "{part:?} on a {surface}");
                    let (least, ..) = root.measure(gtk::Orientation::Horizontal, -1);
                    let width = inspector.levels.width();
                    assert!(least <= width, "{part:?} needs {least} px of {width}");
                }
                editor.choose_elements(&[]);
                inspector.show(&editor.format());
                let shown = inspector.levels.tabs_shown().0;
                assert_eq!(shown, ["chart", "wedges", "arrange"], "{surface}");
            });
        });
    }

    /// C5-chart-panes AC-37. T126: the list goes to other tabs, and the
    /// keyboard with it.
    #[test]
    fn t126_the_keyboard_stays_on_the_list_of_the_series() {
        crate::with_gtk(|| {
            let page = desk_model::Document::new_page_layout();
            let editor = TextEditor::new(&crate::DocumentView::new(), page);
            let held = editor.clone();
            let inspector = Inspector::new(Rc::new(move || Some(held.clone())));
            editor.insert_chart(desk_model::chart::ChartKind::Line);
            inspector.show(&editor.format());
            // As the window does.
            let (of, shown) = (editor.clone(), Rc::downgrade(&inspector));
            editor.connect_selection_changed(move || {
                if let Some(inspector) = shown.upgrade() {
                    inspector.show(&of.format());
                }
            });
            inspector.levels.show_tab("series");
            let window = gtk::Window::builder().child(&inspector.root).build();
            window.present();
            let list = inspector.chart().list_of_series();
            let context = glib::MainContext::default();
            while !list.is_mapped() {
                context.iteration(true);
            }
            assert!(list.grab_focus());
            list.set_selected(2);
            assert_eq!(inspector.levels.tabs_shown().0.last().unwrap(), "style");
            let focus = gtk::prelude::GtkWindowExt::focus(&window).unwrap();
            assert!(focus.is_ancestor(&list), "{focus:?}");
            window.destroy();
        });
    }

    /// B-125-text-panes AC-25 and AC-26: the rows of the indents say what the
    /// selected paragraphs do not share, and Left leaves the first line of
    /// each where it is.
    #[test]
    fn w125_the_indents_of_paragraphs_that_differ() {
        crate::with_gtk(|| {
            use crate::editing::surfaces_test::{pick, with_words};
            with_words("One\nTwo", |editor, surface, _| {
                let held = editor.clone();
                let inspector = Inspector::new(Rc::new(move || Some(held.clone())));
                for (paragraph, left, first) in [(0, 10, 20), (1, 30, -10)] {
                    pick(editor, (paragraph, 0), (paragraph, 0));
                    let attrs = ParaAttrs {
                        left_indent: Some(Length::from_points(left)),
                        first_line_indent: Some(Length::from_points(first)),
                        ..ParaAttrs::default()
                    };
                    editor.set_paragraph_attrs("Indent", &attrs);
                }
                editor.select_all();
                let indents = || {
                    let format = editor.format();
                    inspector.show(&format);
                    let looks = format.texts.iter().map(|t| {
                        let left = t.paragraph.left_indent;
                        let first = left + t.paragraph.first_line_indent;
                        (left.to_pt().round(), first.to_pt().round())
                    });
                    looks.collect::<Vec<_>>()
                };
                assert_eq!(indents(), [(10.0, 30.0), (30.0, 20.0)], "on a {surface}");
                assert!(!inspector.left.get_visible() && !inspector.first_line.get_visible());
                assert!(inspector.right.get_visible() && inspector.before.get_visible());
                let units = inspector.units.get();
                let typed = |points: f64| {
                    let value = tab_stops::in_units(Length::from_pt(points), units);
                    format!("{value:.4}")
                };
                inspector.left.type_different(&typed(36.0));
                assert_eq!(indents(), [(36.0, 30.0), (36.0, 20.0)], "on a {surface}");
                assert!(inspector.left.get_visible());
                inspector.first_line.type_different(&typed(72.0));
                assert_eq!(indents(), [(36.0, 72.0)], "on a {surface}");
            });
        });
    }

    /// AC-55 and AC-56 of docs/specs/B-124-shapes-and-lines.md.
    #[test]
    fn obj_13_w125_texts_of_objects_with_different_values_say_so() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(
                &crate::DocumentView::new(),
                desk_model::Document::new_page_layout(),
            );
            let held = editor.clone();
            let inspector = Inspector::new(Rc::new(move || Some(held.clone())));
            let attrs = |bold: bool, points: i32, color| desk_model::CharAttrs {
                font_size: Some(Length::from_points(points)),
                weight: bold.then_some(desk_model::FontWeight::BOLD),
                color: Some(color),
                ..desk_model::CharAttrs::default()
            };
            let boxed = |text: &str, attrs: &desk_model::CharAttrs| {
                editor.insert_shape(crate::editing::NewShape::TextBox);
                editor.replace_selection("Typing", text);
                editor.leave_story(None);
                let id = editor.document().objects().iter().last().unwrap().id;
                editor.select_objects(vec![id]);
                editor.set_character_attrs("Look", attrs);
                id
            };
            let (red, blue) = (Rgba::rgb(200, 0, 0), Rgba::rgb(0, 0, 200));
            let first = boxed("One", &attrs(true, 12, red));
            editor.set_object("Columns", |o| {
                o.text_box_mut().unwrap().columns = desk_model::Columns::equal(2, 0);
            });
            let second = boxed("Two", &attrs(false, 30, blue));
            editor.set_paragraph_attrs(
                "Alignment",
                &ParaAttrs {
                    alignment: Some(Alignment::Right),
                    space_after: Some(Length::from_points(9)),
                    ..ParaAttrs::default()
                },
            );
            let both = || {
                editor.select_objects(vec![first, second]);
                let format = editor.format();
                inspector.show(&format);
                format
            };
            let format = both();
            assert_eq!(format.texts.len(), 2);
            assert!(format.characters_differ(|c| c.weight.is_bold()));
            assert!(!format.characters_differ(|c| c.italic));
            assert!(format.paragraphs_differ(|t| t.paragraph.alignment));
            let text = &inspector.object_text;
            let (size, color) = text.shown_different();
            assert!(size && color && !inspector.after.get_visible());
            assert!(inspector.before.get_visible());

            // A number goes to both, also when the first one has it.
            text.type_size("12");
            let sizes = |format: &Format| {
                let texts = format.texts.iter();
                let sizes = texts.map(|t| t.character.as_ref().unwrap().font_size.to_pt());
                sizes.collect::<Vec<_>>()
            };
            let format = both();
            assert_eq!(sizes(&format), [12.0, 12.0]);
            assert_eq!(text.shown_different(), (false, true));
            // The rest of each text stays.
            assert!(format.characters_differ(|c| c.color));
            inspector.after.type_different("4");
            assert!(!both().paragraphs_differ(|t| t.paragraph.space_after));
            assert!(both().paragraphs_differ(|t| t.paragraph.alignment));
            // The same rows of the Text Box group.
            let columns = || {
                let objects = editor.object_info().unwrap().objects;
                let columns = objects.iter().map(|o| o.text_box().unwrap().columns.count);
                columns.collect::<Vec<_>>()
            };
            assert_eq!(columns(), [2, 1]);
            inspector.objects.type_columns("2");
            assert_eq!(columns(), [2, 2]);

            // A shape with no text has a paragraph and no characters.
            editor.insert_shape(crate::editing::NewShape::Rectangle);
            let shape = editor.selected_objects()[0];
            editor.select_objects(vec![shape, second]);
            let format = editor.format();
            assert!(format.object_text && !format.characters_differ(|c| c.color));
            assert_eq!(format.character.color, blue);
            assert!(format.paragraphs_differ(|t| t.paragraph.alignment));
            // One object, or text, shows its values.
            editor.select_objects(vec![second]);
            inspector.show(&editor.format());
            assert_eq!(text.shown_different(), (false, false));
            assert!(inspector.after.get_visible());
        });
    }

    /// B-125-text-panes AC-24 (T133, S064): the Text tab of an object has the
    /// paragraph style and the character style of its text, on every surface.
    #[test]
    fn t133_s064_the_text_tab_of_an_object_shows_its_styles() {
        use crate::editing::surfaces_test::{on_every_surface, with_words};
        crate::with_gtk(|| {
            let shown = |editor: &TextEditor| {
                let held = editor.clone();
                let inspector = Inspector::new(Rc::new(move || Some(held.clone())));
                inspector.set_styles(editor);
                let overrides = editor.overrides();
                inspector.show_styles(&editor.format(), editor.character_style(), overrides);
                inspector.object_styling.shown()
            };
            with_words("Styled", |editor, surface, id| {
                editor.leave_story(None);
                editor.select_objects(vec![id]);
                let (name, character, update, on, characters) = shown(editor);
                assert!(!name.is_empty() && !update && on && characters, "{surface}");
                assert_eq!(character, tr("None"), "{surface}");
                let attrs = desk_model::CharAttrs {
                    italic: Some(true),
                    ..desk_model::CharAttrs::default()
                };
                editor.set_character_attrs("Italic", &attrs);
                let (changed, _, update, ..) = shown(editor);
                assert_eq!((changed, update), (format!("{name}*"), true), "{surface}");
                editor.set_object("Lock", |o| o.locked = true);
                assert!(!shown(editor).3, "{surface}");
            });
            // A shape with no text has a paragraph and no characters.
            on_every_surface(|editor, surface| {
                editor.insert_shape(crate::editing::NewShape::Rectangle);
                let (_, _, _, on, characters) = shown(editor);
                assert!(on && !characters, "{surface}");
            });
        });
    }

    /// The Inspector over a document with one object of each kind, and
    /// calls `show` with each kind selected.
    fn with_each_object(document: desk_model::Document, show: &dyn Fn(&str, &Inspector)) {
        use crate::editing::NewShape;
        let view = crate::DocumentView::new();
        let editor = TextEditor::new(&view, document);
        let shown = editor.clone();
        let inspector = Inspector::new(Rc::new(move || Some(shown.clone())));
        let data = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../desk-3d/tests/data/animated.glb"
        );
        let kinds: [(&str, &dyn Fn()); 15] = [
            ("shape", &|| editor.insert_shape(NewShape::Star)),
            ("effects", &|| {
                editor.style_objects("Look", |style, _| {
                    style.shadow = Some(desk_model::ObjectShadow::default());
                    style.reflection = Some(50);
                    style.frame = Some(desk_model::PictureFrame {
                        style: desk_model::FrameStyle::ALL[0],
                        scale: 100,
                    });
                });
                editor.show_captions(true, true);
                editor.show_captions(false, true);
            }),
            ("line", &|| editor.insert_shape(NewShape::Line)),
            ("connection", &|| {
                editor.insert_connection(desk_model::ConnectionKind::Straight)
            }),
            ("text box", &|| editor.insert_shape(NewShape::TextBox)),
            ("image", &|| {
                let picture = crate::bullet_pictures::default_picture().unwrap();
                editor.insert_picture_at(picture, None);
            }),
            ("movie", &|| {
                editor.insert_media(crate::media_pane::tests::movie(), None)
            }),
            ("sound", &|| {
                let sound = crate::record_dialog::recorded(&[1_000; 44_100]).unwrap();
                editor.insert_media(sound, None);
            }),
            ("equation", &|| {
                editor.insert_equation(desk_model::Equation {
                    mathml: "<math><mi>x</mi></math>".into(),
                    latex: Some("x".into()),
                });
            }),
            ("gallery", &|| editor.insert_gallery()),
            ("drawing", &|| {
                editor.start_drawing();
                editor.draw_line(&[(100.0, 100.0), (150.0, 140.0)]);
                editor.finish_drawing();
            }),
            ("model", &|| {
                let model = desk_model::Model3d::from_bytes(std::fs::read(data).unwrap());
                editor.insert_model(model.unwrap(), None);
            }),
            ("table", &|| editor.insert_table()),
            ("chart", &|| {
                editor.insert_chart(desk_model::chart::ChartKind::Column)
            }),
            ("text", &|| editor.select_objects(Vec::new())),
        ];
        for (name, make) in kinds {
            make();
            inspector.show(&editor.format());
            show(name, &inspector);
        }
    }

    /// AC-6 of docs/specs/B-233-inspector-panes.md. The titles of the tabs
    /// are never cut short, so long ones may widen the pane (D-080); its
    /// rows never do.
    #[test]
    fn b232_the_rows_fit_the_width_of_the_pane_in_every_language() {
        use crate::inspector::{DOCUMENT, FORMAT};
        // The room at each side of the groups.
        const MARGINS: i32 = 24;
        fn check(widget: &gtk::Widget, room: i32, at: &str) {
            if !widget.get_visible() {
                return;
            }
            if let Some(row) = widget.downcast_ref::<adw::PreferencesRow>() {
                let (min, ..) = row.measure(gtk::Orientation::Horizontal, -1);
                assert!(
                    min <= room,
                    "{at}: {} needs {min} px of {room}",
                    row.title()
                );
            }
            let mut child = widget.first_child();
            while let Some(widget) = child {
                check(&widget, room, at);
                child = widget.next_sibling();
            }
        }
        crate::with_gtk(|| {
            let _ = adw::init();
            crate::load_css();
            for language in crate::i18n::languages() {
                crate::i18n::in_language(Some(language), || {
                    let document = desk_model::Document::new_word_processing();
                    with_each_object(document, &|kind, inspector| {
                        for level in [DOCUMENT, FORMAT] {
                            inspector.levels.show_level(level);
                            let room = inspector.levels.width() - MARGINS;
                            let at = format!("{language} {level} {kind}");
                            check(inspector.root.upcast_ref(), room, &at);
                        }
                    });
                });
            }
        });
    }

    #[test]
    fn obj_30_objects_of_different_kinds_have_what_they_share() {
        crate::with_gtk(|| {
            let _ = adw::init();
            let view = crate::DocumentView::new();
            let editor = TextEditor::new(&view, desk_model::Document::new_page_layout());
            let shown = editor.clone();
            let inspector = Inspector::new(Rc::new(move || Some(shown.clone())));
            let has = |tab: &str| inspector.levels.show_tab(tab);
            let insert = |insert: &dyn Fn()| {
                insert();
                editor.selected_objects()[0]
            };
            let shape = insert(&|| editor.insert_shape(crate::editing::NewShape::Rectangle));
            let line = insert(&|| editor.insert_shape(crate::editing::NewShape::Line));
            let chart = insert(&|| editor.insert_chart(desk_model::chart::ChartKind::Column));
            let picture = insert(&|| {
                let picture = crate::bullet_pictures::default_picture().unwrap();
                editor.insert_picture_at(picture, None);
            });
            let select = |ids: &[desk_model::NodeId]| {
                editor.select_objects(ids.to_vec());
                inspector.show(&editor.format());
            };

            // PS-3190: Arrange alone, without the menu of placeholders.
            select(&[shape, chart]);
            assert!(has("arrange") && !has("chart") && !has("style"));
            assert!(!inspector.placeholder.widget().is_visible());
            // PS-3191: a shape and an image have a style too.
            select(&[shape, picture]);
            assert!(has("arrange") && has("style") && !has("image") && !has("text"));
            // Shapes and lines are one kind.
            select(&[shape, line]);
            assert!(has("style") && has("text") && has("arrange"));
            assert!(inspector.placeholder.widget().is_visible());
            select(&[chart]);
            assert!(has("chart") && has("arrange"));
        });
    }

    #[test]
    fn int_03_a_page_layout_document_has_the_controls_of_a_page() {
        crate::with_gtk(|| {
            let _ = adw::init();
            let view = crate::DocumentView::new();
            let editor = TextEditor::new(&view, desk_model::Document::new_word_processing());
            let shown = editor.clone();
            let inspector = Inspector::new(Rc::new(move || Some(shown.clone())));
            let has = |tab: &str| inspector.levels.show_tab(tab);
            inspector.show(&editor.format());
            assert!(has("section") && has("bookmarks") && has("layout"));
            assert!(!has("page"));

            // Pages shows the pane Page with nothing selected (PS-2539), and
            // no tabs of sections and bookmarks (PS-2549, PS-2558).
            editor.convert_to_page_layout();
            inspector.show(&editor.format());
            assert!(has("page") && has("info"));
            assert!(!has("section") && !has("bookmarks") && !has("layout"));
            assert!(!inspector.notes.widget().is_visible());

            // A line has no text (PS-0476), and leaves the page its groups.
            editor.insert_shape(crate::editing::NewShape::Line);
            inspector.show(&editor.format());
            assert!(has("style") && has("arrange") && !has("text") && !has("page"));
            // The rules of cells need a table (PS-2167, PS-2500).
            assert!(!has("cell"));

            editor.convert_to_word_processing();
            inspector.show(&editor.format());
            assert!(has("section") && has("bookmarks"));
            assert!(inspector.notes.widget().is_visible());
        });
    }

    #[test]
    fn b192_a_drag_names_only_an_item_that_exists() {
        assert_eq!(index_named("desk-slide:2", "desk-slide:", 3), Some(2));
        assert_eq!(index_named("desk-slide:3", "desk-slide:", 3), None);
        assert_eq!(
            index_named("desk-slide:18446744073709551616", "desk-slide:", 3),
            None
        );
        assert_eq!(index_named("desk-slide:-1", "desk-slide:", 3), None);
        assert_eq!(index_named("desk-slide: 1", "desk-slide:", 3), None);
        assert_eq!(index_named("desk-topic:1", "desk-slide:", 3), None);
        assert_eq!(index_named("1", "desk-slide:", 3), None);
    }

    #[test]
    fn colors_go_to_gdk_and_back() {
        for color in [
            Rgba::BLACK,
            Rgba::rgb(200, 30, 7),
            Rgba {
                a: 128,
                ..Rgba::rgb(1, 2, 3)
            },
        ] {
            assert_eq!(from_gdk(&to_gdk(color)), color);
        }
    }

    #[test]
    fn alignments_name_their_actions() {
        for alignment in [
            Alignment::Left,
            Alignment::Center,
            Alignment::Right,
            Alignment::Justify,
        ] {
            assert_eq!(alignment_of(alignment_name(alignment)), Some(alignment));
        }
        assert_eq!(alignment_name(Alignment::Auto), "left");
        assert_eq!(alignment_of("middle"), None);
    }

    #[test]
    fn inspector_rows_set_one_attribute() {
        // Indents are in the units of the rulers, and spacing in points.
        assert_eq!(
            Field::FirstLine
                .attrs(0.25, Units::Inches)
                .first_line_indent,
            Some(Length::from_pt(18.0))
        );
        assert_eq!(
            Field::Before.attrs(6.0, Units::Inches).space_before,
            Some(Length::from_pt(6.0))
        );
        assert!(
            Field::Before
                .attrs(6.0, Units::Points)
                .left_indent
                .is_none()
        );
    }

    #[test]
    fn fmt_18_indents_leave_18_points_of_the_column() {
        // Letter with margins of 72: a column of 468 points.
        let mut format = Format::default();
        format.paragraph.left_indent = Length::from_pt(100.0);
        format.paragraph.first_line_indent = Length::from_pt(-40.0);
        format.paragraph.right_indent = Length::from_pt(50.0);
        let column =
            (format.setup.width - format.setup.margin_left - format.setup.margin_right).to_pt();
        let pt = |field: Field, value: f64| {
            field.indent_attrs(value, Units::Points, &format.setup, &format.paragraph)
        };
        // First is where the first line starts, kept from 0 to W - R - 18,
        // and leaves Left alone.
        assert_eq!(
            pt(Field::FirstLine, -100.0).first_line_indent,
            Some(Length::from_pt(-100.0))
        );
        let first = pt(Field::FirstLine, 1000.0);
        assert_eq!(
            first.first_line_indent,
            Some(Length::from_pt(column - 50.0 - 18.0 - 100.0))
        );
        assert!(first.left_indent.is_none());
        // Left keeps the first line where it was, at 60.
        let left = pt(Field::Left, 1000.0);
        let new_left = column - 50.0 - 18.0;
        assert_eq!(left.left_indent, Some(Length::from_pt(new_left)));
        assert_eq!(
            left.first_line_indent,
            Some(Length::from_pt(60.0 - new_left))
        );
        // Right up to W less the larger of Left and First.
        assert_eq!(
            pt(Field::Right, 1000.0).right_indent,
            Some(Length::from_pt(column - 100.0 - 18.0))
        );
        assert_eq!(pt(Field::Right, -5.0).right_indent, Some(Length::ZERO));
    }

    /// B-261, the survey of Pages (PS-0406): Hyphenate Words is of the
    /// paragraph of the cursor, and the document has a switch of its own.
    #[test]
    fn b261_words_are_hyphenated_by_paragraph_or_in_the_document() {
        crate::with_gtk(|| {
            let document = desk_model::Document::new_word_processing();
            let editor = TextEditor::new(&crate::DocumentView::new(), document);
            editor.replace_selection("Typing", "one\ntwo");
            let held = editor.clone();
            let inspector = Inspector::new(Rc::new(move || Some(held.clone())));
            let at = |paragraph: usize| {
                editor.go_to_paragraph(paragraph);
                let format = editor.format();
                inspector.show(&format);
                format
            };
            let before = at(1).paragraph.hyphenate;
            inspector.hyphenate.set_active(!before);
            assert_eq!(at(1).paragraph.hyphenate, !before);
            assert_eq!(at(0).paragraph.hyphenate, before);
            assert_eq!(inspector.hyphenate.is_active(), before);
            let all = at(0).text_settings.hyphenation;
            inspector.document_hyphenation.set_active(!all);
            assert_eq!(at(0).text_settings.hyphenation, !all);
        });
    }

    /// B-261, the survey of Pages (PS-1271 to PS-1276 and the rows of the
    /// menu states like them): what Pages turns off for an object is in a
    /// tab that shows only with one that has it, and so are the rows of a
    /// placeholder (PS-2437, PS-2438).
    #[test]
    fn b261_each_object_has_only_the_tabs_of_its_kind() {
        crate::with_gtk(|| {
            let _ = adw::init();
            let document = desk_model::Document::new_word_processing();
            with_each_object(document, &|kind, inspector| {
                for (tab, of) in [("cell", "table"), ("image", "image"), ("movie", "movie")] {
                    assert_eq!(inspector.levels.show_tab(tab), kind == of, "{tab}: {kind}");
                }
                // A new text box is typed in, with the tabs of text.
                let typed = ["text", "text box"].contains(&kind);
                let arranged = inspector.levels.show_tab(crate::inspector::ARRANGE);
                assert_eq!(arranged, !typed, "{kind}");
            });
        });
    }
}
