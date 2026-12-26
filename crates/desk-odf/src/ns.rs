// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! XML namespaces used in ODF documents.

/// Namespace URI of the `desk:` extensions to ODF.
///
/// Every document that Desk saves with extensions carries this URI, so it
/// must not change. An incompatible revision of the extensions gets a new
/// URI instead.
pub const DESK: &str = "https://brahm.com.br/ns/desk/1.0";

/// `office:`.
pub const OFFICE: &str = "urn:oasis:names:tc:opendocument:xmlns:office:1.0";
/// `style:`.
pub const STYLE: &str = "urn:oasis:names:tc:opendocument:xmlns:style:1.0";
/// `text:`.
pub const TEXT: &str = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";
/// `fo:`.
pub const FO: &str = "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0";
/// `svg:`.
pub const SVG: &str = "urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0";
/// `meta:`.
pub const META: &str = "urn:oasis:names:tc:opendocument:xmlns:meta:1.0";
/// `dc:`.
pub const DC: &str = "http://purl.org/dc/elements/1.1/";
/// `manifest:`.
pub const MANIFEST: &str = "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0";
/// `table:`.
pub const TABLE: &str = "urn:oasis:names:tc:opendocument:xmlns:table:1.0";
/// `number:`, of the data styles of cells.
pub const NUMBER: &str = "urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0";
/// `draw:`.
pub const DRAW: &str = "urn:oasis:names:tc:opendocument:xmlns:drawing:1.0";
/// `presentation:`, of the slides of a presentation.
pub const PRESENTATION: &str = "urn:oasis:names:tc:opendocument:xmlns:presentation:1.0";
/// `script`: the names of the events that a listener answers.
pub const SCRIPT: &str = "urn:oasis:names:tc:opendocument:xmlns:script:1.0";
/// `dom`: the events themselves, as `dom:click`.
pub const DOM: &str = "http://www.w3.org/2001/xml-events";
/// `config:`, in `settings.xml`.
pub const CONFIG: &str = "urn:oasis:names:tc:opendocument:xmlns:config:1.0";

/// `loext:`, the extensions of LibreOffice, as the blur of a shadow.
pub const LOEXT: &str = "urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0";

/// `officeooo:`, the extensions of OpenOffice and LibreOffice, as the
/// comments of a slide.
pub const OFFICEOOO: &str = "http://openoffice.org/2009/office";

/// `drawooo:`, the extensions of OpenOffice and LibreOffice to the objects, as
/// whether one shows.
pub const DRAWOOO: &str = "http://openoffice.org/2010/draw";

/// `of:`, the prefix of the formulas of OpenFormula. It is in the values of
/// attributes and names none, and a file that does not say what it stands
/// for has only errors in the formulas that LibreOffice reads.
pub const OF: &str = "urn:oasis:names:tc:opendocument:xmlns:of:1.2";

/// `xlink:`, for the links to pictures in the package.
pub const XLINK: &str = "http://www.w3.org/1999/xlink";

/// `xml:`, for `xml:id`.
pub const XML: &str = "http://www.w3.org/XML/1998/namespace";

/// `chart:`, for the charts of embedded objects.
pub const CHART: &str = "urn:oasis:names:tc:opendocument:xmlns:chart:1.0";

/// `calcext:`, the extensions of LibreOffice Calc, as the type of a
/// value that a formula gives.
pub const CALCEXT: &str = "urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0";
