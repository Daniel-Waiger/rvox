#!/usr/bin/env python3
"""Poster pictures of the three videos and the frames of the finished movie (needs OpenCV and Pillow)."""
import argparse
from pathlib import Path

import cv2
from PIL import Image, ImageDraw, ImageFont

ap = argparse.ArgumentParser()
ap.add_argument("--out", required=True)
ap.add_argument("--img", required=True)
ap.add_argument("--videos", required=True)
a = ap.parse_args()
OUT, IMG, VID = Path(a.out), Path(a.img), Path(a.videos)

# (video file, second of a representative frame, title)
POSTERS = [
    ("01-look-at-a-dataset.mp4", 66.0, "Tutorial 1: Look at a dataset"),
    ("02-measure-a-structure.mp4", 96.0, "Tutorial 2: Measure a structure"),
    ("03-make-a-movie.mp4", 72.0, "Tutorial 3: Make a movie"),
]


def frame(path, seconds):
    cap = cv2.VideoCapture(str(path))
    cap.set(cv2.CAP_PROP_POS_MSEC, seconds * 1000)
    ok, f = cap.read()
    if not ok:
        raise SystemExit(f"cannot read {path} at {seconds} s")
    return Image.fromarray(cv2.cvtColor(f, cv2.COLOR_BGR2RGB))


def font(size):
    for name in ("segoeui.ttf", "arial.ttf", "DejaVuSans.ttf"):
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            pass
    return ImageFont.load_default()


for i, (file, sec, title) in enumerate(POSTERS, 1):
    im = frame(VID / file, sec).crop((0, 0, 1280, 640)).resize((960, 480), Image.LANCZOS).convert("RGBA")
    shade = Image.new("RGBA", im.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(shade)
    d.rectangle([0, 0, 960, 480], fill=(0, 0, 0, 90))
    d.rectangle([0, 190, 960, 290], fill=(0, 0, 0, 170))
    d.ellipse([440, 100, 520, 180], fill=(255, 255, 255, 230))
    d.polygon([(468, 120), (468, 160), (502, 140)], fill=(30, 30, 30, 255))
    im = Image.alpha_composite(im, shade)
    d = ImageDraw.Draw(im)
    f = font(44)
    w = d.textlength(title, font=f)
    d.text(((960 - w) / 2, 213), title, font=f, fill=(255, 255, 255, 255))
    im.convert("RGB").save(IMG / f"video-0{i}.jpg", quality=88)
    print("poster", i)

# Three frames of the finished turntable movie (made with `rvox turntable`).
frames = [frame(OUT / "result.mp4", s).resize((640, 360), Image.LANCZOS) for s in (0.0, 2.0, 4.0)]
strip = Image.new("RGB", (640 * 3 + 20, 360), (255, 255, 255))
for i, f in enumerate(frames):
    strip.paste(f, (i * 650, 0))
strip.save(IMG / "t3-result-frames.png", optimize=True)
print("frames")
