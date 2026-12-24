// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The links to a sheet and to a slide in ODS and ODP (T154, S202). In the
//! model a link keeps the number of its sheet or slide, as `desk:page/3`;
//! in the file it has the name, as `#Costs` and `#page3`, as other programs
//! write it, and the link of an object of a slide is the action of a click
//! on it, `presentation:event-listener`.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Arc;

use desk_model::{Document, linked_page, page_link};

/// What the links that go to a slide by its place start with, and the
/// `presentation:action` of each.
const PREFIX: &str = "desk:slide/";
const ACTIONS: [(&str, &str); 6] = [
    ("next", "next-page"),
    ("previous", "previous-page"),
    ("first", "first-page"),
    ("last", "last-page"),
    ("last-viewed", "last-visited-page"),
    ("exit", "stop"),
];

/// The names of the sheets or of the slides of a document, in order; none
/// for a text document.
fn names(document: &Document) -> Vec<String> {
    if let Some(sheets) = document.sheets() {
        return sheets.iter().map(|sheet| sheet.name.clone()).collect();
    }
    let slides = document.slides().map_or(0, |slides| slides.len());
    (1..=slides).map(desk_odf::slide_name).collect()
}

/// The document with the links to its sheets or slides by their names.
pub(super) fn named(document: &Document) -> Cow<'_, Document> {
    let names = names(document);
    if names.is_empty() {
        return Cow::Borrowed(document);
    }
    let to = |link: &str| Some(address(names.get(linked_page(link)? as usize)?));
    match mapped(document, &to) {
        Ok(Some(named)) => Cow::Owned(named),
        Ok(None) | Err(_) => Cow::Borrowed(document),
    }
}

/// A copy of the document with the addresses that `to` gives its links;
/// `None` when it gives none, so that such a document stays as it is.
fn mapped(
    document: &Document,
    to: &dyn Fn(&str) -> Option<Arc<str>>,
) -> Result<Option<Document>, desk_model::ModelError> {
    let found = Cell::new(false);
    let mut mapped = document.clone();
    mapped.transact("Links", |edit| {
        edit.map_links(&|link| {
            let link = to(link)?;
            found.set(true);
            Some(Some(link))
        })
    })?;
    Ok(found.get().then_some(mapped))
}

/// The address of a sheet or a slide, by its name: the characters that an
/// address does not take are escaped.
fn address(name: &str) -> Arc<str> {
    let mut out = String::from("#");
    for c in name.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '%' => out.push_str("%25"),
            '#' => out.push_str("%23"),
            c => out.push(c),
        }
    }
    out.into()
}

/// Gives the links to a sheet or a slide its number, by the names that
/// the file has, or those that a program gives to the ones without one.
pub(super) fn numbered(
    document: &mut Document,
    names: &[Option<&str>],
) -> Result<(), desk_model::ModelError> {
    if names.is_empty() {
        return Ok(());
    }
    let presentation = document.is_presentation();
    // The first of each name, found at once: a file may have many of both.
    let mut places = HashMap::new();
    for (index, name) in names.iter().enumerate() {
        if let Some(name) = name {
            places.entry(*name).or_insert(index);
        }
    }
    let index = |target: &str| {
        places.get(target).copied().or_else(|| {
            let number = target
                .strip_prefix("page")
                .or_else(|| target.strip_prefix("Slide "))?;
            let index = number.parse::<usize>().ok()?.checked_sub(1)?;
            (presentation && index < names.len()).then_some(index)
        })
    };
    let to = |link: &str| {
        let target = unescaped(link.strip_prefix('#')?);
        let index = index(&target).or_else(|| index(sheet_of(&target)?.as_str()))?;
        Some(Arc::from(page_link(index as u32)))
    };
    if let Some(mapped) = mapped(document, &to)? {
        *document = mapped;
    }
    Ok(())
}

/// The sheet of an address of a cell, `$Costs.B2` or `'Costs of May'.B2`:
/// Desk goes to the sheet.
fn sheet_of(target: &str) -> Option<String> {
    let (sheet, cell) = target.rsplit_once('.')?;
    let is_cell = |c: char| c.is_ascii_alphanumeric() || c == '$' || c == ':';
    if cell.is_empty() || !cell.chars().all(is_cell) {
        return None;
    }
    let sheet = sheet.strip_prefix('$').unwrap_or(sheet);
    let quoted = sheet.strip_prefix('\'').and_then(|s| s.strip_suffix('\''));
    Some(quoted.map_or_else(|| sheet.to_owned(), |s| s.replace("''", "'")))
}

/// Text with the bytes that an address escapes put back; as it is when
/// they are not text.
fn unescaped(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, tail @ ..] = rest {
        let escape = tail
            .get(..2)
            .filter(|_| *first == b'%')
            .and_then(|two| std::str::from_utf8(two).ok())
            .and_then(|two| u8::from_str_radix(two, 16).ok());
        bytes.push(escape.unwrap_or(*first));
        rest = if escape.is_some() { &tail[2..] } else { tail };
    }
    String::from_utf8(bytes).unwrap_or_else(|_| text.to_owned())
}

/// What a click on an object of a presentation does, for a link to one of
/// its slides: the action, and the address of the slide that it shows.
pub(super) fn action(link: &str) -> Option<(&'static str, Option<&str>)> {
    if let Some(place) = link.strip_prefix(PREFIX) {
        let found = ACTIONS.iter().find(|(word, _)| *word == place);
        return found.map(|(_, action)| (*action, None));
    }
    link.starts_with('#').then_some(("show", Some(link)))
}

/// The link of an action of a click, with the address it has: a slide, or
/// the end of the slideshow. The others, which play a sound or run a
/// program, are not read.
pub(super) fn of_action(action: &str, address: Option<&str>) -> Option<Arc<str>> {
    if action == "show" {
        return address.filter(|a| a.starts_with('#')).map(Arc::from);
    }
    let (word, _) = ACTIONS.iter().find(|(_, a)| *a == action)?;
    Some(format!("{PREFIX}{word}").into())
}
