// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The password to open a Word document (W172, EXP-08): the agile
//! encryption of ECMA-376 that Word 2010 and later write, as
//! [MS-OFFCRYPTO] section 2.3.4.10 has it.
//!
//! The package goes whole, in segments of 4096 bytes, into the stream
//! `EncryptedPackage` of a compound file, encrypted with AES-256 in CBC
//! under a key of its own. The stream `EncryptionInfo` keeps that key
//! encrypted with one derived from the password by SHA-512, 100 000
//! times, with a verifier that tells a wrong password, and an HMAC of
//! the encrypted package. The `DataSpaces` storage names the transform,
//! as Word writes it.

use std::io::{Cursor, Write};

use aes::Aes256;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use cbc::cipher::block_padding::NoPadding;
use cbc::cipher::{BlockModeEncrypt, KeyIvInit};
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha512};

use crate::error::OoxmlError;

/// The times the hash of the password is hashed again, as Word does.
const SPIN_COUNT: u32 = 100_000;

/// The bytes of a segment of the package.
const SEGMENT: usize = 4096;

/// The block keys of [MS-OFFCRYPTO] 2.3.4.11 and 2.3.4.14.
const VERIFIER_INPUT: [u8; 8] = [0xfe, 0xa7, 0xd2, 0x76, 0x3b, 0x4b, 0x9e, 0x79];
const VERIFIER_VALUE: [u8; 8] = [0xd7, 0xaa, 0x0f, 0x6d, 0x30, 0x61, 0x34, 0x4e];
const KEY_VALUE: [u8; 8] = [0x14, 0x6e, 0x0b, 0xe7, 0xab, 0xac, 0xd0, 0xd6];
const HMAC_KEY: [u8; 8] = [0x5f, 0xb2, 0xad, 0x01, 0x0c, 0xb9, 0xe1, 0xf6];
const HMAC_VALUE: [u8; 8] = [0xa0, 0x67, 0x7f, 0x02, 0xb2, 0x2c, 0x84, 0x33];

fn random<const N: usize>() -> Result<[u8; N], OoxmlError> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes)
        .map_err(|e| OoxmlError::Malformed(format!("no random bytes: {e}")))?;
    Ok(bytes)
}

fn sha512(parts: &[&[u8]]) -> [u8; 64] {
    let mut hash = Sha512::new();
    for part in parts {
        hash.update(part);
    }
    hash.finalize().into()
}

/// AES-256 in CBC of data whose length is a multiple of 16, padded with
/// zeros otherwise, as the agile encryption pads.
fn encrypt(key: &[u8; 32], iv: &[u8], data: &[u8]) -> Result<Vec<u8>, OoxmlError> {
    let mut buffer = data.to_vec();
    buffer.resize(data.len().div_ceil(16) * 16, 0);
    let iv: [u8; 16] = iv
        .get(..16)
        .and_then(|iv| iv.try_into().ok())
        .ok_or_else(|| OoxmlError::Malformed("a vector of fewer than 16 bytes".into()))?;
    let length = buffer.len();
    cbc::Encryptor::<Aes256>::new(key.into(), &iv.into())
        .encrypt_padded::<NoPadding>(&mut buffer, length)
        .map_err(|_| OoxmlError::Malformed("the data could not be encrypted".into()))?;
    Ok(buffer)
}

/// The key that encrypts with a block key, from the hash of the password
/// ([MS-OFFCRYPTO] 2.3.4.11).
fn derived(hash: &[u8; 64], block: &[u8]) -> [u8; 32] {
    let full = sha512(&[hash, block]);
    let mut key = [0; 32];
    key.copy_from_slice(full.get(..32).unwrap_or(&[0; 32]));
    key
}

/// The hash of a password with a salt, hashed again `SPIN_COUNT` times.
fn password_hash(password: &str, salt: &[u8]) -> [u8; 64] {
    let utf16: Vec<u8> = password.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut hash = sha512(&[salt, &utf16]);
    for i in 0..SPIN_COUNT {
        hash = sha512(&[&i.to_le_bytes(), &hash]);
    }
    hash
}

/// A string of UTF-16 with its length in bytes before it, padded to four
/// bytes (UNICODE-LP-P4 of [MS-OFFCRYPTO] 2.1.2).
///
/// The texts are the few names of the data spaces, far shorter than a
/// `u32`.
fn unicode_lp_p4(out: &mut Vec<u8>, text: &str) {
    let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    out.extend_from_slice(&u32::try_from(bytes.len()).unwrap_or(0).to_le_bytes());
    out.extend_from_slice(&bytes);
    out.resize(out.len().div_ceil(4) * 4, 0);
}

fn versions(out: &mut Vec<u8>) {
    // The reader, updater and writer versions, 1.0 each.
    for _ in 0..3 {
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
    }
}

/// The streams of the `DataSpaces` storage that name the encryption
/// ([MS-OFFCRYPTO] 2.1.5 to 2.1.8), by their paths.
fn data_spaces() -> Vec<(&'static str, Vec<u8>)> {
    let mut version = Vec::new();
    unicode_lp_p4(&mut version, "Microsoft.Container.DataSpaces");
    versions(&mut version);

    let mut entry = Vec::new();
    entry.extend_from_slice(&1u32.to_le_bytes());
    entry.extend_from_slice(&0u32.to_le_bytes());
    unicode_lp_p4(&mut entry, "EncryptedPackage");
    unicode_lp_p4(&mut entry, "StrongEncryptionDataSpace");
    let mut map = Vec::new();
    map.extend_from_slice(&8u32.to_le_bytes());
    map.extend_from_slice(&1u32.to_le_bytes());
    map.extend_from_slice(&u32::try_from(entry.len() + 4).unwrap_or(0).to_le_bytes());
    map.extend_from_slice(&entry);

    let mut space = Vec::new();
    space.extend_from_slice(&8u32.to_le_bytes());
    space.extend_from_slice(&1u32.to_le_bytes());
    unicode_lp_p4(&mut space, "StrongEncryptionTransform");

    let mut id = Vec::new();
    unicode_lp_p4(&mut id, "{FF9A3F03-56EF-4613-BDD5-5A41C1D07246}");
    let mut primary = Vec::new();
    primary.extend_from_slice(&u32::try_from(8 + id.len()).unwrap_or(0).to_le_bytes());
    primary.extend_from_slice(&1u32.to_le_bytes());
    primary.extend_from_slice(&id);
    unicode_lp_p4(&mut primary, "Microsoft.Container.EncryptionTransform");
    versions(&mut primary);
    // EncryptionTransformInfo: no name, block size and mode 0, and the
    // reserved 4.
    primary.extend_from_slice(&0u32.to_le_bytes());
    primary.extend_from_slice(&0u32.to_le_bytes());
    primary.extend_from_slice(&0u32.to_le_bytes());
    primary.extend_from_slice(&4u32.to_le_bytes());

    vec![
        ("/\u{6}DataSpaces/Version", version),
        ("/\u{6}DataSpaces/DataSpaceMap", map),
        (
            "/\u{6}DataSpaces/DataSpaceInfo/StrongEncryptionDataSpace",
            space,
        ),
        (
            "/\u{6}DataSpaces/TransformInfo/StrongEncryptionTransform/\u{6}Primary",
            primary,
        ),
    ]
}

/// The attributes of AES-256 in CBC with SHA-512 that both descriptions of
/// keys share.
const CIPHER: &str = "saltSize=\"16\" blockSize=\"16\" keyBits=\"256\" hashSize=\"64\" \
    cipherAlgorithm=\"AES\" cipherChaining=\"ChainingModeCBC\" hashAlgorithm=\"SHA512\"";

/// Encrypts a Word package (`.docx`) with a password to open it, as Word
/// does: the bytes of a compound file that Word, LibreOffice and Pages
/// open with the password.
pub fn encrypt_docx(package: &[u8], password: &str) -> Result<Vec<u8>, OoxmlError> {
    let secret: [u8; 32] = random()?;
    let key_salt: [u8; 16] = random()?;
    let password_salt: [u8; 16] = random()?;

    // The package, segment by segment, after its length.
    let mut encrypted = Vec::with_capacity(package.len() + 24);
    let size = u64::try_from(package.len())
        .map_err(|_| OoxmlError::Malformed("the package is too large".into()))?;
    encrypted.extend_from_slice(&size.to_le_bytes());
    for (i, segment) in package.chunks(SEGMENT).enumerate() {
        let index = u32::try_from(i)
            .map_err(|_| OoxmlError::Malformed("the package is too large".into()))?;
        let iv = sha512(&[&key_salt, &index.to_le_bytes()]);
        encrypted.extend(encrypt(&secret, &iv, segment)?);
    }

    // The HMAC of the encrypted package, under a key of its own.
    let hmac_key: [u8; 64] = random()?;
    let mut mac = <Hmac<Sha512> as KeyInit>::new_from_slice(&hmac_key)
        .map_err(|_| OoxmlError::Malformed("the HMAC takes no key".into()))?;
    mac.update(&encrypted);
    let hmac_value = mac.finalize().into_bytes();
    let encrypted_hmac_key = encrypt(&secret, &sha512(&[&key_salt, &HMAC_KEY]), &hmac_key)?;
    let encrypted_hmac_value = encrypt(&secret, &sha512(&[&key_salt, &HMAC_VALUE]), &hmac_value)?;

    // The key of the package under the password, with the verifier.
    let hash = password_hash(password, &password_salt);
    let verifier: [u8; 16] = random()?;
    let verifier_input = encrypt(&derived(&hash, &VERIFIER_INPUT), &password_salt, &verifier)?;
    let verifier_value = encrypt(
        &derived(&hash, &VERIFIER_VALUE),
        &password_salt,
        &sha512(&[&verifier]),
    )?;
    let key_value = encrypt(&derived(&hash, &KEY_VALUE), &password_salt, &secret)?;

    let b64 = |bytes: &[u8]| BASE64.encode(bytes);
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
         <encryption xmlns=\"http://schemas.microsoft.com/office/2006/encryption\" \
         xmlns:p=\"http://schemas.microsoft.com/office/2006/keyEncryptor/password\" \
         xmlns:c=\"http://schemas.microsoft.com/office/2006/keyEncryptor/certificate\">\
         <keyData {CIPHER} saltValue=\"{}\"/>\
         <dataIntegrity encryptedHmacKey=\"{}\" encryptedHmacValue=\"{}\"/>\
         <keyEncryptors><keyEncryptor uri=\"http://schemas.microsoft.com/office/2006/keyEncryptor/password\">\
         <p:encryptedKey spinCount=\"{SPIN_COUNT}\" {CIPHER} saltValue=\"{}\" \
         encryptedVerifierHashInput=\"{}\" encryptedVerifierHashValue=\"{}\" \
         encryptedKeyValue=\"{}\"/></keyEncryptor></keyEncryptors></encryption>",
        b64(&key_salt),
        b64(&encrypted_hmac_key),
        b64(&encrypted_hmac_value),
        b64(&password_salt),
        b64(&verifier_input),
        b64(&verifier_value),
        b64(&key_value),
    );
    let mut info = Vec::with_capacity(xml.len() + 8);
    // Version 4.4, the agile encryption, and its reserved flags.
    info.extend_from_slice(&4u16.to_le_bytes());
    info.extend_from_slice(&4u16.to_le_bytes());
    info.extend_from_slice(&0x40u32.to_le_bytes());
    info.extend_from_slice(xml.as_bytes());

    let mut file =
        cfb::CompoundFile::create_with_version(cfb::Version::V3, Cursor::new(Vec::new()))?;
    file.create_storage_all("/\u{6}DataSpaces/DataSpaceInfo")?;
    file.create_storage_all("/\u{6}DataSpaces/TransformInfo/StrongEncryptionTransform")?;
    for (path, bytes) in data_spaces() {
        file.create_stream(path)?.write_all(&bytes)?;
    }
    file.create_stream("/EncryptionInfo")?.write_all(&info)?;
    file.create_stream("/EncryptedPackage")?
        .write_all(&encrypted)?;
    file.flush()?;
    Ok(file.into_inner().into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_streams_of_the_data_spaces_have_the_lengths_word_writes() {
        let streams = data_spaces();
        // The lengths that Word writes in an encrypted document.
        let lengths: Vec<usize> = streams.iter().map(|(_, b)| b.len()).collect();
        assert_eq!(lengths, vec![76, 112, 64, 200]);
    }
}
