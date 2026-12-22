#!/usr/bin/env python3
"""Small picture helper for the manual tours (crop, contact sheet, shrink).

The pictures themselves come from the program (tour screenshots). This script only
cuts, tiles and shrinks them, so that a picture can be made again with `make.sh`.

  imgtool.py crop   IN OUT X0 Y0 X1 Y1
  imgtool.py sheet  OUT COLUMNS TILE_WIDTH IN1 IN2 ...
  imgtool.py shrink IN OUT MAX_WIDTH [jpg]
"""
import sys
from PIL import Image


def crop(src, dst, x0, y0, x1, y1):
    Image.open(src).convert("RGB").crop((x0, y0, x1, y1)).save(dst, optimize=True)


def sheet(dst, cols, tile_w, files):
    tiles = [Image.open(f).convert("RGB") for f in files]
    scale = tile_w / tiles[0].width
    tile_h = round(tiles[0].height * scale)
    rows = (len(tiles) + cols - 1) // cols
    out = Image.new("RGB", (cols * tile_w + (cols - 1) * 4, rows * tile_h + (rows - 1) * 4), (40, 40, 40))
    for i, t in enumerate(tiles):
        t = t.resize((tile_w, tile_h), Image.LANCZOS)
        out.paste(t, ((i % cols) * (tile_w + 4), (i // cols) * (tile_h + 4)))
    out.save(dst, optimize=True)


def shrink(src, dst, max_w, jpg=False):
    im = Image.open(src).convert("RGB")
    if im.width > max_w:
        im = im.resize((max_w, round(im.height * max_w / im.width)), Image.LANCZOS)
    if jpg:
        im.save(dst, quality=85, optimize=True)
    else:
        im.save(dst, optimize=True)


if __name__ == "__main__":
    a = sys.argv[1:]
    if a[0] == "crop":
        crop(a[1], a[2], *map(int, a[3:7]))
    elif a[0] == "sheet":
        sheet(a[1], int(a[2]), int(a[3]), a[4:])
    elif a[0] == "shrink":
        shrink(a[1], a[2], int(a[3]), len(a) > 4 and a[4] == "jpg")
    else:
        sys.exit(__doc__)
