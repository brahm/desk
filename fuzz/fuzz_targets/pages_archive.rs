// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The reader of the archives of the current Pages (W169) and their
//! mapping to the model, from the bytes of an archive uncompressed: its
//! objects, their messages and the references between them must not
//! panic, and an imported document must write as ODT and read back. The
//! bytes are compressed before they are read, so the fuzzer reaches the
//! objects rather than the compression, which its own tests cover.

#![no_main]

use desk_filters::{read_odt, write_odt};
use desk_iwork::iwa::{Archive, pages, snappy};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut archive = Archive::new();
    if archive.add(&snappy::compress(data)).is_err() {
        return;
    }
    let Ok(source) = pages::read(&archive) else {
        return;
    };
    let Ok(document) = desk_filters::pages::import(&source) else {
        return;
    };
    let written = write_odt(&document).expect("an imported document writes as ODT");
    read_odt(&written).expect("a document Desk wrote reads back");
});
