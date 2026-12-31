// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The ready choices beside a row of the Graphic group: a button that
//! opens lines, borders and shadows drawn as they look
//! (docs/specs/B-124-shapes-and-lines.md AC-10 to AC-12).

use std::cell::{Cell, RefCell};
use std::num::NonZeroU64;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::{
    BorderStyle, Fill, Frame, FrameStyle, GraphicStyle, Length, LineEnd, NodeId, Object,
    ObjectKind, ObjectShadow, ObjectStyleKind, PictureFrame, Rgba, ShadowKind, Shape, Stroke,
};
use gtk::cairo;

use crate::formatting::labelled;
use crate::i18n::{n_, tr};
use crate::rows;

thread_local! {
    /// What draws the choices, which every popover shares.
    static PAINTER: RefCell<Option<desk_render::Painter>> =
        RefCell::new(desk_render::Painter::new().ok());
}

/// The id of an object that is only drawn, and of no document.
pub(crate) const ID: NodeId = NodeId::from_nonzero(NonZeroU64::MIN);

/// Draws what a page draws.
pub(crate) fn paint(cr: &cairo::Context, list: &desk_render::DisplayList) {
    PAINTER.with_borrow_mut(|painter| {
        if let Some(painter) = painter {
            let _ = painter.paint(cr, list);
        }
    });
}

/// Draws a shape with a look, as the page draws it.
pub(crate) fn draw(cr: &cairo::Context, shape: Shape, frame: Frame, style: GraphicStyle) {
    let mut object = Object::new(ID, ObjectKind::Shape(shape), frame);
    object.style = style;
    let list = desk_render::DisplayList::of_object(&desk_layout::PlacedObject::alone(&object));
    cr.translate(frame.x.to_pt(), frame.y.to_pt());
    paint(cr, &list);
}

/// A picture of a line across `width` points, in the color of the text.
fn line_picture(width: i32, stroke: impl Fn(Rgba) -> Stroke + 'static) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(width)
        .content_height(20)
        .valign(gtk::Align::Center)
        .build();
    area.set_draw_func(move |area, cr, width, height| {
        let style = GraphicStyle {
            stroke: Some(stroke(crate::formatting::from_gdk(&area.color()))),
            ..GraphicStyle::default()
        };
        let (width, height) = (f64::from(width), f64::from(height));
        let frame = Frame::from_pt(8.0, height / 2.0, width - 16.0, 0.0);
        draw(cr, Shape::Line { rising: false }, frame, style);
    });
    area
}

/// The picture of a pattern.
fn pattern_picture(style: BorderStyle) -> gtk::DrawingArea {
    line_picture(110, move |color| Stroke {
        style,
        ..Stroke::new(color, Length::from_pt(2.5))
    })
}

/// The title of a popover, or of its first line.
pub(crate) fn heading(title: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(title)
        .xalign(0.0)
        .css_classes(["heading"])
        .build()
}

/// The button named `title`, and the empty box of its popover.
pub(crate) fn popover_button(title: &str) -> (gtk::MenuButton, gtk::Box) {
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .build();
    let button = gtk::MenuButton::builder()
        .icon_name("view-grid-symbolic")
        .popover(&gtk::Popover::builder().child(&content).build())
        .tooltip_text(title)
        .valign(gtk::Align::Center)
        .build();
    labelled(&button, title);
    (button, content)
}

/// What is done with a choice.
type OnChoose<T> = RefCell<Option<Rc<dyn Fn(T)>>>;

/// A button whose popover offers choices to click.
pub struct Ready<T> {
    button: gtk::MenuButton,
    choices: Vec<(T, gtk::Button, Option<gtk::Image>)>,
    on_choose: OnChoose<T>,
}

impl<T: Copy + PartialEq + 'static> Ready<T> {
    fn with_choices(
        button: gtk::MenuButton,
        choices: Vec<(T, gtk::Button, Option<gtk::Image>)>,
    ) -> Rc<Self> {
        let this = Rc::new(Self {
            button,
            choices,
            on_choose: RefCell::new(None),
        });
        for (value, choice, _) in &this.choices {
            let (weak, value) = (Rc::downgrade(&this), *value);
            choice.connect_clicked(move |_| {
                let Some(this) = weak.upgrade() else { return };
                this.button.popdown();
                let on_choose = this.on_choose.borrow().clone();
                if let Some(on_choose) = on_choose {
                    on_choose(value);
                }
            });
        }
        this
    }

    /// A list of choices, each with its picture and its name. The one in
    /// use has a check mark.
    pub fn list(title: &str, items: Vec<(T, String, gtk::DrawingArea)>) -> Rc<Self> {
        let (button, content) = popover_button(title);
        content.append(&heading(title));
        let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let choices = items
            .into_iter()
            .map(|(value, name, picture)| {
                let check = gtk::Image::from_icon_name("object-select-symbolic");
                let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                line.append(&picture);
                line.append(
                    &gtk::Label::builder()
                        .label(&name)
                        .xalign(0.0)
                        .hexpand(true)
                        .build(),
                );
                line.append(&check);
                let choice = gtk::Button::builder()
                    .child(&line)
                    .css_classes(["flat"])
                    .accessible_role(gtk::AccessibleRole::Radio)
                    .build();
                labelled(&choice, &name);
                rows.append(&choice);
                (value, choice, Some(check))
            })
            .collect();
        content.append(&rows);
        Self::with_choices(button, choices)
    }

    /// Pictures in rows of three, and under them the choice of nothing.
    pub fn grid(
        title: &str,
        items: Vec<(T, String, gtk::DrawingArea)>,
        none: (T, String),
    ) -> Rc<Self> {
        let (button, content) = popover_button(title);
        content.append(&heading(title));
        let grid = gtk::Grid::builder()
            .row_spacing(6)
            .column_spacing(6)
            .build();
        let mut choices = Vec::new();
        for (i, (value, name, picture)) in (0..).zip(items) {
            let choice = gtk::Button::builder()
                .child(&picture)
                .tooltip_text(&name)
                .css_classes(["flat"])
                .build();
            labelled(&choice, &name);
            grid.attach(&choice, i % 3, i / 3, 1, 1);
            choices.push((value, choice, None));
        }
        content.append(&grid);
        let choice = gtk::Button::builder()
            .label(&none.1)
            .css_classes(["flat"])
            .build();
        content.append(&choice);
        choices.push((none.0, choice, None));
        Self::with_choices(button, choices)
    }

    /// Pictures in rows of five, each over its name.
    fn named_grid(title: &str, items: Vec<(T, String, gtk::DrawingArea)>) -> Rc<Self> {
        let (button, content) = popover_button(title);
        content.append(&heading(title));
        let grid = gtk::Grid::builder().row_spacing(4).build();
        let mut choices = Vec::new();
        for (i, (value, name, picture)) in (0..).zip(items) {
            let both = gtk::Box::new(gtk::Orientation::Vertical, 2);
            both.append(&picture);
            both.append(
                &gtk::Label::builder()
                    .label(&name)
                    .css_classes(["caption"])
                    .build(),
            );
            let choice = gtk::Button::builder()
                .child(&both)
                .css_classes(["flat"])
                .build();
            labelled(&choice, &name);
            grid.attach(&choice, i % 5, i / 5, 1, 1);
            choices.push((value, choice, None));
        }
        content.append(&grid);
        Self::with_choices(button, choices)
    }

    /// Small samples in rows of `columns`, and a last button under them for
    /// what is not among them.
    pub fn samples(
        title: &str,
        columns: i32,
        items: Vec<(T, String, gtk::Widget)>,
        other: Option<&gtk::Button>,
    ) -> Rc<Self> {
        let (button, content) = popover_button(title);
        content.append(&heading(title));
        let grid = gtk::Grid::new();
        let mut choices = Vec::new();
        for (i, (value, name, sample)) in (0..).zip(items) {
            let choice = gtk::Button::builder()
                .child(&sample)
                .tooltip_text(&name)
                .css_classes(["flat"])
                .build();
            labelled(&choice, &name);
            grid.attach(&choice, i % columns, i / columns, 1, 1);
            choices.push((value, choice, None));
        }
        content.append(&grid);
        if let Some(other) = other {
            content.append(other);
            let button = button.downgrade();
            other.connect_clicked(move |_| {
                if let Some(button) = button.upgrade() {
                    button.popdown();
                }
            });
        }
        Self::with_choices(button, choices)
    }

    /// The button, for the end of a row.
    pub fn button(&self) -> &gtk::MenuButton {
        &self.button
    }

    /// Calls `f` with a choice when it is clicked.
    pub fn connect_chosen(&self, f: impl Fn(T) + 'static) {
        *self.on_choose.borrow_mut() = Some(Rc::new(f));
    }

    /// Clicks the choice of a name.
    #[cfg(test)]
    pub fn choose(&self, name: &str) {
        let named = |choice: &gtk::Button| {
            let label = choice.child().and_then(|c| c.first_child()?.next_sibling());
            let shown = label.and_downcast::<gtk::Label>().map(|l| l.label());
            let shown = shown.or_else(|| choice.label());
            shown.or_else(|| choice.tooltip_text()) == Some(name.into())
        };
        let found = self.choices.iter().find(|(_, choice, _)| named(choice));
        found.expect("a choice of that name").1.emit_clicked();
    }

    /// Marks the choice in use.
    pub fn mark(&self, current: T) {
        for (value, choice, check) in &self.choices {
            let on = *value == current;
            if let Some(check) = check {
                check.set_opacity(if on { 1.0 } else { 0.0 });
                let state = if on {
                    gtk::AccessibleTristate::True
                } else {
                    gtk::AccessibleTristate::False
                };
                choice.update_state(&[gtk::accessible::State::Checked(state)]);
            }
        }
    }
}

/// The patterns of a line (PS-1400).
pub fn line_styles() -> Rc<Ready<BorderStyle>> {
    let item = |s| (s, crate::effects::style_name(s), pattern_picture(s));
    Ready::list(
        &tr("Line Styles"),
        BorderStyle::ALL.into_iter().map(item).collect(),
    )
}

/// Draws each pattern beside its name in the open list of a row, whose
/// items are the patterns that `style` finds by place (PS-1400).
pub fn draw_patterns(row: &rows::ComboRow, style: impl Fn(u32) -> Option<BorderStyle> + 'static) {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let name = item.item().and_downcast::<gtk::StringObject>();
        let name = name.map(|n| n.string()).unwrap_or_default();
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        if let Some(style) = style(item.position()) {
            line.append(&pattern_picture(style));
        }
        line.append(&gtk::Label::builder().label(name).xalign(0.0).build());
        item.set_child(Some(&line));
    });
    factory.connect_unbind(|_, item| {
        if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
            item.set_child(gtk::Widget::NONE);
        }
    });
    row.set_list_factory(Some(&factory));
}

/// The borders of an object: a pattern and a width, or none (PS-1407).
pub fn strokes() -> Rc<Ready<Option<(BorderStyle, Length)>>> {
    let items = [
        (BorderStyle::Solid, 1.0, tr("Thin Line")),
        (BorderStyle::Solid, 2.5, tr("Medium Line")),
        (BorderStyle::Solid, 5.0, tr("Thick Line")),
        (BorderStyle::LongDashed, 2.5, tr("Long Dashes")),
        (BorderStyle::RoundDots, 4.0, tr("Round Dots")),
        (
            BorderStyle::Artistic(desk_model::Brush::DryBrush),
            5.0,
            tr("Dry Brush"),
        ),
    ];
    let item = |(style, width, name)| {
        let width = Length::from_pt(width);
        let area = picture(move |color| GraphicStyle {
            stroke: Some(Stroke {
                style,
                ..Stroke::new(color, width)
            }),
            ..GraphicStyle::default()
        });
        (Some((style, width)), name, area)
    };
    Ready::grid(
        &tr("Ready Strokes"),
        items.into_iter().map(item).collect(),
        (None, tr("No Stroke")),
    )
}

/// The shadows of an object, or none (PS-1408).
pub fn shadows() -> Rc<Ready<Option<ObjectShadow>>> {
    let drop = |angle: i32, offset: i32, blur: i32| ObjectShadow {
        angle: angle * 100,
        offset: Length::from_points(offset),
        blur: Length::from_points(blur),
        ..ObjectShadow::default()
    };
    let items = [
        (drop(315, 5, 4), tr("Shadow at the Bottom Right")),
        (drop(270, 5, 8), tr("Shadow Below")),
        (drop(225, 5, 4), tr("Shadow at the Bottom Left")),
        (drop(315, 0, 10), tr("Shadow All Around")),
        (
            ObjectShadow {
                // As small as the others, and straight down: this kind has
                // no angle to change.
                kind: ShadowKind::CONTACT,
                angle: 27_000,
                ..ObjectShadow::default()
            },
            tr("Contact Shadow"),
        ),
        (drop(315, 9, 1), tr("Sharp Shadow")),
    ];
    let item = |(shadow, name)| {
        let area = picture(move |_| GraphicStyle {
            fill: Some(Fill::Color(Rgba::rgb(0x35, 0x84, 0xe4))),
            shadow: Some(shadow),
            ..GraphicStyle::default()
        });
        (Some(shadow), name, area)
    };
    Ready::grid(
        &tr("Ready Shadows"),
        items.into_iter().map(item).collect(),
        (None, tr("No Shadow")),
    )
}

/// The picture of a rectangle with a look, from the color of the text.
fn picture(look: impl Fn(Rgba) -> GraphicStyle + 'static) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(62)
        .content_height(46)
        .build();
    area.set_draw_func(move |area, cr, width, height| {
        let frame = Frame::from_pt(10.0, 8.0, f64::from(width) - 20.0, f64::from(height) - 18.0);
        let color = crate::formatting::from_gdk(&area.color());
        draw(cr, Shape::Rectangle, frame, look(color));
    });
    area
}

/// The picture of a fill, with a thin outline so that white, or none,
/// shows.
pub(crate) fn sample(fill: Option<Fill>, width: i32, height: i32) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(width)
        .content_height(height)
        .build();
    area.set_draw_func(move |area, cr, width, height| {
        let outline = Rgba {
            a: 64,
            ..crate::formatting::from_gdk(&area.color())
        };
        let style = GraphicStyle {
            fill: fill.clone(),
            stroke: Some(Stroke::new(outline, Length::from_pt(1.0))),
            ..GraphicStyle::default()
        };
        let frame = Frame::from_pt(0.5, 0.5, f64::from(width) - 1.0, f64::from(height) - 1.0);
        let radius = Length::from_pt(3.0);
        draw(cr, Shape::RoundedRectangle { radius }, frame, style);
    });
    area
}

/// The picture of a frame of the library around a small landscape, at half
/// its size.
fn frame_picture(style: FrameStyle) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(62)
        .content_height(48)
        .build();
    area.set_draw_func(move |_, cr, width, height| {
        cr.scale(0.5, 0.5);
        let picture_frame = PictureFrame::new(style);
        let around = 2.0 * (4.0 + picture_frame.width().to_pt() / 2.0);
        let (w, h) = (
            2.0 * f64::from(width) - 2.0 * around,
            2.0 * f64::from(height) - 2.0 * around,
        );
        let _ = cr.save();
        cr.translate(around, around);
        landscape(cr, w, h);
        let _ = cr.restore();
        let look = GraphicStyle {
            frame: Some(picture_frame),
            ..GraphicStyle::default()
        };
        draw(
            cr,
            Shape::Rectangle,
            Frame::from_pt(around, around, w, h),
            look,
        );
    });
    area
}

/// The picture of an object style on a small object of its kind: a line, a
/// landscape for a picture and a movie, or a rectangle.
pub(crate) fn style_picture(kind: ObjectStyleKind, look: GraphicStyle) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(42)
        .content_height(34)
        .overflow(gtk::Overflow::Hidden)
        .build();
    area.set_draw_func(move |area, cr, width, height| {
        // A frame and a shadow are too big for so small an object.
        let (scale, room) = match (look.frame, look.shadow) {
            (Some(frame), _) => (0.4, frame.width().to_pt()),
            (None, Some(_)) => (0.5, 3.0),
            _ => (1.0, 0.0),
        };
        cr.scale(scale, scale);
        let edge = room + 4.0 / scale;
        let frame = Frame::from_pt(
            edge,
            edge,
            f64::from(width) / scale - 2.0 * edge,
            f64::from(height) / scale - 2.0 * edge - look.reflection.map_or(0.0, |_| 6.0),
        );
        let radius = Length::from_pt(4.0);
        let (shape, mut look) = match kind {
            ObjectStyleKind::Line => (Shape::Line { rising: true }, look.clone()),
            ObjectStyleKind::Shape => (Shape::RoundedRectangle { radius }, look.clone()),
            _ => (Shape::Rectangle, look.clone()),
        };
        let seen = matches!(kind, ObjectStyleKind::Image | ObjectStyleKind::Movie);
        if seen {
            look.fill = Some(Fill::Color(SKY));
        } else if look.fill.is_none() && look.stroke.is_none() && look.frame.is_none() {
            // As a plain text box: a faint outline shows where it is.
            look.stroke = Some(Stroke {
                style: BorderStyle::Dashed,
                ..Stroke::new(
                    Rgba {
                        a: 110,
                        ..crate::formatting::from_gdk(&area.color())
                    },
                    Length::from_pt(1.0),
                )
            });
        }
        let _ = cr.save();
        draw(cr, shape, frame, look);
        let _ = cr.restore();
        if seen {
            cr.translate(edge + 0.5, edge + 0.5);
            landscape(cr, frame.width.to_pt() - 1.0, frame.height.to_pt() - 1.0);
        }
    });
    area
}

/// The color of the sky of [`landscape`].
const SKY: Rgba = Rgba::rgb(0xb8, 0xd6, 0xf2);

/// A sky with its sun over two hills, as wide as `w` and as high as `h`.
fn landscape(cr: &cairo::Context, w: f64, h: f64) {
    cr.rectangle(0.0, 0.0, w, h);
    cr.clip();
    let part = |c: u8| f64::from(c) / 255.0;
    cr.set_source_rgb(part(SKY.r), part(SKY.g), part(SKY.b));
    let _ = cr.paint();
    cr.arc(w * 0.74, h * 0.3, h * 0.13, 0.0, std::f64::consts::TAU);
    cr.set_source_rgb(0.98, 0.87, 0.5);
    let _ = cr.fill();
    for (top, bend, (r, g, b)) in [
        (0.72, -0.35, (0.47, 0.65, 0.49)),
        (0.88, -0.2, (0.33, 0.54, 0.41)),
    ] {
        cr.move_to(0.0, h * top);
        cr.curve_to(
            w * 0.35,
            h * (top + bend),
            w * 0.6,
            h * (top - bend / 2.0),
            w,
            h * (top + bend / 2.0),
        );
        cr.line_to(w, h);
        cr.line_to(0.0, h);
        cr.set_source_rgb(r, g, b);
        let _ = cr.fill();
    }
}

/// A row that shows the name of what is chosen, and the button of the
/// others (PS-1409, PS-1420).
pub struct ChoiceRow<T> {
    row: rows::ActionRow,
    label: gtk::Label,
    ready: Rc<Ready<T>>,
    name: fn(T) -> String,
    value: Cell<T>,
    /// Whether the selected objects do not share the choice.
    different: Cell<bool>,
}

impl<T: Copy + PartialEq + 'static> ChoiceRow<T> {
    fn with_ready(title: &str, ready: Rc<Ready<T>>, name: fn(T) -> String, value: T) -> Rc<Self> {
        let label = gtk::Label::builder().css_classes(["dim-label"]).build();
        let row = rows::ActionRow::builder().title(title).build();
        row.add_suffix(&label);
        row.add_suffix(ready.button());
        let this = Rc::new(Self {
            row,
            label,
            ready,
            name,
            value: Cell::new(value),
            different: Cell::new(false),
        });
        this.set_value(value);
        this
    }

    /// The row, to put in a group.
    pub fn row(&self) -> &rows::ActionRow {
        &self.row
    }

    /// What is chosen.
    pub fn value(&self) -> T {
        self.value.get()
    }

    /// Clicks the choice of a name.
    #[cfg(test)]
    pub fn choose(&self, name: &str) {
        self.ready.choose(name);
    }

    /// Shows a choice.
    pub fn set_value(&self, value: T) {
        self.value.set(value);
        self.different.set(false);
        self.label.set_label(&(self.name)(value));
        self.ready.mark(value);
    }

    /// Says that the selected objects do not share the choice, until one
    /// is shown again.
    pub fn set_different(&self) {
        self.different.set(true);
        self.label.set_label(&tr("Different Values"));
    }

    /// Calls `f` when another is chosen.
    pub fn connect_changed(self: &Rc<Self>, f: impl Fn() + 'static) {
        let weak = Rc::downgrade(self);
        self.ready.connect_chosen(move |value| {
            let Some(this) = weak.upgrade() else { return };
            if this.different.get() || this.value() != value {
                this.set_value(value);
                f();
            }
        });
    }
}

/// The row of an end of a line, titled `title`. Its pictures have the end
/// that the row sets at the right of a line, as the start of one is told
/// apart by the title alone.
pub fn end_row(title: &str) -> Rc<ChoiceRow<LineEnd>> {
    let item = |end| {
        let area = line_picture(76, move |color| Stroke {
            end,
            ..Stroke::new(color, Length::from_pt(2.0))
        });
        (end, line_end_name(end), area)
    };
    let ends = Ready::list(title, LineEnd::ALL.into_iter().map(item).collect());
    ChoiceRow::with_ready(title, ends, line_end_name, LineEnd::None)
}

/// The row of the picture frame of an object (OBJ-36).
pub fn frame_row() -> Rc<ChoiceRow<FrameStyle>> {
    let item = |style| (style, frame_style_name(style), frame_picture(style));
    let frames = Ready::named_grid(
        &tr("Frames"),
        FrameStyle::ALL.into_iter().map(item).collect(),
    );
    ChoiceRow::with_ready(&tr("Frame"), frames, frame_style_name, FrameStyle::Photo)
}

/// The name of a picture frame of the library.
fn frame_style_name(style: FrameStyle) -> String {
    match style {
        FrameStyle::Photo => tr("Photo"),
        FrameStyle::Gallery => tr("Gallery"),
        FrameStyle::Classic => tr("Classic"),
        FrameStyle::Metal => tr("Metal"),
        FrameStyle::Tape => tr("Tape"),
        FrameStyle::Thin => tr("Thin"),
        FrameStyle::Double => tr("Double"),
        FrameStyle::Oak => tr("Oak"),
        FrameStyle::Walnut => tr("Walnut"),
        FrameStyle::Linen => tr("Linen"),
        FrameStyle::Stamp => tr("Stamp"),
        FrameStyle::Corners => tr("Corners"),
        FrameStyle::Film => tr("Film"),
        FrameStyle::Rounded => tr("Rounded"),
    }
}

/// The name of an end of a line, to translate.
pub(crate) fn line_end_title(end: LineEnd) -> &'static str {
    match end {
        LineEnd::None => n_("None"),
        LineEnd::Arrow => n_("Arrow"),
        LineEnd::Circle => n_("Circle"),
        LineEnd::Diamond => n_("Diamond"),
        LineEnd::OpenArrow => n_("Open Arrow"),
        LineEnd::NotchedArrow => n_("Notched Arrow"),
        LineEnd::Square => n_("Square"),
        LineEnd::OpenSquare => n_("Open Square"),
        LineEnd::OpenCircle => n_("Open Circle"),
        LineEnd::ReversedArrow => n_("Reversed Arrow"),
        LineEnd::Bar => n_("Crossbar"),
    }
}

fn line_end_name(end: LineEnd) -> String {
    tr(line_end_title(end))
}
