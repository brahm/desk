# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Drives Desk Slides and checks, through the accessibility tree, that
the shared window is the window of its profile: a presentation at once,
and the keys that Desk Slides alone has (KGNM-11;
docs/specs/B-165-shared-window.md, AC-1), and the one slide that shows
(docs/specs/B-170-one-surface.md).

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
from helpers.chooser import press_card, start_blank  # noqa: E402
from tables import press as press_with_functions  # noqa: E402
from tables import extents, text_of, type_text  # noqa: E402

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


def described(name):
    """What the first window says of an action."""
    return subprocess.run(
        [
            "gdbus", "call", "--session", "--dest", "br.com.brahm.Desk.Slides",
            "--object-path", "/br/com/brahm/Desk/Slides/window/1",
            "--method", "org.gtk.Actions.Describe", name,
        ],
        check=True,
        capture_output=True,
        text=True,
    ).stdout


def enabled(name):
    """Whether an action of the first window can run now."""
    return described(name).startswith("((true")


def action_state(name):
    """The state of an action of the first window, as text: "true"."""
    out = described(name)
    inside = out[out.rfind("[") + 1 : out.rfind("]")]
    return inside.strip().removeprefix("<").removesuffix(">")


def activate(name, value=None):
    """Runs an action of the first window, as its menu item does, with a
    value as GVariant writes it."""
    parameter = "[]" if value is None else f"[<{value}>]"
    subprocess.run(
        [
            "gdbus", "call", "--session", "--dest", "br.com.brahm.Desk.Slides",
            "--object-path", "/br/com/brahm/Desk/Slides/window/1",
            "--method", "org.gtk.Actions.Activate", name, parameter, "{}",
        ],
        check=True,
        capture_output=True,
    )
    time.sleep(0.4)


def tabs(app):
    """The tabs of the documents that show: none with one document."""
    try:
        return [
            n
            for n in walk(app)
            if n.get_role() == Atspi.Role.PAGE_TAB
            and n.get_state_set().contains(Atspi.StateType.SHOWING)
            and "Untitled Presentation" in (n.get_name() or "")
        ]
    except GLib.GError:
        return []


def context_menus(app):
    """The menus that show, but the main menu."""
    try:
        return [
            n
            for n in walk(app)
            if n.get_role() == Atspi.Role.MENU
            and n.get_state_set().contains(Atspi.StateType.SHOWING)
            and n.get_name() != "Main Menu"
        ]
    except GLib.GError:
        return []


def comment_on_slide(app):
    """Add Comment of the menu of a slide puts a comment on the slide
    itself, in a box that is written in and moved (S158, B-227)."""

    def box():
        try:
            return next(
                (
                    n
                    for n in walk(app)
                    if (n.get_name() or "").startswith("Comment by")
                    and n.get_state_set().contains(Atspi.StateType.SHOWING)
                ),
                None,
            )
        except GLib.GError:
            return None

    activate("comment-slide")
    wait_for("the box of the comment", lambda: text_of(app, "Comment") == "")
    type_text("Ask Bo")
    press("Escape")
    wait_for("its text", lambda: text_of(app, "Comment") == "Ask Bo")
    check("Add Comment of a slide writes on the slide itself (B-227)", True)
    window = subprocess.run(
        ["xdotool", "search", "--onlyvisible", "--class", "desk-slides"], check=True, capture_output=True, text=True
    ).stdout.split()[0]
    before = extents(box())
    x, y = before.x + 30, before.y + 14
    subprocess.run(["xdotool", "mousemove", "--sync", "--window", window, str(x), str(y), "mousedown", "1"], check=True)
    for step in range(1, 9):
        at = (str(x + 10 * step), str(y + 5 * step))
        subprocess.run(["xdotool", "mousemove", "--sync", "--window", window, *at], check=True)
        time.sleep(0.05)
    subprocess.run(["xdotool", "mouseup", "1"], check=True)

    def moved(dx, dy):
        now = extents(box())
        return abs(now.x - before.x - dx) < 3 and abs(now.y - before.y - dy) < 3

    wait_for("the box to move", lambda: moved(80, 40))
    press("Escape")
    press("ctrl+z")
    wait_for("the box to go back", lambda: moved(0, 0))
    check("the box of a comment moves by its heading, and Undo takes it back (S158)", True)
    named(app, "Delete Comment").do_action(0)
    wait_for("the comment to go", lambda: box() is None)
    check("Delete takes the comment off the slide (S158)", True)


def window_keys(app):
    """The commands that every app has and the slides that a presentation
    goes to, which the survey of Keynote had by their presence alone
    (B-156)."""
    # Slide 2 of three is skipped, which tells the slide shown.
    press("ctrl+shift+h")
    wait_for("the slide skipped", lambda: action_state("skip-slide") == "true")
    press("ctrl+m")
    wait_for("a third slide", lambda: named(app, "Slide 3") and action_state("skip-slide") == "false")
    activate("navigate", "false")
    wait_for("the slide before", lambda: action_state("skip-slide") == "true")
    activate("navigate", "true")
    wait_for("the slide after", lambda: action_state("skip-slide") == "false")
    check("Previous and Next Slide go to the slide before and after (KS-0866)", True)
    activate("navigate", "false")
    wait_for("the second slide", lambda: action_state("skip-slide") == "true")
    activate("go-to-slide", "'last'")
    wait_for("the last slide", lambda: action_state("skip-slide") == "false")
    press("ctrl+shift+h")
    wait_for("the last slide skipped", lambda: action_state("skip-slide") == "true")
    activate("go-to-slide", "'first'")
    wait_for("the first slide", lambda: action_state("skip-slide") == "false")
    check("First and Last Slide go to the first and the last (S011, S047, KS-0866)", True)

    # Colors, with the text of an object and with nothing to color.
    check("Colors is off with nothing selected on the slide (KS-0227)", not enabled("colors"))
    activate("insert-text-box")
    wait_for("Colors on", lambda: enabled("colors"))
    # The menu of the selected object.
    for key in ("Menu", "shift+F10"):
        press_with_functions(key)
        wait_for(f"the menu of {key}", lambda: context_menus(app))
        press("Escape")
        wait_for("the menu to close", lambda: not context_menus(app))
    check("Menu and Shift+F10 open the menu of the object (KS-1194)", True)

    press("ctrl+shift+c")
    wait_for("the Colors popover", lambda: named(app, "Blue 3"))
    check("Shift+Ctrl+C opens the colors of the text (KS-0227, KS-1037, KS-1100)", True)
    press("Escape")
    wait_for("the popover to close", lambda: not named(app, "Blue 3"))

    # The Inspector.
    press_toggle = lambda: next(  # noqa: E731
        n for n in walk(app) if n.get_name() == "Inspector" and n.get_role() == Atspi.Role.TOGGLE_BUTTON
    ).do_action(0)
    levels = ("Format", "Animate", "Document")
    check("the Inspector has the levels of Desk Slides (S004, KS-0865)", all(named(app, level) for level in levels))
    beside = zoom_shown(app)
    press_toggle()
    wait_for("the Inspector to hide", lambda: not any(named(app, level) for level in levels))
    wait_for("the slide as large as the window", lambda: zoom_shown(app) > beside)
    press_toggle()
    wait_for("the Inspector again", lambda: named(app, "Animate"))
    # The slide fits what is left of the window once the pane is in place.
    wait_for("the slide beside the Inspector", lambda: zoom_shown(app) == beside)
    check("the Inspector button hides and shows it (KS-0865)", True)


def slide_shown(app):
    """The slide that the navigator says is selected, as "Slide 2"."""
    try:
        return [
            n.get_name()
            for n in walk(app)
            if n.get_role() == Atspi.Role.LIST_ITEM
            and (n.get_name() or "").startswith("Slide ")
            and n.get_state_set().contains(Atspi.StateType.SELECTED)
        ]
    except GLib.GError:
        return []


def one_slide(app):
    """One slide shows at a time, the one marked in the navigator, and the
    commands act on it (docs/specs/B-170-one-surface.md, AC-2 to AC-7;
    S001, B-263). The presentation has three slides, the last two skipped."""
    shows = lambda name: wait_for(f"{name} selected", lambda: slide_shown(app) == [name])  # noqa: E731
    # Three slides fit in the view at this zoom.
    activate("zoom", "'0.25'")
    activate("go-to-slide", "'last'")
    shows("Slide 3, skipped")
    press("ctrl+shift+h")
    shows("Slide 3")
    check("with slides that fit together, Last Slide goes to the last, and Skip Slide acts on it (AC-2, AC-3)", True)
    activate("go-to-slide", "'first'")
    shows("Slide 1")
    press("ctrl+z")
    shows("Slide 3, skipped")
    check("Undo shows the slide that it changed (AC-7)", True)
    activate("navigate", "false")
    shows("Slide 2, skipped")
    activate("duplicate-slide")
    shows("Slide 3, skipped")
    wait_for("a fourth slide", lambda: named(app, "Slide 4, skipped"))
    activate("delete-slide")
    wait_for("three slides", lambda: not named(app, "Slide 4, skipped"))
    shows("Slide 3, skipped")
    activate("delete-slide")
    wait_for("two slides", lambda: not named(app, "Slide 3, skipped"))
    shows("Slide 2, skipped")
    press("ctrl+z")
    shows("Slide 3, skipped")
    check("a copy shows, and after Delete the slide in the place of the deleted one, or the last (AC-5, AC-6)", True)
    activate("go-to-slide", "'first'")
    shows("Slide 1")


def canvas_fits(app):
    """Whether the canvas is no wider and no taller than what shows of it."""
    try:
        for node in walk(app):
            if node.get_role() == Atspi.Role.SCROLL_PANE:
                canvas = next(
                    (n for n in walk(node) if n.get_role() == Atspi.Role.TEXT and "Untitled" in (n.get_name() or "")),
                    None,
                )
                if canvas is not None:
                    inner, outer = (Atspi.Component.get_extents(n, Atspi.CoordType.WINDOW) for n in (canvas, node))
                    return 0 < inner.width <= outer.width and 0 < inner.height <= outer.height
    except GLib.GError:
        pass
    return False


def fits_again(app):
    """The slide fits the window again when it narrows (AC-10; W038, S044,
    B-222)."""
    activate("zoom", "'fit-page'")
    wide = wait_for("the slide to fit", lambda: zoom_shown(app) > 25 and zoom_shown(app))
    window = subprocess.run(
        ["xdotool", "search", "--onlyvisible", "--class", "desk-slides"],
        check=True, capture_output=True, text=True,
    ).stdout.split()[0]
    size = subprocess.run(
        ["xdotool", "getwindowgeometry", "--shell", window], check=True, capture_output=True, text=True
    ).stdout
    size = dict(line.split("=") for line in size.splitlines() if "=" in line)
    resize = lambda *to: subprocess.run(["xdotool", "windowsize", window, *to], check=True)  # noqa: E731
    for width in ("900", "500"):
        resize(width, size["HEIGHT"])
        wait_for("a smaller slide", lambda: 0 < zoom_shown(app) < wide)
        # A canvas wider than the view has the slide off the middle of it.
        wait_for(f"the canvas as wide as the view at {width} px", lambda: canvas_fits(app))
    resize(size["WIDTH"], "480")
    wait_for("a slide that fits the height", lambda: 0 < zoom_shown(app) < wide)
    resize(size["WIDTH"], size["HEIGHT"])
    wait_for("the slide as before", lambda: zoom_shown(app) == wide)
    check("Fit Slide follows a window made narrower, lower and large again (AC-10, B-222)", True)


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
        check("the header bar has Play, which Desk Slides alone has (S002, KINT-05)", named(app, "Play"))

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

        window_keys(app)
        comment_on_slide(app)
        one_slide(app)
        fits_again(app)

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
            "Control and the scroll wheel zoom the slide in and out, and the wheel alone does not (S044, KINT-06)",
            zoom_shown(app) == smaller,
        )
    finally:
        slides.terminate()
        slides.wait(timeout=10)
    documents()
    opens_and_saves()


def documents():
    """The keys of the tabs of the documents, and Quit (B-156)."""
    slides = subprocess.Popen([str(SLIDES)])
    try:
        app = wait_for("Desk Slides again", lambda: app_named("desk-slides"))
        start_blank("Slides")
        subprocess.run(
            ["xdotool", "search", "--sync", "--onlyvisible", "--class", "desk-slides", "windowfocus", "--sync"],
            check=True,
        )
        # The second slide tells the first document from the other.
        press("ctrl+m")
        wait_for("a second slide", lambda: named(app, "Slide 2"))
        check("one document shows no tab bar (KS-0201)", not tabs(app))
        press("ctrl+t")
        wait_for("a second document", lambda: len(tabs(app)) == 2)
        check("two documents show the tab bar (S013, KS-0201)", True)
        if named(app, "Choose a Theme"):
            press_card(walk(app), "White")
        wait_for("its first slide", lambda: named(app, "Slide 1") and not named(app, "Slide 2"))
        for back, on in (("ctrl+Page_Up", "ctrl+Page_Down"), ("ctrl+shift+Tab", "ctrl+Tab")):
            press(back)
            wait_for("the document before", lambda: named(app, "Slide 2"))
            press(on)
            wait_for("the document after", lambda: named(app, "Slide 1") and not named(app, "Slide 2"))
            check(f"{back} and {on} show the document before and after (KS-0255, KS-0256)", True)
        press("ctrl+q")
        for _ in range(2):
            discard = wait_for("the question or the end", lambda: slides.poll() is not None or named(app, "Discard"))
            if discard is True:
                break
            discard.do_action(0)
            time.sleep(0.5)
        wait_for("the app to end", lambda: slides.poll() is not None)
        check("Ctrl+Q ends the app, asking about each document (KS-0012, KS-1053)", True)
    finally:
        if slides.poll() is None:
            slides.terminate()
            slides.wait(timeout=10)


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


def text_and_objects(app, talk):
    """The text and the objects of Desk Writer on a slide, with the app open:
    written, dressed and joined with its own commands, and then in the file
    (B-002)."""
    activate("insert-text-box")
    wait_for("the words of a new box", lambda: enabled("bold"))
    type_text("Plan the launch")
    wait_for("the words written", lambda: (text_of(app, talk.name) or "").strip() == "Plan the launch")
    press("ctrl+a")

    def selected():
        try:
            areas = [n for n in walk(app) if n.get_role() == Atspi.Role.TEXT and n.get_name() == talk.name]
            return any(Atspi.Text.get_n_selections(area) > 0 for area in areas)
        except GLib.GError:
            return False

    wait_for("the words selected", selected)
    for command in ("bold", "italic", "underline"):
        activate(command)
        wait_for(command, lambda name=command: action_state(name) == "true")
    activate("align", "'center'")
    wait_for("the text in the middle", lambda: action_state("align") == "'center'")
    activate("list-style", "'bullets'")
    press("ctrl+z")
    press("ctrl+shift+z")
    check("Bold, Italic, Underline and Center go on the text of a slide (KTXT-04, S063)", True)
    # Escape leaves the text with its box selected.
    press("Escape")
    wait_for("the box selected", lambda: enabled("duplicate-objects") and not enabled("group"))
    activate("duplicate-objects")
    activate("insert-shape", "'ellipse'")
    wait_for("the oval selected", lambda: enabled("flip-horizontal"))
    activate("flip-horizontal")
    press("ctrl+a")
    wait_for("the three objects selected", lambda: enabled("group"))
    activate("align-objects", "'left'")
    activate("group")
    wait_for("the group", lambda: enabled("ungroup"))
    press("ctrl+z")
    wait_for("the group undone", lambda: not enabled("ungroup"))
    press("ctrl+a")
    wait_for("the objects apart", lambda: enabled("group") and not enabled("ungroup"))
    press("ctrl+shift+z")
    press("ctrl+a")
    wait_for("the group again", lambda: enabled("ungroup") and not enabled("group"))
    check("objects of a slide are copied, flipped, aligned and grouped, with Undo and Redo", True)
    press("ctrl+s")

    def content():
        try:
            with zipfile.ZipFile(talk) as package:
                text = package.read("content.xml").decode()
        except (zipfile.BadZipFile, KeyError, OSError):
            return ""
        return text if "<draw:g" in text else ""

    text = wait_for("the group in the file", content)
    group = text[text.index("<draw:g") : text.index("</draw:g>")]
    check("the file has the group with the two boxes and the oval", group.count("Plan the launch") == 2)
    for what, mark in (
        ("the bullets", "<text:list"),
        ("the oval", "ellipse"),
    ):
        check(f"and {what}", mark in group)
    for what, mark in (
        ("the bold", 'fo:font-weight="bold"'),
        ("the italic", 'fo:font-style="italic"'),
        ("the line under", "style:text-underline-style"),
        ("the text in the middle", 'fo:text-align="center"'),
    ):
        check(f"and {what}", mark in text)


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
        text_and_objects(app, talk)
    finally:
        slides.terminate()
        slides.wait(timeout=10)


if __name__ == "__main__":
    main()
