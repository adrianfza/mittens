#!/usr/bin/env python3
"""trail_check.py <settled.png> <later.png> <frame.png>...

The cursor trail test. `settled` and `later` are taken after the trail should
have finished: they must be the same (it didn't get stuck). Among the `frame`s,
taken right after the cursor jumped, at least one must show clearly more
cursor-colored pixels than the settled picture (the trail was drawn).
"""
import sys
from PIL import Image, ImageChops

CURSOR = (0xF2, 0xC6, 0x6D)   # the default cursor color
NEAR = 30


def cursor_pixels(img: Image.Image) -> int:
    rgb = img.convert("RGB")
    return sum(
        1
        for p in getattr(rgb, "get_flattened_data", rgb.getdata)()
        if all(abs(a - b) <= NEAR for a, b in zip(p, CURSOR))
    )


def main() -> int:
    settled_path, later_path, *frames = sys.argv[1:]
    settled = Image.open(settled_path).convert("RGB")
    later = Image.open(later_path).convert("RGB")
    moved = ImageChops.difference(settled, later).convert("L").point(lambda v: 255 if v > 24 else 0).getbbox()
    if moved:
        print(f"  the picture still changes after the trail should be over: {moved}")
        return 1
    base = cursor_pixels(settled)
    counts = [cursor_pixels(Image.open(f)) for f in frames]
    print(f"  cursor-colored pixels: settled {base}, frames {counts}")
    if max(counts) < base + 200:
        print("  no trail was drawn after the cursor jumped")
        return 1
    return 0


sys.exit(main())
