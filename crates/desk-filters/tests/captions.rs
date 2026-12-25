// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The title and the caption of an object in the files of the three apps,
//! where LibreOffice shows them with the object (W122, IOP-01).

use desk_filters::files::{self, Format};
use desk_filters::odt;
use desk_model::{Anchor, Document, Editor, Frame, Length, Object, ObjectKind, Shape, Story, Wrap};

/// A document with a square that has a title, and a caption with words of
/// its own that is turned off.
fn with_title(document: Document) -> Document {
    let anchor = match document.sheets() {
        Some(sheets) => Anchor::Sheet(sheets[0].id),
        None => Anchor::Page(0),
    };
    let mut editor = Editor::new(document);
    editor
        .edit("Square", |edit| {
            let kind = ObjectKind::Shape(Shape::Rectangle);
            let frame = Frame::from_pt(40.0, 60.0, 90.0, 50.0);
            let mut square = Object::new(edit.new_id(), kind, frame);
            square.anchor = anchor;
            square.wrap = Wrap::Behind;
            square.wrap_margin = Length::from_points(7);
            let id = square.id;
            edit.add_object(square)?;
            edit.show_caption(id, true, true)?;
            edit.show_caption(id, false, true)?;
            let caption = Story::Caption {
                object: id,
                title: false,
            };
            edit.edit_story(caption, |edit| {
                let start = edit.document().start();
                edit.insert_text(start, "My ").map(|_| ())
            })?;
            edit.show_caption(id, false, false)
        })
        .unwrap();
    editor.document().clone()
}

/// The square with what the file has to keep of it.
fn check(document: &Document, wrap: bool) {
    let squares = document.objects().iter();
    let square = (squares.filter(|o| matches!(o.kind, ObjectKind::Shape(_))))
        .last()
        .unwrap_or_else(|| panic!("{:?}", document.objects()));
    let captions = square.captions.as_deref().expect("its title");
    let text = |title| {
        let caption = captions.get(title);
        (caption.shown, caption.paragraphs[0].text().to_owned())
    };
    assert_eq!(text(true), (true, "Title".into()));
    assert_eq!(text(false), (false, "My Caption".into()));
    assert_eq!(square.frame, Frame::from_pt(40.0, 60.0, 90.0, 50.0));
    if wrap {
        assert_eq!(square.wrap, Wrap::Behind);
        assert_eq!(square.wrap_margin, Length::from_points(7));
    }
}

fn content(bytes: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    std::io::read_to_string(zip.by_name("content.xml").unwrap()).unwrap()
}

/// W122, IOP-01. LibreOffice shows an object as a character of a frame on a
/// page, where the style puts it on the line, and no object in the text of a
/// slide or of a sheet, which take a group.
#[test]
fn w122_an_object_with_a_title_shows_in_libreoffice() {
    for (format, document) in [
        (Format::Odt, Document::new_page_layout()),
        (Format::Ods, Document::new_spreadsheet("Sheet", "Table")),
        (Format::Odp, Document::new_presentation()),
    ] {
        let bytes = files::write(&with_title(document), format, None, None).unwrap();
        let xml = content(&bytes);
        let on_page = format == Format::Odt;
        if on_page {
            // The frame gets taller with its text.
            assert!(
                xml.contains(r#"<draw:text-box fo:min-height="68pt">"#),
                "{xml}"
            );
            let square = &xml[xml.find("<draw:rect").expect("the square")..];
            let name = square.split('"').nth(1).unwrap();
            let style = &xml[xml.find(&format!(r#"style:name="{name}""#)).unwrap()..];
            let style = &style[..style.find("</style:style>").unwrap()];
            assert!(style.contains(r#"style:vertical-pos="top""#), "{style}");
            assert!(style.contains(r#"style:run-through="foreground""#));
            assert!(!style.contains("fo:margin"), "{style}");
        } else {
            assert!(!xml.contains("as-char"), "{xml}");
            assert!(xml.contains("<draw:g "), "{xml}");
            assert!(xml.contains(r#"drawooo:display="none""#), "{xml}");
        }
        assert!(
            xml.contains(r#"desk:captions="title=1 object caption-off=1""#),
            "{xml}"
        );
        let path =
            std::env::temp_dir().join(format!("desk-title-{}.{format:?}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let read = files::read(&path, format, None, ("Sheet", "Table"));
        std::fs::remove_file(&path).unwrap();
        check(&read.unwrap().document, on_page);
    }
}

/// W122. A slide of an older file has the object in the frame of its title,
/// and a group whose parts are not those that it names is a group.
#[test]
fn w122_the_title_of_an_older_slide_is_read() {
    let mut written = odt::export(&with_title(Document::new_presentation()));
    let frames = odt::export(&with_title(Document::new_page_layout())).page_objects;
    let styles = odt::export(&with_title(Document::new_page_layout())).automatic_styles;
    let shapes = &mut written.slides.as_mut().unwrap()[0].shapes;
    let group = shapes.last().unwrap().clone();
    *shapes.last_mut().unwrap() = desk_odf::DrawObject {
        anchor: None,
        anchor_page: None,
        ..frames[0].clone()
    };
    let mut older = written.clone();
    older.automatic_styles = styles;
    check(&odt::import_presentation(&older).unwrap(), false);
    let shapes = &mut written.slides.as_mut().unwrap()[0].shapes;
    *shapes.last_mut().unwrap() = desk_odf::DrawObject {
        captions: Some("title=2 object caption-off=1".into()),
        ..group
    };
    let read = odt::import_presentation(&written).unwrap();
    let last = read.objects().iter().last().unwrap();
    assert!(matches!(last.kind, ObjectKind::Group(_)), "{:?}", last.kind);
}
