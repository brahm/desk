#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Fails when the shared code of desk-ui names an app or asks which one runs.

An app is a profile (crates/desk-ui/src/profile.rs), and a component reads
it: no shared code asks which app is running (D-058, D-059, rule 34;
docs/specs/B-165-shared-window.md, AC-2). The tests may name an app, and
so may a comment.

    python3 ci/check-app-names.py
"""

import os
import re
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'crates', 'desk-ui', 'src')

# The id or the name of an app in a string, a question about the id, a
# function named after an app, and a question about the part that only one
# app has (B-195).
NAMES = re.compile(
    r'Desk\.(Writer|Tables|Slides)'
    r'|"[^"]*Desk (Writer|Tables|Slides)'
    r'|\.id\s*\.\s*(ends_with|starts_with|contains)\s*\('
    r'|\b(is|run|for)_(writer|tables|slides)\s*\('
    r'|\bslides\.is_(some|none)\s*\('
)
TEST_MODULE = re.compile(r'#\[cfg\(test\)\]\s*\n\s*(?:pub(?:\([a-z]+\))? )?mod (\w+)\s*([;{])')


def shared_code(text):
    """The lines of a file with their numbers, up to its first inline test
    module: the files of desk-ui keep their tests last."""
    cut = len(text)
    for found in TEST_MODULE.finditer(text):
        if found.group(2) == '{':
            cut = min(cut, found.start())
    for number, line in enumerate(text[:cut].split('\n'), 1):
        if not line.lstrip().startswith('//'):
            yield number, line


def test_files(root):
    """The files that are test modules: `#[cfg(test)] mod name;`."""
    out = set()
    for folder, _, names in os.walk(root):
        for name in names:
            if not name.endswith('.rs'):
                continue
            path = os.path.join(folder, name)
            with open(path, encoding='utf-8') as f:
                text = f.read()
            base = folder if name in ('lib.rs', 'mod.rs') else os.path.join(folder, name[:-3])
            for found in TEST_MODULE.finditer(text):
                if found.group(2) == ';':
                    out.add(os.path.normpath(os.path.join(base, found.group(1) + '.rs')))
    return out


def problems(root):
    skip = test_files(root)
    for folder, _, names in sorted(os.walk(root)):
        for name in sorted(names):
            path = os.path.normpath(os.path.join(folder, name))
            relative = os.path.relpath(path, root)
            if not name.endswith('.rs') or path in skip:
                continue
            with open(path, encoding='utf-8') as f:
                for number, line in shared_code(f.read()):
                    if NAMES.search(line):
                        yield f'crates/desk-ui/src/{relative}:{number}: {line.strip()}'


def self_test():
    """The guard guards itself: what it must catch, and what it must let pass."""
    caught = [
        'info.id.ends_with(".Slides")',
        'if is_slides(info) {',
        'let name = "Desk Writer";',
        'id: "br.com.brahm.Desk.Tables",',
        'pub use tables::run as run_tables; run_tables(info)',
        'if self.slides.is_some() {',
    ]
    passed = [
        'if profile.presents() {',
        'if let Some(slides) = &self.slides {',
        'let slides = presents.then(|| slides::Slides::new(editor_of()));',
        '// Desk Slides has the presenter notes under the slide.',
        'profile.container == ContainerKind::Sheets',
    ]
    code = lambda line: [l for _, l in shared_code(line)]
    assert all(any(NAMES.search(l) for l in code(line)) for line in caught), 'a name passed'
    assert not any(NAMES.search(l) for line in passed for l in code(line)), 'clean code was caught'
    in_tests = 'fn a() {}\n#[cfg(test)]\nmod tests {\n    const ID: &str = "br.com.brahm.Desk.Writer";\n}\n'
    assert not any(NAMES.search(l) for _, l in shared_code(in_tests)), 'a test was read'


if __name__ == '__main__':
    self_test()
    found = list(problems(ROOT))
    if found:
        print('\n'.join(found))
        print(f'{len(found)} lines of desk-ui name an app. A component reads the profile '
              '(crates/desk-ui/src/profile.rs) instead.')
        sys.exit(1)
    print('desk-ui names no app outside its tests.')
