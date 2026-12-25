// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Arrange tab of the Inspector, for the selected objects of the three
//! apps (B-124, OBJ-23, OBJ-29, OBJ-33, OBJ-34, OBJ-17): their order, their
//! groups and their lock; where they are, how big, how far they are turned
//! and whether they are flipped; and how the text goes around them.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::{Anchor, ConnectionKind, Frame, Gallery, Length, ObjectKind, Wrap, bounding_box};

use crate::editing::ObjectInfo;
use crate::formatting::{EditorOf, labelled};
use crate::i18n::{n_, tr, trc};
use crate::inspector::Context;
use crate::preferences::Units;
use crate::rows::{self, NumberRow, Unit};
use crate::tab_stops;

/// The wraps, in the order of the list.
const WRAPS: [Wrap; 8] = [
    Wrap::Automatic,
    Wrap::Both,
    Wrap::Largest,
    Wrap::Left,
    Wrap::Right,
    Wrap::AboveAndBelow,
    Wrap::Through,
    Wrap::Behind,
];

/// The largest position or size of an object, in points.
const LARGEST: f64 = 10_000.0;

/// The largest offset of a connection line that Pages 16.0 takes, in points.
const LARGEST_OFFSET: f64 = 32_000.0;

/// The choices of Placement, with one for objects that differ.
fn placements(different: bool) -> Vec<String> {
    let mut names = vec![tr("Stay on Page"), tr("Move with Text")];
    if different {
        names.push(tr("Different Values"));
    }
    names
}

/// The document that the objects are in, for what it makes of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Around {
    /// A document with a body: the text goes around an object, or takes it.
    Body,
    /// Pages of page layout, where the text of a box goes around an object.
    Boxes,
    /// A slide or a sheet, whose text goes around nothing.
    Nothing,
}

/// The groups of the Arrange tab.
pub struct ArrangePane {
    arrange: adw::PreferencesGroup,
    order: adw::ActionRow,
    align: adw::ActionRow,
    grouping: adw::ActionRow,
    locked: adw::SwitchRow,
    metrics: adw::PreferencesGroup,
    /// Which way a connection line goes, and how far it keeps from what it
    /// joins (OBJ-31).
    connection_group: adw::PreferencesGroup,
    connection: adw::ToggleGroup,
    offsets: [Rc<NumberRow>; 2],
    /// The top left corner of the box that holds the object as it is
    /// turned (OBJ-29).
    x: Rc<NumberRow>,
    y: Rc<NumberRow>,
    width: Rc<NumberRow>,
    height: Rc<NumberRow>,
    /// Where a line starts and ends on the page, in place of its box.
    ends: [adw::SpinRow; 4],
    proportions: adw::SwitchRow,
    /// In place of the switch while the objects differ.
    different_proportions: adw::ComboRow,
    /// Sets a picture to the size it was made at (OBJ-33).
    original_size: adw::ActionRow,
    rotation: Rc<NumberRow>,
    flip: adw::ActionRow,
    wrap_group: adw::PreferencesGroup,
    /// Whether the object is in the line of the text (OBJ-01).
    placement: adw::ComboRow,
    inline: adw::SwitchRow,
    wrap: adw::ComboRow,
    /// Whether the text goes around the outline of the object rather
    /// than its box (OBJ-17).
    tight: adw::SwitchRow,
    /// How opaque a pixel of a picture must be, in percent, for the text
    /// that wraps tightly to go around it (OBJ-17).
    threshold: adw::SpinRow,
    margin: adw::SpinRow,
    link: adw::PreferencesGroup,
    link_row: adw::ActionRow,
    /// The title and the caption of a group, which has no Style tab for
    /// them (W122).
    captions: adw::PreferencesGroup,
    title: adw::SwitchRow,
    title_position: adw::ComboRow,
    caption: adw::SwitchRow,
    units: Cell<Units>,
    updating: Cell<bool>,
}

/// The ways of a connection line, in the order of their buttons, with the
/// names of these.
const CONNECTIONS: [(ConnectionKind, &str, &str); 3] = [
    (ConnectionKind::Straight, "straight", n_("Straight")),
    (ConnectionKind::Curved, "curved", n_("Curved")),
    (
        ConnectionKind::Corner { down: false },
        "corner",
        n_("Corner"),
    ),
];

/// What a row of the Metrics group sets.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Metric {
    X,
    Y,
    Width,
    Height,
}

/// A point of a frame, from its top left corner as if it were not turned,
/// on the page, as `desk_layout::PlacedObject::to_page` puts it.
fn frame_to_page(frame: (f64, f64, f64, f64), rotation: i32, p: (f64, f64)) -> (f64, f64) {
    let (x, y, w, h) = frame;
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (sin, cos) = (f64::from(rotation) / 100.0).to_radians().sin_cos();
    let (dx, dy) = (p.0 - w / 2.0, p.1 - h / 2.0);
    (cx + dx * cos + dy * sin, cy - dx * sin + dy * cos)
}

/// The frame on the page that a row asks for, from an object's frame on
/// the page and its rotation, with the other side keeping the proportions
/// when they are constrained.
fn metric_frame(
    frame: (f64, f64, f64, f64),
    rotation: i32,
    metric: Metric,
    points: f64,
    keep: bool,
) -> Frame {
    let (mut x, mut y, mut w, mut h) = frame;
    // X and Y place the box that holds the turned object.
    let (bx, by, _, _) = bounding_box(frame, rotation);
    match metric {
        Metric::X => x += points - bx,
        Metric::Y => y += points - by,
        Metric::Width => {
            if keep && w > 0.0 {
                h *= points / w;
            }
            w = points;
        }
        Metric::Height => {
            if keep && h > 0.0 {
                w *= points / h;
            }
            h = points;
        }
    }
    Frame::from_pt(x, y, w, h)
}

/// The width or the height that a gallery takes for one typed in: no less
/// than its least size.
fn gallery_points(
    (_, _, w, h): (f64, f64, f64, f64),
    metric: Metric,
    points: f64,
    keep: bool,
) -> f64 {
    let (least_w, least_h) = Gallery::LEAST;
    let kept = keep && w > 0.0 && h > 0.0;
    match metric {
        Metric::X | Metric::Y => points,
        Metric::Width if kept => points.max(least_w).max(least_h * w / h),
        Metric::Width => points.max(least_w),
        Metric::Height if kept => points.max(least_h).max(least_w * h / w),
        Metric::Height => points.max(least_h),
    }
}

/// The size of a picture as it was made, at 72 pixels to the inch, from
/// the top left corner of its frame on the page, as Original Size sets
/// it (OBJ-33). `None` when the object is no picture.
pub(crate) fn picture_original_size(
    object: &desk_model::Object,
    frame: (f64, f64, f64, f64),
) -> Option<Frame> {
    let ObjectKind::Image(picture) = &object.kind else {
        return None;
    };
    let (w, h) = (f64::from(picture.width()), f64::from(picture.height()));
    Some(Frame::from_pt(frame.0, frame.1, w, h))
}

/// The start and the end of a line or a connection line on the page, with
/// its flips and its rotation, or `None` when the object is neither.
pub(crate) fn line_ends(
    object: &desk_model::Object,
    frame: (f64, f64, f64, f64),
) -> Option<((f64, f64), (f64, f64))> {
    let (_, _, w, h) = frame;
    let (start, end) = match &object.kind {
        ObjectKind::Shape(desk_model::Shape::Connection(line)) => {
            let (start, end) = line.ends_in(w, h);
            let flipped = |(x, y): (f64, f64)| {
                (
                    if object.flip_horizontal { w - x } else { x },
                    if object.flip_vertical { h - y } else { y },
                )
            };
            (flipped(start), flipped(end))
        }
        _ => object.line_ends_in(w, h)?,
    };
    Some((
        frame_to_page(frame, object.rotation, start),
        frame_to_page(frame, object.rotation, end),
    ))
}

/// Makes a line go from `start` to `end` on the page, keeping how far it
/// is turned and which end has which arrow: the start stays the start,
/// as in Pages, even when it lies right of the end (OBJ-29).
pub(crate) fn set_line_ends(object: &mut desk_model::Object, start: (f64, f64), end: (f64, f64)) {
    let (sin, cos) = (f64::from(object.rotation) / 100.0).to_radians().sin_cos();
    let (dx, dy) = (end.0 - start.0, end.1 - start.1);
    // In the axes of the frame, which turn with it.
    let (fx, fy) = (dx * cos - dy * sin, dx * sin + dy * cos);
    let (w, h) = (fx.abs(), fy.abs());
    let (cx, cy) = ((start.0 + end.0) / 2.0, (start.1 + end.1) / 2.0);
    object.set_line_direction(fx, fy);
    object.frame = Frame::from_pt(cx - w / 2.0, cy - h / 2.0, w, h);
}

impl ArrangePane {
    /// The pane for the editor of a window, with the popover of the link of
    /// the text for that of an object (W102).
    pub fn new(editor: EditorOf, units: Units, link_popover: &gtk::Popover) -> Rc<Self> {
        let group = |title: &str| adw::PreferencesGroup::builder().title(title).build();
        let switch = |title: &str| adw::SwitchRow::builder().title(title).build();
        let combo = |title: &str, names: &[String]| {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            adw::ComboRow::builder()
                .title(title)
                .model(&gtk::StringList::new(&names))
                .build()
        };

        let arrange = group(&tr("Arrange"));
        let order = rows::buttons(
            &tr("Order"),
            &[
                ("desk-front-symbolic", "win.bring-to-front"),
                ("go-up-symbolic", "win.bring-forward"),
                ("go-down-symbolic", "win.send-backward"),
                ("desk-back-symbolic", "win.send-to-back"),
            ],
        );
        let more = gtk::MenuButton::builder()
            .icon_name("view-more-symbolic")
            .menu_model(&crate::window::arrange_menu())
            .tooltip_text(tr("Align, Distribute and Flip"))
            .valign(gtk::Align::Center)
            .build();
        labelled(&more, &tr("Align, Distribute and Flip"));
        let align = adw::ActionRow::builder()
            .title(tr("Align, Distribute and Flip"))
            .activatable_widget(&more)
            .build();
        align.add_suffix(&more);
        let grouping = rows::buttons(
            &trc("inspector title", "Group"),
            &[
                ("desk-group-symbolic", "win.group"),
                ("desk-ungroup-symbolic", "win.ungroup"),
            ],
        );
        let locked = switch(&tr("Locked"));
        locked.set_tooltip_text(Some(&tr("Cannot be moved, resized or deleted")));
        for row in [&order, &align, &grouping] {
            arrange.add(row);
        }
        arrange.add(&locked);

        let connection_group = group(&tr("Connection"));
        let connection = adw::ToggleGroup::builder()
            .valign(gtk::Align::Center)
            .homogeneous(false)
            .can_shrink(false)
            .build();
        for (_, name, label) in CONNECTIONS {
            let label = tr(label);
            connection.add(
                adw::Toggle::builder()
                    .name(name)
                    .label(&label)
                    .tooltip(&label)
                    .build(),
            );
        }
        let connection_row = adw::ActionRow::builder().title(tr("Connection")).build();
        connection_row.add_suffix(&connection);
        connection_group.add(&connection_row);
        let offsets = [tr("Start Offset"), tr("End Offset")].map(|title| {
            let row = NumberRow::new(&title, 0.0, LARGEST_OFFSET);
            row.set_unit(Unit::Points, &tr("Points from the object the line joins"));
            row.add_to(&connection_group);
            row
        });

        let metrics = group(&tr("Metrics"));
        let x = NumberRow::new(&tr("X"), -LARGEST, LARGEST);
        let y = NumberRow::new(&tr("Y"), -LARGEST, LARGEST);
        let width = NumberRow::new(&tr("Width"), 0.0, LARGEST);
        let height = NumberRow::new(&tr("Height"), 0.0, LARGEST);
        let ends = [tr("Start X"), tr("Start Y"), tr("End X"), tr("End Y")]
            .map(|title| crate::spin_row(&title, -LARGEST, LARGEST));
        let proportions = switch(&tr("Constrain Proportions"));
        let different_proportions = combo(
            &tr("Constrain Proportions"),
            &[tr("Different Values"), tr("On"), tr("Off")],
        );
        let original_size = adw::ActionRow::builder()
            .title(tr("Original Size"))
            .subtitle(tr("The size it was made at"))
            .activatable(true)
            .build();
        let rotation = NumberRow::new(&tr("Rotate"), 0.0, 359.0);
        rotation.set_unit(Unit::Degrees, &tr("Degrees, counterclockwise"));
        rotation.spin().set_wrap(true);
        let flip = rows::buttons(
            &tr("Flip"),
            &[
                ("object-flip-horizontal-symbolic", "win.flip-horizontal"),
                ("object-flip-vertical-symbolic", "win.flip-vertical"),
            ],
        );
        for row in [&x, &y, &width, &height] {
            row.add_to(&metrics);
        }
        for row in &ends {
            metrics.add(row);
        }
        metrics.add(&proportions);
        metrics.add(&different_proportions);
        metrics.add(&original_size);
        rotation.add_to(&metrics);
        metrics.add(&flip);

        let wrap_group = group(&tr("Wrap"));
        let placement = combo(&tr("Placement"), &placements(false));
        let inline = switch(&tr("Inline with Text"));
        inline.set_tooltip_text(Some(&tr("Moves with the text, as a character")));
        let wrap = combo(
            &tr("Wrap"),
            &[
                tr("Automatic"),
                tr("Both Sides"),
                tr("Largest Side"),
                tr("Left Side"),
                tr("Right Side"),
                tr("Above and Below"),
                tr("In Front of the Text"),
                tr("Behind the Text"),
            ],
        );
        let tight = switch(&tr("Tight"));
        tight.set_tooltip_text(Some(&tr(
            "Around the outline of a shape or the opaque part of a picture",
        )));
        let threshold = crate::spin_row(&tr("Alpha"), 0.0, 100.0);
        rows::set_unit(
            &threshold,
            Unit::Percent,
            &tr("How opaque the picture must be for the text to go around it, in percent"),
        );
        let margin = crate::spin_row(&tr("Extra Space"), 0.0, 1584.0);
        wrap_group.add(&placement);
        wrap_group.add(&inline);
        wrap_group.add(&wrap);
        wrap_group.add(&tight);
        wrap_group.add(&threshold);
        wrap_group.add(&margin);

        let link = group(&tr("Link"));
        let link_button = gtk::MenuButton::builder()
            .icon_name("desk-link-symbolic")
            .tooltip_text(tr("Link"))
            .valign(gtk::Align::Center)
            .build();
        labelled(&link_button, &tr("Link"));
        crate::formatting::share_popover(&link_button, link_popover);
        let link_row = adw::ActionRow::builder()
            .title(tr("Link"))
            .subtitle(tr("Where a click on the object goes"))
            .activatable_widget(&link_button)
            .build();
        link_row.add_suffix(&link_button);
        link.add(&link_row);

        let captions = group(&tr("Title and Caption"));
        let title = switch(&tr("Title"));
        let title_position = combo(&tr("Title Position"), &[tr("Top"), tr("Bottom")]);
        let caption = switch(&tr("Caption"));
        captions.add(&title);
        captions.add(&title_position);
        captions.add(&caption);

        let this = Rc::new(Self {
            arrange,
            order,
            align,
            grouping,
            locked,
            metrics,
            connection_group,
            connection,
            offsets,
            x,
            y,
            width,
            height,
            ends,
            proportions,
            different_proportions,
            original_size,
            rotation,
            flip,
            wrap_group,
            placement,
            inline,
            wrap,
            tight,
            threshold,
            margin,
            link,
            link_row,
            captions,
            title,
            title_position,
            caption,
            units: Cell::new(units),
            updating: Cell::new(false),
        });
        this.set_units(units);
        this.show(None, Context::Text, Around::Nothing);
        this.connect_metrics(&editor);
        this.connect_wrap(&editor);
        this.on_switch(&this.locked, &editor, |editor, on| editor.lock_objects(on));
        this.on_switch(&this.title, &editor, |editor, on| {
            editor.show_captions(true, on);
        });
        this.on_switch(&this.caption, &editor, |editor, on| {
            editor.show_captions(false, on);
        });
        this.on_choice(&this.title_position, &editor, |editor, chosen| {
            editor.set_titles_below(chosen == 1);
        });
        this
    }

    /// Calls `f` with the editor when the user turns a switch.
    fn on_switch(
        self: &Rc<Self>,
        row: &adw::SwitchRow,
        editor: &EditorOf,
        f: impl Fn(&crate::editing::TextEditor, bool) + 'static,
    ) {
        let (weak, editor) = (Rc::downgrade(self), editor.clone());
        row.connect_active_notify(move |row| {
            if weak.upgrade().is_some_and(|this| !this.updating.get())
                && let Some(editor) = editor()
            {
                f(&editor, row.is_active());
            }
        });
    }

    /// Calls `f` with the editor when the user chooses from a list.
    fn on_choice(
        self: &Rc<Self>,
        row: &adw::ComboRow,
        editor: &EditorOf,
        f: impl Fn(&crate::editing::TextEditor, u32) + 'static,
    ) {
        let (weak, editor) = (Rc::downgrade(self), editor.clone());
        row.connect_selected_notify(move |row| {
            if weak.upgrade().is_some_and(|this| !this.updating.get())
                && let Some(editor) = editor()
            {
                f(&editor, row.selected());
            }
        });
    }

    /// Calls `f` with the editor when the user sets a number.
    fn on_value(
        self: &Rc<Self>,
        row: &adw::SpinRow,
        editor: &EditorOf,
        f: impl Fn(&Self, &crate::editing::TextEditor, f64) + 'static,
    ) {
        let (weak, editor) = (Rc::downgrade(self), editor.clone());
        row.connect_value_notify(move |row| {
            if let Some(this) = weak.upgrade()
                && !this.updating.get()
                && let Some(editor) = editor()
            {
                f(&this, &editor, row.value());
            }
        });
    }

    fn connect_metrics(self: &Rc<Self>, editor: &EditorOf) {
        for (row, metric) in [
            (&self.x, Metric::X),
            (&self.y, Metric::Y),
            (&self.width, Metric::Width),
            (&self.height, Metric::Height),
        ] {
            let (weak, editor) = (Rc::downgrade(self), editor.clone());
            row.connect_changed(move |value| {
                let Some(this) = weak.upgrade() else { return };
                let Some(editor) = editor() else { return };
                let points = tab_stops::from_units(value, this.units.get()).to_pt();
                let name = match metric {
                    Metric::X | Metric::Y => "Move",
                    Metric::Width | Metric::Height => "Resize",
                };
                let of = |wanted| (metric == wanted).then_some(points);
                if editor.size_mask(of(Metric::Width), of(Metric::Height)) {
                    return;
                }
                // Each of the objects selected, as Pages sizes several
                // at once (OBJ-33).
                editor.set_each_object(name, |object, frame| {
                    let keep = object.keeps_proportions();
                    let points = match object.gallery() {
                        Some(_) => gallery_points(frame, metric, points, keep),
                        None => points,
                    };
                    object.frame = metric_frame(frame, object.rotation, metric, points, keep);
                });
            });
        }
        let (weak, kind_editor) = (Rc::downgrade(self), editor.clone());
        self.connection.connect_active_name_notify(move |group| {
            if weak.upgrade().is_none_or(|this| this.updating.get()) {
                return;
            }
            let chosen = CONNECTIONS
                .iter()
                .find(|(_, name, _)| group.active_name().as_deref() == Some(name));
            if let (Some((kind, ..)), Some(editor)) = (chosen, kind_editor()) {
                editor.set_connection_kind(*kind);
            }
        });
        for (i, row) in self.offsets.iter().enumerate() {
            let editor = editor.clone();
            row.connect_changed(move |points| {
                if let Some(editor) = editor() {
                    editor.set_connection_offset(i == 1, points);
                }
            });
        }
        for (i, row) in self.ends.iter().enumerate() {
            self.on_value(row, editor, move |this, editor, _| {
                let units = this.units.get();
                let points = |row: &adw::SpinRow| tab_stops::from_units(row.value(), units).to_pt();
                let [sx, sy, ex, ey] = this.ends.each_ref().map(points);
                if this.connection_group.get_visible() {
                    let end = i >= 2;
                    editor.move_connection_end(end, if end { (ex, ey) } else { (sx, sy) });
                    return;
                }
                editor.set_object("Move", |object| {
                    set_line_ends(object, (sx, sy), (ex, ey));
                });
            });
        }
        let constrain = |editor: &crate::editing::TextEditor, on: bool| {
            editor.set_each_object("Constrain Proportions", |object, _| {
                object.keep_proportions = on;
            });
        };
        self.on_switch(&self.proportions, editor, constrain);
        self.on_choice(
            &self.different_proportions,
            editor,
            move |editor, chosen| {
                if chosen > 0 {
                    constrain(editor, chosen == 1);
                }
            },
        );
        let size_editor = editor.clone();
        self.original_size.connect_activated(move |_| {
            if let Some(editor) = size_editor() {
                if editor.selected_media().is_some() {
                    editor.set_movie_original_size();
                    return;
                }
                editor.set_each_object("Original Size", |object, frame| {
                    if let Some(original) = picture_original_size(object, frame) {
                        object.frame = original;
                    }
                });
            }
        });
        let rotate_editor = editor.clone();
        self.rotation.connect_changed(move |value| {
            if let Some(editor) = rotate_editor() {
                let rotation = (value * 100.0).round() as i32;
                editor.set_each_object("Rotate", |object, _| {
                    if object.kind.rotates() {
                        object.turn_to(rotation);
                    }
                });
            }
        });
    }

    fn connect_wrap(self: &Rc<Self>, editor: &EditorOf) {
        self.on_choice(&self.placement, editor, |editor, chosen| match chosen {
            0 => editor.set_move_with_text(false),
            1 => editor.set_move_with_text(true),
            _ => {}
        });
        self.on_switch(&self.inline, editor, |editor, on| {
            editor.set_objects_inline(on);
        });
        self.on_choice(&self.wrap, editor, |editor, chosen| {
            if let Some(&wrap) = WRAPS.get(chosen as usize) {
                editor.set_each_object("Text Wrap", |object, _| object.wrap = wrap);
            }
        });
        self.on_switch(&self.tight, editor, |editor, tight| {
            editor.set_each_object("Text Wrap", |object, _| {
                if tight {
                    desk_render::trace_contour(object);
                } else {
                    object.contour = None;
                    object.contour_parts = Default::default();
                }
            });
        });
        self.on_value(&self.threshold, editor, |_, editor, value| {
            let threshold = value.round().clamp(0.0, 100.0) as u8;
            // The contour is traced again with it.
            editor.set_each_object("Text Wrap", |object, _| object.wrap_threshold = threshold);
        });
        self.on_value(&self.margin, editor, |this, editor, value| {
            let margin = tab_stops::from_units(value, this.units.get());
            editor.set_each_object("Text Wrap", |object, _| object.wrap_margin = margin);
        });
    }

    /// The groups, in their order; that of the placeholder goes between
    /// the link and the captions.
    pub fn groups(&self) -> [&gtk::Widget; 6] {
        [
            self.arrange.upcast_ref(),
            self.connection_group.upcast_ref(),
            self.metrics.upcast_ref(),
            self.wrap_group.upcast_ref(),
            self.link.upcast_ref(),
            self.captions.upcast_ref(),
        ]
    }

    /// Measures the rows in other units.
    pub fn set_units(&self, units: Units) {
        self.updating.set(true);
        self.units.set(units);
        for row in [&self.x, &self.y] {
            row.set_units(units, -LARGEST, LARGEST);
        }
        for row in [&self.width, &self.height] {
            row.set_units(units, 0.0, LARGEST);
        }
        for row in &self.ends {
            rows::set_units(row, units, -LARGEST, LARGEST);
        }
        rows::set_units(&self.margin, units, 0.0, 1584.0);
        self.updating.set(false);
    }

    /// Shows the selected objects, of the kind of `context`, or hides the
    /// groups when none is.
    pub fn show(&self, info: Option<&ObjectInfo>, context: Context, around: Around) {
        for group in self.groups() {
            group.set_visible(info.is_some());
        }
        let Some(info) = info else { return };
        self.updating.set(true);
        // Nothing changes in a locked object but its lock.
        let editable = !info.all_locked;
        let inline = info.object.anchor == Anchor::InText;
        for row in [&self.order, &self.align, &self.grouping] {
            row.set_sensitive(editable);
        }
        // A table in the line of the text goes nowhere else on the page.
        self.align
            .set_sensitive(editable && !(inline && context == Context::Table));
        self.grouping.set_visible(context != Context::Sound);
        self.locked.set_active(info.all_locked);
        // The group is what is locked, and what the text goes around. What
        // moves with the text is not locked, as in Pages.
        self.locked
            .set_sensitive(!info.inside && (info.all_locked || info.with_text == Some(false)));
        self.link_row.set_sensitive(editable);
        self.show_metrics(info, context, editable, inline);
        self.show_wrap(info, around, editable, inline);

        // An equation in the line of a text goes with it, and has only what
        // can take it out of there (B-124-equations AC-11).
        if context == Context::EquationInText {
            for group in self.groups() {
                group.set_visible(false);
            }
            self.wrap_group.set_visible(true);
        }

        let captions = context == Context::Group;
        self.captions.set_visible(captions);
        self.title.set_sensitive(editable);
        self.title_position.set_sensitive(editable);
        self.caption.set_sensitive(editable);
        self.title
            .set_active(info.object.shown_caption(true).is_some());
        self.title_position.set_visible(self.title.is_active());
        let below = info.object.captions.as_ref().is_some_and(|c| c.title_below);
        self.title_position.set_selected(u32::from(below));
        self.caption
            .set_active(info.object.shown_caption(false).is_some());
        self.updating.set(false);
    }

    fn show_metrics(&self, info: &ObjectInfo, context: Context, editable: bool, inline: bool) {
        let units = self.units.get();
        let in_units = |points: f64| tab_stops::in_units(Length::from_pt(points), units);
        let measures = &info.measures;
        let connects = context == Context::Connection;
        self.connection_group.set_visible(connects);
        if connects {
            let shown = CONNECTIONS
                .iter()
                .find(|(kind, ..)| Some(*kind) == measures.connection);
            self.connection
                .set_active_name(shown.map(|(_, name, _)| *name));
            for (row, value) in self.offsets.iter().zip(measures.offsets) {
                row.show(value);
                row.set_sensitive(editable);
            }
            self.connection.set_sensitive(editable);
        }
        let line = connects || context == Context::Line;
        self.metrics
            .set_title(&if line { tr("Position") } else { tr("Metrics") });
        // A sound is a speaker, with a place and no size.
        let sized = context != Context::Sound;
        for (row, value, shown) in [
            (&self.x, measures.x, !line),
            (&self.y, measures.y, !line),
            (&self.width, measures.width, !line && sized),
            (&self.height, measures.height, !line && sized),
        ] {
            if shown {
                row.show(value.map(in_units));
            } else {
                row.hide();
            }
        }
        // An object in the text stands where the text puts it.
        self.x.set_sensitive(editable && !inline);
        self.y.set_sensitive(editable && !inline);
        // The side that follows the text of every object, the width for
        // vertical text, is not typed.
        let follows = |vertical: bool| {
            let texts = info.objects.iter().filter_map(desk_model::Object::text_box);
            info.grows && { texts }.all(|text| text.top_to_bottom == vertical)
        };
        self.width.set_sensitive(editable && !follows(true));
        self.height.set_sensitive(editable && !follows(false));
        let ends = line_ends(&info.object, info.frame).filter(|_| line);
        let joined = match &info.object.kind {
            ObjectKind::Shape(desk_model::Shape::Connection(c)) => {
                [c.start, c.end].map(|id| id.is_some())
            }
            _ => [false; 2],
        };
        for (i, row) in self.ends.iter().enumerate() {
            row.set_visible(ends.is_some());
            // Only one line has ends to set, and one joined to an object
            // stays there.
            row.set_sensitive(editable && info.count == 1 && !joined[i / 2]);
        }
        if let Some(((sx, sy), (ex, ey))) = ends {
            for (row, value) in self.ends.iter().zip([sx, sy, ex, ey]) {
                rows::set_value(row, in_units(value));
            }
        }
        let proportions = measures.proportions;
        self.proportions
            .set_visible(!line && sized && proportions.is_some());
        self.proportions.set_active(proportions == Some(true));
        let chooses = editable && measures.chooses_proportions;
        self.proportions.set_sensitive(chooses);
        self.different_proportions
            .set_visible(!line && sized && proportions.is_none());
        self.different_proportions.set_selected(0);
        self.different_proportions.set_sensitive(chooses);
        self.original_size
            .set_visible(matches!(context, Context::Image | Context::Movie));
        // The player finds the size of one movie at a time.
        let one = context == Context::Image || info.count == 1;
        self.original_size.set_sensitive(editable && one);
        if connects {
            // It goes from end to end, at no angle.
            self.rotation.show_empty();
        } else if sized {
            let degrees = |hundredths: i32| f64::from(hundredths) / 100.0;
            self.rotation.show(measures.rotation.map(degrees));
        } else {
            self.rotation.hide();
        }
        self.rotation.set_sensitive(editable && info.rotates);
        self.flip.set_visible(sized);
        self.flip.set_sensitive(editable && info.turns);
    }

    fn show_wrap(&self, info: &ObjectInfo, around: Around, editable: bool, inline: bool) {
        let object = &info.object;
        self.wrap_group
            .set_visible(around != Around::Nothing && !info.inside);
        self.placement.set_visible(around == Around::Body);
        // Different values are a third choice, which is no command.
        let choices = if info.with_text.is_some() { 2 } else { 3 };
        if self
            .placement
            .model()
            .is_none_or(|m| m.n_items() != choices)
        {
            let names = placements(info.with_text.is_none());
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            self.placement
                .set_model(Some(&gtk::StringList::new(&names)));
        }
        self.placement
            .set_selected(info.with_text.map_or(2, u32::from));
        self.placement
            .set_sensitive(editable && !object.anchor.is_master());
        let body = around == Around::Body;
        let equation = matches!(object.kind, ObjectKind::Equation(_));
        self.inline.set_visible(body || equation && inline);
        self.inline.set_active(inline);
        self.inline.set_sensitive(editable && body);
        let index = WRAPS.iter().position(|w| *w == object.wrap).unwrap_or(0);
        self.wrap.set_selected(index as u32);
        // A sound that moves with the text has no wrap to choose: the text
        // goes under it (D-171).
        let sound = matches!(&object.kind, ObjectKind::Media(media) if media.is_sound());
        let under = sound && info.with_text == Some(true) && object.wrap == Wrap::Through;
        // The text does not go around an object in its line, nor around one
        // in front of it or behind it.
        let floats = editable && !inline && !under;
        self.wrap.set_sensitive(floats);
        let goes_around = floats && !matches!(object.wrap, Wrap::Through | Wrap::Behind);
        let beside = goes_around && object.wrap != Wrap::AboveAndBelow;
        // Only a shape with an inside or a picture has an outline, and only
        // text that goes beside it follows it.
        let outlined = match &object.kind {
            ObjectKind::Shape(shape) => !shape.is_line(),
            ObjectKind::Image(_) | ObjectKind::Equation(_) => true,
            _ => false,
        };
        let picture = matches!(object.kind, ObjectKind::Image(_));
        self.tight.set_visible(!matches!(
            object.kind,
            ObjectKind::Table(_) | ObjectKind::Chart(_)
        ));
        self.tight.set_active(object.contour.is_some());
        self.tight.set_sensitive(beside && outlined);
        rows::set_value(&self.threshold, f64::from(object.wrap_threshold));
        self.threshold.set_visible(picture);
        self.threshold
            .set_sensitive(beside && object.contour.is_some());
        let margin = tab_stops::in_units(object.wrap_margin, self.units.get());
        rows::set_value(&self.margin, margin);
        self.margin.set_sensitive(goes_around);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::{LineEnd, Object, Shape, Stroke};

    fn close(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6
    }

    #[test]
    fn obj_33_original_size_gives_a_picture_the_size_it_was_made_at() {
        let surface = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 30, 20).unwrap();
        let mut png = Vec::new();
        surface.write_to_png(&mut png).unwrap();
        let picture = desk_model::Picture::from_png(png).unwrap();
        let object = Object::new(
            desk_model::NodeId::new(1).unwrap(),
            ObjectKind::Image(picture),
            Frame::from_pt(0.0, 0.0, 300.0, 50.0),
        );
        let frame = picture_original_size(&object, (40.0, 60.0, 300.0, 50.0)).unwrap();
        assert_eq!(frame, Frame::from_pt(40.0, 60.0, 30.0, 20.0));
        let square = Object::new(
            desk_model::NodeId::new(2).unwrap(),
            ObjectKind::Shape(Shape::Rectangle),
            Frame::from_pt(0.0, 0.0, 10.0, 10.0),
        );
        assert!(picture_original_size(&square, (0.0, 0.0, 10.0, 10.0)).is_none());
    }

    #[test]
    fn obj_33_sizes_typed_in_keep_the_proportions_when_asked() {
        let frame = (10.0, 20.0, 100.0, 50.0);
        assert_eq!(
            metric_frame(frame, 0, Metric::Width, 200.0, true),
            Frame::from_pt(10.0, 20.0, 200.0, 100.0)
        );
        assert_eq!(
            metric_frame(frame, 0, Metric::Height, 25.0, false),
            Frame::from_pt(10.0, 20.0, 100.0, 25.0)
        );
        assert_eq!(
            metric_frame(frame, 0, Metric::X, 0.0, false),
            Frame::from_pt(0.0, 20.0, 100.0, 50.0)
        );
    }

    #[test]
    fn obj_29_x_and_y_place_the_box_of_a_turned_object() {
        // Upright, the box is the frame.
        let frame = (100.0, 50.0, 80.0, 40.0);
        assert_eq!(bounding_box(frame, 0), frame);
        // A quarter turn about the center: 40 wide and 80 tall.
        let (x, y, w, h) = bounding_box(frame, 9000);
        assert!(close((x, y), (120.0, 30.0)) && close((w, h), (40.0, 80.0)));
        // An eighth of a turn: a square of the two sides over the root of 2.
        let (x, _, w, h) = bounding_box(frame, 4500);
        let side = 120.0 / 2f64.sqrt();
        assert!(close((w, h), (side, side)));
        assert!((x - (140.0 - side / 2.0)).abs() < 1e-6);
    }

    #[test]
    fn obj_29_lines_have_a_start_and_an_end() {
        let mut line = Object::new(
            desk_model::NodeId::new(1).unwrap(),
            ObjectKind::Shape(Shape::Line { rising: true }),
            Frame::from_pt(10.0, 20.0, 100.0, 50.0),
        );
        line.style.stroke = Some(Stroke {
            end: LineEnd::Arrow,
            ..Stroke::new(desk_model::Rgba::BLACK, Length::from_points(1))
        });
        let frame = (10.0, 20.0, 100.0, 50.0);
        let (start, end) = line_ends(&line, frame).unwrap();
        assert!(close(start, (10.0, 70.0)) && close(end, (110.0, 20.0)));
        // Flipped left to right, it starts at the top right.
        line.flip_horizontal = true;
        let (start, end) = line_ends(&line, frame).unwrap();
        assert!(close(start, (110.0, 70.0)) && close(end, (10.0, 20.0)));
        line.flip_horizontal = false;

        // Ends typed in move the line. Typed right to left, the start
        // stays the start, with its arrow, and the line flips across.
        set_line_ends(&mut line, (200.0, 100.0), (50.0, 40.0));
        let frame = (
            line.frame.x.to_pt(),
            line.frame.y.to_pt(),
            line.frame.width.to_pt(),
            line.frame.height.to_pt(),
        );
        let (start, end) = line_ends(&line, frame).unwrap();
        assert!(close(start, (200.0, 100.0)), "{start:?}");
        assert!(close(end, (50.0, 40.0)), "{end:?}");
        assert!(line.flip_horizontal);
        let stroke = line.style.stroke.as_ref().unwrap();
        assert_eq!((stroke.start, stroke.end), (LineEnd::None, LineEnd::Arrow));
        // So does a turned line, whose frame turns with it.
        line.rotation = 3000;
        set_line_ends(&mut line, (0.0, 0.0), (30.0, 80.0));
        let frame = (
            line.frame.x.to_pt(),
            line.frame.y.to_pt(),
            line.frame.width.to_pt(),
            line.frame.height.to_pt(),
        );
        let (start, end) = line_ends(&line, frame).unwrap();
        // The model keeps lengths to a thousandth of a point or so.
        let near =
            |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01;
        assert!(
            near(start, (0.0, 0.0)) && near(end, (30.0, 80.0)),
            "{start:?} {end:?}"
        );
    }

    /// A pane that shows what an editor has selected.
    fn pane(editor: &crate::editing::TextEditor) -> Rc<ArrangePane> {
        let editor = editor.clone();
        let popover = gtk::Popover::new();
        ArrangePane::new(
            Rc::new(move || Some(editor.clone())),
            Units::Points,
            &popover,
        )
    }

    #[test]
    fn b124_t171_s111_the_pane_follows_the_kinds_of_the_objects() {
        crate::with_gtk(|| {
            let editor = crate::editing::TextEditor::new(
                &crate::view::DocumentView::new(),
                desk_model::Document::new_word_processing(),
            );
            let pane = pane(&editor);
            let show = |around| {
                let info = editor.object_info();
                let context = editor
                    .different_kinds()
                    .unwrap_or_else(|| Context::of(info.as_ref()));
                pane.show(info.as_ref(), context, around);
            };
            editor.insert_shape(crate::editing::NewShape::Star);
            let star = editor.selected_objects()[0];
            show(Around::Body);
            assert!(pane.x.spin().get_visible() && pane.wrap_group.get_visible());
            assert!(pane.inline.get_visible() && !pane.captions.get_visible());
            assert_eq!(pane.metrics.title(), "Metrics");
            // Page layout has no text to be inline with, and a slide none
            // that goes around an object.
            show(Around::Boxes);
            assert!(pane.wrap_group.get_visible() && !pane.inline.get_visible());
            show(Around::Nothing);
            assert!(!pane.wrap_group.get_visible());
            // In front of the text, nothing goes around it (PS-1415).
            pane.wrap.set_selected(6);
            show(Around::Body);
            assert_eq!(editor.object_info().unwrap().object.wrap, Wrap::Through);
            assert!(!pane.margin.is_sensitive() && !pane.tight.is_sensitive());
            // A width typed keeps the proportions once they are on.
            pane.proportions.set_active(true);
            show(Around::Body);
            let (w, h) = (pane.width.spin().value(), pane.height.spin().value());
            pane.width.spin().set_value(w * 2.0);
            let frame = editor.object_info().unwrap().object.frame;
            assert!(close(
                (frame.width.to_pt(), frame.height.to_pt()),
                (w * 2.0, h * 2.0)
            ));
            // Moving with the text, it is not locked. On the page it is, and
            // only the lock changes.
            assert_eq!(pane.placement.selected(), 1);
            assert!(!pane.locked.is_sensitive());
            pane.placement.set_selected(0);
            show(Around::Body);
            assert!(pane.locked.is_sensitive());
            pane.locked.set_active(true);
            show(Around::Body);
            assert!(pane.locked.is_sensitive() && pane.locked.is_active());
            for row in [&pane.order, &pane.align, &pane.grouping, &pane.flip] {
                assert!(!row.is_sensitive());
            }
            pane.locked.set_active(false);

            editor.insert_shape(crate::editing::NewShape::Line);
            let line = editor.selected_objects()[0];
            show(Around::Body);
            assert_eq!(pane.metrics.title(), "Position");
            assert!(pane.ends.iter().all(WidgetExt::get_visible));
            assert!(!pane.x.spin().get_visible() && !pane.proportions.get_visible());

            // Typed the other way up, it rises: the start stays the start.
            let ends = || {
                let info = editor.object_info().unwrap();
                line_ends(&info.object, info.frame).unwrap()
            };
            let (start, end) = ends();
            editor.set_object("Move", |object| {
                set_line_ends(object, start, (end.0, start.1 - 50.0));
            });
            assert!(close(ends().1, (end.0, start.1 - 50.0)));

            editor.select_objects(Vec::new());
            editor.insert_connection(ConnectionKind::Curved);
            let connection = |around| {
                let info = editor.object_info();
                let context = Context::of(info.as_ref());
                assert_eq!(context, Context::Connection);
                pane.show(info.as_ref(), context, around);
            };
            connection(Around::Body);
            assert!(pane.connection_group.get_visible() && pane.ends[0].get_visible());
            assert_eq!(pane.connection.active_name().as_deref(), Some("curved"));
            pane.connection.set_active_name(Some("corner"));
            pane.offsets[1].spin().set_value(12.0);
            connection(Around::Body);
            assert_eq!(pane.connection.active_name().as_deref(), Some("corner"));
            assert_eq!(pane.offsets[1].spin().value(), 12.0);
            assert!(!pane.rotation.is_sensitive() && pane.flip.is_sensitive());
            assert_eq!(pane.offsets[0].spin().adjustment().upper(), 32_000.0);
            let before = ends();
            pane.ends[3].set_value(pane.ends[3].value() + 1.0);
            assert!(ends().1.1 > before.1.1 && close(ends().0, before.0));
            // Joined to an object, an end is where the object is, and the
            // line is not flipped.
            let boxes = [0, 1].map(|_| {
                editor.insert_shape(crate::editing::NewShape::Rectangle);
                editor.selected_objects()[0]
            });
            editor.select_objects(boxes.to_vec());
            editor.insert_connection(ConnectionKind::Straight);
            connection(Around::Body);
            assert!(pane.ends.iter().all(|row| !row.is_sensitive()));
            assert!(!pane.flip.is_sensitive());

            // Two objects: the number they do not share goes to both, and
            // the choice of their proportions too.
            editor.select_objects(vec![star, line]);
            show(Around::Body);
            assert!(!pane.width.spin().get_visible());
            assert!(pane.different_proportions.get_visible());
            pane.different_proportions.set_selected(2);
            show(Around::Body);
            assert!(pane.proportions.get_visible() && !pane.proportions.is_active());

            editor.group_objects();
            show(Around::Body);
            assert!(pane.captions.get_visible() && !pane.title_position.get_visible());
            pane.title.set_active(true);
            show(Around::Body);
            assert!(pane.title_position.get_visible());

            editor.insert_table();
            let table = editor.document().objects().iter().last().unwrap().id;
            editor.select_objects(vec![table]);
            show(Around::Body);
            assert!(!pane.tight.get_visible() && !pane.proportions.is_sensitive());
            assert!(!pane.flip.is_sensitive());

            let sound = desk_model::Media::from_bytes(b"ID3\x04\0\0\0\0\0\0sound".to_vec());
            editor.insert_media(sound.unwrap(), None);
            show(Around::Body);
            assert!(pane.x.spin().get_visible() && !pane.width.spin().get_visible());
            assert!(!pane.grouping.get_visible() && !pane.flip.get_visible());
            // The text goes under a sound that moves with it (AC-45).
            assert!(!pane.wrap.is_sensitive() && pane.wrap.selected() == 6);
            editor.set_move_with_text(false);
            show(Around::Body);
            assert!(pane.wrap.is_sensitive());

            // Selected with a shape, the sound is not turned or flipped with it.
            let sound = editor.selected_objects()[0];
            editor.insert_shape(crate::editing::NewShape::Star);
            let star = editor.selected_objects()[0];
            editor.select_objects(vec![star, sound]);
            show(Around::Body);
            pane.rotation.spin().set_value(30.0);
            let document = editor.document();
            let rotation = |id| document.objects().get(id).unwrap().rotation;
            assert_eq!((rotation(star), rotation(sound)), (3000, 0));
            editor.flip_objects(true);
            let document = editor.document();
            let flipped = |id| document.objects().get(id).unwrap().flip_horizontal;
            assert!(flipped(star) && !flipped(sound));
        });
    }

    #[test]
    fn b124_arrange_ac43_a_table_in_the_line_has_no_align() {
        crate::with_gtk(|| {
            let editor = crate::editing::TextEditor::new(
                &crate::view::DocumentView::new(),
                desk_model::Document::new_word_processing(),
            );
            let pane = pane(&editor);
            editor.insert_table();
            let id = editor.document().objects().iter().last().unwrap().id;
            let aligns = || {
                editor.select_objects(vec![id]);
                let info = editor.object_info();
                pane.show(info.as_ref(), Context::of(info.as_ref()), Around::Body);
                pane.align.is_sensitive()
            };
            assert!(!aligns() && pane.inline.is_active());
            assert!(pane.placement.is_sensitive() && pane.inline.is_sensitive());
            pane.inline.set_active(false);
            assert!(aligns(), "on the page it goes where the others do");
        });
    }

    #[test]
    fn b124_equations_ac11_one_in_the_line_has_only_its_wrap() {
        crate::with_gtk(|| {
            let editor = crate::editing::TextEditor::new(
                &crate::view::DocumentView::new(),
                desk_model::Document::new_word_processing(),
            );
            let pane = pane(&editor);
            editor.insert_equation(desk_model::Equation::from_mathml("<math><mi>x</mi></math>"));
            let id = editor.document().objects().iter().last().unwrap().id;
            let show = || {
                editor.select_objects(vec![id]);
                let info = editor.object_info();
                let context = Context::of(info.as_ref());
                pane.show(info.as_ref(), context, Around::Body);
                let shown = pane.groups().map(|group| group.get_visible());
                (context, shown.iter().filter(|shown| **shown).count())
            };
            assert_eq!(show(), (Context::EquationInText, 1));
            assert!(pane.wrap_group.is_visible() && pane.inline.is_active());
            assert!(pane.placement.is_sensitive() && pane.inline.is_sensitive());
            assert!(!pane.wrap.is_sensitive() && !pane.tight.is_sensitive());
            assert!(!pane.margin.is_sensitive());
            // Out of the line, it has the rows of an object on the page.
            pane.inline.set_active(false);
            let (context, groups) = show();
            assert_eq!(context, Context::Equation);
            assert!(groups > 1 && pane.metrics.is_visible());
        });
    }
}
