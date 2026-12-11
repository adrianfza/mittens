#!/usr/bin/env python3
"""trail_check.py <settled.png> <later.png> <frame.png>...

The cursor trail test. `settled` and `later` are taken after the trail should
have finished: they must be the same (it didn't get stuck). Among the `frame`s,
taken right after the cursor jumped, at least one must show clearly more
trail-colored pixels than the settled picture (the trail was drawn).
"""
import sys
from PIL import Image, ImageChops

TRAIL = (255, 255, 255)   # the default trail color: white
NEAR = 6


def trail_pixels(img: Image.Image) -> int:
    rgb = img.convert("RGB")
    return sum(
        1
        for p in getattr(rgb, "get_flattened_data", rgb.getdata)()
        if all(abs(a - b) <= NEAR for a, b in zip(p, TRAIL))
    )


def main() -> int:
    settled_path, later_path, *frames = sys.argv[1:]
    settled = Image.open(settled_path).convert("RGB")
    later = Image.open(later_path).convert("RGB")
    moved = ImageChops.difference(settled, later).convert("L").point(lambda v: 255 if v > 24 else 0).getbbox()
    if moved:
        print(f"  the picture still changes after the trail should be over: {moved}")
        return 1
    base = trail_pixels(settled)
    counts = [trail_pixels(Image.open(f)) for f in frames]
    print(f"  trail-colored pixels: settled {base}, frames {counts}")
    if max(counts) < base + 200:
        print("  no trail was drawn after the cursor jumped")
        return 1
    return 0


sys.exit(main())
