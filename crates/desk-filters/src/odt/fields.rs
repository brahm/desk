// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The fields of a text, from ODF to the model and back (EST-27).

use desk_model::{Field, NumberFormat, TocScope};
use desk_odf as odf;

use crate::numbers;

/// How a number of a page is written, from `style:num-format`.
pub(crate) fn number_format(format: Option<&str>) -> NumberFormat {
    numbers::from_odf(format.unwrap_or_default())
}

/// The `style:num-format` of a number of a page, unless it is in digits.
pub(crate) fn num_format(format: NumberFormat) -> Option<String> {
    (format != NumberFormat::Decimal).then(|| numbers::odf(format).to_owned())
}

/// The source of data that the merge fields of ODF name (W105): the
/// settings of the document say which it is.
pub(crate) const MERGE_DATABASE: &str = "Desk Mail Merge";

/// The source of a mail merge of the settings of ODF (W105).
pub(super) fn merge_source(text: &odf::TextSettings) -> Option<desk_model::MergeSource> {
    let source = text.merge_source.as_deref().unwrap_or_default();
    let table = text
        .merge_table
        .as_deref()
        .filter(|t| !t.is_empty())
        .map(Into::into);
    Some(match text.merge_kind.as_deref()? {
        "contacts" => desk_model::MergeSource::Contacts {
            group: (!source.is_empty()).then(|| source.into()),
        },
        "vcard" if !source.is_empty() => desk_model::MergeSource::VCard {
            file: source.into(),
        },
        "spreadsheet" if !source.is_empty() => desk_model::MergeSource::Spreadsheet {
            file: source.into(),
            table,
        },
        _ => return None,
    })
}

/// The settings of ODF for the source of a mail merge: its kind, the
/// file or group, and the table.
pub(super) fn odf_merge_source(
    source: Option<&desk_model::MergeSource>,
) -> (Option<String>, Option<String>, Option<String>) {
    use desk_model::MergeSource;
    match source {
        None => (None, None, None),
        Some(MergeSource::Contacts { group }) => (
            Some("contacts".to_owned()),
            group.as_deref().map(str::to_owned),
            None,
        ),
        Some(MergeSource::VCard { file }) => {
            (Some("vcard".to_owned()), Some(file.to_string()), None)
        }
        Some(MergeSource::Spreadsheet { file, table }) => (
            Some("spreadsheet".to_owned()),
            Some(file.to_string()),
            table.as_deref().map(str::to_owned),
        ),
    }
}

/// The field of the model for a field of ODF that shows a text.
pub(super) fn model_field(field: &odf::Field, shown: &str) -> Field {
    match field {
        odf::Field::PageNumber { num_format } => Field::PageNumber {
            format: number_format(num_format.as_deref()),
        },
        odf::Field::PageCount { num_format } => Field::PageCount {
            format: number_format(num_format.as_deref()),
        },
        odf::Field::Date { pattern, fixed } => Field::DateTime {
            pattern: pattern.as_deref().unwrap_or_default().into(),
            shown: shown.into(),
            update: !fixed,
        },
        odf::Field::FileName { display } => Field::FileName {
            shown: shown.into(),
            path: matches!(display.as_str(), "full" | "path"),
            extension: matches!(display.as_str(), "full" | "name-and-extension"),
        },
        // A field of another source keeps its names, for the program
        // that wrote it.
        odf::Field::Database {
            database,
            table,
            column,
            sender,
            single_line,
            filled,
            datum,
        } => Field::Merge {
            name: column.as_str().into(),
            sender: *sender,
            single_line: *single_line,
            shown: filled.then(|| datum.as_deref().unwrap_or(shown).into()),
            origin: (database != MERGE_DATABASE)
                .then(|| std::sync::Arc::new((database.clone(), table.clone()))),
        },
        // Notes, page references, objects and comments are read on their
        // own.
        odf::Field::Note(_)
        | odf::Field::PageOf { .. }
        | odf::Field::Object(_)
        | odf::Field::Annotation(_)
        | odf::Field::AnnotationEnd { .. }
        | odf::Field::ChangeStart { .. }
        | odf::Field::ChangeEnd { .. }
        | odf::Field::Change { .. } => Field::FileName {
            shown: shown.into(),
            path: false,
            extension: true,
        },
    }
}

/// The field of ODF for a field of the model, with the text it shows.
pub(super) fn odf_field(field: &Field) -> (odf::Field, String) {
    match field {
        Field::PageNumber { format } => (
            odf::Field::PageNumber {
                num_format: num_format(*format),
            },
            field.text(1, 1),
        ),
        Field::PageCount { format } => (
            odf::Field::PageCount {
                num_format: num_format(*format),
            },
            field.text(1, 1),
        ),
        Field::DateTime {
            pattern,
            shown,
            update,
        } => (
            odf::Field::Date {
                pattern: (!pattern.is_empty()).then(|| pattern.to_string()),
                fixed: !update,
            },
            shown.to_string(),
        ),
        Field::FileName {
            shown,
            path,
            extension,
        } => {
            // ODF has no folder without the extension: the name shows
            // as it is.
            let display = match (path, extension) {
                (true, _) => "full",
                (false, true) => "name-and-extension",
                (false, false) => "name",
            };
            (
                odf::Field::FileName {
                    display: display.to_owned(),
                },
                shown.to_string(),
            )
        }
        // Every merge field names the same source, which the settings
        // say (W105); its table tells the sender from the recipient.
        Field::Merge {
            name,
            sender,
            single_line,
            shown,
            origin,
        } => {
            let (database, table) = origin.as_deref().cloned().unwrap_or_else(|| {
                let table = if *sender { "Sender" } else { "Recipients" };
                (MERGE_DATABASE.to_owned(), table.to_owned())
            });
            // Without data, the name in angle brackets, as LibreOffice
            // shows a field of a column; a datum that shows otherwise is
            // kept whole.
            let text = match shown {
                None => format!("<{name}>"),
                Some(_) => field.text(1, 1),
            };
            let datum = shown.as_deref().filter(|d| **d != text).map(str::to_owned);
            (
                odf::Field::Database {
                    database,
                    table,
                    column: name.to_string(),
                    sender: *sender,
                    single_line: *single_line,
                    filled: shown.is_some(),
                    datum,
                },
                text,
            )
        }
        // The body exports notes, page references and objects on their
        // own.
        Field::NoteMark { .. } | Field::PageOf { .. } | Field::ObjectMark { .. } => (
            odf::Field::FileName {
                display: "name".to_owned(),
            },
            String::new(),
        ),
    }
}

/// Which paragraphs a table of contents lists, from its `desk:toc-scope`
/// (W100). A table without one lists the whole document, as other apps
/// list it, unless Desk wrote it before tables had a range: those listed
/// up to the next table.
pub(super) fn toc_scope(source: &odf::TextDocument, scope: Option<&str>) -> TocScope {
    match scope {
        Some("section") => TocScope::Section,
        Some("next") => TocScope::NextTable,
        Some(_) => TocScope::Document,
        None if source
            .meta
            .generator
            .as_deref()
            .is_some_and(|g| g.starts_with("Desk/")) =>
        {
            TocScope::NextTable
        }
        None => TocScope::Document,
    }
}
