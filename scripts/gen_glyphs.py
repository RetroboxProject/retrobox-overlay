#!/usr/bin/env python3
"""Write the help glyphs (assets/glyphs/<set>/*.svg).

Each glyph is ONE path on a 24x24 grid: a solid disc with the letter or symbol cut out of it
(fill-rule evenodd, so counters such as the inside of a B or the ring of a circle are solid
again). No strokes, masks or clips: the overlay tints the shape with the text colour.

Needs fontTools, skia-pathops and Nunito Bold, the font of the overlay (retrobox-core's
share/fonts). Usage: gen_glyphs.py Nunito-Bold.ttf
"""

import math
import sys
from pathlib import Path

from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from fontTools.ttLib.removeOverlaps import removeOverlaps

OUT = Path(__file__).resolve().parent.parent / "assets" / "glyphs"
CAP = 10.5  # height of a letter on the 24 grid


def num(value):
    return f"{value:.2f}".rstrip("0").rstrip(".")


def circle(cx, cy, radius):
    return (
        f"M{num(cx - radius)} {num(cy)}"
        f"a{num(radius)} {num(radius)} 0 1 0 {num(2 * radius)} 0"
        f"a{num(radius)} {num(radius)} 0 1 0 {num(-2 * radius)} 0z"
    )


def polygon(points):
    head, *tail = points
    body = "".join(f"L{num(x)} {num(y)}" for x, y in tail)
    return f"M{num(head[0])} {num(head[1])}{body}z"


def regular(cx, cy, radius, sides, turn=-90.0):
    return polygon(
        [
            (
                cx + radius * math.cos(math.radians(turn + 360.0 * i / sides)),
                cy + radius * math.sin(math.radians(turn + 360.0 * i / sides)),
            )
            for i in range(sides)
        ]
    )


def letter(font, char, cx=12.0, cy=12.0):
    glyph_set = font.getGlyphSet()
    name = font.getBestCmap()[ord(char)]
    bounds = BoundsPen(glyph_set)
    glyph_set[name].draw(bounds)
    x0, y0, x1, y1 = bounds.bounds
    scale = CAP / (font["OS/2"].sCapHeight or 700)
    if char in "+-":
        scale *= 0.9
    pen = SVGPathPen(glyph_set, ntos=num)
    # font units (y up) to the grid (y down), centred
    matrix = (
        scale,
        0,
        0,
        -scale,
        cx - scale * (x0 + x1) / 2,
        cy + scale * (y0 + y1) / 2,
    )
    glyph_set[name].draw(TransformPen(pen, matrix))
    return pen.getCommands()


def cross():
    # a thick X as one outline (the arms do not overlap)
    a, b = 3.2, 1.45
    cx = cy = 12.0
    pts = []
    for angle in range(0, 360, 90):
        c, s = math.cos(math.radians(angle + 45)), math.sin(math.radians(angle + 45))
        # arm tip, going round: two corners at the tip, one in the notch
        for x, y in ((a * 2.2, -b), (a * 2.2, b), (b * 1.4, b * 1.4)):
            pts.append((cx + x * c - y * s, cy + x * s + y * c))
    return polygon(pts)


def triangle(cx, cy, size, direction):
    angle = {"up": -90, "down": 90, "left": 180, "right": 0}[direction]
    return regular(cx, cy, size, 3, angle)


def disc(*holes):
    return circle(12, 12, 12) + "".join(holes)


def svg(path):
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">'
        f'<path fill="currentColor" fill-rule="evenodd" d="{path}"/></svg>\n'
    )


def write(folder, name, path):
    (OUT / folder).mkdir(parents=True, exist_ok=True)
    (OUT / folder / f"{name}.svg").write_text(svg(path))


def main():
    font = TTFont(sys.argv[1])
    # the strokes of a letter overlap, and evenodd would fill where they cross
    removeOverlaps(font, [font.getBestCmap()[ord(char)] for char in "ABXY"])
    faces = ("south", "east", "west", "north")
    # letters by position: Nintendo (and the SNES) B A Y X, Xbox A B X Y
    for folder, letters in (("nintendo", "BAYX"), ("xbox", "ABXY")):
        for face, char in zip(faces, letters):
            write(folder, face, disc(letter(font, char)))
    # PlayStation: cross, circle, square, triangle
    write("playstation", "south", disc(cross()))
    write("playstation", "east", disc(circle(12, 12, 6.2), circle(12, 12, 4.4)))
    write(
        "playstation",
        "west",
        disc(polygon([(6.6, 6.6), (17.4, 6.6), (17.4, 17.4), (6.6, 17.4)]),
             polygon([(8.4, 8.4), (15.6, 8.4), (15.6, 15.6), (8.4, 15.6)])),
    )
    write(
        "playstation",
        "north",
        disc(regular(12, 13.2, 7.6, 3), regular(12, 13.2, 4.6, 3)),
    )
    # the directions are the same in every set
    write("common", "dpad-updown", disc(triangle(12, 7.4, 3.6, "up"), triangle(12, 16.6, 3.6, "down")))
    write(
        "common",
        "dpad-leftright",
        disc(triangle(7.4, 12, 3.6, "left"), triangle(16.6, 12, 3.6, "right")),
    )


main()
