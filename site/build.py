#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Writes the pages of the website into a directory.

Usage: site/build.py OUT

The words come from site/text/<language>.toml, one file per language with
the same keys. The figures (features done, stages, forecast, days left)
come from the inventory, the roadmap and docs/dashboard/phases.tsv,
through the functions of scripts/dashboard.py, so that the pages say what
main says on the day they are built. The screenshots the pages show are
copied from where they are made: the approved mockups from docs/mockups
and the stills of the running app from the clips of the manual in
docs/wiki. ci/build-site.sh runs it and copies the rest of the pictures.

Each language gets the same pages: the suite, one page per app, the
roadmap and the decisions. English is at the root and every other
language in a directory named by its code, as GNOME names translations.
"""

import datetime
import html
import importlib.util
import pathlib
import re
import shutil
import sys
import tomllib

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent
LANGS = ['en', 'pt-BR']                 # the first is the default, at the root
APPS = ['writer', 'tables', 'slides']
SITE = 'https://brahm.github.io/desk/'
REPO = 'https://github.com/brahm/desk'
# The parts of the suite page, in the order of docs/shared-components.md,
# each with the symbolic icon drawn for it below.
PARTS = ['window', 'documents', 'commands', 'canvas', 'text', 'table', 'chart', 'files']
SHARED = ['C1', 'C2', 'C3', 'C4', 'C5', 'C6']      # the phases of the shared parts (docs/roadmap.md)


def load_dashboard():
    """scripts/dashboard.py as a module: the site reads the records the same way the dashboard does."""
    spec = importlib.util.spec_from_file_location('dashboard', ROOT / 'scripts' / 'dashboard.py')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def facts(today):
    """The figures every language shows, read once."""
    d = load_dashboard()
    items = d.load_items(APPS)
    phases = d.load_phases(items, quiet=True)
    scope = [i for i in items if i['state'] in d.STATES]
    per_app = {a: ([i for i in scope if i['track'] == a]) for a in APPS}
    return {
        'done': sum(i['state'] == 'done' for i in scope), 'total': len(scope),
        'app': {a: (sum(i['state'] == 'done' for i in rows), len(rows)) for a, rows in per_app.items()},
        'phases': {p['id']: p for p in phases},
        'order': [p['id'] for p in phases],
        'forecast': d.forecast(phases, today)['now'],
        'decisions': len(d.load_decisions()),
        # English and the languages of po/LINGUAS, one code per line.
        'languages': 1 + sum(1 for line in (ROOT / 'po' / 'LINGUAS').read_text(encoding='utf-8').splitlines()
                             if line.strip() and not line.startswith('#')),
    }


# ------------------------------------------------------------------ helpers

LINK = re.compile(r'\[([^\]]+)\]\(([^)\s]+)\)')


def say(text, base=''):
    """Escapes a text of the TOML files and turns its [words](address) into links and its `words` into code.

    An address that is not absolute and does not start with a dot is
    relative to the root of the language, so the same text works on any
    page of it; one that starts with a dot was made for the page.
    """
    def link(m):
        href = m.group(2)
        if not re.match(r'https?://|#|\.', href):
            href = base + href
        return f'<a href="{href}">{m.group(1)}</a>'
    return re.sub(r'`([^`]+)`', r'<code>\1</code>', LINK.sub(link, html.escape(text, quote=False)))


def esc(text):
    return html.escape(str(text))


def day(t, date):
    return t['date'].format(day=date.day, month=t['months'][date.month - 1], year=date.year)


def icon(path):
    return (f'<svg width="22" height="22" viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" '
            f'stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{path}</svg>')


ICONS = {
    'window': '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M3 9h18"/>',
    'documents': '<path d="M7 3h7l5 5v13H7z M14 3v5h5"/>',
    'commands': '<path d="M5 8l4 4-4 4M11 16h8"/>',
    'canvas': '<circle cx="8" cy="8" r="4"/><rect x="12" y="12" width="8" height="8" rx="1"/>',
    'text': '<path d="M5 6h14M12 6v13M9 19h6"/>',
    'table': '<rect x="4" y="4" width="16" height="16" rx="1"/><path d="M4 10h16M4 15h16M10 4v16"/>',
    'chart': '<path d="M6 19V11M12 19V5M18 19v-6M4 19h16"/>',
    'files': '<path d="M4 7h6l2 2h8v10H4z"/>',
    'install': '<path d="M12 4v11M7 10l5 5 5-5M5 20h14"/>',
    'follow': '<path d="M4 19h16M7 16V10M12 16V6M17 16v-4"/>',
    'code': '<path d="M9 7l-5 5 5 5M15 7l5 5-5 5"/>',
    'issue': '<path d="M8 4h8v3H8z M6 6H5v14h14V6h-1 M9 12h6 M9 16h4"/>',
    'translate': '<circle cx="12" cy="12" r="8"/><path d="M4 12h16M12 4c3 3 3 13 0 16M12 4c-3 3-3 13 0 16"/>',
    'manual': '<path d="M4 5h6a2 2 0 0 1 2 2v13a2 2 0 0 0-2-2H4z M20 5h-6a2 2 0 0 0-2 2v13a2 2 0 0 1 2-2h6z"/>',
    'version': '<rect x="4" y="5" width="16" height="15" rx="2"/><path d="M4 10h16M9 3v4M15 3v4"/>',
    'licence': '<path d="M12 4v16M6 20h12M5 8h14M5 8l-2 6h4zM19 8l-2 6h4z"/>',
    'screen': '<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>',
    'now': '<circle cx="12" cy="12" r="8"/><path d="M12 8v4l3 2"/>',
    'next': '<path d="M5 12h12M13 7l5 5-5 5"/>',
    'date': '<rect x="4" y="5" width="16" height="15" rx="2"/><path d="M4 10h16M9 3v4M15 3v4M9 15h2"/>',
    'left': '<path d="M15 5l-7 7 7 7"/>',
    'right': '<path d="M9 5l7 7-7 7"/>',
    'globe': '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3.5 3.5 3.5 14.5 0 18M12 3c-3.5 3.5-3.5 14.5 0 18"/>',
    'out': '<path d="M14 4h6v6M20 4l-9 9M18 14v6H4V6h6"/>',
}


def chip(kind, text):
    return f'<span class="chip {kind}">{esc(text)}</span>'


def rows(t, base, keys):
    """A list of rows with an icon in a coloured circle, two columns wide."""
    out = []
    for key, href, words in keys:
        title, *rest = words
        body = f'<span class="t">{esc(title)}</span>' + (f'<span>{say(rest[0], base)}</span>' if rest else '')
        inner = f'<span class="ic">{icon(ICONS[key])}</span><div>{body}</div>'
        out.append(f'<li><a href="{href}">{inner}</a></li>' if href else f'<li>{inner}</li>')
    return '<ul class="irows">' + ''.join(out) + '</ul>'


# ------------------------------------------------------------------ the frame

def header(t, base, here, other_href, tag):
    """The top bar; tag is div when the page's own header holds it, beside the title."""
    links = [(f'{base}{a}/', t[a]['name'].split()[-1], a) for a in APPS]
    links += [(f'{base}roadmap/', t['nav']['roadmap'], 'roadmap'), (f'{base}decisions/', t['nav']['decisions'], 'decisions'),
              (t['manual'], t['nav']['manual'], 'manual'), (painel(t, base), t['nav']['progress'], 'progress')]
    nav = ''.join(f'<a href="{href}"{" aria-current=\"page\"" if key == here else ""}>{esc(name)}</a>'
                  for href, name, key in links)
    return (f'<{tag} class="top"><a class="brand" href="{base or "./"}"><img src="{asset(t, base)}img/desk.svg" alt="" width="36" height="36">'
            f'<span>Desk</span></a><nav aria-label="{esc(t["nav"]["pages"])}">{nav}'
            f'<a class="lang" href="{other_href}" hreflang="{other_lang(t)}" lang="{other_lang(t)}" title="{esc(t["nav"]["language"])}">'
            f'{icon(ICONS["globe"])}<span>{esc(t["nav"]["other"])}</span></a></nav>'
            f'<details class="menu"><summary aria-label="{esc(t["nav"]["menu"])}"><svg width="20" height="20" viewBox="0 0 20 20" aria-hidden="true">'
            f'<path d="M3 5h14M3 10h14M3 15h14" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg></summary>'
            f'<nav aria-label="{esc(t["nav"]["pages"])}">{nav}<a href="{other_href}" hreflang="{other_lang(t)}" lang="{other_lang(t)}">{esc(t["nav"]["other"])}</a></nav></details></{tag}>')


def other_lang(t):
    return LANGS[1] if t['lang'] == LANGS[0] else LANGS[0]


def asset(t, base):
    """The path from a page to the shared files at the root of the site."""
    return base + ('' if t['lang'] == LANGS[0] else '../')


def painel(t, base):
    return asset(t, base) + 'painel/'


def footer(t, base, other_href):
    f = t['footer']
    return (f'<footer><div class="fcols"><div><span class="t">{esc(f["project"])}</span><a href="{REPO}">{esc(f["source"])}</a>'
            f'<a href="{t["wiki"]}">{esc(f["wiki"])}</a><a href="{base}decisions/">{esc(t["nav"]["decisions"])}</a>'
            f'<a href="{painel(t, base)}">{esc(t["nav"]["progress"])}</a></div>'
            f'<div><span class="t">{esc(f["languages"])}</span><a href="{other_href}" hreflang="{other_lang(t)}" lang="{other_lang(t)}">{esc(t["nav"]["other"])}</a>'
            f'<span aria-current="page">{esc(t["name"])}</span></div></div>'
            f'<p>{esc(f["independent"])}</p><p>{esc(f["licence"])}</p></footer>')


def page(out, t, path, here, title, description, body, cls=''):
    """Writes one page; path is relative to the root of its language, '' for the suite page."""
    depth = path.count('/')
    base = '../' * depth
    lang_dir = '' if t['lang'] == LANGS[0] else t['lang'] + '/'
    url = SITE + lang_dir + path
    # The same page in the other language: from English down into its
    # directory, from a translation up to the root.
    other_href = base + (f'{other_lang(t)}/' if t['lang'] == LANGS[0] else '../') + path
    alts = ''.join(f'<link rel="alternate" hreflang="{lang}" href="{SITE}{"" if lang == LANGS[0] else lang + "/"}{path}">' for lang in LANGS)
    a = asset(t, base)
    doc = f'''<!doctype html>
<html lang="{t["lang"]}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{esc(title)}</title>
<meta name="description" content="{esc(description)}">
<meta name="color-scheme" content="light dark">
<meta property="og:title" content="{esc(title)}">
<meta property="og:description" content="{esc(description)}">
<meta property="og:image" content="{SITE}img/desk-logo.png">
<meta property="og:url" content="{url}">
<link rel="icon" href="{a}img/desk.svg" type="image/svg+xml">
<link rel="stylesheet" href="{a}style.css">
{alts}<link rel="alternate" hreflang="x-default" href="{SITE}{path}">
<script src="{a}site.js" defer></script>
</head>
<body class="{cls}">
{body.replace("@HEADER@", header(t, base, here, other_href, "header" if body.startswith("@HEADER@") else "div"))}
{footer(t, base, other_href)}
</body>
</html>
'''
    target = out / lang_dir / path / 'index.html'
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(doc, encoding='utf-8')


# ------------------------------------------------------------------ the stages

def stage_state(f, ids):
    states = [f['phases'][i]['status'] for i in ids]
    if all(s == 'done' for s in states):
        return 'done'
    if any(s in ('in-progress', 'paused') for s in states):
        return 'now'
    return 'later'


def stages(t, f, base, detail):
    """The stages of the roadmap; detail adds the stages inside each one."""
    states = [stage_state(f, s['phases']) for s in t['roadmap']['stages']]
    if 'now' not in states and 'later' in states:
        states[states.index('later')] = 'next'
    chips = {'done': ('ok', t['chips']['stage_done']), 'now': ('prop', t['chips']['stage_now']),
             'next': ('plan', t['chips']['stage_next']), 'later': ('plan', t['chips']['stage_later'])}
    out = []
    for s, state in zip(t['roadmap']['stages'], states):
        inner = ''
        if detail and state != 'done' and len(s['phases']) > 1:
            subs = []
            for pid in s['phases']:
                p = f['phases'][pid]
                kind = {'done': 'ok', 'in-progress': 'prop', 'paused': 'prop'}.get(p['status'], 'plan')
                word = {'done': t['chips']['stage_done'], 'in-progress': t['chips']['stage_now'],
                        'paused': t['chips']['stage_now']}.get(p['status'], t['chips']['stage_later'])
                subs.append(f'<li><span>{esc(t["phases"][pid])}</span>{chip(kind, word)}</li>')
            inner = f'<ul class="subs">{"".join(subs)}</ul>'
        kind, word = chips[state]
        out.append(f'<li class="{state}"><div class="dot"></div><div>{chip(kind, word)}<h3>{esc(s["name"])}</h3>'
                   f'<p>{say(s["text"], base)}</p>{inner}</div></li>')
    return f'<ol class="road">{"".join(out)}</ol>'


def now_and_next(f, app):
    """The stages an app is in now and the one that comes next, by the order of the roadmap."""
    mine = [f['phases'][i] for i in f['order'] if f['phases'][i]['track'] in ('-', app)]
    now = [p for p in mine if p['status'] in ('in-progress', 'paused')]
    later = [p for p in mine if p['status'] == 'not-started']
    return now, (later[0] if later else None)


# ------------------------------------------------------------------ the pages

def suite(out, t, f):
    base = ''
    h = t['home']
    apps = ''.join(
        f'<li class="{a}"><a href="{a}/"><img src="{asset(t, base)}img/{a}.svg" alt="" width="96" height="96">'
        f'<span class="t">{esc(t[a]["name"])}</span><span>{esc(t[a]["summary"])}</span></a>'
        f'{chip("ok", t["chips"]["beta"]) if a == "writer" else chip("plan", t["chips"]["building"])}</li>' for a in APPS)
    buttons = ''.join(f'<a class="big {a}" href="{a}/"><img src="{asset(t, base)}img/{a}.svg" alt="" width="32" height="32">'
                      f'{esc(t[a]["name"])}</a>' for a in APPS)
    parts = ''.join(f'<li><span class="ic">{icon(ICONS[p])}</span><span class="t">{esc(t["parts"][p][0])}</span>'
                    f'<span>{esc(t["parts"][p][1])}</span></li>' for p in PARTS)
    principles = ''.join(f'<li><h3>{esc(p["name"])}</h3><p>{say(p["text"], base)}</p></li>' for p in h['principles'])
    art = ''.join(f'<img class="{a}" src="{asset(t, base)}img/{a}.svg" alt="" width="200" height="200">' for a in APPS)
    intro = h['roadmap_intro'].format(done=f['done'], total=f['total'], date=day(t, f['forecast']['likely']))
    body = f'''@HEADER@
<main>
<section class="hero">
<div class="art" aria-hidden="true"><div class="rings"><i></i><i></i><i></i></div>{art}</div>
<h1>{esc(h["headline"])}</h1>
<p>{say(h["lead"], base)}</p>
</section>
<section class="ink"><div class="bigs">{buttons}</div></section>
<section class="light"><h2>{esc(h["apps_title"])}</h2><p class="intro">{say(h["apps_intro"], base)}</p><ul class="appgrid">{apps}</ul></section>
<section class="light alt"><h2>{esc(h["parts_title"])}</h2><p class="intro">{say(h["parts_intro"], base)}</p><ul class="partgrid">{parts}</ul></section>
<section class="slate"><div class="how"><img src="{asset(t, base)}img/desk.svg" alt="" width="300" height="300"><div><h2>{esc(h["how_title"])}</h2><ul class="dots">{principles}</ul></div></div>
<p class="cta"><a class="apply" href="writer/#install">{esc(h["install"])}</a></p></section>
<section class="light"><h2>{esc(h["roadmap_title"])}</h2><p class="intro">{say(intro, base)}</p>{stages(t, f, base, False)}
<p class="more"><a href="roadmap/">{esc(h["roadmap_more"])}</a></p></section>
</main>'''
    page(out, t, '', 'home', h['title'], h['description'], body, 'suite')


def shots(t, a, base):
    items = []
    for n, (ref, caption) in enumerate(t[a]['shots']):
        kind, name = ref.split(':', 1)
        src = (f'img/today/{a}/{name}.webp' if kind == 'today' else f'img/mockups/{name}.webp')
        prefix = base if (kind == 'today' and t['lang'] != LANGS[0]) else asset(t, base)
        label = chip('ok', t['chips']['today']) if kind == 'today' else chip('prop', t['chips']['proposal'])
        items.append(f'<li id="shot-{n + 1}"><img class="shot" src="{prefix}{src}" alt="{esc(caption)}" width="1280" height="720"'
                     f'{" loading=\"lazy\"" if n else ""}><p>{esc(caption)} {label}</p></li>')
    dots = ''.join(f'<a href="#shot-{n + 1}" aria-label="{n + 1}"></a>' for n in range(len(items)))
    return (f'<div class="carousel"><button type="button" class="arrow prev" aria-label="{esc(t["app"]["previous"])}">{icon(ICONS["left"])}</button>'
            f'<ul tabindex="0" aria-label="{esc(t["app"]["interface"])}">{"".join(items)}</ul>'
            f'<button type="button" class="arrow next" aria-label="{esc(t["app"]["next"])}">{icon(ICONS["right"])}</button></div>'
            f'<nav class="pager" aria-label="{esc(t["app"]["interface"])}">{dots}</nav>'
            f'<p class="note">{esc(t["app"]["shots_note"])}</p>')


def status(t, f, a, base):
    s = t['app']
    done, total = f['app'][a]
    share = round(100 * done / total) if total else 0
    now, nxt = now_and_next(f, a)
    now_text = ', '.join(t['phases'][p['id']] for p in now) or '-'
    fc = f['forecast']
    entries = [('now', [s['status_now'], now_text])]
    if nxt:
        entries.append(('next', [s['status_next'], t['phases'][nxt['id']]]))
    entries.append(('date', [s['status_date'], s['status_date_text'].format(date=day(t, fc['likely']))]))
    return (f'<div class="status"><p class="count"><span class="n">{done}</span> {esc(s["status_count"].format(total=total, app=t[a]["name"]))}</p>'
            f'<div class="meter" role="img" aria-label="{share}%"><i style="width:{share}%"></i></div>'
            f'{rows(t, base, [(k, None, w) for k, w in entries])}'
            f'<p class="more"><a href="{painel(t, base)}">{esc(s["status_link"])}</a></p></div>')


def app_page(out, t, f, a):
    base = '../'
    s, x = t['app'], t[a]
    a_ = asset(t, base)
    desc = ''.join(f'<p>{say(p, base)}</p>' for p in x['description'])
    state = chip('ok', t['chips']['beta']) if a == 'writer' else chip('plan', t['chips']['building'])
    if a == 'writer':
        act = f'<div class="acts"><a class="apply small" href="#install">{esc(s["install"])}</a>{state}</div>'
        involve = [('install', '#install', s['row_install'])]
    else:
        act = f'<div class="acts"><p>{esc(s["not_yet"])}</p>{state}</div>'
        involve = [('follow', painel(t, base), s['row_follow'])]
    involve += [('code', REPO, s['row_code']), ('issue', f'{REPO}/issues', s['row_issue']),
                ('translate', f'{REPO}/tree/main/po', [s['row_translate'][0], s['row_translate'][1].format(languages=f['languages'])])]
    if a != 'writer':
        involve.append(('files', f'{REPO}/issues', s['row_files']))
    kinds = {'done': ('ok', t['chips']['done']), 'proposal': ('prop', t['chips']['proposal']), 'planned': ('plan', t['chips']['planned'])}
    items = ''.join(f'<li><span>{esc(text)}</span>{chip(*kinds[k])}</li>' for text, k in x['items'])
    more = [('manual', t['manual'] if a == 'writer' else t['wiki'], s['row_manual']),
            ('documents', None, [s['row_formats'][0], x['formats']]),
            ('licence', None, s['row_licence']), ('screen', None, s['row_screen'])]
    if a == 'writer':
        more.insert(1, ('version', None, s['row_version']))
    kw = ''.join(f'<li>#{esc(k)}</li>' for k in x['keywords'])
    install = ''
    if a == 'writer':
        install = (f'<section id="install"><h2>{esc(s["terminal"])}</h2><pre tabindex="0"><code>flatpak remote-add --if-not-exists desk {SITE}desk.flatpakrepo\n'
                   f'flatpak install desk br.com.brahm.Desk.Writer//beta</code></pre><p class="note">{say(s["terminal_note"].format(root=a_), "")}</p></section>')
    others = ''.join(f'<li class="{o}"><a href="{base}{o}/"><img src="{a_}img/{o}.svg" alt="" width="56" height="56">'
                     f'<span><span class="t">{esc(t[o]["name"])}</span><span>{esc(t[o]["summary"])}</span></span></a></li>' for o in APPS if o != a)
    body = f'''<header class="banner">@HEADER@<div class="title"><img src="{a_}img/{a}.svg" alt="" width="120" height="120"><h1>{esc(x["name"])}</h1></div></header>
<main class="col">
<section class="lead"><h2>{esc(x["summary"])}</h2>{desc}{act}</section>
<section><h2>{esc(s["status"])}</h2>{status(t, f, a, base)}</section>
<section><h2>{esc(s["interface"])}</h2>{shots(t, a, base)}</section>
<section><h2>{esc(s["items"])}</h2><ul class="state">{items}</ul></section>
<section><h2>{esc(s["involve"])}</h2>{rows(t, base, involve)}</section>
{install}
<section><h2>{esc(s["who"])}</h2><div class="who"><span class="avatar" aria-hidden="true">WB</span><div><span class="role">{esc(s["role"])}</span>
<span class="t">Wagner Brahm</span><span>{esc(s["who_text"])}</span></div></div></section>
<section><h2>{esc(s["more"])}</h2>{rows(t, base, more)}</section>
<section><h3 class="kwh">{esc(s["keywords"])}</h3><ul class="kw">{kw}</ul></section>
<section><h2>{esc(s["others"])}</h2><ul class="others">{others}</ul></section>
</main>'''
    page(out, t, f'{a}/', a, f'{x["name"]} · Desk', f'{x["name"]}: {x["summary"]}', body, f'app {a}')


def roadmap(out, t, f):
    base = '../'
    r = t['roadmap']
    fc = f['forecast']
    intro = r['intro'].format(done=f['done'], total=f['total'], date=day(t, fc['likely']),
                              low=day(t, fc['low']), high=day(t, fc['high']), painel=painel(t, base))
    apps = ''.join(f'<li class="{a}"><img src="{asset(t, base)}img/{a}.svg" alt="" width="40" height="40"><span class="t">{esc(t[a]["name"].split()[-1])}</span>'
                   f'<span>{esc(r["apps_" + a])}</span></li>' for a in APPS)
    parts = ''.join(f'<li><span class="ic">{icon(ICONS[p])}</span>{esc(t["parts"][p][0])}</li>' for p in PARTS)
    # Each phase not done counts for its app, for the shared parts, or for the rest.
    left = dict.fromkeys(['shared', *APPS, 'other'], 0)
    for p in f['phases'].values():
        if p['status'] != 'done':
            g = p['track'] if p['track'] in APPS else 'shared' if p['id'] in SHARED else 'other'
            left[g] += p['days'] or 0
    top = max(left.values()) or 1
    bars = ''.join(f'<li><span class="l">{esc(r["days_" + g])}</span><span class="b {g}" style="width:{100 * n / top:.0f}%"></span>'
                   f'<span class="d">{n} {esc(r["days_unit"])}</span></li>' for g, n in sorted(left.items(), key=lambda kv: -kv[1]))
    body = f'''<header class="pagehead">@HEADER@<h1>{esc(r["title"])}</h1><p>{say(intro, base)}</p></header>
<main class="col">
<section><h2>{esc(r["stages_title"])}</h2>{stages(t, f, base, True)}</section>
<section><h2>{esc(r["how_title"])}</h2><p>{say(r["how_intro"], base)}</p>
<div class="diagram"><p class="layer">{esc(r["layer_apps"])}</p><ul class="d-apps">{apps}</ul>
<p class="layer">{esc(r["layer_parts"])}</p><ul class="d-parts">{parts}</ul>
<p class="layer">{esc(r["layer_engine"])}</p><p class="d-engine">{esc(r["engine"])}</p></div></section>
<section><h2>{esc(r["days_title"])}</h2><p>{esc(r["days_intro"])}</p><ul class="chart">{bars}</ul></section>
<section><h2>{esc(r["target_title"])}</h2><p>{say(r["target"], base)}</p></section>
</main>'''
    page(out, t, 'roadmap/', 'roadmap', f'{r["title"]} · Desk', r['description'], body, 'plain')


def decisions(out, t, f):
    base = '../'
    d = t['decisions']
    shown = {i for g in d['groups'] for it in g['items'] for i in it['ids']}
    groups = ''.join(
        f'<section><h2>{esc(g["title"])}</h2><ul class="decs">' + ''.join(
            f'<li><p>{say(it["text"], base)}</p><p class="ids">' + ' '.join(
                f'<a href="{REPO}/blob/main/docs/decisions.md">{esc(i)}</a>' for i in it['ids']) + '</p></li>'
            for it in g['items']) + '</ul></section>' for g in d['groups'])
    body = f'''<header class="pagehead">@HEADER@<h1>{esc(d["title"])}</h1><p>{say(d["intro"].format(count=f["decisions"] - len(shown)), base)}</p></header>
<main class="col">{groups}</main>'''
    page(out, t, 'decisions/', 'decisions', f'{d["title"]} · Desk', d['description'], body, 'plain')


def redirect(out, t):
    """The old address of the manual, kept so that links to it still arrive."""
    lang_dir = '' if t['lang'] == LANGS[0] else t['lang'] + '/'
    target = out / lang_dir / 'manual' / 'writer' / 'index.html'
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(f'''<!doctype html>
<html lang="{t["lang"]}"><head><meta charset="utf-8"><title>{esc(t["nav"]["manual"])} · Desk Writer</title>
<meta http-equiv="refresh" content="0; url={t["manual"]}"><link rel="canonical" href="{t["manual"]}"></head>
<body><p><a href="{t["manual"]}">{esc(t["redirect"])}</a></p></body></html>
''', encoding='utf-8')


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    out = pathlib.Path(sys.argv[1])
    f = facts(datetime.date.today())
    texts = {lang: tomllib.loads((HERE / 'text' / f'{lang}.toml').read_text(encoding='utf-8')) for lang in LANGS}
    for t in texts.values():
        for missing in sorted(set(texts[LANGS[0]]) - set(t)):
            sys.exit(f'site/text/{t["lang"]}.toml has no "{missing}"')
        check_phases(t, f)
        suite(out, t, f)
        for a in APPS:
            app_page(out, t, f, a)
        roadmap(out, t, f)
        decisions(out, t, f)
        redirect(out, t)
        copy_shots(out, t)


def check_phases(t, f):
    """Stops when a phase of the roadmap has no name in a language, or no stage, or once a stage names one that is gone."""
    staged = [i for s in t['roadmap']['stages'] for i in s['phases']]
    for i in f['order']:
        if i not in t['phases'] or staged.count(i) != 1:
            sys.exit(f'site/text/{t["lang"]}.toml: phase {i} needs a name in [phases] and one place in [[roadmap.stages]]')
    for i in staged:
        if i not in f['phases']:
            sys.exit(f'site/text/{t["lang"]}.toml: [[roadmap.stages]] names {i}, which docs/dashboard/phases.tsv does not have')


def copy_shots(out, t):
    """Copies the screenshots the app pages of one language show to where shots() points."""
    for a in APPS:
        for ref, _ in t[a]['shots']:
            kind, name = ref.split(':', 1)
            if kind == 'today':
                lang_dir = '' if t['lang'] == LANGS[0] else t['lang'] + '/'
                src = ROOT / 'docs' / 'wiki' / 'clips' / t['lang'] / a / f'{name}.webp'
                dst = out / f'{lang_dir}img/today/{a}/{name}.webp'
            else:
                src = ROOT / 'docs' / 'mockups' / f'{name}.webp'
                dst = out / f'img/mockups/{name}.webp'
            if not src.exists():
                sys.exit(f'site/text/{t["lang"]}.toml shows {ref}, but {src.relative_to(ROOT)} does not exist')
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(src, dst)


if __name__ == '__main__':
    main()
