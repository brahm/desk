#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Brings a newer version of the kit into this project by copying files.

Usage: python3 scripts/update-kit.py TEMPLATE [--project DIR] [--dry-run]

TEMPLATE is the folder `project-template` of a copy of the kit. The
script fills it with this project's values (docs/kit.toml), the way
init-project.sh filled the template when the project began, and copies
the kit's files over this project's. What is the project's is kept:

- the block of AGENTS.md between the `project` markers, the project's own
  rules, and the "not started" section once the project has started;
- the lines the project added to .github/CODEOWNERS (MERGED below);
- the files the kit gives once and the project then owns (ONCE below),
  among them scripts/project-checks.sh and .github/workflows/project.yml;
- every other file: docs, records, the Second Brain, the code, and the
  skills the project added.

It prints what it changed, and the kit's files that this project has and
the template no longer does, which are left for you to judge with the
template's HISTORY.md. Review the change with `git diff` and run
scripts/check-all.sh (the update-from-template skill does both).
"""
import argparse
import filecmp
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent      # --project changes it
# The kit's files: a folder ends with a slash.
KIT = ['AGENTS.md', 'CLAUDE.md', '.gitattributes', '.claude/', 'scripts/', '.github/',
       '.pi/extensions/', '.opencode/plugins/', '.codex/', '.gemini/', '.cursor/',
       '.agents/skills/', '.agents/hooks.json', '.pi/skills/',
       'docs/README.md', 'docs/writing-style.md', 'docs/review.md', 'docs/kit.md', 'docs/guided.md',
       'docs/profiles.tsv',
       'docs/backlog/README.md', 'docs/brain/README.md', 'docs/dashboard/README.md',
       'docs/inventory/README.md', 'docs/security/README.md', 'docs/specs/README.md']
# Given once, when the project has none, and then the project's.
ONCE = {'scripts/project-checks.sh', '.github/workflows/project.yml', 'CONTRIBUTING.md',
        'REUSE.toml', 'docs/engineering.md', 'docs/review.toml', '.opencodereview/rule.json',
        'docs/dashboard/reviews.tsv', 'docs/dashboard/scope.tsv'}
# Never the kit's, even inside one of its folders.
NEVER = {'.claude/settings.local.json'}
# The kit's lines, with the lines the project added kept after them.
MERGED = {'.github/CODEOWNERS'}
RETIRED = {'interview-owner', 'report-to-owner', 'defer-work', 'record-decision', 'capture-lesson', 'humanizer'}  # skills of the kit renamed or removed
OPTIONS = [('name', '--name'), ('summary', '--summary'), ('maker', '--maker'), ('repo', '--repo'),
           ('repo_language', '--repo-lang'), ('maker_language', '--maker-lang'),
           ('dashboard_language', '--dashboard-lang'), ('timezone', '--timezone'),
           ('license', '--license'), ('dashboard_url', '--dashboard-url'), ('year', '--year')]
PROJECT = re.compile(r'<!-- project begin.*?<!-- project end -->', re.S)
NOT_STARTED = re.compile(r'<!-- kit:not-started begin -->.*?<!-- kit:not-started end -->\n*', re.S)


def values():
    """The values of docs/kit.toml, or the reason they cannot be read."""
    path = ROOT / 'docs' / 'kit.toml'
    try:
        data = tomllib.loads(path.read_text(encoding='utf-8'))
    except (OSError, tomllib.TOMLDecodeError) as e:
        sys.exit(f'update-kit.py: {path.relative_to(ROOT)} cannot be read ({e}). A project of kit 1.x '
                 'has none: write it with the values of init-project.sh (docs/kit.md, "Keeping in step '
                 'with the template"), or migrate it.')
    project, agents = data.get('project', {}), data.get('agents', {})
    for old, new in (('owner', 'maker'), ('owner_language', 'maker_language')):  # kit 2.0.0-alpha.1.2
        if old in project and new not in project:
            project[new] = project[old]
    missing = [key for key, _ in OPTIONS if key not in project]
    if missing:
        sys.exit(f'update-kit.py: docs/kit.toml has no {", ".join(missing)} in [project]')
    return project, agents


def render(template, project, agents, into):
    """The template filled with the project's values, in the folder `into`."""
    shutil.copytree(template, into, symlinks=True, ignore=shutil.ignore_patterns('.git', '__pycache__'))
    args = ['bash', str(into / 'init-project.sh'), '--render', '--tools', str(agents.get('tools', 'all'))]
    for key, option in OPTIONS:
        args += [option, str(project[key])]
    if agents.get('copy_skills'):
        args.append('--copy')
    done = subprocess.run(args, cwd=into, capture_output=True, text=True, stdin=subprocess.DEVNULL,
                          env={**os.environ, 'KIT_INSTALLER': '1', 'GIT_CEILING_DIRECTORIES': str(into.parent)})
    if done.returncode != 0:
        sys.exit(f'update-kit.py: the template could not be filled:\n{done.stdout}{done.stderr}')


def is_kit(rel):
    return rel not in NEVER and any(rel == k or rel + '/' == k or (k.endswith('/') and rel.startswith(k))
                                    for k in KIT)


def agents_text(new, old):
    """The template's AGENTS.md with this project's own block, and without the
    "not started" section once the project has started."""
    block = PROJECT.search(old)
    if block and PROJECT.search(new):
        new = PROJECT.sub(lambda _: block.group(0), new, count=1)
    elif block:
        new = new.rstrip('\n') + '\n\n## This project\n\n' + block.group(0) + '\n'
    if not NOT_STARTED.search(old):
        new = NOT_STARTED.sub('', new)
    return new


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('template', type=pathlib.Path)
    ap.add_argument('--project', type=pathlib.Path, help='the project to update (default: the one of this script)')
    ap.add_argument('--dry-run', action='store_true', help='say what would change, and change nothing')
    args = ap.parse_args()
    global ROOT
    if args.project:
        ROOT = args.project.resolve()
    template = args.template.resolve()
    if not (template / 'init-project.sh').is_file() or not (template / 'AGENTS.md').is_file():
        sys.exit(f'update-kit.py: {args.template} is not the folder project-template of the kit')
    project, agents = values()
    changed, added, gone = [], [], []
    with tempfile.TemporaryDirectory() as tmp:
        new = pathlib.Path(tmp) / 'template'
        render(template, project, agents, new)
        for path in sorted(new.rglob('*')):
            rel = path.relative_to(new).as_posix()
            if path.is_dir() and not path.is_symlink() or not is_kit(rel) and rel not in ONCE:
                continue
            mine = ROOT / rel
            if rel in ONCE and (mine.exists() or mine.is_symlink()):
                continue
            if path.is_symlink():
                if not mine.exists() and not mine.is_symlink():
                    added.append(rel)
                    if not args.dry_run:
                        mine.parent.mkdir(parents=True, exist_ok=True)
                        mine.symlink_to(path.readlink())
                continue
            if mine.is_symlink() or any(p.is_symlink() for p in mine.parents if ROOT in p.parents):
                continue        # inside a link to the skills: copied through .claude/skills
            if rel == 'AGENTS.md' and mine.is_file():
                text = agents_text(path.read_text(encoding='utf-8'), mine.read_text(encoding='utf-8'))
                if text != mine.read_text(encoding='utf-8'):
                    changed.append(rel)
                    if not args.dry_run:
                        mine.write_text(text, encoding='utf-8')
                continue
            if rel in MERGED and mine.is_file():
                kit_lines = path.read_text(encoding='utf-8').splitlines()
                own = [line for line in mine.read_text(encoding='utf-8').splitlines() if line not in kit_lines]
                text = '\n'.join(kit_lines + own) + '\n'
                if text != mine.read_text(encoding='utf-8'):
                    changed.append(rel)
                    if not args.dry_run:
                        mine.write_text(text, encoding='utf-8')
                continue
            if mine.is_file() and filecmp.cmp(path, mine, shallow=False):
                continue
            (changed if mine.exists() else added).append(rel)
            if not args.dry_run:
                mine.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(path, mine)
        mine_kit = [ROOT / k for k in KIT if not k.endswith('/') and (ROOT / k).is_file()]
        mine_kit += [f for k in KIT if k.endswith('/') and (ROOT / k).is_dir() and not (ROOT / k).is_symlink()
                     for f in (ROOT / k).rglob('*')]
        for mine in sorted(mine_kit):
            rel = mine.relative_to(ROOT).as_posix()
            if ('__pycache__' in mine.parts or mine.is_dir()
                    or not is_kit(rel) or rel in ONCE or rel in MERGED or (new / rel).exists() or (new / rel).is_symlink()):
                continue
            if rel.startswith('.claude/skills/') and not (new / pathlib.Path(rel).parts[0] / 'skills'
                                                          / pathlib.Path(rel).parts[2]).exists() \
                    and pathlib.Path(rel).parts[2] not in RETIRED:
                continue        # a skill the project added
            gone.append(rel)
    if not args.dry_run and any(r == 'docs/brain/README.md' for r in changed + added):
        subprocess.run([sys.executable, 'scripts/brain.py', 'index'], cwd=ROOT,
                       capture_output=True)
    kit_md = template / 'docs' / 'kit.md'
    version = re.search(r'^\| Kit version \| (\S+) \|$', kit_md.read_text(encoding='utf-8'), re.M) \
        if kit_md.exists() else None
    verb = 'would change' if args.dry_run else 'changed'
    print(f'The kit {version.group(1) if version else "?"}: {len(changed)} files {verb}, '
          f'{len(added)} {"would be " if args.dry_run else ""}added.')
    for label, names in (('Changed', changed), ('Added', added),
                         ('In this project, not in the template (yours, or removed from the kit: '
                          'see its HISTORY.md)', gone)):
        if names:
            print(f'{label}:\n  ' + '\n  '.join(names))
    if not args.dry_run and (changed or added):
        print('Next: review it with `git diff`, then run scripts/check-all.sh.')


if __name__ == '__main__':
    main()
