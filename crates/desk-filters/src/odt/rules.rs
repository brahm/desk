// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The rules of Conditional Highlighting (T090) as the `style:map`s of the
//! styles of cells, for the other programs: Desk keeps its own in the JSON of
//! the table (odf-extensions.md). A rule whose test ODF has no words for is a
//! formula, and the same formula is that rule again when it comes back.

use std::collections::HashMap;
use std::sync::LazyLock;

use desk_formula::{CellRef, Formula};
use desk_model::Table;
use desk_odf as odf;
use desk_table::{
    Condition, DateUnit, Format, FromToday, MOST_UNITS, Num, Operand, Rule, RuleKind, RuleStyle,
    moved_rules,
};

use super::formats::{odf_color, rgba};
use super::objects::Exporter;

/// The most rules read of a cell.
const MOST_RULES: usize = 100;

/// The most rules that name cells in the cells of a document: each cell has
/// its own, and a short file can give the same ones to a million cells.
pub(super) const MOST_OWN_RULES: usize = 1 << 20;

/// The places of a formula that a rule fills: the cell itself, its two
/// values, the counts of its two times from today, and the day that starts a
/// week, from 1 for Sunday.
const OWN: char = '\u{1}';
const VALUES: [char; 2] = ['\u{2}', '\u{3}'];
const COUNTS: [char; 2] = ['\u{4}', '\u{5}'];
const WEEK: char = '\u{6}';

const UNITS: [DateUnit; 4] = [
    DateUnit::Days,
    DateUnit::Weeks,
    DateUnit::Months,
    DateUnit::Years,
];

/// The day so many units from today, whose count stands at `count`.
fn day(unit: DateUnit, ago: bool, count: char) -> String {
    let sign = if ago { '-' } else { '+' };
    let minus = if ago { "-" } else { "" };
    match unit {
        DateUnit::Days => format!("TODAY(){sign}{count}"),
        DateUnit::Weeks => format!("TODAY(){sign}7*{count}"),
        DateUnit::Months => format!("EDATE(TODAY();{minus}{count})"),
        DateUnit::Years => format!("EDATE(TODAY();{minus}12*{count})"),
    }
}

/// The formula of a rule, with the places that it fills; none for a test
/// that its kind has not.
fn formula(kind: RuleKind, condition: &Condition) -> Option<String> {
    let [a, b] = VALUES;
    let (first, second) = (COUNTS[0], COUNTS[1]);
    let o = OWN;
    let text = |test: String| Some(format!("AND(ISTEXT({o});{test})"));
    let date = |test: String| Some(format!("AND(ISNUMBER({o});{test})"));
    let today = format!("INT({o})=TODAY()");
    let away = |from: &FromToday, count| day(from.unit, from.ago, count);
    match condition {
        Condition::TextIs(_) => text(format!("LOWER({o})=LOWER({a})")),
        Condition::TextIsNot(_) => text(format!("LOWER({o})<>LOWER({a})")),
        Condition::StartsWith(_) => text(format!("LEFT(LOWER({o});LEN({a}))=LOWER({a})")),
        Condition::DoesNotStartWith(_) => text(format!("LEFT(LOWER({o});LEN({a}))<>LOWER({a})")),
        Condition::EndsWith(_) => text(format!("RIGHT(LOWER({o});LEN({a}))=LOWER({a})")),
        Condition::DoesNotEndWith(_) => text(format!("RIGHT(LOWER({o});LEN({a}))<>LOWER({a})")),
        Condition::Contains(_) => text(format!("ISNUMBER(FIND(LOWER({a});LOWER({o})))")),
        Condition::DoesNotContain(_) => text(format!("ISERROR(FIND(LOWER({a});LOWER({o})))")),
        Condition::Positive => date(format!("{o}>0")),
        Condition::Negative => date(format!("{o}<0")),
        Condition::Yesterday => date(format!("{today}-1")),
        Condition::Today | Condition::InThis(DateUnit::Days) => date(today),
        Condition::Tomorrow => date(format!("{today}+1")),
        Condition::InThis(DateUnit::Weeks) => date(format!(
            "INT({o})-MOD(INT({o})-{WEEK};7)=TODAY()-MOD(TODAY()-{WEEK};7)"
        )),
        Condition::InThis(DateUnit::Months) => {
            date(format!("YEAR({o})=YEAR(TODAY());MONTH({o})=MONTH(TODAY())"))
        }
        Condition::InThis(DateUnit::Years) => date(format!("YEAR({o})=YEAR(TODAY())")),
        Condition::InNext(_, unit) => date(format!(
            "INT({o})>=TODAY();INT({o})<{}",
            day(*unit, false, first)
        )),
        Condition::InLast(_, unit) => date(format!(
            "INT({o})>{};INT({o})<=TODAY()",
            day(*unit, true, first)
        )),
        Condition::OnDay(on) => date(format!("INT({o})={}", away(on, first))),
        Condition::BeforeDay(on) => date(format!("INT({o})<{}", away(on, first))),
        Condition::AfterDay(on) => date(format!("INT({o})>{}", away(on, first))),
        Condition::BetweenDays(from, to) => {
            let (from, to) = (away(from, first), away(to, second));
            date(format!(
                "INT({o})>=MIN({from};{to});INT({o})<=MAX({from};{to})"
            ))
        }
        Condition::Empty => Some(format!("ISBLANK({o})")),
        Condition::NotEmpty => Some(format!("NOT(ISBLANK({o}))")),
        Condition::True => Some(format!("AND(ISLOGICAL({o});{o})")),
        Condition::False => Some(format!("AND(ISLOGICAL({o});NOT({o}))")),
        // The same tests in another order, which tell a checkbox apart.
        Condition::Checked => Some(format!("AND({o};ISLOGICAL({o}))")),
        Condition::NotChecked => Some(format!("AND(NOT({o});ISLOGICAL({o}))")),
        _ => {
            let (own, a, b) = match kind {
                RuleKind::Date => (
                    format!("INT({o})"),
                    format!("INT({a})"),
                    format!("INT({b})"),
                ),
                _ => (o.to_string(), a.to_string(), b.to_string()),
            };
            let test = match condition {
                Condition::Equal(_) => format!("{own}={a}"),
                Condition::NotEqual(_) => format!("{own}<>{a}"),
                Condition::Greater(_) => format!("{own}>{a}"),
                Condition::GreaterOrEqual(_) => format!("{own}>={a}"),
                Condition::Less(_) => format!("{own}<{a}"),
                Condition::LessOrEqual(_) => format!("{own}<={a}"),
                Condition::Between(..) => {
                    format!("{own}>=MIN({a};{b});{own}<=MAX({a};{b})")
                }
                Condition::NotBetween(..) => {
                    format!("OR({own}<MIN({a};{b});{own}>MAX({a};{b}))")
                }
                _ => return None,
            };
            Some(match kind {
                // The same tests in another order, which tell a length of time
                // from a number.
                RuleKind::Duration => format!("AND({test};ISNUMBER({o}))"),
                _ => format!("AND(ISNUMBER({o});{test})"),
            })
        }
    }
}

/// A value in a formula.
fn value(operand: &Operand) -> Option<String> {
    Some(match operand {
        Operand::Number(n) => n.0.to_string(),
        Operand::Text(text) if text.is_empty() => return None,
        Operand::Text(text) => format!("\"{}\"", text.replace('"', "\"\"")),
        Operand::Cell(cell) => format!("[.{cell}]"),
        Operand::Of(..) => {
            let expr = operand.reference()?;
            let formula = Formula { expr }.to_odf();
            formula.trim_start_matches("of:=").to_owned()
        }
        Operand::Deleted => return None,
    })
}

/// The condition of a number in the words of ODF, which LibreOffice shows as
/// a rule of its own. An empty cell is 0 for it, so a test that 0 passes has
/// a formula.
fn in_words(rule: &Rule) -> Option<String> {
    if rule.of_kind() != RuleKind::Number {
        return None;
    }
    let of = |operand: &Operand| match operand {
        Operand::Number(n) => Some(n.0),
        _ => None,
    };
    let (sign, n, zero): (_, _, fn(f64) -> bool) = match &rule.condition {
        Condition::Equal(o) => ("=", of(o)?, |n| 0.0 == n),
        Condition::Greater(o) => (">", of(o)?, |n| 0.0 > n),
        Condition::GreaterOrEqual(o) => (">=", of(o)?, |n| 0.0 >= n),
        Condition::Less(o) => ("<", of(o)?, |n| 0.0 < n),
        Condition::LessOrEqual(o) => ("<=", of(o)?, |n| 0.0 <= n),
        Condition::Between(a, b) => {
            let (a, b) = (of(a)?, of(b)?);
            let (a, b) = (a.min(b), a.max(b));
            return (!(a..=b).contains(&0.0)).then(|| format!("cell-content-is-between({a},{b})"));
        }
        _ => return None,
    };
    (!zero(n)).then(|| format!("cell-content(){sign}{n}"))
}

/// The two counts of a condition of dates.
fn counts(condition: &Condition) -> [u32; 2] {
    match condition {
        Condition::InNext(n, _) | Condition::InLast(n, _) => [*n, 0],
        Condition::OnDay(day) | Condition::BeforeDay(day) | Condition::AfterDay(day) => {
            [day.count, 0]
        }
        Condition::BetweenDays(from, to) => [from.count, to.count],
        _ => [0, 0],
    }
}

/// The `style:condition` of a rule for the cell at `own`; none for a rule
/// that never holds, or that ODF has no words for.
fn written(rule: &Rule, own: CellRef, week_starts: u8) -> Option<String> {
    if let Some(words) = in_words(rule) {
        return Some(words);
    }
    let kind = match (rule.kind, &rule.condition) {
        // One of an older file, or of iWork '09, that is of texts.
        (RuleKind::Any, Condition::Equal(text @ Operand::Text(_))) => {
            let condition = Condition::TextIs(text.clone());
            let kind = RuleKind::Text;
            let rule = Rule {
                kind,
                condition,
                style: rule.style.clone(),
            };
            return written(&rule, own, week_starts);
        }
        _ => rule.of_kind(),
    };
    let places = formula(kind, &rule.condition)?;
    let values = rule.condition.operands();
    let counts = counts(&rule.condition);
    let mut text = String::from("is-true-formula(");
    for c in places.chars() {
        if c == OWN {
            text.push_str(&format!("[.{own}]"));
        } else if let Some(at) = VALUES.iter().position(|place| *place == c) {
            text.push_str(&value(values.get(at)?)?);
        } else if let Some(at) = COUNTS.iter().position(|place| *place == c) {
            text.push_str(&counts[at].min(MOST_UNITS).to_string());
        } else if c == WEEK {
            text.push_str(&(week_starts + 1).to_string());
        } else {
            text.push(c);
        }
    }
    text.push(')');
    Some(text)
}

/// Takes a value of a formula from the front of a text.
fn take_value(text: &mut &str) -> Option<Operand> {
    if let Some(rest) = text.strip_prefix("[.") {
        let (cell, rest) = rest.split_once(']')?;
        let cell = CellRef::parse(cell)?;
        *text = rest;
        return Some(Operand::Cell(cell));
    }
    if text.starts_with('[') {
        // A quoted name of a sheet can have any character.
        let mut quoted = false;
        let end = text.find(|c| {
            quoted ^= c == '\'';
            c == ']' && !quoted
        })?;
        let (cell, rest) = text.split_at_checked(end + 1)?;
        let formula = Formula::parse_odf(&format!("={cell}")).ok()?;
        *text = rest;
        return match Operand::of_reference(&formula.expr) {
            Operand::Deleted => None,
            cell => Some(cell),
        };
    }
    if let Some(mut rest) = text.strip_prefix('"') {
        let mut value = String::new();
        loop {
            let (part, after) = rest.split_once('"')?;
            value.push_str(part);
            match after.strip_prefix('"') {
                Some(after) => rest = after,
                None => {
                    *text = after;
                    return Some(Operand::Text(value));
                }
            }
            value.push('"');
        }
    }
    let is_of_number = |(i, c): (usize, char)| match c {
        '0'..='9' | '.' | 'E' | 'e' => true,
        // The sign of the number, and that of its exponent.
        '-' | '+' => i == 0 || text[..i].ends_with(['E', 'e']),
        _ => false,
    };
    let end = text.char_indices().find(|at| !is_of_number(*at));
    let (number, rest) = text.split_at(end.map_or(text.len(), |(i, _)| i));
    let number = number.parse::<f64>().ok().filter(|n| n.is_finite())?;
    *text = rest;
    Some(Operand::Number(Num(number)))
}

/// What fills the places of a formula: the values and the counts.
type Filled = ([Option<Operand>; 2], [u32; 2]);

/// What fills the places of a formula, when a text is that formula for the
/// cell at `own`.
fn filled(places: &str, mut text: &str, own: CellRef) -> Option<Filled> {
    let mut values = [None, None];
    let mut counts = [None, None];
    for c in places.chars() {
        if c == OWN {
            let cell = take_value(&mut text)?;
            (cell == Operand::Cell(own)).then_some(())?;
        } else if let Some(at) = VALUES.iter().position(|place| *place == c) {
            let value = take_value(&mut text)?;
            // The same in each of its places.
            if values[at].get_or_insert_with(|| value.clone()) != &value {
                return None;
            }
        } else if c == WEEK || COUNTS.contains(&c) {
            let end = text.find(|c: char| !c.is_ascii_digit());
            let (count, rest) = text.split_at(end.unwrap_or(text.len()));
            let count = count.parse::<u32>().ok()?;
            text = rest;
            if let Some(at) = COUNTS.iter().position(|place| *place == c)
                && *counts[at].get_or_insert(count) != count
            {
                return None;
            }
        } else {
            text = text.strip_prefix(c)?;
        }
    }
    let counts = counts.map(|count| count.unwrap_or(0).min(MOST_UNITS));
    text.is_empty().then_some((values, counts))
}

/// Each rule that has a formula, with empty values, and that formula.
static EVERY_RULE: LazyLock<Vec<(RuleKind, Condition, String)>> = LazyLock::new(|| {
    let with_formula = |(kind, condition): (RuleKind, Condition)| {
        let places = formula(kind, &condition)?;
        Some((kind, condition, places))
    };
    every_rule().into_iter().filter_map(with_formula).collect()
});

fn every_rule() -> Vec<(RuleKind, Condition)> {
    let none = || Operand::Text(String::new());
    let compared = || {
        [
            Condition::Equal(none()),
            Condition::NotEqual(none()),
            Condition::Greater(none()),
            Condition::GreaterOrEqual(none()),
            Condition::Less(none()),
            Condition::LessOrEqual(none()),
            Condition::Between(none(), none()),
            Condition::NotBetween(none(), none()),
        ]
    };
    let mut all = Vec::new();
    for kind in [RuleKind::Number, RuleKind::Date, RuleKind::Duration] {
        all.extend(compared().map(|condition| (kind, condition)));
    }
    let texts = [
        Condition::TextIs(none()),
        Condition::TextIsNot(none()),
        Condition::StartsWith(none()),
        Condition::DoesNotStartWith(none()),
        Condition::EndsWith(none()),
        Condition::DoesNotEndWith(none()),
        Condition::Contains(none()),
        Condition::DoesNotContain(none()),
    ];
    all.extend(texts.map(|condition| (RuleKind::Text, condition)));
    let cells = [
        Condition::Empty,
        Condition::NotEmpty,
        Condition::Checked,
        Condition::NotChecked,
        Condition::True,
        Condition::False,
    ];
    all.extend(cells.map(|condition| (RuleKind::Cell, condition)));
    let mut dates = vec![
        Condition::Yesterday,
        Condition::Today,
        Condition::Tomorrow,
        Condition::InThis(DateUnit::Weeks),
        Condition::InThis(DateUnit::Months),
        Condition::InThis(DateUnit::Years),
    ];
    let mut days = Vec::new();
    for unit in UNITS {
        dates.push(Condition::InNext(0, unit));
        dates.push(Condition::InLast(0, unit));
        for ago in [true, false] {
            let count = 0;
            days.push(FromToday { count, unit, ago });
        }
    }
    for day in &days {
        dates.push(Condition::OnDay(*day));
        dates.push(Condition::BeforeDay(*day));
        dates.push(Condition::AfterDay(*day));
        let between = |to: &FromToday| Condition::BetweenDays(*day, *to);
        dates.extend(days.iter().map(between));
    }
    all.extend(dates.into_iter().map(|date| (RuleKind::Date, date)));
    all
}

/// The rule of a `style:condition` for the cell at `own`, without its look;
/// none for one that Desk has no rule for.
fn read(condition: &str, own: CellRef) -> Option<(RuleKind, Condition)> {
    let condition = condition.trim();
    let condition = condition.strip_prefix("of:").unwrap_or(condition);
    if let Some(formula_text) = condition
        .strip_prefix("is-true-formula(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return EVERY_RULE.iter().find_map(|(kind, condition, places)| {
            let (values, counts) = filled(places, formula_text, own)?;
            let mut condition = condition.clone();
            for (operand, value) in condition.operands_mut().into_iter().zip(values) {
                *operand = value?;
            }
            match &mut condition {
                Condition::InNext(n, _) | Condition::InLast(n, _) => *n = counts[0],
                Condition::OnDay(day) | Condition::BeforeDay(day) | Condition::AfterDay(day) => {
                    day.count = counts[0];
                }
                Condition::BetweenDays(from, to) => {
                    from.count = counts[0];
                    to.count = counts[1];
                }
                _ => {}
            }
            Some((*kind, condition))
        });
    }
    // Of any value: the cells of a rule of numbers can hold dates.
    let any = |condition| Some((RuleKind::Any, condition));
    for (name, inside) in [
        ("cell-content-is-between(", true),
        ("cell-content-is-not-between(", false),
    ] {
        if let Some(mut rest) = condition.strip_prefix(name) {
            let a = take_value(&mut rest)?;
            rest = rest.trim_start().strip_prefix([',', ';'])?.trim_start();
            let b = take_value(&mut rest)?;
            (rest.trim() == ")").then_some(())?;
            return any(match inside {
                true => Condition::Between(a, b),
                false => Condition::NotBetween(a, b),
            });
        }
    }
    let rest = condition.strip_prefix("cell-content()")?.trim_start();
    let (make, rest): (fn(Operand) -> Condition, _) = [
        ("<=", Condition::LessOrEqual as fn(Operand) -> Condition),
        (">=", Condition::GreaterOrEqual),
        ("!=", Condition::NotEqual),
        ("<", Condition::Less),
        (">", Condition::Greater),
        ("=", Condition::Equal),
    ]
    .into_iter()
    .find_map(|(sign, make)| Some((make, rest.strip_prefix(sign)?)))?;
    let mut rest = rest.trim();
    let operand = take_value(&mut rest).filter(|_| rest.is_empty())?;
    match (make(operand.clone()), &operand) {
        (Condition::Equal(text), Operand::Text(_)) => {
            Some((RuleKind::Text, Condition::TextIs(text)))
        }
        (Condition::NotEqual(text), Operand::Text(_)) => {
            Some((RuleKind::Text, Condition::TextIsNot(text)))
        }
        (condition, _) => any(condition),
    }
}

/// The rules of a cell with the cells that they name told from it, the same
/// for the cells that one style of ODF serves.
fn told_from(rules: &[Rule], at: CellRef) -> Vec<Rule> {
    let mut rules = rules.to_vec();
    for rule in &mut rules {
        for operand in rule.condition.operands_mut() {
            let (table, cell) = match operand {
                Operand::Cell(cell) => (None, *cell),
                Operand::Of(table, cell) => (Some(&*table), *cell),
                _ => continue,
            };
            let from = |own: u32, at: u32, stays: bool| match stays {
                true => format!("${own}"),
                false => (i64::from(own) - i64::from(at)).to_string(),
            };
            *operand = Operand::Text(format!(
                "\u{0}{},{},{table:?}",
                from(cell.col, at.col, cell.col_abs),
                from(cell.row, at.row, cell.row_abs)
            ));
        }
    }
    rules
}

/// Gives the cells of a table of a sheet, already written, styles with its
/// rules. The table starts at the row `top` of the grid of the sheet.
pub(super) fn export(
    exporter: &mut Exporter<'_>,
    out: &mut Vec<odf::Style>,
    table: &Table,
    rows: &mut [odf::TableRow],
    sheet: &str,
    top: u32,
) {
    let document = exporter.stories.document;
    let week_starts = document.locale().week.0;
    // The cells of the other tables, in their sheets.
    let mut others = table.has_links().then(|| {
        (
            document.formula_cells(table),
            super::sheets::places(document),
        )
    });
    let mut styles: HashMap<(String, Vec<Rule>), String> = HashMap::new();
    for (r, row) in (0u32..).zip(rows) {
        for (c, cell) in (0u32..).zip(&mut row.cells) {
            let own = table.cell(r, c);
            let (false, Some(style)) = (own.rules.is_empty(), cell.style.as_mut()) else {
                continue;
            };
            let checkbox = own.format == Format::Checkbox;
            let at = CellRef::new(c, r);
            let mut rules = told_from(&own.rules, at);
            // A cell that shows no checkbox is never checked.
            let of_checkbox =
                |rule: &Rule| matches!(rule.condition, Condition::Checked | Condition::NotChecked);
            rules.retain(|rule| checkbox || !of_checkbox(rule));
            let key = (style.clone(), rules);
            if let Some(made) = styles.get(&key) {
                style.clone_from(made);
                continue;
            }
            // The addresses of the grid of the sheet.
            let placed = CellRef::new(c, r + top);
            let maps: Vec<odf::CellMap> = own
                .rules
                .iter()
                .filter(|rule| checkbox || !of_checkbox(rule))
                .filter_map(|rule| {
                    let mut rule = rule.clone();
                    for operand in rule.condition.operands_mut() {
                        match operand {
                            Operand::Cell(cell) => cell.row = cell.row.checked_add(top)?,
                            Operand::Of(..) => {
                                let (cells, places) = others.as_mut()?;
                                let expr = operand.reference()?;
                                let named = cells.of(&Formula { expr });
                                let placed = super::sheets::in_sheets(&named, places);
                                *operand = Operand::of_reference(&placed.expr);
                            }
                            _ => {}
                        }
                    }
                    Some(odf::CellMap {
                        condition: written(&rule, placed, week_starts)?,
                        style: look(&mut exporter.rule_looks, out, &rule.style),
                        base: Some((sheet.to_owned(), placed.row, placed.col)),
                    })
                })
                .collect();
            let made = match maps.is_empty() {
                true => style.clone(),
                false => exporter.cell_style_with(style, maps),
            };
            styles.insert(key, made.clone());
            *style = made;
        }
    }
}

/// The name of the common style with the look of a rule, made when no rule
/// before has it.
fn look(
    made: &mut HashMap<RuleStyle, String>,
    out: &mut Vec<odf::Style>,
    look: &RuleStyle,
) -> String {
    if let Some(name) = made.get(look) {
        return name.clone();
    }
    let line = |on: Option<bool>| {
        on.map(|on| {
            if on {
                odf::Line::Single
            } else {
                odf::Line::None
            }
        })
    };
    let properties = odf::Properties {
        table: odf::TableProperties {
            background: look.fill.map(odf_color),
            ..odf::TableProperties::default()
        },
        text: odf::TextProperties {
            color: look.text_color.map(odf_color),
            font_weight: look.bold.map(|bold| if bold { 700 } else { 400 }),
            italic: look.italic,
            underline: line(look.underline),
            line_through: line(look.strike),
            ..odf::TextProperties::default()
        },
        ..odf::Properties::default()
    };
    let count = made.len() + 1;
    let name = format!("Highlight_20_{count}");
    made.insert(look.clone(), name.clone());
    out.push(odf::Style {
        name: name.clone(),
        display_name: Some(format!("Highlight {count}")),
        family: odf::Family::TableCell,
        properties,
        ..odf::Style::default()
    });
    name
}

/// The rules of the cell in the first column and row that the `style:map`s
/// of its style tell, and the cell that they are for.
type Read = (CellRef, std::sync::Arc<[Rule]>);

/// The rules of the styles of cells read so far.
#[derive(Default)]
pub(super) struct ReadRules<'a>(HashMap<&'a str, Option<Read>>);

impl<'a> ReadRules<'a> {
    /// The rules of a style, for the cell at a row and a column.
    pub(super) fn of(
        &mut self,
        source: &super::source::Source<'a>,
        style: &'a odf::Style,
        (row, col): (u32, u32),
    ) -> Option<std::sync::Arc<[Rule]>> {
        let maps = &style.properties.table.maps;
        if maps.is_empty() {
            return None;
        }
        let (base, rules) = self
            .0
            .entry(&style.name)
            .or_insert_with(|| {
                let base = maps.iter().find_map(|map| map.base.as_ref());
                let (sheet, base) = match base {
                    Some((sheet, row, col)) => (sheet.as_str(), CellRef::new(*col, *row)),
                    None => ("", CellRef::new(col, row)),
                };
                let rules = maps.iter().take(MOST_RULES).filter_map(|map| {
                    let (kind, mut condition) = read(&map.condition, base)?;
                    for operand in condition.operands_mut() {
                        if let Operand::Of(on, cell) = operand {
                            *operand = source.charts.operand(sheet, &on.table, *cell)?;
                        }
                    }
                    let style = look_of(source, &map.style);
                    (style != RuleStyle::default()).then_some(Rule {
                        kind,
                        condition,
                        style,
                    })
                });
                Some((base, rules.collect()))
            })
            .as_ref()?;
        let away = |to: u32, from: u32| i64::from(to) - i64::from(from);
        let own = moved_rules(rules, away(col, base.col), away(row, base.row));
        if !std::sync::Arc::ptr_eq(&own, rules) {
            let left = source.rules_left.get().checked_sub(weight(&own))?;
            source.rules_left.set(left);
        }
        Some(own)
    }
}

/// How many rules some rules count as, each as one and as what its texts take.
fn weight(rules: &[Rule]) -> usize {
    let text = |operand: &Operand| match operand {
        Operand::Text(text) => text.len(),
        Operand::Of(name, _) => name.table.len() + name.sheet.as_ref().map_or(0, String::len),
        _ => 0,
    };
    let of = |rule: &Rule| {
        let texts: usize = rule.condition.operands().into_iter().map(text).sum();
        1 + texts / size_of::<Rule>()
    };
    rules.iter().map(of).sum()
}

/// What a style of cells changes, itself or by its parents, as a rule does.
fn look_of(source: &super::source::Source<'_>, name: &str) -> RuleStyle {
    let mut look = RuleStyle::default();
    let mut name = Some(name);
    // A damaged file can have a style that is its own parent.
    for _ in 0..16 {
        let Some(style) = name.and_then(|name| source.style(odf::Family::TableCell, name)) else {
            break;
        };
        let text = &style.properties.text;
        let line = |line: Option<odf::Line>| line.map(|line| line != odf::Line::None);
        RuleStyle {
            text_color: text.color.map(rgba),
            bold: text.font_weight.map(|weight| weight >= 600),
            italic: text.italic,
            underline: line(text.underline),
            strike: line(text.line_through),
            fill: style.properties.table.background.map(rgba),
        }
        .fill_in(&mut look);
        name = style.parent.as_deref();
    }
    look
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T090: a document gives its cells so many rules of their own, so that a
    /// short file does not fill the memory.
    #[test]
    fn b122_t090_the_rules_of_a_document_have_a_limit() {
        let map = |condition: &str| odf::CellMap {
            condition: condition.to_owned(),
            style: "Red".to_owned(),
            base: Some((String::new(), 0, 0)),
        };
        let style = |name: &str, maps, background| {
            let mut style = odf::Style {
                name: name.to_owned(),
                family: odf::Family::TableCell,
                ..odf::Style::default()
            };
            style.properties.table.maps = maps;
            style.properties.table.background = background;
            style
        };
        let named = vec![map("cell-content()>[.B1]"), map("cell-content()<[.C1]")];
        let document = odf::TextDocument {
            automatic_styles: vec![
                style("Red", Vec::new(), Some(odf_color(desk_table::Rgba::BLACK))),
                style("Own", named, None),
                style("Same", vec![map("cell-content()>5")], None),
                style(
                    "Long",
                    vec![
                        map("cell-content()>[.B1]"),
                        map(&format!("cell-content()=\"{}\"", "a".repeat(10_000))),
                    ],
                    None,
                ),
            ],
            ..odf::TextDocument::default()
        };
        let source = crate::odt::source::Source::new(&document);
        let [_, own, same, long] = &document.automatic_styles[..] else {
            panic!("four styles");
        };
        source.rules_left.set(5);
        let mut read = ReadRules::default();
        let mut count = |style, row| read.of(&source, style, (row, 0)).map(|rules| rules.len());
        let counts: Vec<_> = (0..5).map(|row| count(own, row)).collect();
        assert_eq!(counts, [Some(2), Some(2), None, None, None]);
        assert_eq!(count(same, 9), Some(1));
        // S-050: a long text counts as what it takes.
        source.rules_left.set(10 + 10_000 / size_of::<Rule>());
        let mut read = ReadRules::default();
        let mut count = |row| read.of(&source, long, (row, 0)).map(|rules| rules.len());
        assert_eq!((count(0), count(1)), (Some(2), None));
    }
}
