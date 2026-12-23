#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Makes the drawings of the shape library (D-052, D-127) and their names.

The drawings come from Fluent Emoji High Contrast of Microsoft (MIT), and
their names and the words that find them from the annotations of the
Unicode CLDR (Unicode-3.0), which has them in the languages of Desk. Each
is a package of npm:

- @iconify-json/fluent-emoji-high-contrast 1.2.6
- cldr-annotations-full and cldr-annotations-derived-full 49.0.0

    python3 -I data/shapes/make.py ICONS ANNOTATIONS DERIVED

The three arguments are the folders where the packages were extracted,
those that have a package.json. It needs skia-pathops 0.9.2 of PyPI, for
the few drawings that have lines beside filled paths. It writes, beside
itself:

- outlines.txt: a drawing a line, as its id, its categories and its path,
  in the commands that shape_library.rs reads. The unit is a hundredth of
  the grid of 32 by 32 of the set.
- names/LANGUAGE.txt: the id of a drawing, its name and other words for it.
"""

import itertools
import json
import math
import re
import sys
from pathlib import Path

import pathops

HERE = Path(__file__).resolve().parent
# The languages that CLDR calls by another name, and those whose gaps
# another language fills: English comes last for all of them.
CLDR = {
    "en_GB": ["en-GB", "en-001"],
    "nb": ["no"],
    "nn": ["nn", "no"],
    "pt_BR": ["pt"],
    "pt": ["pt-PT", "pt"],
    "sr@latin": ["sr-Latn"],
}
# Languages with no names in CLDR, which show those of English (B-282).
MISSING = {"eo", "oc"}
# Parameters of each command of a path.
SIZES = {"M": 2, "L": 2, "H": 1, "V": 1, "C": 6, "S": 4, "Q": 4, "T": 2, "A": 7, "Z": 0}
NUMBER = re.compile(r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?")


def commands(data):
    """The commands of a path, each with its numbers."""
    for letter, rest in re.findall(r"([MmLlHhVvCcSsQqTtAaZz])([^MmLlHhVvCcSsQqTtAaZz]*)", data):
        size = SIZES[letter.upper()]
        if size == 0:
            yield letter, []
            continue
        numbers = []
        at = 0
        while True:
            # The two flags of an arc may be written with no space.
            flag = letter in "Aa" and len(numbers) % 7 in (3, 4)
            pattern = re.compile(r"[01]") if flag else NUMBER
            found = pattern.search(rest, at)
            if not found:
                break
            numbers.append(float(found[0]))
            at = found.end()
        for i in range(0, len(numbers), size):
            yield letter, numbers[i : i + size]
            letter = {"M": "L", "m": "l"}.get(letter, letter)


def arc(start, radii, turn, large, sweep, end):
    """The curves of an arc, by the method of the SVG specification."""
    (x1, y1), (x2, y2), (rx, ry) = start, end, map(abs, radii)
    if start == end:
        return []
    if not rx or not ry:
        return [(*start, *end, *end)]
    cos, sin = math.cos(math.radians(turn)), math.sin(math.radians(turn))
    dx, dy = (x1 - x2) / 2, (y1 - y2) / 2
    px, py = cos * dx + sin * dy, -sin * dx + cos * dy
    over = (px / rx) ** 2 + (py / ry) ** 2
    if over > 1:
        rx, ry = rx * math.sqrt(over), ry * math.sqrt(over)
    under = (rx * py) ** 2 + (ry * px) ** 2
    root = math.sqrt(max(0, ((rx * ry) ** 2 - under) / under))
    root = -root if large == sweep else root
    qx, qy = root * rx * py / ry, -root * ry * px / rx
    cx, cy = cos * qx - sin * qy + (x1 + x2) / 2, sin * qx + cos * qy + (y1 + y2) / 2
    first = math.atan2((py - qy) / ry, (px - qx) / rx)
    last = math.atan2((-py - qy) / ry, (-px - qx) / rx)
    angle = last - first
    if sweep and angle < 0:
        angle += 2 * math.pi
    elif not sweep and angle > 0:
        angle -= 2 * math.pi
    count = max(1, math.ceil(abs(angle) / (math.pi / 2) - 1e-9))
    step = angle / count
    reach = 4 / 3 * math.tan(step / 4)

    def place(x, y):
        return cx + cos * rx * x - sin * ry * y, cy + sin * rx * x + cos * ry * y

    curves = []
    for i in range(count):
        a, b = first + i * step, first + (i + 1) * step
        curves.append(
            (
                *place(math.cos(a) - reach * math.sin(a), math.sin(a) + reach * math.cos(a)),
                *place(math.cos(b) + reach * math.sin(b), math.sin(b) - reach * math.cos(b)),
                *place(math.cos(b), math.sin(b)),
            )
        )
    return curves


def parts(data):
    """The parts of a path: where each starts, its pieces, of two numbers
    for a line and six for a curve, and whether it is closed."""
    found = []
    closed = set()
    x = y = 0.0
    before = None  # The last handle, for S and T, and its command.
    for letter, n in commands(data):
        name = letter.upper()
        ox, oy = (0, 0) if letter == name else (x, y)
        if name == "Z":
            x, y = found[-1][0]
            closed.add(len(found) - 1)
            before = None
            continue
        if name == "M":
            x, y = n[0] + ox, n[1] + oy
            found.append(((x, y), []))
            before = None
            continue
        pieces = found[-1][1]
        if found[-1][0] != (x, y) and not pieces:
            found[-1] = ((x, y), pieces)
        handle = None
        if name == "H":
            piece = (n[0] + ox, y)
        elif name == "V":
            piece = (x, n[0] + oy)
        elif name == "L":
            piece = (n[0] + ox, n[1] + oy)
        elif name in "CS":
            p = [v + (oy if i % 2 else ox) for i, v in enumerate(n)]
            if name == "S":
                kept = before if before and before[0] == "C" else None
                p = [2 * x - kept[1], 2 * y - kept[2], *p] if kept else [x, y, *p]
            piece = tuple(p)
            handle = ("C", p[2], p[3])
        elif name in "QT":
            p = [v + (oy if i % 2 else ox) for i, v in enumerate(n)]
            if name == "T":
                kept = before if before and before[0] == "Q" else None
                p = [2 * x - kept[1], 2 * y - kept[2], *p] if kept else [x, y, *p]
            qx, qy, ex, ey = p
            piece = (
                x + (qx - x) * 2 / 3,
                y + (qy - y) * 2 / 3,
                ex + (qx - ex) * 2 / 3,
                ey + (qy - ey) * 2 / 3,
                ex,
                ey,
            )
            handle = ("Q", qx, qy)
        else:
            end = (n[5] + ox, n[6] + oy)
            curves = arc((x, y), n[:2], n[2], bool(n[3]), bool(n[4]), end)
            pieces.extend(curves)
            x, y = end
            before = None
            continue
        pieces.append(piece)
        x, y = piece[-2:]
        before = handle
    return [(*part, i in closed) for i, part in enumerate(found) if part[1]]


def flat(part):
    """The points of a part, with its curves cut in lines."""
    (x, y), pieces, _ = part
    points = [(x, y)]
    for piece in pieces:
        if len(piece) == 2:
            points.append(piece)
        else:
            ax, ay, bx, by, ex, ey = piece
            for i in range(1, 9):
                t = i / 8
                u = 1 - t
                points.append(
                    (
                        u**3 * x + 3 * u * u * t * ax + 3 * u * t * t * bx + t**3 * ex,
                        u**3 * y + 3 * u * u * t * ay + 3 * u * t * t * by + t**3 * ey,
                    )
                )
        x, y = piece[-2:]
    return points


def area(points):
    return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(points, points[1:] + points[:1])) / 2


def winding(point, points):
    """How many times a part goes around a point."""
    x, y = point
    count = 0
    for (ax, ay), (bx, by) in zip(points, points[1:] + points[:1]):
        side = (bx - ax) * (y - ay) - (x - ax) * (by - ay)
        if ay <= y < by and side > 0:
            count += 1
        elif by <= y < ay and side < 0:
            count -= 1
    return count


def turned(part):
    """The same part, drawn the other way round."""
    start, pieces, closed = part
    points = [start] + [p[-2:] for p in pieces]
    back = []
    for i in range(len(pieces) - 1, -1, -1):
        piece = pieces[i]
        back.append(points[i] if len(piece) == 2 else (*piece[2:4], *piece[:2], *points[i]))
    return points[-1], back, closed


def by_turns(found, even_odd):
    """Turns the parts of a path so that a solid part goes one way and a
    hole the other. Desk counts the turns around a point, over all the
    paths of a drawing, and so fills what each path fills by itself."""
    flats = [flat(part) for part in found]

    def filled(point):
        turns = [winding(point, points) for points in flats]
        return bool(sum(map(abs, turns)) % 2 if even_odd else sum(turns))

    out = []
    for part, points in zip(found, flats):
        way = 1 if area(points) > 0 else -1
        # Across the middle of each piece, a point on each side: a part may
        # touch another along some of them.
        solid = 0
        for (ax, ay), (bx, by) in zip(points, points[1:] + points[:1]):
            length = math.dist((ax, ay), (bx, by))
            if length < 0.02:
                continue
            x, y = (ax + bx) / 2, (ay + by) / 2
            dx, dy = -(by - ay) / length * way * 0.01, (bx - ax) / length * way * 0.01
            solid += length * (filled((x + dx, y + dy)) - filled((x - dx, y - dy)))
        hole = solid < 0
        out.append(part if (way > 0) != hole else turned(part))
    return out


def drawn(found, even_odd):
    """The parts of a path for skia-pathops, in the unit of the file: with
    small numbers it loses parts of a drawing."""
    path = pathops.Path(
        fillType=pathops.FillType.EVEN_ODD if even_odd else pathops.FillType.WINDING
    )
    pen = path.getPen()
    for start, pieces, closed in found:
        pen.moveTo([v * 100 for v in start])
        for piece in pieces:
            points = [(x * 100, y * 100) for x, y in zip(piece[::2], piece[1::2])]
            (pen.lineTo if len(piece) == 2 else pen.curveTo)(*points)
        (pen.closePath if closed else pen.endPath)()
    return path


def line_around(path, tag):
    """The outline of the line that a tag draws on a path."""
    say = dict(re.findall(r'([\w-]+)="([^"]*)"', tag))
    line = pathops.Path(path)
    line.fillType = pathops.FillType.WINDING
    line.stroke(
        100 * float(say.get("stroke-width", 1)),
        getattr(pathops.LineCap, say.get("stroke-linecap", "butt").upper() + "_CAP"),
        getattr(pathops.LineJoin, say.get("stroke-linejoin", "miter").upper() + "_JOIN"),
        float(say.get("stroke-miterlimit", 4)),
    )
    line.convertConicsToQuads(0.25)
    return line


def shared(path, other):
    """The area that is in both paths."""
    return abs(pathops.op(path, other, pathops.PathOp.INTERSECTION).area)


def joined(paths):
    """The parts of several paths made one, by the even-odd rule."""
    whole = paths[0]
    for path in paths[1:]:
        whole = pathops.op(whole, path, pathops.PathOp.UNION, fix_winding=False)
    out = []
    for verb, points in whole:
        points = [(x / 100, y / 100) for x, y in points]
        if verb == pathops.PathVerb.MOVE:
            out.append((points[0], [], True))
        elif verb == pathops.PathVerb.LINE:
            out[-1][1].append(points[0])
        elif verb == pathops.PathVerb.CUBIC:
            out[-1][1].append((*points[0], *points[1], *points[2]))
        elif verb == pathops.PathVerb.QUAD:
            (qx, qy), (ex, ey) = points
            pieces = out[-1][1]
            x, y = pieces[-1][-2:] if pieces else out[-1][0]
            near = x + (qx - x) * 2 / 3, y + (qy - y) * 2 / 3
            far = ex + (qx - ex) * 2 / 3, ey + (qy - ey) * 2 / 3
            pieces.append((*near, *far, ex, ey))
    return out


def number(value):
    return str(round(value * 100))


def outline(body):
    """The path of a drawing in the commands that Desk reads, or none for
    one that has more than paths."""
    named = dict(re.findall(r'<path id="([^"]*)" (d="[^"]*")', body))
    body = re.sub(r"<(defs|mask)\b.*?</\1>", "", body, flags=re.S)
    body = re.sub(r'<use href="#([^"]*)"/>', lambda use: f"<path {named[use[1]]}/>", body)
    if re.search(r"<rect|<circle|<ellipse|transform=", body):
        return None
    group = 'fill-rule="evenodd"' in "".join(re.findall(r"<g\b[^>]*>", body))
    paths = []
    whole = []
    for tag in re.findall(r"<path\b[^>]*>", body):
        if "mask=" in tag:
            continue
        found = parts(re.search(r'\bd="([^"]*)"', tag)[1])
        even_odd = group or 'fill-rule="evenodd"' in tag
        if "stroke=" in tag:
            path = drawn(found, even_odd)
            paths += [path] if "fill=" in tag else []
            paths.append(line_around(path, tag))
            continue
        found = by_turns(found, even_odd)
        path = drawn(found, False)
        # A few drawings have about the same path twice.
        if all(shared(path, other) < abs(path.area) * 0.98 for other in paths):
            whole += found
            paths.append(path)
    # The paths are kept as they were drawn, unless they lie over each
    # other: the border of a shape would show where they do.
    over = sum(shared(a, b) for a, b in itertools.combinations(paths, 2))
    if not whole or over > 100:
        one = by_turns(joined(paths), True)
        # skia-pathops loses parts of some drawings: they stay as they were.
        left = sum(abs(path.area) for path in paths) - over
        if not whole or abs(sum(area(flat(p)) for p in one) * 10_000 - left) < left * 0.05:
            whole = one
    words = []
    for start, pieces, _ in whole:
        # What the joining leaves between two parts is too thin to see.
        if abs(area(flat((start, pieces, True)))) < 0.002:
            continue
        at = tuple(map(number, start))
        words += ["M", *at]
        for piece in pieces:
            rounded = tuple(map(number, piece))
            if rounded[-2:] == at and len(piece) == 2:
                continue
            words += ["L" if len(piece) == 2 else "C", *rounded]
            at = rounded[-2:]
        words.append("Z")
    return " ".join(words)


def sort_key(text):
    return text.replace("\ufe0f", "")


def annotations(folder, kind, language):
    file = folder / kind / language / "annotations.json"
    if not file.is_file():
        return {}
    data = json.loads(file.read_text(encoding="utf-8"))
    return {sort_key(k): v for k, v in data[kind]["annotations"].items()}


def capital(name):
    """The name with a capital letter first, in the scripts that have it."""
    return name[0].title() + name[1:]


def main():
    icons_folder, full, derived = map(Path, sys.argv[1:4])
    icons = json.loads((icons_folder / "icons.json").read_text(encoding="utf-8"))["icons"]
    characters = {}
    for code, name in json.loads((icons_folder / "chars.json").read_text("utf-8")).items():
        text = "".join(chr(int(c, 16)) for c in code.split("-"))
        characters.setdefault(name, sort_key(text))
    categories = {}
    for line in (HERE / "categories.txt").read_text("utf-8").splitlines():
        if line and not line.startswith("#"):
            category, names = line.split(":")
            for name in names.split():
                categories.setdefault(name, []).append(category)
    lines = []
    for name, of in categories.items():
        path = outline(icons[name]["body"])
        if path is None:
            sys.exit(f"{name} is not made of paths")
        lines.append(f"drawn:{name}\t{' '.join(of)}\t{path}\n")
    (HERE / "outlines.txt").write_text("".join(lines), encoding="utf-8")

    (HERE / "names").mkdir(exist_ok=True)
    linguas = (HERE.parent.parent / "po" / "LINGUAS").read_text("utf-8").split("\n")
    languages = [word for line in linguas for word in line.split("#")[0].split()]
    for language in ["en", *(l for l in languages if l not in MISSING)]:
        chain = [*CLDR.get(language, [language]), "en"]
        tables = [
            {**annotations(derived, "annotationsDerived", l), **annotations(full, "annotations", l)}
            for l in chain
        ]
        text = []
        for name in categories:
            known = next((t[characters[name]] for t in tables if characters[name] in t), None)
            if known is None:
                sys.exit(f"{name} has no name in {language}")
            words = known.get("default", [])
            title = known.get("tts", words)[0]
            others = [w for w in words if w != title]
            text.append(f"drawn:{name}\t{capital(title)}\t{' '.join(others)}\n")
        (HERE / "names" / f"{language}.txt").write_text("".join(text), encoding="utf-8")


main()
