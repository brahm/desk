// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The objects that the Insert menu and the tool bar put on a page (OBJ-01,
//! OBJ-08).

use std::sync::Arc;

use crate::view::ObjectMark;
use desk_layout::DocumentLayout;
use desk_model::{
    Anchor, Connection, ConnectionKind, Document, Fill, Frame, GraphicStyle, Length, LineEnd,
    NodeId, Object, ObjectKind, Paragraph, Rgba, Run, Shape, Story, Stroke, TextBox,
};

use super::TextEditor;
use super::objects::{centered_in, find, frame_of};

/// A shape to save to My Shapes: its outline, the size of its frame in
/// points, and whether it is flipped across and up and down (W113).
pub type ShapeToSave = (Shape, (f64, f64), (bool, bool));

/// The shapes that the Insert menu puts on the page (OBJ-08).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewShape {
    Rectangle,
    RoundedRectangle,
    Ellipse,
    Triangle,
    RightTriangle,
    Diamond,
    Arrow,
    DoubleArrow,
    Star,
    Polygon,
    QuoteBubble,
    Callout,
    Line,
    /// A line with an arrowhead at its end, or at both ends.
    ArrowLine {
        both: bool,
    },
    Connection(ConnectionKind),
    TextBox,
}

impl NewShape {
    /// The outline of the shape, as Insert and Mask with Shape make it;
    /// none for a line or a text box.
    pub fn shape(self) -> Option<Shape> {
        let s = desk_model::POLYGON_SCALE;
        let polygon = |points: &[(i32, i32)]| Shape::Polygon(Arc::from(points));
        Some(match self {
            Self::Rectangle => Shape::Rectangle,
            Self::RoundedRectangle => Shape::RoundedRectangle {
                radius: Length::from_points(10),
            },
            Self::Ellipse => Shape::Ellipse,
            Self::Triangle => Shape::triangle(),
            Self::RightTriangle => polygon(&[(0, 0), (s, s), (0, s)]),
            Self::Diamond => polygon(&[(s / 2, 0), (s, s / 2), (s / 2, s), (0, s / 2)]),
            Self::Arrow => Shape::arrow(false),
            Self::DoubleArrow => Shape::arrow(true),
            Self::Star => Shape::star(),
            Self::Polygon => Shape::regular_polygon(),
            Self::QuoteBubble => Shape::balloon(true),
            Self::Callout => Shape::balloon(false),
            Self::Line | Self::ArrowLine { .. } | Self::Connection(_) | Self::TextBox => {
                return None;
            }
        })
    }
}

/// The look that a new object of a kind takes, and that Reapply Defaults
/// to Selection gives back (VMI-02): a shape is filled with the blue of
/// Pages and outlined in black, a line is black, and a text box, a
/// picture or a movie has neither.
pub fn default_style(kind: &ObjectKind) -> GraphicStyle {
    let line = Stroke::new(Rgba::BLACK, Length::from_points(1));
    let mut style = GraphicStyle::default();
    if let ObjectKind::Shape(shape) = kind {
        style.stroke = Some(line);
        if !shape.is_line() && !matches!(shape, Shape::Connection(_)) {
            style.fill = Some(Fill::Color(Rgba::rgb(0x6c, 0x9f, 0xd8)));
        }
    }
    style
}

/// The lines between the text boxes linked with `ids`, from the end of
/// each box to the start of the next, where both are on the same page
/// (VMI-03).
pub(super) fn connection_marks(
    document: &Document,
    layout: &DocumentLayout,
    ids: &[NodeId],
) -> Vec<ObjectMark> {
    let mut chains: Vec<Vec<NodeId>> = Vec::new();
    for &id in ids {
        if !matches!(
            document.objects().get(id).map(|o| &o.kind),
            Some(ObjectKind::TextBox(_))
        ) {
            continue;
        }
        let chain = document.text_box_chain(document.text_box_head(id));
        if chain.len() > 1 && !chains.contains(&chain) {
            chains.push(chain);
        }
    }
    let mut marks = Vec::new();
    for chain in chains {
        for pair in chain.windows(2) {
            let (Some((page, from)), Some((to_page, to))) =
                (find(layout, pair[0]), find(layout, pair[1]))
            else {
                continue;
            };
            if page != to_page {
                continue;
            }
            let out = from.to_page(from.width, from.height);
            let into = to.to_page(0.0, 0.0);
            marks.push(ObjectMark {
                page,
                outline: vec![
                    (f64::from(out.0), f64::from(out.1)),
                    (f64::from(into.0), f64::from(into.1)),
                ],
                closed: false,
                handles: Vec::new(),
                locked: false,
                holder: false,
                in_line: false,
                points: false,
                master: false,
                arrows: Vec::new(),
                dots: Vec::new(),
                turn: None,
                controls: Vec::new(),
                button: None,
            });
        }
    }
    marks
}

/// The size that a new picture takes, in points: a pixel to a point, or a
/// PDF at its size, kept in proportion to fit `room`.
fn picture_size(picture: &desk_model::Picture, room: (f64, f64)) -> (f64, f64) {
    let (w, h) = (f64::from(picture.width()), f64::from(picture.height()));
    let fit = (room.0 / w).min(room.1 / h).min(1.0);
    (w * fit, h * fit)
}

impl TextEditor {
    /// Puts a new shape or text box in the middle of the page in sight,
    /// in front of the others, and selects it (OBJ-08, OBJ-13).
    pub fn insert_shape(&self, shape: NewShape) {
        self.insert_new_object(shape, None);
    }

    /// Puts a shape of the shape library or of My Shapes in the middle of
    /// the page in sight, and selects it (W113).
    pub(crate) fn insert_library_shape(&self, made: crate::shape_library::Made) {
        match made {
            crate::shape_library::Made::New(NewShape::Connection(kind)) => {
                self.insert_connection(kind);
            }
            crate::shape_library::Made::New(shape) => self.insert_shape(shape),
            crate::shape_library::Made::Shape(outline, size) => {
                self.insert_new_object(NewShape::Rectangle, Some((outline, size, true)));
            }
            crate::shape_library::Made::Saved(outline, size) => {
                self.insert_new_object(NewShape::Rectangle, Some((outline, size, false)));
            }
        }
    }

    /// The outline of each selected shape, the size of its frame in points
    /// and whether it is flipped across and up and down, to save it to My
    /// Shapes as it shows; none for a line or a connection line (W113).
    pub fn shapes_to_save(&self) -> Vec<ShapeToSave> {
        let objects = self.object_info().map_or(Vec::new(), |info| info.objects);
        objects
            .into_iter()
            .filter_map(|object| {
                let ObjectKind::Shape(shape) = object.kind else {
                    return None;
                };
                if shape.is_line() || matches!(shape, Shape::Connection(_)) {
                    return None;
                }
                Some((
                    shape,
                    (object.frame.width.to_pt(), object.frame.height.to_pt()),
                    (object.flip_horizontal, object.flip_vertical),
                ))
            })
            .collect()
    }

    /// Puts a new shape or text box on the page: `outline` and its size in
    /// points, when given, in place of the shape that `shape` names, made
    /// bigger on a slide when it is a size of the library and not one the
    /// user saved.
    fn insert_new_object(&self, shape: NewShape, outline: Option<(Shape, (f64, f64), bool)>) {
        let under = self.under_cursor();
        let page = (under.map(|(page, _)| page))
            .or_else(|| self.view.current_page())
            .unwrap_or(0);
        let (w, h) = match (shape, &outline) {
            (_, Some((_, size, _))) => *size,
            (NewShape::Connection(ConnectionKind::Straight), None) => (100.0, 0.0),
            (NewShape::TextBox, None) => (144.0, 72.0),
            _ => (100.0, 100.0),
        };
        // A slide is read from afar, with bigger text, so its new objects
        // are bigger too: a text box takes a line of 36 pt text.
        let scaled = outline.as_ref().is_none_or(|(_, _, scaled)| *scaled);
        let (w, h) = if self.is_presentation() && scaled {
            match shape {
                NewShape::TextBox => (432.0, 72.0),
                _ => (w * 2.0, h * 2.0),
            }
        } else {
            (w, h)
        };
        let frame = match self.sheet_in_sight() {
            Some(sight) => centered_in(sight, (w, h)),
            None => {
                let state = self.state.borrow();
                let setup = &state.layout.setup;
                let (width, height) = (setup.width.to_pt(), setup.height.to_pt());
                let mut frame = centered_in((0.0, 0.0, width, height), (w, h));
                if let Some((_, top)) = under {
                    frame.y = Length::from_pt(top.min(height - h).max(0.0));
                }
                frame
            }
        };
        // A connection line goes from the corner at the left of its box to
        // the one across from it.
        let (frame, joining) = match shape {
            NewShape::Connection(kind) => {
                let from = (frame.x.to_pt(), frame.y.to_pt());
                let to = (from.0 + frame.width.to_pt(), from.1 + frame.height.to_pt());
                let line = Connection::default().of_kind(kind, from, to);
                let (frame, line) = line.between(from, to);
                (frame, Some(line))
            }
            _ => (frame, None),
        };
        let name = match shape {
            NewShape::TextBox => "Insert Text Box",
            NewShape::Connection(_) => "Insert Connection Line",
            _ => "Insert Shape",
        };
        self.leave_story(None);
        let selection = self.selection();
        let result = self.state.borrow_mut().editor.edit(name, |edit| {
            let id = edit.new_id();
            let kind = match shape {
                // Up at 45 degrees, as in Pages 16.0.
                NewShape::Line | NewShape::ArrowLine { .. } => Shape::Line { rising: true }.into(),
                NewShape::TextBox => {
                    // As the document says new text boxes look (PXV-10).
                    let document = edit.document();
                    let default = document.object_styles().text_box_default().clone();
                    let style = default
                        .paragraph_style
                        .filter(|s| document.styles().paragraph(*s).is_some())
                        .unwrap_or_else(|| document.styles().default_paragraph());
                    let paragraph = Paragraph::from_runs(
                        edit.new_id(),
                        style,
                        default.paragraph.clone(),
                        [Run::with_attrs(
                            &crate::i18n::tr("Text"),
                            None,
                            default.character.clone(),
                        )],
                    )?;
                    let mut text = TextBox::new(Arc::from([paragraph]), default.inset);
                    text.vertical = default.vertical;
                    // On a sheet and on a slide, as in Numbers and Keynote.
                    let document = edit.document();
                    text.grows = document.is_spreadsheet() || document.is_presentation();
                    ObjectKind::TextBox(text)
                }
                other => outline
                    .clone()
                    .map(|(outline, _, _)| outline)
                    .or(joining.map(Shape::Connection))
                    .or_else(|| other.shape())
                    .unwrap_or(Shape::Rectangle)
                    .into(),
            };
            let mut object = Object::new(id, kind, frame);
            object.anchor = edit.document().anchor_on(page);
            // The default style of its kind (MOD-04).
            if !edit.document().give_default_style(&mut object) {
                object.style = default_style(&object.kind);
            }
            if let NewShape::ArrowLine { both } = shape {
                let line = Stroke::new(Rgba::BLACK, Length::from_points(1));
                let stroke = object.style.stroke.get_or_insert(line);
                stroke.start = if both { LineEnd::Arrow } else { LineEnd::None };
                stroke.end = LineEnd::Arrow;
            }
            if shape == NewShape::TextBox {
                object.wrap = edit.document().object_styles().text_box_default().wrap;
            }
            super::placement::add_moving(edit, object)?;
            Ok(id)
        });
        match result {
            Ok(id) => {
                self.select_new_object(selection, id);
                if shape == NewShape::TextBox {
                    // A new text box is edited at once, with its text
                    // selected, so that typing replaces it.
                    self.edit_text_box(id, page, None);
                    let end = self.selection().focus;
                    self.select(super::Selection {
                        anchor: super::Spot::new(0, 0),
                        focus: end,
                    });
                }
            }
            Err(error) => gtk::glib::g_warning!("desk", "cannot insert: {error}"),
        }
    }

    /// Records the step that added an object, and selects it.
    pub(super) fn select_new_object(&self, selection: super::Selection, id: NodeId) {
        {
            let mut state = self.state.borrow_mut();
            state.record(selection, selection);
            state.objects = vec![id];
        }
        self.after_change(selection);
        if self.under_cursor().is_some() {
            self.show_object(id);
        }
        // What is typed next is for it, and not for the field that had the
        // keyboard, such as the presenter notes.
        self.focus();
    }

    /// The page of the line of the text that has the cursor, and the bottom
    /// of the line: a new object goes under it, as in Pages 16.0 (D-153).
    /// None in a document without body text.
    fn under_cursor(&self) -> Option<(usize, f64)> {
        let state = self.state.borrow();
        let spot = match &state.story {
            Some(mode) => mode.body.focus,
            None => state.selection.focus,
        };
        if !super::placement::has_text(Self::main_document(&state)) {
            return None;
        }
        let caret = crate::text_nav::caret(Self::main_layout(&state), spot)?;
        Some((caret.page, caret.bottom))
    }

    /// The part in sight of the sheet of a spreadsheet: its left, top,
    /// right and bottom, in points. None in the other documents.
    fn sheet_in_sight(&self) -> Option<(f64, f64, f64, f64)> {
        self.is_spreadsheet()
            .then(|| self.view.in_sight())
            .flatten()
            .map(|(x0, y0, x1, y1)| (x0.max(0.0), y0.max(0.0), x1, y1))
    }

    /// Where an object of a size goes: centered on `at`, a point of a
    /// page, or in the middle of the page shown; as large as it is, or
    /// smaller to fit within the margins. On a sheet, which has no edges,
    /// it goes in the middle of the part in sight, and fits in it.
    pub(super) fn placed_frame(
        &self,
        size: impl Fn((f64, f64)) -> (f64, f64),
        at: Option<(usize, f64, f64)>,
    ) -> (usize, Frame) {
        if let Some(sight) = self.sheet_in_sight() {
            let (x0, y0, x1, y1) = sight;
            let (w, h) = size(((x1 - x0).max(36.0), (y1 - y0).max(36.0)));
            return match at {
                Some((page, x, y)) => (page, centered_in((x, y, x, y), (w, h))),
                None => (
                    self.view.current_page().unwrap_or(0),
                    centered_in(sight, (w, h)),
                ),
            };
        }
        let under = self.under_cursor();
        let state = self.state.borrow();
        let setup = &state.layout.setup;
        let (width, height) = (setup.width.to_pt(), setup.height.to_pt());
        let room_w = (width - setup.margin_left.to_pt() - setup.margin_right.to_pt()).max(36.0);
        let room_h = (height - setup.margin_top.to_pt() - setup.margin_bottom.to_pt()).max(36.0);
        let (w, h) = size((room_w, room_h));
        // Inside the page, or over all of it when it is larger.
        let kept = |at: f64, size: f64, page: f64| {
            at.clamp((page - size).min(0.0), (page - size).max(0.0))
        };
        match at {
            Some((page, x, y)) => (
                page,
                Frame::from_pt(
                    kept(x - w / 2.0, w, width),
                    kept(y - h / 2.0, h, height),
                    w,
                    h,
                ),
            ),
            // In the middle of the text between the margins, which is the
            // middle of the page when they are alike, under the line that
            // has the cursor.
            None => (
                (under.map(|(page, _)| page))
                    .or_else(|| self.view.current_page())
                    .unwrap_or(0),
                Frame::from_pt(
                    kept(setup.margin_left.to_pt() + (room_w - w) / 2.0, w, width),
                    under.map_or((height - h) / 2.0, |(_, top)| kept(top, h, height)),
                    w,
                    h,
                ),
            ),
        }
    }

    /// Puts a picture on a page, in front of the others, centered on `at`
    /// or in the middle of the page shown, and selects it: at its size at
    /// 72 pixels to the inch, or a PDF at its size, made smaller to fit
    /// inside the margins (OBJ-01).
    pub fn insert_picture_at(&self, picture: desk_model::Picture, at: Option<(usize, f64, f64)>) {
        if at.is_none() && matches!(self.story(), Some(Story::Margin { .. } | Story::Note(_))) {
            self.insert_picture_in_line(picture);
            return;
        }
        // As large as it is on a slide when the preference asks (KOBJ-02).
        let whole = self.is_presentation() && !crate::preferences::get().scale_placed_images;
        let fitted = |room| match whole {
            true => (f64::from(picture.width()), f64::from(picture.height())),
            false => picture_size(&picture, room),
        };
        let (page, frame) = self.placed_frame(fitted, at);
        self.leave_story(None);
        let selection = self.selection();
        let result = self.state.borrow_mut().editor.edit("Insert Image", |edit| {
            let id = edit.new_id();
            let mut object = Object::new(id, ObjectKind::Image(picture), frame);
            object.anchor = edit.document().anchor_on(page);
            // The default image style (MOD-07).
            edit.document().give_default_style(&mut object);
            super::placement::add_moving(edit, object)?;
            Ok(id)
        });
        match result {
            Ok(id) => self.select_new_object(selection, id),
            Err(error) => gtk::glib::g_warning!("desk", "cannot insert: {error}"),
        }
    }

    /// Puts a picture in the line of the text being edited, at the cursor
    /// or in place of the selection (EST-12, EST-13, TXT-04): no wider
    /// than the text, and no taller than two inches in a header, a footer
    /// or a note.
    pub(super) fn insert_picture_in_line(&self, picture: desk_model::Picture) {
        let before = self.selection();
        let (start, end) = before.ordered();
        let (width, height) = {
            let state = self.state.borrow();
            let setup = state.layout.setup;
            // In a text box or a shape, no wider than its text (W106).
            let room = match self.story() {
                Some(Story::TextBox(id)) => state.editor.document().objects().get(id).map(|o| {
                    let inset = o.text_box().map_or(0.0, |t| t.inset.to_pt());
                    (
                        o.frame.width.to_pt() - 2.0 * inset,
                        o.frame.height.to_pt() - 2.0 * inset,
                    )
                }),
                _ => None,
            };
            room.unwrap_or((setup.body_width().to_pt(), setup.body_height().to_pt()))
        };
        // In a header, a footer or a note, no taller than two inches; in
        // the body, as tall as the page lets it be.
        let tallest = if matches!(self.story(), Some(Story::Margin { .. } | Story::Note(_))) {
            144.0
        } else {
            height
        };
        let (w, h) = picture_size(&picture, (width.max(1.0), tallest.max(1.0)));
        let result = self.state.borrow_mut().editor.edit("Insert Image", |edit| {
            let from = super::at_spot(edit.document(), start)?;
            let to = super::at_spot(edit.document(), end)?;
            let at = if start == end {
                from
            } else {
                edit.delete(from, to)?
            };
            let mut object = Object::new(
                edit.new_id(),
                ObjectKind::Image(picture),
                Frame::from_pt(0.0, 0.0, w, h),
            );
            edit.document().give_default_style(&mut object);
            super::placement::wrap_as_new(edit.document(), &mut object);
            let after = edit.insert_object_in_text(at, object)?;
            Ok(crate::text_nav::Spot::of(edit.document(), after))
        });
        self.finish_edit(before, result);
    }

    /// Adds a text box linked after the last of those linked with the
    /// selected text box, or the one being edited, below it on its page
    /// or on the next page, so that its text goes on there (OBJ-13).
    pub fn add_linked_text_box(&self) {
        let from = match self.story() {
            Some(Story::TextBox(id)) => Some(id),
            _ => match self.selected_objects()[..] {
                [id] => Some(id),
                _ => None,
            },
        };
        let Some(from) = from else {
            return;
        };
        self.leave_story(None);
        let (last, page, placed, height) = {
            let state = self.state.borrow();
            let document = state.editor.document();
            if !matches!(
                document.objects().get(from).map(|o| &o.kind),
                Some(ObjectKind::TextBox(_))
            ) {
                return;
            }
            let chain = document.text_box_chain(document.text_box_head(from));
            let last = *chain.last().unwrap_or(&from);
            let Some((page, placed)) = find(&state.layout, last) else {
                return;
            };
            let Some(object) = document.objects().get(last).cloned() else {
                return;
            };
            (object, page, frame_of(&placed), state.layout.setup.height)
        };
        let selection = self.selection();
        let result = self
            .state
            .borrow_mut()
            .editor
            .edit("Add Linked Text Box", |edit| {
                let mut object = last.clone();
                object.id = edit.new_id();
                let ObjectKind::TextBox(text) = &mut object.kind else {
                    return Ok(None);
                };
                let style = text
                    .paragraphs
                    .first()
                    .map(Paragraph::style)
                    .unwrap_or_else(|| edit.document().styles().default_paragraph());
                text.paragraphs = Arc::from([Paragraph::new(edit.new_id(), style)]);
                text.next = None;
                object.locked = false;
                let moves = matches!(last.anchor, Anchor::Paragraph(_));
                if moves {
                    object.anchor = Anchor::Page(page as u32);
                    object.frame = placed;
                }
                let f = object.frame;
                let below = f.y + f.height + Length::from_points(18);
                if matches!(object.anchor, Anchor::Page(_)) && below + f.height > height {
                    // No room below: the next page, where it was on this one.
                    object.anchor = Anchor::Page(page as u32 + 1);
                } else {
                    object.frame.y = below;
                }
                let id = object.id;
                if moves {
                    super::placement::add_moving(edit, object)?;
                } else {
                    edit.add_object(object)?;
                }
                edit.link_text_box(last.id, id)?;
                Ok(Some(id))
            });
        match result {
            Ok(Some(id)) => {
                {
                    let mut state = self.state.borrow_mut();
                    state.record(selection, selection);
                    state.objects = vec![id];
                }
                self.after_change(selection);
            }
            Ok(None) => {}
            Err(error) => gtk::glib::g_warning!("desk", "cannot link: {error}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AC-8 of docs/specs/B-124-shapes-and-lines.md.
    #[test]
    fn obj_08_a_new_line_has_the_arrowheads_its_command_names() {
        crate::with_gtk(|| {
            let document = desk_model::Document::new_word_processing();
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            let ends = |shape| {
                editor.insert_shape(shape);
                let object = editor.selected_objects()[0];
                let document = editor.document();
                let stroke = document
                    .objects()
                    .get(object)
                    .unwrap()
                    .style
                    .stroke
                    .unwrap();
                (stroke.start, stroke.end)
            };
            assert_eq!(ends(NewShape::Line), (LineEnd::None, LineEnd::None));
            let both = ends(NewShape::ArrowLine { both: true });
            assert_eq!(both, (LineEnd::Arrow, LineEnd::Arrow));
            let one = ends(NewShape::ArrowLine { both: false });
            assert_eq!(one, (LineEnd::None, LineEnd::Arrow));
        });
    }

    #[test]
    fn obj_01_a_new_picture_takes_a_point_a_pixel_within_the_margins() {
        let png = |w: u32, h: u32| {
            let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
            bytes.extend_from_slice(&w.to_be_bytes());
            bytes.extend_from_slice(&h.to_be_bytes());
            desk_model::Picture::from_png(bytes).unwrap()
        };
        assert_eq!(picture_size(&png(200, 100), (468.0, 648.0)), (200.0, 100.0));
        assert_eq!(picture_size(&png(936, 200), (468.0, 648.0)), (468.0, 100.0));
    }

    #[test]
    fn vmi_02_the_defaults_are_those_of_a_new_object() {
        let shape = default_style(&Shape::Rectangle.into());
        assert!(shape.fill.is_some() && shape.stroke.is_some());
        assert_eq!(shape.opacity, 100);
        assert!(shape.shadow.is_none() && shape.reflection.is_none());
        let line = default_style(&Shape::Line { rising: false }.into());
        assert!(line.fill.is_none() && line.stroke.is_some());
        let text = default_style(&ObjectKind::TextBox(TextBox::new(
            Arc::from([]),
            Length::from_points(4),
        )));
        assert_eq!(text, GraphicStyle::default());
    }
}
