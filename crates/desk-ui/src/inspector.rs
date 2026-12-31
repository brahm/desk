// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The two levels of the Inspector of interface B (INT-13): Format and
//! Document at the top, then the tabs of what is selected under a title
//! that says what it is, as the plan of the interface draws them.
//!
//! The groups of the panes move between the tabs: the Style tab of a
//! picture and that of a shape show the same Graphic group, so the tabs of
//! Format are made again when the selection becomes another kind of thing.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::chart::ChartKind;
use desk_model::{Anchor, Object, ObjectKind};

use crate::editing::ObjectInfo;
use crate::i18n::{n_, tr, trc};
use crate::rows;

/// What is selected, which chooses the tabs of Format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Context {
    Text,
    Image,
    Shape,
    /// A line, which holds no text.
    Line,
    /// A line that joins two objects (OBJ-31).
    Connection,
    TextBox,
    Movie,
    Sound,
    Group,
    Table,
    Chart,
    /// A pie chart, which has wedges in place of axes and series (GRF-15).
    Pie,
    /// A donut chart, which has segments.
    Donut,
    /// One series of a chart, which has a look of its own (GRF-11).
    Series,
    /// One wedge of a pie.
    Wedge,
    /// One segment of a donut.
    Segment,
    /// The title of a chart (GRF-07).
    ChartTitle,
    /// The legend of a chart.
    Legend,
    /// Labels of a chart.
    ChartLabels,
    /// The error bars of a series of a chart.
    ErrorBars,
    /// The trendline of a series of a chart.
    Trendline,
    /// A reference line of a chart.
    ReferenceLine,
    /// An equation (W104).
    Equation,
    /// An equation in the line of a text, which is formatted with it.
    EquationInText,
    /// An image gallery (W111).
    Gallery,
    /// A drawing (W117).
    Drawing,
    /// A 3D object (W116).
    Model,
    /// Shapes and images together, which share a style (OBJ-30).
    Pictured,
    /// Objects of other different kinds together, which only Arrange is
    /// for (OBJ-30).
    Mixed,
    /// Nothing selected in Desk Slides: the slide itself (KINT-13).
    Slide,
    /// Nothing selected in a page layout document: the page in sight
    /// (INT-03).
    Page,
    /// Nothing selected in a spreadsheet: the sheet, which has its own
    /// level (D-067).
    Sheet,
}

impl Context {
    /// The kind of the first selected object, or text when none is.
    pub fn of(object: Option<&ObjectInfo>) -> Self {
        object.map_or(Self::Text, |info| match Self::of_kind(&info.object.kind) {
            Self::Equation if info.object.anchor == Anchor::InText => Self::EquationInText,
            kind => kind,
        })
    }

    fn of_kind(kind: &ObjectKind) -> Self {
        match kind {
            ObjectKind::Image(_) => Self::Image,
            ObjectKind::Shape(desk_model::Shape::Connection(_)) => Self::Connection,
            ObjectKind::Shape(shape) if shape.is_line() => Self::Line,
            ObjectKind::Shape(_) => Self::Shape,
            ObjectKind::TextBox(_) => Self::TextBox,
            ObjectKind::Media(media) if media.is_sound() => Self::Sound,
            ObjectKind::Media(_) => Self::Movie,
            ObjectKind::Table(_) => Self::Table,
            ObjectKind::Chart(chart) => match chart.kind {
                ChartKind::Pie => Self::Pie,
                ChartKind::Donut => Self::Donut,
                _ => Self::Chart,
            },
            ObjectKind::Equation(_) => Self::Equation,
            ObjectKind::Gallery(_) => Self::Gallery,
            ObjectKind::Drawing(_) => Self::Drawing,
            ObjectKind::Model(_) => Self::Model,
            // A group, or a kind of object that came later.
            _ => Self::Group,
        }
    }

    /// The kind of several objects of different kinds, or none when they
    /// are all alike. Shapes, lines and text boxes are one kind, as in
    /// Pages.
    pub fn of_different<'a>(objects: impl Iterator<Item = &'a Object>) -> Option<Self> {
        let mut kinds: Vec<Self> = objects
            .map(|object| match Self::of_kind(&object.kind) {
                Self::Line | Self::Connection | Self::TextBox => Self::Shape,
                Self::Pie | Self::Donut => Self::Chart,
                kind => kind,
            })
            .collect();
        kinds.dedup();
        if kinds.iter().all(|kind| *kind == kinds[0]) {
            None
        } else if kinds.iter().all(|k| [Self::Shape, Self::Image].contains(k)) {
            Some(Self::Pictured)
        } else {
            Some(Self::Mixed)
        }
    }

    /// What it is a part of: the chart of a series.
    fn whole(self) -> Self {
        match self {
            Self::Series => Self::Chart,
            Self::Wedge => Self::Pie,
            Self::Segment => Self::Donut,
            whole => whole,
        }
    }

    /// The title over the tabs.
    pub fn title(self) -> String {
        match self {
            Self::Text => tr("Text"),
            Self::Image => tr("Image"),
            Self::Shape => tr("Shape"),
            Self::Line => tr("Line"),
            Self::Connection => tr("Connection Line"),
            Self::TextBox => tr("Text Box"),
            Self::Movie => tr("Movie"),
            Self::Sound => tr("Sound"),
            // A noun, where the Arrange menu has the verb.
            Self::Group => trc("inspector title", "Group"),
            Self::Table => tr("Table"),
            Self::Chart
            | Self::Pie
            | Self::Donut
            | Self::Series
            | Self::Wedge
            | Self::Segment
            | Self::ChartTitle
            | Self::Legend
            | Self::ChartLabels
            | Self::ErrorBars
            | Self::Trendline
            | Self::ReferenceLine => tr("Chart"),
            Self::Equation | Self::EquationInText => tr("Equation"),
            Self::Gallery => tr("Image Gallery"),
            Self::Drawing => tr("Drawing"),
            Self::Model => tr("3D Object"),
            Self::Pictured => tr("Objects"),
            Self::Mixed => tr("Arrange"),
            Self::Slide => tr("Slide"),
            Self::Page => tr("Page"),
            Self::Sheet => tr("Sheet"),
        }
    }
}

/// A level of the first row of the Inspector. The profile of an app lists
/// its levels in their order (AC-15 of B-165).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// The tabs of what is selected.
    Format,
    /// The builds of an object and the transition of a slide (KINT-14).
    Animate,
    /// The categories, the sort and the filter of a table (D-067).
    Data,
    /// The sheet shown.
    Sheet,
    /// The document as a whole.
    Document,
}

impl Level {
    /// The name of its page.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Format => FORMAT,
            Self::Animate => "animate",
            Self::Data => "data",
            Self::Sheet => "sheet",
            Self::Document => DOCUMENT,
        }
    }

    /// Its title, a short noun or verb as in iWork 16.0.
    pub(crate) fn title(self) -> String {
        tr(match self {
            Self::Format => n_("Format"),
            Self::Animate => n_("Animate"),
            Self::Data => n_("Data"),
            Self::Sheet => n_("Sheet"),
            Self::Document => n_("Document"),
        })
    }
}

/// The widths of the pane that the mockups draw (D-065): for the tabs of
/// text, for the tabs of an object or for three levels, and for four tabs.
const NARROW: i32 = 332;
const WIDE: i32 = 372;
const WIDEST: i32 = 404;

/// A tab: its name, its untranslated title and its groups.
pub struct Tab {
    pub name: &'static str,
    pub title: &'static str,
    pub groups: Vec<gtk::Widget>,
}

impl Tab {
    pub fn new(name: &'static str, title: &'static str, groups: &[&rows::Group]) -> Self {
        let groups = groups.iter().map(|g| g.widget().clone().upcast());
        Self::of(name, title, groups.collect())
    }

    /// A tab of groups that Libadwaita draws.
    pub fn of(name: &'static str, title: &'static str, groups: Vec<gtk::Widget>) -> Self {
        Self {
            name,
            title,
            groups,
        }
    }
}

/// A tab as it shows: its page, the box of its groups, the line that says
/// nothing it sets is selected, and its groups.
struct Shown {
    page: gtk::ScrolledWindow,
    content: gtk::Box,
    empty: gtk::Label,
    groups: Vec<gtk::Widget>,
}

/// The tabs of a level, chosen by an inline switcher that hides when there
/// is only one.
struct Tabs {
    root: gtk::Box,
    switcher: adw::InlineViewSwitcher,
    stack: adw::ViewStack,
    shown: RefCell<Vec<Shown>>,
    /// Whether the tabs are being made again, when the tab shown changes
    /// without anyone choosing it.
    rebuilding: Cell<bool>,
}

impl Tabs {
    fn new() -> Self {
        let stack = adw::ViewStack::builder()
            .vhomogeneous(false)
            .vexpand(true)
            .build();
        let switcher = adw::InlineViewSwitcher::builder()
            .stack(&stack)
            .homogeneous(true)
            .css_classes(["flat", "desk-inspector-tabs"])
            // A title cut short says nothing: the Inspector widens first,
            // except in a window narrower than 400 px (shrink_tabs_in).
            .can_shrink(false)
            .margin_start(12)
            .margin_end(12)
            .margin_top(8)
            .build();
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        root.append(&switcher);
        root.append(&stack);
        Self {
            root,
            switcher,
            stack,
            shown: RefCell::new(Vec::new()),
            rebuilding: Cell::new(false),
        }
    }

    /// Shows `tabs`, with the one named `visible` in front when it is one
    /// of them.
    fn set(&self, tabs: &[&Tab], visible: Option<&str>) {
        self.rebuilding.set(true);
        for old in self.shown.borrow_mut().drain(..) {
            while let Some(child) = old.content.first_child() {
                old.content.remove(&child);
            }
            self.stack.remove(&old.page);
        }
        let mut shown = Vec::new();
        for tab in tabs {
            let content = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(18)
                .margin_top(12)
                .margin_bottom(12)
                .margin_start(12)
                .margin_end(12)
                .build();
            let empty = gtk::Label::builder()
                .label(tr("Nothing that this tab sets is selected."))
                .wrap(true)
                .xalign(0.0)
                .css_classes(["dim-label"])
                .build();
            content.append(&empty);
            for group in &tab.groups {
                content.append(group);
            }
            let page = gtk::ScrolledWindow::builder()
                .child(&content)
                .hscrollbar_policy(gtk::PolicyType::Never)
                .vexpand(true)
                .build();
            self.stack.add_titled(&page, Some(tab.name), &tr(tab.title));
            shown.push(Shown {
                page,
                content,
                empty,
                groups: tab.groups.clone(),
            });
        }
        self.switcher.set_visible(tabs.len() > 1);
        // Tabs of one width only while every title fits in it: four tabs
        // of a table or a chart in 332 pixels take their own widths.
        let longest = tabs
            .iter()
            .map(|tab| tr(tab.title).chars().count())
            .max()
            .unwrap_or(0);
        self.switcher
            .set_homogeneous(longest <= 8 && longest * tabs.len() <= 24);
        let visible = visible
            .filter(|name| tabs.iter().any(|tab| tab.name == *name))
            .or_else(|| tabs.first().map(|tab| tab.name));
        if let Some(name) = visible {
            self.stack.set_visible_child_name(name);
        }
        *self.shown.borrow_mut() = shown;
        self.refresh_empty();
        self.rebuilding.set(false);
    }

    /// Says in each tab whether nothing it sets is selected.
    fn refresh_empty(&self) {
        for shown in self.shown.borrow().iter() {
            let any = shown.groups.iter().any(WidgetExt::get_visible);
            shown.empty.set_visible(!any);
        }
    }

    fn visible(&self) -> Option<String> {
        self.stack.visible_child_name().map(|n| n.to_string())
    }

    fn has(&self, name: &str) -> bool {
        self.stack.child_by_name(name).is_some()
    }
}

/// The Inspector's two levels: Format, whose tabs follow the selection,
/// and Document.
pub struct Levels {
    root: gtk::Box,
    level: adw::ToggleGroup,
    title: gtk::Label,
    /// The place between the title and the tabs, where a kind of
    /// selection may put what applies to all its tabs, such as the
    /// paragraph style of text (step 2 of window M+).
    header: gtk::Box,
    headers: RefCell<HashMap<Context, gtk::Widget>>,
    format: Tabs,
    document: Tabs,
    /// The tabs of Document, of which a kind of document shows some.
    document_tabs: Vec<Tab>,
    /// Whether a page layout document shows.
    page_layout: Cell<bool>,
    /// The tabs of Format for each kind of selection.
    contexts: RefCell<HashMap<Context, Vec<Tab>>>,
    context: Cell<Option<Context>>,
    /// Whether every selected object is locked, when only the tab that
    /// unlocks them shows (B-124 AC-5).
    locked: Cell<bool>,
    /// Whether the text goes from page to page, which has the More tab.
    paged: Cell<bool>,
    /// The tab last chosen for each kind of selection.
    chosen: RefCell<HashMap<Context, String>>,
    /// Called when the pane needs another width.
    resized: RefCell<Option<Rc<dyn Fn()>>>,
    /// The levels whose pane the app brings, such as those of Desk Tables
    /// (B-165 AC-9), whose tabs the frame does not count.
    own: RefCell<Vec<&'static str>>,
}

/// The name of the first level of the Inspector that shows the format.
pub const FORMAT: &str = "format";
/// The name of the first level that shows the document.
pub const DOCUMENT: &str = "document";
/// The tab of Format that arranges the objects.
pub const ARRANGE: &str = "arrange";

/// The tab of what the text does at the end of a page, which a sheet and a
/// slide have none of.
pub const MORE: &str = "more";
/// The tabs of Document that only a word processing document has.
const TABS_OF_WORDS: [&str; 2] = ["section", "bookmarks"];

impl Levels {
    /// The levels, with the tabs of Format for each kind of selection and
    /// those of Document.
    pub fn new(contexts: HashMap<Context, Vec<Tab>>, document: Vec<Tab>) -> Rc<Self> {
        let level = adw::ToggleGroup::builder()
            .homogeneous(true)
            .css_classes(["round"])
            .margin_top(8)
            .margin_bottom(4)
            .margin_start(12)
            .margin_end(12)
            .build();
        for level_of in [Level::Format, Level::Document] {
            level.add(
                adw::Toggle::builder()
                    .name(level_of.name())
                    .label(level_of.title())
                    .build(),
            );
        }
        let title = gtk::Label::builder()
            .xalign(0.0)
            .css_classes(["heading"])
            .margin_start(14)
            .margin_top(12)
            .margin_bottom(2)
            .build();
        let format = Tabs::new();
        let document_shown = Tabs::new();
        document_shown.set(&document.iter().collect::<Vec<_>>(), None);
        let format_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        let header = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .margin_start(12)
            .margin_end(12)
            .margin_top(4)
            .visible(false)
            .build();
        format_box.append(&title);
        format_box.append(&header);
        format_box.append(&format.root);
        // Each level as wide as it needs: Format for text fits the narrow
        // pane, though the four tabs of Document do not (AC-17).
        let levels = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .hhomogeneous(false)
            .vexpand(true)
            .build();
        levels.add_named(&format_box, Some(FORMAT));
        levels.add_named(&document_shown.root, Some(DOCUMENT));
        level.set_active_name(Some(FORMAT));
        {
            let levels = levels.downgrade();
            level.connect_active_name_notify(move |level| {
                if let (Some(levels), Some(name)) = (levels.upgrade(), level.active_name()) {
                    levels.set_visible_child_name(&name);
                }
            });
        }
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .width_request(332)
            .build();
        root.append(&level);
        root.append(&levels);

        let this = Rc::new(Self {
            root,
            level,
            title,
            header,
            headers: RefCell::new(HashMap::new()),
            format,
            document: document_shown,
            document_tabs: document,
            page_layout: Cell::new(false),
            contexts: RefCell::new(contexts),
            context: Cell::new(None),
            locked: Cell::new(false),
            paged: Cell::new(true),
            chosen: RefCell::new(HashMap::new()),
            resized: RefCell::new(None),
            own: RefCell::new(Vec::new()),
        });
        let weak = Rc::downgrade(&this);
        this.level.connect_active_name_notify(move |_| {
            if let Some(this) = weak.upgrade() {
                this.resized();
            }
        });
        // The tab chosen is kept for the next selection of the same kind.
        let weak = Rc::downgrade(&this);
        this.format
            .stack
            .connect_visible_child_name_notify(move |stack| {
                let Some(this) = weak.upgrade() else { return };
                if this.format.rebuilding.get() {
                    return;
                }
                if let (Some(context), Some(name)) =
                    (this.context.get(), stack.visible_child_name())
                {
                    this.chosen.borrow_mut().insert(context, name.to_string());
                }
            });
        // A tab whose groups all hide says so.
        let groups: Vec<gtk::Widget> = this
            .contexts
            .borrow()
            .values()
            .flatten()
            .chain(&this.document_tabs)
            .flat_map(|tab| tab.groups.iter().cloned())
            .collect();
        for group in groups {
            let weak = Rc::downgrade(&this);
            group.connect_visible_notify(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.format.refresh_empty();
                    this.document.refresh_empty();
                }
            });
        }
        this.show(Context::Text);
        this
    }

    /// Lets the titles of the tabs shrink while `breakpoint` applies: in
    /// a window too narrow for the Inspector to widen (B-173).
    pub fn shrink_tabs_in(&self, breakpoint: &adw::Breakpoint) {
        for tabs in [&self.format, &self.document] {
            breakpoint.add_setter(&tabs.switcher, "can-shrink", Some(&true.to_value()));
        }
    }

    /// The widget to put at the side of the window.
    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// Shows the tabs of Format for what is selected.
    pub fn show(&self, context: Context) {
        if self.context.get() == Some(context) {
            self.format.refresh_empty();
            return;
        }
        // The tab that chooses a part of a chart stays in front.
        let before = self.context.replace(Some(context)).map(Context::whole);
        let stays = (before == Some(context.whole())).then(|| self.format.visible());
        self.title.set_label(&context.title());
        while let Some(child) = self.header.first_child() {
            self.header.remove(&child);
        }
        let header = self.headers.borrow().get(&context).cloned();
        self.header.set_visible(header.is_some());
        if let Some(header) = header {
            self.header.append(&header);
        }
        let contexts = self.contexts.borrow();
        let locked = self.locked.get();
        let tabs: Vec<_> = contexts
            .get(&context)
            .into_iter()
            .flatten()
            .filter(|tab| !locked || tab.name == ARRANGE)
            .filter(|tab| self.paged.get() || tab.name != MORE)
            .collect();
        let chosen = self.chosen.borrow().get(&context).cloned();
        let stays = stays.flatten().filter(|name| {
            let own = tabs.iter().map(|tab| tab.name);
            own.into_iter().any(|own| own == name)
        });
        self.format.set(&tabs, stays.or(chosen).as_deref());
        drop(contexts);
        self.resized();
    }

    /// The names of the tabs of Format, and of the one in front.
    #[cfg(test)]
    pub(crate) fn tabs_shown(&self) -> (Vec<String>, String) {
        let pages = self.format.stack.pages();
        let names = (0..pages.n_items()).filter_map(|i| {
            let page = pages.item(i)?.downcast::<adw::ViewStackPage>().ok()?;
            Some(page.name()?.to_string())
        });
        (names.collect(), self.format.visible().unwrap_or_default())
    }

    /// Whether the text of the document goes from page to page: the text of
    /// a sheet and of a slide has no More tab from the next time that the
    /// tabs show.
    pub fn set_paged(&self, paged: bool) {
        if self.paged.replace(paged) != paged {
            self.context.set(None);
        }
    }

    /// Shows only the tab that unlocks the selected objects from the next
    /// time that the tabs show, or all of them.
    pub fn set_locked(&self, locked: bool) {
        if self.locked.replace(locked) != locked {
            self.context.set(None);
        }
    }

    /// Shows the tabs of Format for `context` in a document of one of the
    /// two kinds. A page layout document has no sections and no bookmarks
    /// of text: its Document level leaves those tabs out, and what a page
    /// takes of them is in Format while nothing is selected (INT-03).
    pub fn show_in(&self, context: Context, page_layout: bool) {
        if self.page_layout.replace(page_layout) == page_layout {
            self.show(context);
            return;
        }
        // A group is in one tab at a time, so the tab that gives it goes
        // first.
        if !page_layout {
            self.show(context);
        }
        let tabs: Vec<_> = self
            .document_tabs
            .iter()
            .filter(|tab| !page_layout || !TABS_OF_WORDS.contains(&tab.name))
            .collect();
        let visible = self.document.visible();
        self.document.set(&tabs, visible.as_deref());
        if page_layout {
            self.show(context);
        }
        self.resized();
    }

    /// The width of the pane for the level and the tabs that show, as the
    /// mockups draw it (D-065): narrow for the tabs of text, the widest
    /// for four tabs or more, and wide otherwise and with three levels.
    pub fn width(&self) -> i32 {
        let level = self.level();
        // A pane the app brings is drawn at the widest (B-165 AC-9).
        if level
            .as_deref()
            .is_some_and(|name| self.own.borrow().contains(&name))
        {
            return WIDEST;
        }
        let tabs = match level.as_deref() {
            Some(FORMAT) => self.format.shown.borrow().len(),
            Some(DOCUMENT) => self.document.shown.borrow().len(),
            _ => 0,
        };
        let text = level.as_deref() == Some(FORMAT) && self.context.get() == Some(Context::Text);
        let width = match (tabs, text) {
            (4.., _) => WIDEST,
            (_, true) => NARROW,
            _ => WIDE,
        };
        if self.level.n_toggles() >= 3 {
            width.max(WIDE)
        } else {
            width
        }
    }

    /// Calls `f` when the pane needs another [`width`](Self::width).
    pub fn connect_resized(&self, f: impl Fn() + 'static) {
        *self.resized.borrow_mut() = Some(Rc::new(f));
    }

    fn resized(&self) {
        let f = self.resized.borrow().clone();
        if let Some(f) = f {
            f();
        }
    }

    /// Puts `header` between the title and the tabs while a kind of
    /// selection shows.
    pub fn set_header(&self, context: Context, header: &impl IsA<gtk::Widget>) {
        self.headers
            .borrow_mut()
            .insert(context, header.clone().upcast());
        if self.context.get() == Some(context) {
            self.context.set(None);
            self.show(context);
        }
    }

    /// Adds the tabs of a kind of selection that only an app has, such as
    /// the slide of Desk Slides (KINT-13).
    pub fn add_context(self: &Rc<Self>, context: Context, tabs: Vec<Tab>) {
        for group in tabs.iter().flat_map(|tab| tab.groups.iter()) {
            let weak = Rc::downgrade(self);
            group.connect_visible_notify(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.format.refresh_empty();
                }
            });
        }
        self.contexts.borrow_mut().insert(context, tabs);
    }

    /// Whether the tabs of a kind of selection are there.
    pub fn has_context(&self, context: Context) -> bool {
        self.contexts.borrow().contains_key(&context)
    }

    /// Adds a level of an app before Document, such as Animate in
    /// Desk Slides (KINT-14).
    pub fn add_level(&self, level: Level, child: &impl IsA<gtk::Widget>) {
        let (name, label) = (level.name(), level.title());
        let Some(levels) = self.root.last_child().and_downcast::<gtk::Stack>() else {
            return;
        };
        levels.add_named(child, Some(name));
        self.add_toggle(name, &label);
    }

    /// Puts the pane an app brings in a level: in place of the one of the
    /// frame for Format and Document, else as [`add_level`](Self::add_level)
    /// does (B-165 AC-9).
    pub fn set_own_level(&self, level: Level, child: &impl IsA<gtk::Widget>) {
        let name = level.name();
        self.own.borrow_mut().push(name);
        if !self.replace_level(name, child) {
            self.add_level(level, child);
        }
    }

    /// Puts `child` in place of the pane of the level `name`. Whether the
    /// frame has the level.
    fn replace_level(&self, name: &str, child: &impl IsA<gtk::Widget>) -> bool {
        let Some(levels) = self.root.last_child().and_downcast::<gtk::Stack>() else {
            return false;
        };
        let Some(old) = levels.child_by_name(name) else {
            return false;
        };
        levels.remove(&old);
        levels.add_named(child, Some(name));
        if self.level().as_deref() == Some(name) {
            levels.set_visible_child_name(name);
        }
        true
    }

    /// Shows `child` for Document in place of the tabs of a document of
    /// text, which the app does not have.
    pub fn set_document_page(&self, child: &impl IsA<gtk::Widget>) {
        self.document.set(&[], None);
        self.replace_level(DOCUMENT, child);
    }

    /// Leaves out the levels of the frame that `levels`, the levels of the
    /// profile, does not list (AC-15), and shows the first.
    pub fn keep_levels(&self, levels: &[Level]) {
        for name in [FORMAT, DOCUMENT] {
            if levels.iter().any(|level| level.name() == name) {
                continue;
            }
            if let Some(toggle) = self.level.toggle_by_name(name) {
                self.level.remove(&toggle);
            }
        }
        if let Some(first) = levels.first() {
            self.show_level(first.name());
        }
    }

    /// Adds the toggle of a level before that of Document.
    fn add_toggle(&self, name: &str, label: &str) {
        let document = self.level.toggle_by_name(DOCUMENT);
        if let Some(document) = &document {
            self.level.remove(document);
        }
        self.level
            .add(adw::Toggle::builder().name(name).label(label).build());
        if let Some(document) = document {
            self.level.add(document);
        }
        // Three titles do not fit in toggles of one width.
        self.level.set_homogeneous(false);
    }

    /// Shows a level: [`FORMAT`] or [`DOCUMENT`].
    pub fn show_level(&self, name: &str) {
        self.level.set_active_name(Some(name));
    }

    /// The level shown.
    pub fn level(&self) -> Option<String> {
        self.level.active_name().map(|n| n.to_string())
    }

    /// Shows a tab of Format, or of Document when Format has none of the
    /// name. Whether there is one.
    pub fn show_tab(&self, name: &str) -> bool {
        for (level, tabs) in [(FORMAT, &self.format), (DOCUMENT, &self.document)] {
            if tabs.has(name) {
                self.show_level(level);
                tabs.stack.set_visible_child_name(name);
                return true;
            }
        }
        false
    }

    /// The tabs of the level in sight, which may be those of a pane the
    /// app brings.
    fn tabs_in_sight(&self) -> Option<adw::ViewStack> {
        fn tabs_in(widget: &gtk::Widget) -> Option<adw::ViewStack> {
            if !widget.get_visible() {
                return None;
            }
            if let Some(stack) = widget.downcast_ref::<adw::ViewStack>() {
                return Some(stack.clone());
            }
            // What a stack still fades out is no longer in sight.
            if let Some(stack) = widget.downcast_ref::<gtk::Stack>() {
                return stack.visible_child().as_ref().and_then(tabs_in);
            }
            let mut child = widget.first_child();
            while let Some(widget) = child {
                if let Some(stack) = tabs_in(&widget) {
                    return Some(stack);
                }
                child = widget.next_sibling();
            }
            None
        }
        self.root.last_child().as_ref().and_then(tabs_in)
    }

    /// Whether the level in sight has more than one tab.
    pub fn has_other_tabs(&self) -> bool {
        self.tabs_in_sight()
            .is_some_and(|stack| stack.pages().n_items() > 1)
    }

    /// Shows the next tab of the level in sight, or the one before, going
    /// around at the ends. Whether the level has other tabs.
    pub fn step_tab(&self, forward: bool) -> bool {
        let Some(stack) = self.tabs_in_sight() else {
            return false;
        };
        let pages = stack.pages();
        let count = pages.n_items();
        let Some(at) = (0..count).find(|&i| pages.is_selected(i)) else {
            return false;
        };
        let step = if forward { 1 } else { count - 1 };
        count > 1 && pages.select_item((at + step) % count, true)
    }

    /// The tab of Document shown, while Document shows.
    pub fn document_tab(&self) -> Option<String> {
        (self.level().as_deref() == Some(DOCUMENT))
            .then(|| self.document.visible())
            .flatten()
    }

    /// Calls `f` when another level or tab of Document shows.
    pub fn connect_document_shown(&self, f: impl Fn() + 'static) {
        let f = Rc::new(f);
        let g = f.clone();
        self.level.connect_active_name_notify(move |_| g());
        self.document
            .stack
            .connect_visible_child_name_notify(move |_| f());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int_13_every_selection_has_a_title() {
        for context in [
            Context::Text,
            Context::Image,
            Context::Shape,
            Context::Line,
            Context::Connection,
            Context::TextBox,
            Context::Movie,
            Context::Sound,
            Context::Group,
            Context::Table,
            Context::Chart,
            Context::Series,
            Context::Wedge,
            Context::Segment,
            Context::ChartTitle,
            Context::Legend,
            Context::ChartLabels,
            Context::ErrorBars,
            Context::Trendline,
            Context::ReferenceLine,
            Context::Equation,
            Context::EquationInText,
            Context::Gallery,
            Context::Drawing,
            Context::Model,
            Context::Pictured,
            Context::Mixed,
            Context::Slide,
            Context::Page,
        ] {
            assert!(!context.title().is_empty());
        }
        assert_eq!(Context::of(None), Context::Text);
    }

    /// B-125-text-panes AC-19.
    #[test]
    fn int_13_only_text_in_pages_has_the_more_tab() {
        crate::with_gtk(|| {
            let _ = adw::init();
            let tabs = ["style", "layout", MORE].map(|name| Tab::new(name, name, &[]));
            let levels = Levels::new(HashMap::from([(Context::Text, tabs.into())]), Vec::new());
            let count = || {
                levels.show(Context::Text);
                levels.format.stack.pages().n_items()
            };
            assert_eq!(count(), 3);
            levels.set_paged(false);
            assert_eq!(count(), 2);
            levels.set_paged(true);
            assert_eq!(count(), 3);
        });
    }

    #[test]
    fn int_13_the_next_tab_goes_around_the_level_in_sight() {
        crate::with_gtk(|| {
            let _ = adw::init();
            let tabs = |names: &[&'static str]| -> Vec<Tab> {
                names.iter().map(|name| Tab::new(name, name, &[])).collect()
            };
            let levels = Levels::new(
                HashMap::from([(Context::Text, tabs(&["style", "layout", "more"]))]),
                tabs(&["document", "section"]),
            );
            levels.show(Context::Text);
            // Show Next and Previous Inspector Tab (PS-1328, PS-1329).
            assert!(levels.step_tab(true));
            assert_eq!(levels.format.visible().as_deref(), Some("layout"));
            assert!(levels.step_tab(false) && levels.step_tab(false));
            assert_eq!(levels.format.visible().as_deref(), Some("more"));
            levels.show_level(DOCUMENT);
            assert!(levels.step_tab(true));
            assert_eq!(levels.document.visible().as_deref(), Some("section"));
            assert_eq!(levels.format.visible().as_deref(), Some("more"));
            // A level with one tab, or with none, has no other to show, so
            // the two commands are off (PS-1313, PS-1314).
            assert!(levels.has_other_tabs());
            levels.set_document_page(&gtk::Label::new(None));
            assert!(!levels.has_other_tabs() && !levels.step_tab(true));
            levels.show_level(FORMAT);
            assert!(levels.has_other_tabs());
            levels.add_context(Context::Slide, tabs(&["slide"]));
            levels.show(Context::Slide);
            assert!(!levels.has_other_tabs() && !levels.step_tab(true));
            assert!(!levels.show_tab("section"));
        });
    }
}
