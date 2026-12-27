# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""The panes of the charts and what is over a chart, that phase C5 builds
(B-272).

panes.py holds the controls the apps had on 17 December 2026. This page
holds what the surveys of Pages, Numbers and Keynote 16.0 ask for besides
them (B-123, B-298, B-304): the wedges of a pie, the tabs of one series and
of each part of a chart, the formats of the labels, the editor of the data
under the document, and the mode that chooses the cells of a sheet. plan.py
draws them.

The panes have the form of cells.py. The colours, the textures and the
styles are of Desk, not of iWork (D-011).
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
from canvas import ACCENT, SANS, _handles, _rr, _text
from cells import NUMBER, combo, spin, switch
from kit import (action_row, button_row, classes, combo_row, expand, expander_row, hbox, icon_button, label,
                 menu_button, menu_model, spin_row, switch_row, tag, toggle_group, vbox)
from objects import _grid, _pop, _small, drawing, ready, slider

# -------------------------------------------------------- pictures of charts

COLORS = [(0.21, 0.52, 0.89), (0.15, 0.64, 0.41), (0.90, 0.38, 0.0), (0.51, 0.24, 0.61), (0.75, 0.11, 0.16),
          (0.96, 0.76, 0.07)]
MONTHS = ('Jan', 'Feb', 'Mar', 'Apr')
SERIES = (('Rent', (24, 24, 24, 24)), ('Supplies', (8.6, 4.1, 5.9, 7.3)), ('Marketing', (12, 9, 14.5, 11)))
TOP = 30

# The kinds of chart: a name, how it is drawn, and whether it is of 3D.
FLAT = [('Column', 'column'), ('Stacked Column', 'stacked-column'), ('Bar', 'bar'), ('Stacked Bar', 'stacked-bar'),
        ('Line', 'line'), ('Area', 'area'), ('Stacked Area', 'stacked-area'), ('Pie', 'pie'), ('Donut', 'donut'),
        ('Scatter', 'scatter'), ('Bubble', 'bubble'), ('Mixed', 'mixed'), ('2-Axis', 'two-axis'), ('Radar', 'radar')]
DEEP = [k for k in FLAT if k[1] in ('column', 'stacked-column', 'bar', 'stacked-bar', 'line', 'area',
                                    'stacked-area', 'pie')]
MOVING = [k for k in FLAT if k[1] in ('column', 'bar', 'scatter', 'bubble')]
ROUND = ('pie', 'donut')
STACKED = ('stacked-column', 'stacked-bar', 'stacked-area')


def _color(cr, n, colors, alpha=1.0):
    cr.set_source_rgba(*(colors or COLORS)[n % len(colors or COLORS)], alpha)


def plot(cr, x, y, w, h, kind, colors=None, deep=False, curved=False):
    """The marks of a chart in its plot area, without its axes."""
    base, n = y + h, len(SERIES)
    if kind in ROUND:
        r, cx, cy = min(w, h) / 2, x + w / 2, y + h / 2
        cr.save()
        if deep:
            cr.translate(0, cy * 0.4)
            cr.scale(1, 0.6)
        start = -math.pi / 2
        for i, part in enumerate((0.42, 0.27, 0.19, 0.12)):
            for down in range(int(r / 4) if deep else 0, -1, -1):
                _color(cr, i, colors, 1 if not down else 0.75)
                cr.move_to(cx, cy + down)
                cr.arc(cx, cy + down, r, start, start + part * 2 * math.pi)
                cr.close_path()
                cr.fill()
            start += part * 2 * math.pi
        if kind == 'donut':
            cr.set_source_rgb(1, 1, 1)
            cr.arc(cx, cy, r * 0.6, 0, 2 * math.pi)
            cr.fill()
        cr.restore()
    elif kind == 'radar':
        r, cx, cy = min(w, h) / 2, x + w / 2, y + h / 2 + h * 0.04
        for ring in (1, 0.66, 0.33):
            for a in range(5):
                t = -math.pi / 2 + a * 2 * math.pi / 5
                (cr.move_to if a == 0 else cr.line_to)(cx + r * ring * math.cos(t), cy + r * ring * math.sin(t))
            cr.close_path()
            cr.set_source_rgba(0.5, 0.5, 0.5, 0.5)
            cr.set_line_width(0.8)
            cr.stroke()
        for i, values in enumerate(((0.9, 0.6, 0.8, 0.5, 0.7), (0.4, 0.75, 0.45, 0.8, 0.35))):
            for a, v in enumerate(values):
                t = -math.pi / 2 + a * 2 * math.pi / 5
                (cr.move_to if a == 0 else cr.line_to)(cx + r * v * math.cos(t), cy + r * v * math.sin(t))
            cr.close_path()
            _color(cr, i, colors, 0.35)
            cr.fill_preserve()
            _color(cr, i, colors)
            cr.set_line_width(1.8)
            cr.stroke()
    elif kind in ('scatter', 'bubble'):
        for i in range(12):
            _color(cr, i % 2, colors, 0.75)
            u, v = (i * 0.083 + 0.05), 0.15 + 0.6 * abs(math.sin(i * 1.7)) * (0.5 + i / 24)
            size = max(2, h / 40) if kind == 'scatter' else h / 30 + h / 14 * abs(math.sin(i * 2.3))
            cr.arc(x + u * w, base - v * h, size, 0, 2 * math.pi)
            cr.fill()
    elif kind in ('line', 'area', 'stacked-area'):
        under = [0] * 4
        order = []
        for i, (_name, values) in enumerate(SERIES):
            tops = [a + b for a, b in zip(under, values)] if kind == 'stacked-area' else list(values)
            order.append((i, under, tops))
            under = tops if kind == 'stacked-area' else under
        scale = h / (48 if kind == 'stacked-area' else TOP)
        at = lambda c: x + w * (c + 0.5) / 4 if kind == 'line' else x + w * c / 3  # noqa: E731
        for i, low, tops in order:
            shift = i * 5 if deep else 0
            def path():
                for c, v in enumerate(tops):
                    px, py = at(c) - shift, base - v * scale + shift
                    if c == 0:
                        cr.move_to(px, py)
                    elif curved:
                        half = (at(c) - at(c - 1)) / 2
                        cr.curve_to(px - half, base - tops[c - 1] * scale + shift, px - half, py, px, py)
                    else:
                        cr.line_to(px, py)
            path()
            if kind != 'line' or deep:
                for c in (3, 2, 1, 0):
                    cr.line_to(at(c) - shift, base + shift - (low[c] * scale if kind != 'line' else tops[c] * scale - 5))
                cr.close_path()
                _color(cr, i, colors, 0.85)
                cr.fill()
                continue
            _color(cr, i, colors)
            cr.set_line_width(2.2 if h > 80 else 1.5)
            cr.stroke()
            for c, v in enumerate(tops) if h > 80 else ():
                cr.arc(at(c), base - v * scale, 3.5, 0, 2 * math.pi)
                cr.fill()
    else:
        flat = 'bar' in kind
        stacked = kind in STACKED
        long, wide = (w, h) if flat else (h, w)
        step = wide / 4
        for c in range(4):
            under = 0
            for i, (_name, values) in enumerate(SERIES):
                v = values[c] / (48 if stacked else TOP) * long
                thick = step * (0.6 if stacked else 0.72 / n)
                off = c * step + step * 0.14 + (0 if stacked else i * thick)
                if kind in ('mixed', 'two-axis') and i:
                    continue
                if kind in ('mixed', 'two-axis'):
                    thick = step * 0.6
                box = (x + under, y + off, v, thick) if flat else (x + off, base - under - v, thick, v)
                d = min(6, thick * 0.4) if deep else 0
                if d:
                    bx, by, bw, bh = box
                    _color(cr, i, colors, 0.7)
                    cr.move_to(bx, by)
                    for px, py in ((bx + d, by - d), (bx + bw + d, by - d), (bx + bw + d, by + bh - d),
                                   (bx + bw, by + bh), (bx + bw, by)):
                        cr.line_to(px, py)
                    cr.close_path()
                    cr.fill()
                _color(cr, i, colors)
                cr.rectangle(*box)
                cr.fill()
                under += v if stacked else 0
        for i in (1, 2) if kind in ('mixed', 'two-axis') else ():
            _color(cr, i, colors)
            cr.set_line_width(2)
            for c in range(4):
                (cr.move_to if c == 0 else cr.line_to)(x + (c + 0.5) * step, base - SERIES[i][1][c] / TOP * h * 1.4)
            cr.stroke()


def _knob(cr, x, y):
    """The round control in the middle of a chart of 3D, which turns it."""
    cr.set_source_rgba(0.15, 0.15, 0.17, 0.75)
    cr.arc(x, y, 17, 0, 2 * math.pi)
    cr.fill()
    cr.set_source_rgb(1, 1, 1)
    cr.set_line_width(1.6)
    for turn in range(4):
        cr.save()
        cr.translate(x, y)
        cr.rotate(turn * math.pi / 2)
        cr.move_to(0, 4)
        cr.line_to(0, 11)
        cr.move_to(-3, 8)
        cr.line_to(0, 11)
        cr.line_to(3, 8)
        cr.stroke()
        cr.restore()


def _handle(cr, x, y):
    """A round handle, on an end of a line that is chosen."""
    cr.new_path()
    cr.set_source_rgb(1, 1, 1)
    cr.arc(x, y, 4, 0, 2 * math.pi)
    cr.fill_preserve()
    cr.set_source_rgb(*ACCENT)
    cr.set_line_width(1.5)
    cr.stroke()


def _square(cr, x, y):
    """A square handle, as those of an object."""
    cr.set_source_rgb(1, 1, 1)
    cr.rectangle(x - 3.5, y - 3.5, 7, 7)
    cr.fill_preserve()
    cr.set_source_rgb(*ACCENT)
    cr.stroke()


def picture(kind='column', part=None, deep=False, moving=False, button=True, selected=True):
    """A chart on the page with its title, its axes and its legend, and what
    shows over it while it is selected."""
    def draw(cr, x, y, w, h):
        cr.save()
        cr.translate(x, y)
        cr.scale(min(1, w / 330), min(1, w / 330))      # smaller on a page and on a slide
        whole(cr, 0, 0, max(w, 330), h * max(1, 330 / w))
        cr.restore()

    def whole(cr, x, y, w, h):
        cr.set_source_rgb(1, 1, 1)
        cr.rectangle(x, y, w, h)
        cr.fill()
        _text(cr, x + 8, y + 5, 'Expenses by month', SANS + ' Bold', 10)
        axes = kind not in (*ROUND, 'radar')
        px, py, pw, ph = x + (36 if axes else 20), y + 28, w - (56 if axes else 40), h - 74 - (18 if moving else 0)
        flat = 'bar' in kind
        if axes:
            cr.set_line_width(0.8)
            for i in range(4):
                a = i / 3
                cr.set_source_rgb(0.82, 0.82, 0.84)
                cr.move_to(*((px + a * pw, py) if flat else (px, py + ph - a * ph)))
                cr.line_to(*((px + a * pw, py + ph) if flat else (px + pw, py + ph - a * ph)))
                cr.stroke()
                place = (px + a * pw - 8, py + ph + 3) if flat else (x + 8, py + ph - a * ph - 6)
                _text(cr, *place, f'{i}K' if i else '0', SANS, 7, color=(0.4, 0.4, 0.42))
            for c, name in enumerate(MONTHS):
                place = (x + 8, py + (c + 0.5) * ph / 4 - 6) if flat else (px + (c + 0.5) * pw / 4 - 8, py + ph + 3)
                _text(cr, *place, name, SANS, 7, color=(0.3, 0.3, 0.32))
        plot(cr, px, py, pw, ph, kind, deep=deep)
        ly = y + h - 24
        for i, (name, _v) in enumerate(() if moving else SERIES):
            lx = x + 40 + i * 92
            _color(cr, i, None)
            cr.rectangle(lx, ly + 3, 9, 9)
            cr.fill()
            _text(cr, lx + 14, ly, name, SANS, 8, color=(0.2, 0.2, 0.22))
        if moving:
            sy = y + h - 42
            _text(cr, x, ly, 'First quarter', SANS, 8, width=w, color=(0.2, 0.2, 0.22), align=kit.Pango.Alignment.CENTER)
            cr.new_path()
            cr.set_source_rgb(0.75, 0.75, 0.77)
            _rr(cr, x + 70, sy + 6, w - 140, 4, 2)
            cr.fill()
            cr.set_source_rgb(*ACCENT)
            cr.arc(x + 150, sy + 8, 8, 0, 2 * math.pi)
            cr.fill()
            for cx, sign in ((x + 50, -1), (x + w - 50, 1)):
                cr.set_source_rgb(0.3, 0.3, 0.32)
                cr.move_to(cx - 3 * sign, sy + 3)
                cr.line_to(cx + 3 * sign, sy + 8)
                cr.line_to(cx - 3 * sign, sy + 13)
                cr.set_line_width(2)
                cr.stroke()
        if not selected:
            return
        cr.set_line_width(1.5)
        if deep:
            _knob(cr, px + pw / 2, py + ph / 2)
        if part:
            _part(cr, part, x, y, w, h, px, py, pw, ph)
            return
        _handles(cr, x, y, w, h)
        if button:      # the button under the chart, as in iWork
            cr.set_source_rgb(0.21, 0.52, 0.89)
            _rr(cr, x + w / 2 - 44, y + h + 10, 88, 24, 12)
            cr.fill()
            _text(cr, x + w / 2 - 28, y + h + 14.5, 'Edit Data', SANS + ' Bold', 8.5, color=(1, 1, 1))
    return draw


def _part(cr, part, x, y, w, h, px, py, pw, ph):
    """What is around the part of a chart that a click selected."""
    cr.set_source_rgb(*ACCENT)
    step = pw / 4
    if part == 'series':
        for c, v in enumerate(SERIES[0][1]):
            bx, bh = px + c * step + step * 0.14, v / TOP * ph
            cr.rectangle(bx - 1, py + ph - bh - 1, step * 0.24 + 2, bh + 2)
            cr.stroke()
            for dx, dy in ((0, 0), (step * 0.24, 0), (0, bh), (step * 0.24, bh)):
                cr.arc(bx + dx, py + ph - bh + dy, 3, 0, 2 * math.pi)
                cr.fill()
    elif part == 'legend':
        cr.rectangle(x + 32, y + h - 28, 276, 20)
        cr.stroke()
        for hx in (x + 32, x + 308):
            _square(cr, hx, y + h - 18)
    elif part == 'title':
        cr.rectangle(x + 4, y + 2, 122, 20)
        cr.stroke()
    elif part == 'axis-labels':
        for c in range(4):
            left = px + (c + 0.5) * step - 12
            cr.set_source_rgb(*ACCENT)
            cr.rectangle(left, py + ph + 1, 26, 15)
            cr.stroke()
            for hx in (left, left + 26):
                _handle(cr, hx, py + ph + 8.5)
    elif part == 'labels':
        for c, v in enumerate(SERIES[0][1]):
            bx, by = px + c * step + step * 0.02, py + ph - v / TOP * ph - 16
            _text(cr, bx + 2, by, '2,400', SANS, 7.5)
            cr.set_source_rgb(*ACCENT)
            cr.rectangle(bx, by - 1, 30, 14)
            cr.stroke()
            for hx in (bx, bx + 30):
                _handle(cr, hx, by + 6)
    elif part == 'errors':
        for c, v in enumerate(SERIES[0][1]):
            bx, by = px + c * step + step * 0.26, py + ph - v / TOP * ph
            cr.set_source_rgb(0.14, 0.12, 0.19)
            cr.set_line_width(1.4)
            cr.move_to(bx, by - 13)
            cr.line_to(bx, by + 13)
            cr.stroke()
            for end in (by - 13, by + 13):
                _handle(cr, bx, end)
    elif part in ('trend', 'reference'):
        a, b = ((py + ph * 0.42, py + ph * 0.42) if part == 'reference' else (py + ph * 0.72, py + ph * 0.55))
        cr.set_source_rgb(0.75, 0.11, 0.16)
        cr.set_line_width(2)
        cr.move_to(px, a)
        cr.line_to(px + pw, b)
        cr.stroke()
        if part == 'reference':
            _text(cr, px + pw - 74, a - 15, 'Average 1.4K', SANS, 8, color=(0.75, 0.11, 0.16))
        for at in ((px, a), (px + pw, b)):
            _handle(cr, *at)


# ------------------------------------------------------------------- panes


def cells_field(name, text):
    """A field with cells of a sheet: only Desk Tables has it."""
    def build():
        entry = Adw.EntryRow(title=name, text=text)
        entry.add_suffix(icon_button('desk-table', 'Choose the Cells', valign=Gtk.Align.CENTER))
        return entry
    return build


def shadow(kinds=None, on=False):
    """The shadow of the marks: one for each or one for all, or on and off."""
    if kinds is None and not on:
        return [switch('Shadow')]
    return [combo('Shadow', kinds) if kinds else switch('Shadow', True),
            ('Shadow Color', [('icon', 'Shadow Color', 'color', False)], []),
            spin('Shadow Angle', '°', 315), spin('Shadow Offset', 'pt', 3), spin('Shadow Blur', 'pt', 4),
            spin('Shadow Opacity', '%', 50)]


def line_rows(name, value='Solid', width=0.5, shaded=True, short=None):
    """The kind of a line, its colour, its width and its shadow."""
    rows = [combo(name, value)]
    name = short or name
    if value != 'None':
        rows += [(f'{name} Color', [('icon', f'{name} Color', 'color', False)], []), spin(f'{name} Width', 'pt', width, 2)]
        rows += [switch(f'{name} Shadow')] if shaded else []
    return rows


def buttons(name, items, active=0):
    """A choice between a few buttons with a picture or a word."""
    return lambda: action_row(name, suffix=toggle_group(
        [(str(i), text, icon, tip) for i, (text, icon, tip) in enumerate(items)], active, None,
        valign=Gtk.Align.CENTER))


STYLE_MENU = (['Copy Style', 'Paste Style'], ['Apply Chart Style', 'Redefine Style from Selection'],
              ['Create Style…', 'Create Style from Image…'], ['Delete Style'])
SCHEMES = [[COLORS[(i + n) % 6] for i in range(3)] for n in range(6)]


def style_pages(how, deep=False):
    """The twelve styles in two pages of six and those that the person made in
    a third, on the kind of the chart. Each is dragged to its place."""
    pages = Adw.Carousel(spacing=12)
    for _page in range(3):
        pages.append(_grid([drawing(74, 46, lambda cr, w, h, c=c: _sample(cr, w, h, how, c, deep)) for c in SCHEMES], 3))
    return vbox(pages, Adw.CarouselIndicatorDots(carousel=pages), spacing=2, halign=Gtk.Align.CENTER)


def _sample(cr, w, h, kind, colors=None, deep=False):
    cr.set_source_rgb(1, 1, 1)
    _rr(cr, 0, 0, w, h, 6)
    cr.fill()
    plot(cr, 8, 8, w - 16, h - 14, kind, colors, deep)


def style_row():
    return action_row('Blue (default)', suffix=menu_button(
        icon='view-more', tip='Style Commands', cid='insp.chart-style', menu=menu_model(*STYLE_MENU)))


def type_row(name, how, deep=False):
    """The kind of the chart, chosen among their pictures."""
    def build():
        button = menu_button(text=name, tip='Chart Type', cid='insp.chart-type', popover=types_popover(FLAT, DEEP, MOVING))
        classes(button, 'flat')
        return action_row('Chart Type', suffix=[drawing(38, 26, lambda cr, w, h: _sample(cr, w, h, how, deep=deep)), button])
    return build


def font_rows():
    rows = next(r for title, _f, r in texts.box_text() if title == 'Font')
    # The letters of a chart have one colour, and no fill.
    return [r for r in rows if callable(r) or r[0] not in ('Character Style', 'Fill', 'Saved Fills', 'Advanced Options')]


def chart_pane(how='column', name=None, deep=False, moving=False, large=False, linked=False):
    """The Chart tab, with what the kind of chart has."""
    name = name or next(n for n, h in FLAT if h == how)
    bars = how in ('column', 'bar', 'stacked-column', 'stacked-bar', 'mixed')
    out = [('Chart Styles', '', [style_row, lambda: style_pages(how, deep)])]
    rows = [type_row(name, how, deep), ('Chart Data', [('button', 'Chart Data', 'Edit Data')], [])]
    if large:
        rows.append(lambda: action_row('Large Data Set', 'The chart shows a sample of its 48,000 points', suffix=Gtk.Image(
            icon_name='dialog-information-symbolic')))
    rows += [switch('Title', True), ('Title Text', [('entry', 'Title Text', '')], [])]
    rows += [combo('Title Position', 'Top')] if how == 'donut' else []
    rows += [switch('Legend', True), switch('Caption')]
    rows += [switch('Border', True)] if how not in ROUND and not deep else []
    rows.append((*switch('Hidden Data'), 'tables'))
    out.append(('Chart', '', rows))
    if linked:
        out.append(('Linked Data', '', [
            lambda: action_row('Source', 'Budget 2027, Fixed expenses', arrow=True),
            lambda: button_row('Update Data', 'view-refresh'), lambda: button_row('Unlink')]))
    out.append(('Chart Font', '', [combo('Text Of', 'Whole Chart'), *font_rows()]))
    if moving:
        out.append(('Interactive Chart', '', [combo('Controls', 'Slider and Buttons'), combo('Data Set Name', 'Below')]))
    if how != 'line' or deep:
        out.append(('Chart Colors', '', [colors_row]))
    if deep:
        rows = [spin('Depth', '%', 50), combo('Lighting Style', 'Default')]
        rows += [combo('Bar Shape', 'Rectangle')] if bars else []
        rows += [switch('Show Bevels')] if how in ('stacked-column', 'stacked-bar', 'pie') else []
        out.append(('3D Scene', '', [*rows, spin('Rotation X', '°', 12), spin('Rotation Y', '°', 20)]))
    if how == 'radar':
        out.append(('Radar Chart', '', [
            buttons('Grid Shape', [('Straight', None, None), ('Curved', None, None)]),
            buttons('Style', [('Area', None, 'Filled Area'), ('Line', None, 'Line'), ('Both', None, 'Area with Its Line')], 2),
            spin('Rotation Angle', '°', 0)]))
    if bars and not deep:
        out.append(('Rounded Corners', '', [slider('Rounded Corners', 0, '0 %'), switch('Outer Corners Only', True)]))
    if bars or deep and how in ('line', 'area'):
        between = 'Between Series' if how in ('line', 'area') else 'Between Bars' if 'bar' in how else 'Between Columns'
        rows = [spin(between, '%', 10)] + ([spin('Between Sets', '%', 40)] if how in ('column', 'bar') else [])
        out.append(('Gaps', '', rows))
    if not deep:
        rows = [ready('Background', ['No Fill', *[f for f in objects.FILL_ITEMS if f != 'No Fill']],
                      'Ready and Saved Fills', 'insp.ready-fills')]
        rows += [] if how in ROUND else line_rows('Border Line', width=1, shaded=False, short='Border')
        out.append(('Background and Border', '', rows))
    if not (deep and how == 'pie'):
        each = how in ('area', 'stacked-area', *ROUND) or bars
        out.append(('Shadow', '', shadow('Individual' if each and not deep else None)))
    return out


def colors_row():
    strip = drawing(96, 20, _strip)
    return action_row('Colors', suffix=[strip, menu_button(icon='view-grid', tip='Chart Colors', cid='insp.chart-colors',
                                                           popover=colors_popover())])


def _strip(cr, w, h, colors=COLORS):
    for i, color in enumerate(colors):
        cr.set_source_rgb(*color)
        cr.rectangle(i * w / len(colors), 0, w / len(colors) + 0.5, h)
        cr.fill()


def format_rows(value='Same as Source Data', shown=True):
    """The format of the numbers of a label. Only the chart of a spreadsheet
    has cells whose format its labels can take."""
    own = 'Number' if value == 'Same as Source Data' else value
    # The format of the cells has its options there.
    number = [(*row, 'others') for row in NUMBER] if value != own else NUMBER
    number = [*number, ('Custom Formats', [('icon', 'Create Custom Format…', 'list-add', False)], [])]
    return [(*combo('Format', value), 'tables'), (*combo('Format', own), 'others'), *(number if shown else []),
            *([('Prefix', [('entry', 'Prefix', '')], []), ('Suffix', [('entry', 'Suffix', '')], [])] if shown else [])]


def segments(items, active=0):
    def build():
        group = toggle_group([(n, n, None, None) for n in items], active, 'insp.chart-axis', homogeneous=True)
        return group
    return ('', '', [build])


def reference_row():
    row = expander_row('Average', combo_row('Kind', ['Average', 'Median', 'Minimum', 'Maximum', 'Custom']),
                       Adw.EntryRow(title='Name', text='Average'), switch_row('Show Name', True),
                       switch_row('Show Value', True), subtitle='1,433', expanded=True)
    row.add_suffix(icon_button('user-trash', 'Delete Reference Line', valign=Gtk.Align.CENTER))
    return row


def value_axis(axes=('Value (Y)', 'Category (X)'), at=0, deep=False, radar=False, lines=True):
    """The Axis tab with the axis of the values."""
    options = [] if radar else [switch('Axis Name'), ('Name', [('entry', 'Name', '')], [])]
    options += [] if deep else [switch('Axis Line')]
    steps = [spin('Major Steps', '', 4)] + ([] if deep else [spin('Minor Steps', '', 1)])
    labels = [switch('Value Labels', True), *format_rows(), switch('Show Minimum Value', True)]
    labels += [combo('Label Position', 'Automatic')] if deep else [combo('Label Angle', 'Horizontal')]
    out = [segments(axes, at), ('Axis Options', '', options),
           ('Axis Scale', '', [*([] if radar else [combo('Scale', 'Linear')]), switch('Fixed Minimum'), spin('Minimum', '', 0),
                               switch('Fixed Maximum'), spin('Maximum', '', 3000), *steps]),
           ('Value Labels', '', labels)]
    if lines and not deep and not radar:
        out.append(('Reference Lines', '', [reference_row, lambda: button_row('Add Reference Line', 'list-add')]))
    grid = line_rows('Major Gridlines') + ([] if deep else line_rows('Minor Gridlines', 'None'))
    out.append(('Gridlines', '', grid))
    return out + ([] if deep else [('Tick Marks', '', [combo('Tick Marks', 'None'),
                                                            switch('Minor Tick Marks')])])


def category_axis():
    return [segments(('Value (Y)', 'Category (X)'), 1),
            ('Axis Options', '', [switch('Axis Name'), ('Name', [('entry', 'Name', '')], []), switch('Axis Line', True),
                                  switch('Series Names')]),
            ('Category Labels', '', [combo('Category Labels', 'Custom Intervals'), spin('Show Every', 'categories', 2),
                                     switch('Show Last Category', True), combo('Label Angle', 'Horizontal')]),
            ('Label Cells', 'tables', [cells_field('Labels', 'Fixed expenses::B1:E1')]),
            ('Gridlines', '', line_rows('Gridlines', 'None')),
            ('Tick Marks', '', [combo('Tick Marks', 'Outside')])]


def radial_axis():
    return [segments(('Value', 'Category'), 1),
            ('Category Labels', '', [combo('Category Labels', 'Show All'), combo('Label Angle', 'Horizontal'),
                                     spin('Distance from Edge', '%', 10)]),
            ('Label Cells', 'tables', [cells_field('Labels', 'Fixed expenses::B1:E1')]),
            ('Radial Lines', '', [*line_rows('Radial Lines'), switch('Extend Radial Lines')]),
            ('Tick Marks', '', [combo('Tick Marks', 'None')])]


TREND = [combo('Trendline', 'Polynomial'), spin('Order', '', 2), ('Name', [('entry', 'Name', '')], []),
         switch('Show Equation', True), switch('Show R² Value', True)]
ERRORS = [combo('Error Bars', 'Positive and Negative'), combo('Use', 'Percentage'), spin('Range', '%', 5)]


def series_pane(how='column', which='All Series', opened=False):
    """The Series tab. The row at the top chooses the series, as a click on
    it does."""
    stacked, one = how in STACKED, which != 'All Series'
    rows = [combo('Series', which)]
    data = [cells_field('Value', 'Fixed expenses::B2:E2'), cells_field('Name', 'Fixed expenses::A2')]
    if how == 'bubble':
        data = [cells_field('X Value', 'Launch::B2:B9'), cells_field('Y Value', 'Launch::C2:C9'),
                cells_field('Size', 'Launch::D2:D9'), cells_field('Name', 'Launch::D1')]
    out = [('Series', '', rows), ('Data', 'tables', [*(data if one or how == 'bubble' else []),
                                                     combo('Order', '1' if one else 'Multiple')])]
    if how in ('mixed', 'two-axis'):
        rows.append(buttons('Show Series As', [('Columns', None, None), ('Lines', None, None), ('Area', None, None)]))
        rows += [buttons('Plot On', [('Y1', None, 'Value Axis (Y1)'), ('Y2', None, 'Value Axis (Y2)')])] if how == 'two-axis' else []
    if how == 'bubble':
        out.append(('Bubble Labels', '', [switch('Show Series Names'), switch('Values', True), combo('Value Shown', 'Size'),
                                          *format_rows(), combo('Position', 'Middle')]))
        out.append(('Bubble Data', '', [combo('Size Values As', 'Bubble Area'), switch('Show Negative Bubbles'),
                                        spin('Bubble Size', '%', 100)]))
    else:
        labels = [switch('Show Series Names'), switch('Values', True), combo('Value Shown', 'Y')] if how == 'scatter' else \
            [switch('Value Labels', opened)]
        if opened or how == 'scatter':
            labels += [*format_rows(), combo('Position', 'Outside'), switch('Fit Automatically', True)]
        out.append(('Value Labels', '', labels))
    if stacked:
        out.append(('Summary Labels', '', [switch('Summary Labels', True), *format_rows(), spin('Offset', 'pt', 0)]))
    if how in ('line', 'scatter', 'area', 'stacked-area', 'radar'):
        # An area has none at first, and what has none has no size of it.
        area = how in ('area', 'stacked-area')
        rows = [combo('Data Symbol', 'None')] if area else [combo('Data Symbol', 'Circle'), spin('Symbol Size', 'pt', 7)]
        out.append(('Data Symbols', '', rows))
    if how in ('line', 'scatter', 'radar'):
        out.append(('Connection Lines', '', [combo('Connection Lines', 'No Line' if how == 'scatter' else 'Straight')]))
    if not stacked and how != 'radar':
        out.append(('Trendlines', '', TREND if opened else [combo('Trendline', 'None')]))
    if how in ('scatter', 'bubble'):
        return out + [('X Axis Error Bars', '', [combo('X Axis Error Bars', 'None')]),
                      ('Y Axis Error Bars', '', ERRORS)]
    if how != 'radar':
        out.append(('Error Bars', '', ERRORS if opened else [combo('Error Bars', 'None')]))
    return out


def saved_fills():
    return action_row('Saved Fills', suffix=menu_button(
        icon='view-grid', tip='Ready and Saved Fills', cid='insp.ready-fills', popover=objects.POPOVERS['insp.ready-fills']()))


def series_style(how='column'):
    """The Style tab of one series."""
    if how == 'line':
        return [('Data Symbol', '', [combo('Data Symbol', 'Circle'), spin('Symbol Size', 'pt', 7),
                                     combo('Symbol Fill', 'Color of the Series'), saved_fills,
                                     *line_rows('Symbol Stroke', 'None')]),
                ('Connection Line', '', [combo('Connection Lines', 'Curved'), *line_rows('Line', width=3, shaded=False)]),
                ('Shadow', '', shadow(on=True))]
    return [('Fill', '', [*objects.FILL, objects.slider('Opacity', 100, '100 %')]),
            ('Stroke', '', line_rows('Stroke', 'None')), ('Shadow', '', shadow(on=True))]


def wedges_pane(donut=False):
    name = 'Segment' if donut else 'Wedge'
    out = [(f'{name}s', '', [combo(name, f'All {name}s')]),
           # The cells of a wedge show for the one chosen in the first row.
           ('Data', 'tables', [combo('Order', 'Multiple')]),
           ('Labels', '', [switch('Data Point Names', True), switch('Values', True), *format_rows('Percentage')]),
           ('Label Options', '', [slider('Distance from Center', 60, '110 %')]),
           ('Leader Lines', '', [combo('Leader Lines', 'Angled'), *line_rows('Line', width=1, shaded=False),
                                 combo('Start', 'None'), combo('End', 'Circle')]),
           (f'{name} Position', '', [*([] if donut else [slider('Distance from Center', 0, '0 %')]), spin('Rotation Angle', '°', 0)])]
    return out[:1] + ([('Inner Radius', '', [slider('Inner Radius', 60, '60 %')])] if donut else []) + out[1:]


def part_pane(*first):
    """The tab of a part that a click selected: what is of its own, then its
    letters, its background and its shadow."""
    return lambda: [*first, ('Font', '', font_rows()), ('Text Background', '', objects.FILL), ('Shadow', '', shadow())]


ALIGN = ('Alignment', '', [('Alignment', [('toggle', 'Align Left', 'format-justify-left', True),
                                          ('toggle', 'Center', 'format-justify-center', False),
                                          ('toggle', 'Align Right', 'format-justify-right', False),
                                          ('toggle', 'Justify', 'format-justify-fill', False)], [])])
PLACE = ('Position', '', [spin('Width', 'cm', 7.3, 2), spin('X', 'cm', 1.1, 2), spin('Y', 'cm', 5.4, 2)])


# What each scene shows: the tabs in place of Chart, Axis, Series and
# Arrange, the pane of each, and the chart on the canvas.
def scene(tabs, drawn, **pane):
    return {'tabs': tabs, 'chart': drawn, 'panes': {k.replace('_', '-'): v for k, v in pane.items()}}


USUAL = ('chart', 'axis', 'series', 'arrange')
SHOWS = {
    'column': scene(USUAL, picture(), chart=chart_pane, axis=value_axis, series=series_pane),
    'large': scene(USUAL, picture('line'), chart=lambda: chart_pane('line', large=True)),
    'category': scene(USUAL, picture(), axis=category_axis),
    'line': scene(USUAL, picture('line'), chart=lambda: chart_pane('line'), series=lambda: series_pane('line', opened=True)),
    'stacked': scene(USUAL, picture('stacked-column'), series=lambda: series_pane('stacked-column', opened=True)),
    'pie': scene(('chart', 'wedges', 'arrange'), picture('pie'), chart=lambda: chart_pane('pie'), wedges=wedges_pane),
    'donut': scene(('chart', 'segments', 'arrange'), picture('donut'), chart=lambda: chart_pane('donut'),
                   segments=lambda: wedges_pane(True)),
    'scatter': scene(USUAL, picture('scatter'), series=lambda: series_pane('scatter')),
    'bubble': scene(USUAL, picture('bubble'), axis=lambda: value_axis(('Value (X)', 'Value (Y)')),
                    series=lambda: series_pane('bubble')),
    'two-axis': scene(('chart', 'series', 'style'), picture('two-axis'),
                      series=lambda: series_pane('two-axis', 'Rent'), style=series_style),
    'two-axes': scene(USUAL, picture('two-axis'),
                      axis=lambda: value_axis(('Value (Y1)', 'Value (Y2)', 'Category (X)'), lines=False)),
    'radar': scene(USUAL, picture('radar'), chart=lambda: chart_pane('radar'), axis=radial_axis),
    'deep': scene(USUAL, picture('stacked-column', deep=True),
                  chart=lambda: chart_pane('stacked-column', '3D Stacked Column', True), axis=lambda: value_axis(deep=True)),
    'moving': scene(USUAL, picture('column', moving=True), chart=lambda: chart_pane('column', 'Interactive Column', moving=True)),
    'one': scene(('chart', 'series', 'style'), picture(part='series'), series=lambda: series_pane(which='Rent', opened=True),
                 style=series_style),
    'one-line': scene(('chart', 'series', 'style'), picture('line'), style=lambda: series_style('line')),
    'legend': scene(('style', 'arrange'), picture(part='legend'), arrange=lambda: [PLACE], style=lambda: [
        ('Font', '', font_rows()), ('Text Background', '', objects.FILL), ('Fill', '', objects.FILL),
        ('Stroke', '', line_rows('Stroke', 'None')), ('Shadow', '', shadow())]),
    'linked': scene(USUAL, picture(), chart=lambda: chart_pane(linked=True)),
    'title': scene(('chart', 'title', 'arrange'), picture(part='title'), title=part_pane(ALIGN)),
    'axis-labels': scene(('chart', 'labels'), picture(part='axis-labels'), labels=part_pane(category_axis()[2])),
    'value-labels': scene(('chart', 'labels'), picture(part='labels'), labels=part_pane(
        ('Value Labels', '', [*format_rows(), combo('Position', 'Outside'), switch('Fit Automatically', True)]))),
    'errors': scene(('chart', 'error-bars'), picture(part='errors'), error_bars=lambda: [
        ('Bar Style', '', [combo('Ends', 'Crossbar'), *line_rows('Line', width=0.75, shaded=False)]), ('Shadow', '', shadow())]),
    'trend': scene(('chart', 'trendline'), picture(part='trend'), trendline=lambda: [
        ('Stroke', '', line_rows('Stroke', width=2, shaded=False)), ('Shadow', '', shadow(on=True))]),
    'reference': scene(('chart', 'reference-line'), picture(part='reference'), reference_line=lambda: [
        ('Stroke', '', line_rows('Stroke', width=1.75, shaded=False)), ('Shadow', '', shadow(on=True))]),
}
TITLES = {'wedges': 'Wedges', 'segments': 'Segments', 'labels': 'Labels', 'title': 'Title', 'error-bars': 'Error Bars',
          'trendline': 'Trendline', 'reference-line': 'Reference Line'}
canvas.OBJECTS.update({f'chart-{name}': show['chart'] for name, show in SHOWS.items()})
_shown = 'column'


def tabs():
    return SHOWS[_shown]['tabs']


def picture_shown():
    return f'chart-{_shown}'


def pane(key):
    """The groups of a tab of a chart, as the scene shows it."""
    context, _, name = key.partition('.')
    if context != 'chart' or name == 'arrange' and 'arrange' not in SHOWS[_shown]['panes']:
        return None
    build = SHOWS[_shown]['panes'].get(name) or SHOWS['column']['panes'][name]
    return build()


def showing(name, build):
    """The window that `build` makes, with the chart and the tabs of SHOWS."""
    def made(win):
        global _shown
        old, _shown = _shown, name
        try:
            build(win)
        finally:
            _shown = old
    return made


# ---------------------------------------------------------------- popovers


def _kinds(kinds, deep, colors=None):
    grid = Gtk.Grid(row_spacing=6, column_spacing=6)
    for n, (name, how) in enumerate(kinds):
        item = vbox(drawing(78, 50, lambda cr, w, h, k=how: _sample(cr, w, h, k, colors, deep)),
                    label(name, 'tiny', xalign=0.5), spacing=2)
        grid.attach(classes(Gtk.Button(child=item), 'flat', 'chip-button'), n % 4, n // 4, 1, 1)
    return grid


def types_popover(*groups):
    """The kinds of chart by their pictures, for the row Chart Type."""
    box = vbox(spacing=8)
    for title, kinds, deep in zip(('2D', '3D', 'Interactive'), groups, (False, True, False)):
        box.append(label(title, 'heading'))
        box.append(_kinds(kinds, deep))
    return _pop(box)


def chart_popover():
    """The Chart button of the header bar: the kinds of a tab, in a page for
    each scheme of colours."""
    pages = Adw.Carousel(spacing=12)
    for colors in SCHEMES:
        pages.append(_kinds(FLAT, False, colors))
    switch_ = toggle_group([(n, n, None, None) for n in ('2D', '3D', 'Interactive')], 0, None, homogeneous=True)
    return _pop(switch_, pages, Adw.CarouselIndicatorDots(carousel=pages))


def colors_popover():
    """The sets of colours of Desk: plain ones, gradients and textures."""
    def plain(n):
        shift = [COLORS[(i + n) % 6] for i in range(6)]
        light = [tuple(c + (1 - c) * 0.45 for c in color) for color in shift]
        gray = [(v, v, v) for v in (0.2, 0.33, 0.46, 0.59, 0.72, 0.85)]
        one = [tuple(c + (1 - c) * i * 0.14 for c in COLORS[n % 6]) for i in range(6)]
        return (shift, light, one, gray)[0 if n < 2 else 1 if n < 4 else 3 if n == 4 else 2]
    def shade(cr, w, h, n):
        for i in range(6):
            for s in range(10):
                c = COLORS[(i + n) % 6]
                cr.set_source_rgb(*[v + (1 - v) * (0.55 - s * 0.055) for v in c])
                cr.rectangle(i * w / 6, s * h / 10, w / 6 + 0.5, h / 10 + 0.5)
                cr.fill()
    def texture(cr, w, h, n):
        for i in range(6):
            cr.save()
            cr.rectangle(i * w / 6, 0, w / 6, h)
            cr.clip()
            objects._texture(cr, w, h, (i + n) % 6)
            cr.restore()
    sets = Adw.Carousel(spacing=12)
    for first in (0, 6):
        sets.append(_grid([drawing(120, 24, lambda cr, w, h, n=n: _strip(cr, w, h, plain(n % 7)))
                           for n in range(first, first + 6)], 2))
    return _pop(_small('Colors'), sets, Adw.CarouselIndicatorDots(carousel=sets), _small('Gradients'),
                _grid([drawing(120, 24, lambda cr, w, h, n=n: shade(cr, w, h, n)) for n in range(6)], 2),
                _small('Textures'),
                _grid([drawing(120, 24, lambda cr, w, h, n=n: texture(cr, w, h, n)) for n in range(6)], 2))


def style_dialog(win):
    """What a new style of a chart keeps: the look of every series that the
    style can have, or of those that the chart shows."""
    d = Adw.AlertDialog(heading='Create Chart Style', body='Which series does the style take its look from?')
    first = Gtk.CheckButton(active=True, valign=Gtk.Align.CENTER)
    second = Gtk.CheckButton(group=first, valign=Gtk.Align.CENTER)
    d.set_extra_child(kit.group(None, action_row('All Series Styles (6)', prefix=first),
                                action_row('Only the Series Shown (3)', prefix=second)))
    d.add_response('cancel', 'Cancel')
    d.add_response('create', 'Create')
    d.set_response_appearance('create', Adw.ResponseAppearance.SUGGESTED)
    tag(d, 'dialog.chart-style')
    d.present(win)


# As that of the other objects, then what is of a chart.
MENU = [['Cut', 'Copy', 'Copy as PDF', 'Paste', 'Duplicate', 'Delete'], ['Lock', 'Group', 'Ungroup'],
        ['Bring to Front', 'Bring Forward', 'Send Backward', 'Send to Back'],
        [('Align Objects', [['Left', 'Center', 'Right'], ['Top', 'Middle', 'Bottom']]),
         ('Distribute Objects', [['Evenly', 'Horizontally', 'Vertically']])],
        ['Copy Style', 'Paste Style', 'Add Link…'], ['Edit Chart Data'], ['Hide Title', 'Hide Legend', 'Show Border']]

# ------------------------------------------------------- the data of a chart


def _sheet(cr, w, _h):
    """The cells of the data editor, with the bars of a table."""
    cols, cw, rh, ox, oy = 9, 86, 24, 40, 20
    cr.set_source_rgb(1, 1, 1)
    cr.paint()
    cr.set_source_rgb(0.93, 0.93, 0.94)
    cr.rectangle(0, 0, w, oy)
    cr.rectangle(0, oy, ox, 400)
    cr.fill()
    cr.rectangle(ox, oy, w, rh)
    cr.rectangle(ox, oy, cw, 400)
    cr.set_source_rgb(0.965, 0.967, 0.975)
    cr.fill()
    cr.set_line_width(0.8)
    cr.set_source_rgb(0.82, 0.82, 0.84)
    for i in range(cols + 1):
        cr.move_to(ox + i * cw, 0)
        cr.line_to(ox + i * cw, 400)
    for i in range(9):
        cr.move_to(0, oy + i * rh)
        cr.line_to(w, oy + i * rh)
    cr.stroke()
    for i in range(cols):
        _text(cr, ox + i * cw + 38, 3.5, 'ABCDEFGHI'[i], SANS, 8, color=(0.35, 0.35, 0.37))
    for c, name in enumerate(MONTHS):
        _text(cr, ox + (c + 1) * cw + 8, oy + 5, name, SANS + ' Bold', 9)
    for r, (name, values) in enumerate(SERIES):
        y = oy + (r + 1) * rh
        cr.set_source_rgb(*COLORS[r])
        _rr(cr, 7, y + 6, 12, 12, 3)
        cr.fill()
        _text(cr, 24, y + 5, str(r + 2), SANS, 8, color=(0.35, 0.35, 0.37))
        _text(cr, ox + 8, y + 5, name, SANS + ' Bold', 9)
        for c, v in enumerate(values):
            _text(cr, ox + (c + 1) * cw + 8, y + 5, f'{int(v * 100):,}', SANS, 9)
    for r in (0, *range(len(SERIES) + 1, 7)):       # the empty rows after the data too
        _text(cr, 24, oy + r * rh + 5, str(r + 1), SANS, 8, color=(0.35, 0.35, 0.37))
    cr.set_source_rgb(*ACCENT)
    cr.set_line_width(2)
    cr.rectangle(ox + cw, oy + 2 * rh, cw, rh)
    cr.stroke()


def data_editor():
    """The data of the chart, in a pane under the document: the chart shows
    each value as it is typed."""
    top = hbox(label('Chart Data', 'heading'), expand(),
               toggle_group([('rows', 'Rows as Series', None, None), ('columns', 'Columns as Series', None, None)], 0,
                            'chart.data.series'),
               icon_button('window-close', 'Close', 'chart.data.close'), spacing=8, margin_top=6, margin_bottom=6,
               margin_start=12, margin_end=8)
    grid = drawing(200, 190, _sheet, hexpand=True)
    grid.set_content_width(200)
    return tag(vbox(Gtk.Separator(), top, grid), 'chart.data')


ROW_MENU = [['Add Row Above', 'Add Row Below'], ['Cut', 'Copy', 'Paste'], ['Delete Row']]


def references(cr, x, y, w, h):
    """The cells of each series of the chart, in its colour, on the table."""
    picture(button=False)(cr, x, y, w, h)
    ox, oy, rh = x - 200, y - 226, 24
    for (row, n) in ((1, 0), (4, 1), (6, 2)):
        top = oy + row * rh
        cr.set_source_rgba(*COLORS[n], 0.9)
        cr.rectangle(ox - 26, top, 24, rh)
        cr.fill()
        _text(cr, ox - 23, top + 5.5, str(row + 1), SANS + ' Bold', 8, color=(1, 1, 1))
        cr.set_source_rgb(1, 1, 1)
        cr.move_to(ox - 12, top + 10)
        cr.line_to(ox - 5, top + 10)
        cr.line_to(ox - 8.5, top + 14)
        cr.close_path()
        cr.fill()
        cr.set_source_rgba(*COLORS[n], 0.16)
        cr.rectangle(ox + 104, top, 288, rh)
        cr.fill_preserve()
        cr.set_source_rgb(*COLORS[n])
        cr.set_line_width(2)
        cr.stroke()
        for px, py in ((ox + 104, top), (ox + 392, top + rh)):
            cr.arc(px, py, 4, 0, 2 * math.pi)
            cr.fill()
        cr.rectangle(ox + 0.5, top, 103, rh)
        cr.set_line_width(1.2)
        cr.stroke()


canvas.OBJECTS['chart-references'] = references
SERIES_MENU = [[{'title': 'Rent'}, 'Delete Series']]


def references_bar():
    """The bar at the foot while the cells of a chart are chosen."""
    bar = hbox(menu_button(text='Plot Rows as Series', tip='What a Series Is', cid='chart.plot',
                           menu=menu_model(['Plot Rows as Series', 'Plot Columns as Series'], ['Share X Values'])),
               label('Drag over cells to add a series, or drag the dots of one to change its cells', 'dimmed', hexpand=True,
                     xalign=0.5, ellipsize=kit.Pango.EllipsizeMode.END),
               classes(Gtk.Button(label='Done'), 'suggested-action'), spacing=10)
    classes(bar, 'toolbar')
    return tag(bar, 'chart.references')


# The scenes of phase C5: the number, the name, the title, what of SHOWS
# they show, and the tab.
SCENES = [
    (530, 'format-chart-category', 'the category axis of a chart', 'category', 'axis'),
    (531, 'format-chart-line', 'a line chart', 'line', 'chart'),
    (532, 'format-chart-line-series', 'the series of a line chart', 'line', 'series'),
    (533, 'format-chart-stacked-series', 'the series of a stacked chart', 'stacked', 'series'),
    (534, 'format-chart-pie', 'a pie chart', 'pie', 'chart'),
    (535, 'format-chart-pie-wedges', 'the wedges of a pie chart', 'pie', 'wedges'),
    (536, 'format-chart-donut', 'a donut chart', 'donut', 'chart'),
    (537, 'format-chart-donut-segments', 'the segments of a donut chart', 'donut', 'segments'),
    (538, 'format-chart-scatter-series', 'the series of a scatter chart', 'scatter', 'series'),
    (539, 'format-chart-bubble-series', 'the series of a bubble chart', 'bubble', 'series'),
    (540, 'format-chart-bubble-axis', 'the axes of a bubble chart', 'bubble', 'axis'),
    (541, 'format-chart-two-axes', 'the axes of a 2-axis chart', 'two-axes', 'axis'),
    (542, 'format-chart-two-axis-series', 'a series of a 2-axis chart', 'two-axis', 'series'),
    (543, 'format-chart-radar', 'a radar chart', 'radar', 'chart'),
    (544, 'format-chart-radar-axis', 'the radial axis of a radar chart', 'radar', 'axis'),
    (545, 'format-chart-3d', 'a chart of 3D', 'deep', 'chart'),
    (546, 'format-chart-3d-axis', 'the axis of a chart of 3D', 'deep', 'axis'),
    (547, 'format-chart-interactive', 'an interactive chart', 'moving', 'chart'),
    (548, 'format-chart-large', 'a chart with too many points', 'large', 'chart'),
    (549, 'format-chart-one-series', 'one series selected', 'one', 'series'),
    (550, 'format-chart-series-style', 'the look of one series', 'one', 'style'),
    (551, 'format-chart-line-style', 'the look of one line', 'one-line', 'style'),
    (552, 'format-chart-legend', 'the legend selected', 'legend', 'style'),
    (553, 'format-chart-legend-arrange', 'the place of the legend', 'legend', 'arrange'),
    (554, 'format-chart-title', 'the title selected', 'title', 'title'),
    (555, 'format-chart-axis-labels', 'the labels of an axis selected', 'axis-labels', 'labels'),
    (556, 'format-chart-value-labels', 'the labels of a series selected', 'value-labels', 'labels'),
    (557, 'format-chart-error-bars', 'the error bars selected', 'errors', 'error-bars'),
    (558, 'format-chart-trendline', 'a trendline selected', 'trend', 'trendline'),
    (559, 'format-chart-reference-line', 'a reference line selected', 'reference', 'reference-line'),
]
