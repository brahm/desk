# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Types accents with the dead keys of a Brazilian keyboard into Desk
Writer on Wayland, with no input method running, as KDE Plasma starts
by default, and reads the text back through the accessibility tree
(W065).

Since GTK 4.20 the input method of GTK on Wayland leaves dead keys to an
input method of the compositor; without one, "não" came out "nao".

Run it with ci/ui-test.sh, which starts the accessibility bus. It starts
its own compositor, Sway without a screen, and types with wtype, which
sends the keys through a virtual keyboard of Wayland.
"""

import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from writer import CONVERT, FIXTURE, WRITER, app_named, check, fail, find, text_of, wait_for  # noqa: E402

from gi.repository import Atspi  # noqa: E402

# The keys, with a pause in milliseconds before each, as wtype takes them.
# The first two give the compositor time to send the keyboard map of
# wtype to the app; then Ctrl+End, and the words.
KEYS = [
    "-k", "space", "-s", "800", "-k", "BackSpace", "-s", "500",
    "-M", "ctrl", "-k", "End", "-m", "ctrl", "-s", "300",
    "-k", "space", "-s", "200", "t", "-s", "200", "r", "-s", "200",
    "-k", "dead_circumflex", "-s", "200", "e", "-s", "200", "s", "-s", "200",
    "-k", "space", "-s", "200", "n", "-s", "200",
    "-k", "dead_tilde", "-s", "200", "a", "-s", "200", "o", "-s", "200",
    "-k", "space", "-s", "200", "-k", "dead_acute", "-s", "200", "e",
]


def main():
    for tool in ("sway", "wtype"):
        if shutil.which(tool) is None:
            fail(f"{tool} is missing (ci/setup-env.sh installs it)")
    work = Path(tempfile.mkdtemp(prefix="desk-wayland-"))
    runtime = work / "runtime"
    runtime.mkdir(mode=0o700)
    config = work / "sway.conf"
    config.write_text("output HEADLESS-1 resolution 1280x900\n")
    env = dict(
        os.environ,
        XDG_RUNTIME_DIR=str(runtime),
        WLR_BACKENDS="headless",
        WLR_LIBINPUT_NO_DEVICES="1",
        WLR_RENDERER="pixman",
        XKB_DEFAULT_LAYOUT="br",
    )
    env.pop("DISPLAY", None)
    letter = work / "Letter.odt"
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    sway = subprocess.Popen(["sway", "-c", str(config)], env=env, stderr=subprocess.DEVNULL)
    writer = None
    try:
        socket = wait_for("Sway to start", lambda: next(runtime.glob("wayland-*[0-9]"), None))
        env.update(WAYLAND_DISPLAY=socket.name, GDK_BACKEND="wayland")
        # No input method: GTK takes its own of Wayland.
        env.pop("GTK_IM_MODULE", None)
        writer = subprocess.Popen([str(WRITER), str(letter)], env=env)
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        document = wait_for(
            "the document in the accessibility tree",
            lambda: find(app, Atspi.Role.TEXT, "Letter.odt"),
        )
        # Sway gives the keyboard to the window it maps.
        time.sleep(2)
        subprocess.run(["wtype", *KEYS], env=env, check=True)
        expected = "US Letter, landscape três não é\n"
        deadline = time.monotonic() + 10
        while text_of(document) != expected and time.monotonic() < deadline:
            time.sleep(0.2)
        check(
            f"dead keys compose without an input method on Wayland (W065): {text_of(document)!r}",
            text_of(document) == expected,
        )
    finally:
        if writer is not None:
            writer.kill()
        sway.kill()


if __name__ == "__main__":
    main()
