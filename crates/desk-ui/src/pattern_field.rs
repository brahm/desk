// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The field of a custom format (T086, NS-0380 to NS-0391): its pieces as
//! buttons in a line of text, with free text between them. A piece enters
//! by a click or a drag, moves by a drag, goes away with Backspace, and has
//! the menu of its forms. The mockups are tables/514 to 516 and 523.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use adw::prelude::*;
use desk_model::table::{
    Fill, FractionPrecision, Locale, Pattern, PatternKind, Piece, Scale, Section, Space,
};
use gtk::{gdk, gio, glib};

use crate::cell_format_pane::{ACCURACIES, SAMPLE_DATE, named_currencies};
use crate::formatting::escape_closes;
use crate::i18n::{n_, tr};

/// The most digits that Add Digit and Number of Digits give.
const MOST_DIGITS: u32 = 15;

/// The scales, by what the menu calls them, in the order of [`Scale::ALL`].
const SCALES: [&str; 13] = [
    n_("Percent"),
    n_("Percent (%)"),
    n_("Hundreds"),
    n_("Hundreds (C)"),
    n_("Thousands"),
    n_("Thousands (K)"),
    n_("Millions"),
    n_("Millions (M)"),
    n_("Billions"),
    n_("Billions (B)"),
    n_("Trillions"),
    n_("Trillions (T)"),
    n_("Scientific"),
];

/// The widths of a space, by what the menu calls them.
const SPACES: [(Space, &str); 4] = [
    (Space::Narrow, n_("Narrow")),
    (Space::Normal, n_("Normal")),
    (Space::Wide, n_("Wide")),
    (Space::Flexible, n_("Flexible")),
];

/// The pieces of a date, by symbol and name, in the order of the picture.
const DATES: [(char, u32, &str); 14] = [
    ('E', 4, n_("Day of Week")),
    ('M', 4, n_("Month")),
    ('d', 1, n_("Day of Month")),
    ('y', 4, n_("Year")),
    ('G', 1, n_("Era")),
    ('D', 1, n_("Day of Year")),
    ('w', 1, n_("Week of Year")),
    ('W', 1, n_("Week of Month")),
    ('F', 1, n_("Day of Week in Month")),
    ('H', 2, n_("Hour")),
    ('m', 2, n_("Minute")),
    ('s', 2, n_("Second")),
    ('a', 1, n_("AM/PM")),
    ('S', 3, n_("Milliseconds")),
];

/// The forms of the hour, by the hours it counts.
const HOURS: [(char, u32, &str); 8] = [
    ('h', 1, "1–12"),
    ('h', 2, "01–12"),
    ('H', 1, "0–23"),
    ('H', 2, "00–23"),
    ('K', 1, "0–11"),
    ('K', 2, "00–11"),
    ('k', 1, "1–24"),
    ('k', 2, "01–24"),
];

/// The pieces that a kind of format offers, by name.
pub(crate) fn offered(kind: PatternKind, locale: &Locale) -> Vec<(String, Piece)> {
    match kind {
        PatternKind::Number => vec![
            (tr("Integers"), INTEGERS),
            (tr("Decimals"), DECIMALS),
            (tr("Scale"), Piece::Scale(Scale::ThousandsK)),
            (tr("Currency"), Piece::Currency(locale.currency.clone())),
            (tr("Space"), Piece::Space(Space::Normal)),
        ],
        PatternKind::Date => DATES
            .iter()
            .map(|(symbol, n, name)| (tr(name), Piece::Date(*symbol, *n)))
            .collect(),
        PatternKind::Text => vec![(tr("Cell Text"), Piece::CellText)],
    }
}

/// The digits of a new format, as `#,###`.
pub(crate) const INTEGERS: Piece = Piece::Integers {
    digits: 4,
    fill: Fill::Nothing,
    separator: true,
};

/// The decimals of a new format, as `.##`.
pub(crate) const DECIMALS: Piece = Piece::Decimals {
    digits: 2,
    least: 0,
    spaces: false,
};

/// What a piece writes in the sample date.
fn date_sample(symbol: char, n: u32, locale: &Locale) -> String {
    let pattern = Pattern {
        kind: PatternKind::Date,
        sections: vec![Section {
            pieces: vec![Piece::Date(symbol, n)],
            ..Section::default()
        }],
    };
    let format = desk_model::table::Format::Custom(desk_model::table::CustomFormat {
        name: String::new(),
        pattern: pattern.write().into(),
    });
    let date = desk_model::table::Value::Date(SAMPLE_DATE);
    format.show(&date, locale).text
}

/// What the button of a piece says, and the name of the piece.
fn labels(piece: &Piece, locale: &Locale) -> (String, String) {
    let marks = |sign: char, n: u32| sign.to_string().repeat(n as usize);
    match piece {
        Piece::Integers {
            digits,
            fill,
            separator,
        } => {
            let sign = match fill {
                Fill::Nothing => '#',
                Fill::Zeros => '0',
                Fill::Spaces => '_',
            };
            let mut text = String::new();
            for left in (1..=(*digits).min(MOST_DIGITS)).rev() {
                text.push(sign);
                if *separator && left > 1 && left % 3 == 1 {
                    text.push(',');
                }
            }
            (text, tr("Integers"))
        }
        Piece::Decimals {
            digits,
            least,
            spaces,
        } => {
            let least = (*least).min(MOST_DIGITS);
            let rest = (*digits).min(MOST_DIGITS) - least;
            let text = marks('0', least) + &marks(if *spaces { '_' } else { '#' }, rest);
            (format!(".{text}"), tr("Decimals"))
        }
        Piece::Fraction(FractionPrecision::UpTo(n)) => {
            let part = marks('#', u32::from(*n));
            (format!("{part}/{part}"), tr("Decimals"))
        }
        Piece::Fraction(FractionPrecision::Exactly(n)) => (format!("#/{n}"), tr("Decimals")),
        Piece::Scale(Scale::Scientific) => ("E+00".to_owned(), tr("Scale")),
        Piece::Scale(scale) if scale.sign().is_empty() => {
            let at = Scale::ALL.iter().position(|s| s == scale).unwrap_or(0);
            (tr(SCALES[at]), tr("Scale"))
        }
        Piece::Scale(scale) => (scale.sign().to_owned(), tr("Scale")),
        Piece::Currency(sign) => (sign.clone(), tr("Currency")),
        Piece::Space(Space::Normal) => (tr("Space"), tr("Space")),
        Piece::Space(space) => {
            let name = SPACES.iter().find(|(s, _)| s == space).map_or("", |s| s.1);
            (tr(name), tr("Space"))
        }
        Piece::CellText => (tr("Cell Text"), tr("Cell Text")),
        Piece::Date(symbol, n) => {
            let hour = if "hHKk".contains(*symbol) {
                'H'
            } else {
                *symbol
            };
            let name = DATES.iter().find(|d| d.0 == hour).map_or("", |d| d.2);
            (date_sample(*symbol, *n, locale), tr(name))
        }
        Piece::Text(text) => (text.clone(), text.clone()),
    }
}

/// An item of the menu of a piece: what the piece becomes, and whether it
/// is that now; none for an item that only does something.
struct Item(String, Piece, Option<bool>);

/// The groups of the menu of a piece, and the submenu at its end.
fn menu_of(piece: &Piece, locale: &Locale) -> (Vec<Vec<Item>>, Vec<Item>) {
    let digits_menu = |now: u32, with: &dyn Fn(u32) -> Piece| {
        let more = (now + 1).min(MOST_DIGITS.max(now));
        let step = vec![
            Item(tr("Add Digit"), with(more), None),
            Item(tr("Remove Digit"), with(now.saturating_sub(1).max(1)), None),
        ];
        let numbers = (1..=MOST_DIGITS)
            .map(|n| Item(n.to_string(), with(n), Some(n == now)))
            .collect();
        (step, numbers)
    };
    let dates = |forms: &[(char, u32)]| {
        let item = |(symbol, n): &(char, u32)| {
            let form = Piece::Date(*symbol, *n);
            let now = form == *piece;
            Item(date_sample(*symbol, *n, locale), form, Some(now))
        };
        vec![forms.iter().map(item).collect()]
    };
    match piece {
        Piece::Integers {
            digits,
            fill,
            separator,
        } => {
            let with = |digits, fill, separator| Piece::Integers {
                digits,
                fill,
                separator,
            };
            // A click on the one that is on turns it off.
            let filled = |name: &str, wanted: Fill| {
                let on = *fill == wanted;
                let next = if on { Fill::Nothing } else { wanted };
                Item(tr(name), with(*digits, next, *separator), Some(on))
            };
            let (step, numbers) = digits_menu(*digits, &|n| with(n, *fill, *separator));
            let name = if *separator {
                tr("Hide Separator")
            } else {
                tr("Show Separator")
            };
            let groups = vec![
                vec![Item(name, with(*digits, *fill, !separator), None)],
                vec![
                    filled(n_("Show Zeros for Unused Digits"), Fill::Zeros),
                    filled(n_("Use Spaces for Unused Digits"), Fill::Spaces),
                ],
                step,
            ];
            (groups, numbers)
        }
        Piece::Decimals {
            digits,
            least,
            spaces,
        } => {
            let zeros = *least == *digits;
            let with = |digits, least, spaces| Piece::Decimals {
                digits,
                least,
                spaces,
            };
            // A pattern of a file can show some of its zeros always.
            let some = if zeros { 0 } else { *least };
            let (step, numbers) = digits_menu(*digits, &|n| {
                with(n, if zeros { n } else { some.min(n) }, *spaces)
            });
            let groups = vec![
                vec![
                    Item(tr("Decimals"), piece.clone(), Some(true)),
                    Item(
                        tr("Fractions"),
                        Piece::Fraction(FractionPrecision::UpTo(1)),
                        Some(false),
                    ),
                ],
                vec![
                    Item(
                        tr("Show Trailing Zeros"),
                        with(*digits, if zeros { 0 } else { *digits }, false),
                        Some(zeros),
                    ),
                    Item(
                        tr("Use Spaces for Trailing Zeros"),
                        with(*digits, some, !spaces),
                        Some(*spaces),
                    ),
                ],
                step,
            ];
            (groups, numbers)
        }
        Piece::Fraction(precision) => {
            let accuracy = |(p, name): &(FractionPrecision, &str)| {
                Item(tr(name), Piece::Fraction(*p), Some(p == precision))
            };
            let groups = vec![
                vec![
                    Item(tr("Decimals"), DECIMALS, Some(false)),
                    Item(tr("Fractions"), piece.clone(), Some(true)),
                ],
                ACCURACIES.iter().map(accuracy).collect(),
            ];
            (groups, Vec::new())
        }
        Piece::Scale(scale) => {
            let item =
                |(s, name): (Scale, &str)| Item(tr(name), Piece::Scale(s), Some(s == *scale));
            let all: Vec<Item> = Scale::ALL.into_iter().zip(SCALES).map(item).collect();
            (vec![all], Vec::new())
        }
        Piece::Space(space) => {
            let item =
                |(s, name): &(Space, &str)| Item(tr(name), Piece::Space(*s), Some(s == space));
            (vec![SPACES.iter().map(item).collect()], Vec::new())
        }
        Piece::Date(symbol, _) => {
            let forms = |most: u32| (1..=most).map(|n| (*symbol, n)).collect::<Vec<_>>();
            let groups = match symbol {
                'M' => dates(&forms(4)),
                'd' | 'w' | 'm' | 's' => dates(&forms(2)),
                'D' => dates(&forms(3)),
                'S' => dates(&forms(5)),
                'y' => dates(&[('y', 2), ('y', 4)]),
                'E' => dates(&[('E', 3), ('E', 4)]),
                'h' | 'H' | 'K' | 'k' => {
                    let item = |(symbol, n, name): &(char, u32, &str)| {
                        let form = Piece::Date(*symbol, *n);
                        let now = form == *piece;
                        Item((*name).to_owned(), form, Some(now))
                    };
                    vec![HOURS.iter().map(item).collect()]
                }
                _ => Vec::new(),
            };
            (groups, Vec::new())
        }
        Piece::Currency(_) | Piece::CellText | Piece::Text(_) => (Vec::new(), Vec::new()),
    }
}

/// A piece that is being dragged, and the place it leaves in its field.
#[derive(Clone)]
struct Dragged {
    piece: Piece,
    from: Option<(Weak<PatternField>, gtk::TextChildAnchor)>,
}

/// Lets a widget be dragged as a piece.
pub(crate) fn drag_piece(widget: &impl IsA<gtk::Widget>, piece: &Piece) {
    drag(widget, piece, None);
}

fn drag(
    widget: &impl IsA<gtk::Widget>,
    piece: &Piece,
    from: Option<(Weak<PatternField>, gtk::TextChildAnchor)>,
) {
    let source = gtk::DragSource::builder()
        .actions(gdk::DragAction::COPY)
        .propagation_phase(gtk::PropagationPhase::Capture)
        .build();
    let dragged = Dragged {
        piece: piece.clone(),
        from,
    };
    source.connect_prepare(move |source, x, y| {
        let widget = source.widget()?;
        let icon = gtk::WidgetPaintable::new(Some(&widget));
        source.set_icon(Some(&icon), x as i32, y as i32);
        let value = glib::BoxedAnyObject::new(dragged.clone()).to_value();
        Some(gdk::ContentProvider::for_value(&value))
    });
    widget.add_controller(source);
}

/// The field: a line of text with the pieces in it.
pub(crate) struct PatternField {
    view: gtk::TextView,
    /// The pieces in the text, each by its place.
    pieces: RefCell<Vec<(gtk::TextChildAnchor, Piece)>>,
    locale: Locale,
    /// Whether the text is being changed here and not by the person.
    filling: Cell<bool>,
    /// What to do when the format changes.
    changed: RefCell<Option<Box<dyn Fn()>>>,
}

impl PatternField {
    /// A field with a name for the screen reader.
    pub(crate) fn new(name: &str, locale: &Locale) -> Rc<Self> {
        let view = gtk::TextView::builder()
            .hexpand(true)
            .valign(gtk::Align::Center)
            .wrap_mode(gtk::WrapMode::WordChar)
            .accepts_tab(false)
            .css_classes(["pattern-field"])
            .tooltip_text(tr("Drag the pieces or type here to change the format"))
            .build();
        view.update_property(&[gtk::accessible::Property::Label(name)]);
        let field = Rc::new(Self {
            view,
            pieces: RefCell::default(),
            locale: locale.clone(),
            filling: Cell::new(false),
            changed: RefCell::default(),
        });
        let weak = Rc::downgrade(&field);
        field.view.buffer().connect_changed(move |_| {
            if let Some(field) = weak.upgrade() {
                field.tell();
            }
        });
        // The field is of one line: Enter is the Done of the sheet.
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(|keys, key, _, _| {
            let field = keys.widget().filter(WidgetExt::is_focus);
            if let Some(field) = field
                && matches!(key, gdk::Key::Return | gdk::Key::KP_Enter)
            {
                field.activate_default();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        field.view.add_controller(keys);
        let drop = gtk::DropTarget::new(glib::BoxedAnyObject::static_type(), gdk::DragAction::COPY);
        let weak = Rc::downgrade(&field);
        drop.connect_motion(move |_, x, y| {
            if let Some(field) = weak.upgrade() {
                field.view.buffer().place_cursor(&field.place_at(x, y));
            }
            gdk::DragAction::COPY
        });
        let weak = Rc::downgrade(&field);
        drop.connect_drop(move |_, value, x, y| {
            let dropped = value.get::<glib::BoxedAnyObject>().ok();
            let (Some(field), Some(dropped)) = (weak.upgrade(), dropped) else {
                return false;
            };
            let Ok(dragged) = dropped.try_borrow::<Dragged>() else {
                return false;
            };
            field.view.buffer().place_cursor(&field.place_at(x, y));
            field.take(&dragged);
            true
        });
        field.view.add_controller(drop);
        field
    }

    /// The widget of the field.
    pub(crate) fn widget(&self) -> &gtk::TextView {
        &self.view
    }

    /// What to do each time the format changes.
    pub(crate) fn connect_changed(&self, changed: impl Fn() + 'static) {
        *self.changed.borrow_mut() = Some(Box::new(changed));
    }

    fn tell(&self) {
        if !self.filling.get()
            && let Some(changed) = &*self.changed.borrow()
        {
            changed();
        }
    }

    /// The place in the text under a point of the field.
    fn place_at(&self, x: f64, y: f64) -> gtk::TextIter {
        let (x, y) =
            self.view
                .window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
        match self.view.iter_at_position(x, y) {
            Some((mut at, trailing)) => {
                at.forward_chars(trailing);
                at
            }
            None => self.view.buffer().end_iter(),
        }
    }

    /// Puts a dragged piece at the cursor, and takes it from where it was.
    fn take(self: &Rc<Self>, dragged: &Dragged) {
        if let Some((from, anchor)) = &dragged.from
            && let Some(from) = from.upgrade()
            && !anchor.is_deleted()
        {
            let buffer = from.view.buffer();
            let mut start = buffer.iter_at_child_anchor(anchor);
            let mut end = start;
            end.forward_char();
            from.filling.set(Rc::ptr_eq(&from, self));
            buffer.delete(&mut start, &mut end);
            from.filling.set(false);
        }
        self.insert(&dragged.piece);
    }

    /// Puts a piece at the cursor.
    pub(crate) fn insert(self: &Rc<Self>, piece: &Piece) {
        let buffer = self.view.buffer();
        let mut at = buffer.iter_at_mark(&buffer.get_insert());
        self.filling.set(true);
        self.insert_at(&mut at, piece);
        self.filling.set(false);
        self.tell();
    }

    fn insert_at(self: &Rc<Self>, at: &mut gtk::TextIter, piece: &Piece) {
        let buffer = self.view.buffer();
        if let Piece::Text(text) = piece {
            buffer.insert(at, text);
            return;
        }
        let anchor = buffer.create_child_anchor(at);
        self.pieces
            .borrow_mut()
            .push((anchor.clone(), piece.clone()));
        let pill = self.pill(&anchor, piece);
        self.view.add_child_at_anchor(&pill, &anchor);
    }

    /// Shows a format from its pieces.
    pub(crate) fn set_pieces(self: &Rc<Self>, pieces: &[Piece]) {
        let buffer = self.view.buffer();
        self.filling.set(true);
        buffer.set_text("");
        self.pieces.borrow_mut().clear();
        for piece in pieces {
            self.insert_at(&mut buffer.end_iter(), piece);
        }
        buffer.place_cursor(&buffer.end_iter());
        self.filling.set(false);
        self.tell();
    }

    /// The pieces of the format, in the order of the field.
    pub(crate) fn pieces(&self) -> Vec<Piece> {
        let mut out: Vec<Piece> = Vec::new();
        let mut at = self.view.buffer().start_iter();
        while !at.is_end() {
            if let Some(anchor) = at.child_anchor() {
                let pieces = self.pieces.borrow();
                let piece = pieces.iter().find(|(a, _)| *a == anchor);
                out.extend(piece.map(|(_, piece)| piece.clone()));
            } else {
                // A pasted line break is a space.
                let c = if at.ends_line() { ' ' } else { at.char() };
                match out.last_mut() {
                    Some(Piece::Text(text)) => text.push(c),
                    _ => out.push(Piece::Text(c.to_string())),
                }
            }
            at.forward_char();
        }
        out
    }

    /// Changes the piece at a place, whose button is made again.
    fn change(self: &Rc<Self>, anchor: &gtk::TextChildAnchor, piece: &Piece) {
        if anchor.is_deleted() {
            return;
        }
        let buffer = self.view.buffer();
        let mut start = buffer.iter_at_child_anchor(anchor);
        let mut end = start;
        end.forward_char();
        self.filling.set(true);
        buffer.delete(&mut start, &mut end);
        self.insert_at(&mut start, piece);
        self.filling.set(false);
        self.tell();
        self.view.grab_focus();
    }

    /// The button of a piece, with the menu of its forms when it has any.
    fn pill(self: &Rc<Self>, anchor: &gtk::TextChildAnchor, piece: &Piece) -> gtk::Widget {
        let (label, name) = labels(piece, &self.locale);
        let weak = Rc::downgrade(self);
        let change = {
            let (weak, anchor) = (weak.clone(), anchor.clone());
            move |piece: &Piece| {
                // After the menu closes: its button goes away.
                let (weak, anchor, piece) = (weak.clone(), anchor.clone(), piece.clone());
                glib::idle_add_local_once(move || {
                    if let Some(field) = weak.upgrade() {
                        field.change(&anchor, &piece);
                    }
                });
            }
        };
        let (groups, numbers) = menu_of(piece, &self.locale);
        let pill: gtk::Widget = if let Piece::Currency(sign) = piece {
            self.currencies(sign, change).upcast()
        } else if groups.is_empty() {
            let text = gtk::Label::new(Some(&label));
            text.set_css_classes(&["pattern-piece"]);
            text.upcast()
        } else {
            let actions = gio::SimpleActionGroup::new();
            let menu = gio::Menu::new();
            let count = Cell::new(0);
            let add = |to: &gio::Menu, item: Item| {
                let Item(label, piece, now) = item;
                count.set(count.get() + 1);
                let id = format!("form{}", count.get());
                let action = match now {
                    Some(now) => gio::SimpleAction::new_stateful(&id, None, &now.to_variant()),
                    None => gio::SimpleAction::new(&id, None),
                };
                let change = change.clone();
                action.connect_activate(move |_, _| change(&piece));
                actions.add_action(&action);
                let shown = gio::MenuItem::new(None, Some(&format!("piece.{id}")));
                shown.set_label(Some(&label.replace('_', "__")));
                to.append_item(&shown);
            };
            let last = groups.len() - 1;
            let mut numbers = Some(numbers).filter(|numbers| !numbers.is_empty());
            for (i, group) in groups.into_iter().enumerate() {
                let section = gio::Menu::new();
                for item in group {
                    add(&section, item);
                }
                if i == last
                    && let Some(numbers) = numbers.take()
                {
                    let submenu = gio::Menu::new();
                    for item in numbers {
                        add(&submenu, item);
                    }
                    section.append_submenu(Some(&tr("Number of Digits")), &submenu);
                }
                menu.append_section(None, &section);
            }
            let button = open_button(&label);
            let view = self.view.downgrade();
            button.connect_clicked(move |button| {
                let menu = gtk::PopoverMenu::from_model(Some(&menu));
                menu.insert_action_group("piece", Some(&actions));
                open(&view, button, menu.upcast_ref());
            });
            button.upcast()
        };
        pill.set_tooltip_text(Some(&name));
        pill.update_property(&[gtk::accessible::Property::Label(&format!(
            "{name}: {label}"
        ))]);
        drag(&pill, piece, Some((weak, anchor.clone())));
        pill
    }

    /// The button of a currency, whose list has a search.
    fn currencies(&self, sign: &str, change: impl Fn(&Piece) + 'static) -> gtk::Button {
        let button = open_button(sign);
        let (view, locale, sign) = (self.view.downgrade(), self.locale.clone(), sign.to_owned());
        let change = Rc::new(change);
        button.connect_clicked(move |button| {
            let list = gtk::ListBox::builder()
                .selection_mode(gtk::SelectionMode::Browse)
                .build();
            let all = Rc::new(named_currencies(&locale));
            for (i, (name, s)) in all.iter().enumerate() {
                list.append(&gtk::Label::builder().label(name).xalign(0.0).build());
                if *s == sign && list.selected_row().is_none() {
                    list.select_row(list.row_at_index(i as i32).as_ref());
                }
            }
            let search = gtk::SearchEntry::new();
            escape_closes(&search);
            let looked = search.clone();
            let names = all.clone();
            list.set_filter_func(move |row| {
                let name = names.get(row.index() as usize).map(|(name, _)| name);
                let words = looked.text().to_lowercase();
                name.is_some_and(|name| name.to_lowercase().contains(&words))
            });
            let shown = list.clone();
            search.connect_search_changed(move |_| shown.invalidate_filter());
            let shown = list.clone();
            search.connect_activate(move |_| {
                let mut rows = (0..).map_while(|i| shown.row_at_index(i));
                if let Some(row) = rows.find(WidgetExt::is_child_visible) {
                    row.activate();
                }
            });
            let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
            content.append(&search);
            content.append(
                &gtk::ScrolledWindow::builder()
                    .child(&list)
                    .hscrollbar_policy(gtk::PolicyType::Never)
                    .min_content_height(280)
                    .build(),
            );
            let popover = gtk::Popover::builder().child(&content).build();
            let (change, weak) = (change.clone(), popover.downgrade());
            list.connect_row_activated(move |_, row| {
                if let Some(popover) = weak.upgrade() {
                    popover.popdown();
                }
                if let Some((_, sign)) = all.get(row.index() as usize) {
                    change(&Piece::Currency(sign.clone()));
                }
            });
            open(&view, button, &popover);
        });
        button
    }
}

/// A button that opens the forms of a piece.
fn open_button(label: &str) -> gtk::Button {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.append(&gtk::Label::new(Some(label)));
    content.append(&gtk::Image::from_icon_name("pan-down-symbolic"));
    let button = gtk::Button::builder()
        .child(&content)
        .css_classes(["pattern-piece"])
        .build();
    button.update_property(&[gtk::accessible::Property::HasPopup(true)]);
    button
}

/// Opens a popover at a piece. It belongs to the field: GTK gives no height
/// to the popover of a menu button that is inside a text view.
pub(crate) fn open(
    view: &glib::WeakRef<gtk::TextView>,
    at: &impl IsA<gtk::Widget>,
    popover: &gtk::Popover,
) {
    let Some(view) = view.upgrade() else { return };
    popover.set_parent(&view);
    popover.set_pointing_to(
        at.compute_bounds(&view)
            .map(|at| {
                let (x, y) = (at.x() as i32, at.y() as i32);
                gdk::Rectangle::new(x, y, at.width() as i32, at.height() as i32)
            })
            .as_ref(),
    );
    popover.connect_closed(|popover| {
        // After what was chosen in it is done.
        let popover = popover.clone();
        glib::idle_add_local_once(move || popover.unparent());
    });
    // The sections of a new menu get their titles at the next idle time, and
    // a menu that is open does not grow for them (see `item_menu::open`).
    let popover = popover.downgrade();
    glib::idle_add_local_once(move || {
        if let Some(popover) = popover.upgrade().filter(|it| it.parent().is_some()) {
            popover.popup();
        }
    });
}

/// How the field and its pieces look.
pub(crate) const CSS: &str = "
.pattern-field, .pattern-field text { background: none; }
.pattern-piece {
  padding: 9px 18px;
  margin: 1px 2px;
  font-weight: bold;
  border-radius: 9999px;
  background-color: var(--accent-bg-color);
  color: var(--accent-fg-color);
}
.pattern-line { padding: 7px 10px; }
";

#[cfg(test)]
mod tests {
    use super::*;

    /// B-122, T086 (AC-13; NS-0385): another number of decimals keeps the
    /// zeros that the format always shows, as `.0##` of a file has.
    #[test]
    fn b122_t086_the_number_of_decimals_keeps_the_zeros_shown() {
        let form = |digits, least, spaces| Piece::Decimals {
            digits,
            least,
            spaces,
        };
        let menu = |piece: Piece| {
            let (groups, numbers) = menu_of(&piece, &Locale::en_us());
            let all = groups.into_iter().flatten().chain(numbers);
            all.map(|Item(name, piece, _)| (name, piece))
                .collect::<Vec<_>>()
        };
        let after = |piece: Piece, name: &str| {
            let item = menu(piece).into_iter().find(|item| item.0 == name);
            item.unwrap_or_else(|| panic!("no item {name}")).1
        };
        let some = form(3, 1, false);
        assert_eq!(after(some.clone(), "Add Digit"), form(4, 1, false));
        assert_eq!(after(some.clone(), "Remove Digit"), form(2, 1, false));
        assert_eq!(after(some.clone(), "5"), form(5, 1, false));
        assert_eq!(after(some.clone(), "1"), form(1, 1, false));
        let spaces = "Use Spaces for Trailing Zeros";
        assert_eq!(after(some.clone(), spaces), form(3, 1, true));
        assert_eq!(after(some, "Show Trailing Zeros"), form(3, 3, false));
        // With all of them shown, a new digit is one more zero, and spaces
        // take their places.
        assert_eq!(after(form(2, 2, false), "Add Digit"), form(3, 3, false));
        assert_eq!(after(form(2, 2, false), spaces), form(2, 0, true));
        assert_eq!(
            after(form(2, 2, false), "Show Trailing Zeros"),
            form(2, 0, false)
        );
    }
}
