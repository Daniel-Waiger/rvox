#!/usr/bin/env python3
"""Check that every relative link and image in README.md and docs/README.md exists,
and that each Mermaid block uses a known diagram type. Run from the repository root."""
import re, sys
from pathlib import Path

root = Path(__file__).resolve().parents[2]
bad = 0
for md in [root / "README.md", root / "docs" / "README.md"]:
    text = md.read_text(encoding="utf-8")
    for m in re.finditer(r"!?\[[^\]]*\]\(([^)\s]+)\)", text):
        t = m.group(1)
        if re.match(r"^(https?:|mailto:|#)", t):
            continue
        p = (md.parent / t.split("#")[0]).resolve()
        if not p.exists():
            print(f"MISSING in {md.name}: {t}"); bad += 1
    for m in re.finditer(r"```mermaid\n(.*?)```", text, re.S):
        if not m.group(1).lstrip().startswith(("graph TD", "flowchart TD")):
            print("unexpected mermaid type"); bad += 1
sys.exit(1 if bad else 0)
