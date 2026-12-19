# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Records the clips of the manual of Desk Writer in the wiki: each
clip runs the real app, drives it with the pointer and the keyboard as a
person would, and records the screen with FFmpeg into an MP4 and a poster
frame. Nothing is drawn by hand.

Run it with ci/manual/record.sh, which builds Desk Writer and starts a
display of 1280 × 720 with its accessibility bus. It finds the controls
through the accessibility tree, as the UI tests do (tests/ui/writer.py),
by their names in the language of the clip.

    ci/manual/record.sh [--lang en|pt] [clip ...]
"""

import argparse
import contextlib
import struct
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests" / "ui"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

import numpy as np  # noqa: E402
import sample  # noqa: E402
import writer as ui  # noqa: E402
from gi.repository import Atspi, GLib  # noqa: E402

WRITER = ROOT / "target" / "release" / "desk-writer"
WIDTH, HEIGHT = 1280, 720
# Where the clips go, per language, as the site lays out its translations.
OUT = {"en": ROOT / "docs" / "wiki" / "clips" / "en" / "writer", "pt": ROOT / "docs" / "wiki" / "clips" / "pt-BR" / "writer"}

# The names of the controls, in the language of each clip.
NAMES = {
    "Blank": "Em branco",
    "Bold": "Negrito",
    "Italic": "Itálico",
    "Center": "Centralizar",
    "Paragraph Style": "Estilo de parágrafo",
    "Format": "Formato",
    "Document": "Documento",
    "Table": "Tabela",
    "Chart": "Gráfico",
    "Shape": "Forma",
    "Comment": "Comentário",
    "Main Menu": "Menu principal",
    "Inspector": "Inspetor",
    "Zoom In": "Aumentar zoom",
    "Zoom Out": "Diminuir zoom",
    "Replace All": "Substituir tudo",
    "List": "Lista",
    "Arrange": "Organizar",
    "Heading 1": "Título 1",
    "Body": "Corpo",
    "Blue": "Azul",
    "Orange": "Laranja",
    "Star": "Estrela",
    "Export to PDF": "Exportar para PDF",
    "Done": "Concluir",  # the button of a comment, not of the chart data
    "Record Changes": "Registrar alterações",
    "Landscape": "Paisagem",
    "Facing Pages": "Páginas espelhadas",
    "Sidebar": "Barra lateral",
    "Chart Style 2": "Estilo de gráfico 2",
    "Chart Style 4": "Estilo de gráfico 4",
    "Chart Style 6": "Estilo de gráfico 6",
}

LANG = "en"


def name(english):
    return english if LANG == "en" else NAMES[english]


def say(en, pt):
    """A text typed in a clip, in its language."""
    return en if LANG == "en" else pt


# Pointer


POINTER = [WIDTH // 2, HEIGHT // 2]
# Where the pointer went and when it clicked, by the clock, so that the
# recording draws it there (see recording()).
MOVES = []
CLICKS = []


def move(x, y):
    subprocess.run(["xdotool", "mousemove", str(int(x)), str(int(y))], check=True)
    MOVES.append((time.time(), int(x), int(y)))


def glide(x, y, steps=18):
    """Moves the pointer to a point in a visible glide, as a hand does."""
    x0, y0 = POINTER
    for i in range(1, steps + 1):
        t = i / steps
        t = t * t * (3 - 2 * t)
        move(x0 + (x - x0) * t, y0 + (y - y0) * t)
        time.sleep(0.016)
    POINTER[:] = [int(x), int(y)]
    time.sleep(0.15)


# GTK puts the origin of the coordinates of a window inside its shadow,
# and the windows sit at the corner of the screen (fill_screen), so a
# point of a window is on the screen at the width of the shadow from it.
SHADOW = 5


class Box:
    def __init__(self, x, y, width, height):
        self.x, self.y, self.width, self.height = x + SHADOW, y + SHADOW, width, height


def box(node):
    e = Atspi.Component.get_extents(node, Atspi.CoordType.WINDOW)
    return Box(e.x, e.y, e.width, e.height)


def centre(node):
    b = box(node)
    return b.x + b.width / 2, b.y + b.height / 2


def click_at(x, y, count=1):
    glide(x, y)
    for _ in range(count):
        CLICKS.append(time.time())
        subprocess.run(["xdotool", "click", "1"], check=True)
        time.sleep(0.09)
    time.sleep(0.5)


def click(node, count=1):
    click_at(*centre(node), count)


def flip(node):
    """Turns a switch on or off. The switch of GTK does not take the click
    of xdotool on this display, so the pointer goes to it and the switch
    is turned through its action on the accessibility bus, as a screen
    reader turns it."""
    glide(*centre(node))
    CLICKS.append(time.time())
    Atspi.Action.do_action(node, 0)
    time.sleep(0.5)


def drag(x0, y0, x1, y1, steps=24):
    glide(x0, y0)
    CLICKS.append(time.time())
    subprocess.run(["xdotool", "mousedown", "1"], check=True)
    time.sleep(0.15)
    glide(x1, y1, steps)
    time.sleep(0.15)
    subprocess.run(["xdotool", "mouseup", "1"], check=True)
    time.sleep(0.5)


def wheel(notches, x=460, y=400):
    """Scrolls the page under a point, down for positive notches."""
    glide(x, y)
    button = "5" if notches > 0 else "4"
    for _ in range(abs(notches)):
        subprocess.run(["xdotool", "click", button], check=True)
        time.sleep(0.12)
    time.sleep(0.4)


def press(*keys, pause=0.45):
    for key in keys:
        subprocess.run(["xdotool", "key", key], check=True)
        time.sleep(pause)


def write(text, delay=55):
    ui.bind_letters(text)
    subprocess.run(["xdotool", "type", "--delay", str(delay), text], check=True)
    time.sleep(0.4)


def rest(seconds=0.8):
    time.sleep(seconds)


# The app


class Writer:
    """Desk Writer, running on a document or on the template chooser."""

    def __init__(self, path=None):
        env = dict(os.environ)
        self.process = subprocess.Popen([str(WRITER), *([str(path)] if path else [])], env=env)
        self.app = ui.wait_for("Desk Writer on the accessibility bus", lambda: ui.app_named("desk-writer"))
        self.title = path.name if path else None
        time.sleep(1.5)
        fill_screen()
        if path:
            self.document()

    def document(self):
        """The text of the document, once it shows."""
        return ui.wait_for(
            "the document",
            lambda: next(
                (
                    n
                    for n in ui.walk(self.app)
                    if n.get_role() == Atspi.Role.TEXT and ui.showing(n) and box(n).width > 400
                ),
                None,
            ),
        )

    def node(self, english, role=None):
        """The showing control of an English name, in the language of the
        clip."""
        wanted = name(english)

        def look():
            try:
                return next(
                    (
                        n
                        for n in ui.walk(self.app)
                        if n.get_name() == wanted and ui.showing(n) and (role is None or n.get_role() == role)
                    ),
                    None,
                )
            except GLib.GError:
                return None

        return ui.wait_for(f"the control {wanted}", look)

    def switch(self, english):
        wanted = name(english)
        return ui.wait_for(
            f"the switch {wanted}",
            lambda: next(
                (n for n in ui.walk(self.app)
                 if n.get_name() == wanted and ui.showing(n) and n.get_role() in ui.SWITCHES),
                None,
            ),
        )

    def node_raw(self, wanted, role=None):
        return ui.wait_for(
            f"the control {wanted}",
            lambda: next(
                (n for n in ui.walk(self.app)
                 if n.get_name() == wanted and ui.showing(n) and (role is None or n.get_role() == role)),
                None,
            ),
        )

    def close(self):
        self.process.send_signal(signal.SIGTERM)
        try:
            self.process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            self.process.kill()


def fill_screen():
    """Puts the window at the corner, the size of the screen, and gives it
    the keyboard: the display has no window manager to do it."""
    subprocess.run(
        ["xdotool", "search", "--sync", "--onlyvisible", "--class", "desk-writer",
         "windowmove", "0", "0", "windowsize", str(WIDTH), str(HEIGHT), "windowfocus", "--sync"],
        check=False,
        capture_output=True,
    )
    time.sleep(1.0)


def offset_of(document, text, nth=0):
    whole = ui.text_of(document)
    at = -1
    for _ in range(nth + 1):
        at = whole.index(text, at + 1)
    return at


def goto(document, offset):
    """Puts the cursor at an offset of the text with the arrow keys, as
    fast as the keyboard repeats. The document gives screen readers its
    text and cursor but not where its characters are drawn (B-107), so
    the clips reach the text with the keyboard."""
    # A click on the Inspector takes the keyboard; a click in the margin
    # of the page gives it back.
    if not document.get_state_set().contains(Atspi.StateType.FOCUSED):
        b = box(document)
        click_at(max(b.x, 0) + 70, min(b.y + b.height, HEIGHT - 70) - 60)
    press("ctrl+Home", pause=0.1)
    if offset:
        subprocess.run(["xdotool", "key", "--delay", "6", "--repeat", str(offset), "Right"], check=True)
    deadline = time.monotonic() + 10
    while ui.caret_of(document) != offset:
        if time.monotonic() > deadline:
            shot("cursor")
            ui.fail(f"the cursor is at {ui.caret_of(document)}, not {offset}: {ui.text_of(document)[:80]!r}")
        time.sleep(0.2)
    time.sleep(0.2)


def select_text(document, text, nth=0):
    """Selects a text of the document, a character at a time with
    Shift and the arrow, as a quick hand on the keyboard does."""
    start = offset_of(document, text, nth)
    goto(document, start)
    subprocess.run(
        ["xdotool", "key", "--delay", "35", "--repeat", str(len(text)), "shift+Right"], check=True
    )
    time.sleep(0.5)


def cursor_in(document, text, nth=0, after=0):
    goto(document, offset_of(document, text, nth) + after)


# Recording


def shot(label):
    """A screenshot for the one who writes a clip, in the temporary files."""
    path = Path(tempfile.gettempdir()) / f"desk-manual-{label}.png"
    subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-f", "x11grab", "-video_size",
                    f"{WIDTH}x{HEIGHT}", "-i", os.environ["DISPLAY"], "-frames:v", "1", str(path)])
    print(f"screenshot {path}")


def xcursor(path, size=24):
    """The image of an Xcursor file at a size, as premultiplied RGBA
    rows, with its hot spot."""
    data = Path(path).read_bytes()
    header, count = struct.unpack_from("<4xII", data, 0)[0], struct.unpack_from("<I", data, 12)[0]
    best = None
    for i in range(count):
        kind, subtype, position = struct.unpack_from("<III", data, header + i * 12)
        if kind == 0xFFFD0002 and (best is None or abs(subtype - size) < abs(best[0] - size)):
            best = (subtype, position)
    _, _, _, _, width, height, xhot, yhot, _ = struct.unpack_from("<9I", data, best[1])
    pixels = np.frombuffer(data, dtype="<u4", count=width * height, offset=best[1] + 36)
    argb = pixels.reshape(height, width)
    rgba = np.stack([(argb >> 16) & 255, (argb >> 8) & 255, argb & 255, argb >> 24], axis=-1)
    return rgba.astype(np.float32), xhot, yhot


# The arrow of GNOME. The display draws the pointer of the X server, which
# without a desktop is a cross, so the clips leave it out and draw the
# arrow where the pointer was, from the moves and clicks they made.
ARROW = "/usr/share/icons/Adwaita/cursors/default"


def pointer_at(t):
    """Where the pointer was at a time, and how long since its last click."""
    x, y = POINTER_START
    for when, mx, my in MOVES:
        if when > t:
            break
        x, y = mx, my
    since = min((t - c for c in CLICKS if c <= t), default=None)
    return x, y, since


def draw_pointer(frame, t, arrow):
    image, xhot, yhot = arrow
    x, y, since = pointer_at(t)
    if since is not None and since < 0.35:
        # A ring that grows and fades where the button was pressed.
        radius = 8 + since * 50
        alpha = 0.45 * (1 - since / 0.35)
        yy, xx = np.ogrid[: frame.shape[0], : frame.shape[1]]
        ring = np.abs(np.hypot(xx - x, yy - y) - radius) < 2.2
        frame[ring] = frame[ring] * (1 - alpha) + np.array([53, 132, 228]) * alpha
    h, w = image.shape[:2]
    x0, y0 = x - xhot, y - yhot
    fx0, fy0 = max(x0, 0), max(y0, 0)
    fx1, fy1 = min(x0 + w, frame.shape[1]), min(y0 + h, frame.shape[0])
    if fx1 <= fx0 or fy1 <= fy0:
        return
    part = image[fy0 - y0: fy1 - y0, fx0 - x0: fx1 - x0]
    alpha = part[..., 3:4] / 255.0
    region = frame[fy0:fy1, fx0:fx1]
    frame[fy0:fy1, fx0:fx1] = part[..., :3] + region * (1 - alpha)


POINTER_START = (WIDTH // 2, HEIGHT // 2)


@contextlib.contextmanager
def recording(clip, lead=0.6, tail=1.4):
    """Records the screen into docs/wiki/clips/…/<clip>.mp4 while the block
    runs, with the pointer drawn where it went, then takes the poster
    frame from its last moment."""
    global POINTER_START
    out = OUT[LANG]
    out.mkdir(parents=True, exist_ok=True)
    raw = Path(tempfile.mkdtemp()) / "raw.mkv"
    POINTER_START = tuple(POINTER)
    MOVES.clear()
    CLICKS.clear()
    # -copyts keeps the clock of each frame, to put the pointer on it.
    grab = subprocess.Popen(
        ["ffmpeg", "-loglevel", "error", "-y", "-f", "x11grab", "-draw_mouse", "0",
         "-framerate", "25", "-video_size", f"{WIDTH}x{HEIGHT}", "-i", os.environ["DISPLAY"],
         "-copyts", "-c:v", "libx264rgb", "-preset", "ultrafast", "-qp", "0", str(raw)],
        stdin=subprocess.PIPE,
    )
    time.sleep(lead)
    try:
        yield
        time.sleep(tail)
    finally:
        grab.communicate(b"q", timeout=30)
    times = [
        float(line.strip(","))
        for line in subprocess.run(
            ["ffprobe", "-loglevel", "error", "-select_streams", "v", "-show_entries",
             "frame=pts_time", "-of", "csv=p=0", str(raw)],
            capture_output=True, text=True, check=True,
        ).stdout.split()
    ]
    if not times:
        shutil.rmtree(raw.parent, ignore_errors=True)
        ui.fail(f"the capture of {clip} has no frames")
    arrow = xcursor(ARROW)
    mp4 = out / f"{clip}.mp4"
    decode = subprocess.Popen(
        # One decoded frame per captured frame, so that each meets the
        # time FFprobe read for it, even where the capture missed some.
        ["ffmpeg", "-loglevel", "error", "-i", str(raw), "-fps_mode", "passthrough",
         "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
        stdout=subprocess.PIPE,
    )
    # H.264 in yuv420p plays in every browser; a constant quality keeps
    # the text sharp where the screen changes little.
    encode = subprocess.Popen(
        ["ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24",
         "-video_size", f"{WIDTH}x{HEIGHT}", "-framerate", "25", "-i", "-", "-an",
         "-c:v", "libx264", "-preset", "veryslow", "-crf", "30", "-tune", "animation",
         "-pix_fmt", "yuv420p", "-movflags", "+faststart", str(mp4)],
        stdin=subprocess.PIPE,
    )
    size = WIDTH * HEIGHT * 3
    last = None
    index = 0
    while True:
        data = decode.stdout.read(size)
        if len(data) < size:
            break
        # The clock of the frame; should FFprobe count fewer frames, the
        # next ones follow at the rate of the recording.
        if index < len(times):
            t = times[index]
        else:
            t = times[-1] + (index - len(times) + 1) / 25
        index += 1
        frame = np.frombuffer(data, dtype=np.uint8).reshape(HEIGHT, WIDTH, 3).astype(np.float32)
        draw_pointer(frame, t, arrow)
        last = frame.clip(0, 255).astype(np.uint8)
        encode.stdin.write(last.tobytes())
    encode.stdin.close()
    encode.wait()
    decode.wait()
    if last is None:
        shutil.rmtree(raw.parent, ignore_errors=True)
        ui.fail(f"the capture of {clip} could not be decoded")
    poster = subprocess.run(
        ["ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24",
         "-video_size", f"{WIDTH}x{HEIGHT}", "-i", "-", "-frames:v", "1",
         "-c:v", "libwebp", "-quality", "82", str(out / f"{clip}.webp")],
        input=last.tobytes(),
        check=True,
    )
    del poster
    shutil.rmtree(raw.parent, ignore_errors=True)
    print(f"recorded {mp4.relative_to(ROOT)} ({mp4.stat().st_size // 1024} KB)")


# The clips


def sample_doc(work):
    # In the Documents folder of the home, which the header bar shows as
    # ~/Documents under the name of the file.
    folder = Path.home() / say("Documents", "Documentos")
    folder.mkdir(parents=True, exist_ok=True)
    path = folder / say("Newsletter.odt", "Boletim.odt")
    sample.write(path, LANG)
    return path


def clip_new_document(work):
    """The template chooser, Blank, and the first words."""
    w = Writer()
    try:
        blank = w.node("Blank", Atspi.Role.PUSH_BUTTON)
        with recording("new-document"):
            rest(0.8)
            glide(*centre(blank))
            rest(0.4)
            click(blank, 2)
            w.document()
            fill_screen()
            rest(0.8)
            write(say("Corner Bakery", "Padaria da Esquina"))
            press("Return")
            write(say("Fresh bread every morning, from Tuesday to Saturday.",
                      "Pão fresco toda manhã, de terça a sábado."))
            rest(1)
    finally:
        w.close()


def clip_format_text(work):
    """Words made bold and italic from the Format pane of the Inspector,
    and a heading centred."""
    w = Writer(sample_doc(work))
    try:
        ui.activate("show-inspector")
        rest(1)
        doc = w.document()
        with recording("format-text"):
            word = say("pumpkin bread", "tortas de maçã")
            select_text(doc, word)
            rest(0.5)
            click(w.node("Bold", Atspi.Role.TOGGLE_BUTTON))
            rest(0.3)
            click(w.node("Italic", Atspi.Role.TOGGLE_BUTTON))
            rest(0.6)
            cursor_in(doc, say("Opening hours", "Horário de funcionamento"), after=2)
            rest(0.4)
            click(w.node("Center", Atspi.Role.TOGGLE_BUTTON))
            rest(1)
    finally:
        w.close()


def grab():
    """The screen, as rows of RGB pixels."""
    data = subprocess.run(
        ["ffmpeg", "-loglevel", "error", "-f", "x11grab", "-video_size", f"{WIDTH}x{HEIGHT}",
         "-i", os.environ["DISPLAY"], "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
        capture_output=True, check=True,
    ).stdout
    return np.frombuffer(data, dtype=np.uint8).reshape(HEIGHT, WIDTH, 3)


def region_of(colour, what, right=860, tolerance=12):
    """The box of the pixels of a colour on the page, left of the
    Inspector and between the ruler and the bottom bar."""
    screen = grab().astype(int)[80:HEIGHT - 70, :right]
    near = np.abs(screen - np.array(colour)).sum(axis=2) < tolerance
    ys, xs = np.nonzero(near)
    if len(xs) < 20:
        shot("region")
        ui.fail(f"no {what} on the page")
    return xs.min(), ys.min() + 80, xs.max(), ys.max() + 80


def selected_object():
    """The box of the selected object, from the blue line the page draws
    around it, once the page has stopped scrolling."""
    last = None
    for _ in range(20):
        found = region_of((53, 133, 227), "selected object")
        if found == last and found[3] - found[1] > 40:
            return found
        last = found
        time.sleep(0.3)
    ui.fail(f"the selected object does not keep still: {last}")


def start_on_sample(work, inspector=True):
    w = Writer(sample_doc(work))
    if inspector:
        ui.activate("show-inspector")
        rest(1)
    return w, w.document()


def clip_styles(work):
    """A new heading and its text with the styles of the sidebar."""
    w, doc = start_on_sample(work, inspector=False)
    try:
        ui.activate("styles-drawer")
        rest(1)
        goto(doc, len(ui.text_of(doc)) - 1)
        wheel(6)
        with recording("styles"):
            press("Return")
            write(say("Gift cards", "Vale-presente"))
            rest(0.3)
            click(w.node("Heading 1", Atspi.Role.LIST_ITEM))
            rest(0.6)
            press("End", "Return")
            click(w.node("Body", Atspi.Role.LIST_ITEM))
            write(say("Give someone a week of fresh bread, in a card we sign by hand.",
                      "Dê a alguém uma semana de pão fresco, num cartão assinado à mão."))
            rest(0.6)
    finally:
        w.close()


def clip_lists(work):
    """A list typed as text, which becomes a list with its levels."""
    w, doc = start_on_sample(work)
    try:
        goto(doc, len(ui.text_of(doc)) - 1)
        wheel(6)
        with recording("lists"):
            press("Return")
            write(say("This week we bake:", "Nesta semana fazemos:"))
            press("Return")
            write(say("1. Sourdough", "1. Pão de fermentação natural"), delay=70)
            press("Return")
            write(say("Rye bread", "Pão de centeio"))
            press("Return", "Tab")
            write(say("with seeds", "com sementes"))
            press("Return", "shift+Tab")
            write(say("Apple pie", "Torta de maçã"))
            rest(1)
    finally:
        w.close()


def clip_table(work):
    """A table of a style from the header bar, with a formula."""
    w, doc = start_on_sample(work, inspector=False)
    try:
        goto(doc, len(ui.text_of(doc)) - 1)
        wheel(6)
        with recording("table"):
            click(w.node("Table", Atspi.Role.TOGGLE_BUTTON))
            rest(0.6)
            click(w.node("Blue", Atspi.Role.TABLE_CELL))
            rest(1)
            # The new table comes with its first cell under the header
            # row chosen; a click there gives the keyboard to the page.
            x0, y0, x1, y1 = region_of((198, 219, 243), "header row of the table")
            click_at(x0 + 40, y0 + 57)
            rest(0.4)
            write(say("Bread", "Pão"))
            press("Tab")
            write("12")
            press("Tab")
            write("3")
            press("Tab")
            write("=B2*C2", delay=90)
            press("Return")
            rest(1.2)
    finally:
        w.close()


def clip_chart(work):
    """A chart of a style, then the Chart tab of the Inspector."""
    w, doc = start_on_sample(work)
    try:
        with recording("chart"):
            click(w.node("Chart", Atspi.Role.TOGGLE_BUTTON))
            rest(0.8)
            click(w.node("Chart Style 2", Atspi.Role.TABLE_CELL))
            rest(0.8)
            wheel(4)
            rest(1.5)
            click(w.node("Chart Style 6", Atspi.Role.TABLE_CELL))
            rest(1.2)
            click(w.node("Chart Style 4", Atspi.Role.TABLE_CELL))
            rest(1.5)
    finally:
        w.close()


def clip_shape(work):
    """A shape from the library, moved into the text, which flows around
    it, and given another style."""
    w, doc = start_on_sample(work)
    try:
        with recording("shape"):
            click(w.node("Shape", Atspi.Role.TOGGLE_BUTTON))
            rest(0.8)
            click(w.node("Star"))
            rest(0.6)
            wheel(4)
            rest(0.6)
            # The left edge of the frame is the line that shows in full;
            # the star comes as wide as it is tall.
            x0, y0, _, y1 = selected_object()
            cx, cy = x0 + (y1 - y0) // 2, (y0 + y1) // 2
            drag(cx, cy, cx + 230, cy - 190, steps=40)
            rest(0.8)
            click(w.node("Orange", Atspi.Role.TOGGLE_BUTTON))
            rest(1.2)
    finally:
        w.close()


def clip_comments(work):
    """A comment on a selected word."""
    w, doc = start_on_sample(work, inspector=False)
    try:
        with recording("comments"):
            select_text(doc, say("sourdough", "fermentação natural"))
            rest(0.4)
            wheel(4)
            click(w.node("Comment", Atspi.Role.PUSH_BUTTON))
            rest(0.8)
            write(say("Can we add a class on Sundays?", "Dá para ter uma aula aos domingos?"))
            rest(0.6)
            click(w.node("Done", Atspi.Role.PUSH_BUTTON))
            rest(1.5)
    finally:
        w.close()


def clip_track_changes(work):
    """Changes recorded in the colour of their author."""
    w, doc = start_on_sample(work, inspector=False)
    try:
        # Track Changes shows the bar of changes with recording on; the
        # clip pauses it first, to show the switch that turns it on.
        ui.activate("track-changes")
        rest(1)
        Atspi.Action.do_action(w.switch("Record Changes"), 0)
        rest(0.5)
        with recording("track-changes"):
            flip(w.switch("Record Changes"))
            rest(0.6)
            select_text(doc, say("seven in the morning", "sete da manhã"))
            rest(0.3)
            write(say("half past six", "seis e meia"))
            rest(0.5)
            select_text(doc, say("a little longer", "um pouco mais"))
            press("BackSpace")
            rest(1.2)
    finally:
        w.close()


def clip_find_replace(work):
    """Find and replace, with every match at once."""
    w, doc = start_on_sample(work, inspector=False)
    try:
        with recording("find-replace"):
            press("ctrl+f")
            rest(0.5)
            write(say("Saturday", "sábado"))
            rest(0.8)
            press("ctrl+h")
            write(say("Sunday", "domingo"))
            rest(0.4)
            click(w.node("Replace All", Atspi.Role.PUSH_BUTTON))
            rest(1.4)
    finally:
        w.close()


def clip_command_search(work):
    """A command found by its name and run on the selection."""
    w, doc = start_on_sample(work, inspector=False)
    try:
        with recording("command-search"):
            select_text(doc, say("Our autumn menu", "Nosso cardápio de outono"))
            rest(0.4)
            press("ctrl+slash")
            rest(0.5)
            write(say("upper", "maiúsc"), delay=110)
            rest(0.8)
            press("Return")
            rest(1.2)
    finally:
        w.close()


def clip_views(work):
    """The page thumbnails, the zoom and Screen View."""
    w, doc = start_on_sample(work, inspector=False)
    try:
        with recording("views"):
            click(w.node("Sidebar", Atspi.Role.TOGGLE_BUTTON))
            rest(1)
            zoom_out = w.node("Zoom Out", Atspi.Role.PUSH_BUTTON)
            click(zoom_out)
            rest(0.3)
            click(zoom_out)
            rest(0.3)
            click(zoom_out)
            rest(1.2)
            press("ctrl+shift+r")
            rest(2)
            press("ctrl+shift+r")
            rest(0.8)
    finally:
        w.close()


def clip_document(work):
    """The Document tab: paper, margins and landscape."""
    w, doc = start_on_sample(work)
    try:
        zoom_out = w.node("Zoom Out", Atspi.Role.PUSH_BUTTON)
        for _ in range(3):
            Atspi.Action.do_action(zoom_out, 0)
            rest(0.3)
        with recording("document"):
            click(w.node("Document", Atspi.Role.RADIO_BUTTON))
            rest(0.8)
            flip(w.switch("Landscape"))
            rest(1.4)
            flip(w.switch("Landscape"))
            rest(0.8)
            flip(w.switch("Facing Pages"))
            rest(1.4)
    finally:
        w.close()


def clip_export(work):
    """Export To > PDF from the main menu, with its options."""
    w, doc = start_on_sample(work, inspector=False)
    try:
        with recording("export"):
            click(w.node("Main Menu", Atspi.Role.TOGGLE_BUTTON))
            rest(0.8)
            # The items of GTK's menus have no names on the accessibility
            # bus (tests/ui/writer.py), so the clip clicks where they are.
            click_at(1088, 285)
            rest(0.6)
            click_at(1053, 112)
            # Should the menu move, the clip fails instead of recording
            # another dialog.
            w.node("Export to PDF")
            rest(2.5)
    finally:
        w.close()



def dump(app, label):
    """Prints the showing controls and takes a screenshot, to write a clip."""
    shot(label)
    for n in ui.walk(app):
        try:
            if ui.showing(n) and n.get_name():
                b = box(n)
                print(f"  {n.get_role_name()} {n.get_name()!r} {b.x},{b.y} {b.width}x{b.height}")
        except GLib.GError:
            pass


def probe(work, steps):
    """Opens the sample and runs steps, a list of actions to activate
    (a:name[=value]), controls to click (c:Name), keys (k:keys) or text
    (t:text), then dumps what shows."""
    w = Writer(sample_doc(work))
    try:
        for step in steps:
            kind, _, what = step.partition(":")
            if kind == "a":
                action, _, value = what.partition("=")
                ui.activate(action, value or None)
            elif kind == "c":
                click(w.node_raw(what))
            elif kind == "k":
                press(*what.split())
            elif kind == "t":
                write(what)
            elif kind == "w":
                wheel(int(what))
            elif kind == "p":
                click_at(*map(int, what.split(",")))
            rest(1)
        dump(w.app, "probe")
    finally:
        w.close()


CLIPS = {
    "new-document": clip_new_document,
    "format-text": clip_format_text,
    "styles": clip_styles,
    "lists": clip_lists,
    "table": clip_table,
    "chart": clip_chart,
    "shape": clip_shape,
    "comments": clip_comments,
    "track-changes": clip_track_changes,
    "find-replace": clip_find_replace,
    "command-search": clip_command_search,
    "views": clip_views,
    "document": clip_document,
    "export": clip_export,
}


def main():
    global LANG
    parser = argparse.ArgumentParser()
    parser.add_argument("--lang", choices=("en", "pt"), default="en")
    parser.add_argument("--probe", nargs="+", help="steps to run on the sample before a dump")
    parser.add_argument("clips", nargs="*")
    args = parser.parse_args()
    unknown = [clip for clip in args.clips if clip not in CLIPS]
    if unknown:
        parser.error(f"unknown clips: {', '.join(unknown)}; the clips are {', '.join(CLIPS)}")
    LANG = args.lang
    ui.bind_letters("ãçáéíóúâêôõà")
    work = Path(tempfile.mkdtemp(prefix="desk-manual-"))
    try:
        if args.probe:
            probe(work, args.probe)
            return
        for clip in args.clips or CLIPS:
            print(f"==> {clip} ({LANG})", flush=True)
            CLIPS[clip](work)
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
