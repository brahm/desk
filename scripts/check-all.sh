#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

# Runs every check of the CI on the working tree, in the same order, and
# stops at the first that fails. Run it once before opening or updating a
# pull request. The checks of the project's language (format, lint, tests,
# documentation with warnings as errors) go in scripts/project-checks.sh.

set -euo pipefail
cd "$(dirname "$0")/.."

step() {
    current=$1
    printf '\n==> %s\n' "$1"
}

# The result is left for the state report and the review gate, with the
# fingerprint of the change (scripts/review.py checked).
current='-'
record() {
    local code=$?
    python3 scripts/review.py checked "$([ "$code" = 0 ] && echo pass || echo fail)" --step "$current" \
        >/dev/null 2>&1 || true
}
trap record EXIT

# The checks of the project's language, which the project owns and an
# update of the kit never replaces.
[ ! -f scripts/project-checks.sh ] || . scripts/project-checks.sh

step 'Backlog register'
python3 scripts/check-backlog.py

step 'Dashboard sources'
python3 scripts/dashboard.py --check

step 'Security register'
python3 scripts/security.py check

step 'Second Brain: notes and their index'
python3 scripts/brain.py check

step 'Pages: links, ids and the decision log'
python3 scripts/check-docs.py

step 'Prose of the pages this change touches'
python3 scripts/check-prose.py

step 'Evidence of the items done'
python3 scripts/check-evidence.py

if command -v reuse >/dev/null; then
    step 'REUSE compliance'
    reuse lint
else
    printf '\n(reuse is not installed: skipping the licence check; the CI runs it)\n'
fi

printf '\nAll checks passed.\n'
