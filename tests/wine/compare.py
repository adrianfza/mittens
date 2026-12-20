#!/usr/bin/env python3
"""compare.py <actual.png> <reference.png> <diff.png>

Exit 0 if the images match (a few stray pixels are allowed), 1 if not. On a
mismatch a diff image is written: differing pixels in red over a dimmed copy.
"""
import sys
from PIL import Image, ImageChops

TOLERANCE = 24          # per channel, out of 255
MAX_DIFFERENT = 0.002   # share of pixels allowed to differ


def main() -> int:
    actual_path, ref_path, diff_path = sys.argv[1:4]
    try:
        actual = Image.open(actual_path).convert("RGB")
    except OSError as e:
        print(f"  can't read {actual_path}: {e}")
        return 1
    try:
        ref = Image.open(ref_path).convert("RGB")
    except OSError:
        print(f"  no reference image {ref_path} (run with UPDATE=1 to create it)")
        return 1
    if actual.size != ref.size:
        print(f"  size {actual.size} instead of {ref.size}")
        return 1
    diff = ImageChops.difference(actual, ref)
    bad = diff.convert("L").point(lambda v: 255 if v > TOLERANCE else 0)
    count = sum(1 for v in getattr(bad, "get_flattened_data", bad.getdata)() if v)
    share = count / (actual.width * actual.height)
    if share <= MAX_DIFFERENT:
        return 0
    out = Image.eval(actual, lambda v: v // 3)
    out.paste(Image.new("RGB", actual.size, (255, 0, 0)), mask=bad)
    out.save(diff_path)
    print(f"  {count} pixels differ ({share:.2%}); see {diff_path}")
    return 1


sys.exit(main())
