# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""The panes of the text and of its styles that phase C3 builds (B-270).

panes.py holds the controls the apps had on 17 December 2026. This page
holds what the surveys of Pages, Numbers and Keynote 16.0 ask for besides
them (B-125, B-126, B-127, B-139): the indents, the kinds of line spacing,
the list styles, the borders by side, the width of each column, the
pagination, the menus of the styles and the windows of the language.
plan.py draws them in the three apps.

A pane is a list of groups, in the form of panes.PANES, and a row may also
be a function that builds its widget. The pictures of the bullets are of
Desk, not of iWork (D-011).
"""
import math

import gi

gi.require_version('Gtk', '4.0')
gi.require_version('Adw', '1')
from gi.repository import Adw, Gtk  # noqa: E402

import kit
import panes
from kit import (action_row, classes, combo_row, expand, expander_row, group, hbox, icon_button,
                 label, menu_button, menu_model, spin_row, switch_row, tag, vbox)
from objects import _grid, _pop, drawing

# ------------------------------------------------------------------- panes


def said_style(name, title, cid, popover):
    """A row that says the style in use, and opens the list of the styles."""
    def build():
        button = menu_button(text=name, tip=title, cid=cid, popover=popover())
        return action_row(title, suffix=button)
    return build


def _with(rows, changes):
    """The rows with some of them changed, by their label: a row, a list of
    rows that takes its place, or none."""
    out = []
    for row in rows:
        new = changes.get(row[0], row)
        out += new if isinstance(new, list) else [new] if new else []
    return out


INDENT = ('Indent', [('icon', 'Decrease Indent', 'format-indent-less'), ('icon', 'Increase Indent', 'format-indent-more')], [])
LINES = ('Line Spacing', [('combo', 'Line Spacing', 'Lines')], [])
MEASURE = ('Spacing Between Lines', [('spin', 'Spacing Between Lines', 'Lines', 1.2, 1)], [])


def outline(on=False):
    """The outline of the letters, with its line when it is on."""
    rows = [('Outline', [('switch', 'Outline', on)], [])]
    if on:
        rows += [('Outline Style', [('combo', 'Outline Style', 'Solid')], []),
                 ('Outline Color', [('icon', 'Outline Color', 'color', False)], []),
                 ('Outline Width', [('spin', 'Outline Width', 'pt', 1, 1)], [])]
    return rows


INDENTS = [('Bullet Indent', [('spin', 'Bullet Indent', 'cm', 0, 1)], []),
           ('Text Indent', [('spin', 'Text Indent', 'cm', 0.5, 1)], [])]
SIZED = [('Size', [('spin', 'Size', '%', 100, 0)], []), ('Scale with Text', [('switch', 'Scale with Text', True)], []),
         ('Align', [('spin', 'Align', 'pt', 0, 0)], [])]


def lists(kind='No Bullets'):
    """Bullets & Numbering: the list style, and the rows of its kind."""
    name = {'No Bullets': 'None', 'Text Bullets': 'Bullet*', 'Image Bullets': 'Image', 'Numbers': 'Numbered'}[kind]
    rows = [said_style(name, 'List Style', 'insp.list-styles', list_styles_popover),
            ('Kind', [('combo', 'Kind', kind)], [])]
    if kind == 'Text Bullets':
        rows += [ready_row('Bullet', '•', 'Ready Bullets', 'insp.bullets', bullets_popover),
                 ('Label Color', [('icon', 'Label Color', 'color', False)], [])] + SIZED
    if kind == 'Image Bullets':
        rows += [ready_row('Image', None, 'Ready Images', 'insp.bullet-images', images_popover)] + SIZED
    if kind == 'Numbers':
        rows += [('Number Format', [('combo', 'Number Format', '1. 2. 3.')], []),
                 ('Tiered Numbers', [('switch', 'Tiered Numbers', False)], ['As in 1.1 and 1.2']),
                 ('Continue from Previous', [('switch', 'Continue from Previous', False)], []),
                 ('Start At', [('spin', 'Start At', '', 1, 0)], []),
                 ('Label Color', [('icon', 'Label Color', 'color', False)], [])] + SIZED
    if kind != 'No Bullets':
        rows.append(('Indent Level', [('spin', 'Indent Level', '', 1, 0)], []))
    return ('Bullets & Numbering', '', rows + INDENTS)


def ready_row(title, text, tip, cid, popover):
    """The bullet in use, and the button of the ready ones beside it."""
    def build():
        button = menu_button(icon='view-grid', tip=tip, cid=cid, popover=popover())
        if text:
            entry = Gtk.Entry(text=text, width_chars=3, max_width_chars=3, xalign=0.5, valign=Gtk.Align.CENTER)
            return action_row(title, suffix=[entry, button])
        return action_row(title, suffix=[drawing(24, 24, lambda cr, w, h: _bullet(cr, w, h, 0)), button])
    return build


def angle_row():
    """The angle of a gradient, with the two ways that are used the most."""
    row = spin_row('Gradient Angle', 270, 0, 359, 1, subtitle='°')
    ways = hbox(icon_button('go-down', 'Down'), icon_button('go-next', 'Right'), spacing=2)
    ways.set_valign(Gtk.Align.CENTER)
    row.add_suffix(ways)
    return row


GRADIENT = [('Fill', [('combo', 'Fill', 'Gradient Fill')], []),
            ('Fill Color', [('icon', 'Fill Color', 'color', False)], []),
            ('Gradient End Color', [('icon', 'Gradient End Color', 'color', False)], []),
            ('Reverse Colors', [('icon', 'Reverse Colors', 'object-flip-horizontal', False)], []),
            angle_row]


def style_pane(kind='No Bullets', gradient=False, on=False):
    """The Style tab of the text."""
    out = []
    for title, flag, rows in panes.PANES['text.style']:
        if title == 'Font':
            rows = _with(rows, {
                'Character Style': [said_style('None', 'Character Style', 'insp.character-styles',
                                               character_styles_popover)],
                **({'Fill': GRADIENT, 'Text Color': [
                    ('Apply Gradient to Entire Page', [('switch', 'Apply Gradient to Entire Page', False)], [])]}
                   if gradient else {})})
        elif title == 'Alignment':
            rows = [*rows, INDENT]
        elif title == 'Spacing':
            rows = _with(rows, {'Line Spacing': [LINES, MEASURE]})
        elif title == 'Bullets & Numbering':
            out.append(lists(kind))
            continue
        elif title == 'Characters':
            rows = _with(rows, {'Outline': outline(on)})
        out.append((title, flag, rows))
    return out


def sides_row():
    """The sides that have a border: each alone, and the whole outline."""
    sides = [('Above', 'desk-border-top', True), ('Below', 'desk-border-bottom', False),
             ('Left', 'desk-border-left', True), ('Right', 'desk-border-right', False),
             ('Around', 'desk-border-around', False)]
    return action_row('Sides', suffix=hbox(*[side_button(n, on) for n, _i, on in sides], spacing=2))


def side_button(name, on):
    def draw(cr, w, h):
        a, b = 3.5, w - 3.5
        line = {'Above': (a, a, b, a), 'Below': (a, b, b, b), 'Left': (a, a, a, b), 'Right': (b, a, b, b)}
        cr.set_source_rgba(0.5, 0.5, 0.5, 0.45)
        cr.set_line_width(1)
        cr.rectangle(a, a, b - a, b - a)
        cr.stroke()
        c = button.get_color()
        cr.set_source_rgba(c.red, c.green, c.blue, c.alpha)
        cr.set_line_width(2.4)
        if name == 'Around':
            cr.rectangle(a, a, b - a, b - a)
        else:
            x1, y1, x2, y2 = line[name]
            cr.move_to(x1, y1)
            cr.line_to(x2, y2)
        cr.stroke()
    button = Gtk.ToggleButton(active=on, tooltip_text=name, valign=Gtk.Align.CENTER)
    button.set_child(drawing(18, 18, draw))
    return button


# The width of each column and the gap after it, when they are not equal.
COLUMNS = [('Column 1', [('spin', 'Width of Column 1', 'Width, cm', 9.5, 1)], []),
           ('Gap 1', [('spin', 'Gap After Column 1', 'cm', 0.8, 1)], []),
           ('Column 2', [('spin', 'Width of Column 2', 'Width, cm', 5.7, 1)], [])]


# The margins of a layout of pages, which the text of a box has not.
MARGINS = ('Before Layout', 'After Layout', 'Left Margin', 'Right Margin')


def layout_pane(columns=False, box=False):
    """The Layout tab of the text, or of the text of a box."""
    out = []
    for title, flag, rows in panes.PANES['text.layout']:
        if title == 'Tab Stops':
            rows = [('Add Tab Stop', [('icon', 'Add Tab Stop', 'list-add', False)], []), *rows[1:],
                    ('Decimal Character', [('entry', 'Decimal Character', ',')], [])]
        if title == 'Layout' and columns:
            rows = _with(rows, {'Columns': [('Columns', [('spin', 'Columns', '', 2, 0)], [])],
                                'Equal Column Width': [('Equal Column Width', [('switch', '', False)], []),
                                                       *COLUMNS],
                                'Gap Between Columns': []})
        if title == 'Layout' and box:
            rows = [*[r for r in rows if r[0] not in MARGINS],
                    ('Inside Margin', [('spin', 'Inside Margin', 'cm', 0.1, 1)], [])]
        if title == 'Background and Borders':
            shown = [sides_row, ('Line Color', [('icon', 'Line Color: Color', 'color', False)], []),
                     ('Line Width', [('spin', 'Line Width', 'pt', 1, 0)], []),
                     ('Offset', [('spin', 'Offset', 'pt', 4, 0)], []),
                     ('Rounded Corners', [('switch', 'Rounded Corners', False)], ['With a border around'], 'off')]
            rows = [rows[0], ('Border', [('combo', 'Border', 'Solid' if columns else 'None')], []),
                    *(shown if columns else [])]
        out.append((title, flag, rows))
    return out


MORE = [
    ('Pagination and Breaks', '', [
        ('Keep Lines on the Same Page', [('switch', '', False)], []),
        ('Keep with Next Paragraph', [('switch', '', False)], []),
        ('Start Paragraph on a New Page', [('switch', '', False)], []),
        ('Prevent Widow and Orphan Lines', [('switch', '', True)], [])]),
    *[g for g in panes.PANES['text.more'] if g[1] != 'header'],
    ('Following Paragraph', '', [('Paragraph Style', [('combo', 'Paragraph Style', 'Same Style')], [])]),
]


def box_text():
    """The Text tab of a shape and of a text box."""
    out = []
    for title, flag, rows in panes.PANES['shape.text']:
        if title == 'Alignment':
            rows = [*[r for r in rows if r[0] != 'List'], INDENT]
        elif title == 'Spacing':
            rows = _with(rows, {'Line Spacing': [LINES, MEASURE]})
            out += [(title, flag, rows), lists()]
            continue
        elif title == 'Text Box':
            rows = [*rows, ('Vertical Text', [('switch', 'Vertical Text', False)], [])]
        elif title == 'Font':
            rows = [*rows, ('Character Style', [('menu', 'Character Style', 'None')], [])]
        out.append((title, flag, rows))
    return [('Paragraph Style', '', [('Body', [('icon', 'Paragraph Styles', 'go-next', False)], ['Paragraph style'])]),
            *out]


# What a scene shows in place of a tab: its name, the tab, and its groups.
SHOWS = {
    'bullets': ('text.style', lambda: style_pane('Text Bullets')),
    'images': ('text.style', lambda: style_pane('Image Bullets')),
    'numbers': ('text.style', lambda: style_pane('Numbers')),
    'letters': ('text.style', lambda: style_pane(gradient=True, on=True)),
    'columns': ('text.layout', lambda: layout_pane(True)),
}
PANES = {'text.style': style_pane, 'text.layout': layout_pane, 'text.more': lambda: MORE, 'shape.text': box_text}
_shown = None


def pane(key, app):
    """The groups of a tab of the text, as the scene shows it. The text of
    a sheet and of a slide is that of a box."""
    if _shown and SHOWS[_shown][0] == key:
        return SHOWS[_shown][1]()
    if key == 'text.layout' and app != 'writer':
        return layout_pane(box=True)
    return PANES[key]() if key in PANES else None


def showing(name, build):
    """The window that `build` makes, with the tab of SHOWS in it."""
    def made(win):
        global _shown
        _shown = name
        try:
            build(win)
        finally:
            _shown = None
    return made


# ---------------------------------------------------------------- popovers


def _styles_list(title, tip, items, cid):
    """The list of the styles of a kind, each drawn as it looks, with + for
    a new one and the arrow of the menu of each."""
    head = hbox(label(title, 'heading', hexpand=True), icon_button('list-add', tip), spacing=6)
    lb = Gtk.ListBox(selection_mode=Gtk.SelectionMode.NONE)
    classes(lb, 'boxed-list')
    for n, (name, markup, mark) in enumerate(items):
        text = Gtk.Label(label=markup or name, use_markup=bool(markup), xalign=0, margin_top=9, margin_bottom=9)
        row = Adw.ActionRow()
        row.add_prefix(text)
        if mark:
            row.add_suffix(Gtk.Image(icon_name='object-select-symbolic'))
        if name != 'None':
            more = menu_button(icon='go-next', tip='Style Commands', cid=f'{cid}.{n}', arrow=False,
                               menu=menu_model(*STYLE_MENU))
            more.set_valign(Gtk.Align.CENTER)
            row.add_suffix(more)
        lb.append(row)
    pop = _pop(head, tag(lb, cid + '.list'))
    pop.get_child().set_size_request(280, -1)
    return pop


STYLE_MENU = (['Redefine from Selection', 'Clear Override'], ['Rename Style…', 'Delete Style…'],
              [('Shortcut', [['None'], ['Ctrl+1', 'Ctrl+2', 'Ctrl+3', 'Ctrl+4', 'Ctrl+5', 'Ctrl+6', 'Ctrl+7',
                                        'Ctrl+8']])])


def character_styles_popover():
    return _styles_list('Character Styles', 'New Style from Selection', [
        ('None', None, True), ('Emphasis', '<b>Emphasis</b>', False), ('Italic', '<i>Italic</i>', False),
        ('Link', '<span foreground="#1c71d8"><u>Link</u></span>', False),
        ('Red Bold', '<span foreground="#c01c28"><b>Red Bold</b></span>', False),
        ('Strikethrough', '<s>Strikethrough</s>', False), ('Underline', '<u>Underline</u>', False),
        ('White', '<span background="#5e5c64" foreground="#ffffff"> White </span>', False)],
        'character-styles')


def list_styles_popover():
    return _styles_list('List Styles', 'New Style from Selection', [
        ('None', None, False), ('Bullet', '•  Bullet*', True), ('Big Bullet', '<big><b>•</b></big>  Big Bullet', False),
        ('Dash', '–  Dash', False), ('Image', '◆  Image', False), ('Numbered', '1.  Numbered', False),
        ('Lettered', 'A.  Lettered', False), ('Harvard', 'I.  Harvard', False), ('Note Taking', '▸  Note Taking', False)],
        'list-styles')


def bullets_popover():
    """The ready characters. The field of the row takes any other."""
    chars = ['•', '◦', '▪', '▫', '■', '◆', '▸', '–', '✓', '★', '→', '❖']
    return _pop(label('Ready Bullets', 'heading'), _grid([label(c, 'title-3', xalign=0.5) for c in chars], 6))


# The shapes of the ready pictures of a bullet, drawn by Desk: the corners
# of each, from -1 to 1, or the name of what is not a polygon.
_star = [(r * math.sin(i * math.pi / 5), -r * math.cos(i * math.pi / 5))
         for i in range(10) for r in [1.2 if i % 2 == 0 else 0.5]]
BULLETS = ['ball', 'check', _star, [(0, -1.2), (1.2, 0), (0, 1.2), (-1.2, 0)], [(-0.8, -1), (1.1, 0), (-0.8, 1)],
           [(-1.1, -0.4), (0.1, -0.4), (0.1, -1), (1.1, 0), (0.1, 1), (0.1, 0.4), (-1.1, 0.4)], 'ring',
           [(math.cos(i * math.pi / 3), math.sin(i * math.pi / 3)) for i in range(6)],
           [(-0.35, -1), (0.35, -1), (0.35, -0.35), (1, -0.35), (1, 0.35), (0.35, 0.35), (0.35, 1), (-0.35, 1),
            (-0.35, 0.35), (-1, 0.35), (-1, -0.35), (-0.35, -0.35)], 'pin']
_COLORS = [(0.21, 0.52, 0.89), (0.18, 0.76, 0.49), (0.9, 0.38, 0), (0.57, 0.25, 0.67), (0.88, 0.11, 0.14),
           (0.37, 0.36, 0.39)]


def _bullet(cr, w, h, n):
    """The ready picture `n` of a bullet: each shape in each color."""
    shape, r = BULLETS[n // 6], min(w, h) * 0.32
    cr.translate(w / 2, h / 2)
    cr.scale(r, r)
    cr.set_source_rgb(*_COLORS[n % 6])
    if isinstance(shape, list):
        for x, y in shape:
            cr.line_to(x, y)
        cr.fill()
    elif shape == 'check':
        cr.rectangle(-1, -1, 2, 2)
        cr.fill()
        cr.set_source_rgb(1, 1, 1)
        cr.set_line_width(0.3)
        for x, y in ((-0.5, 0), (-0.1, 0.45), (0.6, -0.5)):
            cr.line_to(x, y)
        cr.stroke()
    elif shape == 'ring':
        cr.set_line_width(0.45)
        cr.arc(0, 0, 0.8, 0, 2 * math.pi)
        cr.stroke()
    else:
        cr.arc(0, 0, 1, 0, 2 * math.pi)
        cr.fill()
        cr.set_source_rgba(1, 1, 1, 0.45 if shape == 'ball' else 1)
        cr.arc(*((-0.3, -0.3) if shape == 'ball' else (0, 0)), 0.35, 0, 2 * math.pi)
        cr.fill()


def images_popover():
    """The ready pictures of a bullet, sixty as Pages has, and a file."""
    samples = [drawing(24, 24, lambda cr, w, h, n=n: _bullet(cr, w, h, n)) for n in range(60)]
    return _pop(label('Ready Images', 'heading'), _grid(samples, 6, 4),
                classes(Gtk.Button(label='Choose Image…'), 'flat'))


# The menus of the text, with what the survey adds to them.
CONTEXT_MENU = (['Change Back to “recieve”', 'Never Correct “recieve”'],
                ['Cut', 'Copy', 'Paste', 'Paste and Match Style'], ['Copy Style', 'Paste Style'],
                ['Look Up', 'Phonetic Guide…', 'Never Hyphenate'],
                ['Add Link…', 'Add Bookmark', 'Add Comment'],
                [('Font', [['Bold', 'Italic', 'Underline'], ['Bigger', 'Smaller']]),
                 ('Character Spacing', [['Tighten', 'Loosen', 'Use None']]),
                 ('Baseline', [['Use Default', 'Superscript', 'Subscript'], ['Raise', 'Lower']]),
                 ('Transformations', [['Make Upper Case', 'Make Lower Case', 'Capitalize'],
                                      ['Rotate to Horizontal', 'Make Characters Full Width',
                                       'Make Characters Half Width']])])


def phonetic_popover(win):
    """The phonetic guide on the word selected: the first suggestion is on
    the word at once, and another one or a text of one's own takes its place."""
    lb = Gtk.ListBox(selection_mode=Gtk.SelectionMode.NONE)
    classes(lb, 'boxed-list')
    for n, (text, kind) in enumerate((('とうきょう', 'Hiragana'), ('トウキョウ', 'Katakana'), ('tōkyō', 'Romaji'),
                                      ('ㄉㄨㄥ ㄐㄧㄥ', 'Zhuyin'))):
        lb.append(action_row(text, subtitle=kind,
                             suffix=Gtk.Image(icon_name='object-select-symbolic') if n == 0 else None))
    entry = Gtk.Entry(text='とうきょう', hexpand=True)
    pop = _pop(label('Phonetic Guide', 'heading'), entry, lb, classes(Gtk.Button(label='Remove Phonetic Guide'), 'flat'))
    pop.get_child().set_size_request(260, -1)
    _point(pop, win, 520, 330)


def _point(pop, win, x, y):
    pop.set_parent(win.get_content())
    r = kit.Gdk.Rectangle()
    r.x, r.y, r.width, r.height = x, y, 40, 14
    pop.set_pointing_to(r)
    pop.popup()


def open_row(cid):
    """Opens the popover of a row of the pane."""
    return lambda _win: kit.find(cid).popup()


def _dialog(win, title, body, cid, height):
    d = Adw.Dialog(title=title, content_width=460, content_height=height)
    view = Adw.ToolbarView(content=body)
    bar = Adw.HeaderBar(show_end_title_buttons=False, show_start_title_buttons=False)
    bar.pack_start(Gtk.Button(label='Cancel'))
    bar.pack_end(classes(Gtk.Button(label='Done'), 'suggested-action'))
    view.add_top_bar(bar)
    d.set_child(view)
    tag(d, cid)
    d.present(win)


def language_dialog(win):
    """Language & Region: the language, and the regions of that language
    before those of the continents."""
    regions = Gtk.ListBox(selection_mode=Gtk.SelectionMode.NONE)
    classes(regions, 'boxed-list')
    for n, name in enumerate(('Brazil', 'Portugal', 'Angola', 'Mozambique')):
        regions.append(action_row(name, suffix=Gtk.Image(icon_name='object-select-symbolic') if n == 0 else None))
    others = Gtk.ListBox(selection_mode=Gtk.SelectionMode.NONE)
    classes(others, 'boxed-list')
    for name in ('Africa', 'Americas', 'Asia', 'Europe', 'Oceania'):
        others.append(expander_row(name, action_row('…')))
    body = vbox(group(None, combo_row('Language', ['Portuguese', 'System', 'Arabic', 'Chinese (Simplified)']),
                      action_row('Example', subtitle='24 de dezembro de 2026, 1.234,56', prop=True)),
                label('Regions of Portuguese', 'heading'), regions, label('Other Regions', 'heading'), others,
                spacing=12, margin_top=12, margin_bottom=20, margin_start=16, margin_end=16)
    sw = Gtk.ScrolledWindow(child=body, hscrollbar_policy=Gtk.PolicyType.NEVER, propagate_natural_height=True)
    _dialog(win, 'Language & Region', sw, 'dialog.language', height=760)


def spelling_page():
    """The page Spelling and Grammar of the sidebar, with the menu of the
    language to check by, and Guess for a word typed in the field."""
    guesses = Gtk.ListBox(selection_mode=Gtk.SelectionMode.NONE)
    classes(guesses, 'boxed-list')
    for n, word in enumerate(('receive', 'relieve', 'deceive')):
        guesses.append(action_row(word, suffix=Gtk.Image(icon_name='object-select-symbolic') if n == 0 else None))
    grid = Gtk.Grid(column_spacing=6, row_spacing=6, column_homogeneous=True)
    for n, name in enumerate(('Change', 'Find Next', 'Guess', 'Ignore', 'Learn', 'Forget')):
        button = Gtk.Button(label=name)
        if n == 0:
            classes(button, 'suggested-action')
        grid.attach(button, n % 2, n // 2, 1, 1)
    return vbox(label('“recieve” is not in the dictionary', wrap=True, max_width_chars=20, xalign=0),
                Gtk.Entry(text='receive'), guesses, grid,
                group(None, combo_row('Language', ['Automatic', 'English (US)', 'Portuguese (Brazil)']),
                      switch_row('Check Grammar', True)),
                spacing=12, margin_top=12, margin_bottom=12, margin_start=10, margin_end=10)


QUOTES = {'Double Quotes': ['“abc”', '„abc“', '„abc”', '”abc”', '«abc»', '»abc«', '「abc」', '『abc』'],
          'Single Quotes': ['‘abc’', '‚abc‘', '‚abc’', '’abc’', '‹abc›', '›abc‹', '「abc」', '『abc』']}


def formatting_rows():
    """The Formatting group of the Auto-Correction page of the Settings."""
    return [switch_row('Use smart quotes', True), switch_row('Use smart dashes', True),
            *[combo_row(name, items) for name, items in QUOTES.items()],
            switch_row('Automatically detect lists', True), switch_row('Make links of web pages and emails', True),
            switch_row('Make links of phone numbers'), switch_row('Apply link style', True),
            switch_row('Superscript numerical suffixes')]


# The scenes of phase C3: the number, the name, the title, the tab, and
# what the tab shows or what opens over the window.
SCENES = [
    (400, 'format-text-bullets', 'text with bullets', 'style', 'bullets'),
    (401, 'format-text-image-bullets', 'text with image bullets', 'style', 'images'),
    (402, 'format-text-numbers', 'text with numbers', 'style', 'numbers'),
    (403, 'format-text-letters', 'letters with a gradient and an outline', 'style', 'letters'),
    (404, 'format-text-columns', 'columns of different widths, and a border', 'layout', 'columns'),
]
OPENS = [
    (410, 'popover-list-styles', 'list styles', 'bullets', 'insp.list-styles'),
    (411, 'popover-character-styles', 'character styles', None, 'insp.character-styles'),
    (412, 'popover-bullets', 'ready bullets', 'bullets', 'insp.bullets'),
    (413, 'popover-bullet-images', 'ready images of a bullet', 'images', 'insp.bullet-images'),
]
OVER = [
    (414, 'popover-phonetic-guide', 'phonetic guide', phonetic_popover, (1280, 720)),
    (416, 'dialog-language-region', 'Language & Region', language_dialog, (1280, 900)),
]
