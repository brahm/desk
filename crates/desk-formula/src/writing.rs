// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! How a person writes a formula, which is not how a cell has it: the
//! functions have their names in the language of the interface, and with a
//! decimal comma a semicolon goes between two arguments (T106).

use std::collections::HashMap;

use crate::blanks::{END, NEEDED, OPTIONAL, masked};
use crate::functions::{FunctionInfo, function};
use crate::parse::is_name_char;
use crate::pieces::{Piece, PieceKind, pieces};

/// The two functions whose names are values too.
const TRUTHS: [&str; 2] = ["TRUE", "FALSE"];

/// The names of the functions in a language, and the signs of a region.
#[derive(Debug, Default)]
pub struct Writing {
    /// The names in the language, by the English ones.
    names: HashMap<&'static str, &'static str>,
    /// The other way round.
    english: HashMap<&'static str, &'static str>,
    decimal_comma: bool,
}

/// What a text is changed into.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// What the person sees, from what a cell has.
    Shown,
    /// The same text with the signs that a cell has, each as long as the one
    /// in its place.
    Signs,
    /// What a cell has, from what the person writes.
    Kept,
}

impl Writing {
    /// The writing of a language, given the English name of each function that
    /// has another one there, in capitals, and that one.
    pub fn new(
        names: impl IntoIterator<Item = (&'static str, &'static str)>,
        decimal_comma: bool,
    ) -> Self {
        let another = names.into_iter().filter(|(name, local)| name != local);
        let names: HashMap<_, _> = another.collect();
        Self {
            english: names.iter().map(|(name, local)| (*local, *name)).collect(),
            names,
            decimal_comma,
        }
    }

    /// The name of a function as the person writes it, from the English one.
    pub fn name<'a>(&self, english: &'a str) -> &'a str {
        self.names.get(english).copied().unwrap_or(english)
    }

    /// The function with a name of the language, or with its English one, in
    /// any case.
    pub fn function(&self, name: &str) -> Option<&'static FunctionInfo> {
        let english = self.english.get(name.to_uppercase().as_str());
        function(english.copied().unwrap_or(name))
    }

    /// What goes between two arguments.
    pub fn separator(&self) -> char {
        if self.decimal_comma { ';' } else { ',' }
    }

    /// A formula of a cell as the person reads it.
    pub fn show(&self, formula: &str) -> String {
        self.change(formula, Way::Shown)
    }

    /// A formula that the person wrote as a cell has it. An English name is
    /// read too, and so is a decimal point.
    pub fn read(&self, written: &str) -> String {
        self.change(written, Way::Kept)
    }

    /// The parts of a formula that the person is writing, as [`pieces`] gives
    /// them, with the English names of the functions. The arguments still to
    /// fill are parts like a number.
    pub fn pieces(&self, written: &str) -> Vec<Piece> {
        let mut parts = pieces(&self.change(&masked(written), Way::Signs));
        for part in &mut parts {
            if let PieceKind::Function(name) = &mut part.kind
                && let Some(english) = self.english.get(name.as_str())
            {
                *name = (*english).to_owned();
            }
        }
        parts
    }

    fn change(&self, text: &str, into: Way) -> String {
        let mut out = String::with_capacity(text.len());
        let mut chars = text.char_indices().peekable();
        let mut in_array = 0_usize;
        // Whether the digits that come are those after a decimal sign.
        let mut decimals = false;
        // The last character that is no space.
        let mut before = ' ';
        while let Some((at, c)) = chars.next() {
            let mut end = at + c.len_utf8();
            let mut go_on = |more: &mut dyn FnMut(char) -> bool| {
                while let Some((at, c)) = chars.next_if(|(_, c)| more(*c)) {
                    end = at + c.len_utf8();
                }
            };
            let after_decimal = std::mem::take(&mut decimals);
            match c {
                // A text, the name of a table or an argument still to fill.
                '"' | '\'' | NEEDED | OPTIONAL => {
                    let close = if matches!(c, '"' | '\'') { c } else { END };
                    let mut open = true;
                    go_on(&mut |c| {
                        let inside = open;
                        open &= c != close;
                        inside
                    });
                    out.push_str(text.get(at..end).unwrap_or_default());
                }
                c if is_name_char(c) => {
                    go_on(&mut is_name_char);
                    let word = text.get(at..end).unwrap_or_default();
                    let rest = text.get(end..).unwrap_or_default();
                    if let Some(name) = self.word(word, before, rest, into) {
                        out.push_str(&name);
                    } else if !self.decimal_comma {
                        out.push_str(word);
                    } else if into == Way::Shown {
                        out.push_str(&with_comma(word));
                    } else {
                        out.push_str(word);
                        let digits = word.bytes().all(|b| b.is_ascii_digit());
                        let more = rest.strip_prefix(',').unwrap_or_default();
                        if digits
                            && !after_decimal
                            && more.starts_with(|c: char| c.is_ascii_digit())
                        {
                            chars.next();
                            out.push('.');
                            decimals = true;
                        }
                    }
                }
                '{' | '}' => {
                    in_array = match c {
                        '{' => in_array + 1,
                        _ => in_array.saturating_sub(1),
                    };
                    out.push(c);
                }
                // The rows of an array have the semicolon already, so its
                // columns have a sign of their own.
                ',' | ';' | '\\' if self.decimal_comma => out.push(match (into, c, in_array > 0) {
                    (Way::Shown, ',', true) => '\\',
                    (Way::Shown, ',', false) => ';',
                    (Way::Shown, ..) | (_, ';', true) | (_, '\\', false) => c,
                    _ => ',',
                }),
                c => out.push(c),
            }
            if !c.is_whitespace() {
                before = c;
            }
        }
        out
    }

    /// What stands for a word that names a function, or for a value that has
    /// the name of one. `before` and `rest` are what is around it.
    fn word(&self, word: &str, before: char, rest: &str, into: Way) -> Option<String> {
        if into == Way::Signs {
            return None;
        }
        let names = match into {
            Way::Shown => &self.names,
            _ => &self.english,
        };
        let name = word.to_uppercase();
        let found = names.get(name.as_str()).copied();
        let next = rest.trim_start();
        if next.starts_with('(') {
            return found.map(str::to_owned);
        }
        // A value stands alone, and not in the name of a header or of a table.
        let part = |c: char| is_name_char(c) || matches!(c, '\'' | ':');
        if part(before) || next.starts_with(part) {
            return None;
        }
        let truth = |name: &&str| TRUTHS.contains(name);
        match into {
            // A header with the name of the value in the language.
            Way::Shown if self.english.get(name.as_str()).is_some_and(truth) => {
                Some(format!("'{word}'"))
            }
            Way::Shown => found.filter(|_| truth(&name.as_str())).map(str::to_owned),
            _ => found.filter(truth).map(str::to_owned),
        }
    }
}

/// A number with a comma in the place of its point, and any other word as it
/// is.
fn with_comma(word: &str) -> String {
    let number = word.trim_end_matches(['e', 'E']);
    let is_number = word.starts_with(|c: char| c.is_ascii_digit())
        && !number.ends_with('.')
        && number.parse::<f64>().is_ok();
    match is_number {
        true => word.replacen('.', ",", 1),
        false => word.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FUNCTIONS, Formula, call, function_at};

    fn portuguese() -> Writing {
        let names = [
            ("SUM", "SOMA"),
            ("AVERAGE", "MÉDIA"),
            ("ROUND", "ARRED"),
            ("T.DIST.2T", "DIST.T.BC"),
            ("TRUE", "VERDADEIRO"),
            ("FALSE", "FALSO"),
        ];
        Writing::new(names, true)
    }

    fn german() -> Writing {
        let names = [("SUM", "SUMME"), ("TRUE", "WAHR"), ("FALSE", "FALSCH")];
        Writing::new(names, true)
    }

    #[test]
    fn t106_a_formula_shows_in_the_language() {
        // T106 AC-1, AC-2: both ways.
        for (kept, shown) in [
            ("SUM(A1:B2,1.5)", "SOMA(A1:B2;1,5)"),
            (
                "ROUND(AVERAGE(B2,C2),2)*1.25E-3",
                "ARRED(MÉDIA(B2;C2);2)*1,25E-3",
            ),
            ("{1,2.5;3,4}", "{1\\2,5;3\\4}"),
            ("SUM(1,2,3)", "SOMA(1;2;3)"),
            ("T.DIST.2T(1.96,60)", "DIST.T.BC(1,96;60)"),
            (
                "IF(TRUE,\"1.5,SUM(2)\",FALSE)",
                "IF(VERDADEIRO;\"1.5,SUM(2)\";FALSO)",
            ),
            ("TRUE()", "VERDADEIRO()"),
            ("'SUM(1.5'::A1+Rates 1::B2", "'SUM(1.5'::A1+Rates 1::B2"),
            ("SUM(Net TRUE)", "SOMA(Net TRUE)"),
            ("SUM(TRUE::A1)", "SOMA(TRUE::A1)"),
            ("COUNTMATCHES(A1,\"x\")", "COUNTMATCHES(A1;\"x\")"),
        ] {
            assert_eq!(portuguese().show(kept), shown);
            assert_eq!(portuguese().read(shown), kept);
        }
        // A header with the name of a value stays a header.
        assert_eq!(german().show("SUM(Wahr)"), "SUMME('Wahr')");
        assert_eq!(german().read("SUMME(Wahr)"), "SUM(TRUE)");
        let same = Writing::new([("TRUE", "TRUE")], false);
        assert_eq!(same.show("IF(TRUE,1)"), "IF(TRUE,1)");
        // With a point and no names nothing changes.
        let same = "SUM(A1,1.5)+{1,2;3,4}&\"a;b\"";
        assert_eq!(Writing::default().show(same), same);
        assert_eq!(Writing::default().read(same), same);
    }

    #[test]
    fn t106_what_is_typed_is_read() {
        // T106 AC-3.
        for (written, kept) in [
            ("soma(a1;2)", "SUM(a1,2)"),
            ("Média (B2; 1,5)", "AVERAGE (B2, 1.5)"),
            ("SUM(A1;2.5)", "SUM(A1,2.5)"),
            ("SOMA(A1,B2)", "SUM(A1,B2)"),
            ("SOMA(1,5,2)", "SUM(1.5,2)"),
            ("SOMA(\"1,5", "SUM(\"1,5"),
            ("verdadeiro", "TRUE"),
            ("\\1", "\\1"),
        ] {
            assert_eq!(portuguese().read(written), kept);
        }
    }

    #[test]
    fn t106_the_parts_of_what_is_typed_have_their_places() {
        // T106 AC-4.
        let written = "MÉDIA(1,5;{1\\2};B2)";
        let parts = portuguese().pieces(written);
        assert_eq!(parts[0].kind, PieceKind::Function("AVERAGE".into()));
        let texts: Vec<_> = parts.iter().map(|p| &written[p.range.clone()]).collect();
        assert_eq!(texts[1..3], ["1,5", ";"]);
        assert!(matches!(
            &parts[parts.len() - 2].kind,
            PieceKind::Reference(_)
        ));
        assert_eq!(texts[texts.len() - 2..], ["B2", ")"]);
        let writing = portuguese();
        assert_eq!(writing.function("média").unwrap().name, "AVERAGE");
        assert_eq!(writing.function("average").unwrap().name, "AVERAGE");
        assert!(writing.function("MEDIA").is_none());
        assert_eq!(writing.name("AVERAGE"), "MÉDIA");
        assert_eq!(writing.name("RANGE"), "RANGE");
        let at = function_at(&writing, "MÉDIA(1;SOMA(2;3))", 15);
        assert_eq!(at.unwrap().name, "SUM");
        // The arguments still to fill keep their names.
        let sum = writing.show(&call(function("ROUND").unwrap()));
        assert_eq!(writing.read(&sum), call(function("ROUND").unwrap()));
        assert!(sum.starts_with("ARRED(") && sum.contains(';'));
    }

    #[test]
    fn t106_every_example_goes_and_comes_back() {
        // T106 AC-2.
        for info in FUNCTIONS.iter() {
            let kept = Formula::parse(&format!("={}", info.example())).unwrap();
            let shown = portuguese().show(&kept.to_string());
            assert_eq!(portuguese().read(&shown), kept.to_string());
        }
    }
}
