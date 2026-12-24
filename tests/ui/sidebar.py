# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Drives the sidebar of Desk Writer and of Desk Slides: a right click on
a thumbnail, and the Menu key on it, open the menu of the page or of the
slide, and the app goes on (docs/specs/B-165-shared-window.md, AC-14;
B-132, B-174). It also duplicates a slide from that menu, which draws the
thumbnails again while the menu is still there.

Run it with ci/ui-test.sh, which starts a display and the accessibility
bus. It reads with PyGObject and the AT-SPI typelib (gir1.2-atspi-2.0)
and clicks with xdotool.
"""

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


def fail(message):
    print(f"FAIL: {message}")
    sys.exit(1)


def check(what, condition):
    if not condition:
        fail(what)
    print(f"ok - {what}")


def wait_for(what, find):
    deadline = time.monotonic() + TIMEOUT
    while time.monotonic() < deadline:
        found = find()
        if found:
            return found
        time.sleep(0.2)
    fail(f"{what} did not happen")


def walk(node, depth=0):
    yield node
    if depth > 60:
        return
    for i in range(node.get_child_count()):
        child = node.get_child_at_index(i)
        if child is not None:
            yield from walk(child, depth + 1)


def shows(node):
    return node.get_state_set().contains(Atspi.StateType.SHOWING)


def app_named(name):
    desktop = Atspi.get_desktop(0)
    for i in range(desktop.get_child_count()):
        app = desktop.get_child_at_index(i)
        if app is not None and app.get_name() == name:
            return app
    return None


def showing_named(app, name, role=None):
    try:
        return next(
            (n for n in walk(app) if n.get_name() == name and shows(n) and (role is None or n.get_role() == role)),
            None,
        )
    except GLib.GError:
        return None


def in_sidebar(app, name):
    """The thumbnail of that name in the sidebar, at the start of the
    window: a hidden view may hold a slide of the same name off it."""
    try:
        for node in walk(app):
            if node.get_name() == name and node.get_role() == Atspi.Role.LIST_ITEM and shows(node):
                box = Atspi.Component.get_extents(node, Atspi.CoordType.WINDOW)
                if 0 <= box.x < 400 and box.width > 0:
                    return node
    except GLib.GError:
        pass
    return None


def menus(app):
    """The menus that show, as a popover menu is one."""
    try:
        return [n for n in walk(app) if n.get_role() == Atspi.Role.MENU and shows(n) and n.get_name() != "Main Menu"]
    except GLib.GError:
        return []


def at_rest(node):
    """Where `node` is in its window, once it is in it and stays there: a
    row of the sidebar comes in from the side, with the sidebar."""
    before = None
    for _ in range(50):
        try:
            box = Atspi.Component.get_extents(node, Atspi.CoordType.WINDOW)
        except GLib.GError:
            # The app is busy, and does not answer in time.
            box = None
        if box and before and box.x >= 0 and (box.x, box.y, box.width, box.height) == before:
            return box
        before = box and (box.x, box.y, box.width, box.height)
        time.sleep(0.1)
    fail(f"{node.get_name()} did not come to rest in the window")


def click(window, node, button):
    """Clicks the middle of `node` with `button`."""
    out = subprocess.run(["xdotool", "getwindowgeometry", window], check=True, capture_output=True, text=True).stdout
    position = next(line for line in out.splitlines() if "Position" in line).split()[1]
    left, top = (int(v) for v in position.split(","))
    box = at_rest(node)
    x, y = left + box.x + box.width // 2, top + box.y + box.height // 2
    subprocess.run(["xdotool", "mousemove", str(x), str(y), "click", str(button)], check=True)
    time.sleep(1)


def run(name, binary, thumbnail, args):
    process = subprocess.Popen([str(binary), *args])
    try:
        app = wait_for(f"{name} on the accessibility bus", lambda: app_named(binary.name))
        if not args:
            start_blank(name.split()[1])
        window = subprocess.run(
            ["xdotool", "search", "--sync", "--onlyvisible", "--class", binary.name],
            check=True, capture_output=True, text=True,
        ).stdout.split()[0]
        sidebar = wait_for("the Sidebar button", lambda: showing_named(app, "Sidebar", Atspi.Role.TOGGLE_BUTTON))
        # Desk Slides opens with its navigator, Desk Writer with no sidebar.
        time.sleep(2)
        if not in_sidebar(app, f"{thumbnail} 1"):
            Atspi.Action.do_action(sidebar, 0)
        first = wait_for(f"the first thumbnail of {name}", lambda: in_sidebar(app, f"{thumbnail} 1"))

        click(window, first, 3)
        check(f"a right click on a thumbnail leaves {name} running (B-132, B-174)", process.poll() is None)
        check(f"a right click on a thumbnail of {name} opens its menu (AC-14)", wait_for("the menu", lambda: menus(app)))
        subprocess.run(["xdotool", "key", "Escape"], check=True)
        wait_for("the menu to close", lambda: not menus(app))

        click(window, first, 1)
        subprocess.run(["xdotool", "key", "Menu"], check=True)
        check(f"the Menu key on a thumbnail of {name} opens its menu (AC-14)", wait_for("the menu", lambda: menus(app)))
        subprocess.run(["xdotool", "key", "Escape"], check=True)
        wait_for("the menu to close", lambda: not menus(app))
        return process, app, window
    except BaseException:
        process.terminate()
        process.wait(timeout=10)
        raise


def main():
    work = Path(tempfile.mkdtemp(prefix="desk-sidebar-"))
    try:
        document = work / "Plain.odt"
        shutil.copyfile(DOCUMENT, document)
        process, _, _ = run("Desk Writer", ROOT / "target" / "debug" / "desk-writer", "Page", [str(document)])
        process.terminate()
        process.wait(timeout=10)

        process, app, window = run("Desk Slides", ROOT / "target" / "debug" / "desk-slides", "Slide", [])
        try:
            # Duplicate from the menu of the slide: the thumbnails are drawn
            # again while the menu is still there.
            click(window, in_sidebar(app, "Slide 1"), 3)
            wait_for("the menu", lambda: menus(app))
            subprocess.run(["xdotool", "key", "u"], check=True)
            wait_for("a second slide", lambda: in_sidebar(app, "Slide 2"))
            time.sleep(1)
            check("Duplicate from the menu of a slide leaves Desk Slides running", process.poll() is None)
            click(window, in_sidebar(app, "Slide 2"), 3)
            check("the menu of a slide opens again after the thumbnails change", wait_for("the menu", lambda: menus(app)))
        finally:
            process.terminate()
            process.wait(timeout=10)
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
