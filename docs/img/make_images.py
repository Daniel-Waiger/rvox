#!/usr/bin/env python3
"""Regenerate the README pictures from the example scan (needs Pillow and a built rvox.exe).

Usage:  python docs/img/make_images.py [--hero-only | --card-only] [path\\to\\rvox.exe] [path\\to\\REC folder]

--hero-only makes only hero.png and social-preview.png (the link-preview card).
--card-only makes only social-preview.png, from hero.png and icon.png. It needs no
program and no dataset.

The window shots open a real RVox window for a few seconds each; do not use the
mouse while the script runs. The measurement picture uses the built-in synthetic
phantom (the debug --demo-measurements flag only works with --phantom).
"""
import os, subprocess, sys, tempfile
from pathlib import Path
from PIL import Image, ImageChops

HERE = Path(__file__).resolve().parent
ARGS = [a for a in sys.argv[1:] if not a.startswith("--")]
HERO_ONLY = "--hero-only" in sys.argv
CARD_ONLY = "--card-only" in sys.argv
EXE = ARGS[0] if len(ARGS) > 0 else r"target\release\rvox.exe"
DATA = ARGS[1] if len(ARGS) > 1 else os.environ.get("RVOX_EXAMPLE_DATA")
if not DATA and not CARD_ONLY:
    sys.exit("Give the folder of the example dataset as the second argument, or set RVOX_EXAMPLE_DATA.")
if DATA:
    os.environ["RVOX_EXAMPLE_DATA"] = DATA
TMP = Path(tempfile.mkdtemp(prefix="rvox_img_"))


def run(*args):
    subprocess.run([EXE, *map(str, args)], check=True, timeout=300)


def render(name, **kw):
    out = TMP / f"{name}.png"
    args = ["render", DATA, "--out", out]
    for k, v in kw.items():
        args += [f"--{k}", v]
    run(*args)
    return Image.open(out).convert("RGB")


def shot(name, *args):
    out = TMP / f"{name}.png"
    run(*args, "--screenshot-and-exit", out)
    return Image.open(out).convert("RGB")


def autocrop(im, margin, thresh=12):
    """Crop to non-black content (used for window shots, which have no corner overlays)."""
    bg = Image.new("RGB", im.size, (0, 0, 0))
    box = ImageChops.difference(im, bg).convert("L").point(lambda v: 255 if v > thresh else 0).getbbox()
    l, t, r, b = box
    return im.crop((max(l - margin, 0), max(t - margin, 0), min(r + margin, im.width), min(b + margin, im.height)))


def centre(im):
    """Crop a render to the box around the specimen, leaving out the axes and scale bar in the corners."""
    w, h = im.size
    return im.crop((int(w * 0.14), int(h * 0.12), int(w * 0.86), int(h * 0.86)))


def save(im, name, width):
    if im.width > width:
        im = im.resize((width, round(im.height * width / im.width)), Image.LANCZOS)
    im.save(HERE / name, optimize=True)
    print(name, im.size, (HERE / name).stat().st_size // 1024, "KB")


# 1. Hero: "Hot metal" preset, the front of the specimen (bottom view orbited 30 deg right and 30 deg
#    up, zoomed in). A tour script drives the real program for the camera; overlays are off.
def front_shot():
    tour = TMP / "front.tour"
    tour.write_text("\n".join([
        "open ${RVOX_EXAMPLE_DATA}", "wait loaded", "tab 3d", "window 2300 1250",
        'preset "Hot metal"', "overlays bbox=off axes=off scale-bar=off",
        "camera bottom", "orbit 30 -30", "zoom 1.9", "wait settled",
        "shot front crop=region.viewport pad=0 cursor=off caption=off",
    ]) + "\n")
    run("--tour", tour, "--tour-out", TMP)
    return Image.open(TMP / "front.png").convert("RGB")


def make_card():
    """Link-preview card, 1280 x 640, from hero.png and the program icon (no dataset needed).

    GitHub crops the card: keep everything 80 px from the edges."""
    from PIL import ImageDraw, ImageFont
    front = Image.open(HERE / "hero.png").convert("RGB")
    card = Image.new("RGB", (1280, 640), (0, 0, 0))
    fw, fh = front.size
    sp = front.crop((int(fw * 0.22), 0, int(fw * 0.80), fh))     # the specimen and its haze
    sp = sp.resize((round(sp.width * 480 / sp.height), 480), Image.LANCZOS)
    card.paste(sp, (1200 - sp.width, 80))
    icon = Image.open(HERE / "icon.png").convert("RGBA").resize((136, 136), Image.LANCZOS)   # tools/make_icon.py
    card.paste(icon, (80, 222), icon)
    d = ImageDraw.Draw(card)
    d.text((238, 215), "RVox", font=ImageFont.truetype("C:/Windows/Fonts/segoeuib.ttf", 120), fill=(255, 200, 90))
    d.text((84, 378), "Fast GPU viewer for CT data", font=ImageFont.truetype("C:/Windows/Fonts/segoeui.ttf", 38), fill=(235, 235, 235))
    card.save(HERE / "social-preview.png", optimize=True)
    print("social-preview.png", card.size, (HERE / "social-preview.png").stat().st_size // 1024, "KB")


if CARD_ONLY:
    make_card()
    sys.exit(0)

front = front_shot()
# 256-colour palette keeps the noisy render well under 1 MB (smooth gradients, no visible banding).
hero = front.resize((1600, round(front.height * 1600 / front.width)), Image.LANCZOS)
hero.quantize(256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE).save(HERE / "hero.png", optimize=True)
print("hero.png", hero.size, (HERE / "hero.png").stat().st_size // 1024, "KB")

# 1b. Link-preview card.
make_card()
if HERO_ONLY:
    sys.exit(0)

# 2. Presets montage (four renders, same view).
names = ["Bone", "Soft tissue", "Hot metal", "Translucent shell"]
tiles = [centre(render(f"p{i}", size="1000x800", preset=n, view="iso")) for i, n in enumerate(names)]
th = 330
tiles = [t.resize((round(t.width * th / t.height), th), Image.LANCZOS) for t in tiles]
cw = max(t.width for t in tiles)
sheet = Image.new("RGB", (cw * 2, th * 2))
for i, t in enumerate(tiles):
    sheet.paste(t, ((i % 2) * cw + (cw - t.width) // 2, (i // 2) * th))
save(sheet, "presets.png", 800)

# 3. Carving: clip box pushed in from the top (window shot, viewport only).
im = shot("carve", DATA, "--tab", "3d", "--carve", "z:max:0.55", "--sections", "closed")
save(autocrop(im.crop((0, 56, 1080, 830)), 30), "carving.png", 800)

# 4. Orthogonal views with a linked crosshair (window shot, view area only).
im = shot("ortho", DATA, "--tab", "slice", "--plane", "ortho", "--cross", "1000,900,500", "--sections", "closed")
save(im.crop((0, 238, 631, 694)), "ortho.png", 800)

# 5. Slice measurements on the synthetic phantom (whole window).
im = shot("measure", "--phantom", "256", "--tab", "slice", "--plane", "xy", "--demo-measurements", "--sections", "open")
save(im.crop((0, 0, 1440, 880)), "measure.png", 1000)
