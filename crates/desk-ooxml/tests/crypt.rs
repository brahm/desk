// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The password to open of a Word document (W172, EXP-08), read back as
//! [MS-OFFCRYPTO] 2.3.4.10 to 2.3.4.15 has it.

use std::io::Read;

use aes::Aes256;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use cbc::cipher::block_padding::NoPadding;
use cbc::cipher::{BlockModeDecrypt, KeyIvInit};
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha512};

fn sha512(parts: &[&[u8]]) -> Vec<u8> {
    let mut hash = Sha512::new();
    for part in parts {
        hash.update(part);
    }
    hash.finalize().to_vec()
}

fn decrypt(key: &[u8], iv: &[u8], data: &[u8]) -> Vec<u8> {
    let mut buffer = data.to_vec();
    cbc::Decryptor::<Aes256>::new_from_slices(key, &iv[..16])
        .unwrap()
        .decrypt_padded::<NoPadding>(&mut buffer)
        .unwrap();
    buffer
}

/// The value of an attribute after `after` in the XML.
fn attr(xml: &str, after: &str, name: &str) -> Vec<u8> {
    let start = xml.find(after).unwrap();
    let rest = &xml[start..];
    let key = format!(" {name}=\"");
    let at = rest.find(&key).unwrap() + key.len();
    let end = rest[at..].find('"').unwrap();
    BASE64.decode(&rest[at..at + end]).unwrap()
}

/// The package of an encrypted Word document, or none for a wrong
/// password, checking its HMAC.
fn open(bytes: &[u8], password: &str) -> Option<Vec<u8>> {
    let mut file = cfb::CompoundFile::open(std::io::Cursor::new(bytes)).unwrap();
    let mut info = Vec::new();
    file.open_stream("/EncryptionInfo")
        .unwrap()
        .read_to_end(&mut info)
        .unwrap();
    assert_eq!(&info[..8], &[4, 0, 4, 0, 0x40, 0, 0, 0]);
    let xml = std::str::from_utf8(&info[8..]).unwrap();
    assert!(xml.contains("spinCount=\"100000\""));
    let salt = attr(xml, "<p:encryptedKey", "saltValue");
    let utf16: Vec<u8> = password.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut hash = sha512(&[&salt, &utf16]);
    for i in 0u32..100_000 {
        hash = sha512(&[&i.to_le_bytes(), &hash]);
    }
    let key = |block: [u8; 8]| sha512(&[&hash, &block])[..32].to_vec();
    let verifier = decrypt(
        &key([0xfe, 0xa7, 0xd2, 0x76, 0x3b, 0x4b, 0x9e, 0x79]),
        &salt,
        &attr(xml, "<p:encryptedKey", "encryptedVerifierHashInput"),
    );
    let verifier_hash = decrypt(
        &key([0xd7, 0xaa, 0x0f, 0x6d, 0x30, 0x61, 0x34, 0x4e]),
        &salt,
        &attr(xml, "<p:encryptedKey", "encryptedVerifierHashValue"),
    );
    if sha512(&[&verifier[..16]]) != verifier_hash[..64] {
        return None;
    }
    let secret = decrypt(
        &key([0x14, 0x6e, 0x0b, 0xe7, 0xab, 0xac, 0xd0, 0xd6]),
        &salt,
        &attr(xml, "<p:encryptedKey", "encryptedKeyValue"),
    );
    let key_salt = attr(xml, "<keyData", "saltValue");
    let mut stream = Vec::new();
    file.open_stream("/EncryptedPackage")
        .unwrap()
        .read_to_end(&mut stream)
        .unwrap();
    // The HMAC of the encrypted package.
    let hmac_key = decrypt(
        &secret,
        &sha512(&[&key_salt, &[0x5f, 0xb2, 0xad, 0x01, 0x0c, 0xb9, 0xe1, 0xf6]]),
        &attr(xml, "<dataIntegrity", "encryptedHmacKey"),
    );
    let hmac_value = decrypt(
        &secret,
        &sha512(&[&key_salt, &[0xa0, 0x67, 0x7f, 0x02, 0xb2, 0x2c, 0x84, 0x33]]),
        &attr(xml, "<dataIntegrity", "encryptedHmacValue"),
    );
    let mut mac = <Hmac<Sha512> as KeyInit>::new_from_slice(&hmac_key[..64]).unwrap();
    mac.update(&stream);
    assert_eq!(mac.finalize().into_bytes().to_vec(), hmac_value[..64]);
    let size = u64::from_le_bytes(stream[..8].try_into().unwrap()) as usize;
    let mut package = Vec::new();
    for (i, segment) in stream[8..].chunks(4096).enumerate() {
        let iv = sha512(&[&key_salt, &(i as u32).to_le_bytes()]);
        package.extend(decrypt(&secret, &iv, segment));
    }
    package.truncate(size);
    Some(package)
}

#[test]
fn exp_08_a_word_document_takes_a_password_to_open() {
    // A package of more than one segment, whose last is not whole.
    let package: Vec<u8> = (0..10_000u32).map(|i| (i * 7 % 251) as u8).collect();
    let bytes = desk_ooxml::encrypt_docx(&package, "pão").unwrap();
    assert_eq!(
        &bytes[..8],
        &[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]
    );
    assert_eq!(open(&bytes, "pão").as_deref(), Some(package.as_slice()));
    assert_eq!(open(&bytes, "pao"), None);
    // The storage that names the transform, as Word writes it.
    let file = cfb::CompoundFile::open(std::io::Cursor::new(&bytes)).unwrap();
    assert!(file.exists("/\u{6}DataSpaces/TransformInfo/StrongEncryptionTransform/\u{6}Primary"));
    assert!(file.exists("/\u{6}DataSpaces/DataSpaceMap"));
}
