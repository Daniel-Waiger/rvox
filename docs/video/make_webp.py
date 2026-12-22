#!/usr/bin/env python3
"""Make the animated picture of the intro video for the README (needs Pillow).

A README on GitHub cannot play a video file of the repository, but it plays an
animated WebP picture. Record the intro with frames, then run this script:

    target/release/rvox.exe --tour docs/dev/tours/intro.tour --tour-out tour-out/intro --tour-frames 3
    python docs/video/make_webp.py tour-out/intro/frames

--tour-frames 3 saves every third frame of the 30 fps recording: 10 pictures per second.
"""
import glob
import sys
from pathlib import Path

from PIL import Image

frames = sorted(glob.glob(str(Path(sys.argv[1]) / "*.png")))
if not frames:
    sys.exit("no frames found: give the folder that --tour-frames wrote")
ims = [Image.open(f).convert("RGB").resize((960, 540), Image.LANCZOS) for f in frames]
out = Path(__file__).resolve().parent / "rvox-intro.webp"
# 100 ms per picture = 10 pictures per second; loop=0 repeats without end.
ims[0].save(out, save_all=True, append_images=ims[1:], duration=100, loop=0, quality=68, method=4, minimize_size=True)
print(out.name, len(ims), "frames", out.stat().st_size // 1024, "KB")
