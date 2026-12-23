#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

# The checks of Desk's own code and apps, one step each, in the order of the
# CI (.github/workflows/ci.yml), then the test of the review gate's
# extension for `gh api` (docs/lessons.md, L-001) and the check of the
# shared functions (D-058), and the prose of the commit messages (L-004).
# scripts/check-all.sh runs them first; ci/setup-env.sh installs what they need. This file is
# the project's: an update of the kit never replaces it.
#
# The fuzz targets run for FUZZ_SECONDS each, 30 by default; the CI runs
# them for longer. KIT_ONLY=1 skips the checks of the code, for a change
# that touches none; check-all.sh then records a partial run.

set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
type step >/dev/null 2>&1 || step() { printf '\n==> %s\n' "$1"; }
type skip >/dev/null 2>&1 || skip() { printf '\n(skipped: %s)\n' "$1"; }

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
else
    skip 'the checks of the Rust code and the apps (KIT_ONLY=1)'
fi

step 'Review gate'
python3 scripts/test-review-gate.py
python3 scripts/test-review.py

# The update of the kit merges from the template the project began with
# (B-218).
step 'Update of the kit'
python3 scripts/test-update-kit.py

# Every row in scope of the inventory is named by a function of
# corpus/shared-functions.tsv, so that what two apps share is built once
# (D-058), and the counts and the validation of the code are current.
step 'Shared functions'
python3 corpus/inventory/test_shared.py
python3 corpus/inventory/shared.py --check

# The shared window reads the profile of an app and never asks which app
# is running (D-058, rule 34; docs/specs/B-165-shared-window.md, AC-2).
step 'No app named in desk-ui'
python3 ci/check-app-names.py

# The frame of the window is built once, in desk-ui; an app brings its
# area through its profile (docs/specs/B-165-tables-in-the-shared-window.md,
# AC-3).
step 'Only desk-ui builds the window'
python3 ci/check-app-frame.py

# Each doc comment stands over what it describes (L-012).
step 'Doc comments in their places'
python3 ci/check-comments.py

# Every approved mockup of docs/mockups has its row of screens.tsv, and
# every change a row names is in changes.tsv (D-064).
step 'Approved mockups'
python3 docs/interface/mockups/store.py --check

# The forecast of the dashboard counts the days of the roadmap (L-003).
step 'Forecast follows the roadmap'
python3 ci/check-forecast.py

# The CI reads the commit messages of a pull request without their
# trailers (checks.yml), so this step reads them the same way (L-004).
if git rev-parse --quiet --verify origin/main >/dev/null \
    && [ -n "$(git log --no-merges --format=%h origin/main..HEAD)" ]; then
    step 'Prose of the commit messages'
    git log --no-merges --format='%B' origin/main..HEAD \
        | grep -v -E '^(Co-Authored-By|Claude-Session|Signed-off-by): ' \
        | python3 scripts/check-prose.py --stdin 'the commit messages'
fi
