#!/usr/bin/env python3
"""Pictures of chapter 8: numbered pointers (rvox annotate) and before / after pairs (rvox compose).

Input: the screenshots and .json files that the tours wrote into --out.
Output: PNG files in --img (width 1400 px or less, about 300 KB or less).
"""
import argparse
import json
import subprocess
import sys
from pathlib import Path

from PIL import Image

ap = argparse.ArgumentParser()
ap.add_argument("--rvox", required=True)
ap.add_argument("--out", required=True, help="folder with the raw tour output")
ap.add_argument("--img", required=True, help="folder for the final pictures")
ap.add_argument("--specs", required=True, help="folder with the annotate spec files")
a = ap.parse_args()
OUT, IMG, SPECS = Path(a.out), Path(a.img), Path(a.specs)
IMG.mkdir(parents=True, exist_ok=True)
TMP = OUT / "tmp"
TMP.mkdir(exist_ok=True)

# Before / after pairs: (result name, before picture, after picture, labels)
PAIRS = [
    ("t1-view-ba", "t1-fit", "t1-turned", ("Before", "After")),
    ("t1-mode-ba", "t1-mode-before", "t1-mode-after", ("Composite", "Max intensity (MIP)")),
    ("t1-preset-ba", "t1-preset-before", "t1-preset-after", ("Before", "After")),
    ("t1-window-ba", "t1-preset-after", "t1-window", ("Before", "After")),
    ("t1-cut-ba", "t1-cut-before", "t1-cut-after", ("Before", "After")),
    ("t1-slice-ba", "t1-slice-before", "t1-slice-after", ("Before", "After")),
    ("t1-plane-ba", "t1-slice-after", "t1-plane-xz", ("XY", "XZ")),
    ("t1-ortho-ba", "t1-ortho-a", "t1-ortho-b", ("Before", "After")),
    ("t2-zoom-ba", "t2-zoom-before", "t2-zoom-after", ("Before", "After")),
    ("t2-tolerance-ba", "t2s-tol45", "t2s-tol20", ("Tolerance 45", "Tolerance 20")),
    ("t2-merge-ba", "t2-bylabel", "t2-merged", ("Before", "After")),
    ("t3-preset-ba", "t3-start", "t3-preset", ("Before", "After")),
    ("t3-cut-ba", "t3-before-cut", "t3-after-cut", ("Before", "After")),
    ("t3-timeline-ba", "t3-timeline-empty", "t3-timeline-turntable", ("Before", "After")),
]


def run(*args):
    print(">", " ".join(str(x) for x in args))
    subprocess.run([str(x) for x in args], check=True)


def finish(path: Path):
    """Width 1400 px or less; reduce the size of the file when it is over 300 KB."""
    im = Image.open(path).convert("RGB")
    if im.width > 1400:
        im = im.resize((1400, round(im.height * 1400 / im.width)), Image.LANCZOS)
    im.save(path, optimize=True)
    if path.stat().st_size > 300_000:
        im.quantize(colors=256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE).save(path, optimize=True)
    print(f"  {path.name}: {Image.open(path).size}, {path.stat().st_size // 1000} KB")


def text_rect(side, pred, pad=2):
    """Rectangle [x, y, w, h] of the first text of a sidecar that satisfies pred."""
    for t in side["texts"]:
        if pred(t):
            return [t["x"] - pad, t["y"] - pad, t["w"] + 2 * pad, t["h"] + 2 * pad]
    raise SystemExit("text not found in sidecar")


# 1. Pointers from spec files.
def resolved_spec(spec: Path) -> Path:
    """An item with "union": [ids or text:...] gets the rectangle around all of them (from the sidecar of the picture)."""
    data = json.load(open(spec, encoding="utf-8"))
    if not any("union" in it for it in data["items"]):
        return spec.resolve()
    side = json.load(open(OUT / f"{spec.stem}.json", encoding="utf-8"))
    boxes = {t["id"]: t for t in side["targets"]}
    boxes.update({"text:" + t["text"]: t for t in side["texts"]})
    for it in data["items"]:
        if "union" in it:
            rs = [boxes[k] for k in it.pop("union")]
            x0 = min(r["x"] for r in rs); y0 = min(r["y"] for r in rs)
            x1 = max(r["x"] + r["w"] for r in rs); y1 = max(r["y"] + r["h"] for r in rs)
            it["rect"] = [x0, y0, x1 - x0, y1 - y0]
    out = TMP / f"{spec.stem}.resolved.json"
    json.dump(data, open(out, "w"))
    return out.resolve()


for spec in sorted(Path(SPECS).glob("*.json")):
    name = spec.stem
    run(a.rvox, "annotate", OUT / f"{name}.png", "--spec", resolved_spec(spec), "--out", IMG / f"{name}-annot.png")
    finish(IMG / f"{name}-annot.png")

# 2. The By label list: the pointers need the positions of texts that change with the data.
side = json.load(open(OUT / "t2-bylabel.json", encoding="utf-8"))
items = [
    {"type": "callout", "target": "measure.view.by-label"},
    {"type": "callout", "rect": text_rect(side, lambda t: t["text"] == "Oval" and t["x"] > 500)},
    {"type": "callout", "rect": text_rect(side, lambda t: t["text"].startswith("volume"))},
    {"type": "callout", "rect": text_rect(side, lambda t: t["text"] == "Merge into")},
]
spec = TMP / "t2-bylabel.json"
json.dump({"sidecar": str((OUT / "t2-bylabel.json").resolve()), "accent": [255, 196, 40], "items": items}, open(spec, "w"))
run(a.rvox, "annotate", OUT / "t2-bylabel.png", "--spec", spec, "--out", IMG / "t2-bylabel-annot.png")
finish(IMG / "t2-bylabel-annot.png")

# 3. Before / after pairs.
for name, before, after, labels in PAIRS:
    run(a.rvox, "compose", OUT / f"{before}.png", OUT / f"{after}.png", "--out", IMG / f"{name}.png", "--labels", *labels, "--arrow")
    finish(IMG / f"{name}.png")
