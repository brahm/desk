#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Records how the coding agent worked in each session, for the dashboard.

Usage: scripts/sessions.py record      (run by the agent's Stop hook)

The hook passes a JSON object on stdin with the path of the session's
transcript. This script reads the transcript of Claude Code or Codex and
writes one row per session in docs/dashboard/sessions.tsv, replaced at the
end of every turn: the agent time, turns, tokens, the cost the same tokens
would have at API prices, how much of the new code called code that
already existed (reuse), the last test run, and where the tokens went:
building (the steps that wrote files), checking (the steps that ran the
tests) and fixing (the edits made while the last test run was failing);
what is left of the total went into reading and planning. No prompt or
reply text is kept: the task is the git branch. Any failure leaves the
file as it was and never stops the agent.

The measures follow the band of ponytail by Dietrich Gebert
(https://github.com/DietrichGebert/ponytail, MIT licence).
"""
import csv
import datetime
import io
import json
import os
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
PATH = ROOT / 'docs' / 'dashboard' / 'sessions.tsv'
SPLIT = ['build', 'check', 'fix']        # tokens by kind of work; the rest of `tokens` is reading and planning
COLUMNS = ['session', 'agent', 'started', 'task', 'model', 'turns', 'agent_minutes', 'tokens',
           'output_tokens', 'cost_usd', 'reused', 'new', 'tests'] + SPLIT + ['kit']
# REUSE-IgnoreStart
HEADER = ('# SPDX-FileCopyrightText: 2026 Desk contributors\n'
          '# SPDX-License-Identifier: GPL-3.0-or-later\n')
# REUSE-IgnoreEnd
IDLE = datetime.timedelta(minutes=30)  # a longer pause inside a turn is waiting, not work

# USD per million tokens: input, cache write (5 min), cache write (1 h), cache read, output.
# Prices of 2026-10, Claude only: a model not listed gets no cost rather than a guess.
PRICES = {
    'claude-fable-5-2': (10, 12.5, 20, 0.25, 50), 'claude-fable-5-1': (10, 12.5, 20, 0.25, 50),
    'claude-opus-5-5': (4, 5, 8, 0.2, 20), 'claude-opus-5': (5, 6.25, 10, 0.5, 25),
    'claude-opus-4-8': (5, 6.25, 10, 0.5, 25), 'claude-opus-4-7': (5, 6.25, 10, 0.5, 25),
    'claude-sonnet-5-5': (2, 2.5, 4, 0.1, 10), 'claude-sonnet-5': (2, 2.5, 4, 0.2, 10),
    'claude-sonnet-4-6': (3, 3.75, 6, 0.3, 15), 'claude-haiku-5-5': (0.1, 0.125, 0.2, 0.01, 0.5),
    'claude-haiku-4-5': (1, 1.25, 2, 0.1, 5),
}
TEST_CMD = re.compile(r'\b(npm (run )?test|pnpm (run )?test|yarn test|bun test|npx (jest|vitest)|jest|vitest'
                      r'|pytest|python3? -m (pytest|unittest)|go test|cargo test|mvn test|gradle test|rspec'
                      r'|phpunit|dotnet test|node --test|deno test|make test|scripts/check-all\.sh)\b')
DEFS = [
    (re.compile(r'\.py$'), [r'^\s*(?:async\s+)?def\s+([A-Za-z]\w*)', r'^\s*class\s+([A-Za-z]\w*)']),
    (re.compile(r'\.[cm]?[jt]sx?$'), [r'^\s*export\s+(?:default\s+)?(?:async\s+)?(?:function\*?|class|const|let|var)'
                                      r'\s+([A-Za-z_$][\w$]*)', r'^\s*(?:async\s+)?function\*?\s+([A-Za-z_$][\w$]*)']),
    (re.compile(r'\.go$'), [r'^func\s+(?:\([^)]*\)\s*)?([A-Za-z]\w*)']),
    (re.compile(r'\.rs$'), [r'^\s*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)']),
    (re.compile(r'\.rb$'), [r'^\s*def\s+(?:self\.)?([A-Za-z]\w*[?!]?)']),
]
SKIP = re.compile(r'(^|/)(node_modules|vendor|dist|build|\.venv|venv|tests?|__tests__|spec|fixtures)(/|$)'
                  r'|(^|/)(test_[^/]*|[^/]*(_test|\.test|\.spec|\.min)\.[a-z]+)$')
GENERIC = {'main', 'init', 'run', 'get', 'set', 'test', 'setup', 'open', 'close', 'read', 'write', 'start',
           'stop', 'load', 'save', 'update', 'create', 'delete', 'handle', 'render', 'index', 'new', 'call'}


def defs_in(name, text):
    """The names a source file defines at its top level, by the rules of its language."""
    for ext, patterns in DEFS:
        if ext.search(name):
            return {m.group(1) for p in patterns for m in re.finditer(p, text, re.M)}
    return set()


def is_source(name):
    return any(ext.search(name) for ext, _ in DEFS) and not SKIP.search(name)


def known_defs():
    """Every name the project's source files define: what new code can reuse."""
    try:
        out = subprocess.run(['git', 'grep', '-nIE', r'^\s*(export|async|def|class|function|func|pub|fn)\s'],
                             cwd=ROOT, capture_output=True, encoding='utf-8', errors='replace',
                             timeout=20).stdout
    except (OSError, subprocess.SubprocessError):
        return set()
    names = set()
    for row in out.splitlines():
        name, _, rest = row.partition(':')
        if is_source(name):
            names |= defs_in(name, rest.partition(':')[2])
    return names


class Session:
    """What one transcript says, whatever agent wrote it."""

    def __init__(self):
        self.model, self.turns, self.busy = '', 0, datetime.timedelta()
        self.tokens = self.output = 0
        self.cost = 0.0
        self.priced = True
        self.started = None
        self.added = []          # (file, added text) of every edit, in order
        self.tests = 'none'
        self.failing = False     # the last test run failed: the edits that follow are fixes
        self.split = None        # tokens by kind of work (SPLIT), for an agent whose log tells them apart
        self._last, self._waiting = None, False

    def at(self, stamp, starts_turn=False):
        """Counts agent time: the gaps inside a turn, without long pauses."""
        try:
            t = datetime.datetime.fromisoformat(str(stamp).replace('Z', '+00:00'))
        except ValueError:
            return
        self.started = self.started or t
        if starts_turn:
            self._last, self._waiting = t, True
            return
        if self._waiting:            # a turn counts once the agent answers it
            self.turns, self._waiting = self.turns + 1, False
        if self._last is not None and t > self._last:
            if t - self._last <= IDLE:
                self.busy += t - self._last
            self._last = t

    def edit(self, file, before, after):
        if os.path.isabs(file):      # a parent folder named build or test must not hide the file
            file = os.path.relpath(file, ROOT)
        old = set(before.splitlines())
        self.added.append((file, '\n'.join(l for l in after.splitlines() if l not in old)))
        if is_source(file) and self.tests.startswith(('pass', 'fail')):
            self.tests = 'stale'

    def test_run(self, failed, output):
        def num(pattern):
            m = re.search(pattern, output)
            return m.group(1) if m else ''
        self.failing = failed
        if failed:
            self.tests = ('fail ' + num(r'(\d+) (?:failed|failing)')).strip()
        else:
            self.tests = ('pass ' + (num(r'(\d+) (?:passed|passing)') or num(r'Ran (\d+) tests?'))).strip()

    def reuse(self, known):
        """(reused, new): names the session's code called that existed, and names it defined."""
        created, reused = set(), set()
        for file, text in self.added:
            if is_source(file):
                created |= defs_in(file, text)
        for file, text in self.added:
            if is_source(file):
                for m in re.finditer(r'(?<![\w$.])([A-Za-z_$][\w$]*)\s*\(', text):
                    n = m.group(1)
                    if n in known and n not in created and n.lower() not in GENERIC:
                        reused.add(n)
        return len(reused), len(created)


def claude(records, session, subagents=()):
    """Reads Claude Code records: usage once per message, subagents included."""
    seen, calls, models = set(), {}, {}
    work = {}                # message id -> [its tokens, the kinds of work its tool calls did]

    def kind_of(block, failing=False):
        """The kind of work of a tool call, or None for one that only reads."""
        name = block.get('name')
        if name == 'Bash' and TEST_CMD.search(str((block.get('input') or {}).get('command', ''))):
            return 'check'
        if name in ('Edit', 'MultiEdit', 'Write'):
            return 'fix' if failing else 'build'
        return None
    for r in records:
        kind, msg = r.get('type'), r.get('message') or {}
        content = msg.get('content')
        if kind == 'user':
            results = [b for b in content if isinstance(b, dict) and b.get('type') == 'tool_result'] \
                if isinstance(content, list) else []
            session.at(r.get('timestamp'), starts_turn=not results and not r.get('isMeta'))
            for b in results:
                call = calls.pop(b.get('tool_use_id'), None)
                if call and call[0] == 'test':
                    out = b.get('content')
                    out = out if isinstance(out, str) else ' '.join(
                        c.get('text', '') for c in out or [] if isinstance(c, dict))
                    session.test_run(bool(b.get('is_error')), out)
        elif kind == 'assistant' and msg.get('model') not in (None, '<synthetic>'):
            session.at(r.get('timestamp'))
            entry = work.setdefault(msg.get('id'), [0, set()])
            if msg.get('id') not in seen:
                seen.add(msg.get('id'))
                models[msg['model']] = models.get(msg['model'], 0) + 1
                entry[0] = usage(session, msg['model'], msg.get('usage') or {})
            for b in content if isinstance(content, list) else []:
                if not isinstance(b, dict) or b.get('type') != 'tool_use':
                    continue
                name, args = b.get('name'), b.get('input') or {}
                entry[1].add(kind_of(b, session.failing))
                if name == 'Bash' and TEST_CMD.search(str(args.get('command', ''))):
                    calls[b.get('id')] = ('test',)
                elif name in ('Edit', 'MultiEdit', 'Write'):
                    file = str(args.get('file_path', ''))
                    for e in args.get('edits') or [args]:
                        session.edit(file, e.get('old_string', ''), e.get('new_string', e.get('content', '')))
    for r in subagents:
        msg = r.get('message') or {}
        if r.get('type') != 'assistant' or not msg.get('model'):
            continue
        entry = work.setdefault(msg.get('id'), [0, set()])
        if msg.get('id') not in seen:
            seen.add(msg.get('id'))
            entry[0] = usage(session, msg['model'], msg.get('usage') or {})
        content = msg.get('content')
        for b in content if isinstance(content, list) else []:
            if isinstance(b, dict) and b.get('type') == 'tool_use':
                entry[1].add(kind_of(b))     # its edits count as building: its test runs are not followed
    session.model = max(models, key=models.get) if models else ''
    # A message is one step of the agent: its tokens go to the costliest kind of work it did.
    session.split = dict.fromkeys(SPLIT, 0)
    for tokens, kinds in work.values():
        kind = next((k for k in ('fix', 'build', 'check') if k in kinds), None)
        if kind:
            session.split[kind] += tokens


def usage(session, model, u):
    """Adds the tokens and the price of one message to the session. Returns its tokens."""
    cache = u.get('cache_creation') or {}
    w5 = cache.get('ephemeral_5m_input_tokens', u.get('cache_creation_input_tokens', 0)) or 0
    w1 = cache.get('ephemeral_1h_input_tokens', 0) or 0
    inp, read, out = u.get('input_tokens', 0) or 0, u.get('cache_read_input_tokens', 0) or 0, u.get('output_tokens', 0) or 0
    total = inp + read + w5 + w1 + out
    session.tokens += total
    session.output += out
    price = PRICES.get(re.sub(r'(\[.*\]|-\d{8})$', '', model))
    if price is None or u.get('speed') == 'fast':
        session.priced = False
    else:
        session.cost += (inp * price[0] + w5 * price[1] + w1 * price[2] + read * price[3] + out * price[4]) / 1e6
    return total


def codex(records, session):
    """Reads a Codex rollout: token totals, shell runs and apply_patch edits."""
    calls, total = {}, None
    for r in records:
        p, kind = r.get('payload') or {}, r.get('type')
        if kind == 'turn_context' and p.get('model'):
            session.model = p['model']
        elif kind == 'event_msg' and p.get('type') == 'user_message':
            session.at(r.get('timestamp'), starts_turn=True)
        elif kind == 'event_msg' and p.get('type') == 'token_count':
            total = ((p.get('info') or {}).get('total_token_usage')) or total
        elif kind == 'response_item':
            session.at(r.get('timestamp'))
            if p.get('type') == 'function_call':
                try:
                    args = json.loads(p.get('arguments') or '{}')
                except ValueError:
                    args = {}
                cmd = args.get('command') or args.get('cmd') or ''
                cmd = ' '.join(cmd) if isinstance(cmd, list) else str(cmd)
                if TEST_CMD.search(cmd):
                    calls[p.get('call_id')] = True
                if 'apply_patch' in cmd:
                    patch(session, cmd)
            elif p.get('type') == 'custom_tool_call' and p.get('name') == 'apply_patch':
                patch(session, str(p.get('input', '')))
            elif p.get('type') == 'function_call_output' and calls.pop(p.get('call_id'), None):
                out = p.get('output')
                out = out if isinstance(out, str) else json.dumps(out)
                code = re.search(r'(?:exit_code"?:\s*|Exit code:\s*|Process exited with code )(\d+)', out)
                session.test_run(bool(code and code.group(1) != '0'), out)
    if total:
        session.tokens = total.get('total_tokens') or (total.get('input_tokens', 0) + total.get('output_tokens', 0))
        session.output = total.get('output_tokens', 0) + total.get('reasoning_output_tokens', 0)
    session.priced = False   # Codex logs no price; the plan pays it


def patch(session, text):
    """The added lines of an apply_patch text, file by file."""
    file, added = '', []
    for line in text.splitlines():
        m = re.match(r'\*\*\* (?:Add|Update) File: (.+)', line)
        if m:
            if file:
                session.edit(file, '', '\n'.join(added))
            file, added = m.group(1).strip(), []
        elif line.startswith('+') and not line.startswith('+++'):
            added.append(line[1:])
    if file:
        session.edit(file, '', '\n'.join(added))


def read_jsonl(path):
    records = []
    with open(path, encoding='utf-8', errors='replace') as f:
        for line in f:
            if line.startswith('{'):
                try:
                    records.append(json.loads(line))
                except ValueError:
                    pass
    return records


def git_branch():
    try:
        return subprocess.run(['git', 'rev-parse', '--abbrev-ref', 'HEAD'], cwd=ROOT, capture_output=True,
                              encoding='utf-8', errors='replace', timeout=10).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return ''


def read_rows(path=PATH):
    """The rows of sessions.tsv, as dicts; none when it does not exist."""
    try:
        lines = [l for l in path.read_text(encoding='utf-8').splitlines(keepends=True) if not l.startswith('#')]
    except OSError:
        return []
    # A row cut short (a merge conflict, a hand edit) is left out instead of breaking the readers.
    return [r for r in csv.DictReader(lines, delimiter='\t', quoting=csv.QUOTE_NONE)
            if None not in r.values() and None not in r]



def write_rows(rows, path=PATH):
    head = ''.join(l for l in path.read_text(encoding='utf-8').splitlines(keepends=True)
                   if l.startswith('#')) if path.exists() else HEADER
    out = io.StringIO()
    w = csv.DictWriter(out, COLUMNS, delimiter='\t', quoting=csv.QUOTE_NONE, escapechar='\\',
                       lineterminator='\n', extrasaction='ignore', restval='-')   # `-`: a row from before the column
    w.writeheader()
    w.writerows(rows)
    tmp = path.with_name(path.name + '.tmp')       # replaced in one step, never left half written
    tmp.write_text(head + out.getvalue(), encoding='utf-8')
    os.replace(tmp, path)


def row_for(hook):
    """The sessions.tsv row of the session the hook names, or None."""
    transcript = pathlib.Path(str(hook.get('transcript_path') or ''))
    if not transcript.is_file():
        return None
    records = read_jsonl(transcript)
    session = Session()
    if any('payload' in r for r in records[:5]):
        agent = 'codex'
        codex(records, session)
    else:
        agent = 'claude'
        folder = transcript.with_suffix('') / 'subagents'
        subs = [r for f in sorted(folder.glob('*.jsonl')) for r in read_jsonl(f)] if folder.is_dir() else []
        claude(records, session, subs)
    if not session.started or not session.tokens:
        return None
    reused, new = session.reuse(known_defs())
    sid = str(hook.get('session_id') or transcript.stem)[-12:]
    task = re.sub(r'[\t\n\\]', ' ', git_branch())[:60]
    return {
        'session': sid, 'agent': agent,
        'started': session.started.astimezone(datetime.timezone.utc).strftime('%Y-%m-%dT%H:%MZ'),
        'task': task or '-', 'model': session.model or '-', 'turns': session.turns,
        'agent_minutes': f'{session.busy.total_seconds() / 60:.1f}', 'tokens': session.tokens,
        'output_tokens': session.output, 'cost_usd': f'{session.cost:.2f}' if session.priced else '-',
        'reused': reused, 'new': new, 'tests': session.tests,
        **(session.split or dict.fromkeys(SPLIT, '-')),      # `-`: the log of this agent does not tell them apart
        'kit': kit_version(),
    }


def kit_version():
    """The version of the kit the project runs, from docs/kit.md, so that a session can be read against it."""
    try:
        m = re.search(r'^\| Kit version \| ([^|\s]+) \|', (ROOT / 'docs' / 'kit.md').read_text(encoding='utf-8'), re.M)
    except OSError:
        return '-'
    return m.group(1) if m else '-'


def record(stdin):
    try:
        hook = json.loads(stdin or '{}')
    except ValueError:
        return
    if not (ROOT / 'docs' / 'dashboard').is_dir():
        return
    row = row_for(hook)
    if row is None:
        return
    rows = [r for r in read_rows() if (r['session'], r['agent']) != (row['session'], row['agent'])]
    write_rows(sorted(rows + [row], key=lambda r: str(r.get('started'))))


def main(argv):
    if argv != ['record']:
        sys.exit(__doc__)
    try:
        record(sys.stdin.read())
    except Exception as error:     # a hook must never stop the agent
        print(f'sessions.py: not recorded ({type(error).__name__}: {error})', file=sys.stderr)


if __name__ == '__main__':
    main(sys.argv[1:])
