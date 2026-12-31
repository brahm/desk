# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Opens the Preferences of Desk Writer, Desk Tables and Desk Slides and
reads their pages and rows (docs/specs/B-153-settings-and-help.md, AC-1 to
AC-8): the pages of the mockups and of the profile, the rows of each, the
rows whose function comes in a later phase, which show off, and the lists
of Template, Ignored Words and Replacements.

Run it with ci/ui-test.sh, which starts a display and the accessibility
bus. It reads with PyGObject and the AT-SPI typelib (gir1.2-atspi-2.0)
and types with xdotool.
"""

import os
import subprocess
import sys
import time
from pathlib import Path

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
TIMEOUT = 20

# The rows every app has, by page; those that show off come after a "-".
GENERAL = [
    "Show Size and Position When Moving Objects", "Curves Default to Bézier",
    "Optimize Movies and Sounds", "Author", "Text Size", "Default Zoom",
    "Show Document Warnings", "Links to the Web", "Include Preview in Document",
]
RULERS = [
    "Ruler Units", "Show Units as Percentage", "Place Origin at Center of Ruler",
    "Color", "Show Guides at Object Center", "Show Guides at Object Edges",
    "Show Guides for Relative Sizing", "Show Guides for Relative Spacing",
]
AUTO = [
    "Correct Spelling Automatically", "Capitalize Words Automatically", "Ignored Words",
    "Use Smart Quotes", "Use Smart Dashes", "Double Quotes", "Single Quotes",
    "Automatically Detect Lists", "Make Links of Web Pages and Emails",
    "Make Links of Phone Numbers", "Apply Link Style", "Superscript Numerical Suffixes",
    "Format Fractions Automatically", "Symbol and Text Substitution", "Replacements",
]

LEARNED = "Desklearned"

# Each app: its binary, its pages in their order, and the rows its profile
# adds to each page, and those it leaves out.
APPS = [
    ("desk-writer", ["General", "Rulers", "Auto-Correction"], {
        "General": ["When Creating One", "Template", "Default Font", "Show Word Count",
                    "Move Objects Aside as Tables Grow", "Invisibles",
                    "Open New Documents in Screen View"],
        "Rulers": ["Show Vertical Ruler", "Page Template Guides"],
    }, ["Use Header Names as Labels", "Show Slide Layouts When Adding a Slide"]),
    ("desk-tables", ["General", "Rulers", "Auto-Correction"], {
        "General": ["When Creating One", "Template", "Use Header Names as Labels",
                    "Show Suggestions When Editing Cells",
                    "Move Objects Aside as Tables Grow"],
    }, ["Show Word Count", "Show Vertical Ruler", "Invisibles", "Default Font",
        "Page Template Guides"]),
    ("desk-slides", ["General", "Slideshow", "Rulers", "Auto-Correction"], {
        "General": ["When Creating One", "Template", "Scale Placed Images to Fit on Slide",
                    "-Show Slide Layouts When Adding a Slide"],
        "Slideshow": ["-Scale Slideshow to Fit the Display", "-Play Movies and Sounds Across Slides",
                      "-Show the Pointer Only on a Link or a Movie", "-Pointer",
                      "-Require a Password to Exit", "-Exit After the Last Slide", "-Show On",
                      "-Show the Presenter Notes"],
        "Rulers": ["Show Vertical Ruler"],
    }, ["Show Word Count", "Invisibles", "Default Font", "Use Header Names as Labels",
        "Page Template Guides"]),
]


# The roles of the rows of Libadwaita: an action row, a switch row and a
# combo row.
ROWS = (Atspi.Role.LIST_ITEM, Atspi.Role.SWITCH, Atspi.Role.COMBO_BOX)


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


def dialog(app):
    """The Preferences dialog, once it shows."""
    try:
        return next(
            (n for n in walk(app) if n.get_role() == Atspi.Role.DIALOG and n.get_name() == "Preferences" and shows(n)),
            None,
        )
    except GLib.GError:
        return None


def rows(preferences):
    """The rows that show, by name, each with whether it can be changed."""
    found = {}
    try:
        for node in walk(preferences):
            if node.get_role() in ROWS and shows(node) and node.get_name():
                # An entry row reads its title twice: "Author Author".
                words = node.get_name().split(" ")
                half = len(words) // 2
                name = " ".join(words[:half]) if half and words[:half] == words[half:] else node.get_name()
                found.setdefault(name, node.get_state_set().contains(Atspi.StateType.SENSITIVE))
    except GLib.GError:
        pass
    return found


def page_buttons(preferences):
    """The buttons of the pages, in their order."""
    return [
        n for n in walk(preferences)
        if n.get_role() == Atspi.Role.PAGE_TAB and shows(n) and n.get_name()
    ]


def named(preferences, name, role):
    try:
        return next((n for n in walk(preferences) if n.get_role() == role and n.get_name() == name and shows(n)), None)
    except GLib.GError:
        return None


def click(window, node):
    """Clicks the middle of `node`: the rows of Libadwaita offer no action
    to the accessibility bus."""
    out = subprocess.run(["xdotool", "getwindowgeometry", window], check=True, capture_output=True, text=True).stdout
    position = next(line for line in out.splitlines() if "Position" in line).split()[1]
    left, top = (int(v) for v in position.split(","))
    box = Atspi.Component.get_extents(node, Atspi.CoordType.WINDOW)
    x, y = left + box.x + box.width // 2, top + box.y + box.height // 2
    subprocess.run(["xdotool", "mousemove", str(x), str(y), "click", "1"], check=True)
    time.sleep(0.5)


def subpages(window, preferences, buttons):
    """Template and Replacements open their lists on a subpage (AC-2,
    AC-4), and a template chosen there is kept."""
    Atspi.Action.do_action(buttons[0], 0)
    template = wait_for("the Template row", lambda: named(preferences, "Template", Atspi.Role.LIST_ITEM))
    click(window, template)
    layout = wait_for("the list of templates", lambda: named(preferences, "Blank Layout", Atspi.Role.LIST_ITEM))
    click(window, layout)
    wait_for("the General page again", lambda: named(preferences, "Template", Atspi.Role.LIST_ITEM))
    config = Path(os.environ["XDG_CONFIG_HOME"]) / "desk" / "preferences.ini"
    check("a template chosen on the subpage is kept for new documents (AC-2)",
          wait_for("the preference", lambda: "=layout" in config.read_text() if config.exists() else False))
    Atspi.Action.do_action(buttons[-1], 0)
    ignored = wait_for("the Ignored Words row", lambda: named(preferences, "Ignored Words", Atspi.Role.LIST_ITEM))
    click(window, ignored)
    word = wait_for("the learned word", lambda: named(preferences, LEARNED, Atspi.Role.LIST_ITEM))
    check("Ignored Words lists the words Learn Spelling kept (AC-8)", word is not None)
    remove = wait_for("its Remove button", lambda: next(
        (n for n in walk(word) if n.get_role() == Atspi.Role.BUTTON and n.get_name() == "Remove"), None))
    Atspi.Action.do_action(remove, 0)
    words = Path(os.environ["XDG_CONFIG_HOME"]) / "desk" / "words.txt"
    check("a word removed there is forgotten (AC-8)",
          wait_for("the word forgotten", lambda: LEARNED not in words.read_text()))
    back = wait_for("the Back button", lambda: named(preferences, "Back", Atspi.Role.BUTTON))
    Atspi.Action.do_action(back, 0)
    replacements = wait_for("the Replacements row", lambda: named(preferences, "Replacements", Atspi.Role.LIST_ITEM))
    # It is the last row of the page: the wheel brings it into the window.
    box = Atspi.Component.get_extents(preferences, Atspi.CoordType.WINDOW)
    out = subprocess.run(["xdotool", "getwindowgeometry", window], check=True, capture_output=True, text=True).stdout
    left, top = (int(v) for v in next(line for line in out.splitlines() if "Position" in line).split()[1].split(","))
    subprocess.run(["xdotool", "mousemove", str(left + box.x + box.width // 2), str(top + box.y + box.height // 2),
                    "click", "--repeat", "30", "5"], check=True)
    time.sleep(1)
    click(window, replacements)
    check("Replacements lists the table on a subpage (AC-4)",
          wait_for("the table", lambda: named(preferences, "(c) \u2192 ©", Atspi.Role.SWITCH)))


def main():
    # A word Learn Spelling kept, which Ignored Words lists.
    words = Path(os.environ["XDG_CONFIG_HOME"]) / "desk" / "words.txt"
    words.parent.mkdir(parents=True, exist_ok=True)
    with words.open("a") as file:
        file.write(f"{LEARNED}\n")
    for binary, pages, adds, absent in APPS:
        process = subprocess.Popen([str(ROOT / "target" / "debug" / binary)])
        try:
            app = wait_for(f"{binary} on the accessibility bus", lambda: app_named(binary))
            window = subprocess.run(
                ["xdotool", "search", "--sync", "--onlyvisible", "--class", binary],
                check=True, capture_output=True, text=True,
            ).stdout.split()[0]
            time.sleep(2)
            subprocess.run(["xdotool", "key", "ctrl+comma"], check=True)
            preferences = wait_for("the Preferences", lambda: dialog(app))
            buttons = wait_for("the buttons of the pages", lambda: page_buttons(preferences))
            names = [b.get_name() for b in buttons]
            check(f"{binary}: the Preferences have the pages {', '.join(pages)} (T018, W015, AC-1)", names == pages)
            seen = {}
            for button in buttons:
                Atspi.Action.do_action(button, 0)
                time.sleep(0.5)
                page = button.get_name()
                common = {"General": GENERAL, "Rulers": RULERS, "Auto-Correction": AUTO}.get(page, [])
                expected = common + adds.get(page, [])
                shown = rows(preferences)
                seen.update(shown)
                for row in expected:
                    later = row.startswith("-")
                    name = row.lstrip("-")
                    if name not in shown:
                        fail(f"{binary}: {page} has no row {name}; it shows {sorted(shown)}")
                    if shown[name] == later:
                        fail(f"{binary}: the row {name} of {page} is {'on' if shown[name] else 'off'}")
                check(f"{binary}: {page} has its rows, and those of later phases are off (AC-2 to AC-7)", True)
            for name in absent:
                if name in seen:
                    fail(f"{binary}: the Preferences show {name}, which another app has")
            check(f"{binary}: the rows of the other apps stay out (AC-1)", True)
            if binary == "desk-writer":
                subpages(window, preferences, buttons)
        finally:
            process.terminate()
            process.wait(timeout=10)


if __name__ == "__main__":
    main()
