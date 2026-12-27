// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! A small XML tree for reading the parts of a package, with each name as
//! the usual prefix of its namespace and its local name, as `w:p`, so that
//! a file that binds other prefixes reads the same. The Strict namespaces
//! of ECMA-376 are taken as the Transitional ones. Comments, processing
//! instructions and the document type are dropped, and entities are
//! never expanded beyond the five predefined ones and character
//! references.

use quick_xml::events::Event;
use quick_xml::name::ResolveResult;
use quick_xml::{NsReader, XmlVersion};

use crate::error::OoxmlError;

/// How deep elements may nest before a part is refused, so that a hostile
/// file cannot exhaust the stack of the reader.
const MAX_DEPTH: usize = 256;

/// The namespaces the reader knows, with the prefix it gives them.
const PREFIXES: &[(&str, &str)] = &[
    (
        "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
        "w",
    ),
    ("http://purl.oclc.org/ooxml/wordprocessingml/main", "w"),
    (
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
        "r",
    ),
    (
        "http://purl.oclc.org/ooxml/officeDocument/relationships",
        "r",
    ),
    (
        "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing",
        "wp",
    ),
    (
        "http://purl.oclc.org/ooxml/drawingml/wordprocessingDrawing",
        "wp",
    ),
    ("http://schemas.openxmlformats.org/drawingml/2006/main", "a"),
    ("http://purl.oclc.org/ooxml/drawingml/main", "a"),
    (
        "http://schemas.openxmlformats.org/drawingml/2006/picture",
        "pic",
    ),
    ("http://purl.oclc.org/ooxml/drawingml/picture", "pic"),
    (
        "http://schemas.openxmlformats.org/drawingml/2006/chart",
        "c",
    ),
    ("http://purl.oclc.org/ooxml/drawingml/chart", "c"),
    (
        "http://schemas.openxmlformats.org/markup-compatibility/2006",
        "mc",
    ),
    (
        "http://schemas.microsoft.com/office/word/2010/wordml",
        "w14",
    ),
    (
        "http://schemas.microsoft.com/office/word/2012/wordml",
        "w15",
    ),
    (
        "http://schemas.microsoft.com/office/word/2010/wordprocessingShape",
        "wps",
    ),
    (
        "http://schemas.openxmlformats.org/package/2006/relationships",
        "rel",
    ),
    (
        "http://schemas.openxmlformats.org/package/2006/metadata/core-properties",
        "cp",
    ),
    ("http://purl.org/dc/elements/1.1/", "dc"),
    ("http://www.w3.org/XML/1998/namespace", "xml"),
    ("urn:schemas-microsoft-com:vml", "v"),
];

/// A node of the tree.
#[derive(Clone, Debug)]
pub(crate) enum Node {
    Element(Element),
    Text(String),
}

/// An element.
#[derive(Clone, Debug)]
pub(crate) struct Element {
    /// The name, as `w:p`; one of a namespace the reader does not know
    /// has `?` for its prefix, and one of none has no prefix.
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

impl Element {
    /// Whether it has a name.
    pub fn is(&self, name: &str) -> bool {
        self.name == name
    }

    /// The value of an attribute.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, value)| value.as_str())
    }

    /// The child elements.
    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            Node::Text(_) => None,
        })
    }

    /// The first child element with a name.
    pub fn child(&self, name: &str) -> Option<&Element> {
        self.elements().find(|e| e.is(name))
    }

    /// The child elements with a name.
    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.elements().filter(move |e| e.is(name))
    }

    /// The element with the names of DrawingML in place of those that Word
    /// gives to the same things for its text: `a:solidFill` for
    /// `w14:solidFill`, and `val` for `w14:val`. Word says how clear a color is
    /// where DrawingML says how opaque.
    pub fn as_drawing(&self) -> Self {
        if self.name == "w14:alpha" {
            let clear = self.attr("w14:val").and_then(|clear| clear.parse().ok());
            let opaque = 100_000_u32.saturating_sub(clear.unwrap_or(0));
            return Self {
                name: "a:alpha".to_owned(),
                attrs: vec![("val".to_owned(), opaque.to_string())],
                children: Vec::new(),
            };
        }
        let name = |name: &str, prefix: &str| match name.strip_prefix("w14:") {
            Some(local) => format!("{prefix}{local}"),
            None => name.to_owned(),
        };
        Self {
            name: name(&self.name, "a:"),
            attrs: (self.attrs.iter())
                .map(|(attr, value)| (name(attr, ""), value.clone()))
                .collect(),
            children: (self.elements())
                .map(|child| Node::Element(child.as_drawing()))
                .collect(),
        }
    }

    /// `w:val` of a child, as Word writes most properties.
    pub fn val(&self, name: &str) -> Option<&str> {
        self.child(name).and_then(|c| c.attr("w:val"))
    }

    /// All the text inside, in document order.
    pub fn text(&self) -> String {
        let mut out = String::new();
        self.collect_text(&mut out);
        out
    }

    fn collect_text(&self, out: &mut String) {
        for node in &self.children {
            match node {
                Node::Text(text) => out.push_str(text),
                Node::Element(element) => element.collect_text(out),
            }
        }
    }
}

fn prefixed(result: ResolveResult<'_>, local: &str) -> String {
    match result {
        ResolveResult::Bound(ns) => {
            let uri = ns.0;
            match PREFIXES.iter().find(|(u, _)| *u == uri) {
                Some((_, prefix)) => format!("{prefix}:{local}"),
                None => format!("?:{local}"),
            }
        }
        ResolveResult::Unbound => local.to_owned(),
        ResolveResult::Unknown(_) => format!("?:{local}"),
    }
}

fn predefined(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        _ => return None,
    })
}

/// Whether XML 1.0 allows a character in a document.
fn allowed(c: char) -> bool {
    !matches!(
        c,
        '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}'
    )
}

fn allowed_only(text: &str) -> String {
    text.chars().filter(|&c| allowed(c)).collect()
}

fn malformed(what: &str) -> OoxmlError {
    OoxmlError::Malformed(what.to_owned())
}

/// Parses a part into its root element.
pub(crate) fn parse(source: &str) -> Result<Element, OoxmlError> {
    let mut reader = NsReader::from_str(source);
    let mut stack: Vec<Element> = Vec::new();
    let mut root = None;
    loop {
        let (ns, event) = reader
            .read_resolved_event()
            .map_err(|e| OoxmlError::Malformed(e.to_string()))?;
        let empty = matches!(event, Event::Empty(_));
        match event {
            Event::Start(start) | Event::Empty(start) => {
                if stack.len() >= MAX_DEPTH {
                    return Err(malformed("elements nest too deep"));
                }
                let name = prefixed(ns, start.local_name().as_ref());
                let mut attrs = Vec::new();
                for attr in start.attributes() {
                    let attr = attr.map_err(|e| OoxmlError::Malformed(e.to_string()))?;
                    if attr.key.as_namespace_binding().is_some() {
                        continue;
                    }
                    let (attr_ns, attr_local) = reader.resolver_mut().resolve_attribute(attr.key);
                    let key = prefixed(attr_ns, attr_local.as_ref());
                    let value = attr
                        .normalized_value(XmlVersion::Explicit1_0)
                        .map_err(|e| OoxmlError::Malformed(e.to_string()))?;
                    attrs.push((key, allowed_only(&value)));
                }
                let element = Element {
                    name,
                    attrs,
                    children: Vec::new(),
                };
                if empty {
                    close(&mut stack, &mut root, element);
                } else {
                    stack.push(element);
                }
            }
            Event::End(_) => {
                let element = stack.pop().ok_or_else(|| malformed("unbalanced end tag"))?;
                close(&mut stack, &mut root, element);
            }
            Event::Text(text) => push_text(&mut stack, &allowed_only(&text.xml10_content())),
            Event::CData(data) => {
                push_text(&mut stack, &allowed_only(data.as_ref()));
            }
            Event::GeneralRef(reference) => {
                let c = if reference.is_char_ref() {
                    reference
                        .resolve_char_ref()
                        .map_err(|e| OoxmlError::Malformed(e.to_string()))?
                } else {
                    predefined(&reference.xml10_content())
                };
                let c = c.ok_or_else(|| malformed("unknown entity"))?;
                if allowed(c) {
                    push_text(&mut stack, c.encode_utf8(&mut [0; 4]));
                }
            }
            Event::Eof => break,
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) | Event::DocType(_) => {}
        }
    }
    if !stack.is_empty() {
        return Err(malformed("the part ends inside an element"));
    }
    root.ok_or_else(|| malformed("the part has no root element"))
}

fn close(stack: &mut [Element], root: &mut Option<Element>, element: Element) {
    match stack.last_mut() {
        Some(parent) => parent.children.push(Node::Element(element)),
        None => *root = Some(element),
    }
}

fn push_text(stack: &mut [Element], text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(parent) = stack.last_mut() {
        match parent.children.last_mut() {
            Some(Node::Text(last)) => last.push_str(text),
            _ => parent.children.push(Node::Text(text.to_owned())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_take_the_usual_prefixes() {
        let root = parse(
            "<x:document xmlns:x=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><x:p x:rsid=\"1\" plain=\"2\">a &amp; b</x:p></x:document>",
        )
        .unwrap();
        assert!(root.is("w:document"));
        let p = root.child("w:p").unwrap();
        assert_eq!(p.attr("w:rsid"), Some("1"));
        assert_eq!(p.attr("plain"), Some("2"));
        assert_eq!(p.text(), "a & b");
    }
}
