#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

# The checks of Desk's own code and apps, one step each, in the order of the
# CI (.github/workflows/ci.yml). Then the registers of security and of the
# Second Brain, and the test of the review gate's extension for `gh api`
# (docs/lessons.md, L-001). scripts/check-all.sh runs them first;
# ci/setup-env.sh installs what they need. This file is the
# project's: an update of the kit never replaces it.
#
# The fuzz targets run for FUZZ_SECONDS each, 30 by default; the CI runs
# them for longer. KIT_ONLY=1 skips the checks of the code, for a change
# that touches none.

set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
type step >/dev/null 2>&1 || step() { printf '\n==> %s\n' "$1"; }

# Keep in sync with rust-version in Cargo.toml.
msrv=1.98

if [ -z "${KIT_ONLY:-}" ]; then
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
fi

# The kit's checks.yml no longer runs these two in CI, so project.yml runs
# them here; scripts/check-all.sh, which sources this file, runs them itself.
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
    step 'Security register'
    python3 scripts/security.py check
    step 'Second Brain'
    python3 scripts/brain.py check
fi
step 'Review gate'
python3 scripts/test-review-gate.py
