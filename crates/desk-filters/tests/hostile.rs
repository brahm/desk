// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Files made to make Desk do far more work than their size, found by
//! the security audits of phases SA, C2 and C3.

use std::io::Write;
use std::time::Duration;

const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.3""#;

/// An ODF text document with `styles` in `office:styles` and `body` in
/// its text.
fn odt(styles: &str, body: &str) -> Vec<u8> {
    odt_with("", styles, body)
}

/// An ODF text document with `automatic` styles in its content too.
fn odt_with(automatic: &str, styles: &str, body: &str) -> Vec<u8> {
    package(automatic, styles, "", body, &[])
}

/// An ODF text document with `masters`, its master pages, and with `files`
/// in its package.
fn package(
    automatic: &str,
    styles: &str,
    masters: &str,
    body: &str,
    files: &[(String, &[u8])],
) -> Vec<u8> {
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-styles {NS}><office:styles>{styles}</office:styles><office:master-styles>{masters}</office:master-styles></office:document-styles>"#
    );
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content {NS}><office:automatic-styles>{automatic}</office:automatic-styles><office:body><office:text>{body}</office:text></office:body></office:document-content>"#
    );
    let mut bytes = Vec::new();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/vnd.oasis.opendocument.text")
        .unwrap();
    zip.start_file("styles.xml", stored).unwrap();
    zip.write_all(styles.as_bytes()).unwrap();
    zip.start_file("content.xml", stored).unwrap();
    zip.write_all(content.as_bytes()).unwrap();
    for (name, bytes) in files {
        zip.start_file(name.as_str(), stored).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
    bytes
}

/// A moment, by the time that this thread has worked and not by the clock:
/// on a busy machine the clock counts the work of the others too.
struct Instant(Duration);

impl Instant {
    fn now() -> Self {
        let read = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap();
        let worked = read.split(' ').next().unwrap().parse().unwrap();
        Self(Duration::from_nanos(worked))
    }

    fn elapsed(&self) -> Duration {
        Self::now().0 - self.0
    }
}

/// How long reading `bytes` takes.
fn reading(bytes: &[u8]) -> (desk_model::Document, Duration) {
    let started = Instant::now();
    let document = desk_filters::read_odt(bytes).unwrap();
    (document, started.elapsed())
}

/// S-024: list styles that all share one name are named in one pass
/// each: 2,000 of them in 7 KB took 10 s to open.
#[test]
fn s024_list_styles_of_one_name_open_in_time() {
    let style = |i| {
        format!(
            r#"<text:list-style style:name="L{i}" style:display-name="L"><text:list-level-style-bullet text:level="1" text:bullet-char="*"/></text:list-style>"#
        )
    };
    let styles: String = (0..1500).map(style).collect();
    let (document, took) = reading(&odt(&styles, "<text:p>x</text:p>"));
    let lists = document
        .styles()
        .iter()
        .filter(|s| s.family() == desk_model::StyleFamily::List)
        .count();
    assert!(lists >= 1500, "{lists}");
    assert!(took < Duration::from_secs(5), "{took:?}");
}

/// S-024: list styles that differ in their labels are each placed in
/// one look, not compared with every list style before them.
#[test]
fn s024_many_list_styles_open_in_linear_time() {
    let lists = |n: u32| {
        let styles: String = (0..n)
            .map(|i| {
                let bullet = char::from_u32(0x4E00 + i).unwrap();
                format!(
                    r#"<text:list-style style:name="L{i}" style:display-name="L"><text:list-level-style-bullet text:level="1" text:bullet-char="{bullet}"/></text:list-style>"#
                )
            })
            .collect();
        reading(&odt(&styles, "<text:p>x</text:p>")).1
    };
    let few = lists(800);
    let many = lists(8000);
    assert!(
        many < few * 30 + Duration::from_secs(1),
        "{many:?} against {few:?}"
    );
}

/// S-019: styles that share one shown name take the next free number
/// each, without trying every number again.
#[test]
fn s019_styles_of_one_shown_name_open_in_time() {
    let style = |shown: &dyn Fn(usize) -> String| {
        (0..6000)
            .map(|i| {
                format!(
                    r#"<style:style style:name="S{i}" style:display-name="{}" style:family="paragraph"/>"#,
                    shown(i)
                )
            })
            .collect::<String>()
    };
    let (_, alike) = reading(&odt(&style(&|_| "X".into()), "<text:p>x</text:p>"));
    let (_, apart) = reading(&odt(&style(&|i| format!("Y{i}")), "<text:p>x</text:p>"));
    assert!(
        alike < apart * 2 + Duration::from_secs(1),
        "{alike:?} against {apart:?}"
    );
}

/// S-023 and S-020: a chain of thousands of parents, and a style that is
/// its own parent, do not make every paragraph walk the whole chain or
/// look its styles up one by one.
#[test]
fn s023_s020_long_chains_of_styles_open_in_time() {
    let n = 3000;
    let chain: String = (0..n)
        .map(|i| match i {
            0 => r#"<style:style style:name="S0" style:family="paragraph"/>"#.to_owned(),
            _ => format!(
                r#"<style:style style:name="S{i}" style:family="paragraph" style:parent-style-name="S{}"/>"#,
                i - 1
            ),
        })
        .collect();
    let looped: String = (0..n)
        .map(|i| {
            let parent = if i == n - 1 {
                format!(r#" style:parent-style-name="S{i}""#)
            } else {
                String::new()
            };
            format!(r#"<style:style style:name="S{i}" style:family="paragraph"{parent}/>"#)
        })
        .collect();
    let flat: String = (0..n)
        .map(|i| format!(r#"<style:style style:name="S{i}" style:family="paragraph"/>"#))
        .collect();
    let body = format!(r#"<text:p text:style-name="S{}">x</text:p>"#, n - 1).repeat(n);
    let (_, apart) = reading(&odt(&flat, &body));
    for styles in [chain, looped] {
        let (_, took) = reading(&odt(&styles, &body));
        assert!(
            took < apart * 2 + Duration::from_secs(1),
            "{took:?} against {apart:?}"
        );
    }
}

/// S-023: a style keeps at most 64 styles in its chain.
#[test]
fn s023_a_chain_of_styles_stops_at_its_depth() {
    let chain: String = (0..100)
        .map(|i| match i {
            0 => r#"<style:style style:name="S0" style:family="paragraph" style:display-name="S0"><style:text-properties fo:font-size="20pt"/></style:style>"#.to_owned(),
            _ => format!(
                r#"<style:style style:name="S{i}" style:family="paragraph" style:parent-style-name="S{}"/>"#,
                i - 1
            ),
        })
        .collect();
    let (document, _) = reading(&odt(&chain, r#"<text:p text:style-name="S99">x</text:p>"#));
    let styles = document.styles();
    let deepest = styles
        .by_name(desk_model::StyleFamily::Paragraph, "S99")
        .unwrap();
    let mut depth = 1;
    let mut parent = deepest.parent();
    while let Some(id) = parent {
        depth += 1;
        parent = styles.get(id).and_then(|s| s.parent());
    }
    assert!(depth <= 64, "{depth}");
}

/// S-018: bookmarks alike in their first 40 characters take the next
/// free number in Word each, without trying every number again.
#[test]
fn s018_bookmarks_alike_in_word_export_in_time() {
    let bookmarks = |prefix: &str| {
        let marks: String = (0..1500)
            .map(|i| {
                format!(
                    r#"<text:bookmark-start text:name="{prefix}{i}"/>x<text:bookmark-end text:name="{prefix}{i}"/>"#
                )
            })
            .collect();
        let (document, _) = reading(&odt("", &format!("<text:p>{marks}</text:p>")));
        let started = Instant::now();
        desk_filters::write_docx(&document, &desk_filters::DocxExtras::default()).unwrap();
        started.elapsed()
    };
    let alike = bookmarks(&"A".repeat(40));
    let apart = bookmarks("B");
    assert!(
        alike < apart * 2 + Duration::from_secs(1),
        "{alike:?} against {apart:?}"
    );
}

/// S-018: bookmarks of different bases whose numbered names share one
/// stem take one number each, without trying every number again.
#[test]
fn s018_bookmarks_of_one_stem_in_word_export_in_time() {
    let bookmarks = |name: &dyn Fn(usize) -> String| {
        let marks: String = (0..1500)
            .flat_map(|i| [name(i), name(i) + "x"])
            .map(|name| {
                format!(
                    r#"<text:bookmark-start text:name="{name}"/>x<text:bookmark-end text:name="{name}"/>"#
                )
            })
            .collect();
        let (document, _) = reading(&odt("", &format!("<text:p>{marks}</text:p>")));
        let started = Instant::now();
        desk_filters::write_docx(&document, &desk_filters::DocxExtras::default()).unwrap();
        started.elapsed()
    };
    // Each name is 40 characters with one letter of its own at the end,
    // so the name with an "x" after it is cut to the same 40.
    let stem = "A".repeat(39);
    let alike = bookmarks(&|i| format!("{stem}{}", char::from_u32(0x4E00 + i as u32).unwrap()));
    let apart = bookmarks(&|i| format!("B{i}"));
    assert!(
        alike < apart * 2 + Duration::from_secs(1),
        "{alike:?} against {apart:?}"
    );
}

/// S-020: each paragraph finds its automatic style in one look, not in a
/// walk over every automatic style.
#[test]
fn s020_many_automatic_styles_open_in_linear_time() {
    let paragraphs = |n: usize| {
        let automatic: String = (0..n)
            .map(|i| {
                format!(
                    r#"<style:style style:name="P{i}" style:family="paragraph"><style:paragraph-properties fo:margin-left="{i}pt"/></style:style>"#
                )
            })
            .collect();
        let body: String = (0..n)
            .map(|i| format!(r#"<text:p text:style-name="P{i}">x</text:p>"#))
            .collect();
        reading(&odt_with(&automatic, "", &body)).1
    };
    let few = paragraphs(1000);
    let many = paragraphs(10000);
    assert!(
        many < few * 30 + Duration::from_secs(1),
        "{many:?} against {few:?}"
    );
}

/// S-028: a picture that the package lacks is looked for among those
/// read, and an object among the charts, in one look each, not in a walk
/// over all of them.
#[test]
fn s028_many_files_of_objects_open_in_linear_time() {
    let opening = |n: usize, there: &str, file: &[u8], lacking: &str| {
        let frame = |href: String| {
            format!(
                r#"<draw:frame text:anchor-type="paragraph" svg:width="1cm" svg:height="1cm">{href}</draw:frame>"#
            )
        };
        let frames: String = (0..n)
            .flat_map(|i| {
                [
                    frame(there.replace('#', &i.to_string())),
                    frame(lacking.replace('#', &i.to_string())),
                    frame(lacking.replace('#', &format!("a{i}"))),
                    frame(lacking.replace('#', &format!("b{i}"))),
                ]
            })
            .collect();
        let name = |i: usize| match there.contains("draw:object") {
            true => format!("o{i}/content.xml"),
            false => format!("p{i}.png"),
        };
        let files: Vec<(String, &[u8])> = (0..n).map(|i| (name(i), file)).collect();
        let bytes = package("", "", "", &format!("<text:p>{frames}</text:p>"), &files);
        let started = Instant::now();
        desk_filters::read_odt_logged(&bytes).unwrap();
        started.elapsed()
    };
    let image = r#"<draw:image xlink:href="p#.png"/>"#;
    let object = r#"<draw:object xlink:href="o#"/>"#;
    let formula = br#"<math xmlns="http://www.w3.org/1998/Math/MathML"><mi>x</mi></math>"#;
    for (there, file, lacking) in [
        (
            image,
            b"x".as_slice(),
            r#"<draw:image xlink:href="q#.png"/>"#,
        ),
        (
            object,
            formula.as_slice(),
            r#"<draw:object xlink:href="q#"/>"#,
        ),
    ] {
        let few = opening(500, there, file, lacking);
        let many = opening(5000, there, file, lacking);
        assert!(
            many < few * 30 + Duration::from_secs(1),
            "{many:?} against {few:?}"
        );
    }
}

/// S-028: each object finds its style, its gradient and its picture in one
/// look, not in a walk over those of all the objects.
#[test]
fn s028_many_styles_of_objects_open_in_linear_time() {
    let shapes = |n: usize| {
        let styles: String = (0..n)
            .map(|i| {
                format!(
                    r##"<style:style style:name="G{i}" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#336699"/></style:style>"##
                )
            })
            .collect();
        let body: String = (0..n)
            .map(|i| {
                format!(
                    r#"<text:p><draw:rect draw:style-name="G{i}" text:anchor-type="paragraph" svg:width="1cm" svg:height="1cm"/></text:p>"#
                )
            })
            .collect();
        reading(&odt_with(&styles, "", &body)).1
    };
    let few = shapes(1000);
    let many = shapes(10000);
    assert!(
        many < few * 30 + Duration::from_secs(1),
        "{many:?} against {few:?}"
    );
}

/// S-030: an object finds the others that its file names, and its place on
/// the page, in one look each, not in a walk over all the objects: the box
/// in the text of another, the shapes that a line joins, the box that the
/// text goes on in and the box of a comment. So does saving it again.
#[test]
fn s030_many_objects_that_name_others_open_and_save_in_linear_time() {
    let frame = |inside: String| {
        format!(
            r#"<draw:frame text:anchor-type="paragraph" svg:width="50pt" svg:height="20pt">{inside}</draw:frame>"#
        )
    };
    let nested = |_: usize, _: usize| {
        frame(
            r#"<draw:text-box><text:p><draw:frame text:anchor-type="as-char" svg:width="9pt" svg:height="9pt"><draw:text-box><text:p>a</text:p></draw:text-box></draw:frame></text:p></draw:text-box>"#.to_owned(),
        )
    };
    let joined = |i: usize, n: usize| {
        format!(
            r#"<draw:rect draw:id="r{i}" text:anchor-type="paragraph" svg:width="9pt" svg:height="9pt"/><draw:connector text:anchor-type="paragraph" draw:start-shape="r{i}" draw:end-shape="r{}" svg:x1="1pt" svg:y1="1pt" svg:x2="90pt" svg:y2="90pt"/>"#,
            i * 7 % n
        )
    };
    let linked = |i: usize, n: usize| {
        format!(
            r#"<draw:frame draw:name="f{i}" text:anchor-type="paragraph" svg:width="50pt" svg:height="20pt"><draw:text-box draw:chain-next-name="f{}"><text:p>a</text:p></draw:text-box></draw:frame>"#,
            (i + 1) % n
        )
    };
    let commented = |i: usize, _: usize| {
        frame(format!(
            r#"<draw:text-box><text:p><office:annotation office:name="a{i}"><text:p>c</text:p></office:annotation>a<office:annotation-end office:name="a{i}"/></text:p></draw:text-box>"#
        ))
    };
    let make: [&dyn Fn(usize, usize) -> String; 4] = [&nested, &joined, &linked, &commented];
    for (kind, object) in make.into_iter().enumerate() {
        let taken = |n: usize| {
            let objects: String = (0..n).map(|i| object(i, n)).collect();
            let (document, opening) = reading(&odt("", &format!("<text:p>{objects}</text:p>")));
            let started = Instant::now();
            desk_filters::write_odt(&document).unwrap();
            opening + started.elapsed()
        };
        let few = taken(300);
        let many = taken(3000);
        assert!(
            many < few * 30 + Duration::from_secs(1),
            "kind {kind}: {many:?} against {few:?}"
        );
    }
}

/// S-030: the text of a box goes on in one other, no two boxes go on in the
/// same one, and none goes back in its first box.
#[test]
fn s030_links_of_boxes_in_a_loop_are_cut() {
    let chain = |links: &[(&str, &str)]| {
        let boxes: String = links
            .iter()
            .map(|(name, next)| {
                format!(
                    r#"<draw:frame draw:name="{name}" text:anchor-type="paragraph" svg:width="50pt" svg:height="20pt"><draw:text-box draw:chain-next-name="{next}"><text:p>a</text:p></draw:text-box></draw:frame>"#
                )
            })
            .collect();
        let (document, _) = reading(&odt("", &format!("<text:p>{boxes}</text:p>")));
        document
            .objects()
            .iter()
            .map(|o| {
                let next = o.text_box().and_then(|t| t.next);
                next.and_then(|next| document.objects().index_of(next))
            })
            .collect::<Vec<_>>()
    };
    let (a, b, c) = ("a", "b", "c");
    assert_eq!(chain(&[(a, b), (b, c), (c, "")]), [Some(1), Some(2), None]);
    assert_eq!(chain(&[(a, b), (b, c), (c, a)]), [Some(1), Some(2), None]);
    assert_eq!(chain(&[(b, c), (a, b), (c, a)]), [Some(2), Some(0), None]);
    assert_eq!(chain(&[(a, a), (b, c), (c, b)]), [None, Some(2), None]);
    assert_eq!(chain(&[(a, c), (b, c), (c, "")]), [Some(2), None, None]);
}

/// S-031: sections that name the same master pages in turn have copies of
/// their headers up to a limit, and the log says so.
#[test]
fn s031_the_copies_of_master_pages_have_a_limit() {
    let header = "<text:p>of a page</text:p>".repeat(200);
    let master = |name: &str| {
        format!(
            r#"<style:master-page style:name="{name}"><style:header>{header}</style:header></style:master-page>"#
        )
    };
    let style = |name: &str| {
        format!(
            r#"<style:style style:name="P{name}" style:family="paragraph" style:master-page-name="{name}"/>"#
        )
    };
    let sections = |n: usize| {
        let turn =
            r#"<text:p text:style-name="PA">x</text:p><text:p text:style-name="PB">x</text:p>"#;
        let bytes = package(
            &(style("A") + &style("B")),
            "",
            &(master("Standard") + &master("A") + &master("B")),
            &turn.repeat(n / 2),
            &[],
        );
        let (document, log) = desk_filters::read_odt_logged(&bytes).unwrap();
        let headers = document.all_headers_footers();
        let whole = headers
            .iter()
            .filter(|(_, h)| h.paragraphs().count() >= 200)
            .count();
        (whole, format!("{log:?}").contains("master-page"))
    };
    assert_eq!(sections(40), (40, false));
    let (whole, told) = sections(4000);
    assert!(whole > 40 && whole < 3000 && told, "{whole} {told}");
}

/// S-031: the master pages that one big page follows have copies of its
/// headers up to a limit too.
#[test]
fn s031_the_pages_that_another_follows_have_a_limit() {
    let header = "<text:p>of a page</text:p>".repeat(2000);
    let masters = |n: usize| {
        let first = |i| {
            format!(r#"<style:master-page style:name="F{i}" style:next-style-name="Standard"/>"#)
        };
        let firsts: String = (0..n).map(first).collect();
        let bytes = package(
            "",
            "",
            &format!(
                r#"<style:master-page style:name="Standard"><style:header>{header}</style:header></style:master-page>{firsts}"#
            ),
            "<text:p>x</text:p>",
            &[],
        );
        let read = desk_odf::read_odt(&bytes).unwrap();
        assert_eq!(read.masters.len(), n);
        let copied = read.masters.iter().filter(|(_, m)| m.header.is_some());
        copied.count()
    };
    assert_eq!(masters(20), 20);
    let many = masters(4000);
    assert!(many > 20 && many < 1000, "{many}");
}

/// S-033: a paragraph of a web page takes the looks of all its words in one
/// step, not in one for each of them.
#[test]
fn s033_a_page_with_many_links_pastes_in_linear_time() {
    let pasting = |n: usize| {
        let link = |i| format!(r##"<a href="#x{i}">w{i}</a> "##);
        let html: String = (0..n).map(link).collect();
        let started = Instant::now();
        let read = desk_filters::html::read_html(&html).unwrap();
        assert_eq!(read.paragraphs[0].runs.len(), 2 * n - 1);
        started.elapsed()
    };
    let (few, many) = (pasting(300), pasting(3000));
    assert!(
        many < few * 30 + Duration::from_secs(1),
        "{many:?} against {few:?}"
    );
}

/// S-039: a table whose cells have a look each, of their own or of their
/// rules, is saved in linear time: 20,000 looks took minutes.
#[test]
fn s039_a_table_of_many_looks_is_saved_in_time() {
    use desk_model::table::{Condition, Content, Num, Operand, Rule, RuleKind, RuleStyle};
    use desk_model::{Document, Editor, Fill, ObjectKind, Rgba, Table};
    let save = |rows: u32, of_rules: bool| {
        let mut editor = Editor::new(Document::new_spreadsheet("Sheet", "Table"));
        let sheet = editor.document().sheets().unwrap()[0].id;
        let mut object = editor.document().sheet_objects(sheet)[0].clone();
        let mut table = Table::new(rows, 10);
        for at in 0..rows * 10 {
            let color = Rgba::rgb((at >> 8) as u8, at as u8, 0);
            let (row, col) = (at / 10, at % 10);
            table.set_content(row, col, Content::Number(Num(f64::from(at))));
            let cell = table.cell_mut(row, col);
            if of_rules {
                let style = RuleStyle {
                    fill: Some(color),
                    ..RuleStyle::default()
                };
                let rule = Rule {
                    kind: RuleKind::Number,
                    condition: Condition::Greater(Operand::Number(Num(1.0))),
                    style,
                };
                cell.rules = [rule].into();
            } else {
                cell.style.fill = Some(Fill::Color(color));
            }
        }
        object.kind = ObjectKind::Table(table.into());
        editor
            .edit("Fill", |edit| edit.replace_object(object))
            .unwrap();
        let started = Instant::now();
        desk_filters::write_ods_with_thumbnail(editor.document(), None).unwrap();
        started.elapsed()
    };
    for of_rules in [false, true] {
        let (few, many) = (save(300, of_rules), save(3000, of_rules));
        assert!(
            many < few * 30 + Duration::from_secs(1),
            "{many:?} against {few:?}"
        );
    }
}

/// B-308: a document whose paragraphs, letters and shapes have a look each
/// is saved in linear time.
#[test]
fn many_looks_of_text_and_shapes_are_saved_in_linear_time() {
    use desk_model::{
        CharAttrs, Document, Fill, Frame, Length, Object, ObjectKind, Op, ParaAttrs, Paragraph,
        Rgba, Run, Shape,
    };
    let save = |looks: u32| {
        let mut document = Document::new_word_processing();
        let style = document.styles().default_paragraph();
        for at in 0..looks {
            let gradient = || Fill::Gradient {
                from: Rgba::rgb((at >> 8) as u8, at as u8, 0),
                to: Rgba::rgb(0, 0, 255),
                angle: 0,
            };
            let letters = CharAttrs {
                fill: Some(Some(gradient())),
                ..CharAttrs::default()
            };
            let attrs = ParaAttrs {
                space_before: Some(Length::from_pt(f64::from(at) / 100.0)),
                ..ParaAttrs::default()
            };
            let runs = [Run::with_attrs("Text", None, letters)];
            let paragraph = Paragraph::from_runs(document.new_id(), style, attrs, runs).unwrap();
            let index = at as usize;
            document
                .apply(Op::InsertParagraph { index, paragraph })
                .unwrap();
            let shape = ObjectKind::Shape(Shape::Rectangle);
            let frame = Frame::from_pt(0.0, 0.0, 50.0, 50.0);
            let mut object = Object::new(document.new_id(), shape, frame);
            object.style.fill = Some(gradient());
            document.apply(Op::InsertObject { index, object }).unwrap();
        }
        let started = Instant::now();
        desk_filters::write_odt(&document).unwrap();
        started.elapsed()
    };
    // Eight times the looks: sixty-four times the work, were each compared with all.
    let (few, many) = (save(750), save(6000));
    assert!(many < few * 20, "{many:?} against {few:?}");
}

/// B-213: thousands of bookmarks, whose names make different ids or one,
/// are written in an EPUB book in linear time.
#[test]
fn many_bookmarks_are_written_in_a_book_in_linear_time() {
    let write = |count: usize, name: fn(usize) -> String| {
        let marks: String = (0..count)
            .map(|i| {
                let name = name(i);
                format!(
                    r#"<text:bookmark-start text:name="{name}"/>x<text:bookmark-end text:name="{name}"/>"#
                )
            })
            .collect();
        let (document, _) = reading(&odt("", &format!("<text:p>{marks}</text:p>")));
        let started = Instant::now();
        desk_filters::write_epub(&document, &Default::default(), &Default::default()).unwrap();
        started.elapsed()
    };
    let apart = |i| format!("b{i}");
    // Each name in signs that an id does not take.
    let alike = |i| format!("{i:014b}").replace('0', ".").replace('1', ",");
    for name in [apart, alike] {
        let (few, many) = (write(500, name), write(10_000, name));
        assert!(
            many < few * 40 + Duration::from_secs(1),
            "{many:?} against {few:?}"
        );
    }
}

/// A Word document of `count` paragraphs, each with a style, a note, a
/// comment, a change and a link of its own.
fn word_of_many_parts(count: u32) -> desk_ooxml::WordDocument {
    use desk_ooxml as w;
    let run = |text: String| w::Inline::Run(w::Run::text(w::RunProps::default(), &text));
    let mark = |content| {
        w::Inline::Run(w::Run {
            content: vec![content],
            ..w::Run::default()
        })
    };
    let mut word = w::WordDocument::default();
    for i in 1..=count {
        word.styles.push(w::Style {
            id: format!("s{i}"),
            name: format!("Style {i}"),
            kind: w::StyleKind::Paragraph,
            based_on: None,
            next: None,
            default: false,
            paragraph: w::ParaProps::default(),
            run: w::RunProps::default(),
        });
        let note = w::Paragraph {
            content: vec![run("Note".into())],
            ..w::Paragraph::default()
        };
        word.footnotes.push(w::Note {
            id: i,
            content: vec![w::Block::Paragraph(note.clone())],
        });
        word.comments.push(w::Comment {
            id: i,
            content: vec![note],
            ..w::Comment::default()
        });
        let change = |id| w::Revision {
            id,
            author: format!("Author {i}"),
            date: None,
        };
        let mut paragraph = w::Paragraph {
            content: vec![
                w::Inline::CommentStart(i),
                run("Text".into()),
                w::Inline::CommentEnd(i),
                mark(w::RunContent::CommentReference(i)),
                mark(w::RunContent::FootnoteReference(i)),
                w::Inline::Inserted {
                    change: change(2 * i),
                    content: vec![run("new".into())],
                },
                w::Inline::Deleted {
                    change: change(2 * i + 1),
                    content: vec![run("old".into())],
                },
                w::Inline::Hyperlink {
                    target: w::LinkTarget::External(format!("https://example.org/{i}")),
                    content: vec![run("link".into())],
                },
            ],
            ..w::Paragraph::default()
        };
        paragraph.props.style = Some(format!("s{i}"));
        paragraph.props.page_break_before = Some(true);
        paragraph.props.left = Some(i as i32);
        word.body.push(w::Block::Paragraph(paragraph));
    }
    word
}

/// B-267: the styles, the notes, the comments, the changes and the links
/// of a Word file are found by their identifiers, so it opens in linear
/// time.
#[test]
fn many_parts_of_a_word_file_open_in_linear_time() {
    let open = |count| {
        let word = word_of_many_parts(count);
        let started = Instant::now();
        let bytes = desk_ooxml::write_docx(&word).unwrap();
        let written = started.elapsed();
        let started = Instant::now();
        let document = desk_filters::read_docx(&bytes).unwrap();
        let read = started.elapsed();
        assert_eq!(document.body().len(), count as usize);
        (written, read)
    };
    let (few, many) = (open(200), open(4000));
    for (few, many) in [(few.0, many.0), (few.1, many.1)] {
        assert!(
            many < few * 40 + Duration::from_secs(1),
            "{many:?} against {few:?}"
        );
    }
}

/// B-267: comments of Word that answer one another without end are read
/// one after the other, not each inside the one before.
#[test]
fn a_long_chain_of_answers_in_a_word_file_opens() {
    let mut word = word_of_many_parts(1);
    let first = word.comments[0].clone();
    word.comments
        .extend((2..=30_000).map(|id| desk_ooxml::Comment {
            id,
            parent: Some(id - 1),
            ..first.clone()
        }));
    let bytes = desk_ooxml::write_docx(&word).unwrap();
    let document = desk_filters::read_docx(&bytes).unwrap();
    let answers: Vec<usize> = document
        .comments()
        .iter()
        .map(|c| c.replies.len())
        .collect();
    assert_eq!(answers, [29_999]);
}

/// B-210: the pages captured in a long document, each written as a document
/// of its own, take the time that they ask for, and not that of the document
/// for each.
#[test]
fn captured_pages_of_a_long_document_are_saved_in_time() {
    use desk_model::{Document, Editor, Op, ParaAttrs, Paragraph, Run, Section, Start};
    let save = |paragraphs: usize| {
        let mut document = Document::new_word_processing();
        let style = document.styles().default_paragraph();
        for index in 1..=paragraphs {
            let mut attrs = ParaAttrs::default();
            if index == 1 {
                let section = Start::Section(Section::default(), desk_model::Layout::default());
                attrs.start = Some(Some(std::sync::Arc::new(section)));
            }
            let runs = [Run::new("Text")];
            let paragraph = Paragraph::from_runs(document.new_id(), style, attrs, runs).unwrap();
            document
                .apply(Op::InsertParagraph { index, paragraph })
                .unwrap();
        }
        let mut editor = Editor::new(document);
        editor
            .edit("Capture Pages", |edit| {
                (0..20).try_for_each(|name| edit.capture_pages(&format!("Page {name}"), &[0]))
            })
            .unwrap();
        let started = Instant::now();
        desk_filters::write_odt(editor.document()).unwrap();
        started.elapsed()
    };
    let (few, many) = (save(100), save(3000));
    assert!(
        many < few * 10 + Duration::from_secs(1),
        "{many:?} against {few:?}"
    );
}

/// Each object that a gradient fills has its own copy of the colors, and each
/// text the name of its font: both have a limit.
#[test]
fn s045_the_colors_of_a_gradient_and_the_name_of_a_font_have_a_limit() {
    let desk = "https://brahm.com.br/ns/desk/1.0";
    let stop = r##"<desk:gradient-stop svg:offset="0.5" svg:stop-color="#336699"/>"##;
    let styles = format!(
        r##"<draw:gradient xmlns:desk="{desk}" draw:name="Many" draw:style="linear" draw:start-color="#000000" draw:end-color="#ffffff">{}</draw:gradient>"##,
        stop.repeat(5000)
    );
    let automatic = format!(
        r#"<style:style style:name="G" style:family="graphic"><style:graphic-properties draw:fill="gradient" draw:fill-gradient-name="Many"/></style:style><style:style style:name="T" style:family="text"><style:text-properties fo:font-family="{}"/></style:style>"#,
        "é".repeat(5000)
    );
    let body = r#"<text:p><draw:rect draw:style-name="G" text:anchor-type="paragraph" svg:width="1cm" svg:height="1cm"/><text:span text:style-name="T">x</text:span></text:p>"#;
    let (document, _) = reading(&odt_with(&automatic, &styles, body));
    let fill = &document.objects().iter().next().unwrap().style.fill;
    let Some(desk_model::Fill::Advanced(gradient)) = fill else {
        panic!("{fill:?}");
    };
    assert_eq!(gradient.stops.len(), desk_model::Gradient::MAX_STOPS);
    let font = document.body().iter().next().unwrap().runs();
    let longest = font.filter_map(|run| run.attrs.font_family.as_ref());
    assert_eq!(longest.map(|name| name.len()).max(), Some(1024));
}

/// B-355: each series of a chart finds its dash, its gradient and its data
/// style in one look, not in a walk over those of all the series.
#[test]
fn b_355_a_chart_of_many_series_opens_in_linear_time() {
    let chart = |n: usize| {
        let looks: String = (0..n)
            .map(|i| {
                format!(
                    r##"<draw:stroke-dash draw:name="D{i}" draw:dots1="1" draw:dots1-length="100%"/><number:number-style style:name="N{i}"><number:number number:decimal-places="2"/></number:number-style><style:style style:name="S{i}" style:family="chart" style:data-style-name="N{i}"><style:chart-properties chart:data-label-number="value"/><style:graphic-properties draw:stroke="dash" draw:stroke-dash="D{i}" svg:stroke-width="1pt"/></style:style>"##
                )
            })
            .collect();
        let series: String = (0..n)
            .map(|i| format!(r#"<chart:series chart:style-name="S{i}"/>"#))
            .collect();
        let content = format!(
            r#"<office:document-content {NS} xmlns:chart="urn:oasis:names:tc:opendocument:xmlns:chart:1.0" xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0"><office:automatic-styles>{looks}</office:automatic-styles><office:body><office:chart><chart:chart chart:class="chart:line"><chart:plot-area>{series}</chart:plot-area></chart:chart></office:chart></office:body></office:document-content>"#
        );
        let body = r#"<text:p><draw:frame text:anchor-type="paragraph" svg:width="9cm" svg:height="9cm"><draw:object xlink:href="./o"/></draw:frame></text:p>"#;
        let files = [("o/content.xml".to_owned(), content.as_bytes())];
        let (document, time) = reading(&package("", "", "", body, &files));
        let object = document.objects().iter().next().unwrap().clone();
        let desk_model::ObjectKind::Chart(chart) = object.kind else {
            panic!("{:?}", object.kind);
        };
        let last = chart.style(n - 1);
        assert_eq!(last.line_style, desk_model::table::LineStyle::Dotted);
        assert!(last.labels.number.format.is_some());
        time
    };
    let few = chart(2000);
    let many = chart(20000);
    assert!(
        many < few * 30 + Duration::from_secs(1),
        "{many:?} against {few:?}"
    );
}

/// W098: the background of each section is read and saved in one look at the
/// section, not in a walk over the whole text.
#[test]
fn w098_many_sections_with_a_background_open_and_save_in_linear_time() {
    let took = |count: usize| {
        let styles = [0, 1].map(|n| {
            format!(
                r#"<style:style style:name="P{n}" style:family="paragraph" style:master-page-name="M{n}"/>"#
            )
        });
        let masters = [0, 1].map(|n| format!(r#"<style:master-page style:name="M{n}"/>"#));
        let body =
            r#"<text:p text:style-name="P0">a</text:p><text:p text:style-name="P1">b</text:p>"#;
        let source = package(
            &styles.concat(),
            "",
            &masters.concat(),
            &body.repeat(count / 2),
            &[],
        );
        let mut document = desk_filters::read_odt(&source).unwrap();
        let ids: Vec<_> = document.body().iter().skip(1).map(|p| p.id()).collect();
        document
            .transact("Color", |edit| {
                for (n, &id) in ids.iter().enumerate() {
                    let color = desk_model::Rgba::rgb(255, (n % 2) as u8, 0);
                    edit.set_section_background(Some(id), Some(desk_model::Fill::Color(color)))?;
                }
                Ok(())
            })
            .unwrap();
        let started = Instant::now();
        let bytes = desk_filters::write_odt(&document).unwrap();
        let (read, opened) = reading(&bytes);
        assert_eq!(read.section_backgrounds().len(), count - 1);
        started.elapsed().max(opened)
    };
    let (few, many) = (took(400), took(8000));
    assert!(
        many < few * 60 + Duration::from_secs(1),
        "{many:?} against {few:?}"
    );
}
