#!/usr/bin/env python3
"""How long each caption and title card of a tour stays, and how long a voice needs to read it.

A voice-over is made from the caption texts afterwards. So each text must stay on the screen until the voice has
read it, and 0.3 seconds more. `08/speech.json` holds the measured speech of each text (Kokoro-82M, voice af_heart,
speed 0.9), so the check is exact. A text that is not in it needs `words / 2.45 + 0.8` seconds, an estimate.

The time on the screen comes from the script alone: it is the sum of the waits, moves, clicks and typing
between two texts, with the shortest time that a move can take. A wait for the program (`wait settled`,
`wait target` ...) counts as 0 seconds. So the real time in the video is this long or longer.

A number counts as the words that a voice says, and at least 2.5 words. An unusual name and letters that
are said one by one ("Otsu", "CSV") count 2.5, a long word 1.5. These weights were set with the
speech of all 18 tutorials: the estimate is never shorter than the speech and the 0.3 seconds.

Run:  python docs/manual/tours/narration.py [--stretch] <tour> ...
      --stretch  lengthen the last wait of each text that is too short, and write the file again
"""
import json
import re
import shlex
import sys
from pathlib import Path

WORDS_PER_SECOND = 2.45
BREATH = 0.8
SILENCE = 0.3
MEASURED = Path(__file__).resolve().parent / "08" / "speech.json"
SPEECH = json.loads(MEASURED.read_text(encoding="utf-8")) if MEASURED.exists() else {}


NAMES = {"otsu", "mann-whitney", "kruskal-wallis", "holm", "rvox", "p-value", "isosurface"}


def number_words(token: str) -> float:
    """Words that a voice says for a number: 14.17 counts 4 (fourteen point one seven), at least 2.5."""
    whole, _, part = token.partition(".")
    n = int(whole)
    words = 1 if n < 100 else 3 if n < 1000 else 4
    return max(2.5, words + (1 + len(part) if part else 0))


def word_weight(word: str) -> float:
    """1 for a plain word, 2.5 for a name or letters that are said one by one, 1.5 for a long word."""
    bare = word.strip(".,:;?!()\"'").lower()
    if bare in NAMES or re.search(r"[A-Z]{2}", word):
        return 2.5
    return 1.5 if len(re.findall(r"[aeiouy]+", bare)) >= 4 else 1


def spoken_words(text: str) -> float:
    text = text.replace("\\n", " ").replace("\n", " ")
    total = 0.0
    for token in re.split(r"[\s_]+", text):
        numbers = re.findall(r"\d+(?:\.\d+)?", token)
        if numbers:
            total += sum(number_words(n) for n in numbers)
            token = re.sub(r"\d+(?:\.\d+)?", " ", token)
            total += len(re.findall(r"[^\W\d_]{3,}|%", token))
        elif token == "µm":
            total += 1.5
        elif re.search(r"\w", token):
            total += word_weight(token)
    return total


def needed(text: str) -> float:
    if text in SPEECH:
        return SPEECH[text] + SILENCE
    return spoken_words(text) / WORDS_PER_SECOND + BREATH


def _option(words: list[str], name: str, default: float) -> float:
    for w in words:
        if w.startswith(name + "="):
            return float(w.split("=", 1)[1].rstrip("s"))
    return default


def seconds(words: list[str]) -> float:
    """The shortest time of one command in the video."""
    c, rest = words[0], words[1:]
    move = _option(words, "dur", 0.35)
    targets = [w for w in rest if "=" not in w]
    if c in ("wait", "pause"):
        if targets and targets[0] == "frames":
            return float(targets[1]) / 30
        try:
            return float(targets[0].rstrip("s")) if targets else 1.0
        except ValueError:
            return 0.0
    if c == "move":
        return move + 0.1
    if c in ("click", "right-click"):
        return (move + 0.15 if targets else 0) + 0.22
    if c == "double-click":
        return (move + 0.15 if targets else 0) + 0.36
    if c == "drag":
        return 0.35 + 0.32 + _option(words, "dur", 0.5) + 0.27
    if c == "wheel":
        return _option(words, "dur", 0.5) + 0.15
    if c == "key":
        return 0.1 * _option(words, "count", 1)
    if c in ("hold", "release"):
        return 0.05
    if c == "type":
        return len(rest[0]) / _option(words, "rate", 14) + 0.1
    if c == "menu":
        return 0.8
    if c == "highlight":
        return 0.0 if "wait=off" in words else _option(words, "dur", 1.5)
    if c in ("caption", "record", "shot", "dump-targets", "window", "text-scale", "fps"):
        return 0.0
    return 0.1


def texts(path: Path) -> list[dict]:
    """The captions and title cards of a tour: line, kind, text, seconds on the screen, seconds needed."""
    out, open_text, recording, paused, last_wait = [], None, False, False, None
    for no, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        s = line.strip()
        if not s or s == "#" or s.startswith("# "):
            continue
        words = shlex.split(s.replace("\\n", "\\\\n"), posix=True)
        c = words[0]
        if c == "record":
            if words[1] == "start":
                recording = True
            paused = {"pause": True, "resume": False}.get(words[1], paused)
        if c in ("caption", "title") or words[:2] == ["record", "stop"]:
            open_text = None
        if c in ("caption", "title") and len(words) > 1 and not words[1].startswith("pos="):
            text = words[1]
            sub = next((w[4:] for w in words if w.startswith("sub=")), "")
            sub = re.sub(r"(^|\\n)- ", r"\1", sub)
            open_text = {"line": no, "kind": c, "text": text + (" " + sub if sub else ""), "time": 0.0, "wait": None}
            open_text["need"] = needed(open_text["text"])
            if c == "title":
                open_text["time"] = _option(words, "dur", 3.0)
            if recording:
                out.append(open_text)
            continue
        if open_text and open_text["kind"] == "caption" and not paused:
            open_text["time"] += seconds(words)
            if c == "wait" and re.fullmatch(r"[\d.]+", words[1]):
                open_text["wait"] = no
    return out


def length(path: Path) -> float:
    """The shortest length of the video in seconds."""
    total, recording = 0.0, False
    for line in path.read_text(encoding="utf-8").splitlines():
        s = line.strip()
        if not s or s == "#" or s.startswith("# "):
            continue
        words = shlex.split(s.replace("\\n", "\\\\n"), posix=True)
        if words[0] == "record":
            recording = words[1] in ("start", "resume")
        elif recording:
            total += _option(words, "dur", 3.0) if words[0] == "title" else seconds(words)
    return total


def too_short(path: Path) -> list[dict]:
    return [t for t in texts(path) if t["time"] + 0.01 < t["need"]]


def stretch(path: Path) -> None:
    lines = path.read_text(encoding="utf-8").split("\n")
    for t in reversed(too_short(path)):
        more = t["need"] - t["time"]
        i = t["line"] - 1
        if t["kind"] == "title":
            lines[i] = re.sub(r"dur=[\d.]+", f"dur={-(-t['need'] // 0.5) * 0.5:g}", lines[i])
        elif t["wait"]:
            w = t["wait"] - 1
            old = float(lines[w].split()[1])
            lines[w] = f"wait {-(-(old + more) // 0.1) * 0.1:.1f}"
        else:
            print(f"{path.name}:{t['line']}: no wait to lengthen by {more:.1f} s")
    path.write_text("\n".join(lines), encoding="utf-8", newline="\n")


def main() -> None:
    args = sys.argv[1:]
    for name in [a for a in args if a != "--stretch"]:
        path = Path(name)
        if "--stretch" in args:
            stretch(path)
        for t in too_short(path):
            print(f"{path.name}:{t['line']}: {t['time']:.1f} s, needs {t['need']:.1f} s: {t['text']}")
        print(f"{path.name}: {len(texts(path))} texts, at least {length(path):.0f} s")


if __name__ == "__main__":
    main()
