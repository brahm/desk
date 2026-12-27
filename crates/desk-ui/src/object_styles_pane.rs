// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The object styles of the selected object, at the top of the Style tab
//! of the Inspector (MOD-04,
//! MOD-07): a preview of each style of the object's kind, which applies
//! it, and the commands that update, make, rename and delete styles and
//! make one the default.
//!
//! The previews run `win.object-style` with the identifier of their style,
//! and the commands the other actions of the window, so that the popover,
//! the Inspector, the keyboard and the command search do the same.

use crate::commands;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use desk_model::{ObjectStyle, Picture, StyleId};
use gtk::{gdk, gio, glib};

use crate::editing::TextEditor;
use crate::formatting::{EditorOf, labelled};
use crate::gallery_pane::dropped_at;
use crate::i18n::{n_, tr};
use crate::inspector::Context;
use crate::rows;

/// The names of the styles of the library, translated where Desk made
/// them; a name the user gave stays as it is.
pub fn style_name(name: &str) -> String {
    const LIBRARY: [&str; 31] = [
        n_("Basic"),
        n_("Blue"),
        n_("Green"),
        n_("Orange"),
        n_("Red Outline"),
        n_("Gray"),
        n_("Thick"),
        n_("Dashed"),
        n_("Dotted"),
        n_("Red"),
        n_("Plain"),
        n_("Outline"),
        n_("Yellow"),
        n_("Light Blue"),
        n_("Card"),
        n_("Thin Border"),
        n_("Shadow"),
        n_("Reflection"),
        n_("Photo"),
        n_("Gallery"),
        // Those of tables, with the one that Desk had before.
        n_("Light Gray"),
        n_("Light Green"),
        n_("Light Orange"),
        n_("Light Red"),
        n_("Striped"),
        // Those of charts.
        n_("Purple"),
        n_("Pastel"),
        n_("Dark"),
        n_("Gradients"),
        n_("Dark Gradients"),
        n_("Textures"),
    ];
    if LIBRARY.contains(&name) {
        tr(name)
    } else {
        name.to_owned()
    }
}

/// The target of `win.object-style` that applies a style.
pub fn style_target(style: desk_model::StyleId) -> String {
    style.get().to_string()
}

/// The style that a target of `win.object-style` names.
pub fn style_of_target(target: &str) -> Option<desk_model::StyleId> {
    target.parse().ok().and_then(desk_model::NodeId::new)
}

/// The commands on object styles, as a menu.
pub fn commands_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let style = gio::Menu::new();
    style.append_item(&commands::item("win.update-object-style"));
    style.append_item(&commands::item("win.new-object-style"));
    style.append_item(&commands::item("win.default-object-style"));
    style.append_item(&commands::item("win.default-text-box"));
    menu.append_section(None, &style);
    let manage = gio::Menu::new();
    manage.append_item(&commands::item("win.rename-object-style"));
    manage.append_item(&commands::item("win.delete-object-style"));
    menu.append_section(None, &manage);
    menu
}

/// How many styles a page shows.
const PAGE: usize = 6;

/// The styles that a [`StylePicker`] shows.
pub(crate) trait Sampled: Clone + PartialEq + 'static {
    /// What a drag of a sample says before the number of its place.
    const DRAGGED: &'static str;
    /// The action that makes a style of the selection, and what it is called.
    const MAKE: (&'static str, &'static str);

    /// What tells a style from the others.
    type Id: Clone + PartialEq + 'static;

    fn id(&self) -> Self::Id;

    /// The button of the style, drawn in its look, with its menu.
    fn button(&self) -> gtk::ToggleButton;

    /// Whether a style can take the colors of an image.
    fn takes_image(&self) -> bool;

    /// Moves the style to a place among the samples.
    fn move_to(editor: &TextEditor, style: Self::Id, to: usize);

    /// Makes a style like this with the colors of an image, if it has any.
    fn from_image(editor: &TextEditor, like: Self::Id, picture: &Picture) -> bool;
}

impl Sampled for ObjectStyle {
    type Id = StyleId;

    const DRAGGED: &'static str = "desk-object-style:";
    const MAKE: (&'static str, &'static str) =
        ("win.new-object-style", n_("New Style from Selection"));

    fn id(&self) -> StyleId {
        self.id
    }

    fn button(&self) -> gtk::ToggleButton {
        preview(self)
    }

    fn takes_image(&self) -> bool {
        self.kind.has_text()
    }

    fn move_to(editor: &TextEditor, style: StyleId, to: usize) {
        editor.move_object_style(style, to);
    }

    fn from_image(editor: &TextEditor, like: StyleId, picture: &Picture) -> bool {
        editor.new_style_from_image(like, picture)
    }
}

/// The height of the samples that are as wide as they can be, in pixels.
const TALL: i32 = 52;

/// How the samples of a [`StylePicker`] stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Samples {
    /// Six a page, in lines of this many, and after them the button that makes
    /// a style. There are two pages at least, as in iWork.
    Pages(usize),
    /// All of them as wide as they can be, in lines of this many.
    All(usize),
}

/// The previews of the styles of the selected object's kind, or of the tables.
pub struct StylePicker<S: Sampled> {
    editor: EditorOf,
    samples: Samples,
    root: gtk::Box,
    pages: adw::Carousel,
    /// The styles shown, to make the previews again only when they change,
    /// and that of the object, whose page shows.
    shown: RefCell<(Vec<S>, Option<S::Id>)>,
    /// The style just moved, whose sample keeps the focus.
    moved: RefCell<Option<S::Id>>,
    page: Rc<PageToShow>,
}

impl<S: Sampled> StylePicker<S> {
    pub(crate) fn new(editor: EditorOf, samples: Samples) -> Rc<Self> {
        let pages = adw::Carousel::builder()
            // The wheel scrolls the pane that the pages are in.
            .allow_scroll_wheel(false)
            // A drag moves a sample.
            .allow_mouse_drag(false)
            .build();
        let dots = page_dots(&pages);
        dots.set_visible(matches!(samples, Samples::Pages(_)));
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .margin_top(12)
            .build();
        root.append(&pages);
        root.append(&dots);
        root.add_controller(look_alone());
        Rc::new(Self {
            page: PageToShow::new(&pages),
            editor,
            samples,
            root,
            pages,
            shown: RefCell::new((Vec::new(), None)),
            moved: RefCell::default(),
        })
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// Shows the styles of the kind of the selected object, at the page of
    /// its own style when that or the styles are others, or at that of a
    /// style just moved or made.
    pub fn show(self: &Rc<Self>, styles: &[S], current: Option<S::Id>) {
        let old = {
            let shown = self.shown.borrow();
            if shown.0 == styles && shown.1 == current {
                return;
            }
            drop(shown);
            self.shown.replace((styles.to_vec(), current.clone()))
        };
        if old.0 != styles {
            self.make_pages(styles);
        }
        let moved = self.moved.take();
        let made = match styles.strip_prefix(old.0.as_slice()) {
            Some([made]) => Some(made.id()),
            _ => None,
        };
        let style = moved.clone().or(made).or(current);
        let place = styles.iter().position(|s| Some(s.id()) == style);
        let place = place.unwrap_or(0);
        let (page, columns) = match self.samples {
            Samples::Pages(columns) => (PAGE, columns),
            Samples::All(columns) => (usize::MAX, columns),
        };
        let (page, place) = (self.pages.nth_page((place / page) as u32), place % page);
        let samples = page.clone().downcast::<gtk::Grid>().ok();
        let (column, line) = (place % columns, place / columns);
        let sample = samples.and_then(|s| s.child_at(column as i32, line as i32));
        self.page.show(page, move || {
            if let (Some(_), Some(sample)) = (moved, sample) {
                sample.grab_focus();
            }
        });
    }

    fn make_pages(self: &Rc<Self>, styles: &[S]) {
        while self.pages.n_pages() > 0 {
            self.pages.remove(&self.pages.nth_page(0));
        }
        let mut places: Vec<gtk::Widget> = styles
            .iter()
            .enumerate()
            .map(|(place, style)| self.sample(place, style).upcast())
            .collect();
        let columns = match self.samples {
            Samples::Pages(columns) => columns,
            Samples::All(columns) => {
                for place in &places {
                    place.set_hexpand(true);
                    if let Some(picture) = place.first_child() {
                        picture.set_height_request(TALL);
                    }
                }
                self.add_page(&places, columns);
                return;
            }
        };
        places.push(make_button::<S>().upcast());
        for places in places.chunks(PAGE) {
            self.add_page(places, columns);
        }
        if self.pages.n_pages() < 2 {
            self.add_page(&[], columns);
        }
    }

    /// The sample of a style at a place, which a drag, or Alt with an arrow,
    /// moves to the place of another, and which takes an image dropped on it
    /// as Create Style from Image does (B-300).
    fn sample(self: &Rc<Self>, place: usize, style: &S) -> gtk::ToggleButton {
        let button = style.button();
        let id = style.id();
        let keys = gtk::ShortcutController::new();
        for (key, step) in [("<Alt>Left", -1), ("<Alt>Right", 1)] {
            let weak = Rc::downgrade(self);
            let trigger = gtk::ShortcutTrigger::parse_string(key);
            let own = id.clone();
            let action = gtk::CallbackAction::new(move |button, _| {
                let back = button.direction() == gtk::TextDirection::Rtl;
                let to = place.checked_add_signed(if back { -step } else { step });
                if let (Some(this), Some(to)) = (weak.upgrade(), to) {
                    this.move_style(own.clone(), to);
                }
                glib::Propagation::Stop
            });
            keys.add_shortcut(gtk::Shortcut::new(trigger, Some(action)));
        }
        button.add_controller(keys);
        let drag = gtk::DragSource::builder()
            .actions(gdk::DragAction::MOVE)
            .build();
        drag.connect_prepare(move |drag, x, y| {
            let button = drag.widget()?;
            let icon = gtk::WidgetPaintable::new(Some(&button));
            drag.set_icon(Some(&icon), x as i32, y as i32);
            let named = format!("{}{place}", S::DRAGGED);
            Some(gdk::ContentProvider::for_value(&named.to_value()))
        });
        button.add_controller(drag);
        let drop = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::MOVE);
        let weak = Rc::downgrade(self);
        drop.connect_drop(move |drop, value, x, _| {
            let (Some(this), Some(button)) = (weak.upgrade(), drop.widget()) else {
                return false;
            };
            let count = this.shown.borrow().0.len();
            let from = crate::formatting::dragged_index(drop, value, S::DRAGGED, count);
            let Some(from) = from else { return false };
            let right = x > f64::from(button.width()) / 2.0;
            let after = right != (button.direction() == gtk::TextDirection::Rtl);
            let moved = this.shown.borrow().0.get(from).map(S::id);
            // Once the drag has ended, as the samples are made again.
            glib::idle_add_local_once(move || {
                if let Some(moved) = moved {
                    this.move_style(moved, dropped_at(from, place, after));
                }
            });
            true
        });
        button.add_controller(drop);
        if style.takes_image() {
            let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
            let weak = Rc::downgrade(self);
            drop.connect_drop(move |_, value, _, _| {
                let editor = weak.upgrade().and_then(|this| (this.editor)());
                let (Some(editor), Ok(files)) = (editor, value.get::<gdk::FileList>()) else {
                    return false;
                };
                let picture = files
                    .files()
                    .first()
                    .and_then(crate::bullet_pictures::document_picture_from_file);
                picture.is_some_and(|picture| S::from_image(&editor, id.clone(), &picture))
            });
            button.add_controller(drop);
        }
        button
    }

    /// Moves a style to a place among the samples.
    fn move_style(&self, id: S::Id, to: usize) {
        let other = self.shown.borrow().0.get(to).is_some_and(|s| s.id() != id);
        if other && let Some(editor) = (self.editor)() {
            self.moved.replace(Some(id.clone()));
            S::move_to(&editor, id, to);
        }
    }

    fn add_page(&self, places: &[gtk::Widget], columns: usize) {
        let page = gtk::Grid::builder()
            .column_homogeneous(true)
            .column_spacing(2)
            .halign(match self.samples {
                Samples::Pages(_) => gtk::Align::Center,
                Samples::All(_) => gtk::Align::Fill,
            })
            .hexpand(true)
            .build();
        for place in 0..places.len().max(PAGE) {
            let (column, line) = ((place % columns) as i32, (place / columns) as i32);
            match places.get(place) {
                Some(place) => page.attach(place, column, line, 1, 1),
                // Keeps the places of the others.
                None => page.attach(&gtk::Label::new(None), column, line, 1, 1),
            }
        }
        show_when_reached(&self.pages, &page);
        self.pages.append(&page);
    }
}

/// The dots of some pages, where a click shows the page of a dot.
pub(crate) fn page_dots(pages: &adw::Carousel) -> adw::CarouselIndicatorDots {
    let dots = adw::CarouselIndicatorDots::builder()
        .carousel(pages)
        .halign(gtk::Align::Center)
        .build();
    let click = gtk::GestureClick::new();
    let shown = pages.clone();
    click.connect_released(move |click, _, x, _| {
        let width = click.widget().map_or(1, |w| w.width()).max(1);
        let part = (x / f64::from(width)).clamp(0.0, 0.999);
        let part = if shown.direction() == gtk::TextDirection::Rtl {
            0.999 - part
        } else {
            part
        };
        let page = (part * f64::from(shown.n_pages())) as u32;
        if page < shown.n_pages() {
            shown.scroll_to(&shown.nth_page(page), true);
        }
    });
    dots.add_controller(click);
    dots
}

/// Brings a page to sight when the keyboard reaches something in it.
pub(crate) fn show_when_reached(pages: &adw::Carousel, page: &impl IsA<gtk::Widget>) {
    let focus = gtk::EventControllerFocus::new();
    let pages = pages.downgrade();
    focus.connect_enter(move |focus| {
        if let (Some(pages), Some(page)) = (pages.upgrade(), focus.widget()) {
            pages.scroll_to(&page, true);
        }
    });
    page.add_controller(focus);
}

/// The button that makes a style of the selection.
pub(crate) fn make_button<S: Sampled>() -> gtk::Button {
    let (action, name) = S::MAKE;
    let name = tr(name);
    let make = gtk::Button::builder()
        .icon_name("list-add-symbolic")
        .action_name(action)
        .tooltip_text(&name)
        .css_classes(["flat", "desk-fill"])
        .build();
    labelled(&make, &name);
    make
}

/// The menu of a style: the commands on it, whichever style the object
/// has (PXV-48), with those of the styles that fill and set text (B-300):
/// the look alone, and a style with the colors of an image.
pub(crate) fn one_style_menu(style: &str, sets_text: bool) -> gio::Menu {
    let menu = gio::Menu::new();
    let add = |label: String, action: &str| {
        menu.append(Some(&label), Some(&format!("win.{action}('{style}')")));
    };
    add(tr("_Apply"), "apply-one-object-style");
    if sets_text {
        add(tr("Apply Shape Style _Only"), LOOK_ONLY);
    }
    add(
        tr("Re_define Style from Selection"),
        "redefine-one-object-style",
    );
    if sets_text {
        add(tr("Create Style from _Image…"), "object-style-from-image");
    }
    add(tr("_Rename Style…"), "rename-one-object-style");
    add(tr("De_lete Style"), "delete-one-object-style");
    menu
}

type Wanted = (gtk::Widget, Box<dyn FnOnce()>);

/// The page that a carousel is to show at once. The carousel does not know
/// where a page is before it lays it out, so one just put in it, or in a
/// carousel out of sight, waits for that.
pub(crate) struct PageToShow {
    pages: glib::WeakRef<adw::Carousel>,
    /// The page, and what follows once it shows.
    wanted: RefCell<Option<Wanted>>,
    waiting: Cell<bool>,
}

impl PageToShow {
    pub(crate) fn new(pages: &adw::Carousel) -> Rc<Self> {
        let this = Rc::new(Self {
            pages: pages.downgrade(),
            wanted: RefCell::default(),
            waiting: Cell::default(),
        });
        let shown = this.clone();
        pages.connect_map(move |_| shown.wait());
        this
    }

    pub(crate) fn show(self: &Rc<Self>, page: gtk::Widget, then: impl FnOnce() + 'static) {
        *self.wanted.borrow_mut() = Some((page, Box::new(then)));
        self.wait();
    }

    fn wait(self: &Rc<Self>) {
        let Some(pages) = self.pages.upgrade().filter(|pages| pages.is_mapped()) else {
            return;
        };
        if self.waiting.replace(true) {
            return;
        }
        let this = self.clone();
        pages.add_tick_callback(move |pages, _| {
            let laid_out = |(page, _): &Wanted| page.parent().is_none() || page.width() > 0;
            let ready = this.wanted.borrow().as_ref().is_none_or(laid_out);
            if pages.is_mapped() && !ready {
                return glib::ControlFlow::Continue;
            }
            this.waiting.set(false);
            if pages.is_mapped()
                && let Some((page, then)) = this.wanted.take()
                && page.parent().is_some()
            {
                pages.scroll_to(&page, false);
                then();
            }
            glib::ControlFlow::Break
        });
    }
}

/// The action that gives the look of a style and leaves the text as it is.
const LOOK_ONLY: &str = "apply-one-object-look";

/// The click with Alt on a sample, which gives the look of the style alone, as
/// Option does in iWork (NS-1536). It is of what holds the samples, so that it
/// takes the click before the button under it.
fn look_alone() -> gtk::GestureClick {
    let click = gtk::GestureClick::new();
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    click.connect_pressed(|click, _, x, y| {
        let sample = click
            .widget()
            .and_then(|samples| samples.pick(x, y, gtk::PickFlags::DEFAULT))
            .and_then(|under| under.ancestor(gtk::ToggleButton::static_type()))
            .and_downcast::<gtk::ToggleButton>();
        if let Some(sample) = sample
            && click
                .current_event_state()
                .contains(gdk::ModifierType::ALT_MASK)
        {
            click.set_state(gtk::EventSequenceState::Claimed);
            let style = sample.action_target_value();
            let _ = sample.activate_action(&format!("win.{LOOK_ONLY}"), style.as_ref());
        }
    });
    click
}

/// The button of a style, drawn in its look.
fn preview(style: &ObjectStyle) -> gtk::ToggleButton {
    let name = style_name(&style.name);
    let button = gtk::ToggleButton::builder()
        .child(&crate::ready::style_picture(
            style.kind,
            style.graphic.clone(),
        ))
        .tooltip_text(&name)
        .css_classes(["flat", "desk-fill"])
        .build();
    labelled(&button, &name);
    button.set_action_name(Some("win.object-style"));
    let target = style_target(style.id);
    button.set_action_target_value(Some(&target.to_variant()));
    let sets_text = style.kind.has_text();
    crate::item_menu::connect(&button, move || one_style_menu(&target, sets_text));
    button
}

/// The group of object styles at the top of the Style tab of the
/// Inspector: the name of the style with its commands, and under it the
/// styles.
pub struct StylesGroup {
    group: rows::Group,
    name: rows::ActionRow,
    more: gtk::MenuButton,
    /// In place of the styles while the objects are of several kinds.
    none: gtk::Label,
    picker: Rc<StylePicker<ObjectStyle>>,
}

impl StylesGroup {
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let picker = StylePicker::new(editor, Samples::Pages(PAGE));
        let (group, name, more) = head(&tr("Object Styles"), &commands_menu());
        let none = gtk::Label::builder()
            .label(tr("No styles"))
            .css_classes(["dimmed"])
            .build();
        name.add_suffix(&none);
        group.widget().add(picker.widget());
        Rc::new(Self {
            group,
            name,
            more,
            none,
            picker,
        })
    }

    pub fn group(&self) -> &rows::Group {
        &self.group
    }

    /// Shows the styles of the selected object, with the name of its own.
    /// An asterisk says that the object was changed since it took it.
    pub fn show(&self, info: Option<&crate::editing::ObjectInfo>) {
        let styles = info.map(|i| &i.styles).filter(|s| !s.styles.is_empty());
        self.group.set_visible(styles.is_some());
        let (Some(info), Some(styles)) = (info, styles) else {
            return;
        };
        self.group.set_sensitive(!info.all_locked);
        // Styles are of one kind of object (PS-3192).
        let alike = Context::of_different(info.objects.iter()).is_none();
        self.picker.widget().set_visible(alike);
        self.more.set_visible(alike);
        self.none.set_visible(!alike);
        if !alike {
            self.name.set_title(&tr("Multiple Object Types"));
            return;
        }
        self.picker.show(&styles.styles, styles.current);
        let current = styles
            .current
            .and_then(|id| styles.styles.iter().find(|s| s.id == id));
        let name = match current {
            Some(style) => {
                let default = Some(style.id) == styles.default;
                said_of(&style.name, styles.modified, default)
            }
            None if styles.different => tr("Different Values"),
            None => tr("No style"),
        };
        self.name.set_title(&glib::markup_escape_text(&name));
    }
}

/// A group of styles with the row that says the name of that of the selection
/// and has their commands.
pub(crate) fn head(
    title: &str,
    commands: &gio::Menu,
) -> (rows::Group, rows::ActionRow, gtk::MenuButton) {
    let more = gtk::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .menu_model(commands)
        .tooltip_text(tr("Style Commands"))
        .valign(gtk::Align::Center)
        .build();
    labelled(&more, &tr("Style Commands"));
    let name = rows::ActionRow::new();
    name.add_suffix(&more);
    let group = rows::Group::builder().title(title).build();
    group.add(&name);
    (group, name, more)
}

/// The name of a style as the head of its group says it.
pub(crate) fn said_of(name: &str, modified: bool, default: bool) -> String {
    let name = style_name(name);
    match (modified, default) {
        (true, _) => format!("{name}*"),
        (false, true) => format!("{name} ({})", tr("default")),
        (false, false) => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::{ObjectStyleKind, ObjectStyles};

    /// The buttons of a page, by their names.
    fn names(picker: &StylePicker<ObjectStyle>, page: u32) -> Vec<String> {
        let mut names = Vec::new();
        let mut child = picker.pages.nth_page(page).first_child();
        while let Some(place) = child {
            names.extend(place.tooltip_text().map(String::from));
            child = place.next_sibling();
        }
        names
    }

    #[test]
    fn sty_02_s086_t169_the_page_is_that_of_the_style_of_the_object() {
        crate::with_gtk(|| {
            let mut id = 0;
            let all = ObjectStyles::library(|| {
                id += 1;
                desk_model::NodeId::new(id).unwrap()
            });
            // Eight styles, as those of the library and two more.
            let styles: Vec<ObjectStyle> = all.iter().take(8).cloned().collect();
            let picker = StylePicker::new(Rc::new(|| None), Samples::Pages(PAGE));
            let window = gtk::Window::builder().child(picker.widget()).build();
            window.present();
            let context = glib::MainContext::default();
            let shown = |at: usize| {
                picker.show(&styles, Some(styles[at].id));
                let end = std::time::Instant::now() + std::time::Duration::from_secs(2);
                let page = (at / PAGE) as f64;
                while picker.pages.position() != page && std::time::Instant::now() < end {
                    context.iteration(false);
                }
                picker.pages.position()
            };
            assert_eq!(shown(7), 1.0);
            // Another object of the same kind has another of the styles.
            assert_eq!(shown(1), 0.0);
            assert_eq!(shown(6), 1.0);
            // A style just made shows its page too, when it comes right after
            // a frame and so waits for the next one to be laid out.
            assert_eq!(shown(1), 0.0);
            let mut more = styles.clone();
            more.extend(all.iter().skip(8).take(1).cloned());
            let (after, made) = (picker.clone(), more[8].id);
            picker.pages.add_tick_callback(move |_, _| {
                let (after, more) = (after.clone(), more.clone());
                glib::idle_add_local_full(glib::Priority::HIGH, move || {
                    after.show(&more, Some(made));
                    glib::ControlFlow::Break
                });
                glib::ControlFlow::Break
            });
            picker.pages.queue_draw();
            let end = std::time::Instant::now() + std::time::Duration::from_secs(2);
            while picker.pages.position() != 1.0 && std::time::Instant::now() < end {
                context.iteration(false);
            }
            assert_eq!(picker.pages.position(), 1.0);
            window.destroy();
        });
    }

    #[test]
    fn sty_02_s086_t169_styles_come_six_a_page_on_two_pages_at_least() {
        crate::with_gtk(|| {
            let mut id = 0;
            let all = ObjectStyles::library(|| {
                id += 1;
                desk_model::NodeId::new(id).unwrap()
            });
            let line: Vec<ObjectStyle> = all.of_kind(ObjectStyleKind::Line).cloned().collect();
            let mut styles = line.clone();
            let picker = StylePicker::new(Rc::new(|| None), Samples::Pages(PAGE));
            picker.show(&styles, None);
            assert_eq!(picker.pages.n_pages(), 2);
            let first = names(&picker, 0);
            assert_eq!(first, ["Basic", "Thick", "Dashed", "Dotted", "Blue", "Red"]);
            assert_eq!(names(&picker, 1), ["New Style from Selection"]);
            // A style more takes the place of the button, which moves on.
            styles.push(line[1].clone());
            picker.show(&styles, None);
            assert_eq!(names(&picker, 1), ["Thick", "New Style from Selection"]);
            // Few styles still have the second page.
            styles.truncate(2);
            picker.show(&styles, None);
            assert_eq!(names(&picker, 0).len(), 3);
            assert_eq!(picker.pages.n_pages(), 2);
            // The button of a full second page is on a third.
            styles = [line.clone(), line].concat();
            picker.show(&styles, None);
            assert_eq!(names(&picker, 2), ["New Style from Selection"]);
        });
    }

    #[test]
    fn pxv_48_nxvi_77_a_style_has_a_menu_of_its_own() {
        let actions = |sets_text: bool| -> Vec<String> {
            let menu = one_style_menu("7", sets_text);
            (0..menu.n_items())
                .map(|i| {
                    let value = |name| menu.item_attribute_value(i, name, None);
                    let action = value("action").and_then(|v| v.get::<String>()).unwrap();
                    let target = value("target").and_then(|v| v.get::<String>()).unwrap();
                    assert_eq!(target, "7");
                    action
                })
                .collect()
        };
        let mut wanted = vec![
            "win.apply-one-object-style",
            "win.redefine-one-object-style",
            "win.rename-one-object-style",
            "win.delete-one-object-style",
        ];
        assert_eq!(actions(false), wanted);
        // NS-1731: a style that sets the text can leave it as it is.
        wanted.insert(1, "win.apply-one-object-look");
        // NS-1731: Create Style from Image.
        wanted.insert(3, "win.object-style-from-image");
        assert_eq!(actions(true), wanted);
    }
}
