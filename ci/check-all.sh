#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

# Runs every check of the CI on the working tree, in the same order, and
# stops at the first that fails. Run it before opening or updating a pull
# request; ci/setup-env.sh installs what it needs.
#
# The fuzz targets run for FUZZ_SECONDS each, 30 by default; the CI runs
# them for longer.

set -euo pipefail
cd "$(dirname "$0")/.."

# Keep in sync with rust-version in Cargo.toml.
msrv=1.98

step() {
    printf '\n==> %s\n' "$1"
}

step 'Formatting'
cargo fmt --all --check
cargo fmt --manifest-path fuzz/Cargo.toml --check
step 'Clippy'
cargo clippy --workspace --all-targets --locked -- --deny warnings
step 'Tests'
cargo test --workspace --locked
step 'Documentation'
RUSTDOCFLAGS='--deny warnings' cargo doc --workspace --no-deps --locked
step 'Dependency rules'
ci/check-deps.sh
step 'Backlog register and notes in the code'
python3 ci/check-backlog.py
step 'ODF extensions defined'
python3 ci/check-extensions.py
step 'Parity with Pages'
cargo run --locked --quiet --package desk-testkit --bin desk-parity -- --check-readme
step "Minimum Rust version ($msrv)"
cargo "+$msrv" check --workspace --all-targets --locked
step 'Translations'
ci/update-translations.sh --check
ci/update-help.sh --check
step 'Desktop files'
desktop-file-validate data/*.desktop
appstreamcli validate --no-net --pedantic data/*.metainfo.xml
step 'UI tests'
ci/ui-test.sh
step 'ODF validation'
ci/validate-odf.sh
step 'Fuzzing'
ci/fuzz.sh "${FUZZ_SECONDS:-30}"
step 'Licenses and advisories of dependencies'
cargo deny check
step 'REUSE compliance'
reuse lint

printf '\nAll checks passed.\n'
