// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Graphic inspector of Pages, for the selected objects (OBJ-09,
//! OBJ-10, OBJ-11, OBJ-12): what fills them, the line around them and at
//! the ends of a line, their shadow and reflection and how opaque they
//! are.

use crate::rows::{self, SliderRow};
use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::{
    BorderStyle, Fill, FrameStyle, GraphicStyle, Length, LineEnd, ObjectKind, ObjectShadow,
    PictureFrame, Rgba, ShadowKind, Stroke,
};

use crate::editing::ObjectInfo;
use crate::fill_rows::{DIFFERENT, FillRows, Kind, color_row, combo, say_different, spin};
use crate::formatting::{EditorOf, from_gdk, to_gdk};
use crate::i18n::tr;
use crate::inspector::Context;
use crate::ready::{ChoiceRow, Ready, end_row, frame_row};

/// The styles of a line, after "None" in its list: the plain ones and
/// the artistic ones (B-044).
const STROKES: [BorderStyle; 10] = BorderStyle::ALL;

/// Where Picture Frame is in the list of the line, after its styles.
const PICTURE_FRAME: u32 = STROKES.len() as u32 + 1;

/// Where a style is in the list of the line.
fn stroke_index(style: BorderStyle) -> u32 {
    STROKES.iter().position(|s| *s == style).unwrap_or(0) as u32 + 1
}

/// The color a fill or a line starts with when it is turned on.
const BLUE: Rgba = Rgba::rgb(0x46, 0x82, 0xb4);

/// The Graphic group of the Inspector.
pub struct GraphicGroup {
    group: rows::Group,
    fill: Rc<FillRows>,
    stroke: rows::ComboRow,
    stroke_color: gtk::ColorDialogButton,
    stroke_color_row: rows::ActionRow,
    stroke_width: rows::SpinRow,
    /// The picture frame, which the Stroke list offers after the lines
    /// (OBJ-36).
    frame_style: Rc<ChoiceRow<FrameStyle>>,
    frame_scale: Rc<SliderRow>,
    start: Rc<ChoiceRow<LineEnd>>,
    end: Rc<ChoiceRow<LineEnd>>,
    /// The ready ones beside the rows: the patterns for a line, and the
    /// borders for another object.
    line_styles: Rc<Ready<BorderStyle>>,
    ready_strokes: Rc<Ready<Option<(BorderStyle, Length)>>>,
    ready_shadows: Rc<Ready<Option<ObjectShadow>>>,
    shadow: rows::SwitchRow,
    /// Drop, contact or curved, as in Pages 15.4 (B-098), with the angle
    /// a contact shadow is seen from and how far a curved one bends.
    shadow_kind: rows::ComboRow,
    shadow_perspective: rows::SpinRow,
    shadow_curvature: rows::SpinRow,
    shadow_color: gtk::ColorDialogButton,
    shadow_color_row: rows::ActionRow,
    shadow_angle: rows::SpinRow,
    shadow_offset: rows::SpinRow,
    shadow_blur: rows::SpinRow,
    shadow_opacity: rows::SpinRow,
    reflection: rows::SwitchRow,
    reflection_opacity: Rc<SliderRow>,
    opacity: Rc<SliderRow>,
    /// The title above or below the object, and its caption (W122).
    title: rows::SwitchRow,
    title_position: rows::ComboRow,
    caption: rows::SwitchRow,
    /// The rows of the selected objects that show Different Values.
    differs: Cell<Differs>,
    /// Whether lines alone are selected.
    lines: Cell<bool>,
    updating: Cell<bool>,
    editor: EditorOf,
}

/// The rows whose own rows wait while the selected objects differ.
#[derive(Clone, Copy, Default)]
struct Differs {
    stroke: bool,
    shadow: bool,
    shadow_kind: bool,
    reflection: bool,
    title: bool,
}

/// Sets a part of the style of an object, `true` for a line, to that of
/// the rows.
type SetPart = fn(&mut GraphicStyle, &GraphicStyle, bool);

/// Changes something that an object has by that of the rows.
fn with<T>(own: &mut Option<T>, rows: Option<T>, set: fn(&mut T, T)) {
    if let (Some(own), Some(rows)) = (own, rows) {
        set(own, rows);
    }
}

/// Gives an object the line or the frame that the Stroke list asks for. A
/// line that the object has keeps its color, its width and its ends.
fn set_stroke(style: &mut GraphicStyle, rows: &GraphicStyle, line: bool) {
    // A line has no frame; the line of another object stays, for when its
    // frame goes.
    style.frame = rows.frame.filter(|_| !line);
    if rows.frame.is_some() {
        return;
    }
    style.stroke = rows.stroke.map(|new| match style.stroke {
        Some(own) => Stroke {
            style: new.style,
            ..own
        },
        None if line => new,
        None => Stroke {
            start: LineEnd::None,
            end: LineEnd::None,
            ..new
        },
    });
}

/// The first of some values, and whether another is different.
fn first<T: PartialEq>(mut values: impl Iterator<Item = T>) -> (Option<T>, bool) {
    let first = values.next();
    let differs = values.any(|v| Some(v) != first);
    (first, differs)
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

/// Shows a color in the button of a row, or that the objects have different
/// ones.
fn show_color(row: &rows::ActionRow, button: &gtk::ColorDialogButton, color: Rgba, differs: bool) {
    say_different(row, differs);
    if differs {
        button.set_rgba(&DIFFERENT);
    } else {
        set_color(button, color);
    }
}

/// Shows a value in a row, when it shows another.
fn set_spin(row: &rows::SpinRow, value: f64) {
    if (row.value() - value).abs() > 0.001 {
        row.set_value(value);
    }
}

/// Chooses an item of a list, when it has another.
fn select(row: &rows::ComboRow, index: u32) {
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
        let frame_style = frame_row();
        let percent = |title: String, least: f64, most: f64| {
            SliderRow::written(&title, least, most, rows::PERCENT)
        };
        let frame_scale = percent(tr("Frame Thickness"), 10.0, 400.0);
        let (stroke_color_row, stroke_color, stroke_colors) = color_row(&tr("Stroke Color"));
        let stroke_width = spin(&tr("Stroke Width"), 0.5, 100.0, 0.5);
        stroke_width.set_digits(1);
        stroke_width.set_unit(rows::Unit::Points, &tr("Points"));
        let line_styles = crate::ready::line_styles();
        let ready_strokes = crate::ready::strokes();
        stroke.add_suffix(line_styles.button());
        stroke.add_suffix(ready_strokes.button());
        let start = end_row(&tr("Start of the Line"));
        let end = end_row(&tr("End of the Line"));
        let shadow = rows::SwitchRow::builder().title(tr("Shadow")).build();
        let ready_shadows = crate::ready::shadows();
        shadow.add_suffix(ready_shadows.button());
        let shadow_kind = combo(
            &tr("Shadow Kind"),
            &[tr("Drop Shadow"), tr("Contact Shadow"), tr("Curved Shadow")],
        );
        let shadow_perspective = spin(&tr("Shadow Perspective"), 0.0, 90.0, 1.0);
        shadow_perspective.set_unit(rows::Unit::Degrees, &tr("Degrees"));
        let shadow_curvature = spin(&tr("Shadow Curvature"), -100.0, 100.0, 1.0);
        shadow_curvature.set_unit(rows::Unit::Percent, &tr("Percent"));
        let (shadow_color_row, shadow_color, shadow_colors) = color_row(&tr("Shadow Color"));
        let shadow_angle = spin(&tr("Shadow Angle"), 0.0, 359.0, 1.0);
        shadow_angle.set_unit(rows::Unit::Degrees, &tr("Degrees, counterclockwise"));
        let shadow_offset = spin(&tr("Shadow Offset"), 0.0, 100.0, 1.0);
        shadow_offset.set_unit(rows::Unit::Points, &tr("Points"));
        let shadow_blur = spin(&tr("Shadow Blur"), 0.0, 100.0, 1.0);
        shadow_blur.set_unit(rows::Unit::Points, &tr("Points"));
        let shadow_opacity = spin(&tr("Shadow Opacity"), 0.0, 100.0, 1.0);
        shadow_opacity.set_unit(rows::Unit::Percent, &tr("Percent"));
        // A reflection below the object, as in Pages (OBJ-38).
        let reflection = rows::SwitchRow::builder().title(tr("Reflection")).build();
        let reflection_opacity = percent(tr("Reflection Opacity"), 0.0, 100.0);
        let opacity = percent(tr("Opacity"), 0.0, 100.0);
        // A title and a caption of its own, as in Pages 15.4 (W122).
        let title = rows::SwitchRow::builder().title(tr("Title")).build();
        let title_position = combo(&tr("Title Position"), &[tr("Top"), tr("Bottom")]);
        let caption = rows::SwitchRow::builder().title(tr("Caption")).build();
        let group = rows::Group::builder().title(tr("Graphic")).build();
        for row in fill.rows() {
            group.add(row);
        }
        for row in [
            &stroke as &dyn rows::Row,
            &stroke_color_row,
            &stroke_width,
            frame_style.row(),
            frame_scale.row(),
            start.row(),
            end.row(),
            &shadow,
            &shadow_kind,
            &shadow_perspective,
            &shadow_curvature,
            &shadow_color_row,
            &shadow_angle,
            &shadow_offset,
            &shadow_blur,
            &shadow_opacity,
            &reflection,
            reflection_opacity.row(),
            opacity.row(),
            &title,
            &title_position,
            &caption,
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
            differs: Cell::default(),
            lines: Cell::new(false),
            updating: Cell::new(false),
            editor: editor.clone(),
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

        // Every row sets the part of the style that it shows, and leaves
        // each object the rest of its own.
        let changed = {
            let weak = Rc::downgrade(&this);
            move |name: &'static str, set: SetPart| {
                let Some(this) = weak.upgrade() else { return };
                if this.updating.get() {
                    return;
                }
                let Some(editor) = editor() else { return };
                let rows = GraphicStyle {
                    fill: this.fill.value(),
                    stroke: this.stroke_value(),
                    frame: this.frame_value(),
                    shadow: this.shadow_value(),
                    reflection: this
                        .reflection
                        .is_active()
                        .then(|| this.reflection_opacity.value() as u8),
                    opacity: this.opacity.value() as u8,
                };
                if let Some(shadow) = rows.shadow {
                    editor.keep_shadow(shadow);
                }
                editor.style_objects(name, move |style, line| set(style, &rows, line));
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
        this.fill.connect_changed(move || {
            on("Fill", |style, rows, line| {
                if !line {
                    style.fill.clone_from(&rows.fill);
                }
            });
        });
        let on = changed.clone();
        this.stroke
            .connect_selected_notify(move |_| on("Stroke", set_stroke));
        let on = changed.clone();
        this.frame_style.connect_changed(move || {
            on("Stroke", |style, rows, _| {
                with(&mut style.frame, rows.frame, |f, to| f.style = to.style);
            });
        });
        let on = changed.clone();
        this.frame_scale.connect_changed(move |_| {
            on("Stroke", |style, rows, _| {
                with(&mut style.frame, rows.frame, |f, to| f.scale = to.scale);
            });
        });
        let on = changed.clone();
        this.start.connect_changed(move || {
            on("Stroke", |style, rows, _| {
                with(&mut style.stroke, rows.stroke, |s, to| s.start = to.start);
            });
        });
        let on = changed.clone();
        this.end.connect_changed(move || {
            on("Stroke", |style, rows, _| {
                with(&mut style.stroke, rows.stroke, |s, to| s.end = to.end);
            });
        });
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
            on("Stroke", |style, rows, line| {
                set_stroke(style, rows, line);
                with(&mut style.stroke, rows.stroke, |s, to| s.width = to.width);
            });
        });
        let (weak, on) = (Rc::downgrade(&this), changed.clone());
        this.ready_shadows.connect_chosen(move |chosen| {
            let Some(this) = weak.upgrade() else { return };
            this.updating.set(true);
            this.show_shadow(chosen);
            this.updating.set(false);
            on("Shadow", |style, rows, _| style.shadow = rows.shadow);
        });
        let on = changed.clone();
        this.stroke_color.connect_rgba_notify(move |_| {
            on("Stroke", |style, rows, _| {
                with(&mut style.stroke, rows.stroke, |s, to| s.color = to.color);
            });
        });
        let on = changed.clone();
        this.stroke_width.connect_value_notify(move |_| {
            on("Stroke", |style, rows, _| {
                with(&mut style.stroke, rows.stroke, |s, to| s.width = to.width);
            });
        });
        let on = changed.clone();
        this.shadow.connect_active_notify(move |_| {
            on("Shadow", |style, rows, _| {
                style.shadow = rows.shadow.map(|new| style.shadow.unwrap_or(new));
            });
        });
        let on = changed.clone();
        this.shadow_color.connect_rgba_notify(move |_| {
            on("Shadow", |style, rows, _| {
                with(&mut style.shadow, rows.shadow, |s, to| s.color = to.color);
            });
        });
        let on = changed.clone();
        let weak = Rc::downgrade(&this);
        this.shadow_kind.connect_selected_notify(move |_| {
            let Some(this) = weak.upgrade().filter(|this| !this.updating.get()) else {
                return;
            };
            // Another kind has the values it last had in the document, as in
            // Pages (D-171).
            if let (Some(to), Some(editor)) = (this.shadow_value(), (this.editor)()) {
                this.updating.set(true);
                this.show_shadow(Some(ObjectShadow {
                    color: to.color,
                    ..editor.kept_shadow(to.kind)
                }));
                this.updating.set(false);
            }
            on("Shadow", |style, rows, _| {
                with(&mut style.shadow, rows.shadow, |s, to| {
                    *s = ObjectShadow {
                        color: s.color,
                        ..to
                    };
                });
            });
        });
        let shadow_rows: [(&rows::SpinRow, SetPart); 6] = [
            (&this.shadow_angle, |style, rows, _| {
                with(&mut style.shadow, rows.shadow, |s, to| s.angle = to.angle);
            }),
            (&this.shadow_offset, |style, rows, _| {
                with(&mut style.shadow, rows.shadow, |s, to| s.offset = to.offset);
            }),
            (&this.shadow_blur, |style, rows, _| {
                with(&mut style.shadow, rows.shadow, |s, to| s.blur = to.blur);
            }),
            (&this.shadow_opacity, |style, rows, _| {
                with(&mut style.shadow, rows.shadow, |s, to| {
                    s.opacity = to.opacity;
                });
            }),
            (&this.shadow_perspective, |style, rows, _| {
                with(&mut style.shadow, rows.shadow, |s, to| s.kind = to.kind);
            }),
            (&this.shadow_curvature, |style, rows, _| {
                with(&mut style.shadow, rows.shadow, |s, to| s.kind = to.kind);
            }),
        ];
        for (row, set) in shadow_rows {
            let on = changed.clone();
            row.connect_value_notify(move |_| on("Shadow", set));
        }
        let on = changed.clone();
        this.reflection.connect_active_notify(move |_| {
            on("Reflection", |style, rows, _| {
                style.reflection = rows.reflection.map(|new| style.reflection.unwrap_or(new));
            });
        });
        let on = changed.clone();
        this.reflection_opacity.connect_changed(move |_| {
            on("Reflection", |style, rows, _| {
                with(&mut style.reflection, rows.reflection, |r, to| *r = to);
            });
        });
        let on = changed;
        this.opacity.connect_changed(move |_| {
            on("Opacity", |style, rows, _| style.opacity = rows.opacity);
        });
        this
    }

    /// The group, to put in the Inspector.
    pub fn group(&self) -> &rows::Group {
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
            style: self.frame_style.value(),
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
        // The rows under one that shows Different Values wait for a value
        // of all the objects.
        let differs = self.differs.get();
        let framed = self.stroke.selected() == PICTURE_FRAME && !differs.stroke;
        let stroked = self.stroke.selected() > 0 && !framed && !differs.stroke;
        self.stroke_color_row.set_visible(stroked);
        self.stroke_width.set_visible(stroked);
        self.frame_style.row().set_visible(framed);
        self.frame_scale.set_visible(framed);
        let line = self.lines.get();
        self.start.row().set_visible(stroked && line);
        self.end.row().set_visible(stroked && line);
        self.line_styles.button().set_visible(line);
        self.ready_strokes.button().set_visible(!line);
        let shadow = self.shadow.is_active() && !differs.shadow;
        self.shadow_color_row.set_visible(shadow);
        for row in [&self.shadow_offset, &self.shadow_opacity] {
            row.set_visible(shadow);
        }
        let kind = self.shadow_kind.selected();
        self.shadow_kind.set_visible(shadow);
        let shadow = shadow && !differs.shadow_kind;
        // Each kind has the controls it has in Pages.
        self.shadow_angle.set_visible(shadow && kind != 1);
        self.shadow_blur.set_visible(shadow && kind != 2);
        self.shadow_perspective.set_visible(shadow && kind == 1);
        self.shadow_curvature.set_visible(shadow && kind == 2);
        self.reflection_opacity
            .set_visible(self.reflection.is_active() && !differs.reflection);
        self.title_position
            .set_visible(self.title.is_active() && !differs.title);
    }

    /// Shows a shadow, or none, in the rows.
    fn show_shadow(&self, chosen: Option<ObjectShadow>) {
        let shadow = chosen
            .or_else(|| Some((self.editor)()?.last_shadow()))
            .unwrap_or(ObjectShadow::of_kind(ShadowKind::Drop));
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
        self.group.set_sensitive(!info.all_locked);
        self.updating.set(true);
        let objects = &info.objects;
        let styles = || objects.iter().map(|o| &o.style);
        let lines = objects.iter().all(|o| is_line(&o.kind));
        self.lines.set(lines);
        // Only a shape and a text box have a Fill, as in Pages (PS-0494,
        // PS-2525); with an image among them, none (PS-3193).
        let alike = Context::of_different(objects.iter()).is_none();
        let filled = matches!(
            info.object.kind,
            ObjectKind::Shape(_) | ObjectKind::TextBox(_)
        );
        self.fill.set_shown(!lines && alike && filled);
        let fills = objects.iter().filter(|o| !is_line(&o.kind));
        let (fill, fills_differ) = first(fills.clone().map(|o| &o.style.fill));
        self.fill.show(fill.and_then(Option::as_ref), BLUE);
        let colors = fills
            .clone()
            .all(|o| matches!(o.style.fill, Some(Fill::Color(_))));
        self.fill
            .set_different(fills_differ && !colors, fills_differ && colors);

        let mut differs = Differs::default();
        let kinds = objects.iter().map(|o| match o.style.stroke {
            _ if o.style.frame.is_some() && !is_line(&o.kind) => PICTURE_FRAME,
            Some(stroke) => stroke_index(stroke.style),
            None => 0,
        });
        let (kind, stroke_differs) = first(kinds);
        differs.stroke = stroke_differs;
        select(&self.stroke, kind.unwrap_or(0));
        self.stroke.set_different(stroke_differs);
        let frames = || styles().filter_map(|s| s.frame);
        let (frame, _) = first(frames());
        let frame = frame.unwrap_or(PictureFrame::new(FrameStyle::Photo));
        self.frame_style.set_value(frame.style);
        if first(frames().map(|f| f.style)).1 {
            self.frame_style.set_different();
        }
        let shared = !first(frames().map(|f| f.scale)).1;
        self.frame_scale.show_shared(f64::from(frame.scale), shared);
        let strokes = || styles().filter_map(|s| s.stroke);
        let stroke = strokes()
            .next()
            .unwrap_or(Stroke::new(Rgba::BLACK, Length::from_points(1)));
        self.line_styles.mark(stroke.style);
        let colors_differ = first(strokes().map(|s| s.color)).1 && !stroke_differs;
        show_color(
            &self.stroke_color_row,
            &self.stroke_color,
            stroke.color,
            colors_differ,
        );
        set_spin(&self.stroke_width, stroke.width.to_pt());
        self.stroke_width
            .set_different(first(strokes().map(|s| s.width)).1);
        self.start.set_value(stroke.start);
        if first(strokes().map(|s| s.start)).1 {
            self.start.set_different();
        }
        self.end.set_value(stroke.end);
        if first(strokes().map(|s| s.end)).1 {
            self.end.set_different();
        }

        let shadows = || styles().filter_map(|s| s.shadow);
        differs.shadow = first(styles().map(|s| s.shadow.is_some())).1;
        self.show_shadow(shadows().next());
        self.shadow.set_different(differs.shadow);
        differs.shadow_kind = first(shadows().map(|s| std::mem::discriminant(&s.kind))).1;
        self.shadow_kind.set_different(differs.shadow_kind);
        let colors_differ = first(shadows().map(|s| s.color)).1 && !differs.shadow;
        show_color(
            &self.shadow_color_row,
            &self.shadow_color,
            from_gdk(&self.shadow_color.rgba()),
            colors_differ,
        );
        let bends = first(shadows().map(|s| s.kind)).1;
        for (row, different) in [
            (&self.shadow_angle, first(shadows().map(|s| s.angle)).1),
            (&self.shadow_offset, first(shadows().map(|s| s.offset)).1),
            (&self.shadow_blur, first(shadows().map(|s| s.blur)).1),
            (&self.shadow_opacity, first(shadows().map(|s| s.opacity)).1),
            (&self.shadow_perspective, bends),
            (&self.shadow_curvature, bends),
        ] {
            row.set_different(different);
        }

        let reflections = || styles().filter_map(|s| s.reflection);
        differs.reflection = first(styles().map(|s| s.reflection.is_some())).1;
        let reflection = reflections().next();
        self.reflection.set_active(reflection.is_some());
        self.reflection.set_different(differs.reflection);
        let shown = reflection.unwrap_or(GraphicStyle::REFLECTION);
        let shared = !first(reflections()).1;
        self.reflection_opacity
            .show_shared(f64::from(shown), shared);
        let (opacity, opacity_differs) = first(styles().map(|s| s.opacity));
        let opacity = f64::from(opacity.unwrap_or(100));
        self.opacity.show_shared(opacity, !opacity_differs);

        let shown = |title: bool| {
            let shown = objects
                .iter()
                .map(move |o| o.shown_caption(title).is_some());
            first(shown)
        };
        let (title, title_differs) = shown(true);
        self.title.set_active(title == Some(true));
        self.title.set_different(title_differs);
        differs.title = title_differs;
        let (caption, caption_differs) = shown(false);
        self.caption.set_active(caption == Some(true));
        self.caption.set_different(caption_differs);
        let below = objects
            .iter()
            .map(|o| o.captions.as_ref().is_some_and(|c| c.title_below));
        let (below, position_differs) = first(below);
        select(&self.title_position, u32::from(below == Some(true)));
        self.title_position.set_different(position_differs);
        self.differs.set(differs);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editing::{NewShape, TextEditor};

    /// AC-10 to AC-12 and AC-16 of docs/specs/B-124-shapes-and-lines.md.
    #[test]
    fn obj_35_obj_36_obj_37_the_ready_choices_set_the_line_the_frame_and_the_shadow() {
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
            // The frame chosen is around the object, as thick as it was.
            pane.stroke.set_selected(PICTURE_FRAME);
            pane.frame_scale.slide(150.0);
            for (name, style) in [("Oak", FrameStyle::Oak), ("Film", FrameStyle::Film)] {
                pane.frame_style.choose(name);
                assert_eq!(look().frame, Some(PictureFrame { style, scale: 150 }));
            }
            // It goes when a line is chosen.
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

    /// AC-58 of docs/specs/B-124-shapes-and-lines.md.
    #[test]
    fn obj_37_each_kind_of_shadow_starts_from_its_values_and_has_its_rows() {
        crate::with_gtk(|| {
            let document = desk_model::Document::new_page_layout();
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            let held = editor.clone();
            let pane = GraphicGroup::new(Rc::new(move || Some(held.clone())));
            editor.insert_shape(NewShape::Rectangle);
            let red = Rgba::rgb(200, 0, 0);
            pane.show(editor.object_info().as_ref());
            pane.shadow.set_active(true);
            editor.style_objects("Shadow", |style, _| {
                style.shadow.as_mut().unwrap().color = red;
            });
            let points = Length::from_points;
            // The kind, its offset, blur and opacity, and whether the blur
            // and the angle show.
            for (kind, offset, blur, opacity, blurs, turns) in [
                (0, 2, 5, 50, true, true),
                (1, 0, 28, 75, true, false),
                (2, 1, 5, 100, false, true),
            ] {
                pane.show(editor.object_info().as_ref());
                pane.shadow_kind.set_selected(kind);
                pane.show(editor.object_info().as_ref());
                let shadow = editor.object_info().unwrap().objects[0].style.shadow;
                let shadow = shadow.unwrap();
                assert_eq!(
                    (shadow.offset, shadow.blur, shadow.opacity, shadow.angle),
                    (points(offset), points(blur), opacity, 27_000),
                    "{kind}"
                );
                assert_eq!(shadow.color, red);
                assert_eq!(pane.shadow_blur.get_visible(), blurs, "{kind}");
                assert_eq!(pane.shadow_angle.get_visible(), turns, "{kind}");
                assert!(pane.shadow_offset.get_visible());
            }
            editor.undo();
            let shadow = || {
                let info = editor.object_info().unwrap();
                info.objects[0].style.shadow
            };
            assert_eq!(shadow().unwrap().kind, ShadowKind::CONTACT);
            // Each kind keeps the values last chosen for it in the document,
            // through another kind, No Shadow and another shape.
            let show = || pane.show(editor.object_info().as_ref());
            show();
            pane.shadow_kind.set_selected(0);
            show();
            pane.shadow_offset.set_value(10.0);
            show();
            pane.shadow_blur.set_value(20.0);
            show();
            let kept = shadow();
            pane.shadow_kind.set_selected(1);
            show();
            assert_eq!(shadow().unwrap().blur, points(28));
            pane.shadow_kind.set_selected(0);
            show();
            assert_eq!(shadow(), kept);
            pane.shadow.set_active(false);
            show();
            assert_eq!(shadow(), None);
            editor.insert_shape(NewShape::Star);
            show();
            pane.shadow.set_active(true);
            assert_eq!(shadow(), kept);
        });
    }

    /// AC-45 to AC-47 of docs/specs/B-124-shapes-and-lines.md.
    #[test]
    fn obj_35_obj_37_w125_objects_with_different_values_say_so_and_take_one_alone() {
        crate::with_gtk(|| {
            let document = desk_model::Document::new_page_layout();
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            let held = editor.clone();
            let pane = GraphicGroup::new(Rc::new(move || Some(held.clone())));
            let show = || pane.show(editor.object_info().as_ref());
            let red = Rgba::rgb(200, 0, 0);
            let shadow = ObjectShadow::default();
            let stroke = |color, points| Stroke::new(color, Length::from_points(points));

            editor.insert_shape(NewShape::Rectangle);
            let first = editor.selected_objects()[0];
            editor.style_objects("Look", |style, _| {
                style.fill = Some(Fill::Color(red));
                style.stroke = Some(stroke(red, 2));
                style.shadow = Some(shadow);
                style.opacity = 40;
            });
            editor.insert_shape(NewShape::Ellipse);
            let second = editor.selected_objects()[0];
            editor.style_objects("Look", |style, _| {
                style.fill = Some(Fill::Color(BLUE));
                style.stroke = Some(stroke(BLUE, 5));
                style.shadow = None;
            });
            let both = vec![first, second];
            editor.select_objects(both.clone());
            show();
            let looks = || {
                let info = editor.object_info().unwrap();
                let [a, b] = &info.objects[..] else { panic!() };
                (a.style.clone(), b.style.clone())
            };
            // Both have a color and a line, of different colors and widths.
            assert!(pane.fill.kind() == Kind::Color && pane.stroke.get_visible());
            assert_eq!(pane.stroke_color.rgba(), DIFFERENT);
            assert!(pane.stroke_color_row.is_visible());
            assert!(!pane.stroke_width.get_visible() && pane.opacity.text() == "");
            // One of them has a shadow, whose rows wait.
            assert!(!pane.shadow.get_visible() && !pane.shadow_angle.is_visible());

            // Another kind of fill starts from the color of the first.
            pane.fill.select(Kind::Gradient);
            let from = |style: &GraphicStyle| match style.fill {
                Some(Fill::Gradient { from, .. }) => from,
                _ => panic!("{:?}", style.fill),
            };
            assert_eq!((from(&looks().0), from(&looks().1)), (red, red));
            editor.undo();
            editor.select_objects(both.clone());
            show();

            // A width goes to both, which keep their colors, also when it
            // is that of the first.
            pane.stroke_width.type_different("2");
            let (a, b) = looks();
            assert_eq!(a.stroke, Some(stroke(red, 2)));
            assert_eq!(b.stroke, Some(stroke(BLUE, 2)));
            show();
            assert!(pane.stroke_width.get_visible());
            pane.opacity.type_text("nothing");
            assert_eq!(looks().0.opacity, 40);
            // The value of the first is a new one of the other.
            pane.opacity.type_text("40");
            assert_eq!((looks().0.opacity, looks().1.opacity), (40, 40));
            pane.opacity.type_text("250");
            assert_eq!((looks().0.opacity, looks().1.opacity), (100, 100));

            // On gives a shadow to the one without, in one step to undo.
            pane.shadow.choose_different(1);
            assert_eq!(looks().1.shadow, Some(shadow));
            assert_eq!(looks().0.shadow, Some(shadow));
            show();
            assert!(pane.shadow.get_visible() && pane.shadow_angle.is_visible());
            editor.undo();
            assert_eq!(looks().1.shadow, None);
            editor.select_objects(both.clone());
            show();
            pane.shadow.choose_different(2);
            assert_eq!(looks().0.shadow, None);

            // A line gone from one of them is another kind.
            editor.select_objects(vec![second]);
            editor.style_objects("Look", |style, _| style.stroke = None);
            editor.select_objects(both.clone());
            show();
            assert!(!pane.stroke.get_visible() && !pane.stroke_width.is_visible());
            pane.stroke
                .choose_different(1 + stroke_index(BorderStyle::Dashed));
            let (a, b) = looks();
            let style = BorderStyle::Dashed;
            assert_eq!(
                a.stroke,
                Some(Stroke {
                    style,
                    ..stroke(red, 2)
                })
            );
            assert_eq!(
                b.stroke,
                Some(Stroke {
                    style,
                    ..stroke(red, 2)
                })
            );

            // A line with a shape leaves the shape its rows.
            let fill_shown = || pane.fill.rows()[0].lines()[0].is_visible();
            editor.insert_shape(NewShape::Line);
            let line = editor.selected_objects()[0];
            editor.select_objects(vec![line, first]);
            show();
            assert!(fill_shown() && !pane.start.row().is_visible());
            editor.select_objects(vec![line]);
            show();
            assert!(!fill_shown());

            // Only a shape and a text box have a Fill (AC-5 of
            // docs/specs/B-233-inspector-panes.md).
            let picture = crate::bullet_pictures::default_picture().unwrap();
            editor.insert_picture_at(picture, None);
            show();
            assert!(!fill_shown());
            // A new text box is edited at once: select it as an object.
            editor.insert_shape(NewShape::TextBox);
            let Some(desk_model::Story::TextBox(text_box)) = editor.story() else {
                panic!("the new text box is not being edited");
            };
            editor.select_objects(vec![text_box]);
            show();
            assert!(fill_shown());
        });
    }

    /// B-261, the survey of Pages (PS-0456 to PS-0458, PS-0483, PS-1413,
    /// PS-1575, PS-1576): the title and its place, the caption, the opacity
    /// and the reflection of each kind of object.
    #[test]
    fn b261_each_object_has_a_title_a_caption_and_its_effects() {
        crate::with_gtk(|| {
            let document = desk_model::Document::new_word_processing();
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            let held = editor.clone();
            let pane = GraphicGroup::new(Rc::new(move || Some(held.clone())));
            let picture = || {
                let picture = crate::bullet_pictures::default_picture().unwrap();
                editor.insert_picture_at(picture, None);
            };
            let kinds: [(&str, &dyn Fn()); 4] = [
                ("shape", &|| editor.insert_shape(NewShape::Star)),
                ("text box", &|| editor.insert_shape(NewShape::TextBox)),
                ("line", &|| editor.insert_shape(NewShape::Line)),
                ("image", &picture),
            ];
            for (kind, insert) in kinds {
                insert();
                // A new text box is typed in.
                editor.leave_story(None);
                let id = editor.document().objects().iter().last().unwrap().id;
                editor.select_objects(vec![id]);
                let now = || {
                    let info = editor.object_info();
                    pane.show(info.as_ref());
                    info.unwrap().object
                };
                now();
                assert!(!pane.title_position.is_visible(), "{kind}");
                pane.title.set_active(true);
                let captions = now().captions.unwrap();
                assert!(captions.title.shown && !captions.title_below, "{kind}");
                assert!(pane.title_position.is_visible(), "{kind}");
                pane.title_position.set_selected(1);
                assert!(now().captions.unwrap().title_below, "{kind}");
                pane.caption.set_active(true);
                assert!(now().captions.unwrap().caption.shown, "{kind}");
                pane.title.set_active(false);
                assert!(!now().captions.unwrap().title.shown, "{kind}");
                assert!(!pane.title_position.is_visible(), "{kind}");
                pane.opacity.slide(40.0);
                assert_eq!(now().style.opacity, 40, "{kind}");
                pane.reflection.set_active(true);
                now();
                pane.reflection_opacity.slide(70.0);
                assert_eq!(now().style.reflection, Some(70), "{kind}");
                pane.reflection.set_active(false);
                assert_eq!(now().style.reflection, None, "{kind}");
            }
        });
    }
}
