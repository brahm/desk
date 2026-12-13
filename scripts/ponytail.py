#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""The ponytail way of working, made automatic: its rules for subagents and
the ledger of deliberate shortcuts.

Usage:
  scripts/ponytail.py debt              the ledger of `shortcut:` comments
  scripts/ponytail.py context EVENT     the rules as hook output (Claude Code)

`debt` lists every `shortcut: <limit>, <when to upgrade>` comment kept in
git (the skill ponytail-debt). `context` prints the section of AGENTS.md (or docs/guided.md)
between the `ponytail` markers as the JSON a Claude Code hook returns, so
that a subagent, which reads no CLAUDE.md of its own, follows them too.
"""
import fnmatch
import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
# A marker is a comment, so prose that names the convention is not one.
SHORTCUT = re.compile(r'(?:#|//|/\*|--|;|<!--)\s?(?:shortcut|ponytail):\s*(.*?)\s*(?:\*/|-->)?\s*$')
# Prose, and the scripts that name the marker in their own source.
NOT_SCANNED = ['*.md', '*.mdc', 'graphify-out/*', 'scripts/ponytail.py', 'scripts/check-backlog.py']
BEGIN, END = '<!-- ponytail begin -->', '<!-- ponytail end -->'


def tracked_files(root=ROOT):
    """The paths, relative to root, of the files kept in git; every file
    under root when it is not a git repository."""
    try:
        out = subprocess.run(['git', 'ls-files', '-z'], cwd=root, capture_output=True, check=True)
        names = [n for n in out.stdout.decode('utf-8').split('\0') if n]
    except (OSError, subprocess.CalledProcessError):
        names = [str(p.relative_to(root)) for p in root.rglob('*')
                 if p.is_file() and '.git' not in p.parts]
    return [n for n in names
            if not any(fnmatch.fnmatch(n, pat) or fnmatch.fnmatch(pathlib.Path(n).name, pat)
                       for pat in NOT_SCANNED)]


def candidates(root=ROOT):
    """The tracked text files that mention a marker at all, so that a big
    repository is not read whole at every session start."""
    try:
        out = subprocess.run(['git', 'grep', '-lIzE', '(shortcut|ponytail):'], cwd=root,
                             capture_output=True, check=False)
        if out.returncode not in (0, 1):
            raise OSError(out.returncode)
        found = set(n for n in out.stdout.decode('utf-8', 'replace').split('\0') if n)
        return [n for n in tracked_files(root) if n in found]
    except OSError:
        return tracked_files(root)


def shortcuts(root=ROOT, files=None):
    """Every shortcut marker, as dicts with file, line, limit and trigger
    (empty when the comment names none)."""
    found = []
    for name in candidates(root) if files is None else files:
        try:
            text = (root / name).read_text(encoding='utf-8')
        except (OSError, UnicodeDecodeError):
            continue
        for n, line in enumerate(text.splitlines(), start=1):
            m = SHORTCUT.search(line)
            if m:
                # A comma inside a number (10,000) does not end the limit.
                limit, *trigger = re.split(r',(?!\d)', m.group(1), maxsplit=1)
                found.append({'file': name, 'line': n, 'limit': limit.strip(),
                              'trigger': (trigger[0] if trigger else '').strip()})
    return found


def rules(root=ROOT):
    """The ponytail section of AGENTS.md, or of docs/guided.md since kit 2.0; '' when neither has one."""
    for page in ('AGENTS.md', 'docs/guided.md'):
        try:
            text = (root / page).read_text(encoding='utf-8')
        except OSError:
            continue
        start, end = text.find(BEGIN), text.find(END)
        if 0 <= start < end:
            return text[start + len(BEGIN):end].strip()
    return ''


def main(argv):
    if argv == ['debt']:
        found = shortcuts()
        for s in found:
            trigger = s['trigger'] or 'NO TRIGGER'
            print(f"{s['file']}:{s['line']}, {s['limit']}. upgrade: {trigger}.")
        missing = sum(not s['trigger'] for s in found)
        print(f'{len(found)} shortcuts, {missing} with no trigger.' if found
              else 'No shortcut debt. Clean ledger.')
    elif len(argv) == 2 and argv[0] == 'context':
        text = rules()
        if text:
            print(json.dumps({'hookSpecificOutput': {'hookEventName': argv[1],
                                                     'additionalContext': text}}))
    else:
        sys.exit(__doc__)


if __name__ == '__main__':
    main(sys.argv[1:])
