#!/usr/bin/env python3
"""Self-check of chapters 3, 4 and 7 of the manual.

Run from the repository root:  python docs/manual/tours/check_anchors_colour.py
It proves that
  1. every help topic id of these chapters has exactly one <a id="..."> anchor in them,
  2. every picture link resolves to a file,
  3. no sentence in a numbered step is longer than 20 words.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
MANUAL = ROOT / "docs" / "manual"
CHAPTERS = ["03-transfer-function.md", "04-flight-recorder-and-export.md", "07-menus-and-tools.md"]
PREFIXES = ("tf.", "flight.", "export.", "menu.", "diagnostics.", "help.")
EXACT = {"tf", "flight", "export", "menu", "diagnostics", "log", "help", "about"}

topics = re.findall(r"^\| `([^`]+)` \|", (ROOT / "docs" / "dev" / "help-topics.md").read_text(encoding="utf-8"), re.M)
owned = [t for t in topics if t in EXACT or t.startswith(PREFIXES)]
text = {c: (MANUAL / c).read_text(encoding="utf-8") for c in CHAPTERS}
errors = []

anchors = {}
for c, t in text.items():
    for a in re.findall(r'<a id="([^"]+)"></a>', t):
        anchors.setdefault(a, []).append(c)
ok = 0
for t in owned:
    n = len(anchors.get(t, []))
    if n == 1:
        ok += 1
    else:
        errors.append(f"topic {t}: {n} anchors (need exactly 1)")
dup = [a for a, v in anchors.items() if len(v) > 1]
for a in dup:
    errors.append(f"anchor {a} appears {len(anchors[a])} times")

pics = 0
for c, t in text.items():
    for m in re.finditer(r"!\[[^\]]*\]\(([^)]+)\)", t):
        pics += 1
        if not (MANUAL / m.group(1)).is_file():
            errors.append(f"{c}: picture not found: {m.group(1)}")

def words(sentence):
    return len(re.findall(r"[A-Za-z0-9][\w.'/+-]*", sentence))

steps = 0
for c, t in text.items():
    in_code = False
    for line in t.splitlines():
        if line.startswith("```"):
            in_code = not in_code
        if in_code:
            continue
        m = re.match(r"^\s*\d+\.\s+(.*)$", line)
        if not m:
            continue
        steps += 1
        s = re.sub(r"<a id=\"[^\"]*\"></a>", "", m.group(1))
        s = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", s)
        s = re.sub(r"[*`]", "", s)
        for sent in re.split(r"(?<=[.!?])\s+", s):
            if words(sent) > 20:
                errors.append(f"{c}: step sentence of {words(sent)} words: {sent[:70]}...")

print(f"topic ids owned: {len(owned)}, anchored exactly once: {ok}")
print(f"pictures linked: {pics}, numbered steps checked: {steps}")
if errors:
    print("\n".join(errors))
    sys.exit(1)
print("all checks passed")
