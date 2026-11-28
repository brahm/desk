// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What prints and exports as PDF (W034, W173): the pages of the
//! document as they are laid out, with the marks of its tracked changes
//! as the view of markup shows them, and its comments with where their
//! text is, for the column beside the pages (B-077, EXP-04).

use desk_model::ChangeKind;
use desk_render::{MarkKind, Printed, PrintedBar, PrintedComment, PrintedMark};

use super::TextEditor;

impl TextEditor {
    /// The document laid out on its pages, as they print.
    pub fn printed_layout(&self) -> desk_layout::DocumentLayout {
        Self::main_layout(&self.state.borrow()).clone()
    }

    /// The marks of the tracked changes and the comments of the pages,
    /// for the author of this computer named `local`, each comment with
    /// its heading and those of its replies as `heading` writes them from
    /// an author and a date.
    pub fn printed(&self, local: &str, heading: impl Fn(&str, Option<&str>) -> String) -> Printed {
        let (marks, bars) = self.change_view(local);
        let marks = marks
            .into_iter()
            .map(|(rect, kind, color)| PrintedMark {
                page: rect.page,
                rect: (
                    rect.x0 as f32,
                    rect.y0 as f32,
                    rect.x1 as f32,
                    rect.y1 as f32,
                ),
                kind: match kind {
                    ChangeKind::Insertion => MarkKind::Added,
                    ChangeKind::Deletion => MarkKind::Deleted,
                    ChangeKind::Format => MarkKind::Formatted,
                    ChangeKind::Placement => MarkKind::Moved,
                    ChangeKind::Cell => MarkKind::Cell,
                },
                color: color.map_or(SEVERAL_AUTHORS, desk_model::AuthorColor::ink),
            })
            .collect();
        let bars = bars
            .into_iter()
            .map(|bar| PrintedBar {
                page: bar.page,
                x: bar.x as f32,
                y: (bar.y0 as f32, bar.y1 as f32),
                light: bar.format_only,
            })
            .collect();
        let color = self.comment_colors(local);
        let placed = self.printed_comment_marks();
        let document = self.document();
        let comments = self
            .comments_in_order()
            .into_iter()
            .filter_map(|(id, _)| {
                let comment = document.comments().get(id)?;
                let rects: Vec<_> = placed
                    .iter()
                    .filter(|(of, _)| *of == id)
                    .map(|(_, r)| (r.page, (r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32)))
                    .collect();
                let page = rects.first()?.0;
                let author = color(id);
                Some(PrintedComment {
                    page,
                    rects,
                    color: author.ink(),
                    highlight: author.highlight(),
                    heading: heading(&comment.author, comment.date.as_deref()),
                    text: comment.text.to_string(),
                    replies: comment
                        .replies
                        .iter()
                        .map(|r| (heading(&r.author, r.date.as_deref()), r.text.to_string()))
                        .collect(),
                })
            })
            .collect();
        Printed {
            marks,
            bars,
            comments,
        }
    }
}

/// The gray of the mark of a cell that several authors changed, as the
/// pages show it (REV-05).
const SEVERAL_AUTHORS: desk_model::Rgba = desk_model::Rgba::rgb(119, 118, 123);

#[cfg(test)]
mod tests {
    use desk_model::Document;

    use super::*;
    use crate::text_nav::Spot;

    #[test]
    fn exp_04_comments_and_changes_print_where_they_show() {
        crate::with_gtk(|| {
            let mut document = Document::new_word_processing();
            document
                .transact("Typing", |edit| {
                    let start = edit.document().start();
                    edit.insert_text(start, "Hello world").map(|_| ())
                })
                .unwrap();
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            editor
                .add_comment((Spot::new(0, 0), Spot::new(0, 5)), "Ana", "Check this")
                .unwrap();
            let printed = editor.printed("Ana", |author, date| {
                format!("{author}, {}", date.is_some())
            });
            assert_eq!(printed.comments.len(), 1);
            let comment = &printed.comments[0];
            assert_eq!(comment.page, 0);
            assert_eq!(comment.text, "Check this");
            assert_eq!(comment.heading, "Ana, true");
            // Over "Hello", on the first line of the page.
            let (page, (x0, _, x1, _)) = comment.rects[0];
            assert_eq!(page, 0);
            assert!(x1 > x0);
            assert!(printed.marks.is_empty() && printed.bars.is_empty());
        });
    }

    #[test]
    fn exp_04_a_comment_on_an_object_prints_over_it() {
        use desk_model::{Frame, Object, ObjectKind, Shape};
        crate::with_gtk(|| {
            let mut document = Document::new_word_processing();
            let shape = document
                .transact("Shape", |edit| {
                    let start = edit.document().start();
                    edit.insert_text(start, "one")?;
                    let object = Object::new(
                        edit.new_id(),
                        ObjectKind::Shape(Shape::Rectangle),
                        Frame::from_pt(200.0, 300.0, 100.0, 50.0),
                    );
                    let id = object.id;
                    edit.add_object(object)?;
                    Ok(id)
                })
                .unwrap()
                .0;
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            editor
                .add_comment_on(
                    super::super::CommentTarget::Object(shape),
                    "Ana",
                    "On the shape",
                )
                .unwrap();
            let printed = editor.printed("Ana", |author, _| author.to_owned());
            assert_eq!(printed.comments.len(), 1);
            let (page, rect) = printed.comments[0].rects[0];
            assert_eq!((page, rect), (0, (200.0, 300.0, 300.0, 350.0)));
        });
    }
}
