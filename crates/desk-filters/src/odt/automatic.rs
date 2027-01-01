// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The automatic styles of a file of ODF while it is written: one for
//! each distinct look, found again by an index.

use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};

use desk_odf as odf;

/// Where the items of a list are, by what each has, so that a sheet with as
/// many looks as cells does not compare each with all the others.
#[derive(Default)]
pub(super) struct Index {
    /// How many items of the list it has.
    seen: usize,
    places: HashMap<u64, Vec<usize>>,
}

impl Index {
    /// The item of a list, which only grows, that is `same` as one. `of`
    /// writes all that an item is known by.
    pub(super) fn find<'a, T>(
        &mut self,
        list: &'a [T],
        wanted: &T,
        of: impl Fn(&T, &mut dyn std::fmt::Write) -> std::fmt::Result,
        same: impl Fn(&T) -> bool,
    ) -> Option<&'a T> {
        struct Hashed<H>(H);
        impl<H: Hasher> std::fmt::Write for Hashed<H> {
            fn write_str(&mut self, text: &str) -> std::fmt::Result {
                self.0.write(text.as_bytes());
                Ok(())
            }
        }
        // Random keys, as a file cannot make many hash the same.
        let keys = self.places.hasher().clone();
        let key = |item: &T| {
            let mut hashed = Hashed(keys.build_hasher());
            // Writing to a hasher does not fail.
            let _ = of(item, &mut hashed);
            hashed.0.finish()
        };
        for (at, item) in list.iter().enumerate().skip(self.seen) {
            self.places.entry(key(item)).or_default().push(at);
        }
        self.seen = list.len();
        let places = self.places.get(&key(wanted))?;
        let mut items = places.iter().filter_map(|&at| list.get(at));
        items.find(|item| same(item))
    }
}

/// The automatic styles of a part of the file.
#[derive(Default)]
pub(super) struct Automatic {
    styles: Vec<odf::Style>,
    index: Index,
    /// How many styles have a name with each prefix.
    named: HashMap<&'static str, usize>,
}

impl Automatic {
    /// The name of an automatic style with these properties, made when
    /// there is none yet, with a prefix of its own.
    pub(super) fn name(
        &mut self,
        prefix: &'static str,
        family: odf::Family,
        parent: Option<String>,
        list_style: Option<String>,
        properties: odf::Properties,
    ) -> String {
        let style = odf::Style {
            family,
            parent,
            list_style,
            properties,
            ..odf::Style::default()
        };
        let of = |s: &odf::Style, out: &mut dyn std::fmt::Write| {
            let known = (
                s.family,
                &s.parent,
                &s.list_style,
                &s.properties,
                &s.master_page,
            );
            write!(out, "{known:?}")
        };
        let same = |s: &odf::Style| {
            s.family == style.family
                && s.parent == style.parent
                && s.list_style == style.list_style
                && s.properties == style.properties
                && s.master_page == style.master_page
                && s.name.starts_with(prefix)
        };
        if let Some(existing) = self.index.find(&self.styles, &style, of, same) {
            return existing.name.clone();
        }
        self.add(prefix, style)
    }

    /// Adds a style, and gives it the next name with a prefix.
    pub(super) fn add(&mut self, prefix: &'static str, mut style: odf::Style) -> String {
        let named = self.named.entry(prefix).or_default();
        *named += 1;
        style.name = format!("{prefix}{named}");
        self.styles.push(style.clone());
        style.name
    }

    /// Adds a style with the name it has.
    pub(super) fn push(&mut self, style: odf::Style) {
        self.styles.push(style);
    }

    /// The style of a family with a name.
    pub(super) fn get(&self, family: odf::Family, name: &str) -> Option<&odf::Style> {
        let mut styles = self.styles.iter();
        styles.find(|s| s.family == family && s.name == name)
    }

    /// The styles written, in the order they were made.
    pub(super) fn into_styles(self) -> Vec<odf::Style> {
        self.styles
    }
}

/// Gradients that things of the file name, each once.
pub(super) struct Gradients {
    /// What their names start with.
    prefix: &'static str,
    gradients: Vec<odf::Gradient>,
    index: Index,
}

impl Gradients {
    /// Goes on from those that the file already has.
    pub(super) fn new(prefix: &'static str, gradients: Vec<odf::Gradient>) -> Self {
        Self {
            prefix,
            gradients,
            index: Index::default(),
        }
    }

    /// The name of a gradient like this one, added when there is none
    /// yet.
    pub(super) fn name(&mut self, gradient: odf::Gradient) -> String {
        let unnamed = |g: &odf::Gradient| odf::Gradient {
            name: String::new(),
            ..g.clone()
        };
        let of = |g: &odf::Gradient, out: &mut dyn std::fmt::Write| write!(out, "{:?}", unnamed(g));
        let same = |g: &odf::Gradient| unnamed(g) == gradient;
        if let Some(own) = self.index.find(&self.gradients, &gradient, of, same) {
            return own.name.clone();
        }
        let name = format!("{}{}", self.prefix, self.gradients.len() + 1);
        self.gradients.push(odf::Gradient {
            name: name.clone(),
            ..gradient
        });
        name
    }

    pub(super) fn into_gradients(self) -> Vec<odf::Gradient> {
        self.gradients
    }
}
