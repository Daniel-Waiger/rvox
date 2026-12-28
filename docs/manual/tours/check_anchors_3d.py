#!/usr/bin/env python3
"""Self-check for chapters 1 and 2 of the manual.

  python docs/manual/tours/check_anchors_3d.py

It reads docs/dev/help-topics.md and takes the topic ids of these two chapters
(tabs, dataset, load, status, dialog, viewport, render, clip, crop, camera, each with its .* children).
It proves that
  1. every id has exactly one <a id="..."></a> anchor in 01-get-started.md and 02-3d-view.md,
  2. no other anchor with the same name exists, and no anchor of these chapters lacks a topic
     (an extra anchor is listed as a note, not an error),
  3. every picture link ![alt](img/...) points to an existing file and has alt text,
  4. no sentence in a numbered step is longer than 20 words,
  5. no descriptive sentence is longer than 25 words (reported as a warning).
The exit code is 1 when check 1, 3 or 4 fails.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
MANUAL = ROOT / "docs" / "manual"
CHAPTERS = ["01-get-started.md", "02-3d-view.md"]
PREFIXES = ["tabs", "dataset", "load", "status", "dialog", "viewport", "render", "clip", "crop", "camera"]


def topic_ids():
    ids = []
    for line in (ROOT / "docs" / "dev" / "help-topics.md").read_text(encoding="utf-8").splitlines():
        m = re.match(r"\|\s*`([^`]+)`\s*\|", line)
        if m:
            ids.append(m.group(1))
    return ids


def mine(i):
    return any(i == p or i.startswith(p + ".") for p in PREFIXES)


def words(sentence):
    s = re.sub(r"!\[[^\]]*\]\([^)]*\)", "", sentence)
    s = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", s)
    s = re.sub(r"<a id=\"[^\"]*\"></a>", "", s)
    s = s.replace("**", "").replace("`", "")
    return [w for w in s.split() if re.search(r"\w", w)]


def sentences(text):
    parts = re.split(r"(?<=[.!?])\s+(?=[A-Z*`(\"])", text.strip())
    return [p for p in parts if p]


def main():
    errors, warnings = 0, 0
    ids = [i for i in topic_ids() if mine(i)]
    text = {c: (MANUAL / c).read_text(encoding="utf-8") for c in CHAPTERS}
    anchors = {}
    for c, t in text.items():
        for m in re.finditer(r'<a id="([^"]+)"></a>', t):
            anchors.setdefault(m.group(1), []).append(c)
    owned = anchored = 0
    for i in ids:
        owned += 1
        n = len(anchors.get(i, []))
        if n == 1:
            anchored += 1
        else:
            errors += 1
            print(f"ERROR anchor {i!r}: found {n} times (need exactly 1) {anchors.get(i, [])}")
    for a, where in anchors.items():
        if a not in ids:
            print(f"note: anchor {a!r} in {where[0]} is not a help topic of these chapters")
    # pictures
    pics = 0
    for c, t in text.items():
        for m in re.finditer(r"!\[([^\]]*)\]\(([^)]+)\)", t):
            pics += 1
            alt, path = m.group(1), m.group(2)
            if not alt.strip():
                errors += 1
                print(f"ERROR {c}: picture {path} has no alt text")
            if not (MANUAL / path).is_file():
                errors += 1
                print(f"ERROR {c}: picture {path} does not exist")
            else:
                size = (MANUAL / path).stat().st_size
                if size > 330_000:
                    print(f"note: {path} is {size // 1000} KB")
    # links to anchors inside the same chapter
    for c, t in text.items():
        local = set(anchors) | set(re.findall(r'<a id="([^"]+)"></a>', t))
        heads = {re.sub(r"[^\w\- ]", "", h.lower()).strip().replace(" ", "-") for h in re.findall(r"^#+\s+(.*)$", t, re.M)}
        for m in re.finditer(r"\]\(#([^)]+)\)", t):
            a = m.group(1)
            if a not in local and a not in heads:
                errors += 1
                print(f"ERROR {c}: link #{a} has no target")
        for m in re.finditer(r"\]\((0\d-[a-z0-9-]+\.md)#?([^)]*)\)", t):
            f = m.group(1)
            if not (MANUAL / f).exists() and f not in ("03-transfer-function.md", "04-flight-recorder-and-export.md", "05-slice-view.md", "06-measure.md", "07-menus-and-tools.md", "08-tutorials.md"):
                errors += 1
                print(f"ERROR {c}: link to unknown chapter {f}")
    # sentence length
    in_code = False
    for c, t in text.items():
        for no, line in enumerate(t.splitlines(), 1):
            if line.startswith("```"):
                in_code = not in_code
            if line.startswith("|") and not in_code:
                for cell in line.strip("|").split("|"):
                    for s in sentences(cell):
                        if len(words(s)) > 25:
                            warnings += 1
                            print(f"warn  {c}:{no}: table sentence has {len(words(s))} words: {s[:70]}...")
                continue
            if in_code or line.startswith(("#", "!", ">", "<a")):
                continue
            step = re.match(r"\s*\d+\.\s+(.*)", line)
            if step:
                for s in sentences(step.group(1)):
                    if len(words(s)) > 20:
                        errors += 1
                        print(f"ERROR {c}:{no}: step sentence has {len(words(s))} words: {s[:70]}...")
            else:
                body = re.sub(r"^\s*[-*]\s+", "", line)
                for s in sentences(body):
                    if len(words(s)) > 25:
                        warnings += 1
                        print(f"warn  {c}:{no}: sentence has {len(words(s))} words: {s[:70]}...")
    print(f"\ntopic ids owned: {owned}, with exactly one anchor: {anchored}; pictures linked: {pics}; errors: {errors}; warnings: {warnings}")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
