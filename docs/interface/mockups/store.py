#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Stores the scenes of plan.py in docs/mockups, the approved reference of
the window (D-064).

Usage: store.py RENDERED [--check]

RENDERED is the output of `DESK_MOCKUP_SCREEN=3200x5700x24 ./run.sh RENDERED
writer-p tables-p slides-p`. Each screen goes to docs/mockups/APP/NAME.webp,
and each tall scene to docs/mockups/panes/APP-NAME.webp, cut to the pane of
the Inspector and to its last component. WebP without loss keeps every
pixel in about a third of the bytes of the PNG; the 232 pictures take about
fifteen minutes.

docs/mockups/screens.tsv is kept by hand: it says what each picture
changes (changes.tsv). --check writes nothing and fails when a picture has
no row there, or a row has no picture, or names a change that does not
exist.
"""
import csv
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.normpath(os.path.join(HERE, '..', '..', 'mockups'))


def target(scene):
    """Where a scene is stored, relative to docs/mockups, and whether it is a pane."""
    app, _, rest = scene.partition('-p-')
    number, _, name = rest.partition('-')
    if name.startswith('tall-'):
        return f'panes/{app}-{name[5:]}.webp', True
    return f'{app}/{number}-{name}.webp', False


def rows(path):
    with open(path, encoding='utf-8') as f:
        return list(csv.DictReader((line for line in f if not line.startswith('#')), delimiter='\t'))


def check():
    changes = {r['id'] for r in rows(os.path.join(OUT, 'changes.tsv'))}
    listed = rows(os.path.join(OUT, 'screens.tsv'))
    bad = []
    pictures = set()
    for r in listed:
        for column in ('picture', 'pane'):
            if r[column] != '-':
                pictures.add(r[column])
                if not os.path.exists(os.path.join(OUT, r[column])):
                    bad.append(f"{r['picture']}: {r[column]} is not in docs/mockups")
        bad += [f"{r['picture']}: no change {c} in changes.tsv" for c in r['changes'].split() if c != '-' and c not in changes]
    for folder in ('writer', 'tables', 'slides', 'panes'):
        for name in sorted(os.listdir(os.path.join(OUT, folder))):
            if f'{folder}/{name}' not in pictures:
                bad.append(f'{folder}/{name}: no row in screens.tsv')
    print('\n'.join(bad) if bad else f'docs/mockups: {len(listed)} screens, {len(pictures)} pictures, {len(changes)} changes')
    return 1 if bad else 0


def store(rendered):
    from PIL import Image
    count = 0
    for name in sorted(os.listdir(rendered)):
        scene, ext = os.path.splitext(name)
        if ext != '.png' or '-p-' not in scene:
            continue
        path, pane = target(scene)
        im = Image.open(os.path.join(rendered, name)).convert('RGB')
        if pane:
            with open(os.path.join(rendered, scene + '.json'), encoding='utf-8') as f:
                js = json.load(f)
            s = js['scale']
            box = {it['id']: it for it in js['items']}['insp.pane']
            ends = [it['y'] + it['h'] for it in js['items'] if it['id'].startswith('insp.') and it['id'] != 'insp.pane']
            foot = min(box['y'] + box['h'], max(ends) + 18)
            im = im.crop((round(box['x'] * s), round(box['y'] * s), round((box['x'] + box['w']) * s), round(foot * s)))
        dest = os.path.join(OUT, path)
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        im.save(dest, 'WEBP', lossless=True, quality=100, method=6)
        count += 1
    print(f'{count} pictures in {OUT}')


if __name__ == '__main__':
    args = [a for a in sys.argv[1:] if a != '--check']
    if '--check' in sys.argv:
        sys.exit(check())
    if len(args) != 1:
        sys.exit(__doc__)
    store(args[0])
