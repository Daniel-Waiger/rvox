#!/usr/bin/env python3
"""Self-check for docs/manual/08-tutorials.md.

Checks:
  1. every picture and every video that the chapter links to exists;
  2. every link into another chapter (NN-name.md#topic.id) uses a topic id that is listed in
     docs/dev/help-topics.md (and, when that chapter file exists, has an anchor in it);
  3. every video in docs/manual/video is under 25 MB;
  4. no numbered step in the chapter has more than 20 words;
  5. every caption and title card of the tour scripts stays long enough for a voice to read it
     (narration.py: the measured speech and 0.3 seconds);
  6. no video is longer than 5 minutes;
  7. no caption has a sign that a voice cannot say (an arrow, a slash ...);
  8. (warning only) the captions of the tour scripts have 14 words or fewer;
  9. every video has its narration in docs/manual/audio (made by voice.py), the narration is not
     longer than the video, and no narration is without a video.

Run:  python docs/manual/tours/check_tutorials.py
Exit code 0 = all checks passed.
"""
import re
import struct
import sys
from pathlib import Path

import narration

MANUAL = Path(__file__).resolve().parents[1]          # docs/manual
ROOT = MANUAL.parents[1]                               # repository root
CHAPTER = MANUAL / "08-tutorials.md"
TOPICS = ROOT / "docs" / "dev" / "help-topics.md"
VIDEOS = 18
MAX_VIDEO_MB = 25
MAX_VIDEO_SECONDS = 300
LENGTH_TOLERANCE = 0.05  # seconds; one frame of the audio coding
NOT_SPOKEN = "→←↔≥≤≈×±·/|<>&+="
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


def video_seconds(path: Path) -> float:
    """The length of an MP4 file, from its movie header."""
    data = path.read_bytes()
    i = data.index(b"mvhd") + 4
    if data[i] == 1:
        scale, length = struct.unpack(">IQ", data[i + 20:i + 32])
    else:
        scale, length = struct.unpack(">II", data[i + 12:i + 20])
    return length / scale


def check_videos() -> None:
    vids = sorted((MANUAL / "video").glob("*.mp4"))
    if len(vids) != VIDEOS:
        err(f"expected {VIDEOS} videos in docs/manual/video, found {len(vids)}")
    for v in vids:
        mb = v.stat().st_size / 1e6
        if mb >= MAX_VIDEO_MB:
            err(f"{v.name} is {mb:.1f} MB (limit {MAX_VIDEO_MB} MB)")
        length = video_seconds(v)
        if length > MAX_VIDEO_SECONDS:
            err(f"{v.name} is {length:.0f} seconds long (limit {MAX_VIDEO_SECONDS})")
        print(f"    {v.name}: {int(length // 60)}:{int(length % 60):02d}, {mb:.1f} MB")


def check_audio() -> None:
    videos = {v.stem: v for v in (MANUAL / "video").glob("*.mp4")}
    audios = {a.stem: a for a in (MANUAL / "audio").glob("*.m4a")}
    for name in sorted(videos.keys() - audios.keys()):
        err(f"no narration for {name}: docs/manual/audio/{name}.m4a is missing")
    for name in sorted(audios.keys() - videos.keys()):
        err(f"narration without a video: docs/manual/audio/{name}.m4a")
    for name in sorted(videos.keys() & audios.keys()):
        audio, video = video_seconds(audios[name]), video_seconds(videos[name])
        if audio > video + LENGTH_TOLERANCE:
            err(f"{name}.m4a is {audio:.2f} seconds long, the video is {video:.2f} seconds")
    size = sum(a.stat().st_size for a in audios.values()) / 1e6
    print(f"ok  {len(videos.keys() & audios.keys())} narrations checked, {size:.1f} MB in all")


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
        shown = narration.texts(tour)
        for t in shown:
            if t["time"] + 0.01 < t["need"]:
                err(f"{tour.name}:{t['line']}: {t['time']:.1f} s on the screen, a voice needs {t['need']:.1f} s: {t['text']}")
            signs = sorted(set(t["text"].replace("\\n", " ")) & set(NOT_SPOKEN))
            if signs:
                err(f"{tour.name}:{t['line']}: a voice cannot say {' '.join(signs)}: {t['text']}")
        print(f"ok  {tour.name}: {len(shown)} texts for the voice checked")


def main() -> int:
    if not CHAPTER.exists():
        print("08-tutorials.md not found")
        return 1
    text = CHAPTER.read_text(encoding="utf-8")
    check_links(text)
    check_videos()
    check_audio()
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
