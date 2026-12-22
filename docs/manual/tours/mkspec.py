#!/usr/bin/env python3
"""Make an annotate spec from a shot's .json sidecar.

  mkspec.py SIDECAR OUT.json ITEM...      ITEM = TARGET[;inset=N][;side=left|right|top|bottom]
                                                  [;box=0][;dx=N][;dy=N][;dw=N][;dh=N]

TARGET is `rect:X/Y/W/H` (picture pixels), a control id (render.mode), `a+b` (the union of several targets) or text:"Label" (a visible text, in quotes if it holds spaces).
The target becomes a callout on its rectangle in the picture. `inset` shrinks the rectangle on every side
(use it for areas that touch the edge of the picture, so that the badge has room); dx, dy, dw, dh move or
resize it. The numbers are 1, 2, 3 ... in the order of the items.
"""
import json
import sys


def resolve(tgt, ids, texts, side_car):
    """Rectangle of a target: rect:X/Y/W/H, an id, text:"Label", or several of them joined by + (their union)."""
    if "+" in tgt:
        rs = [resolve(p, ids, texts, side_car) for p in tgt.split("+")]
        x0 = min(r["x"] for r in rs); y0 = min(r["y"] for r in rs)
        x1 = max(r["x"] + r["w"] for r in rs); y1 = max(r["y"] + r["h"] for r in rs)
        return {"x": x0, "y": y0, "w": x1 - x0, "h": y1 - y0}
    if tgt.startswith("rect:"):
        v = [float(s) for s in tgt[5:].split("/")]
        return {"x": v[0], "y": v[1], "w": v[2], "h": v[3]}
    if tgt.startswith("text:"):
        name = tgt[5:].strip('"')
        if name not in texts:
            sys.exit(f"text {name!r} not in {side_car}")
        return texts[name]
    if tgt not in ids:
        sys.exit(f"id {tgt!r} not in {side_car}")
    return ids[tgt]


def main():
    side_car, out, items = sys.argv[1], sys.argv[2], sys.argv[3:]
    sc = json.load(open(side_car, encoding="utf-8"))
    ids = {t["id"]: t for t in sc["targets"]}
    texts = {}
    for t in sc["texts"]:
        texts.setdefault(t["text"], t)
    spec = {"accent": [255, 196, 40], "items": []}
    for n, it in enumerate(items, 1):
        parts = it.split(";")
        tgt, opts = parts[0], dict(p.split("=", 1) for p in parts[1:])
        r = resolve(tgt, ids, texts, side_car)
        x, y, w, h = r["x"], r["y"], r["w"], r["h"]
        ins = float(opts.get("inset", 0))
        x, y, w, h = x + ins, y + ins, w - 2 * ins, h - 2 * ins
        x += float(opts.get("dx", 0)); y += float(opts.get("dy", 0))
        w += float(opts.get("dw", 0)); h += float(opts.get("dh", 0))
        c = {"type": "callout", "rect": [round(x), round(y), round(w), round(h)], "number": n}
        if "side" in opts:
            c["side"] = opts["side"]
        if opts.get("box") == "0":
            c["box"] = False
        spec["items"].append(c)
    json.dump(spec, open(out, "w"), indent=1)


main()
