#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""The register of security audits and findings, docs/security.

Usage:
  scripts/security.py report OUTPUT_DIR [--out FILE]   the report as one HTML page
  scripts/security.py record OUTPUT_DIR [--moment M] [--scope S] [--report URL]
                                                       register a full audit
  scripts/security.py add --verdict V --class C --where W --source S
                          [--severity SEV] [--backlog B-nnn] [--fixed REF]
                                                       register one finding
  scripts/security.py check [--phase ID]               check the register
  scripts/security.py status                           one line for status.py

`record` reads the output directory of a full audit of the skill
security-audit (run-metadata.json, coverage-ledger.json, findings.json),
runs the skill's two validators when Node.js is present, and appends the
run to audits.tsv and its confirmed and needs-validation records to
findings.tsv. A record already registered, by the hash of its
fingerprint, is not added twice. Only the class, the folder and the
severity reach the register: never a title, a line or a way to exploit.
`--moment` is `adoption`, `phase <id>` or `asked` (the default); `--scope`
is `full`, `changes` (since the last audit) or `paths`, read from the
run when not given.

`report` turns REPORT.md, FINDINGS-DETAIL.md and NEEDS-VALIDATION.md of
the output directory into one HTML page with no outside resource
(OUTPUT_DIR/report.html by default). It holds the full account, so it is
never committed: it is published to a private page of the maker, whose
address `--report` keeps in audits.tsv for the dashboard to link.

`check` fails on a malformed row, on an open finding that needs a
backlog row (confirmed low or worse, or needs validation) and has none
that exists, and on an action of .github/workflows (or of a composite
action of .github/actions) not pinned by its commit SHA. With --phase it also fails while that phase had no audit, and while a
phase named `Security audit` in docs/roadmap.md had no standard audit of
the whole repository.
The rules are in docs/security/README.md.
"""
import argparse
import collections
import csv
import datetime
import hashlib
import json
import pathlib
import re
import shutil
import subprocess
import sys
import tomllib
import zoneinfo

ROOT = pathlib.Path(__file__).resolve().parent.parent
HERE = ROOT / 'docs' / 'security'
SKILL = ROOT / '.claude' / 'skills' / 'security-audit'
AUDIT_COLUMNS = ['date', 'moment', 'profile', 'scope', 'commit', 'covered', 'units', 'confirmed',
                 'needs_validation', 'rejected', 'status', 'validated', 'report']
FINDING_COLUMNS = ['id', 'verdict', 'severity', 'class', 'where', 'found', 'source', 'backlog',
                   'status', 'closed', 'fingerprint']
SEVERITIES = ['critical', 'high', 'medium', 'low', 'info']
VERDICTS = {'confirmed', 'needs_validation'}
STATUSES = {'open', 'fixed', 'rejected'}
MOMENT = re.compile(r'adoption|asked|phase \S+')
DATE = re.compile(r'\d{4}-\d{2}-\d{2}')
# Units the run checked, and units that are not part of its claim.
CHECKED = {'covered', 'candidate'}
NOT_CLAIMED = {'out_of_scope', 'not_applicable'}


def read(name, columns):
    """The rows of a register, as dicts; the header must be `columns`."""
    path = HERE / name
    if not path.exists():           # a project that took the kit before the register
        return []
    with open(path, newline='', encoding='utf-8') as f:
        lines = [line for line in f if not line.startswith('#')]
    reader = csv.DictReader(lines, delimiter='\t', quoting=csv.QUOTE_NONE)
    if reader.fieldnames != columns:
        sys.exit(f'{path.relative_to(ROOT)}: the columns must be {columns}')
    return list(reader)


def append(name, columns, rows):
    path = HERE / name
    if not path.exists():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text('\t'.join(columns) + '\n', encoding='utf-8')
    with open(path, 'a', encoding='utf-8', newline='') as f:
        for row in rows:
            # A tab or a line break in a value would break the register.
            f.write('\t'.join(re.sub(r'[\t\r\n]+', ' ', str(row[c])).strip() or '-' for c in columns) + '\n')


def rewrite(name, columns, rows):
    """Writes a whole register again, keeping its `#` lines."""
    path = HERE / name
    head = [line for line in path.read_text(encoding='utf-8').splitlines(keepends=True) if line.startswith('#')]
    path.write_text(''.join(head) + '\t'.join(columns) + '\n', encoding='utf-8')
    append(name, columns, rows)


def next_id(findings):
    numbers = [int(r['id'][2:]) for r in findings if re.fullmatch(r'S-\d{3,}', r['id'])]
    return f'S-{max(numbers, default=0) + 1:03d}'


def short_hash(fingerprint):
    return hashlib.sha256(fingerprint.encode('utf-8')).hexdigest()[:12]


def where_of(record):
    """The folder of the first step of a record's trace: enough to find
    the work, too little to point at the flaw."""
    for step in record.get('trace') or []:
        if isinstance(step, dict) and step.get('file'):
            parent = pathlib.PurePosixPath(step['file']).parent.as_posix()
            return '.' if parent in ('', '.') else parent
    return '-'


def class_name(block):
    """`ATTACK-CLASSES.md#Access control` -> `Access control`."""
    return (block or '').split('#', 1)[-1].strip() or '-'


def validators(out):
    """'yes' when both validators of the skill pass, 'no' without Node.js;
    stops when one fails, since a run that fails them is not finished."""
    node = shutil.which('node')
    if not node:
        return 'no'
    for script, data in (('validate-coverage-ledger.cjs', 'coverage-ledger.json'),
                         ('validate-findings.cjs', 'findings.json')):
        run = subprocess.run([node, str(SKILL / script), str(out / data)], capture_output=True, text=True)
        if run.returncode != 0:
            sys.exit(f'{script} rejects {out / data}; finish the audit before recording it:\n'
                     + (run.stdout + run.stderr)[-2000:])
    return 'yes'


def load_json(path):
    try:
        return json.loads(path.read_text(encoding='utf-8'))
    except (OSError, ValueError) as error:
        sys.exit(f'{path}: {error}')


def record(out, moment, scope, report, today):
    out = pathlib.Path(out).expanduser().resolve()
    meta = load_json(out / 'run-metadata.json')
    ledger = load_json(out / 'coverage-ledger.json')
    results = load_json(out / 'findings.json')
    if not isinstance(meta, dict) or not isinstance(ledger, list) or not isinstance(results, list):
        sys.exit(f'{out}: not the output of a full audit of the skill security-audit')
    if meta.get('run_status') not in ('complete', 'incomplete'):
        sys.exit(f'{out}: run_status is {meta.get("run_status")!r}; record an audit once it is complete or incomplete')
    if meta.get('profile', 'standard') not in ('quick', 'standard', 'deep'):
        sys.exit(f'{out}: unknown profile {meta.get("profile")!r}')
    validated = validators(out)
    audits = read('audits.tsv', AUDIT_COLUMNS)
    findings = read('findings.tsv', FINDING_COLUMNS)

    units = [u for u in ledger if isinstance(u, dict)]
    claimed = [u for u in units if u.get('status') not in NOT_CLAIMED]
    classes = {}
    for u in units:
        for fp in u.get('result_fingerprints') or []:
            classes.setdefault(fp, class_name(u.get('attack_class') or u.get('ordinary_attack_class_block')))
    counts = collections.Counter(r.get('verdict') for r in results if isinstance(r, dict))
    commit = re.search(r'\b[0-9a-f]{7,40}\b', json.dumps(meta.get('source_ref') or ''))
    if scope is None:
        scope = 'paths' if meta.get('scope_paths') else 'full'
    audit = {'date': today, 'moment': moment, 'profile': meta.get('profile') or 'standard', 'scope': scope,
             'commit': commit.group(0)[:12] if commit else '-', 'covered': sum(u.get('status') in CHECKED for u in claimed),
             'units': len(claimed), 'confirmed': counts['confirmed'],
             'needs_validation': counts['needs_validation'], 'rejected': counts['rejected'],
             'status': meta['run_status'],
             'validated': validated, 'report': report or '-'}

    # A finding fixed earlier and found again is a regression: it gets a new row.
    known = {r['fingerprint'] for r in findings if r['status'] != 'fixed'}
    added = []
    for r in results:
        if not isinstance(r, dict) or r.get('verdict') not in VERDICTS or not r.get('fingerprint'):
            continue
        digest = short_hash(r['fingerprint'])
        if digest in known:
            continue
        known.add(digest)
        severity = '-'
        if r['verdict'] == 'confirmed':
            severity = str((r.get('severity') or {}).get('overall_severity') or 'medium')
            severity = 'info' if severity == 'informational' else severity
            if severity not in SEVERITIES:
                sys.exit(f'{r["fingerprint"]}: unknown severity {severity!r}')
        row = {'id': next_id(findings + added), 'verdict': r['verdict'], 'severity': severity,
               'class': classes.get(r['fingerprint'], '-'), 'where': where_of(r), 'found': today,
               'source': f'audit {today}', 'backlog': '-', 'status': 'open', 'closed': '-',
               'fingerprint': digest}
        added.append(row)
    # The same run recorded again (to add its report) replaces its row.
    same = [a for a in audits if (a['date'], a['moment'], a['commit']) == (audit['date'], moment, audit['commit'])]
    if same:
        rewrite('audits.tsv', AUDIT_COLUMNS, [audit if a is same[-1] else a for a in audits if a is same[-1] or a not in same])
    else:
        append('audits.tsv', AUDIT_COLUMNS, [audit])
    append('findings.tsv', FINDING_COLUMNS, added)
    print(f'Recorded the audit: {audit["covered"]} of {audit["units"]} units checked, '
          f'{audit["confirmed"]} confirmed, {audit["needs_validation"]} need validation, '
          f'{audit["rejected"]} rejected; validators: {validated}.')
    for row in added:
        print(f'{row["id"]} {row["verdict"]} {row["severity"]} {row["class"]} in {row["where"]}: '
              'give it a backlog row (scripts/kit.py defer) unless it is fixed in this phase, and write its id in `backlog`.')


REPORT_FILES = ['REPORT.md', 'FINDINGS-DETAIL.md', 'NEEDS-VALIDATION.md']
REPORT_CSS = """body{margin:0;background:#fafafb;color:#2a2a30;font:16px/1.55 system-ui,-apple-system,"Segoe UI",sans-serif}
main{max-width:860px;margin:0 auto;padding:32px 18px 64px}h1{font-size:30px;line-height:1.15}h2{margin-top:2em;font-size:22px}
h3{font-size:18px}code,pre{font:14px/1.45 ui-monospace,Menlo,Consolas,monospace}pre{background:#eef0f3;padding:12px;border-radius:8px;overflow-x:auto}
code{background:#eef0f3;padding:0 4px;border-radius:4px}pre code{background:none;padding:0}table{border-collapse:collapse;width:100%;font-size:14px;display:block;overflow-x:auto}
th,td{border-bottom:1px solid #d8d8de;padding:6px 8px;text-align:left;vertical-align:top}nav{font-size:14px;color:#63636b}
@media(prefers-color-scheme:dark){body{background:#222226;color:#e8e8ec}pre,code{background:#2e2e32}th,td{border-color:#44444a}}"""


def inline(text):
    """Escapes a line of Markdown, then renders its code, bold and links."""
    import html
    parts = re.split(r'(`[^`]+`)', text)
    out = []
    for part in parts:
        if part.startswith('`') and part.endswith('`') and len(part) > 1:
            out.append('<code>' + html.escape(part[1:-1]) + '</code>')
            continue
        s = html.escape(part)
        s = re.sub(r'\*\*(.+?)\*\*', r'<b>\1</b>', s)
        # Only plain web links: nothing in a report can run on the page.
        s = re.sub(r'\[([^\]]+)\]\((https?://[^)\s]+)\)', r'<a href="\2">\1</a>', s)
        out.append(s)
    return ''.join(out)


def markdown(text):
    """The Markdown of the skill's reports, as HTML: headings, lists, tables,
    code blocks and paragraphs. Every character of the source is escaped."""
    import html
    out, para, lst, table, code = [], [], None, [], None
    def flush():
        nonlocal para, lst, table
        if para:
            out.append('<p>' + inline(' '.join(para)) + '</p>')
        if lst:
            out.append(f'<{lst[0]}>' + ''.join(f'<li>{inline(i)}</li>' for i in lst[1]) + f'</{lst[0]}>')
        if table:
            rows = [r for r in table if not re.fullmatch(r'\|?[\s:|-]+\|?', r)]
            cells = lambda r: [c.strip() for c in r.strip().strip('|').split('|')]
            body = ''.join('<tr>' + ''.join(f'<td>{inline(c)}</td>' for c in cells(r)) + '</tr>' for r in rows[1:])
            head = ''.join(f'<th>{inline(c)}</th>' for c in cells(rows[0])) if rows else ''
            out.append(f'<table><thead><tr>{head}</tr></thead><tbody>{body}</tbody></table>')
        para, lst, table = [], None, []
    for line in text.splitlines():
        if code is not None:
            if line.startswith('```'):
                out.append('<pre><code>' + html.escape('\n'.join(code)) + '</code></pre>')
                code = None
            else:
                code.append(line)
            continue
        if line.startswith('```'):
            flush()
            code = []
        elif m := re.match(r'(#{1,6})\s+(.*)', line):
            flush()
            level = min(len(m.group(1)) + 1, 6)
            out.append(f'<h{level}>{inline(m.group(2))}</h{level}>')
        elif line.lstrip().startswith('|'):
            if para or lst:
                flush()
            table.append(line)
        elif m := re.match(r'\s*(?:([-*])|\d+[.)])\s+(.*)', line):
            kind = 'ul' if m.group(1) else 'ol'
            if para or table or (lst and lst[0] != kind):
                flush()
            lst = lst or (kind, [])
            lst[1].append(m.group(2))
        elif not line.strip():
            flush()
        elif lst and line.startswith(' '):
            lst[1][-1] += ' ' + line.strip()
        else:
            if lst or table:
                flush()
            para.append(line.strip())
    if code is not None:
        out.append('<pre><code>' + html.escape('\n'.join(code)) + '</code></pre>')
    flush()
    return '\n'.join(out)


def report_page(out, dest=None):
    """Writes the report of a full audit as one HTML page; returns its path."""
    import html
    parts = [(name, (out / name).read_text(encoding='utf-8')) for name in REPORT_FILES if (out / name).is_file()]
    if not parts:
        sys.exit(f'{out}: no {", ".join(REPORT_FILES)}; the report is written in Phase 6 of the audit')
    meta = {}
    if (out / 'run-metadata.json').is_file():
        meta = load_json(out / 'run-metadata.json')
    title = f'Security audit of {meta.get("repo") or ROOT.name}'
    nav = ' · '.join(f'<a href="#{n.lower().replace(".md", "")}">{html.escape(n)}</a>' for n, _ in parts)
    body = ''.join(f'<section id="{n.lower().replace(".md", "")}">{markdown(text)}</section>' for n, text in parts)
    page = (f'<!DOCTYPE html>\n<html lang="en"><head><meta charset="utf-8">'
            f'<meta name="viewport" content="width=device-width, initial-scale=1"><meta name="robots" content="noindex">'
            f'<title>{html.escape(title)}</title><style>{REPORT_CSS}</style></head><body><main>'
            f'<h1>{html.escape(title)}</h1><nav>{html.escape(str(meta.get("profile", "")))} · '
            f'{html.escape(str(meta.get("source_ref", "")))} · {nav}</nav>{body}</main></body></html>\n')
    path = pathlib.Path(dest).expanduser() if dest else out / 'report.html'
    path.write_text(page, encoding='utf-8')
    return path


def add(args, today):
    findings = read('findings.tsv', FINDING_COLUMNS)
    confirmed = args.verdict == 'confirmed'
    if confirmed != bool(args.severity):
        sys.exit('A confirmed finding needs --severity; a needs_validation finding has none.')
    row = {'id': next_id(findings), 'verdict': args.verdict, 'severity': args.severity or '-',
           'class': args.cls, 'where': args.where, 'found': today, 'source': args.source,
           'backlog': args.backlog or '-', 'status': 'fixed' if args.fixed else 'open',
           'closed': f'{today} {args.fixed}' if args.fixed else '-', 'fingerprint': '-'}
    problems = check_findings([row], set())
    if args.backlog:
        problems = [p for p in problems if 'backlog' not in p]
    if problems:
        sys.exit('\n'.join(problems))
    append('findings.tsv', FINDING_COLUMNS, [row])
    print(row['id'])


def needs_backlog(row):
    return row['status'] == 'open' and (row['verdict'] == 'needs_validation' or row['severity'] != 'info')


def check_findings(findings, backlog):
    problems, seen = [], set()
    for n, r in enumerate(findings, start=1):
        at = f'findings.tsv row {n} ({r.get("id") or "no id"})'
        if not re.fullmatch(r'S-\d{3,}', r['id'] or ''):
            problems.append(f'{at}: id must be S- and at least three digits')
        if r['id'] in seen:
            problems.append(f'{at}: id used twice')
        seen.add(r['id'])
        if r['verdict'] not in VERDICTS:
            problems.append(f'{at}: verdict must be one of {sorted(VERDICTS)}')
        elif r['verdict'] == 'confirmed' and r['severity'] not in SEVERITIES:
            problems.append(f'{at}: a confirmed finding needs a severity, one of {SEVERITIES}')
        elif r['verdict'] == 'needs_validation' and r['severity'] != '-':
            problems.append(f'{at}: a needs_validation finding has no severity; write -')
        for col in ('class', 'where', 'source'):
            if not (r[col] or '').strip(' -'):
                problems.append(f'{at}: {col} is empty')
        if not DATE.fullmatch(r['found'] or ''):
            problems.append(f'{at}: found must be YYYY-MM-DD')
        if r['status'] not in STATUSES:
            problems.append(f'{at}: status must be one of {sorted(STATUSES)}')
        elif r['status'] != 'open' and not (r['closed'] or '').strip(' -'):
            problems.append(f'{at}: a {r["status"]} finding needs closed (the day and the pull request)')
        if r['verdict'] in VERDICTS and needs_backlog(r) and r['backlog'] not in backlog:
            problems.append(f'{at}: an open {r["severity"] if r["severity"] != "-" else "needs_validation"} '
                            'finding needs a row of docs/backlog/deferred.tsv in backlog (scripts/kit.py defer)')
    return problems


def check_audits(audits):
    problems = []
    for n, a in enumerate(audits, start=1):
        at = f'audits.tsv row {n}'
        if not DATE.fullmatch(a['date'] or ''):
            problems.append(f'{at}: date must be YYYY-MM-DD')
        if not MOMENT.fullmatch(a['moment'] or ''):
            problems.append(f'{at}: moment must be adoption, asked or "phase <id>"')
        if a['profile'] not in ('quick', 'standard', 'deep'):
            problems.append(f'{at}: profile must be quick, standard or deep')
        if a['commit'] != '-' and not re.fullmatch(r'[0-9a-f]{7,40}', a['commit'] or ''):
            problems.append(f'{at}: commit must be a commit hash or -')
        if a['scope'] not in ('full', 'changes', 'paths'):
            problems.append(f'{at}: scope must be full, changes or paths')
        for col in ('covered', 'units', 'confirmed', 'needs_validation', 'rejected'):
            if not (a[col] or '').isdigit():
                problems.append(f'{at}: {col} must be a number')
        if a['status'] not in ('complete', 'incomplete'):
            problems.append(f'{at}: status must be complete or incomplete')
        if a['validated'] not in ('yes', 'no'):
            problems.append(f'{at}: validated must be yes or no')
        if a['report'] != '-' and not re.fullmatch(r'https://[^\s<>"\']+', a['report'] or ''):
            problems.append(f'{at}: report must be an https:// address or -')
    return problems


def backlog_ids():
    path = ROOT / 'docs' / 'backlog' / 'deferred.tsv'
    with open(path, newline='', encoding='utf-8') as f:
        lines = [line for line in f if not line.startswith('#')]
    return {r['id'] for r in csv.DictReader(lines, delimiter='\t', quoting=csv.QUOTE_NONE)}


def audit_phases():
    """The ids of the phases of docs/roadmap.md named `Security audit`:
    the milestones the plan judged critical, which need a standard audit."""
    try:
        text = (ROOT / 'docs' / 'roadmap.md').read_text(encoding='utf-8')
    except OSError:
        return set()
    return set(re.findall(r'^\|\s*\*\*([^*\s]+)\*\*\s+Security audit\b', text, re.M | re.I))


USES = re.compile(r'^\s*(?:-\s+)?uses:\s*[\'"]?([^\s\'"#]+)', re.M)


def check_actions():
    """Every action a workflow runs is named by a commit: a tag or a branch can be moved by its owner to
    code nobody reviewed, which then runs with the tokens of the job."""
    problems = []
    github = ROOT / '.github'
    for path in sorted([*github.glob('workflows/*.y*ml'), *github.glob('actions/**/action.y*ml')]):
        text = path.read_text(encoding='utf-8', errors='replace')
        for m in USES.finditer(text):
            action = m.group(1)
            if action.startswith(('./', 'docker://')) or re.search(r'@[0-9a-f]{40}([0-9a-f]{24})?$', action):
                continue
            line = text.count('\n', 0, m.start()) + 1
            problems.append(f'{path.relative_to(ROOT).as_posix()}:{line}: the action {action} is named by a tag or '
                            'a branch, which its owner can move: pin it by its commit SHA, with the version in '
                            'a comment (docs/security/README.md)')
    return problems


def check(phase):
    audits = read('audits.tsv', AUDIT_COLUMNS)
    findings = read('findings.tsv', FINDING_COLUMNS)
    problems = check_audits(audits) + check_findings(findings, backlog_ids()) + check_actions()
    if phase and not any(a['moment'] == f'phase {phase}' for a in audits):
        problems.append(f'phase "{phase}" cannot close: it has no security audit in docs/security/audits.tsv '
                        '(the skill security-audit, then scripts/security.py record --moment "phase '
                        f'{phase}")')
    elif phase in audit_phases() and not any(a['moment'] == f'phase {phase}' and a['profile'] in ('standard', 'deep')
                                              and a['scope'] == 'full' for a in audits):
        problems.append(f'phase "{phase}" is a security audit phase: it needs a standard (or deep) audit '
                        'of the whole repository, not a quick or scoped one')
    for p in problems:
        print(p, file=sys.stderr)
    if problems:
        sys.exit(1)
    open_rows = [f for f in findings if f['status'] == 'open']
    print(f'{len(audits)} audits, {len(findings)} findings, {len(open_rows)} open')


def summary():
    """The state of security, as the dashboard and status.py read it."""
    audits = read('audits.tsv', AUDIT_COLUMNS)
    findings = read('findings.tsv', FINDING_COLUMNS)
    open_rows = [f for f in findings if f['status'] == 'open']
    by = collections.Counter(f['severity'] for f in open_rows if f['verdict'] == 'confirmed')
    return {'audits': audits, 'findings': findings, 'open': open_rows,
            'severity': {s: by[s] for s in SEVERITIES},
            'needs_validation': sum(f['verdict'] == 'needs_validation' for f in open_rows),
            'last': audits[-1] if audits else None}


def status_line(today):
    s = summary()
    parts = [f'{n} {sev}' for sev, n in s['severity'].items() if n]
    if s['needs_validation']:
        parts.append(f'{s["needs_validation"]} to validate')
    line = 'Security: ' + (', '.join(parts) + ' open' if parts else 'no open finding')
    last = s['last']
    if last:
        days = (datetime.date.fromisoformat(today) - datetime.date.fromisoformat(last['date'])).days
        line += f'; last audit {days} days ago ({last["moment"]}, {last["profile"]})'
    else:
        line += '; no full audit yet (it runs when a phase closes)'
    if s['severity']['critical'] or s['severity']['high']:
        line += '. Fix the critical and high findings first (docs/security/README.md)'
    return line + '.'


def project_today():
    """Today in the project's time zone, as the state report and the dashboard count the days."""
    try:
        cfg = tomllib.loads((ROOT / 'docs' / 'dashboard' / 'config.toml').read_text(encoding='utf-8'))
        tz = zoneinfo.ZoneInfo(cfg.get('timezone') or 'UTC')
    except (OSError, tomllib.TOMLDecodeError, zoneinfo.ZoneInfoNotFoundError, ValueError):
        return datetime.date.today().isoformat()
    return datetime.datetime.now(tz).date().isoformat()


def main(argv):
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('--date', default=project_today(), help=argparse.SUPPRESS)
    sub = p.add_subparsers(dest='cmd', required=True)
    r = sub.add_parser('record')
    r.add_argument('output_dir')
    r.add_argument('--moment', default='asked')
    r.add_argument('--scope', choices=['full', 'changes', 'paths'])
    r.add_argument('--report', metavar='URL')
    h = sub.add_parser('report')
    h.add_argument('output_dir')
    h.add_argument('--out')
    a = sub.add_parser('add')
    a.add_argument('--verdict', required=True, choices=sorted(VERDICTS))
    a.add_argument('--severity', choices=SEVERITIES)
    a.add_argument('--class', dest='cls', required=True)
    a.add_argument('--where', required=True)
    a.add_argument('--source', required=True)
    a.add_argument('--backlog')
    a.add_argument('--fixed', metavar='PULL_REQUEST')
    c = sub.add_parser('check')
    c.add_argument('--phase')
    sub.add_parser('status')
    args = p.parse_args(argv)
    if not DATE.fullmatch(args.date):
        sys.exit('--date must be YYYY-MM-DD')
    if args.cmd == 'record':
        if not MOMENT.fullmatch(args.moment):
            sys.exit('--moment must be adoption, asked or "phase <id>"')
        if args.report and not re.fullmatch(r'https://[^\s<>"\']+', args.report):
            sys.exit('--report must be an https:// address')
        record(args.output_dir, args.moment, args.scope, args.report, args.date)
    elif args.cmd == 'report':
        print(report_page(pathlib.Path(args.output_dir).expanduser(), args.out))
    elif args.cmd == 'add':
        add(args, args.date)
    elif args.cmd == 'check':
        check(args.phase)
    else:
        print(status_line(args.date))


if __name__ == '__main__':
    main(sys.argv[1:])
