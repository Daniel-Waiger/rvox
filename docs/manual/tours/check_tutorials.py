#!/usr/bin/env python3
"""Self-check for docs/manual/08-tutorials.md.

Checks:
  1. every picture and every video that the chapter links to exists;
  2. every link into another chapter (NN-name.md#topic.id) uses a topic id that is listed in
     docs/dev/help-topics.md (and, when that chapter file exists, has an anchor in it);
  3. every video in docs/manual/video is under 25 MB;
  4. no numbered step in the chapter has more than 20 words;
  5. (warning only) the captions of the tour scripts have 14 words or fewer.

Run:  python docs/manual/tours/check_tutorials.py
Exit code 0 = all checks passed.
"""
import re
import sys
from pathlib import Path

MANUAL = Path(__file__).resolve().parents[1]          # docs/manual
ROOT = MANUAL.parents[1]                               # repository root
CHAPTER = MANUAL / "08-tutorials.md"
TOPICS = ROOT / "docs" / "dev" / "help-topics.md"
VIDEOS = 13
MAX_VIDEO_MB = 25
MAX_STEP_WORDS = 20
CAPTION_WARN_WORDS = 14

errors: list[str] = []
warnings: list[str] = []


def err(msg: str) -> None:
    errors.append(msg)


def topic_ids() -> set[str]:
    ids = set()
    for line in TOPICS.read_text(encoding="utf-8").splitlines():
        m = re.match(r"\|\s*`([^`]+)`\s*\|", line)
        if m:
            ids.add(m.group(1))
    return ids


def strip_md(text: str) -> str:
    text = re.sub(r"!\[[^\]]*\]\([^)]*\)", "", text)          # pictures
    text = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", text)      # links -> text
    text = re.sub(r"[*_`]", "", text)                          # emphasis, code marks
    return text


def check_links(text: str) -> None:
    ids = topic_ids()
    # pictures and videos: ![alt](path) and [text](path)
    for m in re.finditer(r"(!?)\[[^\]]*\]\(([^)\s]+)\)", text):
        target = m.group(2)
        if target.startswith(("http://", "https://", "mailto:")):
            err(f"external link not allowed by STYLE.md: {target}")
            continue
        path, _, anchor = target.partition("#")
        if path == "":                                          # link inside this file
            if anchor and not re.search(rf'<a id="{re.escape(anchor)}"', text):
                err(f"anchor #{anchor} is not defined in 08-tutorials.md")
            continue
        file = (MANUAL / path).resolve()
        if re.match(r"\d\d-[\w-]+\.md$", path):                # another chapter
            if anchor:
                if anchor not in ids:
                    err(f"link {target}: topic id '{anchor}' is not in docs/dev/help-topics.md")
                if file.exists() and not re.search(rf'<a id="{re.escape(anchor)}"', file.read_text(encoding="utf-8")):
                    err(f"link {target}: anchor '{anchor}' not found in {path}")
            continue
        if not file.exists():
            err(f"missing file: {target}")


def check_videos() -> None:
    vids = sorted((MANUAL / "video").glob("*.mp4"))
    if len(vids) != VIDEOS:
        err(f"expected {VIDEOS} videos in docs/manual/video, found {len(vids)}")
    for v in vids:
        mb = v.stat().st_size / 1e6
        if mb >= MAX_VIDEO_MB:
            err(f"{v.name} is {mb:.1f} MB (limit {MAX_VIDEO_MB} MB)")
        else:
            print(f"ok  {v.name}: {mb:.1f} MB")


def check_steps(text: str) -> None:
    n = 0
    for no, line in enumerate(text.splitlines(), 1):
        m = re.match(r"^(\d+)\.\s+(.*)$", line)               # first line of a numbered step
        if not m:
            continue
        n += 1
        words = strip_md(m.group(2)).split()
        if len(words) > MAX_STEP_WORDS:
            err(f"line {no}: step {m.group(1)} has {len(words)} words (limit {MAX_STEP_WORDS}): {m.group(2)[:60]}...")
    print(f"ok  {n} numbered steps checked")


def check_captions() -> None:
    for tour in sorted((MANUAL / "tours" / "08").glob("*.tour")):
        for no, line in enumerate(tour.read_text(encoding="utf-8").splitlines(), 1):
            m = re.match(r'\s*caption\s+"([^"]+)"', line)
            if m and len(m.group(1).split()) > CAPTION_WARN_WORDS:
                warnings.append(f"{tour.name}:{no}: caption has {len(m.group(1).split())} words: {m.group(1)}")


def main() -> int:
    if not CHAPTER.exists():
        print("08-tutorials.md not found")
        return 1
    text = CHAPTER.read_text(encoding="utf-8")
    check_links(text)
    check_videos()
    check_steps(text)
    check_captions()
    for w in warnings:
        print("warning:", w)
    for e in errors:
        print("ERROR:", e)
    print("FAILED" if errors else "PASSED", f"({len(errors)} errors, {len(warnings)} warnings)")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
