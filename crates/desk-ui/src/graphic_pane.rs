// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Graphic inspector of Pages, for the selected objects (OBJ-09,
//! OBJ-10, OBJ-11, OBJ-12): what fills them, the line around them and at
//! the ends of a line, their shadow and reflection and how opaque they
//! are.

use crate::compact;
use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::{
    BorderStyle, FrameStyle, GraphicStyle, Length, LineEnd, ObjectKind, ObjectShadow, PictureFrame,
    Rgba, ShadowKind, Stroke,
};

use crate::editing::ObjectInfo;
use crate::fill_rows::{FillRows, Kind, color_row, combo, spin};
use crate::formatting::{EditorOf, from_gdk, to_gdk};
use crate::i18n::tr;
use crate::ready::{EndRow, Ready};

/// The styles of a line, after "None" in its list: the plain ones and
/// the artistic ones (B-044).
const STROKES: [BorderStyle; 10] = BorderStyle::ALL;

/// Where Picture Frame is in the list of the line, after its styles.
const PICTURE_FRAME: u32 = STROKES.len() as u32 + 1;

/// Where a style is in the list of the line.
fn stroke_index(style: BorderStyle) -> u32 {
    STROKES.iter().position(|s| *s == style).unwrap_or(0) as u32 + 1
}

/// The name of a picture frame of the library (OBJ-36).
fn frame_style_name(style: FrameStyle) -> String {
    match style {
        FrameStyle::Photo => tr("Photo"),
        FrameStyle::Gallery => tr("Gallery"),
        FrameStyle::Classic => tr("Classic"),
        FrameStyle::Metal => tr("Metal"),
        FrameStyle::Tape => tr("Tape"),
    }
}

/// The color a fill or a line starts with when it is turned on.
const BLUE: Rgba = Rgba::rgb(0x46, 0x82, 0xb4);

/// The Graphic group of the Inspector.
pub struct GraphicGroup {
    group: compact::Group,
    fill: Rc<FillRows>,
    stroke: compact::ComboRow,
    stroke_color: gtk::ColorDialogButton,
    stroke_color_row: compact::ActionRow,
    stroke_width: compact::SpinRow,
    /// The picture frame, which the Stroke list offers after the lines
    /// (OBJ-36).
    frame_style: compact::ComboRow,
    frame_scale: compact::SpinRow,
    start: Rc<EndRow>,
    end: Rc<EndRow>,
    /// The ready ones beside the rows: the patterns for a line, and the
    /// borders for another object.
    line_styles: Rc<Ready<BorderStyle>>,
    ready_strokes: Rc<Ready<Option<(BorderStyle, Length)>>>,
    ready_shadows: Rc<Ready<Option<ObjectShadow>>>,
    shadow: compact::SwitchRow,
    /// Drop, contact or curved, as in Pages 15.4 (B-098), with the angle
    /// a contact shadow is seen from and how far a curved one bends.
    shadow_kind: compact::ComboRow,
    shadow_perspective: compact::SpinRow,
    shadow_curvature: compact::SpinRow,
    shadow_color: gtk::ColorDialogButton,
    shadow_color_row: compact::ActionRow,
    shadow_angle: compact::SpinRow,
    shadow_offset: compact::SpinRow,
    shadow_blur: compact::SpinRow,
    shadow_opacity: compact::SpinRow,
    reflection: compact::SwitchRow,
    reflection_opacity: compact::SpinRow,
    opacity: compact::SpinRow,
    /// The title above or below the object, and its caption (W122).
    title: compact::SwitchRow,
    title_position: compact::ComboRow,
    caption: compact::SwitchRow,
    updating: Cell<bool>,
}

/// Whether an object is a line, which has ends and no fill.
fn is_line(kind: &ObjectKind) -> bool {
    matches!(kind, ObjectKind::Shape(shape) if shape.is_line())
}

/// Shows a color in a button, when it shows another.
fn set_color(button: &gtk::ColorDialogButton, color: Rgba) {
    let color = to_gdk(color);
    if button.rgba() != color {
        button.set_rgba(&color);
    }
}

/// Shows a value in a row, when it shows another.
fn set_spin(row: &compact::SpinRow, value: f64) {
    if (row.value() - value).abs() > 0.001 {
        row.set_value(value);
    }
}

/// Chooses an item of a list, when it has another.
fn select(row: &compact::ComboRow, index: u32) {
    if row.selected() != index {
        row.set_selected(index);
    }
}

impl GraphicGroup {
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let fill = FillRows::new(
            &[
                Kind::Plain,
                Kind::Color,
                Kind::Gradient,
                Kind::Image,
                // A picture with a color over it (OBJ-42).
                Kind::TintedImage,
                // Several colors, along a line or out from a point
                // (OBJ-41).
                Kind::Advanced,
            ],
            &tr("No Fill"),
        );
        let strokes: Vec<String> = std::iter::once(tr("None"))
            .chain(STROKES.map(crate::effects::style_name))
            .chain(std::iter::once(tr("Picture Frame")))
            .collect();
        let stroke = combo(&tr("Stroke"), &strokes);
        crate::ready::draw_patterns(&stroke, |i| {
            STROKES.get((i as usize).checked_sub(1)?).copied()
        });
        let frames: Vec<String> = FrameStyle::ALL
            .iter()
            .map(|f| frame_style_name(*f))
            .collect();
        let frame_style = combo(&tr("Frame"), &frames);
        let frame_scale = spin(&tr("Frame Thickness"), 10.0, 400.0, 5.0);
        frame_scale.set_unit(compact::Unit::Percent, &tr("Percent"));
        let (stroke_color_row, stroke_color, stroke_colors) = color_row(&tr("Stroke Color"));
        let stroke_width = spin(&tr("Stroke Width"), 0.5, 100.0, 0.5);
        stroke_width.set_digits(1);
        stroke_width.set_unit(compact::Unit::Points, &tr("Points"));
        let line_styles = crate::ready::line_styles();
        let ready_strokes = crate::ready::strokes();
        stroke.add_suffix(line_styles.button());
        stroke.add_suffix(ready_strokes.button());
        let start = EndRow::new(&tr("Start of the Line"));
        let end = EndRow::new(&tr("End of the Line"));
        let shadow = compact::SwitchRow::builder().title(tr("Shadow")).build();
        let ready_shadows = crate::ready::shadows();
        shadow.add_suffix(ready_shadows.button());
        let shadow_kind = combo(
            &tr("Shadow Kind"),
            &[tr("Drop Shadow"), tr("Contact Shadow"), tr("Curved Shadow")],
        );
        let shadow_perspective = spin(&tr("Shadow Perspective"), 0.0, 90.0, 1.0);
        shadow_perspective.set_unit(compact::Unit::Degrees, &tr("Degrees"));
        let shadow_curvature = spin(&tr("Shadow Curvature"), -100.0, 100.0, 1.0);
        shadow_curvature.set_unit(compact::Unit::Percent, &tr("Percent"));
        let (shadow_color_row, shadow_color, shadow_colors) = color_row(&tr("Shadow Color"));
        let shadow_angle = spin(&tr("Shadow Angle"), 0.0, 359.0, 1.0);
        shadow_angle.set_unit(compact::Unit::Degrees, &tr("Degrees, counterclockwise"));
        let shadow_offset = spin(&tr("Shadow Offset"), 0.0, 100.0, 1.0);
        shadow_offset.set_unit(compact::Unit::Points, &tr("Points"));
        let shadow_blur = spin(&tr("Shadow Blur"), 0.0, 100.0, 1.0);
        shadow_blur.set_unit(compact::Unit::Points, &tr("Points"));
        let shadow_opacity = spin(&tr("Shadow Opacity"), 0.0, 100.0, 1.0);
        shadow_opacity.set_unit(compact::Unit::Percent, &tr("Percent"));
        // A reflection below the object, as in Pages (OBJ-38).
        let reflection = compact::SwitchRow::builder()
            .title(tr("Reflection"))
            .build();
        let reflection_opacity = spin(&tr("Reflection Opacity"), 0.0, 100.0, 1.0);
        reflection_opacity.set_unit(compact::Unit::Percent, &tr("Percent"));
        let opacity = spin(&tr("Opacity"), 0.0, 100.0, 1.0);
        opacity.set_unit(compact::Unit::Percent, &tr("Percent"));
        // A title and a caption of its own, as in Pages 15.4 (W122).
        let title = compact::SwitchRow::builder().title(tr("Title")).build();
        let title_position = combo(&tr("Title Position"), &[tr("Top"), tr("Bottom")]);
        let caption = compact::SwitchRow::builder().title(tr("Caption")).build();
        let group = compact::Group::builder().title(tr("Graphic")).build();
        for row in fill.rows() {
            group.add(row);
        }
        for row in [
            stroke.upcast_ref(),
            stroke_color_row.upcast_ref(),
            stroke_width.upcast_ref(),
            frame_style.upcast_ref(),
            frame_scale.upcast_ref(),
            start.row().upcast_ref(),
            end.row().upcast_ref(),
            shadow.upcast_ref(),
            shadow_kind.upcast_ref(),
            shadow_perspective.upcast_ref(),
            shadow_curvature.upcast_ref(),
            shadow_color_row.upcast_ref(),
            shadow_angle.upcast_ref(),
            shadow_offset.upcast_ref(),
            shadow_blur.upcast_ref(),
            shadow_opacity.upcast_ref(),
            reflection.upcast_ref(),
            reflection_opacity.upcast_ref(),
            opacity.upcast_ref(),
            title.upcast_ref(),
            title_position.upcast_ref(),
            caption.upcast_ref(),
        ] {
            group.add(row);
        }
        let this = Rc::new(Self {
            group,
            fill,
            stroke,
            stroke_color,
            stroke_color_row,
            stroke_width,
            frame_style,
            frame_scale,
            start,
            end,
            line_styles,
            ready_strokes,
            ready_shadows,
            shadow,
            shadow_kind,
            shadow_perspective,
            shadow_curvature,
            shadow_color,
            shadow_color_row,
            shadow_angle,
            shadow_offset,
            shadow_blur,
            shadow_opacity,
            reflection,
            reflection_opacity,
            opacity,
            title,
            title_position,
            caption,
            updating: Cell::new(false),
        });
        this.show(None);
        {
            let caption_change = |part: CaptionPart| {
                let weak = Rc::downgrade(&this);
                let editor = editor.clone();
                move || {
                    let Some(this) = weak.upgrade() else { return };
                    if this.updating.get() {
                        return;
                    }
                    let Some(editor) = editor() else { return };
                    match part {
                        CaptionPart::Title => editor.show_captions(true, this.title.is_active()),
                        CaptionPart::Caption => {
                            editor.show_captions(false, this.caption.is_active());
                        }
                        CaptionPart::Position => {
                            editor.set_titles_below(this.title_position.selected() == 1);
                        }
                    }
                    this.show_rows();
                }
            };
            let on = caption_change(CaptionPart::Title);
            this.title.connect_active_notify(move |_| on());
            let on = caption_change(CaptionPart::Caption);
            this.caption.connect_active_notify(move |_| on());
            let on = caption_change(CaptionPart::Position);
            this.title_position.connect_selected_notify(move |_| on());
        }

        // Every row sets the part of the style it shows, from all the rows
        // of that part.
        let changed = {
            let weak = Rc::downgrade(&this);
            move |name: &'static str, part: Part| {
                let Some(this) = weak.upgrade() else { return };
                if this.updating.get() {
                    return;
                }
                let Some(editor) = editor() else { return };
                let fill = this.fill.value();
                let stroke = this.stroke_value();
                let frame = this.frame_value();
                let shadow = this.shadow_value();
                let reflection = this
                    .reflection
                    .is_active()
                    .then(|| this.reflection_opacity.value().round().clamp(0.0, 100.0) as u8);
                let opacity = this.opacity.value().round().clamp(0.0, 100.0) as u8;
                editor.style_objects(name, move |style, line| match part {
                    Part::Fill => {
                        if !line {
                            style.fill.clone_from(&fill);
                        }
                    }
                    Part::Stroke => {
                        // A line has no frame; the line of another
                        // object stays, for when its frame goes.
                        style.frame = frame.filter(|_| !line);
                        if frame.is_some() {
                            return;
                        }
                        style.stroke = stroke.map(|mut s| {
                            if !line {
                                s.start = LineEnd::None;
                                s.end = LineEnd::None;
                            }
                            s
                        });
                    }
                    Part::Shadow => style.shadow = shadow,
                    Part::Reflection => style.reflection = reflection,
                    Part::Opacity => style.opacity = opacity,
                });
                this.show_rows();
            }
        };
        // None in the Colors popovers takes the fill, the line or the
        // shadow away, as None in their lists and the Shadow switch do; on
        // a tinted picture it takes the tint away and keeps the picture
        // (B-026).
        let none = |f: fn(&Self)| {
            let weak = Rc::downgrade(&this);
            move || {
                if let Some(this) = weak.upgrade() {
                    f(&this);
                }
            }
        };
        crate::color_popover::add_none(&stroke_colors, none(|this| this.stroke.set_selected(0)));
        crate::color_popover::add_none(&shadow_colors, none(|this| this.shadow.set_active(false)));
        let on = changed.clone();
        this.fill.connect_changed(move || on("Fill", Part::Fill));
        let on = changed.clone();
        this.frame_scale
            .connect_value_notify(move |_| on("Stroke", Part::Stroke));
        for row in [&this.stroke, &this.frame_style] {
            let on = changed.clone();
            row.connect_selected_notify(move |_| on("Stroke", Part::Stroke));
        }
        for row in [&this.start, &this.end] {
            let on = changed.clone();
            row.connect_changed(move || on("Stroke", Part::Stroke));
        }
        let weak = Rc::downgrade(&this);
        this.line_styles.connect_chosen(move |style| {
            if let Some(this) = weak.upgrade() {
                this.stroke.set_selected(stroke_index(style));
            }
        });
        let (weak, on) = (Rc::downgrade(&this), changed.clone());
        this.ready_strokes.connect_chosen(move |chosen| {
            let Some(this) = weak.upgrade() else { return };
            this.updating.set(true);
            match chosen {
                Some((style, width)) => {
                    this.stroke.set_selected(stroke_index(style));
                    this.stroke_width.set_value(width.to_pt());
                }
                None => this.stroke.set_selected(0),
            }
            this.updating.set(false);
            on("Stroke", Part::Stroke);
        });
        let (weak, on) = (Rc::downgrade(&this), changed.clone());
        this.ready_shadows.connect_chosen(move |chosen| {
            let Some(this) = weak.upgrade() else { return };
            this.updating.set(true);
            this.show_shadow(chosen);
            this.updating.set(false);
            on("Shadow", Part::Shadow);
        });
        let on = changed.clone();
        this.stroke_color
            .connect_rgba_notify(move |_| on("Stroke", Part::Stroke));
        let on = changed.clone();
        this.stroke_width
            .connect_value_notify(move |_| on("Stroke", Part::Stroke));
        let on = changed.clone();
        this.shadow
            .connect_active_notify(move |_| on("Shadow", Part::Shadow));
        let on = changed.clone();
        this.shadow_color
            .connect_rgba_notify(move |_| on("Shadow", Part::Shadow));
        let on = changed.clone();
        this.shadow_kind
            .connect_selected_notify(move |_| on("Shadow", Part::Shadow));
        for row in [
            &this.shadow_angle,
            &this.shadow_offset,
            &this.shadow_blur,
            &this.shadow_opacity,
            &this.shadow_perspective,
            &this.shadow_curvature,
        ] {
            let on = changed.clone();
            row.connect_value_notify(move |_| on("Shadow", Part::Shadow));
        }
        let on = changed.clone();
        this.reflection
            .connect_active_notify(move |_| on("Reflection", Part::Reflection));
        let on = changed.clone();
        this.reflection_opacity
            .connect_value_notify(move |_| on("Reflection", Part::Reflection));
        let on = changed;
        this.opacity
            .connect_value_notify(move |_| on("Opacity", Part::Opacity));
        this
    }

    /// The group, to put in the Inspector.
    pub fn group(&self) -> &compact::Group {
        &self.group
    }

    /// The line that the rows ask for.
    fn stroke_value(&self) -> Option<Stroke> {
        let selected = self.stroke.selected() as usize;
        let style = *STROKES.get(selected.checked_sub(1)?)?;
        Some(Stroke {
            style,
            start: self.start.value(),
            end: self.end.value(),
            ..Stroke::new(
                from_gdk(&self.stroke_color.rgba()),
                Length::from_pt(self.stroke_width.value()),
            )
        })
    }

    /// The picture frame that the rows ask for.
    fn frame_value(&self) -> Option<PictureFrame> {
        (self.stroke.selected() == PICTURE_FRAME).then(|| PictureFrame {
            style: FrameStyle::ALL
                .get(self.frame_style.selected() as usize)
                .copied()
                .unwrap_or_default(),
            scale: self.frame_scale.value().round().clamp(10.0, 400.0) as u16,
        })
    }

    /// The shadow that the rows ask for.
    fn shadow_value(&self) -> Option<ObjectShadow> {
        self.shadow.is_active().then(|| ObjectShadow {
            color: from_gdk(&self.shadow_color.rgba()),
            angle: (self.shadow_angle.value() * 100.0).round() as i32,
            offset: Length::from_pt(self.shadow_offset.value()),
            blur: Length::from_pt(self.shadow_blur.value()),
            opacity: self.shadow_opacity.value().round().clamp(0.0, 100.0) as u8,
            kind: match self.shadow_kind.selected() {
                1 => ShadowKind::Contact {
                    perspective: (self.shadow_perspective.value() * 100.0)
                        .round()
                        .clamp(0.0, 9000.0) as i32,
                },
                2 => ShadowKind::Curved {
                    curvature: self.shadow_curvature.value().round().clamp(-100.0, 100.0) as i32,
                },
                _ => ShadowKind::Drop,
            },
        })
    }

    /// Shows the rows that the choices of the others call for.
    fn show_rows(&self) {
        let framed = self.stroke.selected() == PICTURE_FRAME;
        let stroked = self.stroke.selected() > 0 && !framed;
        self.stroke_color_row.set_visible(stroked);
        self.stroke_width.set_visible(stroked);
        self.frame_style.set_visible(framed);
        self.frame_scale.set_visible(framed);
        let line = !self.fill.is_shown();
        self.start.row().set_visible(stroked && line);
        self.end.row().set_visible(stroked && line);
        self.line_styles.button().set_visible(line);
        self.ready_strokes.button().set_visible(!line);
        let shadow = self.shadow.is_active();
        for row in [
            self.shadow_angle.upcast_ref(),
            self.shadow_offset.upcast_ref(),
            self.shadow_blur.upcast_ref(),
            self.shadow_opacity.upcast_ref(),
            self.shadow_color_row.upcast_ref(),
        ] {
            row.set_visible(shadow);
        }
        let kind = self.shadow_kind.selected();
        self.shadow_kind.set_visible(shadow);
        self.shadow_perspective.set_visible(shadow && kind == 1);
        self.shadow_curvature.set_visible(shadow && kind == 2);
        self.reflection_opacity
            .set_visible(self.reflection.is_active());
        self.title_position.set_visible(self.title.is_active());
    }

    /// Shows a shadow, or none, in the rows.
    fn show_shadow(&self, chosen: Option<ObjectShadow>) {
        let shadow = chosen.unwrap_or_default();
        if self.shadow.is_active() != chosen.is_some() {
            self.shadow.set_active(chosen.is_some());
        }
        set_color(&self.shadow_color, shadow.color);
        set_spin(&self.shadow_angle, f64::from(shadow.angle) / 100.0);
        set_spin(&self.shadow_offset, shadow.offset.to_pt());
        set_spin(&self.shadow_blur, shadow.blur.to_pt());
        set_spin(&self.shadow_opacity, f64::from(shadow.opacity));
        let (kind, perspective, curvature) = match shadow.kind {
            ShadowKind::Drop => (0, 1000, -12),
            ShadowKind::Contact { perspective } => (1, perspective, -12),
            ShadowKind::Curved { curvature } => (2, 1000, curvature),
        };
        select(&self.shadow_kind, kind);
        set_spin(&self.shadow_perspective, f64::from(perspective) / 100.0);
        set_spin(&self.shadow_curvature, f64::from(curvature));
    }

    /// Shows the style of the selected objects, or hides the group when
    /// none is.
    pub fn show(&self, info: Option<&ObjectInfo>) {
        let Some(info) = info else {
            self.group.set_visible(false);
            return;
        };
        self.group.set_visible(true);
        self.group.set_sensitive(!info.object.locked);
        self.updating.set(true);
        let style: &GraphicStyle = &info.object.style;
        let line = is_line(&info.object.kind);
        self.fill.set_shown(!line);
        self.fill.show(style.fill.as_ref(), BLUE);
        let frame = style.frame.unwrap_or(PictureFrame::new(FrameStyle::Photo));
        let index = FrameStyle::ALL
            .iter()
            .position(|f| *f == frame.style)
            .unwrap_or(0);
        select(&self.frame_style, index as u32);
        set_spin(&self.frame_scale, f64::from(frame.scale));
        match style.stroke {
            _ if style.frame.is_some() && !line => select(&self.stroke, PICTURE_FRAME),
            Some(stroke) => {
                select(&self.stroke, stroke_index(stroke.style));
                self.line_styles.mark(stroke.style);
                set_color(&self.stroke_color, stroke.color);
                set_spin(&self.stroke_width, stroke.width.to_pt());
                self.start.set_value(stroke.start);
                self.end.set_value(stroke.end);
            }
            None => {
                select(&self.stroke, 0);
                set_color(&self.stroke_color, Rgba::BLACK);
                set_spin(&self.stroke_width, 1.0);
                self.start.set_value(LineEnd::None);
                self.end.set_value(LineEnd::None);
            }
        }
        self.show_shadow(style.shadow);
        if self.reflection.is_active() != style.reflection.is_some() {
            self.reflection.set_active(style.reflection.is_some());
        }
        set_spin(
            &self.reflection_opacity,
            f64::from(style.reflection.unwrap_or(GraphicStyle::REFLECTION)),
        );
        set_spin(&self.opacity, f64::from(style.opacity));
        let shown = |title| info.object.shown_caption(title).is_some();
        if self.title.is_active() != shown(true) {
            self.title.set_active(shown(true));
        }
        if self.caption.is_active() != shown(false) {
            self.caption.set_active(shown(false));
        }
        let below = info.object.captions.as_ref().is_some_and(|c| c.title_below);
        select(&self.title_position, u32::from(below));
        self.show_rows();
        self.updating.set(false);
    }
}

/// The part of the title and caption that a row sets (W122).
#[derive(Clone, Copy)]
enum CaptionPart {
    Title,
    Caption,
    Position,
}

/// The part of the style that a row sets.
#[derive(Clone, Copy)]
enum Part {
    Fill,
    Stroke,
    Shadow,
    Reflection,
    Opacity,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editing::{NewShape, TextEditor};

    /// AC-10 to AC-12 of docs/specs/B-124-shapes-and-lines.md.
    #[test]
    fn obj_35_obj_37_the_ready_choices_set_the_line_its_ends_and_the_shadow() {
        crate::with_gtk(|| {
            let document = desk_model::Document::new_word_processing();
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            let held = editor.clone();
            let pane = GraphicGroup::new(Rc::new(move || Some(held.clone())));
            let look = || editor.object_info().unwrap().object.style;
            let show = || pane.show(editor.object_info().as_ref());

            editor.insert_shape(NewShape::Rectangle);
            show();
            assert!(pane.ready_strokes.button().get_visible());
            assert!(!pane.line_styles.button().get_visible());
            let before = look();
            pane.ready_strokes.choose("Round Dots");
            let stroke = look().stroke.unwrap();
            assert_eq!(stroke.style, BorderStyle::RoundDots);
            assert_eq!(stroke.width, Length::from_points(4));
            assert_eq!(stroke.color, before.stroke.unwrap().color);
            // The pattern and the width are one step to undo.
            editor.undo();
            assert_eq!(look(), before);
            show();
            // A picture frame goes when a line is chosen.
            pane.stroke.set_selected(PICTURE_FRAME);
            assert!(look().frame.is_some());
            pane.ready_strokes.choose("Thick Line");
            assert_eq!(look().frame, None);
            assert_eq!(look().stroke.unwrap().width, Length::from_points(5));
            pane.ready_strokes.choose("No Stroke");
            assert_eq!(look().stroke, None);

            pane.ready_shadows.choose("Contact Shadow");
            assert!(matches!(
                look().shadow.unwrap().kind,
                ShadowKind::Contact { .. }
            ));
            pane.ready_shadows.choose("Shadow Below");
            let shadow = look().shadow.unwrap();
            assert_eq!((shadow.kind, shadow.angle), (ShadowKind::Drop, 27_000));
            assert!(pane.shadow.is_active());
            pane.ready_shadows.choose("No Shadow");
            assert_eq!(look().shadow, None);

            editor.insert_shape(NewShape::Line);
            show();
            assert!(!pane.ready_strokes.button().get_visible());
            pane.line_styles.choose("Long Dashes");
            pane.end.choose("Open Circle");
            pane.start.choose("Bar");
            let stroke = look().stroke.unwrap();
            assert_eq!(stroke.style, BorderStyle::LongDashed);
            assert_eq!(
                (stroke.start, stroke.end),
                (LineEnd::Bar, LineEnd::OpenCircle)
            );
        });
    }
}
