# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""The window of the plan of 17 December 2026: one shell, three profiles.

The plan builds every function that two or three apps share once, in a
shared component, and an app is a profile (D-058, D-059,
docs/shared-components.md). These scenes draw window M+ (D-008) that way:
`window` is the one function that builds the window, and it asks the
profile of the app for everything that differs. No scene has code of its
own for an app.

The scenes are version P. Their ids are `<app>-p-<nn>-<name>`, and
`common-p-*` for what has no profile. `notes.tsv` says, for each scene,
what changes from the Desk of today, why, and the row that carries it.
"""
import gi

gi.require_version('Gtk', '4.0')
gi.require_version('Adw', '1')
from gi.repository import Adw, GLib, Gtk  # noqa: E402

import canvas
import cells
import charts
import kit
import objects
import panes
import parts
import proposals
import shell
import slides
import tables
import texts
import writer
from kit import (Scene, action_row, button_row, classes, combo_row, expand, group, hbox,
                 icon_button, label, menu_button, menu_model, page, spin_row, split_button,
                 switch_row, tag, text_button, toggle_group, vbox)
from extras import popup

FORMAT, DOCUMENT = shell.FORMAT, shell.DOCUMENT
ORGANIZE, SHEET, ANIMATE = shell.DATA, 'Sheet', 'Animate'

# ---------------------------------------------------------------- profiles

# The submenus of View that the three apps have, and its two last items.
GUIDES = ('Guides', [['Show Guides'], ['Clear All Guides']])
WHOLE = ['Fullscreen', ('Zoom', [['Zoom In', 'Zoom Out', 'Actual Size'], ['Zoom to Selection']])]

# What an app tells the shell. The keys are the list of
# docs/shared-components.md: the container, the buttons of the header bar,
# the pages of the sidebar, the levels of the Inspector, the views, the
# settings and the templates.
PROFILES = {
    'writer': {
        'surface': 'page',
        'add': ('document-new', 'Add page'),
        'modes': ['Pages', 'Table of contents', 'Styles', 'Comments', 'Search results'],
        'levels': [FORMAT, DOCUMENT],
        'zoom': '125%',
        'count': '26,171 words',
        'kinds': 'an OpenDocument text or a Pages document',
        'export': ['PDF…', 'Word…', 'EPUB…'],
        'comments': ('Sort by page', [('Page 6', [('Ana Souza', 'Today, 10:42', 'Check this number with finance.', '#f6d32d'),
                                                  ('Rui Lima', 'Yesterday', 'Deleted: “of the year”', '#99c1f1')]),
                                      ('Page 7', [('Ana Souza', '12 December', 'The photo needs a caption.', '#f6d32d')])]),
        'results': [('Page 6', None, 'heading'),
                    ('The cost of logistics fell', '…after the change of carrier…', None),
                    ('the cost per order', '…and the cost per order went…', None),
                    ('Page 9', None, 'heading'),
                    ('Cost by region', 'Table “Regions”, cell A1', None)],
        'recent': ['Annual report 2026', 'March minutes', 'Sales proposal'],
        'pages': ['Page Thumbnails', 'Table of Contents', 'Styles', 'Comments', 'Search Results'],
        'views': [['Ruler', GUIDES, 'Layout', 'Invisibles', 'Edit Page Templates', 'Document Warnings',
                   ('Author Color', [['Yellow', 'Green', 'Blue', 'Pink']]),
                   ('Change Markup', [['Markup', 'Markup Without Deletions', 'Final']])],
                  ['As Outline', 'Screen View', ('Text Size', [['Auto', 'Bigger', 'Smaller']])] + WHOLE,
                  ['Go to Page…', 'Previous Page', 'Next Page', 'First Page', 'Last Page',
                   ('Navigate By', [['Page', 'Section', 'Heading']])]],
    },
    'tables': {
        'surface': 'sheet',
        'add': None,
        'modes': ['Tables and charts', 'Table styles', 'Comments', 'Search results', 'Formula list'],
        'levels': [FORMAT, ORGANIZE, SHEET],
        'zoom': '100%',
        'count': None,
        'kinds': 'an OpenDocument spreadsheet or a Numbers spreadsheet',
        'export': ['PDF…', 'Excel…', 'CSV…'],
        'comments': ('Sort by sheet', [('Expenses', [('Ana Souza', 'Today, 10:42', 'F2: check this number with finance.', '#f6d32d'),
                                                     ('Rui Lima', 'Yesterday', 'B7: marketing rose in March.', '#99c1f1')]),
                                       ('Income', [('Ana Souza', '12 December', 'C1: this column needs a unit.', '#f6d32d')])]),
        'results': [('Expenses', None, 'heading'),
                    ('Cost of transport', 'Table “Fixed expenses”, cell A6', None),
                    ('Fixed cost by month', 'Chart, title', None),
                    ('Income', None, 'heading'),
                    ('Cost by region', 'Table “Regions”, cell A1', None)],
        'recent': ['Budget 2027', 'Cash flow'],
        'pages': ['Tables and Charts', 'Table Styles', 'Comments', 'Search Results', 'Formula List'],
        'views': [['Formula Bar', 'Ruler', GUIDES, 'Document Warnings',
                   ('Author Color', [['Yellow', 'Green', 'Blue', 'Pink']])], WHOLE],
    },
    'slides': {
        'surface': 'slide',
        'add': ('list-add', 'Add slide'),
        'modes': ['Navigator', 'Outline', 'Slide layouts', 'Comments', 'Search results'],
        'levels': [FORMAT, ANIMATE, DOCUMENT],
        'zoom': '62%',
        'count': None,
        'kinds': 'an OpenDocument presentation or a Keynote presentation',
        'export': ['PDF…', 'PowerPoint…'],
        'comments': ('Sort by slide', [('Slide 3', [('Ana Souza', 'Today, 10:42', 'Check this number with finance.', '#f6d32d'),
                                                    ('Rui Lima', 'Yesterday', 'A shorter title here.', '#99c1f1')]),
                                       ('Slide 5', [('Ana Souza', '12 December', 'The photo needs a caption.', '#f6d32d')])]),
        'results': [('Slide 2', None, 'heading'),
                    ('The cost of logistics fell', '…after the change of carrier…', None),
                    ('the cost per order', 'Presenter notes', None),
                    ('Slide 5', None, 'heading'),
                    ('Cost by region', 'Table, cell A1', None)],
        'recent': ['Launch plan', 'Sales meeting'],
        'pages': ['Navigator', 'Outline', 'Slide Layouts', 'Comments', 'Search Results'],
        'views': [['Light Table', 'Presenter Notes', 'Object List', 'Build Order'],
                  ['Go to Slide…', 'Previous Slide', 'Next Slide', 'First Slide', 'Last Slide'],
                  ['Ruler', GUIDES, 'Document Warnings', ('Author Color', [['Yellow', 'Green', 'Blue', 'Pink']])],
                  WHOLE],
    },
}

CONTEXT_TITLES = {'text': 'Text', 'shape': 'Shape', 'image': 'Image', 'table': 'Table',
                  'chart': 'Chart', 'slide': 'Slide', **{k: title for k, (title, _tabs) in objects.KINDS.items()}}


# ------------------------------------------------------------------- menus


def main_menu(app):
    """The main menu, as Desk Writer has it today, for the three apps: the
    profile gives the export formats, the views and the commands of its
    own. Saving is automatic, so there is no Save (D-001); what is not here
    the command search finds."""
    p = PROFILES[app]
    name = parts.APPS[app]['name']
    recent = ('Open Recent', [p['recent'], ['Clear List']])
    files = ['Save As…', 'Save as Template…', 'Browse Versions…', ('Export To', [p['export']]), 'Print…',
             'Set Password…', 'Lock Document', 'Language and Region…']
    if app == 'writer':
        files.append('Convert to Page Layout…')
    files.append('Reduce File Size…')
    return menu_model(
        ['New Document', 'Open…', recent], files,
        [('View', view_sections(app))], ['Search Commands…'],
        ['Preferences', 'Keyboard Shortcuts', 'Help', f'About {name}'])


def view_sections(app):
    """The View menu: the pages of the sidebar, and what the window shows,
    of the profile, up to the zoom (SF-04)."""
    p = PROFILES[app]
    return [[{'title': 'Sidebar'}] + p['pages'] + ['Spelling and Grammar']] + p['views']


def insert_menu(app, objects=False, add=False):
    """What Insert holds besides the object buttons; with `objects`, in a
    window below 720 px, the six objects too; with `add`, below 495 px, the
    Add button of the profile as its first row (D-070, D-267)."""
    obj = ['Table', 'Chart', 'Text box', 'Shape', 'Image, movie or sound…', 'Comment']
    line = ('Line', [['Straight', 'Arrow', 'Connection line']])
    if app == 'writer':
        rest = [[('Break', [['Page', 'Column', 'Section', 'Layout'], ['Captured pages…']]),
                 ('Field', [['Page number', 'Page count', 'Date and time', 'File name'],
                            ['Merge field']])],
                ['Footnote', 'Table of contents', 'Bookmark', 'Link…'],
                [('Formula', [['Sum', 'Average', 'Minimum', 'Maximum', 'Count', 'Product']]), line,
                 'Equation…', 'Image gallery', 'Web video…', 'Record audio…'],
                ['Special characters…', 'Choose…']]
    elif app == 'tables':
        rest = [['Sheet', ('Rows and columns', [['Row above', 'Row below'], ['Column before', 'Column after']])],
                [('Formula', [['Sum', 'Average', 'Minimum', 'Maximum', 'Count', 'Product'],
                              ['New formula']]),
                 'Date and time', 'Link…'],
                [line, 'Equation…', 'Image gallery', 'Web video…', 'Record audio…'],
                ['Special characters…', 'Choose…']]
    else:
        rest = [['Slide', 'Slide number', 'Date and time', 'Link…'],
                [('Formula', [['Sum', 'Average', 'Minimum', 'Maximum', 'Count', 'Product']]), line,
                 'Equation…', 'Image gallery', 'Web video…', 'Record audio…'],
                ['Special characters…', 'Choose…']]
    first = []
    if add and PROFILES[app]['add']:
        first = [[PROFILES[app]['add'][1]]]
        rest[0] = [r for r in rest[0] if r != 'Slide']      # Add slide stands for it
    return menu_model(*(first + ([obj] if objects else []) + rest))


CONTEXT_MENUS = {
    'text': [['Cut', 'Copy', 'Paste', 'Paste and Match Style'],
             ['Look Up', ('Spelling', [['Check spelling', 'Correct automatically']]),
              ('Substitutions', [['Smart quotes', 'Smart dashes', 'Links']])],
             ['Add Link…', 'Add Bookmark', 'Add Comment'],
             [('Font', [['Bold', 'Italic', 'Underline'], ['Bigger', 'Smaller']]),
              ('Paragraph Style', [['Body', 'Title', 'Heading']])]],
    'object': [['Cut', 'Copy', 'Paste', 'Duplicate', 'Delete'],
               ['Lock', 'Group', 'Ungroup'],
               ['Bring to Front', 'Bring Forward', 'Send Backward', 'Send to Back'],
               [('Align Objects', [['Left', 'Center', 'Right'], ['Top', 'Middle', 'Bottom']]),
                ('Distribute Objects', [['Evenly', 'Horizontally', 'Vertically']])],
               ['Copy Style', 'Paste Style', 'Add Link…', 'Add Comment'],
               ['Edit Mask', 'Replace Image…', 'Save to My Shapes…']],
    'cell': [['Cut', 'Copy', 'Paste', 'Paste Formula Results', 'Clear'],
             ['Add Row Above', 'Add Row Below', 'Delete Row'],
             ['Add Column Before', 'Add Column After', 'Delete Column'],
             ['Merge Cells', ('Autofill Cells', [['Fill down', 'Fill right', 'Fill up', 'Fill left']])],
             ['Sort Ascending', 'Sort Descending', 'Show Highlighting Rules…'],
             ['Add Comment']],
    'slide': [['Cut', 'Copy', 'Paste', 'Duplicate', 'Delete'],
              ['New Slide', 'Skip Slide'],
              [('Slide Layout', [['Title', 'Title and bullets', 'Photo', 'Blank']]),
               ('Transition', [['None', 'Dissolve', 'Magic Move']])],
              ['Edit Slide Layout', 'Add Comment']],
}


def menu_at(menu, x, y):
    """Opens a menu beside a point of the window."""
    def after(win):
        pop = Gtk.PopoverMenu.new_from_model(menu_model(*menu))
        texts._point(tag(pop, 'menu.open'), win, x, y)
    return after


def context_popover(kind, x, y):
    """Opens the context menu of the kind of thing under the pointer. The
    command register gives each kind its own menu (B-168); today one menu
    serves every selection."""
    def after(win):
        menu = {'thread': objects.THREAD_MENU, 'corrected': texts.CONTEXT_MENU, 'chart': charts.MENU, 'data-row': charts.ROW_MENU,
                'chart-series': charts.SERIES_MENU, **cells.MENUS}.get(kind) or CONTEXT_MENUS[kind]
        pop = Gtk.PopoverMenu.new_from_model(menu_model(*menu))
        pop.set_parent(win.get_content())
        pop.set_has_arrow(False)
        pop.set_halign(Gtk.Align.START)
        r = kit.Gdk.Rectangle()
        r.x, r.y, r.width, r.height = x, y, 1, 1
        pop.set_pointing_to(r)
        tag(pop, 'menu.context')
        pop.popup()
    return after


# -------------------------------------------------------------- header bar


def formula_button():
    return menu_button(icon='desk-function', tip='Insert formula', cid='head.function',
                       menu=menu_model(['Sum', 'Average', 'Minimum', 'Maximum', 'Count', 'Product'],
                                       ['New formula']))


def header(app, narrow=None, find=False, sidebar=True, inspector=True):
    """The header bar of the shell. The profile adds Add Page or Add Slide
    before Insert, the buttons of Tables after the objects, and Play."""
    p = PROFILES[app]
    hb = Adw.HeaderBar(decoration_layout=':close')
    hb.set_title_widget(tag(Adw.WindowTitle(title=parts.APPS[app]['doc'], subtitle='Documents'),
                            'head.title'))
    hb.pack_start(icon_button('sidebar-show', 'Sidebar', 'head.sidebar', toggle=True,
                              active=sidebar))
    if p['add'] and narrow != 'tiny':    # under 495 px the profile's Add is the first row of Insert
        icon, tip = p['add']
        if app == 'slides':
            hb.pack_start(menu_button(icon=icon, tip=tip, cid='head.add',
                                      popover=slides.masters_popover()))
        else:
            hb.pack_start(icon_button(icon, tip, 'head.add'))
    if narrow:
        hb.pack_start(menu_button(icon='desk-insert', tip='Insert menu', cid='head.insert', arrow=False,
                                  menu=insert_menu(app, objects=True, add=narrow == 'tiny')))
    else:
        hb.pack_start(menu_button(icon='desk-insert', text='Insert', tip='Insert menu',
                                  cid='head.insert', arrow=False, menu=insert_menu(app)))
        if app == 'tables':
            hb.pack_start(formula_button())
        for b in parts.insert_buttons():
            hb.pack_start(b)
        if app == 'tables':
            hb.pack_start(kit.spacer())
            hb.pack_start(menu_button(icon='desk-category', tip='Add category', cid='head.category',
                                      menu=menu_model(['Region', 'Product', 'Month'])))
            hb.pack_start(icon_button('desk-sheet', 'Pivot table', 'head.pivot'))
    hb.pack_end(menu_button(icon='open-menu', tip='Main menu', cid='head.menu', menu=main_menu(app)))
    hb.pack_end(icon_button('sidebar-show-right', 'Inspector', 'head.inspector', toggle=True,
                            active=inspector))
    tiny = narrow == 'tiny'      # under 495 px: Find stays in the main menu and on its shortcut
    if not tiny:
        hb.pack_end(icon_button('edit-find', 'Find', 'head.find', toggle=True, active=bool(find)))
    if app == 'slides' and tiny:
        hb.pack_end(icon_button('media-playback-start', 'Play', 'head.play'))
    elif app == 'slides':
        hb.pack_end(split_button(icon='media-playback-start', tip='Play', drop_tip='Slideshow options',
                                 cid='head.play', menu=slides.PLAY_MENU))
    if not narrow:
        hb.pack_end(icon_button('view-grid', 'Open documents', 'head.tabs'))
    return tag(hb, 'head.bar')


def find_bar(replace=False):
    """Find, and Find and Replace with its second row, under the header bar."""
    entry = Gtk.SearchEntry(placeholder_text='Find in document…', hexpand=True, text='cost')
    entry.set_max_width_chars(28)
    row1 = hbox(tag(entry, 'find.field'),
                tag(label('2 of 7', 'dimmed', 'numeric'), 'find.counter'),
                icon_button('go-up', 'Previous', 'find.previous'),
                icon_button('go-down', 'Next', 'find.next'),
                menu_button(icon='emblem-system', tip='Find options', cid='find.options',
                            menu=menu_model(['Find', 'Find and Replace'],
                                            ['Match case', 'Whole words'],
                                            ['Show all results in the sidebar'])),
                icon_button('window-close', 'Close', 'find.close'), spacing=6)
    rows = [row1]
    if replace:
        rep = Gtk.Entry(placeholder_text='Replace with…', hexpand=True)
        rep.set_max_width_chars(28)
        rows.append(hbox(tag(rep, 'find.replace-field'),
                         text_button('Replace', None, 'find.replace'),
                         text_button('Replace and Find', None, 'find.replace-find'),
                         text_button('Replace All', None, 'find.replace-all'), spacing=6))
    box = vbox(*rows, spacing=6, halign=Gtk.Align.CENTER, margin_top=6, margin_bottom=6)
    box.set_size_request(560, -1)
    wrap = Gtk.Box(halign=Gtk.Align.FILL)
    wrap.append(expand()), wrap.append(box), wrap.append(expand())
    classes(wrap, 'toolbar')
    return tag(wrap, 'find.bar')


# ----------------------------------------------------------------- sidebar


def _rows(items, cid, selected=None):
    """A plain list of the sidebar: (title, subtitle or None, css or None)."""
    lb = Gtk.ListBox(selection_mode=Gtk.SelectionMode.SINGLE)
    classes(lb, 'navigation-sidebar')
    for title, sub, css in items:
        if sub is None and css == 'heading':
            row = Gtk.ListBoxRow(activatable=False, selectable=False)
            row.set_child(label(title, 'heading', 'dimmed', 'tiny', margin_top=8, margin_start=4))
        else:
            row = Gtk.ListBoxRow()
            lab = label(title, *([css] if css else []), ellipsize=3)
            kids = [lab] if sub is None else [lab, label(sub, 'dimmed', 'tiny', ellipsize=3)]
            row.set_child(vbox(*kids, margin_top=5, margin_bottom=5, margin_start=4, margin_end=4))
        lb.append(row)
    if selected is not None:
        lb.select_row(lb.get_row_at_index(selected))
    sw = Gtk.ScrolledWindow(child=lb, hscrollbar_policy=Gtk.PolicyType.NEVER, vexpand=True)
    return tag(sw, cid)


def _foot(*buttons):
    bar = hbox(*buttons, spacing=4)
    classes(bar, 'toolbar', 'bottombar')
    return bar


def comments_page(app):
    """The comments of the document as cards, grouped by the page, the
    sheet or the slide, as the profile says, with the tracked changes in
    Writer."""
    by, groups = PROFILES[app]['comments']
    def card(author, when, text, color):
        dot = kit.color_box(color, 'swatch')
        dot.set_valign(Gtk.Align.START)
        head = hbox(dot, vbox(label(author, 'heading'), label(when, 'dimmed', 'tiny')), spacing=8)
        box = vbox(head, label(text, wrap=True, max_width_chars=22, xalign=0), spacing=6)
        classes(box, 'card')
        for side in ('top', 'bottom', 'start', 'end'):
            getattr(box, f'set_margin_{side}')(6)
        inner = vbox(box, margin_start=6, margin_end=6)
        box.set_margin_top(4)
        return inner
    body = vbox(*[w for where, cards in groups
                  for w in [label(where, 'heading', 'dimmed', 'tiny', margin_start=12, margin_top=10)]
                  + [card(*c) for c in cards]])
    sw = Gtk.ScrolledWindow(child=body, hscrollbar_policy=Gtk.PolicyType.NEVER, vexpand=True)
    foot = _foot(text_button('Add comment', None, 'side.comments.add', hexpand=True),
                 menu_button(icon='view-more', tip='Sort and filter', cid='side.comments.filter',
                             menu=menu_model([by, 'Sort by date'],
                                             [{'title': 'Show'}, 'All authors', 'Ana Souza', 'Rui Lima'])))
    return tag(shell.toolbar_view(sw, bottom=[foot]), 'side.comments')


def search_page(app):
    entry = Gtk.SearchEntry(text='cost', margin_start=8, margin_end=8, margin_top=6)
    opts = hbox(Gtk.CheckButton(label='Match case'), Gtk.CheckButton(label='Whole words'),
                spacing=4, margin_start=8)
    classes(opts, 'tiny')
    res = _rows(PROFILES[app]['results'], 'side.search.results', 1)
    return tag(vbox(tag(entry, 'side.search.field'), opts, res, spacing=4), 'side.search')


def sidebar_content(app, mode):
    """The page of the sidebar that `mode` names, and its foot when it has one."""
    if mode in ('Pages', 'Navigator'):
        kind = 'page' if app == 'writer' else 'slide'
        if kind == 'page':
            return parts.thumbs_list('page', 5, 2)
        return slides.navigator()
    if mode == 'Tables and charts':
        return proposals.objects_sidebar()
    if mode == 'Table of contents':
        toc = _rows([('Results of the year', '6', 'heading-row'), ('People', '6', None),
                     ('Regions', '7', None), ('Plans for 2027', '8', 'heading-row'),
                     ('Channels', '8', None), ('Budget', '9', None)], 'side.toc', 0)
        foot = _foot(text_button('Edit', 'Choose the styles of the table of contents', 'side.toc.edit',
                                 hexpand=True),
                     text_button('Insert', 'Insert the table of contents in the text', 'side.toc.insert',
                                 hexpand=True))
        return shell.toolbar_view(toc, bottom=[foot])
    if mode == 'Styles':
        st = _rows([('Paragraph styles', None, 'heading'), ('Title', None, 'title-2'),
                    ('Subtitle', None, 'dimmed'), ('Heading', None, 'heading'), ('Body', None, None),
                    ('Caption', None, 'tiny'),
                    ('Character styles', None, 'heading'), ('None', None, None), ('Emphasis', None, None),
                    ('List styles', None, 'heading'), ('None', None, None), ('Bullet', None, None),
                    ('Numbered', None, None)], 'side.styles', 4)
        foot = _foot(menu_button(icon='list-add', tip='New style from the selection', cid='side.styles.add',
                                 menu=menu_model(['Paragraph style', 'Character style', 'List style'])),
                     expand(),
                     icon_button('desk-character-style', 'Character styles', 'side.styles.character',
                                 toggle=True, active=True),
                     icon_button('view-list-bullet', 'List styles', 'side.styles.list', toggle=True,
                                 active=True))
        return shell.toolbar_view(st, bottom=[foot])
    if mode == 'Comments':
        return comments_page(app)
    if mode == 'Spelling and Grammar':
        return texts.spelling_page()
    if mode == 'Search results':
        return search_page(app)
    if mode == 'Table styles':
        flow = Gtk.FlowBox(max_children_per_line=2, min_children_per_line=2, row_spacing=8, column_spacing=8,
                           selection_mode=Gtk.SelectionMode.NONE, margin_top=10, margin_start=10,
                           margin_end=10, valign=Gtk.Align.START)
        for col in ['#3d5373', '#1c71d8', '#26a269', '#e66100', '#813d9c', '#5e5c64']:
            flow.append(kit.color_box(
                f'linear-gradient(180deg, {col} 0 26%, white 26% 50%, '
                f'color-mix(in srgb, {col} 12%, white) 50% 74%, white 74%)', 'style-chip', w=78, h=54))
        foot = _foot(icon_button('list-add', 'New table style from the selection', 'side.table-styles.add'))
        return shell.toolbar_view(tag(flow, 'side.table-styles'), bottom=[foot])
    if mode == 'Formula list':
        return _rows([('Fixed expenses', None, 'heading'), ('F2', '=SUM(B2:E2)', 'numeric'),
                      ('F3', '=SUM(B3:E3)', 'numeric'), ('B8', '=SUM(B2:B7)', 'numeric'),
                      ('Rates', None, 'heading'), ('B4', '=B2×B3', 'numeric')], 'side.formulas', 1)
    if mode == 'Outline':
        return _rows([('1  Launch plan', None, 'heading'), ('2  Where we are', '3 bullets', None),
                      ('3  Audience and channels', '3 bullets', None), ('4  Calendar', None, None),
                      ('5  Budget', None, None), ('6  Risks', '4 bullets', None)], 'side.outline', 2)
    if mode == 'Slide layouts':
        lb = Gtk.ListBox(selection_mode=Gtk.SelectionMode.NONE)
        classes(lb, 'navigation-sidebar')
        for i, name in enumerate(['Title', 'Title and bullets', 'Title, bullets and photo', 'Blank'], 1):
            th = canvas.slide_thumb(i, selected=(i == 3), w=132)
            th.set_halign(Gtk.Align.CENTER)
            lb.append(classes(vbox(th, label(name, 'thumb-label', 'dimmed', xalign=0.5), spacing=2),
                              'thumb-row'))
        sw = Gtk.ScrolledWindow(child=lb, hscrollbar_policy=Gtk.PolicyType.NEVER, vexpand=True)
        foot = _foot(icon_button('list-add', 'Add slide layout', 'side.layouts.add'), expand(),
                     text_button('Done', 'Leave the slide layouts', 'side.layouts.done'))
        return shell.toolbar_view(tag(sw, 'side.layouts'), bottom=[foot])
    raise ValueError(mode)


def sidebar(app, mode=None):
    """The navigation sidebar. Its header holds the content switcher alone:
    what adds a page, a sheet, a slide or an object is in the header bar and
    in the bottom bar, where iWork has it, the same way in the three apps."""
    p = PROFILES[app]
    mode = mode or p['modes'][0]
    hb = Adw.HeaderBar(show_title=True, decoration_layout='')
    sw = menu_button(text=mode, tip='Sidebar content', cid='side.mode', menu=menu_model(p['modes']))
    classes(sw, 'flat')
    hb.set_title_widget(sw)
    return tag(shell.toolbar_view(sidebar_content(app, mode), top=[hb]), 'side.bar')


# --------------------------------------------------------------- Inspector


def sheet_page():
    fill = kit.swatch('#ffffff')
    return page(
        group('Sheet', Adw.EntryRow(title='Name', text='Expenses'), cid='insp.sheet.name'),
        group('Background', action_row('Fill', suffix=fill), cid='insp.sheet.background'),
        group(None, button_row('Duplicate sheet'), classes(button_row('Delete sheet'), 'destructive-action'),
              cid='insp.sheet.actions'),
        group('Printing', action_row('Page setup', subtitle='A4, landscape, 100 %', arrow=True, prop=True),
              cid='insp.sheet.printing'),
        # what the Info tab of the Document level has today
        group('Spreadsheet', action_row('Sheets', suffix=label('4', 'dimmed')),
              action_row('Tables', suffix=label('7', 'dimmed')), action_row('Charts', suffix=label('2', 'dimmed')),
              cid='insp.sheet.counts'))


def organize_pages():
    """Categories, Sort and Filter, in the order of the Organize pane of
    Numbers 16.0. They extend the table component and only Tables has them."""
    pages, _vis = tables.reorganize_pages()
    by = {name: pg for name, _t, _i, pg in pages}
    return [('categories', 'Categories', None, by['categories']), ('sort', 'Sort', None, by['sort']),
            ('filter', 'Filter', None, by['filter'])], 'sort'


# ----------------------------------------------------- panes from the app

SWATCHES = ['#1a1a1a', '#6a9fd8', '#3d5373', '#9a9996']


def _control(c, n=0):
    """The widget of one control of panes.PANES, for the end of a row."""
    kind, name = c[0], c[1]
    if kind == 'spin':
        return parts._mini_spin(c[3], c[4])
    if kind == 'combo':
        return kit.dropdown([c[2] or name])
    if kind in ('switch', 'check'):
        return Gtk.Switch(active=bool(c[2]), valign=Gtk.Align.CENTER)
    if kind == 'toggle':
        if c[2]:
            return icon_button(c[2], name, toggle=True, active=c[3])
        return Gtk.ToggleButton(label=name, active=c[3], valign=Gtk.Align.CENTER)
    if kind == 'icon':
        if c[2] == 'color':
            return kit.swatch(SWATCHES[n % len(SWATCHES)], tip=name)
        return icon_button(c[2] or 'view-more', name)
    if kind == 'menu':
        return menu_button(text=c[2], tip=name)
    if kind == 'scale':
        s = Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, 0, 100, 1)
        s.set_value(50)
        s.set_size_request(120, -1)
        return s
    if kind == 'entry':
        return Gtk.Entry(width_chars=12, valign=Gtk.Align.CENTER)
    if kind == 'item':
        return label(name, 'dimmed')
    return Gtk.Button(label=c[2] if kind == 'button' and c[2] else name, valign=Gtk.Align.CENTER)


def _pane_rows(text, cs, free):
    """The Libadwaita rows of one row of the app: a native row when it has
    one control, and a row with its controls at the end otherwise."""
    sub = next((f for f in free if f != text), None)
    if not cs:
        return [action_row(text, suffix=label(sub or '', 'dimmed'), prop=False)] if text else []
    if len([c for c in cs if c[0] == 'toggle']) >= 5 and not text:
        chips = parts.style_chips()
        more = [_control(c) for c in cs if c[0] != 'toggle']
        return [action_row(sub or '', suffix=more)] + [chips] if more else [chips]
    if len(cs) == 1:
        c = cs[0]
        kind, title = c[0], text or c[1]
        if kind == 'spin':
            unit = c[2] if len(c[2]) < 12 else None
            return [spin_row(title, c[3], hi=10000, step=0.1 if c[4] else 1, digits=c[4], subtitle=unit)]
        if kind == 'combo':
            return [combo_row(title, [c[2] or title, '—'], subtitle=sub)]
        if kind in ('switch', 'check'):
            return [switch_row(title, bool(c[2]), subtitle=sub)]
        if kind == 'entry':
            return [Adw.EntryRow(title=title)]
        if kind == 'menu' or (kind == 'button' and text and c[2] != text):
            return [action_row(title, subtitle=sub, suffix=label(c[2], 'dimmed'), arrow=True)]
        if kind == 'button':
            return [button_row(c[2] or title)]
        if kind == 'scale':
            return [kit.scale_row(title, 50)]
        return [action_row(title, subtitle=sub, suffix=_control(c))]
    if not text and not all(c[0] in ('icon', 'toggle') for c in cs):
        return [r for c in cs for r in _pane_rows('', [c], [])]     # loose controls: a row each
    return [action_row(text, subtitle=sub, suffix=hbox(*[_control(c, n) for n, c in enumerate(cs)], spacing=2))]


def app_pane(key, app, prefix=None):
    """A tab of the Inspector with every control the app has today
    (panes.PANES, read from the app), in the rows of Libadwaita, and what
    the plan adds to it (panes.ADDED)."""
    added = [(g, row) for end, g, row, _item in panes.ADDED
             if key.endswith(end) and not (key == 'sound.arrange' and row[0] == 'Group')]
    locked = key == 'locked.arrange'
    groups = []
    for n, (title, flag, rows) in enumerate(objects.PANES.get(key) or texts.pane(key, app) or cells.pane(key) or
                                              charts.pane(key) or panes.PANES[key]):
        if flag == 'header' or (flag == 'paged' and app != 'writer') or (flag in ('slides', 'tables') and app != flag):
            continue
        # every app locks an object, and only Desk Writer has the group of the wrap
        rows = [r for r in rows if title != 'Wrap' or r[0] != 'Locked']
        for g, row in added:
            if g == title:
                same = [i for i, r in enumerate(rows) if r[0] == row[0]]
                if same:
                    rows[same[0]] = row
                else:
                    rows.insert(0 if flag == 'paged' else len(rows), row)
        built = []
        for row in rows:
            if callable(row):
                made = row()
                built += made if isinstance(made, list) else [made]
                continue
            if ('others' if app == 'tables' else 'tables') in row[3:]:
                continue
            made = _pane_rows(*row[:3])
            for r in made if 'off' in row[3:] else []:
                r.set_sensitive(False)
            built += made
        for r in built if key.endswith('.arrange') else []:
            if locked:      # nothing changes in a locked object but the lock
                r.set_sensitive(r.get_title() == 'Locked')
                if r.get_title() == 'Placement':
                    r.set_model(Gtk.StringList.new(['Stay on Page']))
            if r.get_title() == 'Locked':
                r.set_active(locked)
                r.set_sensitive(locked or app != 'writer')      # off with Move with Text
        if flag == 'styles':
            built.insert(0, parts.style_chips())
        # the title of a group is markup, and "Bullets & Numbering" has an ampersand
        groups.append(group(GLib.markup_escape_text(title), *built, cid=f'{prefix or "insp." + key}.{n}'))
    return page(*groups)


FORMAT_TABS = {'text': ['style', 'layout'], 'shape': ['style', 'text', 'arrange'],
               'image': ['style', 'image', 'arrange'], 'table': ['table', 'cell', 'text', 'arrange'],
               'chart': ['chart', 'axis', 'series', 'arrange'], 'slide': ['slide']}


OBJECT_TABS = {'style': 'Style', 'text': 'Text', 'arrange': 'Arrange', 'movie': 'Movie', 'sound': 'Sound',
               'gallery': 'Gallery', 'drawing': 'Drawing', 'object': 'Object'}


def slide_page(prefix='insp.slide'):
    """Format with nothing selected in Desk Slides: the page of the slide,
    with Skip this slide, which the app has today. It is written here, and
    not taken from slides.py, so that its words are those of the plan."""
    layout = action_row('Title, bullets and photo', subtitle='Slide layout', arrow=True,
                        prefix=canvas.slide_thumb(3, w=56))
    return page(
        group('Layout', layout, cid=prefix + '.master'),
        group('Appearance', switch_row('Title', True), switch_row('Body', True),
              switch_row('Slide number'), cid=prefix + '.appearance'),
        group('Background', combo_row('Fill', ['From the slide layout', 'Color', 'Gradient', 'Image']),
              cid=prefix + '.back'),
        group(None, button_row('Edit slide layout'), cid=prefix + '.edit-master'),
        group(None, switch_row('Skip this slide'), cid=prefix + '.skip'))


def format_pages(app, context):
    """The tabs of Format for what is selected. The pages are those of the
    components (Text, Canvas, Table, Chart), with the controls the app has
    today; the profile only says whether the surface is paged, which
    brings the More tab of the text and the text wrap."""
    def tabs(*names):
        titles = {'style': 'Style', 'layout': 'Layout', 'more': 'More', 'text': 'Text', 'arrange': 'Arrange',
                  'image': 'Image', 'table': 'Table', 'cell': 'Cell', 'chart': 'Chart', 'axis': 'Axis',
                  'series': 'Series', **charts.TITLES}
        return [(n, titles[n], None, app_pane(f'{context}.{n}', app)) for n in names], names[0]
    if context == 'text':    # More (pagination, hyphenation, language) is of the paged body
        return tabs('style', 'layout', 'more') if app == 'writer' else tabs('style', 'layout')
    if context == 'shape':
        return tabs('style', 'text', 'arrange')
    if context == 'image':
        return tabs('style', 'image', 'arrange')
    if context == 'table':
        return tabs('table', 'cell', 'text', 'arrange')
    if context == 'chart':
        return tabs(*charts.tabs())
    if context == 'slide':
        return [('slide', 'Slide', None, slide_page())], 'slide'
    if context in objects.KINDS:
        names = objects.TABS.get(context) or objects.KINDS[context][1]
        return [(n, OBJECT_TABS[n], None, app_pane(objects.OTHER.get(f'{context}.{n}', f'{context}.{n}'), app))
                for n in names], names[0]
    raise ValueError(context)


def inspector(app, level, context, tab=None):
    """The Inspector of the shell: the levels of the profile, then the tabs
    of what is selected. One function for the three apps."""
    p = PROFILES[app]
    head, title = None, CONTEXT_TITLES.get(context)
    if level == FORMAT:
        pages, vis = format_pages(app, context)
        if context == 'text':
            head = parts.style_header()
    elif level == ORGANIZE:
        pages, vis = organize_pages()
        title = 'Fixed expenses'
    elif level == SHEET:
        pages, vis, title = [('sheet', 'Sheet', None, sheet_page())], 'sheet', None
    elif level == ANIMATE:
        pages, vis = slides.animation_pages('image' if context != 'slide' else 'slide')
    elif app == 'writer':
        pages, vis, title = [('doc', 'Document', None, app_pane('document.doc', app)),
                             ('section', 'Section', None, app_pane('document.section', app)),
                             ('bookmarks', 'Bookmarks', None, app_pane('document.bookmarks', app)),
                             ('info', 'Info', None, app_pane('document.info', app))], 'doc', None
    else:
        pages, vis = slides.document_pages()
        pages, title = pages[:2], None
    return shell.inspector_b(p['levels'], level, title, head, pages, tab or vis)


def inspector_width(app, level, context):
    """332 px for text in Writer, 372 px with the tabs of an object and in
    Slides, and 404 px when the names of three levels or four tabs need it
    (D-065)."""
    four = context == 'table' or context == 'chart' and len(charts.tabs()) > 3
    if app == 'tables' and context != 'chart' or four or (app == 'writer' and level == DOCUMENT):
        return 404
    if app == 'slides' or level == DOCUMENT or context != 'text':
        return proposals.WIDE_W
    return shell.INSPECTOR_W


# ---------------------------------------------------------------- document


def tables_formula_bar(editing=False, text='=SUM(B2:E2)', cell='F2', source=None):
    """The formula bar: the active cell and its content, after the name of the
    cell whose formula fills it, when it is another one. The quick formulas
    are in the header bar, where Numbers 16.0 has them."""
    ref = menu_button(text=cell, tip='Active cell', cid='formula.cell',
                      menu=menu_model(['Go to cell…'], [{'title': 'Tables'}, 'Fixed expenses', 'Rates']))
    classes(ref, 'flat', 'numeric')
    entry = Gtk.Entry(text=text, hexpand=True)
    classes(entry, 'formula-entry')
    kids = [ref, tag(entry, 'formula.field')]
    if source:
        pill = Gtk.Button(label=source, tooltip_text='Go to the cell of the formula', valign=Gtk.Align.CENTER)
        kids.insert(1, tag(classes(pill, 'pill-source'), 'formula.source'))
    if editing:
        kids += [icon_button('process-stop', 'Cancel', 'formula.cancel'),
                 icon_button('object-select', 'Accept', 'formula.accept')]
    bar = hbox(*kids, spacing=4)
    classes(bar, 'toolbar', 'formatbar-slim')
    return tag(bar, 'formula.bar')


def sheets_bar(narrow=False, result=None, dotted=False):
    """The sheets, and the functions of the selected cells or, while a formula
    is typed, its `result`. The sheet in view has a dot when it is `dotted`,
    and no cell is selected then."""
    names = [n + ' •' if dotted and at == 1 else n for at, n in enumerate(tables.SHEETS)]
    switch = toggle_group([(n, n, None, None) for n in names], 1, 'bottom.sheets', 'round',
                          'sheet-switch')
    kids = [icon_button('list-add', 'Add sheet', 'bottom.add'), switch, expand()]
    if not narrow and not dotted:
        # In a narrow window the results scroll, so that the window can shrink.
        kids.append(Gtk.ScrolledWindow(child=tables.calc_chips(values=result),
                                       hscrollbar_policy=Gtk.PolicyType.EXTERNAL,
                                       vscrollbar_policy=Gtk.PolicyType.NEVER, propagate_natural_width=True))
        if not result:
            kids.append(menu_button(icon='view-more', tip='Choose the Functions', cid='calc.functions',
                                    menu=menu_model(*cells.CALCULATIONS)))
    bottom = hbox(*kids, spacing=6)
    classes(bottom, 'toolbar', 'bottombar')
    return tag(bottom, 'bottom.bar')


def outline_view():
    """The outline of Slides in the document area: the text of each slide."""
    tv = Gtk.TextView(top_margin=18, left_margin=48, right_margin=24, editable=False)
    tv.get_buffer().set_text('1   Launch plan\n\n2   Where we are\n        •  Three capitals in the first wave\n'
                             '        •  Local partners for delivery\n\n3   Audience and channels\n'
                             '        •  Three capitals in the first wave\n        •  Local partners for delivery\n'
                             '        •  Campaign on radio and networks\n\n4   Calendar\n\n5   Budget\n\n6   Risks')
    sw = Gtk.ScrolledWindow(child=tv, vexpand=True, hexpand=True)
    return tag(sw, 'doc.outline')


def document_area(app, context, narrow=None, view=None, shows=None, mode=None):
    """The document with what is selected. `shows` is what the page shows
    when it is not the object of the pane, and `mode` the bar below it."""
    p = PROFILES[app]
    zoom = proposals.zoom_pill(p['zoom'])
    over = [zoom]
    if p['count']:
        if narrow:
            over.append(proposals.pill(p['count'], 'osd.count', halign=Gtk.Align.END,
                                       valign=Gtk.Align.END, margin_bottom=60, margin_end=14))
        else:
            over.append(proposals.pill(p['count'], 'osd.count', halign=Gtk.Align.CENTER,
                                       valign=Gtk.Align.END, margin_bottom=12))
    shows = shows or (charts.picture_shown() if context == 'chart' else context if context in canvas.OBJECTS else None)
    if mode == 'comment':
        box = objects.comment_box()
        over.append(box)
        build = tables.sheet_view if app == 'tables' else slides.slide_view
        view_ = build(None, overlays=over)
        objects.place_middle(box, kit.find('doc.sheet' if app == 'tables' else 'doc.slide'))
        return view_
    if shows:
        bar = objects.bar(mode) if mode else None
        over += [bar] if bar else []
        if app == 'writer':
            view_ = writer.doc_view(shows, rulers=not narrow, overlays=over)
        elif app == 'tables':
            view_ = tables.sheet_view(shows, overlays=over)
        else:
            view_ = slides.slide_view(shows, notes=not narrow, overlays=over)
        if bar:
            page = kit.find({'writer': 'doc.page', 'tables': 'doc.sheet', 'slides': 'doc.slide'}[app])
            objects.place_bar(bar, page, foot=mode == 'pen')
        return view_
    if app == 'writer':
        sel = context if context in ('text', 'shape', 'image') else 'text'
        return writer.doc_view(sel, rulers=not narrow, overlays=over)
    if app == 'tables':
        if mode in cells.EDITOR:
            over.append(cells.formula_editor(cells.EDITOR[mode]))
            mode = 'formula'
        if mode == 'values':
            over.append(cells.values_list())
        kind = mode if mode in ('bars', 'formula', *canvas.ONE_CELL) else 'range'
        return tables.sheet_view(kind, overlays=over)
    if view == 'light-table':
        table = Gtk.ScrolledWindow(child=canvas.light_table(12, 3, 196), vexpand=True, hexpand=True,
                                   hscrollbar_policy=Gtk.PolicyType.NEVER)
        classes(table, 'canvas')
        return tag(table, 'doc.light-table')
    if view == 'outline':
        return outline_view()
    sel = 'image' if context in ('image', 'shape', 'table', 'chart') else context
    return slides.slide_view('text' if sel == 'text' else ('image' if sel == 'image' else None),
                             notes=not narrow, overlays=over)


BANNERS = {
    'warnings': ('This document was opened with 3 warnings', 'Show warnings', 'notice.banner'),
    'small': ('Screen smaller than 1280 × 720 ‒ parts of the window may not fit', 'Close',
              'notice.resolution'),
    'locked': ('This document is locked', 'Unlock', 'notice.locked'),
}


def window(win, app, level=FORMAT, context=None, tab=None, mode=None, find=None, narrow=None,
           banner=None, view=None, side=True, insp=True, tabs=True, shows=None, mode_bar=None):
    """The window of any of the three apps, from its profile.

    `narrow` is 'half' below the 720 px breakpoint (the sidebar is an
    overlay, closed, and the objects go into Insert) and 'small' below
    520 px (the Inspector is an overlay too); 'tiny' is 'small' under
    495 px, where Find and the profile's Add leave the header bar, so that
    the window reaches 360 px. `side` and `insp` say whether
    each pane shows; `narrow='small-insp'` and `'half-side'` show the
    overlay open over the document."""
    proposals._css()
    context = context or {'writer': 'text', 'tables': 'table', 'slides': 'slide'}[app]
    small = narrow in ('small', 'small-insp', 'tiny')
    side_shown = side and (not narrow or narrow == 'half-side')
    insp_shown = insp and (not small or narrow == 'small-insp')
    doc = document_area(app, context, narrow, view, shows, None if mode_bar == 'data' else mode_bar)
    if mode_bar == 'data':
        doc = vbox(doc, charts.data_editor())
    width = min(inspector_width(app, level, context), 332) if narrow else inspector_width(app, level, context)
    old, shell.INSPECTOR_W = shell.INSPECTOR_W, width
    try:
        pane = cells.functions_pane() if mode_bar in cells.EDITOR else inspector(app, level, context, tab)
    finally:
        shell.INSPECTOR_W = old
    body = shell.split(pane, doc, width, Gtk.PackType.END, collapsed=small,
                       show=insp_shown)
    view_, tab_bar = proposals.document_tabs(app, proposals.OTHER_DOCS[app], body)
    # the two toggles of the header bar are pressed while their pane shows
    tops = [header(app, narrow=narrow, find=find, sidebar=side_shown, inspector=insp_shown),
            tab_bar if tabs else None]
    if not narrow:
        kit.find('head.insert.shape').set_popover(objects.shapes_popover())
        kit.find('head.insert.table').set_popover(cells.table_popover(app))
        kit.find('head.insert.chart').set_popover(charts.chart_popover())
    if find:
        tops.append(find_bar(replace=find == 'replace'))
    if app == 'tables':
        tops.append(tables_formula_bar(**cells.BAR.get(mode_bar, {})))
    for b in ([banner] if isinstance(banner, str) else (banner or [])):
        title, button, cid = BANNERS[b]
        tops.append(tag(Adw.Banner(title=title, button_label=button, revealed=True), cid))
    choosing = shows == 'chart-references'
    bottom = [sheets_bar(bool(narrow), cells.RESULT.get(mode_bar), choosing)] if app == 'tables' else []
    if choosing:
        # The tabs of the sheets stay: cells of any of them can be chosen.
        bottom.insert(0, charts.references_bar())
    content = shell.toolbar_view(view_, top=tops, bottom=bottom)
    win.set_content(shell.split(sidebar(app, mode), content, shell.SIDEBAR_W, collapsed=bool(narrow),
                                show=side_shown))


# ----------------------------------------------------- chooser and dialogs

TEMPLATES = {
    # the sections of the chooser: (title, [(name, kind of thumbnail)])
    'writer': ('Choose a Template', 'Start a new document or open ',
               [('Recent', [('Report', 'cover'), ('Letter', 'text')]),
                ('Basic', [('Blank', 'blank'), ('Blank layout', 'layout')]),
                ('Stationery', [('Classic envelope', 'envelope'), ('Modern envelope', 'envelope-modern')])]),
    'tables': ('Choose a Template', 'Start a new spreadsheet or open ',
               [('Basic', [('Blank', 'table'), ('Table and chart', 'table')])]),
    'slides': ('Choose a Theme', 'Start a new presentation or open ',
               [('Basic', [('White', 'slide'), ('Black', 'slide'), ('Gradient', 'slide')])]),
}


def _template_thumb(kind, n):
    """A card of the chooser, drawn as those of today: a white sheet with
    what the template has on it."""
    if kind == 'slide':
        return canvas.slide_thumb(n, selected=False, w=168)
    if kind == 'table':
        return kit.color_box('linear-gradient(180deg, #3d5373 0 16%, white 16% 30%, #eef1f5 30% 44%, '
                             'white 44% 58%, #eef1f5 58% 72%, white 72% 86%, #eef1f5 86%)',
                             'style-chip', w=150, h=106)
    if kind in ('cover', 'text'):
        return canvas.page_thumb(n, selected=False, kind=kind)
    wide = kind.startswith('envelope')
    area = Gtk.DrawingArea()
    area.set_content_width(150 if wide else 86)
    area.set_content_height(80 if wide else 118)

    def draw(_a, cr, w, h):
        x, y, pw, ph = 4, 3, w - 8, h - 6
        cr.set_source_rgba(0, 0, 0, 0.12)
        cr.rectangle(x + 1, y + 1.5, pw, ph)
        cr.fill()
        cr.set_source_rgb(1, 1, 1)
        cr.rectangle(x, y, pw, ph)
        cr.fill()
        if kind == 'layout':
            cr.set_source_rgb(0.8, 0.87, 0.97)
            cr.rectangle(x, y + ph * 0.1, pw, ph * 0.36)
            cr.fill()
        if wide:
            if kind == 'envelope-modern':
                cr.set_source_rgb(*canvas.ACCENT)
                cr.rectangle(x, y, 5, ph)
                cr.fill()
            cr.set_source_rgb(0.45, 0.45, 0.45)
            for i in range(3):
                cr.rectangle(x + 12, y + 8 + i * 3.5, 16 - i * 3, 1.2)
                cr.rectangle(x + pw * 0.45, y + ph * 0.5 + i * 3.5, 30 - i * 5, 1.2)
            cr.fill()
    area.set_draw_func(draw)
    return area


def chooser(app):
    """The template chooser of the Documents component, in the window. It
    keeps the page of today (a title, the sections one under the other, the
    cards aligned at the start, Open at the foot) and takes from the profile
    the sections, the templates and, in Slides, the slide size. The
    templates are those of Desk (D-011)."""
    def build(win):
        title, lead, sections = TEMPLATES[app]
        hb = Adw.HeaderBar(decoration_layout=':close')
        hb.set_title_widget(Adw.WindowTitle(title=parts.APPS[app]['name']))
        hb.pack_end(menu_button(icon='open-menu', tip='Main menu', cid='head.menu', menu=main_menu(app)))
        hb.pack_end(tag(icon_button('edit-find', 'Search templates', toggle=True), 'templates.search'))
        if app == 'slides':
            hb.pack_start(tag(kit.dropdown(['Standard (4:3)', 'Wide (16:9)'], 1), 'templates.size'))
        body = vbox(tag(label(title, 'title-1'), 'templates.title'),
                    label(lead + PROFILES[app]['kinds'] + '.', 'dimmed', margin_top=4, margin_bottom=10),
                    spacing=0, margin_top=24, margin_start=44, margin_end=44, margin_bottom=24)
        n = 0
        for sec, cards in sections:
            body.append(label(sec, 'heading', margin_top=14, margin_bottom=10))
            row = hbox(spacing=22)
            for name, kind in cards:
                n += 1
                th = _template_thumb(kind, n)
                th.set_halign(Gtk.Align.START)
                th.set_valign(Gtk.Align.END)
                card = vbox(th, label(name, 'heading', xalign=0.5), spacing=8)
                row.append(card)
            body.append(tag(row, 'templates.section' if n > len(cards) else 'templates.grid'))
        grid = Gtk.ScrolledWindow(child=body, hscrollbar_policy=Gtk.PolicyType.NEVER, vexpand=True)
        open_ = classes(text_button('Open a Document…', None, 'templates.open'), 'pill')
        bar = hbox(open_, expand(), spacing=8, margin_start=38)
        classes(bar, 'toolbar')
        win.set_content(tag(shell.toolbar_view(grid, top=[hb], bottom=[bar]), 'templates.window'))
    return build


def settings_dialog(app, page_name='general'):
    """Settings: the pages General, Rulers and Auto-Correction are the same
    in the three apps, as in iWork 16.0, and the profile adds its rows and
    its pages (Slideshow in Slides)."""
    def after(win):
        d = Adw.PreferencesDialog()
        general = Adw.PreferencesPage(title='General', icon_name='emblem-system-symbolic', name='general')
        new = {'writer': 'documents', 'tables': 'spreadsheets', 'slides': 'presentations'}[app]
        general.add(group(f'For new {new}',
                          combo_row('When creating one', ['Show the template chooser', 'Use a template']),
                          action_row('Template', subtitle='Blank', arrow=True, prop=True), cid='pref.new'))
        edit = [switch_row('Show size and position when moving objects', True),
                switch_row('Curves default to Bézier')]
        if app == 'writer':
            edit += [switch_row('Show word count', True)]
        if app == 'tables':
            edit += [switch_row('Use header names as labels', True),
                     switch_row('Show suggestions when editing cells', True),
                     switch_row('Move objects aside as tables grow', True)]
        if app == 'slides':
            edit += [switch_row('Show slide layouts when adding a slide', True)]
        general.add(group('Editing', *edit, cid='pref.editing'))
        general.add(group('Comments and changes',
                          Adw.EntryRow(title='Author', text='Ana Souza'),
                          combo_row('Text size', ['Small', 'Medium', 'Large'], 1), cid='pref.author'))
        general.add(group('View', combo_row('Default zoom', ['Automatic', '75%', '100%', '125%', '150%'], 3),
                          combo_row('Invisibles', ['Blue', 'Gray', 'Red']) if app == 'writer' else None,
                          cid='pref.view'))
        rulers = Adw.PreferencesPage(title='Rulers', icon_name='desk-ruler-symbolic', name='rulers')
        rulers.add(group('Units', combo_row('Ruler units', ['Centimeters', 'Millimeters', 'Inches',
                                                             'Points', 'Picas']),
                         switch_row('Show units as percentage'),
                         switch_row('Place origin at center of ruler'),
                         switch_row('Show vertical ruler') if app != 'tables' else None, cid='pref.units'))
        rulers.add(group('Alignment guides', action_row('Color', suffix=kit.swatch('#f6d32d')),
                         switch_row('Show guides at object center', True),
                         switch_row('Show guides at object edges', True),
                         switch_row('Show guides for relative sizing', True),
                         switch_row('Show guides for relative spacing', True), cid='pref.guides'))
        auto = Adw.PreferencesPage(title='Auto-Correction', icon_name='tools-check-spelling-symbolic',
                                   name='auto')
        auto.add(group('Spelling', switch_row('Correct spelling automatically'),
                       switch_row('Capitalize words automatically', True),
                       action_row('Ignored words', subtitle='12 words', arrow=True, prop=True),
                       cid='pref.spelling'))
        auto.add(group('Formatting', *texts.formatting_rows(), cid='pref.formatting'))
        auto.add(group('Replacement', switch_row('Symbol and text substitution', True),
                       action_row('Replacements', subtitle='(c) → ©, 1/2 → ½, …', arrow=True, prop=True),
                       cid='pref.replacement'))
        d.add(general)
        if app == 'slides':
            show = Adw.PreferencesPage(title='Slideshow', icon_name='media-playback-start-symbolic',
                                       name='slideshow')
            show.add(group('Playing', switch_row('Scale slideshow to fit the display', True),
                           switch_row('Play movies and sounds across slides', True),
                           switch_row('Show the pointer only on a link or a movie', True),
                           combo_row('Pointer', ['Hide when idle', 'Always show']), cid='pref.show.playing'))
            show.add(group('Exiting', switch_row('Require a password to exit'),
                           switch_row('Exit after the last slide', True), cid='pref.show.exit'))
            show.add(group('Presenter display', combo_row('Show on', ['Second display', 'This display']),
                           switch_row('Show the presenter notes', True), cid='pref.show.presenter'))
            d.add(show)
        d.add(rulers)
        d.add(auto)
        d.set_visible_page_name(page_name)
        tag(d, 'dialog.preferences')
        d.present(win)
    return after


SHORTCUTS = {
    'common': [
        ('Windows', [('New document', '<Control>n'), ('New window', '<Control><Shift>n'),
                     ('Open', '<Control>o'), ('Close the document', '<Control>w'),
                     ('Next document', '<Control>Page_Down'), ('Search commands', '<Control>slash'),
                     ('Keyboard shortcuts', '<Control>question'), ('Quit', '<Control>q')]),
        ('Panes', [('Sidebar', 'F9'), ('Inspector', '<Control><Alt>i'), ('Find', '<Control>f'),
                   ('Find and replace', '<Control>h'), ('Fullscreen', 'F11')]),
        ('Text', [('Bold', '<Control>b'), ('Italic', '<Control>i'), ('Underline', '<Control>u'),
                  ('Colors', '<Control><Shift>c'), ('Paste and match style', '<Control><Shift>v')]),
        ('Objects', [('Duplicate', '<Control>d'), ('Lock', '<Control>l'), ('Group', '<Control><Alt>g'),
                     ('Bring to front', '<Control><Shift>bracketright'),
                     ('Send to back', '<Control><Shift>bracketleft')]),
    ],
    'writer': ('Pages', [('Page break', '<Control>Return'), ('Ruler', '<Control>r'),
                         ('Invisibles', '<Control><Shift>i'), ('Styles', '<Control><Shift>t')]),
    'tables': ('Sheets and cells', [('Next sheet', '<Alt>Page_Down'), ('Edit the cell', 'F2'),
                                    ('Add row below', '<Alt>Down'), ('Add column after', '<Alt>Right')]),
    'slides': ('Slides', [('New slide', '<Control>m'), ('Skip slide', '<Control><Shift>h'),
                          ('Play', 'F5'), ('Light table', '<Control><Alt>l')]),
}


def shortcuts_dialog(app):
    def after(win):
        d = Adw.ShortcutsDialog()
        for title, items in SHORTCUTS['common'] + [SHORTCUTS[app]]:
            sec = Adw.ShortcutsSection(title=title)
            for name, acc in items:
                sec.add(Adw.ShortcutsItem(title=name, accelerator=acc))
            d.add(sec)
        tag(d, 'dialog.shortcuts')
        d.present(win)
    return after


COMMANDS = {
    'writer': ('break', [('Insert page break', 'Insert', '<Control>Return'),
                         ('Insert column break', 'Insert', None), ('Insert section break', 'Insert', None),
                         ('Insert layout break', 'Insert', None),
                         ('Show invisibles (breaks and spaces)', 'View', '<Control><Shift>i')]),
    'tables': ('row', [('Add row above', 'Table', '<Alt>Up'), ('Add row below', 'Table', '<Alt>Down'),
                       ('Delete row', 'Table', None), ('Header rows', 'Table', None),
                       ('Sort rows ascending', 'Organize', None)]),
    'slides': ('slide', [('New slide', 'Insert', '<Control>m'), ('Skip slide', 'Slide', '<Control><Shift>h'),
                         ('Edit slide layout', 'Slide', None), ('Go to slide…', 'View', None),
                         ('Play from this slide', 'Play', None)]),
}


def command_dialog(app):
    """Search Commands lists the register of commands: what applies to the
    selection, each with its place and its key."""
    def after(win):
        text, rows = COMMANDS[app]
        d = Adw.Dialog(title='Search commands', content_width=460, content_height=380)
        entry = Gtk.SearchEntry(text=text, placeholder_text='Search Commands…', hexpand=True)
        hb = Adw.HeaderBar()
        hb.set_title_widget(tag(entry, 'commands.field'))
        lb = Gtk.ListBox(selection_mode=Gtk.SelectionMode.SINGLE)
        classes(lb, 'navigation-sidebar')
        for name, where, acc in rows:
            r = Adw.ActionRow(title=name, subtitle=where)
            if acc:
                r.add_suffix(Adw.ShortcutLabel(accelerator=acc, valign=Gtk.Align.CENTER))
            lb.append(r)
        lb.select_row(lb.get_row_at_index(0))
        sw = Gtk.ScrolledWindow(child=tag(lb, 'commands.list'), vexpand=True,
                                hscrollbar_policy=Gtk.PolicyType.NEVER)
        d.set_child(shell.toolbar_view(sw, top=[hb]))
        tag(d, 'commands.dialog')
        d.present(win)
    return after


EXPORT = {
    'writer': (['PDF', 'Word', 'EPUB'],
               [combo_row('Image quality', ['Good', 'Better', 'Best'], 1),
                switch_row('Include comments'), switch_row('Include smart annotations', True),
                switch_row('Require a password to open')]),
    'tables': (['PDF', 'Excel', 'CSV'],
               [combo_row('Layout', ['One page per sheet', 'One page per table']),
                combo_row('Image quality', ['Good', 'Better', 'Best'], 1),
                switch_row('Include comments'), switch_row('Require a password to open')]),
    'slides': (['PDF', 'PowerPoint'],
               [combo_row('Layout', ['One slide per page', 'Handout', 'Outline']),
                switch_row('Include presenter notes'), switch_row('Print each stage of builds'),
                combo_row('Image quality', ['Good', 'Better', 'Best'], 1),
                switch_row('Require a password to open')]),
}


def export_dialog(app):
    """Export To is one dialog with a tab for each format of the profile, as
    the sheet of iWork 16.0 (B-151); today Writer has three dialogs."""
    def after(win):
        formats, rows = EXPORT[app]
        d = Adw.Dialog(title='Export', content_width=520, content_height=440)
        hb = Adw.HeaderBar(show_end_title_buttons=False, show_start_title_buttons=False)
        hb.pack_start(text_button('Cancel', None, 'export.cancel'))
        hb.pack_end(classes(text_button('Save…', None, 'export.save'), 'suggested-action'))
        tabs = toggle_group([(f, f, None, None) for f in formats], 0, 'export.formats',
                            margin_start=18, margin_end=18, margin_top=6)
        body = vbox(tabs, group(None, *rows, cid='export.options'), spacing=18, margin_bottom=18)
        body.get_last_child().set_margin_start(18), body.get_last_child().set_margin_end(18)
        d.set_child(shell.toolbar_view(body, top=[hb]))
        tag(d, 'dialog.export')
        d.present(win)
    return after


def close_dialog(app):
    """A document that has no file of its kind yet asks when it closes."""
    def after(win):
        name = parts.APPS[app]['doc']
        d = Adw.AlertDialog(heading='Save the changes?',
                            body=f'“{name}” has no file yet. If you do not save, the changes are lost.')
        d.add_response('cancel', 'Cancel')
        d.add_response('discard', 'Discard')
        d.add_response('save', 'Save…')
        d.set_response_appearance('discard', Adw.ResponseAppearance.DESTRUCTIVE)
        d.set_response_appearance('save', Adw.ResponseAppearance.SUGGESTED)
        tag(d, 'dialog.close')
        d.present(win)
    return after


def style_menu(win):
    """The menu of paragraph styles of the Format pane: the + of a new style
    from the selection and Update at the top, each style drawn as it looks."""
    row = kit.find('insp.current-style').get_row_at_index(0)
    pop = Gtk.Popover(position=Gtk.PositionType.LEFT)
    head = hbox(label('Paragraph styles', 'heading', hexpand=True),
                icon_button('list-add', 'New style from the selection', 'styles.add'), spacing=6)
    lb = Gtk.ListBox(selection_mode=Gtk.SelectionMode.SINGLE)
    classes(lb, 'boxed-list')
    for name, css, cur in [('Title', 'title-2', False), ('Subtitle', 'dimmed', False),
                           ('Heading', 'heading', False), ('Heading 2', 'heading', False),
                           ('Body*', None, True), ('Caption', 'tiny', False),
                           ('Header and footer', 'tiny', False), ('Footnote', 'tiny', False)]:
        r = Adw.ActionRow()
        r.add_prefix(label(name, *([css] if css else [])))
        if cur:
            r.add_suffix(classes(Gtk.Button(label='Update', valign=Gtk.Align.CENTER), 'flat'))
        r.add_suffix(Gtk.Image(icon_name='go-next-symbolic'))
        lb.append(r)
        if cur:
            lb.select_row(r)
    box = vbox(head, tag(lb, 'styles.list'), spacing=8, margin_top=10, margin_bottom=10,
               margin_start=10, margin_end=10)
    box.set_size_request(280, -1)
    pop.set_child(box)
    pop.set_parent(row)
    tag(pop, 'styles.popover')
    pop.popup()


def overview(win):
    """Open documents: the tabs of the window as a grid (AdwTabOverview)."""
    def walk(w):
        if isinstance(w, Adw.TabView):
            return w
        ch = w.get_first_child()
        while ch is not None:
            found = walk(ch)
            if found is not None:
                return found
            ch = ch.get_next_sibling()
        return None
    view = walk(win)
    content = win.get_content()
    win.set_content(None)
    ov = Adw.TabOverview(view=view, child=content, enable_new_tab=True)
    win.set_content(ov)
    ov.set_open(True)
    tag(ov, 'tabs.overview')


# ------------------------------------------------------------------ scenes


def w(app, **kw):
    return lambda win: window(win, app, **kw)


def submenu(item):
    """Open the main menu at one of its submenus."""
    def after(win):
        button = kit.find('head.menu')
        button.popup()
        button.get_popover().set_property('visible-submenu', item)
    return after


# The file names of the sidebar scenes, which the translation must not reach.
SIDE_SLUGS = {'writer': 'pages contents styles comments search',
              'tables': 'objects table-styles comments search formulas',
              'slides': 'navigator outline layouts comments search'}


# What an object shows on the canvas: the name of the scene, its title, and
# how its window is built.
OBJECT_SCENES = [
    ('object-anchor', 'an object that moves with the text', dict(context='shape', shows='anchor', tab='arrange')),
    ('object-in-group', 'an object selected inside a group', dict(context='shape', shows='inside-group')),
    ('object-gallery-empty', 'an empty image gallery', dict(context='gallery', shows='gallery-empty')),
    ('object-gallery-scale', 'the place of an image in a gallery', dict(context='gallery', mode_bar='gallery-scale')),
    ('object-mask', 'the mask of an image', dict(context='image', shows='mask', tab='image', mode_bar='mask')),
    ('object-instant-alpha', 'Instant Alpha', dict(context='image', shows='alpha', tab='image', mode_bar='alpha')),
    ('object-points', 'the points of a shape', dict(context='shape', shows='points', mode_bar='points')),
    ('object-thread', 'linked text boxes', dict(context='shape', shows='thread')),
    ('object-pen', 'the pen', dict(context='shape', shows='pen', mode_bar='pen')),
    ('object-link', 'an object with a link', dict(context='shape', shows='link')),
]
READY = [('fills', 'ready fills', 'shape', 'insp.ready-fills'), ('strokes', 'ready strokes', 'shape', 'insp.ready-strokes'),
         ('shadows', 'ready shadows', 'shape', 'insp.ready-shadows'), ('frames', 'frames', 'effects', 'insp.frames'),
         ('line-styles', 'line styles', 'line', 'insp.line-styles'), ('line-ends', 'line ends', 'line', 'insp.line-ends')]


def _scenes():
    out = []

    def add(app, n, name, title, build, after=None, size=(1280, 720), tall=False, **look):
        out.append(Scene(f'{app}-p-{n:02d}-{name}', title, build, app, 'P', size=size, after=after, **look))
        if tall:
            # the same window, high enough to show the whole pane, for the library of components
            out.append(Scene(f'{app}-p-{100 + n}-tall-{name}', f'{title}, the whole pane', build,
                             app, 'P', size=(1280, 2800)))

    names = {'writer': 'Writer', 'tables': 'Tables', 'slides': 'Slides'}
    for app, nm in names.items():
        p = PROFILES[app]
        add(app, 1, 'window', f'{nm} P · the window', w(app))
        add(app, 2, 'window-dark', f'{nm} P · the window, dark style', w(app), dark=True)
        add(app, 3, 'window-contrast', f'{nm} P · the window, high contrast', w(app), contrast=True)
        # the Inspector: each level and each tab
        contexts = {'writer': ['text', 'shape', 'image', 'table', 'chart'],
                    'tables': ['table', 'chart', 'shape', 'image', 'text'],
                    'slides': ['slide', 'text', 'shape', 'image', 'table', 'chart']}[app]
        n = 10
        for ctx in contexts:
            for name in FORMAT_TABS[ctx] + (['more'] if app == 'writer' and ctx == 'text' else []):
                add(app, n, f'format-{ctx}-{name}', f'{nm} P · Format, {ctx}, {name}',
                    w(app, context=ctx, tab=name), tall=True)
                n += 1
        n = 40
        if app == 'writer':
            for name in ('doc', 'section', 'bookmarks', 'info'):
                add(app, n, f'document-{name}', f'{nm} P · Document, {name}',
                    w(app, level=DOCUMENT, tab=name), tall=True)
                n += 1
        elif app == 'tables':
            for name in ('categories', 'sort', 'filter'):
                add(app, n, f'organize-{name}', f'{nm} P · Data, {name}',
                    w(app, level=ORGANIZE, tab=name), tall=True)
                n += 1
            add(app, n, 'sheet', f'{nm} P · Sheet', w(app, level=SHEET), tall=True)
        else:
            add(app, 40, 'animate-transition', f'{nm} P · Animate, transition', w(app, level=ANIMATE),
                tall=True)
            for i, name in enumerate(('build-in', 'action', 'build-out')):
                add(app, 41 + i, f'animate-{name}', f'{nm} P · Animate, {name}',
                    w(app, level=ANIMATE, context='image', tab=name), tall=True)
            add(app, 44, 'document-show', f'{nm} P · Document', w(app, level=DOCUMENT, tab='show'),
                tall=True)
            add(app, 45, 'document-audio', f'{nm} P · Document, audio', w(app, level=DOCUMENT, tab='audio'),
                tall=True)
        # the sidebar: each page, and the switcher
        for i, (slug, mode) in enumerate(zip(SIDE_SLUGS[app].split(), p['modes'])):
            add(app, 50 + i, f'sidebar-{slug}', f'{nm} P · sidebar, {mode}', w(app, mode=mode))
        add(app, 56, 'sidebar-switcher', f'{nm} P · sidebar content', w(app), popup('side.mode'))
        # the menus and the popovers
        add(app, 60, 'menu-main', f'{nm} P · main menu', w(app), popup('head.menu'))
        for i, (slug, item) in enumerate([('view', 'View'), ('export', 'Export To'), ('recent', 'Open Recent')]):
            add(app, 57 + i, f'menu-main-{slug}', f'{nm} P · main menu, {item}', w(app), submenu(item),
                size=(1280, 960) if slug == 'view' else (1280, 720))
        add(app, 61, 'menu-insert', f'{nm} P · Insert', w(app), popup('head.insert'))
        add(app, 62, 'popover-table', f'{nm} P · Table', w(app), popup('head.insert.table'))
        add(app, 63, 'popover-chart', f'{nm} P · Chart', w(app), popup('head.insert.chart'))
        add(app, 64, 'popover-shape', f'{nm} P · Shape', w(app), popup('head.insert.shape'))
        add(app, 65, 'popover-media', f'{nm} P · Media', w(app), popup('head.insert.media'))
        ctx_kind = {'writer': 'text', 'tables': 'cell', 'slides': 'object'}[app]
        add(app, 66, 'menu-context', f'{nm} P · context menu', w(app),
            context_popover(ctx_kind, 560, 150))
        if app == 'slides':
            add(app, 67, 'popover-add-slide', f'{nm} P · Add slide', w(app), popup('head.add'))
            add(app, 68, 'menu-play', f'{nm} P · Play', w(app), popup('head.play'))
            add(app, 69, 'menu-context-slide', f'{nm} P · context menu of a slide', w(app),
                context_popover('slide', 120, 250))
        if app == 'tables':
            add(app, 67, 'menu-formula', f'{nm} P · Formula', w(app), popup('head.function'))
            add(app, 68, 'menu-category', f'{nm} P · Add category', w(app), popup('head.category'))
        if app == 'writer':
            add(app, 67, 'popover-styles', f'{nm} P · paragraph styles', w(app), style_menu)
            add(app, 68, 'popover-fonts', f'{nm} P · Fonts', w(app),
                proposals.row_popover('insp.text.style.1', 'Family', parts.fonts_popover))
            add(app, 69, 'popover-colors', f'{nm} P · Colors', w(app),
                proposals.row_popover('insp.text.style.1', 'Text color', parts.colors_popover))
        # find, notices, views
        add(app, 70, 'find', f'{nm} P · Find', w(app, find='find'))
        add(app, 71, 'find-replace', f'{nm} P · Find and Replace', w(app, find='replace'))
        add(app, 72, 'notices', f'{nm} P · notices', w(app, banner=['small', 'warnings']),
            size=(1024, 600))
        add(app, 73, 'open-documents', f'{nm} P · Open documents', w(app), overview)
        if app == 'slides':
            add(app, 74, 'light-table', f'{nm} P · light table', w(app, view='light-table'))
            add(app, 75, 'outline', f'{nm} P · outline', w(app, view='outline', mode='Outline'))
        # the chooser and the dialogs
        add(app, 80, 'chooser', f'{nm} P · template chooser', chooser(app))
        add(app, 81, 'settings-general', f'{nm} P · Settings, General', w(app), settings_dialog(app))
        add(app, 82, 'settings-rulers', f'{nm} P · Settings, Rulers', w(app),
            settings_dialog(app, 'rulers'))
        add(app, 83, 'settings-auto', f'{nm} P · Settings, Auto-Correction', w(app),
            settings_dialog(app, 'auto'))
        if app == 'slides':
            add(app, 84, 'settings-slideshow', f'{nm} P · Settings, Slideshow', w(app),
                settings_dialog(app, 'slideshow'))
        add(app, 85, 'shortcuts', f'{nm} P · Keyboard Shortcuts', w(app), shortcuts_dialog(app))
        add(app, 86, 'commands', f'{nm} P · Search Commands', w(app), command_dialog(app))
        add(app, 87, 'export', f'{nm} P · Export', w(app), export_dialog(app))
        add(app, 88, 'close', f'{nm} P · closing a new document', w(app), close_dialog(app))
        # the objects of phase C2: the tabs of each kind (docs/phases/C2.md, part 1)
        n = 200
        for kind, (title, names_) in objects.KINDS.items():
            for name in names_:
                add(app, n, f'format-{kind}-{name}', f'{nm} P · Format, {title}, {name}',
                    w(app, context=kind, tab=name), tall=True)
                n += 1
        # and what an object shows on the canvas, which is one for the three apps
        if app == 'writer':
            for i, (slug, title, kw) in enumerate(OBJECT_SCENES):
                add(app, 240 + i, slug, f'{nm} P · {title}', w(app, **kw),
                    objects.settle_bar if 'mode_bar' in kw else None)
            for i, (slug, title, context, cid) in enumerate(READY):
                add(app, 260 + i, f'popover-{slug}', f'{nm} P · {title}', w(app, context=context, tab='style'),
                    popup(cid))
            add(app, 268, 'menu-thread', f'{nm} P · menu of a thread', w(app, context='shape', shows='thread'),
                context_popover('thread', 560, 330))
            add(app, 270, 'dialog-adjust-image', f'{nm} P · Adjust Image', w(app, context='image', tab='image'),
                objects.adjust_dialog, size=(1280, 1000))
            add(app, 271, 'dialog-record-audio', f'{nm} P · Record Audio', w(app), objects.record_dialog)
        # a comment on a sheet or a slide itself, which Writer does not have
        if app != 'writer':
            add(app, 249, 'object-comment', f'{nm} P · a comment on the {"sheet" if app == "tables" else "slide"} itself',
                w(app, level=SHEET if app == 'tables' else FORMAT, mode_bar='comment'), objects.settle_bar)
        # the text and its styles of phase C3 (B-270), which are the same in the three apps
        if app == 'writer':
            for n, slug, title, tab, shows in texts.SCENES:
                add(app, n, slug, f'{nm} P · {title}', texts.showing(shows, w(app, tab=tab)), tall=True)
            for n, slug, title, shows, cid in texts.OPENS:
                build = w(app, tab='style')
                add(app, n, slug, f'{nm} P · {title}', texts.showing(shows, build) if shows else build,
                    texts.open_row(cid), size=(1280, 1700))
            for n, slug, title, after, size in texts.OVER:
                add(app, n, slug, f'{nm} P · {title}', w(app), after, size=size)
            add(app, 417, 'sidebar-spelling', f'{nm} P · sidebar, Spelling and Grammar',
                w(app, mode='Spelling and Grammar'))
            add(app, 418, 'settings-auto-whole', f'{nm} P · Settings, Auto-Correction, whole', w(app),
                settings_dialog(app, 'auto'), size=(1280, 1700))
            add(app, 415, 'menu-context-text', f'{nm} P · context menu of the text', w(app),
                context_popover('corrected', 560, 110), size=(1280, 960))
        # the tables of phase C4 (B-271): the panes are drawn in the three
        # apps, and what is one for them in Desk Tables
        if app == 'tables':
            for n, slug, title, shows in cells.SCENES:
                add(app, n, slug, f'{nm} P · {title}', cells.showing(shows, w(app, tab='cell')), tall=True)
            rules = cells.showing('rules', w(app, tab='cell'))
            for n, slug, title, build, after, size in (
                    (510, 'menu-data-format', 'data formats', w(app, tab='cell'), menu_at(cells.DATA_FORMATS, 1190, 232),
                     (1280, 960)),
                    (511, 'popover-border-styles', 'border styles', w(app, tab='cell'), popup('insp.border-styles'),
                     (1280, 1400)),
                    (512, 'popover-rules', 'new highlighting rule', rules, popup('insp.rules'), (1280, 1700)),
                    (513, 'menu-table-style', 'commands of a table style', w(app, tab='table'),
                     popup('insp.table-style'), (1280, 720)),
                    (514, 'dialog-custom-format-number', 'custom format of a number', w(app, tab='cell'),
                     cells.custom_format('Number', True), (1280, 820)),
                    (515, 'dialog-custom-format-date', 'custom format of a date', w(app, tab='cell'),
                     cells.custom_format('Date & Time'), (1280, 820)),
                    (516, 'dialog-custom-format-text', 'custom format of a text', w(app, tab='cell'),
                     cells.custom_format('Text'), (1280, 820)),
                    (517, 'menu-column', 'menu of a column', w(app, mode_bar='bars'),
                     context_popover('column', 640, 160), (1280, 960)),
                    (518, 'menu-row', 'menu of a row', w(app, mode_bar='bars'), context_popover('row', 226, 240),
                     (1280, 960)),
                    (519, 'menu-table', 'menu of a table', w(app, mode_bar='bars'), context_popover('table', 226, 160),
                     (1280, 960)),
                    (520, 'formula-editor', 'a formula being typed', w(app, mode_bar='formula'), None, (1280, 860)),
                    (521, 'menu-calculations', 'functions of the bar at the foot', w(app),
                     popup('calc.functions'), (1280, 720)),
                    (523, 'menu-format-token', 'menu of a piece of a custom format', w(app, tab='cell'),
                     cells.custom_format('Number', token=True), (1280, 820)),
                    (524, 'menu-formula-token', 'menu of a reference in a formula', w(app, mode_bar='formula'),
                     popup('editor.range'), (1280, 860)),
                    (525, 'formula-arguments', 'the arguments of a function', w(app, mode_bar='arguments'), None,
                     (1280, 860)),
                    (526, 'formula-suggestions', 'the functions suggested', w(app, mode_bar='suggestions'), None,
                     (1280, 860)),
                    (527, 'formula-error', 'the message of a formula', w(app, mode_bar='error'), cells.error_message,
                     (1280, 860)),
                    (528, 'formula-source', 'a cell that another formula fills', w(app, mode_bar='source'), None,
                     (1280, 860)),
                    (529, 'cell-values', 'the values of the column', w(app, mode_bar='values'), None, (1280, 860))):
                add(app, n, slug, f'{nm} P · {title}', build, after, size=size)
        # the charts of phase C5 (B-272), which are the same in the three apps
        if app == 'tables':
            for n, slug, title, shows, tab in charts.SCENES:
                add(app, n, slug, f'{nm} P · {title}', charts.showing(shows, w(app, context='chart', tab=tab)), tall=True)
            chart = w(app, context='chart')
            cell_mode = w(app, context='chart', shows='chart-references')
            for n, slug, title, build, after, size in (
                    (560, 'popover-chart-type', 'the kinds of chart', chart, popup('insp.chart-type'), (1280, 1100)),
                    (561, 'popover-chart-colors', 'the colors of a chart', chart, popup('insp.chart-colors'), (1280, 1700)),
                    (562, 'menu-chart-style', 'commands of a chart style', chart, popup('insp.chart-style'), (1280, 720)),
                    (563, 'menu-context-chart', 'context menu of a chart', chart, context_popover('chart', 480, 330),
                     (1280, 860)),
                    (564, 'chart-references', 'the cells of a chart', cell_mode, None, (1280, 720)),
                    (565, 'menu-chart-series', 'menu of a series in its cells', cell_mode,
                     context_popover('chart-series', 226, 228), (1280, 720)),
                    (568, 'dialog-chart-style', 'a new chart style', chart, charts.style_dialog, (1280, 720))):
                add(app, n, slug, f'{nm} P · {title}', build, after, size=size)
        else:
            data = w(app, context='chart', mode_bar='data')
            add(app, 566, 'chart-data', f'{nm} P · the data of a chart', data, size=(1280, 860))
            if app == 'writer':
                add(app, 567, 'menu-chart-data-row', f'{nm} P · menu of a row of the data', data,
                    context_popover('data-row', 226, 700), size=(1280, 960))
                add(app, 569, 'format-chart-linked', f'{nm} P · a chart linked to a spreadsheet',
                    charts.showing('linked', w(app, context='chart')), tall=True)
        add(app, 522, 'table-bars', f'{nm} P · a table with its bars',
            w(app, context='table', **({'mode_bar': 'bars'} if app == 'tables' else {'shows': 'table-bars'})))
        # narrower windows
        add(app, 90, 'narrow-640', f'{nm} P · 640 px', w(app, narrow='half'), size=(640, 720))
        add(app, 91, 'narrow-640-sidebar', f'{nm} P · 640 px, sidebar', w(app, narrow='half-side'),
            size=(640, 720))
        add(app, 92, 'narrow-500', f'{nm} P · 500 px', w(app, narrow='small'), size=(500, 720))
        add(app, 93, 'narrow-500-inspector', f'{nm} P · 500 px, Inspector', w(app, narrow='small-insp'),
            size=(500, 720))
        add(app, 94, 'narrow-360', f'{nm} P · 360 px', w(app, narrow='tiny'), size=(360, 640))
        add(app, 95, 'narrow-360-insert', f'{nm} P · 360 px, Insert', w(app, narrow='tiny'), popup('head.insert'),
            size=(360, 640))
    return out


SCENES = _scenes()
