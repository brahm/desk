# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Drives Desk Tables and checks its window of interface B through the
accessibility tree, as a screen reader sees it: the tables and charts
in the sidebar, the header bar, the formula bar, the cell in focus, the
bottom bar with the sheet switcher, the zoom over the sheet, the
Inspector, and the shortcuts decided for Desk Tables.

Run it with ci/ui-test.sh, which starts a display and the accessibility
bus. It reads with PyGObject and the AT-SPI typelib (gir1.2-atspi-2.0)
and types with xdotool.
"""

import os
import re
import subprocess
import sys
import tempfile
import time
import zipfile
from pathlib import Path

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent))
from helpers.chooser import press_card, start_blank  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
TABLES = ROOT / "target" / "debug" / "desk-tables"
TIMEOUT = 20
# The window of a new document, which xdotool finds by its title: the
# window takes the title of the tab shown.
TITLE = "Untitled"
# The buttons of the header bar of interface B, by their names (NINT-07).
HEADER = ("Sidebar", "Insert", "Find", "Inspector", "Open Documents", "Main Menu")
OBJECTS = ("Insert Formula", "Table", "Chart", "Text Box", "Shape", "Media", "Comment")
# The key symbols of the function keys the test presses.
FUNCTION_KEYS = {"ctrl+shift+F3": 0xFFC0, "shift+F4": 0xFFC1, "F9": 0xFFC6, "F10": 0xFFC7, "shift+F10": 0xFFC7, "F11": 0xFFC8}
# The switcher of the pages of the sidebar, named after the page shown.
SIDEBAR = "Tables and Charts"


def wait_for(what, find):
    """Calls find until it returns something true, or fails."""
    deadline = time.monotonic() + TIMEOUT
    while time.monotonic() < deadline:
        found = find()
        if found:
            return found
        time.sleep(0.2)
    fail(f"{what} did not happen")


def fail(message):
    print(f"FAIL: {message}")
    sys.exit(1)


def check(what, condition):
    if not condition:
        fail(what)
    print(f"ok - {what}")


def walk(node, depth=0):
    # The Collections of the Fonts popover are 44 levels down.
    yield node
    if depth > 60:
        return
    for i in range(node.get_child_count()):
        child = node.get_child_at_index(i)
        if child is not None:
            yield from walk(child, depth + 1)


def app_named(name):
    desktop = Atspi.get_desktop(0)
    for i in range(desktop.get_child_count()):
        app = desktop.get_child_at_index(i)
        if app is not None and app.get_name() == name:
            return app
    return None


def showing(node):
    return node is not None and node.get_state_set().contains(Atspi.StateType.SHOWING)


def showing_named(app, name):
    """The node of a name that shows, if there is one."""
    try:
        return next((n for n in walk(app) if n.get_name() == name and showing(n)), None)
    except GLib.GError:
        return None


def extents(node):
    return Atspi.Component.get_extents(node, Atspi.CoordType.WINDOW)


def press(*keys):
    for key in keys:
        if key in FUNCTION_KEYS:
            # The xdotool of Ubuntu 26.10 sends a function key with Alt;
            # AT-SPI sends it plain, with Shift, which is 1, and Ctrl, which
            # is 4, locked for the time of it.
            held = ("shift+" in key) + 4 * ("ctrl+" in key)
            if held:
                Atspi.generate_keyboard_event(held, None, Atspi.KeySynthType.LOCKMODIFIERS)
            Atspi.generate_keyboard_event(FUNCTION_KEYS[key], None, Atspi.KeySynthType.SYM)
            if held:
                Atspi.generate_keyboard_event(held, None, Atspi.KeySynthType.UNLOCKMODIFIERS)
        else:
            subprocess.run(["xdotool", "key", key], check=True)
        time.sleep(0.08)
    time.sleep(0.3)


def type_text(text):
    subprocess.run(["xdotool", "type", "--delay", "60", text], check=True)
    time.sleep(0.3)


def window_call(method, *arguments, window=1):
    """Calls a method of the actions of a window, the first unless told, as
    GTK puts them on the session bus."""
    return subprocess.run(
        [
            "gdbus", "call", "--session", "--dest", "br.com.brahm.Desk.Tables",
            "--object-path", f"/br/com/brahm/Desk/Tables/window/{window}",
            "--method", f"org.gtk.Actions.{method}", *arguments,
        ],
        check=True,
        capture_output=True,
        text=True,
    ).stdout


def activate(action, value=None):
    """Activates an action of the first window, as its menu item does: the
    items of GTK's menus have no names for the accessibility tree."""
    parameter = "[]" if value is None else f"[<'{value}'>]"
    window_call("Activate", action, parameter, "{}")


def action_state(name):
    """The state of an action of the first window, as text: "true"."""
    out = window_call("Describe", name)
    inside = out[out.rfind("[") + 1 : out.rfind("]")]
    return inside.strip().removeprefix("<").removesuffix(">")


def enabled(name):
    """Whether an action of the first window can run now."""
    return window_call("Describe", name).startswith("((true")


def resize(width, height):
    subprocess.run(
        ["xdotool", "search", "--name", TITLE, "windowsize", str(width), str(height)],
        check=True,
    )


def sheet_in_view(app):
    """The sheet chosen in the switcher of the bottom bar, as its toggle
    describes it: "Sheet 1 (1 of 2)" (NGNM-13, step 4 of window M+)."""
    try:
        switcher = next(n for n in walk(app) if n.get_name() == "Sheets" and showing(n))
    except (StopIteration, GLib.GError):
        return None
    for i in range(switcher.get_child_count()):
        toggle = switcher.get_child_at_index(i)
        if toggle is not None and toggle.get_state_set().contains(Atspi.StateType.CHECKED):
            return toggle.get_description()
    return None


def open_menus(app):
    """The menus that are open."""
    return [n for n in walk(app) if n.get_role() == Atspi.Role.MENU and showing(n)]


def click(node, button="1"):
    """Clicks a widget of the window in its middle."""
    window = subprocess.run(
        ["xdotool", "search", "--name", TITLE], check=True, capture_output=True, text=True
    ).stdout.split()[0]
    box = extents(node)
    # GTK counts from inside the borders of the window.
    x, y = box.x + box.width // 2 + 14, box.y + box.height // 2 + 14
    subprocess.run(["xdotool", "mousemove", "--window", window, str(x), str(y), "click", button], check=True)


def open_sheet_menu(app, name):
    """Opens the menu of a sheet with a secondary click on its toggle."""
    click(next(n for n in walk(app) if n.get_role() == Atspi.Role.RADIO_BUTTON and n.get_name() == name), "3")
    wait_for("the menu of the sheet", lambda: open_menus(app))


def table_size(app):
    """The rows and columns of the table selected, as the Inspector counts
    them."""
    try:
        spins = {
            n.get_name(): n
            for n in walk(app)
            if n.get_role() == Atspi.Role.SPIN_BUTTON and n.get_name() in ("Rows", "Columns") and showing(n)
        }
        return tuple(int(Atspi.Value.get_current_value(spins[name])) for name in ("Rows", "Columns"))
    except (KeyError, GLib.GError):
        return None


def selected(app, sheet):
    """What is selected, as the area of a sheet describes it to a screen
    reader: "Table 1, A1: 12", or "Table 1, 22 rows, 7 columns"."""
    try:
        area = next(n for n in walk(app) if n.get_role() == Atspi.Role.TEXT and n.get_name() == sheet and showing(n))
        return area.get_description()
    except (StopIteration, GLib.GError):
        return None


def view_of(node):
    """What holds a widget larger than itself, such as the area of a sheet,
    and shows a part of it."""
    whole = Atspi.Component.get_extents(node, Atspi.CoordType.WINDOW)
    while Atspi.Component.get_extents(node, Atspi.CoordType.WINDOW).width >= whole.width:
        node = node.get_parent()
    return node


def double_click(node):
    """Clicks a widget of the window twice, in its middle."""
    window = subprocess.run(
        ["xdotool", "search", "--onlyvisible", "--class", "desk-tables"], capture_output=True, text=True, check=True
    ).stdout.split()[0]
    box = Atspi.Component.get_extents(node, Atspi.CoordType.WINDOW)
    x, y = box.x + box.width // 2, box.y + box.height // 2
    subprocess.run(
        ["xdotool", "mousemove", "--sync", "--window", window, str(x), str(y), "click", "--repeat", "2", "1"], check=True
    )


def text_of(app, sheet):
    """The text that is edited on a sheet, or nothing while Desk Tables is
    too busy to answer."""
    try:
        area = next(n for n in walk(app) if n.get_role() == Atspi.Role.TEXT and n.get_name() == sheet and showing(n))
        return Atspi.Text.get_text(area, 0, Atspi.Text.get_character_count(area))
    except (StopIteration, GLib.GError):
        return None


def main():
    # The buttons of the window are those of GNOME, Close alone.
    gtk = Path(os.environ["XDG_CONFIG_HOME"]) / "gtk-4.0"
    gtk.mkdir(parents=True, exist_ok=True)
    (gtk / "settings.ini").write_text("[Settings]\ngtk-decoration-layout=appmenu:close\n")
    # The Media Browser reads the folder of the pictures of the user.
    pictures = tempfile.TemporaryDirectory()
    photo = Path(pictures.name) / "browsed.jpg"
    photo.write_bytes((ROOT / "crates" / "desk-render" / "tests" / "two-colors.jpg").read_bytes())
    dirs = Path(os.environ["XDG_CONFIG_HOME"]) / "user-dirs.dirs"
    dirs.write_text(f'XDG_PICTURES_DIR="{pictures.name}"\n')
    # What GTK warns of, read once the windows have closed.
    errors = tempfile.TemporaryFile()
    tables = subprocess.Popen([str(TABLES)], stderr=errors)
    try:
        app = wait_for("Desk Tables on the accessibility bus", lambda: app_named("desk-tables"))
        subprocess.run(
            ["xdotool", "search", "--sync", "--onlyvisible", "--class", "desk-tables", "windowfocus", "--sync"],
            check=True,
        )
        wait_for("the window", lambda: showing_named(app, "Main Menu"))
        check("Desk Tables opens with the template chooser (T020, SF-13 AC-12)", showing_named(app, "Choose a Template"))
        check("and shows no sheet until one is chosen", showing_named(app, "Formula Bar") is None)
        press_card(walk(app), "Blank")
        wait_for("a spreadsheet from Blank", lambda: showing_named(app, "Formula Bar"))

        # The window of interface B (NINT-02, NINT-07).
        missing = [b for b in HEADER + OBJECTS if showing_named(app, b) is None]
        check(
            "the header bar has Sidebar, Insert, the seven objects, Find, the Inspector and the menu (T002, NINT-07)",
            not missing,
        )
        check(
            "the header bar has nothing to customize it (NINT-07)",
            showing_named(app, "Customize Toolbar") is None,
        )
        check("the window has the formula bar (NINT-02)", showing_named(app, "Formula Bar"))
        check(
            "and no format bar: its controls are in the Format pane (T003, NINT-08, step 2 of M+)",
            showing_named(app, "Format Bar") is None,
        )
        check(
            "the bottom bar has the button that adds a sheet and the switcher of the sheets (step 4 of M+)",
            showing_named(app, "Add Sheet") and showing_named(app, "Sheets"),
        )
        zooms = [n for n in walk(app) if n.get_name() == "Zoom In" and showing(n)]
        check("one zoom shows: the window adds none over the area (B-165 AC-5)", len(zooms) == 1)
        zoom = zooms[0]
        check(
            "the zoom floats over the sheet, above the bottom bar (NINT-04, step 4 of M+)",
            zoom and extents(zoom).y + extents(zoom).height <= extents(showing_named(app, "Add Sheet")).y,
        )

        # The tables and charts of the sheet in the sidebar (NINT-03,
        # NGNM-12, step 4 of M+).
        check("the sidebar shows the table of the sheet in view (T006, NINT-03)", showing_named(app, "Table 1"))
        check("under the name of the sheet (NINT-03)", showing_named(app, "In “Sheet 1”"))
        # Its header has the switcher of its pages alone, named after the
        # page shown (B-165 AC-6).
        content = showing_named(app, SIDEBAR)
        check(
            "the sidebar is as high as the window, beside the header bar (NGNM-12)",
            content and abs(extents(content).y - extents(showing_named(app, "Main Menu")).y) < 12,
        )
        check("and has no button to add a table or a chart (B-165 AC-6)", showing_named(app, "Add Table or Chart") is None)

        # The first cell of the table has the focus, and the arrows move it
        # (NTAB-07).
        wait_for("the cell in focus in the formula bar", lambda: showing_named(app, "A1"))
        check("a new document starts in the first cell of its table", True)
        check("the switcher shows the sheet in view (NGNM-13)", sheet_in_view(app) == "Sheet 1 (1 of 1)")
        check(
            "the bottom bar has no calculations of one cell (NINT-13)",
            showing_named(app, "Instant Calculations") is None,
        )
        press("Right")
        wait_for("B1 in the formula bar", lambda: showing_named(app, "B1"))
        # Tab, Shift+Tab and Return move as in Numbers (B-165 AC-11).
        press("Tab")
        wait_for("C1 in the formula bar", lambda: showing_named(app, "C1"))
        press("shift+Tab")
        wait_for("B1 again", lambda: showing_named(app, "B1"))
        press("Return")
        wait_for("B2 in the formula bar", lambda: showing_named(app, "B2"))
        check("Tab, Shift+Tab and Return move to the next cell of the row or the column (NTAB-07)", True)
        press("shift+Return")
        wait_for("B1 once more", lambda: showing_named(app, "B1"))
        # The cells take what is typed, as in the other apps (B-170).
        type_text("12")
        press("Return")
        type_text("=B1*2")
        press("Return")
        press("Up")
        wait_for("the value of the formula", lambda: selected(app, "Sheet 1") == "Table 1, B2: 24")
        check("a cell takes a number and a formula, and a screen reader hears its value (B-170)", True)
        press("ctrl+z", "ctrl+z")
        wait_for("the first cell empty again", lambda: selected(app, "Sheet 1") == "Table 1, B1: ")
        check("Ctrl+Z takes back what was typed and shows its cell (B-170, NDOC-08)", True)
        # The formula bar has the content of the cell, which can be typed there
        # (T103, NFOR-06).
        content = showing_named(app, "Cell Content")

        def typed_in_bar():
            # The arguments still to fill stand between signs with no width.
            text = Atspi.Text.get_text(content, 0, -1)
            return "".join(c for c in text if c not in "\u2061\u2062\u2063")

        check("the formula bar is empty for an empty cell", typed_in_bar() == "")
        check("and has no Cancel nor Accept", showing_named(app, "Accept") is None)
        double_click(content)
        type_text("30")
        wait_for("Accept in the formula bar", lambda: showing_named(app, "Accept"))
        press("Return")
        wait_for("30 in the cell", lambda: selected(app, "Sheet 1") == "Table 1, B1: 30")
        press("Down")
        wait_for("B2 once more", lambda: showing_named(app, "B2"))
        double_click(content)
        type_text("=B1*2")
        wait_for("the editor over the cell", lambda: showing_named(app, "Formula Editor"))
        check("the text stays as it is typed", typed_in_bar() == "=B1*2")
        press("Return")
        wait_for("the value of the formula", lambda: selected(app, "Sheet 1") == "Table 1, B2: 60")
        wait_for("the formula in the bar", lambda: typed_in_bar() == "=B1×2")
        check("the formula bar shows and takes the content of the cell (T004, T103)", True)
        type_text("=1+")
        wait_for("the editor again", lambda: showing_named(app, "Formula Editor"))
        # A long formula takes more lines (T103 AC-2).
        height = extents(showing_named(app, "Formula Editor")).height
        type_text("+sum(b1:b9)+sum(b1:b8)+sum(b1:b7)+sum(b1:b6)+sum(b1:b5)+")
        wait_for(
            "the lines of a long formula",
            lambda: extents(showing_named(app, "Formula Editor")).height > height + 20,
        )
        press("Escape")
        type_text("=1+")
        press("alt+Up")
        wait_for("the cell above in the formula", lambda: typed_in_bar() == "=1+B1")
        result = showing_named(app, "Formula Result")
        wait_for("the result at the foot", lambda: showing_named(result, "31"))
        type_text("+(")
        wait_for("the notice of an error", lambda: showing_named(result, "The formula has a syntax error."))
        check("the bar at the foot shows the result while a formula is typed (T103, T114)", True)
        press("Escape")
        wait_for("the editor to close", lambda: showing_named(app, "Formula Editor") is None)
        check("Escape leaves the formula as it was", typed_in_bar() == "=B1×2")
        activate("go-to-cell")
        wait_for("the dialog Go to Cell", lambda: showing_named(app, "Go to Cell"))
        type_text("c4")
        press("Return")
        wait_for("C4 in the formula bar", lambda: showing_named(app, "C4"))
        check("Go to Cell goes to a cell by its name (T103)", True)
        type_text("=SEQUENCE(2)")
        press("Return")
        wait_for("the formula that fills the next cell", lambda: typed_in_bar() == "=SEQUENCE(2)")
        check("the formula bar shows the formula that fills a cell (T109)", showing_named(app, "C5"))
        press("ctrl+z")
        wait_for("C4 again", lambda: typed_in_bar() == "" and showing_named(app, "C4"))
        type_text("=1/0")
        press("Return")
        press("Up")
        message = "The formula divides by zero."
        wait_for("the error spoken", lambda: message in selected(app, "Sheet 1"))
        activate("formula-message")
        wait_for("its message", lambda: showing_named(app, message))
        check("Show Formula Message says why a formula has an error (T109)", True)
        press("Escape", "ctrl+z")
        wait_for("C4 once more", lambda: typed_in_bar() == "")

        # The functions take the place of the Inspector, and one of them goes
        # in the formula with its arguments to fill (T104, T115).
        press("ctrl+shift+F3")
        wait_for("the functions", lambda: showing_named(app, "Search Functions"))
        type_text("average")
        wait_for("the help of AVERAGE", lambda: showing_named(app, "AVERAGE"))
        press("Return")
        wait_for("AVERAGE in the formula", lambda: typed_in_bar() == "=AVERAGE(value)")
        type_text("b1:b2")
        wait_for("the cells in the place of the argument", lambda: typed_in_bar() == "=AVERAGE(b1:b2)")
        press("Return")
        wait_for("the Inspector again", lambda: showing_named(app, "Search Functions") is None)
        press("Up")
        wait_for("the average", lambda: selected(app, "Sheet 1") == "Table 1, C4: 45")
        check("the pane of the functions puts one in the formula (T104)", True)
        press("ctrl+z")
        wait_for("C4 empty again", lambda: typed_in_bar() == "")
        type_text("=averagei")
        wait_for("the suggestions", lambda: showing_named(app, "Suggested Functions"))
        press("Tab")
        wait_for("the function suggested", lambda: typed_in_bar().startswith("=AVERAGEIF("))
        check("a function is suggested while its name is typed (T104)", True)
        press("Escape")
        wait_for("the editor closed", lambda: showing_named(app, "Formula Editor") is None)

        # The bar at the foot computes the selected cells, its menu chooses
        # the functions, and Insert Formula puts one in the table.
        press("Up", "Up", "Up", "Left", "shift+Down")
        chips = lambda: showing_named(app, "Instant Calculations")
        wait_for("the sum at the foot", lambda: chips() and showing_named(showing_named(chips(), "Sum"), "90"))
        check("no median before it is chosen", showing_named(chips(), "Median") is None)
        click(showing_named(app, "Choose the Functions"))
        wait_for("the menu of the functions", lambda: open_menus(app))
        press(*["Down"] * 7, "Return")
        wait_for("the median at the foot", lambda: showing_named(chips(), "Median"))
        check("the bar at the foot shows the functions chosen (T008, NS-0616)", True)
        # T105 AC-12.
        pane, bar = extents(showing_named(app, "Arrange")), extents(showing_named(app, "Formula Bar"))
        check(
            "the two bars go over and under the Inspector too (B-273)",
            bar.x + bar.width > pane.x + pane.width
            and bar.y + bar.height <= pane.y
            and extents(showing_named(app, "Choose the Functions")).x > pane.x,
        )
        activate("quick-formula", "SUM")
        # B1 is a header, which stays out of it.
        wait_for("the sum under the cells", lambda: selected(app, "Sheet 1") == "Table 1, B3: 60")
        check("a quick formula goes under the selected cells (T105)", True)
        press("ctrl+z")
        activate("go-to-cell")
        wait_for("the dialog once more", lambda: showing_named(app, "Go to Cell"))
        type_text("c4")
        press("Return")
        wait_for("C4 at last", lambda: selected(app, "Sheet 1") == "Table 1, C4: ")
        press("Up", "Up", "Up", "Left")
        press("ctrl+z", "ctrl+z")
        wait_for("the cells empty again", lambda: selected(app, "Sheet 1") == "Table 1, B1: ")
        press("shift+Down", "shift+Down")
        wait_for("a range in the formula bar", lambda: showing_named(app, "B1:B3"))
        check("Shift and the arrows select a range of cells (NTAB-07)", True)

        # Alt and the arrows add as many rows and columns as are selected,
        # as in the other apps, and Ctrl+Z takes them back (TAB-10, NTAB-06,
        # NDOC-08).
        check("the table of the Blank template has 22 rows and 7 columns", table_size(app) == (22, 7))
        press("alt+Down")
        wait_for("three rows added", lambda: table_size(app) == (25, 7))
        check("Alt+Down adds below as many rows as are selected (NTAB-06, TAB-10)", True)
        press("alt+Right")
        wait_for("a column added", lambda: table_size(app) == (25, 8))
        check("Alt+Right adds a column after (NTAB-06)", True)
        press("alt+Up")
        wait_for("three rows added above", lambda: showing_named(app, "B4:B6"))
        check("Alt+Up adds rows above, and the cells move down with them (NTAB-06)", table_size(app) == (28, 8))
        press("alt+Left")
        wait_for("a column added before", lambda: table_size(app) == (28, 9))
        check("Alt+Left adds a column before (NTAB-06)", True)
        press("ctrl+z", "ctrl+z", "ctrl+z", "ctrl+z")
        wait_for("the rows back", lambda: table_size(app) == (22, 7))
        check("Ctrl+Z takes the rows and the columns back (NDOC-08)", showing_named(app, "B1:B3"))
        press("ctrl+shift+z")
        wait_for("the rows again", lambda: table_size(app) == (25, 7))
        check("Ctrl+Shift+Z brings a change back (T019, NDOC-08)", True)
        press("ctrl+z")
        wait_for("the rows back again", lambda: table_size(app) == (22, 7))

        # The keys of the text format the cells selected (B-125 AC-27).
        check("Bold is off in the new cells", action_state("bold") == "false")
        press("ctrl+b")
        wait_for("Bold on in the cells", lambda: action_state("bold") == "true")
        check("the alignment of a new cell is automatic (NS-0422)", action_state("align") == "'auto'")
        activate("align", "right")
        wait_for("the cells at the right", lambda: action_state("align") == "'right'")
        press("ctrl+alt+u")
        wait_for("the cells aligned by what they hold", lambda: action_state("align") == "'auto'")
        press("ctrl+z", "ctrl+z", "ctrl+z")
        wait_for("the cells as they were", lambda: action_state("bold") == "false")
        check("Ctrl+B and the alignments format the selected cells (T133, T140, NS-0185)", True)

        # Menu and Shift+F10 open the context menu of the table (NINT-16).
        for key in ("Menu", "shift+F10"):
            press(key)
            wait_for(f"the context menu by {key}", lambda: menus(app))
            press("Escape")
            wait_for("the context menu to close", lambda: not menus(app))
        check("Menu and Shift+F10 open the context menu of the table (NINT-16)", True)

        # The levels of the Inspector: Format, Data and Sheet, and the name
        # of the table in Format (NINT-09, B-165 AC-9).
        # It opens with the document, as in iWork (B-223), and Ctrl+Alt+I
        # hides it and shows it.
        wait_for("the Inspector", lambda: showing_named(app, "Header Rows"))
        press("ctrl+alt+i")
        wait_for("the Inspector to hide", lambda: showing_named(app, "Header Rows") is None)
        press("ctrl+alt+i")
        wait_for("the Inspector back", lambda: showing_named(app, "Header Rows"))
        check("the Inspector opens with the document, and Ctrl+Alt+I hides and shows it (B-223)", True)
        for level in ("Format", "Data", "Sheet"):
            check(f"the Inspector has the level {level} (T005, NINT-09)", showing_named(app, level))
        check(
            "the Format pane of a table has the tabs Table, Cell, Text and Arrange (B-170 AC-26)",
            all(showing_named(app, tab) for tab in ("Cell", "Text", "Arrange")),
        )
        press("ctrl+alt+i")

        press("ctrl+shift+a")
        wait_for("nothing selected", lambda: showing_named(app, "B1:B3") is None)
        check("Ctrl+Shift+A selects nothing (B-165 AC-11)", True)
        type_text("x")
        check("a key typed with nothing selected changes nothing (B-170)", not enabled("undo"))

        # Sheets are added, shown, renamed and deleted (NTAB-02, NTAB-04).
        activate("add-sheet")
        wait_for("the new sheet", lambda: sheet_in_view(app) == "Sheet 2 (2 of 2)")
        check(
            "the Add button adds a sheet with a table after the one shown (NTAB-02)",
            showing_named(app, "In “Sheet 2”") and showing_named(app, "Table 1"),
        )
        first = next(
            n for n in walk(app) if n.get_role() == Atspi.Role.RADIO_BUTTON and n.get_name() == "Sheet 1"
        )
        # A screen reader clicks it as its action does.
        Atspi.Action.do_action(first, 0)
        wait_for("the first sheet", lambda: sheet_in_view(app) == "Sheet 1 (1 of 2)")
        check("a sheet chosen in the switcher shows (NGNM-13, step 4 of M+)", showing_named(app, "In “Sheet 1”"))
        press("alt+Page_Down")
        wait_for("the second sheet", lambda: sheet_in_view(app) == "Sheet 2 (2 of 2)")
        press("alt+Page_Up")
        wait_for("the first sheet again", lambda: sheet_in_view(app) == "Sheet 1 (1 of 2)")
        check("Alt+Page Down and Alt+Page Up show the sheet after and before (NGNM-13, D-023)", True)
        activate("rename-sheet")
        wait_for("the dialog", lambda: showing_named(app, "Rename Sheet"))
        press("ctrl+a")
        type_text("Receitas")
        press("Return")
        wait_for("the new name", lambda: sheet_in_view(app) == "Receitas (1 of 2)")
        check("a sheet takes a new name (NTAB-04)", showing_named(app, "In “Receitas”"))
        activate("duplicate-sheet")
        wait_for("the copy", lambda: sheet_in_view(app) == "Receitas (copy) (2 of 3)")
        check("Duplicate Sheet puts a copy after the sheet (NTAB-02)", True)
        activate("move-sheet", "up")
        wait_for("the copy moved up", lambda: sheet_in_view(app) == "Receitas (copy) (1 of 3)")
        check("a sheet moves up in the list (T039, NTAB-03)", True)
        # The menu of another sheet, closed with nothing chosen in it, leaves
        # the next command to the sheet shown.
        open_sheet_menu(app, "Sheet 2")
        press("Escape")
        wait_for("the menu to close", lambda: not open_menus(app))
        activate("delete-sheet")
        wait_for("the copy deleted", lambda: sheet_in_view(app) == "Receitas (1 of 2)")
        check("Delete takes the sheet away (NTAB-02)", showing_named(app, "Receitas (copy)") is None)
        press("ctrl+z")
        wait_for("the copy back", lambda: showing_named(app, "Receitas (copy)"))
        check("Ctrl+Z brings the sheet back (NDOC-08)", True)
        open_sheet_menu(app, "Sheet 2")
        press("Up", "Return")
        wait_for("the other sheet deleted", lambda: sheet_in_view(app) == "Receitas (copy) (1 of 2)")
        check("Delete of the menu of another sheet deletes that sheet (NINT-16)", showing_named(app, "Receitas"))
        press("ctrl+z")
        wait_for("the other sheet back, in view", lambda: sheet_in_view(app) == "Sheet 2 (3 of 3)")
        press("alt+Page_Up", "alt+Page_Up")
        wait_for("the first sheet once more", lambda: sheet_in_view(app) == "Receitas (copy) (1 of 3)")

        # A table goes on the sheet, and Delete takes it away (NTAB-05).
        activate("insert-table")
        wait_for("the new table", lambda: showing_named(app, "Table 2"))
        check("the Table button puts a table on the sheet (T050, NTAB-05)", showing_named(app, "A1"))
        press("Escape")
        wait_for("the table selected", lambda: showing_named(app, "Table 2") and not showing_named(app, "A1"))
        check(
            "a table selected whole says its rows and columns to a screen reader (B-170)",
            selected(app, "Receitas (copy)") == "Table 2, 10 rows, 5 columns",
        )
        press("Delete")
        wait_for("the table deleted", lambda: showing_named(app, "Table 2") is None)
        check("Escape selects the table, and Delete takes it away (NTAB-05)", True)

        # The cells of a chart are chosen on the sheet, with a bar over the
        # tabs (T117, C5-chart-references AC-1 to AC-4).
        activate("insert-table")
        wait_for("a table for a chart", lambda: showing_named(app, "Table 2"))
        press("Escape")
        activate("insert-chart")
        wait_for("its chart", lambda: (selected(app, "Receitas (copy)") or "").startswith("Chart"))
        for leave in (lambda: click(showing_named(app, "Done")), lambda: press("Escape")):
            activate("edit-chart-data")
            wait_for("the bar of the cells", lambda: showing_named(app, "Cells of the Chart"))
            wait_for("the dot of the sheet", lambda: showing_named(app, "Receitas (copy) •"))
            leave()
            wait_for("the bar gone", lambda: showing_named(app, "Cells of the Chart") is None)
            check("the chart stays selected", (selected(app, "Receitas (copy)") or "").startswith("Chart"))
        press("ctrl+z", "ctrl+z")
        wait_for("the sheet as it was", lambda: showing_named(app, "Table 2") is None)
        check("Edit Data marks the cells of a chart, and Done and Escape leave them (NS-0511)", True)

        # The other objects are those of the other two apps, with their
        # panes and their commands (B-170 AC-24, AC-26, AC-28).
        sheet = "Receitas (copy)"
        for action, value, spoken, tab in (
            ("insert-shape", "star", "Shape", "Style"),
            ("insert-text-box", None, "Text Box", "Style"),
            ("insert-chart", None, "Chart", "Series"),
        ):
            activate(action, value)
            if action == "insert-text-box":
                # Its text is edited at once.
                press("Escape")
            wait_for(f"{spoken} selected", lambda: (selected(app, sheet) or "").startswith(spoken))
            press("ctrl+alt+i")
            wait_for(f"the pane of {spoken}", lambda: showing_named(app, tab) and showing_named(app, "Arrange"))
            press("ctrl+alt+i")
            press("Delete")
            wait_for(f"{spoken} deleted", lambda: not selected(app, sheet))
        check("the Shape, Text Box and Chart buttons put their objects on the sheet, with their panes (NINT-07, B-170 AC-24)", True)
        activate("insert-shape", "star")
        wait_for("the star again", lambda: (selected(app, sheet) or "").startswith("Shape"))
        # Paste reads the clipboard, and ends a moment after its key.
        for key in ("ctrl+c", "ctrl+v", "ctrl+d", "ctrl+a"):
            press(key)
        count = "(4 objects selected)"
        wait_for("the copies", lambda: (selected(app, sheet) or "").endswith(count))
        # The star just made is in the middle of the view of the sheet.
        activate("group")
        wait_for("the group", lambda: (selected(app, sheet) or "").startswith("Group"))
        area = next(n for n in walk(app) if n.get_role() == Atspi.Role.TEXT and n.get_name() == sheet and showing(n))
        double_click(view_of(area))
        wait_for("a star of the group", lambda: (selected(app, sheet) or "").startswith("Shape"))
        check("the group keeps the lock and the groups of its objects", not enabled("lock") and not enabled("ungroup"))
        press("ctrl+Return")
        wait_for("the group again", lambda: (selected(app, sheet) or "").startswith("Group"))
        press("ctrl+z")
        check("a double click selects an object inside a group, and Ctrl+Return the group (B-124 AC-18, AC-19)", True)
        press("ctrl+shift+a", "ctrl+z", "ctrl+z", "ctrl+z")
        check("Copy, Paste, Duplicate and Select All work on the objects of a sheet (B-170 AC-28)", True)
        # A text box takes what is typed, and is made a placeholder
        # (T026, B-170 AC-33 and AC-35).
        activate("insert-text-box")
        wait_for("the text of the box", lambda: (selected(app, sheet) or "").startswith("Text Box"))
        type_text('"Total" -- ')
        wait_for("the words in the box", lambda: "“Total” —" in (text_of(app, sheet) or ""))
        check("the text of a box on a sheet is typed, with smart quotes and dashes (NS-0667)", True)
        press("ctrl+Return")
        wait_for("the box selected", lambda: (selected(app, sheet) or "").startswith("Text Box"))
        check("a text box can be a text placeholder", enabled("define-text-placeholder"))
        check("and not a media placeholder", not enabled("define-media-placeholder"))
        # The windows of Colors and Fonts of iWork are popovers of the pane.
        press("ctrl+shift+c")
        wait_for("the Colors popover", lambda: showing_named(app, "Blue 3"))
        press("Escape")
        wait_for("the Colors popover to close", lambda: showing_named(app, "Blue 3") is None)
        activate("fonts")
        wait_for("the Fonts popover", lambda: showing_named(app, "Strikethrough Color"))
        press("Escape")
        wait_for("the Fonts popover to close", lambda: showing_named(app, "Strikethrough Color") is None)
        check("Colors and Fonts open for the text of a box (T012, NS-0172, NS-0254)", True)
        press("ctrl+shift+alt+t")
        press("Delete")
        wait_for("the box to go away", lambda: not (selected(app, sheet) or "").startswith("Text Box"))
        check("Ctrl+Return leaves the text of a box and selects the box (B-124 AC-14)", True)

        # The Media Browser puts a picture on the sheet (INT-14, B-170 AC-36).
        activate("media-browser")
        cell = wait_for("the photograph in the Media Browser", lambda: showing_named(app, "browsed.jpg"))
        double_click(cell)
        wait_for("the photograph on the sheet", lambda: (selected(app, sheet) or "").startswith("Image"))
        check("a photograph of the Media Browser goes on the sheet (T011, B-036)", True)
        check("an image can be a media placeholder", enabled("define-media-placeholder"))
        press("Delete")

        # With nothing selected, a comment is on the sheet itself, in a box
        # that is written in (T174, B-169 AC-11 and AC-12).
        press("ctrl+shift+k")
        wait_for("the box of the comment", lambda: text_of(app, "Comment") == "")
        type_text("Ask Bo")
        press("Escape")
        wait_for("its text", lambda: text_of(app, "Comment") == "Ask Bo")
        activate("next-comment")
        activate("show-comments")
        wait_for("the box to hide", lambda: text_of(app, "Comment") is None)
        activate("show-comments")
        wait_for("the box again", lambda: text_of(app, "Comment") == "Ask Bo")
        showing_named(app, "Delete Comment").do_action(0)
        wait_for("the comment to go", lambda: text_of(app, "Comment") is None)
        check("Comment with nothing selected writes on the sheet itself (T174)", True)

        # The pages of the sidebar and their shortcuts.
        press("ctrl+shift+f")
        wait_for("the formula list", lambda: showing_named(app, "No Formulas"))
        check("Ctrl+Shift+F shows the formula list, as decided for Desk Tables", action_state("formula-list") == "true")
        press("ctrl+shift+t")
        wait_for("the table styles", lambda: showing_named(app, "Blue"))
        check("Ctrl+Shift+T shows the table styles (NINT-02)", True)
        press("F9")
        wait_for("the sidebar to hide", lambda: showing_named(app, "Table Styles") is None)
        check("F9 hides the sidebar (NGNM-12)", action_state("sidebar") == "false")
        press("F9")
        wait_for("the sidebar back", lambda: showing_named(app, "Table Styles"))

        # Ctrl+/ searches the commands (NGNM-10).
        press("ctrl+slash")
        wait_for("the command search", lambda: showing_named(app, "Search Commands"))
        # Insert › Sheet, the first command that adds a sheet (B-165 AC-10).
        type_text("insert sheet")
        wait_for("the commands found", lambda: showing_named(app, "Commands"))
        time.sleep(0.5)
        press("Return")
        wait_for("the command search to close", lambda: showing_named(app, "Search Commands") is None)
        wait_for("the sheet it added", lambda: sheet_in_view(app) == "Sheet 1 (2 of 4)")
        check("Search Commands finds a command and runs it (NGNM-10)", True)

        # Ctrl+? shows the shortcuts of Desk Tables (NINT-16).
        press("ctrl+question")
        wait_for("the shortcuts", lambda: showing_named(app, "Add row above"))
        check("Ctrl+? shows the shortcuts, Alt and the arrows among them (NINT-16)", True)
        press("Escape")

        # The zoom (NINT-04), from the Default Zoom of the preferences.
        check(
            "a window opens at the Default Zoom, 125% (NS-0641)",
            showing_named(app, "125 %") or showing_named(app, "125%"),
        )
        press("ctrl+plus")
        wait_for("the zoom", lambda: showing_named(app, "150 %") or showing_named(app, "150%"))
        press("ctrl+0")
        wait_for("the zoom back", lambda: showing_named(app, "100 %") or showing_named(app, "100%"))
        check("Ctrl++ and Ctrl+0 zoom the sheet (T014, NINT-04)", True)
        press("ctrl+minus")
        wait_for("the zoom out", lambda: showing_named(app, "75 %") or showing_named(app, "75%"))
        press("ctrl+0")
        wait_for("the zoom back again", lambda: showing_named(app, "100 %") or showing_named(app, "100%"))
        check("Ctrl+- zooms out (NINT-04)", True)

        # The keys of the shared window that the shortcuts window of Desk
        # Tables lists (B-165 AC-11).
        press("ctrl+alt+f")
        wait_for("the search results", lambda: action_state("search") == "true")
        check("Ctrl+Alt+F shows the search results in the sidebar (B-165 AC-11)", True)
        # F11 is pressed in tests/ui/wayland.py, under Sway: this display
        # has no window manager to make a window full screen.
        press("F10")
        wait_for("the main menu", lambda: main_menu_open(app))
        press("Escape")
        wait_for("the main menu to close", lambda: not main_menu_open(app))
        check("F10 opens the main menu (B-165 AC-11)", True)

        # A narrow window (NGNM-01).
        activate("go-to-cell")
        wait_for("the dialog Go to Cell", lambda: showing_named(app, "Go to Cell"))
        type_text("b2")
        press("Return")
        wait_for("B2 in the formula bar", lambda: showing_named(app, "B2"))
        press("shift+Down")
        wait_for("the calculations of two cells", lambda: showing_named(app, "Choose the Functions"))
        resize(640, 600)
        wait_for("the objects to leave the header bar", lambda: showing_named(app, "Chart") is None)
        # T105 AC-11.
        check(
            "and the calculations leave the bar at the foot (B-273)",
            showing_named(app, "Choose the Functions") is None,
        )
        # The breakpoint rebuilds the Insert button, so its buttons come
        # back a moment after the objects leave.
        # Open Documents leaves too, as in the shared window (D-070).
        narrow = [b for b in HEADER if b != "Open Documents"]
        wait_for("the header bar to settle", lambda: all(showing_named(app, b) for b in narrow))
        check(
            "below 720 px the header bar keeps Insert and leaves out the objects (NGNM-01, D-070)",
            showing_named(app, "Open Documents") is None,
        )
        resize(1280, 800)
        window_keys(app, tables)
        errors.seek(0)
        warnings = errors.read().decode(errors="replace")
        if "still has children left" in warnings:
            fail(f"a widget was left behind when a document closed:\n{warnings}")
        check("a document and a window close with no widget left behind (B-165)", True)
    finally:
        if tables.poll() is None:
            tables.terminate()
            tables.wait(timeout=10)
    # Ctrl+Q quits, in an app started again.
    tables = subprocess.Popen([str(TABLES)])
    try:
        app = wait_for("Desk Tables again", lambda: app_named("desk-tables"))
        start_blank("Tables")
        wait_for("its window", lambda: showing_named(app, "Main Menu"))
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", TITLE, "windowfocus", "--sync"],
            check=True,
        )
        # A new spreadsheet nobody touched would close without a question.
        activate("add-sheet")
        press("ctrl+q")
        asked = discard_each(app, "the app to end", lambda: tables.poll() is not None)
        check("Ctrl+Q quits, asking to save a changed document (B-165 AC-11, SF-13 AC-9)", asked == 1)
    finally:
        if tables.poll() is None:
            tables.terminate()
            tables.wait(timeout=10)
    opens_and_saves()
    calculates_in_portuguese()
    picks_on_another_sheet()


# A spreadsheet of another program, as LibreOffice writes one: a sheet
# with a label and a value.
FOREIGN_ODS = {
    "mimetype": "application/vnd.oasis.opendocument.spreadsheet",
    "META-INF/manifest.xml": (
        '<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3">'
        '<manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/>'
        '<manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>'
        "</manifest:manifest>"
    ),
    "content.xml": (
        '<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" '
        'xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" '
        'xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3">'
        '<office:body><office:spreadsheet><table:table table:name="Costs"><table:table-row>'
        '<table:table-cell office:value-type="string"><text:p>Rent</text:p></table:table-cell>'
        '<table:table-cell office:value-type="float" office:value="12"><text:p>12</text:p></table:table-cell>'
        "</table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"
    ),
}


def rulers_and_guides(app, budget):
    """The rulers of a sheet show with Ctrl+R, a drag from one leaves a
    guide on the sheet, and View > Guides takes it off (T171)."""
    check("a spreadsheet opens without rulers", showing_named(app, "Ruler") is None)
    check("Clear All Guides is off on a sheet with no guide", not enabled("clear-guides"))
    press("ctrl+r")
    ruler = wait_for("the ruler", lambda: showing_named(app, "Ruler"))
    check("Ctrl+R shows both rulers", showing_named(app, "Vertical Ruler"))
    geometry = subprocess.run(
        ["xdotool", "search", "--name", "Budget", "getwindowgeometry", "--shell"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    window = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
    box = Atspi.Component.get_extents(ruler, Atspi.CoordType.WINDOW)
    x = int(window["X"]) + box.x + box.width // 3
    y = int(window["Y"]) + box.y + box.height // 2
    subprocess.run(["xdotool", "mousemove", "--sync", str(x), str(y), "mousedown", "1"], check=True)
    for step in range(1, 11):
        subprocess.run(["xdotool", "mousemove", "--sync", str(x), str(y + step * 12)], check=True)
        time.sleep(0.05)
    subprocess.run(["xdotool", "mouseup", "1"], check=True)

    def saved_guides():
        try:
            with zipfile.ZipFile(budget) as package:
                settings = package.read("settings.xml").decode()
        except (zipfile.BadZipFile, KeyError, OSError):
            return None
        found = re.search(r'config:name="Guides"[^>]*>([^<]*)<', settings)
        return found.group(1) if found else ""

    wait_for("Clear All Guides on", lambda: enabled("clear-guides"))
    press("ctrl+s")
    wait_for("the guide in the file", lambda: (saved_guides() or "").startswith("h "))
    check("a drag from the ruler leaves a guide on the sheet, saved with it (T171, AC-31)", True)
    activate("clear-guides")
    wait_for("Clear All Guides off", lambda: not enabled("clear-guides"))
    press("ctrl+s")
    wait_for("the file with no guide", lambda: saved_guides() == "")
    press("ctrl+r")
    wait_for("the rulers to hide", lambda: showing_named(app, "Ruler") is None)
    check("Clear All Guides takes it away, and Ctrl+R hides the rulers (T171)", True)


def calculates_in_portuguese():
    """Types a formula with the names of Brazilian Portuguese, which the
    calculations at the foot show too."""
    env = dict(os.environ, LANGUAGE="pt_BR", LC_ALL="pt_BR.UTF-8")
    tables = subprocess.Popen([str(TABLES)], env=env)
    try:
        app = wait_for("Desk Tables in Portuguese", lambda: app_named("desk-tables"))
        start_blank("Tables")
        wait_for("the first cell", lambda: showing_named(app, "A1"))
        subprocess.run(
            ["xdotool", "search", "--sync", "--onlyvisible", "--class", "desk-tables", "windowfocus", "--sync"],
            check=True,
        )
        press("Down", "Right")
        type_text("=soma(1,5;2)")
        press("Return")
        press("Up")
        spoken = lambda: selected(app, "Planilha 1") or ""
        wait_for("the sum", lambda: spoken().endswith("B2: 3,5"))
        check("a formula takes the names and the separators of Portuguese (T106)", True)
        press("shift+Down")
        # T106 AC-8.
        for name in ("SOMA", "MÉDIA", "MÍNIMO"):
            wait_for(f"{name} at the foot", lambda: showing_named(app, name))
        check("and the calculations at the foot have the names of the language (T106)", True)
    finally:
        tables.terminate()
        tables.wait(timeout=10)


def picks_on_another_sheet():
    """A formula and a rule of highlighting take a cell of another sheet, which
    its tab shows while they wait for it."""
    tables = subprocess.Popen([str(TABLES)])
    try:
        app = wait_for("Desk Tables on the accessibility bus", lambda: app_named("desk-tables"))
        start_blank("Tables")
        wait_for("the first cell", lambda: showing_named(app, "A1"))
        subprocess.run(
            ["xdotool", "search", "--sync", "--onlyvisible", "--class", "desk-tables", "windowfocus", "--sync"],
            check=True,
        )

        def typed_in_bar():
            return Atspi.Text.get_text(showing_named(app, "Cell Content"), 0, -1)

        activate("add-sheet")
        wait_for("the second sheet", lambda: sheet_in_view(app) == "Sheet 2 (2 of 2)")
        activate("previous-sheet")
        wait_for("the first sheet", lambda: sheet_in_view(app) == "Sheet 1 (1 of 2)")
        def click_cell(sheet, row):
            """A click on the first cell of a row, on the sheet shown."""
            area = next(
                n for n in walk(app) if n.get_role() == Atspi.Role.TEXT and n.get_name() == sheet and showing(n)
            )
            box = extents(area)
            window = subprocess.run(
                ["xdotool", "search", "--onlyvisible", "--class", "desk-tables"], capture_output=True, text=True, check=True
            ).stdout.split()[0]
            place = [str(box.x + 150), str(box.y + 113 + 33 * (row - 1))]
            subprocess.run(["xdotool", "mousemove", "--sync", "--window", window, *place, "click", "1"], check=True)

        def click_named(name, role):
            node = wait_for(
                name, lambda: next((n for n in walk(app) if n.get_name() == name and n.get_role() == role and showing(n)), None)
            )
            Atspi.Action.do_action(node, 0)
            return node

        click_cell("Sheet 1", 2)
        wait_for("a cell in the bar", lambda: showing_named(app, "A1"))
        type_text("=")
        wait_for("the formula editor", lambda: typed_in_bar() == "=")
        activate("next-sheet")
        wait_for("the second sheet", lambda: sheet_in_view(app) == "Sheet 2 (2 of 2)")
        check("a formula stays open on another sheet (T103)", typed_in_bar() == "=")
        click_cell("Sheet 2", 2)
        wait_for("the cell in the formula", lambda: typed_in_bar() == "=Sheet 2::Table 1::A2")
        press("Return")
        wait_for("the sheet of the formula", lambda: sheet_in_view(app) == "Sheet 1 (1 of 2)")
        check("a formula takes a cell of another sheet, and Return goes back to its own (T108)", True)

        activate("inspector-tab", "cell")
        click_named("Add Rule", Atspi.Role.TOGGLE_BUTTON)
        wait_for("the rules to choose", lambda: showing_named(app, "Choose a Rule"))
        press("Tab", "Down", "Down", "Return")
        wait_for("the rule chosen", lambda: showing_named(app, "Choose a Rule") is None)
        value = click_named("Use the Value of a Cell", Atspi.Role.TOGGLE_BUTTON)
        # GTK answers a button pressed by its action a moment after.
        wait_for("the button to wait", lambda: value.get_state_set().contains(Atspi.StateType.PRESSED))
        activate("next-sheet")
        wait_for("the second sheet once more", lambda: sheet_in_view(app) == "Sheet 2 (2 of 2)")
        click_cell("Sheet 2", 2)
        wait_for("the sheet of the rule", lambda: sheet_in_view(app) == "Sheet 1 (1 of 2)")
        rule = wait_for("the rule", lambda: showing_named(app, "Conditional Highlighting"))
        texts = [Atspi.Text.get_text(n, 0, -1) for n in walk(rule) if n.get_role() == Atspi.Role.TEXT]
        check("a rule of highlighting takes a cell of another sheet too (T090, B-348)", "Sheet 2::Table 1::A2" in texts)
    finally:
        tables.terminate()
        tables.wait(timeout=10)


def opens_and_saves():
    """Opens a spreadsheet of another program, changes it, and saves it as
    a spreadsheet of Desk (SF-13 AC-9)."""
    work = Path(tempfile.mkdtemp())
    budget = work / "Budget.ods"
    with zipfile.ZipFile(budget, "w") as package:
        for name, data in FOREIGN_ODS.items():
            package.writestr(name, data, zipfile.ZIP_STORED if name == "mimetype" else zipfile.ZIP_DEFLATED)
    tables = subprocess.Popen([str(TABLES), str(budget)])
    try:
        app = wait_for("Desk Tables with a file", lambda: app_named("desk-tables"))
        wait_for("the sheet of the file", lambda: (sheet_in_view(app) or "").startswith("Costs"))
        check("Desk Tables opens a spreadsheet of another program with its sheet (SF-13 AC-3, AC-9)", True)
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Budget", "windowfocus", "--sync"],
            check=True,
        )
        check("Revert is off in a spreadsheet as it was opened", not enabled("revert"))
        activate("add-sheet")
        check("Revert is on from the first change (DOC-11, SF-13 AC-9)", enabled("revert"))
        activate("insert-shape", "star")
        press("ctrl+s")

        def saved(sheets=2):
            try:
                with zipfile.ZipFile(budget) as package:
                    content = package.read("content.xml").decode()
            except (zipfile.BadZipFile, KeyError, OSError):
                return False
            return content.count("<table:table ") == sheets and "desk:table=" in content

        wait_for("the saved spreadsheet", saved)
        check("Save writes the spreadsheet to its file, with its tables as named ranges (T022, T027, SF-13 AC-1, AC-9)", True)
        with zipfile.ZipFile(budget) as package:
            check("the saved file is a spreadsheet", package.read("mimetype").decode() == FOREIGN_ODS["mimetype"])
            check("and has the star of its sheet (B-170 AC-24)", "<draw:custom-shape" in package.read("content.xml").decode())
            check("and has the picture of its first sheet, for the file manager (B-251)", "Thumbnails/thumbnail.png" in package.namelist())
        # A change saves itself two seconds later, also while the sheets
        # are looked at: what only moves the selection is not a change.
        activate("add-sheet")
        end = time.monotonic() + 6
        while time.monotonic() < end:
            activate("previous-sheet")
            time.sleep(0.4)
            activate("next-sheet")
            time.sleep(0.4)
        check("a change saves itself while the sheets are looked at (DOC-11, SF-13 AC-9)", saved(3))
        rulers_and_guides(app, budget)
        activate("set-password")
        wait_for("the question of the password", lambda: showing_named(app, "Cancel"))
        type_text("azul")
        press("alt+v")
        type_text("azul")
        press("Return")

        def encrypted():
            try:
                with zipfile.ZipFile(budget) as package:
                    return b"encryption-data" in package.read("META-INF/manifest.xml")
            except (zipfile.BadZipFile, KeyError, OSError):
                return False

        wait_for("the encrypted file", encrypted)
        check("a spreadsheet takes a password, and its file is encrypted with it (T028, SF-17 AC-1)", enabled("change-password"))
        # The copy is the tab of the window from here on.
        activate("duplicate")
        wait_for("the copy, which has no file", lambda: not enabled("versions"))
        check("the copy of a spreadsheet with a password has it too (W026, DOC-14)", enabled("change-password"))
    finally:
        if tables.poll() is None:
            tables.terminate()
            tables.wait(timeout=10)


def window_keys(app, tables):
    """The keys of the documents and of the windows that the shortcuts
    window of Desk Tables lists, each pressed (B-165 AC-11). Close All
    comes last, as the app ends with its windows."""
    # The tabs all read "Untitled": each document is told by the sheet it
    # shows.
    # Read once the switcher shows again after the window was resized: read
    # sooner it gave None, and the first document could not be told.
    marks = [wait_for("the sheet in view", lambda: sheet_in_view(app))]
    press("ctrl+t")
    wait_for("a second document", lambda: len(document_tabs(app)) == 2)
    marks.append(wait_for("its sheet", lambda: sheet_in_view(app) == "Sheet 1 (1 of 1)" and sheet_in_view(app)))
    press("ctrl+n")
    wait_for("a third document", lambda: len(document_tabs(app)) == 3)
    activate("add-sheet")
    marks.append(wait_for("a sheet more", lambda: sheet_in_view(app) == "Sheet 2 (2 of 2)" and sheet_in_view(app)))
    if len(set(marks)) != 3:
        fail(f"the documents show the same sheet: {marks}")

    def selected_tab(app):
        """The place of the document shown, from 0."""
        shown = sheet_in_view(app)
        return marks.index(shown) if shown in marks else None

    check("Ctrl+T and Ctrl+N open a new document in a tab (T016, D-024)", selected_tab(app) == 2)
    press("ctrl+Page_Up")
    wait_for("the tab before", lambda: selected_tab(app) == 1)
    press("ctrl+Page_Down")
    wait_for("the tab after", lambda: selected_tab(app) == 2)
    check("Ctrl+Page Up and Ctrl+Page Down show the document before and after (D-023)", True)
    press("ctrl+Tab")
    wait_for("the next tab, round to the first", lambda: selected_tab(app) == 0)
    press("ctrl+shift+Tab")
    wait_for("the previous tab, round to the last", lambda: selected_tab(app) == 2)
    check("Ctrl+Tab and Ctrl+Shift+Tab show the next and the previous document (NS-0272, NS-0273)", True)
    press("alt+1")
    wait_for("the first tab", lambda: selected_tab(app) == 0)
    press("alt+3")
    wait_for("the third tab", lambda: selected_tab(app) == 2)
    check("Alt and a number from 1 to 9 show that document", True)
    press("ctrl+w")
    # The third document has a sheet more and no file: it asks first, as
    # Desk Writer asks (SF-13 AC-9).
    wait_for("the question to save", lambda: showing_named(app, "Save Changes?"))
    Atspi.Action.do_action(showing_named(app, "Discard"), 0)
    wait_for("the tab to close", lambda: len(document_tabs(app)) == 2)
    check("Ctrl+W asks to save a changed new document, then closes it (D-023, SF-13 AC-9)", True)
    press("ctrl+shift+d")
    wait_for("the copy", lambda: len(document_tabs(app)) == 3)
    check("Ctrl+Shift+D opens a copy of the document beside it (DOC-14)", True)
    windows = len(frames(app))
    press("ctrl+shift+n")
    wait_for("a new window", lambda: len(frames(app)) == windows + 1)
    wait_for("its chooser", lambda: showing_named(app, "Choose a Template"))
    check("Ctrl+Shift+N opens a new window, with the template chooser (SF-13 AC-12)", True)
    press_card(walk(app), "Blank")
    wait_for("its spreadsheet", lambda: showing_named(app, "Choose a Template") is None)
    # Whichever window has the keyboard, one of its documents changed: a new
    # one that nobody touched closes without a question (B-261).
    window_call("Activate", "add-sheet", "[]", "{}", window=2)
    focus()
    press("ctrl+shift+w")
    # Each changed document of the window has no file, so each asks in turn
    # (DOC-18, SF-13 AC-9).
    asked = discard_each(app, "the window to close", lambda: len(frames(app)) == windows)
    check("Ctrl+Shift+W closes the window, asking for each changed document", asked >= 1)
    focus()
    press("ctrl+alt+w")
    asked = discard_each(app, "the app to end", lambda: tables.poll() is not None)
    check("Ctrl+Alt+W closes every window, asking for each changed document", asked >= 1)


def discard_each(app, what, done):
    """Answers Discard to each Save Changes? until `done`: a new document
    has no file, so each asks in turn as it closes (DOC-18, SF-13 AC-9).
    The number of questions answered."""
    answered = []

    def closed_or_asked():
        if done():
            return "done"
        try:
            discard = showing_named(app, "Discard")
        except GLib.GError:
            return None
        return discard if discard is not None and discard not in answered else None

    while (discard := wait_for(f"a question or {what}", closed_or_asked)) != "done":
        Atspi.Action.do_action(discard, 0)
        answered.append(discard)
    return len(answered)


def focus():
    """Gives the keyboard to a window of Desk Tables: the display has no
    window manager to give it when a window closes."""
    subprocess.run(
        ["xdotool", "search", "--sync", "--name", TITLE, "windowfocus", "--sync"],
        check=True,
    )


def document_tabs(app):
    """The tabs of the documents of the window in focus that show: none
    while it has one document, as the tab bar hides then."""
    try:
        return [n for n in walk(app) if n.get_role() == Atspi.Role.PAGE_TAB and showing(n) and TITLE in (n.get_name() or "")]
    except GLib.GError:
        return []


def frames(app):
    """The windows of the app that show."""
    try:
        return [n for n in walk(app, 38) if n.get_role() == Atspi.Role.FRAME and showing(n)]
    except GLib.GError:
        return []


def main_menu_open(app):
    """Whether the main menu shows: its button is pressed, or its menu is
    in the tree."""
    pressed = (Atspi.StateType.CHECKED, Atspi.StateType.PRESSED, Atspi.StateType.EXPANDED)
    try:
        return any(
            n.get_name() == "Main Menu"
            and showing(n)
            and (n.get_role() == Atspi.Role.MENU or any(n.get_state_set().contains(p) for p in pressed))
            for n in walk(app)
        )
    except GLib.GError:
        return False


def menus(app):
    """The menus that show, as a popover menu is one."""
    try:
        return [n for n in walk(app) if n.get_role() == Atspi.Role.MENU and showing(n) and n.get_name() != "Main Menu"]
    except GLib.GError:
        return []


if __name__ == "__main__":
    main()
