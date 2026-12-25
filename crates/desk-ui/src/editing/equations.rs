// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Equations in the window (W104, PXV-22): one inserted in the line of
//! the text, at the size of its text, or on the page of a page layout
//! document, and the selected one edited again.

use std::collections::HashMap;
use std::sync::Arc;

use desk_model::{
    Document, Edit, Equation, Frame, Length, ModelError, NodeId, Object, ObjectKind, Paragraph,
    Position, Rgba, Story,
};

use gtk::prelude::*;

use super::TextEditor;

/// The size of the text of a new equation on a sheet and on a slide, in
/// points, as read in Numbers and Keynote 16.0.
const NEW_ON_SHEET: f64 = 11.0;
const NEW_ON_SLIDE: f64 = 48.0;

/// A new equation. Out of a line, the text goes around its rectangle, with
/// no space.
fn new_object(id: NodeId, equation: Equation, frame: Frame) -> Object {
    let mut object = Object::new(id, ObjectKind::Equation(Arc::new(equation)), frame);
    object.wrap_margin = Length::ZERO;
    desk_render::trace_contour(&mut object);
    object
}

/// An equation in a color, unless it has one, or the color is black or
/// not opaque, which MathML does not say.
fn colored(equation: Equation, color: Rgba) -> Equation {
    if (color.r, color.g, color.b) == (0, 0, 0) || color.a != 255 {
        return equation;
    }
    with_color(
        equation,
        &format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b),
    )
}

/// The color of an equation as a whole, as its MathML says it.
fn color_of(equation: &Equation) -> Option<String> {
    desk_math::parse(&equation.mathml)?
        .get("mathcolor")
        .map(str::to_owned)
}

/// The color that an equation shows, black when it says none.
fn shown_color(equation: &Equation) -> Rgba {
    color_of(equation)
        .and_then(|color| desk_math::color(&color))
        .map_or(Rgba::BLACK, |[r, g, b]| Rgba::rgb(r, g, b))
}

/// An equation in a color of MathML, unless it has one.
fn with_color(equation: Equation, color: &str) -> Equation {
    let Some(root) = desk_math::parse(&equation.mathml) else {
        return equation;
    };
    if root.get("mathcolor").is_some() {
        return equation;
    }
    let root = root.attr("mathcolor", color);
    Equation {
        mathml: root.to_xml().into(),
        ..equation
    }
}

/// Where the mark of an equation is in the text that has it in its line.
#[derive(Clone, Copy, Debug)]
pub(super) struct Mark {
    /// The text, none for the body.
    pub(super) story: Option<Story>,
    pub(super) at: Position,
}

impl Mark {
    /// The place after the mark.
    pub(super) fn to(self) -> Position {
        let after = self.at.offset + desk_model::FIELD_CHARACTER.len_utf8();
        Position::new(self.at.paragraph, after)
    }

    /// The paragraph that has it.
    pub(super) fn paragraph(self, document: &Document) -> Option<Paragraph> {
        match self.story {
            None => document
                .body()
                .iter()
                .find(|p| p.id() == self.at.paragraph)
                .cloned(),
            Some(story) => {
                (document.story_paragraphs(story).into_iter()).find(|p| p.id() == self.at.paragraph)
            }
        }
    }
}

/// The marks of the equations in the lines of the texts of a document.
pub(super) fn marks(document: &Document) -> HashMap<NodeId, Mark> {
    let in_text = |id: &NodeId| {
        let object = document.objects().get(*id);
        object.is_some_and(super::handles::is_equation_in_text)
    };
    if !document
        .objects()
        .iter()
        .any(super::handles::is_equation_in_text)
    {
        return HashMap::new();
    }
    let body = document.object_marks().into_iter();
    let body = body.map(|(id, at)| (id, Mark { story: None, at }));
    let stories = document.story_object_marks().into_iter();
    let stories = stories.map(|(id, (story, at))| {
        let story = Some(story);
        (id, Mark { story, at })
    });
    body.chain(stories).filter(|(id, _)| in_text(id)).collect()
}

/// The size and the color that the text gives to each equation in its
/// lines.
pub(super) fn looks(document: &Document) -> HashMap<NodeId, (Length, Rgba)> {
    let look = |mark: Mark| {
        let paragraph = mark.paragraph(document)?;
        let (style, attrs) = paragraph.format_at(mark.to().offset);
        let styles = document.styles();
        let format = styles.resolve_character(paragraph.style(), style, &attrs);
        Some((format.font_size, format.color))
    };
    marks(document)
        .into_iter()
        .filter_map(|(id, mark)| Some((id, look(mark)?)))
        .collect()
}

/// Gives the equations in the lines the size and the color that a change
/// of the format of their text, or of its style, gave to it
/// (B-124-equations AC-10).
pub(super) fn follow_text(
    edit: &mut Edit,
    before: &HashMap<NodeId, (Length, Rgba)>,
) -> Result<(), ModelError> {
    if before.is_empty() {
        return Ok(());
    }
    for (id, (size, color)) in looks(edit.document()) {
        let Some(&(old_size, old_color)) = before.get(&id) else {
            continue;
        };
        let Some(mut object) = edit.document().objects().get(id).cloned() else {
            continue;
        };
        if size != old_size && old_size > Length::ZERO {
            let scale = size.to_pt() / old_size.to_pt();
            let scaled = |side: Length| Length::from_pt((side.to_pt() * scale).max(1.0));
            object.frame.width = scaled(object.frame.width);
            object.frame.height = scaled(object.frame.height);
        }
        if color != old_color {
            color_whole(&mut object, color);
        }
        if (size, color) != (old_size, old_color) {
            edit.replace_object(object)?;
        }
    }
    Ok(())
}

/// Gives an equation a color, but for the parts that have one of their own.
fn color_whole(object: &mut Object, color: Rgba) {
    let ObjectKind::Equation(equation) = &mut object.kind else {
        return;
    };
    let Some(root) = desk_math::parse(&equation.mathml) else {
        return;
    };
    let value = format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
    let equation = Arc::make_mut(equation);
    equation.mathml = root.attr("mathcolor", &value).to_xml().into();
}

impl TextEditor {
    /// The selected equation, when one object is selected and it is one.
    pub fn selected_equation(&self) -> Option<Arc<Equation>> {
        let state = self.state.borrow();
        let [id] = state.objects[..] else {
            return None;
        };
        match &Self::main_document(&state).objects().get(id)?.kind {
            ObjectKind::Equation(equation) => Some(equation.clone()),
            _ => None,
        }
    }

    /// Whether a new equation goes in the line of the text, as in Pages
    /// 15.4 when the cursor is in the text of a word processing document;
    /// on the page otherwise.
    pub fn equation_goes_in_line(&self) -> bool {
        match self.story() {
            // A header, a footer, a note, a text box and a shape take it in
            // their text, as they take a picture.
            Some(Story::Margin { .. } | Story::Note(_) | Story::TextBox(_)) => true,
            Some(Story::Caption { .. } | Story::Cell { .. }) => false,
            // With an object selected, it goes on the page beside it.
            None => !self.is_page_layout() && !self.has_selected_objects(),
        }
    }

    /// The size of an equation as it is laid out, in points.
    fn equation_size(&self, equation: &Equation) -> (f64, f64) {
        let document = self.document();
        let (w, h) = crate::with_text_system(|system| {
            desk_layout::equation_size(&document, equation, system)
        });
        (f64::from(w), f64::from(h))
    }

    /// The selected equations, each with its size as it is laid out.
    fn selected_equations(&self) -> HashMap<NodeId, (f64, f64)> {
        let document = self.document();
        let selected = self.selected_objects().into_iter().filter_map(|id| {
            let object = document.objects().shown(id)?;
            let ObjectKind::Equation(equation) = &object.kind else {
                return None;
            };
            Some((id, self.equation_size(equation)))
        });
        selected.collect()
    }

    /// The size of the text of the selected equations, in points, and their
    /// color: each none when they differ (B-124-equations AC-3, AC-4).
    pub fn equation_look(&self) -> (Option<f64>, Option<Rgba>) {
        let sizes = self.selected_equations();
        let document = self.document();
        let looks: Vec<(f64, Rgba)> = (self.selected_objects().iter())
            .filter_map(|id| {
                let object = document.objects().shown(*id)?;
                let ObjectKind::Equation(equation) = &object.kind else {
                    return None;
                };
                let (w, h) = *sizes.get(id)?;
                let scale = (object.frame.width.to_pt() / w.max(1.0))
                    .min(object.frame.height.to_pt() / h.max(1.0));
                let size = scale * f64::from(desk_layout::EQUATION_SIZE);
                // As the field shows it.
                Some(((size * 10.0).round() / 10.0, shown_color(equation)))
            })
            .collect();
        let Some(&(size, color)) = looks.first() else {
            return (None, None);
        };
        (
            looks.iter().all(|look| look.0 == size).then_some(size),
            looks.iter().all(|look| look.1 == color).then_some(color),
        )
    }

    /// Gives the text of the selected equations a size, in points; the
    /// frame of each follows it, from its top left corner.
    pub fn set_equation_size(&self, size: f64) {
        let sizes = self.selected_equations();
        let scale = size / f64::from(desk_layout::EQUATION_SIZE);
        self.set_each_object("Font Size", |object, _| {
            if let Some((w, h)) = sizes.get(&object.id) {
                object.frame.width = Length::from_pt((w * scale).max(1.0));
                object.frame.height = Length::from_pt((h * scale).max(1.0));
            }
        });
    }

    /// Gives the selected equations a color. What a part of one says of its
    /// own color stays.
    pub fn set_equation_color(&self, color: Rgba) {
        self.set_each_object("Text Color", |object, _| color_whole(object, color));
    }

    /// The size of a new equation: as large as the text at the cursor, or
    /// on a sheet or a slide what it is in Numbers and Keynote 16.0.
    fn new_equation_size(&self, equation: &Equation, in_line: bool) -> (f64, f64) {
        let (w, h) = self.equation_size(equation);
        let text = if in_line {
            self.format().character.font_size.to_pt()
        } else if self.is_presentation() {
            NEW_ON_SLIDE
        } else if self.is_spreadsheet() {
            NEW_ON_SHEET
        } else {
            self.format().character.font_size.to_pt()
        };
        let scale = if text > 0.0 {
            text / f64::from(desk_layout::EQUATION_SIZE)
        } else {
            1.0
        };
        ((w * scale).max(1.0), (h * scale).max(1.0))
    }

    /// Inserts an equation: in the line of the text, in place of the
    /// selection, or in the middle of the page shown; and selects it
    /// there.
    pub fn insert_equation(&self, equation: Equation) {
        let in_line = self.equation_goes_in_line();
        let (w, h) = self.new_equation_size(&equation, in_line);
        if in_line {
            // In the line, it takes the color of the text too, and is no
            // wider than the text, nor taller than two inches in a header,
            // a footer or a note, as a picture.
            let equation = colored(equation, self.format().character.color);
            let (width, height) = {
                let state = self.state.borrow();
                let setup = state.layout.setup;
                (setup.body_width().to_pt(), setup.body_height().to_pt())
            };
            let tallest = if matches!(self.story(), Some(Story::Margin { .. } | Story::Note(_))) {
                144.0
            } else {
                height
            };
            let fit = (width.max(1.0) / w).min(tallest.max(1.0) / h).min(1.0);
            let (w, h) = (w * fit, h * fit);
            let before = self.selection();
            let (start, end) = before.ordered();
            let result = self
                .state
                .borrow_mut()
                .editor
                .edit("Insert Equation", |edit| {
                    let from = super::at_spot(edit.document(), start)?;
                    let to = super::at_spot(edit.document(), end)?;
                    let at = if start == end {
                        from
                    } else {
                        edit.delete(from, to)?
                    };
                    let frame = Frame::from_pt(0.0, 0.0, w, h);
                    let object = new_object(edit.new_id(), equation, frame);
                    let after = edit.insert_object_in_text(at, object)?;
                    Ok(crate::text_nav::Spot::of(edit.document(), after))
                });
            self.finish_edit(before, result);
            return;
        }
        let (page, frame) = self.placed_frame(|_| (w, h), None);
        self.leave_story(None);
        let selection = self.selection();
        let result = self
            .state
            .borrow_mut()
            .editor
            .edit("Insert Equation", |edit| {
                let id = edit.new_id();
                let mut object = new_object(id, equation, frame);
                object.anchor = edit.document().anchor_on(page);
                super::placement::add_moving(edit, object)?;
                Ok(id)
            });
        match result {
            Ok(id) => self.select_new_object(selection, id),
            Err(error) => gtk::glib::g_warning!("desk", "cannot insert an equation: {error}"),
        }
    }

    /// Changes the selected equation, whose frame keeps the scale it had:
    /// a larger equation takes a larger frame.
    pub fn change_equation(&self, equation: Equation) {
        let Some(old) = self.selected_equation() else {
            return;
        };
        // An equation in a color keeps it, as written again without one.
        let equation = match color_of(&old) {
            Some(color) => with_color(equation, &color),
            None => equation,
        };
        let (old_w, old_h) = self.equation_size(&old);
        let (new_w, new_h) = self.equation_size(&equation);
        let Some(mut object) = self.object_info().map(|info| info.object) else {
            return;
        };
        if object.locked {
            return;
        }
        let frame = object.frame;
        let scale = if old_h > 0.0 && old_w > 0.0 {
            (frame.width.to_pt() / old_w).min(frame.height.to_pt() / old_h)
        } else {
            1.0
        };
        object.frame.width = Length::from_pt((new_w * scale).max(1.0));
        object.frame.height = Length::from_pt((new_h * scale).max(1.0));
        object.kind = ObjectKind::Equation(Arc::new(equation));
        self.arrange_objects("Edit Equation", move |edit, _| {
            edit.replace_object(object)?;
            Ok(None)
        });
    }

    /// Opens the equation editor for a new equation: Insert > Equation.
    pub fn insert_equation_dialog(&self) {
        self.open_equation_editor(None);
    }

    /// Opens the equation editor on the selected equation: Edit Equation.
    /// Nothing happens when no equation alone is selected, or it is
    /// locked.
    pub fn edit_equation_dialog(&self) {
        let Some(equation) = self.selected_equation() else {
            return;
        };
        if self.object_info().is_some_and(|info| info.object.locked) {
            gtk::gdk::Display::default().inspect(gtk::gdk::Display::beep);
            return;
        }
        self.open_equation_editor(Some(equation));
    }

    fn open_equation_editor(&self, editing: Option<Arc<Equation>>) {
        let parent = self.view.area().root().and_downcast::<gtk::Window>();
        // An equation in the line of the text is set as text, one on its
        // own as a display; one edited keeps how it was set.
        let display = editing.as_ref().map_or(!self.equation_goes_in_line(), |e| {
            desk_math::parse(&e.mathml).is_some_and(|root| root.get("display") == Some("block"))
        });
        let weak = self.downgrade();
        let document = self.document();
        crate::equation_editor::open(
            parent.as_ref(),
            document,
            editing.as_deref().cloned(),
            display,
            move |equation| {
                let Some(this) = weak.upgrade() else { return };
                if editing.is_some() {
                    this.change_equation(equation);
                } else {
                    this.insert_equation(equation);
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use desk_model::{Anchor, CharAttrs, Document, Equation, Length, Object, ObjectKind, Story};

    use super::TextEditor;

    fn equation(latex: &str) -> Equation {
        Equation {
            mathml: desk_math::latex_to_mathml(latex, false).unwrap().into(),
            latex: Some(latex.into()),
        }
    }

    #[test]
    fn w104_an_equation_goes_in_the_line_of_the_text_and_is_edited_again() {
        crate::with_gtk(|| {
            let view = crate::view::DocumentView::new();
            let editor = TextEditor::new(&view, Document::new_word_processing());
            assert!(editor.equation_goes_in_line());
            editor.insert_equation(equation("x^2"));
            let document = editor.document();
            let object = document
                .objects()
                .iter()
                .find(|o| matches!(o.kind, ObjectKind::Equation(_)))
                .expect("the equation is in the document")
                .clone();
            assert_eq!(object.anchor, Anchor::InText);
            let (w, h) = (object.frame.width.to_pt(), object.frame.height.to_pt());
            assert!(w > 5.0 && h > 5.0, "{w} × {h}");
            // Edited again, a wider equation takes a wider frame of the
            // same scale.
            editor.select_objects(vec![object.id]);
            assert_eq!(
                editor.selected_equation().unwrap().latex.as_deref(),
                Some("x^2")
            );
            editor.change_equation(equation("x^2 + y^2 + z^2"));
            let changed = editor.document().objects().get(object.id).unwrap().clone();
            assert!(changed.frame.width.to_pt() > w * 2.0);
            let ObjectKind::Equation(changed) = &changed.kind else {
                panic!("still an equation");
            };
            assert_eq!(changed.latex.as_deref(), Some("x^2 + y^2 + z^2"));
        });
    }

    #[test]
    fn w104_an_equation_in_the_line_takes_the_color_of_the_text() {
        let red = super::colored(equation("x"), desk_model::Rgba::rgb(0xcc, 0, 0x10));
        assert!(
            red.mathml.contains("mathcolor=\"#cc0010\""),
            "{}",
            red.mathml
        );
        assert_eq!(red.latex.as_deref(), Some("x"));
        assert_eq!(super::color_of(&red).as_deref(), Some("#cc0010"));
        let faint = desk_model::Rgba {
            a: 64,
            ..desk_model::Rgba::rgb(0xcc, 0, 0)
        };
        assert!(
            !super::colored(equation("x"), faint)
                .mathml
                .contains("mathcolor")
        );
        let black = super::colored(equation("x"), desk_model::Rgba::BLACK);
        assert!(!black.mathml.contains("mathcolor"));
    }

    #[test]
    fn b124_equations_ac8_two_handles_on_the_page_and_none_in_the_line() {
        crate::with_gtk(|| {
            let look = |document| {
                let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
                editor.insert_equation(equation("\\frac{1}{2}"));
                let id = editor.document().objects().iter().last().unwrap().id;
                editor.select_objects(vec![id]);
                let mark = editor.view.object_marks().remove(0);
                let (left, right) = (mark.outline[0], mark.outline[2]);
                let middle = (left.1 + right.1) / 2.0;
                if !mark.in_line {
                    assert_eq!(mark.handles, [(left.0, middle), (right.0, middle)]);
                }
                (mark.in_line, mark.handles.len())
            };
            assert_eq!(look(Document::new_page_layout()), (false, 2));
            assert_eq!(
                look(Document::new_spreadsheet("Sheet", "Table")),
                (false, 2)
            );
            assert_eq!(look(Document::new_presentation()), (false, 2));
            assert_eq!(look(Document::new_word_processing()), (true, 0));
        });
    }

    #[test]
    fn w104_an_equation_floats_on_the_page_of_a_page_layout_document() {
        crate::with_gtk(|| {
            let view = crate::view::DocumentView::new();
            let editor = TextEditor::new(&view, Document::new_page_layout());
            assert!(!editor.equation_goes_in_line());
            editor.insert_equation(equation("\\frac{1}{2}"));
            let [id] = editor.selected_objects()[..] else {
                panic!("the equation is selected");
            };
            let object = editor.document().objects().get(id).unwrap().clone();
            assert_eq!(object.anchor, Anchor::Page(0));
            assert!(matches!(object.kind, ObjectKind::Equation(_)));
        });
    }

    /// The only equation of a document.
    fn only(editor: &TextEditor) -> Object {
        let document = editor.document();
        let mut equations =
            (document.objects().iter()).filter(|o| matches!(o.kind, ObjectKind::Equation(_)));
        let found = equations.next().expect("an equation").clone();
        assert!(equations.next().is_none());
        found
    }

    fn set_size(editor: &TextEditor, size: Length) {
        let attrs = CharAttrs {
            font_size: Some(size),
            ..CharAttrs::default()
        };
        editor.set_character_attrs("Font Size", &attrs);
    }

    #[test]
    fn b124_equations_ac10_one_in_the_line_follows_the_format_of_its_text() {
        crate::with_gtk(|| {
            let red = desk_model::Rgba::rgb(0xcc, 0, 0x10);
            let view = crate::view::DocumentView::new();
            let editor = TextEditor::new(&view, Document::new_word_processing());
            editor.replace_selection("Typing", "Before ");
            editor.insert_equation(equation("\\frac{a}{b}"));
            let first = only(&editor);
            // Selected, it has the format of the text it is in.
            editor.select_objects(vec![first.id]);
            assert!(editor.selected_objects_have_text());
            let size = editor.format().character.font_size;
            let twice = Length::from_pt(size.to_pt() * 2.0);
            set_size(&editor, twice);
            let larger = only(&editor);
            let ratio = larger.frame.width.to_pt() / first.frame.width.to_pt();
            assert!((ratio - 2.0).abs() < 0.01, "{ratio}");
            assert_eq!(editor.format().character.font_size, twice);
            // The text before it keeps its own.
            editor.select_objects(Vec::new());
            editor.select_all();
            let color = CharAttrs {
                color: Some(red),
                ..CharAttrs::default()
            };
            editor.set_character_attrs("Text Color", &color);
            let ObjectKind::Equation(colored) = only(&editor).kind else {
                unreachable!()
            };
            assert_eq!(super::color_of(&colored).as_deref(), Some("#cc0010"));
            set_size(&editor, size);
            let back = only(&editor).frame;
            assert!((back.width.to_pt() - first.frame.width.to_pt()).abs() < 0.01);
            // Each is one step to undo, the equation with its text.
            editor.undo();
            assert_eq!(only(&editor).frame, larger.frame);
            editor.undo();
            let ObjectKind::Equation(plain) = only(&editor).kind else {
                unreachable!()
            };
            assert_eq!(super::color_of(&plain), None);
        });
    }

    #[test]
    fn b124_equations_ac12_a_new_one_has_the_size_of_its_app_and_no_space() {
        crate::with_gtk(|| {
            for (document, size) in [
                (Document::new_page_layout(), None),
                (Document::new_spreadsheet("Sheet", "Table"), Some(11.0)),
                (Document::new_presentation(), Some(48.0)),
            ] {
                let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
                let text = editor.format().character.font_size.to_pt();
                editor.insert_equation(equation("\\frac{a}{b}"));
                let object = only(&editor);
                let drawn = editor.equation_look().0.expect("one size");
                assert!((drawn - size.unwrap_or(text)).abs() < 0.1, "{drawn}");
                assert_eq!(object.wrap_margin, Length::ZERO);
                // Tight goes around its rectangle.
                let corners: Vec<_> = object.contour.expect("tight").to_vec();
                assert_eq!(corners.len(), 4);
            }
        });
    }

    /// S113, T153: in the text of a box or a shape, on a slide and on a
    /// sheet too.
    #[test]
    fn b124_equations_ac14_one_goes_in_the_line_of_the_text_of_a_shape() {
        crate::with_gtk(|| {
            for document in [
                Document::new_word_processing(),
                Document::new_spreadsheet("Sheet", "Table"),
                Document::new_presentation(),
            ] {
                let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
                editor.insert_shape(crate::editing::NewShape::Rectangle);
                let [shape] = editor.selected_objects()[..] else {
                    panic!("the shape is selected");
                };
                editor.enter_story(Story::TextBox(shape), 0, None);
                editor.replace_selection("Typing", "Half: ");
                assert!(editor.equation_goes_in_line());
                editor.insert_equation(equation("\\frac{1}{2}"));
                let object = only(&editor);
                assert_eq!(object.anchor, Anchor::InText);
                let marks = editor.document().story_object_marks();
                assert_eq!(marks[&object.id].0, Story::TextBox(shape));
                editor.leave_story(None);
                // It is formatted as the text it is in.
                editor.select_objects(vec![object.id]);
                let size = editor.format().character.font_size;
                set_size(&editor, Length::from_pt(size.to_pt() * 2.0));
                let ratio = only(&editor).frame.width.to_pt() / object.frame.width.to_pt();
                assert!((ratio - 2.0).abs() < 0.01, "{ratio}");
            }
        });
    }

    #[test]
    fn b124_equations_ac13_an_image_takes_the_place_of_one() {
        crate::with_gtk(|| {
            for document in [
                Document::new_word_processing(),
                Document::new_spreadsheet("Sheet", "Table"),
                Document::new_presentation(),
            ] {
                let picture = crate::bullet_pictures::default_picture().unwrap();
                let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
                editor.insert_shape(crate::editing::NewShape::Rectangle);
                editor.insert_equation(equation("a + b + c"));
                let before = only(&editor);
                editor.select_objects(vec![before.id]);
                editor.replace_picture(picture);
                let after = editor.document().objects().get(before.id).unwrap().clone();
                assert!(matches!(after.kind, ObjectKind::Image(_)));
                assert_eq!(after.frame, before.frame);
                assert!(after.picture.mask.is_some(), "it covers the frame");
                editor.undo();
                assert_eq!(only(&editor), before);
            }
        });
    }
}
