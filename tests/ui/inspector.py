# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Drives the frame of the Inspector of Desk Writer and of Desk Slides
(docs/specs/B-165-shared-window.md, AC-15 to AC-19; B-223): the first
document of a window opens with the Inspector, and the template chooser
shows none; its first level has the levels of the profile, a
title names the selection, the pane has the width of its mockup, and
each tab has the controls it had before the frame changed.

The count of controls of each tab is kept in tests/ui/inspector.json.
`--record` writes it again from the apps as they are; a count that changes
is a control gained or lost, which the change that does it explains.

Run it with ci/ui-test.sh, which starts a display and the accessibility
bus. It reads with PyGObject and the AT-SPI typelib (gir1.2-atspi-2.0)
and sizes the window with xdotool.
"""

import json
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
COUNTS = Path(__file__).with_name("inspector.json")
# The status page of a level whose controls a later phase builds.
LATER = {"Desk Slides": {"Animate": "No Animations Yet", "Document": "No Document Settings Yet"}}
TIMEOUT = 20
# The names of the levels that a profile may list (AC-15).
LEVELS = {"Format", "Animate", "Data", "Sheet", "Document"}

# What a screen reader counts as a control of a tab.
CONTROLS = {
    Atspi.Role.PUSH_BUTTON, Atspi.Role.TOGGLE_BUTTON, Atspi.Role.CHECK_BOX,
    Atspi.Role.SPIN_BUTTON, Atspi.Role.COMBO_BOX, Atspi.Role.TEXT, Atspi.Role.ENTRY,
    Atspi.Role.SLIDER, Atspi.Role.RADIO_BUTTON, Atspi.Role.LINK,
    getattr(Atspi.Role, "SWITCH", Atspi.Role.CHECK_BOX),
}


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


def extents(node):
    return Atspi.Component.get_extents(node, Atspi.CoordType.WINDOW)


def showing(app):
    """The nodes that show, with their roles, names and boxes."""
    try:
        return [(n, n.get_role(), n.get_name(), extents(n)) for n in walk(app) if shows(n)]
    except GLib.GError:
        return []


def levels(app):
    """The toggles of the first level of the Inspector, from the start of
    the pane: radio buttons in a row at its top, right of the document."""
    nodes = [
        (n, box) for n, role, name, box in showing(app)
        if role == Atspi.Role.RADIO_BUTTON and name in LEVELS and box.width > 0
    ]
    if not nodes:
        return []
    top = min(box.y for _, box in nodes)
    row = sorted((box.x, n) for n, box in nodes if box.y == top)
    return [n for _, n in row]


def pane_box(app):
    """The left edge, the top and the width of the Inspector: the outermost
    box around its first level that starts 12 px before it."""
    row = levels(app)
    if not row:
        return None
    first = extents(row[0])
    left, width = first.x - 12, None
    node = row[0].get_parent()
    while node is not None:
        try:
            box = extents(node)
        except GLib.GError:
            break
        if box.x < left:
            break
        if box.x == left:
            width = box.width
        node = node.get_parent()
    return left, first.y, width


def tabs(app, left):
    """The tabs of the level shown, in the pane."""
    return sorted(
        ((box.x, name, n) for n, role, name, box in showing(app) if role == Atspi.Role.PAGE_TAB and box.x >= left),
        key=lambda t: t[0],
    )


def controls(app, left, top, skip):
    """The controls of the pane that show, without the levels and the tabs."""
    return sum(
        1 for n, role, _, box in showing(app)
        if role in CONTROLS and box.x >= left and box.y >= top and box.width > 0 and n not in skip
    )


def press(node):
    Atspi.Action.do_action(node, 0)
    time.sleep(0.6)


def resize(window, width):
    subprocess.run(["xdotool", "windowsize", "--sync", window, str(width), "800"], check=True)
    time.sleep(1.5)


def drive(name, binary, args, expected_levels, title, widths, counts, record):
    log = tempfile.TemporaryFile(mode="w+")
    process = subprocess.Popen([str(binary), *args], stderr=log)
    try:
        app = wait_for(f"{name} on the accessibility bus", lambda: app_named(binary.name))
        if not args:
            start_blank(name.split()[1])
        window = subprocess.run(
            ["xdotool", "search", "--sync", "--onlyvisible", "--class", binary.name],
            check=True, capture_output=True, text=True,
        ).stdout.split()[0]
        resize(window, 1280)
        time.sleep(1.5)
        if record and not levels(app):
            # The apps before B-223 opened with the Inspector hidden.
            toggle = next(n for n, role, nm, _ in showing(app) if role == Atspi.Role.TOGGLE_BUTTON and nm == "Inspector")
            press(toggle)
        row = wait_for(f"the Inspector of {name}", lambda: levels(app))
        if not record:
            check(f"the first document of a window of {name} opens with the Inspector (B-223)", True)
            check(
                f"the first level of {name} has {', '.join(expected_levels)} (S004, W004, AC-15)",
                [n.get_name() for n in row] == expected_levels,
            )
            check(
                f"the Inspector of {name} names the selection {title} (AC-16)",
                any(role == Atspi.Role.LABEL and nm == title and box.x >= pane_box(app)[0]
                    for _, role, nm, box in showing(app)),
            )
        for level in [n.get_name() for n in row]:
            press(next(n for n in levels(app) if n.get_name() == level))
            left, top, width = pane_box(app)
            if not record and level in widths:
                check(f"the Inspector of {name} is {widths[level]} px wide at {level} (AC-17)", width == widths[level])
            shown = tabs(app, left)
            if not record and level in LATER.get(name, {}):
                check(
                    f"{level} of {name} shows its status page until its phase builds it (AC-19, B-128 AC-5)",
                    any(nm == LATER[name][level] for _, _, nm, box in showing(app) if box.x >= left),
                )
            if not shown:
                key = f"{name}/{level}"
                found = controls(app, left, top, set(levels(app)))
                if record:
                    counts[key] = found
                else:
                    check(f"{key} has its {counts[key]} controls (AC-18, AC-19)", found == counts[key])
                continue
            for _, tab, _ in shown:
                current = tabs(app, left)
                node = next((n for _, t, n in current if t == tab), None)
                if node is None:
                    continue
                press(node)
                key = f"{name}/{level}/{tab}"
                skip = set(levels(app)) | {n for _, _, n in tabs(app, left)}
                found = controls(app, left, top, skip)
                if record:
                    counts[key] = found
                else:
                    # What the format bar of iWork '09 had is here, as in the
                    # iWork of today (S003, W003).
                    check(f"{key} has its {counts[key]} controls (AC-18)", found == counts[key])
        if not record:
            press(levels(app)[0])
            resize(window, 700)
            check(f"the Inspector of {name} is 332 px wide below 720 px (AC-17)", pane_box(app)[2] == 332)
    finally:
        process.terminate()
        process.wait(timeout=10)
    log.seek(0)
    warnings = [line for line in log if "attempt to allocate" in line]
    check(f"{name} opens its document with the Inspector without a broken layout (B-223)", not warnings)


def chooser_alone():
    """The template chooser of an empty window has no Inspector (B-223)."""
    binary = ROOT / "target" / "debug" / "desk-writer"
    process = subprocess.Popen([str(binary)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named(binary.name))
        wait_for("the template chooser", lambda: any(nm == "Choose a Template" for _, _, nm, _ in showing(app)))
        time.sleep(1.5)
        check("the template chooser shows no Inspector (B-223)", not levels(app))
    finally:
        process.terminate()
        process.wait(timeout=10)


def main():
    record = "--record" in sys.argv
    if not record:
        chooser_alone()
    counts = {} if record else json.loads(COUNTS.read_text())
    work = Path(tempfile.mkdtemp(prefix="desk-inspector-"))
    try:
        document = work / "Plain.odt"
        shutil.copyfile(DOCUMENT, document)
        drive("Desk Writer", ROOT / "target" / "debug" / "desk-writer", [str(document)],
              ["Format", "Document"], "Text", {"Format": 332, "Document": 404}, counts, record)
        drive("Desk Slides", ROOT / "target" / "debug" / "desk-slides", [],
              ["Format", "Animate", "Document"], "Slide", {"Format": 372, "Animate": 372}, counts, record)
    finally:
        shutil.rmtree(work, ignore_errors=True)
    if record:
        COUNTS.write_text(json.dumps(counts, indent=1, sort_keys=True) + "\n")
        print(f"recorded {len(counts)} counts in {COUNTS.name}")


if __name__ == "__main__":
    main()
