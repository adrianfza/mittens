#!/usr/bin/env python3
# Rebuilds tests/fixtures/color-emoji.ttf, the tiny color font of the color-emoji screenshot test (needs fontTools).
import math
from pathlib import Path

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen

NAME = "Mittens Test Emoji"


def box(x0, y0, x1, y1):
    return [(x0, y0), (x0, y1), (x1, y1), (x1, y0)]


def disc(cx, cy, r):
    steps = 24
    return [
        (round(cx + r * math.sin(2 * math.pi * i / steps)), round(cy + r * math.cos(2 * math.pi * i / steps)))
        for i in range(steps)
    ]


HEART = [(500, -80), (60, 380), (60, 640), (200, 780), (360, 780), (500, 640), (640, 780), (800, 780), (940, 640), (940, 380)]
CHECK = [(180, 360), (260, 460), (440, 300), (900, 720), (1000, 620), (450, 90)]

SHAPES = {
    ".notdef": [box(100, 0, 500, 700)],
    "smile": [disc(600, 350, 500)],
    "face": [disc(600, 350, 500)],
    "eyes": [box(370, 450, 480, 620), box(720, 450, 830, 620)],
    "mouth": [box(350, 140, 850, 260)],
    "done": [box(100, -150, 1100, 850)],
    "tile": [box(100, -150, 1100, 850)],
    "mark": [CHECK],
    "heart": [HEART],
    "tick": [CHECK],
    "square": [box(100, -150, 1100, 850)],
    "blue": [box(100, -150, 1100, 850)],
    "veil": [box(100, -150, 1100, 350)],
}
CHARS = {0x1F600: "smile", 0x2705: "done", 0x2764: "heart", 0x2714: "tick", 0x1F7E6: "square"}
PALETTE = ["#FFCC00", "#333333", "#E5202E", "#2EA043", "#FFFFFF", "#1F6FEB", "#FFFFFF80"]
LAYERS = {
    "smile": [("face", 0), ("eyes", 1), ("mouth", 2)],
    "done": [("tile", 3), ("mark", 4)],
    "heart": [("heart", 2)],
    "tick": [("tick", 3)],
    "square": [("blue", 5), ("veil", 6)],
}


def glyph(contours):
    pen = TTGlyphPen(None)
    for points in contours:
        pen.moveTo(points[0])
        for point in points[1:]:
            pen.lineTo(point)
        pen.closePath()
    return pen.glyph()


def main():
    order = list(SHAPES)
    builder = FontBuilder(1000, isTTF=True)
    builder.setupGlyphOrder(order)
    builder.setupCharacterMap(CHARS)
    glyphs = {name: glyph(contours) for name, contours in SHAPES.items()}
    builder.setupGlyf(glyphs)
    table = builder.font["glyf"]
    metrics = {}
    for name in order:
        table[name].recalcBounds(table)
        metrics[name] = (1200, table[name].xMin)
    builder.setupHorizontalMetrics(metrics)
    builder.setupHorizontalHeader(ascent=900, descent=-200)
    builder.setupNameTable({"familyName": NAME, "styleName": "Regular"})
    builder.setupOS2(sTypoAscender=900, sTypoDescender=-200, usWinAscent=900, usWinDescent=200)
    builder.setupPost()
    colors = [tuple(int(c[i : i + 2], 16) / 255 for i in range(1, len(c), 2)) for c in PALETTE]
    builder.setupCPAL([[c if len(c) == 4 else (*c, 1.0) for c in colors]])
    builder.setupCOLR(LAYERS, version=0)
    builder.font["head"].created = builder.font["head"].modified = 0
    builder.font.recalcTimestamp = False
    builder.save(Path(__file__).resolve().parents[1] / "fixtures" / "color-emoji.ttf")


if __name__ == "__main__":
    main()
