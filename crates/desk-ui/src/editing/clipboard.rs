// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The clipboard: copy, cut and paste of text and of what other programs
//! offer (TXT-05, IOP-17, IOP-25).

use std::cell::RefCell;

use gtk::prelude::*;
use gtk::{gdk, glib};

use desk_model::Story;
use desk_model::table::Paste;

use crate::text_nav::Spot;

use super::{TextEditor, at_spot, copies};

thread_local! {
    /// The text last copied in Desk, with its styles, while the clipboard
    /// still holds that text.
    static COPIED: RefCell<Option<(String, desk_model::Fragment)>> = const { RefCell::new(None) };
}

/// Forgets the text copied, as objects were copied after it.
pub(super) fn forget_copied_text() {
    COPIED.with(|c| *c.borrow_mut() = None);
}

/// The most bytes read from the clipboard: what another app offers may
/// be of any size, and was read whole into memory (review RV, batch 5).
const MAX_CLIPBOARD_BYTES: usize = 256 << 20;

/// Whether formatted text of another program, in HTML or RTF, holds a table.
fn holds_table(text: &[u8]) -> bool {
    let holds = |mark: &[u8]| {
        text.windows(mark.len())
            .any(|part| part.eq_ignore_ascii_case(mark))
    };
    holds(b"<table") || holds(b"\\trowd")
}

/// Of the types a clipboard offers, the one of plain text to read, with
/// its character set when it gives one: UTF-8 first, in any case of
/// letters, then another set, then text with no set.
pub(super) fn text_type<'a>(
    types: impl Iterator<Item = &'a str>,
) -> Option<(String, Option<String>)> {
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

/// The most pixels of a picture pasted from another program: those of the
/// largest the pages draw.
const MAX_PASTED_PIXELS: i64 = 8192 * 8192;

const PDF: &str = "application/pdf";

/// The picture of the clipboard: read with a bound, refused by the size its
/// header gives, and decoded once to check it away from the thread of the
/// window.
async fn checked_picture(
    clipboard: &gdk::Clipboard,
    media_type: &str,
) -> Result<desk_model::Picture, String> {
    let bytes = clipboard_bytes(clipboard, media_type).await?;
    let picture = picture_of_image(&bytes, MAX_PASTED_PIXELS)?;
    let checked = picture.clone();
    let decoded =
        gtk::gio::spawn_blocking(move || desk_render::picture_surface(&checked).is_some());
    match decoded.await {
        Ok(true) => Ok(picture),
        _ => Err("cannot decode the picture".to_string()),
    }
}

/// The picture of the bytes of a PNG, a JPEG or a PDF, kept as they are, unless
/// its header gives it more than `most` pixels.
fn picture_of_image(bytes: &[u8], most: i64) -> Result<desk_model::Picture, String> {
    let picture = match bytes.starts_with(b"%PDF-") {
        true => crate::bullet_pictures::read_picture(bytes.into()),
        false => desk_model::Picture::from_bytes(bytes.to_vec()),
    };
    let picture = picture.ok_or("not a picture")?;
    if i64::from(picture.width()) * i64::from(picture.height()) > most {
        return Err("the picture is too large".to_string());
    }
    Ok(picture)
}

impl TextEditor {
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
        if self.copy_cells() {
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
            // The comment goes with the content (NCEL-10).
            let areas = self.areas_to_change();
            self.change_table("Cut", |table, _| {
                for area in areas {
                    table.clear(area, false);
                    for (row, col) in area.cells() {
                        if table.cell(row, col).comment.is_some() {
                            table.cell_mut(row, col).comment = None;
                        }
                    }
                }
            });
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
        self.paste_as(Paste::Whole);
    }

    /// Inserts the text of the clipboard over the selection with the
    /// format at the cursor: Paste and Match Style (TXT-04). A table comes with
    /// the style of new tables (NEST-04).
    pub fn paste_matching_style(&self) {
        if self.refuse_if_locked() {
            return;
        }
        self.paste_as(Paste::MatchStyle);
    }

    /// Pastes the cells copied with the results of their formulas in place of
    /// these: Paste Formula Results (NFOR-13).
    pub fn paste_formula_results(&self) {
        if self.refuse_if_locked() {
            return;
        }
        self.paste_as(Paste::Results);
    }

    fn paste_as(&self, how: Paste) {
        let keep = how != Paste::MatchStyle;
        // Into selected cells, from the focused one (IOP-19), where objects
        // go too (W106, T082). Those do so also from the text of a cell.
        let cells = self.selected_cells().is_some();
        let typing = self.types_in_cell();
        if cells && self.selection_locked() {
            return;
        }
        if self.paste_copied_cells(how) || !cells && self.paste_cells_as_table(how) {
            return;
        }
        if match cells || typing {
            true => self.paste_objects_in_cell(),
            false => self.paste_objects(keep),
        } {
            return;
        }
        if keep && self.paste_text_of_other_apps() {
            return;
        }
        if self.paste_picture_alone() {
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
                None => this.paste_plain_text(&text),
            }
        });
    }

    /// Pastes text with no look: in the cells from the focused one, by tabs
    /// and lines (IOP-19), or in the text at the cursor.
    fn paste_plain_text(&self, text: &str) {
        if !self.paste_in_cells(text) {
            self.replace_selection("Paste", text);
        }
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
        let cells = self.selected_cells().is_some();
        let weak = self.downgrade();
        gtk::glib::spawn_future_local(async move {
            let fragment = match clipboard_bytes(&clipboard, media_type).await {
                // The rows and the columns of a table go in as many cells.
                Ok(bytes) if cells && holds_table(&bytes) => Err(String::new()),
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
                        this.paste_plain_text(&text);
                    }
                }
            }
        });
        true
    }

    /// Pastes the picture that another program put on the clipboard with
    /// no text, or the PDF of a chart (B-304): in the line of the text at the
    /// cursor (TXT-04), in the selected cells (T082), or on the page.
    fn paste_picture_alone(&self) -> bool {
        let clipboard = self.view.area().clipboard();
        let formats = clipboard.formats();
        // A picture copied in Desk is an object, but for Copy as PDF.
        if clipboard.is_local() && !formats.contain_mime_type(PDF)
            || text_type(formats.mime_types().iter().map(|t| t.as_str())).is_some()
        {
            return false;
        }
        // PDF, PNG or JPEG, which a document keeps as they are read: of other
        // kinds, some decoders make all the pixels before the size can be
        // checked (second review of RV batch 5).
        let mut media_types = vec![PDF, "image/png", "image/jpeg"];
        media_types.retain(|t| formats.contain_mime_type(t));
        if media_types.is_empty() {
            return false;
        }
        let weak = self.downgrade();
        gtk::glib::spawn_future_local(async move {
            for media_type in media_types {
                let picture = checked_picture(&clipboard, media_type).await;
                let Some(this) = weak.upgrade() else { return };
                match picture {
                    Ok(picture) => {
                        this.put_pasted_picture(picture);
                        return;
                    }
                    Err(error) => {
                        gtk::glib::g_warning!("desk", "cannot paste the picture: {error}");
                    }
                }
            }
            if let Some(this) = weak.upgrade() {
                this.view.area().error_bell();
            }
        });
        true
    }

    fn put_pasted_picture(&self, picture: desk_model::Picture) {
        if self.selected_cells().is_some() || self.types_in_cell() {
            self.paste_picture_in_cells(picture);
        } else if self.is_page_layout() && self.story().is_none() {
            // A sheet, a slide and a page layout document have no text of
            // their own.
            self.insert_picture_at(picture, None);
        } else {
            self.insert_picture_in_line(picture);
        }
    }

    /// Replaces the selection with text copied with its styles.
    pub(super) fn paste_fragment(&self, fragment: &desk_model::Fragment) {
        // Over a cell, it goes whole in its text, which stays in edit
        // (B-317-text-of-cells AC-21).
        if self.selected_cells().is_some() && !self.edit_emptied_cell() {
            return;
        }
        let marks = !matches!(
            self.story(),
            Some(Story::Caption { .. } | Story::Cell { .. })
        );
        let letters = (!marks).then(|| fragment.without_marks());
        let fragment = letters.as_ref().unwrap_or(fragment);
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
