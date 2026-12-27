// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The panel Chart Data under the document (GRF-03, GRF-05, C5-chart-data): the
//! data of the selected chart in a table of their own, with the editor that
//! tables have, so that its keys, its bars and its clipboard are the same. What
//! changes in the table goes into the chart at once.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use desk_model::chart::Chart;
use desk_model::{Document, Editor, Frame, Length, NodeId, Table};
use gtk::{gdk, gio, glib};

use crate::commands;
use crate::editing::TextEditor;
use crate::formatting::EditorOf;
use crate::i18n::tr;
use crate::reference_tabs::Samples;
use crate::view::DocumentView;

/// The least height of the panel, in pixels.
const HEIGHT: i32 = 220;

/// Where the table stands, in points: past the letters and the numbers.
const PLACE: (f64, f64) = (11.25, 0.0);

/// What a command does in the table.
type Run = fn(&TextEditor);

/// The commands of the menus of the panel: the name of each, the one of the
/// register that labels it, and what it does.
const COMMANDS: [(&str, &str, Run); 10] = [
    ("select-all", "win.select-all", TextEditor::select_all),
    ("cut", "win.cut", TextEditor::cut),
    ("copy", "win.copy", TextEditor::copy),
    ("paste", "win.paste", TextEditor::paste),
    ("row-above", "win.table-add-row-above", |e| {
        e.add_rows(false)
    }),
    ("row-below", "win.table-add-row-below", |e| e.add_rows(true)),
    ("column-before", "win.table-add-column-before", |e| {
        e.add_cols(false)
    }),
    ("column-after", "win.table-add-column-after", |e| {
        e.add_cols(true)
    }),
    (
        "delete-row",
        "win.table-delete-row",
        TextEditor::delete_rows,
    ),
    (
        "delete-column",
        "win.table-delete-column",
        TextEditor::delete_cols,
    ),
];

/// The commands of the menu of a row, of a column and of a cell, by sections.
const ROW: &[&[&str]] = &[
    &["row-above", "row-below"],
    &["cut", "copy", "paste"],
    &["delete-row"],
];
const COLUMN: &[&[&str]] = &[
    &["column-before", "column-after"],
    &["cut", "copy", "paste"],
    &["delete-column"],
];
const CELL: &[&[&str]] = &[
    &["select-all", "cut", "copy", "paste"],
    &["row-above", "row-below"],
    &["column-before", "column-after"],
];

/// The table of the panel and its editor.
#[derive(Clone)]
struct Grid {
    editor: TextEditor,
    table: NodeId,
}

/// What the panel shows: the chart, as it was when the table was last the same
/// as its data.
struct Shown {
    of: NodeId,
    chart: Arc<Chart>,
    table: Arc<Table>,
}

/// The panel.
pub(crate) struct ChartDataPanel {
    root: gtk::Box,
    series: adw::ToggleGroup,
    menu: gtk::PopoverMenu,
    actions: gio::SimpleActionGroup,
    of: EditorOf,
    /// Made when the panel first opens.
    grid: RefCell<Option<Grid>>,
    shown: RefCell<Option<Shown>>,
    /// Whether the table or the chart is being changed here and not by the
    /// person.
    busy: Cell<bool>,
    /// The cell chosen last, as one always is.
    last: Cell<(u32, u32)>,
}

impl ChartDataPanel {
    /// The panel, hidden; `of` gives the editor of the document.
    pub(crate) fn new(of: EditorOf) -> Rc<Self> {
        let title = gtk::Label::builder()
            .label(tr("Chart Data"))
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["heading"])
            .build();
        let series = adw::ToggleGroup::builder().can_shrink(true).build();
        for (name, label) in [
            ("rows", tr("Rows as Series")),
            ("columns", tr("Columns as Series")),
        ] {
            series.add(adw::Toggle::builder().name(name).label(label).build());
        }
        let close = gtk::Button::builder()
            .icon_name("window-close-symbolic")
            .tooltip_text(tr("Close"))
            .valign(gtk::Align::Center)
            .css_classes(["flat", "circular"])
            .build();
        crate::formatting::labelled(&close, &tr("Close"));
        let header = gtk::Box::builder()
            .spacing(6)
            .margin_start(12)
            .margin_end(6)
            .margin_top(6)
            .margin_bottom(6)
            .build();
        header.append(&title);
        header.append(&series);
        header.append(&close);
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .height_request(HEIGHT)
            .visible(false)
            .build();
        root.append(&header);
        crate::formatting::labelled(&root, &tr("Chart Data"));
        let menu = gtk::PopoverMenu::from_model(None::<&gio::MenuModel>);
        menu.set_has_arrow(false);
        menu.set_halign(gtk::Align::Start);
        let this = Rc::new(Self {
            root,
            series,
            menu,
            actions: gio::SimpleActionGroup::new(),
            of,
            grid: RefCell::default(),
            shown: RefCell::default(),
            busy: Cell::default(),
            last: Cell::new((1, 1)),
        });
        let weak = Rc::downgrade(&this);
        close.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.close();
            }
        });
        let weak = Rc::downgrade(&this);
        this.series.connect_active_name_notify(move |series| {
            if let Some(this) = weak.upgrade().filter(|this| !this.busy.get()) {
                let in_rows = series.active_name().as_deref() == Some("rows");
                this.keep();
                if let Some(editor) = (this.of)() {
                    editor.change_chart("Edit Chart Data", |chart| chart.series_in_rows = in_rows);
                }
            }
        });
        this.connect_keyboard();
        this.add_actions();
        this
    }

    /// The panel, to put under the document.
    pub(crate) fn widget(&self) -> &gtk::Widget {
        self.root.upcast_ref()
    }

    /// Escape closes it, once nothing in it takes the key, and what is typed in
    /// it is kept when the keyboard goes elsewhere.
    fn connect_keyboard(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            let this = weak.upgrade().filter(|_| key == gdk::Key::Escape);
            let Some(this) = this.filter(|this| {
                let grid = this.grid.borrow();
                !this.menu.is_visible()
                    && !grid.as_ref().is_some_and(|grid| grid.editor.takes_escape())
            }) else {
                return glib::Propagation::Proceed;
            };
            this.close();
            glib::Propagation::Stop
        });
        self.root.add_controller(keys);
        // A press elsewhere keeps what is typed, before it selects another chart.
        let focus = gtk::EventControllerFocus::new();
        let weak = Rc::downgrade(self);
        focus.connect_leave(move |_| {
            if let Some(this) = weak.upgrade() {
                this.keep();
            }
        });
        self.root.add_controller(focus);
    }

    /// The commands of its menus.
    fn add_actions(self: &Rc<Self>) {
        for (name, _, run) in COMMANDS {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                let grid = weak.upgrade().and_then(|this| this.grid.borrow().clone());
                if let Some(grid) = grid {
                    run(&grid.editor);
                }
            });
            self.actions.add_action(&action);
        }
        self.root
            .insert_action_group("chart-data", Some(&self.actions));
    }

    /// Opens the panel on the selected chart, with the keyboard in its table.
    pub(crate) fn open(self: &Rc<Self>) {
        let Some((editor, of, _)) = self.chart() else {
            return;
        };
        let grid = self.make_grid();
        self.root.set_visible(true);
        self.follow();
        grid.editor.focus();
        // The chart stays in sight over the panel, which has its place after
        // the first frame.
        let placed = Cell::new(false);
        self.root.add_tick_callback(move |_, _| {
            if placed.replace(true) {
                editor.show_in_sight(of, None);
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
    }

    /// Closes the panel with what is typed in it, and gives the keyboard back to
    /// the document.
    fn close(&self) {
        self.keep();
        self.hide();
        if let Some(editor) = (self.of)() {
            editor.focus();
        }
    }

    fn hide(&self) {
        self.root.set_visible(false);
        self.shown.replace(None);
    }

    /// Puts in the chart what is being typed in a cell.
    pub(crate) fn keep(&self) {
        let grid = self.grid.borrow().clone();
        if let Some(grid) = grid.filter(|_| self.root.is_visible()) {
            grid.editor.close_cell_editor(true);
        }
    }

    /// Runs a command of the app in the table, when the keyboard is there, and
    /// returns whether it did. Undo and Redo are those of the document, but in
    /// a text being typed.
    pub(crate) fn takes(&self, command: &str) -> bool {
        let grid = self.grid.borrow().clone();
        let Some(Grid { editor, .. }) = grid.filter(|grid| grid.editor.has_focus()) else {
            return false;
        };
        let run: Run = match command {
            "undo" if editor.types_in_cell() => TextEditor::undo,
            "redo" if editor.types_in_cell() => TextEditor::redo,
            "cut" => TextEditor::cut,
            "copy" => TextEditor::copy,
            "paste" => TextEditor::paste,
            "paste-match-style" => TextEditor::paste_matching_style,
            "select-all" => TextEditor::select_all,
            "special-characters" => TextEditor::special_characters,
            _ => return false,
        };
        run(&editor);
        true
    }

    /// The chart whose data are edited: the one selected, when it may change and
    /// has data of its own.
    fn chart(&self) -> Option<(TextEditor, NodeId, Arc<Chart>)> {
        let editor = (self.of)()?;
        let chart = editor.selected_chart()?;
        let of = *editor.selected_objects().first()?;
        editor.edits_chart_data().then_some((editor, of, chart))
    }

    /// Shows the data of the selected chart as they are now, or closes the panel
    /// when there is none.
    pub(crate) fn follow(self: &Rc<Self>) {
        if self.busy.get() || !self.root.is_visible() {
            return;
        }
        let Some((_, of, chart)) = self.chart() else {
            let grid = self.grid.borrow().clone();
            let editor = grid.filter(|grid| grid.editor.has_focus());
            self.hide();
            if let Some(editor) = editor.and_then(|_| (self.of)()) {
                editor.focus();
            }
            return;
        };
        self.show_series(&chart);
        let same = self.shown.borrow().as_ref().is_some_and(|shown| {
            shown.of == of
                && shown.chart.data == chart.data
                && shown.chart.series_in_rows == chart.series_in_rows
        });
        if same {
            if let Some(shown) = self.shown.borrow_mut().as_mut() {
                shown.chart = chart;
            }
        } else {
            self.fill(of, chart);
        }
    }

    /// Shows which lines are the series, with their colors.
    fn show_series(&self, chart: &Chart) {
        let was = self.busy.replace(true);
        let rows = chart.series_in_rows;
        self.series
            .set_active_name(Some(if rows { "rows" } else { "columns" }));
        self.busy.set(was);
        let points = chart.point_series();
        let drawn = |s| !chart.kind.has_x_values() || points.iter().any(|point| point.y == s);
        let colors = (0..chart.series_count())
            .map(|s| drawn(s).then(|| chart.style(s).color()))
            .collect();
        if let Some(grid) = &*self.grid.borrow() {
            grid.editor.show_samples(Samples { rows, colors });
        }
    }

    /// Fills the table with the data of a chart.
    fn fill(self: &Rc<Self>, of: NodeId, chart: Arc<Chart>) {
        let Some(Grid { editor, table }) = self.grid.borrow().clone() else {
            return;
        };
        let was = self.busy.replace(true);
        // What was typed is of the data that go away.
        editor.close_cell_editor(false);
        if let Some(main) = (self.of)() {
            let language = main.document_language();
            if editor.document_language() != language {
                editor.set_document_language(language);
            }
        }
        if editor.table_of(table).is_none() {
            // The table itself was deleted.
            editor.undo();
        }
        if editor.selected_cells().is_none() {
            editor.select_cell(table, self.last.get());
        }
        let same = matches!(&*self.shown.borrow(), Some(shown) if shown.of == of);
        let kept = editor.table_of(table).filter(|_| same);
        let new = desk_model::chart_grid(&chart, kept.as_deref());
        editor.change_table("Edit Chart Data", |table, _| *table = new);
        self.busy.set(was);
        let table = editor.table_of(table);
        let shown = table.map(|table| Shown { of, chart, table });
        self.shown.replace(shown);
    }

    /// Puts in the chart what changed in the table.
    fn read(self: &Rc<Self>) {
        let Some(Grid { editor, table }) = self.grid.borrow().clone() else {
            return;
        };
        if self.busy.get() || !self.root.is_visible() {
            return;
        }
        let Some((main, of, chart)) = self.chart() else {
            return;
        };
        let was = match &*self.shown.borrow() {
            Some(shown) if shown.of == of => shown.table.clone(),
            _ => return,
        };
        let now = editor.table_of(table);
        if now.as_ref().is_some_and(|now| Arc::ptr_eq(now, &was)) {
            return;
        }
        let mut new = (*chart).clone();
        let read = now.as_ref().is_some_and(|now| {
            let values = editor.table_values(now);
            desk_model::read_chart_grid(&mut new, now, &was, &values, &editor.locale())
        });
        if let Some(now) = now.filter(|_| read) {
            let was = self.busy.replace(true);
            main.change_chart("Edit Chart Data", |chart| *chart = new.clone());
            self.busy.set(was);
            self.show_series(&new);
            let whole = desk_model::chart_grid(&new, Some(&now)) == *now;
            let chart = Arc::new(new);
            let shown = Shown {
                of,
                chart,
                table: now,
            };
            self.shown.replace(Some(shown));
            if whole {
                return;
            }
        }
        // A text among the values, a formula, a row at the end or a table that
        // lost its names: the table is filled again, once the key that did it is
        // done and before the next.
        let weak = Rc::downgrade(self);
        glib::idle_add_local_full(glib::Priority::HIGH, move || {
            if let Some(this) = weak.upgrade() {
                this.settle();
            }
            glib::ControlFlow::Break
        });
    }

    /// Fills the table again, unless a cell is being typed in: then the change
    /// that ends it does.
    fn settle(self: &Rc<Self>) {
        let typing = {
            let grid = self.grid.borrow();
            grid.as_ref().is_some_and(|grid| grid.editor.takes_escape())
        };
        if typing || !self.root.is_visible() {
            return;
        }
        if let Some((_, of, chart)) = self.chart() {
            self.fill(of, chart);
        }
    }

    /// The table of the panel, made at the first time.
    fn make_grid(self: &Rc<Self>) -> Grid {
        if let Some(grid) = &*self.grid.borrow() {
            return grid.clone();
        }
        let view = DocumentView::new();
        view.widget().set_vexpand(true);
        self.root.append(view.widget());
        crate::formatting::labelled(view.area(), &tr("Chart Data"));
        self.menu.set_parent(view.area());
        let menu = self.menu.clone();
        view.area().connect_destroy(move |_| menu.unparent());
        let mut sheet = Editor::new(Document::new_spreadsheet("", ""));
        let object = sheet.document().objects().iter().next().cloned();
        let object = object.expect("a new spreadsheet has a table");
        let table = object.id;
        let frame = Frame {
            x: Length::from_pt(PLACE.0),
            y: Length::from_pt(PLACE.1),
            ..object.frame
        };
        let placed = sheet.edit("", |edit| edit.place_object(table, object.anchor, frame));
        placed.expect("the table of a new spreadsheet may move");
        let editor = TextEditor::new(&view, sheet.document().clone());
        let grid = Grid {
            table,
            editor: editor.clone(),
        };
        self.grid.replace(Some(grid.clone()));
        let weak = Rc::downgrade(self);
        editor.connect_changed(move || {
            if let Some(this) = weak.upgrade() {
                this.read();
            }
        });
        let weak = Rc::downgrade(self);
        editor.connect_selection_changed(move || {
            if let Some(this) = weak.upgrade() {
                this.keep_cell();
            }
        });
        let weak = Rc::downgrade(self);
        editor.connect_bar_menu(move |x, y| {
            if let Some(this) = weak.upgrade() {
                this.open_menu(x, y);
            }
        });
        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_SECONDARY)
            .build();
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |click, _, x, y| {
            click.set_state(gtk::EventSequenceState::Claimed);
            if let Some(this) = weak.upgrade() {
                let editor = this.grid.borrow().as_ref().map(|grid| grid.editor.clone());
                if let Some(editor) = editor {
                    editor.focus();
                    editor.select_object_at(x, y);
                }
                this.open_menu(x, y);
            }
        });
        view.area().add_controller(click);
        grid
    }

    /// Remembers the cell chosen, and chooses it again when a press beside the
    /// table leaves none.
    fn keep_cell(self: &Rc<Self>) {
        let Some(Grid { editor, table }) = self.grid.borrow().clone() else {
            return;
        };
        if let Some(cells) = editor.selected_cells() {
            self.last.set(cells.focus);
        } else if !self.busy.get() && !editor.takes_escape() {
            let weak = Rc::downgrade(self);
            glib::idle_add_local_once(move || {
                let Some(this) = weak.upgrade() else { return };
                if editor.selected_cells().is_none() && !editor.takes_escape() {
                    editor.select_cell(table, this.last.get());
                }
            });
        }
    }

    /// Opens at a point of the table the menu of what is there.
    fn open_menu(&self, x: f64, y: f64) {
        let Some(Grid { editor, .. }) = self.grid.borrow().clone() else {
            return;
        };
        let menu = self.menu_of(&editor, editor.bar_menu_at(x, y));
        self.menu.set_menu_model(Some(&menu));
        let at = gdk::Rectangle::new(x as i32, y as i32, 1, 1);
        self.menu.set_pointing_to(Some(&at));
        self.menu.popup();
    }

    /// The menu of the cells chosen, from a bar or from the cells themselves.
    fn menu_of(&self, editor: &TextEditor, bar: Option<crate::BarMenu>) -> gio::Menu {
        let sections = match bar {
            Some(crate::BarMenu::Row) => ROW,
            Some(crate::BarMenu::Column) => COLUMN,
            _ => CELL,
        };
        // The names stay first, and are not deleted.
        let (first_row, first_column) =
            (editor.header_selected(true), editor.header_selected(false));
        for (name, on) in [
            ("row-above", !first_row),
            ("delete-row", !first_row),
            ("column-before", !first_column),
            ("delete-column", !first_column),
            ("paste", crate::window::can_paste(&self.root)),
        ] {
            let action = self.actions.lookup_action(name);
            if let Some(action) = action.and_downcast::<gio::SimpleAction>() {
                action.set_enabled(on);
            }
        }
        let menu = gio::Menu::new();
        for names in sections {
            let section = gio::Menu::new();
            for name in *names {
                let command = COMMANDS.iter().find(|(of, ..)| of == name);
                let label = command.map(|(_, action, _)| match *action {
                    // The key of the one in the register is that of Add Row Above.
                    "win.select-all" => tr("_Select All"),
                    action => commands::label(action),
                });
                section.append(label.as_deref(), Some(&format!("chart-data.{name}")));
            }
            menu.append_section(None, &section);
        }
        menu
    }
}

#[cfg(test)]
#[path = "chart_data_test.rs"]
mod tests;
