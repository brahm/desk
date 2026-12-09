#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Turns the result of the automatic review of a pull request into its comment.

Usage: scripts/review-report.py RESULT.json --out COMMENT.md
           [--repo owner/name] [--commit SHA] [--secret-env NAME ...]

Run it from the root of the repository. The workflow runs the copy of
this script on the base branch, not the one in the pull request, so that
a pull request cannot change how it is judged.

.github/workflows/review.yml has a model review the change by the
open-code-review skill and return what it found as JSON, in the shape of
that skill (docs/review.md): a summary; the coverage (the files reviewed,
and the files skipped with a reason); the findings, each with a severity
(`critical`, `high`, `medium`, `low`), a category (`bug`, `security`,
`performance`, `maintainability`, `test`, `style`, `documentation`,
`other`), the path and lines, the content and the suggestion; and the
behaviour changes. This script checks that JSON, writes the comment the
workflow posts on the pull request, with the counts for the dashboard in
a `review-data` line (scripts/review.py record --ci), and says by its exit
status whether the change may be merged:

    0  nothing blocks the merge (there may be findings to read)
    1  at least one finding is critical or high: the check fails
    2  the result is not usable, or holds a secret: the check fails, and
       the comment says so without the result

The JSON comes from a model that read text anyone can put in a pull
request, so it is treated as untrusted input (docs/engineering.md): its
shape is checked; HTML, mentions, links, images and code fences are
neutralised, so that nothing in the comment fetches an outside address;
a file path is linked only when it is a plain relative path; and the
result is refused when it holds the value of a secret named with
--secret-env, so that a key the model was led to read is never posted.

The words of the comment are in the language of docs/dashboard/config.toml;
the model writes the summary and the findings in the owner's language.
"""
import argparse
import json
import os
import pathlib
import re
import sys
import tomllib

MARKER = '<!-- automatic-review -->'    # how the workflow finds its comment to update it
SEVERITIES = ['critical', 'high', 'medium', 'low']
BLOCKING = ('critical', 'high')
CATEGORIES = ['bug', 'security', 'performance', 'maintainability', 'test', 'style', 'documentation', 'other']
OUTCOMES = ['fixed', 'deferred', 'dismissed', 'open']   # set by the agent in a local review, after its fixes
SAFE_PATH = re.compile(r'[A-Za-z0-9_.][A-Za-z0-9_./-]*')
LIMIT = 4000                             # characters kept of one text, so a runaway answer stays readable

LABELS = {
    'en': {
        'title': 'Automatic review',
        'pass': 'passed: nothing to fix',
        'notes': 'passed, with points to read',
        'blocked': 'blocked: fix before merging',
        'unusable': 'failed: the review returned no usable result',
        'secret': 'failed: the result was withheld because it held a secret',
        'critical': 'Critical: fix before merging', 'high': 'High: fix before merging',
        'medium': 'Medium', 'low': 'Low',
        'bug': 'Bug', 'security': 'Security', 'performance': 'Performance', 'maintainability': 'Maintainability',
        'test': 'Test', 'style': 'Style', 'documentation': 'Documentation', 'other': 'Other',
        'fix': 'Suggestion',
        'coverage': 'Coverage: {reviewed} of {total} files reviewed.',
        'skipped': 'Skipped',
        'behavior': 'Behaviour changes',
        'before': 'before', 'after': 'now',
        'footer': 'Commit {commit}. The review runs again on every push; a finding you judge wrong is '
                  'answered in the pull request with the reason.',
        'unusable-body': 'The check failed so that the change is not merged unreviewed. Run the workflow '
                         'again; if it fails again, read its log.',
    },
    'pt-BR': {
        'title': 'Revisão automática',
        'pass': 'aprovada: nada a corrigir',
        'notes': 'aprovada, com pontos para ler',
        'blocked': 'bloqueada: corrija antes do merge',
        'unusable': 'falhou: a revisão não devolveu um resultado utilizável',
        'secret': 'falhou: o resultado foi retido porque continha um segredo',
        'critical': 'Crítico: corrija antes do merge', 'high': 'Alto: corrija antes do merge',
        'medium': 'Médio', 'low': 'Baixo',
        'bug': 'Bug', 'security': 'Segurança', 'performance': 'Desempenho', 'maintainability': 'Manutenção',
        'test': 'Teste', 'style': 'Estilo', 'documentation': 'Documentação', 'other': 'Outro',
        'fix': 'Sugestão',
        'coverage': 'Cobertura: {reviewed} de {total} arquivos revisados.',
        'skipped': 'Pulados',
        'behavior': 'Mudanças de comportamento',
        'before': 'antes', 'after': 'agora',
        'footer': 'Commit {commit}. A revisão roda de novo a cada push; um apontamento que você julgar '
                  'errado é respondido no pull request, com o motivo.',
        'unusable-body': 'A verificação falhou para que a mudança não entre sem revisão. Rode o workflow '
                         'de novo; se falhar outra vez, leia o log.',
    },
}


def language():
    """The language of the comment: the dashboard's, or English when it has none we know."""
    try:
        config = tomllib.loads(pathlib.Path('docs/dashboard/config.toml').read_text(encoding='utf-8'))
    except (OSError, tomllib.TOMLDecodeError):
        return 'en'
    lang = config.get('language', 'en')
    return lang if lang in LABELS else 'en'


def clean(text):
    """Untrusted prose made safe for a GitHub comment.

    HTML is escaped; the characters that open a link, an image, a code span,
    a code fence or emphasis are escaped with a backslash, so that a URL in
    the text stays text and nothing is fetched when the comment is shown;
    mentions and bare addresses get a zero-width space, so that they
    notify nobody and are not turned into links; and the
    length is capped.
    """
    text = re.sub(r'[\x00-\x08\x0b-\x1f\x7f]', '', str(text)).strip()
    if len(text) > LIMIT:
        text = text[:LIMIT] + ' […]'
    text = re.sub(r'([\\`\[\]()!*_~|#])', r'\\\1', text)
    text = re.sub(r'(?i)(://|\bwww\.)', lambda m: m[1][0] + '\u200b' + m[1][1:], text)   # no autolink
    return text.replace('&', '&amp;').replace('<', '&lt;').replace('>', '&gt;').replace('@', '@​')


def secrets(names):
    """The values of the environment variables named, long enough to be a real secret."""
    return [v for v in (os.environ.get(n, '') for n in names) if len(v) >= 8]


def text(value, what):
    if not isinstance(value, str) or not value.strip():
        raise ValueError(f'{what} has no text')
    return value


def line(value, what):
    if value is not None and (isinstance(value, bool) or not isinstance(value, int) or value < 0):
        raise ValueError(f'{what} is {value!r}, not a line number')
    return value


def parse(raw, outcomes=False):
    """The review as a checked dict, or a ValueError that says what is wrong with it.

    outcomes: whether a finding may say what became of it (a local review,
    recorded after its fixes); the automatic review never does.
    """
    data = json.loads(raw)
    if not isinstance(data, dict):
        raise ValueError('expected an object')
    text(data.get('summary'), '"summary"')
    cov = data.get('coverage')
    if not isinstance(cov, dict) or not isinstance(cov.get('reviewed'), list) \
            or not isinstance(cov.get('skipped', []), list):
        raise ValueError('expected "coverage" with "reviewed" (paths) and "skipped" (path and reason)')
    cov.setdefault('skipped', [])
    for n, path in enumerate(cov['reviewed'], 1):
        text(path, f'reviewed file {n}')
    for n, skip in enumerate(cov['skipped'], 1):
        if not isinstance(skip, dict):
            raise ValueError(f'skipped file {n} is not an object')
        text(skip.get('path'), f'skipped file {n}')
        text(skip.get('reason'), f'the reason of skipped file {n}')
    if not isinstance(data.get('findings'), list):
        raise ValueError('expected "findings" (a list)')
    for n, f in enumerate(data['findings'], 1):
        if not isinstance(f, dict):
            raise ValueError(f'finding {n} is not an object')
        if f.get('severity') not in SEVERITIES:
            raise ValueError(f'finding {n} has the severity {f.get("severity")!r}, not one of {SEVERITIES}')
        if f.get('category') not in CATEGORIES:
            raise ValueError(f'finding {n} has the category {f.get("category")!r}, not one of {CATEGORIES}')
        text(f.get('path'), f'the path of finding {n}')
        text(f.get('content'), f'the content of finding {n}')
        if f.get('suggestion') is not None:
            text(f['suggestion'], f'the suggestion of finding {n}')
        line(f.get('start_line'), f'the start line of finding {n}')
        line(f.get('end_line'), f'the end line of finding {n}')
        if 'outcome' in f and (not outcomes or f['outcome'] not in OUTCOMES):
            raise ValueError(f'finding {n} has the outcome {f["outcome"]!r}'
                             + (f', not one of {OUTCOMES}' if outcomes else ', which only a local review sets'))
    changes = data.setdefault('behavior_changes', [])
    if not isinstance(changes, list):
        raise ValueError('"behavior_changes" is not a list')
    for n, c in enumerate(changes, 1):
        if not isinstance(c, dict):
            raise ValueError(f'behaviour change {n} is not an object')
        for key in ('workflow', 'before', 'after'):
            text(c.get(key), f'"{key}" of behaviour change {n}')
    return data


def where(f, repo, commit):
    """The path and lines of a finding, linked to the reviewed commit when the path is safe to link."""
    path = f['path'].strip()
    start, end = f.get('start_line') or 0, f.get('end_line') or 0
    if not SAFE_PATH.fullmatch(path) or '..' in path.split('/'):
        return f'`{clean(path).replace("`", "")}`' if path else ''
    lines = f'{start}-{end}' if start and end and end != start else str(start) if start else ''
    label = f'{path}:{lines}' if lines else path
    anchor = (f'#L{start}' + (f'-L{end}' if end and end != start else '')) if start else ''
    if repo and commit:
        return f'[`{label}`](https://github.com/{repo}/blob/{commit}/{path}{anchor})'
    return f'`{label}`'


def counts(data, commit, engine):
    """The numbers of the review that the dashboard records (scripts/review.py record --ci)."""
    cov, findings = data['coverage'], data['findings']
    cats = {}
    for f in findings:
        cats[f['category']] = cats.get(f['category'], 0) + 1
    return {'head': (commit or '')[:12], 'engine': engine,
            'files': len(cov['reviewed']) + len(cov['skipped']), 'reviewed': len(cov['reviewed']),
            'skipped': len(cov['skipped']), **{s: sum(f['severity'] == s for f in findings) for s in SEVERITIES},
            'open': len(findings), 'behavior_changes': len(data['behavior_changes']),
            'categories': ','.join(f'{k}:{v}' for k, v in sorted(cats.items()))}


def render(data, t, repo, commit, engine='ocr'):
    """The markdown of the comment, and whether a finding blocks the merge."""
    findings = data['findings']
    blocked = any(f['severity'] in BLOCKING for f in findings)
    state = 'blocked' if blocked else 'notes' if findings or data['behavior_changes'] else 'pass'
    icon = {'blocked': '❌', 'notes': '⚠️', 'pass': '✅'}[state]
    cov = data['coverage']
    total = len(cov['reviewed']) + len(cov['skipped'])
    out = [MARKER, f'## {icon} {t["title"]}: {t[state]}', '', clean(data['summary']), '',
           t['coverage'].format(reviewed=len(cov['reviewed']), total=total)]
    if cov['skipped']:
        out.append(f'{t["skipped"]}: ' + '; '.join(f'`{clean(s["path"]).replace("`", "")}` ({clean(s["reason"])})'
                                                     for s in cov['skipped']))
    for severity in SEVERITIES:
        group = [f for f in findings if f['severity'] == severity]
        if not group:
            continue
        out += ['', f'### {t[severity]} ({len(group)})', '']
        for n, f in enumerate(group, 1):
            place = where(f, repo, commit)
            out.append(f'{n}. **{t[f["category"]]}**{" " + place if place else ""}: {clean(f["content"])}')
            if f.get('suggestion'):
                out.append(f'   {t["fix"]}: {clean(f["suggestion"])}')
    if data['behavior_changes']:
        out += ['', f'### {t["behavior"]} ({len(data["behavior_changes"])})', '']
        for n, c in enumerate(data['behavior_changes'], 1):
            place = where({'path': c['path']}, repo, commit) if isinstance(c.get('path'), str) and c['path'] else ''
            out.append(f'{n}. **{clean(c["workflow"])}**{" " + place if place else ""}: '
                       f'{t["before"]}, {clean(c["before"])}; {t["after"]}, {clean(c["after"])}')
    data_line = json.dumps(counts(data, commit, engine), ensure_ascii=True)
    out += ['', f'<sub>{t["footer"].format(commit=(commit or "?")[:12])}</sub>', '',
            f'<!-- review-data {data_line} -->', '']
    return '\n'.join(out), blocked


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('result', type=pathlib.Path)
    parser.add_argument('--out', type=pathlib.Path, required=True)
    parser.add_argument('--repo', default='')
    parser.add_argument('--commit', default='')
    parser.add_argument('--engine', default='ocr', choices=['ocr', 'git'],
                        help='how the files and rules were chosen (scripts/review.py prepare)')
    parser.add_argument('--secret-env', action='append', default=[], metavar='NAME',
                        help='an environment variable whose value must never appear in the comment')
    args = parser.parse_args()
    t = LABELS[language()]

    def refuse(state, why):
        """Writes the comment of a review that cannot be posted, and fails the check."""
        args.out.write_text(f'{MARKER}\n## ❌ {t["title"]}: {t[state]}\n\n{t["unusable-body"]}\n',
                            encoding='utf-8')
        print(f'review-report: {why}', file=sys.stderr)
        return 2

    hidden = secrets(args.secret_env)
    try:
        raw = args.result.read_text(encoding='utf-8')
    except OSError as e:
        return refuse('unusable', f'the review result cannot be read: {e}')
    if any(s in raw for s in hidden):
        return refuse('secret', 'the review result holds the value of a secret; nothing of it is posted')
    try:
        data = parse(raw)
    except ValueError as e:                   # json.JSONDecodeError is a ValueError
        return refuse('unusable', f'the review result is not usable: {e}')
    findings = data['findings']
    body, blocked = render(data, t, args.repo, args.commit, args.engine)
    if any(s in body for s in hidden):
        return refuse('secret', 'the comment would hold the value of a secret; nothing of it is posted')
    args.out.write_text(body, encoding='utf-8')
    summary = ', '.join(f'{sum(f["severity"] == s for f in findings)} {s}' for s in SEVERITIES)
    print(f'review-report: {summary}; {"the merge is blocked" if blocked else "nothing blocks the merge"}')
    return 1 if blocked else 0


if __name__ == '__main__':
    sys.exit(main())
