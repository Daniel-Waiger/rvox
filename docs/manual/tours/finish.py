#!/usr/bin/env python3
"""Make a picture manual-ready: width <= 1400 px, optimised PNG, smaller palette when it is still above 300 KB.
usage: finish.py <in.png> <out.png>"""
import sys
from PIL import Image

src, dst = sys.argv[1], sys.argv[2]
im = Image.open(src).convert("RGB")
if im.width > 1400:
    im = im.resize((1400, round(im.height * 1400 / im.width)), Image.LANCZOS)
im.save(dst, optimize=True)
import os
if os.path.getsize(dst) > 300 * 1024:
    # keep the colours of the label squares and badges: a 256-colour palette from the picture itself
    q = im.quantize(colors=256, method=Image.Quantize.FASTOCTREE, dither=Image.Dither.NONE)
    q.save(dst, optimize=True)
    if os.path.getsize(dst) > 700 * 1024:
        im.save(dst, optimize=True)
