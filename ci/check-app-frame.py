#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Fails when a crate other than desk-ui builds a part of the window frame.

The header bar, the split views, the frame of the Inspector, the main
menu, the zoom menu and the shortcuts window are built once, in desk-ui;
an app brings its area through its profile (rule 34, D-058;
docs/specs/B-165-tables-in-the-shared-window.md, AC-3). A comment may name
them.

    python3 ci/check-app-frame.py
"""

import os
import re
import sys

CRATES = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'crates')

# Each part of the frame, by what builds it.
PARTS = {
    'a header bar': r'\bHeaderBar\b',
    'a split view': r'\b(OverlaySplitView|NavigationSplitView)\b',
    'the frame of the Inspector or the sidebar': r'"sidebar-show(-right)?-symbolic"',
    'a main menu': r'"open-menu-symbolic"|\.primary\(\s*true\s*\)',
    'a zoom menu': r'\bZOOM_LEVELS\b',
    'a shortcuts window': r'\bShortcuts(Dialog|Window|Section|Group)\b',
}
FOUND = re.compile('|'.join(f'(?P<p{i}>{rx})' for i, rx in enumerate(PARTS.values())))


def code(text):
    """The lines of a file with their numbers, without its comments."""
    for number, line in enumerate(text.split('\n'), 1):
        if not line.lstrip().startswith('//'):
            yield number, line


def part(line):
    """The part of the frame that a line builds, or None."""
    found = FOUND.search(line)
    if not found:
        return None
    return list(PARTS)[int(found.lastgroup[1:])]


def problems(root):
    for crate in sorted(os.listdir(root)):
        if crate == 'desk-ui':
            continue
        for folder, _, names in sorted(os.walk(os.path.join(root, crate))):
            for name in sorted(names):
                if not name.endswith('.rs'):
                    continue
                path = os.path.join(folder, name)
                with open(path, encoding='utf-8') as f:
                    for number, line in code(f.read()):
                        built = part(line)
                        if built:
                            relative = os.path.relpath(path, os.path.join(root, '..'))
                            yield f'{relative}:{number}: {built}: {line.strip()}'


def self_test():
    """The guard guards itself: what it must catch, and what it must let pass."""
    caught = [
        'let header = adw::HeaderBar::builder().title_widget(&title).build();',
        'let split = adw::OverlaySplitView::new();',
        '.icon_name("sidebar-show-right-symbolic")',
        '.icon_name("open-menu-symbolic")',
        'for level in desk_ui::geometry::ZOOM_LEVELS {',
        'let dialog = adw::ShortcutsDialog::new();',
    ]
    passed = [
        'let (pill, zoom, _) = desk_ui::zoom_pill(&desk_ui::zoom_menu(Sheets));',
        '// The header bar is the shared one (HeaderBar of desk-ui).',
        'let sheets = adw::ToggleGroup::builder()',
    ]
    assert all(part(line) for line in caught), 'a part of the frame passed'
    assert not any(part(l) for line in passed for _, l in code(line)), 'clean code was caught'


if __name__ == '__main__':
    self_test()
    found = list(problems(CRATES))
    if found:
        print('\n'.join(found))
        print(f'{len(found)} lines outside desk-ui build a part of the window. '
              'The app brings its area through its profile (crates/desk-ui/src/app_area.rs).')
        sys.exit(1)
    print('Only desk-ui builds the frame of the window.')
