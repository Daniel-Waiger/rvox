#!/usr/bin/env python3
"""Small picture helpers for the manual. Run by the make.sh scripts; never edit pictures by hand.

  pics.py crop   IN OUT X0 Y0 X1 Y1        cut a part (fractions 0..1 of width and height)
  pics.py fit    IN OUT MAXW               scale down to at most MAXW pixels wide
  pics.py jpg    IN OUT [MAXW]             save as JPEG (quality 85), scaled down if wider than MAXW
  pics.py gallery OUT COLS CAP1|CAP2|...  F1 F2 ...   grid of pictures with a caption under each
"""
import sys
from PIL import Image, ImageDraw, ImageFont


def font(size):
    for name in ("segoeui.ttf", "arial.ttf", "DejaVuSans.ttf"):
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            pass
    return ImageFont.load_default()


def scaled(im, maxw):
    if maxw and im.width > maxw:
        im = im.resize((maxw, round(im.height * maxw / im.width)), Image.LANCZOS)
    return im


def main(a):
    cmd = a[0]
    if cmd == "crop":
        im = Image.open(a[1]).convert("RGB")
        x0, y0, x1, y1 = (float(v) for v in a[3:7])
        w, h = im.size
        im.crop((round(x0 * w), round(y0 * h), round(x1 * w), round(y1 * h))).save(a[2])
    elif cmd == "fit":
        scaled(Image.open(a[1]).convert("RGB"), int(a[3])).save(a[2])
    elif cmd == "jpg":
        scaled(Image.open(a[1]).convert("RGB"), int(a[3]) if len(a) > 3 else 0).save(a[2], quality=85, optimize=True)
    elif cmd == "gallery":
        out, cols, caps, files = a[1], int(a[2]), a[3].split("|"), a[4:]
        ims = [Image.open(f).convert("RGB") for f in files]
        tw = 1400 // cols - 8
        ims = [scaled(i, tw) for i in ims]
        th = max(i.height for i in ims)
        f = font(18)
        cap_h = 30
        rows = (len(ims) + cols - 1) // cols
        sheet = Image.new("RGB", (cols * (tw + 8) + 8, rows * (th + cap_h + 8) + 8), (24, 24, 24))
        d = ImageDraw.Draw(sheet)
        for k, im in enumerate(ims):
            x = 8 + (k % cols) * (tw + 8)
            y = 8 + (k // cols) * (th + cap_h + 8)
            sheet.paste(im, (x + (tw - im.width) // 2, y))
            d.text((x + tw // 2, y + th + 4), caps[k] if k < len(caps) else "", fill=(235, 235, 235), font=f, anchor="mt")
        if out.lower().endswith((".jpg", ".jpeg")):
            sheet.save(out, quality=85, optimize=True)
        else:
            sheet.save(out)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
