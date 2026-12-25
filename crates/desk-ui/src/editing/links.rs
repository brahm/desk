// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Links, bookmarks and tables of contents (EST-23, EST-25, EST-26).

use std::sync::Arc;

use desk_model::{Document, FIELD_CHARACTER, ModelError, StyleFamily, StyleId};
use gtk::glib;
use gtk::prelude::*;

use crate::i18n::tr;
use crate::links::{Kind, SLIDES};
use crate::text_nav::{self, Selection, SpanRect, Spot};

use super::{TextEditor, at_spot};

/// The linked text at a spot: the character after it, or else the one
/// before, with the link and the range of the text that shares it.
pub(super) fn link_at(
    document: &Document,
    spot: Spot,
) -> Option<(Arc<str>, std::ops::Range<usize>)> {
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
pub(super) fn bookmarks(document: &Document) -> Vec<(Arc<str>, Spot, Spot)> {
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

/// The phone number that the text before the cursor ends with, as
/// [`typed_address`] gives an address (NS-0663): its groups of digits, with
/// what stands between them. A number of the whole world starts with "+". Any
/// other has an area code between parentheses, or ends in a group of four
/// digits after one of three to five, or starts with zero and goes in pairs,
/// as in France. Dates, years and amounts are not phone numbers.
pub fn typed_phone(before: &str) -> Option<(std::ops::Range<usize>, String)> {
    let part = |c: char| {
        c.is_ascii_digit() || matches!(c, '+' | '(' | ')' | '-' | '.' | '/' | ' ' | '\u{a0}')
    };
    let end = before
        .trim_end_matches(|c: char| !c.is_alphanumeric() && !c.is_whitespace())
        .len();
    if !before[..end].ends_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let from = before[..end]
        .char_indices()
        .rev()
        // Longer than any number with its marks.
        .take(40)
        .take_while(|(_, c)| part(*c))
        .last()?
        .0;
    // After another number, only one that starts as no group does is apart
    // from it: a card has groups of four digits too.
    let digit = |c: char| c.is_ascii_digit();
    let starts = before[from..end].char_indices().filter(|&(i, c)| {
        let beside = |b: char| b.is_alphanumeric() || "_$€£#+(-./".contains(b);
        let first = digit(c) && !before[from..from + i].contains(digit);
        (first || matches!(c, '+' | '(' | '0')) && !before[..from + i].ends_with(beside)
    });
    let start = starts
        .map(|(i, _)| from + i)
        .find(|&i| is_phone(&before[i..end]))?;
    let number = &before[start..end];
    let link = crate::links::Target::Phone(number.replace('\u{a0}', " ")).link();
    Some((start..end, link))
}

/// Whether a text of digits and marks is written as a phone number.
fn is_phone(text: &str) -> bool {
    let groups: Vec<&str> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter(|g| !g.is_empty())
        .collect();
    let digits: usize = groups.iter().map(|g| g.len()).sum();
    let year = |g: &&str| g.len() == 4 && matches!(&g[..2], "19" | "20");
    if text.starts_with('+') {
        return (8..=15).contains(&digits);
    }
    if text.contains('/') || !(7..=13).contains(&digits) || groups.iter().all(year) {
        return false;
    }
    if text.starts_with('(') {
        return groups.len() > 1;
    }
    // With a point alone between two groups, it is a number with decimals.
    if groups.len() == 2 && !text.contains(['-', ' ', '\u{a0}']) {
        return false;
    }
    let pairs = text.starts_with('0') && groups.iter().all(|g| g.len() == 2);
    let ends = match groups.as_slice() {
        [.., a, b] => b.len() == 4 && (3..=5).contains(&a.len()),
        _ => false,
    };
    pairs || ends
}

/// The address or the phone number that the text before the cursor ends
/// with, by what the preferences make links of.
pub(super) fn typed_link(
    before: &str,
    preferences: &crate::preferences::Preferences,
) -> Option<(std::ops::Range<usize>, String)> {
    let address = || preferences.detect_links.then(|| typed_address(before))?;
    let phone = || preferences.detect_phones.then(|| typed_phone(before))?;
    address().or_else(phone)
}

/// Links text to a place, with the look of a link when the preferences give
/// it (NS-0664).
fn link_text(
    edit: &mut desk_model::Edit,
    from: desk_model::Position,
    to: desk_model::Position,
    link: Arc<str>,
) -> Result<(), ModelError> {
    if crate::preferences::get().link_style {
        edit.set_link_with_look(from, to, &link)
    } else {
        edit.set_link(from, to, Some(link))
    }
}

/// Makes the address or the phone number that ends before `at` a link,
/// unless its text links somewhere already (TXT-07). A phone number typed on
/// after a space links whole.
pub(super) fn detect_link(
    edit: &mut desk_model::Edit,
    at: desk_model::Position,
    preferences: &crate::preferences::Preferences,
) -> Result<(), ModelError> {
    let paragraph = edit.document().paragraph(at.paragraph)?;
    let text = paragraph.text();
    let before = text.get(..at.offset).unwrap_or_default();
    let Some((range, target)) = typed_link(before, preferences) else {
        return Ok(());
    };
    // The start of a number that was typed until now links already.
    let (_, attrs) = paragraph.format_at(range.start + 1);
    if attrs.link.flatten().is_some_and(|link| {
        !(target.starts_with("tel:") && target.starts_with(&*link) && target.len() > link.len())
    }) {
        return Ok(());
    }
    link_text(
        edit,
        desk_model::Position::new(at.paragraph, range.start),
        desk_model::Position::new(at.paragraph, range.end),
        Arc::from(target),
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
        || text.starts_with("desk:")
    {
        text.to_owned()
    } else if text.contains('@') && !text.contains(char::is_whitespace) {
        format!("mailto:{text}")
    } else {
        format!("https://{text}")
    }
}

/// Where a link goes, in words: the page, the sheet or the slide of the
/// document by its name, or its whole address (D-030).
pub(super) fn link_words(document: &Document, link: &str) -> String {
    use crate::links::Target;
    match Target::parse(link) {
        Target::Page(number @ 1..) => {
            let place = super::comments::page_name(document, number as usize - 1);
            tr("Goes to {place}").replace("{place}", &place)
        }
        Target::Slide(slide) => slide.describe(),
        _ => crate::links::shown(link),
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

impl TextEditor {
    /// The kinds of link that the document offers (B-169 AC-8), and the
    /// names of the places that the list of a sheet or of a slide has.
    pub fn link_kinds(&self) -> (&'static [Kind], Vec<String>) {
        let state = self.state.borrow();
        let document = Self::main_document(&state);
        let kinds = Kind::of(document);
        let mut places = Vec::new();
        if kinds.iter().any(|kind| kind.is_listed()) {
            if document.is_presentation() {
                places.extend(SLIDES.iter().map(|(_, slide)| slide.name()));
            }
            let pages = document.page_setup().layout_pages.unwrap_or(0) as usize;
            let pages = document.sheets().map_or(pages, |sheets| sheets.len());
            places.extend((0..pages).map(|page| super::comments::page_name(document, page)));
        }
        (kinds, places)
    }

    /// Where a link goes until the user names its place: the web, or the
    /// next slide, the first kind that Keynote 16.0 offers.
    pub(super) fn new_link(&self) -> &'static str {
        if self.is_presentation() {
            "desk:slide/next"
        } else {
            "https://"
        }
    }

    /// Whether the selected objects, the selected text or the cursor is on
    /// a link.
    pub fn has_link(&self) -> bool {
        self.link_here().is_some()
    }

    /// The link of the selected cells, of the first of the selected
    /// objects, or of the text (W102).
    pub(super) fn link_here(&self) -> Option<Arc<str>> {
        if self.selected_cells().is_some() {
            return self.cells_link();
        }
        let state = self.state.borrow();
        let document = state.editor.document();
        match state.objects.first() {
            Some(id) if state.story.is_none() => document.objects().get(*id)?.link.clone(),
            _ => link_at(document, state.selection.ordered().0).map(|(link, _)| link),
        }
    }

    /// The text of the link at the cursor or of the selected cell, that the
    /// popover of the link lets change (B-169 AC-13).
    pub fn link_text(&self) -> Option<String> {
        if self.selected_cells().is_some() {
            return self.linked_cell_text();
        }
        if self.has_selected_objects() {
            return None;
        }
        let state = self.state.borrow();
        let document = state.editor.document();
        let start = state.selection.ordered().0;
        let (_, range) = link_at(document, start)?;
        let text = document.body().get(start.paragraph)?.text();
        text.get(range).map(str::to_owned)
    }

    /// Changes the text of the link at the cursor, and selects it, or that
    /// of the selected cell. A link keeps some text, in one paragraph.
    pub fn set_link_text(&self, text: &str) {
        let text = text.replace(char::is_control, " ");
        let Some(old) = self.link_text().filter(|old| *old != text) else {
            return;
        };
        if text.is_empty() {
            self.view.area().error_bell();
            return;
        }
        if self.selected_cells().is_some() {
            self.set_linked_cell_text(&text);
            return;
        }
        let start = self.selection().ordered().0;
        let link = link_at(self.state.borrow().editor.document(), start);
        let (Some((link, range)), Some(first)) = (link, old.chars().next()) else {
            return;
        };
        let paragraph = start.paragraph;
        let spot = |offset| Spot::new(paragraph, offset);
        self.select(Selection::cursor(spot(range.start)));
        let len = text.len();
        self.format_edit("Link", |edit| {
            // After the first letter of the old text, whose format it takes.
            let at = |edit: &desk_model::Edit, offset| at_spot(edit.document(), spot(offset));
            let after = range.start + first.len_utf8();
            let look = edit.document().run_at(at(edit, range.start)?)?.0;
            edit.insert_text(at(edit, after)?, &text)?;
            edit.delete(at(edit, after + len)?, at(edit, range.end + len)?)?;
            edit.delete(at(edit, range.start)?, at(edit, after)?)?;
            // Of a link of one letter, the text is typed past its end, with
            // no link and without the look of one.
            let (from, to) = (at(edit, range.start)?, at(edit, range.start + len)?);
            edit.set_link(from, to, Some(link))?;
            edit.set_character_style(from, to, look)
        });
        self.select(Selection {
            anchor: spot(range.start),
            focus: spot(range.start + len),
        });
    }

    /// Where the selection is in the area of the document, for a popover
    /// beside it: the first cell, the first object, or the first line of
    /// the text.
    pub fn selection_in_area(&self) -> Option<gtk::gdk::Rectangle> {
        let at = if self.selected_cells().is_some() {
            self.first_cell_rect()
        } else {
            let state = self.state.borrow();
            match state.objects.first() {
                Some(id) if state.story.is_none() => {
                    super::comments::object_rect(&state.layout, *id)
                }
                _ => {
                    let rects = text_nav::selection_rects(&state.layout, &state.selection);
                    rects.first().copied().or_else(|| {
                        let caret = text_nav::caret(&state.layout, state.selection.focus)?;
                        Some(SpanRect {
                            page: caret.page,
                            x0: caret.x,
                            y0: caret.top,
                            x1: caret.x + 1.0,
                            y1: caret.bottom,
                        })
                    })
                }
            }
        }?;
        let (x, y, w, h) = self
            .view
            .to_area_rect(at.page, (at.x0, at.y0), (at.x1, at.y1))?;
        Some(gtk::gdk::Rectangle::new(
            x as i32, y as i32, w as i32, h as i32,
        ))
    }

    /// The place that a text names, a bookmark or an address, or else that
    /// of a new link.
    pub(super) fn link_for(&self, text: &str) -> String {
        let text = text.trim();
        let bookmarked = bookmarks(&self.state.borrow().editor.snapshot())
            .iter()
            .any(|(name, _, _)| &**name == text);
        if bookmarked {
            format!("#{text}")
        } else if text.contains(char::is_whitespace) || !text.contains('.') {
            self.new_link().to_owned()
        } else {
            link_target(text)
        }
    }

    /// Links the selection to the place its text names, or puts a new
    /// link at the cursor, selected, to name its place in the Inspector
    /// (EST-25).
    pub fn insert_link(&self) {
        if self.selected_cells().is_some() {
            self.insert_cell_links();
            return;
        }
        // Selected objects get a link that the popover of the link then
        // changes (W102).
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
                let link = self.new_link();
                self.format_edit("Insert Link", move |edit| {
                    edit.set_object_links(&ids, Some(link.into()))
                });
            }
            return;
        }
        let selection = self.selection();
        let (start, end) = selection.ordered();
        if start != end {
            let link = self.link_for(&self.selected_text());
            self.format_edit("Insert Link", move |edit| {
                let document = edit.document();
                let from = at_spot(document, start)?;
                let to = at_spot(document, end)?;
                link_text(edit, from, to, link.into())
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
                link_text(edit, at, after, text.into())?;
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
        let name = if link.is_some() {
            "Link"
        } else {
            "Remove Link"
        };
        if self.selected_cells().is_some() {
            self.set_cell_links(name, link.as_ref());
            return;
        }
        // The selected objects link where a click on them goes (W102).
        if self.has_selected_objects() {
            let ids = self.selected_objects();
            self.format_edit(name, move |edit| edit.set_object_links(&ids, link));
            return;
        }
        let Some((from, to)) = self.link_range() else {
            return;
        };
        self.format_edit(name, move |edit| {
            let document = edit.document();
            let from = at_spot(document, from)?;
            let to = at_spot(document, to)?;
            match link {
                Some(link) => link_text(edit, from, to, link),
                None => edit.set_link(from, to, None),
            }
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
        // The selected cells or objects, or the text.
        let cells = self.selected_cells().zip(self.table_selection());
        let cells = cells.map(|(cells, (_, area))| (cells.id, area));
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
            if let Some(cells) = cells {
                return super::cell_links::link_cells(edit, cells, &link);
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
            link_text(edit, from, to, link)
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
    pub(super) fn follow_link(&self, spot: Spot) -> bool {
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
    pub(super) fn click_toc_entry(&self, spot: Spot) -> bool {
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
    pub(super) fn toc_refuses(&self, start: Spot, end: Spot) -> bool {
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
        // A link to a slide by its place goes to it from the slide in sight
        // (S202). The end of the slideshow and the slide seen last are of a
        // slideshow, and none of them is of another document (IOP-32).
        if let crate::links::Target::Slide(slide) = crate::links::Target::parse(link) {
            use crate::links::Slide;
            let shown = self.view.current_page().unwrap_or(0);
            let count = self.page_count() as usize;
            let to = match slide {
                Slide::Number(number) => (number as usize).checked_sub(1),
                Slide::Next => Some(shown + 1),
                Slide::Previous => shown.checked_sub(1),
                Slide::First => Some(0),
                Slide::Last => count.checked_sub(1),
                Slide::LastViewed | Slide::Exit => None,
            };
            match to.filter(|&to| to < count && self.is_presentation()) {
                Some(to) => self.go_to_page(to),
                None => self.view.area().error_bell(),
            }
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
}

#[cfg(test)]
mod tests {
    use desk_model::Editor;

    use super::*;

    #[test]
    fn ns_0663_typed_phone_numbers_become_links() {
        let phone = |text: &str| {
            let found = typed_phone(text)?;
            Some((text[found.0].to_owned(), found.1))
        };
        let is = |text: &str, number: &str, link: &str| {
            let found = Some((number.to_owned(), format!("tel:{link}")));
            assert_eq!(phone(text), found, "{text}");
        };
        is("Call (11) 3456-7890", "(11) 3456-7890", "(11)3456-7890");
        is("+55 11 98765-4321.", "+55 11 98765-4321", "+551198765-4321");
        is("555-0100", "555-0100", "555-0100");
        is("(408) 996-1010)", "(408) 996-1010", "(408)996-1010");
        is("408.996.1010", "408.996.1010", "408.996.1010");
        is("em 2026 01 23 45 67 89", "01 23 45 67 89", "0123456789");
        for text in [
            "",
            "555-0100 ",
            "25/12/2026",
            "25-12-2026",
            "2026-12-25",
            "1990-2025",
            "10 000 000",
            "1234.5678",
            "5550100",
            "ISBN 978-0-306-40615-7",
            "4111 1111 1111 1111",
            "$555-0100",
            "555-0100a",
        ] {
            assert_eq!(phone(text), None, "{text}");
        }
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
        let preferences = crate::preferences::Preferences::default();
        let mut editor = Editor::new(Document::new_word_processing());
        let start = editor.document().start();
        editor
            .edit("Typing", |edit| {
                let end = edit.insert_text(start, "Go to www.gnome.org")?;
                detect_link(edit, end, &preferences)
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
                detect_link(edit, at, &preferences)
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
        // A page, a sheet or a slide of the document (W102, T154, S202).
        assert_eq!(link_target("desk:page/2"), "desk:page/2");
        assert_eq!(link_target(""), "");
    }

    /// T154, S202 (B-169 AC-11).
    #[test]
    fn t154_s202_a_link_says_the_name_of_the_place_it_goes_to() {
        let sheets = Document::new_spreadsheet("Costs", "Table");
        let slides = Document::new_presentation();
        for (document, link, words) in [
            (&sheets, "desk:page/1", "Goes to Costs 1"),
            (&slides, "desk:page/3", "Goes to Slide 3"),
            (&slides, "desk:slide/last", "Goes to the last slide"),
            (&slides, "https://a.org/b", "https://a.org/b"),
        ] {
            assert_eq!(link_words(document, link), words);
        }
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
