// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Document Info: what a document says of itself, its title, author,
//! keywords and comments (DOC-19, SF-17 AC-3), and its file: its size,
//! where it is, and when it was made and last changed (DOC-21).

use std::path::Path;
use std::time::SystemTime;

use crate::i18n::tr;
use adw::prelude::*;
use desk_model::{Document, Metadata};
use gtk::glib;

/// The size of a file, or of all the files of a package folder, in bytes.
pub fn package_size(path: &Path) -> u64 {
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if !metadata.is_dir() {
        return metadata.len();
    }
    std::fs::read_dir(path).map_or(0, |entries| {
        entries
            .filter_map(Result::ok)
            .map(|entry| package_size(&entry.path()))
            .sum()
    })
}

/// A time as people read it, in their locale.
fn when(time: Option<SystemTime>) -> String {
    time.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .and_then(|d| glib::DateTime::from_unix_local(d.as_secs() as i64).ok())
        .and_then(|t| t.format("%c").ok())
        .map_or_else(|| tr("Unknown"), String::from)
}

/// The keywords of a line that separates them with commas, or `was` when
/// the line is the one that `was` gave: a keyword of another program may
/// have a comma of its own.
fn keywords(line: &str, was: &[String]) -> Vec<String> {
    if line == was.join(", ") {
        return was.to_vec();
    }
    line.split(',')
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// What the file at `path` says of itself, each with its name.
fn file_rows(path: &Path) -> [(String, String); 5] {
    let metadata = std::fs::metadata(path).ok();
    let size = package_size(path);
    let location = path
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    [
        (tr("Name"), crate::window::display_name(path)),
        (tr("Location"), location),
        (
            tr("Size"),
            format!("{} ({size} bytes)", glib::format_size(size)),
        ),
        (
            tr("Created"),
            when(metadata.as_ref().and_then(|m| m.created().ok())),
        ),
        (
            tr("Modified"),
            when(metadata.as_ref().and_then(|m| m.modified().ok())),
        ),
    ]
}

/// Shows the information of `document` over `parent`, and that of its file
/// at `path` when it has one. Closing the dialog gives `change` the
/// information as it was left, when it is another.
pub fn show(
    parent: &impl IsA<gtk::Widget>,
    document: &Document,
    path: Option<&Path>,
    change: impl Fn(Metadata) + 'static,
) {
    let was = document.metadata().clone();
    let group = adw::PreferencesGroup::new();
    let field = |title: String, text: &str| {
        let row = adw::EntryRow::builder()
            .title(title)
            .text(text)
            .editable(!document.is_locked())
            .build();
        group.add(&row);
        row
    };
    let title = field(tr("Title"), &was.title);
    let author = field(tr("Author"), &was.author);
    let words = field(
        tr("Keywords, Separated by Commas"),
        &was.keywords.join(", "),
    );
    let comments = field(tr("Comments"), &was.comments);
    let page = adw::PreferencesPage::new();
    page.add(&group);
    if let Some(path) = path {
        let group = adw::PreferencesGroup::builder().title(tr("File")).build();
        for (title, value) in file_rows(path) {
            group.add(
                &adw::ActionRow::builder()
                    .title(&title)
                    .subtitle(glib::markup_escape_text(&value))
                    .subtitle_selectable(true)
                    .css_classes(["property"])
                    .build(),
            );
        }
        page.add(&group);
    }

    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&page));

    let dialog = adw::Dialog::builder()
        .title(tr("Document Info"))
        .content_width(420)
        .child(&view)
        .build();
    dialog.connect_closed(move |_| {
        let now = Metadata {
            title: title.text().into(),
            author: author.text().into(),
            comments: comments.text().into(),
            keywords: keywords(&words.text(), &was.keywords),
        };
        if now != was {
            change(now);
        }
    });
    dialog.present(Some(parent));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_19_keywords_are_separated_by_commas() {
        assert_eq!(
            keywords(" sea, summer trip ,, ", &[]),
            ["sea", "summer trip"]
        );
        assert!(keywords("  ", &[]).is_empty());
        // The dialog closed without a change (review of the pull request).
        let was = ["Lisbon, Portugal".to_owned()];
        assert_eq!(keywords("Lisbon, Portugal", &was), was);
    }

    #[test]
    fn doc_21_a_package_weighs_all_its_files() {
        let dir = std::env::temp_dir().join(format!("desk-ui-size-{}", std::process::id()));
        let package = dir.join("Report.pages");
        std::fs::create_dir_all(package.join("QuickLook")).unwrap();
        std::fs::write(package.join("index.xml.gz"), [0; 100]).unwrap();
        std::fs::write(package.join("QuickLook/Thumbnail.jpg"), [0; 20]).unwrap();
        std::fs::write(dir.join("Letter.odt"), [0; 7]).unwrap();
        assert_eq!(package_size(&package), 120);
        assert_eq!(package_size(&dir.join("Letter.odt")), 7);
        assert_eq!(package_size(&dir.join("missing")), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
