import glob
import sys

from PIL import Image

PROBE_X = 600
TOLERANCE = 2
MIN_FULL = 20
MIN_STEPS = 3
MAX_JUMP = 0.6


def bar_height(image, color):
    height = 0
    for y in range(image.size[1]):
        pixel = image.getpixel((PROBE_X, y))
        if max(abs(pixel[i] - color[i]) for i in range(3)) > TOLERANCE:
            break
        height += 1
    return height


def main():
    frames = sorted(glob.glob(sys.argv[1] + "/f*.png"))
    if len(frames) < 30:
        print(f"only {len(frames)} frames were recorded")
        return 1
    images = [Image.open(f).convert("RGB") for f in frames]
    color = images[len(images) // 2].getpixel((PROBE_X, 2))
    if color == images[0].getpixel((PROBE_X, 2)):
        print("the bar never showed: the top of the window did not change")
        return 1
    heights = [bar_height(i, color) for i in images]
    full = max(heights)
    if full < MIN_FULL:
        print(f"the bar never showed (tallest {full}px)")
        return 1

    first = next(i for i, h in enumerate(heights) if h > 0)
    top = next(i for i, h in enumerate(heights) if h == full)
    last = max(i for i, h in enumerate(heights) if h == full)
    rise, fall = heights[first : top + 1], heights[last:]
    problems = []
    if any(b < a for a, b in zip(rise, rise[1:])):
        problems.append(f"it did not slide in evenly: {rise}")
    if any(b > a for a, b in zip(fall, fall[1:])):
        problems.append(f"it did not slide out evenly: {fall}")
    for name, run in (("in", rise), ("out", fall)):
        steps = {h for h in run if 0 < h < full}
        if len(steps) < MIN_STEPS:
            problems.append(f"it did not slide {name}, it jumped: {run}")
        if any(abs(b - a) > MAX_JUMP * full for a, b in zip(run, run[1:])):
            problems.append(f"it slid {name} with a jump: {run}")
    if heights[-1] != 0:
        problems.append(f"it did not go away, {heights[-1]}px are left")
    print(f"in {rise} out {fall}")
    for problem in problems:
        print(problem)
    return 1 if problems else 0


sys.exit(main())
