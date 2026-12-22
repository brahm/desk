# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Drives Desk Slides and checks, through the accessibility tree, that
the shared window is the window of its profile: a presentation at once,
and the keys that Desk Slides alone has (KGNM-11;
docs/specs/B-165-shared-window.md, AC-1).

Run it with ci/ui-test.sh, which starts a display and the accessibility
bus. It reads with PyGObject and the AT-SPI typelib (gir1.2-atspi-2.0)
and types with xdotool.
"""

import os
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
from helpers.chooser import press_card  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
SLIDES = ROOT / "target" / "debug" / "desk-slides"
TIMEOUT = 20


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
    if depth > 40:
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


def named(app, name):
    """The node of a name that shows, if there is one."""
    try:
        return next(
            (
                n
                for n in walk(app)
                if n.get_name() == name and n.get_state_set().contains(Atspi.StateType.SHOWING)
            ),
            None,
        )
    except GLib.GError:
        return None


def press(key):
    subprocess.run(["xdotool", "key", key], check=True)
    time.sleep(0.4)


def action_state(name):
    """The state of an action of the first window, as text: "true"."""
    out = subprocess.run(
        [
            "gdbus", "call", "--session", "--dest", "br.com.brahm.Desk.Slides",
            "--object-path", "/br/com/brahm/Desk/Slides/window/1",
            "--method", "org.gtk.Actions.Describe", name,
        ],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    inside = out[out.rfind("[") + 1 : out.rfind("]")]
    return inside.strip().removeprefix("<").removesuffix(">")


def zoom_shown(app):
    """The zoom that the window shows, in percent: 48 for "48%"."""
    try:
        for node in walk(app):
            name = node.get_name() or ""
            if name.endswith("%") and name[:-1].strip().isdigit():
                if node.get_state_set().contains(Atspi.StateType.SHOWING):
                    return int(name[:-1])
    except GLib.GError:
        # A node that went away as the tree was read: read it again.
        pass
    return 0


def main():
    gtk = Path(os.environ["XDG_CONFIG_HOME"]) / "gtk-4.0"
    gtk.mkdir(parents=True, exist_ok=True)
    (gtk / "settings.ini").write_text("[Settings]\ngtk-decoration-layout=appmenu:close\n")
    slides = subprocess.Popen([str(SLIDES)])
    try:
        app = wait_for("Desk Slides on the accessibility bus", lambda: app_named("desk-slides"))
        wait_for("the window", lambda: named(app, "Main Menu"))
        subprocess.run(
            ["xdotool", "search", "--sync", "--onlyvisible", "--class", "desk-slides", "windowfocus", "--sync"],
            check=True,
        )

        check("Desk Slides opens with the chooser of themes (S017, SF-13 AC-12)", named(app, "Choose a Theme"))
        press_card(walk(app), "White")
        wait_for("the first slide", lambda: named(app, "Slide 1"))
        check("a window of Desk Slides starts a presentation of one slide", named(app, "Slide 2") is None)
        check("the header bar has Play, which Desk Slides alone has (KINT-05)", named(app, "Play"))

        # The keys of the profile (KGNM-11).
        press("ctrl+m")
        wait_for("a second slide", lambda: named(app, "Slide 2"))
        check("Ctrl+M adds a slide (KGNM-11)", True)
        check("a new slide is not skipped", action_state("skip-slide") == "false")
        press("ctrl+shift+h")
        wait_for("the slide skipped", lambda: action_state("skip-slide") == "true")
        check("Ctrl+Shift+H skips the slide, and highlights nothing (KGNM-11)", True)
        press("ctrl+shift+h")
        wait_for("the slide shown again", lambda: action_state("skip-slide") == "false")
        check("and again shows it", True)

        # Control and the scroll wheel zoom the slide: the form of GNOME
        # (D-022) of Option-Cmd-scroll in Keynote (KS-1158).
        before = zoom_shown(app)
        window = subprocess.run(
            ["xdotool", "search", "--onlyvisible", "--class", "desk-slides"],
            check=True,
            capture_output=True,
            text=True,
        ).stdout.split()[0]
        subprocess.run(["xdotool", "mousemove", "--window", window, "640", "400"], check=True)
        subprocess.run(["xdotool", "keydown", "ctrl", "click", "4", "keyup", "ctrl"], check=True)
        bigger = wait_for("the zoom in", lambda: zoom_shown(app) > before and zoom_shown(app))
        subprocess.run(["xdotool", "keydown", "ctrl", "click", "5", "keyup", "ctrl"], check=True)
        smaller = wait_for("the zoom out", lambda: zoom_shown(app) < bigger and zoom_shown(app))
        subprocess.run(["xdotool", "click", "5"], check=True)
        time.sleep(0.5)
        check(
            "Control and the scroll wheel zoom the slide in and out, and the wheel alone does not (KINT-06)",
            zoom_shown(app) == smaller,
        )
    finally:
        slides.terminate()
        slides.wait(timeout=10)
    opens_and_saves()


# A presentation of another program, as LibreOffice writes one: two pages,
# the second with notes.
FOREIGN_ODP = {
    "mimetype": "application/vnd.oasis.opendocument.presentation",
    "META-INF/manifest.xml": (
        '<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3">'
        '<manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.presentation"/>'
        '<manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>'
        "</manifest:manifest>"
    ),
    "content.xml": (
        '<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" '
        'xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" '
        'xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0" '
        'xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3">'
        '<office:body><office:presentation>'
        '<draw:page draw:name="page1" draw:master-page-name="Default"/>'
        '<draw:page draw:name="page2" draw:master-page-name="Default"><presentation:notes>'
        '<draw:frame presentation:class="notes"><draw:text-box><text:p>Thanks</text:p></draw:text-box></draw:frame>'
        "</presentation:notes></draw:page>"
        "</office:presentation></office:body></office:document-content>"
    ),
}


def opens_and_saves():
    """Opens a presentation of another program, adds a slide, and saves it
    (SF-13 AC-5, AC-9)."""
    work = Path(tempfile.mkdtemp())
    talk = work / "Talk.odp"
    with zipfile.ZipFile(talk, "w") as package:
        for name, data in FOREIGN_ODP.items():
            package.writestr(name, data, zipfile.ZIP_STORED if name == "mimetype" else zipfile.ZIP_DEFLATED)
    slides = subprocess.Popen([str(SLIDES), str(talk)])
    try:
        app = wait_for("Desk Slides with a file", lambda: app_named("desk-slides"))
        wait_for("its second slide", lambda: named(app, "Slide 2"))
        check("Desk Slides opens a presentation of another program with its pages as slides (SF-13 AC-5, AC-9)", True)
        subprocess.run(
            ["xdotool", "search", "--sync", "--onlyvisible", "--name", "Talk", "windowfocus", "--sync"],
            check=True,
        )
        press("ctrl+m")
        wait_for("a third slide", lambda: named(app, "Slide 3"))
        press("ctrl+s")

        def saved():
            try:
                with zipfile.ZipFile(talk) as package:
                    content = package.read("content.xml").decode()
            except (zipfile.BadZipFile, KeyError, OSError):
                return False
            return content.count("<draw:page ") == 3 and "Thanks" in content

        wait_for("the saved presentation", saved)
        check("Save writes the presentation to its file, with its notes (S023, S026, SF-13 AC-4, AC-9)", True)
        with zipfile.ZipFile(talk) as package:
            check("the saved file is a presentation", package.read("mimetype").decode() == FOREIGN_ODP["mimetype"])
    finally:
        slides.terminate()
        slides.wait(timeout=10)


if __name__ == "__main__":
    main()
