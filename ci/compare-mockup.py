#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Captures a built screen beside its approved mockup (D-064).

    ci/compare-mockup.py slides/01-window
    ci/compare-mockup.py writer/91-narrow-640-sidebar --do key:F9
    ci/compare-mockup.py writer/01-window --lang pt_BR --open letter.odt
    ci/compare-mockup.py writer/02-window-dark --style dark

The screen is a row of docs/mockups/screens.tsv, which gives its picture
and its size. The app runs as the mockups were drawn: GNOME 51, the Cairo
renderer and scale 2, on a display of its own. Each --do runs in order
before the capture: `key:F9` types a key with xdotool, `click:640,30`
clicks a point of the window in logical pixels, `right-click:640,300`
clicks it with the secondary button, and `action:win.inspector`
activates an action of the window, with a target after an equals sign:
`action:win.new-from-template=blank` starts a document from the chooser.

The capture, a copy of the mockup and a page that shows the two side by
side go to --out, /tmp/desk-compare by default: never into the
repository. Reading the differences is the work of whoever built the
screen (docs/phases/C1.md, "A built screen against its mockup").

It needs what ci/ui-test.sh needs, and the apps built (cargo build).
"""

import argparse
import csv
import html
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCREENS = ROOT / "docs" / "mockups" / "screens.tsv"
# The mockups are drawn at scale 2 (docs/interface/mockups/run.sh).
SCALE = 2
INSIDE = "DESK_COMPARE_INSIDE"
IDS = {
    "writer": "br.com.brahm.Desk.Writer",
    "tables": "br.com.brahm.Desk.Tables",
    "slides": "br.com.brahm.Desk.Slides",
}


def screen_row(name):
    """The picture and the size, in logical pixels, of a screen."""
    picture = f"{name}.webp"
    with SCREENS.open(newline="", encoding="utf-8") as file:
        rows = csv.DictReader((line for line in file if not line.startswith("#")), delimiter="\t")
        for row in rows:
            if row["picture"] == picture:
                width, height = row["size"].split("x")
                return ROOT / "docs" / "mockups" / picture, int(width), int(height)
    sys.exit(f"{name} is not a screen of {SCREENS.relative_to(ROOT)}")


# What Libadwaita reads in place of the settings of the desktop.
STYLES = {"dark": {"ADW_DEBUG_COLOR_SCHEME": "prefer-dark"}, "contrast": {"ADW_DEBUG_HIGH_CONTRAST": "1"}}


def in_a_session(width, height, lang, style):
    """Runs this script again on a display and a session bus of its own."""
    env = dict(os.environ)
    env.update(
        {
            INSIDE: "1",
            "GDK_BACKEND": "x11",
            "GSK_RENDERER": "cairo",
            "GDK_SCALE": str(SCALE),
            "GSETTINGS_BACKEND": "memory",
            "NO_AT_BRIDGE": "1",
            "LC_ALL": "C.UTF-8" if lang == "en" else f"{lang}.UTF-8",
            "LANGUAGE": lang,
            **STYLES.get(style, {}),
            # Keep the settings of whoever runs it out of the capture.
            "XDG_CONFIG_HOME": tempfile.mkdtemp(prefix="desk-compare-config-"),
            "XDG_DATA_HOME": tempfile.mkdtemp(prefix="desk-compare-data-"),
        }
    )
    # The display is at least 1280 × 720, the smallest screen Desk
    # supports, so that the window does not warn of a small screen; the
    # window is then made as small as the mockup.
    screen = f"-screen 0 {max(width, 1280) * SCALE}x{max(height, 720) * SCALE}x24"
    command = [
        "xvfb-run", "--auto-servernum", f"--server-args={screen}",
        "dbus-run-session", "--", sys.executable, "-I", __file__, *sys.argv[1:],
    ]
    try:
        return subprocess.run(command, env=env, check=False).returncode
    finally:
        shutil.rmtree(env["XDG_CONFIG_HOME"], ignore_errors=True)
        shutil.rmtree(env["XDG_DATA_HOME"], ignore_errors=True)


def run(*command):
    return subprocess.run(command, check=True, capture_output=True, text=True).stdout


def read_xwd(data):
    """The size and the RGB bytes of a dump of xwd, 24 or 32 bits a
    pixel."""
    header = struct.unpack(">25I", data[:100])
    size, width, height = header[0], header[4], header[5]
    bits, line, colors = header[11], header[12], header[19]
    if bits not in (24, 32):
        sys.exit(f"the display has {bits} bits a pixel, not 24 or 32")
    step = bits // 8
    start = size + colors * 12
    rgb = bytearray(width * height * 3)
    for row in range(height):
        pixels = data[start + row * line : start + row * line + width * step]
        out = row * width * 3
        # The server stores blue, green and red, and a pad at 32 bits.
        rgb[out : out + width * 3 : 3] = pixels[2::step]
        rgb[out + 1 : out + width * 3 : 3] = pixels[1::step]
        rgb[out + 2 : out + width * 3 : 3] = pixels[0::step]
    return width, height, bytes(rgb)


def capture(path, width, height):
    """Writes the top left corner of the display, `width` by `height`
    physical pixels, as a PNG."""
    import gi

    gi.require_version("GdkPixbuf", "2.0")
    from gi.repository import GdkPixbuf, GLib

    screen_width, screen_height, rgb = read_xwd(
        subprocess.run(["xwd", "-root", "-silent"], check=True, capture_output=True).stdout
    )
    pixbuf = GdkPixbuf.Pixbuf.new_from_bytes(
        GLib.Bytes.new(rgb), GdkPixbuf.Colorspace.RGB, False, 8, screen_width, screen_height, screen_width * 3
    )
    pixbuf.new_subpixbuf(0, 0, width, height).savev(str(path), "png", [], [])


PAGE = """<!doctype html>
<meta charset="utf-8">
<title>{name}</title>
<style>
body {{ font: 14px sans-serif; margin: 16px; }}
div {{ display: flex; gap: 16px; }}
figure {{ margin: 0; flex: 1; }}
img {{ width: 100%; border: 1px solid #ccc; }}
</style>
<h1>{name}{lang}</h1>
<div>
<figure><figcaption>Mockup</figcaption><img src="mockup.webp" alt="The approved mockup"></figure>
<figure><figcaption>Built</figcaption><img src="built.png" alt="The capture of the app"></figure>
</div>
"""


def compare(args, mockup, width, height):
    app = args.screen.split("/")[0]
    binary = ROOT / "target" / "debug" / f"desk-{app}"
    if not binary.exists():
        sys.exit(f"{binary.relative_to(ROOT)} is missing: cargo build --package desk-{app}")
    out = Path(args.out) / (args.screen.replace("/", "-") + (f"-{args.lang}" if args.lang != "en" else ""))
    out.mkdir(parents=True, exist_ok=True)
    gtk = Path(os.environ["XDG_CONFIG_HOME"]) / "gtk-4.0"
    gtk.mkdir(parents=True, exist_ok=True)
    # The font, the icons and the window buttons of the mockups
    # (docs/interface/mockups/kit.py).
    (gtk / "settings.ini").write_text(
        "[Settings]\ngtk-font-name=Adwaita Sans 11\ngtk-icon-theme-name=Adwaita\n"
        "gtk-decoration-layout=appmenu:close\n"
    )
    process = subprocess.Popen([str(binary), *([args.open] if args.open else [])])
    try:
        window = run("xdotool", "search", "--sync", "--onlyvisible", "--class", f"desk-{app}").split()[0]
        run("xdotool", "windowmove", window, "0", "0")
        run("xdotool", "windowsize", "--sync", window, str(width * SCALE), str(height * SCALE))
        run("xdotool", "windowfocus", "--sync", window)
        time.sleep(1.5)
        for step in args.do:
            kind, _, what = step.partition(":")
            if kind == "key":
                run("xdotool", "key", what)
            elif kind in ("click", "right-click"):
                x, _, y = what.partition(",")
                button = "1" if kind == "click" else "3"
                run("xdotool", "mousemove", str(int(x) * SCALE), str(int(y) * SCALE), "click", button)
            elif kind == "action":
                group, _, action = what.partition(".")
                action, _, target = action.partition("=")
                path = "/" + IDS[app].replace(".", "/") + ("/window/1" if group == "win" else "")
                run(
                    "gdbus", "call", "--session", "--dest", IDS[app], "--object-path", path,
                    "--method", "org.gtk.Actions.Activate", action,
                    f"[<'{target}'>]" if target else "[]", "{}",
                )
            else:
                sys.exit(f"--do {step}: key:KEY, click:X,Y, right-click:X,Y or action:NAME")
            time.sleep(1.0)
        capture(out / "built.png", width * SCALE, height * SCALE)
    finally:
        process.terminate()
        process.wait(timeout=10)
    shutil.copyfile(mockup, out / "mockup.webp")
    lang = "" if args.lang == "en" else f" ({args.lang})"
    page = PAGE.format(name=html.escape(args.screen), lang=html.escape(lang))
    (out / "index.html").write_text(page, encoding="utf-8")
    print(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("screen", help="a screen of docs/mockups/screens.tsv, as slides/01-window")
    parser.add_argument("--out", default="/tmp/desk-compare", help="where the captures go")
    parser.add_argument("--lang", default="en", help="the language of the app, as pt_BR")
    parser.add_argument("--style", choices=sorted(STYLES), help="the dark style or high contrast")
    parser.add_argument("--open", help="a document to open")
    parser.add_argument("--do", action="append", default=[], help="key:KEY, click:X,Y, right-click:X,Y or action:NAME, in order")
    args = parser.parse_args()
    mockup, width, height = screen_row(args.screen)
    if Path(args.out).resolve().is_relative_to(ROOT):
        sys.exit("--out is inside the repository: the captures stay out of it")
    if INSIDE not in os.environ:
        sys.exit(in_a_session(width, height, args.lang, args.style))
    compare(args, mockup, width, height)


if __name__ == "__main__":
    main()
