#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Checks that the prose of the project does not read as machine-written.

Usage:
  scripts/check-prose.py [--base REF]    the Markdown pages this change touches: the signs
                                         on the lines it touches, the measures on each page
  scripts/check-prose.py FILE ...        the Markdown or HTML files given
  scripts/check-prose.py --all           every Markdown page kept in git
  scripts/check-prose.py --stdin NAME    text read from standard input, such as a
                                         pull request or a commit message, named NAME
  --measures                             also print every measure, past its limits or not

Three kinds of check, each pointing to its section of docs/writing-style.md:

  signs of AI text   stock and sales words, the words the glossary forbids,
                     "a testament to", a participle hung on the end of a
                     sentence (", highlighting..."),
                     "not X but Y", a dash or an arrow used as a connector,
                     bold used as a label, chat leftovers. Each one fails;
                     bold inside sentences is measured like plain language.
  plain language     a word with a simpler one ("utilize": use), which warns;
                     the share of passive sentences, of -ly and -mente
                     adverbs, of -tion and -ção nouns, of sentences over 25
                     words; in numbered steps, of sentences over 20 words.
  rhythm             paragraphs whose sentences all have the same length,
                     and one sentence cut into a list of short items.

A measure past its first limit is a warning, past its second a failure;
measures need a text of at least 80 words and 6 sentences. English and Portuguese are
covered; in another language only the signs that hold in any language are
checked, and the output says so. A text too short to tell its language is
checked against the signs of both.

An exception is a line `<!-- prose: ok: REASON -->`: before a paragraph,
an item or a table it covers that block; on the first line of a file, the
whole file. In HTML, the comment covers the next block. Without a reason it fails. The count of exceptions is printed, and
the review of the pull request reads each one. Code blocks, inline code,
link targets and HTML comments are never read.
"""
import argparse
import html.parser
import pathlib
import re
import statistics
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
STYLE, GLOSSARY = 'docs/writing-style.md', 'docs/brain/glossary.md'
SKIP = re.compile(r'(^|/)(LICENSES|node_modules|vendor|graphify-out|_site|\.venv|venv)/|(^|/)LICENSE[^/]*$'
                  r'|^\.claude/skills/security-audit/'
                  r'|^\.claude/skills/(build-prototype/(LOGIC|UI)|diagnose-bug/DIAGNOSIS)\.md$')
MIN_WORDS, MIN_SENTENCES = 80, 6
# Each measure: (first limit, second limit). A share above the first warns, above the second fails.
LIMITS = {'passive': (0.25, 0.40), 'adverbs': (0.02, 0.04), 'nominal': (0.04, 0.07), 'long': (0.15, 0.30),
          'steps': (0.30, 0.60), 'flat': (0.30, 0.60), 'bold': (0.005, 0.01)}
LONG, STEP_LONG = 25, 20
ESCAPE = re.compile(r'^\s*<!--\s*prose:\s*ok\b:?\s*(.*?)\s*-->')

STOP = {'en': {'the', 'and', 'of', 'to', 'is', 'in', 'that', 'it', 'for', 'with', 'are', 'be', 'this', 'was', 'not'},
        'pt': {'de', 'que', 'o', 'do', 'da', 'em', 'um', 'uma', 'para', 'com', 'não', 'os', 'as', 'é', 'no', 'na',
               'dos', 'das', 'se', 'mais', 'pelo', 'pela'}}

# The signs of AI text, by language; '*' holds in any language.
SIGNS = {
    'en': [
        ('stock-word', r'\b(delv(e|es|ing)|tapestry|testament|pivotal|seamless(ly)?|leverag(e|es|ed|ing)|embark(s|ed)?'
                       r'|realm|vibrant|bustling|intricate|meticulous(ly)?|showcas(e|es|ed|ing)|underscor(e|es|ed|ing)'
                       r'|boasts|nestled|ever-evolving|in today\'s|navigat(e|ing) the complexit(y|ies))\b', 'words'),
        ('sales-word', r'\b(powerful|groundbreaking|cutting-edge|game[- ]changer|revolutioni[sz]e[sd]?|unleash(es|ed)?'
                       r'|unlock(s|ed)? the|supercharg(e|es|ed)|effortless(ly)?|blazing|world-class|best-in-class'
                       r'|state-of-the-art|elevate[sd]? your)\b', 'words'),
        ('inflated', r'\b(a testament to|stands as a|serves as a reminder|marks? an? (pivotal|significant|important)'
                     r' (moment|milestone|shift|step)|plays? an? (crucial|vital|pivotal|key) role|it is worth noting'
                     r'|it\'s worth noting|it is important to note|it\'s important to note)\b', 'words'),
        ('hung-participle', r',\s+(highlighting|underscoring|emphasi[sz]ing|showcasing|reflecting|ensuring|fostering'
                            r'|contributing to|demonstrating|illustrating|signal(l)?ing|cementing|solidifying)\b',
         'voice'),
        ('not-x-but-y', r'\bnot (just|only|merely|simply) [^.;:]{1,60}?\bbut\b|\b(it\'s|it is|this is|that\'s|this isn\'t'
                        r'|it isn\'t) not [^.;:]{1,50}?[,;]\s*(it\'s|it is|this is|that\'s)\b'
                        r'|\bisn\'t about [^.;:]{1,50}?[,;]\s*it\'s about\b', 'voice'),
        ('chat-residue', r'\b(i hope this helps|let me know if|great question|as an ai\b|as of my last|feel free to'
                         r'|happy to help|here\'s (a|the) (quick )?(breakdown|summary|rundown))', 'voice'),
    ],
    'pt': [
        ('stock-word', r'\b(tapeçaria|mergulh(e|ar|amos) (fundo|de cabeça)|no cenário atual|no mundo atual'
                       r'|vale (ressaltar|destacar|lembrar)|é importante (notar|destacar|ressaltar)|em suma)\b', 'words'),
        ('sales-word', r'\b(revolucionári[oa]s?|inovador(a|es|as)?|poderos[oa]s?|incríve(l|is)|sem esforço'
                       r'|potencializ(a|ar|e)|alavanc(a|ar|ando)|desbloque(ia|ar|ie)|de ponta(?! a ponta)|divisor de águas'
                       r'|de última geração)\b', 'words'),
        ('inflated', r'\b(um testemunho d[eoa]s?|marca um momento|marca um marco|desempenha um papel (crucial'
                     r'|fundamental|essencial|vital|central))\b', 'words'),
        ('hung-participle', r',\s+(destacando|ressaltando|evidenciando|refletindo|garantindo|reforçando|sublinhando'
                            r'|demonstrando|consolidando|consagrando|contribuindo para)\b', 'voice'),
        ('not-x-but-y', r'\bnão (é|são) (apenas|só|somente|sobre) [^.;:]{1,50}?[,;]\s*(é|são)\b'
                        r'|\bnão (apenas|só|somente) [^.;:]{1,60}?\bmas (também )?\b', 'voice'),
        ('chat-residue', r'\b(espero ter ajudado|fico à disposição|ótima pergunta|sinta-se à vontade|como uma ia\b'
                         r'|aqui está (um|o) resumo)', 'voice'),
    ],
    '*': [
        ('dash-connector', r'[^\W\d_]\s*—\s*[^\W\d_]|[^\W\d_]\s+[–-]\s+[^\W\d_]', 'form'),
        ('arrow-chain', r'→|⇒|(?<![-<])->(?!>)', 'form'),
    ],
}
SIGNS = {lang: [(name, re.compile(rx, re.I), section) for name, rx, section in rules] for lang, rules in SIGNS.items()}
# Words with a simpler one, by language: (pattern, the word to use). Each one warns.
SIMPLER = {
    'en': [(r'utili[sz](e|es|ed|ing|ation)', 'use'), (r'in order to', 'to'), (r'prior to', 'before'),
           (r'commenc(e|es|ed|ing)', 'start'), (r'facilitat(e|es|ed|ing)', 'help'), (r'approximately', 'about'),
           (r'numerous', 'many'), (r'subsequently', 'then, later'), (r'obtain(s|ed|ing)?', 'get'),
           (r'sufficient', 'enough'), (r'assist(s|ed|ing)?', 'help'), (r'in the event that', 'if'),
           (r'with regard to|in regard to', 'about'), (r'demonstrat(e|es|ed|ing)', 'show')],
    'pt': [(r'utiliz(a|am|ar|ando|ado|ada|ados|adas|e|em|ação)', 'usar'),
           (r'realiz(a|am|ar|ando|ado|ada|ados|adas|e|em)', 'fazer'), (r'efetu(a|am|ar|ando|ado|ada|e|em)', 'fazer'),
           (r'possu(i|em|ir|indo)', 'ter'), (r'a fim de', 'para'), (r'no sentido de', 'para'), (r'visando', 'para'),
           (r'disponibiliz(a|am|ar|ando|ado|ada|e|em)', 'oferecer, dar'), (r'finaliz(a|am|ar|ando|ado|ada|e|em)',
                                                                           'terminar'),
           (r'auxili(a|am|ar|ando)', 'ajudar'), (r'de forma (eficiente|eficaz|rápida|simples)', 'um verbo mais preciso')],
}
SIMPLER = {lang: [(re.compile(rf'\b({rx})\b', re.I), word) for rx, word in rules] for lang, rules in SIMPLER.items()}
BOLD = re.compile(r'\*\*[^*\n]+\*\*|__[^_\n]+__')
PASSIVE = {'en': re.compile(r'\b(is|are|was|were|be|been|being)\s+(\w+ly\s+)?\w+(ed|en)\b', re.I),
           'pt': re.compile(r'\b(é|são|foi|foram|ser|sido|era|eram|será|serão)\s+(\w+mente\s+)?\w+(ad|id)[oa]s?\b',
                            re.I)}
ADVERB = {'en': re.compile(r'^\w{3,}ly$', re.I), 'pt': re.compile(r'^\w{4,}mente$', re.I)}
NOT_ADVERB = {'only', 'early', 'family', 'apply', 'reply', 'supply', 'daily', 'rely', 'july', 'italy', 'assembly',
              'holy', 'ugly', 'likely', 'ally', 'weekly', 'monthly', 'yearly', 'hourly', 'nightly', 'friendly',
              'semente', 'clemente', 'demente'}
NOMINAL = {'en': re.compile(r'^\w{4,}tions?$', re.I), 'pt': re.compile(r'^\w{3,}ç(ão|ões)$', re.I)}
WORD = re.compile(r"[A-Za-zÀ-ÿ][A-Za-zÀ-ÿ'’-]*")
SENTENCE_END = re.compile(r'(?<=[.!?])\s+(?=[A-ZÀ-Ý0-9"“(\[])')


def plain(text):
    """The text of a line with its code, link targets, images and HTML taken out."""
    text = re.sub(r'`[^`]*`', ' ', text)
    text = re.sub(r'!\[[^\]]*\]\([^)]*\)', ' ', text)
    text = re.sub(r'\[([^\]]*)\]\([^)]*\)', r'\1', text)
    text = re.sub(r'\[([^\]]*)\]\[[^\]]*\]', r'\1', text)
    text = re.sub(r'<https?://[^>]+>|https?://\S+', ' ', text)
    return re.sub(r'<[^>]+>', ' ', text)


def blocks(text):
    """The blocks of a Markdown text: (kind, line, text, escape), kind being para, item, step, heading or cell.
    An escape is (reason, line) of a `prose: ok` line just before the block (a table: all its cells),
    the reason '' when it has none; or None."""
    out, current, fence, comment, escape, table = [], None, None, False, None, False
    lines = text.splitlines()
    if lines and lines[0].strip() == '---':     # front matter
        end = next((i for i, line in enumerate(lines[1:], 1) if line.strip() == '---'), 0)
        lines = [''] * (end + 1) + lines[end + 1:]

    def close():
        nonlocal current
        if current and current[2].strip():
            out.append(tuple(current))
        current = None

    for n, raw in enumerate(lines, 1):
        line = raw.rstrip()
        stripped = line.strip()
        if fence:
            if stripped.startswith(fence):
                fence = None
            continue
        if re.match(r'(`{3,}|~{3,})', stripped):
            close()
            fence = stripped[:3]
            continue
        found = ESCAPE.search(line)
        if found:
            close()
            escape = (found.group(1), n)
            continue
        if comment:
            comment = '-->' not in line
            continue
        if stripped.startswith('<!--'):
            comment = '-->' not in stripped
            continue
        if not stripped:
            close()
            if table:
                escape, table = None, False
            continue
        if stripped.startswith('#'):
            close()
            out.append(('heading', n, plain(stripped.lstrip('#').strip()), escape))
            escape = None
            continue
        if stripped.startswith('|'):
            close()
            if not re.match(r'^\|[\s:|-]+\|?$', stripped):
                for cell in stripped.strip('|').split('|'):
                    out.append(('cell', n, plain(cell.strip()), escape))
            table = True
            continue
        item = re.match(r'^(\s*)([-*+]|\d+[.)])\s+(.*)$', line)
        if item:
            close()
            kind = 'step' if item.group(2)[0].isdigit() else 'item'
            current = [kind, n, plain(item.group(3)), escape]
            escape = None
            continue
        if current and (line.startswith(' ') or current[0] == 'para'):
            current[2] += ' ' + plain(stripped.lstrip('> ') if current[0] == 'para' else stripped)
            continue
        if line.startswith('    ') and not (out and out[-1][0] in ('item', 'step')):
            continue        # an indented code block
        close()
        current = ['para', n, plain(stripped.lstrip('> ')), escape]
        escape = None
    close()
    return out


class _Html(html.parser.HTMLParser):
    """The text blocks of an HTML page, in the shape of blocks(): paragraphs, list items, headings, cells."""
    KINDS = {'p': 'para', 'li': 'item', 'td': 'cell', 'th': 'cell', 'figcaption': 'para', 'blockquote': 'para',
             **{f'h{n}': 'heading' for n in range(1, 7)}}

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.out, self.stack, self.skip, self.escape = [], [], 0, None

    def handle_comment(self, data):
        found = ESCAPE.search(f'<!--{data}-->')
        if found:
            self.escape = (found.group(1), self.getpos()[0])

    def handle_starttag(self, tag, attrs):
        if tag in ('script', 'style', 'code', 'pre', 'svg'):
            self.skip += 1
        elif tag in self.KINDS:
            self.stack.append([self.KINDS[tag], self.getpos()[0], '', self.escape])
            self.escape = None
        elif tag in ('b', 'strong') and self.stack and not self.skip:
            self.stack[-1][2] += '**'

    def handle_endtag(self, tag):
        if tag in ('script', 'style', 'code', 'pre', 'svg'):
            self.skip = max(self.skip - 1, 0)
        elif tag in self.KINDS and self.stack:
            kind, line, body, escape = self.stack.pop()
            if body.strip():
                self.out.append((kind, line, ' '.join(body.split()), escape))
        elif tag in ('b', 'strong') and self.stack and not self.skip:
            self.stack[-1][2] += '**'

    def handle_data(self, data):
        if self.stack and not self.skip:
            self.stack[-1][2] += data


def html_blocks(text):
    parser = _Html()
    parser.feed(text)
    return sorted(parser.out, key=lambda b: b[1])


def language(words):
    """en, pt or None, by the share of common words."""
    lower = [w.lower() for w in words]
    hits = {lang: sum(w in stop for w in lower) for lang, stop in STOP.items()}
    best = max(hits, key=hits.get)
    return best if len(lower) >= 20 and hits[best] >= 0.08 * len(lower) else None


def sentences(text):
    return [s for s in SENTENCE_END.split(text.strip()) if WORD.search(s)]


def forbidden():
    """The words the glossary forbids, from the last column of its table when that column is "Never write"
    (or "Nunca escrever"): {word: (the term to write instead, level)}. A word with a note in brackets,
    `owner (as the role)`, has other meanings the check cannot tell apart: it warns instead of failing."""
    try:
        lines = (ROOT / GLOSSARY).read_text(encoding='utf-8').splitlines()
    except OSError:
        return {}
    out, column = {}, None
    for line in lines:
        cells = [c.strip() for c in line.strip().strip('|').split('|')] if line.lstrip().startswith('|') else None
        if cells is None:
            column = None
        elif column is None:
            column = next((i for i, c in enumerate(cells) if re.fullmatch(r'(?i)never write|nunca escrever', c)), None)
        elif column < len(cells) and not re.fullmatch(r'[\s:-]*', cells[column]):
            for word in cells[column].split(','):
                word, note = re.match(r'([^(]*)(\(.*)?', word.strip()).groups()
                word = word.strip(' `"*').lower()
                if word and word != '-':
                    out[word] = (cells[0].strip('`*'), 'warn' if note else 'FAIL')
    return out


def check_text(name, text, problems, notes, words_out=None, measured=None):
    """Adds to `problems` the (line, level, rule, excerpt, section) of one text; returns its exception count."""
    found = html_blocks(text) if name.endswith('.html') else blocks(text)
    first = not name.endswith('.html') and ESCAPE.search(text.split('\n', 1)[0])
    if first:       # on the first line, the exception covers the whole file
        if not first.group(1):
            problems.append((1, 'FAIL', 'exception-without-reason', 'prose: ok', 'form'))
        return 1
    words = [w for kind, _, body, esc in found if esc is None for w in WORD.findall(body)]
    lang = language(words)
    if lang is None and len(words) >= 20:
        notes.append(f'{name}: language not covered, only the signs that hold in any language were checked')
    escapes = set()
    para_sentences, step_sentences, flat, eligible, short_items, bold = [], [], 0, 0, [], 0
    for kind, line, body, esc in found:
        if esc is not None:
            if not esc[0] and esc[1] not in escapes:
                problems.append((esc[1], 'FAIL', 'exception-without-reason', 'prose: ok', 'form'))
            escapes.add(esc[1])
            continue
        for word, (instead, level) in (words_out or {}).items():
            for m in re.finditer(rf'(?i)\b{re.escape(word)}s?\b', body):
                problems.append((line, level, 'forbidden-word', f'{m.group(0)} (the glossary says {instead})', 'words'))
        langs = [lang] if lang or len(words) >= 20 else ['en', 'pt']
        for rx, word in (r for key in langs for r in SIMPLER.get(key, [])):
            for m in rx.finditer(body):
                problems.append((line, 'warn', 'simpler-word', f'{m.group(0)}: {word}', 'words'))
        for lang_key in ('*', *langs):
            for rule, rx, section in SIGNS.get(lang_key, []):
                for m in rx.finditer(body):
                    excerpt = m.group(0) if lang_key != '*' else body[max(m.start() - 20, 0):m.end() + 20]
                    problems.append((line, 'FAIL', rule, excerpt.strip(), section))
        if kind in ('para', 'item', 'step'):
            for m in BOLD.finditer(body):
                if m.start() == 0 and re.match(r'\s*[:.—–-]|$', body[m.end():]) or m.group(0)[-3:-2] in ':.':
                    problems.append((line, 'FAIL', 'bold-label', m.group(0), 'form'))
                else:
                    bold += 1
        if kind in ('para', 'item'):
            ss = sentences(body)
            para_sentences += [(line, x) for x in ss]
            if kind == 'para' and len(ss) >= 4:
                eligible += 1
                sizes = [len(WORD.findall(x)) for x in ss]
                if statistics.pstdev(sizes) / statistics.mean(sizes) < 0.2:
                    flat += 1
        if kind == 'step':
            step_sentences += [(line, x) for x in sentences(body)]
        if kind == 'item':
            short_items.append((line, body))
        else:
            short_list(short_items, problems)
            short_items = []
    short_list(short_items, problems)
    every = para_sentences + step_sentences
    if lang and len(words) >= MIN_WORDS and len(every) >= MIN_SENTENCES:
        body_words = [w for _, x in every for w in WORD.findall(x)]
        # Each measure: its share, and the sentences that count against it (shown when it is past a limit).
        hits = {
            'passive': [(n, x) for n, x in every if PASSIVE[lang].search(x)],
            'long': [(n, x) for n, x in para_sentences if len(WORD.findall(x)) > LONG],
            'steps': [(n, x) for n, x in step_sentences if len(WORD.findall(x)) > STEP_LONG],
        }
        shares = {
            'passive': len(hits['passive']) / len(every),
            'adverbs': sum(bool(ADVERB[lang].match(w)) and w.lower() not in NOT_ADVERB for w in body_words)
            / max(len(body_words), 1),
            'nominal': sum(bool(NOMINAL[lang].match(w)) for w in body_words) / max(len(body_words), 1),
            'long': len(hits['long']) / max(len(para_sentences), 1),
            'bold': bold / len(words),
        }
        if step_sentences:
            shares['steps'] = len(hits['steps']) / len(step_sentences)
        if eligible >= 2:
            shares['flat'] = flat / eligible
        if measured is not None:
            measured.update(shares)
        for measure, share in shares.items():
            warn, fail = LIMITS[measure]
            d = 1 if fail < 0.1 else 0
            if share > warn:
                problems.append((0, 'FAIL' if share > fail else 'warn', measure,
                                 f'{share:.{d}%} (limits {warn:.{d}%} and {fail:.{d}%})'
                                 + ''.join(f'\n    line {n}: {x[:90]}' for n, x in hits.get(measure, [])[:3]),
                                 {'flat': 'rhythm', 'bold': 'form'}.get(measure, 'plain-language')))
    return len(escapes)


def short_list(items, problems):
    """One sentence cut into a list: four or more short items, in lower case, the last ending the sentence."""
    if len(items) >= 4 and all(len(WORD.findall(b)) <= 6 and b[:1].islower() for _, b in items) \
            and items[-1][1].rstrip().endswith('.'):
        problems.append((items[0][0], 'warn', 'sentence-as-list', items[0][1][:40], 'rhythm'))


def git(*args):
    try:
        return subprocess.run(['git', *args], cwd=ROOT, capture_output=True, text=True, check=True).stdout
    except (OSError, subprocess.CalledProcessError):
        return ''


def merge_base(target=None):
    """The commit this change started from: the merge base with the branch it will merge into."""
    base = git('merge-base', 'HEAD', target).strip() if target else ''
    for ref in () if target else ('origin/main', 'main', 'origin/master', 'master'):
        base = git('merge-base', 'HEAD', ref).strip()
        if base:
            break
    return base


def touched_lines(name, base):
    """The lines of a file that this change adds or edits, working tree included; None for all of it
    (a new file, or no base to compare with)."""
    if not base or subprocess.run(['git', 'cat-file', '-e', f'{base}:{name}'], cwd=ROOT,
                                  capture_output=True).returncode:
        return None
    lines = set()
    for start, count in re.findall(r'^@@ -\S+ \+(\d+)(?:,(\d+))? @@', git('diff', '-U0', '--no-color', '--no-ext-diff',
                                                                          base, '--', name), re.M):
        lines.update(range(int(start), int(start) + int(count or 1)))
    return lines


def on_touched(line, starts, touched):
    """Whether the block that starts at line holds a line the change touched: a sign found on a line
    the change did not touch is the page's history, not this change's."""
    if not line or touched is None:
        return True
    end = next((s for s in starts if s > line), float('inf'))
    return any(line <= n < end for n in touched)


def changed(target=None):
    """The Markdown files this change adds or edits, against the branch it will merge into."""
    base = merge_base(target)
    names = set(git('diff', '--name-only', '--diff-filter=AMR', base).split()) if base else set()
    names |= set(git('diff', '--name-only', '--diff-filter=AMR', 'HEAD').split())
    names |= set(git('ls-files', '--others', '--exclude-standard').split())
    return sorted(n for n in names if n.endswith('.md'))


def main(argv):
    ap = argparse.ArgumentParser(description='The prose of the project, against docs/writing-style.md.')
    ap.add_argument('files', nargs='*')
    ap.add_argument('--all', action='store_true')
    ap.add_argument('--stdin', metavar='NAME')
    ap.add_argument('--base', metavar='REF', help='the branch the change merges into (default: main)')
    ap.add_argument('--measures', action='store_true', help='also print every measure of each text')
    args = ap.parse_args(argv)
    if args.stdin:
        texts = [(args.stdin, sys.stdin.read())]
    else:
        names = args.files or (git('ls-files', '*.md').split() if args.all else changed(args.base))
        texts = []
        for name in names:
            path = pathlib.Path(name) if args.files else ROOT / name     # given: from here; from git: from the root
            rel = path.resolve().relative_to(ROOT).as_posix() if path.resolve().is_relative_to(ROOT) else name
            if SKIP.search(rel):
                continue
            try:
                texts.append((rel, path.read_text(encoding='utf-8')))
            except (OSError, UnicodeDecodeError):
                continue
    failures = warnings = escapes = untouched = 0
    banned = forbidden()
    notes = []
    base = merge_base(args.base) if not (args.files or args.all or args.stdin) else ''
    for name, text in texts:
        problems = []
        measured = {}
        escapes += check_text(name, text, problems, notes, {} if name == GLOSSARY else banned, measured)
        if base:        # a change: the signs of each line only where it changed the page; the measures on all of it
            touched = touched_lines(name, base)
            lines = text.splitlines()
            if touched is not None:     # a blank line added between blocks touches none of them
                touched = {n for n in touched if n <= len(lines) and lines[n - 1].strip()}
            starts = sorted({b[1] for b in (html_blocks(text) if name.endswith('.html') else blocks(text))})
            kept = [p for p in problems if on_touched(p[0], starts, touched)]
            untouched += len(problems) - len(kept)
            problems = kept
        if args.measures:
            print(f'{name}: measures: ' + (', '.join(f'{k} {v:.1%}' for k, v in measured.items())
                                           or f'none (fewer than {MIN_WORDS} words or {MIN_SENTENCES} sentences)'))
        for line, level, rule, excerpt, section in problems:
            head, _, rest = excerpt.partition('\n')
            print(f'{name}:{line}: {level} {rule}: {head[:70]} ({STYLE}#{section})' + (f'\n{rest}' if rest else ''))
            failures += level == 'FAIL'
            warnings += level == 'warn'
    for note in notes:
        print(note)
    if untouched:
        print(f'{untouched} signs on lines this change does not touch were left out (--all reads them).')
    print(f'Prose: {len(texts)} texts, {failures} failures, {warnings} warnings, {escapes} exceptions.')
    return 1 if failures else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
