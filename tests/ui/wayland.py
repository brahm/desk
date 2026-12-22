# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Types accents with the dead keys of a Brazilian keyboard into Desk
Writer on Wayland, with no input method running, as KDE Plasma starts
by default, and reads the text back through the accessibility tree
(W065), in the document and in a text field (B-111). Then puts Desk
Tables in full screen with F11 and back (B-165 AC-11): the display of
the other tests has no window manager to do it. Last, adds pages to a
document of Desk Writer with the pointer, from the header bar and from a
menu (W011, B-120).

Since GTK 4.20 the input method of GTK on Wayland leaves dead keys to an
input method of the compositor; without one, "não" came out "nao".

Run it with ci/ui-test.sh, which starts the accessibility bus. It starts
its own compositor, Sway without a screen, and types with wtype, which
sends the keys through a virtual keyboard of Wayland.
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from helpers.chooser import start_blank  # noqa: E402
from helpers.pointer import Pointer  # noqa: E402
from tables import ROOT, extents, showing, showing_named  # noqa: E402
from writer import CONVERT, FIXTURE, WRITER, app_named, check, fail, find, text_of, wait_for, walk  # noqa: E402

from gi.repository import Atspi  # noqa: E402

# The keys, with a pause in milliseconds before each, as wtype takes them.
# The first two give Sway time to give the window the keyboard of wtype
# and its map, which a key pressed sooner would miss; then Ctrl+End, and
# the words.
KEYS = [
    "-k", "space", "-s", "800", "-k", "BackSpace", "-s", "500",
    "-M", "ctrl", "-k", "End", "-m", "ctrl", "-s", "300",
    "-k", "space", "-s", "200", "t", "-s", "200", "r", "-s", "200",
    "-k", "dead_circumflex", "-s", "200", "e", "-s", "200", "s", "-s", "200",
    "-k", "space", "-s", "200", "n", "-s", "200",
    "-k", "dead_tilde", "-s", "200", "a", "-s", "200", "o", "-s", "200",
    "-k", "space", "-s", "200", "-k", "dead_acute", "-s", "200", "e",
    # A dead key right after the letter of the last one: no pause.
    "-k", "dead_acute", "a",
]

# Ctrl+F, then the words in the field of the find bar (B-111). wtype
# brings a new keyboard, which the first pause waits for.
FIELD_KEYS = [
    "-s", "800", "-M", "ctrl", "-k", "f", "-m", "ctrl", "-s", "800",
    "n", "-s", "200", "-k", "dead_tilde", "-s", "200", "a", "-s", "200", "o", "-s", "200",
    "-k", "space", "-s", "200", "-k", "dead_acute", "-s", "200", "e",
    # A dead key right after the letter of the last one: no pause.
    "-k", "dead_acute", "a",
]


def field_texts(app):
    """The texts of the fields of the app, other than the document."""
    texts = []
    for node in walk(app):
        if node.get_role() in (Atspi.Role.ENTRY, Atspi.Role.TEXT) and node.get_name() != "Letter.odt":
            try:
                texts.append(text_of(node))
            except Exception:
                continue
    return texts


def start_sway(work):
    """Starts Sway without a screen in `work`, and gives the environment
    of a Wayland client of it, with Sway's process."""
    for tool in ("sway", "wtype"):
        if shutil.which(tool) is None:
            fail(f"{tool} is missing (ci/setup-env.sh installs it)")
    runtime = work / "runtime"
    runtime.mkdir(mode=0o700, parents=True)
    config = work / "sway.conf"
    # No title bar of Sway: a window fills the screen, so that a point of
    # the window is the same point of the screen (`click`).
    config.write_text("output HEADLESS-1 resolution 1280x900\ndefault_border none\n")
    env = dict(
        os.environ,
        XDG_RUNTIME_DIR=str(runtime),
        WLR_BACKENDS="headless",
        WLR_LIBINPUT_NO_DEVICES="1",
        WLR_RENDERER="pixman",
        XKB_DEFAULT_LAYOUT="br",
    )
    env.pop("DISPLAY", None)
    log = work / "sway.log"
    sway = subprocess.Popen(["sway", "-c", str(config)], env=env, stderr=log.open("w"))
    socket = next(runtime.glob("wayland-*[0-9]"), None)
    deadline = time.monotonic() + 20
    while socket is None and sway.poll() is None and time.monotonic() < deadline:
        time.sleep(0.1)
        socket = next(runtime.glob("wayland-*[0-9]"), None)
    if socket is None:
        sway.terminate()
        fail(f"Sway did not start:\n{log.read_text()}")
    env.update(WAYLAND_DISPLAY=socket.name, GDK_BACKEND="wayland")
    # No input method: GTK takes its own of Wayland.
    env.pop("GTK_IM_MODULE", None)
    return env, sway


def stop(*processes):
    """Ends the processes: the next test starts the apps again on the same
    buses, so these must be gone first."""
    for process in processes:
        if process is not None:
            process.terminate()
            process.wait(timeout=10)


def dead_keys(work):
    """Dead keys compose in Desk Writer without an input method (W065,
    B-111)."""
    env, sway = start_sway(work)
    letter = work / "Letter.odt"
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    writer = None
    try:
        writer = subprocess.Popen([str(WRITER), str(letter)], env=env)
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        document = wait_for(
            "the document in the accessibility tree",
            lambda: find(app, Atspi.Role.TEXT, "Letter.odt"),
        )
        # Sway has no keyboard, and gives the window none, until wtype
        # brings its own: the first keys of KEYS wait for it.
        subprocess.run(["wtype", *KEYS], env=env, check=True)
        expected = "US Letter, landscape três não éá\n"
        deadline = time.monotonic() + 10
        while text_of(document) != expected and time.monotonic() < deadline:
            time.sleep(0.2)
        check(
            f"dead keys compose without an input method on Wayland (W065): {text_of(document)!r}",
            text_of(document) == expected,
        )
        subprocess.run(["wtype", *FIELD_KEYS], env=env, check=True)
        deadline = time.monotonic() + 10
        while "não éá" not in field_texts(app) and time.monotonic() < deadline:
            time.sleep(0.2)
        fields = field_texts(app)
        check(
            f"dead keys compose in a text field without an input method on Wayland (B-111): {fields!r}",
            "não éá" in fields,
        )
    finally:
        stop(writer, sway)


def in_full_screen(env):
    """Whether Sway has a window in full screen. The button that leaves it
    is no sign: it slides away with the header bar at once."""
    socket = next(Path(env["XDG_RUNTIME_DIR"]).glob("sway-ipc.*.sock"))
    tree = subprocess.run(
        ["swaymsg", "--socket", str(socket), "--type", "get_tree", "--raw"],
        env=env, check=True, capture_output=True, text=True,
    ).stdout
    nodes = [json.loads(tree)]
    while nodes:
        node = nodes.pop()
        # The workspace itself always has the mode.
        if node["type"] == "con" and node["fullscreen_mode"]:
            return True
        nodes += node["nodes"] + node["floating_nodes"]
    return False


def full_screen(work, name, row):
    """F11 puts a window of the app `name`, as "Tables", in full screen
    and back (B-165 AC-11; KS-0241, KS-1027). The display of the other
    tests has no window manager to make a window full screen; Sway does."""
    env, sway = start_sway(work)
    process = None
    binary = f"desk-{name.lower()}"
    try:
        process = subprocess.Popen([str(ROOT / "target" / "debug" / binary)], env=env)
        app = wait_for(f"Desk {name} on the accessibility bus", lambda: app_named(binary))
        wait_for("its window", lambda: showing_named(app, "Main Menu"))
        start_blank(name)
        # The first pause gives Sway time to give the window the keyboard
        # of wtype, as in dead_keys.
        subprocess.run(["wtype", "-s", "800", "-k", "F11"], env=env, check=True)
        wait_for("full screen", lambda: in_full_screen(env))
        wait_for("the header bar to hide", lambda: showing_named(app, "Main Menu") is None)
        check(f"F11 puts Desk {name} in full screen ({row}, B-165 AC-11)", True)
        subprocess.run(["wtype", "-s", "300", "-k", "F11"], env=env, check=True)
        wait_for("the window again", lambda: showing_named(app, "Main Menu"))
        check("and F11 again leaves it (B-165 AC-11)", not in_full_screen(env))
    finally:
        stop(process, sway)


def click(pointer, node):
    """Clicks the middle of a control. GTK counts from inside the padding
    of the header bar or of the menu, 6 pixels on each side."""
    box = extents(node)
    pointer.click(box.x + box.width // 2 + 6, box.y + box.height // 2 + 6)


def menu_items(app):
    """The items of the open menu that show, from top to bottom: GTK gives
    them no name."""
    items = [n for n in walk(app) if n.get_role() == Atspi.Role.MENU_ITEM and showing(n)]
    return sorted((n for n in items if extents(n).height > 0), key=lambda n: extents(n).y)


def add_pages(work):
    """A click on Add Page adds a page on Wayland, and so does Page Break,
    in a menu inside the Insert menu (W011). The items of a menu of the
    sidebar did nothing on the computer of the maker (B-120)."""
    env, sway = start_sway(work)
    process = pointer = None
    try:
        process = subprocess.Popen([str(WRITER)], env=env)
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        wait_for("its window", lambda: showing_named(app, "Main Menu"))
        start_blank("Writer")
        pointer = Pointer(Path(env["XDG_RUNTIME_DIR"]) / env["WAYLAND_DISPLAY"], 1280, 900)
        click(pointer, wait_for("Sidebar", lambda: showing_named(app, "Sidebar")))
        wait_for("the thumbnail of the page", lambda: showing_named(app, "Page 1"))
        click(pointer, wait_for("Add Page", lambda: showing_named(app, "Add Page")))
        wait_for("the second page", lambda: showing_named(app, "Page 2"))
        check("a click on Add Page adds a page on Wayland (W011, B-120)", showing_named(app, "Page 3") is None)

        click(pointer, wait_for("Insert", lambda: showing_named(app, "Insert")))
        whole = len(wait_for("the Insert menu", lambda: menu_items(app)))
        # Its first item opens the menu of the breaks, which slides in: its
        # first line goes back, and the second is Page Break.
        time.sleep(0.5)
        click(pointer, menu_items(app)[0])
        wait_for("the menu of the breaks", lambda: 1 < len(menu_items(app)) < whole)
        time.sleep(0.5)
        click(pointer, menu_items(app)[1])
        wait_for("the third page", lambda: showing_named(app, "Page 3"))
        check("and so does an item of a menu inside a menu (B-120)", not menu_items(app))
    finally:
        if pointer is not None:
            pointer.close()
        stop(process, sway)


def main():
    work = Path(tempfile.mkdtemp(prefix="desk-wayland-"))
    try:
        dead_keys(work / "writer")
        for name, row in (("Tables", "T015"), ("Slides", "S012"), ("Writer", "W012")):
            full_screen(work / f"{name.lower()}-full", name, row)
        add_pages(work / "pages")
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
