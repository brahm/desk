#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Checks that every item done in the inventory points to its evidence.

Usage: scripts/check-evidence.py [--list] [--init]

An item counts as done when its scope is In, its status Done and its
review `-` (docs/inventory/README.md). Its evidence is one of:

  - a test that cites the id of the item (`F-012`), in a comment, a name
    or a string: a file under a folder named test, tests, __tests__ or
    e2e, or named like test_x, x_test, x.test, x.spec, XTest or tests.rs,
    or a `#[cfg(test)] mod tests { ... }` written inside a Rust file (a
    `mod tests;` that points to another file counts only there);
  - a file whose name holds the id, outside docs/specs: a parity
    document or a capture (`docs/parity/F-012-export.md`,
    `F-012-screen.png`).

When an item done has a specification (`docs/specs/F-012-*.md`), each of
its acceptance criteria (`AC-n`) is cited by a test on one line with the
id of the item (`F-012 AC-2`).

The items that were done before this check existed are not asked for
evidence: the first run in a project started writes them to
docs/inventory/legacy.txt, to be committed. In CI (the variable CI set)
a missing list is not written but fails, so that a list never committed
cannot excuse every item; --init writes it there too. An id leaves that list when the item gets its evidence; none
is added to it by hand.

--list prints, for each item done, its evidence or that it is legacy.

A project started that runs no check of its own language (no step in
scripts/project-checks.sh) gets a warning: no test runs, so
no item can show that it works. It becomes a failure with the kit 2.0.
"""
import os
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
INVENTORY = ROOT / 'docs' / 'inventory'
LEGACY = INVENTORY / 'legacy.txt'
SPECS = ROOT / 'docs' / 'specs'
SKIP_DIRS = {'.git', 'graphify-out', 'node_modules', 'target', 'dist', 'build', '_site', 'vendor', '.venv', 'venv',
             '__pycache__', 'LICENSES'}
TEST_DIRS = {'test', 'tests', '__tests__', 'e2e'}
TEST_NAME = re.compile(r'^test_|_test\.|\.test\.|\.spec\.|_spec\.|[a-z0-9]Tests?\.|^tests?\.rs$')
# A module of unit tests written in a Rust file: its attribute, maybe others, then `mod name {`.
RUST_TESTS = re.compile(r'#\[cfg\(test\)\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{')
CRITERION = re.compile(r'^\s*[-*]?\s*(AC-\d+)\b', re.M)
LEGACY_HEAD = ('# Items done before scripts/check-evidence.py existed, written by its first run.\n'
               '# They are not asked for evidence. An id leaves when its item gets its evidence;\n'
               '# none is added by hand.\n')


def files():
    """The files of the repository: what git lists (tracked and new), else the tree outside SKIP_DIRS."""
    try:
        out = subprocess.run(['git', '-C', str(ROOT), 'ls-files', '-co', '--exclude-standard', '-z'],
                             capture_output=True, text=True, timeout=60, check=True).stdout
        listed = [ROOT / name for name in out.split('\0') if name]
    except (OSError, subprocess.SubprocessError):
        listed = [p for p in ROOT.rglob('*')]
    return sorted(p for p in listed if p.is_file() and not p.is_symlink()
                  and not SKIP_DIRS & set(p.relative_to(ROOT).parts))


def rel(path):
    return path.relative_to(ROOT).as_posix()


def is_test(path):
    parts = path.relative_to(ROOT).parts
    return parts[0] != 'docs' and (bool(TEST_DIRS & set(parts[:-1])) or bool(TEST_NAME.search(path.name)))


def rust_tests(text):
    """The text of the `#[cfg(test)]` modules written in a Rust file, each up to the brace that closes
    it; '' when there is none. The rest of the file is code, not a test."""
    out = []
    for m in RUST_TESTS.finditer(text):
        depth, end = 1, m.end()
        while depth and end < len(text):
            depth += {'{': 1, '}': -1}.get(text[end], 0)
            end += 1
        out.append(text[m.start():end])
    return '\n'.join(out)


def done_items():
    """The ids of the items that count as done, in the order of the inventory."""
    ids = []
    for track in sorted(INVENTORY.glob('*.tsv')):
        lines = [l for l in track.read_text(encoding='utf-8').splitlines() if l and not l.startswith('#')]
        if not lines:
            continue
        head = lines[0].split('\t')
        for line in lines[1:]:
            row = dict(zip(head, line.split('\t')))
            if row.get('scope') == 'In' and row.get('status') == 'Done' and row.get('review') == '-':
                ids.append(row['id'])
    return ids


def read_legacy():
    if not LEGACY.exists():
        return None
    return [l.strip() for l in LEGACY.read_text(encoding='utf-8').splitlines() if l.strip() and not l.startswith('#')]


def not_started():
    rules = ROOT / 'AGENTS.md'
    return rules.exists() and '<!-- kit:not-started begin -->' in rules.read_text(encoding='utf-8')


NO_TESTS = ('the project runs no check of its language: add its tests to scripts/project-checks.sh, '
            'as its comment says, so that an item can show that it works (a warning now; a failure from kit 2.0)')


def runs_tests():
    """Whether the project runs a check of its own: a step in scripts/project-checks.sh,
    or, in a project of kit 1.x, a step of check-all.sh before the checks of the kit."""
    found = False
    for name, cut in (('project-checks.sh', None), ('check-all.sh', "step 'Backlog register'")):
        try:
            text = (ROOT / 'scripts' / name).read_text(encoding='utf-8')
        except OSError:
            continue
        found = True
        own = text.split(cut)[0] if cut else text
        if re.search(r"^\s*step\s+['\"]", own, re.M):
            return True
    return not found            # no script to judge: say nothing


def survey():
    """The items done, the evidence of each (a path, or None) and the text of the tests."""
    items = done_items()
    all_files = files()
    tests = {}
    for path in all_files:
        if not is_test(path) and path.suffix != '.rs':
            continue
        try:
            text = path.read_text(encoding='utf-8')
        except (UnicodeDecodeError, OSError):
            continue
        if is_test(path):
            tests[path] = text
        else:                               # the unit tests of Rust live in the module they test
            body = rust_tests(text)
            if body:
                tests[path] = body

    def evidence(item):
        """The first file that is evidence of the item, or None."""
        cited = re.compile(rf'(?<![\w-]){re.escape(item)}(?![\w-])')
        for path, text in tests.items():
            if cited.search(text):
                return path
        for path in all_files:
            if cited.search(path.name) and SPECS not in path.parents and INVENTORY not in path.parents:
                return path
        return None

    return items, {item: evidence(item) for item in items}, tests


def coverage():
    """For the state report and the dashboard: the items done, how many have evidence, how many are
    legacy and how many lack it; None before the project is started or before the first run."""
    legacy = read_legacy()
    if not_started() or legacy is None:
        return None
    items, found, _ = survey()
    shown = sum(f is not None for f in found.values())
    old = sum(found[i] is None and i in legacy for i in items)
    return {'done': len(items), 'evidence': shown, 'legacy': old, 'missing': len(items) - shown - old}


def main():
    listing = '--list' in sys.argv[1:]
    if not_started():
        print('The project has not been started: its inventory is the example of the template.')
        return
    items, found, tests = survey()
    specs = SPECS
    if not runs_tests():
        print(f'warning: {NO_TESTS}', file=sys.stderr)
    legacy = read_legacy()
    if legacy is None:
        legacy = [item for item in items if found[item] is None]
        if legacy and os.environ.get('CI') and '--init' not in sys.argv[1:]:
            sys.exit(f'docs/inventory/legacy.txt is missing and {len(legacy)} item(s) done have no evidence: '
                     'run scripts/check-evidence.py on your computer and commit the list it writes')
        LEGACY.write_text(LEGACY_HEAD + ''.join(f'{i}\n' for i in legacy), encoding='utf-8')
        print(f'docs/inventory/legacy.txt written: {len(legacy)} item(s) done before this check '
              'are not asked for evidence. Commit it.')

    problems = []
    for item in items:
        if found[item] is None and item not in legacy:
            problems.append(f'{item} is Done and nothing shows it works: cite {item} in the test that checks it, '
                            f'or add a parity document or a capture named after it (docs/verification.md)')
        if found[item] is None or item in legacy:
            continue
        for page in sorted(specs.glob(f'{item}-*.md')):
            for ac in dict.fromkeys(CRITERION.findall(page.read_text(encoding='utf-8'))):
                line = re.compile(rf'(?<![\w-]){re.escape(item)}(?![\w-]).*(?<![\w-]){ac}(?!\d)')
                if not any(line.search(text) for text in tests.values()):
                    problems.append(f'{rel(page)}: {ac} is cited by no test; cite "{item} {ac}" '
                                    'in the test that checks it')
    stale = [i for i in legacy if found.get(i) is not None]
    if stale:
        print(f'docs/inventory/legacy.txt: {", ".join(stale)} now have evidence; take them out of the list.')

    if listing:
        for item in items:
            shown = rel(found[item]) if found[item] else 'legacy' if item in legacy else '-'
            print(f'{item}\t{shown}')
    if problems:
        print('\n'.join(problems), file=sys.stderr)
        sys.exit(1)
    shown = sum(found[i] is not None for i in items)
    print(f'{len(items)} items done: {shown} with evidence, {len(items) - shown} legacy')


if __name__ == '__main__':
    main()
