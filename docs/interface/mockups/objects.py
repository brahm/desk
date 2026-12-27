# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""The panes and the marks of the objects that phase C2 builds (B-182).

panes.py holds the controls the apps had on 17 December 2026. This page
holds what the surveys of Pages, Keynote and Numbers 16.0 ask for besides
them (B-124, corpus/pages-survey.tsv): the panes of the kinds of object
that had no picture, the ready fills, strokes and shadows, and what an
object shows on the canvas. plan.py draws them in the three apps.

A pane is a list of groups, in the form of panes.PANES, and a row may also
be a function that builds its widget. The styles, frames, brushes and
shapes drawn here are of Desk, not of iWork (D-011).
"""
import math

import gi

gi.require_version('Gtk', '4.0')
gi.require_version('Adw', '1')
from gi.repository import Adw, Gtk, Pango  # noqa: E402

import canvas
import kit
import panes
import parts
from canvas import ACCENT, SANS, SERIF, _handles, _photo, _rr, _text
from kit import (action_row, button_row, classes, color_box, dropdown, expand, expander_row, group, hbox,
                 icon_button, label, menu_button, tag,
                 text_button, toggle_group, vbox)

# ---------------------------------------------------------------- controls


def drawing(w, h, draw, **kw):
    """A small picture of `w` by `h`."""
    area = Gtk.DrawingArea(content_width=w, content_height=h, valign=Gtk.Align.CENTER, **kw)
    area.set_draw_func(lambda _a, cr, aw, ah: draw(cr, aw, ah))
    return area


def style_pages():
    """The twelve styles in two pages of six, and the dots that turn them.
    The + of an empty place keeps the style of the object."""
    pages = Adw.Carousel(spacing=12)
    pages.append(parts.style_chips())
    more = hbox(spacing=6, halign=Gtk.Align.CENTER)
    more.append(icon_button('list-add', 'Create Style'))
    pages.append(more)
    return vbox(pages, Adw.CarouselIndicatorDots(carousel=pages), spacing=2)


def ready(title, items, tip, cid, control=None):
    """A row with its menu, and the button of the ready ones beside it."""
    def build():
        button = menu_button(icon='view-grid', tip=tip, cid=cid, popover=POPOVERS[cid]())
        return action_row(title, suffix=[control() if control else dropdown(items), button])
    return build


def shadow_row(active=False):
    return ready('Shadow', None, 'Ready Shadows', 'insp.ready-shadows',
                 lambda: Gtk.Switch(active=active, valign=Gtk.Align.CENTER))


def slider(title, value, text):
    """A slider with the field that says the same value."""
    def build():
        s = Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, 0, 100, 1)
        s.set_value(value)
        s.set_size_request(110, -1)
        return action_row(title, suffix=[s, label(text, 'numeric', 'dimmed')])
    return build


def file_row(name):
    return lambda: action_row('File', subtitle=name, prop=True, suffix=text_button('Replace…'))


def transport():
    """Rewind, play and fast forward, as one row."""
    return action_row('Controls', suffix=hbox(
        icon_button('media-seek-backward', 'Rewind'), icon_button('media-playback-start', 'Play'),
        icon_button('media-seek-forward', 'Fast Forward'), spacing=2))


def _trim(cr, w, h):
    cr.set_source_rgba(0.5, 0.5, 0.5, 0.18)
    _rr(cr, 0, 6, w, h - 12, 6)
    cr.fill()
    a, b = w * 0.12, w * 0.8
    cr.set_source_rgba(*ACCENT, 0.3)
    cr.rectangle(a, 6, b - a, h - 12)
    cr.fill()
    cr.set_source_rgb(*ACCENT)
    for x in (a, b):
        _rr(cr, x - 4, 2, 8, h - 4, 4)
        cr.fill()


def trim_rows(title, poster):
    """Edit Movie or Edit Sound: closed at first in the app, drawn open."""
    def build():
        bar = action_row('Trim', suffix=drawing(210, 32, _trim))
        rows = [bar, action_row('Start', suffix=label('00:00:05.250', 'numeric')),
                action_row('Stop', suffix=label('00:00:38.400', 'numeric'))]
        if poster:
            s = Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, 0, 100, 1)
            s.set_value(18)
            s.set_size_request(110, -1)
            rows.append(action_row('Poster Frame', suffix=[s, label('00:00:08.120', 'numeric', 'dimmed')]))
        return expander_row(title, *rows, expanded=True)
    return build


def image_list():
    """The images of a gallery: dragged to change their order."""
    out = []
    for n, name in enumerate(('store-south.jpg', 'team.jpg', 'warehouse.jpg')):
        photo = drawing(44, 32, lambda cr, w, h: _photo(cr, 0, 0, w, h))
        row = action_row(name, prefix=photo, suffix=label('Shown', 'dimmed') if n == 0 else None)
        row.add_prefix(Gtk.Image(icon_name='list-drag-handle-symbolic'))
        out.append(row)
    out.append(action_row('3 images', suffix=hbox(icon_button('list-add', 'Add Images'),
                                                  icon_button('list-remove', 'Remove'), spacing=2)))
    return out


def connection_kind():
    return action_row('Connection', suffix=toggle_group(
        [('straight', 'Straight', None, None), ('curved', 'Curved', None, None),
         ('corner', 'Corner', None, None)], 1))


# ------------------------------------------------------------------- panes

FILL_ITEMS = ['Color Fill', 'No Fill', 'Gradient Fill', 'Advanced Gradient Fill', 'Image Fill', 'Tinted Image Fill']
STROKE_ITEMS = ['Solid', 'None', 'Picture Frame']
FILL = [ready('Fill', FILL_ITEMS, 'Ready and Saved Fills', 'insp.ready-fills'),
        ('Fill Color', [('icon', 'Fill Color', 'color', False)], [])]
EMPTY = ['Different Values']


def stroke(kind='Solid'):
    items = [kind] + [i for i in STROKE_ITEMS if i != kind]
    rows = [ready('Stroke', items, 'Ready Strokes', 'insp.ready-strokes')]
    if kind == 'Solid':
        rows += [('Stroke Color', [('icon', 'Stroke Color', 'color', False)], []),
                 ('Stroke Width', [('spin', 'Stroke Width', 'pt', 1, 0)], [])]
    return rows


def effects(on=False):
    if not on:
        return [shadow_row(), ('Reflection', [('switch', 'Reflection', False)], []),
                slider('Opacity', 100, '100 %')]
    return [shadow_row(True),
            ('Shadow Kind', [('combo', 'Shadow Kind', 'Drop Shadow')], []),
            ('Shadow Color', [('icon', 'Shadow Color', 'color', False)], []),
            ('Shadow Angle', [('spin', 'Shadow Angle', '°', 315, 0)], []),
            ('Shadow Offset', [('spin', 'Shadow Offset', 'pt', 4, 0)], []),
            ('Shadow Blur', [('spin', 'Shadow Blur', 'pt', 6, 0)], []),
            ('Shadow Opacity', [('spin', 'Shadow Opacity', '%', 75, 0)], []),
            ('Reflection', [('switch', 'Reflection', True)], []),
            slider('Reflection Opacity', 50, '50 %'),
            slider('Opacity', 100, '100 %')]


def words(on=False):
    rows = [('Title', [('switch', 'Title', on)], [])]
    if on:
        rows.append(('Title Position', [('combo', 'Title Position', 'Top')], []))
    return rows + [('Caption', [('switch', 'Caption', on)], [])]


def styles(name):
    return ('Object Styles', '', [(name, [('icon', 'Style Commands', 'view-more', False)], []), style_pages])


def said(title='Description'):
    return (title, '', [(title, [('entry', title, '')], [])])


def arrange(*left_out, original=False, off=(), add=()):
    """The Arrange tab of a kind of object: that of an image, without the
    groups and the rows that iWork 16.0 does not give the kind."""
    out = []
    for title, flag, rows in panes.PANES['image.arrange']:
        rows = [(*r, 'off') if r[0] in off or title in off else r
                for r in rows if r[0] not in left_out and r[0] != 'Alpha' and (original or r[0] != 'Original Size')]
        if title not in left_out and rows:
            out.append((title, flag, rows))
        out += [extra for after, extra in add if after == title]
    return out


LINE_POSITION = ('Position', '', [(name, [('spin', name, 'cm', value, 1)], []) for name, value in
                                  (('Start X', 8.5), ('Start Y', 12.0), ('End X', 14.5), ('End Y', 14.0))]
                 + [('Rotate', [('spin', 'Rotate', '°', 0, 0)], []),
                    ('Flip', [('icon', 'Flip Horizontally', 'object-flip-horizontal', False),
                              ('icon', 'Flip Vertically', 'object-flip-vertical', False)], [])])
CONNECTION = ('Connection', '', [connection_kind,
                                 ('Start Offset', [('spin', 'Start Offset', 'pt', 0, 0)], []),
                                 ('End Offset', [('spin', 'End Offset', 'pt', 0, 0)], [])])
SMALLER = ('File Size', '', [
    ('Reduce Media', [('button', 'Reduce', 'Reduce')], ['Removes the parts outside the start and stop']),
    ('Optimize for Phones and Tablets', [('button', 'Optimize', 'Optimize')], [])])


def media(kind):
    """The tab of a movie or of a sound. In Desk Slides it also says when
    the media starts and whether it goes on over the next slides."""
    movie = kind == 'Movie'
    rows = [file_row('store-opening.mp4' if movie else 'interview.m4a'), transport, slider('Volume', 80, '80 %')]
    if not movie:
        rows.append(('Edit Recording', [('button', 'Edit…', 'Edit…')], []))
    return [
        (kind, '', rows),
        ('Playing', '', [trim_rows(f'Edit {kind}', movie), ('Repeat', [('combo', 'Repeat', 'None')], [])]),
        ('Slideshow', 'slides', [(f'Start {kind} on Click', [('switch', '', True)], []),
                                 (f'Play {kind} Across Slides', [('switch', '', False)], [])]),
        said(), SMALLER]


SHAPE = ('Shape', '', [('Star Points', [('spin', 'Star Points', '', 5, 0)], []),
                       ('Inner Radius', [('spin', 'Inner Radius', '%', 38, 0)], [])])

PANES = {
    'shape.style': [styles('Basic (default)'), ('Graphic', '', FILL + stroke() + effects() + words()), SHAPE],
    'effects.style': [styles('Basic*'), ('Graphic', '', FILL + [
        ready('Stroke', ['Picture Frame', 'None', 'Solid'], 'Ready Strokes', 'insp.ready-strokes'),
        ready('Frame', None, 'Frames', 'insp.frames', lambda: label('Gallery', 'dimmed')),
        slider('Frame Thickness', 60, '60 %')] + effects(True) + words(True)), SHAPE],
    'image.style': [styles('No style'), ('Graphic', '', stroke('None') + effects() + words())],
    'image.image': [
        ('Image', '', [file_row('landscape.jpg')]),
        ('Mask and Transparency', '', [
            ('Edit Mask', [('button', 'Edit', 'Edit')], ['Shows only a part of the picture']),
            ('Mask Shape', [('combo', 'Mask Shape', 'Rectangle')], []),
            ('Instant Alpha', [('button', 'Take Out a Color', 'Take Out a Color')], [])]),
        ('Adjustments', '', [
            slider('Exposure', 50, '0'), slider('Saturation', 50, '0'),
            ('Enhance', [('button', 'Enhance', 'Enhance')], []),
            ('Adjust Image…', [('button', 'Adjust Image…', 'Adjust Image…')], []),
            ('Reset Image', [('button', 'Reset Image', 'Reset Image')], [])]),
        said(),
        ('File Size', '', [('Reduce File Size', [('button', 'Reduce', 'Reduce')],
                            ['Removes what the mask hides'])])],
    'line.style': [styles('Basic (default)'), ('Graphic', '', [
        ready('Stroke', ['Solid', 'None'], 'Line Styles', 'insp.line-styles'),
        ('Stroke Color', [('icon', 'Stroke Color', 'color', False)], []),
        ('Stroke Width', [('spin', 'Stroke Width', 'pt', 2, 0)], []),
        ready('Start of the Line', None, 'Line Ends', 'insp.line-start', lambda: label('None', 'dimmed')),
        ready('End of the Line', None, 'Line Ends', 'insp.line-ends', lambda: label('Arrow', 'dimmed'))]
        + effects() + words())],
    'line.arrange': arrange('Metrics', 'Placeholder', add=[('Arrange', LINE_POSITION)]),
    'connection.arrange': arrange('Metrics', 'Placeholder',
                                  add=[('Arrange', CONNECTION), ('Arrange', LINE_POSITION)]),
    'locked.arrange': arrange(),
    'movie.style': [styles('No style'), ('Graphic', '', stroke('None') + effects() + words())],
    'movie.movie': media('Movie'),
    'movie.arrange': arrange(original=True),
    'sound.sound': media('Sound'),
    'sound.arrange': arrange('Width', 'Height', 'Constrain Proportions', 'Rotate', 'Flip', 'Group', 'Placeholder'),
    'equation.style': [
        ('Equation', '', [('Edit Equation', [('button', 'Edit…', 'Edit…')], []),
                          ('Size', [('spin', 'Size', 'pt', 11, 0)], []),
                          ('Color', [('icon', 'Color', 'color', False)], [])]),
        ('Graphic', '', stroke('None') + effects() + words())],
    'equation.arrange': arrange('Placeholder', off=['Constrain Proportions']),
    'gallery.gallery': [
        ('Appearance', '', [('Title', [('switch', 'Title', False)], []),
                            ('Caption', [('switch', 'Caption', True)], []),
                            ('Caption Text', [('combo', 'Caption Text', 'One for Each Image')], [])]),
        ('Images', '', [image_list]),
        said('Image Description')],
    'gallery.arrange': arrange('Placeholder', off=['Rotate', 'Flip']),
    'group.arrange': arrange('Placeholder', add=[('Link', ('Title and Caption', '', words()))]),
    'drawing.style': [styles('No style'), ('Graphic', '', stroke('None') + effects() + words())],
    'drawing.drawing': [('Drawing', '', [
        ('Edit Drawing', [('button', 'Edit', 'Edit')], ['Or double click the drawing']),
        ('Animate Drawing', [('switch', 'Animate Drawing', True)], []),
        ('Duration', [('spin', 'Duration', 's', 3, 1)], []),
        ('Loop', [('switch', 'Loop', False)], []),
        ('Preview', [('button', 'Play', 'Play')], [])])],
    'drawing.arrange': arrange(original=True),
    'model.style': [('Graphic', '', stroke('None') + effects() + words())],
    'model.object': [
        ('3D Object', '', [
            file_row('package.glb'),
            ('Turn', [('spin', 'Turn', '°', 30, 0)], []), ('Tip', [('spin', 'Tip', '°', 20, 0)], []),
            ('Roll', [('spin', 'Roll', '°', 0, 0)], []),
            ('Reset Rotation', [('button', 'Reset', 'Reset')], []),
            ('Animation', [('button', 'Play', 'Play')], ['Plays how the object moves, over and over'])]),
        said()],
    'model.arrange': arrange(),
    'pictured.style': [
        ('Object Styles', '', [('Multiple Object Types', [], ['No styles'])]),
        ('Graphic', '', stroke('None') + [
            ('Shadow', [('combo', 'Shadow', 'Different Values')], []),
            ('Reflection', [('switch', 'Reflection', False)], []), slider('Opacity', 100, '100 %')] + words())],
}


def _different(rows):
    """The fields of a selection whose values differ: empty, and dimmed."""
    def row(name, unit):
        entry = Gtk.Entry(text='…', width_chars=8, valign=Gtk.Align.CENTER, xalign=1)
        classes(entry, 'dimmed')
        return lambda: action_row(name, subtitle=unit, suffix=entry)
    return [row(name, unit) for name, unit in rows]


def mixed_arrange():
    out = arrange('Metrics', 'Placeholder')
    metrics = _different([('X', 'cm'), ('Y', 'cm'), ('Width', 'cm'), ('Height', 'cm')])
    metrics += [('Constrain Proportions', [('combo', 'Constrain Proportions', 'Different Values')], []),
                ('Rotate', [('spin', 'Rotate', '°', 0, 0)], []),
                ('Flip', [('icon', 'Flip Horizontally', 'object-flip-horizontal', False),
                          ('icon', 'Flip Vertically', 'object-flip-vertical', False)], [])]
    out.insert(1, ('Metrics', '', metrics))
    return out


PANES['mixed.arrange'] = PANES['pictured.arrange'] = mixed_arrange()

# The tabs of each kind, its title over them, and the tabs in their order.
KINDS = {
    'effects': ('Shape', ['style']),
    'line': ('Line', ['style', 'arrange']),
    'connection': ('Connection Line', ['arrange']),
    'locked': ('Shape', ['arrange']),
    'movie': ('Movie', ['style', 'movie', 'arrange']),
    'sound': ('Sound', ['sound', 'arrange']),
    'equation': ('Equation', ['style', 'arrange']),
    'gallery': ('Image Gallery', ['gallery', 'arrange']),
    'group': ('Group', ['arrange']),
    'drawing': ('Drawing', ['style', 'drawing', 'arrange']),
    'model': ('3D Object', ['style', 'object', 'arrange']),
    'pictured': ('Objects', ['style', 'arrange']),
    'mixed': ('Arrange', ['arrange']),
}
# The tabs that the pane shows for a kind, when they are not those drawn:
# the shape with every effect on and the connection line keep their others.
TABS = {'effects': ['style', 'text', 'arrange'], 'connection': ['style', 'arrange']}
OTHER = {'effects.text': 'shape.text', 'effects.arrange': 'shape.arrange', 'connection.style': 'line.style'}


# ---------------------------------------------------------------- popovers


def _pop(*children, spacing=8):
    pop = Gtk.Popover()
    pop.set_child(vbox(*children, spacing=spacing, margin_top=12, margin_bottom=12, margin_start=12,
                       margin_end=12))
    return pop


def _grid(widgets, columns, space=6):
    grid = Gtk.Grid(row_spacing=space, column_spacing=space)
    for i, w in enumerate(widgets):
        button = Gtk.Button(child=w)
        classes(button, 'flat', 'chip-button')
        grid.attach(button, i % columns, i // columns, 1, 1)
    return grid


def _small(text):
    return label(text, 'dimmed', 'tiny')


GRADIENTS = [('#99c1f1', '#1a5fb4'), ('#8ff0a4', '#26a269'), ('#f9f06b', '#e66100'), ('#f66151', '#813d9c'),
             ('#ffffff', '#9a9996'), ('#5e5c64', '#241f31')]


def fills_popover():
    """The ready fills: the colours of the GNOME palette, gradients and
    pictures of Desk, those the person saved, and none."""
    colors = [color_box(c, 'palette-cell') for row in parts.PALETTE[::2] for c in row]
    images = [drawing(40, 30, lambda cr, w, h, n=n: _texture(cr, w, h, n)) for n in range(6)]
    gradients = [color_box(f'linear-gradient(180deg, {a}, {b})', 'palette-cell', w=40, h=30) for a, b in GRADIENTS]
    saved = [color_box(c, 'palette-cell', w=40, h=30) for c in ('#3d5373', '#cdab8f')]
    return _pop(
        hbox(label('Current Fill', 'heading'), expand(), color_box('#1c71d8', 'palette-cell', w=40)),
        _small('Colors'), _grid(colors, 9, 3), _small('Gradients'), _grid(gradients, 6),
        _small('Images'), _grid(images, 6),
        hbox(_small('Saved Fills'), expand(), icon_button('list-add', 'Save Fill')), _grid(saved, 6),
        classes(Gtk.Button(label='No Fill'), 'flat'))


def _texture(cr, w, h, n):
    base = ((0.80, 0.68, 0.56), (0.55, 0.60, 0.66), (0.93, 0.90, 0.82), (0.40, 0.55, 0.45),
            (0.30, 0.33, 0.45), (0.86, 0.87, 0.89))[n]
    cr.set_source_rgb(*base)
    cr.paint()
    cr.set_source_rgba(0, 0, 0, 0.16)
    cr.set_line_width(1.4)
    for i in range(-4, 12):
        if n % 3 == 0:
            cr.move_to(0, i * 5 + 2)
            cr.curve_to(w / 3, i * 5 - 2, w * 2 / 3, i * 5 + 6, w, i * 5 + 1)
        elif n % 3 == 1:
            cr.move_to(i * 7, 0)
            cr.line_to(i * 7 + h, h)
        else:
            cr.move_to(i * 6, 0)
            cr.line_to(i * 6, h)
            cr.move_to(0, i * 6)
            cr.line_to(w, i * 6)
        cr.stroke()


# The ten strokes of Desk: a name, and how the line is drawn.
STROKES = [('Solid', None), ('Square Dots', (2, 2)), ('Dashes', (6, 3)), ('Long Dashes', (11, 5)),
           ('Round Dots', (0, 5)), ('Chalk', 'chalk'), ('Thick Brush', 'brush'), ('Chisel Pen', 'chisel'),
           ('Dry Brush', 'dry'), ('Uneven Ink', 'ink')]


def _stroke(cr, w, h, kind, width=2.6):
    y = h / 2
    cr.set_source_rgb(0.2, 0.2, 0.22)
    cr.set_line_width(width)
    if kind is None or isinstance(kind, tuple):
        if kind:
            cr.set_dash([d * width / 2 for d in kind])
            cr.set_line_cap(1 if kind[0] == 0 else 0)
        cr.move_to(4, y)
        cr.line_to(w - 4, y)
        cr.stroke()
        cr.set_dash([])
        return
    for i in range(int(w - 8)):       # a brush: a line whose width changes
        t = i / (w - 8)
        thick = {'chalk': 2.6 + 0.9 * math.sin(i * 2.1), 'brush': 1 + 5 * math.sin(math.pi * t),
                 'chisel': 1.2 + 4 * t, 'dry': 3.6 + 1.2 * math.sin(i * 0.9),
                 'ink': 2.2 + 1.5 * math.sin(i * 0.22)}[kind]
        if kind in ('chalk', 'dry') and i % 7 == 3:
            continue
        cr.rectangle(4 + i, y - thick / 2, 1.2, thick)
    cr.fill()


def _stroke_rows(items, title):
    box = vbox(label(title, 'heading'), spacing=2)
    for n, (name, kind) in enumerate(items):
        row = hbox(drawing(110, 22, lambda cr, w, h, k=kind: _stroke(cr, w, h, k)), label(name), expand(),
                   *([Gtk.Image(icon_name='object-select-symbolic')] if n == 0 else []), spacing=12)
        box.append(classes(Gtk.Button(child=row), 'flat'))
    return box


def line_styles_popover():
    return _pop(_stroke_rows(STROKES, 'Line Styles'))


def _framed(cr, w, h, draw):
    cr.set_source_rgb(1, 1, 1)
    cr.rectangle(0, 0, w, h)
    cr.fill()
    draw(cr, w, h)


def strokes_popover():
    """Three widths of a line and three brushes, and none."""
    def one(kind, width):
        def draw(cr, w, h):
            cr.set_source_rgb(1, 1, 1)
            cr.rectangle(5, 5, w - 10, h - 10)
            cr.fill_preserve()
            cr.set_source_rgb(0.2, 0.2, 0.22)
            cr.set_line_width(width)
            if kind == 'rough':
                cr.set_dash([5, 1, 2, 1])
            elif kind == 'dots':
                cr.set_line_cap(1)
                cr.set_dash([0, width * 1.9])
            elif kind == 'dash':
                cr.set_dash([9, 3])
            cr.stroke()
            cr.set_dash([])
        return drawing(62, 46, draw)
    samples = [one(None, 1), one(None, 2.5), one(None, 5), one('dash', 2.5), one('dots', 4), one('rough', 5)]
    return _pop(label('Ready Strokes', 'heading'), _grid(samples, 3), classes(Gtk.Button(label='No Stroke'), 'flat'))


def shadows_popover():
    def one(dx, dy, blur, under=False):
        def draw(cr, w, h):
            for i in range(blur, 0, -1):
                cr.set_source_rgba(0, 0, 0, 0.30 / blur)
                if under:
                    cr.save()
                    cr.translate(w / 2, h - 7)
                    cr.scale(1, 0.18)
                    cr.arc(0, 0, 18 + i, 0, 2 * math.pi)
                    cr.restore()
                else:
                    _rr(cr, 12 + dx - i, 8 + dy - i, w - 24 + 2 * i, h - 20 + 2 * i, 3 + i)
                cr.fill()
            cr.set_source_rgb(0.21, 0.52, 0.89)
            _rr(cr, 12, 8, w - 24, h - 20, 3)
            cr.fill()
        return drawing(62, 46, draw)
    samples = [one(3, 3, 3), one(0, 4, 5), one(-3, 3, 3), one(0, 0, 7), one(0, 0, 4, True), one(5, 5, 2)]
    return _pop(label('Ready Shadows', 'heading'), _grid(samples, 3), classes(Gtk.Button(label='No Shadow'), 'flat'))


# The fourteen frames of Desk: a name, the colour of the frame, its width,
# and what is drawn on it.
FRAMES = [('Photo', (1, 1, 1), 5, 'foot'), ('Gallery', (0.13, 0.13, 0.14), 4, 'mat'), ('Classic', (0.47, 0.33, 0.2), 6, 'inner'),
          ('Metal', (0.65, 0.67, 0.7), 4, 'inner'), ('Tape', (1, 1, 1), 4, 'tape'), ('Thin', (0.3, 0.3, 0.32), 2, None),
          ('Double', (0.3, 0.3, 0.32), 2, 'inner'), ('Oak', (0.72, 0.55, 0.36), 6, None), ('Walnut', (0.33, 0.22, 0.16), 6, 'mat'),
          ('Linen', (0.92, 0.89, 0.83), 7, 'inner'), ('Stamp', (1, 1, 1), 5, 'holes'), ('Corners', (0.86, 0.87, 0.89), 5, 'corners'),
          ('Film', (0.13, 0.13, 0.14), 6, 'holes'), ('Rounded', (0.21, 0.52, 0.89), 4, 'round')]


def _frame(cr, w, h, frame):
    _name, col, t, extra = frame
    x, y, iw, ih = 6, 5, w - 12, h - 10
    cr.set_source_rgba(0, 0, 0, 0.18)
    _rr(cr, x - 1, y, iw + 2, ih + 2, 2)
    cr.fill()
    cr.set_source_rgb(*col)
    (_rr(cr, x, y, iw, ih, 7) if extra == 'round' else cr.rectangle(x, y, iw, ih))
    cr.fill()
    foot = 6 if extra == 'foot' else 0
    if extra == 'mat':
        cr.set_source_rgb(1, 1, 1)
        cr.rectangle(x + t, y + t, iw - 2 * t, ih - 2 * t)
        cr.fill()
        t += 3
    _photo(cr, x + t, y + t, iw - 2 * t, ih - 2 * t - foot)
    if extra == 'inner':
        cr.set_source_rgba(1, 1, 1, 0.75)
        cr.set_line_width(1)
        cr.rectangle(x + t - 1.5, y + t - 1.5, iw - 2 * t + 3, ih - 2 * t + 3)
        cr.stroke()
    elif extra == 'holes':
        cr.set_source_rgb(*((0.93, 0.93, 0.94) if col != (1, 1, 1) else (0.75, 0.77, 0.8)))
        for i in range(8):
            for yy in (y + 1.6, y + ih - 3.6):
                cr.rectangle(x + 3 + i * (iw - 6) / 8, yy, 2.4, 2)
        cr.fill()
    elif extra in ('tape', 'corners'):
        cr.set_source_rgba(*((0.93, 0.86, 0.6, 0.9) if extra == 'tape' else (0.25, 0.25, 0.28, 0.9)))
        for cx, cy in ((x + 4, y + 4), (x + iw - 4, y + 4), (x + 4, y + ih - 4), (x + iw - 4, y + ih - 4)):
            cr.rectangle(cx - 5, cy - 2.5, 10, 5) if extra == 'tape' else cr.arc(cx, cy, 4, 0, 2 * math.pi)
            cr.fill()


def frames_popover():
    items = []
    for f in FRAMES:
        items.append(vbox(drawing(62, 48, lambda cr, w, h, f=f: _frame(cr, w, h, f)),
                          label(f[0], 'tiny', xalign=0.5), spacing=2))
    return _pop(label('Frames', 'heading'), _grid(items, 5, 4))


ENDS = ['None', 'Arrow', 'Circle', 'Diamond', 'Open Arrow', 'Notched Arrow', 'Square', 'Open Square', 'Open Circle',
        'Reversed Arrow', 'Bar']


def _end(cr, w, h, name):
    """A line that ends at the right with one of the ends."""
    y, x = h / 2, w - 10
    cr.set_source_rgb(0.2, 0.2, 0.22)
    cr.set_line_width(2.4)
    cr.move_to(4, y)
    cr.line_to(x - (8 if name.startswith('Open') and name != 'Open Arrow' else 0), y)
    cr.stroke()
    points = {'Arrow': [(x + 5, y), (x - 7, y - 6), (x - 7, y + 6)],
              'Diamond': [(x + 5, y), (x - 1, y - 6), (x - 7, y), (x - 1, y + 6)],
              'Notched Arrow': [(x + 5, y), (x - 8, y - 6), (x - 4, y), (x - 8, y + 6)],
              'Square': [(x + 4, y - 5), (x - 6, y - 5), (x - 6, y + 5), (x + 4, y + 5)],
              'Open Square': [(x + 3, y - 5), (x - 7, y - 5), (x - 7, y + 5), (x + 3, y + 5)],
              'Reversed Arrow': [(x - 7, y), (x + 5, y - 6), (x + 5, y + 6)],
              'Open Arrow': [(x - 6, y - 6), (x + 4, y), (x - 6, y + 6)],
              'Bar': [(x, y - 7), (x, y + 7)]}.get(name)
    if points:
        cr.move_to(*points[0])
        for q in points[1:]:
            cr.line_to(*q)
        if name in ('Open Arrow', 'Bar'):
            cr.stroke()
        else:
            cr.close_path()
            cr.stroke() if name == 'Open Square' else cr.fill()
    elif name.endswith('Circle'):
        cr.arc(x - 2, y, 5.5, 0, 2 * math.pi)
        cr.stroke() if name.startswith('Open') else cr.fill()


def ends_popover():
    box = vbox(label('End of the Line', 'heading'), spacing=0)
    for name in ENDS:
        row = hbox(drawing(70, 20, lambda cr, w, h, n=name: _end(cr, w, h, n)), label(name), expand(),
                   *([Gtk.Image(icon_name='object-select-symbolic')] if name == 'Arrow' else []), spacing=12)
        box.append(classes(Gtk.Button(child=row), 'flat'))
    return _pop(box)


POPOVERS = {
    'insp.ready-fills': fills_popover, 'insp.ready-strokes': strokes_popover,
    'insp.ready-shadows': shadows_popover, 'insp.frames': frames_popover,
    'insp.line-styles': line_styles_popover, 'insp.line-ends': ends_popover, 'insp.line-start': ends_popover,
}

# The sixteen categories of the shape library, and icons that stand for the
# shapes of the ones in sight (D-052: free sets, or drawn for Desk).
CATEGORIES = ['Basic', 'Geometry', 'Objects', 'Animals', 'Nature', 'Food', 'Symbols', 'Education', 'Arts', 'Science',
              'People', 'Places', 'Activities', 'Transportation', 'Work', 'Ornaments', 'My Shapes']
SECTIONS = [
    ('Suggestions', ['desk-fill', 'starred', 'emote-love', 'go-next', 'desk-comment', 'weather-clear'], None),
    ('Basic', ['desk-textbox', 'list-remove', 'go-next', 'desk-fill', 'desk-stroke', 'media-record', 'pan-up',
               'media-playback-start', 'desk-animate', 'starred', 'desk-comment', 'object-flip-horizontal'], None),
    ('My Shapes', ['desk-bookmark', 'view-pin'], ['Seal', 'Marker']),
]


def shapes_popover():
    """The shape library: a row of categories that scrolls sideways, and
    one list with a title for each. A click on a category takes the list
    to it. A shape of My Shapes shows its name."""
    search = Gtk.SearchEntry(placeholder_text='Search Shapes')
    cats = hbox(spacing=2)
    for n, name in enumerate(CATEGORIES):
        b = Gtk.ToggleButton(label=name, active=n == 0)
        cats.append(classes(b, 'flat'))
    row = Gtk.ScrolledWindow(child=cats, vscrollbar_policy=Gtk.PolicyType.NEVER, propagate_natural_height=True)
    row.set_size_request(330, -1)
    body = vbox(spacing=6)
    for title, icons, names in SECTIONS:
        head = hbox(label(title, 'heading'), expand())
        if title == 'Suggestions':
            head.append(classes(Gtk.Button(label='Reset'), 'flat'))
        body.append(head)
        items = []
        for i, icon in enumerate(icons):
            image = Gtk.Image(icon_name=icon + '-symbolic', pixel_size=26, margin_top=8, margin_bottom=8,
                              margin_start=10, margin_end=10)
            items.append(vbox(image, label(names[i], 'tiny', xalign=0.5)) if names else image)
        body.append(_grid(items, 6, 4))
    tools = hbox(text_button('Connection Line', None, None, 'flat'), text_button('Pen', None, None, 'flat'),
                 text_button('Drawing', None, None, 'flat'), spacing=2)
    return _pop(search, row, body, Gtk.Separator(), tools)


# ------------------------------------------------------------------ dialogs


def _histogram(cr, w, h):
    cr.set_source_rgba(0.5, 0.5, 0.5, 0.12)
    _rr(cr, 0, 0, w, h, 8)
    cr.fill()
    for col, mid, peak in (((0.88, 0.11, 0.14), 0.62, 0.7), ((0.20, 0.82, 0.48), 0.5, 0.85), (ACCENT, 0.36, 0.75)):
        cr.set_source_rgba(*col, 0.45)
        cr.move_to(0, h)
        for i in range(101):
            t = i / 100
            v = peak * math.exp(-((t - mid) / 0.2) ** 2) + 0.12 * math.exp(-((t - 0.9) / 0.06) ** 2)
            cr.line_to(t * w, h - v * (h - 10))
        cr.line_to(w, h)
        cr.close_path()
        cr.fill()


def _markers(cr, w, _h):
    cr.set_source_rgba(0.5, 0.5, 0.5, 0.5)
    cr.rectangle(0, 3, w, 2)
    cr.fill()
    for x, col in ((0.06, 0.1), (0.5, 0.5), (0.94, 0.95)):
        cr.set_source_rgb(col, col, col)
        cr.move_to(x * w, 0)
        cr.line_to(x * w + 7, 14)
        cr.line_to(x * w - 7, 14)
        cr.close_path()
        cr.fill_preserve()
        cr.set_source_rgb(0.4, 0.4, 0.42)
        cr.set_line_width(1)
        cr.stroke()


def adjust_dialog(win):
    """Adjust Image: the histogram of the three colours, the three markers
    of the levels, and the ten adjustments."""
    levels = vbox(drawing(380, 110, _histogram, hexpand=True), drawing(380, 16, _markers, hexpand=True), spacing=2)
    middle = [slider(n, 50, '0') for n in ('Exposure', 'Brightness', 'Contrast', 'Saturation')]
    left = [slider(n, 0, '0') for n in ('Highlights', 'Shadows', 'Sharpness', 'De-noise')]
    tone = [slider(n, 50, '0') for n in ('Temperature', 'Tint')]
    page = Adw.PreferencesPage()
    top = group('Levels', cid='adjust.levels', suffix=text_button('Auto Levels', None, None, 'flat'))
    top.add(levels)
    page.add(top)
    page.add(group('Adjustments', *[b() for b in middle + left + tone], cid='adjust.values'))
    page.add(group(None, button_row('Enhance'), button_row('Reset Image'), cid='adjust.actions'))
    d = Adw.Dialog(title='Adjust Image', content_width=430, content_height=860)
    view = Adw.ToolbarView(content=page)
    view.add_top_bar(Adw.HeaderBar())
    d.set_child(view)
    tag(d, 'dialog.adjust')
    d.present(win)


def _wave(cr, w, h):
    cr.set_source_rgba(0.5, 0.5, 0.5, 0.12)
    _rr(cr, 0, 0, w, h, 8)
    cr.fill()
    a, b = w * 0.1, w * 0.86
    cr.set_source_rgba(*ACCENT, 0.18)
    cr.rectangle(a, 0, b - a, h)
    cr.fill()
    for i in range(int(w / 4)):
        x = i * 4 + 2
        v = abs(math.sin(i * 0.7) * math.sin(i * 0.13 + 1)) * 0.75 + 0.06
        cr.set_source_rgb(*(ACCENT if a < x < b else (0.6, 0.6, 0.62)))
        cr.rectangle(x, h / 2 - v * h / 2, 2, v * h)
        cr.fill()
    for x in (a, b):
        cr.set_source_rgb(*ACCENT)
        _rr(cr, x - 4, 0, 8, h, 4)
        cr.fill()
    cr.set_source_rgb(0.88, 0.11, 0.14)
    cr.rectangle(w * 0.42, 0, 2, h)
    cr.fill()


def record_dialog(win):
    """Record Audio after a recording: the waveform between the two ends of
    the trim, with their times, and the commands of the recording."""
    d = Adw.Dialog(title='Record Audio', content_width=460)
    play = icon_button('media-playback-start', 'Play')
    record = icon_button('media-record', 'Record Again')
    classes(record, 'destructive-action')
    body = vbox(
        label('00:14.2', 'title-1', 'numeric', xalign=0.5), drawing(420, 90, _wave, hexpand=True),
        hbox(label('00:03.1', 'numeric', 'dimmed'), expand(), label('00:29.8', 'numeric', 'dimmed')),
        hbox(expand(), play, record, text_button('Trim'), text_button('Delete'), expand(), spacing=8),
        spacing=14, margin_top=12, margin_bottom=20, margin_start=20, margin_end=20)
    bar = Adw.HeaderBar(show_end_title_buttons=False, show_start_title_buttons=False)
    bar.pack_start(Gtk.Button(label='Cancel'))
    bar.pack_end(classes(Gtk.Button(label='Insert'), 'suggested-action'))
    view = Adw.ToolbarView(content=body)
    view.add_top_bar(bar)
    d.set_child(view)
    tag(d, 'dialog.record')
    d.present(win)


# --------------------------------------------------------------- on the page

BLUE = (0.11, 0.44, 0.85)


def _shape(cr, x, y, w, h, text='2027 target'):
    cr.set_source_rgb(*BLUE)
    _rr(cr, x, y, w, h, 10)
    cr.fill()
    if text:
        _text(cr, x, y + h / 2 - 9, text, SANS + ' Bold', 10, width=w, color=(1, 1, 1), align=Pango.Alignment.CENTER)


def _dot(cr, x, y, fill=(1, 1, 1), radius=4, line=ACCENT):
    cr.arc(x, y, radius, 0, 2 * math.pi)
    cr.set_source_rgb(*fill)
    cr.fill_preserve()
    cr.set_source_rgb(*line)
    cr.set_line_width(1.2)
    cr.stroke()


def _round_button(cr, x, y, radius, icon):
    cr.set_source_rgba(0.12, 0.12, 0.13, 0.82)
    cr.arc(x, y, radius, 0, 2 * math.pi)
    cr.fill()
    cr.set_source_rgb(1, 1, 1)
    s = radius * 0.45
    if icon in ('play', 'left', 'right'):
        d = -1 if icon == 'left' else 1
        cr.move_to(x - d * s * 0.6, y - s)
        cr.line_to(x + d * s * 0.8, y)
        cr.line_to(x - d * s * 0.6, y + s)
        if icon == 'play':
            cr.close_path()
            cr.fill()
        else:
            cr.set_line_width(2)
            cr.stroke()
    elif icon == 'speaker':
        cr.rectangle(x - s * 1.1, y - s * 0.4, s * 0.6, s * 0.8)
        cr.move_to(x - s * 0.5, y - s * 0.4)
        cr.line_to(x + s * 0.2, y - s)
        cr.line_to(x + s * 0.2, y + s)
        cr.line_to(x - s * 0.5, y + s * 0.4)
        cr.close_path()
        cr.fill()
        cr.set_line_width(1.6)
        for q in (0.55, 0.95):
            cr.arc(x + s * 0.2, y, s * q, -0.8, 0.8)
            cr.stroke()


def draw_effects(cr, x, y, w, h):
    """A shape in a frame, with its title, its shadow, its reflection and
    its caption."""
    _text(cr, x, y, 'Target', SANS + ' Bold', 8, width=w, align=Pango.Alignment.CENTER)
    y, high = y + 15, h * 0.62
    cr.set_source_rgba(0, 0, 0, 0.22)
    _rr(cr, x + 14, y + 4, w - 20, high, 4)
    cr.fill()
    cr.set_source_rgb(0.13, 0.13, 0.14)
    cr.rectangle(x + 10, y, w - 20, high)
    cr.fill()
    cr.set_source_rgb(1, 1, 1)
    cr.rectangle(x + 15, y + 5, w - 30, high - 10)
    cr.fill()
    _shape(cr, x + 20, y + 10, w - 40, high - 20)
    for i in range(12):
        cr.set_source_rgba(0.13, 0.13, 0.14, 0.3 * (1 - i / 12))
        cr.rectangle(x + 10, y + high + 2 + i, w - 20, 1)
        cr.fill()
    _text(cr, x, y + high + 16, 'Orders in 2027', SANS, 7.5, width=w, color=(0.35, 0.35, 0.35),
          align=Pango.Alignment.CENTER)
    _handles(cr, x + 10, y, w - 20, high)


def draw_line(cr, x, y, w, h):
    cr.set_source_rgb(0.2, 0.2, 0.22)
    cr.set_line_width(2.5)
    cr.move_to(x + 6, y + 12)
    cr.line_to(x + w - 14, y + h - 18)
    cr.stroke()
    cr.save()
    cr.translate(x + w - 6, y + h - 12)
    cr.rotate(math.atan2(h - 30, w - 20))
    cr.move_to(2, 0)
    cr.line_to(-12, -6)
    cr.line_to(-12, 6)
    cr.close_path()
    cr.fill()
    cr.restore()
    _dot(cr, x + 6, y + 12)
    _dot(cr, x + w - 4, y + h - 11)


def draw_connection(cr, x, y, w, h):
    bw, bh = w * 0.4, h * 0.34
    _shape(cr, x, y, bw, bh, 'Order')
    _shape(cr, x + w - bw, y + h - bh, bw, bh, 'Delivery')
    cr.set_source_rgb(0.2, 0.2, 0.22)
    cr.set_line_width(2.2)
    x1, y1, x2, y2 = x + bw / 2, y + bh, x + w - bw, y + h - bh / 2
    cr.move_to(x1, y1)
    cr.curve_to(x1, y1 + h * 0.4, x1 + w * 0.1, y2, x2 - 8, y2)
    cr.stroke()
    cr.move_to(x2, y2)
    cr.line_to(x2 - 11, y2 - 5)
    cr.line_to(x2 - 11, y2 + 5)
    cr.close_path()
    cr.fill()
    _dot(cr, x1, y1, BLUE)
    _dot(cr, x2, y2, BLUE)
    _dot(cr, x1 + w * 0.05, y1 + h * 0.33, (0.2, 0.82, 0.48), line=(0.15, 0.6, 0.35))


def draw_locked(cr, x, y, w, h):
    _shape(cr, x, y, w, h)
    cr.set_source_rgb(0.45, 0.45, 0.47)
    cr.set_line_width(1.6)
    for hx, hy in ((0, 0), (0.5, 0), (1, 0), (0, 0.5), (1, 0.5), (0, 1), (0.5, 1), (1, 1)):
        for d in (-1, 1):
            cr.move_to(x + hx * w - 3.5, y + hy * h - 3.5 * d)
            cr.line_to(x + hx * w + 3.5, y + hy * h + 3.5 * d)
    cr.stroke()


def draw_movie(cr, x, y, w, h):
    _photo(cr, x, y, w, h)
    _round_button(cr, x + w / 2, y + h / 2, 17, 'play')
    _handles(cr, x, y, w, h)


def draw_sound(cr, x, y, w, h):
    cx, cy = x + w / 2, y + h / 2
    _round_button(cr, cx, cy, 20, 'speaker')
    cr.set_source_rgb(*ACCENT)
    cr.set_line_width(2.4)
    cr.arc(cx, cy, 23.5, 0, 2 * math.pi)
    cr.stroke()


def draw_equation(cr, x, y, w, h):
    _text(cr, x, y + h * 0.3, '<i>M</i> = <i>R</i> − (<i>C</i><sub>f</sub> + <i>C</i><sub>v</sub>)', SERIF, 15,
          width=w, markup=True, align=Pango.Alignment.CENTER)
    top, high = y + h * 0.22, h * 0.42
    cr.set_source_rgb(*ACCENT)
    cr.set_line_width(1.2)
    cr.rectangle(x + 4, top, w - 8, high)
    cr.stroke()
    for hx in (x + 4, x + w - 4):
        _dot(cr, hx, top + high / 2)


def draw_gallery(cr, x, y, w, h):
    high = h - 26
    _photo(cr, x, y, w, high)
    _round_button(cr, x + 15, y + high / 2, 10, 'left')
    _round_button(cr, x + w - 15, y + high / 2, 10, 'right')
    _text(cr, x, y + high + 2, 'The new store, in March', SANS, 7.5, width=w, color=(0.35, 0.35, 0.35),
          align=Pango.Alignment.CENTER)
    for i in range(3):
        cr.set_source_rgba(0.2, 0.2, 0.2, 0.85 if i == 1 else 0.3)
        cr.arc(x + w / 2 + (i - 1) * 9, y + h - 5, 2.4, 0, 2 * math.pi)
        cr.fill()
    _handles(cr, x, y, w, high)


def draw_gallery_empty(cr, x, y, w, h):
    cr.set_source_rgb(0.87, 0.88, 0.89)
    cr.rectangle(x, y, w, h)
    cr.fill()
    cr.save()
    _rr(cr, x + w / 2 - 17, y + h * 0.24, 34, 25, 4)
    cr.clip()
    _photo(cr, x + w / 2 - 17, y + h * 0.24, 34, 25)
    cr.restore()
    _text(cr, x, y + h * 0.24 + 32, 'Drag images here', SANS, 8.5, width=w, color=(0.35, 0.35, 0.35),
          align=Pango.Alignment.CENTER)
    cr.set_source_rgb(*ACCENT)
    cr.arc(x + w - 15, y + h - 15, 10, 0, 2 * math.pi)
    cr.fill()
    cr.set_source_rgb(1, 1, 1)
    cr.rectangle(x + w - 20, y + h - 16, 10, 2)
    cr.rectangle(x + w - 16, y + h - 20, 2, 10)
    cr.fill()
    _handles(cr, x, y, w, h)


def draw_group(cr, x, y, w, h):
    _photo(cr, x, y, w * 0.72, h * 0.8)
    _shape(cr, x + w * 0.5, y + h * 0.55, w * 0.5, h * 0.45, 'New')
    _handles(cr, x, y, w, h)


def draw_inside_group(cr, x, y, w, h):
    _photo(cr, x, y, w * 0.72, h * 0.8)
    _shape(cr, x + w * 0.5, y + h * 0.55, w * 0.5, h * 0.45, 'New')
    cr.set_source_rgb(0.6, 0.6, 0.62)
    cr.set_line_width(1)
    cr.rectangle(x - 3, y - 3, w + 6, h + 6)
    cr.stroke()
    _handles(cr, x + w * 0.5, y + h * 0.55, w * 0.5, h * 0.45)


def draw_drawing(cr, x, y, w, h):
    cr.set_line_cap(1)
    for col, thick, pts in (((0.11, 0.44, 0.85), 3.4, (0.08, 0.7, 0.2, 0.05, 0.42, 0.2, 0.5, 0.62)),
                            ((0.9, 0.38, 0.0), 3.4, (0.42, 0.75, 0.6, 0.3, 0.75, 0.35, 0.92, 0.2)),
                            ((0.15, 0.64, 0.41), 6, (0.1, 0.88, 0.35, 0.78, 0.65, 0.98, 0.92, 0.84))):
        cr.set_source_rgb(*col)
        cr.set_line_width(thick)
        p = [(x + pts[i] * w, y + pts[i + 1] * h) for i in range(0, 8, 2)]
        cr.move_to(*p[0])
        cr.curve_to(*p[1], *p[2], *p[3])
        cr.stroke()
    cr.set_line_cap(0)
    _handles(cr, x, y, w, h)


def draw_model(cr, x, y, w, h):
    cx, cy, s = x + w / 2, y + h / 2, h * 0.4
    a, b = s * 0.92, s * 0.5
    for col, pts in (((0.96, 0.78, 0.52), ((0, -s), (a, -b), (0, 0), (-a, -b))),
                     ((0.85, 0.6, 0.32), ((-a, -b), (0, 0), (0, s), (-a, b))),
                     ((0.68, 0.45, 0.22), ((a, -b), (0, 0), (0, s), (a, b)))):
        cr.set_source_rgb(*col)
        cr.move_to(cx + pts[0][0], cy + pts[0][1])
        for q in pts[1:]:
            cr.line_to(cx + q[0], cy + q[1])
        cr.close_path()
        cr.fill()
    _handles(cr, x, y, w, h)
    _dot(cr, cx, cy, (1, 1, 1), 9)
    cr.set_source_rgb(*ACCENT)
    cr.set_line_width(1.6)
    cr.arc(cx, cy, 4.5, 0.6, 5.6)
    cr.stroke()


def draw_pictured(cr, x, y, w, h):
    _photo(cr, x, y, w * 0.55, h * 0.62)
    _handles(cr, x, y, w * 0.55, h * 0.62)
    _shape(cr, x + w * 0.62, y + h * 0.45, w * 0.38, h * 0.5, 'New')
    _handles(cr, x + w * 0.62, y + h * 0.45, w * 0.38, h * 0.5)


def draw_mixed(cr, x, y, w, h):
    draw_equation(cr, x, y - h * 0.18, w, h)
    _photo(cr, x + w * 0.2, y + h * 0.5, w * 0.6, h * 0.5)
    _handles(cr, x + w * 0.2, y + h * 0.5, w * 0.6, h * 0.5)


def draw_mask(cr, x, y, w, h):
    """The mask mode: what the mask hides is dimmed, the mask has a dashed
    outline and eight black handles."""
    _photo(cr, x, y, w, h)
    mx, my, mw, mh = x + w * 0.3, y + h * 0.12, w * 0.58, h * 0.72
    cr.set_source_rgba(1, 1, 1, 0.62)
    cr.set_fill_rule(1)
    cr.rectangle(x, y, w, h)
    cr.rectangle(mx, my, mw, mh)
    cr.fill()
    cr.set_fill_rule(0)
    cr.set_source_rgb(0.1, 0.1, 0.1)
    cr.set_line_width(1.2)
    cr.set_dash([4, 3])
    cr.rectangle(mx, my, mw, mh)
    cr.stroke()
    cr.set_dash([])
    for hx, hy in ((0, 0), (0.5, 0), (1, 0), (0, 0.5), (1, 0.5), (0, 1), (0.5, 1), (1, 1)):
        cr.rectangle(mx + hx * mw - 3.5, my + hy * mh - 3.5, 7, 7)
    cr.fill()


def draw_alpha(cr, x, y, w, h):
    """Instant Alpha: the colour taken out so far shows tinted, inside the
    circle of the drag."""
    _photo(cr, x, y, w, h)
    cr.save()
    cr.rectangle(x, y, w, h * 0.5)
    cr.clip()
    cr.set_source_rgba(0.88, 0.2, 0.75, 0.35)
    cr.paint()
    cr.restore()
    cr.set_source_rgb(1, 1, 1)
    cr.set_line_width(2)
    cr.arc(x + w * 0.35, y + h * 0.26, 16, 0, 2 * math.pi)
    cr.stroke()
    _handles(cr, x, y, w, h)


def draw_points(cr, x, y, w, h):
    """A shape whose points are being edited: squares for corners, circles
    for curves, red for the one selected, and small ones to add a point."""
    p = [(x + 8, y + h * 0.75), (x + w * 0.3, y + h * 0.12), (x + w * 0.92, y + h * 0.3), (x + w * 0.72, y + h * 0.95)]
    c1, c2 = (x + w * 0.52, y - h * 0.14), (x + w * 0.88, y + h * 0.02)
    cr.set_source_rgba(*BLUE, 0.55)
    cr.move_to(*p[0])
    cr.line_to(*p[1])
    cr.curve_to(*c1, *c2, *p[2])
    cr.line_to(*p[3])
    cr.close_path()
    cr.fill_preserve()
    cr.set_source_rgb(*ACCENT)
    cr.set_line_width(1.4)
    cr.stroke()
    cr.move_to(*p[1])
    cr.line_to(*c1)
    cr.stroke()
    _dot(cr, *c1, radius=3)
    for i in (0, 3):
        cr.rectangle(p[i][0] - 4, p[i][1] - 4, 8, 8)
        cr.set_source_rgb(1, 1, 1)
        cr.fill_preserve()
        cr.set_source_rgb(*ACCENT)
        cr.stroke()
    _dot(cr, *p[1], (0.88, 0.11, 0.14), 4.5, (0.65, 0.05, 0.1))
    _dot(cr, *p[2], radius=4.5)
    for a, b in ((0, 1), (2, 3), (3, 0)):
        _dot(cr, (p[a][0] + p[b][0]) / 2, (p[a][1] + p[b][1]) / 2, ACCENT, 2.4)


def draw_pen(cr, x, y, w, h):
    """A path being drawn with the pen: its points so far, and the line that
    goes to the pointer."""
    p = [(x + 6, y + h * 0.8), (x + w * 0.28, y + h * 0.2), (x + w * 0.62, y + h * 0.72)]
    cr.set_source_rgb(*ACCENT)
    cr.set_line_width(1.6)
    cr.move_to(*p[0])
    cr.line_to(*p[1])
    cr.curve_to(x + w * 0.42, y + h * 0.02, x + w * 0.44, y + h * 0.7, *p[2])
    cr.stroke()
    cr.set_dash([4, 3])
    cr.move_to(*p[2])
    cr.line_to(x + w * 0.9, y + h * 0.3)
    cr.stroke()
    cr.set_dash([])
    for at in p:
        _dot(cr, *at, radius=4.5)


GREEN = (0.15, 0.64, 0.41)


def draw_thread(cr, x, y, w, h):
    """Two text boxes of a thread: the one selected has its handles, the
    other a thin outline, and the last shows that its text does not fit."""
    half = h * 0.46
    for n, (by, text) in enumerate(((y, canvas.LOREM[2]), (y + h - half, canvas.LOREM[1]))):
        cr.save()
        cr.rectangle(x, by, w, half)
        cr.clip()
        _text(cr, x + 5, by + 3, text, SERIF, 8, width=w - 10)
        cr.restore()
        if n == 0:
            _handles(cr, x, by, w, half)
        else:
            cr.set_source_rgb(*GREEN)
            cr.set_line_width(1)
            cr.rectangle(x, by, w, half)
            cr.stroke()
            cr.rectangle(x + w / 2 - 6, by + half - 6, 12, 12)
            cr.set_source_rgb(1, 1, 1)
            cr.fill_preserve()
            cr.set_source_rgb(0.3, 0.3, 0.32)
            cr.stroke()
            cr.rectangle(x + w / 2 - 3.5, by + half - 0.8, 7, 1.6)
            cr.rectangle(x + w / 2 - 0.8, by + half - 3.5, 1.6, 7)
            cr.fill()
        cr.set_source_rgb(*GREEN)
        wide = 26 if n == 0 else 16
        _rr(cr, x - 8, by - 9, wide, 16, 8)
        cr.fill()
        _text(cr, x - 3, by - 8.5, f'{n + 1} ›' if n == 0 else '2', SANS + ' Bold', 8, color=(1, 1, 1))


def draw_anchor(cr, x, y, w, h):
    """The mark in the text of an object that moves with it."""
    _shape(cr, x, y, w, h)
    _handles(cr, x, y, w, h)
    ax, ay = x - w * 0.62, y + 4
    cr.set_source_rgb(*ACCENT)
    cr.arc(ax, ay, 5, 0, 2 * math.pi)
    cr.fill()
    cr.rectangle(ax - 1, ay + 3, 2, 13)
    cr.fill()


def draw_link(cr, x, y, w, h):
    """The badge of an object with a link, at its lower right corner."""
    _shape(cr, x, y, w, h)
    _handles(cr, x, y, w, h)
    cx, cy = x + w - 14, y + h - 14
    cr.set_source_rgb(1, 1, 1)
    cr.arc(cx, cy, 9.5, 0, 2 * math.pi)
    cr.fill()
    cr.set_source_rgb(*ACCENT)
    cr.arc(cx, cy, 8, 0, 2 * math.pi)
    cr.fill()
    cr.set_source_rgb(1, 1, 1)
    cr.set_line_width(1.6)
    cr.move_to(cx - 3, cy + 3)
    cr.line_to(cx + 3, cy - 3)
    cr.move_to(cx - 1.6, cy - 3)
    cr.line_to(cx + 3, cy - 3)
    cr.line_to(cx + 3, cy + 1.6)
    cr.stroke()


canvas.OBJECTS.update({
    'effects': draw_effects, 'line': draw_line, 'connection': draw_connection, 'locked': draw_locked,
    'movie': draw_movie, 'sound': draw_sound, 'equation': draw_equation, 'gallery': draw_gallery,
    'gallery-empty': draw_gallery_empty, 'group': draw_group, 'inside-group': draw_inside_group,
    'drawing': draw_drawing, 'model': draw_model, 'pictured': draw_pictured, 'mixed': draw_mixed,
    'mask': draw_mask, 'alpha': draw_alpha, 'points': draw_points, 'pen': draw_pen,
    'thread': draw_thread, 'anchor': draw_anchor, 'link': draw_link,
})


# The bar below an object while a mode is on: the mask, Instant Alpha, the
# place of an image of a gallery, and the points of a shape.
def bar(kind):
    scale = Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, 0, 100, 1)
    scale.set_value(40)
    scale.set_size_request(110, -1)
    done = classes(Gtk.Button(label='Done', valign=Gtk.Align.CENTER), 'suggested-action')
    kids = {
        'mask': lambda: [toggle_group([('mask', None, 'desk-crop', 'Move the Mask'),
                                       ('image', None, 'image-x-generic', 'Move the Image')], 0),
                         scale, text_button('Reset'), done],
        'alpha': lambda: [label('Click a color, and drag to take out more or less'), text_button('Reset'), done],
        'gallery-scale': lambda: [scale, done],
        'points': lambda: [label('Double-click a point to change its line. Drag a small point to add one.'), done],
        'pen': lambda: [label('Click to draw straight lines. Drag to draw curves.'), done],
    }[kind]()
    box = hbox(*kids, spacing=8)
    classes(box, 'osd', 'toolbar', 'object-bar')
    return tag(box, 'object.bar')


def comment_box():
    """A comment on a sheet or a slide itself, in the color of its author."""
    heading = hbox(vbox(label('Ana Souza', 'heading'), label('Today, 10:42', 'tiny'), hexpand=True),
                   *[classes(icon_button(icon, tip), 'flat', 'circular') for icon, tip in
                     (('go-previous', 'Previous Comment'), ('go-next', 'Next Comment'), ('user-trash', 'Delete Comment'))],
                   spacing=0)
    text = label('Check this number with finance.', wrap=True, xalign=0, yalign=0, vexpand=True)
    box = vbox(heading, text, spacing=4, width_request=240, height_request=140)
    return tag(classes(box, 'comment-box'), 'object.bar')


def place_middle(widget, area):
    """Put the box in the middle of the slide or of the sheet in sight."""
    over = widget.get_parent()

    def place(_over, child, rect):
        if child is not widget:
            return False
        _, natural = child.get_preferred_size()
        x, y, w, h = area.info.get('slide', (0, 0, over.get_width(), over.get_height()))
        rect.x, rect.y = int(x + (w - natural.width) / 2), int(y + (h - natural.height) / 2)
        rect.width, rect.height = natural.width, natural.height
        return True

    over.connect('get-child-position', place)


def place_bar(widget, area, foot=False):
    """Put the bar, an overlay of the canvas `area`, below the object,
    wherever the canvas drew it, or at the foot of the document."""
    over = widget.get_parent()

    def place(_over, child, rect):
        if child is not widget:
            return False
        _, natural = child.get_preferred_size()
        x, y, w, h = area.info.get('image', (0, 0, 0, 0))
        rect.x = int(max(12, min(x + w / 2 - natural.width / 2, over.get_width() - natural.width - 12)))
        lowest = over.get_height() - natural.height - 60
        if foot:
            rect.x = int((over.get_width() - natural.width) / 2)
        rect.y = int(lowest if foot else min(y + h + 14, lowest))
        rect.width, rect.height = natural.width, natural.height
        return True

    over.connect('get-child-position', place)


def settle_bar(_win):
    """The canvas says where the object is only once it was drawn."""
    kit.find('object.bar').get_parent().queue_allocate()


# The menu of the mark of a thread: the threads of the document, and the
# place of the box in its own.
THREAD_MENU = (['Results by region', 'Letter from the board', 'New Thread'],
               [('Layout Order', [['1', '2']]), 'Select All Text Boxes in the Thread'],
               ['Remove from the Thread'])
