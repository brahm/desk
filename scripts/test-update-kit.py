#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Tests of scripts/update-kit.py: the template it merges from, and the files git cannot merge (B-218).

Usage: scripts/test-update-kit.py
"""
import pathlib
import subprocess
import sys
import tempfile

SCRIPT = pathlib.Path(__file__).resolve().parent / 'update-kit.py'
VALUES = ('name', 'summary', 'maker', 'repo', 'repo_language', 'maker_language', 'dashboard_language',
          'timezone', 'license', 'dashboard_url')
PNG = b'\x89PNG\r\n\x1a\n\0\0'


def git(folder, *args):
    subprocess.run(['git', '-C', str(folder), '-c', 'user.name=Test', '-c', 'user.email=test@example.org',
                    '-c', 'commit.gpgsign=false', *args], check=True, capture_output=True)


def write(folder, files):
    for name, data in files.items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data if isinstance(data, bytes) else data.encode())


def commit(kit, version, files):
    write(kit / 'project-template', {'docs/kit.md': f'| Kit version | {version} |\n', **files})
    git(kit, 'add', '-A')
    git(kit, 'commit', '-qm', version)


def update(project, kit, *args):
    done = subprocess.run([sys.executable, str(SCRIPT), str(kit / 'project-template'), '--project', str(project), *args],
                          capture_output=True, text=True)
    return done.returncode, done.stdout + done.stderr


def main():
    with tempfile.TemporaryDirectory() as tmp:
        kit, project = pathlib.Path(tmp) / 'kit', pathlib.Path(tmp) / 'project'
        kit.mkdir()
        git(kit, 'init', '-q')
        # The version 1.0 changed twice after the commit that named it, and the project began between the two.
        begun = {'scripts/a.sh': 'one\ntwo, right\nthree\n', 'scripts/same.sh': 'second\n',
                 'scripts/new.sh': 'kept\n', '.claude/logo.png': PNG + b'kit 1'}
        commit(kit, '1.0', {'AGENTS.md': '# Rules\n', 'init-project.sh': 'exit 0\n', **begun,
                            'scripts/a.sh': 'one\ntwo\nthree\n', 'scripts/same.sh': 'first\n'})
        commit(kit, '1.0', begun)
        write(project, {'AGENTS.md': '# Rules\n', 'docs/kit.md': '| Kit version | 1.0 |\n',
                        'docs/kit.toml': '[project]\nyear = 2026\n' + ''.join(f'{v} = "x"\n' for v in VALUES), **begun})
        assert update(project, kit, '--manifest')[0] == 0
        commit(kit, '1.0', {'scripts/new.sh': 'kept\nafter the project began\n'})
        # Both changed the line that the first commit had otherwise, and the picture; the project a line of its own.
        commit(kit, '2.0', {'scripts/a.sh': 'one\ntwo, better\nthree\n', '.claude/logo.png': PNG + b'kit 2'})
        write(project, {'scripts/a.sh': 'one\ntwo, right\nthree\nmine\n', 'scripts/new.sh': 'mine\nkept\n',
                        '.claude/logo.png': PNG + b'mine'})
        code, out = update(project, kit)
        read = lambda name: (project / name).read_bytes()
        assert read('scripts/a.sh') == b'one\ntwo, better\nthree\nmine\n', out
        assert read('scripts/new.sh') == b'mine\nkept\nafter the project began\n', out
        assert read('.claude/logo.png') == PNG + b'mine', 'the picture of the project was replaced'
        assert code == 1 and '.claude/logo.png' in out.split('cannot be merged')[-1], out
        assert '.claude/logo.png' not in (project / 'docs/kit-files.tsv').read_text(), 'listed as the kit gave it'
    print('update-kit.py: the base is the template the project began with, and a binary file stays.')


if __name__ == '__main__':
    main()
