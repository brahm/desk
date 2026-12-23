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
    BorderStyle, Fill, Frame, GraphicStyle, Length, LineEnd, NodeId, Object, ObjectKind,
    ObjectShadow, Rgba, ShadowKind, Shape, Stroke,
};
use gtk::cairo;

use crate::compact;
use crate::formatting::labelled;
use crate::i18n::tr;

thread_local! {
    /// What draws the choices, which every popover shares.
    static PAINTER: RefCell<Option<desk_render::Painter>> =
        RefCell::new(desk_render::Painter::new().ok());
}

/// Draws a shape with a look, as the page draws it.
fn draw(cr: &cairo::Context, shape: Shape, frame: Frame, style: GraphicStyle) {
    let mut object = Object::new(
        NodeId::from_nonzero(NonZeroU64::MIN),
        ObjectKind::Shape(shape),
        frame,
    );
    object.style = style;
    let list = desk_render::DisplayList::of_object(&desk_layout::PlacedObject::alone(&object));
    cr.translate(frame.x.to_pt(), frame.y.to_pt());
    PAINTER.with_borrow_mut(|painter| {
        if let Some(painter) = painter {
            let _ = painter.paint(cr, &list);
        }
    });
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
        .css_classes(["flat"])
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
pub fn draw_patterns(
    row: &compact::ComboRow,
    style: impl Fn(u32) -> Option<BorderStyle> + 'static,
) {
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
                kind: ShadowKind::Contact { perspective: 1000 },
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

/// The row of an end of a line: its name, and the button of the others
/// (PS-1420).
pub struct EndRow {
    row: compact::ActionRow,
    name: gtk::Label,
    ends: Rc<Ready<LineEnd>>,
    value: Cell<LineEnd>,
}

impl EndRow {
    /// The row titled `title`, whose pictures have the end that the row
    /// sets at the right of a line, as the start of one is told apart by
    /// the title alone.
    pub fn new(title: &str) -> Rc<Self> {
        let item = |end| {
            let area = line_picture(76, move |color| Stroke {
                end,
                ..Stroke::new(color, Length::from_pt(2.0))
            });
            (end, line_end_name(end), area)
        };
        let ends = Ready::list(title, LineEnd::ALL.into_iter().map(item).collect());
        let name = gtk::Label::builder().css_classes(["dim-label"]).build();
        let row = compact::ActionRow::builder().title(title).build();
        row.add_suffix(&name);
        row.add_suffix(ends.button());
        let this = Rc::new(Self {
            row,
            name,
            ends,
            value: Cell::default(),
        });
        this.set_value(LineEnd::None);
        this
    }

    /// The row, to put in a group.
    pub fn row(&self) -> &compact::ActionRow {
        &self.row
    }

    /// The end chosen.
    pub fn value(&self) -> LineEnd {
        self.value.get()
    }

    /// Clicks the end of a name.
    #[cfg(test)]
    pub fn choose(&self, name: &str) {
        self.ends.choose(name);
    }

    /// Shows an end.
    pub fn set_value(&self, end: LineEnd) {
        self.value.set(end);
        self.name.set_label(&line_end_name(end));
        self.ends.mark(end);
    }

    /// Calls `f` when another end is chosen.
    pub fn connect_changed(self: &Rc<Self>, f: impl Fn() + 'static) {
        let weak = Rc::downgrade(self);
        self.ends.connect_chosen(move |end| {
            let Some(this) = weak.upgrade() else { return };
            if this.value() != end {
                this.set_value(end);
                f();
            }
        });
    }
}

/// The name of an end of a line.
fn line_end_name(end: LineEnd) -> String {
    match end {
        LineEnd::None => tr("None"),
        LineEnd::Arrow => tr("Arrow"),
        LineEnd::Circle => tr("Circle"),
        LineEnd::Diamond => tr("Diamond"),
        LineEnd::OpenArrow => tr("Open Arrow"),
        LineEnd::NotchedArrow => tr("Notched Arrow"),
        LineEnd::Square => tr("Square"),
        LineEnd::OpenSquare => tr("Open Square"),
        LineEnd::OpenCircle => tr("Open Circle"),
        LineEnd::ReversedArrow => tr("Reversed Arrow"),
        LineEnd::Bar => tr("Bar"),
    }
}
