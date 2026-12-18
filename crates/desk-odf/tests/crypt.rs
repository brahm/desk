// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! W026 and DOC-08: packages with a password to open, as LibreOffice
//! writes them and as Desk does.

use std::io::{Cursor, Read, Write};

use desk_odf::{
    OdfError, Paragraph, Span, TextDocument, decrypt_package, encrypt_package, is_encrypted,
    password_hint, read_odt, write_odt, write_odt_with_thumbnail,
};

fn fixture(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/fixtures/odf")
        .join(name);
    std::fs::read(path).unwrap()
}

fn text(document: &TextDocument) -> String {
    document
        .body
        .iter()
        .map(Paragraph::text)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn doc_08_opens_what_libreoffice_encrypts_stream_by_stream() {
    let bytes = fixture("libreoffice-aes-cbc.odt");
    assert!(is_encrypted(&bytes));
    assert!(matches!(read_odt(&bytes), Err(OdfError::Encrypted)));
    assert!(matches!(
        decrypt_package(&bytes, "wrong"),
        Err(OdfError::WrongPassword)
    ));
    let plain = decrypt_package(&bytes, "desk").unwrap();
    assert!(!is_encrypted(&plain));
    let document = read_odt(&plain).unwrap();
    assert!(
        text(&document).contains("Chapter & One"),
        "{}",
        text(&document)
    );
    assert!(text(&document).contains("Second item"));
}

#[test]
fn doc_08_opens_what_libreoffice_encrypts_whole() {
    let bytes = fixture("libreoffice-aes-gcm.odt");
    assert!(is_encrypted(&bytes));
    assert!(matches!(read_odt(&bytes), Err(OdfError::Encrypted)));
    assert!(matches!(
        decrypt_package(&bytes, "Desk"),
        Err(OdfError::WrongPassword)
    ));
    let document = read_odt(&decrypt_package(&bytes, "desk").unwrap()).unwrap();
    assert!(
        text(&document).contains("Chapter Two"),
        "{}",
        text(&document)
    );
}

#[test]
fn doc_08_a_password_and_its_hint_go_with_the_package() {
    let mut document = TextDocument::default();
    document.body.push(Paragraph {
        spans: vec![Span {
            text: "Só para quem sabe".into(),
            ..Span::default()
        }],
        ..Paragraph::default()
    });
    let png = b"\x89PNG fake".to_vec();
    let plain = write_odt_with_thumbnail(&document, Some(&png)).unwrap();
    let bytes = encrypt_package(&plain, "pão de queijo", Some("A snack")).unwrap();
    assert!(is_encrypted(&bytes));
    assert_eq!(password_hint(&bytes).as_deref(), Some("A snack"));
    assert_eq!(password_hint(&plain), None);
    // The preview would show the first page, and goes; the text is not
    // in the clear anywhere.
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
    assert!(archive.by_name(desk_odf::THUMBNAIL).is_err());
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).unwrap();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        assert!(
            !String::from_utf8_lossy(&data).contains("para quem"),
            "{}",
            file.name().unwrap()
        );
    }
    // The mimetype comes first and stored, as ODF asks.
    let first = archive.by_index(0).unwrap();
    assert_eq!(first.name().unwrap(), "mimetype");
    assert_eq!(first.compression(), zip::CompressionMethod::Stored);
    drop(first);
    assert!(matches!(read_odt(&bytes), Err(OdfError::Encrypted)));
    assert!(matches!(
        decrypt_package(&bytes, "pao de queijo"),
        Err(OdfError::WrongPassword)
    ));
    let read = read_odt(&decrypt_package(&bytes, "pão de queijo").unwrap()).unwrap();
    assert_eq!(text(&read), "Só para quem sabe");
    // Without a hint, none is kept.
    let bytes = encrypt_package(&plain, "x", None).unwrap();
    assert_eq!(password_hint(&bytes), None);
}

#[test]
fn doc_08_an_encryption_not_known_is_said() {
    // Blowfish, as OpenOffice.org 2 wrote it.
    let plain = write_odt_with_thumbnail(&TextDocument::default(), None).unwrap();
    let bytes = encrypt_package(&plain, "x", None).unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
    let mut manifest = String::new();
    archive
        .by_name("META-INF/manifest.xml")
        .unwrap()
        .read_to_string(&mut manifest)
        .unwrap();
    let manifest = manifest.replace(
        "http://www.w3.org/2001/04/xmlenc#aes256-cbc",
        "Blowfish CFB",
    );
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).unwrap();
        let name = file.name().unwrap().to_string();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        if name == "META-INF/manifest.xml" {
            data = manifest.clone().into_bytes();
        }
        out.start_file(name, options).unwrap();
        std::io::Write::write_all(&mut out, &data).unwrap();
    }
    let bytes = out.finish().unwrap().into_inner();
    assert!(matches!(
        decrypt_package(&bytes, "x"),
        Err(OdfError::UnknownEncryption(_))
    ));
}

fn one_line(line: &str) -> Vec<u8> {
    let mut document = TextDocument::default();
    document.body.push(Paragraph {
        spans: vec![Span {
            text: line.into(),
            ..Span::default()
        }],
        ..Paragraph::default()
    });
    write_odt(&document).unwrap()
}

fn stream(package: &[u8], name: &str) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(package)).unwrap();
    let mut data = Vec::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_end(&mut data)
        .unwrap();
    data
}

/// S-009: whoever can change a package with a password, but does not
/// know it, must not be able to put text in the clear beside the
/// encrypted streams and have it opened as the owner's.
#[test]
fn s009_a_stream_in_the_clear_does_not_open_as_the_owners() {
    let victim = encrypt_package(&one_line("Owner text"), "s3cret", None).unwrap();
    let manifest = String::from_utf8(stream(&victim, "META-INF/manifest.xml")).unwrap();
    // The entry of content.xml without its encryption.
    let at = manifest.find("full-path=\"content.xml\"").unwrap();
    let start = at + manifest[at..].find("<manifest:encryption-data").unwrap();
    let close = "</manifest:encryption-data>";
    let end = start + manifest[start..].find(close).unwrap() + close.len();
    let manifest = format!("{}{}", &manifest[..start], &manifest[end..]);
    let mut archive = zip::ZipArchive::new(Cursor::new(victim.as_slice())).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).unwrap();
        let name = file.name().unwrap().to_string();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        if name == "content.xml" {
            data = stream(&one_line("Injected text"), "content.xml");
        }
        if name == "META-INF/manifest.xml" {
            data = manifest.clone().into_bytes();
        }
        out.start_file(name, stored).unwrap();
        out.write_all(&data).unwrap();
    }
    let tampered = out.finish().unwrap().into_inner();
    let opened = decrypt_package(&tampered, "s3cret")
        .ok()
        .and_then(|clear| read_odt(&clear).ok());
    if let Some(document) = opened {
        assert!(
            !text(&document).contains("Injected text"),
            "{}",
            text(&document)
        );
    }
}
