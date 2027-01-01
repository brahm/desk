# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Drives Desk Writer and Desk Slides at the widths of the approved
mockups and checks, through the accessibility tree, which buttons the
header bar shows at each, and that none of them is cut off
(docs/specs/B-165-shared-window.md, AC-5 to AC-10; D-066, D-070, B-173),
in English and, at 360 px, in Brazilian Portuguese.

Run it with ci/ui-test.sh, which starts a display and the accessibility
bus. It reads with PyGObject and the AT-SPI typelib (gir1.2-atspi-2.0)
and sizes the window with xdotool.
"""

import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent))
from helpers.chooser import start_blank  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
DOCUMENT = ROOT / "corpus" / "fixtures" / "odf" / "plain.odt"
TIMEOUT = 20
# The frame of a window without a compositor (the solid-csd style of GTK),
# in pixels on each side.
FRAME = 6

# The buttons of the header bar that come and go with the width.
OBJECTS = ["Table", "Chart", "Text Box", "Shape", "Media", "Comment"]
WIDE = ["Sidebar", "Insert", *OBJECTS, "Open Documents", "Find", "Inspector", "Main Menu"]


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


BUTTONS = {Atspi.Role.PUSH_BUTTON, Atspi.Role.TOGGLE_BUTTON}
MENU_ITEMS = {Atspi.Role.MENU_ITEM, Atspi.Role.CHECK_MENU_ITEM}


def header_buttons(app):
    """The buttons that show along the top of the window, by name, with
    their boxes in the window."""
    found = {}
    try:
        for node in walk(app):
            if node.get_role() not in BUTTONS:
                continue
            if not node.get_state_set().contains(Atspi.StateType.SHOWING):
                continue
            box = Atspi.Component.get_extents(node, Atspi.CoordType.WINDOW)
            if box.y < 60 and node.get_name():
                found[node.get_name()] = box
    except GLib.GError:
        return {}
    return found


def shows(node):
    return node.get_state_set().contains(Atspi.StateType.SHOWING)


def main_menu_items(app):
    """Opens the main menu and counts the items it shows. AT-SPI gives the
    items of a menu of GTK 4 no name, so the test counts them."""
    # The toggle inside the menu button is the part that acts.
    button = next(
        n for n in walk(app)
        if n.get_name() == "Main Menu" and n.get_role() == Atspi.Role.TOGGLE_BUTTON
    )
    Atspi.Action.do_action(button, 0)
    menu = wait_for(
        "the main menu",
        lambda: next(
            (n for n in walk(app) if n.get_role() == Atspi.Role.MENU and n.get_name() == "Main Menu" and shows(n)),
            None,
        ),
    )
    time.sleep(0.5)
    items = [n for n in walk(menu) if n.get_role() in MENU_ITEMS and shows(n)]
    subprocess.run(["xdotool", "key", "Escape"], check=True)
    time.sleep(0.5)
    return len(items)


def resize(window, width):
    subprocess.run(["xdotool", "windowsize", "--sync", window, str(width), "720"], check=True)
    time.sleep(1.5)


def window_width(window):
    out = subprocess.run(
        ["xdotool", "getwindowgeometry", window], check=True, capture_output=True, text=True
    ).stdout
    size = next(line for line in out.splitlines() if "Geometry" in line).split()[-1]
    return int(size.split("x")[0])


def start(name, binary, args, env=None):
    """Starts an app and returns its process, its node on the bus and its
    window."""
    process = subprocess.Popen([str(binary), *args], env=env)
    app = wait_for(f"{name} on the accessibility bus", lambda: app_named(binary.name))
    if not args:
        start_blank(name.split()[1])
    wait_for(f"the header bar of {name}", lambda: len(header_buttons(app)) >= 4)
    window = subprocess.run(
        ["xdotool", "search", "--sync", "--onlyvisible", "--class", binary.name],
        check=True, capture_output=True, text=True,
    ).stdout.split()[0]
    return process, app, window


def check_not_cut(name, app, window, width):
    """Checks that no button of the header bar is cut off (AC-9)."""
    # The boxes count from the frame that X draws around the window
    # without a compositor, a few pixels past its edge.
    buttons = header_buttons(app)
    cut = [n for n, box in buttons.items() if box.x < -FRAME or box.x + box.width > window_width(window)]
    check(f"{name} at {width} px cuts off no button of the header bar (AC-9) {cut}", not cut)


def run(name, binary, add, page, args):
    """Checks the window of an app: `add` names its Add button, and `page`
    the first page of its sidebar."""
    process, app, window = start(name, binary, args)
    try:
        # The widths of the mockups (docs/mockups/screens.tsv): 1280, then
        # below each breakpoint of the window. The second one counts the
        # frame of X, as it is close to a breakpoint.
        for width, shown, hidden in [
            (1280, [add, *WIDE], []),
            (640, ["Sidebar", add, "Insert", "Find", "Inspector", "Main Menu"], [*OBJECTS, "Open Documents"]),
            (500 + 2 * FRAME, ["Sidebar", add, "Insert", "Find", "Inspector", "Main Menu"], [*OBJECTS, "Open Documents"]),
            (360, ["Sidebar", "Insert", "Inspector", "Main Menu"], [add, "Find", *OBJECTS, "Open Documents"]),
        ]:
            resize(window, width)
            check(f"{name} reaches {width} px", window_width(window) <= width + 2 * FRAME)
            buttons = header_buttons(app)
            check(
                f"{name} at {width} px shows {', '.join(shown)}",
                all(button in buttons for button in shown),
            )
            check(
                f"{name} at {width} px leaves out {', '.join(hidden) or 'nothing'}",
                not any(button in buttons for button in hidden),
            )
            # The Sidebar button is pressed exactly while the sidebar shows
            # (AC-10). GTK 4 gives a toggle button the state PRESSED, not
            # CHECKED (L-005).
            toggle = next(
                n for n in walk(app)
                if n.get_name() == "Sidebar" and n.get_role() == Atspi.Role.TOGGLE_BUTTON
            )
            shown = page in header_buttons(app)
            pressed = toggle.get_state_set().contains(Atspi.StateType.PRESSED)
            check(f"{name} at {width} px presses Sidebar exactly while the sidebar shows (AC-10)", shown == pressed)
            if width < 720:
                # A pane that would cover the pages waits for its button.
                check(f"{name} at {width} px hides the sidebar", not shown)
            check_not_cut(name, app, window, width)
            # Find stays in the main menu once it leaves the header bar:
            # the menu has one item more at 360 px than at 1280 px.
            if width == 1280:
                wide_menu = main_menu_items(app)
            elif width == 360:
                check(
                    f"{name} at 360 px has Find in the main menu (AC-9)",
                    main_menu_items(app) == wide_menu + 1,
                )
    finally:
        process.terminate()
        process.wait(timeout=10)


def run_in_portuguese(name, binary, args):
    """Checks that the window of an app in Brazilian Portuguese, whose
    words are longer, still reaches 360 px with no button cut off (AC-9)."""
    name = f"{name} in Brazilian Portuguese"
    env = dict(os.environ, LANGUAGE="pt_BR", LC_ALL="pt_BR.UTF-8")
    process, app, window = start(name, binary, args, env)
    try:
        resize(window, 360)
        check(f"{name} reaches 360 px", window_width(window) <= 360 + 2 * FRAME)
        check_not_cut(name, app, window, 360)
    finally:
        process.terminate()
        process.wait(timeout=10)


def run_with_window_buttons(name, binary, args):
    """Checks that no button is cut off in a window that has Minimize and
    Maximize beside Close, as some desktops set, down to its least width
    (AC-9, B-361)."""
    decorate("appmenu:minimize,maximize,close")
    name = f"{name} with three window buttons"
    process, app, window = start(name, binary, args)
    try:
        for width in [500 + 2 * FRAME, 450, 416 + 2 * FRAME]:
            resize(window, width)
            check_not_cut(name, app, window, width)
    finally:
        process.terminate()
        process.wait(timeout=10)


def decorate(layout):
    """Sets which buttons a window has, for the apps that start next."""
    gtk = Path(os.environ["XDG_CONFIG_HOME"]) / "gtk-4.0"
    gtk.mkdir(parents=True, exist_ok=True)
    (gtk / "settings.ini").write_text(f"[Settings]\ngtk-decoration-layout={layout}\n")


def main():
    decorate("appmenu:close")
    work = Path(tempfile.mkdtemp(prefix="desk-narrow-"))
    try:
        document = work / "Plain.odt"
        shutil.copyfile(DOCUMENT, document)
        run("Desk Writer", ROOT / "target" / "debug" / "desk-writer", "Add Page", "Pages", [str(document)])
        run("Desk Slides", ROOT / "target" / "debug" / "desk-slides", "Add Slide", "Navigator", [])
        run_in_portuguese("Desk Writer", ROOT / "target" / "debug" / "desk-writer", [str(document)])
        run_in_portuguese("Desk Slides", ROOT / "target" / "debug" / "desk-slides", [])
        run_with_window_buttons("Desk Writer", ROOT / "target" / "debug" / "desk-writer", [str(document)])
        run_with_window_buttons("Desk Slides", ROOT / "target" / "debug" / "desk-slides", [])
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
