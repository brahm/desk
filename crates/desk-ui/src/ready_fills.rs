// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The ready fills beside the Fill row: colors, gradients, the textures of
//! Desk and the fills that the user saved
//! (docs/specs/B-124-shapes-and-lines.md AC-13 to AC-15).

use std::cell::RefCell;
use std::f64::consts::TAU;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use desk_model::{Fill, ImageFill, Picture, Rgba};
use gtk::cairo;

use crate::fill_rows::Kind;
use crate::formatting::labelled;
use crate::i18n::{n_, tr};
use crate::saved_fills::{self, SaveError};

/// The gradients, from the top down, each from one color of the palette to
/// another: the hue and the shade.
const GRADIENTS: [[(usize, usize); 2]; 6] = [
    [(0, 0), (0, 4)],
    [(1, 0), (1, 4)],
    [(2, 0), (3, 3)],
    [(4, 0), (5, 3)],
    [(7, 0), (7, 4)],
    [(8, 1), (8, 3)],
];

/// The angle of a gradient that goes from the top down.
const DOWN: i32 = 27_000;

/// The lines drawn over the color of a texture.
#[derive(Clone, Copy)]
enum Lines {
    Waves,
    Slanted,
    Crossed,
}

const TEXTURES: [(&str, Rgba, Lines); 6] = [
    (n_("Wood"), Rgba::rgb(204, 173, 143), Lines::Waves),
    (n_("Slate"), Rgba::rgb(140, 153, 168), Lines::Slanted),
    (n_("Linen"), Rgba::rgb(237, 230, 209), Lines::Crossed),
    (n_("Moss"), Rgba::rgb(102, 140, 115), Lines::Waves),
    (n_("Denim"), Rgba::rgb(77, 84, 115), Lines::Slanted),
    (n_("Graph Paper"), Rgba::rgb(219, 222, 227), Lines::Crossed),
];

/// Draws a texture as a tile whose edges meet those of the next one.
fn texture(color: Rgba, lines: Lines) -> Option<Picture> {
    const SIZE: i32 = 60;
    const STEP: i32 = 6;
    let surface = cairo::ImageSurface::create(cairo::Format::Rgb24, SIZE, SIZE).ok()?;
    let cr = cairo::Context::new(&surface).ok()?;
    let part = |c: u8| f64::from(c) / 255.0;
    cr.set_source_rgb(part(color.r), part(color.g), part(color.b));
    cr.paint().ok()?;
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.16);
    cr.set_line_width(1.4);
    let size = f64::from(SIZE);
    for at in (-SIZE..=SIZE).step_by(STEP as usize) {
        // The middle of the space, so that no line lies on an edge.
        let at = f64::from(at) + f64::from(STEP) / 2.0;
        match lines {
            Lines::Waves => {
                for x in -1..=SIZE + 1 {
                    let x = f64::from(x);
                    cr.line_to(x, at + 1.5 * (x / size * TAU).sin());
                }
            }
            Lines::Slanted => {
                cr.move_to(at - 1.0, -1.0);
                cr.line_to(at + size + 1.0, size + 1.0);
            }
            Lines::Crossed => {
                cr.move_to(at, 0.0);
                cr.line_to(at, size);
                cr.move_to(0.0, at);
                cr.line_to(size, at);
            }
        }
        cr.stroke().ok()?;
    }
    drop(cr);
    let mut png = Vec::new();
    surface.write_to_png(&mut png).ok()?;
    Picture::from_png(png)
}

/// What the popover shows as the fill in use.
type Current = dyn Fn() -> Option<Fill>;
/// What is done with a fill chosen, or with none.
type OnChoose = dyn Fn(Option<Fill>);

/// The button of the ready fills and its popover.
pub(crate) struct ReadyFills {
    button: gtk::MenuButton,
    /// The kinds of fill offered.
    kinds: Vec<Kind>,
    current: Box<Current>,
    on_choose: Box<OnChoose>,
    /// Holds the picture of the fill in use.
    shown: gtk::Box,
    saved: gtk::Grid,
    save: gtk::Button,
    /// Why the fill was not saved.
    note: gtk::Label,
    /// The menus of the saved fills, taken off when the grid is made
    /// again.
    menus: RefCell<Vec<gtk::Popover>>,
}

impl ReadyFills {
    /// The ready fills of the kinds offered, and under them the button
    /// that takes the fill away, named `plain`. `current` says the fill in
    /// use, and `on_choose` takes the one chosen.
    pub fn new(
        kinds: &[Kind],
        plain: &str,
        current: impl Fn() -> Option<Fill> + 'static,
        on_choose: impl Fn(Option<Fill>) + 'static,
    ) -> Rc<Self> {
        let (button, content) = crate::ready::popover_button(&tr("Ready Fills"));
        let shown = gtk::Box::builder()
            .hexpand(true)
            .halign(gtk::Align::End)
            .build();
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        line.append(&crate::ready::heading(&tr("Current Fill")));
        line.append(&shown);
        content.append(&line);
        let save = gtk::Button::builder()
            .icon_name("list-add-symbolic")
            .tooltip_text(tr("Save Fill"))
            .build();
        labelled(&save, &tr("Save Fill"));
        let note = gtk::Label::builder()
            .wrap(true)
            .max_width_chars(28)
            .xalign(0.0)
            .css_classes(["dim-label", "caption"])
            .visible(false)
            .build();
        let none = gtk::Button::builder()
            .label(plain)
            .css_classes(["flat"])
            .build();
        let this = Rc::new_cyclic(|weak: &Weak<Self>| {
            let section = |kind, title: &str, columns, fills: Vec<(Fill, String)>| {
                if !kinds.contains(&kind) {
                    return;
                }
                content.append(&small(title));
                let grid = grid();
                for (i, (fill, name)) in (0..).zip(fills) {
                    let width = if columns == 6 { 40 } else { 26 };
                    let choice = choice(weak, fill, &name, width);
                    grid.attach(&choice, i % columns, i / columns, 1, 1);
                }
                content.append(&grid);
            };
            section(Kind::Color, &tr("Colors"), 9, colors());
            section(Kind::Gradient, &tr("Gradients"), 6, gradients());
            section(Kind::Image, &tr("Images"), 6, textures());
            Self {
                button,
                kinds: kinds.to_vec(),
                current: Box::new(current),
                on_choose: Box::new(on_choose),
                shown,
                saved: grid(),
                save,
                note,
                menus: RefCell::default(),
            }
        });
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let title = small(&tr("Saved Fills"));
        title.set_hexpand(true);
        line.append(&title);
        line.append(&this.save);
        content.append(&line);
        content.append(&this.saved);
        content.append(&this.note);
        content.append(&none);

        let weak = Rc::downgrade(&this);
        none.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.choose(None);
            }
        });
        let weak = Rc::downgrade(&this);
        this.save.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.save_current();
            }
        });
        if let Some(popover) = this.button.popover() {
            let weak = Rc::downgrade(&this);
            popover.connect_show(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.refresh();
                }
            });
        }
        this
    }

    /// The button, for the end of the Fill row.
    pub fn button(&self) -> &gtk::MenuButton {
        &self.button
    }

    fn choose(&self, fill: Option<Fill>) {
        self.button.popdown();
        (self.on_choose)(fill);
    }

    /// Keeps the fill in use, or says why it is not kept.
    fn save_current(self: &Rc<Self>) {
        let Some(fill) = (self.current)() else { return };
        let note = match saved_fills::add_saved(&saved_fills::saved_path(), &fill) {
            Ok(_) => None,
            Err(SaveError::Unsupported) => Some(tr("A picture is not saved here.")),
            Err(SaveError::TooLarge) => Some(tr(
                "This gradient has more colors or values than a saved fill keeps.",
            )),
            Err(SaveError::Full) => Some(tr(
                "As many fills are saved as are kept. Delete one to save another.",
            )),
            Err(SaveError::File(error)) => {
                gtk::glib::g_warning!("desk", "cannot save the fill: {error}");
                Some(tr("The file of saved fills cannot be read or written."))
            }
        };
        self.refresh();
        if let Some(note) = note {
            self.note.set_label(&note);
            self.note.set_visible(true);
        }
    }

    /// Shows the fill in use, whether it can be saved, and the saved fills
    /// of the kinds offered.
    fn refresh(self: &Rc<Self>) {
        self.drop_menus();
        self.note.set_visible(false);
        let current = (self.current)();
        self.save.set_sensitive(
            current
                .as_ref()
                .is_some_and(|f| saved_fills::fill_to_text(f).is_some()),
        );
        if let Some(old) = self.shown.first_child() {
            self.shown.remove(&old);
        }
        self.shown.append(&crate::ready::sample(current, 40, 40));
        while let Some(old) = self.saved.first_child() {
            self.saved.remove(&old);
        }
        let saved = saved_fills::read_saved(&saved_fills::saved_path());
        let offered = |s: &saved_fills::Saved| self.kinds.contains(&Kind::of(Some(&s.fill)));
        for (i, saved) in (0..).zip(saved.into_iter().filter(offered)) {
            let name = fill_name(&saved.fill);
            let choice = choice(&Rc::downgrade(self), saved.fill, &name, 40);
            self.add_menu(&choice, saved.id);
            self.saved.attach(&choice, i % 6, i / 6, 1, 1);
        }
    }

    /// A right click on a saved fill, or the Delete key, offers to delete
    /// it.
    fn add_menu(self: &Rc<Self>, choice: &gtk::Button, id: u64) {
        let delete = gtk::Button::builder()
            .label(tr("Delete"))
            .css_classes(["flat"])
            .build();
        let menu = gtk::Popover::builder().child(&delete).build();
        menu.set_parent(choice);
        let weak = Rc::downgrade(self);
        let shown = menu.downgrade();
        delete.connect_clicked(move |_| {
            if let Some(shown) = shown.upgrade() {
                shown.popdown();
            }
            if saved_fills::delete_saved(&saved_fills::saved_path(), id) {
                // Once the menu is done, since the grid takes it away.
                let weak = weak.clone();
                gtk::glib::idle_add_local_once(move || {
                    if let Some(this) = weak.upgrade() {
                        this.refresh();
                    }
                });
            }
        });
        let click = gtk::GestureClick::builder().button(3).build();
        let shown = menu.downgrade();
        click.connect_pressed(move |gesture, _, _, _| {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            if let Some(shown) = shown.upgrade() {
                shown.popup();
            }
        });
        choice.add_controller(click);
        let shown = menu.downgrade();
        let key = gtk::EventControllerKey::new();
        key.connect_key_pressed(move |_, key, _, _| {
            let shown = shown.upgrade().filter(|_| key == gtk::gdk::Key::Delete);
            let Some(shown) = shown else {
                return gtk::glib::Propagation::Proceed;
            };
            shown.popup();
            gtk::glib::Propagation::Stop
        });
        choice.add_controller(key);
        self.menus.borrow_mut().push(menu);
    }

    fn drop_menus(&self) {
        for menu in self.menus.take() {
            menu.unparent();
        }
    }
}

impl Drop for ReadyFills {
    fn drop(&mut self) {
        self.drop_menus();
    }
}

/// The title of a part of the popover.
pub(crate) fn small(title: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(title)
        .xalign(0.0)
        .css_classes(["caption", "dim-label"])
        .build()
}

fn grid() -> gtk::Grid {
    gtk::Grid::builder()
        .row_spacing(2)
        .column_spacing(2)
        .build()
}

/// The button of a fill, drawn as it fills.
fn choice(ready: &Weak<ReadyFills>, fill: Fill, name: &str, width: i32) -> gtk::Button {
    let choice = gtk::Button::builder()
        .child(&crate::ready::sample(Some(fill.clone()), width, 26))
        .tooltip_text(name)
        .css_classes(["flat", "desk-fill"])
        .build();
    labelled(&choice, name);
    let ready = ready.clone();
    choice.connect_clicked(move |_| {
        if let Some(ready) = ready.upgrade() {
            ready.choose(Some(fill.clone()));
        }
    });
    choice
}

/// Three shades of each hue of the palette, the light ones first.
fn colors() -> Vec<(Fill, String)> {
    let shade = |shade| (0..9).filter_map(move |hue| crate::color_popover::shade(hue, shade));
    [0, 2, 4]
        .into_iter()
        .flat_map(shade)
        .map(|(color, name)| (Fill::Color(color), name))
        .collect()
}

fn gradients() -> Vec<(Fill, String)> {
    let gradient = |[from, to]: [(usize, usize); 2]| {
        let (from, first) = crate::color_popover::shade(from.0, from.1)?;
        let (to, last) = crate::color_popover::shade(to.0, to.1)?;
        let angle = DOWN;
        Some((
            Fill::Gradient { from, to, angle },
            format!("{first}, {last}"),
        ))
    };
    GRADIENTS.into_iter().filter_map(gradient).collect()
}

/// The textures of Desk with their names.
pub(crate) fn textures() -> Vec<(Fill, String)> {
    let fill = |(name, color, lines): (&str, Rgba, Lines)| {
        let fill = Fill::Image {
            picture: texture(color, lines)?,
            mode: ImageFill::Tile(100),
            tint: None,
        };
        Some((fill, tr(name)))
    };
    TEXTURES.into_iter().filter_map(fill).collect()
}

/// What a saved fill is, for its tooltip.
fn fill_name(fill: &Fill) -> String {
    match fill {
        Fill::Color(_) => tr("Color Fill"),
        Fill::Gradient { .. } => tr("Gradient Fill"),
        Fill::Advanced(_) => tr("Advanced Gradient Fill"),
        _ => tr("Image Fill"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fill_rows::FillRows;

    /// The buttons inside a widget, in order.
    fn buttons(widget: &gtk::Widget) -> Vec<gtk::Button> {
        let mut found: Vec<_> = widget
            .downcast_ref::<gtk::Button>()
            .cloned()
            .into_iter()
            .collect();
        let mut child = widget.first_child();
        while let Some(inner) = child {
            found.extend(buttons(&inner));
            child = inner.next_sibling();
        }
        found
    }

    fn click(rows: &FillRows, name: &str) {
        let popover = rows.ready().button().popover().expect("a popover");
        let choice = buttons(popover.upcast_ref()).into_iter().find(|b| {
            b.tooltip_text().as_deref() == Some(name) || b.label().as_deref() == Some(name)
        });
        choice.expect("a fill of that name").emit_clicked();
    }

    #[test]
    fn obj_40_obj_41_obj_42_a_ready_fill_fills_in_one_step() {
        crate::with_gtk(|| {
            let kinds = [Kind::Plain, Kind::Color, Kind::Gradient, Kind::Image];
            let rows = FillRows::new(&kinds, "No Fill");
            let changes = Rc::new(std::cell::Cell::new(0));
            let count = changes.clone();
            rows.connect_changed(move || count.set(count.get() + 1));
            rows.show(None, Rgba::BLACK);
            click(&rows, "Green 3");
            assert_eq!(rows.value(), Some(Fill::Color(Rgba::rgb(0x33, 0xd1, 0x7a))));
            click(&rows, "Yellow 1, Orange 4");
            let Some(Fill::Gradient { from, to, angle }) = rows.value() else {
                panic!("a gradient");
            };
            assert_eq!(from, Rgba::rgb(0xf9, 0xf0, 0x6b));
            assert_eq!((to, angle), (Rgba::rgb(0xe6, 0x61, 0), DOWN));
            click(&rows, "Linen");
            let Some(Fill::Image { mode, tint, .. }) = rows.value() else {
                panic!("a texture");
            };
            assert_eq!((mode, tint), (ImageFill::Tile(100), None));
            click(&rows, "No Fill");
            assert_eq!(rows.value(), None);
            // The fill there is already changes nothing.
            click(&rows, "No Fill");
            assert_eq!(changes.get(), 4);
        });
    }

    #[test]
    fn obj_40_the_ready_fills_of_letters_are_those_that_letters_take() {
        crate::with_gtk(|| {
            let rows = FillRows::new(&[Kind::Plain, Kind::Gradient], "Color Fill");
            let popover = rows.ready().button().popover().expect("a popover");
            // Six gradients, the button that saves and that of the color.
            assert_eq!(buttons(popover.upcast_ref()).len(), 8);
        });
    }

    #[test]
    fn obj_42_the_edges_of_a_texture_meet() {
        for (name, color, lines) in TEXTURES {
            let picture = texture(color, lines).expect("a texture");
            let mut png = picture.data();
            let mut surface = cairo::ImageSurface::create_from_png(&mut png).expect("a picture");
            let stride = surface.stride() as usize;
            let data = surface.data().expect("its pixels");
            let at = |x: usize, y: usize| i32::from(data[y * stride + x * 4]);
            // Crossing an edge changes a line no more than a step inside.
            let step = |a: i32, b: i32| (a - b).abs();
            for i in 0..60 {
                let inside = (0..59).map(|x| step(at(x, i), at(x + 1, i))).max();
                assert!(Some(step(at(59, i), at(0, i))) <= inside, "{name}, row {i}");
                let inside = (0..59).map(|y| step(at(i, y), at(i, y + 1))).max();
                assert!(
                    Some(step(at(i, 59), at(i, 0))) <= inside,
                    "{name}, column {i}"
                );
            }
        }
    }
}
