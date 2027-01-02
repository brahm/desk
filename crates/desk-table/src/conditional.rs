// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Conditional formatting: rules that change how a cell looks by its
//! value (TAB-21, T090).

use std::sync::Arc;

use desk_formula::{
    CellRef, ErrorKind, Expr, Formula, TableName, Value, date_from_days, days_from_date,
};

use crate::cell::{Num, Rgba};

/// What a rule compares the value of a cell with.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Operand {
    /// A number.
    Number(Num),
    /// Text.
    Text(String),
    /// The value of a cell of the same table.
    Cell(#[serde(with = "cell_ref")] CellRef),
    /// The value of a cell of another table (T090, NS-0408).
    Of(
        #[serde(with = "table_name")] TableName,
        #[serde(with = "cell_ref")] CellRef,
    ),
    /// A cell that was deleted with its row or column: no rule that
    /// compares with it applies.
    Deleted,
}

/// A cell reference, saved as its column, row and whether each stays.
mod cell_ref {
    use desk_formula::CellRef;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(r: &CellRef, s: S) -> Result<S::Ok, S::Error> {
        (r.col, r.row, r.col_abs, r.row_abs).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<CellRef, D::Error> {
        let (col, row, col_abs, row_abs) = <(u32, u32, bool, bool)>::deserialize(d)?;
        Ok(CellRef {
            col,
            row,
            col_abs,
            row_abs,
        })
    }
}

/// The name of a table, saved as that of its sheet, if any, and its own.
mod table_name {
    use desk_formula::TableName;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(name: &TableName, s: S) -> Result<S::Ok, S::Error> {
        (&name.sheet, &name.table).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<TableName, D::Error> {
        let (sheet, table) = Deserialize::deserialize(d)?;
        Ok(TableName { sheet, table })
    }
}

impl Operand {
    /// The part of a formula that names the cell; none for a value.
    pub fn reference(&self) -> Option<Expr> {
        Some(match self {
            Self::Number(_) | Self::Text(_) => return None,
            Self::Cell(cell) => Expr::Cell(*cell),
            Self::Of(table, cell) => Expr::Of(Box::new(table.clone()), Box::new(Expr::Cell(*cell))),
            Self::Deleted => Expr::Error(ErrorKind::Reference),
        })
    }

    /// The cell that a part of a formula names. Any other part names none, as
    /// that of a deleted one.
    pub fn of_reference(part: &Expr) -> Self {
        match part {
            Expr::Cell(cell) => Self::Cell(*cell),
            Expr::Of(table, part) => match **part {
                Expr::Cell(cell) => Self::Of(TableName::clone(table), cell),
                _ => Self::Deleted,
            },
            _ => Self::Deleted,
        }
    }

    /// The address of the cell, as a formula has it, such as `Table 2::B2`;
    /// none for a value.
    pub fn address(&self) -> Option<String> {
        let expr = self.reference()?;
        Some(Formula { expr }.to_string().split_off(1))
    }
}

/// The values that a rule is of, the tabs of Choose a Rule. A rule of
/// numbers does not hold for a date.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum RuleKind {
    /// Of any value, as in the files of iWork '09.
    #[default]
    Any,
    /// Of numbers.
    Number,
    /// Of text.
    Text,
    /// Of dates.
    Date,
    /// Of durations.
    Duration,
    /// Of what the cell is: blank, checked, true.
    Cell,
}

/// A unit of the time from today to a date.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum DateUnit {
    /// Days.
    Days,
    /// Weeks.
    Weeks,
    /// Months.
    Months,
    /// Years.
    Years,
}

/// A day some time before or after today.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct FromToday {
    /// How many units.
    pub count: u32,
    /// The unit.
    pub unit: DateUnit,
    /// Whether it is before today.
    pub ago: bool,
}

/// The most units of time that a rule counts.
pub const MOST_UNITS: u32 = 9_999;

impl FromToday {
    /// The day, counted as dates are. A month has its last day where it is
    /// too short.
    fn day(self, today: i64) -> i64 {
        let count = self.count.min(MOST_UNITS) as i32;
        let count = if self.ago { -count } else { count };
        let months = |months: i32| {
            let (y, m, d) = date_from_days(today);
            let first = days_from_date(y, m as i32 + months, 1);
            let next = days_from_date(y, m as i32 + months + 1, 1);
            (first + i64::from(d) - 1).min(next - 1)
        };
        match self.unit {
            DateUnit::Days => today + i64::from(count),
            DateUnit::Weeks => today + 7 * i64::from(count),
            DateUnit::Months => months(count),
            DateUnit::Years => months(count * 12),
        }
    }
}

/// When a rule applies.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Condition {
    /// The value equals the operand.
    Equal(Operand),
    /// The value does not equal the operand.
    NotEqual(Operand),
    /// The value is greater than the operand.
    Greater(Operand),
    /// The value is greater than or equal to the operand.
    GreaterOrEqual(Operand),
    /// The value is less than the operand.
    Less(Operand),
    /// The value is less than or equal to the operand.
    LessOrEqual(Operand),
    /// The value is between the two, both included.
    Between(Operand, Operand),
    /// The value is not between the two.
    NotBetween(Operand, Operand),
    /// The text is.
    TextIs(#[serde(deserialize_with = "text_of_a_file")] Operand),
    /// The text is not.
    TextIsNot(#[serde(deserialize_with = "text_of_a_file")] Operand),
    /// The text starts with.
    StartsWith(#[serde(deserialize_with = "text_of_a_file")] Operand),
    /// The text ends with.
    EndsWith(#[serde(deserialize_with = "text_of_a_file")] Operand),
    /// The text contains.
    Contains(#[serde(deserialize_with = "text_of_a_file")] Operand),
    /// The text does not contain.
    DoesNotContain(#[serde(deserialize_with = "text_of_a_file")] Operand),
    /// The text does not start with.
    DoesNotStartWith(#[serde(deserialize_with = "text_of_a_file")] Operand),
    /// The text does not end with.
    DoesNotEndWith(#[serde(deserialize_with = "text_of_a_file")] Operand),
    /// The number is over zero.
    Positive,
    /// The number is under zero.
    Negative,
    /// The date is yesterday.
    Yesterday,
    /// The date is today.
    Today,
    /// The date is tomorrow.
    Tomorrow,
    /// The date is in this week, month or year.
    InThis(DateUnit),
    /// The date is today or in so many units after it.
    InNext(u32, DateUnit),
    /// The date is today or in so many units before it.
    InLast(u32, DateUnit),
    /// The date is a day counted from today.
    OnDay(FromToday),
    /// The date is before a day counted from today.
    BeforeDay(FromToday),
    /// The date is after a day counted from today.
    AfterDay(FromToday),
    /// The date is between two days counted from today, both included.
    BetweenDays(FromToday, FromToday),
    /// The cell is empty.
    Empty,
    /// The cell is not empty.
    NotEmpty,
    /// The checkbox of the cell is checked.
    Checked,
    /// The checkbox of the cell is not checked.
    NotChecked,
    /// The value is true.
    True,
    /// The value is false.
    False,
}

/// The conditions on dates of the files that Desk saved before phase C4.
#[derive(serde::Deserialize)]
enum OldCondition {
    BeforeToday,
    AfterToday,
    LastSevenDays,
}

/// Reads the text that a rule looks for, a text alone in an older file.
fn text_of_a_file<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Operand, D::Error> {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Now(Operand),
        Old(String),
    }
    Ok(match serde::Deserialize::deserialize(from)? {
        Saved::Now(operand) => operand,
        Saved::Old(text) => Operand::Text(text),
    })
}

/// Reads the condition of a rule, also of an older file.
fn condition_of_a_file<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Condition, D::Error> {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Now(Condition),
        Old(OldCondition),
    }
    let today = FromToday {
        count: 0,
        unit: DateUnit::Days,
        ago: true,
    };
    Ok(match serde::Deserialize::deserialize(from)? {
        Saved::Now(condition) => condition,
        Saved::Old(OldCondition::BeforeToday) => Condition::BeforeDay(today),
        Saved::Old(OldCondition::AfterToday) => Condition::AfterDay(today),
        Saved::Old(OldCondition::LastSevenDays) => Condition::InLast(7, DateUnit::Days),
    })
}

/// What a rule changes: the parts that are set (TAB-21).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct RuleStyle {
    /// The color of the text.
    pub text_color: Option<Rgba>,
    /// Bold.
    pub bold: Option<bool>,
    /// Italic.
    pub italic: Option<bool>,
    /// Underline.
    pub underline: Option<bool>,
    /// Strikethrough.
    pub strike: Option<bool>,
    /// The fill of the cell.
    pub fill: Option<Rgba>,
}

impl RuleStyle {
    /// The parts of this style that `other` does not set yet, added to
    /// it: with several rules, the first that sets an attribute wins.
    pub fn fill_in(&self, other: &mut Self) {
        other.text_color = other.text_color.or(self.text_color);
        other.bold = other.bold.or(self.bold);
        other.italic = other.italic.or(self.italic);
        other.underline = other.underline.or(self.underline);
        other.strike = other.strike.or(self.strike);
        other.fill = other.fill.or(self.fill);
    }
}

/// A rule of conditional formatting.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Rule {
    /// The values that it is of.
    #[serde(default)]
    pub kind: RuleKind,
    /// When it applies.
    #[serde(deserialize_with = "condition_of_a_file")]
    pub condition: Condition,
    /// What it changes.
    pub style: RuleStyle,
}

impl Condition {
    /// The operands of the condition.
    pub fn operands(&self) -> Vec<&Operand> {
        match self {
            Self::Equal(o)
            | Self::NotEqual(o)
            | Self::Greater(o)
            | Self::GreaterOrEqual(o)
            | Self::Less(o)
            | Self::LessOrEqual(o)
            | Self::TextIs(o)
            | Self::TextIsNot(o)
            | Self::StartsWith(o)
            | Self::DoesNotStartWith(o)
            | Self::EndsWith(o)
            | Self::DoesNotEndWith(o)
            | Self::Contains(o)
            | Self::DoesNotContain(o) => vec![o],
            Self::Between(a, b) | Self::NotBetween(a, b) => vec![a, b],
            _ => Vec::new(),
        }
    }

    /// The same, to change them.
    pub fn operands_mut(&mut self) -> Vec<&mut Operand> {
        match self {
            Self::Equal(o)
            | Self::NotEqual(o)
            | Self::Greater(o)
            | Self::GreaterOrEqual(o)
            | Self::Less(o)
            | Self::LessOrEqual(o)
            | Self::TextIs(o)
            | Self::TextIsNot(o)
            | Self::StartsWith(o)
            | Self::DoesNotStartWith(o)
            | Self::EndsWith(o)
            | Self::DoesNotEndWith(o)
            | Self::Contains(o)
            | Self::DoesNotContain(o) => vec![o],
            Self::Between(a, b) | Self::NotBetween(a, b) => vec![a, b],
            _ => Vec::new(),
        }
    }
}

/// Whether rules compare with cells, of their table or of others.
pub(crate) fn name_cells(rules: &[Rule]) -> bool {
    let mut operands = rules.iter().flat_map(|rule| rule.condition.operands());
    operands.any(|o| matches!(o, Operand::Cell(_) | Operand::Of(..)))
}

/// The rules with the cells of their table that they name changed by `f`, as a
/// formula's references are when rows or columns are added or deleted, or
/// the cell is copied or moved; a cell `f` gives none for was deleted.
/// The same rules when none names a cell.
pub(crate) fn map_rule_cells(
    rules: &Arc<[Rule]>,
    f: &mut dyn FnMut(CellRef) -> Option<CellRef>,
) -> Arc<[Rule]> {
    map_operands(rules, &mut |operand| match operand {
        Operand::Cell(cell) => Some(f(*cell).map_or(Operand::Deleted, Operand::Cell)),
        _ => None,
    })
}

/// The rules with what names their cells changed by `f`, as those of a formula
/// that follows the tables that it reads.
pub fn map_rule_references(rules: &Arc<[Rule]>, f: &mut dyn FnMut(Expr) -> Expr) -> Arc<[Rule]> {
    map_operands(rules, &mut |operand| match operand {
        Operand::Cell(_) | Operand::Of(..) => Some(Operand::of_reference(&f(operand.reference()?))),
        _ => None,
    })
}

/// The rules with some of their operands changed by `f`; the same ones when
/// none names a cell.
fn map_operands(
    rules: &Arc<[Rule]>,
    f: &mut dyn FnMut(&Operand) -> Option<Operand>,
) -> Arc<[Rule]> {
    if !name_cells(rules) {
        return rules.clone();
    }
    rules
        .iter()
        .map(|rule| {
            let mut rule = rule.clone();
            for operand in rule.condition.operands_mut() {
                if let Some(changed) = f(operand) {
                    *operand = changed;
                }
            }
            rule
        })
        .collect()
}

/// The rules of a cell in another so many columns and rows away: the cells
/// that they name move along, but for the columns and rows that stay.
pub fn moved_rules(rules: &Arc<[Rule]>, cols: i64, rows: i64) -> Arc<[Rule]> {
    copied_rules(rules, (cols, rows), &mut |r| r.moved(cols, rows))
}

/// The same for a cell that a new row or column copies, where `own` says what
/// becomes of the cells of its table.
pub(crate) fn copied_rules(
    rules: &Arc<[Rule]>,
    (cols, rows): (i64, i64),
    own: &mut dyn FnMut(CellRef) -> Option<CellRef>,
) -> Arc<[Rule]> {
    map_operands(rules, &mut |operand| {
        let moved = match operand {
            Operand::Cell(cell) => own(*cell).map(Operand::Cell),
            Operand::Of(table, cell) => {
                let cell = cell.moved(cols, rows);
                cell.map(|cell| Operand::Of(table.clone(), cell))
            }
            _ => return None,
        };
        Some(moved.unwrap_or(Operand::Deleted))
    })
}

/// What checking `rules` against `value` costs, apart from the cells they
/// compare with: the texts compared, which are put in lower case, for
/// each rule.
pub(crate) fn text_work(rules: &[Rule], value: &Value) -> u64 {
    let own = match value {
        Value::Text(t) => t.len() as u64,
        _ => 0,
    };
    rules
        .iter()
        .map(|rule| {
            let theirs = rule.condition.operands().into_iter().map(|o| match o {
                Operand::Text(t) => t.len(),
                _ => 0,
            });
            1 + own + theirs.sum::<usize>() as u64
        })
        .fold(0, u64::saturating_add)
}

fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) | Value::Date(n) | Value::Duration(n) => Some(*n),
        _ => None,
    }
}

/// The cell that rules look at.
pub struct Tested<'a> {
    /// Its value.
    pub value: &'a Value,
    /// Whether it shows a checkbox.
    pub checkbox: bool,
    /// The day and the time now.
    pub now: f64,
    /// The day that starts a week, from 0 for Sunday.
    pub week_starts: u8,
}

impl Tested<'_> {
    fn today(&self) -> i64 {
        self.now.floor() as i64
    }

    /// The first and the last day of the week, the month or the year now.
    fn this(&self, unit: DateUnit) -> (i64, i64) {
        let today = self.today();
        let (y, m, _) = date_from_days(today);
        let m = m as i32;
        match unit {
            DateUnit::Days => (today, today),
            DateUnit::Weeks => {
                // Day 0 was a Saturday.
                let weekday = (today + 6).rem_euclid(7);
                let first = today - (weekday - i64::from(self.week_starts)).rem_euclid(7);
                (first, first + 6)
            }
            DateUnit::Months => (days_from_date(y, m, 1), days_from_date(y, m + 1, 1) - 1),
            DateUnit::Years => (days_from_date(y, 1, 1), days_from_date(y + 1, 1, 1) - 1),
        }
    }
}

impl Rule {
    /// The kind of the rule: that of its test for one of a file that does not
    /// say it.
    pub fn of_kind(&self) -> RuleKind {
        use Condition::*;
        match (self.kind, &self.condition) {
            (RuleKind::Any, Empty | NotEmpty | Checked | NotChecked | True | False) => {
                RuleKind::Cell
            }
            (
                RuleKind::Any,
                TextIs(_) | TextIsNot(_) | StartsWith(_) | DoesNotStartWith(_) | EndsWith(_)
                | DoesNotEndWith(_) | Contains(_) | DoesNotContain(_),
            ) => RuleKind::Text,
            (
                RuleKind::Any,
                Yesterday | Today | Tomorrow | InThis(_) | InNext(..) | InLast(..) | OnDay(_)
                | BeforeDay(_) | AfterDay(_) | BetweenDays(..),
            ) => RuleKind::Date,
            (RuleKind::Any, _) => RuleKind::Number,
            (kind, _) => kind,
        }
    }

    /// Whether the rule holds for a cell, with `cell` giving the values of
    /// the operands that are cells.
    pub fn holds(&self, tested: &Tested<'_>, cell: &dyn Fn(&Operand) -> Value) -> bool {
        let of_its_kind = match self.kind {
            RuleKind::Any | RuleKind::Cell => true,
            RuleKind::Number => matches!(tested.value, Value::Number(_)),
            RuleKind::Text => matches!(tested.value, Value::Text(_)),
            RuleKind::Date => matches!(tested.value, Value::Date(_)),
            RuleKind::Duration => matches!(tested.value, Value::Duration(_)),
        };
        of_its_kind && self.condition.holds(tested, self.kind, cell)
    }
}

impl Condition {
    fn holds(&self, tested: &Tested<'_>, kind: RuleKind, cell: &dyn Fn(&Operand) -> Value) -> bool {
        // A rule whose cell was deleted no longer applies, "not equal"
        // included, nor does one whose value was not typed yet.
        let none = |o: &&Operand| match o {
            Operand::Deleted => true,
            Operand::Text(text) => text.is_empty(),
            _ => false,
        };
        if self.operands().iter().any(none) {
            return false;
        }
        let value = tested.value;
        let operand = |o: &Operand| match o {
            Operand::Number(n) => Value::Number(n.0),
            Operand::Text(t) => Value::Text(t.clone()),
            Operand::Cell(_) | Operand::Of(..) => cell(o),
            Operand::Deleted => Value::Error(ErrorKind::Reference),
        };
        // The days of two dates are compared, and not their times.
        let whole = |n: f64| match kind {
            RuleKind::Date => n.floor(),
            _ => n,
        };
        let cmp = |o: &Operand| -> Option<std::cmp::Ordering> {
            let other = operand(o);
            match (number(value), number(&other)) {
                (Some(a), Some(b)) => whole(a).partial_cmp(&whole(b)),
                _ => match (value, &other) {
                    (Value::Text(a), Value::Text(b)) => {
                        Some(desk_formula::text_key(a).cmp(&desk_formula::text_key(b)))
                    }
                    _ => None,
                },
            }
        };
        use std::cmp::Ordering::*;
        // Two texts, compared with no regard to capitals.
        let meets = |o: &Operand, test: fn(&str, &str) -> bool| match (value, operand(o)) {
            (Value::Text(own), Value::Text(other)) => {
                test(&own.to_lowercase(), &other.to_lowercase())
            }
            _ => false,
        };
        // Whether the value is a date from one day to another.
        let within = |from: i64, to: i64| match value {
            Value::Date(d) => (from as f64..=to as f64).contains(&d.floor()),
            _ => false,
        };
        let today = tested.today();
        let away = |count: u32, unit, ago| FromToday { count, unit, ago }.day(today);
        match self {
            Self::Equal(o) => cmp(o) == Some(Equal),
            Self::NotEqual(o) => {
                // A table that is no longer there has no cell to compare with.
                let gone = matches!(operand(o), Value::Error(ErrorKind::Reference));
                cmp(o) != Some(Equal) && !matches!(value, Value::Empty) && !gone
            }
            Self::Greater(o) => cmp(o) == Some(Greater),
            Self::GreaterOrEqual(o) => matches!(cmp(o), Some(Greater | Equal)),
            Self::Less(o) => cmp(o) == Some(Less),
            Self::LessOrEqual(o) => matches!(cmp(o), Some(Less | Equal)),
            Self::Between(a, b) | Self::NotBetween(a, b) => {
                let (x, y) = (cmp(a), cmp(b));
                let inside = matches!(x, Some(Greater | Equal)) && matches!(y, Some(Less | Equal))
                    || matches!(x, Some(Less | Equal)) && matches!(y, Some(Greater | Equal));
                let known = x.is_some() && y.is_some();
                if matches!(self, Self::Between(..)) {
                    known && inside
                } else {
                    known && !inside
                }
            }
            Self::TextIs(o) => meets(o, |v, t| v == t),
            Self::TextIsNot(o) => meets(o, |v, t| v != t),
            Self::StartsWith(o) => meets(o, |v, t| v.starts_with(t)),
            Self::DoesNotStartWith(o) => meets(o, |v, t| !v.starts_with(t)),
            Self::EndsWith(o) => meets(o, |v, t| v.ends_with(t)),
            Self::DoesNotEndWith(o) => meets(o, |v, t| !v.ends_with(t)),
            Self::Contains(o) => meets(o, |v, t| v.contains(t)),
            Self::DoesNotContain(o) => meets(o, |v, t| !v.contains(t)),
            Self::Positive => matches!(value, Value::Number(n) if *n > 0.0),
            Self::Negative => matches!(value, Value::Number(n) if *n < 0.0),
            Self::Yesterday => within(today - 1, today - 1),
            Self::Today => within(today, today),
            Self::Tomorrow => within(today + 1, today + 1),
            Self::InThis(unit) => {
                let (first, last) = tested.this(*unit);
                within(first, last)
            }
            // Of seven days, one is today.
            Self::InNext(count, unit) => within(today, away(*count, *unit, false) - 1),
            Self::InLast(count, unit) => within(away(*count, *unit, true) + 1, today),
            Self::OnDay(day) => within(day.day(today), day.day(today)),
            Self::BeforeDay(day) => within(i64::MIN, day.day(today) - 1),
            Self::AfterDay(day) => within(day.day(today) + 1, i64::MAX),
            Self::BetweenDays(a, b) => {
                let (a, b) = (a.day(today), b.day(today));
                within(a.min(b), a.max(b))
            }
            Self::Empty => matches!(value, Value::Empty),
            Self::NotEmpty => !matches!(value, Value::Empty),
            Self::Checked => tested.checkbox && *value == Value::Bool(true),
            Self::NotChecked => tested.checkbox && *value == Value::Bool(false),
            Self::True => *value == Value::Bool(true),
            Self::False => *value == Value::Bool(false),
        }
    }
}

/// The look that the rules give a value: for each attribute, that of the
/// first rule that applies and sets it.
pub fn apply(rules: &[Rule], tested: &Tested<'_>, cell: &dyn Fn(&Operand) -> Value) -> RuleStyle {
    let mut out = RuleStyle::default();
    for rule in rules {
        if rule.holds(tested, cell) {
            rule.style.fill_in(&mut out);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cell with a value, in a region whose weeks start on Monday.
    fn tested(value: &Value, now: f64) -> Tested<'_> {
        Tested {
            value,
            checkbox: false,
            now,
            week_starts: 1,
        }
    }

    fn holds(kind: RuleKind, condition: Condition, value: Value, now: f64) -> bool {
        let rule = Rule {
            kind,
            condition,
            style: RuleStyle::default(),
        };
        rule.holds(&tested(&value, now), &|_| Value::Empty)
    }

    /// T090 (B-122-look-of-tables AC-3, NS-0400 to NS-0403, NS-0406,
    /// NS-0407): a rule looks at the values of its kind alone.
    #[test]
    fn b122_t090_each_kind_of_rule_has_its_tests() {
        use Condition::*;
        let n = |n: f64| Operand::Number(Num(n));
        let text = |t: &str| Value::Text(t.into());
        let number = |c: Condition, v: f64| holds(RuleKind::Number, c, Value::Number(v), 0.0);
        assert!(number(Positive, 2.0) && !number(Positive, 0.0) && !number(Positive, -1.0));
        assert!(number(Negative, -2.0) && !number(Negative, 0.0));
        assert!(number(NotBetween(n(1.0), n(3.0)), 4.0));
        // The same number as a date or a duration is of another kind.
        for (kind, right) in [
            (RuleKind::Number, Value::Number(5.0)),
            (RuleKind::Date, Value::Date(5.0)),
            (RuleKind::Duration, Value::Duration(5.0)),
        ] {
            for value in [Value::Number(5.0), Value::Date(5.0), Value::Duration(5.0)] {
                let same = value == right;
                assert_eq!(
                    holds(kind, GreaterOrEqual(n(5.0)), value.clone(), 0.0),
                    same
                );
                assert!(holds(RuleKind::Any, Equal(n(5.0)), value, 0.0));
            }
        }
        let ab = || Operand::Text("ab".into());
        for (condition, yes, no) in [
            (DoesNotStartWith(ab()), "cab", "ABc"),
            (DoesNotEndWith(ab()), "abc", "cAB"),
        ] {
            assert!(holds(RuleKind::Text, condition.clone(), text(yes), 0.0));
            assert!(!holds(RuleKind::Text, condition.clone(), text(no), 0.0));
            assert!(!holds(RuleKind::Text, condition, Value::Empty, 0.0));
        }
        // T095 AC-6: letters with an accent have the places that Sort gives them.
        for word in ["água", "AZUL"] {
            assert!(holds(
                RuleKind::Any,
                Greater(Operand::Text("Agua".into())),
                text(word),
                0.0
            ));
        }
        assert!(holds(
            RuleKind::Any,
            Less(Operand::Text("azul".into())),
            text("Água"),
            0.0
        ));
        let cell = |c: Condition, v: Value| holds(RuleKind::Cell, c, v, 0.0);
        assert!(cell(Empty, Value::Empty) && !cell(Empty, text("")));
        assert!(cell(NotEmpty, Value::Number(0.0)) && !cell(NotEmpty, Value::Empty));
        assert!(cell(True, Value::Bool(true)) && !cell(True, Value::Number(1.0)));
        assert!(cell(False, Value::Bool(false)) && !cell(False, Value::Empty));
        // Checked is of a checkbox, and not of any true.
        assert!(!cell(Checked, Value::Bool(true)));
        for (condition, on) in [(Checked, true), (NotChecked, false)] {
            let rule = Rule {
                kind: RuleKind::Cell,
                condition,
                style: RuleStyle::default(),
            };
            for value in [true, false] {
                let value_of = Value::Bool(value);
                let tested = Tested {
                    checkbox: true,
                    ..tested(&value_of, 0.0)
                };
                assert_eq!(rule.holds(&tested, &|_| Value::Empty), value == on);
            }
        }
    }

    /// T090 (AC-4, NS-0404, NS-0405): the dates of a rule count from today.
    #[test]
    fn b122_t090_dates_are_counted_from_today() {
        use Condition::*;
        use DateUnit::*;
        let day = |y, m, d| days_from_date(y, m, d) as f64;
        // A Thursday, at noon.
        let now = day(2026, 12, 31) + 0.5;
        // The first and the last day for which each holds.
        let away = |count, unit, ago| FromToday { count, unit, ago };
        for (condition, first, last) in [
            (Yesterday, (2026, 12, 30), (2026, 12, 30)),
            (Today, (2026, 12, 31), (2026, 12, 31)),
            (Tomorrow, (2027, 1, 1), (2027, 1, 1)),
            (InThis(Weeks), (2026, 12, 28), (2027, 1, 3)),
            (InThis(Months), (2026, 12, 1), (2026, 12, 31)),
            (InThis(Years), (2026, 1, 1), (2026, 12, 31)),
            (InNext(7, Days), (2026, 12, 31), (2027, 1, 6)),
            (InNext(1, Weeks), (2026, 12, 31), (2027, 1, 6)),
            (InNext(2, Months), (2026, 12, 31), (2027, 2, 27)),
            (InLast(7, Days), (2026, 12, 25), (2026, 12, 31)),
            (InLast(1, Years), (2026, 1, 1), (2026, 12, 31)),
            (OnDay(away(1, Months, true)), (2026, 11, 30), (2026, 11, 30)),
            (OnDay(away(3, Days, false)), (2027, 1, 3), (2027, 1, 3)),
            (
                BetweenDays(away(1, Weeks, false), away(1, Days, true)),
                (2026, 12, 30),
                (2027, 1, 7),
            ),
        ] {
            let on = |days: f64| {
                let of_date = |kind| holds(kind, condition.clone(), Value::Date(days), now);
                assert_eq!(of_date(RuleKind::Date), of_date(RuleKind::Any));
                of_date(RuleKind::Date)
            };
            let (first, last) = (day(first.0, first.1, first.2), day(last.0, last.1, last.2));
            let found = [first - 1.0, first, last + 0.9, last + 1.0].map(on);
            assert_eq!(found, [false, true, true, false], "{condition:?}");
        }
        let far = away(u32::MAX, Years, false);
        assert!(holds(RuleKind::Date, BeforeDay(far), Value::Date(now), now));
        let today = away(0, Days, true);
        assert!(!holds(
            RuleKind::Date,
            AfterDay(today),
            Value::Date(now + 0.4),
            now
        ));
        // The date is its day, whatever its time.
        let typed = |days: f64| Operand::Number(Num(days));
        let date = |c: Condition| holds(RuleKind::Date, c, Value::Date(now), now);
        assert!(date(Equal(typed(now.floor()))));
        assert!(!date(Greater(typed(now.floor()))));
        assert!(date(Between(typed(now.floor()), typed(now.floor() - 3.0))));
    }

    /// The rules of the files that Desk saved before keep their dates.
    #[test]
    fn t090_the_rules_of_older_files_open() {
        let today = FromToday {
            count: 0,
            unit: DateUnit::Days,
            ago: true,
        };
        for (was, now) in [
            ("\"BeforeToday\"", Condition::BeforeDay(today)),
            ("\"AfterToday\"", Condition::AfterDay(today)),
            ("\"LastSevenDays\"", Condition::InLast(7, DateUnit::Days)),
            ("\"Today\"", Condition::Today),
            (
                "{\"TextIs\":\"a\"}",
                Condition::TextIs(Operand::Text("a".into())),
            ),
            (
                "{\"Greater\":{\"Cell\":[1,2,true,false]}}",
                Condition::Greater(Operand::Cell(CellRef::parse("$B3").unwrap())),
            ),
        ] {
            let json = format!("{{\"condition\":{was},\"style\":{{}}}}");
            let rule: Rule = serde_json::from_str(&json).unwrap();
            assert_eq!((rule.kind, &rule.condition), (RuleKind::Any, &now));
            let again = serde_json::to_string(&rule).unwrap();
            assert_eq!(serde_json::from_str::<Rule>(&again).unwrap(), rule);
        }
    }

    #[test]
    fn tab_21_first_rule_wins_for_each_attribute() {
        let red = Rgba::rgb(255, 0, 0);
        let blue = Rgba::rgb(0, 0, 255);
        let rules = [
            Rule {
                kind: RuleKind::Any,
                condition: Condition::Greater(Operand::Number(Num(10.0))),
                style: RuleStyle {
                    text_color: Some(red),
                    ..RuleStyle::default()
                },
            },
            Rule {
                kind: RuleKind::Any,
                condition: Condition::Between(
                    Operand::Number(Num(5.0)),
                    Operand::Cell(CellRef::new(0, 0)),
                ),
                style: RuleStyle {
                    text_color: Some(blue),
                    bold: Some(true),
                    ..RuleStyle::default()
                },
            },
        ];
        let cell = |_: &Operand| Value::Number(100.0);
        let s = apply(&rules, &tested(&Value::Number(20.0), 0.0), &cell);
        assert_eq!(s.text_color, Some(red));
        assert_eq!(s.bold, Some(true));
        let s = apply(&rules, &tested(&Value::Number(1.0), 0.0), &cell);
        assert_eq!(s, RuleStyle::default());
        let any = RuleKind::Any;
        let text = Condition::Contains(Operand::Text("ab".into()));
        assert!(holds(any, text, Value::Text("xABy".into()), 0.0));
        assert!(holds(
            any,
            Condition::Today,
            Value::Date(45_000.3),
            45_000.9
        ));
    }

    #[test]
    fn a_row_added_at_the_top_copies_the_rules_of_the_first_once() {
        // The rules of the row copied were moved down with it, then moved
        // again: the new first row compared with the cell below the one
        // it should (review of the pull request of RV batch 2).
        use crate::{Locale, Table};
        let mut t: Table<String> = Table::new(3, 1);
        t.set_header_rows(0).unwrap();
        t.type_text(1, 0, "5", &Locale::en_us());
        let rule = Rule {
            kind: RuleKind::Any,
            condition: Condition::Greater(Operand::Cell(CellRef::new(0, 1))),
            style: RuleStyle::default(),
        };
        t.cell_mut(0, 0).rules = std::sync::Arc::from([rule]);
        t.insert_rows(0, 2).unwrap();
        let operand = |r| match &t.cell(r, 0).rules[0].condition {
            Condition::Greater(o) => o.clone(),
            other => panic!("{other:?}"),
        };
        // The first row as it was compares with its old neighbour, now
        // row 4; the new rows each with the row below them.
        assert_eq!(operand(2), Operand::Cell(CellRef::new(0, 3)));
        assert_eq!(operand(0), Operand::Cell(CellRef::new(0, 1)));
        assert_eq!(operand(1), Operand::Cell(CellRef::new(0, 2)));
    }

    #[test]
    fn the_cell_a_rule_compares_with_follows_rows_added_and_deleted() {
        // A rule "greater than A1" still read row 1 once a row was added
        // above, so it compared with the new empty row (review RV,
        // batch 2).
        use crate::{Locale, Table};
        let en = Locale::en_us();
        let mut t: Table<String> = Table::new(5, 2);
        t.type_text(0, 0, "10", &en);
        t.type_text(4, 1, "20", &en);
        let rule = Rule {
            kind: RuleKind::Any,
            condition: Condition::Greater(Operand::Cell(CellRef::new(0, 0))),
            style: RuleStyle {
                bold: Some(true),
                ..RuleStyle::default()
            },
        };
        t.cell_mut(4, 1).rules = std::sync::Arc::from([rule]);
        t.insert_rows(0, 1).unwrap();
        let operand = |t: &Table<String>, r, c| match &t.cell(r, c).rules[0].condition {
            Condition::Greater(o) => o.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!(operand(&t, 5, 1), Operand::Cell(CellRef::new(0, 1)));
        let v = t.values(0.0, &crate::Locale::en_us());
        assert_eq!(t.rule_style(&v, 5, 1).bold, Some(true));
        // Copied down a row, a relative reference moves with it.
        t.fill(crate::Area::cell(5, 1), crate::FillDirection::Up, 1);
        assert_eq!(operand(&t, 4, 1), Operand::Cell(CellRef::new(0, 0)));
        // Deleted with its row, the rule no longer applies.
        t.delete_rows(1, 1).unwrap();
        assert_eq!(operand(&t, 4, 1), Operand::Deleted);
        let v = t.values(0.0, &crate::Locale::en_us());
        assert_eq!(t.rule_style(&v, 4, 1).bold, None);
        // Rows and columns added in the middle copy the rules relatively,
        // from where their references were (B-053).
        let mut t: Table<String> = Table::new(6, 3);
        t.set_header_rows(0).unwrap();
        t.set_header_cols(0).unwrap();
        let rule = |r: CellRef| Rule {
            kind: RuleKind::Any,
            condition: Condition::Greater(Operand::Cell(r)),
            style: RuleStyle::default(),
        };
        // Below its cell, and fixed at A1.
        t.cell_mut(1, 1).rules = std::sync::Arc::from([
            rule(CellRef::new(1, 3)),
            rule(CellRef::parse("$A$1").unwrap()),
        ]);
        t.insert_rows(2, 2).unwrap();
        let operands = |t: &Table<String>, r, c| -> Vec<Operand> {
            t.cell(r, c)
                .rules
                .iter()
                .map(|x| match &x.condition {
                    Condition::Greater(o) => o.clone(),
                    other => panic!("{other:?}"),
                })
                .collect()
        };
        // The original moves with the rows; each copy keeps the distance.
        assert_eq!(operands(&t, 1, 1)[0], Operand::Cell(CellRef::new(1, 5)));
        assert_eq!(operands(&t, 2, 1)[0], Operand::Cell(CellRef::new(1, 4)));
        assert_eq!(operands(&t, 3, 1)[0], Operand::Cell(CellRef::new(1, 5)));
        assert_eq!(
            operands(&t, 3, 1)[1],
            Operand::Cell(CellRef::parse("$A$1").unwrap())
        );
        // A column copies the rule of the one before it, to its left.
        let mut t: Table<String> = Table::new(1, 3);
        t.set_header_rows(0).unwrap();
        t.set_header_cols(0).unwrap();
        t.cell_mut(0, 1).rules = std::sync::Arc::from([rule(CellRef::new(0, 0))]);
        t.insert_cols(2, 1).unwrap();
        assert_eq!(operands(&t, 0, 2)[0], Operand::Cell(CellRef::new(1, 0)));
        // Nor does "not equal", which every value would meet.
        let deleted = Condition::NotEqual(Operand::Deleted);
        assert!(!holds(RuleKind::Any, deleted, Value::Number(1.0), 0.0));
        let between = Condition::Between(Operand::Number(Num(0.0)), Operand::Deleted);
        assert!(!holds(RuleKind::Any, between, Value::Number(1.0), 0.0));
    }

    /// T090 (B-122-look-of-tables AC-32, NS-0408): a rule that compares with a
    /// cell of another table is copied with it, as a formula is, and is saved.
    #[test]
    fn b348_t090_a_rule_names_a_cell_of_another_table() {
        use crate::{Area, FillDirection, Table};
        let read = |text: &str| Operand::of_reference(&Formula::parse(text).unwrap().expr);
        let of = |address: &str| {
            let operand = read(address);
            assert_eq!(operand.address().as_deref(), Some(address));
            operand
        };
        for none in ["12", "Table 2", "Table 2::B2:B3", "Table 2::B", "B2+1"] {
            assert_eq!(read(none), Operand::Deleted, "{none}");
        }
        assert_eq!(of("$B$2"), Operand::Cell(CellRef::parse("$B$2").unwrap()));
        assert_eq!(Operand::Number(Num(1.0)).address(), None);
        let rule = |address| Rule {
            kind: RuleKind::Number,
            condition: Condition::Greater(of(address)),
            style: RuleStyle::default(),
        };
        let mut t: Table<String> = Table::new(4, 4);
        t.set_header_rows(0).unwrap();
        t.set_header_cols(0).unwrap();
        t.cell_mut(1, 1).rules = Arc::from([rule("My Sheet::'A::B'::B$2"), rule("Table 2::B2")]);
        let named = |t: &Table<String>, r, c| -> Vec<String> {
            let rules = t.cell(r, c).rules.iter();
            let operands = rules.flat_map(|rule| rule.condition.operands());
            operands.filter_map(Operand::address).collect()
        };
        t.fill(Area::cell(1, 1), FillDirection::Down, 1);
        assert_eq!(named(&t, 2, 1), ["My Sheet::'A::B'::B$2", "Table 2::B3"]);
        // A row and a column added take the rules of those beside them, and the
        // cells of the other table stay for those that were there.
        t.insert_rows(3, 1).unwrap();
        assert_eq!(named(&t, 3, 1), ["My Sheet::'A::B'::B$2", "Table 2::B4"]);
        t.insert_cols(2, 1).unwrap();
        assert_eq!(named(&t, 1, 2), ["My Sheet::'A::B'::C$2", "Table 2::C2"]);
        t.insert_rows(0, 1).unwrap();
        assert_eq!(named(&t, 2, 1), ["My Sheet::'A::B'::B$2", "Table 2::B2"]);
        let gone = moved_rules(&t.cell(2, 1).rules, -2, 0);
        assert!(
            gone.iter()
                .all(|r| r.condition == Condition::Greater(Operand::Deleted))
        );
        let json = serde_json::to_string(&t.cell(2, 1).rules).unwrap();
        let read: Arc<[Rule]> = serde_json::from_str(&json).unwrap();
        assert_eq!(read, t.cell(2, 1).rules);
    }
}
