// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The sheet of Create Custom Format and Edit Custom Format (T086, PXV-18,
//! TAB-31): a name, a type (number, date and time, or text), and the field
//! of the format with its pieces, which writes a sample as it changes. A
//! format of numbers has up to three rules, each with a format of its own.
//! The mockups are tables/514 to 516. Editing a format also moves it in the
//! menu or deletes it.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use desk_model::table::{
    CustomFormat, Format, Locale, Pattern, PatternKind, Piece, Section, Test, Value, parse_number,
};
use gtk::gio;

use crate::cell_format_pane::{SaveFormat, sample_of, strings};
use crate::editing::TextEditor;
use crate::formatting::labelled;
use crate::i18n::{n_, tr};
use crate::pattern_field::{DECIMALS, INTEGERS, PatternField, drag_piece, offered};

/// The types of the sheet, by name.
const KINDS: [(PatternKind, &str); 3] = [
    (PatternKind::Number, n_("Number")),
    (PatternKind::Date, n_("Date & Time")),
    (PatternKind::Text, n_("Text")),
];

/// The tests of a rule, by what the menu calls them.
const TESTS: [(Test, &str); 5] = [
    (Test::Less, n_("less than")),
    (Test::LessOrEqual, n_("less than or equal to")),
    (Test::Greater, n_("greater than")),
    (Test::GreaterOrEqual, n_("greater than or equal to")),
    (Test::Equal, n_("equal to")),
];

/// How many rules a format takes, as in iWork.
const MOST_RULES: usize = 3;

/// What a new format of each type starts with, as the pictures draw it.
fn start(kind: PatternKind) -> Vec<Piece> {
    let space = || Piece::Text(" ".to_owned());
    match kind {
        PatternKind::Number => vec![INTEGERS, DECIMALS],
        PatternKind::Date => vec![
            Piece::Date('d', 1),
            space(),
            Piece::Date('M', 4),
            space(),
            Piece::Date('y', 4),
        ],
        PatternKind::Text => vec![Piece::CellText],
    }
}

/// A format written on its sample.
fn sample(kind: PatternKind, pieces: Vec<Piece>, locale: &Locale) -> String {
    let pattern = Pattern {
        kind,
        sections: vec![Section {
            pieces,
            ..Section::default()
        }],
    };
    let format = Format::Custom(CustomFormat {
        name: String::new(),
        pattern: pattern.write().into(),
    });
    let shown = format.show(&sample_of(kind), locale);
    shown.left_symbol.map(|left| left + " ").unwrap_or_default() + &shown.text
}

/// A field with its sample at the right.
struct Line {
    root: gtk::Box,
    field: Rc<PatternField>,
    /// Whether the format is in red: a file can say so, and iWork has no
    /// control for it.
    red: bool,
}

/// A rule: the test, the value, and the format of the numbers it takes.
struct Rule {
    root: gtk::Box,
    heading: gtk::Label,
    delete: gtk::Button,
    test: adw::ComboRow,
    value: adw::EntryRow,
    line: Line,
}

struct Sheet {
    locale: Locale,
    dialog: adw::Dialog,
    done: gtk::Button,
    kind: adw::ComboRow,
    /// The rules, over the format of the other numbers.
    rules_box: gtk::Box,
    rules: RefCell<Vec<Rc<Rule>>>,
    otherwise: gtk::Label,
    main_box: gtk::Box,
    main: RefCell<Option<Line>>,
    pieces: gtk::FlowBox,
    add: gtk::Button,
    /// Include cell text in the format (NS-0391).
    include: adw::SwitchRow,
    include_group: adw::PreferencesGroup,
    /// The field that a click on a piece writes in: the last with the
    /// keyboard.
    active: RefCell<Weak<PatternField>>,
}

impl Sheet {
    fn new(locale: Locale) -> Rc<Self> {
        let names = KINDS.map(|(_, name)| tr(name));
        let done = gtk::Button::builder()
            .label(tr("_Done"))
            .use_underline(true)
            .css_classes(["suggested-action"])
            .build();
        let stack = || {
            gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(12)
                .build()
        };
        let include = adw::SwitchRow::builder()
            .title(tr("Include cell text in the format"))
            .build();
        let include_group = adw::PreferencesGroup::new();
        include_group.add(&include);
        Rc::new(Self {
            locale,
            dialog: adw::Dialog::builder().default_widget(&done).build(),
            done,
            kind: adw::ComboRow::builder()
                .title(tr("Type"))
                .model(&strings(&names))
                .build(),
            rules_box: stack(),
            rules: RefCell::default(),
            otherwise: gtk::Label::builder()
                .label(tr("When no rule holds"))
                .xalign(0.0)
                .css_classes(["heading"])
                .build(),
            main_box: gtk::Box::new(gtk::Orientation::Vertical, 0),
            main: RefCell::default(),
            pieces: gtk::FlowBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .homogeneous(true)
                .row_spacing(6)
                .column_spacing(6)
                .build(),
            add: gtk::Button::builder()
                .label(tr("Add Rule"))
                .halign(gtk::Align::Start)
                .css_classes(["flat"])
                .build(),
            include,
            include_group,
            active: RefCell::default(),
        })
    }

    fn chosen_kind(&self) -> PatternKind {
        KINDS
            .get(self.kind.selected() as usize)
            .map_or(PatternKind::Number, |(kind, _)| *kind)
    }

    /// A field with a format, which follows the sheet.
    fn line(self: &Rc<Self>, name: &str, section: &Section) -> Line {
        let field = PatternField::new(name, &self.locale);
        let shown = gtk::Label::builder()
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["dim-label"])
            .build();
        let root = gtk::Box::builder()
            .spacing(12)
            .css_classes(["card", "pattern-line"])
            .build();
        root.append(field.widget());
        root.append(&shown);
        let (weak, of) = (Rc::downgrade(self), Rc::downgrade(&field));
        field.connect_changed(move || {
            if let (Some(sheet), Some(field)) = (weak.upgrade(), of.upgrade()) {
                shown.set_text(&sample(sheet.chosen_kind(), field.pieces(), &sheet.locale));
                sheet.changed();
            }
        });
        let focus = gtk::EventControllerFocus::new();
        let (weak, of) = (Rc::downgrade(self), Rc::downgrade(&field));
        focus.connect_enter(move |_| {
            if let Some(sheet) = weak.upgrade() {
                *sheet.active.borrow_mut() = of.clone();
            }
        });
        field.widget().add_controller(focus);
        field.set_pieces(&section.pieces);
        Line {
            root,
            field,
            red: section.red,
        }
    }

    /// What depends on the formats: whether Done works, and the switch of
    /// the text of the cell.
    fn changed(self: &Rc<Self>) {
        let main = self.main.borrow();
        let Some(main) = &*main else { return };
        let pieces = main.field.pieces();
        let with_text = pieces.contains(&Piece::CellText);
        if self.include.is_active() != with_text {
            self.include.set_active(with_text);
        }
        let numbers = self
            .rules
            .borrow()
            .iter()
            .all(|rule| self.value_of(rule).is_some());
        // A date with no part of a date would be read as another type.
        let whole = match self.chosen_kind() {
            PatternKind::Date => pieces.iter().any(|p| matches!(p, Piece::Date(..))),
            _ => !pieces.is_empty(),
        };
        self.done.set_sensitive(whole && numbers);
    }

    /// The number of a rule, when what is typed is one.
    fn value_of(&self, rule: &Rule) -> Option<f64> {
        parse_number(rule.value.text().trim(), &self.locale).map(|(value, _)| value)
    }

    /// Shows a type with its format, its rules and its pieces.
    fn show(self: &Rc<Self>, kind: PatternKind, sections: &[Section]) {
        for rule in self.rules.take() {
            self.rules_box.remove(&rule.root);
        }
        if let Some(old) = self.main.take() {
            self.main_box.remove(&old.root);
        }
        let plain = sections.iter().find(|s| s.rule.is_none());
        let line = self.line(&tr("Format"), &plain.cloned().unwrap_or_default());
        self.main_box.append(&line.root);
        *self.active.borrow_mut() = Rc::downgrade(&line.field);
        *self.main.borrow_mut() = Some(line);
        for section in sections.iter().filter(|s| s.rule.is_some()) {
            self.add_rule(section);
        }
        self.pieces.remove_all();
        self.pieces.set_max_children_per_line(match kind {
            PatternKind::Date => 2,
            _ => 3,
        });
        for (name, piece) in offered(kind, &self.locale) {
            let button = gtk::Button::builder()
                .label(&name)
                .css_classes(["pill"])
                .focus_on_click(false)
                .build();
            drag_piece(&button, &piece);
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(sheet) = weak.upgrade()
                    && let Some(field) = sheet.active.borrow().upgrade()
                {
                    field.insert(&piece);
                }
            });
            let child = gtk::FlowBoxChild::builder()
                .child(&button)
                .focusable(false)
                .build();
            self.pieces.insert(&child, -1);
        }
        self.dialog.set_content_width(match kind {
            PatternKind::Date => 540,
            _ => 460,
        });
        self.include_group.set_visible(kind == PatternKind::Text);
        self.number_rules();
        self.changed();
    }

    /// The headings of the rules, and Add Rule, which stops at three.
    fn number_rules(&self) {
        let rules = self.rules.borrow();
        for (i, rule) in rules.iter().enumerate() {
            let n = (i + 1).to_string();
            rule.heading.set_label(&tr("Rule {n}").replace("{n}", &n));
            labelled(&rule.delete, &tr("Delete Rule {n}").replace("{n}", &n));
        }
        self.otherwise.set_visible(!rules.is_empty());
        self.rules_box.set_visible(!rules.is_empty());
        self.add
            .set_visible(self.chosen_kind() == PatternKind::Number);
        self.add.set_sensitive(rules.len() < MOST_RULES);
    }

    fn add_rule(self: &Rc<Self>, section: &Section) {
        let (test, value) = section.rule.unwrap_or((Test::Less, 0.0));
        let mut names: Vec<String> = TESTS.iter().map(|(_, name)| tr(name)).collect();
        let at = TESTS.iter().position(|(t, _)| *t == test);
        // A test of LibreOffice that iWork does not have.
        if at.is_none() {
            names.push(tr("not equal to"));
        }
        let heading = gtk::Label::builder()
            .xalign(0.0)
            .hexpand(true)
            .css_classes(["heading"])
            .build();
        let delete = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .css_classes(["flat"])
            .build();
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        head.append(&heading);
        head.append(&delete);
        let test = adw::ComboRow::builder()
            .title(tr("When the Value Is"))
            .model(&strings(&names))
            .selected(at.unwrap_or(TESTS.len()) as u32)
            .build();
        let shown = Format::Automatic.show(&Value::Number(value), &self.locale);
        let value = adw::EntryRow::builder()
            .title(tr("Value"))
            .text(shown.text)
            .build();
        let group = adw::PreferencesGroup::new();
        group.add(&test);
        group.add(&value);
        let line = self.line(&tr("Format of the rule"), section);
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .build();
        root.append(&head);
        root.append(&group);
        root.append(&line.root);
        self.rules_box.append(&root);
        let rule = Rc::new(Rule {
            root,
            heading,
            delete,
            test,
            value,
            line,
        });
        let (weak, of) = (Rc::downgrade(self), Rc::downgrade(&rule));
        rule.value.connect_changed(move |value| {
            if let (Some(sheet), Some(rule)) = (weak.upgrade(), of.upgrade()) {
                if sheet.value_of(&rule).is_some() {
                    value.remove_css_class("error");
                } else {
                    value.add_css_class("error");
                }
                sheet.changed();
            }
        });
        let (weak, of) = (Rc::downgrade(self), Rc::downgrade(&rule));
        rule.delete.connect_clicked(move |_| {
            if let (Some(sheet), Some(rule)) = (weak.upgrade(), of.upgrade()) {
                sheet.rules_box.remove(&rule.root);
                sheet.rules.borrow_mut().retain(|r| !Rc::ptr_eq(r, &rule));
                if let Some(main) = &*sheet.main.borrow() {
                    main.field.widget().grab_focus();
                }
                sheet.number_rules();
                sheet.changed();
            }
        });
        self.rules.borrow_mut().push(rule);
        self.number_rules();
    }

    /// The pattern of what the sheet shows.
    fn pattern(&self) -> String {
        let mut sections = Vec::new();
        for rule in &*self.rules.borrow() {
            let test = TESTS.get(rule.test.selected() as usize);
            sections.push(Section {
                rule: Some((
                    test.map_or(Test::Different, |(test, _)| *test),
                    self.value_of(rule).unwrap_or_default(),
                )),
                red: rule.line.red,
                pieces: rule.line.field.pieces(),
            });
        }
        if let Some(main) = &*self.main.borrow() {
            sections.push(Section {
                rule: None,
                red: main.red,
                pieces: main.field.pieces(),
            });
        }
        let pattern = Pattern {
            kind: self.chosen_kind(),
            sections,
        };
        pattern.write()
    }
}

/// The formats of a pattern for the sheet: those of the numbers under zero
/// and of zero that a file has with no rule become rules, after the others.
fn as_rules(pattern: &Pattern) -> Vec<Section> {
    let sections = pattern.sections.iter().cloned();
    let (mut rules, mut plain): (Vec<_>, Vec<_>) = sections.partition(|s| s.rule.is_some());
    let tests = [Test::Less, Test::Equal];
    for (section, test) in plain.iter_mut().skip(1).zip(tests) {
        section.rule = Some((test, 0.0));
    }
    plain.truncate(3);
    rules.append(&mut plain);
    rules
}

/// The name of a new format: the first number that no other has.
fn new_name(formats: &[CustomFormat]) -> String {
    (1..)
        .map(|n: usize| tr("Custom Format {n}").replace("{n}", &n.to_string()))
        .find(|name| formats.iter().all(|f| f.name != *name))
        .unwrap_or_default()
}

/// Shows the sheet over `parent`: for a new format, or for the format at
/// `index` of the document. `save` keeps what it makes.
pub(crate) fn present(
    parent: &impl IsA<gtk::Widget>,
    editor: &TextEditor,
    index: Option<usize>,
    save: SaveFormat,
) {
    let formats = editor.custom_formats();
    let editing = index.and_then(|i| formats.get(i).cloned());
    let sheet = Sheet::new(editor.locale());
    let name = adw::EntryRow::builder().title(tr("Name")).build();
    let about = adw::PreferencesGroup::new();
    about.add(&name);
    about.add(&sheet.kind);
    match &editing {
        Some(format) => {
            name.set_text(&format.name);
            let pattern = Pattern::read(&format.pattern);
            let at = KINDS.iter().position(|(kind, _)| *kind == pattern.kind);
            sheet.kind.set_selected(at.unwrap_or(0) as u32);
            // Another type is another format, as in iWork (PS-3220).
            sheet.kind.set_sensitive(false);
            sheet.show(pattern.kind, &as_rules(&pattern));
        }
        None => {
            name.set_text(&new_name(&formats));
            let first = |kind| Section {
                pieces: start(kind),
                ..Section::default()
            };
            sheet.show(PatternKind::Number, &[first(PatternKind::Number)]);
            let weak = Rc::downgrade(&sheet);
            sheet.kind.connect_selected_notify(move |_| {
                if let Some(sheet) = weak.upgrade() {
                    let kind = sheet.chosen_kind();
                    sheet.show(kind, &[first(kind)]);
                }
            });
        }
    }
    let hint = gtk::Label::builder()
        .label(tr("Drag a piece to the format, or type in it"))
        .xalign(0.0)
        .wrap(true)
        .css_classes(["dim-label"])
        .build();
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(6)
        .margin_bottom(18)
        .margin_start(18)
        .margin_end(18)
        .build();
    let weak = Rc::downgrade(&sheet);
    sheet.add.connect_clicked(move |_| {
        if let Some(sheet) = weak.upgrade() {
            sheet.add_rule(&Section {
                pieces: vec![INTEGERS],
                ..Section::default()
            });
            let rules = sheet.rules.borrow();
            if let Some(rule) = rules.last() {
                rule.line.field.widget().grab_focus();
            }
        }
    });
    let weak = Rc::downgrade(&sheet);
    sheet.include.connect_active_notify(move |include| {
        let Some(sheet) = weak.upgrade() else { return };
        let main = sheet.main.borrow();
        let Some(field) = main.as_ref().map(|main| main.field.clone()) else {
            return;
        };
        drop(main);
        let mut pieces = field.pieces();
        if include.is_active() && !pieces.contains(&Piece::CellText) {
            field.insert(&Piece::CellText);
        } else if !include.is_active() && pieces.contains(&Piece::CellText) {
            pieces.retain(|piece| *piece != Piece::CellText);
            field.set_pieces(&pieces);
        }
    });
    let parts: [&gtk::Widget; 8] = [
        about.upcast_ref(),
        sheet.rules_box.upcast_ref(),
        sheet.otherwise.upcast_ref(),
        sheet.main_box.upcast_ref(),
        hint.upcast_ref(),
        sheet.pieces.upcast_ref(),
        sheet.add.upcast_ref(),
        sheet.include_group.upcast_ref(),
    ];
    for part in parts {
        content.append(part);
    }
    if let Some((i, format)) = index.zip(editing.as_ref()) {
        let count = formats.len();
        content.append(&actions(parent, editor, &sheet.dialog, (i, count), format));
    }

    let title = if editing.is_some() {
        tr("Edit Custom Format")
    } else {
        tr("Create Custom Format")
    };
    let cancel = gtk::Button::with_mnemonic(&tr("_Cancel"));
    let header = adw::HeaderBar::builder()
        .show_start_title_buttons(false)
        .show_end_title_buttons(false)
        .build();
    header.pack_start(&cancel);
    header.pack_end(&sheet.done);
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&content)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .build();
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&scrolled));
    sheet.dialog.set_title(&title);
    sheet.dialog.set_child(Some(&view));
    let weak = sheet.dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(dialog) = weak.upgrade() {
            dialog.close();
        }
    });
    let dialog = sheet.dialog.clone();
    let editor = editor.clone();
    let weak = Rc::downgrade(&sheet);
    sheet.done.connect_clicked(move |_| {
        let Some(sheet) = weak.upgrade() else { return };
        let title = name.text().trim().to_owned();
        let format = CustomFormat {
            name: if title.is_empty() {
                tr("Custom Format")
            } else {
                title
            },
            pattern: sheet.pattern().into(),
        };
        save(&editor, index.filter(|_| editing.is_some()), format);
        sheet.dialog.close();
    });
    // Its parts hold each other: what holds the sheet goes when it closes.
    let held = RefCell::new(Some(sheet));
    dialog.connect_closed(move |_| {
        held.take();
    });
    dialog.present(Some(parent));
}

/// The buttons under a format that exists: its place in the menu, and
/// Delete Format (TAB-31, PS-3220).
fn actions(
    parent: &impl IsA<gtk::Widget>,
    editor: &TextEditor,
    dialog: &adw::Dialog,
    (at, count): (usize, usize),
    format: &CustomFormat,
) -> gtk::Box {
    let row = gtk::Box::builder().spacing(6).build();
    let action = |label: &str, run: Box<dyn Fn(&TextEditor)>| {
        let button = gtk::Button::builder().label(tr(label)).build();
        let editor = editor.clone();
        let dialog = dialog.downgrade();
        button.connect_clicked(move |_| {
            run(&editor);
            if let Some(dialog) = dialog.upgrade() {
                dialog.close();
            }
        });
        row.append(&button);
        button
    };
    // iWork asks first, as the cells that have the format lose it.
    let name = format.name.clone();
    let owner = parent.as_ref().clone();
    let delete = action(
        n_("Delete Format"),
        Box::new(move |e| confirm_delete(&owner, e, at, &name)),
    );
    delete.add_css_class("destructive-action");
    delete.set_hexpand(true);
    delete.set_halign(gtk::Align::Start);
    action(
        n_("Move Up"),
        Box::new(move |e| e.move_custom_format(at, false)),
    )
    .set_sensitive(at > 0);
    action(
        n_("Move Down"),
        Box::new(move |e| e.move_custom_format(at, true)),
    )
    .set_sensitive(at + 1 < count);
    row
}

/// Asks whether to delete a custom format, as Pages 15.4 does, and
/// deletes it: the cells that have it take the Automatic format (TAB-31).
fn confirm_delete(parent: &gtk::Widget, editor: &TextEditor, index: usize, name: &str) {
    let dialog = adw::AlertDialog::new(
        Some(&tr("Delete Format?")),
        Some(
            &tr("The cells that use “{name}” will take the Automatic format.")
                .replace("{name}", name),
        ),
    );
    dialog.add_response("cancel", &tr("_Cancel"));
    dialog.add_response("delete", &tr("_Delete"));
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let editor = editor.clone();
    dialog.choose(Some(parent), gio::Cancellable::NONE, move |response| {
        if response == "delete" {
            editor.delete_custom_format(index);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editing::surfaces_test::{last, on_every_surface, select_cells};

    fn section(pieces: Vec<Piece>) -> Section {
        Section {
            pieces,
            ..Section::default()
        }
    }

    fn sheet_of(kind: PatternKind, sections: &[Section]) -> Rc<Sheet> {
        let sheet = Sheet::new(Locale::en_us());
        let at = KINDS.iter().position(|(k, _)| *k == kind).unwrap();
        sheet.kind.set_selected(at as u32);
        sheet.show(kind, sections);
        sheet
    }

    fn main_of(sheet: &Sheet) -> Rc<PatternField> {
        sheet.main.borrow().as_ref().unwrap().field.clone()
    }

    /// The button of the pieces with a name.
    fn button(pieces: &gtk::FlowBox, name: &str) -> gtk::Button {
        (0..)
            .map_while(|i| {
                pieces
                    .child_at_index(i)?
                    .child()
                    .and_downcast::<gtk::Button>()
            })
            .find(|button| button.label().is_some_and(|label| label == name))
            .unwrap_or_else(|| panic!("no piece {name}"))
    }

    /// B-122, T086 (AC-13, AC-16; NS-0380, NS-0392, PS-2604, PS-3210): a
    /// click on a piece puts it at the cursor, and the sample follows.
    #[test]
    fn b122_t086_a_format_is_made_of_pieces_and_text() {
        crate::with_gtk(|| {
            let sheet = sheet_of(PatternKind::Number, &[section(start(PatternKind::Number))]);
            assert_eq!(sheet.pattern(), "#,##0.##");
            let shown = || {
                let main = sheet.main.borrow();
                let label = main.as_ref().unwrap().root.last_child().unwrap();
                label.downcast::<gtk::Label>().unwrap().text().to_string()
            };
            assert_eq!(shown(), "1,234");
            button(&sheet.pieces, "Scale").emit_clicked();
            assert_eq!(shown(), "1.23K");
            let buffer = main_of(&sheet).widget().buffer();
            buffer.insert_at_cursor(" km");
            assert_eq!(shown(), "1.23K km");
            assert_eq!(sheet.pattern(), "#,##0.##[Thousands]\"K\"\" km\"");
            // Backspace after a piece takes it away.
            buffer.place_cursor(&buffer.iter_at_offset(3));
            buffer.backspace(&mut buffer.iter_at_offset(3), true, true);
            assert_eq!(shown(), "1,234 km");
            // A format with nothing in it is no format.
            buffer.set_text("");
            assert!(!sheet.done.is_sensitive());
        });
    }

    /// B-122, T086 (AC-13; NS-0384 to NS-0389): a click on a piece opens the
    /// menu of its forms, or the list of the currencies with its search.
    #[test]
    fn b122_t086_a_piece_opens_the_menu_of_its_forms() {
        crate::with_gtk(|| {
            let dollar = Piece::Currency("$".into());
            let sheet = sheet_of(PatternKind::Number, &[section(vec![dollar, INTEGERS])]);
            let field = main_of(&sheet);
            let window = gtk::Window::builder().child(&sheet.main_box).build();
            window.present();
            let settle = || while gtk::glib::MainContext::default().iteration(false) {};
            settle();
            let open = |at: i32| {
                let buffer = field.widget().buffer();
                let anchor = buffer.iter_at_offset(at).child_anchor().unwrap();
                let pill = anchor.widgets()[0].clone().downcast::<gtk::Button>();
                pill.unwrap().emit_clicked();
                settle();
                let popover = field.widget().last_child().and_downcast::<gtk::Popover>();
                let popover = popover.expect("a popover of the field");
                // It takes its size with a frame of the window.
                let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
                while popover.height() <= 100 && std::time::Instant::now() < until {
                    gtk::glib::MainContext::default().iteration(false);
                }
                assert!(
                    popover.is_visible() && popover.height() > 100,
                    "{}",
                    popover.height()
                );
                popover
            };
            let menu = open(1);
            menu.activate_action("piece.form1", None).unwrap();
            menu.popdown();
            settle();
            assert_eq!(sheet.pattern(), "[$$]###0");
            let list = open(0);
            let content = list.child().unwrap();
            let search = content.first_child().and_downcast::<gtk::SearchEntry>();
            let search = search.unwrap();
            search.set_text("Euro");
            search.emit_by_name::<()>("search-changed", &[]);
            search.emit_activate();
            settle();
            assert_eq!(sheet.pattern(), "[$€]###0");
            window.destroy();
        });
    }

    /// B-122, T086 (AC-15; NS-0381, PS-2607): up to three rules.
    #[test]
    fn b122_t086_a_format_of_numbers_has_up_to_three_rules() {
        crate::with_gtk(|| {
            let sheet = sheet_of(PatternKind::Number, &[section(start(PatternKind::Number))]);
            assert!(!sheet.otherwise.get_visible());
            for _ in 0..MOST_RULES {
                assert!(sheet.add.is_sensitive());
                sheet.add_rule(&section(vec![INTEGERS]));
            }
            assert!(!sheet.add.is_sensitive() && sheet.otherwise.get_visible());
            let rules = sheet.rules.borrow().clone();
            rules[1].test.set_selected(3);
            rules[1].value.set_text("1,000.5");
            assert_eq!(
                sheet.pattern(),
                "[<0]#,##0;[>=1000.5]#,##0;[<0]#,##0;#,##0.##"
            );
            // What is not a number is no value.
            rules[1].value.set_text("many");
            assert!(!sheet.done.is_sensitive() && rules[1].value.has_css_class("error"));
            rules[1].delete.emit_clicked();
            assert!(sheet.done.is_sensitive() && sheet.add.is_sensitive());
            assert_eq!(sheet.rules.borrow()[1].heading.label(), "Rule 2");
            assert_eq!(sheet.pattern(), "[<0]#,##0;[<0]#,##0;#,##0.##");
        });
    }

    /// The formats that a file has with no rule are the rules that they are.
    #[test]
    fn b122_t086_formats_of_files_are_shown_as_rules() {
        let as_written = |pattern: &str| {
            let sections = as_rules(&Pattern::read(pattern));
            let kind = PatternKind::Number;
            Pattern { kind, sections }.write()
        };
        assert_eq!(as_written("0;(0)"), "0;[<0]\"(\"0\")\"");
        assert_eq!(
            as_written("0;[Red]-0;\"none\""),
            "0;[<0][Red]\"-\"0;[=0]\"none\""
        );
        assert_eq!(as_written("[>9]\"many\";0"), "[>9]\"many\";0");
        // A rule goes before those of the formats with none, as it does in the
        // cells.
        assert_eq!(
            as_written("0;(0);[>9]\"many\";\"none\""),
            "[>9]\"many\";0;[<0]\"(\"0\")\";[=0]\"none\""
        );
        crate::with_gtk(|| {
            let read = as_rules(&Pattern::read("0;(0);\"none\""));
            let sheet = sheet_of(PatternKind::Number, &read);
            assert_eq!(sheet.pattern(), "[<0]\"(\"0\")\";[=0]\"none\";0");
            // LibreOffice has a test that iWork does not.
            let sheet = sheet_of(
                PatternKind::Number,
                &as_rules(&Pattern::read("[<>1]0;\"one\"")),
            );
            assert_eq!(sheet.pattern(), "[<>1]0;\"one\"");
        });
    }

    /// B-122, T086 (AC-13; NS-0383, NS-0391, PS-2609): the text of the cell
    /// goes in and out with the switch.
    #[test]
    fn b122_t086_a_format_of_text_can_leave_the_text_out() {
        crate::with_gtk(|| {
            let sheet = sheet_of(PatternKind::Text, &[section(start(PatternKind::Text))]);
            assert!(sheet.include.is_active() && sheet.include_group.get_visible());
            assert!(!sheet.add.get_visible());
            let field = main_of(&sheet);
            field.set_pieces(&[Piece::Text("Notify: ".into()), Piece::CellText]);
            assert_eq!(sheet.pattern(), "\"Notify: \"@");
            field.set_pieces(&[Piece::Text("Notify".into())]);
            assert!(!sheet.include.is_active());
            assert_eq!(sheet.pattern(), "[Text]\"Notify\"");
        });
    }

    /// B-122, T086 (AC-14; NS-0382, NS-0390, PS-2608): the fourteen pieces
    /// of a date, each with what it writes of the sample.
    #[test]
    fn b122_t086_the_pieces_of_a_date_say_what_they_write() {
        crate::with_gtk(|| {
            let sheet = sheet_of(PatternKind::Date, &[section(Vec::new())]);
            let names: Vec<String> = offered(PatternKind::Date, &Locale::en_us())
                .into_iter()
                .map(|(name, _)| name)
                .collect();
            assert_eq!(names.len(), 14);
            for name in &names {
                button(&sheet.pieces, name).emit_clicked();
            }
            assert_eq!(sheet.pattern(), "EEEEMMMMdyyyyGDwWFHHmmssaSSS");
            let main = sheet.main.borrow();
            let label = main.as_ref().unwrap().root.last_child().unwrap();
            let shown = label.downcast::<gtk::Label>().unwrap().text();
            assert_eq!(shown, "SundayJanuary52014AD5221190809PM000");
            let field = main.as_ref().unwrap().field.clone();
            drop(main);
            assert!(sheet.done.is_sensitive());
            field.set_pieces(&[Piece::Text("today".into())]);
            assert!(!sheet.done.is_sensitive());
        });
    }

    /// B-122, T086, S125 (AC-13 to AC-16): Done keeps the format and gives
    /// it to the cells, on a page, a sheet and a slide.
    #[test]
    fn b122_t086_s125_done_gives_the_format_to_the_cells() {
        crate::with_gtk(|| {
            on_every_surface(|editor, on| {
                editor.insert_table();
                let id = last(editor);
                select_cells(editor, id, (1, 1), (1, 1));
                editor.change_cells("Number", |cell| {
                    cell.content = desk_model::table::Content::Number(desk_model::table::Num(-5.0));
                });
                let done = |sheet: &Sheet, name: &str, index| {
                    let format = CustomFormat {
                        name: name.into(),
                        pattern: sheet.pattern().into(),
                    };
                    editor.save_custom_format(index, format);
                };
                let sheet = sheet_of(PatternKind::Number, &[section(vec![INTEGERS])]);
                sheet.add_rule(&section(vec![
                    Piece::Text("(".into()),
                    INTEGERS,
                    Piece::Text(")".into()),
                ]));
                done(&sheet, "Debt", None);
                let shown = || {
                    let table = editor.table_selection().unwrap().0;
                    let locale = editor.locale();
                    let values = table.values(desk_model::table::now(), &locale);
                    table.shown(&values, 1, 1, &locale).text
                };
                assert_eq!(shown(), "(5)", "{on}");
                assert_eq!(new_name(&editor.custom_formats()), "Custom Format 1");
                // A format changed changes in its cells.
                let format = editor.custom_formats()[0].clone();
                let sheet = sheet_of(
                    PatternKind::Number,
                    &as_rules(&Pattern::read(&format.pattern)),
                );
                assert_eq!(sheet.rules.borrow().len(), 1);
                sheet.rules.borrow()[0]
                    .line
                    .field
                    .set_pieces(&[Piece::Text("owes ".into()), INTEGERS]);
                done(&sheet, "Debt", Some(0));
                assert_eq!(shown(), "owes -5", "{on}");
            });
        });
    }
}
