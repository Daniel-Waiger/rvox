#!/usr/bin/env python3
"""Write `rvox annotate` spec files from short definitions.

usage: mkspec.py <definitions.json> <raw-dir>

definitions.json: { "<picture>": [ item, ... ], ... }
item = { "t": TARGET, "side": "left|right|top|bottom", "label": "..." }
TARGET is one of
  "id"                      a control or region id from the picture's sidecar
  "text:Label"              a visible text
  ["id1", "id2", ...]       the box around all of them
  {"rel": "id", "f": [fx, fy, fw, fh]}   a part of a control (fractions of its box)
  {"rect": [x, y, w, h]}    picture pixels
  {"near": "id", "d": [dx, dy, w, h]}    a rect placed relative to the top-left of a control, in pixels
  {"textn": ["text", n]}    the n-th visible text (from 1) that is exactly "text"
The spec is written to <raw-dir>/<picture>.spec.json and refers to <picture>.json as sidecar.
"""
import json, sys, os


def boxes(side):
    b = {}
    for t in side["targets"]:
        b[t["id"]] = [t["x"], t["y"], t["w"], t["h"]]
    for t in side["texts"]:
        b.setdefault("text:" + t["text"], [t["x"], t["y"], t["w"], t["h"]])
    return b


def union(rs):
    x0 = min(r[0] for r in rs); y0 = min(r[1] for r in rs)
    x1 = max(r[0] + r[2] for r in rs); y1 = max(r[1] + r[3] for r in rs)
    return [x0, y0, x1 - x0, y1 - y0]


def main():
    defs = json.load(open(sys.argv[1], encoding="utf-8"))
    raw = sys.argv[2]
    for pic, items in defs.items():
        side = json.load(open(os.path.join(raw, pic + ".json"), encoding="utf-8"))
        b = boxes(side)
        out = []
        for n, it in enumerate(items, 1):
            t = it["t"]
            o = {"type": "callout", "number": n}
            if isinstance(t, str):
                if t not in b:
                    raise SystemExit(f"{pic}: unknown target {t!r}")
                o["target"] = t if t.startswith("text:") else t
                if t.startswith("text:"):
                    o["rect"] = [round(v, 1) for v in b[t]]; del o["target"]
            elif isinstance(t, list):
                o["rect"] = [round(v, 1) for v in union([b[i] for i in t])]
            elif "textn" in t:
                txt, k = t["textn"]
                hits = [x for x in side["texts"] if x["text"] == txt]
                x = hits[k - 1]
                o["rect"] = [round(x["x"], 1), round(x["y"], 1), round(x["w"], 1), round(x["h"], 1)]
            elif "rel" in t:
                x, y, w, h = b[t["rel"]]
                fx, fy, fw, fh = t["f"]
                o["rect"] = [round(x + fx * w, 1), round(y + fy * h, 1), round(fw * w, 1), round(fh * h, 1)]
            elif "near" in t:
                x, y, _, _ = b[t["near"]]
                dx, dy, w, h = t["d"]
                o["rect"] = [x + dx, y + dy, w, h]
            else:
                o["rect"] = t["rect"]
            if "side" in it:
                o["side"] = it["side"]
            if "label" in it:
                o["label"] = it["label"]
            out.append(o)
        spec = {"sidecar": pic + ".json", "items": out}
        json.dump(spec, open(os.path.join(raw, pic + ".spec.json"), "w", encoding="utf-8"), indent=1)


main()
