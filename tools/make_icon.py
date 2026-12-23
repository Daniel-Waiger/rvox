"""Draw the RVox icon and write the files that the program and the documents use.

    python tools/make_icon.py

The icon is a cylindrical sample, as it sits in a CT scanner, with a wedge
carved away. The cut shows shells of rising density in the "Hot metal" colours.
Each size is drawn on its own, 8 times larger, and then reduced. The sizes
below 32 px use a simpler drawing with fewer shells, so that they stay sharp.

Output:
    crates/rvox-app/assets/rvox.ico        16 to 256 px, for the program file
    crates/rvox-app/assets/icon-256.png    for the window and the taskbar
    docs/img/icon.png                      512 px, for documents

Needs Pillow.
"""
from __future__ import annotations

import math
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
SS = 8  # supersampling factor
ICO_SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]

# "Hot metal" ramp, from the coolest part to the hottest.
MAROON = (96, 20, 22)
SHADE = (138, 30, 22)  # the side of the sample that is away from the light
RED = (176, 40, 24)
RED_TOP = (214, 62, 28)
ORANGE_DARK = (206, 84, 22)
ORANGE = (238, 112, 26)
FLOOR_OUTER = (255, 170, 60)
YELLOW = (255, 196, 54)
PALE = (255, 244, 196)

# The wedge that is carved away, in degrees (0 = right, 90 = toward the viewer).
CUT_FROM, CUT_TO = 30, 120


def ellipse_arc(cx: float, cy: float, a: float, b: float, t0: float, t1: float, steps: int = 240) -> list[tuple[float, float]]:
    """Points on an ellipse from angle t0 to t1 (degrees)."""
    out = []
    for i in range(steps + 1):
        t = math.radians(t0 + (t1 - t0) * i / steps)
        out.append((cx + a * math.cos(t), cy + b * math.sin(t)))
    return out


def draw(size: int) -> Image.Image:
    n = size * SS
    small, tiny = size < 32, size < 20
    img = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    def poly(points: list[tuple[float, float]], fill: tuple[int, int, int]) -> None:
        d.polygon([(x * n, y * n) for x, y in points], fill=fill + (255,))

    # All measures are parts of the icon edge. The small sizes use more of the picture.
    a, b = (0.48, 0.235) if small else (0.42, 0.185)  # half axes of the top ellipse
    top, bottom = (0.255, 0.745) if small else (0.235, 0.765)  # centres of the top and bottom ellipses
    floor = top + (bottom - top) * (0.62 if small else 0.60)  # depth of the cut
    cx = 0.5

    # Shells from the outside to the core: (radius, colour on top, lit wall, shaded wall).
    if small:
        shells = [(1.0, RED_TOP, RED, MAROON), (0.62, YELLOW, YELLOW, ORANGE)]
        floor_colours = [YELLOW, PALE]
    else:
        shells = [(1.0, RED_TOP, RED, MAROON), (0.72, ORANGE, ORANGE, ORANGE_DARK), (0.40, YELLOW, PALE, YELLOW)]
        floor_colours = [FLOOR_OUTER, YELLOW, PALE]

    def at(angle: float, t: float, y: float) -> tuple[float, float]:
        r = math.radians(angle)
        return (cx + a * t * math.cos(r), y + b * t * math.sin(r))

    def arc(y: float, t: float, t0: float, t1: float) -> list[tuple[float, float]]:
        return ellipse_arc(cx, y, a * t, b * t, t0, t1)

    # Side of the sample, with a darker part away from the light.
    poly(arc(bottom, 1, 0, 180) + arc(top, 1, 180, 0), RED)
    poly(arc(bottom, 1, 0, 52) + arc(top, 1, 52, 0), SHADE)
    # The opening of the cut in the side, down to the floor.
    poly([(cx, top)] + arc(top, 1, CUT_FROM, CUT_TO)[::-1] + arc(floor, 1, CUT_TO, CUT_FROM)[::-1], MAROON)
    # The two walls of the cut, one shell on top of the other.
    for t, _, lit, dark in shells:
        poly([(cx, top), at(CUT_TO, t, top), at(CUT_TO, t, floor), (cx, floor)], dark)
        poly([(cx, top), at(CUT_FROM, t, top), at(CUT_FROM, t, floor), (cx, floor)], lit)
    # The floor of the cut.
    if tiny:
        poly([(cx, floor)] + arc(floor, 1, CUT_FROM, CUT_TO), PALE)
    else:
        for (t, *_), colour in zip(shells, floor_colours):
            poly([(cx, floor)] + arc(floor, t, CUT_FROM, CUT_TO), colour)
    # The top face, without the wedge.
    for t, top_colour, _, _ in shells:
        poly([(cx, top)] + arc(top, t, CUT_TO, 360 + CUT_FROM), top_colour)
    return img.resize((size, size), Image.LANCZOS)


def main() -> None:
    assets = ROOT / "crates" / "rvox-app" / "assets"
    assets.mkdir(parents=True, exist_ok=True)
    pictures = [draw(sz) for sz in ICO_SIZES]
    pictures[-1].save(assets / "rvox.ico", format="ICO", append_images=pictures[:-1], sizes=[(sz, sz) for sz in ICO_SIZES])
    pictures[-1].save(assets / "icon-256.png", optimize=True)
    draw(512).save(ROOT / "docs" / "img" / "icon.png", optimize=True)
    for name in ("crates/rvox-app/assets/rvox.ico", "crates/rvox-app/assets/icon-256.png", "docs/img/icon.png"):
        print(f"{name}: {(ROOT / name).stat().st_size} bytes")


if __name__ == "__main__":
    main()
