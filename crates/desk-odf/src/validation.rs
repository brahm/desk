// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! What the cells of a spreadsheet can take, their
//! `table:content-validation`: LibreOffice shows a list of values as a
//! menu beside the cell.

use crate::ns::TABLE;
use crate::xml::{Element, Writer};

/// A `table:content-validation`, which cells name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Validation {
    /// `table:name`.
    pub name: String,
    /// `table:condition`, as `of:cell-content-is-in-list("Yes";"No")`.
    pub condition: String,
    /// `table:display-list`: whether a list of values shows as a menu.
    pub menu: bool,
}

impl Validation {
    /// The condition of a cell that takes one of some values.
    pub fn one_of(values: &[String]) -> String {
        let quoted: Vec<String> = values
            .iter()
            .map(|value| format!("\"{}\"", value.replace('"', "\"\"")))
            .collect();
        format!("of:cell-content-is-in-list({})", quoted.join(";"))
    }

    /// The condition of a cell that takes a number from `least` to `most`.
    pub fn between(least: f64, most: f64) -> String {
        format!("of:cell-content-is-decimal-number() and cell-content-is-between({least},{most})")
    }

    /// The values of the menu; none for another condition, as a list that
    /// other cells have, and for a list of more than `most` values.
    pub fn values(&self, most: usize) -> Option<Vec<String>> {
        let condition = self.condition.trim();
        let condition = condition.strip_prefix("of:").unwrap_or(condition);
        let list = condition
            .strip_prefix("cell-content-is-in-list(")?
            .strip_suffix(')')?;
        let mut values = Vec::new();
        let mut letters = list.trim().chars().peekable();
        while self.menu && values.len() < most {
            letters.next().filter(|letter| *letter == '"')?;
            let mut value = String::new();
            loop {
                match letters.next()? {
                    '"' if letters.next_if_eq(&'"').is_some() => value.push('"'),
                    '"' => break,
                    letter => value.push(letter),
                }
            }
            values.push(value);
            while letters.next_if(|letter| letter.is_whitespace()).is_some() {}
            match letters.next() {
                None => return Some(values),
                Some(';') => {}
                Some(_) => return None,
            }
            while letters.next_if(|letter| letter.is_whitespace()).is_some() {}
        }
        None
    }
}

/// Reads the `table:content-validations` of an `office:spreadsheet`.
pub(crate) fn read_validations(e: &Element) -> Vec<Validation> {
    let Some(all) = e.child(TABLE, "content-validations") else {
        return Vec::new();
    };
    all.children_named(TABLE, "content-validation")
        .filter_map(|e| {
            let attr = |name| e.attr(TABLE, name);
            Some(Validation {
                name: attr("name")?.to_owned(),
                condition: attr("condition")?.to_owned(),
                menu: attr("display-list") != Some("none"),
            })
        })
        .collect()
}

pub(crate) fn write_validations(w: &mut Writer, validations: &[Validation]) {
    if validations.is_empty() {
        return;
    }
    w.start("table:content-validations");
    for validation in validations {
        w.start("table:content-validation")
            .attr("table:name", &validation.name)
            .attr("table:condition", &validation.condition)
            .attr("table:allow-empty-cell", "true")
            .attr(
                "table:display-list",
                if validation.menu { "unsorted" } else { "none" },
            );
        w.end();
    }
    w.end();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(condition: &str) -> Option<Vec<String>> {
        let validation = Validation {
            condition: condition.into(),
            menu: true,
            ..Validation::default()
        };
        validation.values(3)
    }

    /// T089 (B-122-cell-formats AC-23).
    #[test]
    fn b122_ac23_t089_a_menu_is_a_list_of_values() {
        let own = ["To do".to_owned(), "5\" (a;b)".to_owned(), String::new()];
        assert_eq!(values(&Validation::one_of(&own)).unwrap(), own);
        let spaced = "cell-content-is-in-list( \"a\" ; \"b\" )";
        assert_eq!(values(spaced).unwrap(), ["a", "b"]);
        for other in [
            "of:cell-content-is-in-list([.A1:.A5])",
            "of:cell-content-is-in-list()",
            "of:cell-content-is-in-list(\"a\";)",
            "of:cell-content-is-in-list(\"a)",
            "of:cell-content-is-in-list(\"a\";\"b\";\"c\";\"d\")",
            "of:cell-content()>5",
            "",
        ] {
            assert_eq!(values(other), None, "{other}");
        }
    }
}
