// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The arguments still to fill of a formula that is being typed (T104).
//!
//! The text of the formula has the name of each one between two characters
//! that show nothing, so that it goes wherever the text goes. None is left in
//! the formula of a cell: see [`filled`].

use std::ops::Range;

use crate::functions::{FunctionInfo, function};
use crate::pieces::PieceKind;
use crate::writing::Writing;

/// Before the name of an argument that the function needs.
pub(crate) const NEEDED: char = '\u{2061}';
/// Before the name of one that may be left out.
pub(crate) const OPTIONAL: char = '\u{2062}';
/// After the name.
pub(crate) const END: char = '\u{2063}';

/// An argument that is still to fill.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blank {
    /// Where it is in the text, in bytes.
    pub range: Range<usize>,
    /// The name of the argument.
    pub name: String,
    /// Whether it may be left out.
    pub optional: bool,
}

impl Blank {
    /// Where its name is in the text, in bytes.
    pub fn inside(&self) -> Range<usize> {
        self.range.start + NEEDED.len_utf8()..self.range.end - END.len_utf8()
    }
}

/// The arguments still to fill of a formula, in the order of the text.
pub fn blanks(text: &str) -> Vec<Blank> {
    let mut found = Vec::new();
    let mut open: Option<(usize, char)> = None;
    for (at, c) in text.char_indices() {
        match (c, open) {
            (NEEDED | OPTIONAL, _) => open = Some((at, c)),
            (END, Some((start, mark))) => {
                open = None;
                found.push(Blank {
                    range: start..at + END.len_utf8(),
                    name: text
                        .get(start + mark.len_utf8()..at)
                        .unwrap_or_default()
                        .to_owned(),
                    optional: mark == OPTIONAL,
                });
            }
            _ => {}
        }
    }
    found
}

/// The formula with a number in the place of each argument still to fill, as
/// long as its name, so that [`pieces`](crate::pieces) reads the rest at the
/// same places.
pub fn masked(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    let marks = [NEEDED, OPTIONAL, END];
    // A mark with nothing at its other end shows nothing too.
    let plain = |out: &mut String, part: &str| {
        for c in part.chars() {
            match marks.contains(&c) {
                true => out.extend(std::iter::repeat_n(' ', c.len_utf8())),
                false => out.push(c),
            }
        }
    };
    for blank in blanks(text) {
        plain(
            &mut out,
            text.get(at..blank.range.start).unwrap_or_default(),
        );
        let edge = " ".repeat(END.len_utf8());
        out.push_str(&edge);
        out.extend(std::iter::repeat_n('0', blank.name.len()));
        out.push_str(&edge);
        at = blank.range.end;
    }
    plain(&mut out, text.get(at..).unwrap_or_default());
    out
}

/// The formula without the arguments still to fill, as a cell has it: one that
/// may be left out goes with the comma before it when nothing follows it.
pub fn filled(text: &str) -> String {
    let mut out = text.to_owned();
    for blank in blanks(text).into_iter().rev() {
        let last = out
            .get(blank.range.end..)
            .is_none_or(|rest| matches!(rest.trim_start().chars().next(), None | Some(')')));
        let from = match last && blank.optional {
            true => after_the_one_before(&out, blank.range.start),
            false => blank.range.start,
        };
        out.replace_range(from..blank.range.end, "");
    }
    out.retain(|c| ![NEEDED, OPTIONAL, END].contains(&c));
    out
}

/// Where the argument before a place ends: before the comma.
fn after_the_one_before(text: &str, at: usize) -> usize {
    let before = text.get(..at).unwrap_or_default().trim_end();
    before.strip_suffix([',', ';']).map_or(at, str::len)
}

/// A function as it goes in a formula, with all its arguments to fill.
pub fn call(info: &FunctionInfo) -> String {
    let inside = info.syntax.get(info.name.len()..).unwrap_or_default();
    let mut out = info.name.to_owned();
    for (place, group) in inside.split('(').enumerate() {
        if place > 1 {
            // The `LAMBDA` of the group before.
            out.push('(');
        } else if place == 1 {
            out.push('(');
        }
        let mut first = true;
        for part in group.split_inclusive([',', ')']) {
            let closes = part.matches(')').count();
            let part = part.trim_matches([' ', ',', ')']);
            if !part.is_empty() && part != "..." {
                if !first || (place > 1 && out.ends_with(END)) {
                    out.push(',');
                }
                first = false;
                let name = part.trim_matches(['[', ']']);
                if name.starts_with(|c: char| c.is_ascii_lowercase()) {
                    out.push(if name == part { NEEDED } else { OPTIONAL });
                    out.push_str(name);
                    out.push(END);
                } else {
                    out.push_str(name);
                }
            }
            out.extend(std::iter::repeat_n(')', closes));
        }
    }
    out
}

/// The functions open where the parts of a formula have been read to.
#[derive(Default)]
struct Open(Vec<Option<&'static FunctionInfo>>);

impl Open {
    fn read(&mut self, kind: PieceKind, text: Option<&str>) {
        match kind {
            PieceKind::Function(name) => self.0.push(function(&name)),
            PieceKind::Close => drop(self.0.pop()),
            PieceKind::Other if text == Some("(") => self.0.push(None),
            _ => {}
        }
    }
}

/// The function whose name or arguments a place of a formula is in.
pub fn function_at(writing: &Writing, text: &str, at: usize) -> Option<&'static FunctionInfo> {
    let mut open = Open::default();
    for piece in writing.pieces(text) {
        if piece.range.start >= at {
            break;
        }
        open.read(piece.kind, text.get(piece.range));
    }
    open.0.into_iter().rev().flatten().next()
}

/// The function that each argument still to fill of a formula is of, in the
/// order of [`blanks`]. The names inside a `LAMBDA` are explained by the
/// function that takes it.
pub fn functions_of(writing: &Writing, text: &str) -> Vec<(Blank, Option<&'static FunctionInfo>)> {
    let mut open = Open::default();
    let mut pieces = writing.pieces(text).into_iter().peekable();
    let of = |blank: Blank| {
        while let Some(piece) = pieces.next_if(|p| p.range.start < blank.range.start) {
            open.read(piece.kind, text.get(piece.range));
        }
        let mut around = open.0.iter().rev().flatten();
        let inner = around.next().copied();
        let has = |info: &FunctionInfo| info.names().iter().any(|(name, _)| *name == blank.name);
        let outer = around.next().copied().filter(|info| has(info));
        let outer = outer.filter(|_| inner.is_some_and(|inner| inner.name == "LAMBDA"));
        (blank, outer.or(inner))
    };
    blanks(text).into_iter().map(of).collect()
}

/// The argument still to fill that a comma typed at a place goes on to: the
/// one after the comma that is there already. All of a `LAMBDA` with nothing
/// filled counts as one.
pub fn after_comma(text: &str, at: usize) -> Option<Range<usize>> {
    let start = skip_spaces(text, at);
    let rest = text.get(start..)?.strip_prefix([',', ';'])?;
    let start = skip_spaces(text, text.len() - rest.len());
    let rest = text.get(start..)?;
    let blanks = blanks(text);
    if let Some(blank) = blanks.iter().find(|blank| blank.range.start == start) {
        return Some(blank.range.clone());
    }
    let inside = start + rest.strip_prefix("LAMBDA(").map(|_| "LAMBDA(".len())?;
    let mut end = inside;
    for blank in blanks.iter().filter(|blank| blank.range.start >= inside) {
        let between = text.get(end..blank.range.start)?;
        if between.contains(|c: char| ![' ', ',', ';'].contains(&c)) {
            break;
        }
        end = blank.range.end;
    }
    text.get(end..)?.starts_with(')').then_some(start..end + 1)
}

/// The part of the text that goes away when a parenthesis typed at a place
/// goes past the one that is there already, with the arguments still to fill
/// before it. None when the parenthesis is a new one.
pub fn before_close(writing: &Writing, text: &str, at: usize) -> Option<Range<usize>> {
    let mut end = at;
    while let Some(blank) = after_comma(text, end) {
        end = blank.end;
    }
    let end = skip_spaces(text, end);
    if !text.get(end..)?.starts_with(')') {
        return None;
    }
    let (mut opened, mut closed) = (0, 0);
    for piece in writing.pieces(text) {
        match piece.kind {
            PieceKind::Function(_) => opened += 1,
            PieceKind::Close => closed += 1,
            PieceKind::Other if text.get(piece.range.clone()) == Some("(") => opened += 1,
            _ => {}
        }
    }
    (closed >= opened).then_some(at..end)
}

fn skip_spaces(text: &str, at: usize) -> usize {
    let rest = text.get(at..).unwrap_or_default();
    at + rest.len() - rest.trim_start().len()
}

/// The name that is being typed right before a place, when it can be that of a
/// function: two letters or more, with nothing of a name after it.
pub fn typed_name(writing: &Writing, text: &str, at: usize) -> Option<Range<usize>> {
    let part = |c: char| c.is_alphanumeric() || c == '.';
    let before = text.get(..at)?;
    let start = before.trim_end_matches(part).len();
    let name = before.get(start..)?;
    let next = text.get(at..)?.chars().next();
    let after = before.get(..start)?.chars().next_back();
    if name.chars().count() < 2
        || !name.starts_with(char::is_alphabetic)
        || after.is_some_and(|c| matches!(c, ':' | '_' | '$'))
        || next.is_some_and(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '(' | ':'))
    {
        return None;
    }
    // Inside quotes, or after a word of the same name, it is something else.
    let last = writing.pieces(before).pop()?;
    (last.range == (start..at)).then_some(last.range)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FUNCTIONS, Formula};

    /// A text whose arguments to fill are written `«name»` and `[name]`.
    fn text(shown: &str) -> String {
        shown
            .replace('«', &NEEDED.to_string())
            .replace('[', &OPTIONAL.to_string())
            .replace(['»', ']'], &END.to_string())
    }

    /// The other way round.
    fn shown(text: &str) -> String {
        let mut out = text.to_owned();
        for blank in blanks(text).into_iter().rev() {
            let (open, close) = if blank.optional {
                ('[', ']')
            } else {
                ('«', '»')
            };
            out.replace_range(blank.range, &format!("{open}{}{close}", blank.name));
        }
        out
    }

    fn called(name: &str) -> String {
        shown(&call(function(name).unwrap()))
    }

    #[test]
    fn t104_a_function_comes_with_its_arguments() {
        // T104 AC-9.
        assert_eq!(called("IF"), "IF(«condition»,«if-true»,[if-false])");
        assert_eq!(called("SUM"), "SUM(«value»)");
        assert_eq!(called("PI"), "PI()");
        // A formula of a file that has one is no formula.
        let sum = format!("={}", text("SUM(«value»)"));
        assert!(Formula::parse(&sum).is_err());
        assert_eq!(called("LAMBDA"), "LAMBDA(«parameter»,«calculation»)");
        assert_eq!(
            called("BYROW"),
            "BYROW(«array»,LAMBDA(«row»,«calculation»))"
        );
        assert_eq!(
            called("SWITCH"),
            "SWITCH(«expression»,«switch-value»,«if-match»,[default])"
        );
        for info in FUNCTIONS.iter() {
            let call = call(info);
            let names: Vec<String> = blanks(&call).into_iter().map(|b| b.name).collect();
            let all: Vec<&str> = info.names().iter().map(|(name, _)| *name).collect();
            assert!(
                all.iter().all(|name| names.iter().any(|n| n == name)),
                "{call}"
            );
            assert!(
                Formula::parse(&format!("={}", masked(&call))).is_ok(),
                "{call}"
            );
            for (blank, of) in functions_of(&Writing::default(), &call) {
                let about = of.unwrap().about(&blank.name);
                assert!(!about.is_empty(), "{call} {}", blank.name);
            }
        }
    }

    #[test]
    fn t104_what_is_left_to_fill_is_not_in_the_cell() {
        // T104 AC-13.
        let kept = |shown: &str| filled(&text(shown));
        assert_eq!(kept("IF(B2>1,5,[if-false])"), "IF(B2>1,5)");
        assert_eq!(kept("RANDARRAY([rows], [columns])"), "RANDARRAY()");
        assert_eq!(kept("RANDARRAY([rows],3,[min],[max])"), "RANDARRAY(,3)");
        assert_eq!(kept("IF(«condition»,«if-true»,[if-false])"), "IF(,)");
        assert_eq!(kept("1+2"), "1+2");
        // A mark on its own is no argument.
        assert_eq!(filled(&format!("1{END}+{NEEDED}2")), "1+2");
        assert!(blanks(&format!("1{END}+{NEEDED}2")).is_empty());
        let odd = format!("1{END}+{NEEDED}2");
        assert_eq!(masked(&odd).len(), odd.len());
    }

    #[test]
    fn t104_a_comma_and_a_parenthesis_go_on() {
        // T104 AC-12.
        let next = |shown: &str| {
            let (before, after) = shown.split_once('|').unwrap();
            let all = text(&[before, after].concat());
            let at = text(before).len();
            after_comma(&all, at).map(|range| super::tests::shown(&all[range]))
        };
        assert_eq!(next("IF(B2>1|, «if-true»)").as_deref(), Some("«if-true»"));
        assert_eq!(next("IF(B2>1|;[if-false])").as_deref(), Some("[if-false]"));
        assert_eq!(next("IF(B2>1|,2)"), None);
        assert_eq!(next("SUM(1|)"), None);
        assert_eq!(
            next("BYROW(A1:B2|,LAMBDA(«row»,«calculation»))").as_deref(),
            Some("LAMBDA(«row»,«calculation»)")
        );
        assert_eq!(next("BYROW(A1:B2|,LAMBDA(«row»,1))"), None);
        assert_eq!(next("BYROW(A1:B2|,LAMBDA(r,«calculation»))"), None);
        let close = |shown: &str| {
            let (before, after) = shown.split_once('|').unwrap();
            let all = text(&[before, after].concat());
            let gone = before_close(&Writing::default(), &all, text(before).len())?;
            let mut all = all;
            all.replace_range(gone, "");
            Some(super::tests::shown(&all))
        };
        assert_eq!(close("SUM(1|)").as_deref(), Some("SUM(1)"));
        assert_eq!(
            close("IF(B2>1,2|,[if-false])").as_deref(),
            Some("IF(B2>1,2)")
        );
        assert_eq!(close("IF(B2>1|,2)"), None);
        // One that closes a group is a new one.
        assert_eq!(close("SUM((1+2|)"), None);
        assert_eq!(close("SUM((1+2|))").as_deref(), Some("SUM((1+2))"));
    }

    #[test]
    fn t104_the_name_being_typed_is_found() {
        // T104 AC-14.
        let typed = |shown: &str| {
            let (before, after) = shown.split_once('|').unwrap();
            let all = [before, after].concat();
            typed_name(&Writing::default(), &all, before.len()).map(|range| all[range].to_owned())
        };
        assert_eq!(typed("su|").as_deref(), Some("su"));
        assert_eq!(typed("1+su|").as_deref(), Some("su"));
        assert_eq!(typed("IF(su|, 2)").as_deref(), Some("su"));
        assert_eq!(typed("lambda.a|").as_deref(), Some("lambda.a"));
        assert_eq!(typed("s|"), None);
        assert_eq!(typed("12|"), None);
        assert_eq!(typed("su|m"), None);
        assert_eq!(typed("sum|(1)"), None);
        assert_eq!(typed("\"su|"), None);
        assert_eq!(typed("\"su|\""), None);
        assert_eq!(typed("Net su|"), None);
        assert_eq!(typed("B2:su|"), None);
    }

    #[test]
    fn t104_a_name_is_of_the_function_around_it() {
        // T104 AC-11.
        let of = |shown: &str, name: &str| {
            let all = text(shown);
            let mut of = functions_of(&Writing::default(), &all).into_iter();
            let found = of.find(|(blank, _)| blank.name == name);
            found.unwrap().1.unwrap().name
        };
        assert_eq!(of("1+WEEKDAY(B2,[first-day])", "first-day"), "WEEKDAY");
        assert_eq!(of("SUM(IF(1,2),(3),«value»)", "value"), "SUM");
        let row = "BYROW(«array»,LAMBDA(«row»,«calculation»))";
        assert_eq!(of(row, "row"), "BYROW");
        assert_eq!(of(row, "array"), "BYROW");
        assert_eq!(of("LAMBDA(«parameter»,1)", "parameter"), "LAMBDA");
        // T104 AC-5.
        let at = |shown: &str| {
            let (before, after) = shown.split_once('|').unwrap();
            let info = function_at(&Writing::default(), &[before, after].concat(), before.len());
            info.map(|info| info.name)
        };
        assert_eq!(at("1+SUM(2|,3)"), Some("SUM"));
        assert_eq!(at("1+SUM|(2,3)"), Some("SUM"));
        assert_eq!(at("SUM(2,(3+|4))"), Some("SUM"));
        assert_eq!(at("SUM(ABS(2),|3)"), Some("SUM"));
        assert_eq!(at("SUM(2)+|3"), None);
    }
}
