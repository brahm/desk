#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Checks the logic of the local review in scripts/review.py: matches,
kit_files, classify and verdict (B-109), and the two holes of S-001
(B-110).

Usage: scripts/test-review.py

Each case replaces the git and file reads of review.py with fixed
answers, so the checks run without a repository of their own.
"""
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import review  # noqa: E402

failures = []


def check(name, got, want):
    if got != want:
        failures.append(f'{name}: got {got!r}, expected {want!r}')


# matches: ** for any folders, none included; * within one name.
for path, glob, want in [
    ('a.py', '**/*.py', True),
    ('src/x/a.py', '**/*.py', True),
    ('src/a.py', '*.py', False),
    ('.github/workflows/ci.yml', '.github/**', True),
    ('scripts/review.py', 'scripts/*.py', True),
    ('scripts/x/review.py', 'scripts/*.py', False),
    ('docs/a.md', 'docs/?.md', True),
]:
    check(f'matches({path!r}, {glob!r})', review.matches(path, glob), want)

# kit_files: the list is always the base's. A change that raises the
# version line of docs/kit.md and lists its own files must not make them
# count as the kit's (S-001).
files = {
    ('docs/kit.md', 'base'): '| Kit version | 2.0.8 |\n',
    ('docs/kit.md', 'head'): '| Kit version | 9.9.9 |\n',
    (review.KIT_FILES, 'base'): 'scripts/a.py\tid-a\n',
    (review.KIT_FILES, 'head'): 'scripts/a.py\tid-a\nscripts/evil.py\tid-evil\n',
}
review.shown = lambda path, ref=None: files.get((path, ref), '')
check('kit_files with a raised version', review.kit_files('base', 'head'), {'scripts/a.py': 'id-a'})


def classify(rows, conf=None, kit=None, blobs=None):
    """classify() on numstat rows, with the settings and the kit given."""
    review.git = lambda *args, check=True: 'merge' if args[0] == 'merge-base' else '\0'.join(rows) + '\0'
    review.settings = lambda: conf or {}
    review.kit_files = lambda merge, head=None: kit or {}
    review.blob = lambda path, head=None: (blobs or {}).get(path, 'other')
    return review.classify('base', 'head')


reasons, lines, kit = classify(['3\t2\tsrc/a.rs', '10\t0\tREADME.md'], {'ci_review': True})
check('classify counts code, not prose', (reasons, lines, kit), ([], 5, []))
reasons, lines, _ = classify(['-\t-\tassets/icon.png'], {'ci_review': True})
check('classify counts a binary file as changed code', lines > 0, True)
reasons, _, _ = classify(['1\t0\t.github/workflows/ci.yml'],
                         {'ci_review': True, 'sensitive_paths': ['.github/**']})
check('classify names a sensitive path', reasons, ['.github/workflows/ci.yml is a sensitive path (.github/**)'])
reasons, _, _ = classify(['1\t0\tCargo.lock'], {'ci_review': True})
check('classify names a dependency', reasons, ['Cargo.lock changes the dependencies'])
reasons, _, _ = classify(['1\t0\tsrc/a.rs'], {})
check('classify asks a review without the automatic one', reasons[0].startswith('the pull requests have no'), True)
reasons, lines, kit = classify(['4\t0\tscripts/k.py'], {'ci_review': True},
                               kit={'scripts/k.py': 'id-k'}, blobs={'scripts/k.py': 'id-k'})
check('classify leaves out a file of the kit as copied', (lines, kit), (0, ['scripts/k.py']))
reasons, lines, _ = classify(['300\t0\tsrc/a.rs'], {'ci_review': True})
check('classify asks a review past the lines', reasons[0].startswith('300 lines of code changed'), True)


def verdict(ledger, reasons, lines, last):
    """verdict() with the ledger, the classification and the last run given."""
    review.base_ref = lambda given=None: 'base'
    review.fingerprint = lambda base, head=None: 'print'
    review.read_ledger = lambda: ledger
    review.classify = lambda base, head=None, ci_review=None: (reasons, lines, [])
    review.last_checks = lambda: last
    return review.verdict()


reviewed = [{'source': 'local', 'fingerprint': 'print', 'open_blocking': '0'}]
passed = {'current': True, 'result': 'pass'}
partial = {'current': True, 'result': 'partial', 'step': 'the Rust checks'}
check('verdict lets a reviewed change through', verdict(reviewed, [], 10, passed), None)
check('verdict refuses a change with no review it needs',
      (verdict([], ['300 lines'], 300, passed) or '').startswith('this change has no code review'), True)
check('verdict refuses findings left open',
      (verdict([dict(reviewed[0], open_blocking='1')], [], 10, passed) or '').startswith('the last review'), True)
check('verdict lets a partial run through when no code changed', verdict(reviewed, [], 0, partial), None)
check('verdict refuses a partial run on code',
      (verdict(reviewed, [], 1, partial) or '').startswith('scripts/check-all.sh left out steps'), True)
check('verdict refuses a run of another change',
      (verdict(reviewed, [], 1, dict(passed, current=False)) or '').startswith('scripts/check-all.sh has not'), True)

for f in failures:
    print(f, file=sys.stderr)
sys.exit(1 if failures else 0)
