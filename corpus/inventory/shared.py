#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Crosses the surveys of Pages, Numbers and Keynote 16.0 by function.

Usage: corpus/inventory/shared.py [--check | --write | --rows]

Each row of corpus/pages-survey.tsv, numbers-survey.tsv and
keynote-survey.tsv belongs to one function, such as the Arrange commands
or the data formats of a cell. The rules below give a row its function
from its place and its item; the first rule that matches wins.
corpus/shared-functions.tsv has one row for each function: the apps that
have it, how it varies from app to app, the component of Desk that does
it once for all of them, and the phase of docs/roadmap.md that owns it
(D-058). Its columns pages, numbers and keynote count the rows of each
survey, and this script writes them.

corpus/code-validation.tsv has one row for each item of docs/inventory
that has code (Done, Partial or Started): what the surveys say of it,
the function it belongs to, and whether its code is right and reusable,
needs an adjustment, needs a review, or has to be refactored into the
shared component. This script writes it whole, by the rule of mark_of.

With no option it prints, for each function and app, the rows that are
right (same, moved or by decision, seen to work), that differ or are
absent, that wait for a check, that are planned, and that are out.
--check fails when a row of a survey matches no rule, when a function
has no row of the table, when a row in scope of the inventory is named
by no function, or when a count or the validation is stale.
--write brings the counts of the table and the validation up to date.
--rows prints the function of every row of the surveys.
"""
import collections
import csv
import pathlib
import re
import sys

CORPUS = pathlib.Path(__file__).resolve().parent.parent
SURVEYS = (('pages', 'pages-survey.tsv'), ('numbers', 'numbers-survey.tsv'),
           ('keynote', 'keynote-survey.tsv'))
TABLE = CORPUS / 'shared-functions.tsv'
VALIDATION = CORPUS / 'code-validation.tsv'
INVENTORY = CORPUS.parent / 'docs' / 'inventory'
TRACKS = (('writer', 'pages'), ('tables', 'numbers'), ('slides', 'keynote'))
ITEM = re.compile(r'\b[WTS]\d{3}\b')
BACKLOG = re.compile(r'\bB-\d{3,}\b')

# The rules, matched against "place || item". The third value limits a
# rule to the surveys named.
RULES = []


def rule(key, pattern, apps=None):
    RULES.append((key, re.compile(pattern, re.I), apps))


rule('shell.menu-state', r'^(Menu state|Menus: )')
rule('shell.guide', r'^Guide: 16.0 against')
rule('chart.types', r'^(Insert \|\| Chart > |Chart types|Format \|\| Chart > Chart Type)')
rule('chart.pane', r'^Format \|\| Chart > ')
rule('tables.sheets', r'^(Insert \|\| (Sheet|Page Number|Page Count)|Format \|\| Sheet > )', ('numbers',))
rule('writer.structure', r'^(Insert \|\| (Section|Page Break|Section Break|Page Number|Page Count|Table of Contents|Footnote)|Format \|\| (Reapply Page Template|Advanced > Create Page Template))', ('pages',))
rule('slides.animate', r'^(Guide: animation|Format \|\| (Shapes and Lines > Make Motion Path|Copy Animation|Paste Animation))')
rule('slides.slides', r'^Format \|\| Reapply Slide Layout')
rule('objects.insert', r'^Insert \|\| (Browse Content Hub|Generate |Image Playground|Insert from iPhone|Choose|Live Video)')
rule('objects.shape', r'^(Insert \|\| Text$|Format \|\| Shapes and Lines > Reset)')
rule('table.menu', r'^Insert \|\| Copied ')
rule('table.pane', r'^Format \|\| Advanced > Create Table Style')
rule('docs.chooser', r'Define as (Text|Media) Placeholder')
rule('docs.files', r'Remove Watermarks|EndNote')
rule('text.menu', r'Remove Phonetic|Column Break')
rule('table.functions', r'^(Functions: |Functions sidebar|Formula editor: Functions pane|Guide: .*\|\| .*function)')
rule('table.formula-editor', r'^(Formula editor|Keys: (Formulas|Cell references)|Quick formulas|Instant calculations)')
rule('slides.animate', r'^Animate')
rule('slides.present', r'^(Slideshow|Play\b|Keys: (Presenting|Video in a slideshow)|Settings: (Slideshow|Remote)|Guide: presenting)')
rule('slides.slides', r'^(Slide\b|Keys: (Slide navigator|Light table)|Views|Context menu: slide|Format: (slide|Edit Slide Layouts)|Guide: slides|Document: (Document|Audio)|Theme chooser \|\| .*(slide size|aspect))')
rule('tables.organize', r'^(Organize|Pivot table|Menus: a (pivot table|table with categories))')
rule('tables.sheets', r'^(Sheet pane|Sheet tabs|Context menu: sheet|Print view|Tables: the kinds)')
rule('writer.mail-merge', r'^(Insert > Mail Merge Field|Sheet: Mail Merge|Guide: mail merge)|Mail Merge')
rule('writer.review', r'^(Review bar|Popover: Tracked change|Context: tracked change|Alert: Turn Off Tracking|View > Comments & Changes)|Track(ed)? Change|Accept Change|Reject Change|Smart Annotation')
rule('writer.structure', r'^(Document > (Section|Bookmarks|Document)|Document \(Desk only\)|Page layout|Alert: (Convert to Page Layout|Edit Page Templates)|Linked text boxes|Header and footer|Footnote|Table of contents|Context: (footnote|header and footer|table of contents|page number field)|Field: Page Number|Sidebar: Page Thumbnails|Toolbar: Add Page|Marks on the page|Handles: table of contents|Sheet: (Bookmark Suggestions|Page Setup)|Menu state with (nothing selected in a page layout|a page template))')
rule('only09', r"^(Only in (Numbers|Keynote) '09|From Keynote '09)")
rule('shell.mcp', r'MCP|external agents')
rule('chart.data', r'^(Chart Data editor|Keys: Chart data|Keys: Charts)')
rule('chart.pane', r'^(Chart|Format: (Chart|Axis|Series|other charts|pie chart|chart)|Handles: chart|Toolbar: Chart popover|Guide: charts|Menus: a chart|Menu state with a chart selected)')
rule('chart.context', r'^Context( menu)?: chart')
rule('table.conditional', r'Conditional Highlighting')
rule('table.data-format', r'^(Table > Cell > Data Format|Sheet: Custom Format|Alert: Delete Format)|Custom Format|Data Format')
rule('table.keys', r'^Keys: Tables')
rule('table.context', r'^Context( menu)?: (cell|column|row|table|a style thumbnail)')
rule('table.handles', r'^(Table: handles|Table: on the page)')
rule('table.pane', r'^(Table > |Table: tabs|Format pane: Cell|Format: (Table|Cell|Text \(cell\)|table)|Toolbar: Table popover|Guide: tables|Menus: a range of cells|Menu state with a (whole table|table column|table row|table cell))')
rule('table.menu', r'^(Table\b)|\|\| (Table > |Formula > |Autofill)|Paste Formula Results|Clear All|Copy Snapshot|Edit Cell as Formula')
rule('objects.image-gallery', r'^(Image gallery|Format: image gallery|Context( menu)?: image gallery|Handles: image gallery|Menu state with an image gallery)|Image Gallery')
rule('objects.image', r'^(Image|Format: image|Adjust Image window|Context( menu)?: image|Handles: image|Menus: an image|Menu state with a masked image)|\|\| (Image > |.*Adjust Image|.*Instant Alpha|.*Mask)')
rule('objects.media', r'^(Movie|Audio|Format: (movie|audio)|Panel: Record Audio|Insert > Record Audio|Sheet: Add Web Video|Add Web Video|Context( menu)?: (movie|audio)|Handles: (movie|audio)|Menu state with a (movie|sound))|Record Audio|Web Video|\|\| Movie > |Music Browser|Photo and Video Browser')
rule('objects.equation', r'^(Equation|Format: equation|Sheet: Edit Equation|Context( menu)?: equation|Handles: equation|Menu state with an equation)|\|\| Equation')
rule('objects.line', r'^(Line|Connection line|Format: (line|connection line)|Context( menu)?: line|Handles: line|Menus: a connection line|Menu state with a line)|\|\| Line > |Connection Line')
rule('objects.editable-shapes', r'^(Keys: Editable shapes|Context: shape point|Format: a shape in point editing)|Make (Editable|Sharp|Smooth|Bézier)|Change Line Type')
rule('objects.shape-library', r'^(Content Hub|Toolbar: Shape popover|Alert: Delete shape)|My Shapes')
rule('objects.combine', r'^(Two shapes|Context: two shapes|Handles: two shapes|Menus: two shapes|Menu state with two shapes)|(Unite|Intersect|Subtract|Exclude) Shapes|Break Apart')
rule('objects.mixed', r'^(Mixed selection|Menu state with (a table, a chart|a shape and a|a table and a chart|an image and a chart))')
rule('objects.group', r'^(Group: pane|Context: group|Handles: group|Menus: a group|Menu state with a group)')
rule('objects.shape', r'^(Shape|Text box|Format: (shape|text box)|Context( menu)?: (shape|text box)|Handles: shape|Text in a shape|Menus: a shape|Menu state with a (shape|text box)|Line styles)|\|\| Shape > ')
rule('objects.arrange', r'^(Arrange|Format: Arrange|Fixed guides|View > Guides|Handles|Keys: Objects|Guide: (objects|images, shapes and media|position and style of objects))|\|\| (Guides|Show Arrange Tools)')
rule('objects.context', r'^Context( menu)?: (all|other|not read)')
rule('text.keys', r'^Keys: (Moving|Selecting|Formatting)')
rule('text.lists', r'Bullets & Lists')
rule('text.drop-cap', r'Drop Cap')
rule('text.pane', r'^(Text\b|Format: (Text \(shape|text)|Guide: text|Menus: text being edited|Menu state with (the pointer in the text|a word selected)|Context: body text|Popover: (Highlight|Phonetic|Date & Time))')
rule('text.fonts', r'^(Window: Fonts|Colors|Sheet: Replace Fonts)|\|\| (Font > |Show Colors|Show Fonts)')
rule('text.styles', r'Copy Style|Paste Style|Create Style|Default Text Box|Import Styles|Styles popover')
rule('text.links', r'^(Popover: Link|Link popover|Context: link)|Add Link|Edit Link|Remove Link|Bookmark')
rule('text.substitutions', r'^(Settings( >|:) Auto-Correction|Window: Substitutions)|\|\| Substitutions')
rule('text.spelling', r'^Window: Spelling|Spelling and Grammar')
rule('text.find', r'^(Find|Window: Find)|\|\| Find > ')
rule('text.menu', r'\|\| (Text > |Transformations|Emoji|Phonetic|Highlight|Date & Time|Line Break)|Writing Tools|Dictation|Speech')
rule('review.comments', r'^(Comments|Popover: Comment|Sidebar: Comments|Keys: (Review|Find, comments|Finding and reviewing)|Guide: review)|Comment')
rule('docs.chooser', r'^(Chooser|Template chooser|Theme chooser|Alert: Save as Template|Save Theme)|Save as Template|Save Theme')
rule('docs.export', r'^(Sheet: Export|Export)|Export To')
rule('docs.print', r'^(Sheet: Print|Print)\b|\|\| (Print|Page Setup)')
rule('docs.password', r'^(Sheet: Set Password|Set Password)|Password')
rule('docs.reduce', r'Reduce File Size')
rule('docs.language', r'Language (&|and) Region')
rule('docs.files', r'^(File\b|File dialogs|Sheet: (closing|document of an older)|Guide: (files|documents|sharing and files|review and files|basics)|Window title)')
rule('shell.settings', r'^Settings')
rule('shell.toolbar', r'^(Toolbar|Customize Toolbar)')
rule('shell.menu-state', r'^(Menu state|Menus)')
rule('shell.sidebar', r'^(Sidebar|Pane)')
rule('shell.view', r'^(View)')
rule('shell.window', r'^(Window|Guide: window)')
rule('shell.help', r'^Help')
rule('shell.app', r'^(Pages|Numbers|Keynote) \|\|')
rule('shell.keys', r'^Keys: General')
rule('shell.clipboard', r'^Edit')


def read(path):
    """The rows of a TSV file, without its comment lines."""
    with open(path, encoding='utf-8', newline='') as file:
        lines = [line for line in file if not line.startswith('#')]
    return list(csv.DictReader(lines, delimiter='\t', quoting=csv.QUOTE_NONE))


def function_of(app, row):
    """The key of the function a row of a survey belongs to, or None."""
    text = f"{row['where']} || {row['item']}"
    for key, pattern, apps in RULES:
        if (apps is None or app in apps) and pattern.search(text):
            return key
    return None


def state(row):
    """Where the work of a row stands: ok, gap, check, planned or out."""
    if row['scope'] != 'In':
        return 'out'
    verdict = row['verdict']
    if verdict in ('differs', 'absent'):
        return 'gap'
    if verdict == 'planned':
        return 'planned'
    if verdict == 'unchecked' or row['evidence'] in ('presence', 'none'):
        return 'check'
    return 'ok'


def named(rows, wanted):
    """The first three rows of the survey in a state, by id and item."""
    found = [f"{row_id} {text[:70]}" for _, standing, _, row_id, text in rows if standing == wanted]
    more = f'; and {len(found) - 3} more' if len(found) > 3 else ''
    return '; '.join(found[:3]) + more


def mark_of(item, function, counts, rows):
    """The mark of an item with code, and the reason in one sentence.

    refactor: its function has to change to serve the three apps.
    adjust: rows of the survey differ or are absent.
    review: rows were not run on screen, or no row cites the item.
    reusable: every row that cites it was seen to work.
    An item that is Started has an engine and no use in its app, so the
    surveys say nothing of it yet and it takes the mark of its function.
    rows are the rows of the survey that cite the item.
    """
    of_function = function['mark']
    if of_function == 'refactor':
        return 'refactor', function['why']
    if item['status'] == 'Started':
        waits = 'The app does not use it yet, so it takes the mark of its function. '
        if of_function in ('adjust', 'missing'):
            return 'adjust', waits + function['why']
        if of_function == 'reusable':
            return 'reusable', waits + function['why']
        return 'review', ('The engine is there and the app does not use it, '
                          'so no row of the survey could be run.')
    if counts['gap']:
        return 'adjust', 'Differ or are absent: ' + named(rows, 'gap') + '.'
    if counts['check']:
        return 'review', 'Not run on screen: ' + named(rows, 'check') + '.'
    if item['review'] != '-':
        return 'review', f"The inventory asks for a second look: {item['review']}."
    if not counts['ok']:
        return 'review', 'No row of the survey cites it as seen to work.'
    return 'reusable', 'Every row of the survey that cites it was seen to work.'


def validation(table, cited, of_function):
    """The lines of corpus/code-validation.tsv, and the items no function names."""
    functions_of = collections.defaultdict(list)
    for function in table:
        for item_id in ITEM.findall(function['inventory']):
            functions_of[item_id].append(function)
    lines, loose = [], []
    for track, app in TRACKS:
        for item in read(INVENTORY / f'{track}.tsv'):
            if item['scope'] != 'In':
                continue
            functions = functions_of.get(item['id'])
            if not functions:
                loose.append(item['id'])
                continue
            if item['status'] not in ('Done', 'Partial', 'Started'):
                continue
            rows = cited[item['id']]
            # The function with the most rows of the survey about the item.
            function = max(functions, key=lambda f: sum(row[0] == f['key'] for row in rows))
            counts = collections.Counter(row[1] for row in rows)
            mark, why = mark_of(item, function, counts, rows)
            backlog = {b for _, standing, text, _, _ in rows if standing in ('gap', 'check')
                       for b in BACKLOG.findall(text)}
            if mark == 'refactor' or item['status'] == 'Started':
                backlog.update(BACKLOG.findall(function['why']) or of_function[function['key']])
            if mark == 'review' and not backlog and app == 'pages':
                # The phases of Desk Writer that built the item are closed.
                backlog.add('B-133' if counts['check'] else 'B-172')
            lines.append('\t'.join([
                item['id'], app, item['status'], item['phase'], function['id'], function['component'],
                *(str(counts[s]) for s in ('ok', 'gap', 'check', 'planned')), mark, why,
                ' '.join(sorted(backlog)) or '-', item['item']]))
    return lines, loose


VALIDATION_HEAD = """\
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The code of Desk checked against the inventory and the surveys of
# Pages, Numbers and Keynote 16.0: one row for each item of docs/inventory
# that has code (Done, Partial, or Started when the engine is there and
# the app does not use it). Written whole by corpus/inventory/shared.py
# --write, from the surveys and corpus/shared-functions.tsv; do not edit
# it by hand.
#
# survey: the survey that cites the item (the app Desk follows).
# phase: the phase of docs/roadmap.md that owns the item.
# function, component: its row of corpus/shared-functions.tsv.
# ok, gap, check, planned: the rows of the survey that cite the item and
# were seen to work, differ or are absent, wait for a run on screen, or
# wait for a later phase.
# mark: reusable (right, and the three apps can use it as it is); adjust
# (rows differ or are absent); review (not run on screen, or cited by no
# row); refactor (it has to change to become the shared component).
# backlog: the rows of docs/backlog/deferred.tsv that carry the work; - when
# nothing is left to do, or when the phase of the item has not run yet.
id\tsurvey\tstatus\tphase\tfunction\tcomponent\tok\tgap\tcheck\tplanned\tmark\twhy\tbacklog\titem
"""


def main():
    option = sys.argv[1] if len(sys.argv) > 1 else ''
    if option not in ('', '--check', '--write', '--rows'):
        sys.exit(__doc__)
    table = read(TABLE)
    ids = {row['key']: row['id'] for row in table}
    counts = collections.defaultdict(collections.Counter)
    cited = collections.defaultdict(list)
    of_function = collections.defaultdict(set)
    loose = []
    for app, name in SURVEYS:
        for row in read(CORPUS / name):
            key = function_of(app, row)
            if key is None or key not in ids:
                loose.append(f"{row['id']} ({row['where']}: {row['item'][:60]})")
                continue
            counts[key][app] += 1
            counts[key][app, state(row)] += 1
            for item_id in set(ITEM.findall(row['rows'])):
                cited[item_id].append((key, state(row), row['backlog'], row['id'], row['item']))
            if state(row) in ('gap', 'check'):
                of_function[key].update(BACKLOG.findall(row['backlog']))
            if option == '--rows':
                print(f"{row['id']}\t{ids[key]}\t{key}")
    if loose:
        sys.exit('rows of the surveys with no function in corpus/shared-functions.tsv '
                 '(add a rule to corpus/inventory/shared.py):\n  ' + '\n  '.join(loose))
    if option == '--rows':
        return
    apps = [app for app, _ in SURVEYS]
    stale = [row['id'] for row in table
             if any(row[app] != str(counts[row['key']][app]) for app in apps)]
    lines, unnamed = validation(table, cited, of_function)
    if unnamed:
        sys.exit('rows in scope of docs/inventory that no function of corpus/shared-functions.tsv '
                 'names in its inventory column (D-058): ' + ', '.join(unnamed))
    validated = VALIDATION_HEAD + '\n'.join(lines) + '\n'
    if option == '--write':
        text = TABLE.read_text(encoding='utf-8').splitlines()
        head = [line for line in text if line.startswith('#')]
        columns = list(table[0])
        lines = head + ['\t'.join(columns)]
        for row in table:
            row.update({app: str(counts[row['key']][app]) for app in apps})
            lines.append('\t'.join(row[c] for c in columns))
        TABLE.write_text('\n'.join(lines) + '\n', encoding='utf-8')
        VALIDATION.write_text(validated, encoding='utf-8')
        return
    if option == '--check':
        if stale:
            sys.exit(f"corpus/shared-functions.tsv: the counts of {', '.join(stale)} are stale; "
                     'run corpus/inventory/shared.py --write')
        if not VALIDATION.exists() or VALIDATION.read_text(encoding='utf-8') != validated:
            sys.exit('corpus/code-validation.tsv is stale; run corpus/inventory/shared.py --write')
        return
    states = ('ok', 'gap', 'check', 'planned', 'out')
    print('function\t' + '\t'.join(f'{app} {s}' for app in apps for s in states))
    for row in table:
        c = counts[row['key']]
        print(f"{row['id']} {row['key']}\t" + '\t'.join(str(c[app, s]) for app in apps for s in states))


if __name__ == '__main__':
    main()
