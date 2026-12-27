// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Conditional Highlighting in the Cell tab: the rules of the selected cells
//! (T090, B-122-look-of-tables), as the mockups `format-cell-rules` and
//! `popover-rules` draw them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use desk_model::NodeId;
use desk_model::table::{
    Condition, DateStyle, DateUnit, DurationStyle, Format, FromToday, Locale, MOST_UNITS, Negative,
    Num, Operand, Rgba, Rule, RuleKind, RuleStyle, TimeStyle, Value, parse_date, parse_duration,
    parse_number,
};
use gtk::{gdk, gio, glib};

use crate::color_popover::{set_swatch, swatch};
use crate::editing::{CellSelection, TextEditor};
use crate::fill_rows::{color_row, combo, spin};
use crate::formatting::{EditorOf, from_gdk, labelled, to_gdk};
use crate::gallery_pane::dropped_at;
use crate::i18n::{n_, tr, trn};
use crate::rows;

type EditorAction = fn(&TextEditor);

/// What a dragged rule says before its number.
const DRAGGED: &str = "desk-rule:";

/// The tabs of Choose a Rule, with their tests.
const KINDS: [(RuleKind, &str, &[&str]); 5] = [
    (
        RuleKind::Number,
        n_("Number"),
        &[
            n_("equal to"),
            n_("not equal to"),
            n_("greater than"),
            n_("greater than or equal to"),
            n_("less than"),
            n_("less than or equal to"),
            n_("is positive"),
            n_("is negative"),
            n_("between"),
            n_("not between"),
        ],
    ),
    (
        RuleKind::Text,
        n_("Text"),
        &[
            n_("is"),
            n_("is not"),
            n_("starts with"),
            n_("does not start with"),
            n_("ends with"),
            n_("does not end with"),
            n_("contains"),
            n_("does not contain"),
        ],
    ),
    (
        RuleKind::Date,
        n_("Date"),
        &[
            n_("yesterday"),
            n_("today"),
            n_("tomorrow"),
            n_("in this"),
            n_("in the next"),
            n_("in the last"),
            n_("exactly"),
            n_("before"),
            n_("after"),
            "between",
            n_("the date"),
            n_("before the date"),
            n_("after the date"),
            n_("in the range"),
        ],
    ),
    (
        RuleKind::Duration,
        n_("Duration"),
        &[
            "equal to",
            "not equal to",
            "greater than",
            "greater than or equal to",
            "less than",
            "less than or equal to",
            "between",
            "not between",
        ],
    ),
    (
        RuleKind::Cell,
        n_("Cell"),
        &[
            n_("is blank"),
            n_("is not blank"),
            n_("is checked"),
            n_("is not checked"),
            n_("is TRUE"),
            n_("is FALSE"),
        ],
    ),
];

/// The units of time of a rule of dates.
const UNITS: [(DateUnit, &str); 4] = [
    (DateUnit::Days, n_("Days")),
    (DateUnit::Weeks, n_("Weeks")),
    (DateUnit::Months, n_("Months")),
    (DateUnit::Years, n_("Years")),
];

/// The looks of Style, before Custom Style: six of letters and six fills.
const LOOKS: [(&str, Look); 12] = [
    (n_("Italic"), Look::Italic),
    (n_("Bold"), Look::Bold),
    (n_("Red Text"), Look::Text(Rgba::rgb(0xc0, 0x1c, 0x28))),
    (n_("Green Text"), Look::Text(Rgba::rgb(0x26, 0xa2, 0x69))),
    (n_("Blue Text"), Look::Text(Rgba::rgb(0x1a, 0x5f, 0xb4))),
    (n_("Gray Text"), Look::Text(Rgba::rgb(0x77, 0x76, 0x7b))),
    (n_("Red Fill"), Look::Fill(Rgba::rgb(0xf6, 0x61, 0x51))),
    (n_("Orange Fill"), Look::Fill(Rgba::rgb(0xff, 0xbe, 0x6f))),
    (n_("Yellow Fill"), Look::Fill(Rgba::rgb(0xf9, 0xf0, 0x6b))),
    (n_("Green Fill"), Look::Fill(Rgba::rgb(0x8f, 0xf0, 0xa4))),
    (n_("Teal Fill"), Look::Fill(Rgba::rgb(0x93, 0xdd, 0xc2))),
    (n_("Blue Fill"), Look::Fill(Rgba::rgb(0x99, 0xc1, 0xf1))),
];

/// The look that a rule starts with.
const FIRST_LOOK: usize = 6;

#[derive(Clone, Copy)]
enum Look {
    Italic,
    Bold,
    Text(Rgba),
    Fill(Rgba),
}

impl Look {
    fn style(self) -> RuleStyle {
        let mut style = RuleStyle::default();
        match self {
            Self::Italic => style.italic = Some(true),
            Self::Bold => style.bold = Some(true),
            Self::Text(color) => style.text_color = Some(color),
            Self::Fill(color) => style.fill = Some(color),
        }
        style
    }
}

/// The tests of a kind of rule.
fn tests_of(kind: RuleKind) -> &'static [&'static str] {
    KINDS
        .iter()
        .find(|(of, ..)| *of == kind)
        .map_or(&[], |(_, _, tests)| tests)
}

/// The test of [`KINDS`] that a condition is.
fn test_of(kind: RuleKind, condition: &Condition) -> &'static str {
    let dates = kind == RuleKind::Date;
    match condition {
        Condition::Equal(_) if dates => "the date",
        Condition::Less(_) if dates => "before the date",
        Condition::Greater(_) if dates => "after the date",
        Condition::Between(..) if dates => "in the range",
        Condition::Equal(_) => "equal to",
        Condition::NotEqual(_) => "not equal to",
        Condition::Greater(_) => "greater than",
        Condition::GreaterOrEqual(_) => "greater than or equal to",
        Condition::Less(_) => "less than",
        Condition::LessOrEqual(_) => "less than or equal to",
        Condition::Positive => "is positive",
        Condition::Negative => "is negative",
        Condition::Between(..) | Condition::BetweenDays(..) => "between",
        Condition::NotBetween(..) => "not between",
        Condition::TextIs(_) => "is",
        Condition::TextIsNot(_) => "is not",
        Condition::StartsWith(_) => "starts with",
        Condition::DoesNotStartWith(_) => "does not start with",
        Condition::EndsWith(_) => "ends with",
        Condition::DoesNotEndWith(_) => "does not end with",
        Condition::Contains(_) => "contains",
        Condition::DoesNotContain(_) => "does not contain",
        Condition::Yesterday => "yesterday",
        Condition::Today => "today",
        Condition::Tomorrow => "tomorrow",
        Condition::InThis(_) => "in this",
        Condition::InNext(..) => "in the next",
        Condition::InLast(..) => "in the last",
        Condition::OnDay(_) => "exactly",
        Condition::BeforeDay(_) => "before",
        Condition::AfterDay(_) => "after",
        Condition::Empty => "is blank",
        Condition::NotEmpty => "is not blank",
        Condition::Checked => "is checked",
        Condition::NotChecked => "is not checked",
        Condition::True => "is TRUE",
        Condition::False => "is FALSE",
    }
}

/// The values of a condition, which go from one test to the next.
struct Parts {
    operands: [Operand; 2],
    days: [FromToday; 2],
}

impl Parts {
    fn of(condition: &Condition) -> Self {
        let mut given = condition.operands().into_iter().cloned();
        let mut operand = || given.next().unwrap_or(Operand::Text(String::new()));
        let day = |count, unit| FromToday {
            count,
            unit,
            ago: true,
        };
        let days = match condition {
            Condition::InThis(unit) => [day(1, *unit); 2],
            Condition::InNext(count, unit) | Condition::InLast(count, unit) => {
                [day(*count, *unit); 2]
            }
            Condition::OnDay(day) | Condition::BeforeDay(day) | Condition::AfterDay(day) => {
                [*day; 2]
            }
            Condition::BetweenDays(from, to) => [*from, *to],
            _ => [day(1, DateUnit::Weeks); 2],
        };
        Self {
            operands: [operand(), operand()],
            days,
        }
    }

    /// The condition that a test makes of them; none for another name.
    fn make(self, kind: RuleKind, test: &str) -> Option<Condition> {
        let Self {
            operands: [a, b],
            days: [from, to],
        } = self;
        Some(match test {
            "between" if kind == RuleKind::Date => Condition::BetweenDays(from, to),
            "equal to" | "the date" => Condition::Equal(a),
            "not equal to" => Condition::NotEqual(a),
            "greater than" | "after the date" => Condition::Greater(a),
            "greater than or equal to" => Condition::GreaterOrEqual(a),
            "less than" | "before the date" => Condition::Less(a),
            "less than or equal to" => Condition::LessOrEqual(a),
            "is positive" => Condition::Positive,
            "is negative" => Condition::Negative,
            "between" | "in the range" => Condition::Between(a, b),
            "not between" => Condition::NotBetween(a, b),
            "is" => Condition::TextIs(a),
            "is not" => Condition::TextIsNot(a),
            "starts with" => Condition::StartsWith(a),
            "does not start with" => Condition::DoesNotStartWith(a),
            "ends with" => Condition::EndsWith(a),
            "does not end with" => Condition::DoesNotEndWith(a),
            "contains" => Condition::Contains(a),
            "does not contain" => Condition::DoesNotContain(a),
            "yesterday" => Condition::Yesterday,
            "today" => Condition::Today,
            "tomorrow" => Condition::Tomorrow,
            // Every day is in this day.
            "in this" => Condition::InThis(match from.unit {
                DateUnit::Days => DateUnit::Weeks,
                unit => unit,
            }),
            "in the next" => Condition::InNext(from.count, from.unit),
            "in the last" => Condition::InLast(from.count, from.unit),
            "exactly" => Condition::OnDay(from),
            "before" => Condition::BeforeDay(from),
            "after" => Condition::AfterDay(from),
            "is blank" => Condition::Empty,
            "is not blank" => Condition::NotEmpty,
            "is checked" => Condition::Checked,
            "is not checked" => Condition::NotChecked,
            "is TRUE" => Condition::True,
            "is FALSE" => Condition::False,
            _ => return None,
        })
    }
}

/// The text of a value of a rule, as it is typed.
fn text_of(operand: &Operand, kind: RuleKind, locale: &Locale) -> String {
    let (value, format) = match operand {
        Operand::Text(text) => return text.clone(),
        Operand::Cell(_) | Operand::Of(..) | Operand::Deleted => {
            return operand.address().unwrap_or_default();
        }
        Operand::Number(Num(n)) => match kind {
            RuleKind::Date => (
                Value::Date(*n),
                Format::DateTime {
                    date: DateStyle::Short,
                    time: TimeStyle::None,
                },
            ),
            RuleKind::Duration => (
                Value::Duration(*n),
                Format::Duration {
                    style: DurationStyle::Compact,
                    units: None,
                },
            ),
            _ => (
                Value::Number(*n),
                Format::Number {
                    decimals: None,
                    thousands: true,
                    negative: Negative::Minus,
                },
            ),
        },
    };
    format.show(&value, locale).text
}

/// The value that a text typed in a rule is; none for no text, or for one that
/// is of another kind.
fn typed(text: &str, kind: RuleKind, of_a_cell: bool, editor: &TextEditor) -> Option<Operand> {
    let locale = &editor.locale();
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if of_a_cell {
        return editor.cell_of_rule(trimmed);
    }
    let number = match kind {
        RuleKind::Number => parse_number(trimmed, locale).map(|(n, _)| n),
        RuleKind::Date => parse_date(trimmed, locale),
        RuleKind::Duration => parse_duration(trimmed, &Format::Automatic, locale),
        _ => return Some(Operand::Text(text.to_owned())),
    };
    number.map(|n| Operand::Number(Num(n)))
}

/// So many units of time.
fn span(count: u32, unit: DateUnit) -> String {
    let n = u64::from(count);
    let text = match unit {
        DateUnit::Days => trn("{n} day", "{n} days", n),
        DateUnit::Weeks => trn("{n} week", "{n} weeks", n),
        DateUnit::Months => trn("{n} month", "{n} months", n),
        DateUnit::Years => trn("{n} year", "{n} years", n),
    };
    text.replace("{n}", &count.to_string())
}

/// The values of a rule in words, under its name.
fn values_of(rule: &Rule, locale: &Locale) -> String {
    let kind = rule.of_kind();
    let both = |a: String, b: String| match a.is_empty() || b.is_empty() {
        true => a + &b,
        false => tr("{a} and {b}").replace("{a}", &a).replace("{b}", &b),
    };
    let day = |day: &FromToday| {
        let side = if day.ago { tr("Ago") } else { tr("From Now") };
        format!("{} · {side}", span(day.count, day.unit))
    };
    match &rule.condition {
        Condition::InThis(unit) => match unit {
            DateUnit::Days => tr("Day"),
            DateUnit::Weeks => tr("Week"),
            DateUnit::Months => tr("Month"),
            DateUnit::Years => tr("Year"),
        },
        Condition::InNext(count, unit) | Condition::InLast(count, unit) => span(*count, *unit),
        Condition::OnDay(one) | Condition::BeforeDay(one) | Condition::AfterDay(one) => day(one),
        Condition::BetweenDays(a, b) => both(day(a), day(b)),
        condition => {
            let texts = condition.operands().into_iter();
            let mut texts = texts.map(|o| text_of(o, kind, locale));
            let first = texts.next().unwrap_or_default();
            both(first, texts.next().unwrap_or_default())
        }
    }
}

/// The name of a test with that of its kind, as in "Number greater than".
fn name_of(kind: RuleKind, test: &str) -> String {
    let of = KINDS.iter().find(|(of, ..)| *of == kind);
    tr("{kind} {test}")
        .replace(
            "{kind}",
            &of.map_or_else(String::new, |(_, name, _)| tr(name)),
        )
        .replace("{test}", &tr(test))
}

/// A value to type, or that of a cell.
struct ValueRow {
    row: rows::EntryRow,
    cell: gtk::ToggleButton,
}

/// A time from today.
struct DayRow {
    count: rows::SpinRow,
    unit: rows::ComboRow,
    side: rows::ComboRow,
}

/// The rows of a rule.
struct RuleRow {
    expander: rows::ExpanderRow,
    /// The color that the rule gives, or letters in its look.
    look: (gtk::DrawingArea, gtk::Label),
    delete: gtk::Button,
    kind: Cell<Option<RuleKind>>,
    test: rows::ComboRow,
    values: [ValueRow; 2],
    days: [DayRow; 2],
    style: rows::ComboRow,
    letters: rows::ActionRow,
    toggles: [gtk::ToggleButton; 4],
    text: (rows::ActionRow, gtk::ColorDialogButton),
    fill: (rows::ActionRow, gtk::ColorDialogButton),
    /// Whether Custom Style was chosen, and its rows show with a look that
    /// has a name too.
    custom: Cell<bool>,
}

/// A part of a look that is on or off.
type Part = fn(&mut RuleStyle) -> &mut Option<bool>;

const LETTERS: [(&str, &str, Part); 4] = [
    ("format-text-bold-symbolic", n_("Bold"), |s| &mut s.bold),
    ("format-text-italic-symbolic", n_("Italic"), |s| {
        &mut s.italic
    }),
    ("format-text-underline-symbolic", n_("Underline"), |s| {
        &mut s.underline
    }),
    (
        "format-text-strikethrough-symbolic",
        n_("Strikethrough"),
        |s| &mut s.strike,
    ),
];

/// The group of the rules.
pub struct RuleRows {
    editor: EditorOf,
    group: rows::Group,
    rules: RefCell<Vec<Rc<RuleRow>>>,
    differ: rows::ActionRow,
    add: rows::ActionRow,
    choose: gtk::MenuButton,
    commands: gio::SimpleActionGroup,
    updating: Cell<bool>,
    /// Whether the next letter typed joins the last change.
    joins: Cell<bool>,
    /// The rule and the value that wait for a click on a cell.
    waiting: Cell<Option<(usize, usize)>>,
    /// The table and the cells whose rules show.
    of: Cell<(Option<NodeId>, Option<CellSelection>)>,
}

impl RuleRows {
    /// The group, for the cells selected in an editor.
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let differ = rows::ActionRow::builder()
            .title(tr("Different Rules"))
            .visible(false)
            .build();
        let combine = gtk::Button::builder()
            .label(tr("Combine Rules"))
            .action_name("rules.combine")
            .valign(gtk::Align::Center)
            .build();
        differ.add_suffix(&combine);
        let add = rows::ActionRow::builder().title(tr("Add Rule")).build();
        let choose = gtk::MenuButton::builder()
            .icon_name("list-add-symbolic")
            .tooltip_text(tr("Add Rule"))
            .valign(gtk::Align::Center)
            .build();
        labelled(&choose, &tr("Add Rule"));
        let menu = gio::Menu::new();
        menu.append(
            Some(&tr("Select Cells with Matching Rules")),
            Some("rules.select"),
        );
        menu.append(Some(&tr("Clear All Rules")), Some("rules.clear"));
        let more = gtk::MenuButton::builder()
            .icon_name("view-more-symbolic")
            .tooltip_text(tr("Rule Commands"))
            .menu_model(&menu)
            .valign(gtk::Align::Center)
            .build();
        labelled(&more, &tr("Rule Commands"));
        add.add_suffix(&choose);
        add.add_suffix(&more);
        let group = rows::Group::builder()
            .title(tr("Conditional Highlighting"))
            .build();
        group.add(&differ);
        group.add(&add);
        let commands = gio::SimpleActionGroup::new();
        group.widget().insert_action_group("rules", Some(&commands));
        let this = Rc::new(Self {
            editor,
            group,
            rules: RefCell::default(),
            differ,
            add,
            choose,
            commands,
            updating: Cell::default(),
            joins: Cell::default(),
            waiting: Cell::default(),
            of: Cell::default(),
        });
        this.choose.set_popover(Some(&this.chooser()));
        let runs: [(&str, EditorAction); 3] = [
            ("combine", TextEditor::combine_cell_rules),
            ("select", TextEditor::select_matching_rules),
            ("clear", |editor| {
                editor.change_cell_rules(Vec::clear, false)
            }),
        ];
        for (name, run) in runs {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(&this);
            action.connect_activate(move |_, _| {
                if let Some(editor) = weak.upgrade().and_then(|this| (this.editor)()) {
                    run(&editor);
                }
            });
            this.commands.add_action(&action);
        }
        this
    }

    /// The group to put in the Cell tab.
    pub fn group(&self) -> &rows::Group {
        &self.group
    }

    /// Puts the keyboard on Add Rule, for the command that shows the rules.
    pub fn focus(&self) {
        self.choose.grab_focus();
    }

    /// Choose a Rule: a list of tests in the tab of each kind.
    fn chooser(self: &Rc<Self>) -> gtk::Popover {
        let popover = gtk::Popover::new();
        let title = gtk::Label::builder()
            .label(tr("Choose a Rule"))
            .xalign(0.0)
            .css_classes(["heading"])
            .build();
        let tabs = adw::ToggleGroup::builder().css_classes(["round"]).build();
        let pages = gtk::Stack::builder()
            .vhomogeneous(false)
            .hhomogeneous(true)
            .build();
        for (kind, name, tests) in KINDS {
            let tab = adw::Toggle::builder().name(name).label(tr(name)).build();
            tabs.add(tab);
            let list = gtk::ListBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .css_classes(["boxed-list"])
                .margin_start(3)
                .margin_end(3)
                .margin_top(3)
                .margin_bottom(3)
                .valign(gtk::Align::Start)
                .build();
            labelled(&list, &tr(name));
            for test in tests {
                let row = adw::ActionRow::builder()
                    .title(tr(test))
                    .activatable(true)
                    .build();
                list.append(&row);
            }
            let (weak, shown) = (Rc::downgrade(self), popover.downgrade());
            list.connect_row_activated(move |_, row| {
                let test = usize::try_from(row.index()).ok().and_then(|i| tests.get(i));
                if let (Some(this), Some(test)) = (weak.upgrade(), test) {
                    if let Some(popover) = shown.upgrade() {
                        popover.popdown();
                    }
                    this.add_rule(kind, test);
                }
            });
            pages.add_named(&list, Some(name));
        }
        let shown = pages.downgrade();
        tabs.connect_active_name_notify(move |tabs| {
            if let (Some(pages), Some(name)) = (shown.upgrade(), tabs.active_name()) {
                pages.set_visible_child_name(&name);
            }
        });
        let scroll = gtk::ScrolledWindow::builder()
            .child(&pages)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(560)
            .build();
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();
        content.append(&title);
        content.append(&tabs);
        content.append(&scroll);
        popover.set_child(Some(&content));
        popover
    }

    /// Adds a rule after the others, and opens it when it has something to
    /// say.
    fn add_rule(&self, kind: RuleKind, test: &str) {
        let Some(editor) = (self.editor)() else {
            return;
        };
        let Some(condition) = Parts::of(&Condition::Empty).make(kind, test) else {
            return;
        };
        let rule = Rule {
            kind,
            condition,
            style: LOOKS[FIRST_LOOK].1.style(),
        };
        self.joins.set(false);
        editor.change_cell_rules(|rules| rules.push(rule.clone()), false);
        let Some(row) = self.rules.borrow().last().cloned() else {
            return;
        };
        row.expander.set_expanded(true);
        match rule.condition.operands().is_empty() {
            true => row.test.grab_focus(),
            false => row.values[0].row.grab_focus(),
        };
    }

    /// Changes a rule of the selected cells.
    fn change(&self, index: usize, joins: bool, change: impl Fn(&mut Rule)) {
        if self.updating.get() {
            return;
        }
        let Some(editor) = (self.editor)() else {
            return;
        };
        let rules = editor.cell_rules();
        let Some(rule) = rules.as_ref().and_then(|rules| rules.get(index)) else {
            return;
        };
        let mut changed = rule.clone();
        change(&mut changed);
        if changed == *rule {
            return;
        }
        let joins = joins && self.joins.get();
        editor.change_cell_rules(
            |rules| {
                if let Some(rule) = rules.get_mut(index) {
                    *rule = changed.clone();
                }
            },
            joins,
        );
    }

    /// Changes the condition of a rule by its parts.
    fn change_parts(&self, index: usize, joins: bool, change: impl Fn(&mut Parts)) {
        self.change(index, joins, |rule| {
            let kind = rule.of_kind();
            let mut parts = Parts::of(&rule.condition);
            change(&mut parts);
            if let Some(condition) = parts.make(kind, test_of(kind, &rule.condition)) {
                rule.condition = condition;
            }
        });
    }

    /// The rows are for other rules from now on: what is typed next is a step
    /// of its own, and a look with a name shows under its name.
    fn start_again(&self) {
        self.joins.set(false);
        for row in self.rules.borrow().iter() {
            row.custom.set(false);
        }
    }

    fn move_rule(&self, from: usize, to: usize) {
        let count = self.rules.borrow().len();
        if from == to || from.max(to) >= count {
            return;
        }
        let row = |at: usize| self.rules.borrow().get(at).cloned();
        let of = |at| row(at).map(|row| row.expander.is_expanded());
        let focused = row(from)
            .is_some_and(|row| row.expander.has_focus() || row.expander.focus_child().is_some());
        // The rows stay, and show the rules in their new order.
        let mut open: Vec<bool> = (0..count).filter_map(of).collect();
        let moved = open.remove(from);
        open.insert(to, moved);
        if let Some(editor) = (self.editor)() {
            self.start_again();
            editor.change_cell_rules(
                |rules| {
                    if from.max(to) < rules.len() {
                        let rule = rules.remove(from);
                        rules.insert(to, rule);
                    }
                },
                false,
            );
        }
        for (row, open) in self.rules.borrow().iter().zip(open) {
            row.expander.set_expanded(open);
        }
        if let Some(row) = row(to).filter(|_| focused) {
            row.expander.grab_focus();
        }
    }

    /// Waits for a click on a cell, whose address a value takes, or takes the
    /// address away from it.
    fn use_cell(self: &Rc<Self>, index: usize, value: usize, on: bool) {
        let Some(editor) = (self.editor)().filter(|_| !self.updating.get()) else {
            return;
        };
        if !on {
            self.waiting.set(None);
            editor.pick_cell(None);
            self.change_parts(index, false, |parts| {
                if parts.operands[value].address().is_some() {
                    parts.operands[value] = Operand::Text(String::new());
                }
            });
            self.show(&editor);
            return;
        }
        self.waiting.set(Some((index, value)));
        let weak = Rc::downgrade(self);
        editor.pick_cell(Some(Rc::new(move |cell: Operand| {
            if let Some(this) = weak.upgrade() {
                this.waiting.set(None);
                this.joins.set(false);
                this.change_parts(index, false, |parts| {
                    parts.operands[value] = cell.clone();
                });
                if let Some(editor) = (this.editor)() {
                    this.show(&editor);
                }
            }
        })));
        // The one that waited before does no more.
        self.show(&editor);
    }

    /// Takes what is typed in a value.
    fn type_value(&self, index: usize, value: usize) {
        let Some(row) = self.rules.borrow().get(index).cloned() else {
            return;
        };
        let Some(editor) = (self.editor)().filter(|_| !self.updating.get()) else {
            return;
        };
        let ValueRow { row: entry, cell } = &row.values[value];
        let kind = row.kind.get().unwrap_or_default();
        let operand = typed(&entry.text(), kind, cell.is_active(), &editor);
        match operand {
            Some(operand) => {
                entry.remove_css_class("error");
                // The address is typed, so no click is waited for.
                if self.waiting.take().is_some() {
                    editor.pick_cell(None);
                }
                self.change_parts(index, true, |parts| {
                    parts.operands[value] = operand.clone();
                });
                self.joins.set(true);
            }
            // The rule keeps its value, also while the text is replaced.
            None if entry.text().trim().is_empty() => entry.remove_css_class("error"),
            None => entry.add_css_class("error"),
        }
    }

    /// The rows of the rule at `index`.
    fn rule_row(self: &Rc<Self>, index: usize) -> Rc<RuleRow> {
        let button = |icon: &str, name: &str| {
            let button = gtk::Button::builder()
                .icon_name(icon)
                .tooltip_text(name)
                .valign(gtk::Align::Center)
                .build();
            labelled(&button, name);
            button
        };
        let toggle = |icon: &str, name: &str| crate::table_pane::toggle(icon, &tr(name));
        let expander = rows::ExpanderRow::new();
        let handle = gtk::Image::from_icon_name("list-drag-handle-symbolic");
        handle.set_cursor_from_name(Some("grab"));
        handle.set_tooltip_text(Some(&tr(
            "Drag to move the rule, or press Alt+Up or Alt+Down",
        )));
        expander.add_prefix(&handle);
        let color = swatch(to_gdk(Rgba::BLACK), 24);
        color.set_valign(gtk::Align::Center);
        color.set_overflow(gtk::Overflow::Hidden);
        color.add_css_class("desk-rule-look");
        let letters = gtk::Label::builder()
            .width_request(24)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        let look = (color, letters);
        let delete = button("user-trash-symbolic", &tr("Delete Rule"));
        // The last one stands first.
        expander.add_suffix(&look.0);
        expander.add_suffix(&look.1);
        expander.add_suffix(&delete);
        let test = combo(&tr("Test"), &[]);
        let values = [n_("Value"), n_("Second Value")].map(|name| {
            let row = rows::EntryRow::builder().title(tr(name)).build();
            let cell = toggle("desk-table-symbolic", n_("Use the Value of a Cell"));
            row.add_suffix(&cell);
            ValueRow { row, cell }
        });
        let units = UNITS.map(|(_, name)| tr(name));
        let days = [n_("Count"), n_("Second Count")].map(|name| DayRow {
            count: spin(&tr(name), 0.0, f64::from(MOST_UNITS), 1.0),
            unit: combo(&tr("Unit"), &units),
            side: combo(&tr("From Today"), &[tr("Ago"), tr("From Now")]),
        });
        let names = LOOKS.iter().map(|(name, _)| tr(name));
        let names: Vec<String> = names.chain([tr("Custom Style")]).collect();
        let style = combo(&tr("Style"), &names);
        let letters = rows::ActionRow::builder().title(tr("Letters")).build();
        let toggles = LETTERS.map(|(icon, name, _)| toggle(icon, name));
        for toggle in &toggles {
            letters.add_suffix(toggle);
        }
        let color = |title: &str, set: fn(&mut RuleStyle) -> &mut Option<Rgba>| {
            let (row, holder, shown) = color_row(&tr(title));
            let weak = Rc::downgrade(self);
            holder.connect_rgba_notify(move |holder| {
                if let Some(this) = weak.upgrade() {
                    let color = from_gdk(&holder.rgba());
                    this.change_style(index, |style| *set(style) = Some(color));
                }
            });
            let weak = Rc::downgrade(self);
            crate::color_popover::add_none(&shown, move || {
                if let Some(this) = weak.upgrade() {
                    this.change_style(index, |style| *set(style) = None);
                }
            });
            (row, holder)
        };
        let text = color(n_("Text Color"), |style| &mut style.text_color);
        let fill = color(n_("Fill Color"), |style| &mut style.fill);
        expander.add_row(&test);
        for value in &values {
            expander.add_row(&value.row);
        }
        for day in &days {
            expander.add_row(&day.count);
            expander.add_row(&day.unit);
            expander.add_row(&day.side);
        }
        expander.add_row(&style);
        expander.add_row(&letters);
        expander.add_row(&text.0);
        expander.add_row(&fill.0);
        let row = Rc::new(RuleRow {
            expander,
            look,
            delete,
            kind: Cell::default(),
            test,
            values,
            days,
            style,
            letters,
            toggles,
            text,
            fill,
            custom: Cell::default(),
        });
        self.connect(&row, index);
        self.connect_order(&row, &handle, index);
        row
    }

    fn change_style(&self, index: usize, change: impl Fn(&mut RuleStyle)) {
        self.change(index, false, |rule| change(&mut rule.style));
    }

    fn connect(self: &Rc<Self>, row: &Rc<RuleRow>, index: usize) {
        let held = Rc::downgrade(row);
        let weak = Rc::downgrade(self);
        row.delete.connect_clicked(move |_| {
            let Some(this) = weak.upgrade() else {
                return;
            };
            if let Some(editor) = (this.editor)() {
                this.start_again();
                editor.change_cell_rules(
                    |rules| {
                        if index < rules.len() {
                            rules.remove(index);
                        }
                    },
                    false,
                );
            }
        });
        let weak = Rc::downgrade(self);
        row.test.connect_selected_notify(move |test| {
            let at = test.selected() as usize;
            if let Some(this) = weak.upgrade() {
                this.change(index, false, |rule| {
                    let kind = rule.of_kind();
                    let test = tests_of(kind).get(at);
                    let made = test.and_then(|t| Parts::of(&rule.condition).make(kind, t));
                    if let Some(condition) = made {
                        rule.condition = condition;
                    }
                });
            }
        });
        for (value, ValueRow { row, cell }) in row.values.iter().enumerate() {
            let weak = Rc::downgrade(self);
            row.connect_changed(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.type_value(index, value);
                }
            });
            let weak = Rc::downgrade(self);
            row.connect_apply(move |_| {
                // What is typed next is another step, and the text shows as
                // the value is written.
                if let Some(this) = weak.upgrade() {
                    this.joins.set(false);
                    if let Some(editor) = (this.editor)() {
                        this.show(&editor);
                    }
                }
            });
            let weak = Rc::downgrade(self);
            cell.connect_toggled(move |cell| {
                if let Some(this) = weak.upgrade() {
                    this.use_cell(index, value, cell.is_active());
                }
            });
        }
        for (at, day) in row.days.iter().enumerate() {
            let weak = Rc::downgrade(self);
            day.count.connect_value_notify(move |row| {
                let count = row.value() as u32;
                if let Some(this) = weak.upgrade() {
                    this.change_parts(index, false, |parts| parts.days[at].count = count);
                }
            });
            let weak = Rc::downgrade(self);
            let model = held.clone();
            day.unit.connect_selected_notify(move |unit| {
                // Every day is in this day, so that menu starts at Weeks.
                let less = model.upgrade().is_some_and(|row| row.in_this());
                let at_unit = unit.selected() as usize + usize::from(less);
                if let (Some(this), Some((unit, _))) = (weak.upgrade(), UNITS.get(at_unit)) {
                    this.change_parts(index, false, |parts| parts.days[at].unit = *unit);
                }
            });
            let weak = Rc::downgrade(self);
            day.side.connect_selected_notify(move |side| {
                let ago = side.selected() == 0;
                if let Some(this) = weak.upgrade() {
                    this.change_parts(index, false, |parts| parts.days[at].ago = ago);
                }
            });
        }
        let weak = Rc::downgrade(self);
        row.style.connect_selected_notify(move |style| {
            let (Some(this), Some(row)) = (weak.upgrade(), held.upgrade()) else {
                return;
            };
            if this.updating.get() {
                return;
            }
            let look = LOOKS.get(style.selected() as usize);
            row.custom.set(look.is_none());
            match look {
                Some((_, look)) => this.change_style(index, |style| *style = look.style()),
                None => {
                    if let Some(editor) = (this.editor)() {
                        this.show(&editor);
                    }
                }
            }
        });
        for (toggle, (_, _, part)) in row.toggles.iter().zip(LETTERS) {
            let weak = Rc::downgrade(self);
            toggle.connect_toggled(move |toggle| {
                let on = toggle.is_active().then_some(true);
                if let Some(this) = weak.upgrade() {
                    this.change_style(index, |style| *part(style) = on);
                }
            });
        }
    }

    /// A drag of the handle, or Alt and an arrow, moves the rule.
    fn connect_order(self: &Rc<Self>, row: &RuleRow, handle: &gtk::Image, index: usize) {
        let keys = gtk::ShortcutController::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        for (key, step) in [("<Alt>Up", -1), ("<Alt>Down", 1)] {
            let weak = Rc::downgrade(self);
            keys.add_shortcut(gtk::Shortcut::new(
                gtk::ShortcutTrigger::parse_string(key),
                Some(gtk::CallbackAction::new(move |_, _| {
                    if let (Some(this), Some(to)) = (weak.upgrade(), index.checked_add_signed(step))
                    {
                        this.move_rule(index, to);
                    }
                    glib::Propagation::Stop
                })),
            ));
        }
        row.expander.add_controller(keys);
        let drag = gtk::DragSource::builder()
            .actions(gdk::DragAction::MOVE)
            .build();
        drag.connect_prepare(move |_, _, _| {
            let dragged = format!("{DRAGGED}{index}").to_value();
            Some(gdk::ContentProvider::for_value(&dragged))
        });
        handle.add_controller(drag);
        let drop = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::MOVE);
        let weak = Rc::downgrade(self);
        let target = row.expander.downgrade();
        drop.connect_drop(move |drop, value, _, y| {
            let (Some(this), Some(target)) = (weak.upgrade(), target.upgrade()) else {
                return false;
            };
            let count = this.rules.borrow().len();
            let Some(from) = crate::formatting::dragged_index(drop, value, DRAGGED, count) else {
                return false;
            };
            let after = y > f64::from(target.height()) / 2.0;
            this.move_rule(from, dropped_at(from, index, after));
            true
        });
        row.expander.add_controller(drop);
    }

    /// Shows the rules of the selected cells.
    pub fn show(self: &Rc<Self>, editor: &TextEditor) {
        let shared = editor.cell_rules();
        let of = (
            editor.selected_objects().first().copied(),
            editor.shown_cells(),
        );
        if self.of.replace(of) != of {
            self.start_again();
            // A click would give a cell to a rule of other cells.
            editor.pick_cell(None);
        }
        self.updating.set(true);
        self.differ.set_visible(shared.is_none());
        let rules = shared.unwrap_or_else(|| Arc::from([]));
        let had = self.rules.borrow().len();
        if had != rules.len() {
            let gone = self.rules.borrow_mut().split_off(rules.len().min(had));
            for row in gone {
                self.group.remove(&row.expander);
            }
            // A group takes rows at its end alone.
            self.group.remove(&self.add);
            for index in had..rules.len() {
                let row = self.rule_row(index);
                self.group.add(&row.expander);
                self.rules.borrow_mut().push(row);
            }
            self.group.add(&self.add);
        }
        if !editor.waits_for_cell() {
            self.waiting.set(None);
        }
        for (index, (rule, row)) in rules.iter().zip(self.rules.borrow().iter()).enumerate() {
            let waiting = self.waiting.get().filter(|(at, _)| *at == index);
            row.show(rule, waiting.map(|(_, value)| value), editor);
        }
        for (name, on) in [("select", !rules.is_empty()), ("clear", self.any(editor))] {
            let action = self.commands.lookup_action(name);
            if let Some(action) = action.and_downcast::<gio::SimpleAction>() {
                action.set_enabled(on);
            }
        }
        self.updating.set(false);
    }

    /// Whether some selected cell has a rule.
    fn any(&self, editor: &TextEditor) -> bool {
        editor.cell_rules().is_none_or(|rules| !rules.is_empty())
    }
}

impl RuleRow {
    /// Whether the test is In This, whose units start at weeks.
    fn in_this(&self) -> bool {
        let test = self.test.selected() as usize;
        let tests = tests_of(self.kind.get().unwrap_or_default());
        tests.get(test) == Some(&"in this")
    }

    fn show(&self, rule: &Rule, waiting: Option<usize>, editor: &TextEditor) {
        let locale = &editor.locale();
        let kind = rule.of_kind();
        let test = test_of(kind, &rule.condition);
        let title = name_of(kind, test);
        self.expander.set_title(&glib::markup_escape_text(&title));
        let values = values_of(rule, locale);
        self.expander
            .set_subtitle(&glib::markup_escape_text(&values));
        self.show_look(&rule.style);
        if self.kind.replace(Some(kind)) != Some(kind) {
            let names: Vec<String> = tests_of(kind).iter().map(|test| tr(test)).collect();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            self.test.set_names(&names);
        }
        let at = tests_of(kind).iter().position(|of| *of == test);
        self.test
            .set_selected(at.map_or(gtk::INVALID_LIST_POSITION, |at| at as u32));
        let operands = rule.condition.operands();
        for (at, ValueRow { row, cell }) in self.values.iter().enumerate() {
            row.set_visible(at < operands.len());
            let Some(operand) = operands.get(at) else {
                continue;
            };
            let of_a_cell = operand.address().is_some();
            cell.set_active(of_a_cell || waiting == Some(at));
            // A text that is being typed stays as it is.
            let own = typed(&row.text(), kind, of_a_cell, editor);
            if own.as_ref() != Some(operand) || !row.has_css_class("focused") {
                let text = text_of(operand, kind, locale);
                if row.text() != text {
                    row.set_text(&text);
                }
                row.remove_css_class("error");
            }
        }
        self.show_days(&rule.condition);
        let look = LOOKS
            .iter()
            .position(|(_, look)| look.style() == rule.style);
        let look = look.filter(|_| !self.custom.get());
        self.style.set_selected(look.unwrap_or(LOOKS.len()) as u32);
        self.letters.set_visible(look.is_none());
        self.text.0.set_visible(look.is_none());
        self.fill.0.set_visible(look.is_none());
        let mut style = rule.style.clone();
        for (toggle, (_, _, part)) in self.toggles.iter().zip(LETTERS) {
            toggle.set_active(*part(&mut style) == Some(true));
        }
        for ((_, holder), color, none) in [
            (&self.text, style.text_color, Rgba::BLACK),
            (&self.fill, style.fill, Rgba::WHITE),
        ] {
            let color = to_gdk(color.unwrap_or(none));
            if holder.rgba() != color {
                holder.set_rgba(&color);
            }
        }
    }

    fn show_days(&self, condition: &Condition) {
        let in_this = matches!(condition, Condition::InThis(_));
        let spans = matches!(condition, Condition::InNext(..) | Condition::InLast(..));
        let both = matches!(condition, Condition::BetweenDays(..));
        let away = both
            || matches!(
                condition,
                Condition::OnDay(_) | Condition::BeforeDay(_) | Condition::AfterDay(_)
            );
        let days = Parts::of(condition).days;
        let units = &UNITS[usize::from(in_this)..];
        for (at, (row, day)) in self.days.iter().zip(days).enumerate() {
            let shown = at == 0 || both;
            row.count.set_visible(shown && (spans || away));
            row.unit.set_visible(shown && (spans || away || in_this));
            row.side.set_visible(shown && away);
            rows::set_value(&row.count, f64::from(day.count));
            if row.unit.model().map(|m| m.n_items()) != Some(units.len() as u32) {
                let names: Vec<String> = units.iter().map(|(_, name)| tr(name)).collect();
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                row.unit.set_names(&names);
            }
            let at = units.iter().position(|(unit, _)| *unit == day.unit);
            row.unit.set_selected(at.unwrap_or(0) as u32);
            row.side.set_selected(u32::from(!day.ago));
        }
    }

    /// Shows the color that the rule gives the cell or its letters, or
    /// letters in its look when it gives none.
    fn show_look(&self, style: &RuleStyle) {
        let (swatch, letters) = &self.look;
        let color = style.fill.or(style.text_color);
        swatch.set_visible(color.is_some());
        letters.set_visible(color.is_none());
        if let Some(color) = color {
            set_swatch(swatch, to_gdk(color));
            return;
        }
        let mut span = String::new();
        for (on, look) in [
            (style.bold, "weight=\"bold\""),
            (style.italic, "style=\"italic\""),
            (style.underline, "underline=\"single\""),
            (style.strike, "strikethrough=\"true\""),
        ] {
            if on == Some(true) {
                span = format!("{span} {look}");
            }
        }
        letters.set_markup(&format!("<span{span}>Aa</span>"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editing::surfaces_test::{last, on_every_surface, select_cells};
    use crate::rows::Row;
    use desk_model::table::CellRef;

    fn pane(editor: &TextEditor) -> Rc<RuleRows> {
        let of = editor.clone();
        RuleRows::new(Rc::new(move || Some(of.clone())))
    }

    fn rules(editor: &TextEditor) -> Vec<Rule> {
        editor.cell_rules().unwrap().to_vec()
    }

    /// The titles of the rows of a rule that show.
    fn shown(row: &RuleRow) -> Vec<String> {
        let days = row.days.iter().flat_map(|day| {
            let mut lines = day.count.lines();
            lines.extend(day.unit.lines());
            lines.extend(day.side.lines());
            lines
        });
        let values = row.values.iter().flat_map(|value| value.row.lines());
        let mut lines = row.test.lines();
        lines.extend(values.chain(days));
        lines.extend(row.style.lines());
        for look in [&row.letters, &row.text.0, &row.fill.0] {
            lines.extend(look.lines());
        }
        lines
            .iter()
            .filter(|line| line.get_visible())
            .map(|line| line.property::<String>("title"))
            .collect()
    }

    fn number(n: f64) -> Operand {
        Operand::Number(Num(n))
    }

    /// B-122, T090, S127 (AC-1 to AC-6): each test of Choose a Rule makes its
    /// rule, with the rows that say its values.
    #[test]
    fn b122_t090_s127_each_test_makes_its_rule() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table();
                let id = last(editor);
                select_cells(editor, id, (1, 1), (2, 2));
                let pane = pane(editor);
                let mut count = 0;
                for (kind, _, tests) in KINDS {
                    for test in tests {
                        pane.show(editor);
                        pane.add_rule(kind, test);
                        pane.show(editor);
                        count += 1;
                        let on = format!("{test} of {kind:?} on a {surface}");
                        let made = rules(editor).pop().unwrap();
                        assert_eq!(rules(editor).len(), count, "{on}");
                        assert_eq!((made.of_kind(), made.kind), (kind, kind), "{on}");
                        assert_eq!(test_of(kind, &made.condition), *test, "{on}");
                        let row = pane.rules.borrow().last().unwrap().clone();
                        let values = match *test {
                            "in this" => vec!["Unit"],
                            "in the next" | "in the last" => vec!["Count", "Unit"],
                            "exactly" | "before" | "after" => vec!["Count", "Unit", "From Today"],
                            "between" if kind == RuleKind::Date => vec![
                                "Count",
                                "Unit",
                                "From Today",
                                "Second Count",
                                "Unit",
                                "From Today",
                            ],
                            "between" | "not between" | "in the range" => {
                                vec!["Value", "Second Value"]
                            }
                            _ if made.condition.operands().is_empty() => vec![],
                            _ => vec!["Value"],
                        };
                        let expected = [vec!["Test"], values, vec!["Style"]].concat();
                        assert_eq!(shown(&row), expected, "{on}");
                    }
                }
                let name = pane.rules.borrow()[2].expander.title();
                assert_eq!(name, "Number greater than");
                editor.change_cell_rules(Vec::clear, false);
                pane.show(editor);
                assert!(pane.rules.borrow().is_empty());
            });
        });
    }

    /// B-122, T090 (AC-3, AC-4, AC-5): what is typed in a value takes effect
    /// at once and is one step, and what is no value leaves the rule.
    #[test]
    fn b122_t090_a_value_takes_effect_as_it_is_typed() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table();
                let id = last(editor);
                select_cells(editor, id, (1, 1), (1, 1));
                let pane = pane(editor);
                pane.show(editor);
                pane.add_rule(RuleKind::Number, "greater than");
                pane.show(editor);
                let row = pane.rules.borrow()[0].clone();
                let of = |n: &Condition| n.operands()[0].clone();
                let value = || of(&rules(editor)[0].condition);
                for (typed, taken) in [("1", 1.0), ("10", 10.0), ("1000", 1000.0)] {
                    row.values[0].row.set_text(typed);
                    assert_eq!(value(), number(taken), "{typed} on a {surface}");
                    pane.show(editor);
                }
                row.values[0].row.set_text("1000 apples");
                assert_eq!(value(), number(1000.0), "on a {surface}");
                assert!(row.values[0].row.has_css_class("error"));
                editor.undo();
                select_cells(editor, id, (1, 1), (1, 1));
                assert_eq!(value(), Operand::Text(String::new()), "on a {surface}");
                editor.redo();
                select_cells(editor, id, (1, 1), (1, 1));
                pane.show(editor);
                assert_eq!(value(), number(1000.0), "on a {surface}");
                assert_eq!(row.expander.subtitle(), "1,000");

                // Another test keeps the value, and a date is told from today.
                let at = tests_of(RuleKind::Number)
                    .iter()
                    .position(|test| *test == "between");
                row.test.set_selected(at.unwrap() as u32);
                let empty = Operand::Text(String::new());
                let between = Condition::Between(number(1000.0), empty);
                assert_eq!(rules(editor)[0].condition, between);
                pane.show(editor);
                pane.add_rule(RuleKind::Date, "in the next");
                pane.show(editor);
                let date = pane.rules.borrow()[1].clone();
                rows::set_value(&date.days[0].count, 3.0);
                pane.show(editor);
                date.days[0].unit.set_selected(2);
                pane.show(editor);
                let next = Condition::InNext(3, DateUnit::Months);
                assert_eq!(rules(editor)[1].condition, next, "on a {surface}");
                assert_eq!(date.expander.subtitle(), "3 months");
            });
        });
    }

    /// B-122, T090 (AC-6, AC-7, AC-8, AC-10): the looks, the order of the
    /// rules, and the value of a cell.
    #[test]
    fn b122_t090_a_rule_takes_a_look_a_place_and_a_cell() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table();
                let id = last(editor);
                select_cells(editor, id, (1, 1), (1, 1));
                let pane = pane(editor);
                pane.show(editor);
                pane.add_rule(RuleKind::Number, "greater than");
                pane.show(editor);
                let row = pane.rules.borrow()[0].clone();
                let style = || rules(editor)[0].style.clone();
                for (at, (name, look)) in LOOKS.iter().enumerate() {
                    row.style.set_selected(at as u32);
                    pane.show(editor);
                    assert_eq!(style(), look.style(), "{name} on a {surface}");
                }
                row.style.set_selected(LOOKS.len() as u32);
                pane.show(editor);
                let own = ["Letters", "Text Color", "Fill Color"];
                assert!(shown(&row).ends_with(&own.map(String::from)));
                row.toggles[0].set_active(true);
                row.text.1.set_rgba(&to_gdk(Rgba::WHITE));
                pane.show(editor);
                assert_eq!(style().bold, Some(true), "on a {surface}");
                assert_eq!(style().text_color, Some(Rgba::WHITE), "on a {surface}");
                assert_eq!(style().fill, LOOKS[11].1.style().fill, "on a {surface}");

                // Custom Style, chosen here, is not of the rule of a cell that
                // has a look with a name, and each cell has its step of Undo.
                select_cells(editor, id, (2, 1), (2, 1));
                pane.show(editor);
                pane.add_rule(RuleKind::Number, "less than");
                pane.show(editor);
                let row = pane.rules.borrow()[0].clone();
                row.style.set_selected(LOOKS.len() as u32);
                row.values[0].row.set_text("7");
                pane.show(editor);
                assert!(row.letters.lines()[0].get_visible(), "on a {surface}");
                select_cells(editor, id, (2, 2), (2, 2));
                editor.change_cell_rules(
                    |rules| {
                        rules.push(Rule {
                            kind: RuleKind::Number,
                            condition: Condition::Less(number(1.0)),
                            style: LOOKS[0].1.style(),
                        });
                    },
                    false,
                );
                pane.show(editor);
                assert!(!row.letters.lines()[0].get_visible(), "on a {surface}");
                row.values[0].row.set_text("8");
                assert_eq!(rules(editor)[0].condition, Condition::Less(number(8.0)));
                editor.undo();
                select_cells(editor, id, (2, 2), (2, 2));
                assert_eq!(rules(editor)[0].condition, Condition::Less(number(1.0)));
                select_cells(editor, id, (2, 1), (2, 2));
                editor.change_cell_rules(Vec::clear, false);
                select_cells(editor, id, (1, 1), (1, 1));
                pane.show(editor);

                pane.add_rule(RuleKind::Text, "contains");
                pane.show(editor);
                let kinds = || -> Vec<RuleKind> { rules(editor).iter().map(|r| r.kind).collect() };
                pane.move_rule(1, 0);
                pane.show(editor);
                assert_eq!(kinds(), [RuleKind::Text, RuleKind::Number]);
                pane.move_rule(0, 2);
                assert_eq!(kinds(), [RuleKind::Text, RuleKind::Number]);

                // The button waits for a cell, and a second press forgets it.
                let row = pane.rules.borrow()[1].clone();
                row.values[0].cell.set_active(true);
                assert!(editor.waits_for_cell(), "on a {surface}");
                assert!(editor.picks_cell(id, (2, 0)), "on a {surface}");
                let cell = rules(editor)[1].condition.operands()[0].clone();
                assert_eq!(cell, Operand::Cell(CellRef::new(0, 2)), "on a {surface}");
                assert!(row.values[0].cell.is_active() && !editor.waits_for_cell());
                row.values[0].row.set_text("$B$1");
                pane.show(editor);
                assert_eq!(row.expander.subtitle(), "$B$1");
                row.values[0].cell.set_active(false);
                let cell = rules(editor)[1].condition.operands()[0].clone();
                assert_eq!(cell, Operand::Text(String::new()), "on a {surface}");

                pane.rules.borrow()[0].delete.emit_clicked();
                pane.show(editor);
                assert_eq!(kinds(), [RuleKind::Number], "on a {surface}");

                // Cells with other rules say so, and take the rules of all.
                select_cells(editor, id, (2, 2), (2, 2));
                pane.show(editor);
                pane.add_rule(RuleKind::Cell, "is blank");
                select_cells(editor, id, (1, 1), (2, 2));
                pane.show(editor);
                assert!(pane.differ.lines()[0].get_visible(), "on a {surface}");
                assert!(pane.rules.borrow().is_empty(), "on a {surface}");
                pane.commands.activate_action("combine", None);
                pane.show(editor);
                assert_eq!(kinds(), [RuleKind::Number, RuleKind::Cell]);
                assert!(!pane.differ.lines()[0].get_visible(), "on a {surface}");
            });
        });
    }
}
