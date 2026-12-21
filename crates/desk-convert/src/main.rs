// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Command-line converter for Desk documents.
//!
//! It converts files with the same libraries as the apps, but without GTK
//! and without a display, for batch conversion of iWork documents and for
//! the automated tests.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use desk_filters::files::{self, Format, OpenError};

const USAGE: &str = "\
Usage: desk-convert <INPUT> <OUTPUT>

Converts INPUT to the format that the file name extension of OUTPUT names.
Reads OpenDocument texts, spreadsheets and presentations (.odt, .ods,
.odp and their templates), Pages '09 documents (.pages, a package folder
or a flat file) and Word documents (.docx). Writes OpenDocument files of
the same kind, or PDF (.pdf) of a text.

Options:
  -h, --help     Print this help
  -V, --version  Print the version";

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Help,
    Version,
    Convert { input: PathBuf, output: PathBuf },
}

fn parse_args(args: impl IntoIterator<Item = OsString>) -> Result<Command, String> {
    let mut paths = Vec::new();
    let mut options_done = false;
    for arg in args {
        if !options_done {
            match arg.to_str() {
                Some("--") => {
                    options_done = true;
                    continue;
                }
                Some("-h" | "--help") => return Ok(Command::Help),
                Some("-V" | "--version") => return Ok(Command::Version),
                Some(option) if option.starts_with('-') && option != "-" => {
                    return Err(format!("unknown option {option}"));
                }
                _ => {}
            }
        }
        paths.push(PathBuf::from(arg));
    }
    match <[PathBuf; 2]>::try_from(paths) {
        Ok([input, output]) => Ok(Command::Convert { input, output }),
        Err(_) => Err("expected an input file and an output file".to_owned()),
    }
}

/// Whether `path` names a PDF file.
fn is_pdf(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

fn convert(input: &Path, output: &Path) -> Result<(), String> {
    let read = |e: &dyn std::fmt::Display| format!("cannot read {}: {e}", input.display());
    let format = Format::of(input)
        .ok_or_else(|| read(&"the files read are OpenDocument, Pages and Word files"))?;
    let opened = files::read(input, format, None, ("Sheet", "Table")).map_err(|e| match e {
        OpenError::Failed(message) => read(&message),
        OpenError::Password { .. } => read(&"it takes a password"),
    })?;
    for entry in opened.log.entries() {
        eprintln!("desk-convert: warning: {entry}");
    }
    let document = opened.document;
    let written = |e: &dyn std::fmt::Display| format!("cannot write {}: {e}", output.display());
    if is_pdf(output) {
        if document.is_spreadsheet() || document.is_presentation() {
            return Err(written(&"only text documents are written as PDF so far"));
        }
        let mut system = desk_text::TextSystem::new();
        let layout = desk_layout::paginate_view(&document, &mut system);
        for choice in system.substitutions() {
            eprintln!("desk-convert: warning: {}", substitution(&choice));
        }
        let pages = desk_render::DisplayList::pages(&layout);
        return desk_render::Painter::new()
            .and_then(|mut painter| painter.write_pdf(&pages, document.metadata(), output))
            .map_err(|e| written(&e));
    }
    let format = Format::of(output)
        .ok_or_else(|| written(&"the files written are OpenDocument and PDF files"))?;
    let bytes = files::write(&document, format, None, None).map_err(|e| written(&e))?;
    std::fs::write(output, bytes).map_err(|e| written(&e))
}

/// A font substitution, in one sentence (DOC-05).
fn substitution(choice: &desk_text::FontChoice) -> String {
    let how = match choice.kind {
        desk_text::FontMatch::Metric => ", which has the same metrics",
        desk_text::FontMatch::Style => ", which looks alike; lines may break elsewhere",
        desk_text::FontMatch::Fallback | desk_text::FontMatch::Installed => {
            "; lines may break elsewhere"
        }
    };
    format!(
        "the font {} is not installed, so {} is used{how}",
        choice.requested, choice.used
    )
}

fn main() -> ExitCode {
    match parse_args(std::env::args_os().skip(1)) {
        Ok(Command::Help) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Ok(Command::Version) => {
            println!("desk-convert {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Command::Convert { input, output }) => match convert(&input, &output) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("desk-convert: {message}");
                ExitCode::FAILURE
            }
        },
        Err(message) => {
            eprintln!("desk-convert: {message}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, String> {
        parse_args(args.iter().map(OsString::from))
    }

    #[test]
    fn parses_input_and_output() {
        assert_eq!(
            parse(&["report.pages", "report.odt"]),
            Ok(Command::Convert {
                input: "report.pages".into(),
                output: "report.odt".into(),
            })
        );
    }

    #[test]
    fn parses_help_and_version() {
        assert_eq!(parse(&["--help"]), Ok(Command::Help));
        assert_eq!(parse(&["a.key", "-V"]), Ok(Command::Version));
    }

    #[test]
    fn takes_paths_that_start_with_a_dash_after_double_dash() {
        assert_eq!(
            parse(&["--", "-draft.numbers", "out.ods"]),
            Ok(Command::Convert {
                input: "-draft.numbers".into(),
                output: "out.ods".into(),
            })
        );
    }

    #[test]
    fn doc_05_substitutions_are_described() {
        let choice = desk_text::FontChoice {
            requested: "Helvetica".into(),
            used: "Liberation Sans".into(),
            kind: desk_text::FontMatch::Metric,
        };
        assert_eq!(
            substitution(&choice),
            "the font Helvetica is not installed, so Liberation Sans is used, which has the same metrics"
        );
    }

    #[test]
    fn formats_come_from_the_extension() {
        assert_eq!(Format::of(Path::new("a.ODT")), Some(Format::Odt));
        assert!(is_pdf(Path::new("dir.pdf/a.pdf")));
        assert_eq!(Format::of(Path::new("a.pages")), Some(Format::Pages));
        assert_eq!(Format::of(Path::new("a.numbers")), None);
        assert!(!is_pdf(Path::new("pdf")));
    }

    #[test]
    fn b198_a_template_is_written_as_a_template() {
        let dir = std::env::temp_dir().join(format!("desk-b198-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("letter.odt");
        let document = desk_model::Document::new_word_processing();
        std::fs::write(&input, desk_filters::write_odt(&document).unwrap()).unwrap();
        let output = dir.join("letter.OTT");
        convert(&input, &output).unwrap();
        assert!(desk_filters::is_template(&std::fs::read(&output).unwrap()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_unknown_options_and_wrong_path_counts() {
        assert!(parse(&["--pdf", "a.pages", "a.pdf"]).is_err());
        assert!(parse(&["a.pages"]).is_err());
        assert!(parse(&["a.pages", "b.odt", "c.odt"]).is_err());
    }
}
