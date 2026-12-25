// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The memory that a document takes, measured in a process of its own.

use desk_model::{CharAttrs, Document, Editor, ParaAttrs, Paragraph, Run};

/// The most memory that this process had, in kilobytes, as Linux says it.
fn peak() -> Option<usize> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|l| l.strip_prefix("VmHWM:"))?;
    line.trim().trim_end_matches(" kB").parse().ok()
}

/// A paragraph of one run took 26 KB, and a long text more than a
/// computer has.
#[test]
fn a_long_text_takes_little_memory() {
    const PARAGRAPHS: usize = 50_000;
    let mut editor = Editor::new(Document::new_word_processing());
    let style = editor.document().styles().default_paragraph();
    let Some(before) = peak() else { return };
    let paragraphs: Vec<Paragraph> = editor
        .edit("Text", |edit| {
            (0..PARAGRAPHS)
                .map(|_| {
                    let run = Run::with_attrs("A few words", None, CharAttrs::default());
                    Paragraph::from_runs(edit.new_id(), style, ParaAttrs::default(), [run])
                })
                .collect()
        })
        .unwrap();
    let each = (peak().unwrap() - before) * 1024 / paragraphs.len();
    assert!(each < 4096, "{each} bytes for a paragraph");
}
