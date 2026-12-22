// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! W032, W174 and EXP-09: documents of Desk written as EPUB books, with
//! chapters, a table of contents, notes, tables and pictures, reflowable
//! or a page per page.

use std::io::{Cursor, Read, Write};

use desk_filters::{EpubCover, EpubExtras, EpubLayout, EpubOptions, read_odt, write_epub};
use desk_model::{Document, TocLevel};

fn odt(content: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(Cursor::new(&mut bytes));
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        zip.start_file("mimetype", stored).unwrap();
        zip.write_all(b"application/vnd.oasis.opendocument.text")
            .unwrap();
        zip.start_file("content.xml", stored).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
        zip.finish().unwrap();
    }
    bytes
}

const HEAD: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.3">
<office:automatic-styles>
<style:style style:name="B" style:family="text"><style:text-properties fo:font-weight="bold" fo:color="#c00000"/></style:style>
<text:list-style style:name="L1">
<text:list-level-style-number text:level="1" style:num-suffix="." style:num-format="1">
<style:list-level-properties text:list-level-position-and-space-mode="label-alignment">
<style:list-level-label-alignment text:label-followed-by="listtab" fo:text-indent="-0.25in" fo:margin-left="0.5in"/>
</style:list-level-properties>
</text:list-level-style-number>
</text:list-style>
</office:automatic-styles>
<office:body><office:text>"##;
const TAIL: &str = "</office:text></office:body></office:document-content>";

/// The files of a package, by name, in their order.
fn files(bytes: &[u8]) -> Vec<(String, Vec<u8>, bool)> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        let stored = file.compression() == zip::CompressionMethod::Stored;
        out.push((file.name().unwrap().to_string(), data, stored));
    }
    out
}

fn text<'a>(files: &'a [(String, Vec<u8>, bool)], name: &str) -> &'a str {
    std::str::from_utf8(
        &files
            .iter()
            .find(|(n, _, _)| n == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .1,
    )
    .unwrap()
}

/// Reads every XML file to its end, which fails when one is not well
/// formed.
fn well_formed(files: &[(String, Vec<u8>, bool)]) {
    for (name, data, _) in files {
        if !(name.ends_with(".xml") || name.ends_with(".xhtml") || name.ends_with(".opf")) {
            continue;
        }
        let xml = std::str::from_utf8(data).unwrap();
        let mut reader = quick_xml::Reader::from_str(xml);
        let mut depth = 0i32;
        loop {
            match reader.read_event() {
                Ok(quick_xml::events::Event::Eof) => break,
                Ok(quick_xml::events::Event::Start(_)) => depth += 1,
                Ok(quick_xml::events::Event::End(_)) => depth -= 1,
                Ok(_) => {}
                Err(error) => panic!("{name}: {error}\n{xml}"),
            }
        }
        assert_eq!(depth, 0, "{name}\n{xml}");
    }
}

/// A document with two headings that its tables of contents list.
fn book() -> Document {
    let content = format!(
        r##"{HEAD}<text:h text:outline-level="1">One</text:h>
<text:p>Body <text:span text:style-name="B">bold</text:span> &amp; more<text:note text:id="ftn1" text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body><text:p>The note</text:p></text:note-body></text:note>.</text:p>
<text:list text:style-name="L1"><text:list-item><text:p>first</text:p></text:list-item><text:list-item><text:p>second</text:p></text:list-item></text:list>
<text:h text:outline-level="2">One and a half</text:h>
<text:p>Go to <text:a xlink:href="#later">later</text:a>.</text:p>
<table:table table:name="T"><table:table-column table:number-columns-repeated="2"/><table:table-row><table:table-cell table:number-columns-spanned="2"><text:p>Both</text:p></table:table-cell><table:covered-table-cell/></table:table-row><table:table-row><table:table-cell><text:p>A &lt;</text:p></table:table-cell><table:table-cell><text:p>B</text:p></table:table-cell></table:table-row></table:table>
<text:h text:outline-level="1">Two</text:h>
<text:p><text:bookmark-start text:name="later"/>Here<text:bookmark-end text:name="later"/> at last.</text:p>{TAIL}"##
    );
    let mut document = read_odt(&odt(&content)).unwrap();
    let (one, two) = (document.new_id(), document.new_id());
    for (id, name, size) in [(one, "Heading 1", 20), (two, "Heading 2", 16)] {
        let mut style = desk_model::ParagraphStyle::new(id, name);
        style.character.font_size = Some(desk_model::Length::from_points(size));
        document.put_style(style).unwrap();
    }
    let headings: Vec<(desk_model::NodeId, desk_model::StyleId)> = document
        .body()
        .iter()
        .filter_map(|p| match p.text().as_str() {
            "One" | "Two" => Some((p.id(), one)),
            "One and a half" => Some((p.id(), two)),
            _ => None,
        })
        .collect();
    document
        .transact("Headings", |edit| {
            for (i, style) in &headings {
                let at = desk_model::Position::new(*i, 0);
                edit.set_paragraph_style(at, at, *style)?;
            }
            Ok(())
        })
        .unwrap();
    let mut settings = document.text_settings().clone();
    settings.toc.levels = vec![
        TocLevel {
            style: one,
            entry: one,
            page_number: true,
        },
        TocLevel {
            style: two,
            entry: two,
            page_number: true,
        },
    ];
    document
        .transact("Contents", |edit| edit.set_text_settings(settings.clone()))
        .unwrap();
    document
}

#[test]
fn exp_09_a_reflowable_book_has_chapters_contents_and_notes() {
    let document = book();
    let options = EpubOptions {
        title: "A <book>".to_owned(),
        author: "Ana Lima".to_owned(),
        category: "Fiction".to_owned(),
        language: "pt-BR".to_owned(),
        use_toc: true,
        ..EpubOptions::default()
    };
    let bytes = write_epub(&document, &options, &EpubExtras::default()).unwrap();
    let files = files(&bytes);
    // The mimetype first and stored, as EPUB asks.
    assert_eq!(files[0].0, "mimetype");
    assert!(files[0].2);
    assert_eq!(files[0].1, b"application/epub+zip");
    well_formed(&files);
    assert!(text(&files, "META-INF/container.xml").contains("OEBPS/content.opf"));
    let opf = text(&files, "OEBPS/content.opf");
    for wanted in [
        "<dc:title>A &lt;book&gt;</dc:title>",
        "<dc:creator>Ana Lima</dc:creator>",
        "<dc:language>pt-BR</dc:language>",
        "<dc:subject>Fiction</dc:subject>",
        "dcterms:modified",
        "properties=\"nav\"",
    ] {
        assert!(opf.contains(wanted), "{wanted}\n{opf}");
    }
    assert!(!opf.contains("pre-paginated"));
    // A chapter for each heading of the first level.
    let one = text(&files, "OEBPS/text/chapter1.xhtml");
    let two = text(&files, "OEBPS/text/chapter2.xhtml");
    assert!(
        files
            .iter()
            .all(|(n, _, _)| n != "OEBPS/text/chapter3.xhtml")
    );
    assert!(one.contains("<h1") && one.contains(">One</h1>"), "{one}");
    assert!(one.contains("<h2") && one.contains("One and a half</h2>"));
    assert!(two.contains(">Two</h1>"));
    // The text, with its formatting, its list and its note.
    assert!(
        one.contains("Body <span style=\"font-weight:700;color:#c00000;\">bold</span> &amp; more"),
        "{one}"
    );
    assert!(one.contains("<span class=\"label\">1.</span>first"));
    assert!(one.contains("<span class=\"label\">2.</span>second"));
    assert!(one.contains("epub:type=\"noteref\""));
    assert!(one.contains("epub:type=\"footnote\"") && one.contains("The note"));
    // The table, with its merged cell and escaped text, after its
    // paragraph: XHTML holds no table inside a paragraph.
    assert!(one.contains("colspan=\"2\""));
    assert!(
        one.contains("</p>\n<table>") && !one.contains("><table>"),
        "{one}"
    );
    assert!(one.contains("A &lt;</td>"));
    // A link to a bookmark of the other chapter.
    assert!(one.contains("href=\"chapter2.xhtml#b-later\""), "{one}");
    assert!(two.contains("id=\"b-later\""));
    // The contents, nested by level.
    let nav = text(&files, "OEBPS/nav.xhtml");
    let at = |s: &str| nav.find(s).unwrap_or_else(|| panic!("{s}\n{nav}"));
    // The heading of the second level in a list inside the first.
    assert!(nav.contains(">One</a>\n<ol>\n<li>"), "{nav}");
    assert!(at("One and a half") < at(">Two</a>"));
    assert!(nav.contains("text/chapter2.xhtml#p"));
}

#[test]
fn exp_09_contents_of_chapters_a_cover_and_fonts() {
    let document = book();
    let png = {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, 2, 2);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&[255; 12])
            .unwrap();
        out
    };
    let options = EpubOptions {
        cover: EpubCover::Image(png.clone()),
        embed_fonts: true,
        use_toc: false,
        ..EpubOptions::default()
    };
    let font = |_: &str, _: u16, _: bool| Some(b"\x00\x01\x00\x00 a font".to_vec());
    let extras = EpubExtras {
        font: &font,
        ..EpubExtras::default()
    };
    let files = files(&write_epub(&document, &options, &extras).unwrap());
    well_formed(&files);
    let opf = text(&files, "OEBPS/content.opf");
    assert!(opf.contains("properties=\"cover-image\""), "{opf}");
    assert!(opf.contains("font/ttf"));
    // The cover is read first.
    let spine = &opf[opf.find("<spine>").unwrap()..];
    let cover_item = opf
        .lines()
        .find(|l| l.contains("text/cover.xhtml"))
        .and_then(|l| l.split('"').nth(1))
        .unwrap();
    assert!(
        spine.lines().nth(1).unwrap().contains(cover_item),
        "{spine}"
    );
    let css = text(&files, "OEBPS/css/style.css");
    assert!(css.contains("@font-face"), "{css}");
    // The same file for the bold and the regular goes in once.
    assert!(css.matches("@font-face").count() > 1, "{css}");
    assert_eq!(
        files
            .iter()
            .filter(|(n, _, _)| n.contains("/fonts/"))
            .count(),
        1
    );
    // Without the styles of the table of contents, the chapters.
    let nav = text(&files, "OEBPS/nav.xhtml");
    assert_eq!(nav.matches("<li>").count(), 2, "{nav}");
    assert!(nav.contains("text/chapter2.xhtml\">Two"));
    // The title of the document stands for one not given.
    assert!(opf.contains("<dc:title>"));
}

#[test]
fn exp_09_changes_are_accepted_and_comments_left_out() {
    let content = format!(
        r#"{HEAD}<text:tracked-changes>
<text:changed-region text:id="i"><text:insertion><office:change-info><dc:creator>Ana</dc:creator><dc:date>2026-11-24T13:00:00</dc:date></office:change-info></text:insertion></text:changed-region>
<text:changed-region text:id="d"><text:deletion><office:change-info><dc:creator>Bo</dc:creator><dc:date>2026-11-24T13:05:00</dc:date></office:change-info><text:p>old</text:p></text:deletion></text:changed-region>
</text:tracked-changes>
<text:p>Keep <text:change-start text:change-id="i"/>new<text:change-end text:change-id="i"/> <text:change text:change-id="d"/>text.</text:p>
<text:p>Hello <office:annotation office:name="c0"><dc:creator>Ana Lima</dc:creator><text:p>Secret remark</text:p></office:annotation>world<office:annotation-end office:name="c0"/>.</text:p>{TAIL}"#
    );
    let document = read_odt(&odt(&content)).unwrap();
    let files =
        files(&write_epub(&document, &EpubOptions::default(), &EpubExtras::default()).unwrap());
    well_formed(&files);
    let chapter = text(&files, "OEBPS/text/chapter1.xhtml");
    assert!(chapter.contains("Keep new text."), "{chapter}");
    assert!(!chapter.contains("old"));
    assert!(chapter.contains("Hello world."));
    assert!(!chapter.contains("Secret"));
}

#[test]
fn exp_09_a_fixed_layout_book_has_a_page_for_each_page() {
    let document = book();
    let svg = |n: u32| {
        format!(r#"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" width="595pt" height="842pt"><text>{n}</text></svg>"#)
            .into_bytes()
    };
    let pages = vec![svg(1), svg(2), svg(3)];
    let starts: Vec<_> = document.body().iter().map(|p| p.id()).take(3).collect();
    let extras = EpubExtras {
        pages: &pages,
        page_starts: &starts,
        ..EpubExtras::default()
    };
    let options = EpubOptions {
        layout: EpubLayout::Fixed,
        cover: EpubCover::FirstPage,
        use_toc: true,
        ..EpubOptions::default()
    };
    let files = files(&write_epub(&document, &options, &extras).unwrap());
    well_formed(&files);
    let opf = text(&files, "OEBPS/content.opf");
    assert!(opf.contains("<meta property=\"rendition:layout\">pre-paginated</meta>"));
    assert!(opf.contains("prefix=\"rendition:"));
    assert!(opf.contains("<meta property=\"rendition:spread\">none</meta>"));
    // The first page is the cover, and the book goes on from the second.
    assert!(files.iter().any(|(n, _, _)| n == "OEBPS/images/cover.svg"));
    assert!(files.iter().all(|(n, _, _)| n != "OEBPS/text/page1.xhtml"));
    let page = text(&files, "OEBPS/text/page2.xhtml");
    assert!(page.contains("width=595, height=842"), "{page}");
    assert!(page.contains("../images/page2.svg"));
    assert!(files.iter().any(|(n, _, _)| n == "OEBPS/text/page3.xhtml"));
}

#[test]
fn exp_09_pictures_links_around_notes_and_bookmarks_of_one_id() {
    let content = format!(
        r##"{HEAD}<text:p>A <draw:rect text:anchor-type="as-char" svg:width="1in" svg:height="0.5in"/> shape.</text:p>
<text:p><text:a xlink:href="https://example.com/">linked<text:note text:id="ftn1" text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body><text:p>Inside</text:p></text:note-body></text:note> text</text:a></text:p>
<text:p><text:bookmark-start text:name="a b"/>One<text:bookmark-end text:name="a b"/> <text:bookmark-start text:name="a_b"/>two<text:bookmark-end text:name="a_b"/> <text:a xlink:href="#a b">first</text:a> <text:a xlink:href="#a_b">second</text:a></text:p>{TAIL}"##
    );
    let document = read_odt(&odt(&content)).unwrap();
    let png = vec![0x89, b'P', b'N', b'G', 0, 1, 2, 3];
    let picture = |_| Some(png.clone());
    let extras = EpubExtras {
        picture: &picture,
        ..EpubExtras::default()
    };
    let files = files(&write_epub(&document, &EpubOptions::default(), &extras).unwrap());
    well_formed(&files);
    let one = text(&files, "OEBPS/text/chapter1.xhtml");
    // The picture is beside the chapters, a folder up.
    assert!(one.contains("<img src=\"../images/image1.png\""), "{one}");
    assert!(files.iter().any(|(n, _, _)| n == "OEBPS/images/image1.png"));
    // The mark of the note is not inside the link.
    let link = one.find("href=\"https://example.com/\"").unwrap();
    let mark = one.find("epub:type=\"noteref\"").unwrap();
    let closed = one[link..].find("</a>").unwrap() + link;
    assert!(closed < mark, "{one}");
    assert!(one.contains("text</a>"), "{one}");
    // Two names of one id get two ids, and the links go to each.
    assert!(
        one.contains("id=\"b-a_b\"") && one.contains("id=\"b-a_b-2\""),
        "{one}"
    );
    assert!(one.contains("href=\"#b-a_b\">first") && one.contains("href=\"#b-a_b-2\">second"));
}

#[test]
fn exp_09_fixed_pages_keep_their_size_and_headings_their_page() {
    let document = book();
    let body: Vec<_> = document.body().iter().map(|p| p.id()).collect();
    let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec();
    let pages = vec![svg.clone(), svg.clone(), svg.clone(), svg];
    // The heading "Two" (the seventh paragraph) starts on the second page
    // and fills the third.
    let two = document
        .body()
        .iter()
        .position(|p| p.text() == "Two")
        .unwrap();
    let starts = [body[0], body[two], body[two], body[body.len() - 1]];
    let sizes = [
        (595.0, 842.0),
        (595.0, 842.0),
        (842.0, 595.0),
        (595.0, 842.0),
    ];
    let extras = EpubExtras {
        pages: &pages,
        page_starts: &starts,
        page_sizes: &sizes,
        ..EpubExtras::default()
    };
    let options = EpubOptions {
        layout: EpubLayout::Fixed,
        two_pages: true,
        use_toc: true,
        ..EpubOptions::default()
    };
    let files = files(&write_epub(&document, &options, &extras).unwrap());
    // The pages show two by two, as View As asks (PS-1971).
    assert!(
        text(&files, "OEBPS/content.opf")
            .contains("<meta property=\"rendition:spread\">both</meta>")
    );
    let third = text(&files, "OEBPS/text/page3.xhtml");
    assert!(third.contains("width=842, height=595"), "{third}");
    assert!(text(&files, "OEBPS/text/page1.xhtml").contains("width=595, height=842"));
    let nav = text(&files, "OEBPS/nav.xhtml");
    assert!(nav.contains("page2.xhtml\">Two"), "{nav}");
}
