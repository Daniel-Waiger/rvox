#!/usr/bin/env python3
"""Regenerate the README pictures from the embryo scan (needs Pillow and a built rvox.exe).

Usage:  python docs/img/make_images.py [path\\to\\rvox.exe] [path\\to\\REC folder]

The window shots open a real RVox window for a few seconds each; do not use the
mouse while the script runs. The measurement picture uses the built-in synthetic
phantom (the debug --demo-measurements flag only works with --phantom).
"""
import subprocess, sys, tempfile
from pathlib import Path
from PIL import Image, ImageChops

HERE = Path(__file__).resolve().parent
EXE = sys.argv[1] if len(sys.argv) > 1 else r"target\release\rvox.exe"
DATA = sys.argv[2] if len(sys.argv) > 2 else r"E:\PROJECTS\WS-core\sandbox\dalit\14.9.26\110.26_5\REC"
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


# 1. Hero: "Hot metal" preset, isometric view.
save(centre(render("hero", size="2000x1100", preset="Hot metal", view="iso")), "hero.png", 1600)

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
