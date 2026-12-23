#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Fails when two doc comments of the Rust code run into each other.

A function put between another one and its doc comment takes that comment:
it then has two, and the other has none (L-012). It shows as a sentence
that ends a line early, with room for the word that starts the next line.
Two paragraphs of one comment have an empty `///` between them.

    python3 ci/check-comments.py
"""

import os
import re
import subprocess
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')

# The comments are filled to this width.
WIDTH = 72
ENDS = re.compile(r'^\s*/// (?![-#|]).*\.$')
STARTS = re.compile(r'^\s*/// ([A-Z]\S*)')


def joined(text):
    """The numbers of the lines that start a second comment."""
    lines = text.split('\n')
    for number, (line, after) in enumerate(zip(lines, lines[1:]), 2):
        word = STARTS.match(after)
        if word and ENDS.match(line) and len(line) + 1 + len(word[1]) <= WIDTH:
            yield number


def self_test():
    """The guard guards itself: what it must catch, and what it must let pass."""
    assert list(joined('/// The first.\n/// The second.\nfn second() {}')) == [2]
    for clean in (
        '/// The first.\n///\n/// More on it.\nfn first() {}',
        '/// A line as long as the comments are, with no room for the next one.\n/// More on it.',
        '/// - An item.\n/// Then the text.',
        '/// Half of a sentence\n/// And the other.',
    ):
        assert not list(joined(clean)), clean


if __name__ == '__main__':
    self_test()
    files = subprocess.run(
        ['git', 'ls-files', '*.rs'], cwd=ROOT, capture_output=True, text=True, check=True
    ).stdout.split()
    found = []
    for name in files:
        with open(os.path.join(ROOT, name), encoding='utf-8') as f:
            found += [f'{name}:{number}' for number in joined(f.read())]
    if found:
        print('\n'.join(found))
        print(f'{len(found)} doc comments run into the one before. Put each over what it '
              'describes, or an empty /// between two paragraphs.')
        sys.exit(1)
    print(f'The doc comments of {len(files)} files are in their places.')
