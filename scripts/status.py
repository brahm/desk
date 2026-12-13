#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Says where the project stands, in a few lines, for an agent starting a session.

Usage: scripts/status.py [--hook antigravity|copilot|cursor]

An agent that starts work needs to know the phase in progress, what comes
next, what was left undone and what waits for the maker. Reading the pages
that hold those facts costs thousands of tokens each session; this script
reads them and prints the answer in about twenty lines, with the skill the
state calls for. A hook runs it when a session starts: Claude Code and Codex
take its text as it is; Antigravity, Copilot and Cursor take it as JSON, which
--hook writes in their form. Other agents run it first, as rule 4 of
AGENTS.md says.

It also tells a project that was just made from the template from one that
is under way: while init-project.sh is at the root, or AGENTS.md still has
its "not started" section, the only thing it prints is the instruction to
start the project.

The numbers come from the same functions as the dashboard
(scripts/dashboard.py), so the two cannot disagree. The script never fails:
a problem in the sources is printed as the first thing to fix, and so is
any of the fast checks of scripts/check-all.sh that fails now (FAST). Where
no server stops a change with red checks, a line says so (docs/kit.md,
"Guarantees").
"""
import collections
import datetime
import json
import pathlib
import re
import subprocess
import sys
import time
import tomllib
import zoneinfo

ROOT = pathlib.Path(__file__).resolve().parent.parent
NOT_STARTED_MARK = '<!-- kit:not-started begin -->'
START_SKILL = '.claude/skills/start-project/SKILL.md'
MAX_ITEMS = 8          # rows listed per phase before "and N more"
MAX_TEXT = 90          # characters of an item's sentence that are shown
# The checks of scripts/check-all.sh that take a second, run at every start.
# Their time together stays far below the 30 seconds the hooks of the agents give this script.
FAST_SECONDS = 12
FAST = [('Backlog register', ['check-backlog.py']), ('Security register', ['security.py', 'check']),
        ('Second Brain', ['brain.py', 'check']), ('Pages', ['check-docs.py']),
        ('Evidence of the items done', ['check-evidence.py'])]


def not_started():
    """The instruction to print when the project has not been started, or None."""
    agents = ROOT / 'AGENTS.md'
    marked = agents.exists() and NOT_STARTED_MARK in agents.read_text(encoding='utf-8')
    if (ROOT / 'init-project.sh').exists():
        what = 'init-project.sh is still at the root, so the placeholders are not filled'
    elif marked:
        what = 'the placeholders are filled, but the project has no goals, inventory or roadmap yet'
    else:
        return None
    return (f'STATE: NOT STARTED. This repository was just made from the template: {what}.\n'
            f'Do this now, before any other work and without waiting to be asked: follow {START_SKILL},\n'
            "taking the maker's message as the brief. It ends by deleting the \"not started\" section of AGENTS.md.")


def short(text):
    """A sentence cut to MAX_TEXT characters."""
    text = ' '.join(text.split())
    return text if len(text) <= MAX_TEXT else text[:MAX_TEXT - 1].rstrip() + '…'


def git(*args):
    """The output of a git command at the root, or '' when git cannot answer."""
    try:
        return subprocess.run(['git', '-C', str(ROOT), *args], capture_output=True, text=True,
                              timeout=20).stdout
    except (OSError, subprocess.SubprocessError):
        return ''


def red_checks():
    """One line for each fast check that fails now, with its last words; [] when all pass."""
    out, end = [], time.monotonic() + FAST_SECONDS
    for name, args in FAST:
        left = end - time.monotonic()
        if left <= 0:
            out.append(f'Not run, for lack of time: {name} and the checks after it.')
            break
        try:
            done = subprocess.run([sys.executable, str(ROOT / 'scripts' / args[0]), *args[1:]], cwd=ROOT,
                                  capture_output=True, text=True, timeout=left)
        except (OSError, subprocess.SubprocessError):
            continue
        if done.returncode:
            said = [line.strip() for line in (done.stderr + done.stdout).splitlines() if line.strip()]
            out.append(f'RED: {name} fails now: {(said or ["no message"])[-1][:200]}')
    if out:
        out.append('Fix what is red before other work: `bash scripts/check-all.sh` shows each check.')
    return out


def open_lessons():
    """The ids of the rows of docs/lessons.md that have no guard yet."""
    path = ROOT / 'docs' / 'lessons.md'
    if not path.exists():
        return []
    rows = re.findall(r'^\| (L-\d{3,}) \|.*\| *open *\|$', path.read_text(encoding='utf-8'), re.M)
    return rows


def phase_lines(dk, phase, items, backlog, label):
    """The lines for one phase: its progress, its rows still to do, its backlog."""
    todo = [i for i in items if i['phase'] == phase['id'] and i['state'] in dk.STATES
            and i['state'] != 'done']
    lines = [f'{label}: {phase["id"]} {phase["name"]}, {phase["counts"]["done"]} of {phase["total"]} '
             'items done.']
    for i in todo[:MAX_ITEMS]:
        state = 'Done, to review: ' + i['review'].strip() if i['state'] == 'review' else i['status'].strip()
        lines.append(f'  {i["id"]} ({state}) {short(i["item"])}')
    if len(todo) > MAX_ITEMS:
        lines.append(f'  and {len(todo) - MAX_ITEMS} more: grep -P "\\t{phase["id"]}\\t" docs/inventory/*.tsv')
    back = [b for b in backlog if b['status'] == 'open' and b['to_phase'] in (phase['id'], 'end-of-phase')]
    for b in back[:MAX_ITEMS]:
        lines.append(f'  {b["id"]} (backlog, comes back in this phase) {short(b["item"])}')
    if len(back) > MAX_ITEMS:
        lines.append(f'  and {len(back) - MAX_ITEMS} more backlog rows: docs/backlog/deferred.tsv')
    return lines


def digest():
    """The lines of the state of a project under way."""
    import dashboard as dk          # the same loaders as the dashboard

    cfg = tomllib.loads((dk.HERE / 'config.toml').read_text(encoding='utf-8'))
    cfg.setdefault('tracks', {'main': 'Main'})
    try:
        tz = zoneinfo.ZoneInfo(cfg.get('timezone') or 'UTC')
    except (zoneinfo.ZoneInfoNotFoundError, ValueError):
        tz = datetime.timezone.utc
    today = datetime.datetime.now(tz).date()

    items = dk.load_items(cfg['tracks'])
    phases = dk.load_phases(items)
    backlog = dk.read_tsv(ROOT / 'docs' / 'backlog' / 'deferred.tsv')
    fc = dk.forecast(phases, today)
    totals = collections.Counter(i['state'] for i in items)
    scope = sum(totals[k] for k in dk.STATES)
    open_rows = [b for b in backlog if b['status'] == 'open']

    out = [f'{cfg.get("title", "Project")}, {today.isoformat()}: {totals["done"]} of {scope} items done'
           + (f', {totals["review"]} done but to review' if totals['review'] else '')
           + f'; {len(open_rows)} backlog rows open; forecast {fc["now"]["likely"].isoformat()}.']

    current = [p for p in phases if p['status'] == 'in-progress']
    listed = 0
    for p in current:
        lines = phase_lines(dk, p, items, backlog, 'Phase in progress')
        listed += len(lines) - 1
        out += lines
        if len(lines) == 1 and p['total']:
            out.append(f'  Nothing is left in {p["id"]}: close it now with the close-phase skill.')
    upcoming = dk.next_phases(phases)
    if not current:
        out.append('No phase is in progress.')
    if listed == 0 and upcoming:
        # Nothing is left in the phases in progress: show the rows of what comes next.
        out += phase_lines(dk, upcoming[0], items, backlog, 'Next phase')
        upcoming = upcoming[1:]
    if upcoming and current:
        out.append('Next: ' + ', '.join(f'{p["id"]} {p["name"]}' for p in upcoming) + '.')
    paused = [p for p in phases if p['status'] == 'paused']
    if paused:
        out.append('Paused: ' + ', '.join(f'{p["id"]} {p["name"]}' for p in paused)
                   + ' (back to in-progress in docs/dashboard/phases.tsv to resume).')
    if not current and not paused and not dk.next_phases(phases):
        out.append('Every phase is done.')

    in_force = [d for d in dk.load_decisions() if d['status'].lower() == 'current'
                and not d['decision'].startswith('Example:')]
    if in_force:                    # a request against one of them is the maker's to settle (rule 1)
        out.append('Decisions in force; a task against one stops and asks the maker (rule 1): '
                   + '; '.join(f'{d["id"]} {short(d["decision"])}' for d in in_force[:MAX_ITEMS])
                   + (f'; and {len(in_force) - MAX_ITEMS} more' if len(in_force) > MAX_ITEMS else '')
                   + ' (docs/decisions.md).')
    assumed = dk.assumed_decisions()
    if assumed:
        out.append('Decisions assumed and not yet confirmed by the maker: '
                   + ', '.join(d['id'] for d in assumed) + ' (docs/decisions.md).')
    lessons = open_lessons()
    if lessons:
        out.append('Lessons without a guard yet: ' + ', '.join(lessons)
                   + ' (docs/lessons.md); give each its guard (rule 12) and set its status to guarded.')

    import ponytail
    marks = ponytail.shortcuts()
    if marks:
        out.append(f'{len(marks)} deliberate shortcuts in the code (`python3 scripts/ponytail.py debt`); '
                   'read them before raising a limit they name.')

    try:
        import security
        out.append(security.status_line(today.isoformat())
                   + ' Rules: docs/security/README.md.')
    except SystemExit as stop:
        out.append(f'Security register: {stop.code}')
    except Exception as error:      # never lose the rest of the state for it
        out.append(f'Security register unreadable ({type(error).__name__}): run `python3 scripts/security.py check`.')

    ev, warn = None, False
    try:
        import runpy
        evidence = runpy.run_path(str(ROOT / 'scripts' / 'check-evidence.py'))
        warn = not evidence['runs_tests']()
        ev = evidence['coverage']()
    except Exception:       # never lose the rest of the state for it
        pass
    if warn:
        out.append('No tests: the project runs no check of its language; add its tests to '
                   'scripts/project-checks.sh (a warning now, a failure from kit 2.0).')
    if ev and ev['done']:
        out.append(f'Evidence: {ev["evidence"]} of {ev["done"]} items done point to a test, a parity document '
                   f'or a capture' + (f'; {ev["legacy"]} done before the check' if ev['legacy'] else '')
                   + (f'; {ev["missing"]} show nothing (`python3 scripts/check-evidence.py`)' if ev['missing'] else '')
                   + '.')

    try:
        import review
        line = review.checks_line()
    except Exception:       # never lose the rest of the state for it
        line = None
    if line:
        out.append(line)

    lag = dk.scope_lag(dk.load_scope(scope, today, lambda: dk.start_scope(cfg['tracks'])), scope)
    if lag:
        out.append(lag[0].upper() + lag[1:] + '.')

    branch = git('rev-parse', '--abbrev-ref', 'HEAD').strip()
    if branch:
        dirty = len(git('status', '--porcelain').splitlines())
        last = git('log', '-1', '--format=%cs %s').strip()
        out.append(f'Git: branch {branch}' + (f', {dirty} files changed and not committed' if dirty else '')
                   + (f'; last commit {short(last)}' if last else '') + '.')
    try:
        import review
        guard = review.GUARD_LINES.get(review.guard())
        squash = review.squash_line()
    except Exception:       # never lose the rest of the state for it
        guard = squash = None
    out += [line for line in (guard, squash) if line]
    notes = [p for p in (ROOT / 'docs' / 'brain').glob('*.md') if p.name != 'README.md']
    out.append(f'Second Brain: {len(notes)} note{"" if len(notes) == 1 else "s"} in docs/brain. Before a task: '
               '`python3 scripts/brain.py find WORDS`.')
    try:
        import brain
        old = brain.stale()
    except Exception:       # never lose the rest of the state for it
        old = []
    if old:
        out.append(f'{len(old)} notes may be stale, since a file they cite changed after them: '
                   + ', '.join(f'{n} ({f})' for n, f, _, _ in old[:3]) + (' and more' if len(old) > 3 else '')
                   + '. Check them by the update-brain skill (`python3 scripts/brain.py stale`).')
    out.append('Rules: AGENTS.md. Its skills apply at the moment their description names, unasked: '
               'plan-task-set before the first change of a task.')
    out += profile_lines()
    return out


def profile_for(model):
    """The profile docs/profiles.tsv gives a model: the first row whose pattern matches its name."""
    try:
        lines = (ROOT / 'docs' / 'profiles.tsv').read_text(encoding='utf-8').splitlines()
    except OSError:
        return None
    for line in lines:
        cells = line.split('\t')
        if line.startswith('#') or len(cells) < 2 or cells[0] == 'match':
            continue
        if re.search(cells[0], model.lower()):
            return cells[1]
    return None


def recent_model():
    """The model of most of the last ten sessions in docs/dashboard/sessions.tsv, or ''."""
    try:
        lines = (ROOT / 'docs' / 'dashboard' / 'sessions.tsv').read_text(encoding='utf-8').splitlines()
    except OSError:
        return ''
    rows = [line.split('\t') for line in lines if line and not line.startswith('#')]
    if not rows or 'model' not in rows[0]:
        return ''
    at = rows[0].index('model')
    models = [r[at] for r in rows[1:][-10:] if len(r) > at and r[at] not in ('', '-')]
    return collections.Counter(models).most_common(1)[0][0] if models else ''


def profile_lines():
    """The steps of docs/guided.md when docs/kit.toml sets the profile guided, and a warning when
    the profile is unknown or does not fit the model of the last sessions; nothing for a project
    of kit 1.x, which has no docs/kit.toml."""
    path = ROOT / 'docs' / 'kit.toml'
    if not path.exists():
        return []
    try:
        profile = tomllib.loads(path.read_text(encoding='utf-8')).get('kit', {}).get('profile', 'guided')
    except tomllib.TOMLDecodeError as error:
        return [f'docs/kit.toml cannot be read ({error}): the profile is unknown.']
    if profile not in ('guided', 'frontier'):
        return [f'Profile "{profile}" in docs/kit.toml is neither guided nor frontier: set one.']
    out = []
    if profile == 'guided':
        try:
            steps = re.findall(r'^\d+\. (?:\*\*)?([^.*]+)\.', (ROOT / 'docs' / 'guided.md').read_text(encoding='utf-8'),
                               re.M)
            out.append('Profile guided: at every task, the steps of docs/guided.md: '
                       + '; '.join(f'{n} {s.lower()}' for n, s in enumerate(steps, 1)) + '.')
        except OSError:
            out.append('Profile guided, but docs/guided.md is missing: take it from the kit (update-from-template).')
    model = recent_model()
    fit = profile_for(model) if model else None
    if fit and fit != profile:
        out.append(f'Profile: the last sessions ran on {model}, for which docs/profiles.tsv gives {fit}; this '
                   f'project is {profile}. Change the line of docs/kit.toml if {model} stays (docs/kit.md, '
                   '"Profiles").')
    return out


def report():
    """The text of the state, whatever happens."""
    start = not_started()
    if start:
        return start
    red = red_checks()
    try:
        return '\n'.join(red + digest())
    except SystemExit as stop:      # the loaders of the dashboard stop with a message
        return '\n'.join(red + [f'STATE: THE SOURCES DISAGREE. Fix this before other work: {stop.code}'])
    except Exception as error:      # never break the start of a session
        return '\n'.join(red + [f'scripts/status.py could not read the project ({type(error).__name__}: {error}). '
                                 'Run `python3 scripts/dashboard.py --check` to see why.'])


# The JSON that the session-start hook of each agent reads: its stdout must
# hold nothing else.
HOOKS = {
    'antigravity': lambda text: {'injectSteps': [{'systemMessage': {'systemMessage': text}}]},
    'copilot': lambda text: {'additionalContext': text},
    'cursor': lambda text: {'additional_context': text},
}


def main(argv):
    if argv[:1] == ['--hook'] and len(argv) == 2 and argv[1] in HOOKS:
        print(json.dumps(HOOKS[argv[1]](report())))
    elif argv:
        sys.exit(f'usage: scripts/status.py [--hook {"|".join(HOOKS)}]')
    else:
        print(report())


if __name__ == '__main__':
    sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
    main(sys.argv[1:])
