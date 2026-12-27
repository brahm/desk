// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The functions beside a formula that is being edited (NFOR-07, TAB-32,
//! IOP-05, T104-functions-browser): their categories, a search, and the help
//! of the one chosen, which Insert Function puts in the formula.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use desk_model::table::{Content, FUNCTIONS, FunctionInfo, Locale, Writing, function};
use gtk::pango;

use crate::function_words::{about, argument, order, summary, writing};
use crate::i18n::{n_, tr};

/// The categories, by their keys, in the order of iWork.
const CATEGORIES: [(&str, &str); 12] = [
    ("", n_("All")),
    (RECENT, n_("Recent")),
    ("date", n_("Date and Time")),
    ("duration", n_("Duration")),
    ("engineering", n_("Engineering")),
    ("financial", n_("Financial")),
    ("logical", n_("Logical and Information")),
    ("numeric", n_("Numeric")),
    ("lookup", n_("Reference")),
    ("statistical", n_("Statistical")),
    ("text", n_("Text")),
    ("trigonometric", n_("Trigonometric")),
];

/// The category of the functions used last.
const RECENT: &str = "recent";

/// The rows and columns of the table that computes an example.
const EXAMPLE_CELLS: u32 = 8;

/// The functions of a category whose name or summary has a text, those whose
/// name starts with it first. The English name is one of its names.
fn found(writing: &Writing, category: &str, search: &str) -> Vec<&'static FunctionInfo> {
    let search = search.trim().to_lowercase();
    let place = |info: &FunctionInfo| {
        let names = [writing.name(info.name), info.name].map(str::to_lowercase);
        let about = || summary(info).to_lowercase();
        match () {
            () if names.iter().any(|name| name.starts_with(&search)) => Some(0),
            () if names.iter().any(|name| name.contains(&search)) => Some(1),
            () if about().contains(&search) => Some(2),
            () => None,
        }
    };
    let listed: Vec<&FunctionInfo> = if category == RECENT {
        let recent = crate::preferences::get().recent_functions;
        recent.iter().filter_map(|name| function(name)).collect()
    } else {
        let of = |info: &&&FunctionInfo| category.is_empty() || info.category == category;
        FUNCTIONS.iter().filter(of).copied().collect()
    };
    let found = listed.into_iter();
    let mut found: Vec<(i32, &FunctionInfo)> = found
        .filter_map(|info| Some((place(info)?, info)))
        .collect();
    // The last ones used stay in their order.
    let name = |info: &FunctionInfo| (category != RECENT).then(|| order(writing.name(info.name)));
    found.sort_by_key(|(place, info)| (*place, name(info)));
    found.into_iter().map(|(_, info)| info).collect()
}

/// The pane.
pub(crate) struct FunctionsPane {
    root: gtk::ScrolledWindow,
    search: gtk::SearchEntry,
    categories: gtk::ListBox,
    functions: gtk::ListBox,
    help: gtk::ScrolledWindow,
    back: gtk::Button,
    forward: gtk::Button,
    /// The functions that were looked at, and the place of the last one.
    seen: RefCell<Vec<&'static FunctionInfo>>,
    at: Cell<usize>,
    shown: Cell<Option<&'static FunctionInfo>>,
    /// The function of the formula that was followed last.
    followed: Cell<Option<&'static FunctionInfo>>,
    /// Whether the lists are being changed here and not by the person.
    filling: Cell<bool>,
    locale: RefCell<Locale>,
    insert: Box<dyn Fn(&str)>,
}

impl FunctionsPane {
    /// The pane; `insert` puts the function named in the formula, and `leave`
    /// gives the keyboard back to it.
    pub(crate) fn new(insert: impl Fn(&str) + 'static, leave: impl Fn() + 'static) -> Rc<Self> {
        let title = gtk::Label::builder()
            .label(tr("Functions"))
            .xalign(0.0)
            .css_classes(["title-4"])
            .build();
        let search = gtk::SearchEntry::builder()
            .placeholder_text(tr("Search"))
            .build();
        crate::formatting::labelled(&search, &tr("Search Functions"));
        let list = |name: &str| {
            let list = gtk::ListBox::builder()
                .selection_mode(gtk::SelectionMode::Browse)
                .css_classes(["navigation-sidebar"])
                .build();
            crate::formatting::labelled(&list, name);
            list
        };
        let categories = list(&tr("Categories"));
        for (_, name) in CATEGORIES {
            categories.append(&row(&tr(name)));
        }
        let functions = list(&tr("Functions"));
        let scrolled = |child: &gtk::Widget, least: i32| {
            gtk::ScrolledWindow::builder()
                .child(child)
                .hscrollbar_policy(gtk::PolicyType::Never)
                .min_content_height(least)
                .vexpand(true)
                .hexpand(true)
                .build()
        };
        let lists = gtk::Box::builder().homogeneous(true).build();
        lists.append(&scrolled(categories.upcast_ref(), 150));
        lists.append(&scrolled(functions.upcast_ref(), 150));
        let help = scrolled(gtk::Box::default().upcast_ref(), 120);
        let turn = |icon: &str, name: &str| {
            let button = gtk::Button::builder()
                .icon_name(icon)
                .tooltip_text(name)
                .build();
            crate::formatting::labelled(&button, name);
            button
        };
        let back = turn("go-previous-symbolic", &tr("Previous Function"));
        let forward = turn("go-next-symbolic", &tr("Next Function"));
        let insert_button = gtk::Button::builder()
            .label(tr("Insert Function"))
            .css_classes(["suggested-action"])
            .hexpand(true)
            .halign(gtk::Align::End)
            .build();
        let foot = gtk::Box::builder().spacing(6).build();
        foot.append(&back);
        foot.append(&forward);
        foot.append(&insert_button);
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(9)
            .margin_start(12)
            .margin_end(12)
            .margin_top(12)
            .margin_bottom(9)
            .build();
        content.append(&title);
        content.append(&search);
        content.append(&lists);
        content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        content.append(&help);
        content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        content.append(&foot);
        // A short window scrolls the whole of it.
        let root = gtk::ScrolledWindow::builder()
            .child(&content)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        let this = Rc::new(Self {
            root,
            search,
            categories,
            functions,
            help,
            back,
            forward,
            seen: RefCell::default(),
            at: Cell::default(),
            shown: Cell::default(),
            followed: Cell::default(),
            filling: Cell::default(),
            locale: RefCell::new(Locale::en_us()),
            insert: Box::new(insert),
        });
        this.connect(&insert_button, leave);
        this
    }

    fn connect(self: &Rc<Self>, insert: &gtk::Button, leave: impl Fn() + 'static) {
        let on = |f: fn(&Self)| {
            let weak = Rc::downgrade(self);
            move || {
                if let Some(this) = weak.upgrade() {
                    f(&this);
                }
            }
        };
        let put = on(Self::insert_shown);
        insert.connect_clicked(move |_| put());
        let put = on(Self::insert_shown);
        self.search.connect_activate(move |_| put());
        // Return and a double click.
        self.functions.set_activate_on_single_click(false);
        let put = on(Self::insert_shown);
        self.functions.connect_row_activated(move |_, _| put());
        let turn = on(|this| this.turn(false));
        self.back.connect_clicked(move |_| turn());
        let turn = on(|this| this.turn(true));
        self.forward.connect_clicked(move |_| turn());
        let fill = on(|this| {
            if !this.filling.get() {
                this.fill();
            }
        });
        self.categories.connect_row_selected(move |_, _| fill());
        // A search goes over every category.
        let search = on(|this| {
            // What the pane empties itself is no search.
            if this.search.text().is_empty() {
                this.fill();
                return;
            }
            this.filling.set(true);
            this.categories
                .select_row(this.categories.row_at_index(0).as_ref());
            this.filling.set(false);
            this.fill();
        });
        self.search.connect_search_changed(move |_| search());
        self.search.connect_stop_search(move |_| leave());
        let weak = Rc::downgrade(self);
        self.functions.connect_row_selected(move |_, row| {
            let this = weak.upgrade().filter(|this| !this.filling.get());
            let info = row.and_then(|row| function(&row.widget_name()));
            if let Some((this, info)) = this.zip(info) {
                this.look_at(info);
            }
        });
    }

    /// The widget of the pane.
    pub(crate) fn widget(&self) -> &gtk::Widget {
        self.root.upcast_ref()
    }

    /// Gives the keyboard to the search.
    pub(crate) fn focus(&self) {
        self.search.grab_focus();
    }

    /// Gets the pane ready beside a formula, whose document has a locale.
    pub(crate) fn open(&self, locale: Locale) {
        *self.locale.borrow_mut() = locale;
        if self.categories.selected_row().is_none() {
            self.categories
                .select_row(self.categories.row_at_index(0).as_ref());
        } else {
            self.fill();
        }
    }

    /// Shows the function that is being typed, among those of its category,
    /// once for each one.
    pub(crate) fn follow(&self, info: Option<&'static FunctionInfo>) {
        let last = self.followed.replace(info).map(|info| info.name);
        let Some(info) = info.filter(|info| Some(info.name) != last) else {
            return;
        };
        self.shown.set(Some(info));
        let at = CATEGORIES.iter().position(|(key, _)| *key == info.category);
        self.search_nothing(at.unwrap_or(0));
    }

    /// Empties the search and lists a category, with the function that shows
    /// chosen.
    fn search_nothing(&self, category: usize) {
        self.filling.set(true);
        self.search.set_text("");
        let row = self.categories.row_at_index(category as i32);
        self.categories.select_row(row.as_ref());
        self.filling.set(false);
        self.fill();
    }

    /// Lists the functions of the category that have the text searched.
    fn fill(&self) {
        let category = self.categories.selected_row();
        let at = category.and_then(|row| usize::try_from(row.index()).ok());
        let category = at
            .and_then(|at| CATEGORIES.get(at))
            .map_or("", |(key, _)| *key);
        self.filling.set(true);
        self.functions.remove_all();
        let shown = self.shown.get().map(|info| info.name);
        let search = self.search.text();
        let writing = writing(&self.locale.borrow());
        let found = found(writing, category, &search);
        for info in &found {
            let row = row(writing.name(info.name));
            row.set_widget_name(info.name);
            self.functions.append(&row);
        }
        let kept = found.iter().position(|info| Some(info.name) == shown);
        // A search goes to the best of what it finds.
        let place = if search.is_empty() {
            kept.unwrap_or(0)
        } else {
            0
        };
        self.functions
            .select_row(self.functions.row_at_index(place as i32).as_ref());
        self.filling.set(false);
        self.show(found.get(place).copied());
        // The rows have a place once the lists are laid out.
        let lists = [self.categories.downgrade(), self.functions.downgrade()];
        gtk::glib::idle_add_local_once(move || {
            for list in lists.iter().filter_map(gtk::glib::WeakRef::upgrade) {
                let bounds = list
                    .selected_row()
                    .and_then(|row| row.compute_bounds(&list));
                if let Some((bounds, down)) = bounds.zip(list.adjustment()) {
                    let top = f64::from(bounds.y());
                    down.clamp_page(top, top + f64::from(bounds.height()));
                }
            }
        });
    }

    /// Shows the help of a function, or of none.
    fn show(&self, info: Option<&'static FunctionInfo>) {
        self.shown.set(info);
        let help = info.map_or_else(gtk::Box::default, |info| help(info, &self.locale.borrow()));
        self.help.set_child(Some(&help));
        self.help.vadjustment().set_value(0.0);
        self.sync_turns();
    }

    /// Shows a function that the person chose, and keeps it for Previous.
    fn look_at(&self, info: &'static FunctionInfo) {
        let mut seen = self.seen.borrow_mut();
        seen.truncate(self.at.get() + 1);
        if let Some(shown) = self.shown.get()
            && seen.last().is_none_or(|last| last.name != shown.name)
        {
            seen.push(shown);
        }
        if seen.last().is_none_or(|last| last.name != info.name) {
            seen.push(info);
        }
        self.at.set(seen.len() - 1);
        drop(seen);
        self.show(Some(info));
    }

    /// Goes to the function looked at before, or to the one after it.
    fn turn(&self, forward: bool) {
        let Some(to) = self.next_turn(forward) else {
            return;
        };
        self.at.set(to);
        let info = self.seen.borrow()[to];
        self.shown.set(Some(info));
        self.search_nothing(0);
    }

    fn next_turn(&self, forward: bool) -> Option<usize> {
        match forward {
            true => Some(self.at.get() + 1).filter(|to| *to < self.seen.borrow().len()),
            false => self.at.get().checked_sub(1),
        }
    }

    fn sync_turns(&self) {
        self.back.set_sensitive(self.next_turn(false).is_some());
        self.forward.set_sensitive(self.next_turn(true).is_some());
    }

    fn insert_shown(&self) {
        if let Some(info) = self.shown.get() {
            (self.insert)(info.name);
        }
    }
}

fn row(name: &str) -> gtk::ListBoxRow {
    let label = gtk::Label::builder()
        .label(name)
        .xalign(0.0)
        .ellipsize(pango::EllipsizeMode::End)
        .tooltip_text(name)
        .build();
    gtk::ListBoxRow::builder().child(&label).build()
}

/// What the example of a function gives, its values in the order of the rows
/// when it gives more than one. None when it needs cells to read.
fn example_result(info: &FunctionInfo, locale: &Locale) -> Option<String> {
    let mut table = desk_model::Table::new(EXAMPLE_CELLS, EXAMPLE_CELLS);
    table.set_header_rows(0).ok()?;
    table.set_header_cols(0).ok()?;
    let formula = format!("={}", info.example());
    let has_cells = desk_model::table::pieces(&formula)
        .iter()
        .any(|piece| matches!(piece.kind, desk_model::table::PieceKind::Reference(_)));
    table.set_content(0, 0, Content::Formula(formula));
    let values = table.values(desk_model::table::now(), locale);
    if has_cells && !info.example().contains("LAMBDA") && info.name != "LET" {
        return None;
    }
    if matches!(values.get(0, 0), desk_model::table::Value::Error(_)) {
        return None;
    }
    let row = |row: u32| {
        let shown = (0..EXAMPLE_CELLS).map(|col| table.shown(&values, row, col, locale).text);
        let shown: Vec<String> = shown.filter(|text| !text.is_empty()).collect();
        shown.join("  ")
    };
    let rows = (0..EXAMPLE_CELLS).map(row).filter(|row| !row.is_empty());
    let shown = rows.collect::<Vec<_>>().join("\n");
    Some(shown).filter(|shown| !shown.is_empty())
}

/// How a function is written, with its arguments.
fn syntax(writing: &Writing, info: &FunctionInfo) -> String {
    let in_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.');
    let text = info.syntax.replace(", ...", "…");
    let mut out = String::new();
    let mut rest = text.as_str();
    while !rest.is_empty() {
        let (name, after) = rest.split_at(rest.find(|c| !in_name(c)).unwrap_or(rest.len()));
        out.push_str(match name.starts_with(|c: char| c.is_ascii_lowercase()) {
            true => argument(info, name),
            false => writing.name(name),
        });
        let (signs, after) = after.split_at(after.find(in_name).unwrap_or(after.len()));
        out.push_str(&signs.replace(',', &writing.separator().to_string()));
        rest = after;
    }
    out
}

/// The help of a function: what it gives, how it is written, its arguments,
/// what is good to know and an example (T115).
fn help(info: &FunctionInfo, locale: &Locale) -> gtk::Box {
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .build();
    let add = |markup: &str, classes: &[&str]| {
        let label = gtk::Label::builder()
            .label(markup)
            .use_markup(true)
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(pango::WrapMode::WordChar)
            .css_classes(classes.iter().map(|c| (*c).to_owned()).collect::<Vec<_>>())
            .build();
        content.append(&label);
    };
    let escaped = |text: &str| gtk::glib::markup_escape_text(text).to_string();
    let writing = writing(locale);
    add(&escaped(writing.name(info.name)), &["title-2"]);
    add(&escaped(&summary(info)), &[]);
    add(&escaped(&syntax(writing, info)), &["monospace"]);
    for (name, optional) in info.names() {
        let about = escaped(&about(info, name));
        let optional = match optional {
            true => format!(" <i>{}</i>", escaped(&tr("Optional."))),
            false => String::new(),
        };
        let mut text = format!(
            "<b>{}</b>:{optional} {about}",
            escaped(argument(info, name))
        );
        for (value, about) in info.choices(name) {
            let value = escaped(&writing.show(value));
            text += &format!("\n{value}: {}", escaped(&tr(about)));
        }
        add(&text, &[]);
    }
    if let Some(note) = info.note() {
        add(&escaped(&tr("Notes")), &["heading"]);
        add(&escaped(&tr(note)), &[]);
    }
    add(&escaped(&tr("Example")), &["heading"]);
    add(&escaped(&writing.show(info.example())), &["monospace"]);
    if let Some(result) = example_result(info, locale) {
        add(&escaped(&result), &["dimmed"]);
    }
    content
}

/// The help of a function, over its token.
pub(crate) fn popover(info: &FunctionInfo, locale: &Locale) -> gtk::Popover {
    let help = help(info, locale);
    help.set_margin_start(6);
    help.set_margin_end(6);
    help.set_margin_top(6);
    help.set_margin_bottom(6);
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&help)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(320)
        .width_request(320)
        .build();
    gtk::Popover::builder().child(&scrolled).build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iop_05_t104_every_function_is_in_a_category() {
        // T104 AC-2.
        for info in FUNCTIONS.iter() {
            let category = CATEGORIES.iter().find(|(key, _)| *key == info.category);
            assert!(category.is_some(), "{} is in {}", info.name, info.category);
        }
    }

    fn listed(pane: &FunctionsPane) -> Vec<String> {
        let mut names = Vec::new();
        while let Some(row) = pane.functions.row_at_index(names.len() as i32) {
            names.push(row.widget_name().to_string());
        }
        names
    }

    fn choose(pane: &FunctionsPane, category: &str) {
        let at = CATEGORIES.iter().position(|(key, _)| *key == category);
        let row = pane.categories.row_at_index(at.unwrap() as i32);
        pane.categories.select_row(row.as_ref());
    }

    /// The texts of the help.
    fn texts(pane: &FunctionsPane) -> Vec<String> {
        let mut widget = pane.help.child();
        while let Some(inside) = &widget
            && !inside.is::<gtk::Label>()
        {
            widget = inside.first_child();
        }
        let mut texts = Vec::new();
        while let Some(label) = widget.and_downcast::<gtk::Label>() {
            texts.push(label.text().to_string());
            widget = label.next_sibling();
        }
        texts
    }

    #[test]
    fn t104_t010_the_pane_finds_and_explains_the_functions() {
        crate::with_gtk(|| {
            crate::preferences::with_changed(
                |p| p.recent_functions = vec!["SUM".into(), "IF".into()],
                || {
                    let put = Rc::new(RefCell::new(Vec::new()));
                    let into = put.clone();
                    let insert = move |name: &str| into.borrow_mut().push(name.to_owned());
                    let pane = FunctionsPane::new(insert, || {});
                    pane.open(Locale::en_us());
                    assert_eq!(listed(&pane).len(), FUNCTIONS.len());
                    // T104 AC-3.
                    choose(&pane, RECENT);
                    assert_eq!(listed(&pane), ["SUM", "IF"]);
                    choose(&pane, "trigonometric");
                    assert_eq!(listed(&pane)[..2], ["ACOS", "ACOSH"]);
                    // T104 AC-4: every category, and the names before what
                    // the functions give.
                    pane.search.set_text("round");
                    pane.search.emit_by_name::<()>("search-changed", &[]);
                    let found = listed(&pane);
                    assert_eq!(
                        found[..4],
                        ["ROUND", "ROUNDDOWN", "ROUNDUP", "MROUND"],
                        "{found:?}"
                    );
                    assert!(found.contains(&"INT".to_owned()), "{found:?}");
                    // T104 AC-5.
                    let help = texts(&pane);
                    assert_eq!(help[0], "ROUND");
                    assert_eq!(help[2], "ROUND(number, decimals)");
                    assert!(help[4].starts_with("decimals: How many"), "{help:?}");
                    assert_eq!(help.last().unwrap(), "2.35");
                    // T104 AC-7.
                    pane.insert_shown();
                    assert_eq!(*put.borrow(), ["ROUND"]);
                    // T104 AC-6.
                    assert!(!pane.back.is_sensitive() && !pane.forward.is_sensitive());
                    pane.functions
                        .select_row(pane.functions.row_at_index(2).as_ref());
                    assert_eq!(texts(&pane)[0], "ROUNDUP");
                    pane.turn(false);
                    assert_eq!(texts(&pane)[0], "ROUND");
                    assert!(!pane.back.is_sensitive() && pane.forward.is_sensitive());
                    pane.turn(true);
                    assert_eq!(texts(&pane)[0], "ROUNDUP");
                    // The one in the formula, once.
                    pane.follow(function("SUM"));
                    assert_eq!(texts(&pane)[0], "SUM");
                    assert!(listed(&pane).len() < FUNCTIONS.len());
                    choose(&pane, "text");
                    pane.follow(function("SUM"));
                    assert_ne!(texts(&pane)[0], "SUM");
                },
            );
        });
    }

    // T106 AC-7, T106 AC-9.
    #[test]
    fn t106_the_help_is_in_the_language() {
        crate::with_gtk(|| {
            crate::function_words::speaking("pt_BR", || {
                let pane = FunctionsPane::new(|_| {}, || {});
                pane.open(Locale::pt_br());
                for search in ["arred", "round", "exatidão predefinida"] {
                    pane.search.set_text(search);
                    pane.search.emit_by_name::<()>("search-changed", &[]);
                    let found = listed(&pane);
                    assert!(found.contains(&"ROUND".to_owned()), "{search} {found:?}");
                }
                pane.follow(function("ROUND"));
                let help = texts(&pane);
                assert_eq!(help[0], "ARRED");
                assert_eq!(help[2], "ARRED(Número; Contagem)");
                assert!(
                    help[4].starts_with("Contagem: O número de casas"),
                    "{help:?}"
                );
                assert_eq!(help[help.len() - 2..], ["ARRED(2,345; 2)", "2,35"]);
                // LibreOffice has no such function.
                pane.follow(function("TEXTBETWEEN"));
                assert_eq!(texts(&pane)[0], "TEXTBETWEEN");
                assert_eq!(texts(&pane)[1], function("TEXTBETWEEN").unwrap().summary);
            });
        });
    }

    #[test]
    fn t115_the_examples_compute() {
        // T104 AC-5: an example that needs no cells of a document shows what
        // it gives.
        let mut without = Vec::new();
        for info in FUNCTIONS.iter() {
            let formula = info.example();
            let reads = [":", "B2", "C7"].iter().any(|cell| formula.contains(cell));
            if example_result(info, &Locale::en_us()).is_none() && !reads {
                without.push(info.name);
            }
        }
        assert_eq!(without, ["ISOMITTED", "LAMBDA"]);
        let result = |name: &str| example_result(function(name).unwrap(), &Locale::en_us());
        assert_eq!(result("SUM").as_deref(), Some("15"));
        assert_eq!(result("SEQUENCE").as_deref(), Some("1  2  3\n4  5  6"));
        assert_eq!(result("LET").as_deref(), Some("106"));
        assert_eq!(result("SUMIF"), None);
    }
}
