# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Opens the Keyboard Shortcuts dialog of Desk Writer, Desk Tables and
Desk Slides and reads its sections and its rows
(docs/specs/B-168-command-register.md, AC-6): the sections of the mockup
`*/85-shortcuts`, made from the register of commands, with the commands of
each app and without those of the others.

Run it with ci/ui-test.sh, which starts a display and the accessibility
bus. It reads with PyGObject and the AT-SPI typelib (gir1.2-atspi-2.0)
and types with xdotool.
"""

import subprocess
import sys
import time
from pathlib import Path

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
TIMEOUT = 20

# Each app: its binary, the titles of its sections in their order, the
# commands it lists and those it does not.
APPS = [
    ("desk-writer", ["Windows", "Panes", "Text", "Objects", "Pages"],
     ["Save", "Bold", "Group", "Show ruler", "Highlight the selection", "Help",
      "Add row above"],
     ["New slide"]),
    ("desk-tables", ["Windows", "Panes", "Text", "Objects", "Sheets and Tables"],
     ["Save", "Show the formula list", "Add row above", "Next sheet", "Undo", "Bold", "Group",
      "Next comment"],
     ["Highlight the selection", "New slide"]),
    ("desk-slides", ["Windows", "Panes", "Text", "Objects", "Slides"],
     ["Save", "New slide", "Skip slide", "Bold", "Group", "Add row above", "Next comment"],
     ["Highlight the selection", "Next sheet"]),
]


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
    if node is None or depth > 60:
        return
    yield node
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


def dialog(app):
    """The Keyboard Shortcuts dialog, once it shows."""
    try:
        return next(
            (n for n in walk(app)
             if n.get_role() == Atspi.Role.DIALOG and n.get_name() in ("Shortcuts", "Keyboard Shortcuts")
             and n.get_state_set().contains(Atspi.StateType.SHOWING)),
            None,
        )
    except GLib.GError:
        return None


def names(node):
    """The names of what the dialog holds, in their order."""
    try:
        return [n.get_name() for n in walk(node) if n.get_name()]
    except GLib.GError:
        return []


def main():
    for binary, sections, listed, absent in APPS:
        process = subprocess.Popen([str(ROOT / "target" / "debug" / binary)])
        try:
            app = wait_for(f"{binary} on the accessibility bus", lambda: app_named(binary))
            subprocess.run(["xdotool", "search", "--sync", "--onlyvisible", "--class", binary],
                           check=True, capture_output=True)
            time.sleep(2)
            subprocess.run(["xdotool", "key", "ctrl+question"], check=True)
            shortcuts = wait_for("the shortcuts", lambda: dialog(app))
            found = wait_for("the rows", lambda: names(shortcuts))
            # The dialog names each section twice, in its list and as a page.
            titles = list(dict.fromkeys(t for t in found if t in sections))
            check(f"{binary}: the sections are {', '.join(sections)} (AC-6)", titles == sections)
            missing = [n for n in listed if n not in found]
            check(f"{binary}: it lists the commands of the app (AC-6)", not missing or fail(f"missing {missing}"))
            others = [n for n in absent if n in found]
            check(f"{binary}: it leaves out the commands of the others (AC-6)",
                  not others or fail(f"listed {others}"))
        finally:
            process.terminate()
            process.wait(timeout=10)


if __name__ == "__main__":
    main()
