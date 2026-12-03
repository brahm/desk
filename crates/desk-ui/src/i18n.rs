// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Translations of the interface. The catalogs in po are built into the
//! apps; the language comes from the environment, as gettext picks it
//! (LANGUAGE, LC_ALL, LC_MESSAGES and LANG).
//!
//! Strings to translate are marked with [`tr`], [`trn`] and [`trc`], which
//! xgettext finds (see ci/update-translations.sh). A value in a string is
//! a name in braces, such as `{name}`, which the translation may move.

use std::sync::OnceLock;

/// How a language picks the plural form of a number: the `plural=`
/// expression of the header of its catalog, in the C syntax of gettext,
/// such as `n%10==1 && n%100!=11 ? 0 : 1` (GNM-09).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Plural {
    /// The expression.
    rule: &'static str,
    /// How many forms the catalog gives a message (`nplurals`).
    forms: usize,
}

impl Plural {
    /// The form of a number: an index into the translations of a message,
    /// never past the last.
    fn form(self, n: u64) -> usize {
        let mut parser = Expression {
            tokens: tokens(self.rule),
            at: 0,
            n,
        };
        let form = parser.ternary();
        usize::try_from(form)
            .unwrap_or(0)
            .min(self.forms.saturating_sub(1))
    }
}

/// The tokens of a plural expression: numbers, `n`, and operators.
fn tokens(rule: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = rule.trim();
    while let Some(c) = rest.chars().next() {
        if c.is_whitespace() {
            rest = &rest[c.len_utf8()..];
            continue;
        }
        let len = if c.is_ascii_digit() {
            rest.find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len())
        } else if ["==", "!=", "<=", ">=", "&&", "||"]
            .iter()
            .any(|op| rest.starts_with(op))
        {
            2
        } else {
            c.len_utf8()
        };
        out.push(&rest[..len]);
        rest = &rest[len..];
    }
    out
}

/// A plural expression read and worked out at once, for one number.
struct Expression<'a> {
    tokens: Vec<&'a str>,
    at: usize,
    n: u64,
}

impl<'a> Expression<'a> {
    fn peek(&self) -> Option<&'a str> {
        self.tokens.get(self.at).copied()
    }

    fn take(&mut self, token: &str) -> bool {
        let found = self.peek() == Some(token);
        if found {
            self.at += 1;
        }
        found
    }

    fn ternary(&mut self) -> u64 {
        let condition = self.or();
        if self.take("?") {
            let yes = self.ternary();
            self.take(":");
            let no = self.ternary();
            if condition != 0 { yes } else { no }
        } else {
            condition
        }
    }

    fn or(&mut self) -> u64 {
        let mut value = self.and();
        while self.take("||") {
            let right = self.and();
            value = u64::from(value != 0 || right != 0);
        }
        value
    }

    fn and(&mut self) -> u64 {
        let mut value = self.equality();
        while self.take("&&") {
            let right = self.equality();
            value = u64::from(value != 0 && right != 0);
        }
        value
    }

    fn equality(&mut self) -> u64 {
        let mut value = self.relation();
        loop {
            if self.take("==") {
                value = u64::from(value == self.relation());
            } else if self.take("!=") {
                value = u64::from(value != self.relation());
            } else {
                return value;
            }
        }
    }

    fn relation(&mut self) -> u64 {
        let mut value = self.sum();
        loop {
            if self.take("<=") {
                value = u64::from(value <= self.sum());
            } else if self.take(">=") {
                value = u64::from(value >= self.sum());
            } else if self.take("<") {
                value = u64::from(value < self.sum());
            } else if self.take(">") {
                value = u64::from(value > self.sum());
            } else {
                return value;
            }
        }
    }

    fn sum(&mut self) -> u64 {
        let mut value = self.product();
        loop {
            if self.take("+") {
                value = value.wrapping_add(self.product());
            } else if self.take("-") {
                value = value.wrapping_sub(self.product());
            } else {
                return value;
            }
        }
    }

    fn product(&mut self) -> u64 {
        let mut value = self.unary();
        loop {
            if self.take("*") {
                value = value.wrapping_mul(self.unary());
            } else if self.take("/") {
                value = value.checked_div(self.unary()).unwrap_or(0);
            } else if self.take("%") {
                value = value.checked_rem(self.unary()).unwrap_or(0);
            } else {
                return value;
            }
        }
    }

    fn unary(&mut self) -> u64 {
        if self.take("!") {
            return u64::from(self.unary() == 0);
        }
        if self.take("(") {
            let value = self.ternary();
            self.take(")");
            return value;
        }
        let token = self.peek().unwrap_or("0");
        self.at += 1;
        if token == "n" {
            self.n
        } else {
            token.parse().unwrap_or(0)
        }
    }
}

/// The translations into a language, sorted by message.
pub(crate) struct Catalog {
    language: &'static str,
    plural: Plural,
    messages: &'static [(&'static str, &'static [&'static str])],
}

static CATALOGS: &[Catalog] = include!(concat!(env!("OUT_DIR"), "/catalogs.rs"));

/// The catalog of the first language asked for that has one.
fn choose(languages: &[&str]) -> Option<&'static Catalog> {
    // A language asked for in Latin letters (`sr@latin`, or a modifier
    // such as `@ijekavianlatin`) takes its catalog in Latin letters, never
    // the one of the same language in another script (the Cyrillic `sr`);
    // the other languages asked for after it stay as they are.
    let first = languages.first().copied().unwrap_or_default();
    let base = |name: &str| {
        name.split(['_', '.', '@'])
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    let latin = first
        .split_once('@')
        .is_some_and(|(_, modifier)| modifier.contains("latin"));
    let own = format!("{}@latin", base(first));
    languages
        .iter()
        .copied()
        .filter(|name| !latin || base(name) != base(first) || name.contains("latin"))
        .flat_map(|name| {
            // Before the language itself, its catalog in Latin letters.
            let latin_catalog = (latin && base(name) == base(first)).then_some(own.as_str());
            latin_catalog.into_iter().chain(std::iter::once(name))
        })
        .find_map(|name| CATALOGS.iter().find(|c| c.language == name))
}

fn current() -> Option<&'static Catalog> {
    #[cfg(test)]
    if let Some(catalog) = TEST_CATALOG.with(std::cell::Cell::get) {
        return catalog;
    }
    static CURRENT: OnceLock<Option<&'static Catalog>> = OnceLock::new();
    *CURRENT.get_or_init(|| {
        let names = gtk::glib::language_names();
        let names: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
        choose(&names)
    })
}

fn lookup(catalog: Option<&'static Catalog>, key: &str) -> Option<&'static [&'static str]> {
    let messages = catalog?.messages;
    messages
        .binary_search_by(|(k, _)| (*k).cmp(key))
        .ok()
        .map(|i| messages[i].1)
}

/// The English messages, with no context, that the language of the
/// interface translates as `text`, for code that reads what a translated
/// text means: a language may put its words in another order than
/// English does, and give one word for several. None in English or for a
/// text no message gives.
pub(crate) fn english_of(text: &str) -> Vec<&'static str> {
    current().map_or_else(Vec::new, |catalog| {
        catalog
            .messages
            .iter()
            .filter(|(key, translations)| {
                !key.contains('\u{4}') && translations.first() == Some(&text)
            })
            .map(|(key, _)| *key)
            .collect()
    })
}

#[cfg(test)]
thread_local! {
    /// The catalog a test runs in, in place of the language of the system.
    static TEST_CATALOG: std::cell::Cell<Option<Option<&'static Catalog>>> =
        const { std::cell::Cell::new(None) };
}

/// Runs a test with the interface in a language, or in English for
/// `None`, on this thread.
#[cfg(test)]
pub(crate) fn in_language<T>(language: Option<&str>, f: impl FnOnce() -> T) -> T {
    /// Puts back the language the thread had, also when `f` panics.
    struct Back(Option<Option<&'static Catalog>>);
    impl Drop for Back {
        fn drop(&mut self) {
            TEST_CATALOG.with(|c| c.set(self.0));
        }
    }
    let catalog = language.map(|l| choose(&[l]).expect("a catalog"));
    let _back = Back(TEST_CATALOG.with(|c| c.replace(Some(catalog))));
    f()
}

/// The languages Desk has a catalog of.
#[cfg(test)]
pub(crate) fn languages() -> Vec<&'static str> {
    CATALOGS.iter().map(|c| c.language).collect()
}

/// Marks a string to translate where it cannot be translated yet, such as
/// in a constant; [`tr`] translates it where it is shown.
pub const fn n_(message: &'static str) -> &'static str {
    message
}

/// The languages of the interface that read from right to left, whose
/// windows are mirrored (GNM-08).
const RIGHT_TO_LEFT: [&str; 4] = ["ar", "fa", "he", "ur"];

/// Whether the interface is in a language read from right to left. GTK
/// mirrors itself by the translation of its own library, which a system
/// may lack; Desk mirrors by the catalog it chose.
pub fn interface_is_rtl() -> bool {
    current().is_some_and(|c| {
        let base = c.language.split(['_', '@']).next().unwrap_or_default();
        RIGHT_TO_LEFT.contains(&base)
    })
}

/// Languages of India, which group the digits of a number by three, then
/// by two: 12,34,567 (lakh and crore).
const LAKH: [&str; 2] = ["hi", "pa"];

/// Whether the interface groups digits as the languages of India do.
pub fn interface_groups_by_lakh() -> bool {
    current().is_some_and(|c| {
        let base = c.language.split(['_', '@']).next().unwrap_or_default();
        LAKH.contains(&base)
    })
}

/// A string in the language of the interface.
pub fn tr(message: &str) -> String {
    lookup(current(), message)
        .and_then(|t| t.first())
        .map_or_else(|| message.to_owned(), |t| (*t).to_owned())
}

/// A label of a menu or button without its access key: the underline
/// goes, a doubled one stands for one, and a key written after the label
/// in brackets, as Hindi and Korean write it in GNOME ("सहेजें (_S)",
/// "저장(_S)", "인쇄(_P)…"), goes with its brackets and a space before
/// them.
pub fn without_mnemonic(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut chars = label.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let rest = &label[at..];
        // "(_X)": a bracket, an underline, one letter and a bracket,
        // after a space in Hindi and right after the word in Korean.
        let bracketed = |s: &str| {
            let mut it = s.chars();
            it.next() == Some('(')
                && it.next() == Some('_')
                && it.next().is_some_and(|k| k.is_ascii_alphanumeric())
                && it.next() == Some(')')
        };
        let spaced = c == ' ' && bracketed(&rest[1..]);
        if spaced || bracketed(rest) {
            for _ in 0..if spaced { 4 } else { 3 } {
                chars.next();
            }
            continue;
        }
        match c {
            '_' if chars.peek().is_some_and(|&(_, n)| n == '_') => {
                chars.next();
                out.push('_');
            }
            '_' => {}
            _ => out.push(c),
        }
    }
    out
}

/// A string that names a number, in the form the number takes.
pub fn trn(single: &str, plural: &str, n: u64) -> String {
    let catalog = current();
    lookup(catalog, single)
        .and_then(|t| t.get(catalog.map_or(0, |c| c.plural.form(n))))
        .map_or_else(
            || if n == 1 { single } else { plural }.to_owned(),
            |t| (*t).to_owned(),
        )
}

/// A string that means something else elsewhere, told apart by a context.
pub fn trc(context: &str, message: &str) -> String {
    lookup(current(), &format!("{context}\u{4}{message}"))
        .and_then(|t| t.first())
        .map_or_else(|| message.to_owned(), |t| (*t).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brazilian_portuguese_is_built_in() {
        let catalog = choose(&["pt_BR.UTF-8", "pt_BR", "pt", "C"]).expect("pt_BR");
        assert_eq!(catalog.language, "pt_BR");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Salvar");
        let words = lookup(Some(catalog), "{n} word").unwrap();
        assert_eq!(words[catalog.plural.form(1)], "{n} palavra");
        assert_eq!(words[catalog.plural.form(0)], "{n} palavra");
        assert_eq!(words[catalog.plural.form(2)], "{n} palavras");
        assert!(choose(&["xx_XX", "C"]).is_none());
    }

    #[test]
    fn gnm_09_spanish_is_built_in() {
        let catalog = choose(&["es_MX.UTF-8", "es_MX", "es", "C"]).expect("es");
        assert_eq!(catalog.language, "es");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Guardar");
        let words = lookup(Some(catalog), "{n} word").unwrap();
        assert_eq!(words[catalog.plural.form(1)], "{n} palabra");
        assert_eq!(words[catalog.plural.form(0)], "{n} palabras");
        assert_eq!(words[catalog.plural.form(2)], "{n} palabras");
    }

    #[test]
    fn gnm_09_french_is_built_in() {
        let catalog = choose(&["fr_CA.UTF-8", "fr_CA", "fr", "C"]).expect("fr");
        assert_eq!(catalog.language, "fr");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Enregistrer");
        // French takes the singular for 0 and 1.
        let words = lookup(Some(catalog), "{n} word").unwrap();
        assert_eq!(words[catalog.plural.form(0)], "{n} mot");
        assert_eq!(words[catalog.plural.form(1)], "{n} mot");
        assert_eq!(words[catalog.plural.form(2)], "{n} mots");
    }

    #[test]
    fn gnm_09_portuguese_of_portugal_is_built_in() {
        let catalog = choose(&["pt_PT.UTF-8", "pt_PT", "pt", "C"]).expect("pt");
        assert_eq!(catalog.language, "pt");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Guardar");
        let words = lookup(Some(catalog), "{n} word").unwrap();
        assert_eq!(words[catalog.plural.form(1)], "{n} palavra");
        assert_eq!(words[catalog.plural.form(0)], "{n} palavras");
        // Brazil keeps its own catalog, ahead of the Portuguese one.
        let brazil = choose(&["pt_BR.UTF-8", "pt_BR", "pt", "C"]).expect("pt_BR");
        assert_eq!(brazil.language, "pt_BR");
    }

    #[test]
    fn gnm_09_russian_is_built_in() {
        let catalog = choose(&["ru_RU.UTF-8", "ru_RU", "ru", "C"]).expect("ru");
        assert_eq!(catalog.language, "ru");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Сохранить");
        // Russian has three forms: 1 and 21, 2 to 4, and 5 to 20 with 11.
        let words = lookup(Some(catalog), "{n} word").unwrap();
        let word = |n| words[catalog.plural.form(n)];
        assert_eq!(word(1), "{n} слово");
        assert_eq!(word(21), "{n} слово");
        assert_eq!(word(3), "{n} слова");
        assert_eq!(word(5), "{n} слов");
        assert_eq!(word(11), "{n} слов");
    }

    #[test]
    fn gnm_09_german_is_built_in() {
        let catalog = choose(&["de_AT.UTF-8", "de_AT", "de", "C"]).expect("de");
        assert_eq!(catalog.language, "de");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Speichern");
        let words = lookup(Some(catalog), "{n} word").unwrap();
        assert_eq!(words[catalog.plural.form(1)], "{n} Wort");
        assert_eq!(words[catalog.plural.form(0)], "{n} Wörter");
        assert_eq!(words[catalog.plural.form(2)], "{n} Wörter");
        // German nouns keep their capital in the name of a change.
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "Rück_gängig: {Action}"
        );
    }

    #[test]
    fn gnm_09_hindi_is_built_in() {
        let catalog = choose(&["hi_IN.UTF-8", "hi_IN", "hi", "C"]).expect("hi");
        assert_eq!(catalog.language, "hi");
        // Access keys of Indic languages are the Latin letter of English,
        // after the word, as in GNOME.
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "सहेजें (_S)");
        // Zero takes the form of one, as CLDR has it for Hindi.
        let comments = lookup(Some(catalog), "{n} Comment").unwrap();
        for (n, form) in [(0, "{n} टिप्पणी"), (1, "{n} टिप्पणी"), (2, "{n} टिप्पणियाँ")]
        {
            assert_eq!(comments[catalog.plural.form(n)], form, "{n}");
        }
    }

    #[test]
    fn gnm_09_punjabi_is_built_in() {
        let catalog = choose(&["pa_IN.UTF-8", "pa_IN", "pa", "C"]).expect("pa");
        assert_eq!(catalog.language, "pa");
        // As in Hindi, the access key is the Latin letter of English after
        // the word.
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "ਸੰਭਾਲੋ (_S)");
        // Zero takes the form of one, as CLDR has it for Punjabi.
        let comments = lookup(Some(catalog), "{n} Comment").unwrap();
        for (n, form) in [(0, "{n} ਟਿੱਪਣੀ"), (1, "{n} ਟਿੱਪਣੀ"), (2, "{n} ਟਿੱਪਣੀਆਂ")]
        {
            assert_eq!(comments[catalog.plural.form(n)], form, "{n}");
        }
    }

    #[test]
    fn gnm_09_dutch_is_built_in() {
        let catalog = choose(&["nl_NL.UTF-8", "nl_BE", "nl", "C"]).expect("nl");
        assert_eq!(catalog.language, "nl");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "Op_slaan");
        // The change comes after a colon, so the label starts with the verb.
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "_Ongedaan maken: {action}"
        );
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "."
        );
        let words = lookup(Some(catalog), "{n} word").unwrap();
        for (n, form) in [(0, "{n} woorden"), (1, "{n} woord"), (2, "{n} woorden")] {
            assert_eq!(words[catalog.plural.form(n)], form, "{n}");
        }
    }

    #[test]
    fn gnm_09_romanian_is_built_in() {
        let catalog = choose(&["ro_RO.UTF-8", "ro_MD", "ro", "C"]).expect("ro");
        assert_eq!(catalog.language, "ro");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Salvează");
        // The change is quoted with its capital, so a name that is a verb,
        // as on its button, reads as well as one that is a noun.
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "An_ulează „{Action}”"
        );
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "."
        );
        // Three forms: one, a few (and 1 to 19 past each hundred), and
        // twenty or more with "de".
        let words = lookup(Some(catalog), "{n} word").unwrap();
        for (n, form) in [
            (0, "{n} cuvinte"),
            (1, "{n} cuvânt"),
            (2, "{n} cuvinte"),
            (19, "{n} cuvinte"),
            (20, "{n} de cuvinte"),
            (100, "{n} de cuvinte"),
            (101, "{n} cuvinte"),
        ] {
            assert_eq!(words[catalog.plural.form(n)], form, "{n}");
        }
    }

    #[test]
    fn gnm_09_greek_is_built_in() {
        let catalog = choose(&["el_GR.UTF-8", "el_CY", "el", "C"]).expect("el");
        assert_eq!(catalog.language, "el");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "Απο_θήκευση");
        // The changes are named as nouns, so the label reads "Αναίρεση:
        // επικόλληση".
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "Αναί_ρεση: {action}"
        );
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "."
        );
        let words = lookup(Some(catalog), "{n} word").unwrap();
        for (n, form) in [(0, "{n} λέξεις"), (1, "{n} λέξη"), (2, "{n} λέξεις")] {
            assert_eq!(words[catalog.plural.form(n)], form, "{n}");
        }
    }

    #[test]
    fn gnm_09_hungarian_is_built_in() {
        let catalog = choose(&["hu_HU.UTF-8", "hu_HU", "hu", "C"]).expect("hu");
        assert_eq!(catalog.language, "hu");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "Men_tés");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "_Visszavonás: {action}"
        );
        // A no-break space between thousands.
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "\u{a0}"
        );
        // A noun after a number stays singular: "2 szó".
        let words = lookup(Some(catalog), "{n} word").unwrap();
        for n in [0, 1, 2] {
            assert_eq!(words[catalog.plural.form(n)], "{n} szó", "{n}");
        }
    }

    #[test]
    fn gnm_09_kazakh_is_built_in() {
        let catalog = choose(&["kk_KZ.UTF-8", "kk_KZ", "kk", "C"]).expect("kk");
        assert_eq!(catalog.language, "kk");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Сақтау");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "Бо_лдырмау: {action}"
        );
        // A no-break space between thousands.
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "\u{a0}"
        );
        // One form: a noun after a number stays singular, "2 сөз".
        let words = lookup(Some(catalog), "{n} word").unwrap();
        for n in [0, 1, 2] {
            assert_eq!(words[catalog.plural.form(n)], "{n} сөз", "{n}");
        }
    }

    #[test]
    fn gnm_09_serbian_is_built_in() {
        let catalog = choose(&["sr_RS.UTF-8", "sr_RS", "sr", "C"]).expect("sr");
        assert_eq!(catalog.language, "sr");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Сачувај");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "Опозо_ви: {action}"
        );
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "."
        );
        // Four forms, the last for one alone: 1 реч, 21 реч, 2 речи, 5 речи.
        let words = lookup(Some(catalog), "{n} word").unwrap();
        for (n, word) in [(1, "реч"), (21, "реч"), (2, "речи"), (5, "речи")] {
            assert_eq!(
                words[catalog.plural.form(n)],
                format!("{{n}} {word}"),
                "{n}"
            );
        }
        // Serbian in Latin letters takes its own catalog, not the Cyrillic
        // one.
        let latin = [
            "sr_RS.UTF-8@latin",
            "sr_RS@latin",
            "sr@latin",
            "sr_RS.UTF-8",
            "sr_RS",
            "sr",
            "C",
        ];
        // So does Serbian in Latin letters of another kind, and a language
        // asked for after it keeps its place.
        for asked in [
            &["sr@ijekavianlatin", "sr", "C"][..],
            &["uz@latin", "ru", "C"],
        ] {
            let chosen = choose(asked).map(|c| c.language);
            assert_ne!(chosen, Some("sr"), "{asked:?}");
            assert!(chosen.is_some(), "{asked:?}");
        }
        let latin = choose(&latin).expect("sr@latin");
        assert_eq!(latin.language, "sr@latin");
        assert_eq!(lookup(Some(latin), "_Save").unwrap()[0], "_Sačuvaj");
        let words = lookup(Some(latin), "{n} word").unwrap();
        assert_eq!(words[latin.plural.form(1)], "{n} reč");
        assert_eq!(words[latin.plural.form(5)], "{n} reči");
        let pages = lookup(Some(catalog), "{n} page").unwrap();
        assert_eq!(pages[catalog.plural.form(3)], "{n} стране");
        assert_eq!(pages[catalog.plural.form(11)], "{n} страна");
    }

    #[test]
    fn gnm_09_czech_is_built_in() {
        let catalog = choose(&["cs_CZ.UTF-8", "cs_CZ", "cs", "C"]).expect("cs");
        assert_eq!(catalog.language, "cs");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Uložit");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "Z_pět: {action}"
        );
        // A no-break space between thousands.
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "\u{a0}"
        );
        // Three forms: 1 slovo, 2 to 4 slova, 5 and more slov.
        let words = lookup(Some(catalog), "{n} word").unwrap();
        for (n, word) in [(1, "slovo"), (3, "slova"), (5, "slov"), (22, "slov")] {
            assert_eq!(
                words[catalog.plural.form(n)],
                format!("{{n}} {word}"),
                "{n}"
            );
        }
    }

    #[test]
    fn gnm_09_swedish_is_built_in() {
        let catalog = choose(&["sv_SE.UTF-8", "sv_SE", "sv", "C"]).expect("sv");
        assert_eq!(catalog.language, "sv");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Spara");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "Å_ngra {action}"
        );
        // A no-break space between thousands.
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "\u{a0}"
        );
        // Two forms: 1 sida, and sidor for any other count, 0 too.
        let pages = lookup(Some(catalog), "{n} page").unwrap();
        for (n, page) in [(0, "sidor"), (1, "sida"), (2, "sidor"), (21, "sidor")] {
            assert_eq!(
                pages[catalog.plural.form(n)],
                format!("{{n}} {page}"),
                "{n}"
            );
        }
    }

    #[test]
    fn gnm_09_slovak_is_built_in() {
        let catalog = choose(&["sk_SK.UTF-8", "sk_SK", "sk", "C"]).expect("sk");
        assert_eq!(catalog.language, "sk");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Uložiť");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "_Späť: {action}"
        );
        // A no-break space between thousands.
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "\u{a0}"
        );
        // Three forms: 1 slovo, 2 to 4 slová, 5 and more slov.
        let words = lookup(Some(catalog), "{n} word").unwrap();
        for (n, word) in [(1, "slovo"), (3, "slová"), (5, "slov"), (22, "slov")] {
            assert_eq!(
                words[catalog.plural.form(n)],
                format!("{{n}} {word}"),
                "{n}"
            );
        }
    }

    #[test]
    fn gnm_09_bulgarian_is_built_in() {
        let catalog = choose(&["bg_BG.UTF-8", "bg_BG", "bg", "C"]).expect("bg");
        assert_eq!(catalog.language, "bg");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Запазване");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "Отм_яна: {action}"
        );
        // A no-break space between thousands.
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "\u{a0}"
        );
        // Two forms: 1 страница, 0, 2 and more страници.
        let pages = lookup(Some(catalog), "{n} page").unwrap();
        for (n, page) in [
            (1, "страница"),
            (0, "страници"),
            (2, "страници"),
            (21, "страници"),
        ] {
            assert_eq!(
                pages[catalog.plural.form(n)],
                format!("{{n}} {page}"),
                "{n}"
            );
        }
    }

    #[test]
    fn gnm_09_belarusian_is_built_in() {
        let catalog = choose(&["be_BY.UTF-8", "be_BY", "be", "C"]).expect("be");
        assert_eq!(catalog.language, "be");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Захаваць");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "_Адрабіць: {action}"
        );
        // A no-break space between thousands.
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "\u{a0}"
        );
        // Three forms: 1 and 21 слова, 2 to 4 словы, 5 to 20 and 11 слоў.
        let words = lookup(Some(catalog), "{n} word").unwrap();
        for (n, word) in [
            (1, "слова"),
            (21, "слова"),
            (3, "словы"),
            (5, "слоў"),
            (11, "слоў"),
        ] {
            assert_eq!(
                words[catalog.plural.form(n)],
                format!("{{n}} {word}"),
                "{n}"
            );
        }
    }

    #[test]
    fn gnm_09_catalan_is_built_in() {
        let catalog = choose(&["ca_ES.UTF-8", "ca_ES", "ca", "C"]).expect("ca");
        assert_eq!(catalog.language, "ca");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "De_sa");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "_Desfés: {action}"
        );
        // A full stop between thousands.
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "."
        );
        // Two forms: 1 paraula, 0 and 2 paraules.
        let words = lookup(Some(catalog), "{n} word").unwrap();
        for (n, word) in [(1, "paraula"), (0, "paraules"), (2, "paraules")] {
            assert_eq!(
                words[catalog.plural.form(n)],
                format!("{{n}} {word}"),
                "{n}"
            );
        }
    }

    #[test]
    fn gnm_09_british_english_is_built_in() {
        let catalog = choose(&["en_GB.UTF-8", "en_GB", "en", "C"]).expect("en_GB");
        assert_eq!(catalog.language, "en_GB");
        assert_eq!(
            lookup(Some(catalog), "Text Color").unwrap()[0],
            "Text Colour"
        );
        assert_eq!(lookup(Some(catalog), "_Center").unwrap()[0], "_Centre");
        assert_eq!(lookup(Some(catalog), "Gray").unwrap()[0], "Grey");
        // American English stays as the source is.
        assert!(choose(&["en_US.UTF-8", "en_US", "en", "C"]).is_none());
    }

    #[test]
    fn gnm_09_esperanto_is_built_in() {
        let catalog = choose(&["eo.UTF-8", "eo", "C"]).expect("eo");
        assert_eq!(catalog.language, "eo");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Konservi");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "Mal_fari: {action}"
        );
        // A no-break space between thousands.
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "\u{a0}"
        );
        // Two forms: 1 vorto, 0 and 2 vortoj.
        let words = lookup(Some(catalog), "{n} word").unwrap();
        for (n, word) in [(1, "vorto"), (0, "vortoj"), (2, "vortoj")] {
            assert_eq!(
                words[catalog.plural.form(n)],
                format!("{{n}} {word}"),
                "{n}"
            );
        }
    }

    #[test]
    fn gnm_09_basque_is_built_in() {
        let catalog = choose(&["eu_ES.UTF-8", "eu_ES", "eu", "C"]).expect("eu");
        assert_eq!(catalog.language, "eu");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Gorde");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "Deseg_in: {action}"
        );
        // A full stop between thousands.
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "."
        );
        // A noun after a number stays as it is: 1, 0 and 2 hitz.
        let words = lookup(Some(catalog), "{n} word").unwrap();
        for n in [1, 0, 2] {
            assert_eq!(words[catalog.plural.form(n)], "{n} hitz", "{n}");
        }
        // Pages and the sheets of Tables have words of their own.
        assert_eq!(lookup(Some(catalog), "Page").unwrap()[0], "Orrialdea");
        assert_eq!(lookup(Some(catalog), "Sheet").unwrap()[0], "Orria");
    }

    #[test]
    fn gnm_09_galician_is_built_in() {
        let catalog = choose(&["gl_ES.UTF-8", "gl_ES", "gl", "C"]).expect("gl");
        assert_eq!(catalog.language, "gl");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Gardar");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "De_sfacer: {action}"
        );
        // A full stop between thousands.
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "."
        );
        // One word, and words for 0 and 2.
        let words = lookup(Some(catalog), "{n} word").unwrap();
        assert_eq!(words[catalog.plural.form(1)], "{n} palabra");
        for n in [0, 2] {
            assert_eq!(words[catalog.plural.form(n)], "{n} palabras", "{n}");
        }
        // Pages and the sheets of Tables have words of their own.
        assert_eq!(lookup(Some(catalog), "Page").unwrap()[0], "Páxina");
        assert_eq!(lookup(Some(catalog), "Sheet").unwrap()[0], "Folla");
    }

    #[test]
    fn gnm_09_hebrew_is_built_in() {
        let catalog = choose(&["he_IL.UTF-8", "he_IL", "he", "C"]).expect("he");
        assert_eq!(catalog.language, "he");
        // The access key is the Latin letter of the English label, as for
        // Persian.
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "שמירה (_S)");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "ביטול {action} (_U)"
        );
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            ","
        );
        // One word is מילה אחת; other counts take the number.
        let words = lookup(Some(catalog), "{n} word").unwrap();
        assert_eq!(words[catalog.plural.form(1)], "מילה אחת");
        for n in [0, 2] {
            assert_eq!(words[catalog.plural.form(n)], "{n} מילים", "{n}");
        }
        // Pages and the sheets of Tables have words of their own.
        assert_eq!(lookup(Some(catalog), "Page").unwrap()[0], "עמוד");
        assert_eq!(lookup(Some(catalog), "Sheet").unwrap()[0], "גיליון");
    }

    #[test]
    fn gnm_09_croatian_is_built_in() {
        let catalog = choose(&["hr_HR.UTF-8", "hr_HR", "hr", "C"]).expect("hr");
        assert_eq!(catalog.language, "hr");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Spremi");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "Poniš_ti: {action}"
        );
        // A full stop between thousands.
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "."
        );
        // Three forms: 1 and 21 znak, 2 to 4 znaka, 0, 5 and 11 znakova.
        let characters = lookup(Some(catalog), "{n} character").unwrap();
        for (n, text) in [
            (1, "{n} znak"),
            (21, "{n} znak"),
            (2, "{n} znaka"),
            (4, "{n} znaka"),
            (0, "{n} znakova"),
            (5, "{n} znakova"),
            (11, "{n} znakova"),
        ] {
            assert_eq!(characters[catalog.plural.form(n)], text, "{n}");
        }
        // Pages and the sheets of Tables have words of their own.
        assert_eq!(lookup(Some(catalog), "Page").unwrap()[0], "Stranica");
        assert_eq!(lookup(Some(catalog), "Sheet").unwrap()[0], "List");
    }

    #[test]
    fn gnm_09_columns_of_a_table_and_stop_of_a_recording_have_contexts() {
        // Lithuanian names the columns of a page and of a table apart.
        let lt = choose(&["lt"]).expect("lt");
        assert_eq!(lookup(Some(lt), "Columns").unwrap()[0], "Skiltys");
        assert_eq!(
            lookup(Some(lt), "table\u{4}Columns").unwrap()[0],
            "Stulpeliai"
        );
        // The end of a movie, and the button that stops a recording.
        let pt = choose(&["pt_BR"]).expect("pt_BR");
        assert_eq!(lookup(Some(pt), "Stop").unwrap()[0], "Fim");
        assert_eq!(lookup(Some(pt), "recording\u{4}Stop").unwrap()[0], "Parar");
    }

    #[test]
    fn gnm_09_slovenian_is_built_in() {
        let catalog = choose(&["sl_SI.UTF-8", "sl_SI", "sl", "C"]).expect("sl");
        assert_eq!(catalog.language, "sl");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Shrani");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "_Razveljavi: {action}"
        );
        // A dot between thousands.
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "."
        );
        // Four forms, by the last two digits: 1 and 101 beseda, 2 besedi,
        // 3 and 4 besede, the rest besed.
        let words = lookup(Some(catalog), "{n} word").unwrap();
        for (n, text) in [
            (1, "{n} beseda"),
            (101, "{n} beseda"),
            (2, "{n} besedi"),
            (102, "{n} besedi"),
            (3, "{n} besede"),
            (4, "{n} besede"),
            (0, "{n} besed"),
            (5, "{n} besed"),
            (11, "{n} besed"),
            (21, "{n} besed"),
        ] {
            assert_eq!(words[catalog.plural.form(n)], text, "{n}");
        }
        // Pages and the sheets of Tables have words of their own.
        assert_eq!(lookup(Some(catalog), "Page").unwrap()[0], "Stran");
        assert_eq!(lookup(Some(catalog), "Sheet").unwrap()[0], "List");
    }

    #[test]
    fn gnm_09_occitan_is_built_in() {
        let catalog = choose(&["oc_FR.UTF-8", "oc_FR", "oc", "C"]).expect("oc");
        assert_eq!(catalog.language, "oc");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Enregistrar");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "An_ullar {action}"
        );
        // A narrow no-break space between thousands, as in French.
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "\u{202f}"
        );
        // Two forms, where 0 takes the singular: 0 and 1 pagina, 2 paginas.
        let pages = lookup(Some(catalog), "{n} page").unwrap();
        for (n, text) in [
            (0, "{n} pagina"),
            (1, "{n} pagina"),
            (2, "{n} paginas"),
            (21, "{n} paginas"),
        ] {
            assert_eq!(pages[catalog.plural.form(n)], text, "{n}");
        }
        // Pages and the sheets of Tables have words of their own.
        assert_eq!(lookup(Some(catalog), "Page").unwrap()[0], "Pagina");
        assert_eq!(lookup(Some(catalog), "Sheet").unwrap()[0], "Fuèlh");
    }

    #[test]
    fn gnm_09_norwegian_nynorsk_is_built_in() {
        let catalog = choose(&["nn_NO.UTF-8", "nn_NO", "nn", "C"]).expect("nn");
        assert_eq!(catalog.language, "nn");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Lagra");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "A_ngra {action}"
        );
        // A no-break space between thousands.
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "\u{a0}"
        );
        // Two forms: 1 side, 0, 2 and 21 sider.
        let pages = lookup(Some(catalog), "{n} page").unwrap();
        for (n, text) in [
            (1, "{n} side"),
            (0, "{n} sider"),
            (2, "{n} sider"),
            (21, "{n} sider"),
        ] {
            assert_eq!(pages[catalog.plural.form(n)], text, "{n}");
        }
        // Pages and the sheets of Tables have words of their own.
        assert_eq!(lookup(Some(catalog), "Page").unwrap()[0], "Side");
        assert_eq!(lookup(Some(catalog), "Sheet").unwrap()[0], "Ark");
    }

    #[test]
    fn gnm_09_norwegian_bokmal_is_built_in() {
        let catalog = choose(&["nb_NO.UTF-8", "nb_NO", "nb", "C"]).expect("nb");
        assert_eq!(catalog.language, "nb");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Lagre");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "A_ngre {action}"
        );
        // A no-break space between thousands.
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "\u{a0}"
        );
        // Two forms: 1 side, 0, 2 and 21 sider.
        let pages = lookup(Some(catalog), "{n} page").unwrap();
        for (n, text) in [
            (1, "{n} side"),
            (0, "{n} sider"),
            (2, "{n} sider"),
            (21, "{n} sider"),
        ] {
            assert_eq!(pages[catalog.plural.form(n)], text, "{n}");
        }
        // Pages and the sheets of Tables have words of their own.
        assert_eq!(lookup(Some(catalog), "Page").unwrap()[0], "Side");
        assert_eq!(lookup(Some(catalog), "Sheet").unwrap()[0], "Ark");
    }

    #[test]
    fn gnm_09_latvian_is_built_in() {
        let catalog = choose(&["lv_LV.UTF-8", "lv_LV", "lv", "C"]).expect("lv");
        assert_eq!(catalog.language, "lv");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Saglabāt");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "Atsa_ukt: {action}"
        );
        // A no-break space between thousands.
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "\u{a0}"
        );
        // Three forms: 1 and 21 rakstzīme, 2, 10, 11 and 22 rakstzīmes,
        // and 0 rakstzīmju.
        let characters = lookup(Some(catalog), "{n} character").unwrap();
        for (n, text) in [
            (1, "{n} rakstzīme"),
            (21, "{n} rakstzīme"),
            (2, "{n} rakstzīmes"),
            (10, "{n} rakstzīmes"),
            (11, "{n} rakstzīmes"),
            (22, "{n} rakstzīmes"),
            (0, "{n} rakstzīmju"),
        ] {
            assert_eq!(characters[catalog.plural.form(n)], text, "{n}");
        }
        // Pages and the sheets of Tables have words of their own.
        assert_eq!(lookup(Some(catalog), "Page").unwrap()[0], "Lappuse");
        assert_eq!(lookup(Some(catalog), "Sheet").unwrap()[0], "Lapa");
    }

    #[test]
    fn gnm_09_lithuanian_is_built_in() {
        let catalog = choose(&["lt_LT.UTF-8", "lt_LT", "lt", "C"]).expect("lt");
        assert_eq!(catalog.language, "lt");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "Į_rašyti");
        assert_eq!(
            lookup(Some(catalog), "_Undo {action}").unwrap()[0],
            "Atša_ukti: {action}"
        );
        // A no-break space between thousands.
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "\u{a0}"
        );
        // Three forms: 1 and 21 simbolis, 2 to 9 simboliai, 0, 10 to 20
        // and 30 simbolių.
        let characters = lookup(Some(catalog), "{n} character").unwrap();
        for (n, text) in [
            (1, "{n} simbolis"),
            (21, "{n} simbolis"),
            (2, "{n} simboliai"),
            (9, "{n} simboliai"),
            (22, "{n} simboliai"),
            (0, "{n} simbolių"),
            (10, "{n} simbolių"),
            (11, "{n} simbolių"),
            (30, "{n} simbolių"),
        ] {
            assert_eq!(characters[catalog.plural.form(n)], text, "{n}");
        }
        // Pages and the sheets of Tables have words of their own.
        assert_eq!(lookup(Some(catalog), "Page").unwrap()[0], "Puslapis");
        assert_eq!(lookup(Some(catalog), "Sheet").unwrap()[0], "Lapas");
    }

    #[test]
    fn gnm_09_persian_is_built_in() {
        let catalog = choose(&["fa_IR.UTF-8", "fa_IR", "fa", "C"]).expect("fa");
        assert_eq!(catalog.language, "fa");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "ذخیره (_S)");
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            ","
        );
        // Zero takes the form of one, as CLDR has it for Persian.
        let words = lookup(Some(catalog), "{n} word").unwrap();
        for n in [0, 1, 2, 21] {
            assert_eq!(words[catalog.plural.form(n)], "{n} واژه");
        }
        assert_eq!(catalog.plural.form(0), catalog.plural.form(1));
        assert_ne!(catalog.plural.form(2), catalog.plural.form(1));
    }

    #[test]
    fn gnm_09_the_outline_view_is_named_as_a_view() {
        // The outline view, which a screen reader names, is not the
        // outline of letters of Format, which shares its English word;
        // English of other places shares it as well.
        for language in languages().into_iter().filter(|l| !l.starts_with("en_")) {
            let catalog = choose(&[language]).expect(language);
            let view = lookup(Some(catalog), "outline view\u{4}Outline").expect(language);
            let letters = lookup(Some(catalog), "Outline").expect(language);
            assert_ne!(view, letters, "{language}");
        }
    }

    #[test]
    fn gnm_09_ukrainian_is_built_in() {
        let catalog = choose(&["uk_UA.UTF-8", "uk_UA", "uk", "C"]).expect("uk");
        assert_eq!(catalog.language, "uk");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Зберегти");
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "\u{202f}"
        );
        // Ukrainian has three forms: a number ending in 1 but not 11; one
        // ending in 2 to 4 but not 12 to 14; and every other number.
        let words = lookup(Some(catalog), "{n} word").unwrap();
        let word = |n| words[catalog.plural.form(n)];
        for n in [1, 21, 101] {
            assert_eq!(word(n), "{n} слово", "{n}");
        }
        for n in [2, 3, 22, 104] {
            assert_eq!(word(n), "{n} слова", "{n}");
        }
        for n in [0, 5, 11, 12, 111, 1000] {
            assert_eq!(word(n), "{n} слів", "{n}");
        }
    }

    #[test]
    fn gnm_09_polish_is_built_in() {
        let catalog = choose(&["pl_PL.UTF-8", "pl_PL", "pl", "C"]).expect("pl");
        assert_eq!(catalog.language, "pl");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "Za_pisz");
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "\u{202f}"
        );
        // Polish has three forms: 1; a number ending in 2 to 4, but not
        // in 12 to 14; and every other number.
        let words = lookup(Some(catalog), "{n} word").unwrap();
        let word = |n| words[catalog.plural.form(n)];
        assert_eq!(word(1), "{n} słowo");
        for n in [2, 3, 22, 32, 104, 122] {
            assert_eq!(word(n), "{n} słowa", "{n}");
        }
        for n in [0, 5, 11, 12, 21, 25, 112, 1000] {
            assert_eq!(word(n), "{n} słów", "{n}");
        }
    }

    #[test]
    fn gnm_09_italian_is_built_in() {
        let catalog = choose(&["it_IT.UTF-8", "it_IT", "it", "C"]).expect("it");
        assert_eq!(catalog.language, "it");
        // An underlined letter of the Italian word, as in GNOME.
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "_Salva");
        assert_eq!(
            lookup(Some(catalog), "thousands separator\u{4},").unwrap()[0],
            "."
        );
        let words = lookup(Some(catalog), "{n} word").unwrap();
        assert_eq!(words[catalog.plural.form(1)], "{n} parola");
        for n in [0, 2, 21] {
            assert_eq!(words[catalog.plural.form(n)], "{n} parole");
        }
    }

    #[test]
    fn gnm_09_korean_is_built_in() {
        let catalog = choose(&["ko_KR.UTF-8", "ko_KR", "ko", "C"]).expect("ko");
        assert_eq!(catalog.language, "ko");
        // As in GNOME, the key of English in brackets right after the word.
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "저장(_S)");
        // Korean has one form, for one word and for many.
        let words = lookup(Some(catalog), "{n} word").unwrap();
        for n in [0, 1, 2, 21] {
            assert_eq!(words[catalog.plural.form(n)], "{n}단어");
        }
    }

    #[test]
    fn gnm_09_indonesian_is_built_in() {
        let catalog = choose(&["id_ID.UTF-8", "id_ID", "id", "C"]).expect("id");
        assert_eq!(catalog.language, "id");
        assert_eq!(lookup(Some(catalog), "_Save").unwrap()[0], "Sim_pan");
        // Indonesian has one form, for one word and for many.
        let words = lookup(Some(catalog), "{n} word").unwrap();
        for n in [0, 1, 2, 21] {
            assert_eq!(words[catalog.plural.form(n)], "{n} kata");
        }
    }

    #[test]
    fn gnm_09_plural_rules_of_gettext_are_worked_out() {
        let english = Plural {
            rule: "n != 1",
            forms: 2,
        };
        assert_eq!([0, 1, 2].map(|n| english.form(n)), [1, 0, 1]);
        let french = Plural {
            rule: "(n > 1)",
            forms: 2,
        };
        assert_eq!([0, 1, 2].map(|n| french.form(n)), [0, 0, 1]);
        // Russian, Ukrainian, Serbian and Croatian.
        let slavic = Plural {
            rule: "(n%10==1 && n%100!=11 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2)",
            forms: 3,
        };
        assert_eq!(
            [1, 2, 5, 11, 21, 22, 25, 111, 112].map(|n| slavic.form(n)),
            [0, 1, 2, 2, 0, 1, 2, 2, 2]
        );
        // Slovenian, with four forms.
        let slovenian = Plural {
            rule: "(n%100==1 ? 0 : n%100==2 ? 1 : n%100==3 || n%100==4 ? 2 : 3)",
            forms: 4,
        };
        assert_eq!(
            [1, 2, 3, 5, 101, 102].map(|n| slovenian.form(n)),
            [0, 1, 2, 3, 0, 1]
        );
        // One form, and a rule that gives a form past the last.
        assert_eq!(
            Plural {
                rule: "0",
                forms: 1
            }
            .form(7),
            0
        );
        assert_eq!(
            Plural {
                rule: "n",
                forms: 2
            }
            .form(7),
            1
        );
    }

    #[test]
    fn gnm_09_every_catalog_gives_each_number_a_form_it_has() {
        for catalog in CATALOGS {
            for n in 0..1000 {
                assert!(
                    catalog.plural.form(n) < catalog.plural.forms,
                    "{}",
                    catalog.language
                );
            }
            for (key, translations) in catalog.messages {
                assert!(
                    translations.len() == 1 || translations.len() == catalog.plural.forms,
                    "{}: {key}",
                    catalog.language
                );
            }
        }
    }

    #[test]
    fn the_catalogs_are_sorted_for_the_search() {
        for catalog in CATALOGS {
            assert!(catalog.messages.windows(2).all(|w| w[0].0 < w[1].0));
        }
    }
}
