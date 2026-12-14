#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""The one entry to the scripts of the kit, and the commands that write the registers.

Usage:
  scripts/kit.py defer ITEM --reason WHY --to PHASE [--rows F-001,F-002] [--from PHASE] [--task-set NAME]
  scripts/kit.py decide DECISION [--assumed] [--replaces D-nnn]
  scripts/kit.py lesson WHAT --cause WHY --guard WHERE [--status open|guarded|proposed]
  scripts/kit.py done ITEM_ID [ITEM_ID ...]
  scripts/kit.py SCRIPT [ARGS ...]      the scripts of the kit, by a short name (below)

The four commands of the registers each take the next free id, check what
they are given, write the line where it belongs and print the facts the
report needs (the id, the phase, the reason), never a sentence for it:

  defer   a row of docs/backlog/deferred.tsv, `open`, left by this set of
          tasks; the phase it came from is the phase in progress.
  decide  a row at the top of "Current" in docs/decisions.md, dated today;
          --assumed for what the maker left open (rule 2 of AGENTS.md);
          --replaces moves the old decision to "Replaced", never erased.
          Its reason and consequences still go to the project log.
  lesson  a row of docs/lessons.md: what went wrong, the cause, the guard
          and where it is.
  done    marks inventory items Done with nothing to review, and says
          whether each points to its evidence (scripts/check-evidence.py).

The scripts, by short name: status, brain, dashboard, backlog
(check-backlog.py), docs (check-docs.py), prose (check-prose.py),
evidence (check-evidence.py), records (records.py), check (check-all.sh),
review, security,
sessions, ponytail, graph (code-graph.sh), update (update-kit.py).
"""
import argparse
import pathlib
import re
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent
BACKLOG = ROOT / 'docs' / 'backlog' / 'deferred.tsv'
DECISIONS = ROOT / 'docs' / 'decisions.md'
LESSONS = ROOT / 'docs' / 'lessons.md'
INVENTORY = ROOT / 'docs' / 'inventory'
PHASES = ROOT / 'docs' / 'dashboard' / 'phases.tsv'
SCRIPTS = {'status': 'status.py', 'brain': 'brain.py', 'dashboard': 'dashboard.py', 'backlog': 'check-backlog.py',
           'docs': 'check-docs.py', 'prose': 'check-prose.py', 'evidence': 'check-evidence.py', 'records': 'records.py',
           'check': 'check-all.sh', 'review': 'review.py', 'security': 'security.py', 'sessions': 'sessions.py',
           'ponytail': 'ponytail.py', 'graph': 'code-graph.sh', 'update': 'update-kit.py'}
ASSUMED = 'Current (assumed, not contested)'


def today():
    sys.path.insert(0, str(HERE))
    import review
    return review.project_today()


def one_line(text, what):
    """A value that fits one cell: no tab, no newline, not empty."""
    text = ' '.join(str(text).split())
    if not text:
        sys.exit(f'kit.py: {what} is empty')
    return text


def next_id(prefix, text):
    numbers = [int(n) for n in re.findall(rf'(?<![\w-]){prefix}-(\d{{3,}})\b', text)]
    return f'{prefix}-{max(numbers, default=0) + 1:03d}'


def tsv(path):
    """The header and the rows of a register, as dicts, with its comment lines kept apart."""
    lines = path.read_text(encoding='utf-8').splitlines()
    comments = [l for l in lines if l.startswith('#')]
    body = [l for l in lines if l and not l.startswith('#')]
    head = body[0].split('\t')
    return comments, head, [dict(zip(head, l.split('\t'))) for l in body[1:]]


def phase_in_progress():
    try:
        _, _, rows = tsv(PHASES)
    except (OSError, IndexError):
        return '-'
    return next((r['phase'] for r in rows if r.get('status') == 'in-progress'), '-')


def phases():
    try:
        return [r['phase'] for r in tsv(PHASES)[2]]
    except (OSError, IndexError):
        return []


def branch():
    done = subprocess.run(['git', '-C', str(ROOT), 'rev-parse', '--abbrev-ref', 'HEAD'], capture_output=True, text=True)
    return done.stdout.strip() if done.returncode == 0 and done.stdout.strip() not in ('', 'HEAD') else '-'


def defer(args):
    known = phases()
    to = args.to
    if to != 'end-of-phase' and known and to not in known:
        sys.exit(f'kit.py: --to {to} is not a phase of docs/dashboard/phases.tsv ({", ".join(known)}) '
                 'nor end-of-phase')
    item, reason = one_line(args.item, 'the item'), one_line(args.reason, '--reason')
    text = BACKLOG.read_text(encoding='utf-8')
    row_id = next_id('B', text)
    rows = ','.join(r.strip() for r in (args.rows or '-').split(',') if r.strip()) or '-'
    line = '\t'.join([row_id, today(), item, rows, one_line(args.task_set or branch(), '--task-set'), reason,
                      args.from_phase or phase_in_progress(), to, 'open', '-'])
    BACKLOG.write_text(text.rstrip('\n') + '\n' + line + '\n', encoding='utf-8')
    check = subprocess.run([sys.executable, str(HERE / 'check-backlog.py')], capture_output=True, text=True)
    if check.returncode:
        BACKLOG.write_text(text, encoding='utf-8')
        sys.exit(f'kit.py: the row was not kept, check-backlog.py refused it:\n{check.stdout}{check.stderr}')
    print(f'{row_id}\tphase {to}\trows {rows}\treason: {reason}')
    print(f'In the report, on a line of its own: the item, {row_id}, the phase {to} and the reason.')
    print(f'A note left in the code cites the row, {row_id}, in parentheses after its marker '
          '(scripts/check-backlog.py). When the row is finished, set it done with closed_by the commit or '
          'pull request, and remove its notes in the same change.')


def table_rows(text, section, marker=None):
    """The span of the table after the comment `<!-- marker -->`, or else under the heading `## section`:
    (start of its first row, end of its last). The marker finds it in a page whose headings were
    translated."""
    found = re.search(rf'^<!-- {re.escape(marker)} -->$', text, re.M) if marker else None
    try:
        start = found.end() if found else text.index(f'## {section}\n')
        sep = text.index('| --- |', start)
    except ValueError:
        sys.exit(f'kit.py: no table under "## {section}"' + (f' nor after <!-- {marker} -->' if marker else '')
                 + '; nothing written. With the heading translated, put that marker on the line above the table.')
    first = text.index('\n', sep) + 1
    end = first
    while text.startswith('| ', end):
        end = text.index('\n', end) + 1
    return first, end


def decide(args):
    decision = one_line(args.decision, 'the decision').replace('|', '/')
    text = DECISIONS.read_text(encoding='utf-8')
    row_id = next_id('D', text)
    status = ASSUMED if args.assumed else 'Current'
    first, _ = table_rows(text, 'Current', 'decisions: current')
    text = text[:first] + f'| {row_id} | {today()} | {decision} | {status} |\n' + text[first:]
    if args.replaces:
        old = re.search(rf'^\| {re.escape(args.replaces)} \| (.*) \| (Current[^|]*) \|\n', text, re.M)
        if not old:
            sys.exit(f'kit.py: {args.replaces} is not a current decision of docs/decisions.md; nothing written')
        text = text[:old.start()] + text[old.end():]
        _, end = table_rows(text, 'Replaced', 'decisions: replaced')
        text = text[:end] + f'| {args.replaces} | {old.group(1)} | Replaced by {row_id} |\n' + text[end:]
    DECISIONS.write_text(text, encoding='utf-8')
    print(f'{row_id}\t{status}' + (f'\treplaces {args.replaces}' if args.replaces else ''))
    print('Next: its entry in docs/project-log.md (Decision, Why, What followed, Consequences)'
          + (', and a paragraph in "What changed direction"' if args.replaces else '')
          + ('; list it in the report as assumed.' if args.assumed else
             '; update the pages it changes (goals, roadmap, engineering, specs, inventory and backlog rows);'
             ' if it changes the scope, scripts/dashboard.py --scope WHAT --decision ' + row_id + ' --days N.'))


def lesson(args):
    cells = [one_line(v, w).replace('|', '/') for v, w in
             ((args.what, 'what went wrong'), (args.cause, '--cause'), (args.guard, '--guard'))]
    text = LESSONS.read_text(encoding='utf-8')
    row_id = next_id('L', text)
    _, end = table_rows(text, 'The register')
    text = text[:end] + f'| {row_id} | {today()} | {" | ".join(cells)} | {args.status} |\n' + text[end:]
    LESSONS.write_text(text, encoding='utf-8')
    print(f'{row_id}\t{args.status}\tguard: {cells[2]}')
    print('Next: show that the guard catches the old mistake, in the same change (a check goes in '
          'scripts/project-checks.sh, a rule in the project block of AGENTS.md); --status proposed if it '
          'would help any project; one line in the report: what went wrong and what now prevents it.')


def done(args):
    """Set status Done and review - on the rows of the ids, and keep every other byte of the tracks."""
    plans, found = [], {}
    for track in sorted(INVENTORY.glob('*.tsv')):
        lines = track.read_text(encoding='utf-8').split('\n')
        head = next((l.split('\t') for l in lines if l and not l.startswith('#')), None)
        if not head or not {'id', 'scope', 'status', 'review'} <= set(head):
            continue
        at = {c: head.index(c) for c in ('id', 'scope', 'status', 'review')}
        mine = []
        for n, line in enumerate(lines):
            cells = line.split('\t')
            if line.startswith('#') or len(cells) <= max(at.values()) or cells[at['id']] not in args.items:
                continue
            if cells[at['scope']] != 'In':
                sys.exit(f'kit.py: {cells[at["id"]]} is not in scope ({cells[at["scope"]]}); a decision brings it back.'
                         ' Nothing was written.')
            found[cells[at['id']]] = True
            mine.append((n, cells))
        if mine:
            plans.append((track, lines, head, at, mine))
    missing = [i for i in args.items if i not in found]
    if missing:
        sys.exit(f'kit.py: no inventory row {", ".join(missing)}. Nothing was written.')
    for track, lines, head, at, mine in plans:
        for n, cells in mine:
            cells[at['status']], cells[at['review']] = 'Done', '-'
            lines[n] = '\t'.join(cells)
            row = dict(zip(head, cells))
            print(f'{row["id"]}\tDone\tphase {row.get("phase", "-")}\t{row.get("item", "")}')
        track.write_text('\n'.join(lines), encoding='utf-8')
    import runpy
    evidence = runpy.run_path(str(HERE / 'check-evidence.py'))
    _, shown, _ = evidence['survey']()
    for item in args.items:
        where = shown.get(item)
        print(f'{item}\tevidence: {where.relative_to(ROOT).as_posix() if where else "none: cite " + item + " in its test"}')


def main(argv):
    if argv and argv[0] in SCRIPTS:
        script = HERE / SCRIPTS[argv[0]]
        command = ['bash', str(script)] if script.suffix == '.sh' else [sys.executable, str(script)]
        return subprocess.run(command + argv[1:]).returncode
    parser = argparse.ArgumentParser(prog='scripts/kit.py', description=__doc__.splitlines()[0],
                                     epilog='\n'.join(__doc__.splitlines()[1:]),
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest='cmd', required=True)
    d = sub.add_parser('defer', help='a row of the backlog')
    d.add_argument('item')
    d.add_argument('--reason', required=True)
    d.add_argument('--to', required=True, help='a phase, or end-of-phase')
    d.add_argument('--rows', help='inventory ids, separated by commas')
    d.add_argument('--from', dest='from_phase')
    d.add_argument('--task-set')
    c = sub.add_parser('decide', help='a row of the decision log')
    c.add_argument('decision')
    c.add_argument('--assumed', action='store_true')
    c.add_argument('--replaces', metavar='D-nnn')
    l = sub.add_parser('lesson', help='a row of the lessons')
    l.add_argument('what')
    l.add_argument('--cause', required=True)
    l.add_argument('--guard', required=True)
    l.add_argument('--status', choices=['open', 'guarded', 'proposed'], default='guarded')
    n = sub.add_parser('done', help='inventory items done')
    n.add_argument('items', nargs='+')
    args = parser.parse_args(argv)
    return {'defer': defer, 'decide': decide, 'lesson': lesson, 'done': done}[args.cmd](args) or 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
