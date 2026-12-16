#!/usr/bin/env python3
"""Draws the app's icon: a merge, as one solid mark on a white tile.

Three commits — two at the top, one below — and the lines that join them,
drawn as a single shape whose junctions flow into each other. The flowing
joins come from drawing the parts, blurring them and cutting the blur at
half height, which rounds every inside corner the same way. Run it when
the icon needs redrawing; the results are committed as
`crates/mergeline-app/assets/icon.png` and `icon.ico` (the Windows
program's and the installer's).

    python3 scripts/icon.py
"""
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

OUT = Path("crates/mergeline-app/assets/icon.png")
SIZE = 1024
SS = 4  # supersampling, so edges stay smooth
INK = (17, 17, 19)


def bez(p0, p1, p2, steps=80):
    """Points along a quadratic bezier."""
    return [
        (
            (1 - t) ** 2 * p0[0] + 2 * (1 - t) * t * p1[0] + t**2 * p2[0],
            (1 - t) ** 2 * p0[1] + 2 * (1 - t) * t * p1[1] + t**2 * p2[1],
        )
        for t in (i / steps for i in range(steps + 1))
    ]


def line(draw, points, width):
    """A thick polyline with round ends, built from discs."""
    r = width / 2
    for a, b in zip(points, points[1:]):
        steps = max(2, int(abs(b[0] - a[0]) + abs(b[1] - a[1])) // 3)
        for i in range(steps + 1):
            x = a[0] + (b[0] - a[0]) * i / steps
            y = a[1] + (b[1] - a[1]) * i / steps
            draw.ellipse([x - r, y - r, x + r, y + r], fill=255)


def mark(w, s):
    """The merge as a mask: white where the ink goes."""
    m = Image.new("L", (w, w), 0)
    d = ImageDraw.Draw(m)
    left = 365 * s
    top, bottom = 330 * s, 700 * s
    right = 665 * s
    join = 560 * s
    node = 104 * s  # commits are big and solid
    width = 68 * s  # lines a little narrower, so each commit still reads
    line(d, [(left, top), (left, bottom)], width)
    line(d, bez((right, top), (right, join), (left, join)), width)
    for x, y in ((left, top), (right, top), (left, bottom)):
        d.ellipse([x - node, y - node, x + node, y + node], fill=255)
    # Blur and cut at half height: the joins flow, the outer edges stay put.
    m = m.filter(ImageFilter.GaussianBlur(20 * s))
    return m.point(lambda v: 255 if v > 118 else 0)


def main():
    s = SS
    w = SIZE * s
    im = Image.new("RGBA", (w, w), (0, 0, 0, 0))

    # The tile: white, on the macOS icon grid, with the faintest edge so it
    # holds its shape against a light Dock.
    pad, rad = 100 * s, 186 * s
    tile = Image.new("L", (w, w), 0)
    ImageDraw.Draw(tile).rounded_rectangle([pad, pad, w - pad, w - pad], radius=rad, fill=255)
    edge = ImageChops.subtract(tile, tile.filter(ImageFilter.MinFilter(2 * s + 1)))
    im.paste((255, 255, 255, 255), (0, 0), tile)
    im.paste((0, 0, 0, 26), (0, 0), edge)

    im.paste(INK + (255,), (0, 0), ImageChops.multiply(mark(w, s), tile))

    im = im.resize((SIZE, SIZE), Image.LANCZOS)
    im.save(OUT)
    ico = OUT.with_suffix(".ico")
    im.save(ico, sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
    print(f"wrote {OUT} and {ico}", file=sys.stderr)


if __name__ == "__main__":
    main()
