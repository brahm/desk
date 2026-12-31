# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""The panes of the tables and of their cells that phase C4 builds (B-271).

panes.py holds the controls the apps had on 17 December 2026. This page
holds what the surveys of Pages, Numbers and Keynote 16.0 ask for besides
them (B-122, B-137, B-297, B-323, B-324): the headers that freeze, the
outline and the gridlines, the size of the rows and columns, the controls
of each data format, the borders, the rules of the conditional
highlighting, the text of a cell, the custom formats, and the bars, the
menus and the formula editor on the table itself. plan.py draws them in
the three apps.

A pane is a list of groups, in the form of panes.PANES, and a row may also
be a function that builds its widget. The styles of the tables drawn here
are of Desk, not of iWork (D-011).
"""
import math

import gi

gi.require_version('Gtk', '4.0')
gi.require_version('Adw', '1')
from gi.repository import Adw, Gtk  # noqa: E402

import canvas
import kit
import objects
import texts
from kit import (action_row, button_row, classes, combo_row, dropdown, expand, expander_row, group, hbox,
                 icon_button, label, menu_button, menu_model, spin_row, swatch, tag, text_button, toggle_group, vbox)
from objects import _pop, drawing

# ---------------------------------------------------------------- controls


def spin(name, unit, value, digits=0):
    return (name, [('spin', name, unit, value, digits)], [])


def switch(name, on=False, *free):
    return (name, [('switch', name, on)], list(free))


def combo(name, value):
    return (name, [('combo', name, value)], [])


def _lines(name, on, lines, size=18):
    """A button that turns some lines of a table on, drawn on a small table.
    A line is `h` or `v` with its place, 0, 1 or 2."""
    def draw(cr, w, h):
        a, step = 2.5, (w - 5) / 2
        def line(kind, n):
            p = a + n * step
            cr.move_to(*((a, p) if kind == 'h' else (p, a)))
            cr.line_to(*((w - a, p) if kind == 'h' else (p, h - a)))
        cr.set_source_rgba(0.5, 0.5, 0.5, 0.45)
        cr.set_line_width(1)
        for kind in 'hv':
            for n in range(3):
                line(kind, n)
        cr.stroke()
        c = button.get_color()
        cr.set_source_rgba(c.red, c.green, c.blue, c.alpha)
        cr.set_line_width(2.4)
        for kind, n in lines:
            line(kind, n)
        cr.stroke()
    button = Gtk.ToggleButton(active=on, tooltip_text=name, valign=Gtk.Align.CENTER)
    button.set_child(drawing(size, size, draw))
    return button


EDGES = [('h', 0), ('h', 2), ('v', 0), ('v', 2)]
INNER = [('h', 1), ('v', 1)]
BORDERS = [('All Borders', EDGES + INNER), ('Inside Borders', INNER), ('Outside Borders', EDGES),
           ('Left Border', [('v', 0)]), ('Vertical Inside Borders', [('v', 1)]), ('Right Border', [('v', 2)]),
           ('Top Border', [('h', 0)]), ('Horizontal Inside Borders', [('h', 1)]), ('Bottom Border', [('h', 2)])]


def sides_row():
    """The nine choices of which borders the rows below change."""
    grid = Gtk.Grid(row_spacing=4, column_spacing=4, margin_top=8, margin_bottom=8)
    for n, (name, lines) in enumerate(BORDERS):
        grid.attach(_lines(name, n == 2, lines), n % 3, n // 3, 1, 1)
    return action_row('Sides', suffix=grid)


def gridlines(name, *buttons):
    return lambda: action_row(name, suffix=hbox(*[_lines(*b) for b in buttons], spacing=2))


def fitted(name, value):
    """A size with the button that fits it to what the cells hold."""
    def build():
        row = spin_row(name, value, 0, 1000, 0.1, 2, subtitle='cm')
        fit = text_button('Fit', 'Fit to the content')
        fit.set_valign(Gtk.Align.CENTER)
        row.add_suffix(fit)
        return row
    return build


def stepped(name, value):
    """The size of all the text of the table, smaller or larger by steps."""
    return spin(name, 'pt', value)


SCHEMES = ['#3d5373', '#5e5c64', '#1c71d8', '#26a269', '#e66100', '#c01c28']


def _style(color, plain=False):
    """A sample of a table style: its header, its body and its lines."""
    rgb = [int(color[i:i + 2], 16) / 255 for i in (1, 3, 5)]

    def draw(cr, w, h):
        rows, columns = 4, 3
        rh, cw = h / rows, w / columns
        cr.set_source_rgb(1, 1, 1)
        cr.paint()
        cr.set_source_rgba(*rgb, 0.18 if plain else 1)
        cr.rectangle(0, 0, w, rh)
        cr.fill()
        cr.set_source_rgba(*rgb, 0.12)
        cr.rectangle(0, rh, cw, h - rh)
        cr.fill()
        cr.set_source_rgba(*rgb, 0.55)
        cr.set_line_width(0.8)
        for n in range(rows + 1):
            y = min(max(n * rh, 0.5), h - 0.5)
            cr.move_to(0, y)
            cr.line_to(w, y)
        for n in range(columns + 1):
            x = min(max(n * cw, 0.5), w - 0.5)
            cr.move_to(x, 0)
            cr.line_to(x, h)
        cr.stroke()
    return drawing(48, 34, draw)


# What the popover of the Table button puts on the page, in every style: the
# header rows, the header columns, the footer rows and whether the first column
# has checkboxes.
KINDS = [('Headers', 1, 1, 0, False), ('Basic', 1, 0, 0, False), ('Plain', 0, 0, 0, False),
         ('Sums', 1, 1, 1, False), ('Checklist', 1, 0, 0, True), ('Sums Checklist', 1, 0, 1, True)]


def _kind(color, kind):
    """A sample of a new table of a kind, in a style."""
    name, top, left, foot, boxes = kind
    rgb = [int(color[i:i + 2], 16) / 255 for i in (1, 3, 5)]

    def draw(cr, w, h):
        rows, columns = 5, 4
        rh, narrow = h / rows, 0.6 if boxes else 1
        cw = w / (columns - 1 + narrow)
        edges = [0] + [(narrow + n) * cw for n in range(columns)]
        cr.set_source_rgb(1, 1, 1)
        cr.paint()
        if left:
            cr.set_source_rgba(*rgb, 0.12)
            cr.rectangle(0, 0, cw, h)
            cr.fill()
        cr.set_source_rgba(*rgb, 1)
        cr.rectangle(0, 0, w, rh * top)
        cr.fill()
        cr.set_source_rgba(*rgb, 0.3)
        cr.rectangle(0, h - rh * foot, w, rh * foot)
        cr.fill()
        cr.set_source_rgba(*rgb, 0.55)
        cr.set_line_width(0.8)
        for n in range(rows + 1):
            y = min(max(n * rh, 0.5), h - 0.5)
            cr.move_to(0, y)
            cr.line_to(w, y)
        for x in edges:
            cr.move_to(min(max(x, 0.5), w - 0.5), 0)
            cr.line_to(min(max(x, 0.5), w - 0.5), h)
        cr.stroke()
        for n in range(top, rows - foot) if boxes else ():
            side = 5
            x, y = edges[1] / 2 - side / 2, (n + 0.5) * rh - side / 2
            cr.set_source_rgba(*rgb, 1)
            cr.set_line_width(1)
            cr.rectangle(x, y, side, side)
            cr.fill() if n % 2 else cr.stroke()
    area = drawing(74, 52, draw)
    area.set_tooltip_text(name)
    return area


def table_popover(app):
    """The kinds of a new table, in a page for each style."""
    kinds = KINDS if app == 'tables' else KINDS[:4]
    pages = Adw.Carousel(spacing=12)
    for color in SCHEMES:
        pages.append(objects._grid([_kind(color, kind) for kind in kinds], 3 if app == 'tables' else 2))
    box = vbox(pages, Adw.CarouselIndicatorDots(carousel=pages), spacing=6, margin_top=12, margin_bottom=6,
               margin_start=12, margin_end=12)
    return Gtk.Popover(child=box)


def style_pages():
    """The twelve styles in two pages of six, as those of the objects."""
    pages = Adw.Carousel(spacing=12)
    for plain in (False, True):
        pages.append(objects._grid([_style(c, plain) for c in SCHEMES], 3))
    return vbox(pages, Adw.CarouselIndicatorDots(carousel=pages), spacing=2, halign=Gtk.Align.CENTER)


def style_row():
    button = menu_button(icon='view-more', tip='Style Commands', cid='insp.table-style', menu=menu_model(*STYLE_MENU))
    return action_row('Headers (default)', suffix=button)


STYLE_MENU = (['Copy Style', 'Paste Style'], ['Clear Overrides and Apply Style', 'Redefine Style from Selection'],
              ['Create Style', 'Create Style from Image…'], ['Rename Style…', 'Delete Style'])

# ------------------------------------------------------------------- panes


def table_pane():
    """The Table tab. What Numbers alone has, the headers that freeze and the
    column that Tab adds, is drawn in Desk Tables alone."""
    return [
        ('Table Styles', '', [style_row, style_pages]),
        ('Table', '', [('Name', [('entry', 'Name', '')], []), switch('Title'), switch('Caption')]),
        ('Headers and Footer', '', [
            spin('Header Rows', '', 1), *freeze('Freeze Header Rows'), spin('Header Columns', '', 1),
            *freeze('Freeze Header Columns'), spin('Footer Rows', '', 0),
            switch('Repeat Header Rows on Each Page', True)]),
        ('Rows and Columns', '', [
            spin('Rows', '', 8), spin('Columns', '', 6), fitted('Row Height', 0.64), fitted('Column Width', 2.54),
            switch('Resize Rows to Fit Cell Contents', True),
            lambda: action_row('Cells', suffix=[text_button('Merge', 'Merge Cells'),
                                                text_button('Unmerge', 'Unmerge Cells')]),
            ('Sort', [('icon', 'Sort Ascending', 'view-sort-ascending', False),
                      ('icon', 'Sort Descending', 'view-sort-descending', False)], [])]),
        ('Appearance', '', [
            stepped('Table Font Size', 10), combo('Outline', 'Solid'),
            ('Outline Color', [('icon', 'Outline Color', 'color', False)], []), spin('Outline Width', 'pt', 1, 2),
            switch('Outline Table Title'),
            gridlines('Body Gridlines', ('Horizontal Gridlines', True, [('h', 1)]),
                      ('Vertical Gridlines', True, [('v', 1)])),
            gridlines('Header Gridlines', ('Vertical Gridlines of the Header Rows', False, [('v', 1)]),
                      ('Horizontal Gridlines of the Header Columns', True, [('h', 1)])),
            gridlines('Footer Gridlines', ('Vertical Gridlines of the Footer Rows', False, [('v', 1)])),
            switch('Alternating Row Color', True),
            ('Alternate Color', [('icon', 'Alternate Color', 'color', False)], []), switch('Right to Left')]),
        ('Typing', '', [switch('Return Moves to Next Cell', True), switch('Suggest Values of the Column', True),
                        (*combo('Tab in the Last Cell', 'Adds a Column'), 'tables'),
                        (*combo('Tab in the Last Cell', 'Adds a Row'), 'others')]),
    ]


def freeze(name):
    return [(*switch(name), 'tables')]


NEGATIVE = combo('Negative Numbers', '−100')
NUMBER = [spin('Decimals', '', 2), NEGATIVE, switch('Thousands Separator', True)]


def items_row():
    """The items of a pop-up menu, dragged to change their order."""
    rows = []
    for name in ('To do', 'Under way', 'Done'):
        row = action_row(name, suffix=icon_button('user-trash', 'Delete Item'))
        row.add_prefix(Gtk.Image(icon_name='list-drag-handle-symbolic'))
        rows.append(row)
    return [*rows, button_row('Add Item', 'list-add')]


# The rows of each format, after its name.
FORMATS = {
    'Automatic': [],
    'Number': NUMBER,
    'Currency': [combo('Currency', 'Euro (€)'), *NUMBER, switch('Accounting Style')],
    'Percentage': NUMBER,
    'Fraction': [combo('Accuracy', 'Up to 2 Digits (23/40)')],
    'Numeral System': [spin('Base', '', 2), spin('Places', '', 8), combo('Negative Numbers', 'Two’s Complement')],
    'Scientific': [spin('Decimals', '', 2)],
    'Date & Time': [combo('Date', '5 January 2027'), combo('Time', '19:08')],
    'Duration': [combo('Units', 'Custom'), combo('Largest Unit', 'Hours'), combo('Smallest Unit', 'Minutes'),
                 combo('Style', '0h 0m')],
    'Slider': [spin('Minimum', '', 1), spin('Maximum', '', 100), spin('Increment', '', 1),
               combo('Position', 'Below'), combo('Display As', 'Number'), *NUMBER],
    'Pop-Up Menu': [items_row, combo('Start With', 'First Item')],
}


def cell_pane(kind='Automatic', rules=False):
    """The Cell tab, with the controls of the format of the cell."""
    return [
        ('Data Format', '', [combo('Data Format', kind), *FORMATS[kind],
                             ('Custom Formats', [('icon', 'Create Custom Format…', 'list-add', False)], [])]),
        ('Fill', '', objects.FILL),
        ('Border', '', [sides_row, objects.ready('Border Style', ['Solid', 'Dashed', 'Dotted', 'No Border'],
                                                 'Border Styles', 'insp.border-styles'),
                        ('Border Color', [('icon', 'Border Color', 'color', False)], []),
                        spin('Border Width', 'pt', 1, 2)]),
        ('Conditional Highlighting', '', rule_rows(rules)),
    ]


RULES = [('greater than', '1,000', 'Red Fill', '#f66151'), ('between', '200 and 400', 'Green Text', '#26a269')]


def rule_rows(shown):
    """The rules of the cells in their order: the first that holds sets the
    look. Each opens to its values and its style."""
    rows = []
    for n, (test, value, look, color) in enumerate(RULES if shown else []):
        first = n == 0
        def build(test=test, value=value, look=look, color=color, first=first):
            entry = Adw.EntryRow(title='Value', text='1,000')
            entry.add_suffix(icon_button('desk-table', 'Use the Value of a Cell'))
            row = expander_row(f'Number {test}', combo_row('Test', [test]), entry,
                               combo_row('Style', [look]), subtitle=value, expanded=first)
            row.add_prefix(Gtk.Image(icon_name='list-drag-handle-symbolic'))
            row.add_suffix(swatch(color, tip=look))
            row.add_suffix(icon_button('user-trash', 'Delete Rule', valign=Gtk.Align.CENTER))
            return row
        rows.append(build)

    def add():
        return action_row('Add Rule', suffix=[
            menu_button(icon='list-add', tip='Add Rule', cid='insp.rules', popover=rules_popover()),
            menu_button(icon='view-more', tip='Rule Commands', cid='insp.rule-menu', menu=menu_model(
                ['Select Cells with Matching Rules', 'Clear All Rules']))])
    return [*rows, add]


def text_pane():
    """The Text tab of a cell: that of a text box, with the automatic
    alignment, the wrap, and the layout of the paragraph."""
    out = []
    for title, flag, rows in texts.box_text():
        if title == 'Alignment':
            rows = [automatic_row, ('Vertical', [('toggle', 'Top', 'desk-valign-top', True),
                                                 ('toggle', 'Middle', 'desk-valign-middle', False),
                                                 ('toggle', 'Bottom', 'desk-valign-bottom', False)], []),
                    texts.INDENT, switch('Wrap Text in Cell', True)]
        if title == 'Font':
            rows = [*rows[:-1], ('Advanced Options', [('button', 'Advanced Options', 'Advanced Options')], []), rows[-1]]
        if title == 'Text Box':
            rows = [spin('Inside Margin', 'cm', 0.14, 2)]
            title = 'Layout'
        out.append((title, flag, rows))
    return out + [g for g in texts.layout_pane() if g[0] in ('Indents', 'Tab Stops', 'Background and Borders')]


def automatic_row():
    kinds = [('format-justify-left', 'Align Left'), ('format-justify-center', 'Center'),
             ('format-justify-right', 'Align Right'), ('format-justify-fill', 'Justify'),
             ('desk-align-auto', 'Automatic: text left and numbers right')]
    return action_row('Horizontal', suffix=hbox(
        *[icon_button(icon, tip, toggle=True, active=n == 4) for n, (icon, tip) in enumerate(kinds)], spacing=2))


SHOWS = {
    **{name: ('table.cell', lambda kind=kind: cell_pane(kind)) for name, kind in (
        ('number', 'Number'), ('currency', 'Currency'), ('fraction', 'Fraction'), ('numeral', 'Numeral System'),
        ('date', 'Date & Time'), ('duration', 'Duration'), ('slider', 'Slider'), ('pop-up', 'Pop-Up Menu'))},
    'rules': ('table.cell', lambda: cell_pane('Number', True)),
}
PANES = {'table.table': table_pane, 'table.cell': cell_pane, 'table.text': text_pane}
_shown = None


def pane(key):
    """The groups of a tab of a table, as the scene shows it."""
    if _shown and SHOWS[_shown][0] == key:
        return SHOWS[_shown][1]()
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

TESTS = {
    'Number': ['equal to', 'not equal to', 'greater than', 'greater than or equal to', 'less than',
               'less than or equal to', 'is positive', 'is negative', 'between', 'not between'],
    'Text': [], 'Date': [], 'Duration': [], 'Cell': [],
}


def rules_popover():
    """The tests of a new rule, by the kind of value they look at."""
    kinds = toggle_group([(k, k, None, None) for k in TESTS], 0, None, 'round')
    lb = Gtk.ListBox(selection_mode=Gtk.SelectionMode.NONE)
    classes(lb, 'boxed-list')
    for test in TESTS['Number']:
        lb.append(action_row(test, arrow=False))
    return _pop(label('Choose a Rule', 'heading'), kinds, lb)


def border_popover():
    """The ready borders: those used last, those of the table style, the
    default and none."""
    def line(width, dash, color=(0.2, 0.2, 0.2)):
        def draw(cr, w, h):
            cr.set_source_rgb(*color)
            cr.set_line_width(width)
            cr.set_dash(dash)
            cr.move_to(4, h / 2)
            cr.line_to(w - 4, h / 2)
            cr.stroke()
        return drawing(56, 20, draw)
    recent = [line(1, []), line(2, []), line(1, [4, 3]), line(1, [1, 2])]
    table = [line(w, [], c) for c in ((0.24, 0.33, 0.45), (0.78, 0.8, 0.83)) for w in (0.5, 1, 2)]
    return _pop(label('Recent', 'heading'), objects._grid(recent, 4), label('Table Style', 'heading'),
                objects._grid(table, 4), classes(Gtk.Button(label='Default Style'), 'flat'),
                classes(Gtk.Button(label='No Border'), 'flat'))


objects.POPOVERS['insp.border-styles'] = border_popover

DATA_FORMATS = (['Automatic'], ['Number', 'Currency', 'Percentage', 'Fraction', 'Numeral System', 'Scientific', 'Text',
                                'Date & Time', 'Duration'],
                ['Checkbox', 'Star Rating', 'Slider', 'Stepper', 'Pop-Up Menu'],
                [{'title': 'Custom Formats'}, 'Custom Format 1'], ['Create Custom Format…', 'Edit Custom Format…'])

# ------------------------------------------------------------ custom format


def _token(text, n=0, arrow=True):
    """A piece of a format, whose arrow opens its menu."""
    b = menu_button(text=text, menu=menu_model(*TOKEN_MENU), arrow=arrow, cid=f'format.token.{n}')
    classes(b, 'pill', 'suggested-action')
    return b


TOKEN_MENU = (['Hide Separator'], ['Show Zeros for Unused Digits', 'Use Spaces for Unused Digits'],
              ['Add Digit', 'Remove Digit', ('Number of Digits', [['1', '2', '3', '4', '5', '6']])])
PIECES = {
    'Number': (['#,###', '.##'], '1,234.00', ['Integers', 'Decimals', 'Scale', 'Currency', 'Space']),
    'Date & Time': (['5', 'January', '2014'], '5 January 2014', [
        'Day of Week', 'Month', 'Day of Month', 'Year', 'Era', 'Day of Year', 'Week of Year', 'Week of Month',
        'Day of Week in Month', 'Hour', 'Minute', 'Second', 'AM/PM', 'Milliseconds']),
    'Text': (['Cell Text'], 'Sample Text', ['Cell Text']),
}


def _format_field(tokens, sample, first=0):
    """The field of a format: its pieces with free text between them, and
    how a value looks in it."""
    box = hbox(*[_token(t, first + n) for n, t in enumerate(tokens)], expand(),
               label(sample, 'numeric', 'dimmed'), spacing=4, margin_top=8, margin_bottom=8, margin_start=10,
               margin_end=10)
    frame = classes(Gtk.ListBox(selection_mode=Gtk.SelectionMode.NONE), 'boxed-list')
    frame.append(Gtk.ListBoxRow(child=box, activatable=False))
    return frame


def custom_format(kind, rule=False, token=False):
    def after(win):
        tokens, sample, pieces = PIECES[kind]
        flow = Gtk.FlowBox(selection_mode=Gtk.SelectionMode.NONE, column_spacing=6, row_spacing=6,
                           max_children_per_line=4, homogeneous=False)
        for piece in pieces:
            flow.append(classes(Gtk.Button(label=piece), 'pill'))
        rows = [group(None, Adw.EntryRow(title='Name', text='Custom Format 1'),
                      combo_row('Type', [kind, 'Number', 'Date & Time', 'Text']))]
        if rule:
            test = group('Rule 1', combo_row('When the Value Is', ['less than']), Adw.EntryRow(title='Value', text='0'),
                         suffix=icon_button('user-trash', 'Delete Rule'))
            rows += [test, _format_field(['#,###'], '1,234', 10), label('When no rule holds', 'heading')]
        rows += [_format_field(tokens, sample), label('Drag a piece to the format, or type in it', 'dimmed'), flow]
        if kind == 'Number':
            rows.append(classes(Gtk.Button(label='Add Rule', halign=Gtk.Align.START), 'flat'))
        if kind == 'Text':
            rows.append(group(None, kit.switch_row('Include cell text in the format', True)))
        body = vbox(*rows, spacing=12, margin_top=12, margin_bottom=20, margin_start=16, margin_end=16)
        texts._dialog(win, 'Create Custom Format', body, 'dialog.custom-format',
                      height={'Number': 640, 'Text': 400}.get(kind, 560))
        if token:
            kit.find('format.token.0').popup()
    return after


# ------------------------------------------------------- on the table itself

COLUMN_MENU = [['Cut', 'Copy', 'Paste', 'Paste and Match Style', 'Clear'],
               ['Add Column Before', 'Add Column After', 'Delete Column', 'Hide Column'],
               ['Fit Width to Content', 'Wrap Text', 'Freeze Header Columns'],
               ['Sort Ascending', 'Sort Descending', 'Show Sort Options'],
               ['Quick Filter…', 'Show Filter Options'], ['Add Category for “Total”', 'Show Category Options']]
ROW_MENU = [['Cut', 'Copy', 'Paste', 'Paste and Match Style', 'Clear'],
            ['Add Row Above', 'Add Row Below', 'Delete Row', 'Hide Row'],
            ['Fit Height to Content', 'Wrap Text', 'Freeze Header Rows'],
            ['Show Sort Options', 'Show Filter Options'], ['Create Group for Row', 'Show Category Options']]
TABLE_MENU = [['Cut', 'Copy', 'Paste', 'Paste and Match Style', 'Clear', 'Delete'],
              ['Distribute Rows Evenly', 'Distribute Columns Evenly', 'Unhide All Rows', 'Unhide All Columns'],
              ['Freeze Header Rows', 'Freeze Header Columns'],
              ['Show Sort Options', 'Show Filter Options', 'Show Category Options', 'Create Pivot Table'],
              ['Copy Style', 'Paste Style', 'Convert Table to Text'], ['Lock', 'Bring to Front', 'Send to Back']]
MENUS = {'column': COLUMN_MENU, 'row': ROW_MENU, 'table': TABLE_MENU}


CATEGORIES = ['All', 'Recent', 'Date and Time', 'Duration', 'Engineering', 'Financial', 'Logical and Information',
              'Numeric', 'Reference', 'Statistical', 'Text', 'Trigonometric']
NUMERIC = ['INT', 'MOD', 'PRODUCT', 'RAND', 'ROUND', 'SIGN', 'SQRT', 'SUM', 'SUMIF', 'TRUNC']


def _knob(cr, x, y, r, mark):
    """A round button on the edge of the table, with its mark."""
    cr.set_source_rgb(0.90, 0.91, 0.93)
    cr.arc(x, y, r, 0, 2 * math.pi)
    cr.fill()
    cr.set_source_rgb(0.3, 0.3, 0.3)
    cr.set_line_width(1.4)
    if mark == 'move':
        cr.arc(x, y, r * 0.45, 0, 2 * math.pi)
    for dx, dy in {'columns': ((1, 0),), 'rows': ((0, 1),), 'both': ((0.7, 0.7),)}.get(mark, ()):
        cr.move_to(x - dx * r * 0.5, y - dy * r * 0.5)
        cr.line_to(x + dx * r * 0.5, y + dy * r * 0.5)
        for side in (-1, 1):        # the two bars at right angles to the drag
            cx, cy = x + side * dx * r * 0.5, y + side * dy * r * 0.5
            cr.move_to(cx - dy * r * 0.35, cy - dx * r * 0.35)
            cr.line_to(cx + dy * r * 0.35, cy + dx * r * 0.35)
    cr.stroke()


def draw_marks(cr, x, y, w, h, cell):
    """What a table shows while its cells are selected: the button that
    selects and moves it, those that add rows and columns by a drag, the
    corners that extend the selection, and the handle that fills the cells
    beside it."""
    _knob(cr, x - 14, y - 11, 9, 'move')
    _knob(cr, x + w + 13, y - 11, 9, 'columns')
    _knob(cr, x - 14, y + h + 13, 9, 'rows')
    _knob(cr, x + w + 13, y + h + 13, 9, 'both')
    cx, cy, cw, ch = cell
    cr.set_line_width(1.5)
    for px, py, color in ((cx, cy, (1, 1, 1)), (cx + cw, cy + ch, (1, 1, 1)), (cx + cw / 2, cy + ch, (0.96, 0.76, 0.07))):
        cr.arc(px, py, 4.5, 0, 2 * math.pi)
        cr.set_source_rgb(*color)
        cr.fill_preserve()
        cr.set_source_rgb(*canvas.ACCENT)
        cr.stroke()


def draw_table(cr, x, y, w, h):
    """A table on a page or on a slide, with its bars and one cell selected."""
    columns, rows = 4, 5
    cw, rh = w / columns, h / rows
    cr.set_source_rgb(1, 1, 1)
    cr.rectangle(x, y, w, h)
    cr.fill()
    cr.set_source_rgb(0.90, 0.91, 0.93)
    cr.rectangle(x, y - 20, w, 18)
    cr.rectangle(x - 24, y, 22, h)
    cr.fill()
    cr.set_source_rgba(*canvas.ACCENT, 0.28)
    cr.rectangle(x + 2 * cw, y - 20, cw, 18)
    cr.rectangle(x - 24, y + 2 * rh, 22, rh)
    cr.fill()
    cr.set_source_rgb(0.25, 0.33, 0.45)
    cr.rectangle(x, y, w, rh)
    cr.fill()
    cr.set_source_rgb(0.93, 0.94, 0.96)
    cr.rectangle(x, y + rh, cw, h - rh)
    cr.fill()
    cr.set_source_rgb(0.78, 0.8, 0.83)
    cr.set_line_width(0.8)
    for n in range(rows + 1):
        cr.move_to(x, y + n * rh)
        cr.line_to(x + w, y + n * rh)
    for n in range(columns + 1):
        cr.move_to(x + n * cw, y)
        cr.line_to(x + n * cw, y + h)
    cr.stroke()
    for n in range(columns):
        canvas._text(cr, x + n * cw + cw / 2 - 4, y - 18.5, 'ABCD'[n], canvas.SANS, 8, color=(0.3, 0.3, 0.3))
    for n in range(rows):
        canvas._text(cr, x - 16, y + n * rh + rh / 2 - 7, str(n + 1), canvas.SANS, 8, color=(0.3, 0.3, 0.3))
    cell = (x + 2 * cw, y + 2 * rh, cw, rh)
    cr.set_source_rgb(*canvas.ACCENT)
    cr.set_line_width(2)
    cr.rectangle(*cell)
    cr.stroke()
    draw_marks(cr, x, y, w, h, cell)


canvas.OBJECTS['table-bars'] = draw_table
canvas.TABLE_MARKS = draw_marks


def formula_marks(cr, x, y, w, h, cell):
    """The cells that the formula reads, in the color of their piece."""
    cx, cy, _cw, _ch = cell
    cr.rectangle(cx - 4 * 72, cy, 4 * 72, 24)
    cr.set_source_rgba(*canvas.ACCENT, 0.25)
    cr.fill_preserve()
    cr.set_source_rgb(*canvas.ACCENT)
    cr.set_line_width(1.5)
    cr.stroke()


canvas.FORMULA_MARKS = formula_marks


def functions_pane():
    """The Functions browser, which takes the place of the Inspector while
    a formula is edited, as in Numbers 16.0: the kinds, the functions of the
    kind chosen, and the help of the function."""
    def column(names, chosen):
        lb = Gtk.ListBox(selection_mode=Gtk.SelectionMode.SINGLE)
        classes(lb, 'navigation-sidebar')
        for n, name in enumerate(names):
            text = label(name, ellipsize=kit.Pango.EllipsizeMode.END)
            lb.append(Gtk.ListBoxRow(child=text))
            if n == chosen:
                lb.select_row(lb.get_row_at_index(n))
        return Gtk.ScrolledWindow(child=lb, hscrollbar_policy=Gtk.PolicyType.NEVER, hexpand=True, height_request=360)
    lists = hbox(column(CATEGORIES, 7), column(NUMERIC, 7), spacing=0, homogeneous=True)
    about = vbox(label('SUM', 'title-3'),
                 label('The SUM function returns the sum of a group of numbers.', wrap=True, max_width_chars=30),
                 label('SUM(value, value…)', 'monospace'),
                 label('value: a number, a duration, a date, or a range of cells that hold them. All the values '
                       'must be of the same kind.', wrap=True, max_width_chars=30),
                 label('Notes', 'heading'),
                 label('Cells with text are ignored. A sum of durations is a duration.', wrap=True, max_width_chars=30),
                 label('Examples', 'heading'), label('=SUM(B2:E2)', 'monospace'), spacing=6)
    foot = hbox(icon_button('go-previous', 'Back'), icon_button('go-next', 'Forward'), expand(),
                classes(Gtk.Button(label='Insert Function'), 'suggested-action'), spacing=6)
    box = vbox(label('Functions', 'title-4'), Gtk.SearchEntry(placeholder_text='Search'), lists,
               Gtk.ScrolledWindow(child=about, vexpand=True, hscrollbar_policy=Gtk.PolicyType.NEVER), foot,
               spacing=10, margin_top=12, margin_bottom=12, margin_start=12, margin_end=12)
    return tag(box, 'insp.functions')


def formula_editor(shows='tokens'):
    """The editor over the cell: its handle, the fx menu, the formula with
    its pieces, Cancel and Accept. `shows` can be the arguments to fill of a
    function, or the functions suggested for the name being typed."""
    def piece(text, color, cid=None):
        b = menu_button(text=text, menu=menu_model(*REFERENCE_MENU), arrow=True, cid=cid)
        provider = Gtk.CssProvider()
        provider.load_from_string(f'button {{ background: {color}; padding: 0 6px; min-height: 24px; }}')
        b.get_first_child().get_style_context().add_provider(provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION + 1)
        return b
    def argument(name, *css):
        return label(name, 'formula-blank', *css)
    formula = {
        'arguments': lambda: [piece('ROUND', '#e6e6e6'), label('('), argument('number', 'chosen'), label(','),
                              argument('decimals'), label(')')],
        'suggestions': lambda: [hbox(label('SU'), label('M', 'dim-label'), spacing=0)],
        'tokens': lambda: [piece('SUM', '#e6e6e6'), label('('), piece('B2:E2', '#cfe2f9', 'editor.range'),
                           label(')  ×'), piece('Adjustment 2027', '#d5f0dd')]}[shows]()
    box = hbox(Gtk.Image(icon_name='list-drag-handle-symbolic', tooltip_text='Move the Editor'),
               menu_button(icon='desk-function', tip='Formula', cid='editor.menu', menu=menu_model(
                   ['Show Formula as Text', 'Convert Formula to Text in Cell'])),
               label('=', 'numeric'), *formula, icon_button('process-stop', 'Cancel'),
               classes(icon_button('object-select', 'Accept'), 'suggested-action'), spacing=4)
    classes(box, 'card', 'toolbar', 'background')
    box.set_halign(Gtk.Align.START)
    box.set_valign(Gtk.Align.START)
    if shows == 'suggestions':
        strip = _suggestions(['SUM', 'SUMIF', 'SUMIFS', 'SUMPRODUCT', 'SUMSQ'], 0)
        box = vbox(box, strip, spacing=4)
        box.set_halign(Gtk.Align.START)
        box.set_valign(Gtk.Align.START)
    box.set_margin_top(74)
    box.set_margin_start(100)
    return tag(box, 'editor')


def _blank(cr, x, y, w, h):
    """Takes the text of a cell away."""
    cr.set_source_rgb(1, 1, 1)
    cr.rectangle(x, y, w, h)
    cr.fill()


def error_mark(cr, x, y, w, h):
    """The red triangle of a formula with an error."""
    _blank(cr, x, y, w, h)
    cx, cy, r = x + w / 2, y + h / 2, 7
    cr.move_to(cx, cy - r)
    cr.line_to(cx + r * 1.1, cy + r * 0.8)
    cr.line_to(cx - r * 1.1, cy + r * 0.8)
    cr.close_path()
    cr.set_source_rgb(0.88, 0.11, 0.14)
    cr.fill()
    canvas._text(cr, cx - 1.6, cy - 5.5, '!', canvas.SANS + ' Bold', 8, color=(1, 1, 1))


def typed_mark(text):
    """A cell with a text being typed, and the cursor after it."""
    def draw(cr, x, y, w, h):
        _blank(cr, x, y, w, h)
        canvas._text(cr, x + 8, y + 5, text, canvas.SANS, 9)
        cr.set_source_rgb(0, 0, 0)
        cr.rectangle(x + 9 + 6.5 * len(text), y + 4, 1, h - 8)
        cr.fill()
    return draw


# A table with words in a column, for the list of its values.
PAYMENTS = (('', 'Account', 'Paid by', 'Feb', 'Mar', 'Total'),
            (('Rent', 'Home', 'Transfer', '2,400', '2,400', '4,800'),
             ('Power', 'Home', 'Card', '295', '342', '637'),
             ('Internet', 'Home', 'Card', '129', '129', '258'),
             ('Supplies', 'Office', 'Cash', '412', '590', '1,002'),
             ('Transport', 'Office', 'Ca', '575', '498', '1,073'),
             ('Marketing', 'Office', 'Transfer', '900', '1,450', '2,350')),
            ('Total', '', '', '4,711', '5,409', '10,120'))
canvas.ONE_CELL.update({'error': (5, 2, error_mark, None), 'source': (5, 4, lambda *_: None, None),
                        'values': (2, 5, typed_mark('Ca'), PAYMENTS)})


def _suggestions(names, marked, vertical=False):
    """The suggestions beside what is typed, with one marked."""
    buttons = []
    for n, name in enumerate(names):
        b = classes(Gtk.Button(child=label(name, xalign=0)), 'flat')
        if n == marked:
            classes(b, 'marked')
        buttons.append(b)
    box = (vbox if vertical else hbox)(*buttons, spacing=2)
    classes(box, 'suggestions')
    box.set_halign(Gtk.Align.START)
    box.set_valign(Gtk.Align.START)
    return box


def values_list():
    """The values of the column that start with what is typed, under the
    cell."""
    box = _suggestions(['Card', 'Cash'], 0, vertical=True)
    box.set_margin_top(56 + 6 * 24 + 4)
    box.set_margin_start(46 + 104 + 72)
    box.set_size_request(110, -1)
    return tag(box, 'cell.values')


def error_message(win):
    """The message of the formula, beside its triangle."""
    pop = Gtk.Popover(child=label('The cell <a href="cell">Rates::B4</a>, which the formula reads, has an error.',
                                  use_markup=True, wrap=True, max_width_chars=36, margin_top=6, margin_bottom=6,
                                  margin_start=6, margin_end=6), autohide=False)
    texts._point(tag(pop, 'formula.message'), win, 654, 238)


REFERENCE_MENU = ([{'title': 'Start'}, 'Preserve Row', 'Preserve Column'],
                  [{'title': 'End'}, 'Preserve Row', 'Preserve Column'])
# What the editor, the formula bar and the bar at the foot show in the scenes
# of a formula.
EDITOR = {'formula': 'tokens', 'arguments': 'arguments', 'suggestions': 'suggestions'}
BAR = {'formula': {'editing': True, 'text': '=SUM(B2:E2)×Adjustment 2027'},
       'arguments': {'editing': True, 'text': '=ROUND(number,decimals)'},
       'suggestions': {'editing': True, 'text': '=SU'},
       'error': {'cell': 'F3', 'text': '=SUM(B3:E3)×Rates::B4'},
       'source': {'cell': 'F5', 'source': 'F2', 'text': '=B2:B7+C2:C7+D2:D7+E2:E7'},
       'values': {'editing': True, 'cell': 'C6', 'text': 'Ca'}}
RESULT = {'formula': [('FORMULA RESULT', '432.00')]}
CALCULATIONS = (['Sum', 'Average', 'Minimum', 'Maximum', 'Count of Values'],
                ['Count', 'Count Blank', 'Median', 'Mode', 'Product', 'Range', 'Standard Deviation', 'Variance'],
                ['All True', 'Any True', 'Greatest Common Divisor', 'Least Common Multiple'])

# The scenes of phase C4 in Desk Tables: the number, the name, the title
# and what the Cell tab shows.
SCENES = [
    (500, 'format-cell-number', 'a cell with a number', 'number'),
    (501, 'format-cell-currency', 'a cell with a currency', 'currency'),
    (502, 'format-cell-fraction', 'a cell with a fraction', 'fraction'),
    (503, 'format-cell-numeral-system', 'a cell in a numeral system', 'numeral'),
    (504, 'format-cell-date', 'a cell with a date', 'date'),
    (505, 'format-cell-duration', 'a cell with a duration', 'duration'),
    (506, 'format-cell-slider', 'a cell with a slider', 'slider'),
    (507, 'format-cell-pop-up', 'a cell with a pop-up menu', 'pop-up'),
    (508, 'format-cell-rules', 'cells with highlighting rules', 'rules'),
]
