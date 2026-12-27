// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The group Data Format of the Cell tab (AC-1 to AC-9 of
//! docs/specs/B-122-cell-formats.md): how the selected cells write their
//! values, with the rows of the format they have.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use desk_model::table::{
    CURRENCIES, CustomFormat, DateStyle, Dial, DurationStyle, DurationUnit, Format,
    FractionPrecision, Locale, Negative, Num, PatternKind, TimeStyle, Value,
};
use gtk::{gio, glib};

use crate::editing::TextEditor;
use crate::formatting::EditorOf;
use crate::i18n::{n_, tr, trc};
use crate::rows;

mod items;
use items::ItemRows;

/// The formats of the menu after Automatic, in the order of iWork.
const FORMATS: [&str; 9] = [
    n_("Number"),
    n_("Currency"),
    n_("Percentage"),
    n_("Fraction"),
    n_("Numeral System"),
    n_("Scientific"),
    n_("Text"),
    n_("Date & Time"),
    n_("Duration"),
];

/// The controls of the menu, after the formats: they are of spreadsheets
/// alone, as in iWork (AC-23).
const CONTROLS: [&str; 5] = [
    n_("Checkbox"),
    n_("Star Rating"),
    n_("Slider"),
    n_("Stepper"),
    n_("Pop-Up Menu"),
];

/// Where the controls start in the menu.
const CONTROL: usize = FORMATS.len() + 1;

/// The place of the pop-up menu in the menu of the formats.
const POP_UP: usize = CONTROL + CONTROLS.len() - 1;

/// The formats of numbers, the first of the menu, in which a slider and a
/// stepper can write theirs.
const NUMBERS: usize = 6;

/// The largest number that a slider can be given as its range.
const FAR: f64 = 1e12;

/// The looks of the negative numbers, by what the menu calls them.
const NEGATIVES: [(Negative, &str); 4] = [
    (Negative::Minus, "−100"),
    (Negative::Red, n_("100 in Red")),
    (Negative::Parentheses, "(100)"),
    (Negative::RedParentheses, n_("(100) in Red")),
];

/// How exact a fraction can be.
pub(crate) const ACCURACIES: [(FractionPrecision, &str); 9] = [
    (FractionPrecision::UpTo(1), n_("Up to 1 Digit (3/4)")),
    (FractionPrecision::UpTo(2), n_("Up to 2 Digits (23/40)")),
    (FractionPrecision::UpTo(3), n_("Up to 3 Digits (487/853)")),
    (FractionPrecision::Exactly(2), n_("Halves (1/2)")),
    (FractionPrecision::Exactly(4), n_("Quarters (2/4)")),
    (FractionPrecision::Exactly(8), n_("Eighths (4/8)")),
    (FractionPrecision::Exactly(16), n_("Sixteenths (8/16)")),
    (FractionPrecision::Exactly(10), n_("Tenths (5/10)")),
    (FractionPrecision::Exactly(100), n_("Hundredths (50/100)")),
];

/// The units of a duration, in the order of [`DurationUnit::ALL`].
const UNITS: [&str; 6] = [
    n_("Weeks"),
    n_("Days"),
    n_("Hours"),
    n_("Minutes"),
    n_("Seconds"),
    n_("Milliseconds"),
];

/// The styles of a duration, in the order of the menu.
const DURATIONS: [DurationStyle; 3] = [
    DurationStyle::Clock,
    DurationStyle::Compact,
    DurationStyle::Full,
];

/// Seven past seven in the evening of 5 January 2014, which the menus of
/// the date and of the time write in each form.
pub(crate) const SAMPLE_DATE: f64 = 41_644.0 + 68_889.0 / 86_400.0;

/// Automatic decimals, as the row counts them.
const AUTO: f64 = -1.0;

/// The number of a menu for a format, which is not a custom one.
fn place(format: &Format) -> usize {
    match format {
        Format::Automatic | Format::Typed(_) | Format::Custom(_) => 0,
        Format::Number { .. } => 1,
        Format::Currency { .. } => 2,
        Format::Percent { .. } => 3,
        Format::Fraction { .. } => 4,
        Format::Base { .. } => 5,
        Format::Scientific { .. } => 6,
        Format::Text => 7,
        Format::DateTime { .. } => 8,
        Format::Duration { .. } => 9,
        Format::Checkbox => CONTROL,
        Format::Rating => CONTROL + 1,
        Format::Slider(_) => CONTROL + 2,
        Format::Stepper(_) => CONTROL + 3,
        Format::PopUp(_) => POP_UP,
    }
}

/// Whether a slider or a stepper can write its number in a format.
pub(crate) fn writes_numbers(format: &Format) -> bool {
    (1..=NUMBERS).contains(&place(format))
}

/// The control at a place of the menu, before it is fitted to the cells.
fn control_at(place: usize) -> Option<Format> {
    Some(match place.checked_sub(CONTROL)? {
        0 => Format::Checkbox,
        1 => Format::Rating,
        2 => Format::Slider(Arc::default()),
        3 => Format::Stepper(Arc::default()),
        4 => Format::PopUp(Arc::default()),
        _ => return None,
    })
}

/// What the formats of numbers have in common.
fn number_options(format: &Format) -> Option<(Option<u8>, bool, Negative)> {
    match format {
        Format::Number {
            decimals,
            thousands,
            negative,
        }
        | Format::Percent {
            decimals,
            thousands,
            negative,
        }
        | Format::Currency {
            decimals,
            thousands,
            negative,
            ..
        } => Some((*decimals, *thousands, *negative)),
        _ => None,
    }
}

fn decimals_of(format: &Format) -> Option<Option<u8>> {
    match format {
        Format::Scientific { decimals } => Some(*decimals),
        _ => number_options(format).map(|(decimals, ..)| decimals),
    }
}

/// The format at a place of the menu for a cell that had another. The
/// decimals, the separator and the negatives go from one format of numbers
/// to the next (AC-2), and an amount of money typed keeps its currency.
fn format_at(place: usize, before: &Format, currency: &str) -> Format {
    let before = before.written();
    let currency = match before {
        Format::Currency { symbol, .. } => symbol,
        _ => currency,
    };
    let (decimals, thousands, negative) =
        number_options(before).unwrap_or((decimals_of(before).flatten(), false, Negative::Minus));
    match place {
        1 => Format::Number {
            decimals,
            thousands,
            negative,
        },
        2 => Format::Currency {
            symbol: currency.to_owned(),
            decimals: decimals.or(Some(2)),
            thousands: thousands || number_options(before).is_none(),
            negative,
            accounting: false,
        },
        3 => Format::Percent {
            decimals,
            thousands,
            negative,
        },
        4 => Format::Fraction {
            precision: FractionPrecision::default(),
        },
        5 => Format::Base {
            base: 10,
            places: 0,
            twos_complement: false,
        },
        6 => Format::Scientific {
            decimals: decimals.or(Some(2)),
        },
        7 => Format::Text,
        8 => Format::DateTime {
            date: DateStyle::Short,
            time: TimeStyle::None,
        },
        9 => Format::Duration {
            style: DurationStyle::Compact,
            units: None,
        },
        _ => Format::Automatic,
    }
}

/// What has the format that the rows show and change: the selected cells, or
/// the labels of a chart.
pub(crate) struct Formatted {
    /// Its formats, each once.
    pub(crate) formats: Read<Vec<Format>>,
    /// Changes each of them.
    pub(crate) change: ChangeFormats,
    /// Keeps a custom format, at a place of the menu or as a new one, and gives
    /// it to them.
    pub(crate) save: SaveFormat,
    /// What the menu calls the format that is not chosen, if it can be so.
    pub(crate) automatic: Read<Option<String>>,
    /// The formats of the menu, by their places in [`FORMATS`] from 1.
    pub(crate) offered: Vec<usize>,
}

/// What an editor answers.
type Read<T> = Box<dyn Fn(&TextEditor) -> T>;

/// What changes each of some formats.
type ChangeFormats = Box<dyn Fn(&TextEditor, &dyn Fn(&mut Format))>;

/// What keeps a custom format.
pub(crate) type SaveFormat = Rc<dyn Fn(&TextEditor, Option<usize>, CustomFormat)>;

impl Formatted {
    /// The selected cells.
    fn cells() -> Self {
        Self {
            formats: Box::new(TextEditor::cell_formats),
            change: Box::new(|editor, change| editor.change_cell_formats(change)),
            save: Rc::new(TextEditor::save_custom_format),
            automatic: Box::new(|_| Some(tr("Automatic"))),
            offered: (1..=FORMATS.len()).collect(),
        }
    }
}

/// What all the formats answer the same, or nothing.
fn shared<T: PartialEq>(formats: &[Format], read: impl Fn(&Format) -> Option<T>) -> Option<T> {
    let first = read(formats.first()?)?;
    formats
        .iter()
        .all(|f| read(f).as_ref() == Some(&first))
        .then_some(first)
}

pub(crate) fn strings(names: &[String]) -> gtk::StringList {
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    gtk::StringList::new(&names)
}

fn combo(title: &str, names: &[String]) -> rows::ComboRow {
    rows::ComboRow::builder()
        .title(title)
        .model(&strings(names))
        .build()
}

/// The currencies by name and sign: that of the region, then the others
/// by their names.
pub(crate) fn named_currencies(locale: &Locale) -> Vec<(String, String)> {
    let named = |name: &str, sign: &str| {
        let name = glib::dgettext(Some("iso_4217"), name);
        (format!("{name} ({sign})"), sign.to_owned())
    };
    let mut all: Vec<(String, String)> = CURRENCIES
        .iter()
        .filter(|c| c.code != locale.money)
        .map(|c| named(c.name, c.sign_in(locale)))
        .collect();
    all.sort_by_key(|(name, _)| name.to_lowercase());
    if let Some(own) = desk_model::table::currency(locale.money) {
        all.insert(0, named(own.name, &locale.currency));
    }
    all
}

/// The value on which a custom format shows how it writes (NS-0392).
pub(crate) fn sample_of(kind: PatternKind) -> Value {
    match kind {
        PatternKind::Number => Value::Number(1234.0),
        PatternKind::Date => Value::Date(SAMPLE_DATE),
        PatternKind::Text => Value::Text(tr("Sample Text")),
    }
}

/// A number with the decimals that it has.
fn plain(n: f64, locale: &Locale) -> String {
    let format = Format::Number {
        decimals: None,
        thousands: false,
        negative: Negative::Minus,
    };
    format.show(&Value::Number(n), locale).text
}

/// A row for a number of any size, or no less than `least`, with the decimals
/// it has.
pub(crate) fn free_number(
    title: &str,
    least: Option<f64>,
    numbers: &Rc<RefCell<Locale>>,
) -> rows::SpinRow {
    let row = rows::SpinRow::with_range(least.unwrap_or(-FAR), FAR, 1.0);
    row.set_title(title);
    let locale = numbers.clone();
    row.connect_output(move |row| {
        let text = plain(row.value(), &locale.borrow());
        if row.text() != text {
            row.set_text(&text);
        }
        true
    });
    let locale = numbers.clone();
    row.connect_input(move |row| {
        let text = row.text();
        let read = desk_model::table::parse_number(text.trim(), &locale.borrow());
        Some(read.map(|(n, _)| n).ok_or(()))
    });
    row.update();
    row
}

/// Shows a number in such a row, also when only the way that numbers are
/// written is new.
pub(crate) fn show_free_number(row: &rows::SpinRow, value: f64, locale: &Locale) {
    rows::set_value(row, value);
    let text = plain(row.value(), locale);
    if row.text() != text {
        row.set_text(&text);
    }
}

/// A line between the parts of a menu.
fn dividers() -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, header| {
        if let Some(header) = header.downcast_ref::<gtk::ListHeader>() {
            header.set_child(Some(&gtk::Separator::new(gtk::Orientation::Horizontal)));
        }
    });
    factory.connect_bind(|_, header| {
        if let Some(header) = header.downcast_ref::<gtk::ListHeader>()
            && let Some(line) = header.child()
        {
            line.set_visible(header.start() > 0);
        }
    });
    factory
}

/// The rows of the data format of the selected cells, or of a label.
pub struct FormatRows {
    of: Formatted,
    format: rows::ComboRow,
    /// The range of a slider or of a stepper, the place of the slider, and
    /// the format of the number.
    least: rows::SpinRow,
    most: rows::SpinRow,
    step: rows::SpinRow,
    position: rows::ComboRow,
    display: rows::ComboRow,
    currency: rows::ComboRow,
    decimals: rows::SpinRow,
    negative: rows::ComboRow,
    thousands: rows::SwitchRow,
    accounting: rows::SwitchRow,
    accuracy: rows::ComboRow,
    base: rows::SpinRow,
    places: rows::SpinRow,
    complement: rows::ComboRow,
    date: rows::ComboRow,
    time: rows::ComboRow,
    units: rows::ComboRow,
    largest: rows::ComboRow,
    smallest: rows::ComboRow,
    style: rows::ComboRow,
    text: rows::ActionRow,
    /// How a number, a date or a text looks in the custom format of the
    /// cell (PS-3219).
    sample: rows::ActionRow,
    /// The items of a pop-up menu, and the rows under them.
    items: Rc<ItemRows>,
    /// Edit Custom Format, for a format of the document (TAB-31).
    edit: gtk::Button,
    /// The custom formats that the menu has: those of the document, and
    /// that of the cells when it is not one of them.
    custom: RefCell<Vec<CustomFormat>>,
    /// The formats of the document among them, which can be edited.
    saved: Cell<usize>,
    /// Whether the menu has the controls.
    controls: Cell<bool>,
    /// Whether it has that of what has no format of its own.
    automatic: Cell<bool>,
    /// How the range of a slider is written.
    numbers: Rc<RefCell<Locale>>,
    /// The signs of the menu of currencies, and what it was made for.
    signs: RefCell<Vec<String>>,
    signs_for: RefCell<Option<(String, String)>>,
    /// The forms of the menus of the date and of the time, without those
    /// that the language writes as others, and the tag they are for.
    dates: RefCell<Vec<DateStyle>>,
    dates_for: RefCell<Option<Locale>>,
    updating: Cell<bool>,
}

impl FormatRows {
    /// The rows of the selected cells, in their group.
    pub fn new(editor: EditorOf) -> (Rc<Self>, rows::Group) {
        let group = rows::Group::builder().title(tr("Data Format")).build();
        let title = tr("Data Format");
        (Self::of(editor, Formatted::cells(), &title, &group), group)
    }

    /// The rows of what has a format, put in a group.
    pub(crate) fn of(
        editor: EditorOf,
        of: Formatted,
        title: &str,
        group: &rows::Group,
    ) -> Rc<Self> {
        let named = |names: &[&str]| -> Vec<String> { names.iter().map(|n| tr(n)).collect() };
        let spin = |title: String, least: f64, most: f64| {
            let row = rows::SpinRow::with_range(least, most, 1.0);
            row.set_title(&title);
            row
        };
        let numbers: Rc<RefCell<Locale>> = Rc::default();
        let format = combo(title, &[]);
        // As long as Same as Source Data, and its name in other languages.
        format.set_name_chars(24);
        format.set_header_factory(Some(&dividers()));
        let currency = combo(&tr("Currency"), &[]);
        currency.set_expression(Some(gtk::PropertyExpression::new(
            gtk::StringObject::static_type(),
            gtk::Expression::NONE,
            "string",
        )));
        currency.set_enable_search(true);
        currency.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
        let decimals = spin(tr("Decimals"), AUTO, 30.0);
        decimals.set_nothing(&tr("Auto"));
        let edit = gtk::Button::builder()
            .label(tr("Edit Custom Format…"))
            .visible(false)
            .build();
        let create = gtk::Button::builder()
            .icon_name("list-add-symbolic")
            .tooltip_text(tr("Create Custom Format…"))
            .valign(gtk::Align::Center)
            .build();
        crate::formatting::labelled(&create, &tr("Create Custom Format…"));
        let formats = rows::ActionRow::builder()
            .title(tr("Custom Formats"))
            .build();
        formats.add_suffix(&create);
        let this = Rc::new(Self {
            of,
            format,
            least: free_number(&tr("Minimum"), None, &numbers),
            most: free_number(&tr("Maximum"), None, &numbers),
            step: free_number(&tr("Increment"), Some(0.0), &numbers),
            position: combo(&tr("Position"), &[tr("Right"), tr("Below")]),
            display: combo(&tr("Display As"), &named(&FORMATS[..NUMBERS])),
            currency,
            decimals,
            negative: combo(
                &tr("Negative Numbers"),
                &named(&NEGATIVES.map(|(_, name)| name)),
            ),
            thousands: rows::SwitchRow::builder()
                .title(tr("Thousands Separator"))
                .build(),
            accounting: rows::SwitchRow::builder()
                .title(tr("Accounting Style"))
                .build(),
            accuracy: combo(&tr("Accuracy"), &named(&ACCURACIES.map(|(_, name)| name))),
            base: spin(tr("Base"), 2.0, 36.0),
            places: spin(trc("numeral system", "Places"), 0.0, 32.0),
            complement: combo(
                &tr("Negative Numbers"),
                &[tr("Minus Sign"), tr("Two’s Complement")],
            ),
            date: combo(&tr("Date"), &[]),
            time: combo(&tr("Time"), &[]),
            units: combo(&tr("Units"), &[tr("Automatic"), tr("Custom")]),
            largest: combo(&tr("Largest Unit"), &named(&UNITS)),
            smallest: combo(&tr("Smallest Unit"), &named(&UNITS)),
            style: combo(&tr("Style"), &[]),
            text: rows::ActionRow::builder()
                .subtitle(tr("Everything is kept as it is typed, numbers too"))
                .build(),
            sample: rows::ActionRow::builder().title(tr("Sample")).build(),
            items: ItemRows::new(editor.clone(), formats),
            edit,
            custom: RefCell::default(),
            saved: Cell::default(),
            controls: Cell::default(),
            automatic: Cell::default(),
            numbers: numbers.clone(),
            signs: RefCell::default(),
            signs_for: RefCell::default(),
            dates: RefCell::default(),
            dates_for: RefCell::default(),
            updating: Cell::default(),
        });
        group.add(&this.format);
        for row in this.options() {
            group.add(row);
        }
        group.add(&this.edit);
        this.items.add_to(group);
        this.connect(&editor, &create);
        this
    }

    /// Changes one option of the formats: that of the number, for a slider or a
    /// stepper.
    fn change_options(&self, editor: &TextEditor, change: impl Fn(&mut Format)) {
        (self.of.change)(editor, &|format| change(format.number_mut()));
    }

    /// Changes the numbers that the sliders and the steppers of the selected
    /// cells give.
    fn change_dials(&self, editor: &TextEditor, change: impl Fn(&mut Dial)) {
        (self.of.change)(editor, &|format| {
            if let Some(dial) = format.dial_mut() {
                change(dial);
            }
        });
    }

    /// Has all the rows go, for labels that do not show.
    pub(crate) fn hide(&self) {
        self.format.set_visible(false);
        self.edit.set_visible(false);
        for row in self.options() {
            row.show(false);
        }
        self.items.hide();
    }

    /// The rows of the options, in the order of the mockups.
    fn options(&self) -> [&dyn rows::Row; 22] {
        [
            &self.least,
            &self.most,
            &self.step,
            &self.position,
            &self.display,
            &self.currency,
            &self.decimals,
            &self.negative,
            &self.thousands,
            &self.accounting,
            &self.accuracy,
            &self.base,
            &self.places,
            &self.complement,
            &self.date,
            &self.time,
            &self.units,
            &self.largest,
            &self.smallest,
            &self.style,
            &self.text,
            &self.sample,
        ]
    }

    fn connect(self: &Rc<Self>, editor: &EditorOf, create: &gtk::Button) {
        let run = |f: fn(&Self, &TextEditor)| {
            let this = Rc::downgrade(self);
            let editor = editor.clone();
            move || {
                if let Some(this) = this.upgrade()
                    && !this.updating.get()
                    && let Some(editor) = editor()
                {
                    f(&this, &editor);
                }
            }
        };
        let f = run(Self::choose);
        self.format.connect_selected_notify(move |_| f());
        let f = run(|this, editor| {
            let sign = this
                .signs
                .borrow()
                .get(this.currency.selected() as usize)
                .cloned();
            if let Some(sign) = sign {
                this.change_options(editor, |format| {
                    if let Format::Currency { symbol, .. } = format {
                        *symbol = sign.clone();
                    }
                });
            }
        });
        self.currency.connect_selected_notify(move |_| f());
        let f = run(|this, editor| {
            let value = this.decimals.value();
            let chosen = (value >= 0.0).then_some(value as u8);
            this.change_options(editor, |format| match format {
                Format::Number { decimals, .. }
                | Format::Percent { decimals, .. }
                | Format::Currency { decimals, .. }
                | Format::Scientific { decimals } => *decimals = chosen,
                _ => {}
            });
        });
        self.decimals.connect_value_notify(move |_| f());
        let f = run(|this, editor| {
            let Some((chosen, _)) = NEGATIVES.get(this.negative.selected() as usize) else {
                return;
            };
            this.change_options(editor, |format| match format {
                Format::Number { negative, .. }
                | Format::Percent { negative, .. }
                | Format::Currency { negative, .. } => *negative = *chosen,
                _ => {}
            });
        });
        self.negative.connect_selected_notify(move |_| f());
        let f = run(|this, editor| {
            let on = this.thousands.is_active();
            this.change_options(editor, |format| match format {
                Format::Number { thousands, .. }
                | Format::Percent { thousands, .. }
                | Format::Currency { thousands, .. } => *thousands = on,
                _ => {}
            });
        });
        self.thousands.connect_active_notify(move |_| f());
        let f = run(|this, editor| {
            let on = this.accounting.is_active();
            this.change_options(editor, |format| {
                if let Format::Currency { accounting, .. } = format {
                    *accounting = on;
                }
            });
        });
        self.accounting.connect_active_notify(move |_| f());
        let f = run(|this, editor| {
            if let Some((precision, _)) = ACCURACIES.get(this.accuracy.selected() as usize) {
                this.change_options(editor, |format| {
                    if let Format::Fraction { precision: own } = format {
                        *own = *precision;
                    }
                });
            }
        });
        self.accuracy.connect_selected_notify(move |_| f());
        let f = run(|this, editor| {
            let chosen = this.base.value() as u8;
            this.change_options(editor, |format| {
                if let Format::Base { base, .. } = format {
                    *base = chosen;
                }
            });
        });
        self.base.connect_value_notify(move |_| f());
        let f = run(|this, editor| {
            let chosen = this.places.value() as u8;
            this.change_options(editor, |format| {
                if let Format::Base { places, .. } = format {
                    *places = chosen;
                }
            });
        });
        self.places.connect_value_notify(move |_| f());
        let f = run(|this, editor| {
            let on = this.complement.selected() == 1;
            this.change_options(editor, |format| {
                if let Format::Base {
                    twos_complement, ..
                } = format
                {
                    *twos_complement = on;
                }
            });
        });
        self.complement.connect_selected_notify(move |_| f());
        let f = run(|this, editor| {
            let chosen = match (this.date.selected() as usize).checked_sub(1) {
                None => Some(DateStyle::None),
                Some(at) => this.dates.borrow().get(at).copied(),
            };
            let Some(chosen) = chosen else { return };
            this.change_options(editor, |format| {
                if let Format::DateTime { date, .. } = format {
                    *date = chosen;
                }
            });
        });
        self.date.connect_selected_notify(move |_| f());
        let f = run(|this, editor| {
            let chosen = match (this.time.selected() as usize).checked_sub(1) {
                None => Some(TimeStyle::None),
                Some(at) => TimeStyle::FORMS.get(at).copied(),
            };
            let Some(chosen) = chosen else { return };
            this.change_options(editor, |format| {
                if let Format::DateTime { time, .. } = format {
                    *time = chosen;
                }
            });
        });
        self.time.connect_selected_notify(move |_| f());
        let f = run(|this, editor| {
            let chosen = (this.units.selected() == 1)
                .then_some((DurationUnit::Hours, DurationUnit::Seconds));
            this.change_options(editor, |format| {
                if let Format::Duration { units, .. } = format {
                    *units = chosen;
                }
            });
        });
        self.units.connect_selected_notify(move |_| f());
        // The largest and the smallest unit push each other.
        let f = run(|this, editor| {
            if let Some(unit) = DurationUnit::ALL.get(this.largest.selected() as usize) {
                this.change_options(editor, |format| {
                    if let Format::Duration { units, .. } = format {
                        *units = units.map(|(_, last)| (*unit, last.max(*unit)));
                    }
                });
            }
        });
        self.largest.connect_selected_notify(move |_| f());
        let f = run(|this, editor| {
            if let Some(unit) = DurationUnit::ALL.get(this.smallest.selected() as usize) {
                this.change_options(editor, |format| {
                    if let Format::Duration { units, .. } = format {
                        *units = units.map(|(first, _)| (first.min(*unit), *unit));
                    }
                });
            }
        });
        self.smallest.connect_selected_notify(move |_| f());
        let f = run(|this, editor| {
            if let Some(chosen) = DURATIONS.get(this.style.selected() as usize) {
                this.change_options(editor, |format| {
                    if let Format::Duration { style, .. } = format {
                        *style = *chosen;
                    }
                });
            }
        });
        self.style.connect_selected_notify(move |_| f());
        let f = run(|this, editor| {
            crate::custom_format::present(&*this.format, editor, None, this.of.save.clone());
        });
        create.connect_clicked(move |_| f());
        let f = run(|this, editor| {
            let at = (this.format.selected() as usize).checked_sub(this.custom_at());
            if let Some(at) = at.filter(|at| *at < this.saved.get()) {
                crate::custom_format::present(
                    &*this.format,
                    editor,
                    Some(at),
                    this.of.save.clone(),
                );
            }
        });
        self.edit.connect_clicked(move |_| f());
        self.connect_dial(&run);
    }

    /// The rows of a slider and of a stepper (NS-0359, NS-0360).
    fn connect_dial<F: Fn() + 'static>(&self, run: &impl Fn(fn(&Self, &TextEditor)) -> F) {
        // The least and the most push each other.
        let f = run(|this, editor| {
            let to = Num(this.least.value());
            this.change_dials(editor, |dial| {
                dial.least = to;
                dial.most = Num(dial.most.0.max(to.0));
            });
        });
        self.least.connect_value_notify(move |_| f());
        let f = run(|this, editor| {
            let to = Num(this.most.value());
            this.change_dials(editor, |dial| {
                dial.most = to;
                dial.least = Num(dial.least.0.min(to.0));
            });
        });
        self.most.connect_value_notify(move |_| f());
        let f = run(|this, editor| {
            let to = this.step.value();
            if to > 0.0 {
                this.change_dials(editor, |dial| dial.step = Num(to));
            } else {
                this.show(editor);
            }
        });
        self.step.connect_value_notify(move |_| f());
        let f = run(|this, editor| {
            let below = this.position.selected() == 1;
            this.change_dials(editor, |dial| dial.below = below);
        });
        self.position.connect_selected_notify(move |_| f());
        let f = run(|this, editor| {
            let place = this.display.selected() as usize + 1;
            let currency = editor.locale().currency.clone();
            this.change_options(editor, |format| {
                if self::place(format) != place {
                    *format = format_at(place, format, &currency);
                }
            });
        });
        self.display.connect_selected_notify(move |_| f());
    }

    /// Gives the format chosen in the menu.
    fn choose(&self, editor: &TextEditor) {
        let at = self.format.selected() as usize;
        let Some(place) = self.places().get(at).copied() else {
            match self.custom.borrow().get(at - self.custom_at()).cloned() {
                Some(custom) => {
                    let custom = Format::Custom(custom);
                    (self.of.change)(editor, &|format| *format = custom.clone());
                }
                None => {
                    let save = self.of.save.clone();
                    crate::custom_format::present(&*self.format, editor, None, save);
                    self.show(editor);
                }
            }
            return;
        };
        if let Some(control) = control_at(place) {
            let own = (self.of.formats)(editor);
            if !own.iter().all(|format| self::place(format) == place) {
                editor.set_cell_format(editor.fitted_control(control));
                // A text that is no value of the control keeps its cell as
                // it was.
                self.show(editor);
            }
            return;
        }
        let currency = editor.locale().currency.clone();
        (self.of.change)(editor, &|format| {
            let same = !matches!(format, Format::Custom(_)) && self::place(format) == place;
            if !same {
                *format = format_at(place, format.number_mut(), &currency);
            }
        });
        self.show(editor);
    }

    /// The places of the formats and of the controls that the menu has, in its
    /// order.
    fn places(&self) -> Vec<usize> {
        let automatic = self.automatic.get().then_some(0).into_iter();
        let controls = self.controls.get().then_some(CONTROL..=POP_UP);
        automatic
            .chain(self.of.offered.iter().copied())
            .chain(controls.into_iter().flatten())
            .collect()
    }

    /// Where the custom formats start in the menu.
    fn custom_at(&self) -> usize {
        self.places().len()
    }

    /// The menu of the formats: Automatic, those of iWork, the custom ones
    /// and Create Custom Format, with a line between them.
    #[expect(clippy::disallowed_methods, reason = "a list of three parts")]
    fn show_menu(&self, editor: &TextEditor, format: Option<&Format>) {
        let mut custom = editor.custom_formats();
        self.saved.set(custom.len());
        if let Some(Format::Custom(own)) = format
            && !custom.contains(own)
        {
            custom.push(own.clone());
        }
        let cells = self.of.offered.len() == FORMATS.len();
        let has = cells && (editor.has_controls() || format.is_some_and(Format::is_control));
        let automatic = (self.of.automatic)(editor);
        let as_was = self.automatic.replace(automatic.is_some()) == automatic.is_some();
        let same = self.controls.replace(has) == has && as_was && *self.custom.borrow() == custom;
        if same && self.format.model().is_some_and(|m| m.n_items() > 0) {
            return;
        }
        let parts = gio::ListStore::new::<gtk::StringList>();
        parts.append(&strings(automatic.as_slice()));
        let offered = |place: &usize| FORMATS.get(place - 1).map(|name| tr(name));
        let names: Vec<String> = self.of.offered.iter().filter_map(offered).collect();
        parts.append(&strings(&names));
        if has {
            parts.append(&strings(&CONTROLS.map(tr)));
        }
        if !custom.is_empty() {
            let names: Vec<String> = custom.iter().map(|c| c.name.clone()).collect();
            parts.append(&strings(&names));
        }
        parts.append(&strings(&[tr("Create Custom Format…")]));
        self.format
            .set_model(Some(&gtk::FlattenListModel::new(Some(parts))));
        *self.custom.borrow_mut() = custom;
    }

    /// The menu of the currencies: that of the region, then the others by
    /// their names, and a sign that is of none of them.
    fn show_currencies(&self, locale: &Locale, symbol: &str) {
        let known =
            symbol == locale.currency || CURRENCIES.iter().any(|c| c.sign_in(locale) == symbol);
        let other = if known { "" } else { symbol };
        let made_for = (
            format!("{} {}", locale.money, locale.currency),
            other.into(),
        );
        if self.signs_for.borrow().as_ref() != Some(&made_for) {
            let mut all = named_currencies(locale);
            if !known {
                all.push((other.to_owned(), other.to_owned()));
            }
            let (names, signs): (Vec<String>, Vec<String>) = all.into_iter().unzip();
            self.currency.set_names(&names);
            *self.signs.borrow_mut() = signs;
            *self.signs_for.borrow_mut() = Some(made_for);
        }
        // The sign of the currency of the region away from it is the same
        // currency.
        let away = desk_model::table::currency(locale.money).is_some_and(|c| c.sign == symbol);
        let at = self.signs.borrow().iter().position(|s| s == symbol);
        let at = if away { Some(0) } else { at };
        self.currency.set_selected(at.unwrap_or(0) as u32);
    }

    /// The menus of the date and of the time, each item written in its form.
    fn show_dates(&self, locale: &Locale) {
        if self.dates_for.borrow().as_ref() == Some(locale) {
            return;
        }
        let written = |date, time| {
            Format::DateTime { date, time }
                .show(&Value::Date(SAMPLE_DATE), locale)
                .text
        };
        let mut names = vec![tr("None")];
        let mut dates = Vec::new();
        for form in DateStyle::FORMS {
            let name = written(form, TimeStyle::None);
            if !names.contains(&name) {
                names.push(name);
                dates.push(form);
            }
        }
        self.date.set_names(&names);
        *self.dates.borrow_mut() = dates;
        let times = TimeStyle::FORMS.map(|form| written(DateStyle::None, form));
        let names: Vec<String> = std::iter::once(tr("None")).chain(times).collect();
        self.time.set_names(&names);
        *self.dates_for.borrow_mut() = Some(locale.clone());
    }

    /// Shows the format and its options.
    pub fn show(&self, editor: &TextEditor) {
        self.updating.set(true);
        let formats = (self.of.formats)(editor);
        let first = formats.first();
        let kind = |f: &Format| (place(f), matches!(f, Format::Custom(_)));
        let one_kind = formats.iter().all(|f| Some(kind(f)) == first.map(kind));
        let custom = matches!(first, Some(Format::Custom(_)));
        let same_menu = one_kind && (!custom || formats.len() == 1);
        self.format.set_visible(true);
        self.show_menu(editor, first);
        self.format.set_different(!same_menu);
        let mut edits = false;
        if let Some(format) = first.filter(|_| same_menu) {
            let at = match format {
                Format::Custom(own) => {
                    let at = self.custom.borrow().iter().position(|c| c == own);
                    edits = at.is_some_and(|at| at < self.saved.get());
                    at.map_or(0, |at| self.custom_at() + at)
                }
                _ => {
                    let place = place(format);
                    let places = self.places();
                    places.iter().position(|own| *own == place).unwrap_or(0)
                }
            };
            self.format.set_selected(at as u32);
        }
        self.edit.set_visible(edits);
        let formats: &[Format] = if same_menu { &formats } else { &[] };
        self.show_dial(editor, formats);
        self.items.show(editor, formats);
        // The options are those of the numbers of the sliders.
        let written: Vec<Format> = formats
            .iter()
            .map(|format| format.dial().map_or(format, |dial| &dial.shown).clone())
            .collect();
        let one = shared(&written, |format| Some(place(format))).is_some();
        self.show_options(editor, if one { &written } else { &[] });
        self.updating.set(false);
    }

    /// Shows the range of the sliders or of the steppers.
    fn show_dial(&self, editor: &TextEditor, formats: &[Format]) {
        let dials = formats.first().is_some_and(|f| f.dial().is_some());
        let slides = matches!(formats.first(), Some(Format::Slider(_)));
        for row in [&self.least, &self.most, &self.step] {
            row.set_visible(dials);
        }
        rows::Row::show(&self.position, slides);
        rows::Row::show(&self.display, dials);
        if !dials {
            return;
        }
        let locale = editor.locale();
        let other = self.numbers.replace(locale.clone()) != locale;
        let of = |read: fn(&Dial) -> f64| shared(formats, |f| f.dial().map(read));
        let step = of(|dial| dial.step.0);
        for (row, value) in [
            (&self.least, of(|dial| dial.least.0)),
            (&self.most, of(|dial| dial.most.0)),
            (&self.step, step),
        ] {
            row.set_different(value.is_none());
            if let Some(value) = value {
                row.set_value(value);
            }
            if other {
                row.set_text(&plain(row.value(), &locale));
            }
        }
        // The buttons go by the step of the slider; those of the step, by
        // one unit of its first digit.
        let unit = step.filter(|step| *step > 0.0).unwrap_or(1.0);
        self.least.adjustment().set_step_increment(unit);
        self.most.adjustment().set_step_increment(unit);
        let unit = 10_f64.powf(unit.log10().floor());
        self.step.adjustment().set_step_increment(unit);
        let choose = |row: &rows::ComboRow, at: Option<usize>| {
            row.set_different(at.is_none());
            if let Some(at) = at {
                row.set_selected(at as u32);
            }
        };
        let below = shared(formats, |f| f.dial().map(|dial| dial.below));
        choose(&self.position, below.map(usize::from));
        let shown = shared(formats, |f| f.dial().map(|dial| place(&dial.shown)));
        // Another format, as a file can have, is written as a number.
        choose(&self.display, shown.map(|at| at.clamp(1, NUMBERS) - 1));
    }

    fn show_options(&self, editor: &TextEditor, formats: &[Format]) {
        let locale = editor.locale();
        let number = shared(formats, |f| number_options(f).map(|_| ())).is_some();
        let kind = formats.first();
        // A menu shows the choice that the cells share, or Different Values.
        let choose = |row: &rows::ComboRow, at: Option<usize>| {
            row.set_different(at.is_none());
            if let Some(at) = at {
                row.set_selected(at as u32);
            }
        };
        let count = |row: &rows::SpinRow, value: Option<f64>| {
            row.set_different(value.is_none());
            if let Some(value) = value {
                rows::set_value(row, value);
            }
        };
        let turn = |row: &rows::SwitchRow, on: Option<bool>| {
            row.set_different(on.is_none());
            if let Some(on) = on {
                row.set_active(on);
            }
        };
        let money = matches!(kind, Some(Format::Currency { .. }));
        let scientific = matches!(kind, Some(Format::Scientific { .. }));
        for (row, shown) in [
            (&self.currency as &dyn rows::Row, money),
            (&self.decimals, number || scientific),
            (&self.negative, number),
            (&self.thousands, number),
            (&self.accounting, money),
        ] {
            row.show(shown);
        }
        if number || scientific {
            let decimals = shared(formats, decimals_of);
            count(&self.decimals, decimals.map(|d| d.map_or(AUTO, f64::from)));
        }
        if number {
            let negative = shared(formats, |f| number_options(f).map(|o| o.2));
            let at = negative.and_then(|n| NEGATIVES.iter().position(|(kind, _)| *kind == n));
            choose(&self.negative, at);
            turn(
                &self.thousands,
                shared(formats, |f| number_options(f).map(|o| o.1)),
            );
        }
        if money {
            let read = |f: &Format| match f {
                Format::Currency {
                    symbol, accounting, ..
                } => Some((symbol.clone(), *accounting)),
                _ => None,
            };
            let symbol = shared(formats, |f| read(f).map(|r| r.0));
            self.show_currencies(&locale, symbol.as_deref().unwrap_or(&locale.currency));
            self.currency.set_different(symbol.is_none());
            turn(&self.accounting, shared(formats, |f| read(f).map(|r| r.1)));
        }
        let fraction = matches!(kind, Some(Format::Fraction { .. }));
        rows::Row::show(&self.accuracy, fraction);
        if fraction {
            let precision = shared(formats, |f| match f {
                Format::Fraction { precision } => Some(*precision),
                _ => None,
            });
            let at = precision.and_then(|p| ACCURACIES.iter().position(|(kind, _)| *kind == p));
            choose(&self.accuracy, at);
        }
        let system = matches!(kind, Some(Format::Base { .. }));
        for row in [&self.base as &dyn rows::Row, &self.places, &self.complement] {
            row.show(system);
        }
        if system {
            let read = |f: &Format| match f {
                Format::Base {
                    base,
                    places,
                    twos_complement,
                } => Some((*base, *places, *twos_complement)),
                _ => None,
            };
            let base = shared(formats, |f| read(f).map(|r| r.0));
            count(&self.base, base.map(f64::from));
            let places = shared(formats, |f| read(f).map(|r| r.1));
            count(&self.places, places.map(f64::from));
            // Only these bases have two's complement.
            let computers = base.is_some_and(|base| matches!(base, 2 | 8 | 16));
            self.complement.set_sensitive(computers);
            let twos = shared(formats, |f| read(f).map(|r| r.2 && computers));
            choose(&self.complement, twos.map(usize::from));
        }
        let date = matches!(kind, Some(Format::DateTime { .. }));
        rows::Row::show(&self.date, date);
        rows::Row::show(&self.time, date);
        if date {
            self.show_dates(&locale);
            let read = |f: &Format| match f {
                Format::DateTime { date, time } => Some((*date, *time)),
                _ => None,
            };
            let written = |form| {
                let format = Format::DateTime {
                    date: form,
                    time: TimeStyle::None,
                };
                format.show(&Value::Date(SAMPLE_DATE), &locale).text
            };
            // Two forms can be written the same in the language.
            let form = shared(formats, |f| read(f).map(|r| r.0)).map(|form| match form {
                DateStyle::None => 0,
                form => {
                    let text = written(form);
                    let dates = self.dates.borrow();
                    dates
                        .iter()
                        .position(|d| written(*d) == text)
                        .map_or(0, |at| at + 1)
                }
            });
            choose(&self.date, form);
            let time = shared(formats, |f| read(f).map(|r| r.1));
            let at = time.map(|t| {
                TimeStyle::FORMS
                    .iter()
                    .position(|f| *f == t)
                    .map_or(0, |at| at + 1)
            });
            choose(&self.time, at);
        }
        let duration = matches!(kind, Some(Format::Duration { .. }));
        let read = |f: &Format| match f {
            Format::Duration { style, units } => Some((*style, *units)),
            _ => None,
        };
        let units = shared(formats, |f| read(f).map(|r| r.1.is_some()));
        let chosen = duration && units == Some(true);
        for (row, shown) in [
            (&self.units, duration),
            (&self.largest, chosen),
            (&self.smallest, chosen),
            (&self.style, duration),
        ] {
            rows::Row::show(row, shown);
        }
        if duration {
            choose(&self.units, units.map(usize::from));
            if chosen {
                let first = shared(formats, |f| read(f).and_then(|r| r.1).map(|u| u.0));
                choose(&self.largest, first.map(|u| u as usize));
                let last = shared(formats, |f| read(f).and_then(|r| r.1).map(|u| u.1));
                choose(&self.smallest, last.map(|u| u as usize));
            }
            // Each style writes nothing in the units of the cells.
            let units = shared(formats, |f| read(f).map(|r| r.1)).flatten();
            let units = units.unwrap_or((DurationUnit::Weeks, DurationUnit::Weeks));
            let names = DURATIONS.map(|style| {
                let format = Format::Duration {
                    style,
                    units: Some(units),
                };
                format.show(&Value::Duration(0.0), &locale).text
            });
            self.style.set_names(&names);
            let style = shared(formats, |f| read(f).map(|r| r.0));
            let at = style.and_then(|s| DURATIONS.iter().position(|d| *d == s));
            choose(&self.style, at);
        }
        rows::Row::show(&self.text, matches!(kind, Some(Format::Text)));
        let custom = kind.filter(|f| matches!(f, Format::Custom(_)));
        rows::Row::show(&self.sample, custom.is_some());
        if let Some(format @ Format::Custom(own)) = custom {
            let sample = sample_of(own.kind());
            let text = format.show(&sample, &locale).text;
            self.sample.set_subtitle(&glib::markup_escape_text(&text));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editing::surfaces_test::{last, on_every_surface, select_cells};
    use desk_model::table::{Content, Num};

    fn pane(editor: &TextEditor) -> Rc<FormatRows> {
        let of = editor.clone();
        FormatRows::new(Rc::new(move || Some(of.clone()))).0
    }

    /// B-122, T084, T085, T087, S125 (AC-1 to AC-10; NS-0355 to NS-0358,
    /// NS-0362 to NS-0374, PS-1426 to PS-1440): each format shows its rows,
    /// and each row changes its option alone, in one step.
    #[test]
    fn b122_t084_t085_t087_s125_each_format_has_its_options() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table();
                let id = last(editor);
                select_cells(editor, id, (1, 1), (1, 1));
                let pane = pane(editor);
                let format = || {
                    let format = editor
                        .table_selection()
                        .unwrap()
                        .0
                        .cell(1, 1)
                        .format
                        .clone();
                    pane.show(editor);
                    format
                };
                let shown = || -> Vec<String> {
                    let rows = pane.options().into_iter().flat_map(rows::Row::lines);
                    rows.filter(|line| line.get_visible())
                        .map(|line| line.property::<String>("title"))
                        .collect()
                };
                let on = format!("on a {surface}");
                assert_eq!(format(), Format::Automatic, "{on}");
                assert!(shown().is_empty(), "{on}");
                let currency = editor.locale().currency.clone();
                for (place, rows) in [
                    (
                        1,
                        vec!["Decimals", "Negative Numbers", "Thousands Separator"],
                    ),
                    (
                        2,
                        vec![
                            "Currency",
                            "Decimals",
                            "Negative Numbers",
                            "Thousands Separator",
                            "Accounting Style",
                        ],
                    ),
                    (
                        3,
                        vec!["Decimals", "Negative Numbers", "Thousands Separator"],
                    ),
                    (4, vec!["Accuracy"]),
                    (5, vec!["Base", "Places", "Negative Numbers"]),
                    (6, vec!["Decimals"]),
                    (7, vec![""]),
                    (8, vec!["Date", "Time"]),
                    (9, vec!["Units", "Style"]),
                ] {
                    pane.format.set_selected(place);
                    let now = format();
                    assert_eq!(self::place(&now), place as usize, "{on}");
                    assert_eq!(shown(), rows, "{on}");
                }
                // Decimals, the separator and the negatives go on from one
                // format of numbers to the next.
                pane.format.set_selected(1);
                format();
                assert_eq!(pane.decimals.text(), "Auto", "{on}");
                pane.decimals.set_value(3.0);
                format();
                pane.negative.set_selected(3);
                format();
                pane.thousands.set_active(true);
                let options = (Some(3), true, Negative::RedParentheses);
                assert_eq!(number_options(&format()), Some(options), "{on}");
                pane.format.set_selected(2);
                format();
                pane.accounting.set_active(true);
                let own = pane.signs.borrow().first().cloned();
                assert_eq!(own.as_deref(), Some(currency.as_str()), "{on}");
                let money = |symbol: &str, decimals| Format::Currency {
                    symbol: symbol.into(),
                    decimals,
                    thousands: true,
                    negative: Negative::RedParentheses,
                    accounting: true,
                };
                assert_eq!(format(), money(&currency, Some(3)), "{on}");
                let yen = pane.signs.borrow().iter().position(|s| s == "¥").unwrap();
                pane.currency.set_selected(yen as u32);
                assert_eq!(format(), money("¥", Some(3)), "{on}");
                assert_eq!(pane.currency.selected(), yen as u32, "{on}");
                // Auto, typed or stepped down to.
                pane.decimals.set_value(AUTO);
                assert_eq!(format(), money("¥", None), "{on}");
                editor.undo();
                assert_eq!(editor.document().objects().get(id).map(|_| ()), Some(()));
                select_cells(editor, id, (1, 1), (1, 1));
                assert_eq!(format(), money("¥", Some(3)), "one step {on}");

                pane.format.set_selected(4);
                format();
                pane.accuracy.set_selected(4);
                let quarters = FractionPrecision::Exactly(4);
                let fraction = Format::Fraction {
                    precision: quarters,
                };
                assert_eq!(format(), fraction, "{on}");
                pane.format.set_selected(5);
                format();
                assert!(!pane.complement.is_sensitive(), "base 10 {on}");
                pane.base.set_value(2.0);
                format();
                pane.places.set_value(8.0);
                format();
                pane.complement.set_selected(1);
                let base = Format::Base {
                    base: 2,
                    places: 8,
                    twos_complement: true,
                };
                assert_eq!(format(), base, "{on}");
            });
        });
    }

    /// NS-0366: two currencies of the menu had the sign `¥` in China, and
    /// the menu showed the yuan once the yen was chosen.
    #[test]
    fn b122_t087_a_currency_with_the_sign_of_the_region_is_marked_by_its_code() {
        crate::with_gtk(|| {
            on_every_surface(|editor, _| {
                let pane = pane(editor);
                let chosen = |symbol: &str| {
                    pane.show_currencies(&Locale::from_tag("zh-CN"), symbol);
                    pane.signs.borrow()[pane.currency.selected() as usize].clone()
                };
                assert_eq!(chosen("JPY"), "JPY");
                assert_eq!(chosen("¥"), "¥");
                assert_eq!(pane.currency.selected(), 0, "the money of the region");
                assert_eq!(chosen("€"), "€");
            });
        });
    }

    /// AC-7 and AC-8 (NS-0372 to NS-0374).
    #[test]
    fn b122_t084_dates_and_durations_have_forms_and_units() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table();
                let id = last(editor);
                select_cells(editor, id, (1, 1), (1, 1));
                let pane = pane(editor);
                let format = || {
                    let format = editor
                        .table_selection()
                        .unwrap()
                        .0
                        .cell(1, 1)
                        .format
                        .clone();
                    pane.show(editor);
                    format
                };
                let on = format!("on a {surface}");
                format();
                pane.format.set_selected(8);
                format();
                let names = |row: &rows::ComboRow| -> Vec<String> {
                    let model = row.model().unwrap();
                    let names = (0..model.n_items()).filter_map(|i| model.item(i));
                    names
                        .filter_map(|n| n.downcast::<gtk::StringObject>().ok())
                        .map(|n| n.string().into())
                        .collect()
                };
                assert_eq!(names(&pane.date).len(), 22, "None and 21 forms {on}");
                assert_eq!(names(&pane.time).len(), 6, "None and five forms {on}");
                assert!(pane.date.selected() > 0, "the short form has a place {on}");
                pane.date.set_selected(3);
                format();
                pane.time.set_selected(2);
                let both = Format::DateTime {
                    date: DateStyle::Long,
                    time: TimeStyle::Short12,
                };
                assert_eq!(format(), both, "{on}");
                pane.date.set_selected(0);
                let time = Format::DateTime {
                    date: DateStyle::None,
                    time: TimeStyle::Short12,
                };
                assert_eq!(format(), time, "{on}");
                pane.format.set_selected(9);
                format();
                assert!(!pane.largest.is_visible(), "{on}");
                pane.units.set_selected(1);
                format();
                assert_eq!(pane.largest.selected(), 2, "hours {on}");
                assert_eq!(pane.smallest.selected(), 4, "seconds {on}");
                pane.smallest.set_selected(1);
                format();
                assert_eq!(pane.largest.selected(), 1, "days, as the smallest {on}");
                pane.smallest.set_selected(3);
                format();
                pane.style.set_selected(2);
                let units = Some((DurationUnit::Days, DurationUnit::Minutes));
                let chosen = Format::Duration {
                    style: DurationStyle::Full,
                    units,
                };
                assert_eq!(format(), chosen, "{on}");
                assert_eq!(names(&pane.style)[1], "0d 0h 0m", "{on}");
            });
        });
    }

    /// AC-9: cells with different formats, and with different options of one.
    #[test]
    fn b122_t084_cells_that_differ_say_so() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table();
                let id = last(editor);
                let pane = pane(editor);
                let on = format!("on a {surface}");
                let formats = || {
                    let table = editor.table_selection().unwrap().0;
                    pane.show(editor);
                    [1, 2].map(|col| table.cell(1, col).format.clone())
                };
                select_cells(editor, id, (1, 1), (1, 1));
                editor.set_cell_format(format_at(1, &Format::Automatic, "$"));
                select_cells(editor, id, (1, 2), (1, 2));
                editor.set_cell_format(format_at(3, &Format::Automatic, "$"));
                select_cells(editor, id, (1, 1), (1, 2));
                formats();
                assert!(!pane.format.get_visible(), "{on}");
                assert!(!pane.decimals.is_visible(), "{on}");
                // The format of the first cell too goes to both.
                pane.format.choose_different(2);
                let number = format_at(1, &Format::Automatic, "$");
                assert_eq!(formats(), [number.clone(), number], "{on}");
                select_cells(editor, id, (1, 2), (1, 2));
                formats();
                pane.decimals.set_value(2.0);
                select_cells(editor, id, (1, 1), (1, 2));
                formats();
                assert!(
                    pane.decimals.is_visible() && !pane.decimals.get_visible(),
                    "{on}"
                );
                pane.thousands.set_active(true);
                let options = formats().map(|f| number_options(&f).unwrap());
                let minus = Negative::Minus;
                assert_eq!(
                    options,
                    [(None, true, minus), (Some(2), true, minus)],
                    "{on}"
                );
                pane.decimals.type_different("4");
                let decimals = formats().map(|f| decimals_of(&f).unwrap());
                assert_eq!(decimals, [Some(4); 2], "{on}");
            });
        });
    }

    /// AC-17, AC-18 (NS-0354): what is typed in an Automatic cell, or
    /// computed there, shows as money, and the menu stays at Automatic.
    #[test]
    fn b122_ac17_a_cell_stays_automatic_with_what_is_typed_in_it() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table();
                let id = last(editor);
                let pane = pane(editor);
                let on = format!("on a {surface}");
                let locale = desk_model::table::Locale::en_us();
                select_cells(editor, id, (1, 1), (1, 1));
                editor.change_table("Typing", |table, _| {
                    for (row, text) in ["$5", "8", "=B2+B3", "1h 30m"].into_iter().enumerate() {
                        table.type_text(row as u32 + 1, 1, text, &locale);
                    }
                });
                let shown = |row| {
                    let table = editor.table_selection().unwrap().0;
                    let values = table.values(0.0, &locale);
                    table.shown(&values, row, 1, &locale).text
                };
                let texts = [1, 2, 3, 4].map(shown);
                assert_eq!(texts, ["$5.00", "8", "$13.00", "1h 30m"], "{on}");
                // Alone and with the others, whatever each was typed in.
                for to in [1, 4] {
                    select_cells(editor, id, (1, 1), (to, 1));
                    pane.show(editor);
                    assert!(pane.format.get_visible(), "{on}");
                    assert_eq!(pane.format.selected(), 0, "{on}");
                    let options = pane.options().into_iter().flat_map(rows::Row::lines);
                    assert_eq!(options.filter(|line| line.get_visible()).count(), 0, "{on}");
                }
                // The format chosen for it starts as it shows.
                select_cells(editor, id, (1, 1), (1, 1));
                pane.show(editor);
                pane.format.set_selected(2);
                assert_eq!(shown(1), "$5.00", "{on}");
                let table = editor.table_selection().unwrap().0;
                assert!(!table.cell(1, 1).format.is_automatic(), "{on}");
            });
        });
    }

    /// NCEL-17: what a cell holds when it becomes text, and back.
    #[test]
    fn b122_t084_a_number_in_a_text_cell_is_the_text_that_showed() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table();
                let id = last(editor);
                select_cells(editor, id, (1, 1), (1, 1));
                editor.change_cells("Number", |cell| cell.content = Content::Number(Num(0.5)));
                editor.set_cell_format(format_at(3, &Format::Automatic, "$"));
                let text = || {
                    let table = editor.table_selection().unwrap().0;
                    table.cell(1, 1).content.clone()
                };
                editor.set_cell_format(Format::Text);
                assert!(
                    matches!(text(), Content::Text(t) if desk_model::table::CellText::plain(&t) == "50%")
                );
                editor.set_cell_format(Format::Automatic);
                assert_eq!(text(), Content::Number(Num(0.5)), "on a {surface}");
                let table = editor.table_selection().unwrap().0;
                let kept = table.cell(1, 1).format.written().clone();
                assert!(matches!(kept, Format::Percent { .. }), "on a {surface}");
                // A negative that only its color told keeps its sign.
                let mut red = format_at(1, &Format::Automatic, "$");
                if let Format::Number { negative, .. } = &mut red {
                    *negative = Negative::Red;
                }
                editor.change_cells("Number", |cell| cell.content = Content::Number(Num(-5.0)));
                editor.set_cell_format(red);
                editor.set_cell_format(Format::Text);
                assert!(
                    matches!(text(), Content::Text(t) if desk_model::table::CellText::plain(&t) == "-5")
                );
            });
        });
    }

    /// T088, T089 (AC-19, AC-21, AC-22; NS-0375 to NS-0377, KS-0399): a
    /// spreadsheet has the controls, with their rows as the mockups 506 and
    /// 507 draw them.
    #[test]
    fn b122_t088_t089_the_controls_have_their_options() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table();
                let id = last(editor);
                select_cells(editor, id, (1, 1), (1, 1));
                let pane = pane(editor);
                pane.show(editor);
                let named = |name: &str| {
                    let model = pane.format.model().unwrap();
                    (0..model.n_items()).find(|at| {
                        let item = model.item(*at).and_downcast::<gtk::StringObject>();
                        item.is_some_and(|item| item.string() == name)
                    })
                };
                let sheet = surface == "sheet";
                for name in CONTROLS {
                    assert_eq!(named(name).is_some(), sheet, "{name} on a {surface}");
                }
                if !sheet {
                    return;
                }
                let format = || {
                    pane.show(editor);
                    let table = editor.table_selection().unwrap().0;
                    table.cell(1, 1).format.clone()
                };
                let shown = || -> Vec<String> {
                    let rows = pane.options().into_iter().flat_map(rows::Row::lines);
                    rows.filter(|line| line.get_visible())
                        .map(|line| line.property::<String>("title"))
                        .collect()
                };
                pane.format.set_selected(named("Checkbox").unwrap());
                assert_eq!(format(), Format::Checkbox);
                assert!(shown().is_empty());
                pane.format.set_selected(named("Slider").unwrap());
                let slider = [
                    "Minimum",
                    "Maximum",
                    "Increment",
                    "Position",
                    "Display As",
                    "Decimals",
                    "Negative Numbers",
                    "Thousands Separator",
                ];
                format();
                assert_eq!(shown(), slider);
                assert_eq!(pane.most.text(), "100");
                pane.step.set_value(0.25);
                pane.position.set_selected(0);
                // The least pushes the most.
                pane.least.set_value(200.0);
                pane.display.set_selected(1);
                pane.decimals.set_value(1.0);
                let now = format();
                let dial = now.dial().unwrap();
                assert_eq!((dial.least, dial.most), (Num(200.0), Num(200.0)));
                assert_eq!((dial.step, dial.below), (Num(0.25), false));
                assert!(matches!(
                    dial.shown,
                    Format::Currency {
                        decimals: Some(1),
                        ..
                    }
                ));
                assert_eq!(pane.step.text(), "0.25");
                // An increment of nothing is refused.
                pane.step.set_value(0.0);
                format();
                assert_eq!(pane.step.text(), "0.25");
                pane.format.set_selected(named("Stepper").unwrap());
                assert!(matches!(format(), Format::Stepper(_)));
                assert!(!shown().contains(&"Position".to_owned()));
                pane.format.set_selected(named("Text").unwrap());
                assert_eq!(format(), Format::Text);
            });
        });
    }
}
