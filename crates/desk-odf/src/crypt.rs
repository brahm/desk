// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The encryption of a package with a password to open (W026, DOC-08),
//! as ODF 1.3 (part 2, section 3.8 of the package) has it and LibreOffice
//! writes it.
//!
//! Two forms are read:
//!
//! - Each stream on its own, as ODF 1.3 and LibreOffice up to 24.8 write:
//!   the stream deflated, then AES-256 in CBC, with a key from PBKDF2
//!   (HMAC-SHA1) of the SHA-256 of the password, a salt and a vector of
//!   its own, and a checksum of its first kilobyte to tell a wrong
//!   password. Desk writes this form, which every LibreOffice reads.
//! - The whole package in one stream, `encrypted-package`, as LibreOffice
//!   writes with ODF 1.4: the package deflated, then AES-256 in GCM, with
//!   a key from Argon2id of the SHA-256 of the password. GCM tells a wrong
//!   password by itself.
//!
//! Blowfish, which OpenOffice.org wrote before ODF 1.2, is not read: the
//! reader says the encryption is not known.
//!
//! The streams that a reader needs before the password stays in the
//! clear: `mimetype`, the manifest, and the hint of the password, which
//! Desk keeps in `Desk/PasswordHint.txt` (see docs/odf-extensions.md).

use std::io::{Cursor, Read, Write};

use aes::Aes256;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use cbc::cipher::block_padding::NoPadding;
use cbc::cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyIvInit};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::error::OdfError;
use crate::ns::MANIFEST;
use crate::package::{MAX_STREAM, MEDIA_TYPE};
use crate::xml::{self, Element};

/// The namespace of the attributes that LibreOffice gives Argon2id.
const LOEXT: &str = "urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0";

/// The path of the hint of the password, in the clear (a Desk extension).
pub const PASSWORD_HINT: &str = "Desk/PasswordHint.txt";

/// The longest hint read, in bytes.
const MAX_HINT: u64 = 4096;

/// The rounds of PBKDF2 that Desk writes, as LibreOffice does.
const ROUNDS: u32 = 100_000;

/// The most rounds of PBKDF2 a file may ask for, so that a hostile file
/// cannot keep the reader busy for hours.
const MAX_ROUNDS: u32 = 10_000_000;

/// The largest package encrypted whole that is read, inflated.
const MAX_PACKAGE: u64 = 1 << 30;

/// The most rounds of PBKDF2 that all the streams of a package may ask
/// for together, so that many streams cannot do what one may not.
const MAX_TOTAL_ROUNDS: u64 = 20_000_000;

/// The most bytes that the streams of a package encrypted stream by
/// stream may take, read and in the clear, all together.
const MAX_CLEAR: u64 = 512 << 20;

/// The most memory, in kibibytes, that Argon2id may be asked for.
const MAX_ARGON2_MEMORY: u32 = 1 << 20;

/// What the manifest says of how a stream is encrypted.
struct Encrypted {
    /// The path of the stream.
    path: String,
    /// AES-256 in GCM, rather than in CBC.
    gcm: bool,
    iv: Vec<u8>,
    salt: Vec<u8>,
    /// Whether the start key is the SHA-256 of the password, rather than
    /// its SHA-1.
    sha256_start: bool,
    key_size: usize,
    kdf: Kdf,
    /// The checksum of the first kilobyte (or all) of the stream, with
    /// whether it is SHA-256 and whether it covers only the first
    /// kilobyte.
    checksum: Option<(Vec<u8>, bool, bool)>,
}

enum Kdf {
    Pbkdf2 {
        rounds: u32,
    },
    Argon2 {
        iterations: u32,
        memory: u32,
        lanes: u32,
    },
}

/// Whether a package is encrypted with a password.
pub fn is_encrypted(bytes: &[u8]) -> bool {
    manifest_root(bytes)
        .map(|root| {
            root.children_named(MANIFEST, "file-entry")
                .any(|e| e.child(MANIFEST, "encryption-data").is_some())
        })
        .unwrap_or(false)
}

/// The hint of the password of a package, when it has one.
pub fn password_hint(bytes: &[u8]) -> Option<String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).ok()?;
    let file = archive.by_name(PASSWORD_HINT).ok()?;
    let mut text = String::new();
    file.take(MAX_HINT).read_to_string(&mut text).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn manifest_root(bytes: &[u8]) -> Option<Element> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).ok()?;
    let file = archive.by_name("META-INF/manifest.xml").ok()?;
    let mut text = String::new();
    file.take(MAX_STREAM).read_to_string(&mut text).ok()?;
    xml::parse(&text).ok()
}

fn base64(value: Option<&str>) -> Result<Vec<u8>, OdfError> {
    let value = value.ok_or_else(|| OdfError::Malformed("encryption without its data".into()))?;
    BASE64
        .decode(value.trim())
        .map_err(|_| OdfError::Malformed("encryption data that is not base64".into()))
}

fn number(value: Option<&str>) -> Option<u32> {
    value.and_then(|v| v.trim().parse().ok())
}

/// Reads how a stream is encrypted from its entry of the manifest.
fn encrypted(entry: &Element, data: &Element) -> Result<Encrypted, OdfError> {
    let path = entry
        .attr(MANIFEST, "full-path")
        .unwrap_or_default()
        .to_owned();
    let unknown = |what: &str| OdfError::UnknownEncryption(what.to_owned());
    let algorithm = data
        .child(MANIFEST, "algorithm")
        .ok_or_else(|| unknown("no algorithm"))?;
    let gcm = match algorithm.attr(MANIFEST, "algorithm-name") {
        Some("http://www.w3.org/2001/04/xmlenc#aes256-cbc") => false,
        Some("http://www.w3.org/2009/xmlenc11#aes256-gcm") => true,
        other => return Err(unknown(other.unwrap_or("no algorithm"))),
    };
    let iv = base64(algorithm.attr(MANIFEST, "initialisation-vector"))?;
    let sha256_start = match data
        .child(MANIFEST, "start-key-generation")
        .and_then(|s| s.attr(MANIFEST, "start-key-generation-name"))
    {
        None | Some("SHA1") | Some("http://www.w3.org/2000/09/xmldsig#sha1") => false,
        Some("http://www.w3.org/2000/09/xmldsig#sha256")
        | Some("http://www.w3.org/2001/04/xmlenc#sha256") => true,
        Some(other) => return Err(unknown(other)),
    };
    let derivation = data
        .child(MANIFEST, "key-derivation")
        .ok_or_else(|| unknown("no key derivation"))?;
    let salt = base64(derivation.attr(MANIFEST, "salt"))?;
    let key_size = number(derivation.attr(MANIFEST, "key-size")).unwrap_or(16) as usize;
    if key_size != 32 {
        return Err(unknown("a key that is not of 256 bits"));
    }
    let kdf = match derivation.attr(MANIFEST, "key-derivation-name") {
        Some("PBKDF2") | Some("urn:oasis:names:tc:opendocument:xmlns:manifest:1.0#pbkdf2") => {
            let rounds = number(derivation.attr(MANIFEST, "iteration-count"))
                .filter(|r| (1..=MAX_ROUNDS).contains(r))
                .ok_or_else(|| unknown("a count of rounds out of bounds"))?;
            Kdf::Pbkdf2 { rounds }
        }
        Some("urn:org:documentfoundation:names:experimental:office:manifest:argon2id")
        | Some("urn:oasis:names:tc:opendocument:xmlns:manifest:1.5#argon2id") => {
            let value = |local: &str| {
                number(derivation.attr(LOEXT, local))
                    .or_else(|| number(derivation.attr(MANIFEST, local)))
            };
            let iterations = value("argon2-iterations").filter(|i| (1..=64).contains(i));
            let memory = value("argon2-memory").filter(|m| (8..=MAX_ARGON2_MEMORY).contains(m));
            let lanes = value("argon2-lanes").filter(|l| (1..=64).contains(l));
            match (iterations, memory, lanes) {
                (Some(iterations), Some(memory), Some(lanes)) => Kdf::Argon2 {
                    iterations,
                    memory,
                    lanes,
                },
                _ => return Err(unknown("Argon2id out of bounds")),
            }
        }
        other => return Err(unknown(other.unwrap_or("no key derivation"))),
    };
    let checksum = match data.attr(MANIFEST, "checksum-type") {
        None => None,
        Some(kind) => {
            let (sha256, first_kilobyte) = match kind {
                "SHA1/1K" | "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0#sha1-1k" => {
                    (false, true)
                }
                "SHA1" | "http://www.w3.org/2000/09/xmldsig#sha1" => (false, false),
                "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0#sha256-1k" => (true, true),
                "http://www.w3.org/2000/09/xmldsig#sha256"
                | "http://www.w3.org/2001/04/xmlenc#sha256" => (true, false),
                other => return Err(unknown(other)),
            };
            Some((
                base64(data.attr(MANIFEST, "checksum"))?,
                sha256,
                first_kilobyte,
            ))
        }
    };
    if (gcm && iv.len() != 12) || (!gcm && iv.len() != 16) {
        return Err(OdfError::Malformed(
            "an initialisation vector of the wrong size".into(),
        ));
    }
    Ok(Encrypted {
        path,
        gcm,
        iv,
        salt,
        sha256_start,
        key_size,
        kdf,
        checksum,
    })
}

/// The key of a stream, from the password.
fn key(encrypted: &Encrypted, password: &str) -> Result<Vec<u8>, OdfError> {
    let start: Vec<u8> = if encrypted.sha256_start {
        Sha256::digest(password.as_bytes()).to_vec()
    } else {
        Sha1::digest(password.as_bytes()).to_vec()
    };
    let mut key = vec![0u8; encrypted.key_size];
    match encrypted.kdf {
        Kdf::Pbkdf2 { rounds } => {
            pbkdf2::pbkdf2_hmac::<Sha1>(&start, &encrypted.salt, rounds, &mut key);
        }
        Kdf::Argon2 {
            iterations,
            memory,
            lanes,
        } => {
            let params = argon2::Params::new(memory, iterations, lanes, Some(key.len()))
                .map_err(|_| OdfError::UnknownEncryption("Argon2id out of bounds".into()))?;
            argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params)
                .hash_password_into(&start, &encrypted.salt, &mut key)
                .map_err(|_| OdfError::UnknownEncryption("Argon2id out of bounds".into()))?;
        }
    }
    Ok(key)
}

/// Inflates a raw deflated stream, at most `limit` bytes.
fn inflate(bytes: &[u8], limit: u64, path: &str) -> Result<Vec<u8>, OdfError> {
    let mut out = Vec::new();
    flate2::read::DeflateDecoder::new(bytes)
        .take(limit + 1)
        .read_to_end(&mut out)
        .map_err(|_| OdfError::Malformed(format!("{path} does not inflate")))?;
    if out.len() as u64 > limit {
        return Err(OdfError::TooLarge("an encrypted stream"));
    }
    Ok(out)
}

/// Decrypts a stream encrypted in CBC: deflated data, or the data itself
/// when it was stored. A wrong password fails its checksum.
fn decrypt_cbc(encrypted: &Encrypted, key: &[u8], data: &[u8]) -> Result<Vec<u8>, OdfError> {
    if data.is_empty() {
        return Ok(Vec::new());
    }
    if !data.len().is_multiple_of(16) {
        return Err(OdfError::Malformed(format!(
            "{} is not a whole number of blocks",
            encrypted.path
        )));
    }
    let decryptor = cbc::Decryptor::<Aes256>::new_from_slices(key, &encrypted.iv)
        .map_err(|_| OdfError::WrongPassword)?;
    let mut plain = decryptor
        .decrypt_padded_vec::<NoPadding>(data)
        .map_err(|_| OdfError::WrongPassword)?;
    // The padding of XML Encryption: its last byte counts it.
    let n = unpad(&plain).ok_or(OdfError::WrongPassword)?;
    plain.truncate(n);
    if let Some((sum, sha256, first_kilobyte)) = &encrypted.checksum {
        let bytes = if *first_kilobyte {
            plain.get(..1024).unwrap_or(&plain)
        } else {
            &plain
        };
        let digest: Vec<u8> = if *sha256 {
            Sha256::digest(bytes).to_vec()
        } else {
            Sha1::digest(bytes).to_vec()
        };
        if digest != *sum {
            return Err(OdfError::WrongPassword);
        }
    }
    Ok(plain)
}

/// The length of a block of data without its padding of XML Encryption,
/// when it has one that makes sense.
fn unpad(plain: &[u8]) -> Option<usize> {
    let pad = usize::from(*plain.last()?);
    (1..=16)
        .contains(&pad)
        .then(|| plain.len().checked_sub(pad))
        .flatten()
}

/// Decrypts an encrypted package with its password into the bytes of the
/// same package in the clear, which [`crate::read_odt`] reads.
///
/// Returns [`OdfError::WrongPassword`] when the password does not open it
/// and [`OdfError::UnknownEncryption`] when its encryption is not one
/// that Desk reads.
pub fn decrypt_package(bytes: &[u8], password: &str) -> Result<Vec<u8>, OdfError> {
    let root = manifest_root(bytes).ok_or(OdfError::Missing("META-INF/manifest.xml"))?;
    let mut entries = Vec::new();
    for entry in root.children_named(MANIFEST, "file-entry") {
        if let Some(data) = entry.child(MANIFEST, "encryption-data") {
            entries.push(encrypted(entry, data)?);
        }
    }
    // The work of the keys of all the streams together is bounded.
    let rounds: u64 = entries
        .iter()
        .map(|e| match e.kdf {
            Kdf::Pbkdf2 { rounds } => u64::from(rounds),
            Kdf::Argon2 { .. } => 0,
        })
        .sum();
    let argon2 = entries
        .iter()
        .filter(|e| matches!(e.kdf, Kdf::Argon2 { .. }))
        .count();
    if rounds > MAX_TOTAL_ROUNDS || argon2 > 1 {
        return Err(OdfError::TooLarge("the work of the keys of the streams"));
    }
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    let read = |archive: &mut ZipArchive<Cursor<&[u8]>>, path: &str, limit: u64| {
        let file = archive.by_name(path)?;
        let mut data = Vec::new();
        file.take(limit + 1).read_to_end(&mut data)?;
        if data.len() as u64 > limit {
            return Err(OdfError::TooLarge("an encrypted stream"));
        }
        Ok::<_, OdfError>(data)
    };
    // The whole package in one stream.
    if let Some(whole) = entries.iter().find(|e| e.path == "encrypted-package") {
        if !whole.gcm {
            return Err(OdfError::UnknownEncryption(
                "a whole package not in GCM".into(),
            ));
        }
        let data = read(&mut archive, &whole.path, MAX_PACKAGE)?;
        let key = key(whole, password)?;
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| OdfError::WrongPassword)?;
        // LibreOffice writes the vector again before the data, and the
        // tag after it.
        let (iv, sealed) = data
            .split_at_checked(12)
            .ok_or_else(|| OdfError::Malformed("encrypted-package is too short".into()))?;
        let nonce = Nonce::try_from(iv)
            .map_err(|_| OdfError::Malformed("a nonce of the wrong size".into()))?;
        let deflated = cipher
            .decrypt(&nonce, sealed)
            .map_err(|_| OdfError::WrongPassword)?;
        return inflate(&deflated, MAX_PACKAGE, "encrypted-package");
    }
    // Each stream on its own: the key differs with each salt, but the
    // password is the same, so one that fails fails them all.
    let names: Vec<String> = archive
        .file_names()
        .filter_map(|n| n.ok().map(|n| n.into_owned()))
        .collect();
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let media_type = mimetype(&mut archive);
    // What is left of the bytes all the streams may take.
    let mut budget = MAX_CLEAR;
    zip.start_file("mimetype", stored)?;
    zip.write_all(media_type.as_bytes())?;
    for name in names {
        if name == "mimetype" || name.ends_with('/') {
            continue;
        }
        if name == "META-INF/manifest.xml" {
            zip.start_file(name.as_str(), deflated)?;
            zip.write_all(clear_manifest(&root).as_bytes())?;
            continue;
        }
        // A stream in the clear beside encrypted ones is not the owner's:
        // anyone could have put it there without the password. Only the
        // hint is kept, which is shown before the password is asked.
        let listed = entries.iter().any(|e| e.path == name);
        if !listed && name != PASSWORD_HINT {
            continue;
        }
        let data = read(&mut archive, &name, budget)?;
        budget = budget.saturating_sub(data.len() as u64);
        let plain = match entries.iter().find(|e| e.path == name) {
            Some(entry) if entry.gcm => {
                return Err(OdfError::UnknownEncryption(
                    "a stream in GCM on its own".into(),
                ));
            }
            Some(entry) => {
                let key = key(entry, password)?;
                let plain = decrypt_cbc(entry, &key, &data)?;
                // Streams are deflated before they are encrypted, but for
                // those already compressed, which are kept as they were.
                match inflate(&plain, budget, &name) {
                    Ok(inflated) => {
                        budget = budget.saturating_sub(inflated.len() as u64);
                        inflated
                    }
                    Err(OdfError::TooLarge(what)) => return Err(OdfError::TooLarge(what)),
                    Err(_) => plain,
                }
            }
            None => data,
        };
        zip.start_file(name.as_str(), deflated)?;
        zip.write_all(&plain)?;
    }
    Ok(zip.finish()?.into_inner())
}

/// The manifest of a package in the clear: the same entries, without
/// their encryption, and without the streams that were in the clear,
/// which [`decrypt_package`] leaves out.
fn clear_manifest(root: &Element) -> String {
    let mut w = crate::xml::Writer::new();
    w.start("manifest:manifest")
        .attr("xmlns:manifest", MANIFEST)
        .attr_opt("manifest:version", root.attr(MANIFEST, "version"));
    for entry in root.children_named(MANIFEST, "file-entry") {
        let Some(path) = entry.attr(MANIFEST, "full-path") else {
            continue;
        };
        let folder = path == "/" || path.ends_with('/');
        let encrypted = entry.child(MANIFEST, "encryption-data").is_some();
        if !folder && !encrypted && path != PASSWORD_HINT {
            continue;
        }
        w.start("manifest:file-entry")
            .attr("manifest:full-path", path)
            .attr_opt("manifest:version", entry.attr(MANIFEST, "version"))
            .attr(
                "manifest:media-type",
                entry.attr(MANIFEST, "media-type").unwrap_or_default(),
            )
            .end();
    }
    w.end();
    w.finish()
}

/// Random bytes for salts and vectors.
fn random<const N: usize>() -> Result<[u8; N], OdfError> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|e| OdfError::Io(std::io::Error::other(e.to_string())))?;
    Ok(bytes)
}

/// Deflates a stream raw, as the encryption of ODF takes it.
fn deflate(bytes: &[u8]) -> Result<Vec<u8>, OdfError> {
    let mut encoder =
        flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(bytes)?;
    Ok(encoder.finish()?)
}

/// Encrypts a package in the clear with a password, each stream on its
/// own in AES-256 CBC with a key from PBKDF2, as ODF 1.3 writes it, and
/// adds the hint of the password in the clear when there is one. The
/// preview of the package goes, since it would show the first page.
pub fn encrypt_package(
    bytes: &[u8],
    password: &str,
    hint: Option<&str>,
) -> Result<Vec<u8>, OdfError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    let root = manifest_root(bytes).ok_or(OdfError::Missing("META-INF/manifest.xml"))?;
    let media_type = mimetype(&mut archive);
    let start = Sha256::digest(password.as_bytes());
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("mimetype", stored)?;
    zip.write_all(media_type.as_bytes())?;
    let mut manifest = crate::xml::Writer::new();
    manifest
        .start("manifest:manifest")
        .attr("xmlns:manifest", MANIFEST)
        .attr("manifest:version", crate::write::VERSION);
    let listed: Vec<&Element> = root.children_named(MANIFEST, "file-entry").collect();
    // The package and its folders, as they were.
    for entry in &listed {
        let Some(path) = entry.attr(MANIFEST, "full-path") else {
            continue;
        };
        if path == "/" || path.ends_with('/') {
            manifest
                .start("manifest:file-entry")
                .attr("manifest:full-path", path)
                .attr_opt("manifest:version", entry.attr(MANIFEST, "version"))
                .attr(
                    "manifest:media-type",
                    entry.attr(MANIFEST, "media-type").unwrap_or_default(),
                )
                .end();
        }
    }
    let names: Vec<String> = archive
        .file_names()
        .filter_map(|n| n.ok().map(|n| n.into_owned()))
        .collect();
    for path in &names {
        if path == "mimetype"
            || path == "META-INF/manifest.xml"
            || path == crate::package::THUMBNAIL
            || path == PASSWORD_HINT
            || path.ends_with('/')
        {
            continue;
        }
        let entry = listed
            .iter()
            .find(|e| e.attr(MANIFEST, "full-path") == Some(path.as_str()));
        let mut data = Vec::new();
        archive.by_name(path)?.read_to_end(&mut data)?;
        let packed = deflate(&data)?;
        let salt = random::<16>()?;
        let iv = random::<16>()?;
        let mut key = [0u8; 32];
        pbkdf2::pbkdf2_hmac::<Sha1>(&start, &salt, ROUNDS, &mut key);
        let checksum = Sha256::digest(packed.get(..1024).unwrap_or(&packed));
        // The padding of XML Encryption, as PKCS #7 writes it.
        let pad = 16 - packed.len() % 16;
        let mut padded = packed;
        padded.extend(std::iter::repeat_n(pad as u8, pad));
        let encryptor = cbc::Encryptor::<Aes256>::new_from_slices(&key, &iv)
            .map_err(|_| OdfError::Malformed("a key of the wrong size".into()))?;
        let cipher = encryptor.encrypt_padded_vec::<NoPadding>(&padded);
        manifest
            .start("manifest:file-entry")
            .attr("manifest:full-path", path)
            .attr_opt(
                "manifest:version",
                entry.and_then(|e| e.attr(MANIFEST, "version")),
            )
            .attr(
                "manifest:media-type",
                entry
                    .and_then(|e| e.attr(MANIFEST, "media-type"))
                    .unwrap_or_default(),
            )
            .attr("manifest:size", &data.len().to_string());
        manifest
            .start("manifest:encryption-data")
            .attr(
                "manifest:checksum-type",
                "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0#sha256-1k",
            )
            .attr("manifest:checksum", &BASE64.encode(checksum));
        manifest
            .start("manifest:algorithm")
            .attr(
                "manifest:algorithm-name",
                "http://www.w3.org/2001/04/xmlenc#aes256-cbc",
            )
            .attr("manifest:initialisation-vector", &BASE64.encode(iv))
            .end();
        manifest
            .start("manifest:start-key-generation")
            .attr(
                "manifest:start-key-generation-name",
                "http://www.w3.org/2000/09/xmldsig#sha256",
            )
            .attr("manifest:key-size", "32")
            .end();
        manifest
            .start("manifest:key-derivation")
            .attr("manifest:key-derivation-name", "PBKDF2")
            .attr("manifest:key-size", "32")
            .attr("manifest:iteration-count", &ROUNDS.to_string())
            .attr("manifest:salt", &BASE64.encode(salt))
            .end();
        manifest.end().end();
        zip.start_file(path.as_str(), stored)?;
        zip.write_all(&cipher)?;
    }
    if let Some(hint) = hint.map(str::trim).filter(|h| !h.is_empty()) {
        manifest
            .start("manifest:file-entry")
            .attr("manifest:full-path", PASSWORD_HINT)
            .attr("manifest:media-type", "text/plain")
            .end();
        zip.start_file(PASSWORD_HINT, deflated)?;
        zip.write_all(hint.as_bytes())?;
    }
    manifest.end();
    zip.start_file("META-INF/manifest.xml", deflated)?;
    zip.write_all(manifest.finish().as_bytes())?;
    Ok(zip.finish()?.into_inner())
}

/// The media type of a package, from its `mimetype`, or that of a text.
fn mimetype(archive: &mut ZipArchive<Cursor<&[u8]>>) -> String {
    let mut text = String::new();
    if let Ok(file) = archive.by_name("mimetype") {
        let _ = file.take(256).read_to_string(&mut text);
    }
    let text = text.trim();
    if text.is_empty() || !text.is_ascii() {
        MEDIA_TYPE.to_owned()
    } else {
        text.to_owned()
    }
}
