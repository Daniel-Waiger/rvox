#!/usr/bin/env python3
"""Self-check of chapters 5 and 6.
1. Every help topic id with the prefixes slice, slice.*, viewer.*, measure, measure.* has exactly one <a id="..."> anchor
   in 05-slice-view.md and 06-measure.md together.
2. Every picture link resolves to a file.
3. No sentence in a numbered step is longer than 20 words.
Run from the repository root:  python docs/manual/tours/check_anchors_slice.py"""
import re, sys, pathlib

root = pathlib.Path(__file__).resolve().parents[3]
man = root / "docs" / "manual"
chapters = [man / "05-slice-view.md", man / "06-measure.md"]
topics = re.findall(r"^\| `([^`]+)` \|", (root / "docs/dev/help-topics.md").read_text(encoding="utf-8"), re.M)
mine = [t for t in topics if t in ("slice", "measure") or t.startswith(("slice.", "viewer.", "measure."))]
text = {c: c.read_text(encoding="utf-8") for c in chapters}
anchors = {}
for c, t in text.items():
    for a in re.findall(r'<a id="([^"]+)"></a>', t):
        anchors.setdefault(a, []).append(c.name)
bad = 0
for t in mine:
    n = len(anchors.get(t, []))
    if n != 1:
        print(f"ANCHOR  {t}: {n} anchors {anchors.get(t, [])}")
        bad += 1
dups = [a for a, v in anchors.items() if len(v) > 1]
for a in dups:
    print(f"DUPLICATE anchor {a}: {anchors[a]}")
    bad += 1
for c, t in text.items():
    for alt, link in re.findall(r"!\[([^\]]*)\]\(([^)]+)\)", t):
        if not (c.parent / link).is_file():
            print(f"PICTURE {c.name}: {link} not found"); bad += 1
        if not alt.strip():
            print(f"ALT     {c.name}: {link} has no alt text"); bad += 1
    for m in re.finditer(r"\]\(([^)#]+\.md)(#[^)]+)?\)", t):
        f = c.parent / m.group(1)
        if f.name in ("05-slice-view.md", "06-measure.md") and m.group(2):
            if m.group(2)[1:] not in anchors and not re.search(r'^#+ ', t, re.M):
                print(f"LINK    {c.name}: {m.group(0)}"); bad += 1
    for n, line in enumerate(t.splitlines(), 1):
        m = re.match(r"\s*\d+\.\s+(.*)", line)
        if m:
            body = re.sub(r"<a id=[^>]*></a>", "", m.group(1))
            for s in re.split(r"(?<=[.!?])\s+", body.strip()):
                w = len(re.findall(r"\S+", re.sub(r"[*`]", "", s)))
                if w > 20:
                    print(f"STEP    {c.name}:{n}: {w} words: {s}"); bad += 1
print(f"{len(mine)} topic ids owned, {sum(1 for t in mine if len(anchors.get(t, [])) == 1)} anchored exactly once; {bad} problems")
sys.exit(1 if bad else 0)
