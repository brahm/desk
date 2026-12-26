// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The controls that cells can show in place of their value: a checkbox,
//! stars, a slider, a stepper or a pop-up menu (T088, T089,
//! B-122-cell-formats AC-19 to AC-24).

use std::sync::Arc;

use desk_formula::Value;

use crate::cell::{CellText, Content, Num};
use crate::format::{Format, Locale, Negative, parse_input};

/// The most stars of a rating.
pub const MOST_STARS: f64 = 5.0;

/// The most items of a pop-up menu, as in Numbers.
pub const MOST_CHOICES: usize = 250;

/// The numbers that a slider or a stepper gives.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Dial {
    /// The least.
    pub least: Num,
    /// The most.
    pub most: Num,
    /// From one to the next.
    pub step: Num,
    /// Whether the slider shows below the cell, and not at its right.
    #[serde(default)]
    pub below: bool,
    /// How the number is written.
    #[serde(default)]
    pub shown: Format,
}

impl Default for Dial {
    fn default() -> Self {
        Self {
            least: Num(1.0),
            most: Num(100.0),
            step: Num(1.0),
            below: true,
            shown: Format::Number {
                decimals: None,
                thousands: false,
                negative: Negative::Minus,
            },
        }
    }
}

impl Dial {
    /// A number brought into the range. A range that ends before it starts,
    /// as a file can have, is its start alone.
    pub fn within(&self, n: f64) -> f64 {
        n.min(self.most.0).max(self.least.0)
    }

    /// The number some steps from another, on the steps that start at the
    /// least.
    pub fn stepped(&self, n: f64, steps: f64) -> f64 {
        let step = self.step.0.abs();
        if step == 0.0 {
            return self.within(n);
        }
        let at = (n - self.least.0) / step;
        // From between two steps, one step goes to the nearest of that side.
        let from = if steps > 0.0 {
            (at + 1e-9).floor()
        } else {
            (at - 1e-9).ceil()
        };
        self.at_step(from + steps)
    }

    /// The step nearest to a number.
    pub fn nearest(&self, n: f64) -> f64 {
        let step = self.step.0.abs();
        if step == 0.0 {
            return self.within(n);
        }
        self.at_step(((n - self.least.0) / step).round())
    }

    fn at_step(&self, steps: f64) -> f64 {
        // The digits past those of the sum are noise: 0.1 + 0.2 is 0.3.
        let to = self.least.0 + steps * self.step.0.abs();
        self.within(format!("{to:.12e}").parse().unwrap_or(to))
    }
}

/// An item of a pop-up menu, with the format that it was typed in.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Choice {
    /// What the cell holds with the item chosen; no formula.
    pub content: Content<String>,
    /// How it is written.
    #[serde(default)]
    pub format: Format,
}

impl Choice {
    /// The item that some typed text is.
    pub fn typed(text: &str, locale: &Locale) -> Self {
        let (content, format) = match text.trim_start().starts_with('=') {
            true => (Content::Text(text.to_owned()), None),
            false => parse_input(text, &Format::Automatic, locale),
        };
        Self {
            content,
            format: format.unwrap_or_default(),
        }
    }

    /// The item that a value is, written in a format.
    pub fn of(value: Value, format: Format) -> Self {
        let content = match value {
            Value::Number(n) => Content::Number(Num(n)),
            Value::Bool(b) => Content::Bool(b),
            Value::Date(d) => Content::Date(Num(d)),
            Value::Duration(d) => Content::Duration(Num(d)),
            Value::Text(text) => Content::Text(text),
            Value::Empty | Value::Error(_) => Content::Empty,
        };
        Self { content, format }
    }

    /// What a cell holds with it chosen.
    pub fn chosen<T: CellText>(&self) -> Content<T> {
        match &self.content {
            Content::Empty | Content::Formula(_) => Content::Empty,
            Content::Text(text) => Content::Text(T::from_plain(text)),
            Content::Number(n) => Content::Number(*n),
            Content::Bool(b) => Content::Bool(*b),
            Content::Date(d) => Content::Date(*d),
            Content::Duration(d) => Content::Duration(*d),
        }
    }

    /// Its text in the menu.
    pub fn text(&self, locale: &Locale) -> String {
        let value = self.content.constant().unwrap_or(Value::Empty);
        self.format.show(&value, locale).text
    }
}

/// The items of a pop-up menu.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Choices {
    /// The items, in their order.
    #[serde(deserialize_with = "items_of_a_file")]
    pub items: Vec<Choice>,
    /// Whether a cell where none was chosen is blank, and not at the first.
    #[serde(default)]
    pub blank: bool,
}

/// Reads the items of a menu, and no more than a menu can have: each cell
/// looks for its value among them.
fn items_of_a_file<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Vec<Choice>, D::Error> {
    let mut items = <Vec<Choice> as serde::Deserialize>::deserialize(from)?;
    items.truncate(MOST_CHOICES);
    Ok(items)
}

impl Choices {
    /// The place of the item that a cell holds.
    pub fn position(&self, value: &Value) -> Option<usize> {
        // Each cell asks this each time it is drawn: no text is copied.
        let same = |item: &Choice| match (&item.content, value) {
            (Content::Text(text), Value::Text(value)) => text == value,
            (Content::Text(_), _) => false,
            (content, value) => content.constant().as_ref() == Some(value),
        };
        self.items.iter().position(same)
    }
}

impl<T: CellText> Content<T> {
    /// The value, but of a formula; none when there is nothing.
    pub fn constant(&self) -> Option<Value> {
        Some(match self {
            Self::Empty | Self::Formula(_) => return None,
            Self::Text(text) => Value::Text(text.plain()),
            Self::Number(n) => Value::Number(n.0),
            Self::Bool(b) => Value::Bool(*b),
            Self::Date(d) => Value::Date(d.0),
            Self::Duration(d) => Value::Duration(d.0),
        })
    }
}

impl Format {
    /// Whether the cell shows a control.
    pub fn is_control(&self) -> bool {
        matches!(
            self,
            Self::Checkbox | Self::Rating | Self::Slider(_) | Self::Stepper(_) | Self::PopUp(_)
        )
    }

    /// The numbers of a slider or of a stepper.
    pub fn dial(&self) -> Option<&Dial> {
        match self {
            Self::Slider(dial) | Self::Stepper(dial) => Some(dial),
            _ => None,
        }
    }

    /// The same, to change them.
    pub fn dial_mut(&mut self) -> Option<&mut Dial> {
        match self {
            Self::Slider(dial) | Self::Stepper(dial) => Some(Arc::make_mut(dial)),
            _ => None,
        }
    }

    /// Whether the cell shows a control in which no text is typed.
    pub fn takes_no_text(&self) -> bool {
        matches!(self, Self::Checkbox | Self::Rating | Self::PopUp(_))
    }

    /// Whether a value shows as a checkbox or as stars, and not as text.
    pub fn draws(&self, value: &Value) -> bool {
        matches!(
            (self, value),
            (Self::Checkbox, Value::Bool(_)) | (Self::Rating, Value::Number(_))
        )
    }

    /// The format whose options the Cell tab shows: that of the number of a
    /// slider or of a stepper, and else this one.
    pub fn number_mut(&mut self) -> &mut Self {
        match self {
            Self::Slider(dial) | Self::Stepper(dial) => &mut Arc::make_mut(dial).shown,
            own => own,
        }
    }

    /// The format that writes a value: the item of a pop-up menu has its
    /// own.
    pub fn written_for(&self, value: &Value) -> &Self {
        match self {
            Self::PopUp(choices) => choices
                .position(value)
                .and_then(|at| choices.items.get(at))
                .map_or(&Self::Automatic, |item| item.format.written()),
            own => own.written(),
        }
    }

    /// What a cell with this format holds before anything is chosen in it.
    pub fn start<T: CellText>(&self) -> Content<T> {
        match self {
            Self::Checkbox => Content::Bool(false),
            Self::Rating => Content::Number(Num(0.0)),
            Self::Slider(dial) | Self::Stepper(dial) => Content::Number(dial.least),
            Self::PopUp(choices) if !choices.blank => {
                choices.items.first().map_or(Content::Empty, Choice::chosen)
            }
            _ => Content::Empty,
        }
    }

    /// What a control takes of something: a checkbox true and false, a
    /// rating and a dial a number, brought into the range, and a pop-up menu
    /// one of its items. None for what it does not take; a formula is of no
    /// control and shows what it gives.
    pub fn take<T: CellText>(&self, content: &Content<T>) -> Option<Content<T>> {
        let number = |n: f64| Some(Content::Number(Num(n)));
        match (self, content) {
            (_, Content::Formula(_)) => Some(content.clone()),
            (_, Content::Empty) => Some(self.start()),
            (Self::Checkbox, Content::Bool(_)) => Some(content.clone()),
            (Self::Checkbox, Content::Number(n)) if n.0 == 0.0 || n.0 == 1.0 => {
                Some(Content::Bool(n.0 == 1.0))
            }
            (Self::Rating | Self::Slider(_) | Self::Stepper(_), Content::Bool(b)) => {
                let as_number = Content::<T>::Number(Num(f64::from(u8::from(*b))));
                self.take(&as_number)
            }
            (Self::Rating, Content::Number(n)) => {
                number((n.0 * 2.0).round().clamp(0.0, 2.0 * MOST_STARS) / 2.0)
            }
            (Self::Slider(dial) | Self::Stepper(dial), Content::Number(n)) => {
                number(dial.within(n.0))
            }
            (Self::PopUp(choices), _) => {
                let value = content.constant()?;
                choices.position(&value).map(|_| content.clone())
            }
            _ => None,
        }
    }

    /// What a control takes of some typed text.
    pub(crate) fn take_typed<T: CellText>(
        &self,
        text: &str,
        locale: &Locale,
    ) -> Option<Content<T>> {
        if let Self::PopUp(choices) = self {
            let text = text.trim().to_lowercase();
            let named = |item: &&Choice| item.text(locale).to_lowercase() == text;
            if let Some(item) = choices.items.iter().find(named) {
                return Some(item.chosen());
            }
        }
        let content = parse_input(text, self.written(), locale).0;
        self.take(&content).filter(|_| !content.is_empty())
    }

    /// The content of a cell that had this format and takes another, when
    /// one of the two is a control; none when what the cell holds cannot
    /// be of the new one, and the cell stays as it is.
    pub(crate) fn hand_over<T: CellText>(
        &self,
        content: &Content<T>,
        to: &Self,
        locale: &Locale,
    ) -> Option<Content<T>> {
        if let (Self::PopUp(was), Self::PopUp(now)) = (self, to) {
            let at = content.constant().and_then(|value| was.position(&value));
            // The cells follow the item that got another name, and start
            // again without the one that went away.
            let renamed = at
                .filter(|_| was.items.len() == now.items.len())
                .and_then(|at| was.items.get(at).zip(now.items.get(at)))
                .filter(|(old, _)| !now.items.contains(old));
            return Some(match renamed {
                Some((_, new)) => new.chosen(),
                None => to.take(content).unwrap_or_else(|| to.start()),
            });
        }
        if to.is_control() {
            return match content {
                Content::Text(text) if !matches!(to, Self::PopUp(_)) => {
                    to.take_typed(&text.plain(), locale)
                }
                _ => to.take(content),
            };
        }
        let of_time = matches!(to, Self::DateTime { .. } | Self::Duration { .. });
        let free = matches!(to, Self::Automatic | Self::Typed(_) | Self::Text);
        match content {
            Content::Text(_) if !free => None,
            Content::Bool(_) | Content::Number(_) if of_time => None,
            Content::Bool(b) if !free => Some(Content::Number(Num(f64::from(u8::from(*b))))),
            _ => Some(content.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Area, Table, TableKind};

    fn table(rows: u32, cols: u32) -> Table<String> {
        Table::new(rows, cols)
    }

    fn popup(items: &[&str], blank: bool) -> Format {
        let en = Locale::en_us();
        let items = items.iter().map(|text| Choice::typed(text, &en)).collect();
        Format::PopUp(Arc::new(Choices { items, blank }))
    }

    fn slider(least: f64, most: f64, step: f64) -> Format {
        Format::Slider(Arc::new(Dial {
            least: Num(least),
            most: Num(most),
            step: Num(step),
            ..Dial::default()
        }))
    }

    /// The content and the text of the first cell.
    fn first(table: &Table<String>) -> (Content<String>, String) {
        let en = Locale::en_us();
        let values = table.values(0.0, &en);
        let text = table.shown(&values, 0, 0, &en).text;
        (table.cell(0, 0).content.clone(), text)
    }

    /// T088, T089 (AC-20 to AC-22): an empty cell starts at the first value
    /// of its control, and a typed value is of that control or is refused.
    #[test]
    fn b122_t088_t089_a_control_takes_its_own_values() {
        let en = Locale::en_us();
        let number = |n: f64| Content::Number(Num(n));
        let text = |t: &str| Content::Text(t.to_owned());
        type Typed<'a> = &'a [(&'a str, Content<String>)];
        let cases: [(Format, Content<String>, Typed); 5] = [
            (
                Format::Checkbox,
                Content::Bool(false),
                &[
                    ("1", Content::Bool(true)),
                    ("no", Content::Bool(true)),
                    ("5", Content::Bool(true)),
                    ("FALSE", Content::Bool(false)),
                ],
            ),
            (
                Format::Rating,
                number(0.0),
                &[
                    ("3", number(3.0)),
                    ("1.5", number(1.5)),
                    ("2.3", number(2.5)),
                    ("9", number(5.0)),
                    ("-1", number(0.0)),
                    ("many", number(0.0)),
                ],
            ),
            (
                slider(1.0, 50.0, 1.0),
                number(1.0),
                &[
                    ("20", number(20.0)),
                    ("20.5", number(20.5)),
                    ("99", number(50.0)),
                    ("", number(50.0)),
                    ("x", number(50.0)),
                ],
            ),
            (
                popup(&["To do", "Done", "3", "$5"], false),
                text("To do"),
                &[
                    ("done", text("Done")),
                    ("3", number(3.0)),
                    ("$5.00", number(5.0)),
                    ("other", number(5.0)),
                ],
            ),
            (popup(&["To do"], true), Content::Empty, &[]),
        ];
        for (format, start, typed) in cases {
            let mut table = table(1, 1);
            table.cell_mut(0, 0).set_format(format.clone(), &en);
            assert_eq!(first(&table).0, start, "{format:?}");
            for (typed, content) in typed {
                table.type_text(0, 0, typed, &en);
                assert_eq!(first(&table).0, *content, "{format:?} {typed}");
                assert_eq!(table.cell(0, 0).format, format);
            }
            // A row added beside starts again, and Delete takes the control.
            assert_eq!(table.cell(0, 0).cleared().content, start);
            table.clear(Area::cell(0, 0), false);
            assert!(table.cell(0, 0).content.is_empty());
            assert_eq!(table.cell(0, 0).format, Format::Automatic);
        }
    }

    /// T088 (NS-1288): what cells hold when they get a control or lose it.
    #[test]
    fn b122_t088_values_go_to_a_control_and_back() {
        let en = Locale::en_us();
        let percent = Format::Percent {
            decimals: None,
            thousands: false,
            negative: Negative::Minus,
        };
        let number = Format::Number {
            decimals: Some(1),
            thousands: false,
            negative: Negative::Minus,
        };
        let date = Format::DateTime {
            date: crate::DateStyle::Short,
            time: crate::TimeStyle::None,
        };
        let menu = || popup(&["To do", "5%", "TRUE"], false);
        let run = |typed: &str, from: Format, to: Format| {
            let mut table = table(1, 1);
            table.type_text(0, 0, typed, &en);
            let cell = table.cell_mut(0, 0);
            cell.set_format(from, &en);
            cell.set_format(to.clone(), &en);
            let kept = table.cell(0, 0).format == to;
            (first(&table).1, kept)
        };
        let shows = |text: &str| (text.to_owned(), true);
        let stays = |text: &str| (text.to_owned(), false);
        let box_ = Format::Checkbox;
        assert_eq!(run("1", box_.clone(), Format::Text), shows("TRUE"));
        assert_eq!(run("1", box_.clone(), number.clone()), shows("1.0"));
        assert_eq!(run("1", box_.clone(), date.clone()), stays("TRUE"));
        assert_eq!(run("TRUE", Format::Text, box_.clone()), shows("TRUE"));
        assert_eq!(run("words", Format::Text, box_.clone()), stays("words"));
        assert_eq!(run("7", Format::Automatic, box_), stays("7"));
        assert_eq!(run("4", Format::Rating, number.clone()), shows("4.0"));
        assert_eq!(run("To do", menu(), number), stays("To do"));
        assert_eq!(run("To do", menu(), Format::Text), shows("To do"));
        assert_eq!(run("5%", menu(), Format::Automatic), stays("5%"));
        assert_eq!(run("5%", menu(), percent), shows("5%"));
        // A formula shows what it gives.
        assert_eq!(run("=1+1", Format::Rating, Format::Checkbox), shows("2"));
        // The cells follow an item with another name, and start again
        // without theirs.
        assert_eq!(run("TRUE", menu(), popup(&["A", "5%", "B"], false)).0, "B");
        assert_eq!(run("TRUE", menu(), popup(&["A", "5%"], false)).0, "A");
        assert_eq!(run("TRUE", menu(), popup(&["A"], true)).0, "");
        assert_eq!(run("TRUE", menu(), popup(&["TRUE", "5%"], true)).0, "TRUE");
    }

    /// T088 (AC-21): the steps of a slider start at its least number, and
    /// its number has a format.
    #[test]
    fn b122_t088_a_dial_goes_by_steps_inside_its_range() {
        let of = |least, most, step| {
            let format = slider(least, most, step);
            format.dial().cloned().unwrap_or_default()
        };
        let dial = of(1.0, 10.0, 4.0);
        assert_eq!(
            [1.0, 5.0, 6.0, 9.0].map(|n| dial.stepped(n, 1.0)),
            [5.0, 9.0, 9.0, 10.0]
        );
        assert_eq!(
            [10.0, 9.0, 6.0, 1.0].map(|n| dial.stepped(n, -1.0)),
            [9.0, 5.0, 5.0, 1.0]
        );
        assert_eq!(of(0.0, 1.0, 0.1).stepped(0.2, 1.0), 0.3);
        assert_eq!([6.9, 7.1, 40.0].map(|n| dial.nearest(n)), [5.0, 9.0, 10.0]);
        // A file can have any numbers.
        assert_eq!(of(5.0, 1.0, 0.0).stepped(3.0, 1.0), 5.0);
        let mut format = slider(0.0, 1.0, 0.1);
        *format.number_mut() = Format::Percent {
            decimals: Some(0),
            thousands: false,
            negative: Negative::Minus,
        };
        let en = Locale::en_us();
        let mut table = table(1, 2);
        table.cell_mut(0, 0).set_format(format, &en);
        table.type_text(0, 0, "50%", &en);
        table.type_text(0, 1, "=A1*2", &en);
        assert_eq!(first(&table), (Content::Number(Num(0.5)), "50%".into()));
        assert_eq!(table.source_text(0, 0, &en), "50%");
        table.cell_mut(0, 0).set_format(Format::Automatic, &en);
        assert_eq!(first(&table).1, "50%");
    }

    /// T051 (AC-24, NS-0087, NS-1703): the two kinds with checkboxes.
    #[test]
    fn b122_t051_a_checklist_has_a_column_of_checkboxes() {
        for (kind, footers) in [(TableKind::Checklist, 0), (TableKind::SumsChecklist, 1)] {
            let mut table = table(4, 3);
            table.set_kind(kind);
            assert_eq!(
                (
                    table.header_rows(),
                    table.header_cols(),
                    table.footer_rows()
                ),
                (1, 0, footers)
            );
            let boxes = (0..4).filter(|row| table.cell(*row, 0).format == Format::Checkbox);
            assert_eq!(boxes.count(), 3 - footers as usize);
            assert!(table.width(0) < table.width(1));
            let sums = (0..3).map(|col| table.cell(3, col).content.formula().is_some());
            let sum = footers > 0;
            assert_eq!(sums.collect::<Vec<_>>(), [false, sum, sum]);
        }
    }

    /// A file cannot give a menu more items than Desk does.
    #[test]
    fn b122_t089_a_file_gives_a_menu_250_items_at_most() {
        let items = vec![Choice::typed("a", &Locale::en_us()); 300];
        let menu = Choices {
            items,
            blank: false,
        };
        let json = serde_json::to_string(&menu).unwrap();
        let read: Choices = serde_json::from_str(&json).unwrap();
        assert_eq!(read.items.len(), MOST_CHOICES);
    }
}
